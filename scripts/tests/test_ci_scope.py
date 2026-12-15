"""Exercise the PR classifier and the actual always-run workflow gates."""
import json
import os
from pathlib import Path
import runpy
import tempfile
import textwrap
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
SCOPE = runpy.run_path(str(ROOT / "scripts/ci/scope.py"))
ALL = SCOPE["ALL"]


class SelectionTests(unittest.TestCase):
    def classify(self, paths, *, event="pull_request", base="base", parents=b"base head"):
        def git(*args):
            if args[0] == "rev-list":
                return b"commit " + parents
            self.assertIn("--no-renames", args)
            self.assertIn("-z", args)
            self.assertEqual(args[-3:], ("HEAD^1", "HEAD", "--"))
            return b"".join(os.fsencode(p) + b"\0" for p in paths)

        return SCOPE["selection"](event, base, git)

    def select(self, paths, **opts):
        return self.classify(paths, **opts)[0]

    def test_shared_desktop_icons(self):
        self.assertEqual(self.select(["apps/apple/MacIcons.xcassets/AppIcon.appiconset/mac-16.png"]),
                         {"apple", "linux"})
        self.assertEqual(self.select(["apps/apple/MobileIcons.xcassets/AppIcon.appiconset/Mycel.png"]),
                         {"apple"})

    def test_spelling_dictionary_preserves_affected_builds(self):
        paths = ["_typos.toml"]
        self.assertEqual(self.classify(paths), (set(), False))
        paths.append("apps/linux/locale/es/LC_MESSAGES/mycel.po")
        self.assertEqual(self.classify(paths), ({"linux"}, False))
        self.assertEqual(self.select(paths + ["Cargo.lock"]), ALL)
        self.assertEqual(self.select(paths, event="push"), ALL)

    def test_readme_and_its_screenshots(self):
        paths = ["README.md", "docs/screenshots/mac-chat-info-dark.png", "docs/store/screenshots.md"]
        for event in ("pull_request", "merge_group", "push"):
            self.assertEqual(self.classify(paths, event=event), (set(), True))
        self.assertEqual(self.classify(paths, parents=b"base", event="push"), (set(), True))
        for extra in ("apps/android/app/build.gradle", "docs/example.rs", "site/index.html",
                      "scripts/ci/scope.py", "rules/Cargo.lock", "README.md.old", "docs/report.py"):
            self.assertFalse(self.classify(paths + [extra])[1], extra)

    def test_readme_dark_source_must_exist(self):
        check = runpy.run_path(str(ROOT / "scripts/ci/check_readme.py"))["check"]
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder).resolve()
            (root / "README.md").write_text(
                '<picture><source srcset="dark.png"><img src="light.png"></picture> [A](a%20b.md)'
            )
            (root / "a b.md").touch()
            (root / "light.png").write_bytes(b"\x89PNG\r\n\x1a\n")
            with self.assertRaisesRegex(ValueError, "dark.png"):
                check(root)
            (root / "dark.png").write_bytes((root / "light.png").read_bytes())
            check(root)


    def test_no_native_or_core_changes(self):
        self.assertEqual(self.select(["README.md", "docs/TESTING.md", "site/invite/index.html",
                                      "apps/messaging/src/ChatView.tsx", "packages/sdk/src/types.ts"]), set())

    def test_union_of_native_changes(self):
        self.assertEqual(self.select(["apps/apple/Watch/WatchTheme.swift"]), {"apple"})
        self.assertEqual(self.select(["apps/android/app/build.gradle", "docs/PLATFORMS.md",
                                      "apps/linux/mycel-gtk"]), {"android", "linux"})
        self.assertEqual(self.select(["services/wake/requirements.lock"]), {"linux"})

    def test_shared_and_unknown_paths(self):
        for path in ("Cargo.lock", ".cargo/config.toml", "rules/build.sh", "design/tokens.json",
                     "crates/mycel-call/src/lib.rs", "apps/android/native.rs", "vendor/noq/Cargo.toml",
                     ".github/workflows/ci.yml", "scripts/ci/retry-failed.py", "new/input",
                     "apps/host/src-tauri/tauri.conf.json", "apps/apple/../secrets", "new\nfile"):
            with self.subTest(path=path):
                self.assertEqual(self.select(["site/index.html", path]), ALL)

    def test_full_diff_including_deleted_side_of_rename(self):
        docs = [f"docs/{i}.md" for i in range(1000)]
        self.assertEqual(self.select(docs + ["apps/linux/mycel-gtk", "docs/new.md"]), {"linux"})
        self.assertEqual(self.select(docs + ["src/old.rs", "docs/new.md"]), ALL)

    def test_unexpected_checkout_or_event(self):
        for opts in ({"event": "merge_group"}, {"event": "push"}, {"event": "workflow_dispatch"},
                     {"base": ""}, {"parents": b"base\n"}, {"parents": b"other\nhead\n"}):
            self.assertEqual(self.select(["apps/apple/Watch/MycelWatch.swift"], **opts), ALL)
        self.assertEqual(self.select([]), ALL)


class GateTests(unittest.TestCase):
    def gate(self, filename, jobs, event="pull_request", **env):
        workflow = (ROOT / ".github/workflows" / filename).read_text()
        script = workflow.rsplit("python3 - <<'PYTHON'\n", 1)[1].split("\n          PYTHON", 1)[0]
        env.update(JOBS=json.dumps(jobs), EVENT=event, GITHUB_EVENT_NAME=event)
        with patch.dict(os.environ, env), patch("builtins.print"):
            exec(textwrap.dedent(script), {})

    def test_required_jobs_fail_closed(self):
        jobs = {name: {"result": "skipped"} for name in ("test", "clippy", "docs", "rules", "native")}
        jobs.update({name: {"result": "success"} for name in ("security", "dependency-review", "dco")})
        jobs["runners"] = {"result": "success", "outputs": {"rust": "false", "native": "none", "docs_only": "false"}}
        self.gate("ci.yml", jobs)
        with self.assertRaises(SystemExit):
            self.gate("ci.yml", jobs, event="push")
        for result in ("skipped", "failure", "cancelled"):
            with self.assertRaises(SystemExit):
                self.gate("ci.yml", {**jobs, "security": {"result": result}})
        jobs["runners"]["outputs"]["native"] = "apple"
        with self.assertRaises(SystemExit):
            self.gate("ci.yml", jobs)
        jobs["native"]["result"] = "success"
        self.gate("ci.yml", jobs)
        for bad in ({}, {"rust": "false", "native": "typo"}, {"rust": "true", "native": "apple"}):
            jobs["runners"]["outputs"] = bad
            with self.assertRaises(SystemExit):
                self.gate("ci.yml", jobs)

    def test_docs_push_and_pr(self):
        skipped = ("test", "clippy", "docs", "rules", "native", "fmt", "security", "design",
                   "deny", "web", "workflows", "gradle-wrapper")
        jobs = {name: {"result": "skipped"} for name in skipped}
        jobs["runners"] = {"result": "success", "outputs": {
            "rust": "false", "native": "none", "docs_only": "true"}}
        jobs["typos"] = {"result": "success"}
        for event in ("push", "pull_request", "merge_group"):
            for name in ("dependency-review", "dco"):
                jobs[name] = {"result": "success" if event == "pull_request" else "skipped"}
            self.gate("ci.yml", jobs, event=event)
            with self.assertRaises(SystemExit):
                self.gate("ci.yml", {**jobs, "typos": {"result": "skipped"}}, event=event)
        with self.assertRaises(SystemExit):
            self.gate("ci.yml", jobs, event="workflow_dispatch")

    def test_native_gate(self):
        jobs = {name: {"result": "success"} for name in ("apple", "linux", "android")}
        self.gate("native.yml", jobs, event="workflow_dispatch", PLATFORMS="")
        jobs["linux"]["result"] = "skipped"
        self.gate("native.yml", jobs, PLATFORMS="android,apple")
        with self.assertRaises(SystemExit):
            self.gate("native.yml", jobs, PLATFORMS="android,apple,linux")
        for result in ("skipped", "failure", "cancelled"):
            jobs["apple"]["result"] = result
            with self.assertRaises(SystemExit):
                self.gate("native.yml", jobs, PLATFORMS="android,apple")
