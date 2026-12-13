"""A bounded, coalesced push queue. Leases expire if a provider worker stops."""

import hashlib
import json
import secrets

SCHEMA = """
CREATE TABLE IF NOT EXISTS deliveries (
    key TEXT PRIMARY KEY, generation TEXT NOT NULL, recipient TEXT NOT NULL, sender TEXT NOT NULL,
    platform TEXT NOT NULL, token TEXT NOT NULL, data TEXT NOT NULL, deadline INTEGER NOT NULL,
    ready INTEGER NOT NULL, attempts INTEGER NOT NULL DEFAULT 0, scheme INTEGER NOT NULL DEFAULT 1);
CREATE INDEX IF NOT EXISTS deliver_ready ON deliveries(ready);
CREATE INDEX IF NOT EXISTS deliver_recipient ON deliveries(recipient);
"""


def put(db, recipient, sender, platform, token, payload, now, scheme=1):
    kind = "mycel_realtime" if "mycel_realtime" in payload else next(iter(payload))
    key = hashlib.sha256(f"{scheme}/{recipient}/{platform}/{kind}".encode()).hexdigest()
    if db.execute("SELECT count(*) FROM deliveries").fetchone()[0] >= 8192:
        db.execute("DELETE FROM deliveries WHERE deadline<=?", (now,))
        if (
            db.execute("SELECT count(*) FROM deliveries").fetchone()[0] >= 8192
            and not db.execute("SELECT 1 FROM deliveries WHERE key=?", (key,)).fetchone()
        ):
            return False
    ttl = 30 if "mycel_realtime" in payload or "mycel_call" in payload else 120
    db.execute(
        "INSERT OR REPLACE INTO deliveries VALUES (?,?,?,?,?,?,?,?,?,0,?)",
        (key, secrets.token_hex(12), recipient, sender, platform, token, json.dumps(payload), now + ttl, now, scheme),
    )
    return True


def claim(db, now):
    # Claim a job after rechecking current consent. A blocked sender or a replaced
    # vendor token must not be allowed to use an earlier queued hint.
    db.execute("BEGIN IMMEDIATE")
    db.execute("DELETE FROM deliveries WHERE deadline<=?", (now,))
    row = db.execute(
        "SELECT key,generation,recipient,sender,platform,token,data,attempts,scheme FROM deliveries "
        "WHERE ready<=? ORDER BY ready LIMIT 1",
        (now,),
    ).fetchone()
    if row is None:
        db.commit()
        return None
    key, gen, recipient, sender, platform, token, raw, attempts, scheme = row
    data = json.loads(raw)
    if scheme == 2:
        if "mycel_challenge" in data:
            pending = db.execute(
                "SELECT token,challenge FROM account_pending WHERE id=? AND expires>?", (recipient, now)
            ).fetchone()
            valid = (
                pending
                and pending[0] == token
                and pending[1] == hashlib.sha256(data["mycel_challenge"].encode()).hexdigest()
            )
        else:
            current = db.execute(
                "SELECT a.platform,a.token,v.token FROM accounts a "
                "JOIN grants g ON a.id=g.account AND g.token_hash=? "
                "LEFT JOIN account_voip v ON a.id=v.id AND a.token=v.base_token "
                "WHERE a.id=? AND a.expires>?",
                (sender, recipient, now),
            ).fetchone()
            valid = current and (
                (platform == "voip" and current[0] == "apns" and token == current[2])
                or (platform == current[0] and token == current[1])
            )
    elif "mycel_challenge" in data:
        pending = db.execute(
            "SELECT token,challenge FROM pending WHERE id=? AND expires>?", (recipient, now)
        ).fetchone()
        valid = (
            pending
            and pending[0] == token
            and pending[1] == hashlib.sha256(data["mycel_challenge"].encode()).hexdigest()
        )
    else:
        current = db.execute(
            "SELECT d.platform,d.token,d.allow,v.token FROM devices d LEFT JOIN voip v "
            "ON d.id=v.id AND d.token=v.base_token WHERE d.id=? AND d.expires>?",
            (recipient, now),
        ).fetchone()
        valid = (
            current
            and sender in json.loads(current[2])
            and (
                (platform == "voip" and current[0] == "apns" and token == current[3])
                or (platform == current[0] and token == current[1])
            )
        )
    if not valid:
        db.execute("DELETE FROM deliveries WHERE key=?", (key,))
        db.commit()
        return None
    db.execute("UPDATE deliveries SET ready=?,attempts=attempts+1 WHERE key=?", (now + 18, key))
    db.commit()
    return (key, gen, platform, token, data, attempts + 1)


def finish(db, job, now, retry):
    key, gen, _, _, _, attempts = job
    if retry and attempts < 5:
        db.execute(
            "UPDATE deliveries SET ready=? WHERE key=? AND generation=?",
            (now + min(30, 2**attempts), key, gen),
        )
    else:
        db.execute("DELETE FROM deliveries WHERE key=? AND generation=?", (key, gen))
    db.commit()
