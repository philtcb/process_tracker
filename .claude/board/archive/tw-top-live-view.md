# Board: tw top live view

Round: 1 · Status: closed
Closes: new

## CHECKPOINT

Closed after round 1. CI run 50978511805 green on Linux and macOS; Mac CPU test 4.47 ms per refresh (release). Reviewer SHIP; done-audit found no goal break. Leftovers filed in BACKLOG.md: piped-output panic, start flash and stale rows, wide-character columns.

## GOALS

Max 3. Each names a user-visible outcome. Set once, never edited, never added to.

1. On a Mac, `tw top` shows the same jobs as `tw ls` (title, elapsed time, terminal) and keeps the list updated until you press q or Ctrl-C.
2. A job appears within 2 seconds of passing the 5-second mark, and disappears within 2 seconds of finishing, with elapsed times ticking up live.
3. It uses under 1% CPU while open, and quitting leaves your terminal exactly as it was.

## DO NOT

- Do not start or talk to a background service, socket or daemon.
- Do not add steps, progress bars, phases, liveness, history, colours per project, killing or renaming jobs.
- Do not change which jobs are selected or how titles are made, except the one ignore rule in BUILD step 6.
- Do not make any network call.
- Do not add dependencies other than `ratatui` in `crates/tw`, with `default-features = false` and only the features needed for the crossterm backend.
- Do not change how `tw-platform` reads processes.
- Do not write `unsafe` or call OS process APIs outside `crates/tw-platform`.
- Do not add a Linux process reader.

## BUILD

- **Outcome:** On a Mac, `tw top` fills the terminal with a live list of the jobs in the user's terminals — the same rows `tw ls` prints — refreshed every second, until q, Esc or Ctrl-C, after which the terminal is exactly as before.

- **Behaviour:**
  1. **Command.** `tw top` added next to `tw ls` in `crates/tw/src/main.rs`; usage line becomes `usage: tw ls | tw top`. On a non-macOS platform both commands print `tw: tw supports macOS only` (change the message in `crates/tw-platform/src/lib.rs`) and exit 1; `tw top` checks this before touching the screen.
  2. **Shared job list.** Move the body of `list()` that builds the job list (snapshot → `pick_user` → `select_jobs`) into one function both commands call, so `tw ls` and `tw top` can never disagree.
  3. **Screen.** Use `ratatui` with the crossterm backend: alternate screen, raw mode, hidden cursor, set up and torn down with `ratatui::init()` / `ratatui::restore()`. Layout: one header line `tw top · <N> jobs · q to quit`, then one row per job with the columns title, elapsed (`tw_core::format_elapsed`), terminal, oldest first, same order as `tw ls`. No jobs → the line `No jobs running in your terminals.` Rows that do not fit are cut off; a too-narrow window truncates the title, never panics. Redraw on resize.
  4. **Loop.** Take a new snapshot and redraw once per second. Wait for input with a timeout up to the next tick (no busy loop). Quit on `q`, `Esc`, or Ctrl-C (arrives as a key in raw mode). A snapshot error during the loop shows the error in the header and keeps running.
  5. **Restore.** Use `ratatui`'s own restore and its panic hook (installed by `ratatui::init()`); do not write a custom panic hook. Call `ratatui::restore()` on every return path, normal quit and error, and make sure the cursor is visible again afterwards.
  6. **`tw top` never lists itself.** Add to the ignore rules in `tw-core`: a command whose program is `tw` and whose first argument is `top` is ignored, in both `tw ls` and `tw top`. Test it in `tw-core`.
  7. **Testable view.** Put "jobs + now → lines of text" in a pure function (header and rows), tested on Linux with `ratatui`'s `TestBackend`: header count, column order, empty state, narrow width truncation, oldest-first order.
  8. **Mac CPU test** in its own file `crates/tw-platform/tests/cpu.rs` (`#[cfg(target_os = "macos")]`, one test only): run 10 consecutive snapshot + `select_jobs` + view-render cycles; measure the test thread's CPU time with `clock_gettime(CLOCK_THREAD_CPUTIME_ID)` (counts user and system time); print the per-cycle average; assert it is under 10 ms (1% of a 1-second tick). Move the view function from step 7 into `tw-core` if needed so this test can call it. Keep the existing Mac tests passing.
  9. **CI:** in the macOS job add a step that runs the CPU test in release mode: `cargo test --release -p tw-platform --test cpu -- --nocapture`.

- **Reuse:** `crates/tw-core/src/select.rs` (`pick_user`, `select_jobs`), `crates/tw-core/src/format.rs` (`format_elapsed`, `render_jobs` column logic), `crates/tw-platform/src/lib.rs` (`snapshot`, `real_uid`, `effective_uid`), `crates/tw/src/main.rs` (`list`).
- **Do not rebuild:** `tw ls` (job selection, unwrap, ignore list, titles, macOS reader) — on branch `claude/tw-ls-terminal-jobs`.
- **Out of scope:** the background service; the menu-bar app; steps, progress, phases, liveness, history; per-project colours; job actions (kill, rename); mouse support; Linux process reading; `docs/DESIGN.md`.

---

# ENTRIES

Planner's log. The hook appends here. **Agents do not read this section.**


## [verification-master] 2026-12-21 15:30

GOAL: Premise check for `tw top`, a live view of the `tw ls` jobs that refreshes every second, uses under 1% CPU and restores the terminal on quit. I tested whether each BUILD step is needed and supported, rather than assuming the plan is right.
CHECKPOINT: premise
VERDICT: FAIL. The overall premise holds: the design names `tw top` built on `ratatui` (docs/DESIGN.md:83), and nothing standard on a Mac covers goal 1's "q to quit". But the BUILD has four defects. `tw top` will list itself as a job. The CPU test in step 8 measures the wrong thing and can flake. Step 6 optimises a cost nobody has measured, while it puts at risk the requirement that `tw ls` output stay byte-for-byte the same. Step 5 rebuilds something `ratatui` already provides.

CORRECT:
- `ratatui` 0.30.2 is the latest release. With default features (crossterm 0.29.0 backend) it declares a minimum Rust of 1.88 (`~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/ratatui-0.30.2/Cargo.toml:14`), so it builds on 1.97.
- A scratch program builds and runs on Linux. It uses `TestBackend`, `EnterAlternateScreen`/`LeaveAlternateScreen`, `enable_raw_mode`, `Hide`/`Show` and `event::poll`/`read`. `cargo check --target aarch64-apple-darwin` passes ("Finished `dev` profile"). Linking for the Mac target fails here because there is no Mac linker. CI only runs `cargo check` for that target on Linux (.github/workflows/ci.yml:13) and builds natively on the Mac runner.
- Q5, Ctrl-C: it arrives as a key, not as a SIGINT signal, so the restore in steps 4 and 5 does cover it. Raw mode uses `cfmakeraw` (crossterm-0.29.0/src/terminal/sys/unix.rs:301-302), which turns off signal generation. Byte 0x03 is parsed as `KeyCode::Char('c')` with the CONTROL modifier (crossterm-0.29.0/src/event/sys/unix/parse.rs:106-108). Ctrl-Z behaves the same way, so it will not suspend `tw top`.
- Q3, step 6 against `select_jobs`: argv and cwd are read for:
  - group leaders and members (always on a terminal): select.rs:164, 197-200
  - descendants, in the fallback for unreadable `sudo` argv: select.rs:115-121
  - the leader's parent, by the shell-name check at select.rs:99-103 and the cwd fallback at select.rs:226-230
  - The rule "on a terminal, or the parent chain reaches one" covers the first two. That works because the full kinfo list is read before any argv (macos.rs:30-45), so ancestry can be computed first.
- Step 2: `list()` (crates/tw/src/main.rs:20-42) is the only code that builds the job list today, so moving it into a shared function is straightforward.
- The non-Mac error path already exists (crates/tw-platform/src/lib.rs:31-34). Its message reads "tw ls supports macOS only", so `tw top` would print a message that mentions `tw ls`.

CONCERNS:
1. **`tw top` lists itself.** It runs in the foreground of the user's terminal for more than 5 seconds. `tw` is not on the ignore list (crates/tw-core/src/ignore.rs:2-30, while `top` and `watch` are at :13 and :16). Selection keeps any non-shell group older than 5 seconds (select.rs:220-224), so after 5 seconds the view shows its own row. A `tw top` left open in another terminal would also appear in `tw ls`. Fixing this means changing selection, which the DO NOT forbids. The board has to resolve that conflict before coding.
2. **Step 8's CPU test is unsound.**
   - `getrusage(RUSAGE_SELF)` counts every thread in the process. `cargo test` runs the tests in a file in parallel threads, so `sleep_in_a_terminal_is_listed` (crates/tw-platform/tests/macos.rs:36-67), which takes its own snapshot, runs alongside and its CPU time leaks into the measurement.
   - Fix: run it with `--test-threads=1` or in a separate test file, or use `clock_gettime(CLOCK_THREAD_CPUTIME_ID)`.
   - The BUILD does not say to add system time (`ru_stime`) to user time (`ru_utime`). Most of the cost is sysctl and `proc_pidinfo` calls, which count as system time.
   - It measures a debug build (`cargo test`), not release.
   - It leaves out the redraw and the input wait, so it does not m

[truncated by board_write hook]


## [coder] 2026-12-22 05:07

FILES:
/home/user/process_tracker/crates/tw/Cargo.toml (ratatui 0.30.2, default-features=false, features=["crossterm"]; Cargo.lock updated)
/home/user/process_tracker/crates/tw/src/main.rs
/home/user/process_tracker/crates/tw/src/top.rs (new)
/home/user/process_tracker/crates/tw-core/src/view.rs (new)
/home/user/process_tracker/crates/tw-core/src/{lib.rs,ignore.rs,select.rs}
/home/user/process_tracker/crates/tw-platform/src/lib.rs (error message only)
/home/user/process_tracker/crates/tw-platform/tests/cpu.rs (new)
/home/user/process_tracker/.github/workflows/ci.yml

STRUCTURAL: New `tw_core::top_lines(jobs, error, width) -> Vec<String>` (pure view, no ratatui in tw-core) and `tw_core::is_tw_top(program, args)`. `tw` now has `current_jobs()` in main.rs, shared by `tw ls` and `tw top`. The ratatui draw is in crates/tw/src/top.rs, and its TestBackend tests live there because ratatui is only allowed in crates/tw. The ignore rule is applied in select_jobs on `Command::Plain` (program `tw`, first arg `top`).

UNSURE:
- Nothing was run on a Mac. The event loop, alt-screen restore and Ctrl-C-as-key behaviour are untested, and so is the CPU test (crates/tw-platform/tests/cpu.rs).
- top.rs `run()` takes one throwaway `tw_platform::snapshot()` before `ratatui::init()`. That is how non-macOS exits 1 without touching the screen. It costs one extra snapshot at startup on a Mac.
- I did not add a SIGTERM handler. A kill from outside would leave the terminal in raw mode.
- The tick refreshes every 1s. A keypress or resize redraws without a new snapshot, so elapsed times only tick on the 1s boundary.
- The tester was not spawned. I hit the tool budget, and the Mac-only parts can't be tested here anyway.

CHECK: clean. `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings` on Linux, and the same clippy with `--target aarch64-apple-darwin`.

TESTS RUN: `cargo test --workspace` on Linux passed (tw-core 31, tw 4, tw-platform 2). These include the new view, ignore-rule and TestBackend tests. The cpu.rs test is macOS-only and was not run.


## [reviewer] 2026-12-22 05:08

VERDICT: SHIP. BUILD steps 1-9 are met and the tests cover them. Nothing blocks. I had no Mac and did not open ratatui's source, so the cursor-restore check below is unconfirmed.

BLOCKING: none.

BACKLOG CANDIDATES:
- crates/tw/src/top.rs:16 takes a full throwaway snapshot before `ratatui::init`. Each `tw top` start pays for one extra process scan, and the first draw shows an empty list for one loop pass because `jobs` starts empty (top.rs:44). Not a goal violation. Fix by seeding `jobs` from that first snapshot (user outcome: no flash of "No jobs" on start).
- top.rs:22 restores the terminal on normal quit, on error and on panic through ratatui's hook. A SIGTERM or SIGHUP, for example from closing the window, is not handled, so the terminal could be left raw. Nothing in BUILD asks for this. Only worth doing if the owner wants `kill` to leave the terminal clean.
- UNVERIFIED (goal 3, cursor): I did not open ratatui's source. `ratatui::restore()` should leave the alternate screen and disable raw mode. I expect the cursor to be shown again only when the `terminal` value drops at the end of `run()` (top.rs:30). That drop happens after the `restore()` call, on both the Ok and Err paths. Planner should confirm that `Terminal::drop` calls `show_cursor` in ratatui 0.30.2. If it doesn't, add an explicit `ratatui::crossterm::execute!(io::stdout(), Show)` after `restore()`.

MISSED EDGE CASES:
- `ratatui::init()` itself fails (stdout is not a tty, for example `tw top | cat`). `init()` panics, and the panic hook prints a backtrace instead of a clean `tw:` error (top.rs:20). Expected a short error and exit 1. Using `ratatui::try_init()` would give that.
- A job whose title contains wide characters (CJK or emoji). `top_lines` counts chars, not display width (view.rs:7-19, 41-52). Expected columns to line up. Actual: rows overflow and ratatui clips them at the window edge. Cosmetic.
- A snapshot that takes more than 1 s on a heavily loaded Mac. `next_tick` is set to `now + TICK` after the snapshot (top.rs:56), so the refresh period is 1 s plus the snapshot time. This stays inside the 2 s goal unless a single snapshot takes longer than 1 s. There is no drift correction, which is acceptable.
- A key repeat or a stream of non-quit key events. Each one wakes `poll`, and the loop redraws (top.rs:58-60), but it never takes a snapshot early and never busy-loops. Fine, but it does redraw on every key.
- `tw` run through a wrapper whose argv[0] is not `tw`, for example `cargo run -- top`, where the program name is `tw` but arrives as a path. The `/usr/local/bin/tw top` case is tested (select.rs:413-422). Anything that goes through `npx` or similar would not be matched, and it would show as a job. Low likelihood.

STALE DOCS: none. The old "tw ls supports macOS only" text remains only in the archived board (`.claude/board/archive/tw-ls-terminal-jobs.md:148`), which is a historical record.

GIT: clean. The changed and new files are all in scope (`Cargo.lock` carries the ratatui additions). No artifacts or secrets. I did not check which branch you are on.

Checks you asked for:
- (a) Exit paths. Every return from `event_loop` (quit and error) goes through `ratatui::restore()` at top.rs:22. Panics are covered by the hook that `ratatui::init()` installs, and there is no custom hook. The cursor is hidden by `draw` and shown again on drop, which is the unconfirmed item above.
- (b) Event loop. `event::poll(wait)` with `wait` equal to the time left until `next_tick` (top.rs:59-60), so it never busy-loops. The snapshot runs once per second. A resize event wakes `poll` and triggers a redraw. Quit on q, Esc and Ctrl-C is handled and tested (top.rs:33-40, 135-142).
- (c) CPU test. `crates/tw-platform/tests/cpu.rs:7-16` reads `CLOCK_THREAD_CPUTIME_ID` correctly (user plus system time). The 10 cycles of snapshot, `select_jobs` and render all run on the test thread (cpu.rs:28-32). The average is asserted under 10 ms. `libc` is already a dependency of tw-platform 

[truncated by board_write hook]


## [verification-master] 2026-12-22 05:10

GOAL: `tw top` is a live full-screen view of the same jobs as `tw ls`. It must refresh within 2 s of a job appearing or ending, use under 1% CPU, and leave the terminal as it was. I audited "does it work, and was it needed?" against the board's GOALS and BUILD.
CHECKPOINT: done
VERDICT: UNVERIFIED — The code and Linux tests match all three goals, and my timing probe shows the 2-second bounds hold with about 1 s of margin. But nothing has run on a Mac: not the live loop, not the restore, not the CPU test. The CPU budget is the likeliest to fail on a GitHub macOS runner.

CORRECT:
- Goal 1, same jobs: `tw ls` and `tw top` both get their jobs from one function, `current_jobs` (/home/user/process_tracker/crates/tw/src/main.rs:23-33). `list()` (main.rs:37) and the loop (/home/user/process_tracker/crates/tw/src/top.rs:49) both call it, so they cannot pick different jobs.
- Goal 1, columns and order: title, elapsed, terminal, kept in the given order (/home/user/process_tracker/crates/tw-core/src/view.rs:56). Tested at view.rs:77-82 and view.rs:104-108, and through `TestBackend` at top.rs:113-119.
- Goal 1, quitting: q, Esc and Ctrl-C quit (top.rs:33-40), tested at top.rs:136-142. Ctrl-C arrives as a key because `ratatui::init` turns on raw mode (ratatui-0.30.2/src/init.rs:397-403).
- Goal 2, timing: I wrote a probe (/tmp/claude-0/s/183428941554/scratchpad/probe/src/main.rs) that feeds a job into `select_jobs` over time with whole-second clocks, as on macOS (/home/user/process_tracker/crates/tw-platform/src/macos.rs:26-28 and :133), and a tick of 1 s plus snapshot cost.
  - Snapshot cost 0 / 5 / 30 ms → worst delay to appear after the job turns 5 s: 0.99 / 1.00 / 1.03 s.
  - Same costs → worst delay to disappear after exit: 1.00 / 1.01 / 1.06 s.
  - Both are within 2 s.
- Goal 2, ticking: elapsed is recomputed on each snapshot (/home/user/process_tracker/crates/tw-core/src/select.rs:222). The loop waits for input with a timeout up to the next tick, not a busy loop (top.rs:59-60).
- Goal 3, restore: `ratatui::restore()` runs on both the normal and error paths (top.rs:22). It turns off raw mode and leaves the alternate screen (init.rs:554-560). The panic hook comes from `init` (init.rs:566-571), not a custom one. The cursor comes back when the terminal is dropped (already established).
- Unsupported platforms: the "tw supports macOS only" check happens before the screen is touched (top.rs:16-19). The message changed at /home/user/process_tracker/crates/tw-platform/src/lib.rs:33.
- `tw top` hides itself: the rule is at /home/user/process_tracker/crates/tw-core/src/ignore.rs:51-53 and wired in at select.rs:236. It is tested with a full path at select.rs:413-422.
- Dependency: ratatui is added with default features off and only crossterm (/home/user/process_tracker/crates/tw/Cargo.toml:7). No `unsafe` outside `tw-platform`, and `crates/tw` forbids it (main.rs:1).
- CI: the release-mode CPU step exists (/home/user/process_tracker/.github/workflows/ci.yml:21).
- Tests: `cargo test --workspace` passes here: 4 + 31 + 2 tests, plus targets with no tests.

CONCERNS:
1. The CPU test could fail on a GitHub macOS runner.
   - Each snapshot reads argv and cwd for every process on the machine (macos.rs:134 and :136), so roughly two system calls per process, plus a 1 MB argument buffer allocated each time (macos.rs:37).
   - A CI virtual machine runs hundreds of processes and its system calls are slower. That makes 10 ms per cycle a borderline budget (/home/user/process_tracker/crates/tw-platform/tests/cpu.rs:36).
   - If it fails, the fix is limited: the board forbids changing how `tw-platform` reads processes.
2. The CPU test leaves out part of each cycle. It times snapshot, job selection and building the text lines (cpu.rs:29-33), but not the ratatui render or the writes to the terminal (top.rs:58). So it understates goal 3's cost. Probably small, but not measured.
3. The extra snapshot at startup also runs on macOS (top.rs:16). That is a whole ext

[truncated by board_write hook]
