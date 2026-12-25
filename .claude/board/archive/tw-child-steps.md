# Board: child steps under each job in tw top

Round: 3 · Status: closed
Closes: new

## CHECKPOINT

Closed after round 3 (owner-approved). Owner's Mac: full test suite passed incl. child-steps test; CPU 6.44 ms per refresh, steps 0.05 ms; brew, git clone, parallel sleeps as expected. Step names bold cyan at owner's request. Leftovers in BACKLOG.md.

## GOALS

Max 3. Each names a user-visible outcome. Set once, never edited, never added to.

1. Each job shows the commands running under it as steps, joined by tree lines (├─ └─): e.g. `brew.rb upgrade` with `curl …` under it. Wrappers and plain shells are skipped; identical steps are grouped (`clang ×6`).
2. Each step shows a status badge with symbol (▸ RUNNING, ✓ DONE) and how long it ran, with the path dim and the name bold. Finished steps stay listed under their job while `tw top` is open.
3. `tw top` still uses under 1% CPU on your Mac with steps shown.

## DO NOT

- Do not add progress bars, percentages or colours (ANSI colour palettes); use only bold, dim and reverse-video text styles.
- Do not show steps in `tw ls`; its output stays byte-for-byte the same.
- Do not add exit codes, pass/fail, history across `tw top` runs, or a background service.
- Do not change which jobs are selected or the liveness column. Change job titles only as BUILD steps 10.1, 10.2 and 11 say.
- Do not show flags, or the word right after a flag, in a step's title.
- Do not add dependencies.
- Do not write `unsafe` or call OS process APIs outside `crates/tw-platform`.
- Do not raise the CPU test's 10 ms limit.
- Do not apply the 5-second rule to steps; do apply the ignore list.

## BUILD

- **Outcome:** Under each `tw top` job row, an indented tree of its steps: the commands it runs, each with a badge, a name and a time.

- **Behaviour:**
  1. **Steps from a snapshot** (`crates/tw-core`, new module, pure). `current_jobs()` (`crates/tw/src/main.rs`) also returns the snapshot; the step builder takes the snapshot and a job, and reads parent pids, argv, `p_comm` and cwd from it. For each job, its steps are its member processes (`Job.members`) other than the job's leader, each unwrapped with the existing `unwrap()` and titled with the existing title rule:
     - **Shown at once:** a step appears from the first refresh that sees it. No 5-second rule for steps.
     - **Ignore list:** a member whose real command is on the ignore list (e.g. `ssh` under `git clone`) is not a step.
     - **Skip glue:** not a step, with its children attached to the nearest step (or the job) above it:
       - a member whose real command is a wrapper chain only;
       - a plain shell (`sh`/`bash`/`zsh` with `-c`, or with no script);
       - a member whose program equals the job's program (e.g. a sub-`make` under `make`, a second `ruby brew.rb`);
       - a member whose program equals its parent step's program (e.g. `node` forking `node`, `sudo` helpers).
     - **Nesting:** a step's parent is its nearest ancestor (by parent pid) that is a step; otherwise the job. The view indents at most 3 levels and folds deeper steps into the third.
     - **Grouping by program:** sibling steps with the same parent and the same program name (the unwrapped program, or the script name for runners) and the same state are shown as one step `program ×N` (N ≥ 2), e.g. `c++ ×6`. A single step keeps its full title (`c++ blowfish.cc`). A running group's time is its oldest member's.
     - **Unreadable argv** (e.g. root-owned under sudo): title and program from `p_comm`.
  2. **Finished steps** (`crates/tw-core`, kept across ticks like the liveness tracker): a step seen running in one tick and gone in a later one becomes DONE, with duration = last tick it was seen − its start time (whole seconds; `<1s` when 0). Identity is (pid, start time). Every finished step that was seen at least once is kept. Finished steps are listed flat under their job (no nesting), grouped by program like running ones (`✓ c++ ×6`). Per job show the 3 most recent finished entries; older ones fold into one line `✓ N earlier steps`. Finished steps of a job that has gone are forgotten with the job.
  3. **Step row content:** badge (`▸ RUNNING` or `✓ DONE`, in reverse video, bold), then the step title with the dim/bold rule — for a path or URL part, the leading folders dim and the last part bold; plain words bold — then the time in dim brackets: `(0:12)` running elapsed, `(3s)` / `(1:05)` for a finished duration.
  4. **Tree lines:** each step row starts with its indent and `├─ ` or `└─ `, with `│  ` continuing the parent's line, under the job row. Children sorted: running first (oldest first), then finished (most recent first).
  5. **Two-line step:** when a step's working folder differs from its job leader's, a second dim line under it shows that folder's project name (same project rule as job titles), e.g. `node-gyp rebuild` / `bcrypt`. Remember project names per folder in `tw top` so the disk is not checked for `.git` every refresh.
  6. **View** (`crates/tw-core/src/view.rs`): replace plain strings with a line model of styled segments (plain, bold, dim, reverse) in `tw-core`; `crates/tw/src/top.rs` maps it to ratatui spans. Job rows keep today's text exactly. If the screen runs out of rows, cut steps before jobs: as long as all job rows fit, they stay visible and a job's hidden steps fold into `… N more steps`; past that, rows are cut as today.
  7. **Tests (Linux):** step building (ignore list, wrapper and shell glue, same-program-as-job and same-program-as-parent skips, nesting, grouping by program, unreadable argv), finished-step tracking (DONE after disappearing, `<1s`, finished grouping, 3-most-recent fold, pid reuse, job gone), the dim/bold title split, the styles in the line model (bold, dim, reverse), tree-line drawing, row cutting.
  8. **Mac test** (`crates/tw-platform/tests/macos.rs`): a real terminal job `sh -c 'sleep 30 & sleep 30 & sleep 8; wait'`, re-parented as the existing tests do. At about 6 s the job has one step `sleep ×3` RUNNING; at about 10 s it has `sleep ×2` RUNNING and `sleep 8` DONE.
  9. **CPU:** `crates/tw-platform/tests/cpu.rs`: the busy job gets children (`sh -c 'sleep 60 & sleep 60 & while :; do :; done'`), and each cycle includes building steps and the step tracker; print their cost as its own line; the 10 ms limit stays.

  10. **Round 2 fixes:**
     1. **A flag never takes another flag as its value** (`crates/tw-core/src/title.rs`, `subcommand`): after a flag without `=`, the next argument is skipped as its value only if it does not itself start with `-`; if it does, it is a flag and the rule applies to it in turn. `curl -s -u admin:hunter2 https://api.x.com/v1` → `curl v1`; `curl -fsSL -u user:token https://x.com/a.zip` → `curl a.zip`. This applies to job titles and step titles alike. Test both, plus that every existing title test still passes.
     2. **sudo long options** (`crates/tw-core/src/unwrap.rs`, sudo wrapper): `--user`, `--group`, `--host`, `--prompt`, `--close-from`, `--chdir`, `--role`, `--type`, `--command-timeout` and `--other-user` take a value like their short forms. `sudo --user bob ls` → `ls`. Test it.
     3. **CPU test** (`crates/tw-platform/tests/cpu.rs`): count running steps only for the test's own jobs (pids in `pids`), and assert the busy job has at least two steps every cycle.
     4. **Second line under a step** (BUILD step 5): show the last folder name of the step's working folder (not the git-repo project) when it differs from the job leader's working folder: `web-app/node_modules/bcrypt` → `bcrypt`. Test with a `.git` present above it.
  11. **Round 3 fix (owner-approved extra round, this only):** wrapper flags given as a bunch (`crates/tw-core/src/unwrap.rs`, `skip_flags`): a single-dash argument of several letters (e.g. `-Eu`, `-Hu`) whose last letter is a value flag of that wrapper (e.g. sudo's `-u`, `-g`, `-C`, `-h`, `-p`, `-r`, `-t`, `-U`, `-D`, `-R`, `-T`) takes the next argument as its value. `sudo -Eu bob make` → `make`; `sudo -Hu bob pip install x` → `pip install x`. Applies to job and step titles. Test both, plus that every existing test still passes.
- **Reuse:** `crates/tw-core/src/select.rs` (`Job.members`; its private parent-chain helper, which may be made public), `crates/tw-core/src/unwrap.rs` (`unwrap`, `is_interactive_shell`), `crates/tw-core/src/title.rs` (`title`, `project_name`), `crates/tw-core/src/format.rs` (`format_elapsed`, `format_quiet`), `crates/tw-core/src/tracker.rs` (tracking pattern across ticks), `crates/tw/src/top.rs`, `crates/tw-platform/tests/common/mod.rs`.
- **Do not rebuild:** `tw ls`, job selection, job titles, liveness, the CPU fix — landed on `main`.
- **Out of scope:** progress bars, ANSI colours, exit codes, steps in `tw ls`, step history, expanding/collapsing steps by key, Linux.

---

# ENTRIES

Planner's log. The hook appends here. **Agents do not read this section.**


## [verification-master] 2026-12-24 09:17

GOAL: Premise check on child steps under each job in `tw top` (board goals 1-3). I tested whether the problem is real, whether the plan's data and rules can deliver the three goals, and whether its Mac test can pass. I did not assume the plan works.
CHECKPOINT: premise
VERDICT: FAIL. The problem is real and no existing tool covers it. But the plan as written cannot deliver it: the Mac test in build step 8 cannot pass, the grouping in step 1 will not produce the goal's `clang ×6` for typical compile commands, and the plan quietly departs from the design's 5-second rule for steps.

CORRECT:
- The data steps need is there. `Job.members` covers the job's process group plus every descendant by parent pid, in any process group and under any user, leaving out processes owned by other listed jobs (crates/tw-core/src/select.rs:151-180, test at :492-518). Parent pid is in every process record (crates/tw-core/src/record.rs:17, filled at crates/tw-platform/src/macos.rs:194).
- Processes started under `sudo` that run as root are kept as members (select.rs:416-424). Their command lines can't be read (BACKLOG.md, sudo entry), so a title from the process name is the only option, and it is available (macos.rs:201).
- Titles for the Mac test are right. A scratch run against the real title code gave `sleep 30` → "sleep 30", so two of them would group as "sleep 30 ×2". The test harness makes `sh` the job's leader, a child of `script`, and detaches it from the test's own job (crates/tw-platform/tests/common/mod.rs:11-31, :47-51). Backgrounded sleeps in a non-interactive `sh -c` stay in `sh`'s process group.
- `tw ls` will stay byte-for-byte the same. It prints through `render_jobs` (crates/tw-core/src/format.rs:24-43, crates/tw/src/main.rs:48), not through the `tw top` view that step 6 rewrites.
- The existing `tw top` screen tests compare only the characters on screen (crates/tw/src/top.rs:110). A styled line model that joins back into today's text keeps them passing. They cannot check styles, so step 7 needs new tests for bold, dim and reverse.
- On the premise question, no existing tool does this. `pstree`, `htop`'s tree, Activity Monitor and `ps` all show only processes still running, so none can keep finished steps (goal 2). None groups by terminal job or skips shells and wrappers. Linux `ps` has a tree option ("f, --forest", from `ps --help all` here); the `pstree` here is the Linux one (PSmisc 23.7).

CONCERNS (most serious first):
1. **The Mac test cannot pass as written** (board line 45). Jobs younger than 5 seconds are never selected (select.rs:10, :277), and the existing tests wait 6 seconds before the first look (tests/macos.rs:31, :72). `sleep 2` exits at about 2 seconds, before the job exists, so it is never seen running and can never become DONE. Fix: lengthen the short sleep past the first tick (e.g. `sleep 8`, with looks at about 6 s and 10 s).
2. **Grouping will not produce `clang ×6` for typical compiles** (goal 1; board line 37). Titles include the source file, so identical compiler runs get different titles. Scratch output from the real title code:
   - `cc -O2 -c foo.c -o foo.o` → "cc foo.c", and the `bar.c` version → "cc bar.c"
   - `c++ -o …/blowfish.o ../src/blowfish.cc -c` → "c++ blowfish.cc"
   - `rustc … src/lib.rs` → "rustc lib.rs"
   - Only `clang -c foo.c` → "clang" groups, and only because the "skip the word after a flag" rule happens to swallow the file name.

   The design's own examples, "cc ×14" (docs/DESIGN.md:460) and "clang++ ×6" (docs/DESIGN.md:411), imply grouping by program name. Step 1 needs a grouping key other than the full title.
3. **The plan conflicts with the design's 5-second rule for steps.** docs/DESIGN.md:253-254 applies unwrap, ignore and the 5-second rule to each step, and 5.3 (DESIGN.md:289-290) says a job is shown only after 5 seconds. The plan shows steps at once, drops only those under 1 second, and never applies the ignore list (so `git clone` would show an `ssh` step, which the design sa

[truncated by board_write hook]


## [coder] 2026-12-24 09:44

BUILD round 1 is written and checks clean on Linux, with these limits:
- **Tester was not spawned.** I have no Agent tool in this session.
- **Nothing ran on a Mac.** The new Mac test and the CPU test only type-check for aarch64-apple-darwin.
- **Nothing is committed or pushed.** The changes are uncommitted on `claude/tw-child-steps` in `/home/user/process_tracker`.
- **The dim folders will rarely show.** The existing title rule already cuts a path or URL argument to its last part (`curl https://…/data.json` becomes `curl data.json`). Only titles that keep a folder, such as `dist/index.js`, get the dim/bold split.

FILES:
/home/user/process_tracker/crates/tw-core/src/steps.rs (new)
/home/user/process_tracker/crates/tw-core/src/view.rs
/home/user/process_tracker/crates/tw-core/src/lib.rs
/home/user/process_tracker/crates/tw-core/src/select.rs
/home/user/process_tracker/crates/tw-core/src/unwrap.rs
/home/user/process_tracker/crates/tw-core/src/format.rs
/home/user/process_tracker/crates/tw/src/main.rs
/home/user/process_tracker/crates/tw/src/top.rs
/home/user/process_tracker/crates/tw-platform/tests/macos.rs
/home/user/process_tracker/crates/tw-platform/tests/cpu.rs

STRUCTURAL:
- `current_jobs()` now returns `(jobs, Snapshot)`.
- `top_lines(jobs, liveness, steps, error, width, height)` returns styled lines, already fitted to the height.
- The step builder is `build_steps(snapshot, jobs, &mut ProjectNames, has_git)`. It takes all jobs rather than one, so the process tree is built once per refresh.
- The folder-to-project cache (`ProjectNames`) is in `tw-core`, not `top.rs`, so the CPU test uses the same one.
- `unwrap.rs` was outside the file list: I split out `strip_wrappers`. `unwrap()` behaves as before. The process tree in `select.rs` is now `pub(crate)`.
- `tw-platform/tests/common/mod.rs` did not need changes.

UNSURE:
- **Unreadable argv on an exiting process.** A process whose argv cannot be read falls back to its short name. A second `ruby brew.rb` caught mid-exit would then not match the job's program, and could show as a `ruby` step and stay as `DONE`.
- **Interpreters with no script** (`node --version`, `python3 -`) that are not shells show as a step named after the program. The brief does not cover them.
- **Ignored processes** are not steps, and their children attach to the step or job above.
- **Alive but no longer a step** (for example, it exec'd into a shell): it is hidden, and becomes `DONE` only when it exits. A process that leaves the job while still alive is marked `DONE`.
- **Finished groups** show the longest member's time. "✓ N earlier steps" counts steps, not lines.
- **Unknown wrapper flags** such as `sudo --user bob ls` could put `bob` in a title. This comes from the existing `unwrap()` rule and conflicts with the "word after a flag" DO NOT.
- **CPU under 1%** with steps shown is unmeasured. `cpu.rs` now prints a "steps" line, which covers building and tracking.

CHECK: clean. `cargo check --workspace --all-targets`, and `cargo clippy --workspace --all-targets -- -D warnings` on both Linux and aarch64-apple-darwin.

TESTS RUN: `cargo test -p tw-core` 62 passed; `cargo test -p tw` 5 passed. The Mac tests did not run.


## [reviewer] 2026-12-24 09:46

VERDICT: FIX — the design holds, but step titles can show passwords and other after-flag words (a DO NOT), and the CPU test's "steps are built" assertion can pass without the busy job's steps.

BLOCKING:
1. A step title can show the word right after a flag, including a secret. `curl -s -u admin:hunter2 https://api.x.com/v1` gives `curl admin:hunter2`. `subcommand` (crates/tw-core/src/title.rs:44-48) lets `-s` consume `-u`, then reads the password as a plain word. Steps use it unchanged (crates/tw-core/src/steps.rs:167-170). The same path affects `clang -cc1 -triple arm64-… ` and the `curl null` case already filed in BACKLOG.md. This breaks the board's DO NOT and docs/DESIGN.md §6.1 ("passwords never appear"). No test feeds a step two flags in a row.
2. Point (f) is confirmed. `sudo --user bob ls` gives a step titled `bob ls`, because `--user` is not in sudo's value flags (crates/tw-core/src/unwrap.rs, `skip_wrapper`, "sudo" arm). The same applies to `--group` and the other long forms.
   - Constraint for 1 and 2: job titles must not change (DO NOT), so fix this on the step path only, or Planner waives that rule.
3. The CPU test assertion can pass without the thing it names. `running_steps` sums steps over every job (crates/tw-platform/tests/cpu.rs:85, 136-139). Run from a terminal, the `cargo test` job itself has at least two steps (the test binary and the `script` processes), even if the busy job produces none. Count only jobs whose pid is in `pids`.

BACKLOG CANDIDATES:
- The second line under a step shows the wrong name inside a git repo (Planner to decide). `project_name` walks up to `.git`, so `node_modules/bcrypt` gives `web-app`, not `bcrypt`, and any subfolder step repeats the job's project (crates/tw-core/src/steps.rs:162-165). The code follows BUILD 5's "same rule", but BUILD 5's example and docs/DESIGN.md:333-335 expect `bcrypt`. The test hides this by using `has_git = false` (steps.rs `scan`).
- A step that daemonizes (leaves the job's process group and is re-parented, e.g. a compiler cache or build daemon) shows `✓ DONE` while still running. The tracker only checks `job.members` (crates/tw-core/src/steps.rs:249-262).
- Goal 2's dim path will rarely appear. Titles already reduce paths and URLs to the last part, so only generic script names (`dist/index.js`) have folders to dim. `title_split_handles_paths_and_urls` (crates/tw-core/src/view.rs) uses a full-URL title that `title()` never produces.

MISSED EDGE CASES:
1. `curl -fsSL -u user:token URL` under a script → expected `curl <url part>` or `curl` → actual `curl user:token` (title.rs:44-48).
2. `node-gyp rebuild` with cwd `web-app/node_modules/bcrypt`, `web-app/.git` present → expected `bcrypt` → actual `web-app` (steps.rs:163).
3. A child that calls `setsid` and is re-parented to launchd → expected not DONE → actual `✓ DONE` (steps.rs:258-261).
4. Short screen that cuts inside a nested subtree → expected closed tree lines → actual a `├─` or `│` with no sibling, followed by a root-level `└─ … N more steps` (view.rs `fit_rows`). Cosmetic.
5. UNVERIFIED (needs a Mac; depends on Node and npm rewriting argv): `node-gyp` sets its process title, so the step may read `node-gyp` instead of `node-gyp rebuild`. npm's own title may also make the job's program `npm install`, so a child `npm` would not be skipped as a repeat (steps.rs:156).

CHECKS ON YOUR QUESTIONS (from reading the code; I ran no tests):
- (a) The glue rules behave as BUILD says for brew (`curl` and `tar` sit under the `brew.rb` job), `sh -c`, `make`, and sudo (the sudo step absorbs its same-named child; unreadable root `sudo` is skipped). Under `git clone`, `ssh` is hidden and so is `git index-pack` (same program as the job), so only helpers such as `git-remote-https` show. That matches BUILD.
- (b) Grouping and the (pid, start) identity are sound. The one gap is the daemon case above. Job-leader pid reuse (steps.rs:235-242) has no test.
- (c) The job-row text is produced by the old body, now `job_lines`,

[truncated by board_write hook]


## [coder] 2026-12-24 09:48

Round 2 fixes (BUILD step 10, all four) are in the working tree on claude/tw-child-steps, uncommitted. I could not spawn tester because I have no Agent tool. Nothing was run on a Mac: the macos and cpu tests are only type-checked for aarch64-apple-darwin.

FILES:
/home/user/process_tracker/crates/tw-core/src/title.rs
/home/user/process_tracker/crates/tw-core/src/unwrap.rs
/home/user/process_tracker/crates/tw-core/src/steps.rs
/home/user/process_tracker/crates/tw-core/src/view.rs
/home/user/process_tracker/crates/tw-core/src/lib.rs
/home/user/process_tracker/crates/tw/src/top.rs
/home/user/process_tracker/crates/tw-platform/tests/cpu.rs
/home/user/process_tracker/crates/tw-platform/tests/macos.rs

STRUCTURAL:
- The step's second line is now its folder's last name, so no .git lookup is needed for steps. I removed `ProjectNames`, and `build_steps` is now `build_steps(&snapshot, &jobs)`. This drops BUILD step 5's "remember project names per folder", which 10.4 makes pointless.
- The `project` field on `Step` and `Finished` is renamed to `folder`. The callers in view.rs, top.rs and both Mac test files are updated, including files outside the four you listed.
- The CPU test now asserts on every cycle that the job containing the busy process has at least two running steps. This replaces the `running_steps` total.

UNSURE:
- `sudo --chroot DIR cmd` (long form of `-R`) is not in the BUILD 10.2 list, so I did not add it. It would still title the step or job after DIR. Adding it is a one-line change to `SUDO_VALUE_FLAGS` in unwrap.rs.
- Under 10.1, a flag value that itself starts with `-` (e.g. a password beginning with a dash) is read as a flag. The word after it is then skipped, so it is not shown.
- A word that follows a `--flag=value` argument can still appear in a title, as before.

CHECK: clean. `cargo fmt --check`, `cargo check --workspace`, and `cargo clippy --workspace --all-targets -- -D warnings` on both Linux and aarch64-apple-darwin.

TESTS RUN: `cargo test -p tw-core`, 64 passed; `cargo test -p tw`, 5 passed. This includes new tests for both curl lines, the sudo long options, and a step folder under a repo that has `.git`.


## [reviewer] 2026-12-24 09:49

VERDICT: FIX — the round-2 fixes do what BUILD 10.1-10.4 say, but a step title can still show the word after a flag (DO NOT), through `unwrap`, not `subcommand`.

BLOCKING:
- Combined or unlisted wrapper flags leak their value into a step's title. `skip_flags` only matches whole flags (`/home/user/process_tracker/crates/tw-core/src/unwrap.rs:138`), so in `sudo -Eu bob make` or `sudo -Hu bob pip install x`, `bob` becomes the program. The step reads `bob make`. That breaks the DO NOT "no word right after a flag", and Goal 1's "wrappers are skipped". The fix is to treat a single-dash cluster ending in a value letter as taking the next argument, at least for sudo, with a test. It also changes job titles, which the DO NOT limits to 10.1/10.2, so Planner has to allow that or accept the leak. This is from reading the code; I did not run it.
- The same class of leak has two other sources. Planner should decide on them in the same call; I would file them rather than widen this last round:
  - `bash -eo pipefail deploy.sh` gives a step `pipefail deploy.sh` (already filed, `/home/user/process_tracker/BACKLOG.md:44`).
  - An interpreter flag missing from its value list shows its value as the script name, e.g. `node --max-old-space-size 4096 build.js` gives `4096 build.js` (`unwrap.rs:187`, `:251`).

Checked and fine:
- (a) `subcommand` handles chained short flags, `-u` after `-s`, and `--flag value`. The new rule exposes no argument directly after a flag that the old rule hid. Existing title tests are untouched; only a new test was added.
- (b) The sudo long options, `--chroot` included, are all in the list.
- (c) The CPU test now counts only the busy job's own steps. It has not run on a Mac.
- (d) The folder line shows the last folder name, tested with a repo above it.

BACKLOG CANDIDATES:
- `curl -o - https://x.com/a.zip` is now titled `curl` instead of `curl a.zip`: `-o` no longer takes `-`, so `-` takes the URL. `rm -rf -- build` likewise becomes `rm` (`/home/user/process_tracker/crates/tw-core/src/title.rs:47`). Both follow BUILD 10.1 as written and leak nothing; job titles just say less.
- `env --unset FOO make` is titled `FOO make`, because env's long flags are not listed (`unwrap.rs:85-88`).

MISSED EDGE CASES:
- `sudo -Eu bob make` → expected `make` → `bob make` (`unwrap.rs:138`)
- `bash -eo pipefail deploy.sh` → expected `deploy.sh` → `pipefail deploy.sh` (`unwrap.rs:202`, `:251`)
- `node --max-old-space-size 4096 build.js` → expected `build.js` → `4096 build.js` (`unwrap.rs:187`)
- `curl -o - https://x.com/a.zip` → expected `curl a.zip` → `curl` (`title.rs:47`)
- `env --unset FOO make` → expected `make` → `FOO make` (`unwrap.rs:85`)

STALE DOCS: none in product docs. BUILD step 5 on the board still says "project name" and "remember project names per folder"; 10.4 replaces it.

GIT: the working tree is clean. The branch also carries compass commits (`compass/RULES.md`, `index.html`, `session-data.js`) unrelated to child steps, so say so in the PR description.

COLD-READ: yes. `steps.rs` and the `folder` naming read clearly.


## [verification-master] 2026-12-24 09:54

GOAL: Does `tw top` on claude/tw-child-steps show each job's child steps as the board's three goals promise (tree, grouping, badges and times, finished steps kept, under 1% CPU) without breaking a DO NOT? Was everything built actually needed?
CHECKPOINT: done
VERDICT: UNVERIFIED. I found nothing that breaks a goal or a DO NOT. Goals 1 and 2 behave as promised when realistic process trees are fed through tw-core. Goal 3 and all real-Mac behaviour are untested, and as written the CPU test cannot catch a costly step tree.

CORRECT:
- **Goal 1 (tree, glue skipping, grouping):**
  - Code: `crates/tw-core/src/steps.rs:117-172` (`job_steps`), `crates/tw-core/src/view.rs:101-152` (grouping) and `view.rs:199-238` (tree lines).
  - Tests: `steps.rs:332` (ignore list, shown at once), `steps.rs:351` (shell and wrapper glue), `steps.rs:375` (same program as the job or parent), `steps.rs:392` (unreadable argv), `view.rs:452` (tree lines and `×N`), `view.rs:480` (3-level fold).
  - Probe output, built against tw-core in the scratchpad:
    - **brew:** `brew.sh upgrade` job → `└─ ▸ RUNNING brew.rb upgrade` → `└─ ▸ RUNNING curl (0:05)`, and `tar` appears beside curl.
    - **npm install:** `node-gyp rebuild` / dim `bcrypt` → `make` → `c++ ×6`. A single compiler step keeps its full title, `c++ f0.cc`. The `sh -c` glue is skipped, ssh under git is hidden, and `git ls-remote` is shown.
    - **sudo with unreadable argv:** `sudo make` job → `make` → `clang ×3`. Titles come from the short process name and the sudo helper is skipped.
    - **`sudo --user bob make install`:** job title `make install`.
- **Goal 2 (badges, styles, times, finished steps kept):**
  - Code: badge in reverse plus bold at `view.rs:207-213`; ratatui mapping at `crates/tw/src/top.rs:81-97`; finish rule at `steps.rs:186-220` and `steps.rs:229-283`.
  - Tests: `view.rs:513` and `top.rs:166` (styles), `steps.rs:433` (DONE after disappearing, `<1s`), `steps.rs:446` (finished grouping), `steps.rs:460` (pid reuse), `steps.rs:469` (alive but hidden), `steps.rs:478` (job gone), `view.rs:500` (3 most recent), `format.rs:74` (durations).
  - Probe (`bash -c 'for i in 1 2 3 4 5; do sleep 3; done'`): `├─ ▸ RUNNING sleep 3 (0:01)` above `└─ ✓ DONE sleep ×3 (2s)`, and finished steps stay listed across ticks. Brew's `✓ DONE curl (6s)` stays listed while `tar` runs.
- **Round-2 fix 10.1 (a flag never takes another flag as its value):** `title.rs:47-50`, test `title.rs:150`. Probe: `curl -s -u admin:hunter2 …/v1` → `curl v1`, `curl -fsSL -u user:token …/a.zip` → `curl a.zip`, `--verbose --password s3cret deploy` → `mytool deploy`. Brew's full curl argv → `curl`. No flag or flag value appeared in any title I tried.
- **Round-2 fix 10.2 (sudo long options):** `unwrap.rs:56-79`, test `unwrap.rs:408`.
- **Round-2 fix 10.4 (folder line under a step):** `steps.rs:150-155`, test `steps.rs:399`, with a `.git` present above the folder.
- **Round-2 fix 10.3 (CPU test counts only its own job):** `cpu.rs:86-94`.
- **Fitting to the screen:** steps are cut before jobs (`view.rs:256-281`, test `view.rs:548`) and lines are cut to the width (test `view.rs:574`).
- **Mac test and CPU test compile for the Mac target:** `cargo check --offline --tests -p tw-platform --target aarch64-apple-darwin` finished clean.
- **DO NOTs:**
  - No `unsafe`, libc or colour calls were added outside tw-platform (grep of the diff: only the two `.git` existence checks).
  - No dependency changes.
  - The CPU limit is still 10 ms (`cpu.rs:139`).
  - `render_jobs` is unchanged (`format.rs` diff only adds `format_duration`).
  - Selection and liveness: `select.rs` only had visibility widened (`select.rs:61-97`).

CONCERNS:
1. **The CPU test can't fail on step cost.** Its busy job has only two steps (`cpu.rs:32`). In my synthetic timing (6 jobs, about 120 steps, 700 other processes, this Linux Xeon), steps plus tracker plus `top_lines` took about 7.5 ms per cycle in the debug build that `cargo test` uses, and about 0.87 ms in release. 

[truncated by board_write hook]


## [coder] 2026-12-24 13:27

BUILD step 11 is done but not committed. I could not spawn tester because I have no Agent tool here, so no one else has checked it. Mac tests were not run (no Mac); the Mac target only passes check and clippy.

FILES:
/home/user/process_tracker/crates/tw-core/src/unwrap.rs

STRUCTURAL: none. There is one new private helper, `bunch_takes_next`, used by `skip_flags`, so it applies to every wrapper's flags and to both job and step titles.

One departure from the brief's wording: the next argument is taken only when the last letter is the first value flag in the bunch. `-Eu bob` and `-Hu bob` take `bob`. In `-uroot make`, the `root` is already attached to `-u`, but it ends in `t` (also a sudo value flag), so the literal rule would have swallowed `make`. A test covers this.

UNSURE:
- Bunched flags before a program run by an interpreter (e.g. the `-W`/`-X` flags of `python`) are not handled. Step 11 covers wrapper flags only.
- Worth attacking: other bunches with `env`, `time`, `nice`, `npx` and `uv`. Of these, only `env -iu HOME` is tested.

CHECK: clean. `cargo fmt --check`, plus `cargo check --workspace` and `cargo clippy --workspace -- -D warnings` on Linux and aarch64-apple-darwin (the Mac check also used `--all-targets`).

TESTS RUN: `cargo test -p tw-core`: 65 passed, 0 failed, including the new `bunched_wrapper_flags_take_their_value`.


## [reviewer] 2026-12-24 13:28

VERDICT: SHIP — BUILD step 11 is met in `cdc49ca`, and I found nothing that breaks a GOAL or DO NOT.
BLOCKING: none. I traced these through `skip_flags` and `bunch_takes_next` (`/home/user/process_tracker/crates/tw-core/src/unwrap.rs:129-157`) by reading the code, not running it:
- `sudo -Eu bob make` gives `make`, `sudo -Hu bob pip install x` gives `pip install x`, and `-uroot make` keeps `make`.
- `nice -n 10 make`, `time -p make`, `env -i make` and `sudo -E make` keep `make`.
- `sudo -i` and `sudo -s` take no value.
- The `env`, `time`, `nice`, `npx` and `uv run` bunches take a value only when their first value letter is last.
- The commit only adds a test, so no existing test changed.
I did not re-run tests, clippy or fmt.
BACKLOG CANDIDATES (both predate this round and are interpreter flags, not wrapper flags):
- `bash -euo pipefail build.sh` would title the job or step `pipefail` instead of `build.sh`. `-euo` is not matched against `-o`, so its value is read as the script (`/home/user/process_tracker/crates/tw-core/src/unwrap.rs:215-219`, `:264`).
- `python3 -uW ignore job.py` would title it `ignore` instead of `job.py`, for the same reason (`unwrap.rs:264`).
MISSED EDGE CASES:
- `bash -euo pipefail build.sh` → expected `build.sh` → actual `pipefail` (`unwrap.rs:264`).
- `python3 -uW ignore job.py` → expected `job.py` → actual `ignore` (`unwrap.rs:264`).
STALE DOCS: none
GIT: clean (`git status --porcelain` printed nothing)
COLD-READ: yes. `bunch_takes_next` has a one-line comment with both cases, and a new developer could start from it.
