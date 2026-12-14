# Network field report

Use this template with two consenting testers on separate networks. See
[testing](TESTING.md#on-real-networks) for the existing coverage and
[configuration](CONFIGURATION.md#use-no-outside-server) for network settings.
Use fresh test profiles and a harmless test message. Share a report only when both testers agree.

Share only broad network descriptions and sanitized observations. Do not include
logs, addresses, contact codes, device keys, usernames, locations, message
contents, or other identifiers or personal data. Public services may observe
connection metadata. Both testers should review the report before sharing it.

Write **unknown** for anything you cannot verify. Do not infer a path or NAT
type from delivery alone. Write **not tested** where a test was not run, and
give a brief reason if useful. For elapsed time, say what started and ended
the measurement. If there was no connection, report the time spent waiting.
Describe how delivery or a path was verified without sharing raw evidence.

## Report

```text
Both testers consented to testing and sharing this report: yes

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

DHT discovery with relay servers and n0 DNS off (where supported)
- Settings used on each device (confirm DHT is enabled):
- Connection result:
- Elapsed time and measurement start/end:
- Observed path: direct / relayed / unknown
- Path verification or changes during the run:
- Delivery A to B, verified how:
- Delivery B to A, verified how:
- Failures and sanitized symptoms:
```

For the second run, use the documented settings on both devices. Phone apps
cannot set these variables. Other devices can still relay traffic after you
disable relay servers and n0 DNS. Only report a direct path if you observed
one. If the settings or DHT support are unavailable, mark the run **not tested**.
