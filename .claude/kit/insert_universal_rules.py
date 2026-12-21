#!/usr/bin/env python3
"""Install-time helper: insert the universal rules into CLAUDE.md's Working rules.

Anchors on the "## Domain" heading that follows the Working rules section, so the
rules land inside Working rules rather than at the end of the file.
"""
import sys

MARKER = "\n## Domain"


def main() -> None:
    target, rules = sys.argv[1], sys.argv[2]
    src = open(target, encoding="utf-8").read()
    add = open(rules, encoding="utf-8").read().rstrip()

    if MARKER not in src:
        sys.exit('CLAUDE.md: "## Domain" heading not found, refusing to guess')

    open(target, "w", encoding="utf-8").write(
        src.replace(MARKER, "\n" + add + "\n" + MARKER, 1)
    )


if __name__ == "__main__":
    main()
