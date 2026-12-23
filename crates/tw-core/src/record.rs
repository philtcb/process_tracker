use std::path::PathBuf;

/// Device number the kernel reports for "no controlling terminal".
pub const NODEV: i32 = -1;

/// A controlling terminal: device number and name such as `ttys003`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tty {
    pub dev: i32,
    pub name: String,
}

/// Everything `tw` knows about one process at scan time.
#[derive(Clone, Debug, Default)]
pub struct ProcRecord {
    pub pid: i32,
    pub ppid: i32,
    pub uid: u32,
    pub pgid: i32,
    pub tpgid: i32,
    pub tty: Option<Tty>,
    pub start_secs: i64,
    pub argv: Vec<String>,
    pub comm: String,
    pub cwd: Option<PathBuf>,
    /// Suspended by a stop signal such as Ctrl-Z.
    pub stopped: bool,
}

/// Every process on the machine plus the time the scan was taken.
#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub procs: Vec<ProcRecord>,
    pub now_secs: i64,
}
