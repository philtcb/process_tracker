#![forbid(unsafe_code)]

use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "usage: tw ls";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [cmd] if cmd == "ls" => list(),
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

/// Prints the jobs running in the user's terminals.
fn list() -> ExitCode {
    let snapshot = match tw_platform::snapshot() {
        Ok(s) => s,
        Err(e) => {
            eprintln!("tw: {e}");
            return ExitCode::from(1);
        }
    };
    let sudo_uid = std::env::var("SUDO_UID").ok();
    let user = tw_core::pick_user(
        tw_platform::effective_uid(),
        tw_platform::real_uid(),
        sudo_uid.as_deref(),
    );
    let has_git = |dir: &Path| dir.join(".git").exists();
    let jobs = tw_core::select_jobs(&snapshot, user, &has_git);
    if jobs.is_empty() {
        println!("No jobs running in your terminals.");
    } else {
        print!("{}", tw_core::render_jobs(&jobs));
    }
    ExitCode::SUCCESS
}
