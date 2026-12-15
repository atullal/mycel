"""Select native and Rust jobs from a PR's entire test-merge diff.

Every other event and any unrecognized input take the full path. Output
contains only fixed identifiers, never text supplied by a contributor.
"""
import os
import subprocess
from pathlib import PurePosixPath

PLATFORMS = ("android", "apple", "linux")
ALL = frozenset((*PLATFORMS, "rust"))


def affected(paths):
    jobs = set()
    seen = False
    for path in paths:
        seen = True
        parts = PurePosixPath(path).parts
        if not parts or ".." in parts or path.startswith("/") or "\\" in path:
            return ALL
        # Shared inputs, toolchains, CI logic, manifests and unrecognized
        # locations fall through to ALL. Do not exempt a file by suffix alone.
        if path.endswith((".rs", "/Cargo.toml", "/Cargo.lock")):
            return ALL
        if len(parts) == 1 and path.endswith(".md"):
            continue
        if parts[0] == "docs" and path.endswith((".md", ".png")):
            continue
        if parts[0] == "site" or path.startswith(".github/ISSUE_TEMPLATE/"):
            continue
        if path in (".github/PULL_REQUEST_TEMPLATE.md", ".github/workflows/site.yml"):
            continue
        if path.startswith(("packages/sdk/", "apps/messaging/", "apps/host/src/")) and (
            path.endswith((".ts", ".tsx", ".css", ".md"))
        ):
            continue
        if len(parts) >= 3 and parts[0] == "apps" and parts[1] in PLATFORMS:
            jobs.add(parts[1])
            continue
        if path.startswith("services/wake/"):
            jobs.add("linux")  # The Linux job runs the wake service suite.
            continue
        return ALL
    return frozenset(jobs) if seen else ALL


def choose(event, base, git):
    if event != "pull_request" or not base:
        return ALL
    # Refuse an unexpected checkout. In particular, a fork's head or a
    # single-parent checkout is not the integration result being tested.
    parents = git("rev-parse", "HEAD^1", "HEAD^2").splitlines()
    if len(parents) != 2 or parents[0] != base.encode("ascii"):
        return ALL
    raw = git("diff", "--no-renames", "--name-only", "-z", "HEAD^1", "HEAD", "--")
    if not raw.endswith(b"\0"):
        return ALL
    return affected(os.fsdecode(name) for name in raw[:-1].split(b"\0"))


def main():
    def git(*args):
        return subprocess.check_output(["git", *args])

    jobs = choose(os.environ["GITHUB_EVENT_NAME"], os.environ.get("BASE"), git)
    platforms = ",".join(p for p in PLATFORMS if p in jobs)
    with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as out:
        print("rust=" + str("rust" in jobs).lower(), file=out)
        print("native=" + (platforms or "none"), file=out)
    with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as out:
        print("### Build selection", file=out)
        print("Rust workspace tests and lint:", "selected" if "rust" in jobs else "unchanged", file=out)
        print("\nNative builds:", platforms or "unchanged", file=out)


if __name__ == "__main__":
    main()
