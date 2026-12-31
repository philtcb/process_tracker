# process_tracker — Decisions

**Append-only. Never auto-loaded.** Entries are added, never edited. When a decision is
overturned, a new entry is appended **naming the entry it replaces**; the old entry is not
touched.

For what is true *right now*, read `STATE.md`. For open work, read `BACKLOG.md`. This file is
neither; it is why things are the way they are.

Evidence markers: `[verified: source]` means someone checked the cited source; `[assumed]` means
nobody did. **Assumptions never silently promote to facts.**

> Decisions made during the design discussion are recorded in `docs/DESIGN.md`. Grep it before
> re-deciding anything it covers.

---

### Jobs are found by process group, not as children of the shell (owner, 2026-12-26)
Terminal processes are grouped by terminal and process group (`crates/tw-core/src/select.rs:198`).
[verified: `crates/tw-core/src/select.rs:198`; the choice is the owner's]

### `sudo` jobs show as `sudo <program>` without root (owner, 2026-12-26)
When the leader's arguments cannot be read, the title joins the leader and child names
(`crates/tw-core/src/select.rs:141`); `sudo tw ls` shows the real command. The reason is that macOS
lets only root read a `sudo` process's arguments.
[verified: xnu `bsd/kern/kern_sysctl.c` sysctl_procargsx effective-UID check, as checked in the
building session; the fallback at `crates/tw-core/src/select.rs:127-143`]

### Own copy of the macOS `kinfo_proc` layout, not the libproc crate (owner, 2026-12-26)
The struct is defined in the platform layer, with its 648-byte size asserted at compile time.
[verified: `crates/tw-platform/src/kinfo.rs:131`, `crates/tw-platform/src/kinfo.rs:134`]

### Child steps show at once, ahead of the 5-second rule, for now (owner, 2026-12-26)
Temporary deviation from `docs/DESIGN.md` §5.3 (`docs/DESIGN.md:287`): a step is listed from the
first refresh that sees it, and the ignore list still applies. B11 restores the rule.
[verified: `crates/tw-core/src/steps.rs:142`, test at `crates/tw-core/src/steps.rs:333`]

### Titles may be shortened to keep flag values out of them (owner, 2026-12-26)
The word after a flag is dropped, so `pytest -x -k test_login` can show as `pytest`. The owner keeps
this behaviour.
[verified: `crates/tw-core/src/title.rs:47-50`]

### CPU budget: the owner's Mac is the final say; CI fails only on abnormal numbers (owner, 2026-12-26)
The budget is 10 ms per refresh in a release build. With `CI` set, the release test warns at 10 ms
or more and fails at 20 ms or more; a debug build only reports.
[verified: `crates/tw-platform/tests/cpu.rs:145-157`]
Runs on PR #8 ranged from 3.32 to 9.28 ms (reported by the building session, not re-run here).
That shared GitHub runner VMs cause the spread is [assumed].

### Every session follows the Session compass (owner, 2026-12-26)
A SessionStart hook and a working rule point each new session at `compass/RULES.md`.
[verified: `.claude/hooks/compass_session.sh:5`, `.claude/settings.json:59`, `CLAUDE.md:9`]

### UI elements taken from the owner-chosen CLI-design article (owner, 2026-12-26)
Elements 1, 2, 3, 8, 9, 10 and 13 are used; 12 (progress bar) and 14 (ANSI colours) come after child
steps. Step command names are bold in the terminal's cyan.
[verified: `crates/tw/src/top.rs:89` for the cyan bold names; the element list is the owner's
choice and the article is not in the repository]

### Order of remaining work: finish what `tw` does, then visuals, then functional features; supersedes the "progress bar and ANSI colours first" order (owner, 2026-12-26)
Approved by the owner in chat. It replaces the earlier `STATE.md` next step (UI elements 12 and 14,
then B11).
1. Finish what `tw` already does. Done when: steps follow the 5-second rule again (B11) and a real
   build on the owner's Mac shows its steps with cyan names; titles are right for B8, B9, B15, B18,
   B16 and B17; `tw top` fails cleanly when piped (B2) and stays under 1% CPU on slower Macs (B10,
   B19); B5, B6, B7 and B13 are fixed or knowingly left. B1 (`sudo` real names) is functional
   feature work, as it needs a root helper or the shell hook.
2. Then visuals, all in: progress bar (element 12), ANSI colours (element 14, by state and per
   project), activity sparkline (`docs/DESIGN.md` §7.5), phase (§7.3, moved into visuals by the
   owner), phase details panel (§8.2), `tw top` polish (B3, B4, B14).
3. Then the remaining functional features: history (§9), real progress (§7.1–7.2), task vs service
   (§5.4), one-liner grouping (§4.2), `tw run` / `tw agent` / shell hook (§4.3, §4.4, §4.6; includes
   B1), background service and `tw ls --json` (§3.2), menu-bar widget with notifications (§3.2,
   §8.3), kill a task and rename a task (§8.3, §6.2; rename needs history), and daemon adapters
   (§10) last.
[verified: the sections at `docs/DESIGN.md:403`, `:437`, `:467`, `:498`, `:533`; steps have no age
check yet at `crates/tw-core/src/steps.rs:142`; the order is the owner's]

### Colour per job title, not per project (owner, 2026-12-30)
Each job title gets one of six colours, none red, in place of the per-project colour in
`docs/DESIGN.md` §8.1 (`docs/DESIGN.md:456`).
[verified: `crates/tw/src/top.rs:18`, `:37`; the choice is the owner's]

### Job names are bold in the job's colour, step names the same colour unbolded; supersedes the cyan bold step names in "UI elements taken from the owner-chosen CLI-design article" (owner, 2026-12-30)
[verified: `crates/tw/src/top.rs:302`, `:305`, `crates/tw-core/src/view.rs:460`; the choice is the owner's]

### The progress bar shows only measured reading, never an estimate (owner, 2026-12-30)
It needs a read-only file of at least 1,000,000 bytes whose position is above 0, below its size and
rose within the last 3 ticks. A job without progress shows a dim empty bar `░░░░░░░░░░`.
[verified: `crates/tw-core/src/activity.rs:10`, `:12`, `:167`, `crates/tw-platform/src/files.rs:221`,
`crates/tw-core/src/view.rs:501`, `:693`; the empty bar is the owner's request]

### The sparkline fills left to right, and its newest cell blinks once full (owner, 2026-12-30)
One cell per second over a dim `░` background; a second with no CPU stays `░`. The rightmost cell
blinks once the trace fills its width.
[verified: `crates/tw-core/src/view.rs:662`; the behaviour is the owner's request]

### Phase rules: the first match wins (owner, 2026-12-30)
Building (at least two non-leader members using their own CPU), then downloading (a TCP connection
on a member that used CPU or wrote), then writing files, then computing (the leader used at least
half the CPU). A phase shows only while the job is working; liveness keeps total CPU. This differs
from the wording of `docs/DESIGN.md` §7.3 (`docs/DESIGN.md:403`: several connections, busiest child).
[verified: `crates/tw-core/src/activity.rs:54`, `:87`, `crates/tw-core/src/tracker.rs:165`; the
owner approved the plan]
That these rules fit better than the design wording is [assumed].

### The details panel is the one place `tw` shows flags, with values hidden (owner, 2026-12-30)
Flag names show, values show as `•••`, URLs as `scheme://host/•••`. Other words show only if the
job's title is made from them or they are a file name with an extension.
[verified: `crates/tw-core/src/command.rs:10`, `:86`, `:115`, `crates/tw-core/src/panel.rs:207`; the
owner approved the plan]

### Esc still quits with the panel open; Enter opens and closes the panel (owner, 2026-12-30)
[verified: `crates/tw/src/top.rs:92`, `:190`]

### Launch the current `tw` today; title-secret items wait in the backlog; supersedes the "title-secret items first" next step in `STATE.md` (owner, 2026-12-30)
The owner said in chat: "Put those secret fixes into a backlog. Let's launch this tool today."
`tw ls` and `tw top` launch as they are. B21, B24, B25, B26 and B27 stay in `BACKLOG.md` and are not
first in line. Functional features then follow the order in "Order of remaining work" above, daemon
adapters last.
[verified: the two commands at `crates/tw/src/main.rs:13`, `:14`; the open items at `BACKLOG.md:79`,
`:88`, `:91`, `:94`, `:97`; the order at `DECISIONS.md:71`; the launch and its timing are the
owner's choice]

### Releases come only from `v*` tags: the workflow creates them and the owner pushes the tag (owner, 2026-12-31)
A pushed `v*` tag runs the release workflow, which tests, builds one universal macOS program and
creates the release; releases are not created by hand. The owner pushes tags from their Mac, because
cloud sessions cannot: the git proxy refuses tag pushes and the tag-ref API answers 403. The program
is not Apple-signed, so the README directs users to download it with `curl`.
[verified: `.github/workflows/release.yml:4`, `:31`, `README.md:45`, `:51`; the refusals are from the
launch session's push output and API response; run 52922034999 published v0.1.0]
