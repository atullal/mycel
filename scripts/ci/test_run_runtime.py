"""Coverage and isolation checks for the CI Cargo target plan."""

from pathlib import Path
import runpy
import unittest
from tempfile import TemporaryDirectory

driver = runpy.run_path(str(Path(__file__).with_name("run-runtime.py")))
plan = driver["plan"]


def target(name, kind="test"):
    return {"name": name, "kind": [kind], "test": True}


class PlanTests(unittest.TestCase):
    def setUp(self):
        self.packages = {
            "mycel-call": [target("video"), target("calls")],
            "mycel-video": [target("track"), target("future_video")],
            "mycel-net": [target("aggregate"), target("mesh"), target("future_net")],
            "future": [target("future_unit", "lib"), target("future_integration")],
        }

    def batches(self):
        metadata = {"packages": [{"name": p, "targets": t} for p, t in self.packages.items()]}
        return plan(metadata, list(self.packages))

    def test_each_integration_target_once_including_new_ones(self):
        parallel, serial, docs = self.batches()
        self.assertEqual(len(parallel), 2)
        self.assertEqual(serial, [("timing", [
            "--test", "video", "--test", "calls", "--test", "track",
            "--test", "future_video", "--test", "aggregate",
        ])])
        self.assertEqual(docs, [("docs", ["--doc"])])
        flags = [x for _, selectors in parallel + serial for x in selectors]
        self.assertEqual(flags.count("--lib"), 1)
        actual = [flags[i + 1] for i, flag in enumerate(flags) if flag == "--test"]
        expected = [t["name"] for targets in self.packages.values() for t in targets if t["kind"] == ["test"]]
        self.assertCountEqual(actual, expected)

    def test_multipath_comparison_runs_after_parallel_work_finishes(self):
        self.packages["mycel-net"].append(target("relay"))
        parallel, timing, _ = self.batches()
        self.assertEqual(len(timing), 1)
        self.assertIn("aggregate", timing[0][1])
        self.assertIn("relay", dict(parallel)["runtime"])
        self.assertIn("mesh", dict(parallel)["network"])
        for _, flags in parallel:
            self.assertNotIn("aggregate", flags)

    def test_unknown_layout_runs_the_entire_default_suite(self):
        for item in [target("mesh"), target("unusual", "example"), target("cli", "bin"),
                     target("-flag"), target("conditional") | {"required-features": ["other"]}]:
            with self.subTest(item=item):
                self.packages["future"].append(item)
                self.assertEqual(self.batches(), [[("default", [])]])
                self.packages["future"].pop()

    def test_combined_tests_preserve_every_other_target_and_fallback(self):
        members = ["contact_codes", "group_invites", "keeper_preferences", "message_visibility"]
        with TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "tests").mkdir()
            suite = root / "tests/node_contacts_ci.rs"
            suite.write_text("".join(f"mod {m};\n" for m in members))
            targets = [target(m) | {"src_path": str(root / f"tests/{m}.rs")} for m in members]
            targets.extend([target("node_contacts_ci") | {"src_path": str(suite), "test": False},
                            target("device_link")])
            self.packages["mycel-node"] = targets
            meta = {"packages": [{"name": p, "targets": t, "manifest_path": str(root / "Cargo.toml")}
                                 for p, t in self.packages.items()]}
            batches, build = driver["build_plan"](meta, list(self.packages))
            self.assertEqual(build, [v for batch in batches[:2] for _, flags in batch for v in flags])
            self.assertEqual(build.count("node_contacts_ci"), 1)
            self.assertEqual(build.count("device_link"), 1)
            self.assertEqual(build.count("--lib"), 1)
            self.assertFalse(set(members).intersection(build))
            suite.write_text("mod contact_codes;\n")
            with self.assertRaises(ValueError):
                driver["build_plan"](meta, list(self.packages))
            targets.pop(0)
            self.assertEqual(driver["build_plan"](meta, list(self.packages)), (self.batches(), []))

    def test_missing_package_is_fatal(self):
        with self.assertRaises(ValueError):
            plan({"packages": []}, ["missing"])


if __name__ == "__main__":
    unittest.main()
