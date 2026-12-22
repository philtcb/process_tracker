//! Own copy of Apple's `kinfo_proc` layout, which the `libc` crate lacks.

#![allow(dead_code, non_camel_case_types)]

use std::ffi::c_void;
use std::mem::size_of;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct timeval {
    pub tv_sec: i64,
    pub tv_usec: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct itimerval {
    pub it_interval: timeval,
    pub it_value: timeval,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct extern_proc {
    /// The `p_un` union; its `__p_starttime` member is the process start time.
    pub p_starttime: timeval,
    pub p_vmspace: *mut c_void,
    pub p_sigacts: *mut c_void,
    pub p_flag: i32,
    pub p_stat: i8,
    pub p_pid: i32,
    pub p_oppid: i32,
    pub p_dupfd: i32,
    pub user_stack: *mut c_void,
    pub exit_thread: *mut c_void,
    pub p_debugger: i32,
    pub sigwait: i32,
    pub p_estcpu: u32,
    pub p_cpticks: i32,
    pub p_pctcpu: u32,
    pub p_wchan: *mut c_void,
    pub p_wmesg: *mut c_void,
    pub p_swtime: u32,
    pub p_slptime: u32,
    pub p_realtimer: itimerval,
    pub p_rtime: timeval,
    pub p_uticks: u64,
    pub p_sticks: u64,
    pub p_iticks: u64,
    pub p_traceflag: i32,
    pub p_tracep: *mut c_void,
    pub p_siglist: i32,
    pub p_textvp: *mut c_void,
    pub p_holdcnt: i32,
    pub p_sigmask: u32,
    pub p_sigignore: u32,
    pub p_sigcatch: u32,
    pub p_priority: u8,
    pub p_usrpri: u8,
    pub p_nice: i8,
    pub p_comm: [u8; 16],
    pub p_pgrp: *mut c_void,
    pub p_addr: *mut c_void,
    pub p_xstat: u16,
    pub p_acflag: u16,
    pub p_ru: *mut c_void,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct _pcred {
    pub pc_lock: [u8; 72],
    pub pc_ucred: *mut c_void,
    pub p_ruid: u32,
    pub p_svuid: u32,
    pub p_rgid: u32,
    pub p_svgid: u32,
    pub p_refcnt: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct _ucred {
    pub cr_ref: i32,
    pub cr_uid: u32,
    pub cr_ngroups: i16,
    pub cr_groups: [u32; 16],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct vmspace {
    pub dummy: i32,
    pub dummy2: *mut c_void,
    pub dummy3: [i32; 5],
    pub dummy4: [*mut c_void; 3],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct eproc {
    pub e_paddr: *mut c_void,
    pub e_sess: *mut c_void,
    pub e_pcred: _pcred,
    pub e_ucred: _ucred,
    pub e_vm: vmspace,
    pub e_ppid: i32,
    pub e_pgid: i32,
    pub e_jobc: i16,
    pub e_tdev: i32,
    pub e_tpgid: i32,
    pub e_tsess: *mut c_void,
    pub e_wmesg: [u8; 8],
    pub e_xsize: i32,
    pub e_xrssize: i16,
    pub e_xccount: i16,
    pub e_xswrss: i16,
    pub e_flag: i32,
    pub e_login: [u8; 12],
    pub e_spare: [i32; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct kinfo_proc {
    pub kp_proc: extern_proc,
    pub kp_eproc: eproc,
}

/// Size of `kinfo_proc` on 64-bit macOS.
pub const KINFO_PROC_SIZE: usize = 648;

#[cfg(target_pointer_width = "64")]
const _: () = assert!(size_of::<kinfo_proc>() == KINFO_PROC_SIZE);
