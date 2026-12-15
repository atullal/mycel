"""Cargo log fixtures exercise retries without invoking a compiler."""

from contextlib import redirect_stderr, redirect_stdout
from io import StringIO
from pathlib import Path
import runpy
import subprocess
import sys
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / "scripts/ci/retry-failed.py"
MAIN = runpy.run_path(str(SCRIPT))["main"]

# Cargo headers and names from the Windows and macOS jobs in CI runs 147 and 148.
WINDOWS = r"Running tests\calls.rs (target\debug\deps\calls-3591f6f9c6b0ff00.exe)"
MAC = "Running tests/global.rs (target/debug/deps/global-3c673a36d88478a7)"
CALL = "both_call_at_once_higher_key_slow_to_place_it"
GLOBAL = "bluetooth_us_to_bluetooth_eu_through_two_gateways"
TARGET = "-p mycel-call --test calls"
NETWORK = "-p mycel-net --test global"


def failure(header=WINDOWS, target=TARGET, names=(CALL,)):
    kind = "doctest" if header.startswith("Doc-tests") else "test"
    return "\n".join([
        f"     {header}",
        *(f"test {name} ... FAILED" for name in names),
        f"test result: FAILED. 9 passed; {len(names)} failed; 0 ignored; 0 measured; 0 filtered out; finished in 31.10s",
        f"error: {kind} failed, to rerun pass `{target}`",
    ])


def footer(*targets):
    plural = "s" if len(targets) > 1 else ""
    return f"\nerror: {len(targets)} target{plural} failed:\n" + "\n".join(f"    `{t}`" for t in targets)


def success(header=WINDOWS, name=CALL):
    return subprocess.CompletedProcess([], 0, (
        f"   {header}\ntest {name} ... ok\n"
        "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s\n"
    ))


LOG = failure() + footer(TARGET)


class RetryTests(unittest.TestCase):
    def invoke(self, log, *results, args=("test.log",), platform="win32"):
        output = StringIO()
        with patch.object(sys, "argv", [str(SCRIPT), *args]), patch.object(sys, "platform", platform), \
                patch.object(Path, "read_text", return_value=log), patch("subprocess.run", side_effect=results) as run, \
                redirect_stdout(output), redirect_stderr(output):
            status = MAIN()
        return status, output.getvalue(), [call.args[0] for call in run.call_args_list]

    def test_original_package_selection_and_windows_target(self):
        status, flags, _ = self.invoke("", args=("--packages",))
        self.assertEqual(status, 0)
        workflow = (ROOT / ".github/workflows/ci.yml").read_text()
        self.assertIn("scripts/ci/retry-failed.py --packages", workflow)
        self.assertEqual(flags.split()[1::2], [
            "mycel-crypto", "mycel-trust", "mycel-sync", "mycel-rules", "mycel-kit-chat",
            "mycel-net", "mycel-link-iface", "mycel-link-ble", "mycel-call", "mycel-video", "mycel-node",
        ])
        status, output, commands = self.invoke(LOG.replace("\n", "\r\n"), success())
        self.assertEqual(status, 0)
        self.assertIn("::warning title=Flaky test::", output)
        self.assertEqual(commands, [["cargo", "test", "--config", "scripts/ci/runtime.toml",
                                     "--locked", "--no-fail-fast", *flags.split(),
                                     "--test", "calls", "--", "--exact", CALL]])

    def test_macos_colors_and_lan_skips(self):
        log = failure(MAC, NETWORK, [GLOBAL]) + footer(NETWORK)
        log = log.replace("Running", "\x1b[92mRunning\x1b[0m").replace("error", "\x1b[91merror\x1b[0m")
        status, _, commands = self.invoke(log, success(MAC, GLOBAL), platform="darwin")
        self.assertEqual(status, 0)
        self.assertEqual(commands[0][-11:], [
            "--test", "global", "--", "--exact", GLOBAL, "--skip", "lan_discovery_via_mdns",
            "--skip", "one_path_per_interface", "--skip", "sync_over_an_interface_with_ip_off",
        ])

    def test_retries_each_failure_twice_at_most_and_retains_failures(self):
        log = failure(names=[CALL, "other"]) + "\n" + failure(MAC, NETWORK, [GLOBAL]) + footer(TARGET, NETWORK)
        again = subprocess.CompletedProcess([], 101, LOG)
        status, output, commands = self.invoke(log, again, again, success(name="other"), success(MAC, GLOBAL))
        self.assertEqual(status, 1)
        self.assertIn("::error title=Failing test::", output)
        self.assertEqual([cmd[-1] for cmd in commands], [CALL, CALL, "other", GLOBAL])
        status, output, _ = self.invoke(LOG, again, success())
        self.assertEqual(status, 0)
        self.assertIn("passed on retry 2", output)

    def test_unit_and_doc_cases(self):
        for header, selector, name in (
            ("Running unittests src/lib.rs (target/debug/deps/mycel_net-54f6c9dbf55ce56a)", "--lib", "tls::tests::connect"),
            ("Doc-tests mycel_net", "--doc", "crates/mycel-net/src/lib.rs - example (line 4)"),
        ):
            target = f"-p mycel-net {selector}"
            log = failure(header, target, [name]) + footer(target)
            status, _, commands = self.invoke(log, success(header, name), platform="linux")
            self.assertEqual(status, 0)
            if selector == "--doc":
                self.assertEqual(commands[0][-1], selector)
            else:
                self.assertEqual(commands[0][-4:], [selector, "--", "--exact", name])

    def test_malformed_incomplete_or_mixed_failure_logs_are_fatal(self):
        for log in (
            "", failure(), LOG + "\nerror: could not compile", "error: could not compile\n" + LOG,
            LOG.replace("1 failed", "2 failed"), LOG.replace("1 target", "2 targets"),
            LOG.replace(TARGET, "-p unknown --test calls"), LOG.replace(TARGET, "-p mycel-call --test ../calls"),
            LOG.replace(CALL, "--ignored"), failure() + footer(NETWORK),
            failure() + "\nerror: process didn't exit successfully\n" + footer(TARGET),
        ):
            with self.subTest(log=log):
                status, _, commands = self.invoke(log)
                self.assertEqual((status, commands), (1, []))

    def test_log_paths_cannot_select_executables_or_claim_another_binary_passed(self):
        for path in ("/tmp/elsewhere", r"C:\untrusted\calls.exe", r"..\calls.exe", "target/debug/deps/calls-other"):
            forged = LOG.replace(WINDOWS, f"Running tests/calls.rs ({path})")
            status, _, commands = self.invoke(forged, success())
            self.assertEqual(status, 1)
            self.assertEqual(commands[0][:2], ["cargo", "test"])
            self.assertNotIn(path, " ".join(commands[0]))

    def test_wrong_case_zero_matches_or_build_failure_cannot_turn_green(self):
        for result in (
            success(name="other"), subprocess.CompletedProcess([], 0, "test result: ok. 0 passed; 0 failed;"),
            subprocess.CompletedProcess([], 101, "error: could not compile"),
        ):
            status, _, commands = self.invoke(LOG, result)
            self.assertEqual((status, len(commands)), (1, 1))

    def test_dry_run_does_not_launch_cargo(self):
        status, output, commands = self.invoke(LOG, args=("test.log", "--dry"))
        self.assertEqual((status, commands), (0, []))
        self.assertIn(CALL, output)


if __name__ == "__main__":
    unittest.main()
