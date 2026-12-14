"""Check the actual release bundles before a CI upload or a signed export."""

from pathlib import Path
import plistlib
import subprocess
import sys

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


def main():
    platform, archive, signing = sys.argv[1:]
    require(platform in ("mac", "ios") and signing in ("signed", "unsigned"),
            "Expected mac|ios <archive> signed|unsigned")
    app = Path(archive) / "Products/Applications/Mycel.app"
    contents = app / "Contents" if platform == "mac" else app
    check_manifest(contents / "Resources" if platform == "mac" else app, ".")
    info = read(contents / "Info.plist")
    purposes = ["Camera", "BluetoothAlways", "Microphone", "LocalNetwork", "PhotoLibraryAdd"]
    if platform == "ios":
        watch = app / "Watch/MycelWatch.app"
        check_manifest(watch, "Watch")
        companion = read(watch / "Info.plist")
        require(companion["WKCompanionAppBundleIdentifier"] == info["CFBundleIdentifier"],
                "Watch bundle points to the wrong companion")
        for key in ["CFBundleVersion", "CFBundleShortVersionString"]:
            require(companion[key] == info[key], f"Watch {key} mismatch")
        if signing == "signed":
            for bundle in [watch, app]:
                subprocess.run(["codesign", "--verify", "--strict", bundle], check=True)
    elif signing == "signed":
        check_mac_signature(app)
    # macOS and both iOS variants share the same five permission prompts.
    # Compare the built product, including any alternate INFOPLIST_FILE.
    standard = read(INFO / "MycelMobile.plist")
    for purpose in purposes:
        key = f"NS{purpose}UsageDescription"
        require(info.get(key, "").strip(), f"Missing {key} in {contents}")
        require(info[key] == standard[key], f"Unexpected {key} in {contents}")
    print(f"Checked {signing} {platform} archive resources and permission descriptions")


if __name__ == "__main__":
    main()
