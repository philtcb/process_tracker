#![cfg(target_os = "macos")]

use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use tw_core::{Job, Liveness, Tracker};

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

/// A command running in its own terminal, killed when dropped.
struct InTerminal {
    script: Child,
    pid: i32,
}

impl InTerminal {
    fn start(command: &[&str]) -> Self {
        let script = Command::new("script")
            .args(["-q", "/dev/null"])
            .args(command)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn script");
        let script_pid = script.id() as i32;
        let mut started = InTerminal { script, pid: 0 };
        for _ in 0..50 {
            std::thread::sleep(Duration::from_millis(100));
            let snap = tw_platform::snapshot().expect("snapshot");
            if let Some(p) = snap.procs.iter().find(|p| p.ppid == script_pid) {
                started.pid = p.pid;
                return started;
            }
        }
        panic!("{command:?} did not start");
    }

    fn signal(&self, signal: libc::c_int) {
        // SAFETY: kill has no memory preconditions.
        assert_eq!(unsafe { libc::kill(self.pid, signal) }, 0);
    }
}

impl Drop for InTerminal {
    fn drop(&mut self) {
        if self.pid > 0 {
            // SAFETY: kill has no memory preconditions.
            unsafe { libc::kill(self.pid, libc::SIGKILL) };
        }
        let _ = self.script.kill();
        let _ = self.script.wait();
    }
}

/// Scans once and returns the liveness of the jobs led by the given pids.
fn tick(tracker: &mut Tracker, start: Instant, pids: [i32; 2]) -> [Liveness; 2] {
    let mut snap = tw_platform::snapshot().expect("snapshot");
    for p in snap.procs.iter_mut().filter(|p| pids.contains(&p.pid)) {
        p.ppid = 1;
    }
    let jobs: Vec<Job> = tw_core::select_jobs(&snap, tw_platform::real_uid(), &|d: &Path| {
        d.join(".git").exists()
    });
    let liveness = tracker.tick(start.elapsed(), snap.now_secs, &jobs, tw_platform::usage);
    pids.map(|pid| {
        let i = jobs
            .iter()
            .position(|j| j.pid == pid)
            .unwrap_or_else(|| panic!("no job {pid} in {jobs:?}"));
        liveness[i]
    })
}

#[test]
fn busy_quiet_and_paused_jobs_are_told_apart() {
    let busy = InTerminal::start(&["sh", "-c", "while :; do :; done"]);
    let idle = InTerminal::start(&["sleep", "60"]);
    let pids = [busy.pid, idle.pid];
    std::thread::sleep(Duration::from_secs(6));
    let start = Instant::now();
    let mut tracker = Tracker::default();
    let second = Duration::from_secs(1);

    tick(&mut tracker, start, pids);
    std::thread::sleep(second);
    let [b, i] = tick(&mut tracker, start, pids);
    assert_eq!(b, Liveness::Working);
    assert!(matches!(i, Liveness::Quiet(_)), "{i:?}");

    busy.signal(libc::SIGSTOP);
    std::thread::sleep(second);
    assert_eq!(tick(&mut tracker, start, pids)[0], Liveness::Paused);

    busy.signal(libc::SIGCONT);
    std::thread::sleep(second);
    assert_eq!(tick(&mut tracker, start, pids)[0], Liveness::Working);
}
