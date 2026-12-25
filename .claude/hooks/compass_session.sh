#!/bin/sh
# SessionStart hook: reminds every new session to run the Session compass (compass/RULES.md).
[ -f "${CLAUDE_PROJECT_DIR:-.}/compass/RULES.md" ] || exit 0
cat <<'MSG'
Session compass: follow compass/RULES.md for this whole session. First set up your own Session compass record (a live page from compass/index.html when you have artifact tools, otherwise compass/session-data.js), propose the main focus and 1-3 "done when" checks, and wait for the owner's OK before doing other work. Update the record before ending every response.
MSG
