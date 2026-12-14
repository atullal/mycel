# Mycel · Google Play Data safety review

**Draft for review only. Do not import or submit yet.** The accompanying local file is named `Mycel Play Data safety - REVIEW ONLY.csv`. It uses the [sample CSV linked by Google](https://support.google.com/googleplay/android-developer/answer/10787469?hl=en) with all sample responses replaced. It has 763 response rows. Google’s downloadable template uses some older labels and omits newer account and deletion questions. Export a fresh form from the actual app before reconciling answers. Importing a CSV can overwrite console answers.

## Build and scope

The proposed Play build uses package `com.atullal.mycel.nativeapp`, the standard flavor, no wake endpoint, no Firebase and opt-in nearby names. The release candidate’s merged behavior still needs verification. The local signed baseline was version 0.1.0, code 3, arm64, target 36. Its SHA-256 was `19a772d470f6f071b996dc89aa15a7c4b6ac5cc8ef65b430a4e0ea4fc647ba64` for the AAB. The baseline predates the nearby opt-in change. Do not use the draft’s optional name answer for that baseline.

The [Gradle configuration](../../apps/android/app/build.gradle), release dependency tree and generated BuildConfig showed ZXing, AndroidX, no Firebase dependency and an empty wake endpoint. The [standard wake implementation](../../apps/android/app/src/local/java/com/atullal/mycel/nativeapp/WakeDelivery.java) cannot receive provider wakes. Confirm the exact artifacts across regions and active tracks. Google uses a package-wide disclosure. Reconcile any wake-enabled build, SDK changes and the new share and calling paths first.

## Evidence from the signed Android bundle

The base module manifest of the AAB identified above declares 14 permissions, including the app’s private receiver permission. Camera and microphone hardware are optional. Android backup is disabled in this manifest. The package declares Bluetooth scan with the never-for-location flag and limits fine location to API 30 and below. No Android address-book permission, advertising ID permission or Firebase component appeared in the merged manifest. These checks establish what the package declares. They do not prove what native code or network operators transmit or retain.

The 14 December integration check found **22 permissions** in the merged release manifest for the unfinished call and sharing UI. The eight additions are `FOREGROUND_SERVICE`, `FOREGROUND_SERVICE_PHONE_CALL`, `FOREGROUND_SERVICE_CAMERA`, `FOREGROUND_SERVICE_MICROPHONE`, `MANAGE_OWN_CALLS`, `USE_FULL_SCREEN_INTENT`, `VIBRATE` and `WAKE_LOCK`. That UI failed Java compilation. The separately signed upgrade test with the updated core and previous UI retained the original 14 permissions. Keep the extra eight on the review list until a complete signed bundle is available.

Re-export the manifest from the final AAB using bundletool and compare the permissions, providers, receivers and services with this inventory. Inspect each newly enabled SDK separately. In particular, recheck the full-screen calling flow, foreground camera and microphone access, and what happens to shared files before the user sends them.

## Top-level proposed answers

| Play question | Proposed response | Decision needed |
| --- | --- | --- |
| Collect or share any covered data | Yes | Stable keys, discovery and routing information leave the device. |
| All collected data encrypted in transit | No, provisionally | Chat encryption protects content. The [LAN beacon](../../crates/mycel-link-iface/src/lib.rs) encodes a key and an optional name. Public reachability records are signed. Verify every relevant service path, DNS lookup and discovery path against Google’s definition before changing this answer. |
| Can a user request deletion of collected data | No, for now | Clearing device data and allowing records to expire do not provide a project handling process. Verify a private channel and publish deletion instructions before claiming one. |
| Creation of an app account | Open for owner review | There is no central signup. A locally generated identity can be backed up and linked across devices. Review that behavior against [Google’s definition of an app account](https://support.google.com/googleplay/android-developer/answer/13327111?hl=en). If in scope, add deletion inside the app and a functioning public web route for requests. Do not enter a placeholder URL. |
| Independent security validation or Families commitment | No claim | An independent assessment and target-audience review have not been established. |
| Privacy policy | Pending | Verify [app privacy](https://mycel-chat.com/app-privacy/) is public, current, accessible and linked in Settings. The website visitor notice covers a different scope. |

## Data types selected in the draft

All selected rows use **App functionality** for collection and sharing. No advertising, analytics, personalization, developer communications or account-management purposes are selected. The sharing decisions are deliberately conservative while operator roles, consent and actual retention are unverified. Over-reporting is also a review issue. Reconcile each row against the final build before uploading.

| Type | Collected | Shared | Ephemeral | Control | Evidence and review question |
| --- | --- | --- | --- | --- | --- |
| Personal info · Name | Yes | Yes, provisional | No | Optional for the proposed opt-in build | A display name can be advertised to nearby devices. Confirm it stays absent before consent, after disabling and after restart. If the only non-encrypted disclosure follows an explicit, expected action, reassess the sharing exception. Names exchanged solely in end-to-end encrypted messages require a separate analysis. |
| Personal info · User IDs | Yes | Yes, provisional | No | Required | A stable signing key can identify an identity across sessions and contacts. Confirm backup and linking semantics. If this is exclusively an installation identifier, retain the device row and remove duplicate classification. |
| Device or other IDs | Yes | Yes | No | Required | The [Android bridge](../../crates/mycel-native/src/android.rs) opens the node in internet mode by default. [Network services](../../crates/mycel-net/src/services.rs) use relay and lookup infrastructure. [Records](../../crates/mycel-net/src/mesh/directory.rs) can expose a public key, addresses and gateways to independently operated nodes. Check operator terms, IP processing and caches. |
| Contacts | Yes, provisional | Yes, provisional | No | Required, pending route review | Some relay paths reveal communicating endpoints and timing, which may expose the social graph. This does not imply Android address-book access. Verify how much a third party can associate, whether all users can avoid this transfer, and whether a provider exemption applies. Remove or narrow the row if evidence supports that. |

The [Play form guidance](https://support.google.com/googleplay/android-developer/answer/10787469?hl=en) distinguishes data kept on a device, end-to-end encrypted transfers, pseudonymous identifiers and transfers to third parties. Treat a stored reachability record as retained even if its TTL is short. Never infer that a relay is contractually processing data for Mycel just because it provides infrastructure.

## Unselected categories and conditions

- **Messages, files and documents, photos, videos, audio and other user content** are excluded only where processing is on-device or content is readable exclusively by intended participants. Verify key custody for groups, delivery devices, profile photos, calls, voice messages, forwarded attachments, backups and any reporting preview. Review any new support uploads separately. Confirm the app does not expose filenames, previews or other contents outside encryption.
- **Approximate and precise location** are unselected pending verification. The current APK declares fine location through API 30. [NearbyRadios](../../apps/android/app/src/main/java/com/atullal/mycel/nativeapp/NearbyRadios.java) asks on Android 10–11 for optional BLE. On API 31+ the [manifest](../../apps/android/app/src/main/AndroidManifest.xml) declares Bluetooth scan with neverForLocation. Verify no physical location is inferred or transmitted by the app or its providers, including through IP addresses. Resolve the mismatch with the no-location design before release.
- **Diagnostics, crash reports and app interactions** are unselected. The [diagnostic preview](../../apps/android/app/src/main/java/com/atullal/mycel/nativeapp/SupportDiagnostics.java) offers local copy. Check the merged app, native dependencies, logs and any notification reporting for automatic transmission or stored event histories. Revisit if wake times or support reports are logged.
- No structured phone number, email, address, financial, health, calendar, browsing, installed-app or advertising data flow was identified in this pass. Recheck all SDKs and third-party processors. A user intentionally sharing a file with another app needs the expected-action test.

## Changes that reopen the form

1. **Wake service or FCM enabled.** Review the [wake protocol](../../services/wake/README.md) and [Firebase’s disclosure information](https://firebase.google.com/docs/android/play-data-disclosure). In v1 the service receives approved sender keys, public device keys, tokens, IPs and timings. Review Contacts, Device IDs, User IDs, interaction data, provider terms and removal behavior. Recheck the seven-day renewal policy and logs independently. A Google-free client can still send wake requests if configured.
2. **Reporting and account deletion.** Document recipients, retention, deletion limits and the process for handling a request. Verify who can see a submission and what happens to attachments. A public GitHub ticket must never contain a private report.
3. **Final build review.** Record the signed AAB hash, resolved dependency list and merged permissions. Test first launch, Local only, discovery on/off, blocked and accepted contacts, calls, recovery and uninstall on controlled test devices. Compare each transfer with the web policy and disclosure decisions. Record the reviewer and approval date only after review.
