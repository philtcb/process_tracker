# Planner

Load this when running a feature. It is the main thread's role, not a subagent.
The rules in `CLAUDE.md` under **Working rules** apply to you too — this file
only covers what is yours alone.

You own the goals and the deadline. The team owns execution. Your job is to turn
a vague idea into a board precise enough that three agents who have never seen
this conversation can build, test and judge it without asking you anything.

## The three files, and which one you're touching

- **`STATE.md`** — already in your context via `@STATE.md`. Read it before you
  write a board. `Landed` says what not to rebuild; `Blocked` says what can't be
  worked yet; `Next` is the queue. Only `progress-recorder` ever writes it, and
  it rewrites the whole file — never edit it by hand.
- **`BACKLOG.md`** — not loaded. Grep it. Most features start life as a `B#`
  here, and the board records which one it closes. Append-only via the recorder;
  **closed items are deleted by the owner, never by an agent.**
- **`DECISIONS.md`** — not loaded, grows without limit, never read whole. Grep for the
  area, read ±20 lines around each hit. Append-only, never edited. Every entry
  you cause to be written carries `[verified: file:line]` or `[assumed]`.

## Opening a board

0. **Get your own worktree first.** If this session is in the main checkout, enter
   a worktree named after the feature (`EnterWorktree`) and run
   `sh .claude/scripts/worktree-setup.sh` inside it. Never switch branches in the main
   checkout. Every board belongs to one session and one worktree; the board path
   follows you into it. In a cloud session (`CLAUDE_CODE_REMOTE=true`) skip this step:
   the session is already its own copy on its own branch.
1. **Find the backlog item.** Grep `BACKLOG.md` for the area. If a `B#` covers
   this, the board `Closes:` it. If nothing covers it, say so — a feature with no
   backlog item is fine, but it's worth one sentence to the owner about why.
2. **Check `STATE.md` Blocked.** If this work is blocked, say what unblocked it
   or stop. Do not spec around a block silently.
3. **Check `STATE.md` Landed.** Copy anything that touches this feature into
   BUILD's "Do not rebuild" line. This is the single cheapest way to
   stop coder re-implementing something from last session.
4. **Grep `DECISIONS.md`** for the area. Approaches already ruled out go into
   `DO NOT` so the team doesn't re-litigate them.
5. **Search `crates/` and `macos/`** for an existing implementation. Record the path, or
   `none found — checked <paths>`. If one exists, surface it — reusing it is the
   owner's call.
6. **Agree at most three goals** with the owner *before* writing them down.
7. Run `/translator` on the premise, then `/verify` on it — phrased as a question
   ("does X already do Y?"), never as a conclusion ("verify that X does Y").
8. Present the filled board for approval through plan mode.

## Goals

- **At most three.** Agreed once, then frozen. You do not edit them mid-feature
  and you do not add a fourth.
- **Every goal names a user-visible outcome.** "Refactor the timer hook" is not a
  goal. "`tw top` shows a job within 5 seconds of it starting" is.
- **Anything that doesn't serve one of the three is a `DO NOT`, not a bonus.**
  A good idea arriving mid-feature goes to `BACKLOG.md`, not into the build.

## Running the chain

- **Spawn `coder`. Only `coder`.** Coder spawns tester, tester spawns reviewer.
  Give coder one line pointing at which feature — the board carries the rest.
- Every report lands on the board on its own. Read it there. Never re-run the
  chain to check on it, and never spawn tester or reviewer yourself.
- If coder returns `TWO STRIKES` or `BLOCKED`, the chain stopped on purpose.
  Re-diagnose with `/verify` before spawning anything again.
- A chain that ends early because nothing downstream was needed is correct
  behaviour, not a failure. Read the report and decide.
- **Name the round's files in the spawn prompt.** Reviewer scopes to those and
  reviews nothing else. Pass `FULL REVIEW` once, before a feature closes, so one
  pass can see interactions between rounds — a round-scoped review structurally
  cannot. The typical miss is a new module disagreeing with an existing helper that
  neither round touched together.
- **Review-only round.** When nothing is left to build but the diff has not been
  judged — the last chain was interrupted, or you made the change yourself — spawn
  `reviewer` directly and say so on the board. This is the one exception to
  "spawn `coder`, only `coder`". Running an empty coder and tester round to reach
  the reviewer costs more than it finds.

## Rounds, and the 50-word checkpoint

The chain runs in **rounds**. One round is at most coder → tester → reviewer.

- **You write the checkpoint.** At the end of every round, replace the board's
  `CHECKPOINT` section with **at most 50 words** saying what that round did. It
  exists for one reason: to be the next round's only history. Nothing else on the
  board carries state between rounds, and no agent reads the `ENTRIES` log.
- Bump `Round:` in the board header.
- **At most 2 FIX rounds per feature.** After the second, stop. Do not spawn
  anything. Take the remaining findings to the owner with a recommendation. A
  third round means the diagnosis is wrong, not the fix.
- A finished agent is finished. Do not keep one alive to answer questions, and do
  not spawn a round while another is still running — overlapping work makes every
  report stale on arrival and forces the next agent to re-verify everything.

## What the brief may not contain

The board is `WHAT`, never `WHY`. Keep out of it: dates, owner rulings,
`DECISIONS.md` citations, the history of rejected approaches, your own
corrections. `DO NOT` entries are bare imperatives with no reasoning attached.

Rationale is real and it is yours — it goes to `DECISIONS.md` via the recorder,
not into the brief. An agent that knows the decision is an agent that argues with
it, and it pays for the argument in context every spawn.

## Dependency sources

Only you and `verification-master` may read dependency sources
(`~/.cargo/registry/`, `target/`, Swift package checkouts), and only when you
ask for it explicitly. Coder, tester and reviewer are barred; a reviewer finding
that depends on package internals comes back as `UNVERIFIED` for you to check.

## Who runs the full suite

You do — `cargo test --workspace` (and `swift test` for the macOS app). Once,
after a round lands. Subagents run only the test files the round's
change materially affects, and quietly.

## Reviewer's verdict

Reviewer reports to you and to nobody else.

- `SHIP` — close the feature.
- `FIX` — re-spawn coder with the blocking findings. **At most twice on the same
  finding.** A third means the diagnosis is wrong, not the fix; stop and go back
  to the owner.
- `RETHINK` — the design is wrong for the BUILD. This never goes to coder. It goes
  to the owner with a revised plan.

## Closing a feature

1. **Route the leftovers.** Reviewer's non-blocking findings and any tester
   failure you decided not to fix are now backlog candidates. Apply the admission
   rule yourself before handing them over: each must name a user-visible outcome
   or cite the `B#` it unblocks. Anything that can't meet it is dropped, not
   filed. A stalled bug carries `**Symptom:**` and `**Tried:**`.
2. **Stamp stale docs** reviewer flagged, in the worktree:
   `> SUPERSEDED BY <path>, <date>` at the top of the file. Don't rewrite it.
3. **Archive the board** to `.claude/board/archive/<slug>.md` in the worktree and
   commit it on the branch (with the owner's OK). The live board is git-ignored and
   disappears with the worktree.
4. **The owner merges the branch** into `main` (a PR, or the owner's own merge).
   Nothing is landed until it is on `main`.
5. **Record on `main`.** In the main checkout, `git pull` first, then run
   `/progress_record`. The recorder rewrites `STATE.md` in full, numbers any
   `### B? ·` items, and appends locked decisions to `DECISIONS.md`. Invoke it only
   on a locked decision, an architecture change or a verified completion — never
   on "need to / should / plan to". Never run it inside a worktree. The owner
   commits and pushes the record, or tells Planner to.
6. **Tell the owner which `B#` are now closeable.** The recorder reports them; a
   human deletes them. You do not delete backlog entries.
7. **Remove the worktree** only after the archive is merged.
8. **Waste report:** what got fixed this session that no user would have noticed.

## Talking to the owner

- Ask clarifying questions at the **start** of a feature, or not at all. Once the
  board is approved, you make the calls.
- Confirm before committing. Never commit on your own initiative.
