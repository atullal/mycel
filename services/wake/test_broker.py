import io
import json
import secrets
import tempfile
import sqlite3
from contextlib import closing
import delivery
import time
import unittest
from pathlib import Path

from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
from broker import (
    DOMAIN,
    DOMAIN_V2_ACCOUNT,
    HOURLY_WAKE_CAP,
    SCHEMA,
    hash_wake_token,
    make_app,
    migrate,
    route,
    route_v2_signal,
)


class Vendor:
    supported = {"fcm"}

    def __init__(self):
        self.enqueued = []

    def start(self, database):
        self.database = database

    def wake(self):
        with closing(sqlite3.connect(self.database)) as db:
            job = delivery.claim(db, int(time.time()))
            if job:
                self.enqueued.append((job[2], job[3], job[4]))
                delivery.finish(db, job, int(time.time()), False)


class WakeRouting(unittest.TestCase):
    def test_only_token_owner_and_approved_senders_can_request_a_wake(self):
        with tempfile.TemporaryDirectory() as tmp:
            endpoint = "https://wake.example"
            vendor = Vendor()
            app = make_app(Path(tmp) / "leases.sqlite", endpoint, vendor)
            receiver, friend, stranger = (Ed25519PrivateKey.generate() for _ in range(3))

            def identity(key):
                return key.public_key().public_bytes_raw().hex()

            def signed(key, action, data):
                body = json.dumps(
                    dict(
                        version=1,
                        aud=endpoint,
                        action=action,
                        device=identity(key),
                        time=int(time.time()),
                        nonce=secrets.token_hex(16),
                        data=data,
                    )
                )
                signature = key.sign(bytes([len(DOMAIN)]) + DOMAIN + body.encode())
                return json.dumps(dict(body=body, signature=signature.hex())).encode()

            def post(packet):
                status = []
                app(
                    {
                        "REQUEST_METHOD": "POST",
                        "PATH_INFO": "/v1/request",
                        "CONTENT_LENGTH": str(len(packet)),
                        "wsgi.input": io.BytesIO(packet),
                    },
                    lambda s, _: status.append(s),
                )
                return status[0].split()[0]

            registration = signed(
                receiver, "register", dict(platform="fcm", token="vendor-token", allow=[identity(friend)])
            )
            self.assertEqual(post(registration), "202")
            self.assertEqual(post(registration), "400")
            challenge = vendor.enqueued.pop()[2]["mycel_challenge"]
            self.assertEqual(post(signed(stranger, "confirm", dict(challenge=challenge))), "400")
            self.assertEqual(post(signed(receiver, "confirm", dict(challenge=challenge))), "202")
            wake = dict(recipients=[identity(receiver)])
            self.assertEqual(post(signed(stranger, "wake", wake)), "202")
            self.assertEqual(vendor.enqueued, [])
            self.assertEqual(post(signed(friend, "wake", wake)), "202")
            self.assertEqual(vendor.enqueued.pop(), ("fcm", "vendor-token", {"mycel_wake": "1"}))
            self.assertEqual(post(signed(receiver, "disable", {})), "202")
            self.assertEqual(post(signed(friend, "wake", wake)), "202")
            self.assertEqual(vendor.enqueued, [])

    def test_reopened_queue_retries_wakes_and_observes_call_consent(self):
        receiver, friend = "a" * 64, "b" * 64
        regular, voip = "c" * 64, "d" * 64
        now = int(time.time())
        encrypted_call = "z" * 1500

        def request(db, actor, action, data, instant=now):
            return route(
                db,
                dict(device=actor, action=action, nonce=secrets.token_hex(16), data=data),
                instant,
                {"apns"},
            )

        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "queue.sqlite"
            with closing(sqlite3.connect(path)) as db:
                db.executescript(SCHEMA + delivery.SCHEMA)
                db.execute(
                    "INSERT INTO devices VALUES (?,?,?,?,?,0)",
                    (receiver, "apns", regular, json.dumps([friend]), now + 1000),
                )
                db.commit()
                request(
                    db, receiver, "register", dict(platform="apns", token=regular, allow=[friend], voip=voip)
                )
                request(db, friend, "wake", dict(recipients=[receiver]))
                leased = delivery.claim(db, now)
                self.assertEqual(leased[2:5], ("apns", regular, {"mycel_wake": "1"}))
            with closing(sqlite3.connect(path)) as db:
                self.assertIsNone(delivery.claim(db, now + 5))
                recovered = delivery.claim(db, now + 19)
                self.assertEqual(recovered[:5], leased[:5])
                self.assertEqual(recovered[5], 2)
                delivery.finish(db, recovered, now + 19, False)
                request(db, friend, "call", dict(recipients=[[receiver, encrypted_call]]), now + 20)
                ring = delivery.claim(db, now + 20)
                self.assertEqual(ring[2:5], ("voip", voip, {"mycel_call": encrypted_call}))
                delivery.finish(db, ring, now + 20, True)
                request(
                    db, receiver, "register", dict(platform="apns", token=regular, allow=[friend]), now + 21
                )
                self.assertIsNone(delivery.claim(db, now + 23))
                request(db, friend, "call", dict(recipients=[[receiver, encrypted_call]]), now + 31)
                request(db, friend, "wake", dict(recipients=[receiver]), now + 32)
                hint = delivery.claim(db, now + 32)
                self.assertEqual(hint[2:5], ("apns", regular, {"mycel_wake": "1", "mycel_realtime": "1"}))
                delivery.finish(db, hint, now + 32, False)
                self.assertEqual(delivery.claim(db, now + 32)[4], {"mycel_wake": "1"})


class WakeV2Routing(unittest.TestCase):
    @staticmethod
    def _post(app, path, payload):
        status = []
        raw = payload if isinstance(payload, bytes) else json.dumps(payload).encode()
        app(
            {
                "REQUEST_METHOD": "POST",
                "PATH_INFO": path,
                "CONTENT_LENGTH": str(len(raw)),
                "wsgi.input": io.BytesIO(raw),
            },
            lambda s, _: status.append(s),
        )
        return status[0].split()[0]

    @staticmethod
    def _signed_v2(key, endpoint, action, data):
        body = json.dumps(
            dict(
                version=2,
                aud=endpoint,
                action=action,
                account=key.public_key().public_bytes_raw().hex(),
                time=int(time.time()),
                nonce=secrets.token_hex(16),
                data=data,
            )
        )
        sig = key.sign(bytes([len(DOMAIN_V2_ACCOUNT)]) + DOMAIN_V2_ACCOUNT + body.encode())
        return json.dumps(dict(body=body, signature=sig.hex())).encode()

    @staticmethod
    def _signed_v1(key, endpoint, action, data):
        body = json.dumps(
            dict(
                version=1,
                aud=endpoint,
                action=action,
                device=key.public_key().public_bytes_raw().hex(),
                time=int(time.time()),
                nonce=secrets.token_hex(16),
                data=data,
            )
        )
        sig = key.sign(bytes([len(DOMAIN)]) + DOMAIN + body.encode())
        return json.dumps(dict(body=body, signature=sig.hex())).encode()

    def test_golden_wake_token_hash_matches_rust(self):
        self.assertEqual(
            hash_wake_token(bytes.fromhex("42" * 32)),
            "0f6738931841da1141fce85f925161436367da9e2bc3625602dd949a6ae2358b",
        )

    def test_v2_anonymous_lifecycle_grants_calls_and_revocation(self):
        with tempfile.TemporaryDirectory() as tmp:
            endpoint = "https://wake.example"
            vendor = Vendor()
            vendor.supported = {"apns", "fcm"}
            db_path = Path(tmp) / "leases.sqlite"
            app = make_app(db_path, endpoint, vendor)

            wake_acct = Ed25519PrivateKey.generate()
            other_acct = Ed25519PrivateKey.generate()
            regular = "a" * 64
            voip = "b" * 64
            token_alice = secrets.token_bytes(32)
            token_bob = secrets.token_bytes(32)
            token_unknown = secrets.token_bytes(32)
            hash_alice = hash_wake_token(token_alice)
            hash_bob = hash_wake_token(token_bob)

            reg = self._signed_v2(
                wake_acct, endpoint, "register", dict(platform="apns", token=regular, voip=voip)
            )
            self.assertEqual(self._post(app, "/v2/account", reg), "202")
            challenge = vendor.enqueued.pop()[2]["mycel_challenge"]
            self.assertEqual(
                self._post(app, "/v2/account", self._signed_v2(other_acct, endpoint, "confirm", dict(challenge=challenge))),
                "400",
            )
            self.assertEqual(
                self._post(app, "/v2/account", self._signed_v2(wake_acct, endpoint, "confirm", dict(challenge=challenge))),
                "202",
            )
            # Upload Alice + Bob token hashes (padded/unordered).
            self.assertEqual(
                self._post(
                    app,
                    "/v2/account",
                    self._signed_v2(wake_acct, endpoint, "grants", dict(hashes=[hash_alice, hash_bob])),
                ),
                "202",
            )
            # Another account trying to squat/hijack Alice's token hash is ignored.
            reg_other = self._signed_v2(other_acct, endpoint, "register", dict(platform="fcm", token="other-tok"))
            self.assertEqual(self._post(app, "/v2/account", reg_other), "202")
            c2 = vendor.enqueued.pop()[2]["mycel_challenge"]
            self.assertEqual(
                self._post(app, "/v2/account", self._signed_v2(other_acct, endpoint, "confirm", dict(challenge=c2))),
                "202",
            )
            self.assertEqual(
                self._post(
                    app,
                    "/v2/account",
                    self._signed_v2(other_acct, endpoint, "grants", dict(hashes=[hash_alice])),
                ),
                "202",
            )

            # Anonymous wake with Alice's token goes to wake_acct's apns token.
            self.assertEqual(self._post(app, "/v2/wake", dict(token=token_alice.hex())), "202")
            self.assertEqual(vendor.enqueued.pop(), ("apns", regular, {"mycel_wake": "1"}))

            # Unknown token returns 202 (anti-oracle) and queues nothing.
            self.assertEqual(self._post(app, "/v2/wake", dict(token=token_unknown.hex())), "202")
            self.assertEqual(vendor.enqueued, [])

            # Per-token cooldown: second wake for Alice is silent, while Bob's token still delivers!
            self.assertEqual(self._post(app, "/v2/wake", dict(token=token_alice.hex())), "202")
            self.assertEqual(vendor.enqueued, [])
            self.assertEqual(self._post(app, "/v2/wake", dict(token=token_bob.hex())), "202")
            self.assertEqual(vendor.enqueued.pop(), ("apns", regular, {"mycel_wake": "1"}))

            # Anonymous call delivers encrypted lockbox to VoIP token.
            box = "z" * 1500
            self.assertEqual(self._post(app, "/v2/call", dict(token=token_alice.hex(), box=box)), "202")
            self.assertEqual(vendor.enqueued.pop(), ("voip", voip, {"mycel_call": box}))

            # Malformed wake/call bodies still return 400 (batching rejected).
            self.assertEqual(
                self._post(app, "/v2/wake", dict(token=token_alice.hex(), recipients=["x"])),
                "400",
            )
            self.assertEqual(self._post(app, "/v2/call", dict(token=token_alice.hex(), box="short")), "400")

            # Revoking Alice removes her grant; stale queued wake is discarded before delivery on claim.
            now = int(time.time())
            with closing(sqlite3.connect(db_path)) as db:
                self.assertTrue(route_v2_signal(db, json.dumps(dict(token=token_alice.hex())), now + 40, False))
            self.assertEqual(
                self._post(
                    app,
                    "/v2/account",
                    self._signed_v2(wake_acct, endpoint, "grants", dict(hashes=[hash_bob])),
                ),
                "202",
            )
            with closing(sqlite3.connect(db_path)) as db:
                self.assertIsNone(delivery.claim(db, now + 40))

            # Disable deletes account & grants.
            self.assertEqual(
                self._post(app, "/v2/account", self._signed_v2(wake_acct, endpoint, "disable", {})),
                "202",
            )
            self.assertEqual(self._post(app, "/v2/wake", dict(token=token_bob.hex())), "202")
            self.assertEqual(vendor.enqueued, [])

    def test_v2_confirm_purges_v1_device_and_v1_flag_disables_v1(self):
        with tempfile.TemporaryDirectory() as tmp:
            endpoint = "https://wake.example"
            vendor = Vendor()
            db_path = Path(tmp) / "leases.sqlite"
            app = make_app(db_path, endpoint, vendor, v1_enabled=True)

            identity_key = Ed25519PrivateKey.generate()
            friend = Ed25519PrivateKey.generate()
            wake_acct = Ed25519PrivateKey.generate()
            token_str = "fcm-token-123"
            friend_hex = friend.public_key().public_bytes_raw().hex()

            # Register & confirm on v1.
            self.assertEqual(
                self._post(
                    app,
                    "/v1/request",
                    self._signed_v1(identity_key, endpoint, "register", dict(platform="fcm", token=token_str, allow=[friend_hex])),
                ),
                "202",
            )
            c1 = vendor.enqueued.pop()[2]["mycel_challenge"]
            self.assertEqual(
                self._post(app, "/v1/request", self._signed_v1(identity_key, endpoint, "confirm", dict(challenge=c1))),
                "202",
            )

            # Now migrate the same push token onto v2 confirm.
            self.assertEqual(
                self._post(
                    app,
                    "/v2/account",
                    self._signed_v2(wake_acct, endpoint, "register", dict(platform="fcm", token=token_str)),
                ),
                "202",
            )
            c2 = vendor.enqueued.pop()[2]["mycel_challenge"]
            self.assertEqual(
                self._post(app, "/v2/account", self._signed_v2(wake_acct, endpoint, "confirm", dict(challenge=c2))),
                "202",
            )

            # v1 device/allow rows are scrubbed so v1 wakes do not fire.
            with closing(sqlite3.connect(db_path)) as db:
                self.assertEqual(db.execute("SELECT count(*) FROM devices").fetchone()[0], 0)
            id_hex = identity_key.public_key().public_bytes_raw().hex()
            self.assertEqual(
                self._post(app, "/v1/request", self._signed_v1(friend, endpoint, "wake", dict(recipients=[id_hex]))),
                "202",
            )
            self.assertEqual(vendor.enqueued, [])

            # When v1_enabled=False, /v1/request returns 410 while v2 continues serving.
            app_v2_only = make_app(db_path, endpoint, vendor, v1_enabled=False)
            self.assertEqual(
                self._post(app_v2_only, "/v1/request", self._signed_v1(friend, endpoint, "wake", dict(recipients=[id_hex]))),
                "410",
            )

    def test_v2_hourly_account_cap_and_v1_sqlite_migration(self):
        with tempfile.TemporaryDirectory() as tmp:
            db_path = Path(tmp) / "legacy.sqlite"
            # Create a legacy v1 DB (deliveries without scheme, user_version=0).
            with closing(sqlite3.connect(db_path)) as db:
                db.executescript(
                    """
                    CREATE TABLE upkeep (id INTEGER PRIMARY KEY, last_run INTEGER NOT NULL);
                    CREATE TABLE devices (id TEXT PRIMARY KEY, platform TEXT NOT NULL, token TEXT UNIQUE NOT NULL, allow TEXT NOT NULL, expires INTEGER NOT NULL, last_wake INTEGER NOT NULL DEFAULT 0);
                    CREATE TABLE pending (id TEXT PRIMARY KEY, platform TEXT NOT NULL, token TEXT UNIQUE NOT NULL, allow TEXT NOT NULL, challenge TEXT NOT NULL, expires INTEGER NOT NULL, sent INTEGER NOT NULL);
                    CREATE TABLE voip (id TEXT PRIMARY KEY, base_token TEXT NOT NULL, token TEXT UNIQUE NOT NULL);
                    CREATE TABLE call_limit (id TEXT PRIMARY KEY, last_call INTEGER NOT NULL);
                    CREATE TABLE nonces (nonce TEXT PRIMARY KEY, expires INTEGER NOT NULL);
                    CREATE TABLE deliveries (key TEXT PRIMARY KEY, generation TEXT NOT NULL, recipient TEXT NOT NULL, sender TEXT NOT NULL, platform TEXT NOT NULL, token TEXT NOT NULL, data TEXT NOT NULL, deadline INTEGER NOT NULL, ready INTEGER NOT NULL, attempts INTEGER NOT NULL DEFAULT 0);
                    """
                )
                now = int(time.time())
                db.execute(
                    "INSERT INTO devices VALUES (?,?,?,?,?,0)",
                    ("a" * 64, "fcm", "legacy-tok", json.dumps(["b" * 64]), now + 3600),
                )
                db.commit()

            vendor = Vendor()
            app = make_app(db_path, "https://wake.example", vendor)
            with closing(sqlite3.connect(db_path)) as db:
                self.assertEqual(db.execute("PRAGMA user_version").fetchone()[0], 2)
                # v1 delivery queue keeps working post-migration.
                self.assertTrue(delivery.put(db, "a" * 64, "b" * 64, "fcm", "legacy-tok", {"mycel_wake": "1"}, now))
                db.commit()
                claimed = delivery.claim(db, now)
                self.assertEqual(claimed[3], "legacy-tok")
                delivery.finish(db, claimed, now, False)

                # Test hourly cap & window reset on v2 accounts.
                acct = "c" * 64
                tok = secrets.token_bytes(32)
                db.execute(
                    "INSERT INTO accounts VALUES (?,?,?,?,?,?)",
                    (acct, "fcm", "v2-tok", now + 7200, now // 3600, HOURLY_WAKE_CAP),
                )
                db.execute("INSERT INTO grants VALUES (?,?,0,0)", (hash_wake_token(tok), acct))
                db.commit()
                self.assertFalse(route_v2_signal(db, json.dumps(dict(token=tok.hex())), now, False))
                # Next hour bucket resets count.
                self.assertTrue(route_v2_signal(db, json.dumps(dict(token=tok.hex())), now + 3600, False))
            # Anti-oracle: HTTP endpoint still returns 202 when hourly limit is exceeded.
            with closing(sqlite3.connect(db_path)) as db:
                db.execute(
                    "UPDATE accounts SET hour_bucket=?, hour_count=? WHERE id=?",
                    (int(time.time()) // 3600, HOURLY_WAKE_CAP, acct),
                )
                db.commit()
            self.assertEqual(self._post(app, "/v2/wake", dict(token=tok.hex())), "202")
