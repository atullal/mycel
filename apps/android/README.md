# Native Android app

Mycel builds a native Java client with a Rust node for arm64 Android phones and tablets running Android 8.0 or later. The standard APK includes the invite scanner and native calls. Firebase is an optional build dependency.

## Build and test

Use Java 17, Android SDK 36, Android NDK 26.3 or newer, the Rust `aarch64-linux-android` target, and `cargo-ndk`. Set `ANDROID_HOME` and `ANDROID_NDK_HOME` to the installed SDK and NDK. Run these commands from the repository root. Set `ANDROID_SERIAL` to a disposable arm64 emulator or test phone. The debug APK uses the same package ID as the release. Keep the release installed on your personal device.

```sh
apps/host/src-tauri/gen/android/gradlew -p apps/android :app:assembleDebug :app:testDebugUnitTest
apps/host/src-tauri/gen/android/gradlew -p apps/android :app:assembleDebugAndroidTest
adb -s "$ANDROID_SERIAL" install -r -t apps/android/app/build/outputs/apk/debug/app-debug.apk
adb -s "$ANDROID_SERIAL" install -r -t apps/android/app/build/outputs/apk/androidTest/debug/app-debug-androidTest.apk
adb -s "$ANDROID_SERIAL" shell am instrument -w com.atullal.mycel.nativeapp.test/androidx.test.runner.AndroidJUnitRunner
```

The instrumentation suite uses temporary AndroidKeyStore aliases and test photos in app-private storage. The native lifecycle test opens a separate local-only profile. It checks that a damaged vault record fails to open and that restoring the record preserves the profile across three restarts. It also checks Bluetooth driver cleanup and Unicode text. These tests exercise the Android bridge without requiring a live radio.

The storage suite uses a separate key. It checks authenticated decryption, immutable identities, failure after tampering or key loss, image orientation and removal of location metadata. The local unit suite exercises first-run network gating, group code routing and the H.264 wire format used by the camera and decoder.

## Release signing and links

Set `MYCEL_ANDROID_KEYSTORE`, `MYCEL_ANDROID_STORE_PASSWORD`, `MYCEL_ANDROID_KEY_ALIAS` and `MYCEL_ANDROID_KEY_PASSWORD` in the release environment. Set `MYCEL_ANDROID_VERSION_CODE` to a new build number, at least 4 for 0.1.1. Install the Android command-line tools under `cmdline-tools/latest`. Set `MYCEL_BUNDLETOOL_JAR` to a trusted local bundletool JAR to also validate the bundle and inspect its merged manifest.

```sh
scripts/package-native-android.sh
```

The script verifies the direct-release certificate, payload signatures, SDK range, app ID, version, service permissions, native code alignment and matching bytecode. Standard builds also check exported components and merged permission changes. The output directory defaults to `dist-release/native`.

Gradle places the artifacts in `apps/android/app/build/outputs/apk/release/` and `apps/android/app/build/outputs/bundle/release/`. The verified HTTPS invite host is `mycel-chat.com`, the package name is `com.atullal.mycel.nativeapp`, and the invite path is `/invite/`. Pasting a legacy invitation directly into the app still works. Publish the Android App Links association at `https://mycel-chat.com/.well-known/assetlinks.json` with the SHA-256 fingerprint of the installed distribution signing certificate. Google Play App Signing uses its app signing certificate for devices installed from Play. Custom `mycel://invite` and `mycel-native://invite` links and QR codes work independently.

## Nearby sessions and network checks

New profiles choose Local only or Any network before the node starts. Existing and recovered profiles keep their saved network choice. Before release, verify on a fresh phone that Local only makes no external discovery or wake requests. Repeat after relaunch and restore. Check that changing mode in Settings requires restarting Mycel and that the app shows the current mode under Connections.

On Android 12 and later, enable Nearby Bluetooth and allow Bluetooth and notification permissions. In Settings, choose Nearby session and then Start for 15 minutes. This starts a dedicated [connected-device foreground service](https://developer.android.com/develop/background-work/services/fgs/service-types#connected-device) with an ongoing notification. Android 14 and later require `FOREGROUND_SERVICE_CONNECTED_DEVICE`. Mycel holds a bounded partial wake lock while exchanging nearby traffic. The session preserves the separate choices for carrying encrypted messages, forwarding live traffic, caching file pieces and sharing a name.

The session ends after 15 minutes or when the user stops it in Mycel or the notification, disables Bluetooth, dismisses the task or loses permission. It never starts on boot. Android or the device manufacturer can interrupt it. With no session, Bluetooth discovery pauses shortly after the last Mycel screen leaves the foreground.

Test on physical phones with internet disabled. Have A hand a message to B, lock B, take A out of range, and bring C nearby. Check delivery to C, then return the signed receipt to A. Repeat with sessions off, stopped and expired. Record battery use, time to delivery, duplicate counts and any missed handoffs for each device and OS. Confirm revoking access stops radio work, the notification and the wake lock. An emulator verifies service lifecycle and UI only.

## Local erasure

On a disposable profile only, choose Settings → Erase this device. Check a wrong confirmation leaves data intact. With the correct confirmation, Mycel asks the wake broker to deregister when reachable, then asks [Android to clear its app data](https://developer.android.com/reference/android/app/ActivityManager#clearApplicationUserData()). Verify the first-run gate on reopening. This clears local profiles and settings, including previous restores. Exported backups, external files, linked devices and messages already sent remain. An unreachable broker registration may persist until it expires.

## Optional wake service

Set the Gradle property `mycelWakeEndpoint` to the origin of a configured HTTPS Mycel wake broker to offer sender-only wake support in a standard build. To receive Firebase data signals, also set `mycelFcm=true`, `mycelFirebaseAppId`, `mycelFirebaseApiKey`, `mycelFirebaseProjectId` and `mycelFirebaseSenderId` from the operator's Firebase Android app. Broker provider credentials belong on the broker.

A person enables background wakeups in Settings under Delivery on Any network. The broker learns the device push token, public device ID, authorized peers and wake times. The app confirms registration challenges and fetches messages through its authenticated Mycel node. Notification text is generated locally. Android force-stop, notification permissions, Doze and device vendor power restrictions affect background delivery. Validate the configured service on a signed physical-device build with the app foregrounded, backgrounded, locked, offline and restored to connectivity.
