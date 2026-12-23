#![forbid(unsafe_code)]

mod top;

use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "usage: tw ls | tw top";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [cmd] if cmd == "ls" => list(),
        [cmd] if cmd == "top" => top::run(),
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

/// Picks the jobs in the user's terminals, oldest first, with the time they were read.
pub fn current_jobs() -> Result<(Vec<tw_core::Job>, i64), tw_platform::PlatformError> {
    let snapshot = tw_platform::snapshot()?;
    let sudo_uid = std::env::var("SUDO_UID").ok();
    let user = tw_core::pick_user(
        tw_platform::effective_uid(),
        tw_platform::real_uid(),
        sudo_uid.as_deref(),
    );
    let has_git = |dir: &Path| dir.join(".git").exists();
    let jobs = tw_core::select_jobs(&snapshot, user, &has_git);
    Ok((jobs, snapshot.now_secs))
}

/// Prints the jobs running in the user's terminals.
fn list() -> ExitCode {
    let jobs = match current_jobs() {
        Ok((jobs, _)) => jobs,
        Err(e) => {
            eprintln!("tw: {e}");
            return ExitCode::from(1);
        }
    };
    if jobs.is_empty() {
        println!("No jobs running in your terminals.");
    } else {
        print!("{}", tw_core::render_jobs(&jobs));
    }
    ExitCode::SUCCESS
}
