#!/usr/bin/env python3
"""asset_report — scripted QA gate for an ardor project's asset manifest.

Stdlib only. Usage:
  asset_report.py <project_dir>     reads <project_dir>/assets/asset-manifest.json
  asset_report.py <manifest.json>   reads that manifest file directly

Fails (exit 1) unless:
  - every manifest entry has a non-empty `source` and a non-empty
    `licence` recorded,
  - every entry's `technical_checks_passed` is exactly true,
  - the contact-sheet file named in the manifest header
    (`contact_sheet`) exists on disk (resolved relative to the
    manifest's directory).
Prints one line per failure, or a PASS line. Exit 0 only on a full pass.
"""
from __future__ import annotations

import json
import sys
from pathlib import Path


def resolve_manifest(arg: Path) -> Path:
    if arg.is_dir():
        return arg / "assets" / "asset-manifest.json"
    return arg


def main(argv: list[str]) -> int:
    if len(argv) != 1:
        print(__doc__, file=sys.stderr)
        return 2
    manifest_path = resolve_manifest(Path(argv[0]))
    failures: list[str] = []
    if not manifest_path.is_file():
        print(f"FAIL manifest not found: {manifest_path}")
        return 1
    try:
        manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as exc:
        print(f"FAIL manifest cannot be parsed: {manifest_path}: {exc}")
        return 1
    if not isinstance(manifest, dict):
        print("FAIL manifest is not a JSON object")
        return 1

    contact_sheet = manifest.get("contact_sheet")
    if not isinstance(contact_sheet, str) or not contact_sheet:
        failures.append("manifest header names no contact_sheet file")
    else:
        sheet_path = Path(contact_sheet)
        if not sheet_path.is_absolute():
            sheet_path = manifest_path.parent / sheet_path
        if not sheet_path.is_file():
            failures.append(f"contact sheet not found: {contact_sheet} (resolved: {sheet_path})")

    entries = manifest.get("assets")
    if not isinstance(entries, list) or not entries:
        failures.append("manifest 'assets' must be a non-empty list")
        entries = []
    for entry in entries:
        if not isinstance(entry, dict):
            failures.append(f"manifest entry is not an object: {entry!r}")
            continue
        label = entry.get("id", "<no id>")
        if not isinstance(entry.get("source"), str) or not entry["source"]:
            failures.append(f"entry '{label}': source not recorded")
        if not isinstance(entry.get("licence"), str) or not entry["licence"]:
            failures.append(f"entry '{label}': licence not recorded")
        if entry.get("technical_checks_passed") is not True:
            failures.append(f"entry '{label}': technical_checks_passed is not true")

    if failures:
        for failure in failures:
            print(f"FAIL {failure}")
        print(f"asset_report: {len(failures)} failure(s) in {manifest_path}")
        return 1
    print(f"asset_report: PASS — {len(entries)} entries checked, contact sheet present, in {manifest_path}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
