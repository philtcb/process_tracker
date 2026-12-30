# How `tw ls`, `tw top` and liveness work

## TL;DR

**Liveness (working / quiet / paused) has passed its tests on a GitHub Mac; the automated tests stop jobs with a signal, not a real Ctrl-Z from a shell.** Everything below comes from reading the code.

`tw` takes a photo of every process on your Mac, groups the ones in your terminals into jobs, throws out the ones that aren't real work and gives the rest readable names. `tw ls` prints that once. `tw top` retakes it about every second and compares it with the last one to see who's still moving.

All paths are under `crates/`.

## 1. Reading the process list

This is the team photo: everyone on the court at one moment.

- One system call (`sysctl`) returns every process (`tw-platform/src/macos.rs:54-96`). The list can grow while it's being read, so `tw` leaves spare room and makes up to 5 attempts (`macos.rs:72`, `:89-95`).
- Zombies (finished processes not yet cleaned up) are skipped (`macos.rs:45-47`).
- Each record holds the process ID, parent, user, process group, which group is in the terminal's foreground, terminal, start time, short name, and whether it's stopped (`macos.rs:129-141`).
- The full command line and working folder are asked for one process at a time, and only for processes on a terminal, their parents and everything below them (`tw-platform/src/lib.rs:109`). Other processes keep just their short name, which keeps each refresh cheap. If the system refuses, they're left empty (`macos.rs:321-365`). The command-line reply is one blob, which gets cut into separate arguments, leaving out environment variables (`tw-platform/src/procargs.rs:6-21`).
- The Rust `libc` library lacks the layout of Apple's process record, so `tw` carries its own copy, with a compile-time size check (`tw-platform/src/kinfo.rs:123-134`).

## 2. Finding jobs

A "process group" is the squad the shell puts together for one command line. `npm install` and everything it starts usually play on one team.

- Only your processes and whatever they started are kept (`tw-core/src/select.rs:190-195`). Under `sudo`, "you" means the person who ran `sudo` (`select.rs:46-52`).
- Processes with a terminal are grouped by terminal and process group (`select.rs:197-203`).
- The captain is the process whose ID matches the group ID. If it has left, the oldest member takes over (`select.rs:207-212`).
- A shell sitting at a prompt isn't a job (`select.rs:214-222`). A shell running a script or `-c` command is (`tw-core/src/unwrap.rs:31-38`).
- Shell startup helpers are dropped: not in the foreground, parent is a shell, and started within 1 second of it. A job you stopped with Ctrl-Z is never dropped this way (`select.rs:224-233`).
- A group started by another job's process is folded into that job, so you see the build and not every compiler under it (`select.rs:264-280`).
- A job's full roster is its group plus all descendants, including ones with no terminal, minus anything belonging to another listed job (`select.rs:150-180`, `:306-313`).
- Jobs are listed oldest first (`select.rs:314`).

## 3. Unwrapping the real command

Wrappers are the warm-up layers. Peel them off to see who's actually playing.

- `sudo`, `env`, `time`, `nice`, `nohup`, `npx`, `uv run` and `poetry run` are removed along with their own flags (`unwrap.rs:45-139`).
- For interpreters, the script matters more than the interpreter. Python, Node, Ruby, Perl, bash/sh/zsh, tsx, deno, bun and Java are each handled (`unwrap.rs:340-390`).
- `python -m pytest` becomes `pytest` (`unwrap.rs:353`).
- Inline code (`python -c ...`) is labelled "Python one-liner" (`unwrap.rs:352`, `:358`).
- An interpreter with nothing to run is a prompt waiting for you to type, so it's not a job (`unwrap.rs:355`).
- If the captain's command line can't be read (possible with `sudo`), `tw` looks at its earliest descendant with a different name (`select.rs:126-148`).

## 4. Ignore rules

Some things are running but aren't a workout, like sitting on the bench scrolling your phone.

- Editors, pagers, `top`, database prompts, `ssh`, `tmux`, `claude` and similar are never jobs, nor is anything starting with `gitstatusd` (`tw-core/src/ignore.rs:2-33`).
- The check uses the unwrapped name, so the real program is what gets judged (`select.rs:235-245`).
- If any process in a group is an editor or pager, the whole group is dropped. That's why `git commit` with `vim` open doesn't show (`select.rs:247-256`).
- `tw top` hides itself (`ignore.rs:51-53`).

## 5. Titles

The goal is a name you'd say out loud: `npm install · web-app`.

- A program gets up to two meaningful words after it. Flags are skipped, and paths and web addresses shrink to their last part (`tw-core/src/title.rs:39-74`).
- A script shows its file name. Vague names such as `index`, `main` or `server` get the folder too: `dist/index.js` (`title.rs:5-6`, `:84-92`).
- The project is the nearest folder upward containing `.git`, otherwise the current folder (`title.rs:102-106`). If the job's folder can't be read, its parent's is used (`select.rs:281-286`).

## 6. The 5-second rule

No stats for a player who was on court for two seconds.

Steps under a job wait the same 5 seconds before they show.

A job is listed once the current time minus its captain's start time is at least 5 (`select.rs:9-10`, `:276-280`). Both times are whole seconds (`macos.rs:29-31`, `:136`), so the real cutoff lands somewhere between about 4 and 6 seconds.

## 7. `tw ls` and the live refresh loop

`tw ls` is one photo: read, pick jobs, print title, elapsed time and terminal (`tw/src/main.rs:22-51`, `tw-core/src/format.rs:23-43`).

`tw top` is the same photo on repeat, like a metronome at roughly 60 BPM.

- Each tick reads the processes, picks jobs and updates liveness. The next tick is set 1 second after that work finishes (`tw/src/top.rs:12`, `:65-78`).
- Between ticks it waits for input. A key press or other terminal event wakes it and it redraws. Arrow keys pick a job, `space` folds its steps, `t` shows its raw process tree and `enter` opens its details panel; `q`, Esc or Ctrl-C quits (`tw/src/top.rs`).
- If a read fails, the error goes in the header and the rows are cleared until the next good read (`top.rs:120-122`, `tw-core/src/view.rs:365-368`).
- Narrow windows drop the sparkline first, then the progress bar, then the phase, and only then shorten the title. Rows that don't fit the height are left off, and the list scrolls to keep a picked job on screen (`tw-core/src/view.rs`).

## 8. Working, quiet or paused

Think of a gym buddy glancing over every second: did your rep count move since the last look?

**What gets measured.** For every process in the job, `tw` reads total CPU time, including finished child processes it has collected, and total bytes written to disk (`macos.rs:226`). CPU time arrives in Apple's internal clock units and is converted to nanoseconds (`macos.rs:183-188`).

**Working** means that since the last tick the job wrote any bytes to disk, or used CPU worth at least 1% of the elapsed time, about 10 ms per second (`tw-core/src/tracker.rs:6-7`, `:78-107`). A process that started since the last tick counts in full. When a helper exits, macOS adds the CPU it used to its parent in one go; `tw` subtracts what it last saw the helper use, so an idle job doesn't look busy (`tracker.rs:63`, `:81`).

**Quiet** means it did neither. The counter runs from the last time it worked, or from when `tw top` first saw it (`tracker.rs:143-161`).

**Paused** means at least one of the job's process groups has every process stopped, as with Ctrl-Z (`tracker.rs:52-60`). It beats the other states (`tracker.rs:150-151`).

**A dash** means nothing could be read, or this is the first look and there's nothing to compare with, or some processes couldn't be read and the rest did nothing (`tracker.rs:152-165`, `view.rs:65`).

`tw` remembers each job by terminal and process group. If the captain's process ID now has a different start time, it's a new player in an old jersey and the history resets (`tracker.rs:123-133`). Jobs that disappear are forgotten (`tracker.rs:120`). `tw ls` shows no liveness.

## Known limits

- **Liveness is tested on a Mac only through automated tests.** They stop a job with a stop signal, not a real Ctrl-Z from a shell, so that path is unconfirmed.
- **Quiet does not mean stuck.** A job waiting on the network or a server can be perfectly healthy and use almost nothing.
- **Partly unreadable jobs may show a dash.** Processes that can't be read are left out of the total, so `tw` can't tell whether an otherwise idle job is quiet (`tracker.rs:156-158`).
- **A false "working" can still flash for a second** when a helper and its own child exit together (as when `make`'s `sh` runs `cc`), or when a parent collects a finished child more than two ticks late (`tracker.rs:63`).
- **Quiet time includes pauses.** After `fg`, an idle job's counter covers the time it was stopped (`tracker.rs:146-149`).
- **Titles can lose a word.** A flag without `=` is assumed to take the next word as its value, so `npm --silent install` drops "install" (`title.rs:47-52`).
- **Python's name is matched case-sensitively** (`unwrap.rs:335-338`). If a Mac install reports itself as `Python`, its script won't be unwrapped. Unverified which installs do this.
- **The ignore list is fixed in the code** (`ignore.rs:2-37`).
- **macOS only.** Elsewhere both commands report an error (`tw-platform/src/lib.rs:30-34`).
