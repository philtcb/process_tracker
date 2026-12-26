# process_tracker — State

## Now
- The focus is finishing what `tw` does: approved, not started. It covers the steps 5-second rule (B11, `crates/tw-core/src/steps.rs:142`), title fixes, and `tw top` robustness and cost.
- Cyan step names (`crates/tw/src/top.rs:89`) and a real build with steps showing are not yet tried by hand on the owner's Mac.

## Landed
- `tw ls` lists terminal jobs by process group once 5 seconds old (`crates/tw-core/src/select.rs:10`, `:198`).
- `tw top` refreshes every second; q, Esc or Ctrl-C quits (`crates/tw/src/top.rs:12`, `:34`).
- Jobs show liveness such as working or quiet (`crates/tw-core/src/view.rs:60`).
- `tw top` shows child steps, grouped with tree lines (`crates/tw-core/src/view.rs:199`).
- Terminal names are cached, keeping refreshes cheap (`crates/tw-platform/src/macos.rs:24`).

## Next
- Finish what `tw` does, then visuals, then functional features with daemon adapters last.
