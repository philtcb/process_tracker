#!/bin/sh
# SessionStart hook: fetches dependencies in a Claude Code cloud session (a fresh clone).
# Does nothing on the Mac, where cargo's own cache is shared by every worktree.
[ "$CLAUDE_CODE_REMOTE" = "true" ] || exit 0
cd "${CLAUDE_PROJECT_DIR:-.}" || exit 1
[ -f Cargo.toml ] || exit 0
if ! command -v cargo >/dev/null 2>&1; then
  echo "cloud-setup: cargo is not installed in this environment" >&2
  exit 0
fi
cargo fetch >/tmp/cloud-setup-cargo.log 2>&1 \
  || echo "cloud-setup: cargo fetch failed (log: /tmp/cloud-setup-cargo.log)" >&2
exit 0
