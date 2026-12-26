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
