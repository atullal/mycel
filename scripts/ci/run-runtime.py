"""Run two parallel groups, then timing-sensitive tests and doctests.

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
    runtime, network, timing = ["--lib"], [], []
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
            # A second Cargo process competing for CPU can change the
            # single-link baseline halfway through the comparison. Run
            # aggregate and the audio/video suites one executable at a time.
            lane = runtime
            if package in {"mycel-call", "mycel-video"} or (package, name) == ("mycel-net", "aggregate"):
                lane = timing
            elif package == "mycel-net" and name not in {"blob_security", "blobs", "chunks", "phase0", "relay"}:
                lane = network
            lane.extend(["--test", name])
    if not network or not timing:
        return [[("default", [])]]
    return [[("runtime", runtime), ("network", network)], [("timing", timing)], [("docs", ["--doc"])]]


def build_plan(metadata, packages):
    """Link four node suites once, retaining the normal Cargo plan on layout changes."""
    batches = plan(metadata, packages)
    if len(batches) != 3 or "mycel-node" not in packages:
        return batches, []
    node = next(p for p in metadata["packages"] if p["name"] == "mycel-node")
    tests = Path(node["manifest_path"]).parent / "tests"
    combined = "node_contacts_ci"
    members = ("contact_codes", "group_invites", "keeper_preferences", "message_visibility")
    if any(t["name"] == combined for p in metadata["packages"] if p["name"] != "mycel-node"
           and p["name"] in packages for t in p["targets"] if t["kind"] == ["test"]):
        return batches, []
    targets = {t["name"]: t for t in node["targets"] if t["kind"] == ["test"]}
    for name in (*members, combined):
        target = targets.get(name)
        if (not target or target["test"] != (name != combined)
                or target.get("required-features") or Path(target["src_path"]) != tests / f"{name}.rs"):
            return batches, []
    # Reject drift between the bundled modules and the targets they replace.
    if (tests / f"{combined}.rs").read_text().splitlines() != [f"mod {m};" for m in members]:
        raise ValueError("update the combined node test modules and build plan together")
    flags = batches[0][0][1]
    for name in members:
        i = flags.index(name)
        del flags[i - 1:i + 1]
    flags.extend(["--test", combined])
    build = [flag for batch in batches[:2] for _, selectors in batch for flag in selectors]
    return batches, build


def run(packages, skip):
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--format-version=1", "--locked", "--no-deps"]
    ))
    batches, build = build_plan(metadata, packages)
    package_args = [flag for package in packages for flag in ("-p", package)]
    config = ["--config", "scripts/ci/runtime.toml"]
    base = ["cargo", "test", *config, "--locked", "--no-fail-fast", *package_args]
    # Explicit test selectors omit the default example builds. Build them
    # as normal binaries so Cargo still checks their main functions.
    # Never retry a compilation error. Keep timings on the test build.
    subprocess.run([*base, "--no-run", "--timings", *build], check=True)
    if build:
        subprocess.run(["cargo", "build", *config, "--locked", "--examples", *package_args], check=True)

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
