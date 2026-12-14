#!/usr/bin/env bash
# Assemble the native GTK client from the supplied Rust library or a clean release build.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
source "$root/scripts/remap-paths.sh"
cd "$root"
out=${1:-"$root/dist-release/native"}
version=${MYCEL_NATIVE_VERSION:-$(<apps/linux/VERSION)}
dpkg --validate-version "$version"
arch=$(dpkg --print-architecture)
lib=${MYCEL_NATIVE_LIB:-}
if [[ -z "$lib" ]]; then
    cargo build --locked --release -p mycel-native
    lib="$(cd "${CARGO_TARGET_DIR:-target}" && pwd)/release/libmycel_native.so"
fi
lib=$(realpath "$lib")
mkdir -p "$out"
stage=$(mktemp -d)
output_stage=$(mktemp -d "$out/.mycel-package-XXXXXXXX")
trap 'rm -rf "$stage" "$output_stage"' EXIT
make -C apps/linux install-files PREFIX=/usr DESTDIR="$stage" NATIVE_LIBRARY="$lib" VERSION="$version"
# A supplied cross-build must match the package host's native ELF ABI.
elf_format() {
    LC_ALL=C objdump -f "$1" | awk '/file format/ { print $NF }'
}
if [[ "$(elf_format "$stage/usr/lib/mycel/libmycel_native.so")" != "$(elf_format /bin/sh)" ]]; then
    echo "The native library does not match the Debian host architecture ($arch)." >&2
    exit 1
fi
mkdir "$stage/DEBIAN"
# The installed .so determines the minimum libc and ALSA ABI needed on this distribution.
mkdir -p "$stage/debian"
cat > "$stage/debian/control" <<'CONTROL'
Source: mycel-native
Section: net
Priority: optional
Maintainer: Mycel <maintainers@users.noreply.github.com>

Package: mycel-native
Architecture: any
Description: Native Mycel messenger
CONTROL
depends=$(cd "$stage" && dpkg-shlibdeps -O -eusr/lib/mycel/libmycel_native.so | sed 's/^shlibs:Depends=//')
rm -r "$stage/debian"
strip --strip-unneeded "$stage/usr/lib/mycel/libmycel_native.so"
cat > "$stage/DEBIAN/control" <<CONTROL
Package: mycel-native
Version: $version
Architecture: $arch
Maintainer: Mycel <maintainers@users.noreply.github.com>
Section: net
Priority: optional
Depends: $depends, python3, python3-gi, gir1.2-gtk-4.0 (>= 4.14), gir1.2-gdkpixbuf-2.0, librsvg2-common, qrencode, zbar-tools, gir1.2-gstreamer-1.0, gir1.2-gst-plugins-base-1.0, gstreamer1.0-plugins-good, gstreamer1.0-plugins-bad, gstreamer1.0-plugins-ugly, gstreamer1.0-libav
Recommends: libsecret-tools
Description: Mycel native GTK messenger
 Encrypted messaging, nearby delivery and native calls.
CONTROL
filename="mycel-native_${version}_${arch}.deb"
package="$output_stage/$filename"
dpkg-deb --root-owner-group --build "$stage" "$package"
if [[ -n "${MYCEL_LINUX_SIGNING_FINGERPRINT:-}" ]]; then
    if [[ ! "$MYCEL_LINUX_SIGNING_FINGERPRINT" =~ ^([[:xdigit:]]{40}|[[:xdigit:]]{64})$ ]]; then
        echo "Set MYCEL_LINUX_SIGNING_FINGERPRINT to the full release key fingerprint." >&2
        exit 1
    fi
    gpg --batch --yes --local-user "$MYCEL_LINUX_SIGNING_FINGERPRINT" --armor --detach-sign "$package"
    gpg --batch --verify "$package.asc" "$package"
fi
# Publish only after packaging and optional signature verification succeed.
if [[ -f "$package.asc" ]]; then
    mv -f "$package.asc" "$out/$filename.asc"
else
    rm -f "$out/$filename.asc"
fi
mv -f "$package" "$out/$filename"
