# The Subagent Team

A four-role development cycle for this repo. You describe a feature; three agents
build, test and judge it while you wait; you approve the result.

You do not need to know how any of it works to run it. Skip to **Run a feature**.

---

## The cycle

```
  YOU ──▶ PLANNER ──▶ coder ──▶ tester ──▶ reviewer ──┐
   ▲         ▲                                        │
   └─────────┴────────────────────────────────────────┘
          verdict comes back to Planner, then to you
```

**Planner is the session you're typing in.** It is not a separate agent — when you
run `/board`, your main session takes on the Planner role.

The other three are subagents. Once you approve a plan, they run on their own:
coder spawns tester, tester spawns reviewer. You don't trigger any of them.

---

## Before your first run

Nothing to install — it's committed to the repo. Two things to know:

- Start your session in the repo root.
- The team has never been run end-to-end. Do the **Smoke test** at the bottom once
  before trusting it with real work.

---

## Run a feature

### 1. Open a board

```
/board tw top shows jobs running in my terminals
```

Planner will:

- grep `BACKLOG.md` for an existing `B#` covering this
- check `STATE.md` — is it **Blocked**? is it already **Landed**?
- grep `DECISIONS.md` for approaches already ruled out
- search `crates/` and `macos/` for code that already does this
- ask you to agree **at most three goals**
- run `/translator` and `/verify` on the premise

Then it shows you the finished board for approval.

**What to expect:** a conversation, not an instant result. Planner is supposed to
push back here — if it says "this already landed at `crates/…/discovery.rs:42`",
that's the system working.

**Your job:** answer its questions and approve or reject the goals. Nothing else.

### 2. Approve

Approve the plan. Planner spawns `coder` and the chain runs unattended.

**What to expect:** several minutes of agent activity. You can walk away.

### 3. Read the verdict

Open your session's board, `.claude/board/sessions/<session id>.md` inside the session's worktree, and scroll to the bottom. You'll see three entries:

```
## [coder]     FILES / STRUCTURAL / UNSURE / CHECK
## [tester]    TESTS / PASSING / FAILURES / SPEC GAPS / DEPS / BACKLOG CANDIDATES
## [reviewer]  VERDICT / CLOSES / BLOCKING / MISSED EDGE CASES / STALE DOCS / GIT
```

Reviewer's `VERDICT` is one of three:

| Verdict | Meaning | What you do |
|---|---|---|
| `SHIP` | Goals met, nothing blocking | Go to step 4 |
| `FIX` | Specific defects, design is sound | Say "fix the blocking findings" — Planner re-runs the chain |
| `RETHINK` | The design is wrong for the spec | Talk to Planner. Do **not** tell it to fix — the plan needs to change |

**`FIX` is capped at two rounds on the same finding.** A third means the diagnosis
is wrong, not the fix, and Planner will stop and come back to you.

### 4. Close it

```
/progress_record
```

This rewrites `STATE.md`, appends locked decisions to `DECISIONS.md`, and files any
leftover findings into `BACKLOG.md`.

Then archive the board:

```bash
mv .claude/board/sessions/<session id>.md .claude/board/archive/terminal-discovery.md
```

Do this inside the worktree and commit it on the branch before the worktree is removed:
the live board is git-ignored and disappears with the worktree. **Every session gets its
own worktree and its own board** (`CLAUDE.md`, "One session, one board, one worktree"),
so two features never share a board.

---

## What each role does

| Role | Can touch | Cannot |
|---|---|---|
| **Planner** (you + your session) | everything | — |
| **coder** | `crates/`, `macos/`, runs `cargo check` | test files, reviewing its own work |
| **tester** | test files only | source files — a failing test is a finding, not something it fixes |
| **reviewer** | nothing — reads only | writing anything; it reports and stops |

Each one reads the board first and writes its report to the board last. Neither is
optional: a hook rewrites every spawn prompt to force the read, and a second hook
copies every final message onto the board. The agents cannot forget.

---

## Commands

| Command | What it does |
|---|---|
| `/board <feature>` | Opens a feature board and walks you through filling it. Start here. |
| `/progress_record` | Closes a feature: rewrites `STATE.md`, appends to `BACKLOG.md` and `DECISIONS.md` |
| `/progress_recap` | Where does the project stand? Reads `STATE.md`, then `BACKLOG.md` |
| `/verify` | Audits a claim. Phrase it as a question — "does X do Y?", never "verify that X does Y" |
| `/translator` | Explains something in plain language |
| `/transfer_session` | Hands off to a fresh session |

---

## The four files

| File | Loaded at session start? | What it's for |
|---|---|---|
| `STATE.md` | **yes** | What's true right now. Rewritten whole each time, capped at 300 words |
| `BACKLOG.md` | no — grep it | Open work, append-only. Items have IDs (`B1`, `B2`, …) |
| `DECISIONS.md` | no — grep it | Why things are the way they are. Grows without limit, never read whole |
| `.claude/board/sessions/<session id>.md` (in the session's worktree) | no — agents read it | This session's feature only. Archived when the feature closes |

**The board is scratch. The other three are the record.** Anything on the board that
matters long-term has to reach `STATE.md`, `BACKLOG.md` or `DECISIONS.md` through
`/progress_record` before you archive it — otherwise it's gone.

---

## Managing it

**Adding a backlog item.** Only through `/progress_record`. An item is admitted only
if it names a user-visible outcome, or is a concrete change unblocking a named item
whose ID it cites. Reviewer and tester already shape their leftovers to pass this.

**Deleting a backlog item.** You do it, by hand. Agents never delete from
`BACKLOG.md` — `/progress_record` reports which `B#` are now closeable and stops.

**Stale docs.** Reviewer flags docs that now contradict the code. Stamp the file:
`> SUPERSEDED BY <path>, <date>`. Don't rewrite it.

**Changing how an agent behaves.** Edit `.claude/agents/coder.md` (or `tester.md`,
`reviewer.md`) directly. Takes effect on the next spawn — no reinstall.

**If the `CLAUDE.md` rules get lost:**

```bash
bash .claude/kit/restore-rules.sh
```

Safe to run any time; does nothing if the rules are already there.

---

## Troubleshooting

**The board stopped updating.** The hooks print errors to stderr, so check your
session output. Then confirm they're executable:

```bash
ls -l .claude/hooks/
```

**`/board` says a feature is still open.** You skipped step 4. Archive the old board.

**Reviewer said `SHIP` but missed obvious new files.** Check that it ran
`git status --porcelain` — new files are untracked and invisible to `git diff`.
This was a real bug, now fixed; if it recurs, that's the cause.

**An agent asks you a question mid-run.** It can't — subagents have no way to reach
you. If you're being asked something, it's Planner, and Planner is allowed to.

---

## Smoke test — do this once

```bash
# in a fresh session's worktree (EnterWorktree, then sh .claude/scripts/worktree-setup.sh)
cp .claude/board/TEMPLATE.md .claude/board/sessions/<session id>.md
```

Put a one-line throwaway spec on the board, spawn `coder`, then:

```bash
grep -c '^## \[' .claude/board/sessions/<session id>.md
```

**Expected: `3`** — one entry each from coder, tester and reviewer. That proves the
chain and both hooks work. Anything less, note which agent is missing.

Then clean up:

```bash
# leave the worktree and remove it (ExitWorktree with "remove")
```

---

## Known limits

- **Reviewer is read-only by instruction, not by tooling.** It needs shell access for
  `git diff`, and a shell can write. Same for tester, which needs write access for
  test files and is told to stay out of source files.
- **The chain sits exactly at the nesting limit.** coder(1) → tester(2) → reviewer(3)
  is the default maximum depth. It works, with no margin. The knob is
  `CLAUDE_CODE_MAX_SUBAGENT_SPAWN_DEPTH` in `.claude/settings.json`.
- **`progress-recorder` doesn't read the board.** Deliberate — Planner curates what
  reaches the permanent record, so board chatter can't promote itself into fact.
