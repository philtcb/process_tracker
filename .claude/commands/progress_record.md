---
description: Incremental merge — progress-recorder rewrites STATE.md and appends to BACKLOG.md / DECISIONS.md
---

Perform an **incremental merge** of the current conversation.

1. Collect from this conversation only the **locked decisions**, **architecture changes** and
   **verified completions**, each with the `file:line` or evidence that shows it. "Need to",
   "should" and "plan to" are intent, not records — leave them out.
2. If nothing qualifies, say so and stop. Do not invoke the agent.
3. Otherwise invoke `Agent(subagent_type="progress-recorder")` with the collected items,
   prefixed `Incremental Merge Task:`.
4. Relay the agent's report as-is: `STATE.md` status, appended, refused, closeable.

Write no file yourself. The agent owns the writes.
