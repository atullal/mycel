#!/usr/bin/env bash
# Build an architecture-specific Fedora RPM without installing anything.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
# shellcheck source=scripts/remap-paths.sh
source "$root/scripts/remap-paths.sh"
cd "$root"
out=${1:-"$root/dist-release/native"}
version=${MYCEL_NATIVE_VERSION:-$(<apps/linux/VERSION)}
if [[ ! "$version" =~ ^[0-9]+(\.[0-9]+)*$ ]]; then
    echo "Set MYCEL_NATIVE_VERSION to a numeric version such as 0.1.1." >&2
    exit 1
fi
if [[ -n "${MYCEL_LINUX_SIGNING_FINGERPRINT:-}" ]]; then
    if [[ ! "$MYCEL_LINUX_SIGNING_FINGERPRINT" =~ ^([[:xdigit:]]{40}|[[:xdigit:]]{64})$ ]]; then
        echo "Set MYCEL_LINUX_SIGNING_FINGERPRINT to the full release key fingerprint." >&2
        exit 1
    fi
    command -v rpmsign >/dev/null || { echo "Install rpm-sign to sign packages." >&2; exit 1; }
fi
lib=${MYCEL_NATIVE_LIB:-}
if [[ -z "$lib" ]]; then
    cargo build --locked --release -p mycel-native
    lib="$(cd "${CARGO_TARGET_DIR:-target}" && pwd)/release/libmycel_native.so"
fi
lib=$(realpath "$lib")
elf_format() {
    LC_ALL=C objdump -f "$1" | awk '/file format/ { print $NF }'
}
format=$(elf_format "$lib")
if [[ -z "$format" || "$format" != "$(elf_format /bin/sh)" ]]; then
    echo "The native library does not match the Fedora host architecture." >&2
    exit 1
fi
# A matching architecture alone also accepts unrelated shared libraries.
exports=$(LC_ALL=C objdump -T "$lib" | awk '!/\*UND\*/ { print $NF }')
for entry in open open_with_mode call revision video_next video_free video_push free close; do
    if ! grep -Fxq "mycel_native_$entry" <<< "$exports"; then
        echo "The GTK library is missing mycel_native_$entry." >&2
        exit 1
    fi
done
mkdir -p "$out"
work=$(mktemp -d)
stage=$(mktemp -d "$out/.mycel-rpm-XXXXXXXX")
trap 'rm -rf "$work" "$stage"' EXIT
payload="$work/SOURCES/root"
make -C apps/linux install-files PREFIX=/usr DESTDIR="$payload" NATIVE_LIBRARY="$lib" VERSION="$version"
install -Dm644 -t "$payload/usr/share/licenses/mycel-native" LICENSE-MIT LICENSE-APACHE \
    THIRD_PARTY_NOTICES.md design/fonts/inter/OFL.txt
desktop-file-validate "$payload/usr/share/applications/com.atullal.mycel.nativeapp.desktop"
appstreamcli validate --no-net "$payload/usr/share/metainfo/com.atullal.mycel.nativeapp.metainfo.xml"
rpmbuild -bb --define "_topdir $work" --define "_tmppath $work" \
    --define "_buildhost reproducible" --define "mycel_version $version" apps/linux/mycel-native.spec
packages=("$work"/RPMS/*/mycel-native-*.rpm)
[[ ${#packages[@]} -eq 1 && -f "${packages[0]}" ]]
filename=$(basename "${packages[0]}")
package="$stage/$filename"
mv "${packages[0]}" "$package"
rpmkeys --checksig --nosignature "$package"
if [[ -n "${MYCEL_LINUX_SIGNING_FINGERPRINT:-}" ]]; then
    rpmsign --define "_openpgp_sign_id $MYCEL_LINUX_SIGNING_FINGERPRINT" --addsign "$package"
    # Fedora's default digest-only policy also accepts unsigned packages.
    rpmkeys --define '_pkgverify_level all' --checksig "$package"
fi
mv -f "$package" "$out/$filename"
