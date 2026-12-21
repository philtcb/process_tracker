# process_tracker — Design

Working name of the CLI: `tw`. Status: design agreed, no code yet.

This document records the decisions made so far. Each section says what we
decided and, where it matters, why. Items marked **Parked** were discussed and
deliberately set aside; items marked **Future** are planned but not in v1.

---

## 1. Problem and goals

Long-running developer commands (`npm install`, builds, test suites,
`docker build`, `curl` downloads, scripts) often make a terminal look frozen.
It is hard to tell whether a command is working, waiting on the network or
disk, waiting for input, or actually hung.

`tw` watches those commands and shows, for each one:

- a short, readable title;
- what it is doing right now (its phase and liveness);
- how far along it is, when that can be known or estimated honestly;
- the commands it runs under it, as expandable steps.

**Goals**

- Very low CPU and memory use. No network access at all by default.
- Works the moment it starts, with no required setup.
- Never fakes progress: estimated progress always looks different from exact
  progress.
- Does not depend on any AI agent.

**Non-goals**

- Monitoring the whole operating system, desktop apps, or OS background
  services.
- Windows support (for now).

---

## 2. Scope: what gets tracked

Scope is decided by **where a process came from**, not by guessing what kind of
program it is. A process is in scope if it comes from one of these sources, and
everything it starts is in scope with it:

| Source | Default | How |
|---|---|---|
| Jobs on the user's own terminals | On | Terminal watching (section 4.1) |
| Commands run as `tw run -- <cmd>` | On (when used) | Wrapper (section 4.3) |
| Commands run by an AI agent started via `tw agent -- <agent>` | On (when used) | Agent launcher (section 4.4) |
| Processes matching a watch rule in the config | Opt-in | Watch rules (section 4.5) |
| A specific process: `tw attach <pid>` | On (when used) | Manual attach |

**Out of scope:** anything with none of these origins, such as desktop apps
(Safari, Spotify), OS services, and scheduled jobs (cron, launchd agents,
systemd timers, CI runners).

**Scheduled jobs are opt-in only.** To track one, wrap it
(`tw run -- python scrape.py` in the crontab line), add a watch rule, or use
`tw attach <pid>`.

Only processes owned by the current user count, plus the root-owned children
of a `sudo` the user ran (linked back to the task that ran `sudo`).

---

## 3. Platforms and components

### 3.1 Platforms

- **macOS first.** Linux next, reusing the same core; only the layer that reads
  process information is platform-specific.
- macOS code is tested on GitHub Actions macOS runners (build and integration
  tests) and hands-on on the user's Mac.

### 3.2 Components

| Component | Technology | Role |
|---|---|---|
| Background service (`twd`) | Rust | Discovers tasks, samples them, keeps history, serves clients |
| CLI (`tw`) | Rust | `tw run`, `tw attach`, `tw agent`, `tw ls --json`, `tw rename`, `tw top` |
| `tw top` | Rust (`ratatui`) | Live terminal view |
| Menu-bar widget | SwiftUI `MenuBarExtra` (macOS 13+) | Compact always-visible view; sends notifications |

- The service starts on demand (launchd on macOS, a systemd user unit on Linux)
  when the first client connects to its socket, and exits when idle.
- Clients talk to the service over a Unix socket in the user's own directory,
  readable only by the user.
- Both the terminal view and the widget ship in v1.
- **Notifications go through the menu-bar app,** because macOS only shows proper
  notifications from an app bundle.
- Progress is also sent to the terminal tab using the OSC 9;4 escape sequence,
  only for terminals known to support it.

**Why Rust:** an always-running service should be small (a few MB, no
garbage-collected runtime); Rust calls `kqueue`, `sysctl`, `libproc` and
`proc_pidinfo` directly through `libc`; and memory safety matters because the
service constantly parses other processes' command lines, environments and
paths. Go would also work; Swift is weaker on Linux; C is unsafe for this job.

### 3.3 Footprint targets

- Under 10 MB of memory and under 0.5% CPU with about 5 tasks tracked.
- Zero periodic work when nothing is tracked.
- Sampling rate adapts: about 2 Hz while a UI is watching, about 0.2 Hz with no
  UI.
- Detailed data for the drop-down (section 8.2) is collected only while the
  drop-down is open.

---

## 4. Discovery

### 4.1 Terminal watching (default, no setup)

The service tracks jobs on every terminal (pseudo-terminal) owned by the user,
including terminals that were open before the service started.

- **Finding terminals.** macOS: a cheap check about every 2 seconds (one
  `sysctl` call lists all processes with their terminals). Linux: `inotify` on
  `/dev/pts` reports new terminals as events.
- **Finding commands.** A command starts when the terminal's foreground process
  group (`tpgid`) changes from the shell to something else, and ends when it
  changes back.
- **Background jobs.** Every process group on the terminal is tracked, not only
  the foreground one, so `npm run build &` is not missed.
- **Process lifecycle.** Exit, fork and exec are reported as events: `kqueue`
  `EVFILT_PROC` (`NOTE_EXIT | NOTE_FORK | NOTE_EXEC`) on macOS, `pidfd` on
  Linux. No root access is needed.
- **Process identity** is `(pid, start_time)`, so a reused PID is never mistaken
  for an old process.

**Shell plumbing to ignore**

- Background processes the shell starts during its own startup (before the
  first prompt, roughly its first second).
- Known prompt helpers, such as powerlevel10k's `gitstatusd`.
- Prompt commands such as `$(git status …)` need no special rule: they stay in
  the shell's own process group, never become the foreground job, and are
  normally far under 5 seconds.

**Limits without the optional shell hook**

- **No exit codes.** Only a process's parent learns how it exited, and the
  service is not the parent. Completion shows "finished" without pass/fail
  unless the hook or `tw run` is used.
- We see the expanded command (`git status`), not what was typed (`gs`).
- Commands shorter than about a second can be missed; they are below the
  5-second rule anyway.

### 4.2 One-liners and loops

A line such as `make && npm test && ./deploy.sh` is executed by the shell: it
parses the line, forks each command in turn, waits for it, and checks its exit
code. The kernel only sees separate children of the shell, one after another;
the plan exists only in the shell's memory. Reading it (debugger attach to the
shell) is rejected as invasive and fragile.

**Grouping rule.** Consecutive jobs are grouped into one task when all three
hold:

1. their parent is the same shell process;
2. each became the terminal's foreground job;
3. each started within ~100 ms of the previous foreground job exiting (a person
   typing the next command takes far longer).

Unrelated processes cannot be grouped by mistake: the kernel sets a process's
parent at `fork()`, and no process can make itself a child of the user's shell.

Limits: commands that have not started yet are not visible (history can show
them as expected steps on later runs); `&&` and `;` look the same. Pipelines
(`a | b | c`) need no special handling: they are one process group, so one job.

The optional shell hook gives exact grouping, because zsh's `preexec` receives
the whole typed line.

### 4.3 `tw run` wrapper (opt-in, v1)

`tw run -- <cmd>` runs the command inside a pseudo-terminal owned by `tw`, so it
can read the output while passing it through unchanged. Output reading enables:

- exact progress from generic patterns (`[12/340]`, `NN%`) and refiner patterns;
- the last lines of output when a command fails;
- the exit code;
- precise service stages ("Local: http://localhost:4200").

It is used only when the user types it or puts it in a crontab. Wrapping every
command automatically is rejected: sitting between the terminal and a program
can subtly break interactive tools. `tw shell` (wrapping a whole session) is
**Future**.

On Linux the wrapper also marks itself as a subreaper
(`PR_SET_CHILD_SUBREAPER`), so double-forked descendants stay attached to it.

### 4.4 AI agents (generic launcher)

The tool does not need an AI agent to work. Agents matter only as a source of
commands to track.

`tw agent -- <agent>` (or an alias) starts the agent with:

- `TW_AGENT=<name>`: inherited by every process the agent starts, so its
  commands are found even without a shell or terminal;
- `BASH_ENV` pointing at a reporting script, so non-interactive bash shells
  report the command they run;
- `ZDOTDIR` pointing at a `tw` directory whose `.zshenv` loads the user's real
  one and then reports, covering zsh (the macOS default).

These are set **for the agent only**, never system-wide, because every `bash -c`
started by `make`, npm and others would otherwise run the script.

This works for any agent with no per-agent code. Limit: commands the agent runs
through plain `sh`, or starts without a shell, are tracked through `TW_AGENT`
but without the exact command line.

### 4.5 Watch rules (opt-in)

Config entries that track matching processes whatever started them, e.g.
`track: ["scrape*.py", "nightly-*.sh"]`.

### 4.6 Optional shell hook

One line in `.zshrc` (also bash via `bash-preexec`, fish via `fish_preexec`).
It sends `{shell_pid, tty, typed line, cwd, time}` before each command and the
exit code after it, without waiting for a reply and without slowing the prompt.
It adds exit codes, the typed command line, and exact one-liner grouping.

### 4.7 Nested and special terminals

- **Merge nested terminals.** If a new terminal's top process descends from a
  task already tracked (`sudo` with its own terminal, `script`, `expect`,
  `unbuffer`, our own wrapper), it becomes part of that task, not a new one.
- **tmux / screen** panes are separate terminals and are discovered as such; the
  client program sitting in the outer terminal is ignored.
- **Incoming SSH sessions** are filtered by user account.
- **Escaped descendants** (double fork, `setsid`) are kept linked through a
  `TW_TASK=<id>` environment tag set by `tw run` / `tw agent` and, on macOS,
  through the session ID. Linux can additionally use a cgroup
  (`systemd-run --user --scope`).
- Commands started with `setsid` from a plain terminal are not tracked; we
  accept that.

---

## 5. Classification: the 3-step rule

```
for each job (on my terminals, tw run-wrapped, watch-rule matched, or agent-tagged):
    1. unwrap     sudo/env/time/uv run/npm run X → the real command
                  python foo.py → "foo.py"
    2. ignore?    interactive programs, tmux/screen/ssh clients → skip
    3. 5s rule    ended within 5s → never shown
    track it; its child commands become steps (same 3 steps applied to each)

attached afterwards; these never decide whether a job is tracked:
    kind     task | service   (name hints + port/watcher + history; can change while running)
    phase    from the resource mix, or from output under tw run
    extras   refiners (titles, output patterns), daemon adapters
```

### 5.1 Unwrap

- **Wrappers** are skipped to reach the real command: `sudo`, `env`, `time`,
  `nice`, `nohup`, `uv run`, `poetry run`, `npx`.
- **Package scripts** are resolved: `npm run dev` / `npm start` (and pnpm, yarn,
  bun) are looked up in `package.json` in the command's working folder.
- **Runners** are interpreters whose process *is* the task but whose name is
  meaningless: `python`, `node`, `java`, `bash`/`sh`, `ruby`, `perl`, `deno`,
  `bun`, `tsx`. The task is named after the script (`scrape.py`), the jar
  (`crawler.jar`) or the main class (`Crawler`).
  - `python -m pytest` → named after the module, then the rules are applied
    again to that name.
  - `python -c "…"` / `bash -c "…"` → "Python one-liner" / "bash one-liner".
  - `chmod +x` is irrelevant: a script run as `./scrape.py` appears to the OS as
    `python3 ./scrape.py`, the same as running it with `python3`.

### 5.2 Ignore

- Interactive programs: `vim`, `nano`, `less`, `man`, `htop`, `top`, REPLs
  (`python`, `node` with no script), `psql`, `claude`.
- Multiplexer and remote clients: `tmux`, `screen`, `ssh`, `mosh`.
- A terminal in raw (keystroke-by-keystroke) mode is only a **hint** toward
  "interactive"; a listening port, a file watcher, or "watch" in the name
  outweighs it (e.g. `jest --watch`).

### 5.3 The 5-second rule

Every job is observed from its start (so start time and history are accurate),
but it is only shown once it has run 5 seconds. Most commands finish before that.

### 5.4 Task or service

Decided from evidence, and allowed to change while the job runs:

- **Name hints:** `serve`, `dev`, `start`, `up`, `--watch`, `-w`, `-f`.
- **Behaviour:** it opens a listening port, or holds a file watcher (visible on
  Linux as an `inotify` handle).
- **History:** last time it ran for hours and never exited.

Example: `ng serve` may look like a task while it compiles, then become a
service when port 4200 opens. On later runs history marks it a service from the
start.

---

## 6. Titles

### 6.1 Generic title rule

`program + subcommand · project`

- **program:** the real command after unwrapping, or the script name for
  runners.
- **subcommand:** the first one or two plain words after it; if the first
  argument is a path or URL, its last part.
- **project:** the name of the git repo containing the command's working folder
  (walk up to `.git`); outside git, the folder's own name. In a monorepo, add
  the nearest package folder: `platform › web`.
- **Flags are never shown,** so tokens and passwords in arguments never appear
  in a title.
- If a script's file name is generic (`index`, `main`, `app`, `server`, `run`,
  `start`, `cli`), the parent folder is added: `dist/index.js · api`.

| Command | Title |
|---|---|
| `npm install` | `npm install · web-app` |
| `npm ci --legacy-peer-deps` | `npm ci · web-app` |
| `docker compose up -d` | `docker compose up · api` |
| `curl -H "Authorization: …" https://x.com/data.json` | `curl data.json · api` |
| `python3 scrape.py --pages 50` | `scrape.py · scraper` |

Child steps use the same rule. Their project part comes from their own working
folder, so npm's native builds show the package name (`node-gyp rebuild · bcrypt`)
with no npm-specific code.

### 6.2 Title priority

1. The user's rename (click the title in the widget, or `tw rename`),
   remembered for that command in that project.
2. A refiner (section 6.3).
3. An AI suggestion (**Future**, section 12).
4. The generic rule.

### 6.3 Refiners (format defined, none shipped in v1)

Small TOML rule files that improve what is shown for one tool. They can set the
title, phase names, step names and output patterns. They cannot change whether a
job is tracked.

```toml
[[refiner]]
match   = { program = "npm", subcommand = ["install", "i", "ci"] }
title   = "Installing Node dependencies"
phases  = { network = "Downloading packages", disk = "Unpacking into node_modules",
            children = "Building native modules" }

[[refiner]]
match   = { program = "brew", subcommand = ["install", "upgrade", "reinstall"] }
title   = "Installing {args} with Homebrew"
steps   = { curl = "Downloading {url_name}", tar = "Unpacking" }
output  = { "==> Pouring (.+)" = "Pouring {1}" }   # used only under tw run
```

---

## 7. Progress and liveness

Two separate things are shown: **progress** (how far along, always with its
confidence visible) and **liveness** (whether it is doing anything right now).

### 7.1 Progress sources, best first

| # | Source | Accuracy | Needs |
|---|---|---|---|
| 1 | Output patterns (`[12/340]`, `NN%`, refiner patterns) | Exact | `tw run` |
| 2 | Position in an open file vs. its size (`cp`, `tar`, `gzip`, `rsync`, `dd`, …) via `proc_pidfdinfo` / `/proc/<pid>/fdinfo` | Exact | Nothing |
| 3 | Steps finished vs. last runs (section 7.2) | Good | History |
| 4 | Work done vs. last runs: CPU-seconds of the whole tree including exited children, bytes written, output lines | Good | History |
| 5 | Elapsed time vs. last runs | Rough | History |
| 6 | Nothing known | — | Liveness only |

Estimates are capped at about 95% until the process exits. Once a run goes past
nearly all past runs, the bar is replaced by "slower than usual".

### 7.2 Step progress

A step is a child command of the task, after unwrapping. Each run's step list is
stored in history.

- Show the **step count** ("step 4 of 5") and a **percentage weighted by each
  step's past duration** next to it, because steps are rarely the same size.
- Repeated identical steps collapse into one step with a counter
  ("142 / ~200 compiles").
- A step not seen before makes the total "5+" instead of going over 100%.
- A step skipped this time (cache hit) is marked skipped.
- Tasks with no steps fall back to work done vs. past runs.

```
● npm install · web-app    ▓▓▓▓▓░░░░░  step 4 of 5 · ~45%    1:02 / usually 2:00
```

### 7.3 Phase from the resource mix

The current phase is inferred without knowing the tool:

| Phase | Signal |
|---|---|
| Downloading | Several TCP connections open, little disk writing |
| Writing files | Disk writes climbing, many files opened |
| Building / running sub-tasks | Child processes using CPU; named after the busiest child (`node-gyp → clang++ ×6`) |
| Computing | The process's own CPU is high |

macOS has no public per-process network byte counts; it uses open connections
and their state, plus disk bytes from `proc_pid_rusage`. Linux can also compare
total reads against disk reads.

### 7.4 Liveness states

States of child processes roll up to the task; the most serious one wins.

- **Working:** CPU, disk or network.
- **Waiting for input.** Linux: the foreground process is blocked in `read()`
  on its terminal. macOS: no CPU, plus a last output line that looks like a
  prompt (`[y/N]`, `?`, `password:`), which needs `tw run`.
- **Waiting on remote:** a connection is open and output is still arriving; not
  counted as quiet.
- **Sleeping:** an intentional sleep, such as a rate-limit back-off (clear on
  Linux, approximate on macOS).
- **Quiet → possibly hung:** no activity for longer than this command's longest
  past silence.
- **Paused:** stopped with Ctrl-Z.
- **Done** / **Failed** (exit code where known).
- **Running as root, limited detail:** for `sudo` children whose files macOS
  will not show us.

### 7.5 Visual encoding

- Solid bar: exact. Shaded or hatched bar: estimated. No bar: unknown.
- Liveness is a small sparkline or pulse that follows actual activity; when
  idle it goes flat with a counter ("quiet 47s").
- No endless spinners: they move whether or not anything is happening.

---

## 8. Interface

### 8.1 Task rows

```
● npm install · web-app      ▓▓▓▓▓▓▓░░░  1:24   building
● ng serve · dashboard       ready :4200         service
● scrape.py · scraper        ⏸ waiting for input  0:12
```

- **Colour per project** (git repo), not per run, so a colour becomes familiar.
  An 8-colour palette that works for colour-blind users, always next to a label,
  because colours will repeat.
- **Steps** are expandable. Raw process trees are simplified: wrapper chains
  are collapsed, identical siblings are grouped with a count ("cc ×14"), and the
  raw tree is available on request.
- **Services** show stages instead of a progress bar: Starting → Ready
  (listening on a port) → Rebuilding (a CPU burst after being idle) → Ready, or
  Crashed. "Ready" means accepting connections; some dev servers compile later,
  on first request.

### 8.2 Phase drop-down

Clicking a task or its phase label opens live details for that phase:

```
● npm install · web-app      writing files ▾                       0:41
  ┌───────────────────────────────────────────────────────────────┐
  │ Writing files                                                 │
  │   into   node_modules/@babel/…          ~1,800 files so far   │
  │   now    …/@babel/core/lib/index.js     12.4 MB/s to disk     │
  │ Network  2 connections open (104.16.x.x:443), mostly idle     │
  │ Process  CPU 38% · memory 210 MB · 7 threads · pid 48211      │
  │ Command  npm install            [show full command]           │
  └───────────────────────────────────────────────────────────────┘
```

| Phase | Details shown |
|---|---|
| Downloading | Open connections (remote IP:port, state), how many are active; download speed on Linux only |
| Writing files | Folder being written into, files open now, disk write speed, files touched so far |
| Building | Live child list with per-child CPU, and a compile count |
| Computing | CPU, threads, memory and whether memory is growing |
| Waiting for input | Which terminal; the prompt line under `tw run` |
| Quiet / possibly hung | Idle connections, file activity, time since the last sign of life |

- Hostnames are never looked up (that would be network access); IPs are shown,
  plus a hostname when it appears in the command itself.
- "Show full command" masks values that look secret (after `-H Authorization`,
  `--password`, `token=`).
- Data for the drop-down is collected only while it is open.

### 8.3 Other actions

- **Completion notifications** for tasks longer than a threshold, when their
  terminal is not focused: "✓ npm install · web-app — 1:58" or
  "✗ … — exit 1 after 0:34". Pass/fail needs the shell hook or `tw run`.
- **Kill the whole task:** SIGINT, then SIGTERM, then SIGKILL across the task's
  processes.
- **Rename** a task once; the name is remembered (section 6.2).

---

## 9. History

- Stored locally in SQLite: `~/Library/Application Support/tw/history.db` on
  macOS.
- Each finished run stores a match key, duration, exit result, steps with their
  durations, and work counters (CPU-seconds, bytes written).
- **Match key:** the full unwrapped command including flags, the project
  folder, the hash of the project's lockfile if any (`package-lock.json`,
  `yarn.lock`, `pnpm-lock.yaml`, `Cargo.lock`, `uv.lock`, `poetry.lock`,
  `go.sum`, `Gemfile.lock`), and cache state (e.g. whether `node_modules`
  exists). The title hides flags; the match key does not.
- **"usually 2:00"** is the median of the last ~10 clean runs with the same
  match key:
  - shown only after at least 2 earlier runs;
  - shown as a range ("1:40–2:30") when runs vary a lot;
  - falls back to looser matches (same command, any project), labelled
    "similar runs".
- **Only clean exits count.** Runs that were killed (for example by an agent's
  own timeout) are not used for estimates.
- History also stores renames and task/service classification, so a command is
  recognised from the first second of its next run.

---

## 10. Daemon adapters (built-in, v1)

Some tools are a small client that sends the work to a long-lived daemon over a
local socket. The daemon is not a descendant of the user's shell (it detached
when first started), has no terminal, and its CPU never appears in the client's
accounting. The client looks idle while the daemon is busy. Following the socket
to its peer generically is not reliable (macOS Unix-socket peers need a full
scan; root-owned daemons cannot be inspected; one daemon can serve several
clients).

A small built-in Rust module per tool, behind a common interface ("does this
apply?", "which processes do the work?", optionally "how far along?"):

| Tool | Approach |
|---|---|
| Gradle | Find the user's Java process running Gradle's daemon class. A daemon runs one build at a time, so its CPU and disk use are credited to the waiting client. |
| Docker | Ask the Docker daemon over its local socket which build or container is running and what it uses. |
| Bazel | Read the server's PID from the file Bazel keeps under its output folder. |

Adapters are code, not TOML, because they need logic (reading files, talking to
a local socket). Building them in avoids a plugin runtime and third-party code in
the service.

---

## 11. Privacy and security

- No network access, ever, by default. No hostname lookups.
- The service socket and history database are readable only by the user.
- Titles never show flags; the full command view masks likely secrets.
- AI features (section 12) are opt-in, per project.

---

## 12. Future

- **Linux backend:** `/proc`, `inotify` on `/dev/pts`, `pidfd`, subreaper,
  cgroups; richer wait reasons and network byte counts.
- **AI helper (opt-in, per project).** Uses the user's existing agent through
  its non-interactive mode; `tw` never holds an API key.
  - Asks once per command or script and caches the answer; never in the display
    path (the generic title shows until the answer arrives).
  - Sends only the script contents, `package.json` scripts and folder
    structure; never environment variables or argument values. Shows the user
    what will be sent the first time.
  - Can predict steps ("build → test → upload"), giving a step count on the
    first run; predictions that do not match what is observed are dropped.
- **Refiners** for common tools (`npm install`, `brew install`, …).
- **`tw shell`:** wrap a whole terminal session for output reading.
- IDE "Run" buttons that do not use a terminal.
- "Slower than usual" trend notes from history.
- A local query API (for example MCP) so agents can ask whether a command is
  hung or waiting for input.

---

## 13. Known failure cases

| Case | Status | Mitigation |
|---|---|---|
| Same command, very different amount of work (changed deps, wiped cache, different flags, branch switch, runs killed by agent timeouts) | Agreed | Match key includes flags, lockfile hash and cache state; clean exits only; ranges for spread-out history; "slower than usual" instead of a stuck bar |
| One-liners and loops appear as separate tasks | Agreed | Grouping rule (section 4.2); exact with the shell hook |
| Work happening elsewhere (`ssh host make`, `git push`, `kubectl rollout status`, Docker on macOS) looks hung | **Parked** | "Waiting on remote" state; daemon adapters |
| Parallel builds and worker pools (`make -j`, turbo/nx, jest/pytest workers) | **Parked** | Group and count identical children; detect worker pools and fall back to work counters |
| Programs that look like something else (`jest --watch` in raw mode, Ctrl-Z, root children) | **Parked** | Raw mode only a hint; paused state; "running as root" label |

---

## 14. Open items

- Notification threshold (how long a task must run before it notifies).
- Linux UI beyond `tw top` (tray support is inconsistent across desktops).
- Exact list of terminals that support OSC 9;4 progress.
