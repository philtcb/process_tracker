#![forbid(unsafe_code)]
//! Platform-independent rules for finding and naming the jobs in a terminal.

mod activity;
mod command;
mod format;
mod ignore;
mod panel;
mod record;
mod select;
mod steps;
mod title;
mod tracker;
mod unwrap;
mod view;

pub use activity::{Activity, ActivityTracker, Phase};
pub use format::{format_duration, format_elapsed, format_quiet, render_jobs};
pub use ignore::{is_ignored, is_tw_top};
pub use panel::{Panel, PanelBody, PanelTracker};
pub use record::{OpenFile, OpenFiles, ProcDetails, ProcRecord, Snapshot, TcpPeer, Tty, NODEV};
pub use select::{pick_user, select_jobs, Job, JobKey, Member};
pub use steps::{build_steps, process_tree, Finished, JobSteps, Step, StepTracker, TreeProcess};
pub use title::{project_name, subcommand, title};
pub use tracker::{Liveness, Tracker, Usage};
pub use unwrap::{is_interactive_shell, program_name, unwrap, Command};
pub use view::{top_lines, ColumnWidths, Segment, Shown, Style, StyledLine, TopView};
