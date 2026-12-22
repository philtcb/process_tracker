#![forbid(unsafe_code)]
//! Platform-independent rules for finding and naming the jobs in a terminal.

mod format;
mod ignore;
mod record;
mod select;
mod title;
mod unwrap;
mod view;

pub use format::{format_elapsed, render_jobs};
pub use ignore::{is_ignored, is_tw_top};
pub use record::{ProcRecord, Snapshot, Tty, NODEV};
pub use select::{pick_user, select_jobs, Job};
pub use title::{project_name, subcommand, title};
pub use unwrap::{is_interactive_shell, program_name, unwrap, Command};
pub use view::top_lines;
