"""Retry libtest failures from CI's locked, no-fail-fast workspace run.

Invoke in the same workspace and environment as the first pass. Preserve the
entire package selection so Cargo resolves the same features and can reuse
the test executable. Paths in the log are comparison data only.
"""

import argparse
from dataclasses import dataclass
from pathlib import Path
import re
import subprocess
import sys

TRIES = 2
PACKAGES = (
    "mycel-crypto", "mycel-trust", "mycel-sync", "mycel-rules", "mycel-kit-chat",
    "mycel-net", "mycel-link-iface", "mycel-link-ble", "mycel-call", "mycel-video", "mycel-node",
)
PACKAGE_ARGS = [arg for package in PACKAGES for arg in ("-p", package)]
ANSI = re.compile(r"\x1b\[[0-9;]*m")
FAILED = re.compile(r"test (.+?) \.\.\. FAILED")
RESULT = re.compile(r"test result: (ok|FAILED)\. \d+ passed; (\d+) failed;")
RERUN = re.compile(
    r"error: (?:doc)?test failed, to rerun pass `(-p ([\w-]+) "
    r"(--(?:lib|doc|(?:test|bin) [\w][\w-]*)))`"
)
FOOTER = re.compile(r"error: (\d+) targets? failed:")


@dataclass(frozen=True)
class Case:
    header: str
    name: str
    selector: str


def failures(text):
    """Require libtest, Cargo rerun hints and the final failure list to agree."""
    lines = ANSI.sub("", text).splitlines()
    cases, targets, names = [], [], []
    header = None
    failed = False
    for index, line in enumerate(lines):
        if line.startswith("error"):
            if match := FOOTER.fullmatch(line):
                listed = [s.strip() for s in lines[index + 1:] if s.strip()]
                if (not header and cases and int(match[1]) == len(targets)
                        and listed == [f"`{target}`" for target in targets]):
                    return cases
                break
            match = RERUN.fullmatch(line)
            if not match or match[2] not in PACKAGES or not failed:
                break
            targets.append(match[1])
            cases.extend(Case(header, name, match[3]) for name in names)
            header, names, failed = None, [], False
        elif line.lstrip().startswith(("Running ", "Doc-tests ")):
            if header:
                break
            header = line.strip()
        elif match := FAILED.fullmatch(line):
            if not header or failed or match[1] in names:
                break
            names.append(match[1])
        elif line.startswith("test result:"):
            match = RESULT.match(line)
            if not match or not header or failed or int(match[2]) != len(names):
                break
            failed = match[1] == "FAILED"
            if failed != bool(names):
                break
            if not failed:
                header = None
    raise ValueError("no complete, unambiguous set of failed tests to retry")


def run(case):
    # Cargo selects and launches the binary with its own cwd and library paths.
    # Only a validated target selector and a literal libtest filter come from the log.
    name = case.name.removesuffix(" - should panic")
    if not name or name.startswith("-") or "\0" in name:
        raise ValueError("invalid test name")
    cmd = ["cargo", "test", "--config", "scripts/ci/runtime.toml", "--locked", "--no-fail-fast", *PACKAGE_ARGS,
           *case.selector.split()]
    # Rustdoc splits filters on spaces in e.g. "src/lib.rs - example (line 4)".
    # Recheck the docs as a suite and verify this specific example ran below.
    if case.selector != "--doc":
        cmd.extend(["--", "--exact", name])
    if sys.platform == "darwin" and case.selector != "--doc":
        for skip in ("lan_discovery_via_mdns", "one_path_per_interface", "sync_over_an_interface_with_ip_off"):
            cmd.extend(["--skip", skip])
    out = subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, errors="replace")
    if out.returncode:
        if failures(out.stdout) != [case]:
            raise ValueError("unexpected failure during retry")
        return False
    # A zero exit status also occurs when no test matches. Require the exact
    # case under the original Cargo header, including the executable hash.
    current = passed = False
    for line in ANSI.sub("", out.stdout).splitlines():
        if line.lstrip().startswith(("Running ", "Doc-tests ")):
            current, passed = line.strip() == case.header, False
        elif current and line == f"test {case.name} ... ok":
            passed = True
        elif current and passed and re.match(r"test result: ok\. [1-9]\d* passed; 0 failed;", line):
            return True
    raise ValueError("retry did not pass the original test in its original target")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument("--packages", action="store_true", help="print the CI package arguments")
    group.add_argument("log", nargs="?", type=Path)
    parser.add_argument("--dry", action="store_true")
    args = parser.parse_args()
    if args.packages:
        print(*PACKAGE_ARGS)
        return 0
    try:
        cases = failures(args.log.read_text(errors="replace"))
        broken = False
        for case in cases:
            if args.dry:
                print(case.header, case.name)
                continue
            for attempt in range(1, TRIES + 1):
                if run(case):
                    print(f"::warning title=Flaky test::{case.name} passed on retry {attempt}")
                    break
            else:
                print(f"::error title=Failing test::{case.name} failed {TRIES + 1} times")
                broken = True
        return int(broken)
    except (OSError, ValueError) as error:
        print(f"Cannot retry tests: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
