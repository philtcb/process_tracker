//! The only crate that talks to the operating system's process APIs.

#[cfg(target_os = "macos")]
mod files;
mod kinfo;
#[cfg(target_os = "macos")]
mod macos;
mod procargs;

use std::fmt;

#[cfg(any(target_os = "macos", test))]
use std::collections::{HashMap, HashSet};
#[cfg(any(target_os = "macos", test))]
use tw_core::ProcRecord;
use tw_core::{OpenFiles, ProcDetails, Snapshot, Usage};

/// A failure to read the process list.
#[derive(Debug)]
pub struct PlatformError(pub String);

impl fmt::Display for PlatformError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for PlatformError {}

/// What one phase of a snapshot cost and how many of its reads worked.
#[derive(Clone, Copy, Debug, Default)]
pub struct PhaseStats {
    pub cpu_ns: u64,
    pub tried: u64,
    pub succeeded: u64,
}

/// The cost of each phase of one snapshot.
#[derive(Clone, Copy, Debug, Default)]
pub struct SnapshotStats {
    pub list: PhaseStats,
    pub argv: PhaseStats,
    pub cwd: PhaseStats,
    pub tty: PhaseStats,
    /// Terminal names answered from memory instead of asking the system.
    pub tty_remembered: u64,
}

/// Takes a snapshot of every process on the machine.
#[cfg(target_os = "macos")]
pub fn snapshot() -> Result<Snapshot, PlatformError> {
    macos::snapshot()
}

/// Takes a snapshot of every process on the machine.
#[cfg(not(target_os = "macos"))]
pub fn snapshot() -> Result<Snapshot, PlatformError> {
    Err(PlatformError("tw supports macOS only".into()))
}

/// Takes a snapshot with every command line and folder read, to check `snapshot` against.
#[cfg(target_os = "macos")]
pub fn snapshot_full() -> Result<Snapshot, PlatformError> {
    macos::snapshot_full()
}

/// Takes a snapshot with every command line and folder read, to check `snapshot` against.
#[cfg(not(target_os = "macos"))]
pub fn snapshot_full() -> Result<Snapshot, PlatformError> {
    Err(PlatformError("tw supports macOS only".into()))
}

/// Takes a snapshot and reports what each phase of it cost.
#[cfg(target_os = "macos")]
pub fn snapshot_with_stats() -> Result<(Snapshot, SnapshotStats), PlatformError> {
    macos::snapshot_with_stats()
}

/// Takes a snapshot and reports what each phase of it cost.
#[cfg(not(target_os = "macos"))]
pub fn snapshot_with_stats() -> Result<(Snapshot, SnapshotStats), PlatformError> {
    Err(PlatformError("tw supports macOS only".into()))
}

/// What one process has used so far; None when it cannot be read.
#[cfg(target_os = "macos")]
pub fn usage(pid: i32) -> Option<Usage> {
    macos::usage(pid)
}

/// What one process has used so far; None when it cannot be read.
#[cfg(not(target_os = "macos"))]
pub fn usage(_pid: i32) -> Option<Usage> {
    None
}

/// The files a process is reading and its TCP connections; None when it cannot be read.
#[cfg(target_os = "macos")]
pub fn open_files(pid: i32) -> Option<OpenFiles> {
    files::open_files(pid)
}

/// The files a process is reading and its TCP connections; None when it cannot be read.
#[cfg(not(target_os = "macos"))]
pub fn open_files(_pid: i32) -> Option<OpenFiles> {
    None
}

/// What the details panel shows about a process; None when it cannot be read.
#[cfg(target_os = "macos")]
pub fn details(pid: i32) -> Option<ProcDetails> {
    files::details(pid)
}

/// What the details panel shows about a process; None when it cannot be read.
#[cfg(not(target_os = "macos"))]
pub fn details(_pid: i32) -> Option<ProcDetails> {
    None
}

/// The real user ID of this process.
pub fn real_uid() -> u32 {
    // SAFETY: getuid has no preconditions and cannot fail.
    unsafe { libc::getuid() }
}

/// The effective user ID of this process.
pub fn effective_uid() -> u32 {
    // SAFETY: geteuid has no preconditions and cannot fail.
    unsafe { libc::geteuid() }
}

/// Marks processes with a terminal, their parents and everything below them.
#[cfg(any(target_os = "macos", test))]
fn near_a_terminal(procs: &[ProcRecord], has_terminal: &[bool]) -> Vec<bool> {
    let mut children: HashMap<i32, Vec<i32>> = HashMap::new();
    for p in procs {
        children.entry(p.ppid).or_default().push(p.pid);
    }
    let with_terminal = || {
        procs
            .iter()
            .zip(has_terminal)
            .filter_map(|(p, &has)| has.then_some(p))
    };
    let mut wanted: HashSet<i32> = with_terminal().map(|p| p.pid).collect();
    let mut stack: Vec<i32> = wanted.iter().copied().collect();
    while let Some(pid) = stack.pop() {
        for &child in children.get(&pid).into_iter().flatten() {
            if wanted.insert(child) {
                stack.push(child);
            }
        }
    }
    // Added after the walk down, so a parent's other children are not pulled in.
    wanted.extend(with_terminal().map(|p| p.ppid));
    procs.iter().map(|p| wanted.contains(&p.pid)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_terminal_processes_their_parents_and_descendants() {
        let proc = |pid, ppid| ProcRecord {
            pid,
            ppid,
            ..Default::default()
        };
        // Terminal app 2 runs shell 3, which runs 4; 4 has a detached child 5 and grandchild 6.
        let procs = [
            proc(1, 0),
            proc(2, 1),
            proc(3, 2),
            proc(4, 3),
            proc(5, 4),
            proc(6, 5),
            proc(7, 2),
        ];
        let has_terminal = [false, false, true, true, false, false, false];
        assert_eq!(
            near_a_terminal(&procs, &has_terminal),
            [false, true, true, true, true, true, false]
        );
    }
}
