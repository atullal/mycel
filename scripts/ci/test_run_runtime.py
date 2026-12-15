"""Coverage and isolation checks for the CI Cargo target plan."""

from pathlib import Path
import runpy
import unittest

plan = runpy.run_path(str(Path(__file__).with_name("run-runtime.py")))["plan"]


def target(name, kind="test"):
    return {"name": name, "kind": [kind], "test": True}


class PlanTests(unittest.TestCase):
    def setUp(self):
        self.packages = {
            "mycel-call": [target("video"), target("calls")],
            "mycel-video": [target("track"), target("future_video")],
            "mycel-net": [target("mesh"), target("future_net")],
            "future": [target("future_unit", "lib"), target("future_integration")],
        }

    def batches(self):
        metadata = {"packages": [{"name": p, "targets": t} for p, t in self.packages.items()]}
        return plan(metadata, list(self.packages))

    def test_each_integration_target_once_including_new_ones(self):
        parallel, serial, docs = self.batches()
        self.assertEqual(len(parallel), 2)
        self.assertEqual(serial, [("media", ["--test", "video", "--test", "calls", "--test", "track", "--test", "future_video"])])
        self.assertEqual(docs, [("docs", ["--doc"])])
        flags = [x for _, selectors in parallel + serial for x in selectors]
        self.assertEqual(flags.count("--lib"), 1)
        actual = [flags[i + 1] for i, flag in enumerate(flags) if flag == "--test"]
        expected = [t["name"] for targets in self.packages.values() for t in targets if t["kind"] == ["test"]]
        self.assertCountEqual(actual, expected)

    def test_unknown_layout_runs_the_entire_default_suite(self):
        for item in [target("mesh"), target("unusual", "example"), target("cli", "bin"),
                     target("-flag"), target("conditional") | {"required-features": ["other"]}]:
            with self.subTest(item=item):
                self.packages["future"].append(item)
                self.assertEqual(self.batches(), [[("default", [])]])
                self.packages["future"].pop()

    def test_missing_package_is_fatal(self):
        with self.assertRaises(ValueError):
            plan({"packages": []}, ["missing"])


if __name__ == "__main__":
    unittest.main()
