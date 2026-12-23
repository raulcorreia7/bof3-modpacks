"""Shift-left guard asserting unified schema = 1 / api = 1 across bof3-modpacks."""

from __future__ import annotations

import re
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent

SCAN_DIRS = ("docs", "packs", "examples", "tools")
SCAN_FILES = ("README.md", "AGENTS.md")

SKIP_RELATIVE = {
    "CHANGELOG.md",
    "tests/test_single_schema.py",
}

FORBIDDEN_PATTERNS = (
    re.compile(r"\bschema_version\s*=\s*[2-9]\b"),
    re.compile(r"\bschema\s*=\s*[2-9]\b"),
    re.compile(r"\bSCHEMA\s*=\s*[2-9]\b"),
    re.compile(r"\bapi_version\s*=\s*[2-9]\b"),
    re.compile(r"\bapi\s*=\s*[2-9]\b"),
    re.compile(r"\bPack\s+v2\b", re.IGNORECASE),
    re.compile(r"\bmod\s+api\s+v2\b", re.IGNORECASE),
    re.compile(r"\bapi\s+v2\b", re.IGNORECASE),
    re.compile(r"\bschema\s+v2\b", re.IGNORECASE),
)

ALLOWED_LINE_MARKERS = (
    "assertRaises",
    "assertIn",
    "assertFalse",
    "assertEqual",
    "Reject ",
    "bad.write_text",
)


def scan_text(rel_path: str, text: str) -> list[str]:
    """Return human-readable violations for non-1 schema or mod API declarations."""
    if rel_path in SKIP_RELATIVE:
        return []
    violations: list[str] = []
    for lineno, line in enumerate(text.splitlines(), 1):
        if any(marker in line for marker in ALLOWED_LINE_MARKERS):
            continue
        for pattern in FORBIDDEN_PATTERNS:
            if pattern.search(line):
                violations.append(f"{rel_path}:{lineno}: {line.strip()}")
                break
    return violations


def scan_repo(root: Path) -> list[str]:
    violations: list[str] = []
    candidates: list[Path] = []
    for name in SCAN_FILES:
        path = root / name
        if path.is_file():
            candidates.append(path)
    candidates.extend(sorted(root.glob("*.py")))
    for rel_dir in SCAN_DIRS:
        base = root / rel_dir
        if base.is_dir():
            candidates.extend(sorted(p for p in base.rglob("*") if p.is_file()))
    for entry in candidates:
        rel = entry.relative_to(root).as_posix()
        if rel in SKIP_RELATIVE or rel.startswith("build/"):
            continue
        if entry.suffix.lower() not in {".md", ".py", ".toml", ".luau", ".txt"}:
            continue
        text = entry.read_text(encoding="utf-8", errors="ignore")
        violations.extend(scan_text(rel, text))
    return violations


class SingleSchemaGuardTest(unittest.TestCase):
    def test_rejects_synthetic_non_one_declarations(self) -> None:
        for sample in (
            "schema_version = 2",
            "api = 2",
            "Pack v2",
            "SCHEMA = 2",
            "mod api v2",
        ):
            self.assertTrue(scan_text("docs/example.md", sample), sample)
        self.assertEqual(
            scan_text("docs/example.md", "schema = 1\nschema_version = 1\n"), []
        )

    def test_repo_has_no_non_one_schema_or_mod_api_drift(self) -> None:
        self.assertTrue((REPO_ROOT / "README.md").is_file())
        self.assertTrue((REPO_ROOT / "packs").is_dir())
        violations = scan_repo(REPO_ROOT)
        self.assertEqual(
            violations,
            [],
            "Found non-1 schema/mod-API declarations:\n" + "\n".join(violations),
        )


if __name__ == "__main__":
    unittest.main()
