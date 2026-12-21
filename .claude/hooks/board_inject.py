#!/usr/bin/env python3
"""PreToolUse hook on Agent: force every team member to read the board first.

Rewrites the spawn prompt so the board is the agent's first instruction,
whatever the spawning agent happened to type.
"""
import json
import os
import sys

from board_path import board_file, project_dir

TEAM = {"coder", "tester", "reviewer"}
AUDITOR = "verification-master"

AUDITOR_HEADER = """This session's board: `{board}`.

--- handoff prompt follows ---

"""

HEADER = """FIRST ACTIONS, BEFORE ANYTHING ELSE:

1. Read `{board}` down to the `# ENTRIES` line. That part is your brief —
   CHECKPOINT, GOALS, DO NOT and BUILD. Never read below `# ENTRIES`: it is
   Planner's log, not context.
2. Read `{state}` unless it is already in your context. Its `Landed` section is
   what must not be rebuilt; its `Blocked` section is what must not be started.

Do not ask for context and do not infer it from the prompt below — the prompt is
only a pointer to which slice of the board is yours.

If the board is missing or its BUILD section is empty, stop and return
`BLOCKED: no BUILD on board`.

--- handoff prompt follows ---

"""


def main() -> None:
    try:
        payload = json.load(sys.stdin)
    except (json.JSONDecodeError, ValueError) as err:
        # Never fail quietly: an un-injected agent would run with no context.
        sys.stderr.write("board_inject: unreadable hook input: {}\n".format(err))
        sys.exit(1)

    tool_input = payload.get("tool_input") or {}
    agent = (tool_input.get("subagent_type") or "").strip()
    if agent not in TEAM and agent != AUDITOR:
        return

    try:
        board = board_file(payload)
    except ValueError as err:
        sys.stderr.write("board_inject: {}\n".format(err))
        sys.exit(1)
    project = project_dir(payload)
    state = os.path.join(project, "STATE.md")

    prompt = tool_input.get("prompt") or ""
    if "--- handoff prompt follows ---" in prompt:
        return  # already headed: leave the input untouched so auto mode's approval still applies
    updated = dict(tool_input)
    if agent == AUDITOR:
        # The auditor also runs before any board exists, so it only gets the path.
        if not os.path.isfile(board):
            return
        header = AUDITOR_HEADER.format(board=board)
    else:
        header = HEADER.format(board=board, state=state)
    updated["prompt"] = header + (tool_input.get("prompt") or "")

    json.dump(
        {
            "hookSpecificOutput": {
                "hookEventName": "PreToolUse",
                "updatedInput": updated,
                "systemMessage": "board -> {}".format(agent),
            }
        },
        sys.stdout,
    )


if __name__ == "__main__":
    main()
