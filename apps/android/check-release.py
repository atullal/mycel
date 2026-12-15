"""Validate the shipped Android payloads, including merged dependency manifests."""
import argparse
import os
from pathlib import Path
import struct
import subprocess
import xml.etree.ElementTree as ET
from zipfile import ZipFile

PACKAGE = "com.atullal.mycel.nativeapp"
ANDROID = "{http://schemas.android.com/apk/res/android}"
SOURCE = Path(__file__).parent / "app/src/main/AndroidManifest.xml"


def require(valid, message):
    if not valid:
        raise ValueError(message)


def check_exclusions():
    rules = ET.parse(SOURCE.parent / "res/xml/data_extraction_rules.xml").getroot()
    domains = {"root", "file", "database", "sharedpref", "external",
               "device_root", "device_file", "device_database", "device_sharedpref"}
    require(rules.tag == "data-extraction-rules" and len(rules) == 2
            and {s.tag for s in rules} == {"cloud-backup", "device-transfer"}, "Missing backup scope")
    for scope in rules:
        excluded = {r.get("domain") for r in scope if r.tag == "exclude" and r.get("path") == "."}
        require(len(scope) == len(domains) and excluded == domains, f"Incomplete {scope.tag} exclusions")


def check_manifest(xml, version, code, standard, *, bundle=False):
    root = ET.fromstring(xml)
    require(root.get("package") == PACKAGE, "Wrong application ID")
    require(root.get(ANDROID + "versionName") == version, "Wrong release version")
    require(root.get(ANDROID + "versionCode") == code, "Wrong build number")
    sdk = root.find("uses-sdk")
    require(sdk is not None and sdk.get(ANDROID + "targetSdkVersion") == "36"
            and sdk.get(ANDROID + "minSdkVersion") == "26", "Unexpected Android SDK range")
    app = root.find("application")
    require(app is not None and app.get(ANDROID + "allowBackup") == "false", "Android backup enabled")
    require(app.get(ANDROID + "fullBackupContent") == "false", "Legacy backup enabled")
    extraction = app.get(ANDROID + "dataExtractionRules", "")
    # apkanalyzer reports a numeric resource reference. Bundletool resolves the resource name.
    require(extraction == "@xml/data_extraction_rules" or (not bundle and extraction.startswith("@ref/0x")),
            "Missing or unexpected data extraction policy")
    for key in ("debuggable", "testOnly", "usesCleartextTraffic"):
        require(app.get(ANDROID + key, "false") == "false", f"Unexpected {key}")
    if standard:
        declared = {p.get(ANDROID + "name") for p in ET.parse(SOURCE).findall("uses-permission")}
        declared.add(PACKAGE + ".DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION")
        merged = {p.get(ANDROID + "name") for p in root if p.tag.startswith("uses-permission")}
        require(merged == declared, f"Unreviewed permission differences {merged ^ declared}")
        require(b"com.google.firebase" not in xml, "Firebase in standard release")
        public = {(c.tag, c.get(ANDROID + "name"), c.get(ANDROID + "permission")) for c in app
                  if c.get(ANDROID + "exported") == "true"}
        require(public == {
            ("activity", PACKAGE + ".ChatsActivity", None),
            ("activity", PACKAGE + ".ShareActivity", None),
            ("receiver", "androidx.profileinstaller.ProfileInstallReceiver", "android.permission.DUMP"),
        }, "Unreviewed exported components")
    services = {s.get(ANDROID + "name"): s for s in app.findall("service")}
    for suffix, mask in (("NearbySession", 0x10), ("CallService", 0xC4)):
        service = services[PACKAGE + "." + suffix]
        require(service.get(ANDROID + "exported") == "false", f"Exposed {suffix}")
        require(int(service.get(ANDROID + "foregroundServiceType", "0"), 0) == mask, f"Wrong {suffix} type")
    require(services[PACKAGE + ".NearbySession"].get(ANDROID + "stopWithTask") == "true",
            "Nearby session must stop when dismissed")


def check_elf(data):
    require(data[:6] == b"\x7fELF\x02\x01" and struct.unpack_from("<H", data, 18)[0] == 183,
            "Expected an arm64 library")
    offset, = struct.unpack_from("<Q", data, 32)
    size, count = struct.unpack_from("<HH", data, 54)
    loads = 0
    for index in range(count):
        kind, _, start, address, _, _, _, alignment = struct.unpack_from("<IIQQQQQQ", data, offset + index * size)
        if kind == 1:
            require(alignment >= 16384 and (start - address) % 16384 == 0, "Incompatible 16 KiB ELF segment")
            loads += 1
    require(loads > 0, "No loadable native code")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("apk")
    parser.add_argument("aab")
    parser.add_argument("code")
    parser.add_argument("--version", default="0.1.1")
    parser.add_argument("--fcm", action="store_true")
    parser.add_argument("--bundletool", type=Path)
    args = parser.parse_args()
    check_exclusions()
    analyzer = Path(os.environ["ANDROID_HOME"]) / "cmdline-tools/latest/bin/apkanalyzer"
    xml = subprocess.check_output([analyzer, "manifest", "print", args.apk])
    check_manifest(xml, args.version, args.code, not args.fcm)
    with ZipFile(args.apk) as apk, ZipFile(args.aab) as aab:
        dex = {name for name in apk.namelist() if name.endswith(".dex")}
        require(dex and dex == {name.removeprefix("base/dex/") for name in aab.namelist() if name.endswith(".dex")},
                "Different Android code sets")
        for name in dex:
            require(apk.read(name) == aab.read("base/dex/" + name), f"Different {name}")
        lib = "lib/arm64-v8a/libmycel_native.so"
        require({f for f in apk.namelist() if f.endswith(".so")} == {lib}
                and {f for f in aab.namelist() if f.endswith(".so")} == {"base/" + lib},
                "Unexpected native libraries")
        native = apk.read(lib)
        require(native == aab.read("base/" + lib), "Different native code")
        check_elf(native)
        for root in (Path.home(), Path(__file__).resolve().parents[2]):
            require(bytes(root) + b"/" not in native, "Build machine path found in the native library")
    if args.bundletool:
        tool = ["java", "-jar", args.bundletool]
        subprocess.run([*tool, "validate", "--bundle", args.aab], check=True, stdout=subprocess.DEVNULL)
        xml = subprocess.check_output([*tool, "dump", "manifest", "--bundle", args.aab])
        check_manifest(xml, args.version, args.code, not args.fcm, bundle=True)
    print(f"Verified Android {args.version} ({args.code}), matching bytecode and 16 KiB aligned native code")


if __name__ == "__main__":
    main()
