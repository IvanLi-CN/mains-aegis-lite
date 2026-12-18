#!/usr/bin/env python3
"""Fail if project-authored documents use board designators.

Designators are collected from the imported netlists, which are the only
files allowed to carry them. Every other tracked Markdown file must identify
parts by part number, net name and pin number instead. Vendor documents and
extracted texts under docs/datasheets/ are exempt; project-written READMEs
in that tree are still checked.
"""

from __future__ import annotations

import json
import re
import subprocess
import sys
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
NETLIST_DIR = ROOT / "hardware" / "netlist"
NETLISTS = ("bms.enet", "power.enet", "panel.enet")

# Vendor documents are imported verbatim, including their own designators in
# schematic and application figures. README.md allows them to keep that text,
# but the READMEs written for each folder are project-authored and checked.
IMPORTED_PREFIXES = ("docs/datasheets/",)

# `SW1` and `SW2` are net names on the power board but designators for the
# buttons on the other two boards, so the exemption is per file, not global.
NET_NAME_ALLOWLIST = {"hardware/netlist/DESIGN-power.md": {"SW1", "SW2"}}


def netlist_designators() -> set[str]:
    found: set[str] = set()
    for name in NETLISTS:
        with open(NETLIST_DIR / name, encoding="utf-8") as handle:
            data = json.load(handle)
        for component in data["components"].values():
            found.add(component["props"]["Designator"])
    return found


def tracked_markdown() -> list[Path]:
    out = subprocess.run(
        ["git", "-C", str(ROOT), "ls-files", "*.md"],
        capture_output=True,
        text=True,
        check=True,
    ).stdout
    return [ROOT / line for line in out.split() if line]


def main() -> int:
    designators = netlist_designators()
    alternation = "|".join(sorted(map(re.escape, designators), key=len, reverse=True))
    # A designator is a whole token: not part of a longer identifier, a path,
    # a cell reference, or a superscripted bus name such as I²C1.
    pattern = re.compile(r"(?<![A-Za-z0-9_./²-])(" + alternation + r")(?![A-Za-z0-9_-])")

    hits: Counter[tuple[str, str]] = Counter()
    detail: list[str] = []
    for path in tracked_markdown():
        # Imported netlists are JSON, so they never reach this loop; the design
        # documents sit in the same directory and must be checked.
        rel = str(path.relative_to(ROOT))
        if rel.startswith(IMPORTED_PREFIXES) and path.name != "README.md":
            continue
        allowed = NET_NAME_ALLOWLIST.get(rel, set())
        if not path.exists():
            continue
        text = path.read_text(encoding="utf-8")
        for lineno, line in enumerate(text.splitlines(), start=1):
            for match in pattern.finditer(line):
                token = match.group(1)
                if token in allowed:
                    continue
                hits[(rel, token)] += 1
                detail.append(f"{rel}:{lineno}: {token}")

    if not hits:
        print(f"no designators outside netlists ({len(designators)} checked)")
        return 0

    for line in detail:
        print(line)
    print(f"\n{len(detail)} occurrence(s) across {len(hits)} file/token pair(s)")
    print("use part number + net name + pin number instead")
    return 1


if __name__ == "__main__":
    sys.exit(main())
