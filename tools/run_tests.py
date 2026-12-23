#!/usr/bin/env python3
"""Run standalone unittest suites (and optional pack verification) concurrently."""

from __future__ import annotations

import argparse
import os
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TESTS_DIR = ROOT / "tests"


def discover_suites(packs_dir: Path | None) -> list[tuple[str, list[str]]]:
    suites: list[tuple[str, list[str]]] = []
    if packs_dir is not None:
        suites.append(
            (
                "tests/test_packs.py",
                [sys.executable, "tests/test_packs.py", str(packs_dir)],
            )
        )
    for path in sorted(TESTS_DIR.glob("test_*.py")):
        if path.name == "test_packs.py":
            continue
        module = f"tests.{path.stem}"
        suites.append((module, [sys.executable, "-m", "unittest", module]))
    return suites


def run_suite(item: tuple[str, list[str]]) -> tuple[str, int, str, str]:
    name, cmd = item
    proc = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True, check=False)
    return name, proc.returncode, proc.stdout, proc.stderr


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--packs-dir",
        type=Path,
        default=None,
        help="Built packs directory to verify with tests/test_packs.py.",
    )
    args = parser.parse_args(argv)

    suites = discover_suites(args.packs_dir)
    if not suites:
        print("run_tests: no test suites found", file=sys.stderr)
        return 1

    workers = min(len(suites), os.cpu_count() or 4)
    with ThreadPoolExecutor(max_workers=workers) as pool:
        results = list(pool.map(run_suite, suites))

    failures: list[str] = []
    for name, code, stdout, stderr in results:
        status = "ok" if code == 0 else f"failed (exit {code})"
        print(f"== {name}: {status} ==")
        if stdout:
            sys.stdout.write(stdout)
            if not stdout.endswith("\n"):
                sys.stdout.write("\n")
        if stderr:
            sys.stderr.write(stderr)
            if not stderr.endswith("\n"):
                sys.stderr.write("\n")
        if code != 0:
            failures.append(name)

    if failures:
        print(f"run_tests: failed: {', '.join(failures)}", file=sys.stderr)
        return 1
    print(f"run_tests: OK ({len(results)} suite(s))")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
