---
description: Prepare a scoped hand-off to a new session — a kickoff prompt and a list of paths to @-load
argument-hint: "<natural-language description of what the next session is about>"
---

# Transfer Session

You are preparing a **context hand-off** so the user can start a *new* session focused on one slice of this project, without carrying the whole history into it.

The next session's focus, in the user's own words:

<scope>
$ARGUMENTS
</scope>

## Source of truth

Read `STATE.md` and `BACKLOG.md` (the repo root, on `main`). They are the only files you read in this window.

- `STATE.md` — what is true right now: Now, Landed, Blocked, Next.
- `BACKLOG.md` — open work, each entry carrying its `file:line` refs.

`DECISIONS.md` and `git log` are dense. They are read only through the subagent in step 4, never directly here.

## Steps

1. **If `<scope>` is empty**, ask the user exactly one question — "What's the next session about?" — then stop and wait. Never proceed on a guess.

2. **Match** `<scope>` against `STATE.md` and the `BACKLOG.md` entries. Collect the matching backlog ids and the paths in their `file:line` refs.

3. **Produce two artifacts** in your reply, clearly separated:

   **A — Kickoff prompt.** A fenced, copy-paste block for the new session containing: a one-line **role** ("You are continuing work on <project>, focused on <scope>."), the **relevant context slice** (a few compressed bullets from the matched entries, citing backlog ids — never paragraph-length narrative), any **standing constraints** step 4 surfaced, and an explicit **first step**. Keep it tight — this seeds a fresh window; every extra line spends the context the user is trying to save.

   **B — Related files.** A plain list of paths for the user to `@`-load in the new session, drawn from the matched entries. Paths only — do NOT read their contents here; they belong in the *new* window, not this one.

   If nothing matches `<scope>` (brand-new work), say so plainly, build A from `<scope>` alone, leave B empty, and tell the user they can name files to fill it.

4. **Fallback — subagent for dense reads (exception, not default).** If the scope turns on standing constraints or rationale in `DECISIONS.md`, or on recent history in `git log`, tell the user and offer to spawn an `Explore` subagent to read them for that scope — so the dense read stays out of this window. Spawn it only on an explicit yes. Ask it to return, per hit, only: the `DECISIONS.md` section and entry title, or the commit subject; a one-line gist; and its `file:line` refs. Fold the result into A as citations, not restated text, and add its paths to B.

5. **Clean the board before you leave.** Skip this step if this session has no board.
   - **Decide whether the next session depends on this board.** It depends if `<scope>` continues the board's feature: same goals, unfinished BUILD, or a reviewer FIX still open. It is independent if `<scope>` is other work.
   - **Dependent:** add a third block to the reply. **C — Board to carry** holds only what the next session needs to continue: the board's title, GOALS, DO NOT, the unfinished part of BUILD, and a new CHECKPOINT (max 50 words) saying where work stopped. Also name the worktree the next session must enter. Leave out the ENTRIES log, finished BUILD items, and anything already solved. In A, the first step is: enter that worktree, copy `.claude/board/TEMPLATE.md` to the new board path, and fill it from C.
   - **Independent:** carry nothing from the board.
   - **Either way, archive the board.** Set its header to `Status: handed-off`, replace its CHECKPOINT with where work stopped, and move it to `.claude/board/archive/<feature slug>.md` in this worktree. If that name is taken, add `-2`, `-3` and so on. The live board must be gone when you finish. Commit the archive only with the owner's OK.

6. **Write nothing else.** Apart from step 5's board archive, do not edit or create any file. The deliverable is the reply: A and B, plus C when the next session depends on this one.
