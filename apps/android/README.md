# Native Android app

Mycel builds a native Java client with a Rust node for arm64 Android phones and tablets running Android 8.0 or later. The standard APK includes the invite scanner and native calls. Firebase is an optional build dependency.

## Build and test

Use Java 17, Android SDK 36, Android NDK 26.3 or newer, the Rust `aarch64-linux-android` target, and `cargo-ndk`. Set `ANDROID_HOME` and `ANDROID_NDK_HOME` to the installed SDK and NDK. Run these commands from the repository root.

```sh
apps/host/src-tauri/gen/android/gradlew -p apps/android :app:assembleDebug :app:testDebugUnitTest
apps/host/src-tauri/gen/android/gradlew -p apps/android :app:assembleDebugAndroidTest
adb -s "$ANDROID_SERIAL" install -r apps/android/app/build/outputs/apk/debug/app-debug.apk
adb -s "$ANDROID_SERIAL" install -r apps/android/app/build/outputs/apk/androidTest/debug/app-debug-androidTest.apk
adb -s "$ANDROID_SERIAL" shell am instrument -w com.atullal.mycel.nativeapp.test/androidx.test.runner.AndroidJUnitRunner
```

The instrumentation suite uses a disposable AndroidKeyStore alias and test photos in app-private storage. It checks authenticated decryption, immutable identities, failure after tampering or key loss, image orientation and removal of location metadata. The local unit suite exercises the H.264 wire format used by the camera and decoder.

## Release signing and links

Set `MYCEL_ANDROID_KEYSTORE`, `MYCEL_ANDROID_STORE_PASSWORD`, `MYCEL_ANDROID_KEY_ALIAS` and `MYCEL_ANDROID_KEY_PASSWORD` in the release environment. Supply the next store version code with `-PmycelVersionCode`.

```sh
apps/host/src-tauri/gen/android/gradlew -p apps/android -PmycelVersionCode="$MYCEL_VERSION_CODE" :app:assembleRelease :app:bundleRelease
```

Gradle places the artifacts in `apps/android/app/build/outputs/apk/release/` and `apps/android/app/build/outputs/bundle/release/`. The verified HTTPS invite host is `atullal.xyz`, the package name is `com.atullal.mycel.nativeapp`, and the invite path is `/mycel/invite/`. Publish the Android App Links association at `https://atullal.xyz/.well-known/assetlinks.json` with the SHA-256 fingerprint of the installed distribution signing certificate. Google Play App Signing uses its app signing certificate for devices installed from Play. Custom `mycel://invite` and `mycel-native://invite` links and QR codes work independently.

## Optional wake service

Set the Gradle property `mycelWakeEndpoint` to the origin of a configured HTTPS Mycel wake broker to offer sender-only wake support in a standard build. To receive Firebase data signals, also set `mycelFcm=true`, `mycelFirebaseAppId`, `mycelFirebaseApiKey`, `mycelFirebaseProjectId` and `mycelFirebaseSenderId` from the operator's Firebase Android app. Broker provider credentials belong on the broker.

A person enables background wakeups in My profile. The broker learns the device push token, public device ID, authorized peers and wake times. The app confirms registration challenges and fetches messages through its authenticated Mycel node. Notification text is generated locally. Android force-stop, notification permissions, Doze and device vendor power restrictions affect background delivery. Validate the configured service on a signed physical-device build with the app foregrounded, backgrounded, locked, offline and restored to connectivity.
