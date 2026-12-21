#!/usr/bin/env python3
"""SubagentStop hook: append a finished subagent's final message to the board.

The agents never write to the board themselves — this does it for them, so a
handoff cannot be forgotten or paraphrased.
"""
import datetime
import json
import os
import sys

from board_path import board_file

# Only these agents leave a trace. Search and utility agents would just be noise.
RECORDED = {"coder", "tester", "reviewer", "verification-master"}

# A FIX cycle re-runs all three agents, so the board grows by three entries each
# round. Keep each entry small enough that three rounds still fit in context.
MAX_CHARS = 4000


def main() -> None:
    try:
        payload = json.load(sys.stdin)
    except (json.JSONDecodeError, ValueError) as err:
        # Never fail quietly: a silent board is worse than a noisy one.
        sys.stderr.write("board_write: unreadable hook input: {}\n".format(err))
        sys.exit(1)

    agent = (payload.get("agent_type") or "").strip()
    if agent not in RECORDED:
        return

    message = (payload.get("last_assistant_message") or "").strip()
    if not message:
        return

    if len(message) > MAX_CHARS:
        message = message[:MAX_CHARS] + "\n\n[truncated by board_write hook]"

    try:
        board = board_file(payload)
    except ValueError as err:
        sys.stderr.write("board_write: {}\n".format(err))
        sys.exit(1)

    # Never create the board. /verify runs on the premise before any board
    # exists; creating one here would leave a headless file that blocks /board.
    if not os.path.isfile(board):
        return

    stamp = datetime.datetime.now().strftime("%Y-%m-%d %H:%M")
    entry = "\n\n## [{}] {}\n\n{}\n".format(agent, stamp, message)

    with open(board, "a", encoding="utf-8") as handle:
        handle.write(entry)

    json.dump(
        {
            "hookSpecificOutput": {
                "hookEventName": "SubagentStop",
                "systemMessage": "board <- {}".format(agent),
            }
        },
        sys.stdout,
    )


if __name__ == "__main__":
    main()
