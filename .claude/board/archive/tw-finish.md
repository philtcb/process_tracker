# Board: finish what tw already does

Round: 9 · Status: done (all rounds pass on the owner's Mac except round 5 colours, pending)
Closes: B2, B5, B6, B7, B8, B9, B10, B11, B13, B15, B16, B17, B18, B19

## CHECKPOINT

Round 4 done (b6f2391) and passed on the owner's Mac. Now build Round 5 (5a) only.

## GOALS

1. Steps wait 5 seconds before they show, like jobs, and on the owner's Mac a real build shows its steps with cyan names.
2. Titles come out right for the known cases: interpreter and bash value flags, env long options, and passwords inside URLs.
3. `tw top` fails cleanly when piped and stays under 1% CPU on slower Macs; the liveness and detached-step edge cases are fixed.

## DO NOT

- Do not add features: no progress bar, sparkline, phase, history or new subcommands. The only colour changes are items 4a and 5a.
- Do not work on `sudo` real names (B1), the start-up flash (B3), wide characters (B4) or tree lines on short screens (B14).
- Do not show any flag, or the word after a flag, in a title.
- Do not change the CPU budget or its CI policy in `crates/tw-platform/tests/cpu.rs` (10 ms on a Mac; on CI warn at 10 ms, fail at 20 ms; debug only reports).
- Do not put `unsafe` outside `crates/tw-platform`.
- Do not add network access or new dependencies.
- Do not touch `compass/`, `.claude/`, `CLAUDE.md`, `STATE.md`, `BACKLOG.md` or `DECISIONS.md`.
- Do not change how jobs are chosen, except for the start-up-helper rule in item 1h.

## BUILD

- **Outcome:** the five landed features behave as already described, without the listed wrong titles, crash, CPU cost and edge cases.
- **Behaviour:** three rounds. Each round builds only its own items.

  **Round 1: steps, titles, `tw top` errors**
  1a. **Steps wait 5 seconds (B11).** A step is listed only once it is at least 5 seconds old, the same threshold as jobs (`MIN_AGE_SECS`, `crates/tw-core/src/select.rs:10`). A step that exits younger than 5 seconds is never shown, running or DONE. A hidden young step is treated like glue: anything under it attaches to the step above it. `crates/tw-platform/tests/macos.rs` and `crates/tw-platform/tests/cpu.rs` must still pass; change them only if they fail. The CPU test must still measure cycles in which the busy job shows at least 2 steps.
  1b. **Bunched interpreter flags (B9, B18).** In the interpreter scan (`scan`, `crates/tw-core/src/unwrap.rs`), a bunched short flag whose last letter is a value flag takes the next word as its value, using the existing `bunch_takes_next`. Results: `bash -eo pipefail deploy.sh` → `deploy.sh`; `bash -euo pipefail build.sh` → `build.sh`; `python3 -uW ignore job.py` → `job.py`. A value attached inside the bunch (`python3 -Wignore job.py`) takes no next word. Shell flags starting with `+` bunch the same way (`bash +eo pipefail x.sh` → `x.sh`). `-c` one-liners stay one-liners (`bash -ec 'ls'`). Ruby's `-x` takes no next word (`ruby -x foo.rb` → `foo.rb`).
  1c. **Node value flags (B15).** `node --inspect-port 9230 build.js` → `build.js`; `node --title x build.js` → `build.js`. Add node's own value-taking options to node's list: at least `--inspect-port`, `--debug-port`, `--title`, `-C`, `--conditions`, `--input-type`, `--env-file-if-exists`, `--watch-path`, `--experimental-loader`, `--redirect-warnings`, `--icu-data-dir`, `--openssl-config`, `--secure-heap`, `--stack-trace-limit`, `--disable-warning`. No digits rule.
  1d. **`tsx watch` (B8).** A tsx watcher is titled after its script, without `watch`, in both forms its arguments can take: `tsx watch src/index.ts` and `node /…/node_modules/.bin/tsx watch src/index.ts` (also `…/tsx/dist/cli.mjs`). Both → `src/index.ts`. `--tsconfig` takes the next word (`tsx --tsconfig x.json watch src/index.ts` → `src/index.ts`).
  1e. **env long options (B16).** `env --unset FOO make` → `make`; also `--chdir DIR` and `--split-string S`. A `--name=value` form takes no next word.
  1f. **Passwords in URLs (B17).** No title shows anything before `@` in a URL's host part: `curl https://user:pass@x.com` → `curl x.com`. A plain word shaped `user:pass@host` shows only `host` (`curl user:pass@host` → `curl host`). `curl https://user:pass@x.com/file` → `curl file` already; keep it as a test.
  1g. **`tw top` when its output isn't a terminal (B2).** If stdout is not a terminal (`tw top | cat`, `tw top > file`), `tw top` prints `tw: tw top needs a terminal` to stderr and exits 1, writing nothing to stdout. Check with `std::io::IsTerminal` before touching the screen. Use `ratatui::try_init()` instead of `init()`: if it fails, call `ratatui::restore()`, print one `tw: <reason>` line and exit 1, with no panic text.
  1h. **Ctrl-Z in a just-opened shell (B7).** The start-up-helper rule (`crates/tw-core/src/select.rs`, step 5) never drops a group whose processes are all stopped, so that job shows `paused`.

  **Round 2: CPU cost**
  2a. **Failed terminal names (B10).** A terminal whose name can't be found is looked up at most once per snapshot (`tty_for`, `crates/tw-platform/src/macos.rs`). Failures are still not kept across snapshots.
  2b. **Read less per refresh (B19).** `snapshot()` reads command lines and folders only for processes that have a terminal, their parents, and their descendants. Every other process keeps its pid, parent, group, start time, terminal and short name, with empty argv and no cwd. Keep a full-read variant for tests. Add a Mac test that takes both, runs job selection on each, and asserts the same jobs, titles and steps. The release CPU test prints its average as now.

  **Round 3: liveness and finished steps**
  3a. **Idle helper exits (B5).** When a job member disappears between ticks and its parent is still a member, the parent's next CPU rise is reduced by the CPU the vanished member had used when last seen, never below zero. Work by processes never seen in an earlier tick still counts in full. A member that vanishes may already have been reaped before this tick's usage read, so its credit is held for its parent and used against the parent's rise in this tick and the next; unused credit is then dropped. Add `ppid` to `Member` if needed.
  3b. **Partly unreadable jobs (B6).** If some members' usage can't be read and the readable ones did no work, the job shows `—` (`Liveness::Unknown`), not `quiet`. If the readable ones worked, it shows `working`.
  3c. **Detached steps (B13).** A step that leaves its job but is still running anywhere (same pid and start time in the snapshot) is not marked `✓ DONE`. If it later exits while the job is still listed, it becomes DONE with its full duration. `StepTracker::tick` gets the snapshot's live processes to tell the two apart.

  **Round 4: styling and the sudo step**
  4a. **Styling in `tw top`.** On a job row, the command name part of the title (before ` · project`) is bold cyan; the project, time, liveness and terminal stay as now. On a step row, the command name is cyan without bold. Badges (reverse video) and dim paths and times stay as now. `tw ls` output is unchanged. Files: `crates/tw-core/src/view.rs` (styles), `crates/tw/src/top.rs` (mapping and its test).
  4b. **No repeated sudo step.** When a job's leader has unreadable argv and its title comes from a descendant (`real_command`, `crates/tw-core/src/select.rs`), a step whose program equals that descendant's program is skipped like a repeat of the job's own program (`job_program`, `crates/tw-core/src/steps.rs`). `sudo sleep 60` shows no `sleep` step; `sudo sleep 300 | cat` still shows `cat`.

  **Round 5: a colour per job**
  5a. **Each job title gets its own colour in `tw top`.** Palette of six terminal colours, in this order: cyan, magenta, yellow, green, blue, light magenta (no red). A job keeps its colour while `tw top` is open: the first time a full title (command and project) is seen it gets the first palette colour not used by any job on screen, or the least-used one if all six are taken. The job row's command part stays bold in that colour; its step names use the same colour, not bold. Colours are remembered by title, so the same title that returns gets the same colour; forget titles not seen for 60 s. `tw ls` output is unchanged. Files: `crates/tw-core/src/view.rs` (style carries a colour index), `crates/tw/src/top.rs` (palette, mapping and the remembering), with tests.

- **Reuse:** `bunch_takes_next` and `skip_flags` (`crates/tw-core/src/unwrap.rs`); `MIN_AGE_SECS` (`crates/tw-core/src/select.rs:10`); `Tree` and the step builder (`crates/tw-core/src/steps.rs`); `ratatui::try_init`; the `snapshot_with_stats` phases (`crates/tw-platform/src/macos.rs`).
- **Do not rebuild:** `tw ls`, `tw top`'s screen and keys, liveness states, the terminal-name cache, the step builder and its grouping, the cyan bold step names, and the flag-value rule in `subcommand` (`crates/tw-core/src/title.rs`). Change only the parts the items above name.
- **Out of scope:** everything under DO NOT; the Swift app; docs other than `docs/how-it-works.md` lines that become untrue.

---

# ENTRIES

Planner's log. The hook appends here. **Agents do not read this section.**


## [verification-master] 2026-12-26 09:09

GOAL: Premise audit of the "finish what tw does" board (Round 1 items 1a–1h, plus 2b, 3a–3c): is each problem real, does the library already solve it, and is each fix as specified sound?
CHECKPOINT: premise
VERDICT: FAIL. Item 1g is built on a false premise: piping `tw top` from a real terminal does not make `ratatui::try_init()` fail. Items 1a, 1c, 1d and 1f also need wording changes before work starts.

Per item:
- **Q1 / 1g: FAIL.**
  - `try_init()` exists and returns an error instead of panicking (ratatui-0.30.2/src/init.rs:397-403). `init()` is only `try_init().expect(...)` (init.rs:365-366).
  - But crossterm switches the terminal to raw mode through stdin or `/dev/tty`, not stdout (crossterm-0.29.0/src/terminal/sys/file_descriptor.rs:124-136). It also reads the window size from `/dev/tty` (unix.rs:59-82).
  - I ran a scratch binary inside a pty (`script -qec "tryinit | cat"`). It printed `try_init OK size=Ok(Size { width: 0, height: 0 })`, and the same happened for `> file` and for `</dev/null | cat`.
  - It errors only when there is no controlling terminal at all: `try_init ERR: No such device or address (os error 6)`. With plain `init()` that case gives the panic B2 describes.
  - So on the owner's Mac, `tw top | cat` today almost certainly does not panic. It runs, writing escape codes into the pipe. UNVERIFIED on a Mac, but the crossterm Unix code has no Mac-specific branch.
  - The fix needs a `std::io::stdout().is_terminal()` check before init (part of std, no new dependency).
  - `try_init` can also fail after raw mode is on (init.rs:399-402: entering the alternate screen or creating the terminal fails). The error path must call `ratatui::restore()`.
  - Today's `tw top` exits before init on Linux anyway, because `snapshot()` fails first (crates/tw/src/top.rs:17; crates/tw-platform/src/lib.rs:50-53).
- **Q2 / 1b: PASS, with notes.**
  - Current output, from a scratch crate using tw-core:
    - `bash -eo pipefail deploy.sh` and `bash -euo pipefail build.sh` are titled `pipefail …`.
    - `python3 -uW ignore job.py` is titled `ignore job.py`.
    - `python3 -Wignore job.py` is titled `job.py`.
  - Shells are safe. The one-liner check runs before the flag check (unwrap.rs:245, :216), so `bash -ec ls`, `-xc` and `-oc` stay one-liners. `sh -eo` with nothing after it is already treated as an interactive shell.
  - Applying `bunch_takes_next` (unwrap.rs:148-157) to these cases is correct.
  - Side effect: `bash -eo pipefail` with no script becomes an interactive shell, which is correct.
  - Gap: `bunch_takes_next` only strips `-` (unwrap.rs:149), so `bash +eo pipefail x.sh` stays wrong.
- **Q2 / 1c: FAIL.**
  - The headline example does not run. `node --max-old-space-size 4096 build.js` on node v22.23.5 gives `Error: illegal value for flag --max-old-space-size of type size_t`, exit 9. The same happens for `--stack-size 2000` and `--max-semi-space-size 64`.
  - Node's own options do accept a space-separated value: `--inspect-port 9230 build.js`, `--title foo build.js` and `-r ./x build.js` all ran.
  - So the real bug is node's own unlisted options (NODE_RULES at unwrap.rs:203 lists only 5). Engine flags with a space never become jobs.
  - The digits rule's failure mode is a job that disappears, not a wrong title. If skipping the number leaves nothing, the scan finds nothing, the command is treated as a REPL, and REPLs are dropped (select.rs, step 6). `is_interactive_shell` would also call `bash -x 5` interactive.
  - A script named only with digits is rare. Today `bash -x 5` and `python3 -u 3` are titled `5` and `3`. I found no realistic case where a number after a flag is a real argument (`python3 -X 3` is already skipped because `-X` is listed).
- **Q2 / 1d: PASS that the bug exists. UNVERIFIED that it is the bug users see.**
  - Today `tsx watch src/index.ts` is titled `watch index.ts`.
  - `tsx` is a JS script with a `#!/usr/bin/env node` line, so its real process should read `node /…/node_modules/.bin/tsx watch src/

[truncated by board_write hook]


## [coder] 2026-12-26 09:26

Round 1 (items 1a–1h) is built and not committed. The Mac tests were not run (no Mac); they compile and pass clippy for the Mac target. I could not spawn tester because this session has no Agent tool.

FILES:
/home/user/process_tracker/crates/tw-core/src/steps.rs
/home/user/process_tracker/crates/tw-core/src/unwrap.rs
/home/user/process_tracker/crates/tw-core/src/title.rs
/home/user/process_tracker/crates/tw-core/src/select.rs
/home/user/process_tracker/crates/tw/src/top.rs
/home/user/process_tracker/docs/how-it-works.md (two lines: steps wait 5 seconds; Ctrl-Z jobs are not dropped as start-up helpers)

STRUCTURAL:
- `MIN_AGE_SECS` is now `pub(crate)`; steps.rs uses it.
- New `pub(crate) fn without_login` in unwrap.rs, used by title words and by script name and parent folder. The script case was also a leak: `deno run https://user:pass@x.com` would have shown the login.
- The interpreter rules have a new `bunches` field. Bunched flags are on for Python, Ruby, Perl and shells, and off for Node, tsx and Java. Java's single-dash long options (`-Xshare:dump -jar a.jar`) would otherwise swallow the next word.
- `tw-platform` tests are unchanged.

UNSURE:
- Perl `-wC script.pl` now takes the script as the value of `-C`. Lone `-C` already did this before.
- `tsx watch --ignore x src/a.ts` (also `--include`, `--exclude`, `--env-file`) would title after the flag's value. Only `--tsconfig` was in the brief.
- Node running any file named `tsx`, or `…/tsx/dist/cli.mjs`, is treated as tsx.
- Logins: a URL password containing an unencoded `/`, `?` or `#` is not stripped. A plain word is stripped only when it looks like `user:pass@host` (colon before the `@`, no `/` or space before it, not an `@sha256:` image digest).
- The `ratatui::try_init` failure path is untested.
- The Mac tests in `tests/macos.rs` and `tests/cpu.rs` should still pass by reading (their steps are about 6 seconds old when checked), but they need a Mac run.

CHECK: clean. `cargo check --workspace`, and `cargo clippy --workspace --all-targets -- -D warnings` on both Linux and `aarch64-apple-darwin`. `cargo fmt` applied.

TESTS RUN:
- `cargo test -p tw-core`: 72 passed, including new cases for each title and step item.
- `cargo test -p tw`: 5 passed.
- `tw top | cat`: printed `tw: tw top needs a terminal` and exited 1.
- I rewrote the existing step-tracker tests in steps.rs with older start times, because they assumed steps show at age 0.

## [planner] Round 1 review-only
Coder could not spawn tester. Planner ran the full suite (fmt, clippy, all tests, aarch64 check: clean) and spawns reviewer directly for a review-only round.


## [reviewer] 2026-12-26 09:28

VERDICT: FIX — two title fixes introduce wrong output (Perl `-wC` hides the job, tsx shows flag values), and the URL login fix still leaks a token in one script form. No redesign needed. I ran no cargo build, test or clippy. I checked Perl behaviour with the local interpreter.

BLOCKING:
1. Regression, a Perl job disappears. `perl -wC script.pl` now treats `script.pl` as -C's value, so the result is `Repl` and the job is not listed (crates/tw-core/src/unwrap.rs:257-260, :317-318). Coder's doubt is confirmed: `perl -wC /nonexistent.pl` answers "Can't open perl script", so -C never takes a separate word.
   - Fix: remove `-C` from `PERL_RULES.value_flags`. This also fixes the older `perl -C script.pl` case.
   - `-M` takes no separate word either (`perl -M strict` answers "Missing argument to -M"). It is harmless, but drop it too.
   - `-I` does take a separate word, so keep it.
   - Add a test for `perl -wC x.pl`.
2. DO NOT violation ("no word after a flag in a title") and a 1d regression. `TSX_RULES` only knows `--tsconfig` (unwrap.rs:271-276, :390-402), and node-launched tsx now goes through it (:351-353).
   - `node …/.bin/tsx --env-file .env src/a.ts` gives `.env`; before this diff it gave `tsx a.ts`.
   - `tsx watch --ignore x src/a.ts` gives `x`.
   - `-r dotenv/config`, `--import`, `--include`, `--exclude` and `--clear-screen false` behave the same way.
   - `node …/tsx -e "<code>"` treats the inline code as the script path, so code text reaches the title. Before, it was skipped as a flag value.
   - Fix: give `TSX_RULES` node's value flags plus `--ignore`, `--include` and `--exclude`, and node's `-e`/`-p`/`--eval`/`--print` one-liner rule.
3. 1f not met, a token is still shown. `script_command` strips the login from each path piece after splitting on `/` (unwrap.rs:437-442). A piece such as `TOKEN@x.com` has no `://` and no `:`, so `without_login` leaves it (:415-420).
   - `deno run https://TOKEN@x.com/main.ts` gives `TOKEN@x.com/main.ts`.
   - `deno run https://TOKEN@x.com` gives `TOKEN@x.com`.
   - Fix: run `without_login(path)` on the whole path before splitting, and test the form with no colon.

BACKLOG CANDIDATES:
- No test protects the "`tw top` needs a terminal" message (B2). A test that runs the `tw` binary with piped stdout and checks exit 1, empty stdout and the message would work without a Mac (crates/tw/src/top.rs:16-19).
- The `try_init` failure path is untested (top.rs:25-32). By reading it, it matches 1g. Its one extra risk is that `ratatui::restore()` prints its own line if restoring also fails, giving two lines (UNVERIFIED: crate internals). I would not file this one.

MISSED EDGE CASES:
- `perl -wC script.pl` -> `script.pl` job -> job not listed (unwrap.rs:260).
- `node …/.bin/tsx --env-file .env src/a.ts` -> `src/a.ts` -> `.env` (unwrap.rs:274).
- `deno run https://TOKEN@x.com/main.ts` -> `x.com/main.ts` -> `TOKEN@x.com/main.ts` (unwrap.rs:438-442).
- `curl https://user:pa?ss@x.com` (unencoded `?` or `#` in the password) -> no password shown -> `curl user:pa`. The host is cut at `?` (unwrap.rs:409), then `last_part` cuts there too (title.rs:30-33). Such a URL is malformed and curl fails fast, so it rarely reaches a listed job. Low priority.
- `curl user:pa/ss@host` -> `curl host` -> `curl ss@host`, showing part of the password. The `/` in the user part skips stripping (unwrap.rs:420). Also low priority.

Coder's other doubt: node running any file named `tsx` is treated as tsx (unwrap.rs:385-387). This only matters for a user's own script with that name, so I would leave it.

STALE DOCS: docs/how-it-works.md has `file:line` references that this diff shifted.
- :28 (`unwrap.rs:28-34`)
- :40-46 (all the `unwrap.rs` ranges)
- :58-60 (`title.rs` ranges)
- :108-113, the Known limits `title.rs:46-50` and `unwrap.rs:227-230`
- The `top.rs` ranges in section 7

No prose is made untrue. STATE.md still lists the steps 5-second rule as next, which is for the recorder after merge.

GIT: clean. Branch is `claude/t

[truncated by board_write hook]


## [coder] 2026-12-26 09:29

All three blocking findings are fixed, each with a test. Nothing is committed. I did not spawn tester, because this session has no Agent tool.

Open issue: `docs/how-it-works.md` still has stale references into files the round-1 diff did not touch. For example, the `sysctl` reference `macos.rs:54-96` no longer matches the code. The `view.rs:40-46`, `:66-80` and `:29` references also look off (`view.rs:40-46` is now a helper and `truncate`). I left these and did not check the other `macos.rs`, `tracker.rs`, `ignore.rs`, `format.rs`, `main.rs` or `lib.rs` references.

FILES:
/home/user/process_tracker/crates/tw-core/src/unwrap.rs
/home/user/process_tracker/crates/tw-core/src/title.rs (test cases only in this round)
/home/user/process_tracker/crates/tw/tests/top.rs (new)
/home/user/process_tracker/docs/how-it-works.md

STRUCTURAL:
- New integration test folder `crates/tw/tests/`.
- Node's value-flag list is now a `node_value_flags!` macro in `unwrap.rs`, so node and tsx share it.
- `tsx -e`, `--eval`, `-p` and `--print` are now titled "tsx one-liner", including the `node …/tsx` form. The label was my choice.
- Perl's value flags are now just `-I`.
- `script_command` strips the URL login from the whole path before splitting it.

UNSURE:
- A URL password containing an unencoded `/`, `?` or `#` is still not recognised as a login.
- tsx's `--ignore`, `--include` and `--exclude` are treated as taking the next word in every tsx invocation, not only after `watch`.

CHECK: clean (`cargo check --workspace`, `cargo clippy --workspace -- -D warnings`, also with `--all-targets`, `cargo fmt --check`). Linux only, so no Mac build.

TESTS RUN: `cargo test -p tw-core unwrap` 13 passed; `cargo test -p tw-core title` 8 passed; `cargo test -p tw --test top` 1 passed.


## [reviewer] 2026-12-26 09:30

VERDICT: FIX — the Perl change reopens a swallow-the-next-word bug that can hide a job or put one-liner code in a title; the tsx and URL-login fixes hold.

BLOCKING:
- `crates/tw-core/src/unwrap.rs:261-266` (with `:161-173`): removing `-M` and `-C` from Perl's value flags means `bunch_takes_next` now scans past them. An attached value ending in `I` looks like a bunched `-I`. For `-MDBI`, the letters are `MDBI`, the first value letter is the final `I`, so the next word is consumed. This also hits `-MCGI`, `-MURI` and `-CI`. Before this fix, `M` or `C` at position 0 stopped it.
  - `perl -MDBI load.pl` scans to nothing, becomes `Repl`, and the job is not listed. `perl -CI x.pl` does the same.
  - `perl -MDBI -e '<code>'` consumes `-e`, so the code string is treated as the script path and shown in the title. That can include a password written in the code, and it breaks the DO NOT about showing the word after a flag.
  - The fix must keep the separate-word behaviour: `-M`, `-m` and `-C` take no next word, and nothing after them inside the same bunch counts as a flag letter. Add `perl -MDBI x.pl`, `perl -CI x.pl` and `perl -MCGI -e code` to `perl_bunched_c_and_m_take_no_word`, which currently only tries `-wC` and `-wM`.
  - This is traced from the code, not run through `tw`. On this machine's Perl, `perl -M strict` fails with "Missing argument to -M", so dropping the separate word itself is right.

BACKLOG CANDIDATES: none.

MISSED EDGE CASES:
- `perl -MDBI load.pl data.csv` → expected `load.pl` → actual: `load.pl` is consumed and the job is titled `data.csv` (`unwrap.rs:172`, `:322-325`).
- `perl -MCGI -e 'print 1'` → expected "Perl one-liner" → actual: titled with the code text (`unwrap.rs:322-325`, `:448`).

Other two fixes:
- tsx: node's value flags, the one-liner rule and `--ignore/--include/--exclude` are all applied to both launch forms (`unwrap.rs:279-284`, `:398-409`). "tsx one-liner" is a reasonable label, consistent with the other interpreters.
- URL login: stripped before the script path is split (`unwrap.rs:443-448`). I found no path where a login in a well-formed URL or a `user:password@host` word reaches a title. `crates/tw/tests/top.rs` checks what it claims.

STALE DOCS: none
GIT: clean (branch `claude/tw-finish`; only source, the new test and the doc are changed, nothing staged)
COLD-READ: yes. The one trap is that `bunches: true` (`unwrap.rs:199-200`) does not say that some Perl letters swallow the rest of the bunch.


## [coder] 2026-12-26 09:30

FILES: /home/user/process_tracker/crates/tw-core/src/unwrap.rs
STRUCTURAL: `Rules` has a new field `attached_letters`, set to "MmCxdDl0iF" for Perl and empty for every other rule set. A Perl bunch containing one of these letters never takes the next word. `bunch_takes_next` is unchanged. Not committed.
UNSURE: none. As the CHECKPOINT specifies, `perl -lI lib x.pl` now treats `I` as the value of `-l`, so it takes no next word.
CHECK: clean (cargo check, cargo clippy -D warnings; cargo fmt run)
TESTS RUN: `cargo test -p tw-core unwrap` 13 passed; `cargo test -p tw-core title` 8 passed. The new examples are in `perl_bunched_c_and_m_take_no_word`.
Tester not spawned: the change is covered by the new tests.


## [coder] 2026-12-26 09:32

NOT RUN ON A MAC: the new and changed Mac tests and the release CPU test only compile and pass clippy for aarch64-apple-darwin. The CPU saving is unmeasured. Tester was not spawned because I have no Agent tool in this session. Nothing is committed.

FILES:
/home/user/process_tracker/crates/tw-platform/src/lib.rs
/home/user/process_tracker/crates/tw-platform/src/macos.rs
/home/user/process_tracker/crates/tw-platform/tests/macos.rs

STRUCTURAL:
- New public `tw_platform::snapshot_full()`, which reads argv and cwd for every process and is meant for tests. `snapshot()` and `snapshot_with_stats()` now read them only for processes with a terminal, their parents and their descendants. The argv/cwd "tried" counts printed by the CPU test drop accordingly; `tests/cpu.rs` is unchanged.
- The selection is `near_a_terminal` in `lib.rs`, platform-independent, with a unit test that runs on Linux.
- Failed terminal names (2a): each is looked up at most once per snapshot and not kept across snapshots. Repeat hits within a snapshot count in `tty_remembered`.
- The existing Mac test `snapshot_contains_this_process` now uses `snapshot_full()`, since a test run with no terminal would get no argv or cwd for itself from `snapshot()`.
- New Mac test `reading_less_finds_the_same_jobs_titles_and_steps` compares only its own job and two steps (one detached with setsid through perl). Comparing every job on the machine would be flaky while other tests start and stop processes.

UNSURE:
- A process in a job's process group that has no terminal and is not below a terminal process now has no argv or cwd. Its step would fall back to the short name. I expect macOS group members to share the controlling terminal (assumed, not verified). I kept to the three sets in the BUILD line.
- The new Mac test assumes `/usr/bin/perl` setsid succeeds for a backgrounded child of `sh -c`. If it fails, the step count assertion will show it.
- No test covers the once-per-snapshot lookup (2a); `tty_for` is Mac-only and calls `devname` directly.

CHECK: clean. cargo check and clippy (`--all-targets -D warnings`), both on the host and on aarch64-apple-darwin; cargo fmt applied.
TESTS RUN: `cargo test -p tw-platform` on Linux, 3 passed, 0 failed (the Mac-only tests are compiled out there).


## [reviewer] 2026-12-26 09:33

VERDICT: SHIP — the narrowed read covers every argv/cwd consumer I traced; no blocking code defect, but one doc sentence this commit made untrue should be fixed (BUILD puts such lines in scope).

BLOCKING: none

CHECKS ASKED FOR:
1. Coverage holds (crates/tw-platform/src/lib.rs:108-129):
   - Leader, group members (editor check) and step members with a terminal are seeds.
   - A sudo leader's fallback descendants (crates/tw-core/src/select.rs:126-133) and detached steps are covered by the walk down.
   - The leader's parent, used for the shell check and cwd (select.rs:227, :281-285; crates/tw-core/src/steps.rs:111-116), is added by the `ppid` line.
   - `Tree::ancestors` in select and steps only uses pids, so higher ancestors need no argv.
2. The one gap needs a member of the job's process group with no terminal that is also not below any terminal process (select.rs:156-159 takes members by pgid alone). It would get empty argv and no cwd, so a step title would fall back to the short name. A process group sits inside one session and the controlling terminal is inherited at fork, so I do not expect this on macOS. UNVERIFIED: XNU fills `e_tdev` from a per-process flag (P_CONTROLT) as well as the session; I did not read kernel source. Not worth code.
3. The CPU test still measures jobs that get argv: both run under `script`, so they have a terminal, and `reparent` runs after the read (crates/tw-platform/tests/cpu.rs:33-34, :59-60). Its `busy_steps >= 2` check would also pass on short names alone (cpu.rs:92-96), so it does not itself prove argv was read.
4. The failed-name lookup is right: the set is local to one snapshot (crates/tw-platform/src/macos.rs:100) and the repeat path builds the same `tty?<dev>` name (macos.rs:289-292). Failures are not kept across snapshots.
5. The Mac test is adequate for descendants: `narrow == full` with 2 steps would fail if the detached `sleep 31` lost its argv. Limits:
   - It does not exercise the parent read, because `reparent` sets the job's parent to 1 (crates/tw-platform/tests/macos.rs:153). Only the unit test at lib.rs:137-160 guards the `ppid` line.
   - It does not assert that `sleep 31` really lost its terminal. If `setsid` failed, the test would pass without testing the walk down (by reading the script, it should succeed, since the backgrounded perl is not a group leader).
   - It compares only its own job (macos.rs:157), which is narrower than BUILD's wording but avoids flakiness from unrelated processes.

BACKLOG CANDIDATES: none

MISSED EDGE CASES: none that I believe are real beyond the unverified one in check 2.

STALE DOCS:
- docs/how-it-works.md:18 says the command line and folder are asked for every process; now only for processes with a terminal, their parents and descendants. Its `macos.rs:214-259` reference has also moved.
- docs/how-it-works.md:15-17 and :85, :102 cite `macos.rs` line numbers that this commit shifted.

GIT: clean (working tree clean; the commit holds only the three scoped files). Mac CI result not checked.

COLD-READ: yes. `near_a_terminal`, `wanted`, `read_all` and `unnamed` read as what they do.


## [coder] 2026-12-26 09:56

Round 3 (3a, 3b, 3c) is built and not committed. No tester was spawned because I have no Agent tool in this session. The macOS tests were not run (no Mac). They were only compiled and linted for aarch64-apple-darwin.

FILES (all under /home/user/process_tracker):
crates/tw-core/src/tracker.rs
crates/tw-core/src/steps.rs
crates/tw-core/src/select.rs
crates/tw/src/top.rs
crates/tw-platform/tests/macos.rs
crates/tw-platform/tests/cpu.rs (one call site only; budget untouched)
docs/how-it-works.md (the two known-limit lines that became untrue, the "A dash" sentence, and tracker.rs line refs; the file already had an uncommitted Round 2 edit, which I kept)

STRUCTURAL:
- `Member` has a new `ppid: i32` field.
- `StepTracker::tick(&Snapshot, &[Job], Vec<Vec<Step>>)` takes the snapshot in place of `now_secs`.
- In 3a, an "exited" member is one whose usage was read last tick and is not read now, whether or not it is still listed. This covers a child reaped between the process list and the usage read, where its CPU reaches the parent while the child is still a member.
- I changed one existing test, `paused_needs_one_whole_group_stopped`. Its last step now supplies usage for every member, because under 3b a partly read job is `—`, not quiet.

UNSURE:
- 3b: a member that exits between the process list and the usage read makes an otherwise idle job show `—` for that tick. This follows 3b as written, but could flicker on jobs with idle helpers.
- 3a: if a child and its parent both exit in the same tick, no credit reaches the grandparent (the spec covers direct parents only), so a false `working` is still possible there.
- 3a: a member that leaves the job while still alive also leaves credit for its parent. That can hide up to that much of the parent's CPU for two ticks.
- 3c: a detached step's `DONE` is tested only with synthetic records, not on a real detached process.

CHECK: clean. `cargo check --workspace`, `cargo clippy --workspace -- -D warnings` (also with `--all-targets`, and for `--target aarch64-apple-darwin --all-targets`), and `cargo fmt`.

TESTS RUN:
- `cargo test -p tw-core tracker`: 13 passed.
- `cargo test -p tw-core steps`: 16 passed.

One mishap: a stray `cat` in my first edit command sat waiting on input for about 20 minutes. I killed only that process (my own) and removed the empty `/tmp/e.py` it created.


## [reviewer] 2026-12-26 09:58

VERDICT: SHIP — 3a, 3b and 3c match BUILD as written, and nothing blocks. I did not run tests; the Mac behaviour of 3a and 3c is checked only synthetically.

BLOCKING: none

ON CODER'S DOUBTS:
- (a) The one-tick `—` is real (`/home/user/process_tracker/crates/tw-core/src/tracker.rs:156-158`) but not blocking. It needs a member to exit between the snapshot and its usage read, in a job that did no work that tick. The quiet counter is unaffected (`tracker.rs:146-149`), so the next tick shows the right number. I infer it is rare from that short window; it is not measured.
- A fix exists that keeps B6. Show `—` only if some member is in neither `usage` nor `prev.usage`, meaning it was not read this tick or last tick. A permanently unreadable or newly launched unreadable member still gives `—`. A member that turns unreadable (for example, it execs a setuid binary) shows quiet for one tick, then `—`. It needs no new state. Coder's "also unreadable last tick" would need a stored set and would show quiet for one tick for each new unreadable helper. With my version, the assertion at `tracker.rs:340` becomes `Quiet(1)`.
- (b) Confirmed, and within BUILD 3a's wording ("its parent is still a member").
- (c) Confirmed, limited to two ticks, and needs an unusual case. Not blocking.
- (d) Synthetic testing is adequate for 3c. It compares only pid and start time against the whole process list (`/home/user/process_tracker/crates/tw-core/src/steps.rs:236-240`, `:267`), which the Mac reader fills for every non-zombie, terminal or not (`/home/user/process_tracker/crates/tw-platform/src/macos.rs:63-71`).

BACKLOG CANDIDATES:
- An idle job can flicker `—` for one tick when a member exits mid-read (`tracker.rs:156-158`; fix above).
- An idle job can show a false "working" when a child and its parent exit together, because the child's CPU gets no credit (`tracker.rs:67-73`). Walking `prev.parents` up to the nearest surviving member would fix it.

MISSED EDGE CASES (paths are `/home/user/process_tracker/crates/tw-core/src/tracker.rs`; all from reading the code, none run):
1. Idle 20 > 21 (10 ms used) > 22 (500 ms used), with 21 and 22 both exiting and reaped up the chain. Expected quiet. Actual: 20 rises 510 ms, only 10 ms is credited, so it shows working (`:67-73`).
2. A child exits but its parent waits on it more than two ticks later. Expected quiet. Actual: the credit is dropped, so the late rise shows as working (`:97-102`, `:175`).
3. A child with 60 s of CPU becomes its own listed job while its busy parent stays in the old one. Expected the old job to show working. Actual: the live child is treated as exited, and the credit can hide the parent's work for up to two ticks (`:66-73`).

STALE DOCS (all in `/home/user/process_tracker/docs/how-it-works.md`):
- `:93` cites `view.rs:29` for the dash; the label code is at `view.rs:60`. This round edited that line.
- `:85` cites `macos.rs:144-168` and `:183-188` for usage and time conversion; they are now at `macos.rs:226` and `:265`.
- `:15-17` cite old `macos.rs` lines; the zombie skip is at `:67`, the list read at `:135` and the record copy at `:203`.
- `:25-32` and `:43` cite `select.rs` lines that this round's two added lines shifted.
- `:87` does not mention that an exited child's CPU is now discounted from its parent's rise, so "used CPU worth at least 1%" is incomplete.

GIT: clean (seven modified files, all in scope, nothing staged or untracked)

COLD-READ: yes. `exited_credits`, `fresh` versus `prev.credits`, and the `alive` set are followable from their comments and tests.


## [reviewer] 2026-12-26 09:59

VERDICT: FIX — titles can now show part of a password, or a flag's value, when it is attached to the flag; nothing else blocking. Found by reading the code; I did not run it.

BLOCKING:
1. `crates/tw-core/src/title.rs:44-48` applies `without_login` before the "is this a flag?" check. The non-URL branch (`crates/tw-core/src/unwrap.rs:434-448`) treats the whole flag as `user:pass@host` and returns only the text after `@`, which no longer starts with `-` and is shown as a word.
   - `curl -uadmin:P@ssw0rd https://x.com/file` gives `curl ssw0rd` (part of the password).
   - `curl --proxy=bob:pw@proxy:8080 https://x.com/file` gives `curl proxy:8080` (the flag's value).
   - This breaks the DO NOT "do not show any flag, or the word after a flag". It is a regression: main skipped both as flags.
   - The second-word lookahead has the same hole (`title.rs:64-67`): `docker login --password=a:b@c` gives `docker login c`.
   - It also reaches script arguments and step titles, which use the same function.
   - `logins_are_never_shown` (`title.rs:163-181`) has no case with a flag attached; add these. A fix inside the current design is to decide "flag" on the raw word, for both the first and second word.

BACKLOG CANDIDATES:
- A job can still flash a false "working" when a helper and its own child both exit between ticks (e.g. `make` runs `sh`, which runs `cc`). The child's CPU is credited only to the vanished `sh` (`crates/tw-core/src/tracker.rs:66-73`) but reaches `make` when reaped. This is within BUILD 3a's wording, so not blocking.
- A plain `user:pa/ss@host` word still shows part of the password: `unwrap.rs:439` leaves it alone because of the `/`, and it is then shortened as a path to `ss@host`.

MISSED EDGE CASES:
1. `curl -uadmin:P@ssw0rd url` → `curl <file>` → `curl ssw0rd` (`title.rs:44`, `unwrap.rs:447`).
2. `curl --proxy=bob:pw@proxy:8080 url/file` → `curl file` → `curl proxy:8080` (`title.rs:44`).
3. `git push --repo=a:b@host` → `git push` → `git push host`, via the lookahead (`title.rs:64`).
4. `curl user:pa/ss@host` → `curl host` → `curl ss@host` (`unwrap.rs:439`).
5. A job's `sh` and its `cc` both exit between two ticks, parent idle → `quiet` → `working` for one tick (`tracker.rs:66-73`).

The other interactions held up on reading:
- The narrowed argv/folder read still covers every process that job selection and steps look at: the terminal group, its parents and descendants.
- The new `ppid` and the credit logic depend only on usage, not on the narrowed read.
- The 5-second rule and the tracking of detached steps do not conflict.

STALE DOCS:
- `docs/how-it-works.md:101` and section 8 (lines 85-93): nothing mentions that an exited helper's CPU is now subtracted, and the "false working" limit was removed although the nested case above remains.
- Line-number drift, not blocking:
  - `docs/how-it-works.md:15-17`, `:68` and `:85` cite `macos.rs` ranges that moved when the file grew.
  - `docs/how-it-works.md:106` cites `lib.rs:30-34`; the non-Mac errors are now at `lib.rs:54` onwards.

GIT: clean (empty `git status`, three commits, no protected files in the diff).

COLD-READ: yes.

UNVERIFIED: round 3 on a Mac (the board records GitHub Mac passes for rounds 1–2 only), and the owner's-Mac build check with cyan step names in goal 1.

Board: /home/user/process_tracker/.claude/board/sessions/60fd081d-eac2-5db1-a793-56bdc97ca022.md


## [coder] 2026-12-28 09:29

FILES: /home/user/process_tracker/crates/tw-core/src/title.rs (uncommitted)
STRUCTURAL: none
UNSURE:
- One change beyond "decide flag on the raw word". A flag with a login inside it (e.g. `-uadmin:P@ssw0rd`) now counts as already carrying its value, so it no longer swallows the next word. Without this, the first example gives `curl`, not `curl file`.
- A short flag with its value attached but no `@` (e.g. `-uadmin:pw https://x.com/file`) still swallows the URL and shows just `curl`. That leaks nothing, and I left it alone.
- unwrap.rs is unchanged. Its `without_login` calls are only on the script path and its path parts, not on flags.
- I did not spawn tester: I have no Agent tool in this run.
CHECK: clean (cargo check --workspace, cargo clippy --workspace -- -D warnings, cargo fmt)
TESTS RUN: cargo test -p tw-core: 80 passed, 0 failed; all four CHECKPOINT examples added to `logins_are_never_shown`


## [verification-master] 2026-12-28 09:34

GOAL: Does branch claude/tw-finish (67a003d, cfa5540, 35454d4, 31dbce1) meet the board's three GOALS against BUILD? Was each change needed? Do realistic argv leak a flag, a flag's value or a password into a title? Is any line in docs/how-it-works.md now untrue? I reframed "audit before marking done" as "does it work, and was it needed".
CHECKPOINT: done
VERDICT: UNVERIFIED. Nothing I could test fails. Goal 1's hand check on the owner's Mac and goal 3's "slower Macs" claim can only be proven on a Mac. Mac CI for 31dbce1 is still queued: `gh api .../commits/31dbce1/check-runs` returned `linux completed success`, `macos queued null`.

Bad news first:
- Code text still reaches titles through a bunched one-liner flag. This was already true on main, and BUILD never named it. It still breaks the DO NOT about showing the word after a flag.
  - `perl -lne 'print if /password=(\w+)/' log.txt` gives `password=(\w+) log.txt`.
  - `perl -ne` and `ruby -ne` show their code text the same way.
  - `node -pe process.env.TOKEN` gives `process.env.TOKEN`.
  - Shown by my scratch run; the cause is the exact-match one-liner checks at `crates/tw-core/src/unwrap.rs:251` and `:267`.
- Malformed URL logins still show part of a password. These are known reviewer findings and still unfixed (`crates/tw-core/src/unwrap.rs:426-448`):
  - `curl https://user:pa?ss@x.com` gives `curl user:pa`.
  - `curl https://user:pa/ss@x.com` gives `curl ss@x.com`.
  - `curl user:pa/ss@host` gives `curl ss@host`.
- One regression against main, unverified: `tsx watch --clear-screen false src/a.ts` gives `false a.ts`; main gave `watch a.ts`. It only matters if tsx really accepts `--clear-screen false` with a space.

PER GOAL
- **Goal 1 (steps wait 5 seconds; real build with cyan names on the owner's Mac): code PASS, Mac part UNVERIFIED.**
  - A young step is hidden the same way as glue (`crates/tw-core/src/steps.rs:142-143`).
  - A step that exits young never enters the tracker's memory, so it is never DONE.
  - Tests: `a_young_step_is_hidden_and_passes_its_children_up` and `a_step_that_exits_young_is_never_done` (steps.rs, around lines 359 and 470).
  - Only the owner can check the cyan names and a real build's steps by hand.
- **Goal 2 (titles for the known cases): PASS.** Every BUILD example from 1b–1f produces the expected title in my scratch run against tw-core: bash `-eo`, `-euo` and `+eo`; `python3 -uW`; `perl -wC`, `-MDBI`, `-CI` and `-MCGI -e`; `ruby -x`; node `--inspect-port`, `--title` and `-C`; tsx in all four forms; env `--unset`, `--chdir`, `--split-string` and `--unset=`; URL logins; the four CHECKPOINT examples.
- **Goal 3: PASS on code; CPU on slower Macs UNVERIFIED.**
  - Pipe: the terminal check comes first, then `try_init` with `restore` on failure (`crates/tw/src/top.rs:16-32`). `crates/tw/tests/top.rs` passes.
  - CPU: CI on GitHub's Mac measured 0.32 ms (cfa5540) and 1.05 ms (35454d4) per refresh. Those runners are not "slower Macs", and 31dbce1 is unmeasured.
  - Liveness and detached steps: 3a, 3b and 3c have synthetic tests only (`crates/tw-core/src/tracker.rs:287-355`, `steps.rs` `a_step_that_leaves_the_job_is_done_only_once_it_exits`). 1h: `crates/tw-core/src/select.rs:228`.

CORRECT
- Tests, lint and format: `cargo test --workspace` passes (tw 5+1, tw-core 80, tw-platform 3). `cargo clippy --workspace --all-targets -- -D warnings` and `cargo fmt --check` are clean.
- Scope: no files the board protects, no Cargo changes, no new `unsafe` (`git diff origin/main...HEAD --name-only`).
- Question 3, no leak in any of these forms (each title is from my scratch run):
  - curl `-u`/`--user` in attached, `=` and separate forms → `curl file`.
  - curl proxy: `--proxy=`, `--proxy` separate, `-xbob:pw@…` and `http://bob:pw@…` → `curl file`.
  - curl headers: `-H` separate, `-HX-Token:abc@def`, `--header=` → `curl file`.
  - `curl -HAuthorization: Bearer SECRET` → `curl`.
  - `git clone https://user:TOKEN@…` → `git clone`.
  - `git clone git@github.com:a/b.git

[truncated by board_write hook]


## [coder] 2026-12-29 09:59

Round 4 (4a, 4b) is built and uncommitted. Nothing was tried on a Mac, so cyan step names and a real `sudo` job still need the owner's hand check. I did not spawn tester: this session has no Agent tool.

FILES:
/home/user/process_tracker/crates/tw-core/src/view.rs
/home/user/process_tracker/crates/tw/src/top.rs
/home/user/process_tracker/crates/tw-core/src/steps.rs
/home/user/process_tracker/crates/tw-core/src/select.rs

STRUCTURAL:
- New `Style::Name` (cyan, not bold) is used for step names. `Style::Title` (bold cyan) is now used only for the command on a job row.
- `select.rs` has a new `pub(crate) fn stand_in`, the descendant that titles a job whose leader has unreadable argv. `real_command` and the step builder both use it.
- `tw ls` output code is untouched; only `top_lines` and its private helpers changed in `view.rs`.

UNSURE:
- On a job row, everything before the last ` · ` is bold cyan, including the subcommand (`npm install`). Paths there are not dimmed.
- As with the job's own program, 4b skips every step in the job with the titling program, however deep. For example, a `make` nested under `sudo make` shows no step.

CHECK: clean. `cargo check --workspace`, and `cargo clippy --workspace --all-targets -- -D warnings` on Linux and aarch64-apple-darwin.

TESTS RUN: `cargo test -p tw-core` 82 passed. `cargo test -p tw` passed, including the styling test in `top.rs` and the piped-stdout test. New tests cover the job-row highlight (including a cut title) and the `sudo` step skip. No lines in `docs/how-it-works.md` became untrue, so it is unchanged.


## [coder] 2026-12-29 10:20

Round 5 (5a) is built and uncommitted. I did not spawn tester, because I have no Agent tool here. Run it yourself if you want it.
Not tried on a Mac: the colours have not been seen on a real screen. The Mac test files were only compile-checked for aarch64-apple-darwin, not run.
I also edited two files outside your list: the Mac tests `tw-platform/tests/cpu.rs` and `macos.rs` call `top_lines` and no longer compiled. Each now passes `&[]` for colours. The CPU budget and policy are unchanged.

FILES (all under /home/user/process_tracker/):
crates/tw-core/src/view.rs
crates/tw/src/top.rs
crates/tw-platform/tests/cpu.rs
crates/tw-platform/tests/macos.rs

STRUCTURAL:
- `tw_core::top_lines` takes a new `colours: &[usize]` argument (one per job, after `steps`; a missing entry means the first colour).
- `Style::Title` and `Style::Name` now carry that colour index. `lib.rs` is unchanged.
- The palette and the title-to-colour memory (`Colours`) are in `top.rs`. Colours are assigned once per refresh, not once per draw.

UNSURE (judgement calls on 5a, worth a check):
- A title on screen keeps its colour even after a gap of more than 60 s between refreshes (for example, `tw top` itself was suspended).
- A remembered title that is off screen does not reserve its colour. A new title can take it, so the two share it if the old one returns within 60 s. I read "not used by any job on screen" as requiring this.
- Two jobs with the same title share a colour and count as two uses when picking the least-used one.

CHECK: clean. `cargo check --workspace`; `cargo clippy --workspace -- -D warnings` for Linux and aarch64-apple-darwin, each also with `--all-targets`; `cargo fmt --check`.
TESTS RUN:
- `cargo test -p tw-core`: passed, including the new test that steps share their job's colour.
- `cargo test -p tw`: passed (8 unit tests and 1 piped-stdout test), including new ones for different titles, a returning title and reuse of the least-used colour.
- `tw ls` text: its renderer (`crates/tw-core/src/format.rs`) is untouched and its existing text test passed in the `tw-core` run. I added no new test for it.
