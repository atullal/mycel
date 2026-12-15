# Native Mycel clients

The SwiftUI, Android Views and GTK 4 clients run the same Rust node. Each installation has its own identity and message store. The Apple Watch companion reads recent conversations from its paired iPhone and queues replies when the phone is unreachable. The original client remains available for existing installations.

## Build and install

| Platform | Development build | Distribution build |
| --- | --- | --- |
| iPhone, iPad and Apple Watch | Open `apps/apple/Mycel.xcodeproj` in Xcode and select MycelMobile. This universal iOS app embeds MycelWatch. Minimum versions are iOS 17 and watchOS 10. | Run `scripts/package-native-apple.sh ios`. Set `MYCEL_EXPORT_OPTIONS` to a provisioning/export plist for a signed export. |
| Mac | Select MycelMac in the same project. The minimum version is macOS 14. | Run `scripts/package-native-apple.sh mac`. Set `MYCEL_EXPORT_OPTIONS` for signing and `MYCEL_NOTARY_PROFILE` to produce and staple a notarized DMG. A build using the Data Protection Keychain also needs the matching signing group and provisioning profile. |
| Android | Install JDK 17+, Android SDK 36, the NDK and cargo-ndk. Set `ANDROID_HOME` and `ANDROID_NDK_HOME`. Run `apps/host/src-tauri/gen/android/gradlew -p apps/android assembleDebug`, then install `apps/android/app/build/outputs/apk/debug/app-debug.apk`. This build targets arm64, Android 8 or later. | `scripts/package-native-android.sh` reads the release key, alias, passwords and version code from the environment. It verifies the signed APK, its 16 KiB ZIP alignment and the app bundle. |
| Linux | Install the Rust node's build dependencies, Python 3, PyGObject and GTK 4. Run `make -C apps/linux install` and open Mycel from the application menu. QR scanning uses zbar. Capture, playback and video calls use GStreamer. | On a Debian-family build host, run `scripts/package-native-linux.sh`. Set `MYCEL_LINUX_SIGNING_FINGERPRINT` to the full distribution key fingerprint to create and verify a detached signature. The resulting `.deb` declares its shared library, media and QR dependencies. Linux key protection uses Secret Service through `secret-tool`. |

### Verifying signed candidates

Use a fresh `MYCEL_NATIVE_OUTPUT` folder for each candidate. Keep signing secrets outside the source tree.

- For local Apple tests, set the export options destination to `export`. The packaging script verifies the archive, then checks the locally exported product again after Xcode signs it. A standard phone export must have the Mycel Universal Links entitlement. Wake-enabled builds must have matching push and app environments. Mac Developer ID exports need a timestamp, hardened runtime and both media entitlements.
- For automatic provisioning on a signed iOS archive, sign in to the intended team in Xcode. Set `MYCEL_ALLOW_PROVISIONING_UPDATES=1` with `MYCEL_EXPORT_OPTIONS` pointing to an automatic signing plist. Xcode may update the team’s profiles. For local verification use method `app-store-connect`, destination `export` and `manageAppVersionAndBuildNumber` set to false. Check the exported IPA before uploading. Keep credentials and signing files outside the repository.
- For a registered-device test using a wildcard profile, set `MYCEL_DEVICE_TEST=1` with iOS development export options (method `debugging`). Leave the wake endpoint and custom push entitlements unset. The build omits Universal Links and remote notifications. Unset the switch for all other builds. This path rejects upload destinations. It cannot validate TestFlight or any extension requiring an explicit App ID.
- For Android, the direct release signing path checks the APK certificate and ZIP alignment, then verifies each AAB payload with the same signer. Use the Play Console app signing certificate to check upgrades installed from Play. A separate Play upload key must never sign a replacement direct APK.
- For Linux, the native workflow checks the desktop entry, AppStream metadata and font files in the extracted Debian package. It runs the [GTK visual checks](../docs/store/screenshots.md#visual-review) at normal and enlarged text sizes, including right-to-left profile alignment. Test upgrades and startup on Ubuntu separately.
- On Fedora, build an RPM with `scripts/package-native-rpm.sh`. Install the Rust build dependencies, `rpm-build`, `binutils`, `gettext`, `appstream` and `desktop-file-utils` first. The script validates the desktop entry and AppStream metadata and checks the package digest. For a signed build, install `rpm-sign` and set `MYCEL_LINUX_SIGNING_FINGERPRINT` to the full release key fingerprint. Verification requires the corresponding public key in the RPM keyring.
- Run `python3 apps/linux/test_video_codecs.py` on a machine with the GTK app dependencies. It passes synthetic frames through the video pipeline without using a camera. Fedora 44 can use the OpenH264 GStreamer plugin when x264 or the libav H.264 decoder is unavailable.

See the [listing fields](../docs/store/listings.md), [capture plan](../docs/store/screenshots.md) and [Play review worksheet](../docs/store/play-data-safety.md).

Install the Rust targets for the destination, including `aarch64-apple-ios` for iPhone and iPad, `aarch64-apple-ios-sim` for an Apple silicon simulator, `aarch64-apple-darwin` for Apple silicon Mac, `x86_64-apple-darwin` for Intel Mac and `aarch64-linux-android` for Android. Regenerate the Xcode project after changing its structure with `xcodegen generate --spec apps/apple/project.yml`.

## Invites, notifications and offline delivery

Add a contact offers a QR code, a copyable Mycel code, code entry and a signed HTTPS link. The compact code lets you save an offline contact and authenticate their signed card once you connect. The app also reads older signed cards and invites. The browser landing page opens `mycel-native://invite` and offers the original `mycel://` handler for people using the earlier client.

Build the website with `node site/build.mjs`. The [site guide](../site/README.md) covers the default Apple project identifier and direct APK certificate, additional store certificates and private reporting contacts. The site is served at the root of `mycel-chat.com`, so the generated association files land at `/.well-known/` and the landing page at `/invite/`, where the apps' invite links point. People with older links can still paste them directly into Mycel. `MYCEL_IOS_INSTALL_URL` sets the published Apple install destination. QR and pasted codes work independently of this setup.

An optional [wake service](../services/wake/README.md) uses APNs, PushKit or FCM to prompt a consenting mobile installation to sync. The Apple mobile entitlement file, provisioning profile, APNs environment and wake endpoint must agree. The standard Android build has no Firebase dependency. Enable the optional Firebase variant and its matching public project configuration to receive FCM wakes.

Choose **New chat → Message yourself** to save notes, links and files in this profile. Opening it again returns to the same conversation. A linked device keeps its own private notes.

Under **Linked devices**, two devices with existing profiles can link without replacing either identity. Choose groups you administer to share their available history. Original direct chats remain separate. To continue a direct conversation across devices, both people must approve a new shared chat for future messages.

An optional [keeper](../services/keeper/README.md) can keep encrypted chat history available while senders are offline. By default, devices can carry encrypted messages for others between encounters. Turn off **Help deliver messages for others** in Settings → Delivery to stop carrying them. The UI shows Delivered after receiving evidence from the recipient. Delivery time depends on the devices meeting or reaching a peer holding the message.

## Recovery and additional devices

Export the encrypted profile backup and store the recovery key separately. A replacement can restore an identity, conversation history and included attachments. Legacy import reads a closed, supported file-key profile into a new native location. The updated original client also offers **Profile → Move to native Mycel → Export encrypted backup**. It uses the live identity, including a key unlocked by that client’s original signing identity. Save the backup and recovery key separately, close the original client, then restore in the native app. This path requires an update of the original signed app when the original key lives in its private keychain. A linked installation keeps its own key. Selected groups can authorize it directly. Both people must approve a shared private conversation that begins at the time of approval. The original private history stays with its original participants.
