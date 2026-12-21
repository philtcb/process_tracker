---
name: verify
description: Launch the Verification Master to audit current progress. Run automatically at three points — before starting a feature, after the second strike (a tested fix that did not work), before marking done — or when the user asks.
---
Spawn the `verification-master` subagent. Give it:
- the current goal, in one line;
- the checkpoint: `premise`, `diagnosis`, `done`, or `request` (the user asked);
- the files under audit;
- `STATE.md`, `BACKLOG.md` and `DECISIONS.md` as its project context.

It returns one report and ends — it does not wait for confirmation. Surface the report to me
verbatim; do not re-summarize it. Act on its VERDICT before moving past the checkpoint. If I
reply with a correction or follow-up, relay it via SendMessage for a fresh report.
