#!/bin/bash
# Scoped PreToolUse hook for the github-progress subagent ONLY.
# Referenced from github-progress.md frontmatter, so it has zero effect
# on the main conversation or any other subagent.
#
# SAFE_PATTERN: runs without asking.
# Everything else that starts with "git " falls through to a block, which
# feeds a message back to Claude telling it to ask the user first.
#
# EDIT THIS to match your branch-protection workflow: e.g. deny push to
# main/master outright instead of asking, since your remote would reject
# it anyway; allow push only to feature/* branches; etc.

INPUT=$(cat)
COMMAND=$(echo "$INPUT" | jq -r '.tool_input.command // empty')

if [ -z "$COMMAND" ]; then
  exit 0
fi

# Only police git commands; let everything else (ls, cat, etc.) through.
if ! echo "$COMMAND" | grep -qE '^\s*git\b'; then
  exit 0
fi

SAFE_PATTERN='^\s*git\s+(status|diff|log|add|fetch|commit)\b'

if echo "$COMMAND" | grep -qE "$SAFE_PATTERN"; then
  exit 0
fi

# The stash list is shared by every worktree: only a tagged push and a listing are safe.
# Bare `git stash` / `git stash pop` could take another session's changes.
if echo "$COMMAND" | grep -qE '^\s*git\s+stash\s+(list\b|push\b.*\s-m\s)'; then
  exit 0
fi

# --- Branch-protection example (edit to match your workflow) ---
# Hard-deny direct pushes to main/master, no matter what:
if echo "$COMMAND" | grep -qE '^\s*git\s+push\b.*\b(main|master)\b'; then
  echo "Blocked: direct push to main/master is never allowed. Open a PR instead." >&2
  exit 2
fi

# Everything else risky (push, reset, rebase, merge, revert, checkout,
# switch, restore, cherry-pick, force flags, branch -D, tag -d, clean):
echo "Blocked: '$COMMAND' needs explicit user permission first. Ask the user before running this, or wait for them to approve it in chat." >&2
exit 2
