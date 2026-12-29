//! macOS process reader built on `sysctl` and `proc_pidinfo`.

use std::collections::{HashMap, HashSet};
use std::ffi::{CStr, OsStr};
use std::mem::{size_of, zeroed};
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;
use std::ptr;
use std::sync::{LazyLock, Mutex, OnceLock, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use tw_core::{ProcRecord, Snapshot, Tty, Usage, NODEV};

use crate::kinfo::{kinfo_proc, KINFO_PROC_SIZE};
use crate::procargs::parse_procargs2;
use crate::{near_a_terminal, PlatformError, SnapshotStats};

/// `p_stat` value of a zombie process.
const SZOMB: i8 = 5;
/// `p_stat` value of a stopped process.
const SSTOP: i8 = 4;

/// Terminal names already looked up, by device number.
static TTY_NAMES: LazyLock<Mutex<HashMap<i32, String>>> = LazyLock::new(Default::default);

fn err(msg: &str) -> PlatformError {
    let os = std::io::Error::last_os_error();
    PlatformError(format!("{msg}: {os}"))
}

/// Reads every process with one `sysctl` call, then fills in argv, cwd and terminal names.
pub fn snapshot() -> Result<Snapshot, PlatformError> {
    snapshot_with_stats().map(|(snapshot, _)| snapshot)
}

/// Takes a snapshot that reads argv and cwd for every process, not only those near a terminal.
pub fn snapshot_full() -> Result<Snapshot, PlatformError> {
    read_snapshot(true).map(|(snapshot, _)| snapshot)
}

/// Takes a snapshot one phase at a time, measuring what each phase costs.
pub fn snapshot_with_stats() -> Result<(Snapshot, SnapshotStats), PlatformError> {
    read_snapshot(false)
}

/// Builds a snapshot, reading argv and cwd for all processes or only those near a terminal.
fn read_snapshot(read_all: bool) -> Result<(Snapshot, SnapshotStats), PlatformError> {
    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let mut stats = SnapshotStats::default();
    let start = thread_cpu_ns();

    let raw = read_kinfo_bytes()?;
    if raw.len() % KINFO_PROC_SIZE != 0 {
        return Err(PlatformError(format!(
            "process list size {} is not a multiple of {KINFO_PROC_SIZE}",
            raw.len()
        )));
    }
    let mut procs = Vec::with_capacity(raw.len() / KINFO_PROC_SIZE);
    let mut devs = Vec::with_capacity(raw.len() / KINFO_PROC_SIZE);
    let (chunks, _) = raw.as_chunks::<KINFO_PROC_SIZE>();
    for chunk in chunks {
        // SAFETY: chunk is exactly size_of::<kinfo_proc>() bytes and the type is plain data.
        let kp: kinfo_proc = unsafe { ptr::read_unaligned(chunk.as_ptr().cast()) };
        if kp.kp_proc.p_stat == SZOMB {
            continue;
        }
        procs.push(record_from(&kp));
        devs.push(kp.kp_eproc.e_tdev);
    }
    stats.list.tried = 1;
    stats.list.succeeded = 1;
    let listed = thread_cpu_ns();

    let wanted = if read_all {
        vec![true; procs.len()]
    } else {
        let has_terminal: Vec<bool> = devs.iter().map(|&dev| dev != NODEV).collect();
        near_a_terminal(&procs, &has_terminal)
    };
    let mut args_buf = vec![0u8; arg_max()];
    for (p, _) in procs.iter_mut().zip(&wanted).filter(|(_, &w)| w) {
        p.argv = read_argv(p.pid, &mut args_buf);
        stats.argv.tried += 1;
        stats.argv.succeeded += u64::from(!p.argv.is_empty());
    }
    let argv_done = thread_cpu_ns();

    for (p, _) in procs.iter_mut().zip(&wanted).filter(|(_, &w)| w) {
        p.cwd = read_cwd(p.pid);
        stats.cwd.tried += 1;
        stats.cwd.succeeded += u64::from(p.cwd.is_some());
    }
    let cwd_done = thread_cpu_ns();

    let mut names = TTY_NAMES.lock().unwrap_or_else(PoisonError::into_inner);
    // Terminals that could not be named, so each is asked about only once per snapshot.
    let mut unnamed = HashSet::new();
    for (p, &dev) in procs.iter_mut().zip(&devs) {
        let found = tty_for(dev, &mut names, &mut unnamed);
        if let Some((tty, remembered)) = &found {
            stats.tty.tried += 1;
            stats.tty.succeeded += u64::from(!tty.name.starts_with("tty?"));
            stats.tty_remembered += u64::from(*remembered);
        }
        p.tty = found.map(|(tty, _)| tty);
    }
    drop(names);
    let ttys_done = thread_cpu_ns();

    stats.list.cpu_ns = listed.saturating_sub(start);
    stats.argv.cpu_ns = argv_done.saturating_sub(listed);
    stats.cwd.cpu_ns = cwd_done.saturating_sub(argv_done);
    stats.tty.cpu_ns = ttys_done.saturating_sub(cwd_done);
    Ok((Snapshot { procs, now_secs }, stats))
}

/// CPU time used so far by the calling thread, or zero if the clock cannot be read.
fn thread_cpu_ns() -> u64 {
    let mut ts = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: ts is a valid output struct.
    let rc = unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut ts) };
    if rc != 0 {
        return 0;
    }
    ts.tv_sec as u64 * 1_000_000_000 + ts.tv_nsec as u64
}

/// Returns the raw `KERN_PROC_ALL` buffer, retrying while the list grows.
fn read_kinfo_bytes() -> Result<Vec<u8>, PlatformError> {
    let mut mib = [libc::CTL_KERN, libc::KERN_PROC, libc::KERN_PROC_ALL, 0];
    for _ in 0..5 {
        let mut size: usize = 0;
        // SAFETY: mib is valid for 4 ints; a null buffer asks for the needed size.
        let rc = unsafe {
            libc::sysctl(
                mib.as_mut_ptr(),
                3,
                ptr::null_mut(),
                &mut size,
                ptr::null_mut(),
                0,
            )
        };
        if rc != 0 {
            return Err(err("sysctl(KERN_PROC_ALL) size query failed"));
        }
        size += size / 4 + KINFO_PROC_SIZE * 8;
        let mut buf = vec![0u8; size];
        // SAFETY: buf is valid for `size` bytes.
        let rc = unsafe {
            libc::sysctl(
                mib.as_mut_ptr(),
                3,
                buf.as_mut_ptr().cast(),
                &mut size,
                ptr::null_mut(),
                0,
            )
        };
        if rc == 0 {
            buf.truncate(size);
            return Ok(buf);
        }
        if std::io::Error::last_os_error().raw_os_error() != Some(libc::ENOMEM) {
            return Err(err("sysctl(KERN_PROC_ALL) failed"));
        }
    }
    Err(PlatformError(
        "process list kept growing during scan".into(),
    ))
}

/// The largest argv+env buffer the kernel returns for one process.
fn arg_max() -> usize {
    let mut mib = [libc::CTL_KERN, libc::KERN_ARGMAX];
    let mut value: libc::c_int = 0;
    let mut size = size_of::<libc::c_int>();
    // SAFETY: value and size describe a valid int-sized output buffer.
    let rc = unsafe {
        libc::sysctl(
            mib.as_mut_ptr(),
            2,
            (&mut value as *mut libc::c_int).cast(),
            &mut size,
            ptr::null_mut(),
            0,
        )
    };
    if rc == 0 && value > 0 {
        value as usize
    } else {
        256 * 1024
    }
}

/// Copies what the process list itself says; argv, cwd and terminal are filled in later.
fn record_from(kp: &kinfo_proc) -> ProcRecord {
    let pid = kp.kp_proc.p_pid;
    let comm_bytes = &kp.kp_proc.p_comm;
    let comm_len = comm_bytes
        .iter()
        .position(|&b| b == 0)
        .unwrap_or(comm_bytes.len());
    ProcRecord {
        pid,
        ppid: kp.kp_eproc.e_ppid,
        uid: kp.kp_eproc.e_pcred.p_ruid,
        pgid: kp.kp_eproc.e_pgid,
        tpgid: kp.kp_eproc.e_tpgid,
        tty: None,
        start_secs: kp.kp_proc.p_starttime.tv_sec,
        argv: Vec::new(),
        comm: String::from_utf8_lossy(&comm_bytes[..comm_len]).into_owned(),
        cwd: None,
        stopped: kp.kp_proc.p_stat == SSTOP,
    }
}

/// Reads a pid's CPU time and disk writes; None when the kernel refuses.
pub fn usage(pid: i32) -> Option<Usage> {
    // SAFETY: an all-zero rusage_info_v2 is valid plain data.
    let mut info: libc::rusage_info_v2 = unsafe { zeroed() };
    // SAFETY: the flavor matches the struct the buffer points to.
    let rc = unsafe {
        libc::proc_pid_rusage(
            pid,
            libc::RUSAGE_INFO_V2,
            (&mut info as *mut libc::rusage_info_v2).cast(),
        )
    };
    if rc != 0 {
        return None;
    }
    let own = info.ri_user_time.saturating_add(info.ri_system_time);
    let total = own
        .saturating_add(info.ri_child_user_time)
        .saturating_add(info.ri_child_system_time);
    Some(Usage {
        cpu_ns: ticks_to_ns(total),
        own_cpu_ns: ticks_to_ns(own),
        bytes_written: info.ri_diskio_byteswritten,
    })
}

/// The numerator and denominator that turn Mach time units into nanoseconds.
#[allow(deprecated)]
fn read_timebase() -> (u32, u32) {
    let mut info = libc::mach_timebase_info { numer: 0, denom: 0 };
    // SAFETY: info is a valid output struct.
    let rc = unsafe { libc::mach_timebase_info(&mut info) };
    if rc == 0 && info.denom != 0 {
        (info.numer, info.denom)
    } else {
        (1, 1)
    }
}

/// Converts Mach absolute time units to nanoseconds.
fn ticks_to_ns(ticks: u64) -> u64 {
    static TIMEBASE: OnceLock<(u32, u32)> = OnceLock::new();
    let &(numer, denom) = TIMEBASE.get_or_init(read_timebase);
    (u128::from(ticks) * u128::from(numer) / u128::from(denom)) as u64
}

/// Names a terminal device (and says whether the name came from memory), or None for "no controlling terminal".
fn tty_for(
    dev: i32,
    names: &mut HashMap<i32, String>,
    unnamed: &mut HashSet<i32>,
) -> Option<(Tty, bool)> {
    if dev == NODEV {
        return None;
    }
    if let Some(name) = names.get(&dev) {
        return Some((
            Tty {
                dev,
                name: name.clone(),
            },
            true,
        ));
    }
    if unnamed.contains(&dev) {
        let name = terminal_name(None, dev);
        return Some((Tty { dev, name }, true));
    }
    let name = look_up_name(dev);
    if name.starts_with("tty?") {
        unnamed.insert(dev);
    } else {
        names.insert(dev, name.clone());
    }
    Some((Tty { dev, name }, false))
}

/// Asks the system for a terminal device's name.
fn look_up_name(dev: i32) -> String {
    // SAFETY: devname returns a pointer to a static string, or null.
    let found = unsafe {
        let p = libc::devname(dev as libc::dev_t, libc::S_IFCHR);
        (!p.is_null()).then(|| CStr::from_ptr(p).to_string_lossy().into_owned())
    };
    terminal_name(found, dev)
}

/// The terminal's name, or `tty?<device>` when `devname` knows none.
fn terminal_name(found: Option<String>, dev: i32) -> String {
    match found {
        Some(n) if !n.is_empty() && n != "??" => n,
        _ => format!("tty?{dev}"),
    }
}

/// Reads argv for a pid; empty when the kernel refuses (other user, exited).
fn read_argv(pid: i32, buf: &mut [u8]) -> Vec<String> {
    let mut mib = [libc::CTL_KERN, libc::KERN_PROCARGS2, pid];
    let mut size = buf.len();
    // SAFETY: buf is valid for `size` bytes.
    let rc = unsafe {
        libc::sysctl(
            mib.as_mut_ptr(),
            3,
            buf.as_mut_ptr().cast(),
            &mut size,
            ptr::null_mut(),
            0,
        )
    };
    if rc != 0 {
        return Vec::new();
    }
    parse_procargs2(&buf[..size.min(buf.len())])
}

/// Reads a pid's working directory; None when the kernel refuses.
fn read_cwd(pid: i32) -> Option<PathBuf> {
    // SAFETY: an all-zero proc_vnodepathinfo is valid plain data.
    let mut info: libc::proc_vnodepathinfo = unsafe { zeroed() };
    let want = size_of::<libc::proc_vnodepathinfo>() as libc::c_int;
    // SAFETY: info is valid for `want` bytes.
    let got = unsafe {
        libc::proc_pidinfo(
            pid,
            libc::PROC_PIDVNODEPATHINFO,
            0,
            (&mut info as *mut libc::proc_vnodepathinfo).cast(),
            want,
        )
    };
    if got != want {
        return None;
    }
    let path = &info.pvi_cdir.vip_path;
    // SAFETY: vip_path is a contiguous array of MAXPATHLEN bytes.
    let bytes: &[u8] =
        unsafe { std::slice::from_raw_parts(path.as_ptr().cast::<u8>(), size_of_val(path)) };
    let len = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    (len > 0).then(|| PathBuf::from(OsStr::from_bytes(&bytes[..len])))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unnamed_terminals_get_a_device_name() {
        assert_eq!(terminal_name(None, 1234), "tty?1234");
        assert_eq!(terminal_name(Some("??".into()), 7), "tty?7");
        assert_eq!(terminal_name(Some("ttys003".into()), 7), "ttys003");
    }
}
