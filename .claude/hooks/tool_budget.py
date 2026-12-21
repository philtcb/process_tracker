#!/usr/bin/env python3
"""PreToolUse hook on every tool: a soft budget on tool calls per agent.

Cost is roughly (number of turns) x (context size at that turn), and context
only grows, so a call made late costs several times the same call made early.
An agent cannot count its own tool calls, so prose asking it to be frugal gets
ignored. This counts for it and tells it when to stop.

Soft on purpose: it warns, it never denies. A hard cap kills an agent mid-work
and loses everything it has not yet written to disk.
"""
import json
import os
import sys

STATE_ROOT = os.path.expanduser("~/.claude/hook-state/process_tracker")
WARN_AT = int(os.environ.get("CLAUDE_TOOL_BUDGET_WARN", "20"))
REPEAT_EVERY = 10


def subagent_id(payload):
    """The id of the spawned agent, or None when this is a main thread.

    Verified against live hook state: subagent payloads carry this field, a
    main session's does not. That is the only thing separating the two, so it
    is what decides whether the budget applies.
    """
    for field in ("agent_id", "agentId"):
        if payload.get(field):
            return str(payload[field])
    return None


def main():
    try:
        payload = json.load(sys.stdin)
    except (json.JSONDecodeError, ValueError):
        return

    key = subagent_id(payload)
    if key is None:
        return  # A main thread paces itself; the budget is for spawned agents.
    state_path = os.path.join(STATE_ROOT, key + ".budget.json")

    try:
        os.makedirs(STATE_ROOT, exist_ok=True)
        with open(state_path) as handle:
            state = json.load(handle)
    except (OSError, ValueError):
        # First call from this agent: record which fields the payload actually
        # carries, so the agent_key choice above can be checked against reality
        # rather than assumed.
        state = {"count": 0, "payload_fields": sorted(payload.keys())}

    state["count"] = int(state.get("count", 0)) + 1
    count = state["count"]

    try:
        with open(state_path, "w") as handle:
            json.dump(state, handle)
    except OSError:
        pass

    if count < WARN_AT or (count - WARN_AT) % REPEAT_EVERY != 0:
        return

    print(json.dumps({
        "hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "permissionDecision": "allow",
            "permissionDecisionReason": "tool budget notice",
            "additionalContext": (
                "TOOL BUDGET: this is tool call {} for this agent. Every call "
                "re-sends your whole accumulated context, so calls from here on "
                "cost several times what your early ones did. Finish the step "
                "you are on, write anything you have to disk, and report. If the "
                "work is genuinely unfinished, say in your report exactly what "
                "remains and why — your caller can resume you or re-spawn you "
                "with a tighter brief, and both are cheaper than continuing to "
                "explore from here."
            ).format(count),
        }
    }))


if __name__ == "__main__":
    main()
