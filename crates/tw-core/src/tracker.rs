use std::collections::{HashMap, HashSet, VecDeque};
use std::time::Duration;

use crate::select::{Job, JobKey, Member};

/// CPU used in one tick, as a share of the tick, that counts as working.
const WORKING_CPU_PERCENT: u128 = 1;
/// How many ticks of CPU use the sparkline shows.
pub(crate) const TRACE_TICKS: usize = 10;
/// Sparkline levels from no CPU use to one whole core.
const LEVELS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];

/// What one process has used since it started.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    /// Its own CPU time plus that of children it has already reaped.
    pub cpu_ns: u64,
    /// Its own CPU time only.
    pub own_cpu_ns: u64,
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

/// CPU that exited processes will add to each parent's total, though it was already counted.
type Credits = HashMap<ProcId, u64>;

/// What one job's processes used during the latest tick.
pub(crate) struct Work {
    wall: Duration,
    /// CPU of the whole job, including exited children not counted before.
    pub(crate) cpu_ns: u64,
    pub(crate) bytes_written: u64,
    /// The members that used CPU of their own or wrote anything.
    pub(crate) members: Vec<MemberWork>,
}

/// What one member used during the latest tick.
pub(crate) struct MemberWork {
    pub(crate) pid: i32,
    /// Its own CPU time only, without reaped children.
    pub(crate) own_cpu_ns: u64,
}

impl Work {
    /// True when the job used enough CPU or wrote anything.
    fn counts(&self) -> bool {
        let cpu = u128::from(self.cpu_ns);
        self.bytes_written > 0
            || (cpu > 0 && cpu * 100 >= self.wall.as_nanos() * WORKING_CPU_PERCENT)
    }

    /// CPU time as a percentage of one core over the tick.
    pub(crate) fn percent(&self, cpu_ns: u64) -> u64 {
        (u128::from(cpu_ns) * 100 / self.wall.as_nanos().max(1)) as u64
    }

    /// How fast the job wrote to disk over the tick.
    pub(crate) fn bytes_per_sec(&self) -> u64 {
        let nanos = self.wall.as_nanos().max(1);
        (u128::from(self.bytes_written) * 1_000_000_000 / nanos) as u64
    }

    /// The sparkline level of this tick's CPU use.
    fn level(&self) -> char {
        let top = LEVELS.len() as u128 - 1;
        let wall = self.wall.as_nanos().max(1);
        LEVELS[(u128::from(self.cpu_ns) * top).div_ceil(wall).min(top) as usize]
    }
}

/// What is remembered about one job between ticks.
struct Sample {
    at: Duration,
    now_secs: i64,
    leader_start: Option<i64>,
    last_working: Duration,
    usage: HashMap<ProcId, Usage>,
    parents: HashMap<ProcId, i32>,
    /// Credit from this tick that may still be used at the next one.
    credits: Credits,
    /// None until the job has been measured over a whole tick.
    work: Option<Work>,
    /// One sparkline level per recent tick, oldest first.
    trace: VecDeque<char>,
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

/// The CPU last seen on each member that has since exited, held for its parent if still a member.
fn exited_credits(prev: &Sample, usage: &HashMap<ProcId, Usage>, members: &[Member]) -> Credits {
    let mut credits = Credits::new();
    // An exited member can still be listed, so an unreadable one counts as gone.
    for (id, last) in prev.usage.iter().filter(|(id, _)| !usage.contains_key(id)) {
        let parent = prev
            .parents
            .get(id)
            .and_then(|ppid| members.iter().find(|m| m.pid == *ppid));
        if let Some(parent) = parent {
            *credits.entry((parent.pid, parent.start_secs)).or_default() += last.cpu_ns;
        }
    }
    credits
}

/// Measures what the processes used since the previous sample.
///
/// CPU rises are first reduced by the previous tick's credit, then by `fresh`, which is used up.
fn measure(
    prev: &Sample,
    usage: &HashMap<ProcId, Usage>,
    wall: Duration,
    fresh: &mut Credits,
) -> Work {
    let mut work = Work {
        wall,
        cpu_ns: 0,
        bytes_written: 0,
        members: Vec::new(),
    };
    for (id, now) in usage {
        let before = match prev.usage.get(id) {
            Some(before) => *before,
            // Started since the previous tick, so all of its usage is new.
            None if id.1 >= prev.now_secs => Usage::default(),
            None => continue,
        };
        let mut rise = now.cpu_ns.saturating_sub(before.cpu_ns);
        rise = rise.saturating_sub(prev.credits.get(id).copied().unwrap_or(0));
        if let Some(credit) = fresh.get_mut(id) {
            let used = rise.min(*credit);
            rise -= used;
            *credit -= used;
        }
        let own_cpu_ns = now.own_cpu_ns.saturating_sub(before.own_cpu_ns);
        let bytes_written = now.bytes_written.saturating_sub(before.bytes_written);
        work.cpu_ns = work.cpu_ns.saturating_add(rise);
        work.bytes_written = work.bytes_written.saturating_add(bytes_written);
        if own_cpu_ns > 0 || bytes_written > 0 {
            work.members.push(MemberWork {
                pid: id.0,
                own_cpu_ns,
            });
        }
    }
    work
}

impl Tracker {
    /// What the job used during the latest tick, once measured.
    pub(crate) fn work(&self, key: &JobKey) -> Option<&Work> {
        self.samples.get(key)?.work.as_ref()
    }

    /// The job's sparkline, empty until it has been measured.
    pub(crate) fn trace(&self, key: &JobKey) -> String {
        let sample = self.samples.get(key);
        sample.map_or_else(String::new, |s| s.trace.iter().collect())
    }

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
                let mut prev = previous.remove(&job.key).filter(|p| {
                    leader_start.is_none()
                        || p.leader_start.is_none()
                        || p.leader_start == leader_start
                });
                let usage: HashMap<ProcId, Usage> = job
                    .members
                    .iter()
                    .filter_map(|m| Some(((m.pid, m.start_secs), usage_of(m.pid)?)))
                    .collect();
                let mut credits = prev
                    .as_ref()
                    .map(|p| exited_credits(p, &usage, &job.members))
                    .unwrap_or_default();
                let work = prev
                    .as_ref()
                    .filter(|_| !usage.is_empty())
                    .map(|p| measure(p, &usage, now.saturating_sub(p.at), &mut credits));
                let worked = work.as_ref().is_some_and(Work::counts);
                let mut trace = prev
                    .as_mut()
                    .map(|p| std::mem::take(&mut p.trace))
                    .unwrap_or_default();
                if let Some(work) = &work {
                    trace.push_back(work.level());
                    if trace.len() > TRACE_TICKS {
                        trace.pop_front();
                    }
                }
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
                } else if job.members.iter().any(|m| {
                    let id = (m.pid, m.start_secs);
                    !usage.contains_key(&id)
                        && !prev.as_ref().is_some_and(|p| p.usage.contains_key(&id))
                }) {
                    // A member unread this tick and last may be the one doing the work;
                    // one that just exited mid-read was read last tick.
                    Liveness::Unknown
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
                        parents: job
                            .members
                            .iter()
                            .map(|m| ((m.pid, m.start_secs), m.ppid))
                            .collect(),
                        credits,
                        work,
                        trace,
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
            ppid: 1,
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
                    own_cpu_ns: u.1 * MS,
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
        let all = [(20, 0, 0), (21, 0, 0), (30, 0, 0)];
        assert_eq!(tick(&mut t, 3, &j, &all), Liveness::Quiet(3));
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

    /// A job led by 20 with one child, 21.
    fn parent_and_child() -> (Job, Job) {
        let mut child = member(21, 20, 900);
        child.ppid = 20;
        let both = job(vec![member(20, 20, 900), child]);
        (both, job(vec![member(20, 20, 900)]))
    }

    #[test]
    fn an_exited_childs_cpu_is_not_counted_again_on_its_parent() {
        let mut t = Tracker::default();
        let (both, parent) = parent_and_child();
        tick(&mut t, 0, &both, &[(20, 100, 0), (21, 500, 0)]);
        assert_eq!(
            tick(&mut t, 1, &parent, &[(20, 600, 0)]),
            Liveness::Quiet(1)
        );
        // The credit is spent, so the same rise again is work.
        assert_eq!(
            tick(&mut t, 2, &parent, &[(20, 1100, 0)]),
            Liveness::Working
        );
    }

    #[test]
    fn a_parents_own_work_beyond_the_credit_counts() {
        let mut t = Tracker::default();
        let (both, parent) = parent_and_child();
        tick(&mut t, 0, &both, &[(20, 100, 0), (21, 500, 0)]);
        assert_eq!(tick(&mut t, 1, &parent, &[(20, 700, 0)]), Liveness::Working);
    }

    #[test]
    fn credit_lasts_for_the_next_tick_and_no_longer() {
        let (both, parent) = parent_and_child();
        let mut t = Tracker::default();
        tick(&mut t, 0, &both, &[(20, 100, 0), (21, 500, 0)]);
        tick(&mut t, 1, &parent, &[(20, 100, 0)]);
        assert_eq!(
            tick(&mut t, 2, &parent, &[(20, 600, 0)]),
            Liveness::Quiet(2)
        );
        let mut t = Tracker::default();
        tick(&mut t, 0, &both, &[(20, 100, 0), (21, 500, 0)]);
        tick(&mut t, 1, &parent, &[(20, 100, 0)]);
        tick(&mut t, 2, &parent, &[(20, 100, 0)]);
        assert_eq!(tick(&mut t, 3, &parent, &[(20, 600, 0)]), Liveness::Working);
    }

    #[test]
    fn a_child_reaped_before_its_usage_was_read_is_not_counted_again() {
        let mut t = Tracker::default();
        let (both, parent) = parent_and_child();
        tick(&mut t, 0, &both, &[(20, 100, 0), (21, 500, 0)]);
        assert_eq!(tick(&mut t, 1, &both, &[(20, 600, 0)]), Liveness::Quiet(1));
        assert_eq!(
            tick(&mut t, 2, &parent, &[(20, 600, 0)]),
            Liveness::Quiet(2)
        );
    }

    #[test]
    fn a_partly_unreadable_job_is_unknown_unless_the_rest_worked() {
        let mut t = Tracker::default();
        let j = job(vec![member(20, 20, 900), member(21, 20, 900)]);
        tick(&mut t, 0, &j, &[(20, 0, 0)]);
        assert_eq!(tick(&mut t, 1, &j, &[(20, 0, 0)]), Liveness::Unknown);
        assert_eq!(tick(&mut t, 2, &j, &[(20, 100, 0)]), Liveness::Working);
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

    #[test]
    fn the_trace_keeps_ten_levels_scaled_to_one_core() {
        let mut t = Tracker::default();
        let j = job(vec![member(20, 20, 900)]);
        tick(&mut t, 0, &j, &[(20, 0, 0)]);
        assert_eq!(t.trace(&j.key), "");
        // No CPU, a trace of it, half a core, a whole core and two cores.
        let mut cpu = 0;
        for (secs, rise) in [0, 1, 500, 1000, 2000].into_iter().enumerate() {
            cpu += rise;
            tick(&mut t, secs as u64 + 1, &j, &[(20, cpu, 0)]);
        }
        assert_eq!(t.trace(&j.key), "▁▂▅██");
        for secs in 6..13 {
            tick(&mut t, secs, &j, &[(20, cpu, 0)]);
        }
        assert_eq!(t.trace(&j.key), "▅██▁▁▁▁▁▁▁");
        let reused = job(vec![member(20, 20, 1001)]);
        tick(&mut t, 13, &reused, &[(20, 0, 0)]);
        assert_eq!(t.trace(&j.key), "");
    }
}
