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
from broker import DOMAIN, SCHEMA, make_app, route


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
