//! The only crate that talks to the operating system's process APIs.

mod kinfo;
#[cfg(target_os = "macos")]
mod macos;
mod procargs;

use std::fmt;

use tw_core::{Snapshot, Usage};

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
