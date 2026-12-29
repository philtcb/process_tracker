#![cfg(target_os = "macos")]

mod common;

use std::collections::HashMap;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::time::Duration;

use common::{reparent, InTerminal};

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
    // Sparse, and read a byte at a time, so it is still being read when the test ends.
    let large = std::env::temp_dir().join(format!("tw-cpu-{}", std::process::id()));
    std::fs::File::create(&large)
        .and_then(|file| file.set_len(1 << 30))
        .expect("large file");
    let large_inode = std::fs::metadata(&large).expect("large file").ino();
    let busy = InTerminal::start(&[
        "sh",
        "-c",
        r#"sleep 60 & sleep 60 & dd if="$0" of=/dev/null bs=1 2>/dev/null & while :; do :; done"#,
        large.to_str().expect("path"),
    ]);
    let idle = InTerminal::start(&["sleep", "60"]);
    let pids = [busy.pid, idle.pid];
    std::thread::sleep(Duration::from_secs(6));
    let mut reads = 0;
    let mut phases = [
        "process list",
        "argv",
        "cwd",
        "terminal names",
        "usage",
        "open files",
        "select_jobs",
        "tracker",
        "activity",
        "steps",
        "top_lines",
    ]
    .map(|name| (name, Duration::ZERO, 0, 0));
    let mut processes = 0;
    let mut remembered = 0;
    let mut large_reads = 0;
    let mut tracker = tw_core::Tracker::default();
    let mut step_tracker = tw_core::StepTracker::default();
    let mut activity_tracker = tw_core::ActivityTracker::default();
    let start = thread_cpu_time();
    for cycle in 0..CYCLES {
        let (mut snapshot, stats) = tw_platform::snapshot_with_stats().expect("snapshot");
        reparent(&mut snapshot, &pids);
        processes += snapshot.procs.len();
        remembered += stats.tty_remembered;
        let before_select = thread_cpu_time();
        let jobs = tw_core::select_jobs(&snapshot, user, &has_git);
        let before_usage = thread_cpu_time();
        let mut usage = HashMap::new();
        let mut usage_tried = 0;
        for member in jobs.iter().flat_map(|job| &job.members) {
            usage_tried += 1;
            if let Some(read) = tw_platform::usage(member.pid) {
                usage.insert(member.pid, read);
                if pids.contains(&member.pid) {
                    reads += 1;
                }
            }
        }
        let before_open = thread_cpu_time();
        let mut open_tried = 0;
        let mut open_read = 0;
        let mut saw_large = false;
        let mut opened = HashMap::new();
        for member in jobs.iter().flat_map(|job| &job.members) {
            open_tried += 1;
            if let Some(open) = tw_platform::open_files(member.pid) {
                open_read += 1;
                saw_large |= open.reading.iter().any(|f| f.inode == large_inode);
                opened.insert(member.pid, open);
            }
        }
        large_reads += u32::from(saw_large);
        let before_tracker = thread_cpu_time();
        let liveness = tracker.tick(
            Duration::from_secs(cycle.into()),
            snapshot.now_secs,
            &jobs,
            |pid| usage.get(&pid).copied(),
        );
        let before_activity = thread_cpu_time();
        let activity = activity_tracker.tick(
            &tracker,
            &jobs,
            &liveness,
            |pid| opened.get(&pid).cloned(),
            |pid| {
                let found = snapshot.procs.iter().find(|p| p.pid == pid);
                found.map(|p| p.comm.as_str())
            },
        );
        let before_steps = thread_cpu_time();
        let running = tw_core::build_steps(&snapshot, &jobs);
        let steps = step_tracker.tick(&snapshot, &jobs, running);
        let before_lines = thread_cpu_time();
        let view = tw_core::TopView {
            jobs: &jobs,
            liveness: &liveness,
            activity: &activity,
            steps: &steps,
            ..Default::default()
        };
        std::hint::black_box(tw_core::top_lines(&view, 120, 40));
        let done = thread_cpu_time();
        let busy_steps = jobs
            .iter()
            .zip(&steps)
            .find(|(job, _)| job.members.iter().any(|m| m.pid == busy.pid))
            .map_or(0, |(_, s)| s.running.len());
        assert!(
            busy_steps >= 2,
            "cycle {cycle}: the busy job has {busy_steps} steps"
        );

        let snapshot_phases = [stats.list, stats.argv, stats.cwd, stats.tty]
            .map(|p| (Duration::from_nanos(p.cpu_ns), p.tried, p.succeeded));
        let cycle_phases = [
            (before_open - before_usage, usage_tried, usage.len() as u64),
            (before_tracker - before_open, open_tried, open_read),
            (before_usage - before_select, 0, 0),
            (before_activity - before_tracker, 0, 0),
            (before_steps - before_activity, 0, 0),
            (before_lines - before_steps, 0, 0),
            (done - before_lines, 0, 0),
        ];
        for (total, (cpu, tried, succeeded)) in phases
            .iter_mut()
            .zip(snapshot_phases.into_iter().chain(cycle_phases))
        {
            total.1 += cpu;
            total.2 += tried;
            total.3 += succeeded;
        }
    }
    let total = thread_cpu_time() - start;
    let average = total / CYCLES;
    println!("processes per cycle: {}", processes / CYCLES as usize);
    for (name, cpu, tried, succeeded) in phases {
        let cpu = cpu / CYCLES;
        if tried > 0 {
            let cycles = u64::from(CYCLES);
            println!(
                "{name}: {cpu:?} (reads tried {} / succeeded {})",
                tried / cycles,
                succeeded / cycles
            );
        } else {
            println!("{name}: {cpu:?}");
        }
    }
    println!(
        "terminal names from memory: {} per cycle",
        remembered / u64::from(CYCLES)
    );
    let measured: Duration = phases.iter().map(|p| p.1).sum();
    println!("other: {:?}", total.saturating_sub(measured) / CYCLES);
    println!("average CPU per refresh cycle: {average:?}");
    assert_eq!(reads, 2 * CYCLES, "both jobs' usage read every cycle");
    let _ = std::fs::remove_file(&large);
    assert_eq!(large_reads, CYCLES, "the large file seen every cycle");
    // The budget is for the optimised build users run; a debug build only reports.
    // The owner's Mac is the final say (10 ms). Shared CI Macs vary up to 3x, so CI
    // fails only on a clearly abnormal number and otherwise warns.
    let on_ci = std::env::var_os("CI").is_some();
    if cfg!(debug_assertions) {
        println!("debug build: 10 ms budget not enforced; the release run checks it");
    } else if on_ci {
        if average >= Duration::from_millis(10) {
            println!("warning: {average:?} per cycle on CI, over the 10 ms budget; check on the owner's Mac");
        }
        assert!(
            average < Duration::from_millis(20),
            "{average:?} per cycle: abnormal even for CI"
        );
    } else {
        assert!(average < Duration::from_millis(10), "{average:?} per cycle");
    }
}
