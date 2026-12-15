"""Run Cargo test targets in two groups, with separate media and doctest runs.

Cargo owns every invocation, including cwd, feature resolution and loader paths.
Keep one full package selection, one build directory, and one log per process.
"""
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import time
from threading import Event


def plan(metadata, packages):
    """Return batches of disjoint Cargo selectors, falling back to Cargo's defaults."""
    selected = {p["name"]: p for p in metadata["packages"] if p["name"] in packages}
    if set(selected) != set(packages):
        raise ValueError("the selected packages are missing from the workspace")
    runtime, network, media = ["--lib"], [], []
    names = set()
    for package, crate in selected.items():
        for target in crate["targets"]:
            if target["kind"] == ["lib"]:
                if not target["test"]:
                    return [[("default", [])]]
                continue
            if not target["test"]:
                continue
            name = target["name"]
            # Explicit selectors can change feature-gated or custom targets.
            # A novel layout must never silently drop even one target.
            if (target["kind"] != ["test"] or target.get("required-features")
                    or not re.fullmatch(r"[A-Za-z0-9_][A-Za-z0-9_-]*", name) or name in names):
                return [[("default", [])]]
            names.add(name)
            # Keep bandwidth and radio measurements serial. Pair them with
            # unit and correctness tests. Audio latency and video need the
            # machine to themselves, including on the smaller hosted runners.
            lane = runtime
            if package == "mycel-net" and name not in {"blob_security", "blobs", "chunks", "phase0", "relay"}:
                lane = network
            elif package in {"mycel-call", "mycel-video"}:
                lane = media
            lane.extend(["--test", name])
    if not network or not media:
        return [[("default", [])]]
    return [[("runtime", runtime), ("network", network)], [("media", media)], [("docs", ["--doc"])]]


def run(packages, skip):
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--format-version=1", "--locked", "--no-deps"]
    ))
    batches = plan(metadata, packages)
    base = ["cargo", "test", "--locked", "--no-fail-fast"]
    for package in packages:
        base.extend(["-p", package])
    # Compile all default targets (including examples) before parallel execution.
    # The compiler report belongs to this one complete build. Compilation errors
    # are fatal and never eligible for a flaky-test retry.
    subprocess.run([*base, "--no-run", "--timings"], check=True)

    started = Event()

    def execute(job):
        name, selectors = job
        if name == "network":
            started.wait()
        log = Path(directory) / f"{name}.log"
        print(f"Running {name} tests", flush=True)
        start = time.monotonic()
        command = [*base, *selectors, "--", *skip]
        try:
            with log.open("wb") as output, subprocess.Popen(
                command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT
            ) as result:
                for line in result.stdout:
                    output.write(line)
                    # Wait until Cargo has released the shared build lock.
                    # A missing header just makes these tests run serially.
                    if name == "runtime" and b"Running" in line and b"unittests" in line:
                        started.set()
        finally:
            if name == "runtime":
                started.set()
        elapsed = time.monotonic() - start
        print(f"{name} tests finished in {elapsed:.1f}s", flush=True)
        return result.returncode, log

    failed = []
    with tempfile.TemporaryDirectory() as directory, ThreadPoolExecutor(max_workers=2) as workers:
        for batch in batches:
            # Print complete logs in order. Keep the retry parser's input
            # independent of any concurrent process, even on Windows.
            for code, log in workers.map(execute, batch):
                sys.stdout.buffer.write(log.read_bytes())
                sys.stdout.buffer.flush()
                if code:
                    failed.append(log)
        # Never run a retry alongside another test, especially the timing tests.
        retry = Path(__file__).with_name("retry-failed.py")
        results = [subprocess.run([sys.executable, str(retry), str(log)]).returncode for log in failed]
        return int(any(results))


if __name__ == "__main__":
    packages = sys.argv[1:]
    if not packages or packages[::2] != ["-p"] * len(packages[1::2]):
        raise SystemExit("expected -p package pairs")
    skip = []
    # Hosted macOS cannot answer the Local Network permission prompt.
    if sys.platform == "darwin":
        for name in ("lan_discovery_via_mdns", "one_path_per_interface", "sync_over_an_interface_with_ip_off"):
            skip.extend(["--skip", name])
    sys.exit(run(packages[1::2], skip))
