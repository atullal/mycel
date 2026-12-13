"""Provider credentials stay on the operator's server."""

import os
import sqlite3
from contextlib import closing
import delivery
import threading
import time
from pathlib import Path

import httpx
import jwt


class Vendors:
    def __init__(self):
        self.supported = set()
        self.apns_jwt = None
        self.apns_issued = 0
        self.fcm_auth = None
        self.client = httpx.Client(http2=True, timeout=6, follow_redirects=False)
        if os.environ.get("APNS_KEY_FILE"):
            self.apple_key = Path(os.environ["APNS_KEY_FILE"]).read_bytes()
            self.apple_host = (
                "api.sandbox.push.apple.com" if os.getenv("APNS_SANDBOX") == "1" else "api.push.apple.com"
            )
            self.topic = os.environ["APNS_TOPIC"]
            self.team, self.kid = os.environ["APNS_TEAM_ID"], os.environ["APNS_KEY_ID"]
            self.supported.add("apns")
        if os.environ.get("FCM_PROJECT"):
            import google.auth
            from google.auth.transport.requests import Request

            self.project = os.environ["FCM_PROJECT"]
            self.fcm_auth, _ = google.auth.default(
                scopes=["https://www.googleapis.com/auth/firebase.messaging"]
            )
            self.refresh = Request()
            self.supported.add("fcm")
        if not self.supported:
            raise RuntimeError("Configure at least one push provider")
        self.signal = threading.Event()

    def start(self, database):
        self.database = database
        threading.Thread(target=self.worker, daemon=True).start()

    def wake(self):
        self.signal.set()

    def worker(self):
        with closing(sqlite3.connect(self.database, timeout=3)) as db:
            while True:
                try:
                    job = delivery.claim(db, int(time.time()))
                    if job is None:
                        self.signal.wait(1)
                        self.signal.clear()
                        continue
                    _, _, provider, token, data, _ = job
                    retry = False
                    try:
                        self.send(provider, token, data)
                    except httpx.HTTPStatusError as error:
                        status = error.response.status_code
                        retry = status in (408, 429) or status >= 500
                        print(f"Mycel {provider} wake returned {status}", flush=True)
                    except Exception:
                        retry = True
                        print(f"Mycel {provider} wake temporarily unavailable", flush=True)
                    delivery.finish(db, job, int(time.time()), retry)
                except sqlite3.Error:
                    db.rollback()
                    time.sleep(1)

    def send(self, provider, token, data):
        if provider in ("apns", "voip"):
            now = int(time.time())
            if not self.apns_jwt or now - self.apns_issued >= 2700:
                self.apns_jwt = jwt.encode(
                    {"iss": self.team, "iat": now},
                    self.apple_key,
                    algorithm="ES256",
                    headers={"kid": self.kid},
                )
                self.apns_issued = now
            self.client.post(
                f"https://{self.apple_host}/3/device/{token}",
                headers={
                    "authorization": f"bearer {self.apns_jwt}",
                    "apns-topic": self.topic + (".voip" if provider == "voip" else ""),
                    "apns-push-type": "voip" if provider == "voip" else "background",
                    "apns-priority": "10" if provider == "voip" else "5",
                    "apns-collapse-id": ("mycel_realtime" if "mycel_realtime" in data else next(iter(data))),
                    "apns-expiration": "0" if provider == "voip" else str(now + 120),
                },
                json={"aps": {} if provider == "voip" else {"content-available": 1}, **data},
            ).raise_for_status()
        elif provider == "fcm":
            if not self.fcm_auth.valid:
                self.fcm_auth.refresh(self.refresh)
            self.client.post(
                f"https://fcm.googleapis.com/v1/projects/{self.project}/messages:send",
                headers={"Authorization": f"Bearer {self.fcm_auth.token}"},
                json={
                    "message": {
                        "token": token,
                        "data": data,
                        "android": {
                            "collapse_key": (
                                "mycel_realtime" if "mycel_realtime" in data else next(iter(data))
                            ),
                            "priority": "high" if "mycel_realtime" in data else "normal",
                            "ttl": "30s" if "mycel_realtime" in data else "120s",
                        },
                    }
                },
            ).raise_for_status()
