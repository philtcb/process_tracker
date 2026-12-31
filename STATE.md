# process_tracker — State

## Now
- `tw` v0.1.0 is launched, with `tw ls` and `tw top` for macOS (`crates/tw/src/main.rs:13`, `:14`).

## Landed
- v0.1.0 is released under MIT (`Cargo.toml:8`) by `.github/workflows/release.yml:31`: https://github.com/philtcb/process_tracker/releases/tag/v0.1.0
- `tw ls` lists terminal jobs, and `tw top` shows their child steps, once 5 seconds old (`crates/tw-core/src/select.rs:10`, `crates/tw-core/src/steps.rs:147`).
- `tw top` names its columns in a dim row; rows show phase, CPU sparkline and real read progress (`crates/tw-core/src/view.rs:675`, `crates/tw-core/src/activity.rs:87`, `:167`).
- Titles drop attached URL logins (`crates/tw-core/src/unwrap.rs:552`); the details panel masks command lines (`crates/tw-core/src/command.rs:10`).
- Cheap refreshes: command lines are read only near terminals (`crates/tw-platform/src/lib.rs:135`).

## Next
- Start the functional features in `DECISIONS.md` order; the likely next focus, awaiting the owner's approval, is a macOS menu-bar widget and an MCP tool for agents.
