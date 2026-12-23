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
