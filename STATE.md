# process_tracker — State

## Now
- The current `tw ls` and `tw top` are being launched (`crates/tw/src/main.rs:13`, `:14`).

## Landed
- `tw ls` lists terminal jobs, and `tw top` shows their child steps, once 5 seconds old (`crates/tw-core/src/select.rs:10`, `crates/tw-core/src/steps.rs:147`).
- Titles hide one-liner code, flag values and attached URL logins (`crates/tw-core/src/unwrap.rs:32`, `:552`); `tw top` refuses a non-terminal (`crates/tw/src/top.rs:161`).
- Each job title has its own colour (`crates/tw/src/top.rs:37`); rows show phase, CPU sparkline and real read progress (`crates/tw-core/src/activity.rs:87`, `:167`, `crates/tw-core/src/view.rs:662`).
- `tw top` picks, folds and shows a raw tree (`crates/tw/src/top.rs:92`); its details panel masks command lines (`crates/tw-core/src/command.rs:10`).
- Cheap refreshes: command lines are read only near terminals (`crates/tw-platform/src/lib.rs:135`).

## Next
- Launch the current tool today; then functional features in `DECISIONS.md` order; title-secret items stay in `BACKLOG.md` (B21, B24–B27).
