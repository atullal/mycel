"""Choose jobs from the entire tested diff, including both sides of renames.

Manual runs, releases and unrecognized inputs take the full path. Output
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
        # The spelling dictionary is only read by the always-run spelling job.
        if path == "_typos.toml":
            continue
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
            # The Debian package installs the Mac PNGs directly.
            if path.startswith("apps/apple/MacIcons.xcassets/"):
                jobs.add("linux")
            jobs.add(parts[1])
            continue
        if path.startswith("services/wake/"):
            jobs.add("linux")  # The Linux job runs the wake service suite.
            continue
        return ALL
    return frozenset(jobs) if seen else ALL


def docs_only(paths):
    return bool(paths) and all(
        path in ("README.md", "CHANGELOG.md", "CONTRIBUTING.md", "CODE_OF_CONDUCT.md",
                 "SECURITY.md", ".github/PULL_REQUEST_TEMPLATE.md")
        or (path.startswith("docs/") and path.endswith(".md"))
        or (path.startswith("docs/screenshots/") and path.endswith(".png"))
        for path in paths
    )


def selection(event, base, git):
    if event not in ("pull_request", "push", "merge_group") or not base:
        return ALL, False
    # A PR checkout must be the test merge. For pushes we can compare only
    # when the previous tip is the direct parent (including squash merges).
    parents = git("rev-list", "--parents", "-1", "HEAD").split()[1:]
    if not parents or parents[0] != base.encode("ascii"):
        return ALL, False
    if event == "pull_request" and len(parents) != 2:
        return ALL, False
    raw = git("diff", "--no-renames", "--name-only", "-z", "HEAD^1", "HEAD", "--")
    if not raw.endswith(b"\0"):
        return ALL, False
    paths = [os.fsdecode(name) for name in raw[:-1].split(b"\0")]
    if docs_only(paths):
        return frozenset(), True
    if event != "pull_request":
        return ALL, False
    return affected(paths), False


def main():
    def git(*args):
        return subprocess.check_output(["git", *args])

    jobs, docs = selection(os.environ["GITHUB_EVENT_NAME"], os.environ.get("BASE"), git)
    platforms = ",".join(p for p in PLATFORMS if p in jobs)
    with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as out:
        print("docs_only=" + str(docs).lower(), file=out)
        print("rust=" + str("rust" in jobs).lower(), file=out)
        print("native=" + (platforms or "none"), file=out)
    with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as out:
        print("### Build selection", file=out)
        if docs:
            print("Documentation only. Check README assets, spelling and PR policy.", file=out)
        print("Rust workspace tests and lint:", "selected" if "rust" in jobs else "unchanged", file=out)
        print("\nNative builds:", platforms or "unchanged", file=out)


if __name__ == "__main__":
    main()
