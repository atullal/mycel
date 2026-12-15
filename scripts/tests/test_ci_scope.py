"""Exercise the PR classifier and the actual always-run workflow gates."""
import json
import os
from pathlib import Path
import runpy
import textwrap
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
SCOPE = runpy.run_path(str(ROOT / "scripts/ci/scope.py"))
ALL = SCOPE["ALL"]


class SelectionTests(unittest.TestCase):
    def select(self, paths, *, event="pull_request", base="base", parents=b"base\nhead\n"):
        def git(*args):
            if args[0] == "rev-parse":
                return parents
            self.assertIn("--no-renames", args)
            self.assertIn("-z", args)
            self.assertEqual(args[-3:], ("HEAD^1", "HEAD", "--"))
            return b"".join(os.fsencode(p) + b"\0" for p in paths)

        return SCOPE["choose"](event, base, git)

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
            self.assertEqual(self.select(["README.md"], **opts), ALL)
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
        jobs["runners"] = {"result": "success", "outputs": {"rust": "false", "native": "none"}}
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
