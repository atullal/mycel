"""Check that the Apple UI tests are in each shared scheme and type-check with its SDK."""

import json
from pathlib import Path
import platform
import subprocess
import sys
import xml.etree.ElementTree as ET

ROOT = Path(__file__).resolve().parents[1]
PROJECT = ROOT / "Mycel.xcodeproj"
PLATFORMS = {
    "mac": ("MycelMac", "macosx", f"{platform.machine()}-apple-macosx14.0"),
    "ios": ("MycelMobile", "iphoneos", "arm64-apple-ios17.0"),
}


def test_sources(project, scheme):
    objects = json.loads(subprocess.check_output(
        ["plutil", "-convert", "json", "-o", "-", project / "project.pbxproj"]
    ))["objects"]
    xml = ET.parse(project / "xcshareddata/xcschemes" / f"{scheme}.xcscheme")
    name = scheme + "Tests"
    for test in xml.findall("./TestAction/Testables/TestableReference"):
        ref = test.find("BuildableReference")
        if ref is None or ref.get("BlueprintName") != name or test.get("skipped") == "YES":
            continue
        target = objects[ref.attrib["BlueprintIdentifier"]]
        if target["name"] != name:
            raise SystemExit(f"{scheme} points to the wrong UI test target")
        return [
            objects[objects[entry]["fileRef"]]["path"]
            for phase in target["buildPhases"] if objects[phase]["isa"] == "PBXSourcesBuildPhase"
            for entry in objects[phase]["files"]
        ]
    raise SystemExit(f"{scheme} must enable {name}")


def check(kind):
    scheme, sdk, target = PLATFORMS[kind]
    tests = ROOT / "Tests"
    files = sorted(p.relative_to(tests).as_posix() for p in tests.rglob("*.swift"))
    actual = sorted(test_sources(PROJECT, scheme))
    if not files or actual != files:
        raise SystemExit(f"{scheme} UI test sources differ from Tests/. "
                         f"Expected {files}, got {actual}. Run xcodegen generate --spec apps/apple/project.yml")
    xcrun = ["xcrun", "--sdk", sdk]
    sdk_path = subprocess.check_output([*xcrun, "--show-sdk-path"], text=True).strip()
    developer = Path(subprocess.check_output([*xcrun, "--show-sdk-platform-path"], text=True).strip()) / "Developer"
    subprocess.run([*xcrun, "swiftc", "-swift-version", "5", "-typecheck", "-target", target, "-sdk", sdk_path,
                    "-F", developer / "Library/Frameworks", "-I", developer / "usr/lib",
                    *(tests / f for f in files)], check=True)
    print(f"{scheme} includes and type-checks all {len(files)} Swift UI test sources")


if __name__ == "__main__":
    if len(sys.argv) != 2 or sys.argv[1] not in PLATFORMS:
        raise SystemExit("Supply mac or ios")
    check(sys.argv[1])
