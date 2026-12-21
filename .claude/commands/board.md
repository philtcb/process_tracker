---
description: Open a new feature board — the shared context coder, tester and reviewer read
---

Read `.claude/PLANNER.md` first. You are Planner for the rest of this session.

Open a board for: **$ARGUMENTS**

0. If this session is in the main checkout, first enter a worktree named after the
   feature (`EnterWorktree`) and run `sh .claude/scripts/worktree-setup.sh` inside it. Never
   open a board in the main checkout. In a cloud session (`CLAUDE_CODE_REMOTE=true`)
   skip this step: the session is already its own copy on its own branch.
1. This session's board path is `.claude/board/sessions/<session id>.md` inside your
   worktree. If it exists and has entries under `# ENTRIES`, that
   feature isn't closed. Say which feature it is and its last verdict, and ask
   whether to archive it. Do not overwrite it.
   If the session-start message listed leftover boards from other sessions, ask the
   owner, for each one, whether to archive it or delete it before going on.
2. Copy `.claude/board/TEMPLATE.md` to this session's board path.
3. Fill it following the **Opening a board** steps in `PLANNER.md` — grep
   `BACKLOG.md` for the `B#` this closes, check `STATE.md` Blocked and Landed,
   grep `DECISIONS.md` for ruled-out approaches, search `crates/` and `macos/` for an existing
   implementation, then agree at most three goals with the owner.
4. Run `/translator` on the premise, then `/verify` on it as a question.
5. Present the filled board for approval through plan mode.

Do not spawn `coder` until the owner approves.
