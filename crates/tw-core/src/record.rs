use std::net::SocketAddr;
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

/// A regular file a process has open for reading only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpenFile {
    pub fd: i32,
    /// Together with `inode`, says which file this is.
    pub device: u32,
    pub inode: u64,
    pub position: u64,
    pub size: u64,
}

/// What one process has open right now.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OpenFiles {
    pub reading: Vec<OpenFile>,
    /// TCP connections in the established state.
    pub tcp_connections: usize,
}

/// One TCP connection of a process.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TcpPeer {
    /// Tells one socket from another when processes share it.
    pub socket: u64,
    /// The other end of the connection.
    pub address: SocketAddr,
    pub state: &'static str,
}

/// What only the details panel needs to know about one process.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProcDetails {
    /// Resident memory in bytes.
    pub memory: u64,
    pub threads: u32,
    /// Regular files open for writing.
    pub writing: Vec<PathBuf>,
    pub peers: Vec<TcpPeer>,
}

/// Every process on the machine plus the time the scan was taken.
#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub procs: Vec<ProcRecord>,
    pub now_secs: i64,
}
