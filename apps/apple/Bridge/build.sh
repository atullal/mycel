#!/bin/bash
set -euo pipefail
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:$PATH"
cd "$SRCROOT/../.."
# Let cc-rs choose independent SDKs for host tools and target dependencies.
unset SDKROOT
# Some native dependencies deliberately ignore changes to deployment-target
# environment variables. Keep SDK-default CLI objects out of the app cache.
mac_min="${MACOSX_DEPLOYMENT_TARGET:-14.0}"
export IPHONEOS_DEPLOYMENT_TARGET="${IPHONEOS_DEPLOYMENT_TARGET:-17.0}"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}/apple-native/macos$mac_min-ios$IPHONEOS_DEPLOYMENT_TARGET"
# Host proc macros run on the build Mac. The Xcode 27 linker can emit
# unloadable host dylibs when Rust inherits a newer app target floor.
# Rust's default Mac floor is below ours; set the app C target independently.
unset MACOSX_DEPLOYMENT_TARGET
export CFLAGS_aarch64_apple_darwin="${CFLAGS_aarch64_apple_darwin:-} -target arm64-apple-macos$mac_min"
export CFLAGS_x86_64_apple_darwin="${CFLAGS_x86_64_apple_darwin:-} -target x86_64-apple-macos$mac_min"
mode=debug
flags=()
if [[ "$CONFIGURATION" == Release ]]; then
    mode=release
    flags+=(--release)
    # Cargo's Rust remapping does not cover __FILE__ in native dependencies
    # such as aws-lc-sys. Apple Clang accepts the same map for C and C++.
    export CFLAGS="${CFLAGS:+$CFLAGS }-ffile-prefix-map=$HOME=/home"
    export CXXFLAGS="${CXXFLAGS:+$CXXFLAGS }-ffile-prefix-map=$HOME=/home"
fi
libraries=()
for arch in $ARCHS; do
    case "$PLATFORM_NAME/$arch" in
        macosx/arm64) triple=aarch64-apple-darwin ;;
        macosx/x86_64) triple=x86_64-apple-darwin ;;
        iphoneos/arm64) triple=aarch64-apple-ios ;;
        iphonesimulator/arm64) triple=aarch64-apple-ios-sim ;;
        iphonesimulator/x86_64) triple=x86_64-apple-ios ;;
        *) echo "Unsupported platform $PLATFORM_NAME/$arch" >&2; exit 1 ;;
    esac
    cargo build --locked -p mycel-native --target "$triple" ${flags[@]+"${flags[@]}"}
    libraries+=("${CARGO_TARGET_DIR:-target}/$triple/$mode/libmycel_native.a")
done
out="$DERIVED_FILE_DIR/libmycel_native.a"
if [[ "${#libraries[@]}" == 1 ]]; then ln -sf "$(cd "$(dirname "${libraries[0]}")" && pwd)/libmycel_native.a" "$out"
else /usr/bin/lipo -create "${libraries[@]}" -output "$out"; fi
