#!/bin/bash
# Re-applies the universal working rules to CLAUDE.md.
#
# The agents, hooks, board and commands all live in .claude/ and look after
# themselves. The only piece that lives inside a file you edit by hand is the
# block of universal rules in CLAUDE.md — this restores it if it gets lost.
#
# Safe to run any time: it does nothing if the rules are already there.
set -euo pipefail

REPO="$(cd "$(dirname "$0")/../.." && pwd)"
KIT="$REPO/.claude/kit"

if grep -q "Board is the context" "$REPO/CLAUDE.md"; then
  echo "CLAUDE.md already has the universal rules. Nothing to do."
  exit 0
fi

cp "$REPO/CLAUDE.md" "$REPO/CLAUDE.md.bak-$(date +%Y%m%d-%H%M%S)"
/usr/bin/python3 "$KIT/insert_universal_rules.py" \
  "$REPO/CLAUDE.md" "$KIT/UNIVERSAL_RULES.md"
echo "Restored. Backup written alongside CLAUDE.md."
