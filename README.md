# process_tracker (`tw`)

A small developer tool that shows the long-running commands in your terminals
(`npm install`, builds, test suites, scripts): what each one is, how long it has
run, and whether it is doing anything right now.

**macOS only for now.** On other systems `tw` stops with `tw: tw supports macOS only`.
The agreed design is [`docs/DESIGN.md`](docs/DESIGN.md); a plain-English tour of
the code is [`docs/how-it-works.md`](docs/how-it-works.md).

## What works today

| Command | What it does |
|---|---|
| `tw ls` | Prints every job in your terminals that is at least 5 seconds old: title (`npm install · web-app`), elapsed time and terminal |
| `tw top` | The same list, full screen and updated every second. Quit with `q`, `Esc` or `Ctrl-C` |

In `tw top`:

- **Column names:** a dim row under the title line names `CPU (10 s)`, `state`, `phase` and `progress`.
- **Each job** shows `working` (green), `quiet 47s` (dim), `paused` (yellow, stopped
  with Ctrl-Z) or `—` when it can't be measured, after a 10-second CPU sparkline:
  one cell per second, filling from left to right over a dim `░` background like the
  progress bar, from `▂` for a little CPU up to `█` for one full CPU core (a second
  with no CPU stays `░`). Once all 10 cells are filled, the newest, rightmost cell
  blinks, so an idle job still reads as alive. Each job title has its own colour.
- **Phase:** while working, what kind of work it is: `building clang ×6`,
  `downloading`, `writing files` or `computing`.
- **Progress bar:** a job reading through a file of 1 MB or more (`cp`, `gzip`,
  `tar`, `dd`) shows `▓▓▓▓░░░░░░ 42%`. Nothing is guessed: other jobs show an empty
  `░░░░░░░░░░`, and so does `rsync`, because it doesn't move its read position.
- **Under each job** are its steps, the commands it is running, joined by tree
  lines. Each step has a `▸ RUNNING` or `✓ DONE` badge and its duration. Identical
  steps are grouped (`c++ ×6`), and finished steps stay listed while `tw top` is open.
  Steps show once they are 5 seconds old.

Keys in `tw top`:

| Key | What it does |
|---|---|
| `↑` `↓` (or `k` `j`) | Pick a job |
| `space` | Fold or unfold the picked job's steps |
| `t` | Switch the picked job between its steps and its raw process tree (names and pids) |
| `enter` | Open or close a details panel: CPU, memory, threads, a masked command line, and what its phase is doing (folder being written, connections, busy children) |
| `q`, `Esc`, `Ctrl-C` | Quit |

**Never listed:** editors, pagers, shells and other interactive programs (`vim`,
`less`, `top`, `python3` at its prompt, `tmux`, `ssh`), and `tw` itself.
**Titles never show flags,** the word after a flag, logins in web addresses, or
one-liner code, which keeps most passwords and tokens off the screen. The details
panel's command line hides every flag value as `•••`. A secret typed as a plain
word (`redis-cli AUTH secret`, `vault login secret`) or as the last part of a web
address (a Slack webhook) can still show; see `BACKLOG.md`.

## Download

Each release has one program that runs on both Apple silicon and Intel Macs
(macOS only). In Terminal:

```sh
curl -LO https://github.com/philtcb/process_tracker/releases/latest/download/tw-v0.1.0-macos-universal.tar.gz
tar -xzf tw-v0.1.0-macos-universal.tar.gz
sudo mv tw-v0.1.0-macos-universal/tw /usr/local/bin/
tw top
```

The program isn't signed by Apple. Downloading it with `curl` as above avoids the
"can't be opened" warning; if you downloaded it in a browser instead, run
`xattr -d com.apple.quarantine tw` on it once.

To build it yourself instead, follow the next section.

## Build and run

Everything below runs in Terminal on your Mac.

**1. Get the code**

```sh
git clone https://github.com/philtcb/process_tracker.git
cd process_tracker
```

Already have a clone? Run `git checkout main && git pull` instead.

**2. Install or update Rust**

If `cargo --version` doesn't work, install Rust:

```sh
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

If you already have it, run `rustup update`. CI uses the latest Rust, and older
versions may fail the lint check.

**3. Build**

```sh
cargo build --release
```

The program is `./target/release/tw`. To type plain `tw` from any folder, run
this once, and again after each update:

```sh
cargo install --path crates/tw
```

**4. Try it**

Use two terminal tabs: start a command in tab A, then run `tw top` (or `tw ls`)
in tab B.

| In tab A | Expected in tab B |
|---|---|
| `sleep 120` | `sleep 120 · <folder>` appears about 5 s after it starts; gone within about 2 s of Ctrl-C |
| `npm install` or `cargo build` in a project | `npm install · <repo name>`, with its steps listed under it in `tw top` |
| `python3 some_script.py` | `some_script.py · <folder>`, not `python3` |
| `yes > /dev/null` | `working` |
| `sleep 300` | `—` on the first tick, then `quiet 1s`, `quiet 2s`, … |
| Ctrl-Z on a running job, then `fg` | `paused` within 2 s, then back to `working` |
| `sudo sleep 60` | plain `tw ls` shows `sudo sleep`; `sudo tw ls` shows `sleep 60` |
| `vim`, `less file`, `top` | not listed |

macOS lets only root read the arguments of a `sudo` command, which is why plain
`tw ls` can show only `sudo <program>`.

## Tests

These are the same checks GitHub runs, including the Mac-only tests that read
real processes:

```sh
cargo test --workspace
cargo test --release -p tw-platform --test cpu -- --nocapture
cargo clippy --workspace -- -D warnings
cargo fmt --check
```

- **Expect** every result to say `ok`. The CPU test prints
  `average CPU per refresh cycle: …ms`. On your own Mac it must be under 10 ms
  (1% of one core).
- **On GitHub's shared Macs** the same test only warns at 10 ms and fails at
  20 ms, because those machines vary up to about 3×.
- **While the tests run**, they briefly start a few hidden terminals running
  `sleep` and a busy loop, then kill them. Your fan may spin for a few seconds.

## Project layout

| Folder | What it holds |
|---|---|
| `crates/tw-core` | The rules: which processes are jobs, titles, steps, liveness, screen layout. No OS calls |
| `crates/tw-platform` | The only code that reads processes from macOS (`sysctl`, `libproc`) |
| `crates/tw` | The `tw` program itself: `tw ls` and `tw top` |
| `docs/` | The design and the plain-English guide |
| `STATE.md`, `BACKLOG.md`, `DECISIONS.md` | Where the project stands, open work, and why things are the way they are |

`tw` never uses the network.

## License

MIT. See [`LICENSE`](LICENSE).
