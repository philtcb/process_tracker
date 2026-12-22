#!/usr/bin/env python3
"""PreToolUse hook on Bash: refuse a verification run that already passed.

Re-running `cargo check`, `cargo test`, `cargo clippy` or `swift test` is only
waste when nothing has changed since the last run. A late-run duplicate is the
expensive kind: the call re-sends a context that has grown all run, so the
identical check costs several times what it cost the first time.

So this denies a repeat only when BOTH hold:
  - the same verification command ran before, for this same agent, and
  - no source file in the project has changed since that run.

Anything else — a different command, or an edit in between — passes through.
"""
import hashlib
import json
import os
import sys

STATE_ROOT = os.path.expanduser("~/.claude/hook-state/process_tracker")

# Only these are deduped: "<tool> <subcommand>" pairs that verify, never build artifacts to ship.
VERIFY_COMMANDS = (
    ("cargo", "check"),
    ("cargo", "test"),
    ("cargo", "clippy"),
    ("swift", "build"),
    ("swift", "test"),
    ("xcodebuild", "test"),
)

# Folders that hold build output, records or docs, never source.
SKIP_DIRS = {".git", "target", ".build", "DerivedData", ".claude", "docs", "node_modules"}


def agent_key(payload):
    """One bucket per agent. Each subagent writes its own transcript, so that
    path separates a subagent from the main thread and from its siblings."""
    for field in ("agent_id", "agentId"):
        if payload.get(field):
            return str(payload[field])
    transcript = payload.get("transcript_path")
    if transcript:
        return os.path.basename(str(transcript)).replace(os.sep, "_")
    return str(payload.get("session_id", "unknown"))


def is_verification(command):
    words = command.split()
    return any(
        tool in words and sub in words[words.index(tool) + 1:]
        for tool, sub in VERIFY_COMMANDS
    )


def source_fingerprint(project_dir):
    """Cheap stand-in for "has anything changed": the mtimes of every source file."""
    digest = hashlib.sha256()
    for root, dirs, files in os.walk(project_dir):
        dirs[:] = sorted(d for d in dirs if d not in SKIP_DIRS)
        for name in sorted(files):
            path = os.path.join(root, name)
            try:
                digest.update(path.encode("utf-8", "replace"))
                digest.update(str(os.path.getmtime(path)).encode("ascii"))
            except OSError:
                continue
    return digest.hexdigest()


def main():
    try:
        payload = json.load(sys.stdin)
    except (json.JSONDecodeError, ValueError):
        return  # Never block real work because the hook could not parse input.

    command = " ".join((payload.get("tool_input") or {}).get("command", "").split())
    if not command or not is_verification(command):
        return

    from board_path import project_dir as resolve_project
    project_dir = resolve_project(payload)
    key = agent_key(payload)
    state_path = os.path.join(STATE_ROOT, key + ".verify.json")

    try:
        os.makedirs(STATE_ROOT, exist_ok=True)
        with open(state_path) as handle:
            seen = json.load(handle)
    except (OSError, ValueError):
        seen = {}

    fingerprint = source_fingerprint(project_dir)
    command_id = hashlib.sha256(command.encode("utf-8")).hexdigest()[:16]

    tool_use_id = payload.get("tool_use_id")
    entry = seen.get(command_id)
    if isinstance(entry, str):
        entry = {"fingerprint": entry, "tool_use_id": None}
    same_call = tool_use_id is not None and entry is not None and entry.get("tool_use_id") == tool_use_id

    if entry is not None and entry.get("fingerprint") == fingerprint and not same_call:
        print(json.dumps({
            "hookSpecificOutput": {
                "hookEventName": "PreToolUse",
                "permissionDecision": "deny",
                "permissionDecisionReason": (
                    "Already run in this agent's session, and no source file "
                    "has changed since: `{}`. Re-running it costs a full "
                    "context re-send to re-confirm a result you already have. "
                    "Use the earlier result. If you believe files did change, "
                    "say so in your report rather than retrying."
                ).format(command),
            }
        }))
        return

    seen[command_id] = {"fingerprint": fingerprint, "tool_use_id": tool_use_id}
    try:
        with open(state_path, "w") as handle:
            json.dump(seen, handle)
    except OSError:
        pass


if __name__ == "__main__":
    main()
