use std::collections::{HashMap, HashSet};
use std::time::Duration;

use crate::select::{Job, JobKey, Member};

/// CPU used in one tick, as a share of the tick, that counts as working.
const WORKING_CPU_PERCENT: u128 = 1;

/// What one process has used since it started.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    /// Its own CPU time plus that of children it has already reaped.
    pub cpu_ns: u64,
    pub bytes_written: u64,
}

/// What a job is doing right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Liveness {
    Working,
    /// Seconds since the job last worked, or since it was first seen.
    Quiet(i64),
    Paused,
    /// Not readable, or not yet measured.
    Unknown,
}

/// A process identity that a reused pid does not share.
type ProcId = (i32, i64);

/// What is remembered about one job between ticks.
struct Sample {
    at: Duration,
    now_secs: i64,
    leader_start: Option<i64>,
    last_working: Duration,
    usage: HashMap<ProcId, Usage>,
}

/// Compares each job's resource use with the previous tick.
#[derive(Default)]
pub struct Tracker {
    samples: HashMap<JobKey, Sample>,
}

/// True when every process of at least one of the job's process groups is stopped.
fn is_paused(members: &[Member]) -> bool {
    let running: HashSet<i32> = members
        .iter()
        .filter(|m| !m.stopped)
        .map(|m| m.pgid)
        .collect();
    members.iter().any(|m| !running.contains(&m.pgid))
}

/// True when the processes used enough CPU or wrote anything since the previous sample.
fn did_work(prev: &Sample, usage: &HashMap<ProcId, Usage>, wall: Duration) -> bool {
    let mut cpu_ns: u128 = 0;
    let mut bytes: u128 = 0;
    for (id, now) in usage {
        let before = match prev.usage.get(id) {
            Some(before) => *before,
            // Started since the previous tick, so all of its usage is new.
            None if id.1 >= prev.now_secs => Usage::default(),
            None => continue,
        };
        cpu_ns += u128::from(now.cpu_ns.saturating_sub(before.cpu_ns));
        bytes += u128::from(now.bytes_written.saturating_sub(before.bytes_written));
    }
    bytes > 0 || (cpu_ns > 0 && cpu_ns * 100 >= wall.as_nanos() * WORKING_CPU_PERCENT)
}

impl Tracker {
    /// Returns one liveness per job, in order, and forgets jobs no longer listed.
    ///
    /// `now` is a steady clock; `now_secs` is the time the process list was read.
    pub fn tick(
        &mut self,
        now: Duration,
        now_secs: i64,
        jobs: &[Job],
        usage_of: impl Fn(i32) -> Option<Usage>,
    ) -> Vec<Liveness> {
        let mut previous = std::mem::take(&mut self.samples);
        jobs.iter()
            .map(|job| {
                let leader_start = job
                    .members
                    .iter()
                    .find(|m| m.pid == job.key.pgid)
                    .map(|m| m.start_secs);
                // A new start time on the leader's pid means the pid was reused.
                let prev = previous.remove(&job.key).filter(|p| {
                    leader_start.is_none()
                        || p.leader_start.is_none()
                        || p.leader_start == leader_start
                });
                let usage: HashMap<ProcId, Usage> = job
                    .members
                    .iter()
                    .filter_map(|m| Some(((m.pid, m.start_secs), usage_of(m.pid)?)))
                    .collect();
                let worked = prev
                    .as_ref()
                    .is_some_and(|p| did_work(p, &usage, now.saturating_sub(p.at)));
                let last_working = match &prev {
                    Some(p) if !worked => p.last_working,
                    _ => now,
                };
                let liveness = if is_paused(&job.members) {
                    Liveness::Paused
                } else if usage.is_empty() || prev.is_none() {
                    Liveness::Unknown
                } else if worked {
                    Liveness::Working
                } else {
                    Liveness::Quiet(now.saturating_sub(last_working).as_secs() as i64)
                };
                self.samples.insert(
                    job.key,
                    Sample {
                        at: now,
                        now_secs,
                        leader_start: leader_start.or(prev.and_then(|p| p.leader_start)),
                        last_working,
                        usage,
                    },
                );
                liveness
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: u64 = 1_000_000;

    fn member(pid: i32, pgid: i32, start: i64) -> Member {
        Member {
            pid,
            pgid,
            start_secs: start,
            stopped: false,
        }
    }

    fn job(members: Vec<Member>) -> Job {
        Job {
            pid: 20,
            title: "make".into(),
            elapsed_secs: 100,
            tty: "ttys003".into(),
            start_secs: 900,
            key: JobKey {
                tty_dev: 7,
                pgid: 20,
            },
            members,
        }
    }

    /// Ticks one job at `secs`, with `(pid, cpu_ms, bytes)` for each readable process.
    fn tick(t: &mut Tracker, secs: u64, job: &Job, usage: &[(i32, u64, u64)]) -> Liveness {
        t.tick(
            Duration::from_secs(secs),
            1000 + secs as i64,
            std::slice::from_ref(job),
            |pid| {
                usage.iter().find(|u| u.0 == pid).map(|u| Usage {
                    cpu_ns: u.1 * MS,
                    bytes_written: u.2,
                })
            },
        )[0]
    }

    #[test]
    fn first_tick_is_unknown_then_cpu_or_writes_mean_working() {
        let mut t = Tracker::default();
        let j = job(vec![member(20, 20, 900)]);
        assert_eq!(tick(&mut t, 0, &j, &[(20, 500, 0)]), Liveness::Unknown);
        assert_eq!(tick(&mut t, 1, &j, &[(20, 510, 0)]), Liveness::Working);
        assert_eq!(tick(&mut t, 2, &j, &[(20, 510, 1)]), Liveness::Working);
        assert_eq!(tick(&mut t, 3, &j, &[(20, 519, 1)]), Liveness::Quiet(1));
    }

    #[test]
    fn quiet_counts_from_last_work_or_first_sight() {
        let mut t = Tracker::default();
        let j = job(vec![member(20, 20, 900)]);
        tick(&mut t, 0, &j, &[(20, 0, 0)]);
        assert_eq!(tick(&mut t, 47, &j, &[(20, 0, 0)]), Liveness::Quiet(47));
        assert_eq!(tick(&mut t, 48, &j, &[(20, 100, 0)]), Liveness::Working);
        assert_eq!(tick(&mut t, 50, &j, &[(20, 100, 0)]), Liveness::Quiet(2));
    }

    #[test]
    fn paused_needs_one_whole_group_stopped() {
        let mut t = Tracker::default();
        let mut j = job(vec![member(20, 20, 900), member(21, 20, 900)]);
        j.members[0].stopped = true;
        assert_eq!(tick(&mut t, 0, &j, &[(20, 0, 0)]), Liveness::Unknown);
        j.members[1].stopped = true;
        assert_eq!(tick(&mut t, 1, &j, &[(20, 0, 0)]), Liveness::Paused);
        j.members.push(member(30, 30, 900));
        assert_eq!(tick(&mut t, 2, &j, &[]), Liveness::Paused);
        j.members[0].stopped = false;
        assert_eq!(tick(&mut t, 3, &j, &[(20, 0, 0)]), Liveness::Quiet(3));
    }

    #[test]
    fn unreadable_members_give_unknown() {
        let mut t = Tracker::default();
        let j = job(vec![member(20, 20, 900)]);
        tick(&mut t, 0, &j, &[]);
        assert_eq!(tick(&mut t, 1, &j, &[]), Liveness::Unknown);
    }

    #[test]
    fn an_exited_member_contributes_nothing() {
        let mut t = Tracker::default();
        let both = job(vec![member(20, 20, 900), member(21, 20, 900)]);
        tick(&mut t, 0, &both, &[(20, 100, 0), (21, 9000, 50)]);
        let one = job(vec![member(20, 20, 900)]);
        assert_eq!(tick(&mut t, 1, &one, &[(20, 100, 0)]), Liveness::Quiet(1));
    }

    #[test]
    fn only_processes_started_since_the_last_tick_count_in_full() {
        let mut t = Tracker::default();
        let one = job(vec![member(20, 20, 900)]);
        tick(&mut t, 0, &one, &[(20, 0, 0)]);
        let old = job(vec![member(20, 20, 900), member(21, 20, 950)]);
        assert_eq!(
            tick(&mut t, 1, &old, &[(20, 0, 0), (21, 800, 9)]),
            Liveness::Quiet(1)
        );
        let new = job(vec![member(20, 20, 900), member(22, 20, 1001)]);
        assert_eq!(
            tick(&mut t, 2, &new, &[(20, 0, 0), (22, 800, 0)]),
            Liveness::Working
        );
    }

    #[test]
    fn a_reused_member_pid_is_a_new_process() {
        let mut t = Tracker::default();
        let first = job(vec![member(20, 20, 900), member(21, 20, 900)]);
        tick(&mut t, 0, &first, &[(20, 0, 0), (21, 9000, 0)]);
        let reused = job(vec![member(20, 20, 900), member(21, 20, 1001)]);
        assert_eq!(
            tick(&mut t, 1, &reused, &[(20, 0, 0), (21, 500, 0)]),
            Liveness::Working
        );
    }

    #[test]
    fn a_reused_leader_pid_or_a_vanished_job_starts_over() {
        let mut t = Tracker::default();
        let first = job(vec![member(20, 20, 900)]);
        tick(&mut t, 0, &first, &[(20, 0, 0)]);
        let reused = job(vec![member(20, 20, 1001)]);
        assert_eq!(tick(&mut t, 1, &reused, &[(20, 0, 0)]), Liveness::Unknown);
        t.tick(Duration::from_secs(2), 1002, &[], |_| None);
        assert_eq!(tick(&mut t, 3, &reused, &[(20, 0, 0)]), Liveness::Unknown);
    }
}
