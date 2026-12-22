use std::process::{Child, Command, Stdio};
use std::time::Duration;

/// A command running in its own terminal, killed when dropped.
pub struct InTerminal {
    script: Child,
    pub pid: i32,
}

impl InTerminal {
    pub fn start(command: &[&str]) -> Self {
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
}

impl Drop for InTerminal {
    fn drop(&mut self) {
        if self.pid > 0 {
            // The command leads its own process group, so this also ends its children.
            // SAFETY: kill has no memory preconditions.
            unsafe { libc::kill(-self.pid, libc::SIGKILL) };
        }
        let _ = self.script.kill();
        let _ = self.script.wait();
    }
}

/// Detaches processes from the test's own terminal job, so they are listed as jobs.
pub fn reparent(snap: &mut tw_core::Snapshot, pids: &[i32]) {
    for p in snap.procs.iter_mut().filter(|p| pids.contains(&p.pid)) {
        p.ppid = 1;
    }
}
