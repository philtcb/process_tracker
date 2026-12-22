#![cfg(target_os = "macos")]

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

#[test]
fn snapshot_contains_this_process() {
    let snap = tw_platform::snapshot().expect("snapshot");
    let me = snap
        .procs
        .iter()
        .find(|p| p.pid == std::process::id() as i32)
        .expect("own process listed");
    assert_eq!(me.ppid as u32, std::os::unix::process::parent_id());
    assert_eq!(me.uid, tw_platform::real_uid());
    let argv: Vec<String> = std::env::args().collect();
    assert_eq!(me.argv, argv);
    let cwd = std::env::current_dir().unwrap().canonicalize().unwrap();
    assert_eq!(me.cwd.as_ref().unwrap().canonicalize().unwrap(), cwd);
    assert!(me.start_secs <= snap.now_secs + 1 && me.start_secs >= snap.now_secs - 60);
}

fn has_ancestor(procs: &[tw_core::ProcRecord], pid: i32, ancestor: i32) -> bool {
    let mut cur = pid;
    for _ in 0..64 {
        match procs.iter().find(|p| p.pid == cur) {
            Some(p) if p.ppid == ancestor => return true,
            Some(p) => cur = p.ppid,
            None => return false,
        }
    }
    false
}

#[test]
fn sleep_in_a_terminal_is_listed() {
    let mut child = Command::new("script")
        .args(["-q", "/dev/null", "sleep", "30"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn script");
    std::thread::sleep(Duration::from_secs(6));
    let mut snap = tw_platform::snapshot().expect("snapshot");
    // Detach the sleep from this test's own terminal job so the result does not depend on where tests run.
    let script_pid = child.id() as i32;
    let sleep_pid = snap
        .procs
        .iter()
        .find(|p| p.comm == "sleep" && has_ancestor(&snap.procs, p.pid, script_pid))
        .map(|p| p.pid);
    if let Some(pid) = sleep_pid {
        for p in snap.procs.iter_mut().filter(|p| p.pid == pid) {
            p.ppid = 1;
        }
    }
    let jobs = tw_core::select_jobs(&snap, tw_platform::real_uid(), &|d: &Path| {
        d.join(".git").exists()
    });
    let _ = child.kill();
    let _ = child.wait();
    let job = jobs
        .iter()
        .find(|j| j.title.starts_with("sleep"))
        .unwrap_or_else(|| panic!("no sleep job in {jobs:?}"));
    assert!(job.tty.starts_with("ttys"));
}
