#![cfg(target_os = "macos")]

mod common;

use std::path::Path;
use std::time::{Duration, Instant};

use common::{reparent, InTerminal};
use tw_core::{Job, Liveness, StepTracker, Tracker};

#[test]
fn snapshot_contains_this_process() {
    // The test run may have no terminal, so ask for every command line and folder.
    let snap = tw_platform::snapshot_full().expect("snapshot");
    let me = snap
        .procs
        .iter()
        .find(|p| p.pid == std::process::id() as i32)
        .expect("own process listed");
    assert_eq!(me.ppid as u32, std::os::unix::process::parent_id());
    assert_eq!(me.uid, tw_platform::real_uid());
    let argv: Vec<String> = std::env::args().collect();
    assert_eq!(me.argv, argv);
    let cwd = std::env::current_dir().unwrap().canonicalize().unwrap();
    assert_eq!(me.cwd.as_ref().unwrap().canonicalize().unwrap(), cwd);
    assert!(me.start_secs <= snap.now_secs + 1 && me.start_secs >= snap.now_secs - 60);
}

#[test]
fn sleep_in_a_terminal_is_listed() {
    let sleep = InTerminal::start(&["sleep", "30"]);
    std::thread::sleep(Duration::from_secs(6));
    let mut snap = tw_platform::snapshot().expect("snapshot");
    reparent(&mut snap, &[sleep.pid]);
    let jobs = tw_core::select_jobs(&snap, tw_platform::real_uid(), &|d: &Path| {
        d.join(".git").exists()
    });
    let job = jobs
        .iter()
        .find(|j| j.pid == sleep.pid)
        .unwrap_or_else(|| panic!("no job {} in {jobs:?}", sleep.pid));
    assert!(job.title.starts_with("sleep"), "{}", job.title);
    assert!(job.tty.starts_with("ttys"));
}

fn signal(job: &InTerminal, signal: libc::c_int) {
    // SAFETY: kill has no memory preconditions.
    assert_eq!(unsafe { libc::kill(job.pid, signal) }, 0);
}

/// Scans once and returns the liveness of the jobs led by the given pids.
fn tick<const N: usize>(tracker: &mut Tracker, start: Instant, pids: [i32; N]) -> [Liveness; N] {
    let mut snap = tw_platform::snapshot().expect("snapshot");
    reparent(&mut snap, &pids);
    let jobs: Vec<Job> = tw_core::select_jobs(&snap, tw_platform::real_uid(), &|d: &Path| {
        d.join(".git").exists()
    });
    let liveness = tracker.tick(start.elapsed(), snap.now_secs, &jobs, tw_platform::usage);
    pids.map(|pid| {
        let i = jobs
            .iter()
            .position(|j| j.pid == pid)
            .unwrap_or_else(|| panic!("no job {pid} in {jobs:?}"));
        liveness[i]
    })
}

#[test]
fn busy_quiet_and_paused_jobs_are_told_apart() {
    let busy = InTerminal::start(&["sh", "-c", "while :; do :; done"]);
    let idle = InTerminal::start(&["sleep", "60"]);
    let pids = [busy.pid, idle.pid];
    std::thread::sleep(Duration::from_secs(6));
    let start = Instant::now();
    let mut tracker = Tracker::default();
    let second = Duration::from_secs(1);

    tick(&mut tracker, start, pids);
    std::thread::sleep(second);
    let [b, i] = tick(&mut tracker, start, pids);
    assert_eq!(b, Liveness::Working);
    assert!(matches!(i, Liveness::Quiet(_)), "{i:?}");

    signal(&busy, libc::SIGSTOP);
    std::thread::sleep(second);
    assert_eq!(tick(&mut tracker, start, pids)[0], Liveness::Paused);

    signal(&busy, libc::SIGCONT);
    std::thread::sleep(second);
    assert_eq!(tick(&mut tracker, start, pids)[0], Liveness::Working);
}

#[test]
fn work_done_by_a_child_makes_the_job_working() {
    let job = InTerminal::start(&["sh", "-c", r#"sh -c "while :; do :; done" & wait"#]);
    std::thread::sleep(Duration::from_secs(6));
    let start = Instant::now();
    let mut tracker = Tracker::default();

    tick(&mut tracker, start, [job.pid]);
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(tick(&mut tracker, start, [job.pid]), [Liveness::Working]);
}

#[test]
fn a_finished_step_stays_beside_the_running_ones() {
    let job = InTerminal::start(&["sh", "-c", "sleep 30 & sleep 30 & sleep 8; wait"]);
    let start = Instant::now();
    let mut tracker = StepTracker::default();
    let has_git = |d: &Path| d.join(".git").exists();
    let mut rows_at = |secs: u64| -> Vec<String> {
        std::thread::sleep(Duration::from_secs(secs).saturating_sub(start.elapsed()));
        let mut snap = tw_platform::snapshot().expect("snapshot");
        reparent(&mut snap, &[job.pid]);
        let mut jobs = tw_core::select_jobs(&snap, tw_platform::real_uid(), &has_git);
        jobs.retain(|j| j.pid == job.pid);
        assert_eq!(jobs.len(), 1, "no job {}", job.pid);
        let running = tw_core::build_steps(&snap, &jobs);
        let steps = tracker.tick(&snap, &jobs, running);
        let view = tw_core::TopView {
            jobs: &jobs,
            steps: &steps,
            ..Default::default()
        };
        tw_core::top_lines(&view, 120, 40)
            .into_iter()
            .skip(2)
            .map(|line| line.into_iter().map(|s| s.text).collect())
            .collect()
    };

    let early = rows_at(6);
    assert_eq!(early.len(), 1, "{early:?}");
    assert!(early[0].starts_with("└─ ▸ RUNNING sleep ×3 ("), "{early:?}");

    let late = rows_at(10);
    assert_eq!(late.len(), 2, "{late:?}");
    assert!(late[0].starts_with("├─ ▸ RUNNING sleep ×2 ("), "{late:?}");
    assert!(late[1].starts_with("└─ ✓ DONE sleep 8 ("), "{late:?}");
}

#[test]
fn reading_less_finds_the_same_jobs_titles_and_steps() {
    // The second step leaves the terminal, so it is found only as a descendant.
    let job = InTerminal::start(&[
        "sh",
        "-c",
        r#"sleep 30 & perl -MPOSIX -e "POSIX::setsid(); exec q(sleep), 31" & wait"#,
    ]);
    std::thread::sleep(Duration::from_secs(6));
    let narrow = tw_platform::snapshot().expect("snapshot");
    let mut full = tw_platform::snapshot_full().expect("full snapshot");
    // Ages are measured from the same moment in both.
    full.now_secs = narrow.now_secs;

    let [narrow, full] = [narrow, full].map(|mut snap| {
        reparent(&mut snap, &[job.pid]);
        let mut jobs = tw_core::select_jobs(&snap, tw_platform::real_uid(), &|d: &Path| {
            d.join(".git").exists()
        });
        jobs.retain(|j| j.pid == job.pid);
        let steps = tw_core::build_steps(&snap, &jobs);
        (jobs, steps)
    });

    assert_eq!(full.0.len(), 1, "no job {}", job.pid);
    assert_eq!(full.1[0].len(), 2, "{:?}", full.1);
    assert_eq!(narrow, full);
}
