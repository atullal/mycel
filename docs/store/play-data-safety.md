# Mycel · Google Play Data safety review

**Draft for review only. Do not import or submit yet.** The accompanying local file is named `Mycel Play Data safety - REVIEW ONLY.csv`. It uses the [sample CSV linked by Google](https://support.google.com/googleplay/android-developer/answer/10787469?hl=en) with all sample responses replaced. It has 763 response rows. Google’s downloadable template uses some older labels and omits newer account and deletion questions. Export a fresh form from the actual app before reconciling answers. Importing a CSV can overwrite console answers.

## Build and scope

The previously reviewed standard build uses package `com.atullal.mycel.nativeapp`, version 0.1.1, code 4, arm64, min SDK 26 and target SDK 36. The signed AAB has SHA-256 `a36bbf826c68698721989f7908cd17f2baba31bedcaef72ee49a7c01c868c222`. The Android 16 emulator showed nearby name sharing off on a new profile and after a beta upgrade. Changing the switch persisted across relaunches. Earlier releases can still share a name automatically.

The [Gradle configuration](../../apps/android/app/build.gradle), release dependency tree and generated BuildConfig showed ZXing, AndroidX, no Firebase dependency and an empty wake endpoint. The [standard wake implementation](../../apps/android/app/src/local/java/com/atullal/mycel/nativeapp/WakeDelivery.java) cannot receive provider wakes. Confirm the exact artifacts across regions and active tracks. Google uses a package-wide disclosure. Reconcile any wake-enabled build, SDK changes and the new share and calling paths first.

**Help deliver messages for others** is on by default when this profile has no saved choice. Users can turn it off under Settings → Delivery to clear held bundles. A carrier can see sender and recipient identifiers, timing and a size bucket. It holds sealed messages for up to seven days. Review this path when assessing identifiers, contacts and retention. Nearby name sharing remains off by default.

**Message yourself** stores private notes in the current profile. Encrypted profile backups can contain those notes. Group-only links in the public 0.1.1 downloads keep notes separate.

**Reassess before distributing history sharing.** The newer native code lets two devices approve copying past and future chat text, names, timestamps, personal notes and attachment labels. Either device can queue text for the original device to send. Unlinking stops future transfers but cannot recall copies already saved elsewhere. Review the [link permissions](../TRUST.md#linking-revocation-and-recovery), disclosure worksheet, privacy notice and final signed bundle together before submission. The earlier bundle digest and CSV do not verify these changes.

## Nearby session and sharing controls

- The [new manifest](../../apps/android/app/src/main/AndroidManifest.xml) adds `FOREGROUND_SERVICE_CONNECTED_DEVICE`. The user starts a 15-minute Bluetooth session explicitly. The ongoing notification lets them end it early. The feature keeps nearby connections available while the app is in the background. Without it, the user may have to reopen Mycel to complete a transfer.
- Check the current [Android service requirements](https://developer.android.com/develop/background-work/services/fgs/service-types#connected-device) and [Play Console declaration](https://support.google.com/googleplay/android-developer/answer/13392821?hl=en). Record the user starting a session and actually exchanging data with another physical device. Show the notification and Stop action. Verify the declared use case on the shipping build before submission.
- Confirm that scan results are used only for connectivity and review opt-out behavior for live forwarding, file caching and message custody separately. Repeat retention and sharing reviews for signed group codes, peer address hints, local erasure and file caching. Local erasure does not invalidate other people's copies or exported backups.

## Evidence from the signed Android bundle

The base module manifest of the AAB identified above declares 23 permissions, including the app’s private receiver permission. Camera and microphone hardware are optional. Android backup is disabled. Both cloud backup and device transfer explicitly exclude all nine app storage domains under [Android’s extraction rules](https://developer.android.com/identity/data/autobackup). User-exported backups remain separate. The package declares Bluetooth scan with the never-for-location flag and limits fine location to API 30 and below. No Android address-book permission, advertising ID permission or Firebase component appeared in the merged manifest. These checks establish what the package declares. They do not prove what native code or network operators transmit or retain.

Compared with the earlier 14-permission beta, the integrated bundle adds `FOREGROUND_SERVICE`, `FOREGROUND_SERVICE_PHONE_CALL`, `FOREGROUND_SERVICE_CONNECTED_DEVICE`, `FOREGROUND_SERVICE_CAMERA`, `FOREGROUND_SERVICE_MICROPHONE`, `MANAGE_OWN_CALLS`, `USE_FULL_SCREEN_INTENT`, `VIBRATE` and `WAKE_LOCK`. The bundletool manifest dump confirms an internal call service, internal call and message action receivers, a private camera FileProvider and a share activity. All 271 signed bundle entries verified. Installing the four device splits over the beta preserved the profile name and public identity after restart.

Before submission, repeat the manifest check against the exact uploaded build. Verify the full-screen calling flow and foreground camera and microphone use on devices. Review the system share flow, including file retention when the user cancels. The alternate FCM variant was compile-tested with placeholder values only and is excluded from this candidate.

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
| Personal info · Name | Yes | Yes, provisional | No | Optional in 0.1.1 | A display name can be advertised to nearby devices. Confirm it stays absent before consent, after disabling and after restart. If the only non-encrypted disclosure follows an explicit, expected action, reassess the sharing exception. Names exchanged solely in end-to-end encrypted messages require a separate analysis. |
| Personal info · User IDs | Yes | Yes, provisional | No | Required | A stable signing key can identify an identity across sessions and contacts. Confirm backup and linking semantics. If this is exclusively an installation identifier, retain the device row and remove duplicate classification. |
| Device or other IDs | Yes | Yes | No | Required | On first run, [network setup](../../apps/android/app/src/main/java/com/atullal/mycel/nativeapp/FirstConnection.java) lets the user choose Local only or Any network before the node starts. [Network services](../../crates/mycel-net/src/services.rs) use relay and lookup infrastructure. [Records](../../crates/mycel-net/src/mesh/directory.rs) can expose a public key, addresses and gateways to independently operated nodes. Check operator terms, IP processing and caches. |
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
