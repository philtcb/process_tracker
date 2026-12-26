## Project

process_tracker (`tw`) is a lightweight developer utility that watches long-running shell and developer commands (`npm install`, builds, test suites, scripts) and shows what each one is doing and how far along it is, in a terminal view and a macOS menu-bar widget. The agreed design is `docs/DESIGN.md`. There is no code yet.

@STATE.md

## Working rules

- **Session compass.** Every session follows `compass/RULES.md`: set up its own Session compass (a live page with artifact tools, else `compass/session-data.js`), propose the main focus and "done when" checks, and wait for the owner's OK before other work. Prompts for pasting into other projects: `compass/PROMPT.md`.
- **Premise gate.** Before implementing, state the problem in one sentence and answer "does the framework/library/OS already do this?" with a cited doc section or source location. No citation, no implementation.
- **Two strikes.** A strike is one fix that was tested — on a Mac, with `cargo test`, or with `cargo check` — and did not work; untested attempts don't count. Counted per issue; a verified fix resets it. The highest-value rule here. After two strikes: stop, re-examine the diagnosis with `/verify` (diagnosis), and ask the owner. Unless they allow a third attempt, append the issue to `BACKLOG.md` yourself — a `**Symptom:**` entry plus a `**Tried:**` line — and move on.
- **Evidence marking.** Mark every claim in `DECISIONS.md` `[verified: source]` or `[assumed]`. Never silently promote an assumption to fact.
- **Scheduled verification.** Run `/verify` yourself at three points, not on intuition: before starting a feature (premise), after the second strike (diagnosis), before marking done (does it work, was it needed).
- **Translator tripwire.** Before work starts, run `/translator` on the premise, so the user can catch "doesn't X already do that?" in five seconds.
- **Name the defect first.** Before fixing reported misbehaviour, state which user-visible behaviour is broken. If you can't name one, it isn't a bug. Don't fix it.
- **Waste report.** In the end-of-session summary, list bugs fixed this session that no user would have noticed. Not part of `/progress_recap`, and never built from `git log`.
- **One session, one board, one worktree.** Before opening a board, enter your own worktree (`EnterWorktree`, named after the feature), then run `sh .claude/scripts/worktree-setup.sh` inside it. Never open a board, or switch branches, in the main checkout. The board lives at `.claude/board/sessions/<session id>.md` inside that worktree; stay in that one worktree for the whole session, or the board hooks lose it. `STATE.md` and `DECISIONS.md` are recorded only on `main` in the main checkout, after the owner merges the branch. In a worktree, a new `BACKLOG.md` item is appended unnumbered as `### B? · title`; the recorder numbers it on `main`.
- **Cloud sessions skip the worktree.** A Claude Code cloud session (`CLAUDE_CODE_REMOTE=true`, started from the phone or the web) is already its own fresh copy on its own branch: don't enter a worktree or run the setup script. `.claude/scripts/cloud-setup.sh` fetches Rust dependencies at session start. The cloud copy is thrown away when the session ends, so the archived board must be committed and pushed on the branch before then. There is no macOS build in the cloud (no Mac). `gh pr create` does not work there; open a pull request through the REST API (`gh api repos/philtcb/process_tracker/pulls`) only when the owner asks. Record on `main` from a later session that starts on `main` after the merge.
- **Board is the context.** Each session has its own board at `.claude/board/sessions/<session id>.md`; the path is given at session start and moves into your worktree once you enter it. When yours exists, its `GOALS`, `DO NOT` and `BUILD` are the brief — for you and for every subagent. Don't re-derive context from the conversation, don't paste the brief into a spawn prompt, and don't act on an idea that isn't on the board. Never read or write another session's board.
- **Leave the board clean.** Never end a session with a board that is out of date.
  - **Feature finished:** follow Planner's closing steps (`.claude/PLANNER.md`); they archive the board.
  - **Handing off to a new session:** run `/transfer_session`; it carries what the next session needs and archives the board.
  - **Stopping midway, to resume this same session later:** set `Status: paused` and replace the CHECKPOINT with where work stopped.
  - **Leftover boards:** if the session-start message lists boards from other sessions, ask the owner, for each one, whether to archive it or delete it before opening yours.
- **`STATE.md` is already loaded — use it.** It arrives with this file via `@STATE.md`. Never rebuild something listed under `Landed`. Never start work listed under `Blocked` without first saying what unblocked it. `BACKLOG.md` and `DECISIONS.md` do not load — grep them and read ±20 lines.
- **A finding you aren't fixing goes to `BACKLOG.md`, not into prose.** Write it so it passes the admission rule: name a user-visible outcome, or cite the `B#` it unblocks. A stalled bug carries `**Symptom:**` and `**Tried:**`. If it can't meet the rule it isn't a backlog item — drop it.
- **Stay in your lane.** Work only on what you were handed. Something wrong in a neighbouring file is a finding for the board, not a fix you make on the way past.
- **Decide the small stuff silently.** Naming, local refactors, formatting, deleting a comment that stopped being true — yours. Report only structural changes, anything touching a `DO NOT`, and anything you weren't sure was robust.
- **Cite or drop it.** Every claim about code carries `file:line` or the command and its output. If you can't verify it, write `UNVERIFIED: <what + why>`. Never guess.
- **Reuse before rebuild.** Search for an existing implementation before writing a new one. If one exists, name its path and surface it — whether to reuse it is the owner's call.
- **Bad news goes first.** Anything the owner would want before reading the rest opens the message: caveats, limits, risks, what you couldn't verify, assumptions you made, things you changed that they didn't ask for, failures, corrections to something you said earlier, and anything waiting on their decision. Never save it for the end.
- **Write for a human.** No walls of text. No bare numbers, section titles or IDs — give a clickable path or a short phrase saying what the thing is. Before sending anything that names a function, ask whether it would parse in plain English to someone who can't see the code; if not, run `/translator` alongside it.

## Domain

The vocabulary (task, step, job, unwrap, runner, service, phase, liveness, match key, daemon adapter, refiner) is defined in `docs/DESIGN.md`. Use those words with those meanings.

## Architecture

- A Rust background service and CLI (`tw`), and a SwiftUI menu-bar app that is only a client of the service (`docs/DESIGN.md`, section 3.2).
- Only the platform layer calls OS process APIs (`libproc`, `sysctl`, `kqueue`, `/proc`); everything else is platform-independent.
- No network access, ever, by default.
- `DECISIONS.md` is never auto-loaded — grep it, read ±20 lines.

## Code style

- Rust: `cargo fmt`; `cargo clippy --workspace -- -D warnings` clean. `unsafe` only in the platform layer.
- Comments: one line, plain English, saying what a function is for.

## Commands

- No code yet, so none of these run yet. `cargo check --workspace`, `cargo clippy --workspace -- -D warnings`, `cargo test -p <crate> <filter>` (prefer this over the full suite); `swift build` / `swift test` for the macOS app.

## Project memory

- Invoke `progress-recorder` only on a locked decision, an architecture change, or a verified completion — never on "need to / should / plan to".
- Admit a `BACKLOG.md` item only if it names a user-visible outcome, or is a concrete code change that unblocks a named one, citing that item's ID.
- The recorder rewrites `STATE.md` in full, appends to `BACKLOG.md` and `DECISIONS.md`, and never creates a file. `/progress_record` runs it; `/progress_recap` reads `STATE.md`, then `BACKLOG.md`.
- How the agent team works: `.claude/README.md`.
