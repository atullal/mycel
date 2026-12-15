"""The archive must build every requested slice together and propagate Cargo failures."""
from pathlib import Path
import os
import subprocess
import tempfile
import unittest


BRIDGE = Path(__file__).resolve().parents[2] / "apps/apple/Bridge/build.sh"


class AppleBridgeTests(unittest.TestCase):
    def invoke(self, platform, archs, config="Release"):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            src = root / "apps/apple"
            src.mkdir(parents=True)
            cargo = root / ".cargo/bin/cargo"
            cargo.parent.mkdir(parents=True)
            cargo.write_text('#!/bin/bash\nprintf "%s\\n" "$@" >> "$HOME/args"\nexit 42\n')
            cargo.chmod(0o755)
            result = subprocess.run(
                ["bash", BRIDGE], capture_output=True, text=True,
                env=dict(os.environ, HOME=directory, SRCROOT=str(src),
                         PLATFORM_NAME=platform, ARCHS=archs, CONFIGURATION=config),
            )
            args = root / "args"
            return result.returncode, args.read_text().splitlines() if args.exists() else []

    def test_single_cargo_invocation_for_universal_mac(self):
        self.assertEqual(self.invoke("macosx", "arm64 x86_64"), (42, [
            "build", "--locked", "-p", "mycel-native", "--target", "aarch64-apple-darwin",
            "--target", "x86_64-apple-darwin", "--release",
        ]))

    def test_device_and_simulator_targets(self):
        common = ["build", "--locked", "-p", "mycel-native", "--target"]
        self.assertEqual(self.invoke("iphoneos", "arm64"),
                         (42, common + ["aarch64-apple-ios", "--release"]))
        self.assertEqual(self.invoke("iphonesimulator", "arm64 x86_64", "Debug"),
                         (42, common + ["aarch64-apple-ios-sim", "--target", "x86_64-apple-ios"]))

    def test_invalid_slice_cannot_trigger_a_partial_or_host_build(self):
        for archs in ("", "arm64 unknown"):
            with self.subTest(archs=archs):
                self.assertEqual(self.invoke("macosx", archs), (1, []))
