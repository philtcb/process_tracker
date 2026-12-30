# Board: tw top visuals and the rest of the child-steps UI

Round: 8 · Status: done (awaiting owner's Mac check)
Closes: B4, B14, the error half of B3, and the backlog item "One-liners with bunched flags never show their code in a title"

## CHECKPOINT

Done on Linux and GitHub's Mac (1b6f212 passed; CPU 1.0 ms). Rounds 1–4 plus the full-review fix (710de13) and docs (8594243). Audit PASS on all three goals; Mac-only parts await the owner's hand check. Leftovers filed as seven B? items.

## GOALS

1. Titles never show one-liner code, and `tw top`'s rough edges are gone: no frozen rows after an error, rows line up with wide characters, tree lines close on a short screen.
2. Each job row shows its phase (downloading, writing files, building, computing), a small activity sparkline, its state in colour (working green, quiet dim, paused yellow), and, when it is reading through a file of known size (cp, tar, gzip, rsync, dd), a solid progress bar with a percentage; jobs with no measurable progress show no bar.
3. The child-steps UI is complete: you can pick a job with the arrow keys, fold or unfold its steps, switch to its raw process tree, and open a details panel showing what its phase is doing right now.

## DO NOT

- Do not add history, estimates from past runs, step counts against past runs, notifications or new subcommands.
- Do not show a progress bar unless an open file's position and size give it; never estimate.
- Do not show any flag, the word after a flag, or one-liner code in a title.
- Do not change `tw ls` output except for the one-liner title fix and wide-character alignment.
- Do not change the CPU budget or its CI policy in `crates/tw-platform/tests/cpu.rs`.
- Do not put `unsafe` outside `crates/tw-platform`.
- Do not add network access. Do not add a dependency that isn't already in `Cargo.lock`.
- Do not touch `compass/`, `.claude/`, `CLAUDE.md`, `STATE.md`, `BACKLOG.md` or `DECISIONS.md`.
- Do not read open files or sockets for processes that aren't members of a listed job, and never in `tw ls`.
- Do not read the details panel's extra data (file paths, remote addresses, memory, threads) unless the panel is open, and only for the selected job.
- Do not show argument values in the raw tree; show program names and pids only.
- Do not look up host names; show IP addresses only.

## BUILD

- **Outcome:** in `tw top`, each job row says what kind of work is happening, shows a short activity trace and a coloured state, and, for file copies and compression, a real progress bar.
- **Behaviour:** four rounds. Each round builds only its own items.

  **Round 1: safe titles and tidy screen** (`crates/tw-core`, `crates/tw/src/top.rs`)
  1a. **One-liners with bunched flags.** In the interpreter scan (`scan`, `crates/tw-core/src/unwrap.rs`), for Perl, Ruby and Python only, a bunched short flag (one `-`, never `--`) whose letters reach the one-liner letter (`e`/`E` for Perl and Ruby, `c` for Python) before any letter that takes a value is a one-liner. "Takes a value" means an attached-value letter, a value-flag letter, or the target-flag letter (Python's `m`). For Perl, `l` and `0` consume only the digits after them and `d` only a following `:…`, `=…` or `t`; scanning continues after those. Node: add `-pe` to its one-liner forms; `bunches` stays off. Shell rules are unchanged. Must hold: `perl -lne 'code' f`, `perl -nle`, `perl -lane`, `perl -wle`, `perl -de 0`, `perl -i.bak -pe` → `Perl one-liner`; `ruby -ne` → `Ruby one-liner`; `node -pe code` → `Node one-liner`; `python3 -uc code` → `Python one-liner`; and these stay scripts: `python3 -Xtracemalloc x.py`, `python3 -Wignore::ResourceWarning x.py`, `python3 --check-hash-based-pycs always x.py`, `ruby -rnet/http x.rb`, `perl -I/home/u/lib x.pl`, `perl -MPOSIX x.pl`, and `python3 -mcProfile x.py` stays the `cProfile` module.
  1b. **No frozen rows after an error (B3, error half).** After a failed scan, job rows, steps and liveness are cleared and the header shows the error; the "No jobs running" line is not shown while an error is shown. The next good scan restores everything.
  1c. **Wide characters line up (B4).** Column widths and truncation in `tw ls` and `tw top` count display width (`unicode-width`, already in `Cargo.lock` through ratatui): a title with Chinese, Japanese or Korean characters or emoji keeps every column aligned. Truncation never cuts a character in half.
  1d. **Tree lines close (B14).** When steps are cut on a short screen, no `├─` or `│` is left without a sibling below it. One `… N more steps` line stands for all hidden rows and sits at the shallowest level among them, as that level's last entry (`└─`); every shown ancestor's connector above it is drawn as if the hidden rows were not there. Rows carry their depth and whether they are a last sibling, so the cut can redraw connectors; do not patch finished text.

  **Round 2: what a job has open** (`crates/tw-platform`)
  2a. **Open files and connections of job members.** A new platform function takes a pid and returns, read with `proc_pidinfo(PROC_PIDLISTFDS)` and `proc_pidfdinfo`: the regular files it has open for reading only, each with its current position and size; and how many TCP connections it has open in the established state. Reuse libc's `proc_fdinfo`, `vnode_info`, `vinfo_stat`, `PROC_PIDLISTFDS`, `PROX_FDTYPE_*` and `proc_pidfdinfo`. Add own copies, with compile-time size checks like `kinfo.rs`, of `proc_fileinfo`, `vnode_fdinfo`, `socket_fdinfo` and the parts of it needed for the socket kind and TCP state, plus `PROC_PIDFDVNODEINFO` = 1, `PROC_PIDFDSOCKETINFO` = 3 and `TSI_S_ESTABLISHED` = 4. "Open for reading only" means `fi_openflags` has FREAD (1) set and FWRITE (2) clear; "regular file" means `vst_mode` has `S_IFREG`. Unreadable processes return nothing.
  2b. **Mac tests.** A test opens a file of known size, reads part of it, and checks that the function reports that position and size; another opens a TCP connection to a local listener and checks the count. The CPU test's busy job also reads a large file, includes these reads, and keeps its budget.
  2c. **Mac probe (prints, never fails).** A test, run with `--nocapture` on CI, makes a 300 MB file of random bytes and runs each of `cp`, `gzip -c`, `tar -cf`, `dd bs=1k`, `rsync` on it, and prints the position and size the new function reports for the tool's input file twice, 0.5 s apart. It shows which tools move their position.

  **Round 3: phase, sparkline, state colour, progress** (`crates/tw-core`, `crates/tw/src/top.rs`)
  3a. **Phase** (pure, from each tick's per-member usage and the Round 2 reads), only while the job is working, first match wins:
      1. **building `<name> ×N`** when two or more members other than the leader used their own CPU this tick; named after the program with the most such members;
      2. **downloading** when a member that used CPU or wrote bytes this tick has an established TCP connection;
      3. **writing files** when bytes written rose this tick;
      4. **computing** when the leader's own CPU is at least half the job's CPU this tick.
      Otherwise no phase. Quiet, paused and unknown jobs show no phase. "Own CPU" excludes reaped children's time: the platform `Usage` reports own CPU separately from the total that includes reaped children, and liveness keeps using the total.
  3b. **Sparkline.** The last 10 ticks of each job's CPU use, as `▁▂▃▄▅▆▇█` (`▁` for none; full scale is one CPU core), drawn before the state word. Kept while `tw top` is open; a new job starts with an empty trace.
  3c. **State colour.** The state word is green for `working`, dim for `quiet Ns`, yellow for `paused`, plain for `—`.
  3d. **Progress bar.** If a member has a read-only regular file open of at least 1 MB, whose position is above 0, below its size, and rose within the last 3 ticks, show a 10-cell bar (`▓` done, `░` left) and a whole-number percentage, from the largest such file. Never shown otherwise. Applies to `cp`, `tar`, `gzip`, `dd` and anything else reading a file through; `rsync` keeps its position at 0, so it gets no bar.
  3e. **Row layout.** `title  time  sparkline state  phase  bar %  tty`. Phase and bar columns appear only when some job has one; narrow screens drop the sparkline first, then the bar, then the phase, before cutting the title.

  **Round 4: picking a job, folding steps, raw tree, details panel** (`crates/tw-core/src/view.rs`, `crates/tw/src/top.rs`, `crates/tw-platform`)
  4a. **Picking a job.** `↑`/`↓` (and `k`/`j`) move a selection over job rows, shown bold and underlined across the whole row (not reverse video, which badges use); it follows the same job across refreshes and moves to the nearest job if its job ends. No selection until the first arrow key; until then `enter`, `space` and `t` do nothing. The header shows `↑↓ select · enter details · space fold · t tree · q quit` once a job is selected.
  4b. **Fold and unfold steps.** `space` folds the selected job's steps into one line, `▸ N steps (M running)`, and unfolds them again. Folding is remembered per job while `tw top` is open.
  4c. **Raw tree.** `t` switches the selected job between its simplified steps and its raw process tree: every member, nested by parent, as `name (pid)`, where `name` is the kernel's process name (`ProcRecord.comm`), never argv. `t` again switches back.
  4d. **Details panel.** `enter` opens a boxed panel under the selected job; `enter` again closes it. `q`, `esc` and Ctrl-C still quit, as today. The panel sits between the job's row and its steps and takes up to 9 lines; on a short screen the job's steps are cut before the panel, and a panel that still doesn't fit is cut from the bottom with its box closed. Text in it is cut by display width (1c). It refreshes every tick and shows, per phase:
      - **Writing files:** the folder being written into (deepest common folder of files open for writing), how many files are open for writing, disk write speed;
      - **Downloading:** open TCP connections as `IP:port state`, at most 5, and how many;
      - **Building:** the live child list, each with program name and CPU %, busiest first, at most 8; and how many steps of each program have finished;
      - **Computing:** CPU %, threads, memory, and whether memory grew over the last 10 ticks;
      - **Always:** a `Process` line (CPU % · memory · threads · pid of the leader) and a `Command` line built deny-by-default from the leader's argv: the program and the title's subcommand words as they are; every flag shown by name only, with any attached or `=` value, and the next word if it doesn't start with `-`, replaced by `•••`; a URL shown as `scheme://host/path`, where host is the text after the last `@` following `://`, with query and fragment removed; any other word shown only if it contains `/` or `.` and none of `@`, `:` or `=`, else `•••`. Do not reuse `without_login`.
      Platform reads for the panel, added to `crates/tw-platform` with the Round 2 pattern and Mac tests: memory and threads from libc's `proc_taskinfo` (`PROC_PIDTASKINFO`); paths of files open for writing from an own copy of `vnode_fdinfowithpath` (`PROC_PIDFDVNODEPATHINFO` = 2); TCP remote address (IPv4 and IPv6, chosen by `insi_vflag`) and port, converted from network byte order, from own copies of the `in_sockinfo` and `tcp_sockinfo` parts of `socket_fdinfo`. Each own copy has a compile-time size check. Processes that can't be read show nothing.

  4e. **Round-3 polish.** `building <name>` shows `×N` only when N ≥ 2; ties between names go to the one using the most CPU this tick, not alphabetical order. Once the phase or bar column has appeared, it keeps its width (the widest label seen) while `tw top` is open, so the sparkline doesn't appear and vanish between ticks at a fixed window width. A tick where `open_files` returns nothing for a member keeps that member's read history instead of dropping it.

- **Reuse:** `Tracker` and its per-member usage (`crates/tw-core/src/tracker.rs`); `top_lines`, `truncate`, `truncate_line`, `fit_rows` (`crates/tw-core/src/view.rs`); `bunch_takes_next`, `Rules` and `attached_letters` (`crates/tw-core/src/unwrap.rs`); `kinfo.rs` for the struct-copy pattern; the per-job colours in `crates/tw/src/top.rs`.
- **Do not rebuild:** which processes make a job, titles other than 1a, steps, the 5-second rules, liveness states, the narrowed argv read, per-job colours.
- **Out of scope:** everything under DO NOT; the Swift app; `docs/` except lines that become untrue.

---

# ENTRIES

Planner's log. The hook appends here. **Agents do not read this section.**


## [verification-master] 2026-12-29 10:31

GOAL: Premise audit of the tw-visuals board (Rounds 1 to 3). I tested each item as a question, not as a claim to confirm.
CHECKPOINT: premise
VERDICT: FAIL. Several items need board changes before work starts:
- 1a's rule, read literally, misses its own `perl -lne` example and also wrongly marks some scripts as one-liners.
- Half of 1b (the "No jobs" flash) does not happen in the code.
- 3d's bar rule would show bogus 0% bars.
- 3a "computing" is fed reaped-child CPU.

Bad news first:
- **1a rule is wrong as written.** It says the one-liner letter must come "before any attached-value letter". In `PERL_RULES` the attached letters are "MmCxdDl0iF" (`crates/tw-core/src/unwrap.rs:271`). So `-lne`, `-nle`, `-lane` and `-wle` (`l` comes before `e`) and `-de 0` (`d`) would stay non-one-liners.
  - Perl itself runs them as one-liners. Here: `perl -lne` printed `LNE:hello`, `perl -nle` printed `NLE`, `perl -de` printed `DE`.
  - In perl, `-l` and `-0` take only digits, and `-d` takes only `:`, `=` or `t`. They do not end the bunch.
  - The opposite misfire also happens. Python's and Ruby's attached-letter lists are empty (`unwrap.rs:221`, `:264`), and Perl's `-I` is not in its list. So these scripts would become one-liners: `python3 -Xtracemalloc x.py` and `-Wignore::ResourceWarning` (contain `c`), `ruby -rnet/http x.rb` (contains `e`), `perl -I/home/user/lib x.pl` (contains `e`).
  - The rule must also stop at value-taking letters (`rules.value_flags`) and skip `--long` flags. `--check-hash-based-pycs` contains `c`.
- **1b's "No jobs" flash is not in the code.**
  - `next_tick = Instant::now()` (`crates/tw/src/top.rs:109`), so the first pass of the loop scans (`:111-123`) before the first draw (`:126`).
  - This has been true since the first version (`git show 03b02ec:crates/tw/src/top.rs`, lines 46-58).
  - The backlog entry cites `top.rs:16`. At `fd24682` that line was the pre-flight `snapshot()` in `run()`, which is discarded before the screen opens (now `:65`) and draws nothing.
  - Under the project's "name the defect first" rule, the "looking for jobs…" screen fixes nothing; it would add a frame. UNVERIFIED whether the owner saw a flash on a Mac for some other reason.
- **3d's bar rule will show false bars.** "Position below size, size ≥ 1 MB" also matches files opened read-only and then mapped into memory or read at explicit positions, where the position stays at 0.
  - Examples: rustc reading libraries, clang, the linker, sqlite, a node process reading with explicit positions.
  - `less bigfile` and random-access data loaders would show arbitrary percentages.
  - Fix: require position > 0 and rising since the last tick.
- **3a "computing" is contaminated.**
  - `usage()` adds reaped children's CPU (`ri_child_user_time`, `ri_child_system_time`) into the parent (`crates/tw-platform/src/macos.rs:240-244`).
  - Compilers too short-lived to be seen land as a lump on make's or sh's CPU, so builds will read "computing". This is the same root cause as B5 and the unnumbered `exited_credits` item in `BACKLOG.md`.

Per item:
1. **1a: FAIL.**
   - Today only shells treat a bunch as a one-liner: `SHELL_RULES` matches any `-…c…` (`unwrap.rs:274`, test `:593`).
   - Perl, Ruby and Python match only the exact `-e`, `-E` or `-c` (`:217`, `:260`, `:267`).
   - The bug is real. `perl -lne code f`: `l` is an attached letter, so the flag is skipped (`:334-339`) and `code` becomes the script (`:342`).
   - Node: `bunches: false` (`:256`). Node accepts only `-pe` as a bunch: `node -pe` worked, while `-ep` and `-ip` gave "bad option" and `-e'code'` was rejected. So Node needs only `"-pe"` added to `NODE_ONE_LINER` (`:251`). That also changes tsx.
   - Python `-uc` and `-c'code'` both run (tested). The new rule covers them.
   - `perl -Mfoo=e`: `M` comes first and takes the rest, so it is handled.
   - `perl -i.bak -pe`: works with the new rule.
   - `perl -pie 's/..'`: perl treats `e` as the backup suffix ("Can't open perl script"), so the code still

[truncated by board_write hook]


## [verification-master] 2026-12-29 10:33

GOAL: Premise audit of Round 4 (job selection, fold, raw tree, details panel) on board `/home/user/process_tracker/.claude/board/sessions/60fd081d-eac2-5db1-a793-56bdc97ca022.md`, plus a re-check of how the Round 1–3 corrections read on that board.
CHECKPOINT: premise
VERDICT: FAIL. The Command-line masking rule in 4d lets common secrets through; the rest of Round 4 can be built once the board is corrected.

Bad news first:
- **4d masking leaks.** The rule masks after flags whose names contain `pass`, `token`, `secret`, `key`, `auth` or `user`, after `-u` and `-H`, in `name=value` words and in URL logins. Checked against realistic commands:
  - **Leaks:**
    - `mysql -psecret` and `mysql -uroot -psecret`: `-p` is not covered, and "after `-u`" masks the next word, not the attached `root`.
    - `docker login -p x`, `sshpass -p pw ssh h`, `redis-cli -a pw`.
    - `npm publish --otp 123456`.
    - `curl -d '{"token":"x"}'` (the masked-name rule only sees `name=value` words).
    - `curl 'https://api/x?api_key=SECRET'` (query strings are not covered).
    - `htpasswd -b file user pw` (positional secret).
    - `psql postgres://u:p/w@h/db` and `curl https://u:pa?ss@x`: these reuse `without_login`, which has a known bug where passwords containing `/`, `?` or `#` partly show (`BACKLOG.md:79-80`, `crates/tw-core/src/unwrap.rs:425-448`).
  - **Masked correctly:**
    - `curl -H 'Authorization: Bearer x'` (`-H`).
    - `--api-key=…` and `--api-key x`.
    - `AWS_SECRET_ACCESS_KEY=…`, but only if name matching ignores case. The board does not say it does.
    - `git clone https://tok@github.com/…`: the URL branch drops everything before `@` in the host part (`unwrap.rs:426-432`).
    - `curl -u user:pw`.
  - **Masked too much (safe but wrong):** `python3 -u job.py` hides `job.py`; `sudo -H`, `ls -H` and `sort -u` hide their next word.
- **4d's Command line shows flags.** DO NOT says no flag, flag value or one-liner code may appear in a title. The panel is not a title, but showing the command is a deliberate exception the owner should confirm.

Per item:
1. **Keys and Esc: PASS, with one change to landed behaviour.**
   - Only quit keys exist today: `is_quit` (`crates/tw/src/top.rs:89-96`) is the only key handler, and the loop ignores every other event (`top.rs:131-137`).
   - Esc quitting is landed behaviour: `top.rs:92`, and STATE.md says "q, Esc or Ctrl-C quits". "Esc quits only with no panel open" changes it, and the `quit_keys` test (`top.rs:270-276`) must take panel state.
   - `crates/tw/tests/top.rs` has no Esc or key tests (grep for `Esc` and `KeyCode`: no hits).
   - Arrow keys arrive as escape sequences, but crossterm parses them into `KeyCode::Up`/`Down`. UNVERIFIED on a Mac terminal.
   - Clash to note: badges already use reverse video (`Style::Reverse`, `crates/tw-core/src/view.rs:209`, `top.rs:154-156`). A reverse-video selected row will not stand out from the badges under it, so the selection needs a style of its own.
2. **Panel reads: PARTIAL.**
   - **Memory and threads (`PROC_PIDTASKINFO`):** libc 0.2.192 defines `PROC_PIDTASKINFO = 4` (`libc-0.2.192/src/unix/bsd/apple/mod.rs:4015`) and the whole `proc_taskinfo` struct (`:646-664`: 6 u64 + 12 i32 = 96 bytes, including `pti_resident_size` and `pti_threadnum`). No own copy is needed.
   - **Paths of files open for writing (`PROC_PIDFDVNODEPATHINFO`):** libc has no `PROC_PIDFDVNODEPATHINFO` (value 2, confirmed in `libproc-0.15.0/src/libproc/file_info.rs:15`) and no `vnode_fdinfowithpath`. It does have `vnode_info_path` (`mod.rs:1050`), so the own copy is `proc_fileinfo` (24 bytes) followed by `vnode_info_path`. UNVERIFIED from memory: 1176 + 24 = 1200 bytes.
   - **TCP remote address and port:** libc has no `in_sockinfo` or `in4in6_addr` (grep: no hits). The MIT `libproc` crate in the registry has a layout to check against (`libproc-0.15.0/src/libproc/net_info.rs:222-260`). Its fields:
     - `insi_fport` and `insi_lport` are C ints, in network byte order (UNVERIFIED).
  

[truncated by board_write hook]


## [coder] 2026-12-29 14:16

Round 1 (1a-1d) is built, not committed. One item needs your decision: following the brief's "e/E for Perl and Ruby" gives a wrong title for Ruby's encoding flag (first UNSURE item). I have no Agent tool here, so tester was not spawned.

FILES: (under /home/user/process_tracker/)
Cargo.lock
crates/tw-core/Cargo.toml
crates/tw-core/src/unwrap.rs
crates/tw-core/src/view.rs
crates/tw-core/src/format.rs
crates/tw/src/top.rs (one new test only)

STRUCTURAL:
- tw-core now depends on `unicode-width` 0.2.3 and also `unicode-segmentation` 1.14.0, which the brief did not name. It keeps emoji sequences whole and measures text the way ratatui draws it. Both were already in Cargo.lock: no new package, only tw-core's dependency list changed.
- 1b is done inside `top_lines`: with an error it returns only the header. The event loop's vectors are not emptied, so nothing stale is drawn but it is still held. Round 4 selection code should allow for that.
- 1d: rows now carry depth only, and "last sibling" is worked out when drawing (`draw_rows`), not stored as the brief described.
- `python3 -mcProfile x.py` was not already read as the module (it came out as script `x.py`), despite the brief's "stays". I added `Scan::Module` for a module joined to `-m`.

UNSURE:
- Ruby `-E` is the encoding flag, not a one-liner. As briefed, `ruby -Eutf-8 x.rb` and `ruby -E utf-8 x.rb` now read as `Ruby one-liner` (by code reading; no test). Dropping `E` from Ruby's `one_liner_letters` fixes it, if you agree.
- I added attached-value letters `FiKTWx` to Ruby's rules. Without `W`, `ruby -W:no-experimental x.rb` reads as a one-liner.
- Not changed: `python3 -um pytest` (space after the bunch) still reads `pytest` as a script, and `perl -lI lib x.pl` still reads `lib` as the script.
- Wide-character alignment is tested against ratatui's test buffer only, not a real Mac terminal, where emoji widths can differ.

CHECK: clean (clippy `--workspace --all-targets -D warnings` for Linux and aarch64-apple-darwin).

TESTS RUN:
- `cargo test -p tw-core`: 89 passed.
- `cargo test -p tw`: 10 passed (9 unit, 1 integration).


## [reviewer] 2026-12-29 14:18

VERDICT: FIX — Ruby bunches with `-W` or `-K` still put one-liner code in the title, and `-W` now also puts a flag's value there.

Checked by reading the diff and running real `ruby` 3.3 and `perl` 5.38 one-liners; I did not re-run cargo.

BLOCKING:
1. `crates/tw-core/src/unwrap.rs:275`, `:371` — `W` and `K` are treated as swallowing the rest of the bunch, but they don't. `ruby -We 'puts 1'`, `ruby -W0e 'puts 1'` and `ruby -Kue 'puts 1'` all run the code on real Ruby. `read_bunch` returns Other, the scan skips the flag, and the code becomes the script title. The leak predates this diff, but it breaks Goal 1 and rule 1a.
2. `unwrap.rs:275`, `:411-414` — regression from adding `W` to the attached letters. `ruby -Wr json x.rb` (real Ruby requires `json`) used to skip `json`. Now `takes_next` is false, so the title is `json` instead of `x.rb`.
   Fix for 1 and 2: take `W` and `K` out of Ruby's attached letters. In `read_bunch`, `W:` ends the bunch (keeps `-W:no-experimental` a script), `W` otherwise consumes digits only and continues, and `K` consumes one character and continues. `T` looks the same (digits only) on older Ruby, but UNVERIFIED: 3.3 rejects `-T`. Add these cases to the tests.
3. `docs/how-it-works.md:78` — now false (see STALE DOCS). BUILD puts lines that become untrue in scope.

BACKLOG CANDIDATES:
- `perl -lI lib x.pl` is titled `lib` instead of `x.pl`, because any `l`, `0` or `d` in the bunch stops the next word being consumed, even though `read_bunch` now knows those letters don't swallow the rest (`unwrap.rs:284`, `:411-414`). Predates this diff.

MISSED EDGE CASES:
1. `ruby -We 'puts 1'` → `Ruby one-liner` → title built from the code (`unwrap.rs:371`).
2. `ruby -Kue 'puts 1'` → `Ruby one-liner` → title built from the code (`unwrap.rs:275`).
3. `ruby -Wr json x.rb` → `x.rb` → `json` (`unwrap.rs:413`).
4. `perl -lI lib x.pl` → `x.pl` → `lib` (`unwrap.rs:413`).

STALE DOCS: `docs/how-it-works.md:78` says a failed read leaves the previous rows up; they are now hidden. The `unwrap.rs` and `view.rs` line numbers at `:39-42` and `:78-79` were also moved by this diff.

GIT: clean (branch `claude/tw-visuals`, six modified files, all in scope; the lockfile change only lists two already-locked crates under `tw-core`).

COLD-READ: yes. Nothing blocked me.

The rest of Round 1 holds up: every 1a must-hold case is in the tests; the error screen (1b), wide-character widths (1c) and tree closing (1d) meet the brief on reading; `tw ls` output is unchanged for ordinary ASCII titles. Keeping the old vectors in the loop for 1b is fine, since nothing draws them while an error is shown.


## [coder] 2026-12-29 14:19

No tester was spawned (I have no Agent tool), and nothing is committed.

FILES:
/home/user/process_tracker/crates/tw-core/src/unwrap.rs
/home/user/process_tracker/docs/how-it-works.md

STRUCTURAL: none outside `unwrap.rs`. Inside it:
- `Rules.optional_values: bool` is now `optional_value`, a per-language function, so that Ruby's `W` and `K` rules don't affect Python's `-W`.
- `read_bunch` now also decides "takes the next word", through a new `Bunch::TakesNext`. Shell rules still use `bunch_takes_next` underneath, so their behaviour is unchanged.

UNSURE:
- Every CHECKPOINT must-hold case has a test.
- The other line references in `docs/how-it-works.md` section 7 look out of date after Round 1 (for example the `view.rs:66-80` one for narrow windows). I only fixed the failed-read line.

CHECK: clean (`cargo clippy --workspace -- -D warnings`; `cargo fmt --check` passes)
TESTS RUN: `cargo test -p tw-core`, 90 passed, 0 failed


## [coder] 2026-12-29 14:22

Round 2 (2a, 2b, 2c) is written, not committed. None of it has run on a Mac, and the new struct layouts come from my memory of Apple's `proc_info.h`, not from a header. The compile-time size checks only show that my copies agree with the sizes I expected. The new Mac tests in `tests/files.rs` are the real check. I did not spawn tester: this session has no tool for spawning agents.

FILES:
/home/user/process_tracker/crates/tw-platform/src/files.rs (new)
/home/user/process_tracker/crates/tw-platform/src/lib.rs
/home/user/process_tracker/crates/tw-platform/src/macos.rs
/home/user/process_tracker/crates/tw-platform/tests/files.rs (new)
/home/user/process_tracker/crates/tw-platform/tests/probe.rs (new)
/home/user/process_tracker/crates/tw-platform/tests/cpu.rs
/home/user/process_tracker/crates/tw-core/src/record.rs
/home/user/process_tracker/crates/tw-core/src/lib.rs
/home/user/process_tracker/crates/tw-core/src/tracker.rs
/home/user/process_tracker/.github/workflows/ci.yml

STRUCTURAL:
- New `tw_platform::open_files(pid) -> Option<OpenFiles>`, with a stub returning None off macOS.
- `OpenFiles { reading: Vec<OpenFile>, tcp_connections }` and `OpenFile { fd, device, inode, position, size }` live in tw-core (`record.rs`), outside the listed files, so round 3's pure logic can use them. `device` and `inode` let 3d tell whether it is still the same file from tick to tick.
- `Usage` has a new field `own_cpu_ns` (no reaped children), ready for 3a. `cpu_ns` is still the total, so liveness is unchanged.
- `ci.yml`, also outside the listed files, has one new macOS step that runs the probe with `--nocapture`, as 2c asks. The probe is not `#[ignore]`d, so `cargo test --workspace` runs it too and writes about 300 MB of input plus each tool's output in the temp folder.
- CPU test (budget and CI policy unchanged): the busy job now also runs `dd bs=1` on a sparse 1 GB file. There is a new "open files" phase, and a new assert that the large file is seen every cycle.
- "Regular file" is checked as `vst_mode & S_IFMT == S_IFREG`, because a plain bit test would also match sockets.

UNSURE:
- `socket_fdinfo` is assumed to be 792 bytes, with the TCP state at offset 80 of the protocol union. If the kernel's size is larger, the connection count is silently 0; the TCP test would catch that.
- The TCP test uses IPv4 only and expects exactly +2, since both ends are in the test process.
- `open_files` returns None if the file descriptor list comes back empty, so an unreadable process and one with nothing open look the same.
- The CPU test now has a second process using a full core, and the extra reads count against the 10 ms budget. That needs a run on the owner's Mac.
- The probe only prints. A fast `cp` may finish before the second sample, which then prints "finished".

CHECK: clean. `cargo check --workspace`, and `cargo clippy --workspace --all-targets -- -D warnings` both on the host and with `--target aarch64-apple-darwin` (this compiles the Mac tests and size checks). `cargo fmt` applied.

TESTS RUN: `cargo test -p tw-core tracker`, 13 passed. The Mac tests were not run (no Mac here).


## [reviewer] 2026-12-29 14:23

VERDICT: SHIP — no blocking defect found in e577816; ship depends on the Mac CI run passing, which I did not see.
BLOCKING: none
Checked:
- Layouts, against my knowledge of Apple's proc_info.h: proc_fileinfo 24, vnode_fdinfo 176, socket_fdinfo 792, soi_kind at 232, union at 240, TCP state at 80, flavors 1 and 3, SOCKINFO_TCP 2, ESTABLISHED 4, FREAD 1 and FWRITE 2 all match. The libc vinfo_stat, vnode_info, proc_fdinfo, S_IFMT and S_IFREG definitions match too.
- UNVERIFIED: the SDK header itself. libc lacks these three structs and I did not check against Apple source. The const asserts (crates/tw-platform/src/files.rs) only pin the Rust copy to the assumed numbers. The runtime proof is the `got == want` check (files.rs:168) plus the Mac tests in tests/files.rs.
- Unsafe blocks: buffers match the sizes passed, return values are checked, a failed or short read yields None or false, and no path panics or reports partial data.
- CPU policy: thresholds and CI branch are unchanged. Only the busy job and the measured phases changed.
- Non-members: `open_files` has no production caller yet. The tests read only members, the test process itself, or the probe's own child tree.
BACKLOG CANDIDATES:
- Round 4 details panel: connections are counted per descriptor, not per socket (crates/tw-platform/src/files.rs:108-116), so a dup'd or inherited socket would be listed and counted twice. Round 3's "has a connection" test is unaffected.
- Round 3 progress bar: the probe can be inconclusive for a fast tool. If `cp` finishes within 500 ms it prints "second: finished" (crates/tw-platform/tests/probe.rs:77), and the first sample may be at position 0. Read the CI output before assuming the bar works for `cp`; a bigger input or a shorter gap would settle it.
MISSED EDGE CASES:
- Process with zero open descriptors → expected empty OpenFiles → likely returns None, as if unreadable (crates/tw-platform/src/files.rs:146). No user-visible effect. UNVERIFIED: depends on what XNU returns for an empty list.
- One established socket dup'd to two descriptors → expected 1 connection → counts 2 (files.rs:108-116).
- Tool finishes in under 500 ms → expected two positions → one sample, then "finished" (tests/probe.rs:77).
STALE DOCS: crates/tw-platform/src/files.rs:158 says "false when it has closed or the kernel's layout differs", but the function returns None.
GIT: clean on claude/tw-visuals. `own_cpu_ns` (board item 3a) landed early in this round-2 commit, as the commit message says; harmless.
COLD-READ: yes. files.rs reads top to bottom. `own_cpu_ns` and `OpenFile.device`/`fd` have no production reader until Round 3, which is expected.


## [coder] 2026-12-29 14:27

Round 3 (items 3a-3e) is built and left uncommitted. Nothing has run on a Mac, including the CPU budget test, which now also times the new activity step. I did not spawn tester because I have no Agent tool in this run.

FILES:
/home/user/process_tracker/crates/tw-core/src/activity.rs (new: phase and progress)
/home/user/process_tracker/crates/tw-core/src/tracker.rs
/home/user/process_tracker/crates/tw-core/src/view.rs
/home/user/process_tracker/crates/tw-core/src/lib.rs
/home/user/process_tracker/crates/tw/src/top.rs
/home/user/process_tracker/crates/tw-platform/tests/cpu.rs
/home/user/process_tracker/crates/tw-platform/tests/macos.rs

STRUCTURAL:
- `top_lines` is now `top_lines(&TopView, width, height)`. `TopView` holds jobs, liveness, activity, steps, colours and error. Round 4's selection can be added as a field.
- New `ActivityTracker::tick(&tracker, &jobs, &liveness, open_of, name_of) -> Vec<Activity>`, called after `Tracker::tick`. `Tracker::tick` keeps its signature.
- `Tracker` now keeps each job's 10-tick trace and what each member used in the latest tick, so usage is read only once per member. `did_work` became `measure`.
- `Style` gained `Green` and `Yellow`.
- `tw_platform::open_files` is called only from `tw top`, once per job member per tick (and in the CPU test). `tw ls` is unchanged.
- The CPU test has a new "activity" phase; its budget is unchanged.

UNSURE (choices the brief did not settle, for tester or Planner to check):
- In `building <name> ×N`, N counts only the busy members with that name, not all busy members. So one cc1 plus one ld shows `building cc1 ×1`. A tie goes to the first name alphabetically.
- Any CPU above zero draws at least `▂`; only none draws `▁`. The sparkline column is always 10 wide once present, newest on the right.
- A tick where no member's usage could be read adds nothing to the trace.
- "1 MB" is taken as 1,000,000 bytes.
- The progress bar does not depend on the state: it stays on a paused or quiet job until the position has not risen for 3 ticks.
- "Downloading" follows the rule literally, so a busy server with an accepted TCP connection shows it too.

CHECK: clean. `cargo check --workspace`, clippy with `--all-targets -D warnings` for Linux and aarch64-apple-darwin, and `cargo fmt --check`.
TESTS RUN: `cargo test -p tw-core` 104 passed; `cargo test -p tw` 10 passed.


## [reviewer] 2026-12-29 14:29

VERDICT: SHIP — Round 3 (3a–3e) meets BUILD on reading of commit 1bdb654 and I found nothing blocking. I ran no tests, and Mac CI was still running per your prompt.

BLOCKING: none

OPEN CHOICES, judged:
- `building cc1 ×1`: matches the letter of 3a, so not blocking. I would show `×N` only when N ≥ 2, as step grouping does (`crates/tw-core/src/view.rs:155`, `:183`; phase label at `:380`). `×1` next to "two or more busy processes" reads like a miscount. It is a one-line change that would also alter the assert at `crates/tw-core/src/activity.rs` (test `two_busy_members_below_the_leader_are_building`).
- Any CPU above 0 draws at least `▂`: correct, since 3b reserves `▁` for none.
- Ticks with no readable usage add nothing to the trace: fine (`tracker.rs`, `filter(|_| !usage.is_empty())`).
- Bar stays on paused or quiet jobs until the position stalls for 3 ticks: matches 3d.
- A server with an accepted connection reads "downloading": matches 3a rule 2.

OTHER CHECKS, all hold:
- Liveness is unchanged. It still uses the total CPU including reaped children, and the credit subtraction in `measure` is the same as before.
- `open_files` is called only for job members and only from `tw top` (`crates/tw/src/top.rs:125`).
- `tw ls` is untouched (`crates/tw/src/main.rs` calls only `render_jobs`).
- The CPU budget is unchanged, and the new `activity` phase name lines up with its timing tuple in `cpu.rs`.
- Narrow screens drop sparkline, then bar, then phase, then cut the title. The new columns are measured by display width.

BACKLOG CANDIDATES:
- At 80 columns the sparkline (and sometimes other columns) can appear and vanish from tick to tick. The phase column exists only while some job has a phase, and its width follows the label. With a 21-column title and a bar, `writing files` pushes past 80 and drops the sparkline, and it returns when the phase clears (`crates/tw-core/src/view.rs`, the `w_trace`/`w_phase` block in `job_lines`).
- One long title hides the sparkline, bar and phase on every row, because the drop test uses the widest title (same block, `widest`). 3e allows this.

MISSED EDGE CASES:
1. `gcc` with `cc1` and `as` both busy → expected `building cc1` → `building as ×1`, because ties go to the first name alphabetically (`activity.rs`, `building`, the `max_by` line).
2. `git push` or another upload over TCP → expected no phase or "uploading" → `downloading` (`activity.rs`, `phase_of`, the `connected` check). This follows 3a as written, but the word is wrong for the user.
3. One tick where `open_files` returns None for a copying member → expected the bar to stay → the read history is dropped, so the bar disappears until a later tick sees the position rise again (`activity.rs`, `tick`: `previous` is taken and only readable files are re-inserted).
4. A tick after all members were unreadable → expected a gap → a `▁` is added even if the old processes were busy, since they have no previous sample and are skipped (`tracker.rs`, `measure`, `None => continue`).

STALE DOCS:
- `docs/how-it-works.md:79` says narrow windows shorten the title first. The optional columns now go first. Its line reference `view.rs:66-80` is also wrong.
- `docs/how-it-works.md:85`, `:87` and `:101` have `tracker.rs`/`macos.rs` line references that have moved.
- `docs/DESIGN.md:409` ("Several TCP connections open, little disk writing") and `:411` ("named after the busiest child") differ from the built rules: one connection is enough, and the name is the most common busy program.
- `README.md:20` is incomplete rather than wrong: it does not mention the phase, sparkline, state colour or progress bar.

GIT: clean (branch `claude/tw-visuals`, working tree clean, one commit for one feature)

COLD-READ: yes. `activity.rs` holds phase and progress, `tracker.rs` holds CPU measurement and the trace, `view.rs` holds layout, and the names say what they do.

Board: `/home/user/process_tracker/.claude/board/sessions/60fd081d-eac2-5db1-a793-56bdc97ca022.md`


## [coder] 2026-12-29 14:34

Round 4 (4a–4e) is implemented in /home/user/process_tracker and not committed. The new Mac platform reads and their tests have only been cross-checked with clippy for aarch64-apple-darwin, never run. I have no Agent tool here, so tester was not spawned.

Decide on these first:
- The Command line can still show a secret in three cases the masking rules allow:
  - a positional word containing `/` or `.` (for example a base64 key in `aws configure set ... a/b`);
  - a word the title already shows (`vault login s.abc`);
  - a token in a URL path (webhook URLs).
  All the cases listed in the handoff are masked.
- On a short screen the open panel takes priority over the job rows below it, which can be pushed off.
- The job list does not scroll, so the selection can move to a row below the bottom of the screen.

FILES:
crates/tw-core/src/command.rs (new: command masking)
crates/tw-core/src/panel.rs (new: panel data and text)
crates/tw-core/src/view.rs
crates/tw-core/src/activity.rs
crates/tw-core/src/steps.rs
crates/tw-core/src/tracker.rs
crates/tw-core/src/record.rs
crates/tw-core/src/lib.rs
crates/tw/src/top.rs
crates/tw-platform/src/files.rs
crates/tw-platform/src/lib.rs
crates/tw-platform/tests/files.rs

STRUCTURAL:
- `tw_platform::details(pid) -> Option<ProcDetails>` is new: memory, threads, paths open for writing, TCP peers. `tw top` calls it only while a panel is open, for the selected job's members.
- `TopView` gained `widths`, `selected`, `shown` and `panel`. `Segment` gained `selected: bool`.
- New tw-core exports: `ColumnWidths`, `Shown`, `Panel`, `PanelBody`, `PanelTracker`, `process_tree`, `TreeProcess`, `ProcDetails`, `TcpPeer`.
- The `tcp_sockinfo` copy now includes the full `in_sockinfo`, with compile-time size and offset checks.

CHOICES THE BOARD DID NOT SETTLE (or where I departed from it):
- The header keeps the job count: `tw top · N jobs · ↑↓ select · ... · q quit`.
- Panel order is Process, Command, then the phase lines, so a cut from the bottom keeps the first two.
- Connections and build children are packed side by side so they fit in 9 lines. On narrow windows some entries past the line cap are dropped.
- The panel follows the selection. Raw tree wins over fold if both are on for a job.
- Connections listed include closing and half-open states, not only established; listening and closed sockets are excluded.
- Masking is stricter than specified in two places: a word containing spaces is hidden, and a URL with `@` after `?` or `#` shows as `scheme://•••`.
- A title word that directly follows a flag is hidden.

UNSURE (for tester to attack):
- The Mac struct layouts `vnode_fdinfowithpath` and `in_sockinfo`, and the byte order of the remote port and address.
- Command masking with unusual argv, including programs that rewrite their process title.
- Phase and bar widths are now kept, but the time and state columns still change width. At a borderline window width the sparkline could still appear and vanish.
- The Computing memory trend starts when the panel opens and counts a rise over 1% as growing.

CHECK: clean. `cargo fmt --check`, and `cargo clippy --workspace --all-targets -- -D warnings` for Linux and aarch64-apple-darwin.
TESTS RUN: `cargo test -p tw-core` 122 passed; `cargo test -p tw` 14 unit tests and 1 integration test passed. crates/tw-platform/tests/files.rs (new memory, written-file and IPv4/IPv6 peer checks) not run: needs a Mac.


## [coder] 2026-12-29 14:36

Both CHECKPOINT fixes are in and uncommitted. Read these first:

- **The job title can still show the Slack secret.** The command line is now safe, but by reading the code, the title for `curl https://hooks.slack.com/services/T0/B0/XYZ` is `curl XYZ`: `subcommand` takes a URL's last path part (`/home/user/process_tracker/crates/tw-core/src/title.rs`, `last_part`, used in `subcommand`). I did not run it or change it, since this round covers only the command line. It also affects `tw ls`, so it needs a Planner decision.
- **One case is stricter than the brief.** If an `@` comes after the first `/`, `?` or `#` of a URL, the line shows `scheme://•••` with no host, because the earlier text may be part of a password. So `postgres://u:p/w@h/db` shows `postgres://•••`.
- **I changed existing expected outputs** in the masking tests to match the new rules: URLs end in `/•••`, `/mnt/b` shows as `•••`, and the postgres case above.
- **Tester was not spawned.** I have no Agent tool in this session.

FILES:
/home/user/process_tracker/crates/tw-core/src/command.rs
/home/user/process_tracker/crates/tw-core/src/view.rs

STRUCTURAL: none. No signatures changed, and `top.rs` and `panel.rs` were not touched this round.
- A URL always shows as `scheme://host/•••`, even when it had no path.
- A script's name counts as a title word, so `python3 manage.py` still shows it.
- The list scrolls only as far as needed to show the selected row and its panel, so a scrolled selection sits at or near the bottom. A panel on the last job now gets room instead of vanishing.

UNSURE:
- Any `name.ext` with an alphanumeric extension inside a path is shown, so a token shaped like `a/xxxx.yyyy` would appear. The brief's rule allows this.
- At a height of 1 only the header fits, so no selected row can show.

CHECK: clean (`cargo check --workspace`, `cargo clippy --workspace -- -D warnings`, also with `--all-targets`, and `cargo fmt --check`). This is Linux, so the macOS-only code was not compiled.

TESTS RUN: `cargo test -p tw-core` 124 passed, including the new URL/path masking test and the selection-scroll test. `cargo test -p tw` 15 passed (14 + 1).


## [reviewer] 2026-12-29 14:39

VERDICT: FIX — one narrow secret leak in the panel's Command line; everything else in rounds 1–4 holds.

BLOCKING:
- `crates/tw-core/src/command.rs:12-14`, `:62-67`: a rewritten process title that starts with `/` is not split, and `program_word` passes it to `program_name`, which only cuts at the last `/`. argv `["/usr/local/bin/tool --token s3cret"]` shows `tool --token s3cret` in full. This breaks 4d's deny-by-default rule. I traced it by reading the code, not by running it. I don't know how often real tools rewrite their title this way. The fix is local: hide whatever follows a ` -` inside the first word, without breaking paths that contain spaces.

BACKLOG CANDIDATES:
- Job row titles can show secrets from a rewritten title (older behaviour, not from this branch). `classify` uses `program_name(argv[0])` as the whole program name (`crates/tw-core/src/unwrap.rs`, `classify`, and `title.rs` `title`), so argv `["npm publish --otp 123456","",""]` gives that exact title in `tw ls` and `tw top`. This goes against "no flag, no word after a flag, in a title". The panel's own test (`command.rs:214`) assumes this input happens. A slash in it also mangles the title (`npm install @scope/pkg` shows as `pkg`). Worth raising with the owner now.
- Positional logins still reach titles (older behaviour): `sqlplus scott/tiger` shows `sqlplus tiger`, and `htpasswd -b f bob pw` shows `htpasswd bob pw` (`crates/tw-core/src/title.rs`, `subcommand`).
- A single-threaded computing job's panel reads `1 threads` (`crates/tw-core/src/panel.rs:251`; the Process line at `:133` already handles the singular).
- While the raw tree is shown, `space` appears to do nothing but silently flips folding, which shows up after the next `t` (`crates/tw/src/top.rs` `Picker::shown`, raw wins over folded).
- When job rows fill the screen, `space` and `t` on the picked job show nothing, because trees only get spare lines (`crates/tw-core/src/view.rs:691-692`).

MISSED EDGE CASES:
- argv `["/usr/local/bin/tool --token s3cret"]` → expected token hidden → shown (`command.rs:14`).
- npm-style argv[0] `"npm publish --otp 123456"` → expected no flag in the title → whole string is the title (`unwrap.rs` `classify`).
- Pick a job, `t`, then `space` → expected a visible change or nothing at all → tree unchanged, fold state flipped (`view.rs:672-677`).
- 20 jobs on a 10-line screen, pick job 16, `t` → expected some of its tree → no tree line (`view.rs:667`, `:691`).
- Downloading panel at 80 columns with 5 long IPv6 peers → expected 5 → one per line, capped at 4, fifth dropped; the count line still says 5 (`panel.rs:233`, `:275`).

STALE DOCS:
- `docs/how-it-works.md:77`: omits the arrow, enter, space and `t` keys; its line references are wrong.
- `docs/how-it-works.md:79`: optional columns now drop before the title is cut, and rows now scroll to keep the picked job on screen (`view.rs:600-610`, `:667`).
- `README.md:18-25` ("In `tw top`"): not wrong, but says nothing about phase, sparkline, progress bar, keys or panel.
- Board BUILD 4d no longer matches the code, which is stricter. URLs show as `scheme://host/•••`, not `scheme://host/path` (`command.rs:160`). Other words show only as the file name of a path with an extension (`command.rs:125-135`).

GIT: clean.

COLD-READ: Yes. The one trap is `rewritten` (`command.rs:12`): a reader would assume it catches every rewritten title, but it skips those that start with `/`.

Checked, nothing found:
- Keys: nothing happens before a job is picked, the pick follows its job, and `q`, `esc` and Ctrl-C still quit.
- The picked job's row and panel stay on screen, and the panel stays within its line budget.
- Panel details are read only while the panel is open, and only for the picked job's members. Open files are never read by `tw ls`.
- The raw tree shows process names and pids only.
- One-liner titles: I found no path that shows code.
- Unsafe code: size checks, buffer handling and port byte order look right. I cross-checked the reused typ

[truncated by board_write hook]


## [coder] 2026-12-29 14:42

All four CHECKPOINT items are fixed and not committed. Two of them have limits you should know first (items 1 and 2 under UNSURE).

FILES:
/home/user/process_tracker/crates/tw-core/src/unwrap.rs
/home/user/process_tracker/crates/tw-core/src/command.rs
/home/user/process_tracker/crates/tw-core/src/panel.rs
/home/user/process_tracker/crates/tw-core/src/view.rs
/home/user/process_tracker/crates/tw-core/src/steps.rs
/home/user/process_tracker/crates/tw-core/src/select.rs
/home/user/process_tracker/crates/tw/src/top.rs

STRUCTURAL:
- New `split_rewritten(argv)` in unwrap.rs splits a rewritten process title back into words. It is used by `unwrap`, `is_interactive_shell`, steps, the shell and editor checks in select.rs, and the panel's Command line. steps.rs and select.rs were not on your file list, but "use that as argv everywhere" needed them.
- command.rs still also splits a spaced first word that does not start with `/` when later words are non-empty, as it did before. Dropping that would show `npm publish --otp 123456` whole.
- New `share_with_picked` in view.rs gives the picked job's tree up to 3 lines before other jobs' trees get any.
- `space` is ignored while the picked job shows its raw tree. A fold made earlier is kept.
- "1 thread" is fixed in the Computing body; the Process line was already right.

UNSURE:
1. The picked tree can still get fewer than 3 lines when the job rows and panel fill the screen. It only takes lines from other jobs' trees. Taking them from the panel or other job rows breaks existing tests (`steps_are_cut_before_the_panel_and_its_box_stays_closed`, `the_list_scrolls_to_keep_the_selected_row`). A folder line under an entry can also leave 2 of the 3 lines used.
2. The must-hold `["npm install @scope/pkg"]` -> `npm install @scope/pkg` holds for the split words only. The title is `npm install` and the panel shows `npm install •••`, the same as for three separate argv words today. Showing the package would mean changing the title or masking rules, which I did not do.
3. As the rule is written, a program whose path contains a space and that runs with no arguments (such as `/Applications/My App/bin/tool`) is now split too, so its title is wrong. Before this fix its title was `tool`.

CHECK: clean (clippy --workspace --all-targets -D warnings on Linux and aarch64-apple-darwin; cargo fmt --check)

TESTS RUN: `cargo test -p tw-core` 128 passed; `cargo test -p tw` 15 unit + 1 integration passed. No existing test was changed. Nothing was run on a Mac.

No tester was spawned because I have no tool for spawning agents here.


## [verification-master] 2026-12-29 14:46

GOAL: Check that claude/tw-visuals meets board GOALS 1–3 and that no title or panel Command line shows a secret, a flag value or code. Also check that each change was needed and that README.md and docs/how-it-works.md are still true. I reframed "audit before marking done" as "does it work, and was it needed?".
CHECKPOINT: done
VERDICT: PASS for GOALS 1–3 as the board scoped them, with Mac-only parts unproven. The README's secrets claim is untrue, and five argv forms still put a secret on screen (some only in the title, some in the panel too); most of these predate this branch.

Bad news first:
- **README.md overclaims.** It says "passwords and tokens typed on the command line stay off the screen". My scratch run shows otherwise:
  - `curl https://hooks.slack.com/services/T0/B0/SECRETTOK` → title `curl SECRETTOK` (`crates/tw-core/src/title.rs:33-37`, `:58-62`; this predates the branch).
  - `redis-cli AUTH SECRETTOK`, `vault login SECRETTOK` and `htpasswd -b f bob SECRETTOK` → the secret shows in the title and in the panel Command line. The panel shows title words as they are (`crates/tw-core/src/command.rs:93-95`), which BUILD 4d allows. The title side predates the branch (`title.rs:64-72`).
  - `sqlplus scott/SECRETTOK` → title `sqlplus SECRETTOK`.
- **A flag and its value reach a title** (breaks a DO NOT) when a rewritten argv[0] has a non-empty word after it:
  - `["tool --token s3cret","frag"]` → title `tool --token s3cret frag`. The panel hides `s3cret` here.
  - `["/usr/local/bin/tool --token s3cret","frag"]` → shown in full in both title and panel.
  - `["/usr/local/bin/tool s3cret"]` → panel `tool s3cret`, which breaks deny-by-default.
  - Cause: `split_rewritten` only splits when every later word is empty (`crates/tw-core/src/unwrap.rs:33-39`), and `masked_command` skips first words that start with `/` (`command.rs:13-15`). UNVERIFIED how often real Mac processes leave non-empty words after a rewritten title.
- **One-liner code in a title:** `deno eval SECRETCODE` → title `deno eval SECRETCODE`, because deno only checks for `run` (`unwrap.rs:508-513`). Real code with spaces or brackets falls outside the word rule and doesn't show. This predates the branch, and `deno eval` was not in item 1a's list.
- My local HEAD moved from 710de13 to 8594243 during the audit (the README and guide commit). Code is identical, so my test runs still apply. CI for 710de13 was queued and for 8594243 was running (`gh run list`). The macOS jobs for fdbba94 and 1bdb654 show "cancelled" after 15m02s. Cause UNVERIFIED: `ci.yml` has no timeout or concurrency setting.

CORRECT:
- **Goal 1, PASS:**
  - Every 1a case holds: `perl -lne/-nle/-lane/-wle/-de 0/-i.bak -pe`, `ruby -ne/-We`, `node -pe`, `python3 -uc`/`-Bc`/`-cCODE` all become one-liners, and the "stays a script" cases stay scripts (`unwrap.rs` tests `bunched_one_liner_flags_are_one_liners` and `letters_inside_a_flags_value_are_not_one_liners`, plus my scratch run of about 150 argv).
  - Shells: `bash -lc`, `sh -ec`, `sudo bash -c`, `env … python3 -c`, `uv run python -c` and `npx tsx -e` give no code in the title.
  - Error screen (1b), wide characters (1c) and tree closing (1d) are covered by passing tests such as `view::tests::a_failed_scan_shows_only_the_error` and `top::tests::wide_titles_line_up_on_the_terminal`.
  - `cargo test -p tw-core -p tw`: 129 + 15 + 1 passed. Clippy (`--all-targets -D warnings`) and `cargo fmt --check` are clean.
- **Panel Command line, all masked:**
  - curl `-u`/`-uX`/`-H`/`-d`/`--data-raw`/`?api_key`/logins.
  - mysql `-pX`/`--password X`, and psql/pg_dump/mongosh URLs (`postgres://h/•••`; a `/` in the password gives `postgres://•••`).
  - docker `login -p`, `-e K=V`, `--build-arg`.
  - sshpass `-p`/`-pX`, redis-cli `-a`/`-u redis://…`.
  - npm `--otp`/`--otp=`/`_authToken`/`git+https://tok@`.
  - aws `configure set … key`, `--token-code`.
  - git token URLs, `-c http.extraHeader=…`, `user:pw@host`.
  - openssl `pass:`, and the rewritten `["npm publish --

[truncated by board_write hook]
