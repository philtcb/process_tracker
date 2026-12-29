//! What a process has open, with own copies of the Apple layouts the `libc` crate lacks.

#![allow(dead_code, non_camel_case_types)]

use std::mem::{offset_of, size_of, zeroed};
use std::ptr;

use tw_core::{OpenFile, OpenFiles};

const PROC_PIDFDVNODEINFO: libc::c_int = 1;
const PROC_PIDFDSOCKETINFO: libc::c_int = 3;
const FREAD: u32 = 1;
const FWRITE: u32 = 2;
/// `soi_kind` of a TCP socket.
const SOCKINFO_TCP: i32 = 2;
const TSI_S_ESTABLISHED: i32 = 4;

#[repr(C)]
#[derive(Clone, Copy)]
struct proc_fileinfo {
    fi_openflags: u32,
    fi_status: u32,
    fi_offset: i64,
    fi_type: i32,
    fi_guardflags: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct vnode_fdinfo {
    pfi: proc_fileinfo,
    pvi: libc::vnode_info,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct sockbuf_info {
    sbi_cc: u32,
    sbi_hiwat: u32,
    sbi_mbcnt: u32,
    sbi_mbmax: u32,
    sbi_lowat: u32,
    sbi_flags: i16,
    sbi_timeo: i16,
}

/// The start of `tcp_sockinfo`; the addresses before the state are not read.
#[repr(C)]
#[derive(Clone, Copy)]
struct tcp_sockinfo {
    tcpsi_ini: [u64; 10],
    tcpsi_state: i32,
}

/// The per-protocol union, padded to its largest member, `un_sockinfo`.
#[repr(C)]
#[derive(Clone, Copy)]
union soi_proto {
    pri_tcp: tcp_sockinfo,
    largest: [u64; 66],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct socket_info {
    soi_stat: libc::vinfo_stat,
    soi_so: u64,
    soi_pcb: u64,
    soi_type: i32,
    soi_protocol: i32,
    soi_family: i32,
    soi_options: i16,
    soi_linger: i16,
    soi_state: i16,
    soi_qlen: i16,
    soi_incqlen: i16,
    soi_qlimit: i16,
    soi_timeo: i16,
    soi_error: u16,
    soi_oobmark: u32,
    soi_rcv: sockbuf_info,
    soi_snd: sockbuf_info,
    soi_kind: i32,
    rfu_1: u32,
    soi_proto: soi_proto,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct socket_fdinfo {
    pfi: proc_fileinfo,
    psi: socket_info,
}

const _: () = {
    assert!(size_of::<proc_fileinfo>() == 24);
    assert!(size_of::<libc::vinfo_stat>() == 136);
    assert!(size_of::<vnode_fdinfo>() == 176);
    assert!(size_of::<sockbuf_info>() == 24);
    assert!(offset_of!(tcp_sockinfo, tcpsi_state) == 80);
    assert!(offset_of!(socket_info, soi_kind) == 232);
    assert!(offset_of!(socket_info, soi_proto) == 240);
    assert!(size_of::<socket_fdinfo>() == 792);
};

/// Reads the files a pid is reading and counts its TCP connections; None when the kernel refuses.
pub fn open_files(pid: i32) -> Option<OpenFiles> {
    let mut open = OpenFiles::default();
    for entry in list_fds(pid)? {
        match entry.proc_fdtype as i32 {
            libc::PROX_FDTYPE_VNODE => {
                open.reading.extend(read_file(pid, entry.proc_fd));
            }
            libc::PROX_FDTYPE_SOCKET => {
                open.tcp_connections += usize::from(is_connected_tcp(pid, entry.proc_fd));
            }
            _ => {}
        }
    }
    Some(open)
}

/// Lists a pid's file descriptors, asking again if the list outgrows the buffer.
fn list_fds(pid: i32) -> Option<Vec<libc::proc_fdinfo>> {
    let entry = size_of::<libc::proc_fdinfo>();
    // SAFETY: a null buffer asks for the needed size.
    let needed = unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDLISTFDS, 0, ptr::null_mut(), 0) };
    let mut room = usize::try_from(needed).ok().filter(|&n| n > 0)? / entry + 8;
    for _ in 0..5 {
        let empty = libc::proc_fdinfo {
            proc_fd: 0,
            proc_fdtype: 0,
        };
        let mut fds = vec![empty; room];
        let bytes = libc::c_int::try_from(room * entry).ok()?;
        // SAFETY: fds is valid for `bytes` bytes.
        let got = unsafe {
            libc::proc_pidinfo(
                pid,
                libc::PROC_PIDLISTFDS,
                0,
                fds.as_mut_ptr().cast(),
                bytes,
            )
        };
        if got <= 0 {
            return None;
        }
        if got < bytes {
            fds.truncate(got as usize / entry);
            return Some(fds);
        }
        room *= 2;
    }
    None
}

/// Fills one descriptor's details; false when it has closed or the kernel's layout differs.
///
/// # Safety
/// `T` must be plain data that is valid when all zero, matching `flavor`.
unsafe fn read_fd<T: Copy>(pid: i32, fd: i32, flavor: libc::c_int) -> Option<T> {
    // SAFETY: the caller promises an all-zero T is valid.
    let mut info: T = unsafe { zeroed() };
    let want = size_of::<T>() as libc::c_int;
    // SAFETY: info is valid for `want` bytes.
    let got = unsafe { libc::proc_pidfdinfo(pid, fd, flavor, (&mut info as *mut T).cast(), want) };
    (got == want).then_some(info)
}

/// The descriptor's file, if it is a regular file open for reading only.
fn read_file(pid: i32, fd: i32) -> Option<OpenFile> {
    // SAFETY: vnode_fdinfo is plain integers and matches the flavor.
    let info: vnode_fdinfo = unsafe { read_fd(pid, fd, PROC_PIDFDVNODEINFO) }?;
    let stat = info.pvi.vi_stat;
    let read_only = info.pfi.fi_openflags & (FREAD | FWRITE) == FREAD;
    let regular = stat.vst_mode & libc::S_IFMT == libc::S_IFREG;
    (read_only && regular).then(|| OpenFile {
        fd,
        device: stat.vst_dev,
        inode: stat.vst_ino,
        position: u64::try_from(info.pfi.fi_offset).unwrap_or(0),
        size: u64::try_from(stat.vst_size).unwrap_or(0),
    })
}

/// True when the descriptor is an established TCP connection.
fn is_connected_tcp(pid: i32, fd: i32) -> bool {
    // SAFETY: socket_fdinfo is plain integers and matches the flavor.
    let info: Option<socket_fdinfo> = unsafe { read_fd(pid, fd, PROC_PIDFDSOCKETINFO) };
    info.is_some_and(|info| {
        info.psi.soi_kind == SOCKINFO_TCP
            // SAFETY: the kind says the union holds TCP details.
            && unsafe { info.psi.soi_proto.pri_tcp.tcpsi_state } == TSI_S_ESTABLISHED
    })
}
