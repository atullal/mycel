"""Validate bundle metadata and signatures before and after local export."""

from pathlib import Path
import plistlib
import subprocess
import sys
import tempfile

BUNDLE = "com.atullal.mycel.native"
TEAM = "G2RU5ZQR8P"
INFO = Path(__file__).resolve().parents[1] / "Info"


def require(condition, message):
    if not condition:
        raise SystemExit(message)


def read(path):
    require(path.is_file(), f"Missing {path}")
    with path.open("rb") as stream:
        return plistlib.load(stream)


def check_manifest(directory, source):
    name = "PrivacyInfo.xcprivacy"
    expected = read(INFO / source / name)
    require(read(directory / name) == expected, f"Wrong manifest in {directory}")


def check_mac_signature(app):
    subprocess.run(["codesign", "--verify", "--strict", "--deep", app], check=True)
    details = subprocess.run(["codesign", "-dv", "--verbose=4", app],
                             check=True, capture_output=True, text=True)
    require("(runtime)" in details.stderr, "Mac hardened runtime is missing")
    data = subprocess.check_output(["codesign", "-d", "--xml", "--entitlements", "-", app])
    entitlements = plistlib.loads(data)
    for device in ["camera", "audio-input"]:
        require(entitlements.get("com.apple.security.device." + device) is True,
                f"Mac signature missing {device} entitlement")


def check_share_extension(platform, app, info, verify):
    mac = platform == "mac"
    contents = app / "Contents" if mac else app
    extension = contents / "PlugIns/MycelShare.appex"
    source = INFO / ("MycelMacShare.plist" if mac else "MycelShare.plist")
    if not (source.exists() or "MycelAppGroup" in info or extension.exists()):
        return  # Older builds ship without a share target.
    metadata = read((extension / "Contents" if mac else extension) / "Info.plist")
    require(metadata.get("CFBundleIdentifier") == BUNDLE + ".share",
            "Unexpected share extension identifier")
    for key in ("CFBundleVersion", "CFBundleShortVersionString", "MycelAppGroup"):
        require(info.get(key) and info[key] == metadata.get(key), f"Share extension {key} mismatch")
    require(metadata.get("NSExtension", {}).get("NSExtensionPointIdentifier")
            == "com.apple.share-services", "Invalid share extension point")
    if not verify:
        return
    group = (TEAM + "." if mac else "group.") + BUNDLE
    require(info["MycelAppGroup"] == group, "Unexpected signed app group")
    for bundle in (app, extension):
        entitlements = signature(bundle)
        require(group in entitlements.get("com.apple.security.application-groups", []),
                f"Missing shared container entitlement on {bundle}")
    if mac:
        details = subprocess.run(["codesign", "-dv", "--verbose=4", extension],
                                 check=True, capture_output=True, text=True)
        require("(runtime)" in details.stderr, "Mac share extension lacks hardened runtime")


def main():
    platform, archive, signing = sys.argv[1:]
    require(platform in ("mac", "ios") and signing in ("signed", "unsigned"),
            "Expected mac|ios <archive> signed|unsigned")
    app = Path(archive) / "Products/Applications/Mycel.app"
    check_bundle(platform, app, verify=signing == "signed")
    print(f"Checked {signing} {platform} archive resources and permission descriptions")


def check_bundle(platform, app, verify):
    contents = app / "Contents" if platform == "mac" else app
    check_manifest(contents / "Resources" if platform == "mac" else app, ".")
    info = read(contents / "Info.plist")
    check_share_extension(platform, app, info, verify)
    purposes = ["Camera", "BluetoothAlways", "Microphone", "LocalNetwork", "PhotoLibraryAdd"]
    if platform == "ios":
        watch = app / "Watch/MycelWatch.app"
        check_manifest(watch, "Watch")
        companion = read(watch / "Info.plist")
        require(companion["WKCompanionAppBundleIdentifier"] == info["CFBundleIdentifier"],
                "Watch bundle points to the wrong companion")
        for key in ["CFBundleVersion", "CFBundleShortVersionString"]:
            require(companion[key] == info[key], f"Watch {key} mismatch")
        if verify:
            for bundle in [watch, app]:
                subprocess.run(["codesign", "--verify", "--strict", bundle], check=True)
    elif verify:
        check_mac_signature(app)
    # macOS and both iOS variants share the same five permission prompts.
    # Compare the built product, including any alternate INFOPLIST_FILE.
    standard = read(INFO / "MycelMobile.plist")
    for purpose in purposes:
        key = f"NS{purpose}UsageDescription"
        require(info.get(key, "").strip(), f"Missing {key} in {contents}")
        require(info[key] == standard[key], f"Unexpected {key} in {contents}")


def signature(app):
    subprocess.run(["codesign", "--verify", "--strict", app], check=True)
    data = subprocess.check_output(["codesign", "-d", "--xml", "--entitlements", "-", app])
    return plistlib.loads(data)


def check_ios(app, method, device_test):
    debug = method in ("development", "debugging")
    check_bundle("ios", app, verify=True)
    watch = app / "Watch/MycelWatch.app"
    info = read(app / "Info.plist")
    extension = app / "PlugIns/MycelShare.appex"
    for bundle, identifier in ((app, BUNDLE), (watch, BUNDLE + ".watchkitapp"), (extension, BUNDLE + ".share")):
        metadata = read(bundle / "Info.plist")
        require(metadata["CFBundleIdentifier"] == identifier, f"Wrong bundle ID in {bundle}")
        ent = signature(bundle)
        require(ent.get("application-identifier") == f"{TEAM}.{identifier}",
                f"Unexpected application identifier on {bundle}")
        require(bool(ent.get("get-task-allow")) == debug, f"Unexpected debugging rights on {bundle}")
        if bundle == app:
            if not device_test:
                require("applinks:mycel-chat.com" in ent.get("com.apple.developer.associated-domains", []),
                        "Missing Universal Links entitlement")
                require(ent.get("com.apple.developer.usernotifications.communication") is True,
                        "Missing communication notifications entitlement")
            if info.get("MycelWakeEndpoint"):
                expected = "development" if debug else "production"
                require(ent.get("aps-environment") == info.get("MycelAPNSEnvironment") == expected,
                        "Wake service, build and push environment disagree")


def check_export():
    platform, folder, options, mode = sys.argv[2:]
    config = read(Path(options))
    method = config.get("method")
    require(platform in ("ios", "mac") and mode in ("standard", "device-test"),
            "Invalid export check mode")
    device_test = mode == "device-test"
    if device_test:
        require(platform == "ios" and method in ("development", "debugging")
                and config.get("destination", "export") == "export",
                "Device tests require a local iOS development export")
    if folder == "--preflight":
        return
    root = Path(folder)
    if platform == "ios":
        packages = list(root.glob("*.ipa"))
        require(len(packages) == 1, "Expected exactly one exported IPA")
        with tempfile.TemporaryDirectory() as tmp:
            subprocess.run(["ditto", "-x", "-k", packages[0], tmp], check=True)
            check_ios(Path(tmp) / "Payload/Mycel.app", method, device_test)
    else:
        app = root / "Mycel.app"
        check_bundle("mac", app, verify=True)
        info = read(app / "Contents/Info.plist")
        require(info["CFBundleIdentifier"] == BUNDLE, "Wrong Mac bundle ID")
        details = subprocess.run(["codesign", "-dvv", app], check=True, text=True, capture_output=True)
        require(f"TeamIdentifier={TEAM}" in details.stderr.splitlines(), "Wrong Mac team")
        if method == "developer-id":
            require("Authority=Developer ID Application:" in details.stderr and "Timestamp=" in details.stderr,
                    "Missing timestamped Developer ID signature")
    print(f"Verified {platform} export ({method}, {mode})")


if __name__ == "__main__":
    if sys.argv[1:2] == ["--export"]:
        check_export()
    else:
        main()
