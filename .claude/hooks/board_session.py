#!/usr/bin/env python3
"""SessionStart hook: tell the session where its own board is."""
import json
import os
import sys

from board_path import board_file


def leftovers(board: str) -> str:
    """Boards other sessions left in this folder: named with their status line only, never their content."""
    folder = os.path.dirname(board)
    try:
        others = sorted(f for f in os.listdir(folder) if f.endswith(".md") and os.path.join(folder, f) != board)
    except OSError:
        return ""
    if not others:
        return ""
    items = []
    for name in others:
        status = "status unknown"
        try:
            with open(os.path.join(folder, name), encoding="utf-8") as fh:
                for line in fh:
                    if line.startswith("Round:"):
                        status = line.strip()
                        break
        except OSError:
            pass
        items.append("`{}` ({})".format(name, status))
    return " Leftover boards from other sessions here: {}. Ask the owner, for each, whether to archive it to `.claude/board/archive/` or delete it.".format(", ".join(items))


def main() -> None:
    try:
        payload = json.load(sys.stdin)
        board = board_file(payload)
    except (json.JSONDecodeError, ValueError) as err:
        sys.stderr.write("board_session: {}\n".format(err))
        sys.exit(1)
    status = "exists" if os.path.isfile(board) else "not created yet; /board creates it"
    rule = "Never read or write another session's board."
    in_worktree = (os.sep + os.path.join(".claude", "worktrees") + os.sep) in (payload.get("cwd") or "")
    in_cloud = os.environ.get("CLAUDE_CODE_REMOTE") == "true"
    if in_cloud:
        rule += " Cloud session: this copy is already separate, so skip the worktree step; commit and push the archived board before the session ends."
    elif not os.path.isfile(board) and not in_worktree:
        rule += " Before /board, enter your own worktree (EnterWorktree, named after the feature) and run `sh .claude/scripts/worktree-setup.sh`; the board path then resolves inside that worktree."
    rule += leftovers(board)
    json.dump(
        {
            "hookSpecificOutput": {
                "hookEventName": "SessionStart",
                "additionalContext": "This session's board: `{}` ({}). {}".format(board, status, rule),
            }
        },
        sys.stdout,
    )


if __name__ == "__main__":
    main()
