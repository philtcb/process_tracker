# process_tracker — Backlog

**Open work only.** The recorder appends; it never deletes. When a verified completion closes an
item, the recorder reports it as **closeable** and a human deletes the entry — git carries the
history of what was done. For *why* things are the way they are, read `DECISIONS.md`. For where
the project stands now, read `STATE.md`.

**Admission rule:** an item is admitted if it names a **user-visible outcome**, OR if it is a
**concrete code change that unblocks a named user-visible item, citing that item's ID**. Anything
else is not a backlog item.

> Failure cases parked during design are listed in `docs/DESIGN.md`, section 13. They become
> backlog items once code exists and they are observed.

---

## Open

### B1 · `sudo` jobs show their real command under plain `tw ls`
Under plain `tw ls`, `sudo npm install` shows as `sudo node · web-app`, and `sudo bash build.sh` is not listed at all (it cannot be told apart from `sudo -s`). Outcome wanted: both show as `npm install · web-app` / `build.sh · <project>` without the user typing `sudo tw ls`. macOS lets only root read a `sudo` process's arguments (xnu `bsd/kern/kern_sysctl.c` sysctl_procargsx effective-UID check), so this needs a root helper or the optional shell hook (`docs/DESIGN.md` section 4.6).

### B2 · `tw top` gives a short error when its output isn't a terminal
`tw top | cat` (or with output redirected) crashes with a panic message instead of a one-line `tw:` error and exit 1. `ratatui::init()` panics when stdout isn't a terminal (`crates/tw/src/top.rs:20`); `ratatui::try_init()` returns an error instead.

### B3 · `tw top` doesn't flash "No jobs" on start or show frozen rows after an error
On start, the first screen briefly says no jobs are running, because the first process scan is thrown away (`crates/tw/src/top.rs:16`, `:44`). After a failed scan, the last rows stay on screen with frozen times next to the error (`crates/tw/src/top.rs:54`).

### B4 · Job rows line up when a title has wide characters
A title containing Chinese, Japanese or Korean characters or emoji pushes its row's columns out of line in `tw ls` and `tw top`, because column widths count characters, not display width (`crates/tw-core/src/view.rs:7-19`, `crates/tw-core/src/format.rs:15-34`).

### B5 · An idle `tw top` job doesn't flash "working" when a helper exits
When an idle helper process of a job exits, macOS adds its whole lifetime CPU time to its parent at once, so the job shows `working` for one tick and its quiet counter restarts (`crates/tw-core/src/tracker.rs:65-77`).

### B6 · Partly root-owned jobs don't show "quiet" while busy
In `sudo make | tee log` under plain `tw top`, only the readable processes (`tee`) are measured, so the job can show `quiet` while `make` works (`crates/tw-core/src/tracker.rs:98-102`). It should show `—` or `working`.

### B7 · A job stopped with Ctrl-Z in a just-opened shell still shows "paused"
A job stopped with Ctrl-Z becomes a background group; if its shell started less than 1 second before the job, the shell-startup-helper rule drops it, so it vanishes instead of showing `paused` (`crates/tw-core/src/select.rs:225-231`). Rare.

### B8 · `tsx watch src/index.ts` is titled after the script, not `watch`
`tsx` treats its `watch` subcommand as the script, so the job shows as `watch index.ts` instead of `index.ts` (`crates/tw-core/src/unwrap.rs:263`).

### B9 · Shell scripts started with combined flags show the right script name
`bash -eo pipefail deploy.sh` shows as `pipefail deploy.sh`: a combined flag like `-eo` isn't recognised as taking the next word, so `pipefail` is taken as the script (`crates/tw-core/src/unwrap.rs:179`, `:224`). `bash -e -o pipefail deploy.sh` is titled correctly.

### B10 · `tw top` stays cheap on a Mac where a terminal can't be named
A terminal whose name `devname` can't find is looked up again for every process on it at every refresh, so `tw top`'s CPU climbs back toward the old 1.6% on such a Mac (`crates/tw-platform/src/macos.rs:268`). Remember a failed lookup for one snapshot, or for a few seconds.

### B11 · Child steps follow the 5-second rule again
For the first child-steps build, steps show from the first refresh that sees them, so the owner can check that child processes are found. Afterwards, steps should follow the design's 5-second rule like jobs do (`docs/DESIGN.md` §5, §5.3), so short helpers don't flood `tw top`.

### B12 · Homebrew's curl step gets a real title
With Homebrew-style arguments (`curl --disable --cookie /dev/null …`), the title rule gives `curl null`, because `/dev/null` is taken as the subject. Titles should skip `/dev/` paths (`crates/tw-core/src/title.rs`).

### B13 · A step that detaches from its job doesn't show as DONE while still running
A child that leaves the job's process group and is re-parented (e.g. a compiler cache or build daemon started with `setsid`) is marked `✓ DONE` in `tw top` while it is still running, because finished steps are judged only from the job's members (`crates/tw-core/src/steps.rs`, finished-step tracking).

### B14 · Tree lines stay closed when tw top cuts steps on a short screen
When the window is too short and steps are cut inside a nested group, a `├─` or `│` is left with no sibling above a root-level `… N more steps` line (`crates/tw-core/src/view.rs`, row fitting).

### B15 · Interpreter flags that take a value don't become the script name
`node --max-old-space-size 4096 build.js` is titled `4096 build.js`, because that flag isn't in node's value-flag list (`crates/tw-core/src/unwrap.rs`, runner flags). The same applies to other interpreters' unlisted value flags.

### B16 · env's long options don't leak into titles
`env --unset FOO make` is titled `FOO make`, because env's long options (`--unset`, `--chdir`) aren't known to take a value (`crates/tw-core/src/unwrap.rs`, env wrapper).

### B17 · A password inside a URL never shows in a title
`curl https://user:pass@x.com/file` is titled `curl user:pass@x.com`: the URL rule keeps the user and password part (`crates/tw-core/src/title.rs`). Titles should drop anything before `@` in a URL.

### B18 · Bunched interpreter flags don't hide the script name
`python3 -uW ignore job.py` is titled `ignore`, and `bash -euo pipefail build.sh` is titled `pipefail`, because bunched interpreter flags aren't matched against their value letter (`crates/tw-core/src/unwrap.rs`, runner flags). Wrapper flags already handle this (`bunch_takes_next`).

### B19 · tw top stays under 1% CPU on slower Macs
On some GitHub Mac runners the optimised CPU test measured 9.3 ms per refresh against the 10 ms limit, with 7.6 ms spent reading every process's command line (477 processes); another runner measured 3.3 ms, the owner's Mac 6.44 ms. Read command lines and folders only for processes on a terminal, their descendants and their parents (designed earlier as `needs_details` / `snapshot_for_jobs`; `crates/tw-platform/src/macos.rs`), proving `tw ls` picks the same jobs either way.

### B20 · One-liners with bunched flags never show their code in a title
`perl -lne 'print if /password=(\w+)/' log.txt` is titled `password=(\w+) log.txt`, and `perl -ne`, `ruby -ne` and `node -pe process.env.TOKEN` show their code text the same way, so a secret written in the code can reach the screen. They should show as `Perl one-liner`, `Ruby one-liner` or `Node one-liner`. The one-liner checks match only the exact flag (`-e`), not a bunch ending in it (`crates/tw-core/src/unwrap.rs`, `PERL_RULES`, `RUBY_RULES`, `NODE_RULES`).

### B21 · A web-address password with `/`, `?` or `#` in it never shows, even in part
`curl https://user:pa?ss@x.com` is titled `curl user:pa`, `curl https://user:pa/ss@x.com` is titled `curl ss@x.com`, and the plain word `curl user:pa/ss@host` is titled `curl ss@host`. The login is found only when the password has none of those characters (`without_login`, `crates/tw-core/src/unwrap.rs`).

### B22 · An idle job doesn't flash "working" when a helper and its own child exit together
When `make`'s `sh` and the `cc` it ran both exit between two refreshes, or a parent collects a finished child more than two refreshes later, the child's CPU reaches the job uncredited and `tw top` shows `working` for one tick (`exited_credits`, `crates/tw-core/src/tracker.rs`).

### B23 · `perl -lI lib x.pl` is titled after its script
It is titled `lib x.pl`: `-l` and `-0` take only digits, but they are treated as taking the rest of a bunch, so the `I` after them is missed (`attached_letters`, `crates/tw-core/src/unwrap.rs`). Rare.

### B24 · A secret in the last part of a web address never shows in a title
`curl https://hooks.slack.com/services/T0/B0/SECRETTOK` is titled `curl SECRETTOK` in `tw ls` and `tw top`, because a URL's title word is its last path part (`last_part`, `crates/tw-core/src/title.rs`). Webhook and signed-download URLs carry their token there.

### B25 · A password typed as a plain word never shows in a title or the details panel
`redis-cli AUTH secret`, `vault login secret`, `htpasswd -b file bob secret` and `sqlplus scott/secret` show the secret in the title, and the details panel repeats title words as they are (`subcommand`, `crates/tw-core/src/title.rs`; `masked_command`, `crates/tw-core/src/command.rs`).

### B26 · A rewritten process title followed by other words never shows a flag value
When a process rewrites argv[0] into one spaced string but leaves other non-empty words after it (argv `["tool --token s3cret", "frag"]`), the title shows `tool --token s3cret frag`, and a `/usr/local/bin/tool …` form shows in the panel too (`split_rewritten`, `crates/tw-core/src/unwrap.rs`; `masked_command`, `crates/tw-core/src/command.rs`). How often real Mac processes do this is unknown.

### B27 · `deno eval` and `node --eval=` one-liners get a one-liner title
`deno eval SECRETCODE` is titled with its code, and `node --eval=…` is read as a REPL, so its job is probably never listed (`classify`, `crates/tw-core/src/unwrap.rs`).

### B28 · The picked job's steps or raw tree always get some room in `tw top`
When job rows and the details panel fill the screen, pressing `space` or `t` on the picked job can show nothing (`share_with_picked`, `crates/tw-core/src/view.rs`).

### B29 · Uploads aren't labelled "downloading"
`git push` and other uploads over TCP show the phase `downloading` (`phase_of`, `crates/tw-core/src/activity.rs`).

### B30 · The sparkline doesn't flicker at borderline window widths
The time and state columns still change width between ticks, so at some window widths the sparkline appears and disappears (`job_lines`, `crates/tw-core/src/view.rs`).
