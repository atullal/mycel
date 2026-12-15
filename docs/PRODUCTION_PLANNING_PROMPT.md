# Reviewing a native Mycel release

Start with the [current release status](../README.md#status), [native build
guide](../apps/README.md) and [release gates](NATIVE_PRODUCTION_ROADMAP.md#device-lab-and-release-gates).
Record the candidate revision, package version, signing identity and intended
channel. Compare it with the public download and preserve a working profile
from that release for upgrade and rollback tests.

## Check complete conversations

Use independent profiles and synthetic test data. Record the devices,
system versions, route, permissions, steps and observations at both ends.
Label simulator, loopback and physical-device results separately.

1. **First contact.** Try the [invite page](https://mycel-chat.com/invite/)
   with and without Mycel installed, a camera scan and a pasted code.
   Verify a contact, handle a request, reply and restart both apps offline.
2. **Delivery.** Test local Wi-Fi without internet, different routers, a
   live two-hop route and a carrier that restarts between encounters.
   Check for duplicates and verify delivery against the recipient's copy.
3. **Privacy and continuity.** Check fresh and saved sharing preferences.
   Link two used profiles. Test selected groups, private histories,
   personal notes and revocation. Restore an encrypted backup on a clean
   device. Verify contacts, messages and included files before retiring
   the original.
4. **Daily use.** Exercise group changes, search, attachments, interrupted
   transfers, calls and lock-screen notifications. Repeat with permissions
   denied, a screen reader, larger text and limited storage. Test Watch
   replies with the phone out of range.
5. **Compatibility.** Exercise older peers and signed upgrades. Confirm
   what happens when a feature is unsupported. Stop if an existing
   identity is unexpectedly replaced or history becomes unreadable.

## Record the release decision

List reproducible failures, owners and retest criteria. Distinguish measured
results from targets. Include outstanding security review, real-device
coverage, accessibility, battery, storage, signing and distribution gaps.
Cross-check the [store copy](store/listings.md), [screenshots](store/screenshots.md),
[privacy disclosures](https://mycel-chat.com/app-privacy/) and support
instructions against the exact build. Keep private logs, invite codes,
backups and signing credentials out of the report.
