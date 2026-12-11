"""Mycel's optional signed device-wake broker, served behind a TLS terminator."""

import delivery
import hashlib
import hmac
import json
import os
import re
import secrets
import sqlite3
import time
from contextlib import closing
from pathlib import Path

from cryptography.exceptions import InvalidSignature
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PublicKey

DOMAIN = b"mycel/v1/os-wake"
HEX = re.compile(r"[0-9a-f]{64}\Z")
NONCE = re.compile(r"[0-9a-f]{32}\Z")
LEASE = 7 * 86400
PENDING = 1800
BODY_LIMIT = 192 * 1024
SCHEMA = """
PRAGMA journal_mode=WAL;
CREATE TABLE IF NOT EXISTS upkeep (id INTEGER PRIMARY KEY, last_run INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS devices (
    id TEXT PRIMARY KEY, platform TEXT NOT NULL, token TEXT UNIQUE NOT NULL,
    allow TEXT NOT NULL, expires INTEGER NOT NULL, last_wake INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS pending (
    id TEXT PRIMARY KEY, platform TEXT NOT NULL, token TEXT UNIQUE NOT NULL, allow TEXT NOT NULL,
    challenge TEXT NOT NULL, expires INTEGER NOT NULL, sent INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS voip (id TEXT PRIMARY KEY, base_token TEXT NOT NULL, token TEXT UNIQUE NOT NULL);
CREATE TABLE IF NOT EXISTS call_limit (id TEXT PRIMARY KEY, last_call INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS nonces (nonce TEXT PRIMARY KEY, expires INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS expire_nonces ON nonces(expires);
CREATE INDEX IF NOT EXISTS expire_devices ON devices(expires);
CREATE INDEX IF NOT EXISTS expire_pending ON pending(expires);
"""


class Invalid(Exception):
    pass


class Busy(Exception):
    pass


def require(condition):
    if not condition:
        raise Invalid


def peer(value):
    return isinstance(value, str) and HEX.fullmatch(value)


def decode(body, audience, now):
    outer = json.loads(body)
    raw = outer["body"].encode("utf-8")
    request = json.loads(raw)
    require(request["version"] == 1 and request["aud"] == audience and peer(request["device"]))
    require(type(request["time"]) is int and abs(now - request["time"]) <= 120)
    require(isinstance(request["nonce"], str) and NONCE.fullmatch(request["nonce"]))
    require(isinstance(request["data"], dict))
    key = Ed25519PublicKey.from_public_bytes(bytes.fromhex(request["device"]))
    key.verify(bytes.fromhex(outer["signature"]), bytes([len(DOMAIN)]) + DOMAIN + raw)
    return request


def route(db, req, now, supported):
    # All changes become visible together, including nonce consumption and cooldowns.
    db.execute("BEGIN IMMEDIATE")
    last = db.execute("SELECT last_run FROM upkeep WHERE id=1").fetchone()
    if not last or last[0] <= now - 60:
        db.execute("DELETE FROM nonces WHERE expires <= ?", (now,))
        db.execute("DELETE FROM pending WHERE expires <= ?", (now,))
        db.execute("DELETE FROM devices WHERE expires <= ?", (now,))
        db.execute(
            "DELETE FROM voip WHERE id NOT IN (SELECT id FROM devices) AND id NOT IN (SELECT id FROM pending)"
        )
        db.execute("DELETE FROM call_limit WHERE last_call <= ?", (now - 60,))
        db.execute("INSERT OR REPLACE INTO upkeep VALUES (1,?)", (now,))
    key, op, data = req["device"], req["action"], req["data"]
    if db.execute("SELECT count(*) FROM nonces").fetchone()[0] >= 50000:
        raise Busy
    db.execute("INSERT INTO nonces VALUES (?,?)", (req["nonce"], now + 245))
    jobs = []
    if op == "disable":
        db.execute("DELETE FROM voip WHERE id=?", (key,))
        db.execute("DELETE FROM devices WHERE id=?", (key,))
        db.execute("DELETE FROM pending WHERE id=?", (key,))
    elif op == "register":
        provider, token, allowed = data["platform"], data["token"], data["allow"]
        require(provider in ("apns", "fcm") and provider in supported)
        require(
            isinstance(token, str)
            and 1 <= len(token) <= 4096
            and token.isascii()
            and token.isprintable()
            and " " not in token
        )
        if provider == "apns":
            require(re.fullmatch(r"[0-9a-f]{32,512}", token) and len(token) % 2 == 0)
        require(isinstance(allowed, list) and len(allowed) <= 2048 and all(peer(p) for p in allowed))
        allow = json.dumps(sorted(set(allowed)), separators=(",", ":"))
        row = db.execute("SELECT platform,token FROM devices WHERE id=?", (key,)).fetchone()
        if row == (provider, token):
            db.execute("UPDATE devices SET expires=?, allow=? WHERE id=?", (now + LEASE, allow, key))
            db.execute("DELETE FROM pending WHERE id=?", (key,))
        else:
            old = db.execute("SELECT token,sent FROM pending WHERE id=?", (key,)).fetchone()
            occupied = db.execute("SELECT id FROM pending WHERE token=? AND id<>?", (token, key)).fetchone()
            if occupied or (old and old[1] + 120 > now and old[0] != token):
                raise Busy
            if old and old[0] == token and old[1] + 120 > now:
                db.execute("UPDATE pending SET allow=? WHERE id=?", (allow, key))
            else:
                if db.execute("SELECT count(*) FROM pending").fetchone()[0] >= 5000:
                    raise Busy
                challenge = secrets.token_hex(32)
                digest = hashlib.sha256(challenge.encode()).hexdigest()
                db.execute(
                    "INSERT OR REPLACE INTO pending VALUES (?,?,?,?,?,?,?)",
                    (key, provider, token, allow, digest, now + PENDING, now),
                )
                jobs.append((key, key, provider, token, {"mycel_challenge": challenge}))
        voip = data.get("voip")
        if voip is None:
            db.execute("DELETE FROM voip WHERE id=?", (key,))
        else:
            require(
                provider == "apns"
                and isinstance(voip, str)
                and re.fullmatch(r"[0-9a-f]{32,512}", voip)
                and len(voip) % 2 == 0
            )
            # A different device cannot replace an existing mapping. The regular token
            # must have completed a challenge before the mapping can be used.
            db.execute(
                "INSERT INTO voip VALUES (?,?,?) ON CONFLICT(id) DO UPDATE SET base_token=excluded.base_token, token=excluded.token",
                (key, token, voip),
            )
    elif op == "confirm":
        challenge = data["challenge"]
        require(peer(challenge))
        pending = db.execute(
            "SELECT platform,token,allow,challenge FROM pending WHERE id=? AND expires>?", (key, now)
        ).fetchone()
        require(pending and hmac.compare_digest(pending[3], hashlib.sha256(challenge.encode()).hexdigest()))
        if (
            db.execute("SELECT count(*) FROM devices").fetchone()[0] >= 100000
            and not db.execute("SELECT 1 FROM devices WHERE id=? OR token=?", (key, pending[1])).fetchone()
        ):
            raise Busy
        db.execute("DELETE FROM devices WHERE token=? OR id=?", (pending[1], key))
        db.execute("INSERT INTO devices VALUES (?,?,?,?,?,0)", (key, *pending[:3], now + LEASE))
        db.execute("DELETE FROM pending WHERE id=?", (key,))
    elif op == "call":
        recipients = data["recipients"]
        require(isinstance(recipients, list) and 0 < len(recipients) <= 8)
        for entry in recipients:
            require(isinstance(entry, list) and len(entry) == 2)
            target, box = entry
            require(peer(target) and isinstance(box, str) and re.fullmatch(r"[A-Za-z0-9_-]{1400,3500}", box))
            row = db.execute(
                "SELECT d.platform,d.token,d.allow,v.token FROM devices d LEFT JOIN voip v "
                "ON d.id=v.id AND d.token=v.base_token WHERE d.id=? AND d.expires>?",
                (target, now),
            ).fetchone()
            if not row or key not in json.loads(row[2]):
                continue
            recent = db.execute("SELECT last_call FROM call_limit WHERE id=?", (target,)).fetchone()
            if recent and recent[0] + 8 > now:
                continue
            db.execute("INSERT OR REPLACE INTO call_limit VALUES (?,?)", (target, now))
            if row[0] == "apns" and row[3]:
                jobs.append((target, key, "voip", row[3], {"mycel_call": box}))
            else:
                jobs.append((target, key, row[0], row[1], {"mycel_wake": "1", "mycel_realtime": "1"}))
    elif op == "wake":
        recipients = data["recipients"]
        require(
            isinstance(recipients, list) and 0 < len(recipients) <= 128 and all(peer(p) for p in recipients)
        )
        for target in set(recipients):
            row = db.execute(
                "SELECT platform,token,allow,last_wake FROM devices WHERE id=? AND expires>?", (target, now)
            ).fetchone()
            if row and row[3] + 30 <= now and key in json.loads(row[2]):
                db.execute("UPDATE devices SET last_wake=? WHERE id=?", (now, target))
                jobs.append((target, key, row[0], row[1], {"mycel_wake": "1"}))
    else:
        raise Invalid
    for job in jobs:
        if not delivery.put(db, *job, now):
            raise Busy
    db.commit()
    return bool(jobs)


def make_app(database, audience, vendors):
    os.umask(0o077)
    Path(database).parent.mkdir(parents=True, exist_ok=True, mode=0o700)
    with closing(sqlite3.connect(database)) as db:
        db.executescript(SCHEMA + delivery.SCHEMA)
    vendors.start(database)

    def app(environ, start_response):
        status = "400 Bad Request"
        try:
            require(environ["REQUEST_METHOD"] == "POST" and environ["PATH_INFO"] == "/v1/request")
            length = int(environ.get("CONTENT_LENGTH") or "0")
            require(0 < length <= BODY_LIMIT)
            now = int(time.time())
            req = decode(environ["wsgi.input"].read(length), audience, now)
            with closing(sqlite3.connect(database, timeout=3)) as db:
                jobs = route(db, req, now, vendors.supported)
            if jobs:
                vendors.wake()
            status = "202 Accepted"
        except (
            Invalid,
            InvalidSignature,
            ValueError,
            TypeError,
            AttributeError,
            KeyError,
            sqlite3.IntegrityError,
        ):
            pass
        except (Busy, sqlite3.OperationalError):
            status = "503 Service Unavailable"
        start_response(status, [("Cache-Control", "no-store"), ("Content-Length", "0")])
        return [b""]

    return app


def create_app():
    from vendors import Vendors

    return make_app(os.environ["MYCEL_WAKE_DB"], os.environ["MYCEL_WAKE_ORIGIN"], Vendors())
