#!/usr/bin/env python3
"""Repeat high-value Mycel regressions against temporary profiles and simulated radios."""
import argparse
import json
import re
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
# A missing/renamed test must fail the evaluation instead of silently running zero tests.
CASES = [
    ("incomplete preferences fail closed", "mycel-node", "--lib", ["incomplete_resource_preferences"], 1),
    ("wake preference integrity", "mycel-native", "--lib", ["wake_preferences_upgrade"], 1),
    ("live forwarding consent", "mycel-net", "--lib", ["forwarding_switch_only_stops_other_peoples_traffic"], 1),
    ("multi-hop routing", "mycel-net", "--test mesh", [
        "line_a_b_c_syncs_through_a_non_member", "five_device_line_latency_per_hop",
        "route_heals_when_a_middle_device_leaves", "hops_over_peer_wifi_and_bluetooth",
    ], 4),
    ("first connection, budgets and disconnected courier", "mycel-node", "--lib", ["runtime::return_tests::"], 4),
    ("group code expiry", "mycel-node", "--lib", ["group_invites::tests::"], 2),
    ("group admission", "mycel-node", "--test group_invites", [], 3),
    ("linked profiles", "mycel-node", "--test device_link", [], 10),
    ("notes, recovery and local permissions", "mycel-node", "--test recovery", [], 3),
    ("native onboarding", "mycel-native", "--lib", ["onboarding_never_defaults_to_the_host_name"], 1),
]


def evaluate(case, iteration):
    name, package, target, filters, minimum = case
    cmd = ["cargo", "test", "--locked", "-p", package, *target.split(), "--", "--test-threads=1", *filters]
    started = time.monotonic()
    result = subprocess.run(cmd, cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    elapsed = round(time.monotonic() - started, 2)
    matches = re.findall(r"test result: ok\. (\d+) passed", result.stdout)
    count = sum(map(int, matches))
    success = result.returncode == 0 and count >= minimum
    print(f"{iteration}  {'PASS' if success else 'FAIL'}  {name}  ({count} passed, {elapsed}s)", flush=True)
    if not success:
        print(result.stdout[-4000:], file=sys.stderr)
    return dict(case=name, iteration=iteration, passed=count, success=success, elapsed_seconds=elapsed)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--backlog", action="store_true", help="also carry 1,000 texts across two disconnected radios")
    parser.add_argument("--rounds", type=int, choices=range(1, 21), default=2)
    parser.add_argument("--json", type=Path, help="write a summary without peer data or logs")
    args = parser.parse_args()
    cases = list(CASES)
    if args.backlog:
        cases.append(("1,000 delayed texts and signed receipts", "mycel-node", "--lib",
                      ["--ignored", "--exact", "runtime::return_tests::disconnected_courier_delivers_a_thousand_texts_once"], 1))
    results = []
    for iteration in range(1, args.rounds + 1):
        for case in cases:
            results.append(evaluate(case, iteration))
    if args.json:
        args.json.write_text(json.dumps(results, indent=2) + "\n", encoding="utf8")
    return 0 if all(row["success"] for row in results) else 1


if __name__ == "__main__":
    sys.exit(main())
