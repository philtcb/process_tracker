#![cfg(target_os = "macos")]

use std::path::Path;
use std::time::Duration;

/// CPU time used so far by the calling thread.
fn thread_cpu_time() -> Duration {
    let mut ts = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: ts is a valid timespec and the clock id is supported on macOS.
    let rc = unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut ts) };
    assert_eq!(rc, 0, "clock_gettime failed");
    Duration::new(ts.tv_sec as u64, ts.tv_nsec as u32)
}

#[test]
fn refresh_cycle_uses_under_one_percent_of_a_second() {
    const CYCLES: u32 = 10;
    let user = tw_core::pick_user(
        tw_platform::effective_uid(),
        tw_platform::real_uid(),
        std::env::var("SUDO_UID").ok().as_deref(),
    );
    let has_git = |dir: &Path| dir.join(".git").exists();
    let mut tracker = tw_core::Tracker::default();
    let start = thread_cpu_time();
    for cycle in 0..CYCLES {
        let snapshot = tw_platform::snapshot().expect("snapshot");
        let jobs = tw_core::select_jobs(&snapshot, user, &has_git);
        let liveness = tracker.tick(
            Duration::from_secs(cycle.into()),
            snapshot.now_secs,
            &jobs,
            tw_platform::usage,
        );
        std::hint::black_box(tw_core::top_lines(&jobs, &liveness, None, 120));
    }
    let average = (thread_cpu_time() - start) / CYCLES;
    println!("average CPU per refresh cycle: {average:?}");
    assert!(average < Duration::from_millis(10), "{average:?} per cycle");
}
