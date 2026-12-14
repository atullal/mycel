# Network field report

Use this template with two consenting testers on separate networks. See
[testing](TESTING.md#on-real-networks) for the existing coverage and
[configuration](CONFIGURATION.md#use-no-outside-server) for network settings.
These observations are not a security or privacy audit.

Share only broad network descriptions and sanitized observations. Do not include
logs, addresses, contact codes, device keys, usernames, locations, message
contents, or other identifiers or personal data. Public services may observe
connection metadata. Both testers should review the report before sharing it.

Write **unknown** for anything you cannot verify; do not infer a path or NAT
type from delivery alone. Write **not tested** where a test was not run, and
give a brief reason if useful. For elapsed time, say what started and ended
the measurement; if there was no connection, report the time spent waiting.
Describe how delivery or a path was verified without sharing raw evidence.

Copy and fill in:

```text
Both testers consented to testing and sharing this report: yes / no

Tester A
- Platform and OS version:
- Mycel app or CLI and build/version:
- Broad network type (home broadband, mobile data, etc.):
- NAT type, only if independently known:

Tester B
- Platform and OS version:
- Mycel app or CLI and build/version:
- Broad network type (home broadband, mobile data, etc.):
- NAT type, only if independently known:

Separate networks confirmed: yes / no / unknown

Relay-enabled run
- Settings used on each device (no addresses):
- Connection result:
- Elapsed time and measurement start/end:
- Observed path: direct / relayed / unknown
- Path verification or changes during the run:
- Delivery A to B, verified how:
- Delivery B to A, verified how:
- Failures and sanitized symptoms:

DHT-only discovery run (no relay server or n0 DNS, where supported)
- Settings used on each device; DHT enabled:
- Connection result:
- Elapsed time and measurement start/end:
- Observed path: direct / relayed / unknown
- Path verification or changes during the run:
- Delivery A to B, verified how:
- Delivery B to A, verified how:
- Failures and sanitized symptoms:
```

For the DHT-only discovery run, use the documented settings on both devices
where supported; phone apps cannot set these variables. This disables relay
servers and n0 DNS, not relaying by other devices. It does not by itself prove
a direct connection. If the required settings or DHT support are unavailable
or cannot be verified, mark the run not tested or the relevant value unknown.
