#![forbid(unsafe_code)]
//! Platform-independent rules for finding and naming the jobs in a terminal.

mod format;
mod ignore;
mod record;
mod select;
mod title;
mod tracker;
mod unwrap;
mod view;

pub use format::{format_elapsed, format_quiet, render_jobs};
pub use ignore::{is_ignored, is_tw_top};
pub use record::{ProcRecord, Snapshot, Tty, NODEV};
pub use select::{pick_user, select_jobs, Job, JobKey, Member};
pub use title::{project_name, subcommand, title};
pub use tracker::{Liveness, Tracker, Usage};
pub use unwrap::{is_interactive_shell, program_name, unwrap, Command};
pub use view::top_lines;
