"""Exercise publication gates without a signing certificate or Apple requests."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import textwrap
import unittest

ROOT = Path(__file__).resolve().parents[2]
IDENTITY = "Developer ID Application: Release Test (G2RU5ZQR8P)"

MOCK = r'''#!/usr/bin/env python3
import json, os, plistlib, shutil, sys, zipfile
from pathlib import Path
name = Path(sys.argv[0]).name
args = sys.argv[1:]
with open(os.environ['MOCK_LOG'], 'a') as log:
    log.write(json.dumps([name, *args]) + '\n')
if name == 'security':
    print('1) ABC "' + os.environ['MYCEL_SIGN_IDENTITY'] + '"')
elif name == 'cargo' and 'build' in args:
    app = Path(os.environ['MOCK_ROOT'])/'target/universal-apple-darwin/release/bundle/macos/Mycel.app'
    assert '--locked' in args
    assert not any(k.startswith('MYCEL_NOTARY_') for k in os.environ)
    (app/'Contents/MacOS').mkdir(parents=True)
    (app/'Contents/MacOS/mycel-host').write_text('app')
    (app/'Contents/Info.plist').write_bytes(plistlib.dumps(dict(
        CFBundleIdentifier=os.environ.get('MOCK_ID', 'dev.mycel.host'),
        CFBundleShortVersionString='0.1.0', CFBundleExecutable='mycel-host')))
elif name == 'lipo':
    assert args[0] == '-archs'
    assert Path(args[-1]).is_file()
    print('arm64' if os.environ.get('MOCK_ARCH_FAIL') else 'x86_64 arm64')
elif name == 'xcrun':
    if args[:2] == ['notarytool', 'submit']:
        print(json.dumps({'id':'test-id', 'status':os.environ.get('MOCK_NOTARY_STATUS', 'Accepted')}))
    elif args[:2] == ['stapler', 'validate'] and os.environ.get('MOCK_STAPLER_FAIL'):
        sys.exit(1)
elif name == 'codesign' and '-dvvv' in args:
    print('Identifier=dev.mycel.host', file=sys.stderr)
    if not os.environ.get('MOCK_NO_TIMESTAMP'):
        print('Timestamp=Nov 17, 2026', file=sys.stderr)
    if not os.environ.get('MOCK_NO_RUNTIME'):
        print('CodeDirectory flags=0x10000(runtime)', file=sys.stderr)
    if os.environ.get('MOCK_STREAM_SIGNATURE_DETAILS'):
        for _ in range(64): os.write(2, b'x' * 1024 + b'\n')
elif name == 'spctl':
    if os.environ.get('MOCK_MOUNTED_APP_FAIL') and '/Mycel.app' in args[-1] and '/image/' not in args[-1] and '/extracted/' not in args[-1]:
        sys.exit(1)
elif name == 'ditto':
    src, dst = map(Path, args[-2:])
    if '-c' in args:
        with zipfile.ZipFile(dst, 'w') as archive:
            for file in src.rglob('*'):
                if file.is_file(): archive.write(file, file.relative_to(src.parent))
    elif '-x' in args:
        with zipfile.ZipFile(src) as archive: archive.extractall(dst)
    else:
        shutil.copytree(src, dst, dirs_exist_ok=True)
elif name == 'hdiutil':
    if args[0] == 'create':
        Path(args[-1]).write_text(args[args.index('-srcfolder')+1])
    elif args[0] == 'attach':
        mount = Path(args[args.index('-mountpoint')+1])
        shutil.copytree(Path(Path(args[-1]).read_text())/'Mycel.app', mount/'Mycel.app')
    elif args[0] == 'detach':
        shutil.rmtree(Path(args[-1])/'Mycel.app')
'''

class WorkflowTests(unittest.TestCase):
    def test_only_tag_pushes_can_publish(self):
        workflow = (ROOT/'.github/workflows/apps.yml').read_text()
        release = workflow.split('\n  release:\n', 1)[1]
        self.assertIn("if: github.event_name == 'push' && startsWith(github.ref, 'refs/tags/')", release)
        self.assertIn('needs: [linux, windows, macos]', release)

    def test_release_accepts_only_the_complete_installer_set(self):
        # Exercise the exact artifact collector without any Actions credentials.
        workflow = (ROOT/'.github/workflows/apps.yml').read_text()
        block = workflow.split("""python3 - "$RUNNER_TEMP/artifacts" <<'PYTHON'""", 1)[1]
        script = textwrap.dedent(block.split('\n          PYTHON', 1)[0])
        for case in ('valid', 'unsigned', 'extra', 'mismatch', 'missing', 'empty', 'wrong-job'):
            with self.subTest(case=case), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                (root/'dist').mkdir()
                for job in ('mycel-linux', 'mycel-windows', 'mycel-macos'):
                    (root/job).mkdir()
                for name in ('linux/foo.deb', 'linux/foo.rpm', 'linux/foo.AppImage',
                             'windows/foo.exe', 'windows/foo.msi'):
                    (root/('mycel-' + name)).write_text('installer')
                mac = root/'mycel-macos'
                stem = 'Mycel_0.1.0_universal_notarized'
                dmg = mac/(stem + '.dmg')
                dmg.write_text('' if case == 'empty' else 'dmg')
                if case == 'unsigned':
                    dmg.rename(mac/'Mycel_0.1.0_universal.dmg')
                if case == 'extra':
                    (mac/'old.dmg').write_text('old')
                if case == 'wrong-job':
                    dmg.rename(root/'mycel-windows'/dmg.name)
                if case != 'missing':
                    version = stem.replace('0.1.0', '0.1.1') if case == 'mismatch' else stem
                    (mac/(version + '.app.zip')).write_text('archive')
                result = subprocess.run([sys.executable, '-c', script, directory], cwd=root,
                                        capture_output=True, text=True)
                self.assertEqual(result.returncode == 0, case == 'valid', result.stderr)
                if case == 'valid':
                    self.assertEqual(len(list((root/'dist').iterdir())), 7)


@unittest.skipUnless(sys.platform == 'darwin', 'Mac packaging uses Apple plutil')
class MacReleaseTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix='mycel-release-test-')
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        for directory in ['scripts', 'apps/host/src-tauri', 'node_modules', 'bin']:
            (self.root/directory).mkdir(parents=True)
        for script in ['package-mac.sh', 'verify-mac.sh', 'remap-paths.sh']:
            shutil.copy2(ROOT/'scripts'/script, self.root/'scripts'/script)
        (self.root/'apps/host/src-tauri/tauri.conf.json').write_text('{\n  "version": "0.1.0"\n}\n')
        for name in ['cargo', 'rustup', 'security', 'xcrun', 'codesign', 'spctl', 'hdiutil', 'ditto', 'lipo']:
            path = self.root/'bin'/name
            path.write_text(MOCK)
            path.chmod(0o755)
        self.env = {k:v for k,v in os.environ.items() if not k.startswith(('MYCEL_', 'APPLE_', 'TAURI_'))}
        self.env.update(PATH=f"{self.root/'bin'}:{os.environ['PATH']}",
                        MOCK_ROOT=str(self.root), MOCK_LOG=str(self.root/'calls.jsonl'))

    def run_package(self, option="--universal", **env):
        return subprocess.run(['bash', str(self.root/'scripts/package-mac.sh'), option],
                              env={**self.env, **env}, capture_output=True, text=True)

    def assert_no_packages(self):
        self.assertEqual(list((self.root/'dist-release').glob('Mycel_*')), [])

    def test_missing_identity_stops_before_tools_or_files(self):
        result = self.run_package()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('require MYCEL_SIGN_IDENTITY', result.stderr)
        self.assertFalse((self.root/'calls.jsonl').exists())
        self.assert_no_packages()

    def test_missing_notarization_stops_before_build(self):
        result = self.run_package(MYCEL_SIGN_IDENTITY=IDENTITY)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('require notarization credentials', result.stderr)
        self.assertFalse((self.root/'calls.jsonl').exists())
        self.assert_no_packages()

    def test_wrong_build_stops_before_signing(self):
        for key in ('MOCK_ARCH_FAIL', 'MOCK_ID'):
            with self.subTest(key=key):
                shutil.rmtree(self.root/'target', ignore_errors=True)
                result = self.run_package(MYCEL_SIGN_IDENTITY=IDENTITY,
                                          MYCEL_NOTARY_PROFILE='test', **{key: 'invalid'})
                self.assertNotEqual(result.returncode, 0)
                calls = (self.root/'calls.jsonl').read_text()
                self.assertNotIn('"codesign"', calls)
                self.assertNotIn('"submit"', calls)
                self.assert_no_packages()

    def test_missing_signature_properties_stop_packaging(self):
        for key in ('MOCK_NO_TIMESTAMP', 'MOCK_NO_RUNTIME'):
            with self.subTest(key=key):
                shutil.rmtree(self.root/'target', ignore_errors=True)
                result = self.run_package(MYCEL_SIGN_IDENTITY=IDENTITY,
                                          MYCEL_NOTARY_PROFILE='test', **{key: '1'})
                self.assertNotEqual(result.returncode, 0)
                self.assert_no_packages()

    def test_ci_packages_existing_app_without_rebuilding(self):
        subprocess.run(['cargo', 'tauri', 'build', '--', '--locked'], env=self.env, check=True)
        (self.root/'calls.jsonl').write_text('')
        result = self.run_package('--package-universal', MYCEL_SIGN_IDENTITY=IDENTITY,
                                  MYCEL_NOTARY_PROFILE='test')
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        calls = (self.root/'calls.jsonl').read_text()
        self.assertNotIn('"cargo"', calls)
        self.assertNotIn('"npm"', calls)
        self.assertIn('certificate leaf[subject.OU]', calls)
        self.assertIn('G2RU5ZQR8P', calls)

    def test_rejected_submission_exposes_no_downloads(self):
        result = self.run_package(MYCEL_SIGN_IDENTITY=IDENTITY, MYCEL_NOTARY_PROFILE='test', MOCK_NOTARY_STATUS='Invalid')
        self.assertNotEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn('Invalid', result.stdout)
        self.assert_no_packages()
        self.assertEqual(list((self.root/'dist-release').glob('.mac-release.*')), [])

    def test_verified_containers_only_published_after_all_checks(self):
        result = self.run_package(MYCEL_SIGN_IDENTITY=IDENTITY, MYCEL_NOTARY_PROFILE='test')
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        packages = sorted(p.name for p in (self.root/'dist-release').glob('Mycel_*'))
        self.assertEqual(packages, ['Mycel_0.1.0_universal_notarized.app.zip', 'Mycel_0.1.0_universal_notarized.dmg'])
        calls = [json.loads(line) for line in (self.root/'calls.jsonl').read_text().splitlines()]
        self.assertEqual(sum(c[:3] == ['xcrun', 'notarytool', 'submit'] for c in calls), 2)
        app_checks = [c[-1] for c in calls if c[0] == 'spctl' and 'execute' in c]
        self.assertEqual(len(app_checks), 3)  # staged, unzipped and mounted
        self.assertTrue(any('/extracted/Mycel.app' in p for p in app_checks))
        self.assertTrue(any(c[0] == 'hdiutil' and c[1] == 'detach' for c in calls))

    def test_gatekeeper_rejection_of_mounted_app_blocks_publication_and_detaches(self):
        result = self.run_package(MYCEL_SIGN_IDENTITY=IDENTITY, MYCEL_NOTARY_PROFILE='test', MOCK_MOUNTED_APP_FAIL='1')
        self.assertNotEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assert_no_packages()
        calls = [json.loads(line) for line in (self.root/'calls.jsonl').read_text().splitlines()]
        self.assertTrue(any(c[0] == 'hdiutil' and c[1] == 'detach' for c in calls))

    def test_streamed_signature_details_do_not_abort_publication(self):
        result = self.run_package(MYCEL_SIGN_IDENTITY=IDENTITY, MYCEL_NOTARY_PROFILE='test', MOCK_STREAM_SIGNATURE_DETAILS='1')
        self.assertEqual(result.returncode, 0, result.stderr[-1000:])
        self.assertEqual(len(list((self.root/'dist-release').glob('Mycel_*'))), 2)

    def test_missing_staple_blocks_publication(self):
        result = self.run_package(MYCEL_SIGN_IDENTITY=IDENTITY, MYCEL_NOTARY_PROFILE='test', MOCK_STAPLER_FAIL='1')
        self.assertNotEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assert_no_packages()

if __name__ == '__main__':
    unittest.main()
