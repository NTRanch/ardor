#!/usr/bin/env python3
"""Derive ardor's tool census from the contract table of record.

`ardor/src/contracts.rs` is the single source for the advertised
and enforced tool surface (see its module doc and
tests/contract_parity.rs). This script counts the spec entries
in the `specs` vec and the `// group N:` sections above them,
then checks the prose surfaces that state the counts:

- ardor/README.md heading ("The <words> tool groups (N tools)")
- repo README.md ("N tools in M groups")

Usage: python3 tools/check_tool_census.py
Exit 0 when every stated count matches the derived census,
1 otherwise. Stdlib only.
"""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CONTRACTS = ROOT / "ardor" / "src" / "contracts.rs"

WORDS = {
    1: "one", 2: "two", 3: "three", 4: "four", 5: "five", 6: "six",
    7: "seven", 8: "eight", 9: "nine", 10: "ten", 11: "eleven",
    12: "twelve", 13: "thirteen", 14: "fourteen", 15: "fifteen",
    16: "sixteen", 17: "seventeen", 18: "eighteen", 19: "nineteen",
    20: "twenty", 21: "twenty-one", 22: "twenty-two",
    23: "twenty-three", 24: "twenty-four", 25: "twenty-five",
    26: "twenty-six", 27: "twenty-seven", 28: "twenty-eight",
    29: "twenty-nine", 30: "thirty", 31: "thirty-one",
}


def derive():
    src = CONTRACTS.read_text()
    start = src.index("let specs")
    sec = src[start:src.index("];", start)]
    names = re.findall(r'^\s{12}"([a-z_0-9]+)",\s*$', sec, re.M)
    groups = re.findall(r"// group (\S+?):", sec)
    return names, groups


def main() -> int:
    names, groups = derive()
    print(f"contracts.rs: {len(names)} tools, {len(groups)} groups "
          f"({', '.join(groups)})")
    ok = True

    inner = (ROOT / "ardor" / "README.md").read_text()
    m = re.search(r"## The ([\w-]+) tool groups \((\d+) tools\)", inner)
    if not m:
        print("FAIL: ardor/README.md heading not found")
        ok = False
    else:
        word, n = m.group(1), int(m.group(2))
        if n != len(names) or WORDS.get(len(groups)) != word:
            print(f"FAIL: ardor/README.md says {word} groups ({n} tools); "
                  f"contracts.rs derives {len(groups)} groups "
                  f"({len(names)} tools)")
            ok = False

    outer = (ROOT / "README.md").read_text()
    m = re.search(r"(\d+) tools in (\d+) groups", outer)
    if not m:
        print("FAIL: README.md tool/group count not found")
        ok = False
    elif (int(m.group(1)), int(m.group(2))) != (len(names), len(groups)):
        print(f"FAIL: README.md says {m.group(1)} tools in {m.group(2)} "
              f"groups; contracts.rs derives {len(names)} tools in "
              f"{len(groups)} groups")
        ok = False

    print("OK: prose counts match contracts.rs" if ok else "MISMATCH")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
