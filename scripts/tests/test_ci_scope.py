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
    def classify(self, paths, *, event="pull_request", base="base", parents=b"base head",
                 protected_main=False, change=b":100644 100644 12abc34 56fed78 M"):
        def git(*args):
            if args[0] == "rev-list":
                return b"commit " + parents
            self.assertIn("--no-renames", args)
            self.assertIn("-z", args)
            self.assertEqual(args[-3:], ("HEAD^1", "HEAD", "--"))
            prefix = change + b"\0" if "--raw" in args else b""
            return b"".join(prefix + os.fsencode(p) + b"\0" for p in paths)

        return SCOPE["selection"](event, base, git, protected_main=protected_main)

    def select(self, paths, **opts):
        return self.classify(paths, **opts)[0]

    def test_shared_desktop_icons(self):
        self.assertEqual(self.select(["apps/apple/MacIcons.xcassets/AppIcon.appiconset/mac-16.png"]),
                         {"apple", "linux"})
        self.assertEqual(self.select(["apps/apple/MobileIcons.xcassets/AppIcon.appiconset/Mycel.png"]),
                         {"apple"})

    def test_protected_main_apple_edits(self):
        ui = ["apps/apple/PhoneMac/ConversationParts.swift", "apps/apple/Tests/InvitationTests.swift",
              "apps/apple/PhoneMac/es.lproj/Localizable.strings"]
        opts = dict(event="push", protected_main=True)
        for parents in (b"base", b"base head"):
            self.assertEqual(self.classify(ui, parents=parents, **opts), ({"apple"}, False))
        # No PR policy change, and no exception for manual, merge queue or unverified pushes.
        self.assertEqual(self.select(ui), {"apple"})
        for override in ({"event": "merge_group"}, {"event": "workflow_dispatch"},
                         {"protected_main": False}, {"base": ""}, {"parents": b"foreign head"},
                         {"parents": b"base head another"}):
            self.assertEqual(self.select(ui, **{**opts, **override}), ALL)
        for extra in ("README.md", "Cargo.lock", "apps/apple/Bridge/build.sh",
                      "apps/apple/Mycel.xcodeproj/project.pbxproj", "apps/apple/Shared/Models.swift",
                      "apps/apple/PhoneMac/MycelChatColors.swift", "apps/apple/PhoneMac/../Other.swift",
                      "apps/apple/MacIcons.xcassets/mac.png", "apps/apple/PhoneMac/test\nfile.swift",
                      "apps/apple/PhoneMac/new/View.swift", "apps/android/app/build.gradle",
                      "apps/apple/PhoneMac/notes.md", ".github/workflows/apps.yml", "new/input"):
            self.assertEqual(self.select(ui + [extra], **opts), ALL, extra)
        for change in (b":000000 100644 0000000 123abcd A", b":100644 000000 123abcd 0000000 D",
                       b":120000 120000 123abcd 567efab M", b":100644 100755 123abcd 567efab M",
                       b":100644 120000 123abcd 567efab T", b""):
            self.assertEqual(self.select(ui, change=change, **opts), ALL, change)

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

    def test_protected_apple_push_still_requires_native_and_policy_checks(self):
        env = {"GITHUB_REF": "refs/heads/main", "GITHUB_REF_PROTECTED": "true"}
        skipped = ("test", "clippy", "docs", "rules", "dco", "dependency-review")
        required = ("native", "fmt", "security", "design", "deny", "web", "workflows", "gradle-wrapper", "typos")
        jobs = {name: {"result": "skipped"} for name in skipped}
        jobs.update({name: {"result": "success"} for name in required})
        outputs = {"docs_only": "false", "apple_push": "true", "rust": "false", "native": "apple"}
        jobs["runners"] = {"result": "success", "outputs": outputs}
        self.gate("ci.yml", jobs, "push", **env)
        for job in required:
            with self.assertRaises(SystemExit):
                self.gate("ci.yml", {**jobs, job: {"result": "skipped"}}, "push", **env)
        for wrong in ({"apple_push": "false"}, {"docs_only": "true"}, {"native": "none"},
                      {"native": "linux"}, {"native": "android,apple"}, {"rust": "true"}):
            with patch.dict(outputs, wrong), self.assertRaises(SystemExit):
                self.gate("ci.yml", jobs, "push", **env)
        for event in ("merge_group", "workflow_dispatch"):
            with self.assertRaises(SystemExit):
                self.gate("ci.yml", jobs, event, **env)
        for wrong in ({"GITHUB_REF": "refs/tags/v1"}, {"GITHUB_REF_PROTECTED": "false"}):
            with self.assertRaises(SystemExit):
                self.gate("ci.yml", jobs, "push", **{**env, **wrong})
        # An equivalent PR must have DCO and dependency review, never the push exception.
        with patch.dict(outputs, {"apple_push": "false"}):
            with self.assertRaises(SystemExit):
                self.gate("ci.yml", jobs)
            jobs["dco"] = jobs["dependency-review"] = {"result": "success"}
            self.gate("ci.yml", jobs)

    def test_legacy_packages_skip_only_for_scoped_main_pushes(self):
        workflow = (ROOT / ".github/workflows/apps.yml").read_text()
        changes, builds = workflow.split("\n  linux:\n", 1)
        self.assertIn("if: github.event_name == 'push' && github.ref == 'refs/heads/main'", changes)
        self.assertIn("steps.scope.outputs.docs_only == 'true' || steps.scope.outputs.apple_push == 'true'", changes)
        self.assertEqual(builds.count("if: needs.changes.outputs.skip_legacy != 'true'"), 3)

    def test_main_pushes_keep_independent_builds(self):
        for name in ("ci", "apps", "native"):
            workflow = (ROOT / f".github/workflows/{name}.yml").read_text()
            group = workflow.split("\nconcurrency:\n", 1)[1].split("group: ", 1)[1].splitlines()[0]
            self.assertIn("github.event_name == 'push'", group, name)
            self.assertIn("&& github.run_id ||", group, name)
            if name == "apps":
                self.assertIn("github.ref == 'refs/heads/main'", group)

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
