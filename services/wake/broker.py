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
DOMAIN_V2_ACCOUNT = b"mycel/v2/os-wake-account"
TOKEN_HASH_DOMAIN = b"mycel/v2/wake-token"
HEX = re.compile(r"[0-9a-f]{64}\Z")
NONCE = re.compile(r"[0-9a-f]{32}\Z")
LEASE = 7 * 86400
PENDING = 1800
BODY_LIMIT = 192 * 1024
HOURLY_WAKE_CAP = 300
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
CREATE TABLE IF NOT EXISTS accounts (
    id TEXT PRIMARY KEY, platform TEXT NOT NULL, token TEXT UNIQUE NOT NULL,
    expires INTEGER NOT NULL, hour_bucket INTEGER NOT NULL DEFAULT 0, hour_count INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS account_pending (
    id TEXT PRIMARY KEY, platform TEXT NOT NULL, token TEXT UNIQUE NOT NULL,
    challenge TEXT NOT NULL, expires INTEGER NOT NULL, sent INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS account_voip (id TEXT PRIMARY KEY, base_token TEXT NOT NULL, token TEXT UNIQUE NOT NULL);
CREATE TABLE IF NOT EXISTS grants (
    token_hash TEXT PRIMARY KEY, account TEXT NOT NULL,
    last_wake INTEGER NOT NULL DEFAULT 0, last_call INTEGER NOT NULL DEFAULT 0);
CREATE INDEX IF NOT EXISTS expire_nonces ON nonces(expires);
CREATE INDEX IF NOT EXISTS expire_devices ON devices(expires);
CREATE INDEX IF NOT EXISTS expire_pending ON pending(expires);
CREATE INDEX IF NOT EXISTS expire_accounts ON accounts(expires);
CREATE INDEX IF NOT EXISTS expire_account_pending ON account_pending(expires);
CREATE INDEX IF NOT EXISTS grants_account ON grants(account);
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


def hash_wake_token(token_bytes):
    return hashlib.sha256(bytes([len(TOKEN_HASH_DOMAIN)]) + TOKEN_HASH_DOMAIN + token_bytes).hexdigest()


def migrate(db):
    db.executescript(SCHEMA + delivery.SCHEMA)
    ver = db.execute("PRAGMA user_version").fetchone()[0]
    if ver < 2:
        cols = {row[1] for row in db.execute("PRAGMA table_info(deliveries)").fetchall()}
        if "scheme" not in cols:
            db.execute("ALTER TABLE deliveries ADD COLUMN scheme INTEGER NOT NULL DEFAULT 1")
        db.execute("PRAGMA user_version = 2")
        db.commit()


def validate_token(provider, token, supported):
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


def validate_voip(provider, voip):
    if voip is not None:
        require(
            provider == "apns"
            and isinstance(voip, str)
            and re.fullmatch(r"[0-9a-f]{32,512}", voip)
            and len(voip) % 2 == 0
        )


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


def decode_v2(body, audience, now):
    outer = json.loads(body)
    raw = outer["body"].encode("utf-8")
    request = json.loads(raw)
    require(request["version"] == 2 and request["aud"] == audience and peer(request["account"]))
    require(type(request["time"]) is int and abs(now - request["time"]) <= 120)
    require(isinstance(request["nonce"], str) and NONCE.fullmatch(request["nonce"]))
    require(isinstance(request["data"], dict))
    key = Ed25519PublicKey.from_public_bytes(bytes.fromhex(request["account"]))
    key.verify(bytes.fromhex(outer["signature"]), bytes([len(DOMAIN_V2_ACCOUNT)]) + DOMAIN_V2_ACCOUNT + raw)
    return request


def upkeep(db, now):
    last = db.execute("SELECT last_run FROM upkeep WHERE id=1").fetchone()
    if not last or last[0] <= now - 60:
        db.execute("DELETE FROM nonces WHERE expires <= ?", (now,))
        db.execute("DELETE FROM pending WHERE expires <= ?", (now,))
        db.execute("DELETE FROM devices WHERE expires <= ?", (now,))
        db.execute(
            "DELETE FROM voip WHERE id NOT IN (SELECT id FROM devices) AND id NOT IN (SELECT id FROM pending)"
        )
        db.execute("DELETE FROM call_limit WHERE last_call <= ?", (now - 60,))
        db.execute("DELETE FROM account_pending WHERE expires <= ?", (now,))
        db.execute("DELETE FROM accounts WHERE expires <= ?", (now,))
        db.execute("DELETE FROM grants WHERE account NOT IN (SELECT id FROM accounts)")
        db.execute(
            "DELETE FROM account_voip WHERE id NOT IN (SELECT id FROM accounts) AND id NOT IN (SELECT id FROM account_pending)"
        )
        db.execute("INSERT OR REPLACE INTO upkeep VALUES (1,?)", (now,))


def consume_nonce(db, nonce, now):
    if db.execute("SELECT count(*) FROM nonces").fetchone()[0] >= 50000:
        raise Busy
    db.execute("INSERT INTO nonces VALUES (?,?)", (nonce, now + 245))


def route(db, req, now, supported):
    # All changes become visible together, including nonce consumption and cooldowns.
    db.execute("BEGIN IMMEDIATE")
    upkeep(db, now)
    key, op, data = req["device"], req["action"], req["data"]
    consume_nonce(db, req["nonce"], now)
    jobs = []
    if op == "disable":
        db.execute("DELETE FROM voip WHERE id=?", (key,))
        db.execute("DELETE FROM devices WHERE id=?", (key,))
        db.execute("DELETE FROM pending WHERE id=?", (key,))
    elif op == "register":
        provider, token, allowed = data["platform"], data["token"], data["allow"]
        validate_token(provider, token, supported)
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


def route_v2_account(db, req, now, supported):
    db.execute("BEGIN IMMEDIATE")
    upkeep(db, now)
    key, op, data = req["account"], req["action"], req["data"]
    consume_nonce(db, req["nonce"], now)
    jobs = []
    if op == "disable":
        db.execute("DELETE FROM account_voip WHERE id=?", (key,))
        db.execute("DELETE FROM grants WHERE account=?", (key,))
        db.execute("DELETE FROM accounts WHERE id=?", (key,))
        db.execute("DELETE FROM account_pending WHERE id=?", (key,))
    elif op == "register":
        provider, token = data["platform"], data["token"]
        validate_token(provider, token, supported)
        voip = data.get("voip")
        validate_voip(provider, voip)
        row = db.execute("SELECT platform,token FROM accounts WHERE id=?", (key,)).fetchone()
        if row == (provider, token):
            db.execute("UPDATE accounts SET expires=? WHERE id=?", (now + LEASE, key))
            db.execute("DELETE FROM account_pending WHERE id=?", (key,))
        else:
            old = db.execute("SELECT token,sent FROM account_pending WHERE id=?", (key,)).fetchone()
            occupied = db.execute("SELECT id FROM account_pending WHERE token=? AND id<>?", (token, key)).fetchone()
            if occupied or (old and old[1] + 120 > now and old[0] != token):
                raise Busy
            if not (old and old[0] == token and old[1] + 120 > now):
                if db.execute("SELECT count(*) FROM account_pending").fetchone()[0] >= 5000:
                    raise Busy
                challenge = secrets.token_hex(32)
                digest = hashlib.sha256(challenge.encode()).hexdigest()
                db.execute(
                    "INSERT OR REPLACE INTO account_pending VALUES (?,?,?,?,?,?)",
                    (key, provider, token, digest, now + PENDING, now),
                )
                jobs.append((key, key, provider, token, {"mycel_challenge": challenge}))
        if voip is None:
            db.execute("DELETE FROM account_voip WHERE id=?", (key,))
        else:
            db.execute(
                "INSERT INTO account_voip VALUES (?,?,?) ON CONFLICT(id) DO UPDATE SET base_token=excluded.base_token, token=excluded.token",
                (key, token, voip),
            )
    elif op == "confirm":
        challenge = data["challenge"]
        require(peer(challenge))
        pending = db.execute(
            "SELECT platform,token,challenge FROM account_pending WHERE id=? AND expires>?", (key, now)
        ).fetchone()
        require(pending and hmac.compare_digest(pending[2], hashlib.sha256(challenge.encode()).hexdigest()))
        if (
            db.execute("SELECT count(*) FROM accounts").fetchone()[0] >= 100000
            and not db.execute("SELECT 1 FROM accounts WHERE id=? OR token=?", (key, pending[1])).fetchone()
        ):
            raise Busy
        voip_row = db.execute(
            "SELECT token FROM account_voip WHERE id=? AND base_token=?", (key, pending[1])
        ).fetchone()
        old_accounts = [
            r[0] for r in db.execute("SELECT id FROM accounts WHERE token=? AND id<>?", (pending[1], key)).fetchall()
        ]
        for old_acc in old_accounts:
            db.execute("DELETE FROM account_voip WHERE id=?", (old_acc,))
            db.execute("DELETE FROM grants WHERE account=?", (old_acc,))
            db.execute("DELETE FROM accounts WHERE id=?", (old_acc,))
        # Scrub any v1 device/pending/voip state for this vendor token on v2 confirm.
        v1_ids = [r[0] for r in db.execute("SELECT id FROM devices WHERE token=?", (pending[1],)).fetchall()]
        v1_ids += [r[0] for r in db.execute("SELECT id FROM pending WHERE token=?", (pending[1],)).fetchall()]
        if voip_row:
            v1_ids += [
                r[0]
                for r in db.execute(
                    "SELECT id FROM voip WHERE token=? OR base_token=?", (voip_row[0], pending[1])
                ).fetchall()
            ]
        else:
            v1_ids += [r[0] for r in db.execute("SELECT id FROM voip WHERE base_token=?", (pending[1],)).fetchall()]
        for old_v1 in set(v1_ids):
            db.execute("DELETE FROM voip WHERE id=?", (old_v1,))
            db.execute("DELETE FROM devices WHERE id=?", (old_v1,))
            db.execute("DELETE FROM pending WHERE id=?", (old_v1,))
        existing = db.execute("SELECT hour_bucket,hour_count FROM accounts WHERE id=?", (key,)).fetchone()
        hb, hc = existing if existing else (now // 3600, 0)
        db.execute(
            "INSERT OR REPLACE INTO accounts VALUES (?,?,?,?,?,?)",
            (key, pending[0], pending[1], now + LEASE, hb, hc),
        )
        db.execute("DELETE FROM account_pending WHERE id=?", (key,))
    elif op == "grants":
        require(db.execute("SELECT 1 FROM accounts WHERE id=? AND expires>?", (key, now)).fetchone() is not None)
        hashes = data["hashes"]
        require(isinstance(hashes, list) and len(hashes) <= 2048 and all(peer(h) for h in hashes))
        desired = set(hashes)
        existing = {r[0] for r in db.execute("SELECT token_hash FROM grants WHERE account=?", (key,)).fetchall()}
        to_remove = [(key, h) for h in existing - desired]
        to_add = [(h, key) for h in desired - existing]
        if to_remove:
            db.executemany("DELETE FROM grants WHERE account=? AND token_hash=?", to_remove)
        if to_add:
            db.executemany("INSERT OR IGNORE INTO grants (token_hash, account) VALUES (?,?)", to_add)
    else:
        raise Invalid
    for job in jobs:
        if not delivery.put(db, *job, now, scheme=2):
            raise Busy
    db.commit()
    return bool(jobs)


def route_v2_signal(db, body, now, call_mode):
    req = json.loads(body)
    require(isinstance(req, dict) and "recipients" not in req and peer(req["token"]))
    if call_mode:
        box = req["box"]
        require(isinstance(box, str) and re.fullmatch(r"[A-Za-z0-9_-]{1400,3500}", box))
    token_hash = hash_wake_token(bytes.fromhex(req["token"]))
    db.execute("BEGIN IMMEDIATE")
    upkeep(db, now)
    row = db.execute(
        "SELECT g.account,g.last_wake,g.last_call,a.platform,a.token,v.token,a.hour_bucket,a.hour_count "
        "FROM grants g JOIN accounts a ON g.account=a.id "
        "LEFT JOIN account_voip v ON a.id=v.id AND a.token=v.base_token "
        "WHERE g.token_hash=? AND a.expires>?",
        (token_hash, now),
    ).fetchone()
    if not row:
        db.commit()
        return False
    account, last_wake, last_call, platform, vendor_token, voip_token, hb, hc = row
    bucket = now // 3600
    hour_count = hc if hb == bucket else 0
    if hour_count >= HOURLY_WAKE_CAP:
        db.commit()
        return False
    if call_mode:
        if last_call + 8 > now:
            db.commit()
            return False
        db.execute("UPDATE grants SET last_call=? WHERE token_hash=?", (now, token_hash))
        db.execute("UPDATE accounts SET hour_bucket=?, hour_count=? WHERE id=?", (bucket, hour_count + 1, account))
        if platform == "apns" and voip_token:
            job = (account, token_hash, "voip", voip_token, {"mycel_call": box})
        else:
            job = (account, token_hash, platform, vendor_token, {"mycel_wake": "1", "mycel_realtime": "1"})
    else:
        if last_wake + 30 > now:
            db.commit()
            return False
        db.execute("UPDATE grants SET last_wake=? WHERE token_hash=?", (now, token_hash))
        db.execute("UPDATE accounts SET hour_bucket=?, hour_count=? WHERE id=?", (bucket, hour_count + 1, account))
        job = (account, token_hash, platform, vendor_token, {"mycel_wake": "1"})
    enqueued = delivery.put(db, *job, now, scheme=2)
    db.commit()
    return enqueued


def make_app(database, audience, vendors, v1_enabled=True):
    os.umask(0o077)
    Path(database).parent.mkdir(parents=True, exist_ok=True, mode=0o700)
    with closing(sqlite3.connect(database)) as db:
        migrate(db)
    vendors.start(database)

    def app(environ, start_response):
        status = "400 Bad Request"
        try:
            require(environ["REQUEST_METHOD"] == "POST")
            path = environ["PATH_INFO"]
            if path == "/v1/request" and not v1_enabled:
                status = "410 Gone"
            elif path in ("/v1/request", "/v2/account", "/v2/wake", "/v2/call"):
                length = int(environ.get("CONTENT_LENGTH") or "0")
                require(0 < length <= BODY_LIMIT)
                raw = environ["wsgi.input"].read(length)
                now = int(time.time())
                if path == "/v1/request":
                    req = decode(raw, audience, now)
                    with closing(sqlite3.connect(database, timeout=3)) as db:
                        jobs = route(db, req, now, vendors.supported)
                elif path == "/v2/account":
                    req = decode_v2(raw, audience, now)
                    with closing(sqlite3.connect(database, timeout=3)) as db:
                        jobs = route_v2_account(db, req, now, vendors.supported)
                else:
                    with closing(sqlite3.connect(database, timeout=3)) as db:
                        jobs = route_v2_signal(db, raw, now, call_mode=(path == "/v2/call"))
                if jobs:
                    vendors.wake()
                status = "202 Accepted"
            else:
                status = "404 Not Found"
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

    return make_app(
        os.environ["MYCEL_WAKE_DB"],
        os.environ["MYCEL_WAKE_ORIGIN"],
        Vendors(),
        v1_enabled=os.environ.get("MYCEL_WAKE_V1", "1") != "0",
    )
