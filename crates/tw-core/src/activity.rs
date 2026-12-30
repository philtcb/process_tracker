//! What each job is doing right now: its phase, sparkline and progress through a file.

use std::collections::HashMap;

use crate::record::OpenFiles;
use crate::select::Job;
use crate::tracker::{Liveness, Tracker, Work};

/// Files smaller than this get no progress bar.
const MIN_PROGRESS_BYTES: u64 = 1_000_000;
/// A position that has not risen for this many ticks is no longer progress.
const PROGRESS_TICKS: u32 = 3;

/// The kind of work a working job is doing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Several processes below the leader are busy, mostly running this program.
    Building {
        program: String,
        count: usize,
    },
    Downloading,
    WritingFiles,
    Computing,
}

/// What `tw top` shows about one job besides its liveness.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Activity {
    /// CPU use over recent ticks, one block character each.
    pub trace: String,
    pub phase: Option<Phase>,
    /// Whole percent of the way through the largest file being read.
    pub percent: Option<u8>,
}

/// An open file of one process, which a reused pid or descriptor does not share.
type FileId = (i32, i64, i32, u32, u64);

/// Where reading had got to, and how many ticks ago it last moved on.
#[derive(Clone, Copy)]
struct Reading {
    position: u64,
    since_rise: Option<u32>,
}

/// Follows the files each job is reading from one tick to the next.
#[derive(Default)]
pub struct ActivityTracker {
    reading: HashMap<FileId, Reading>,
}

/// The program most of the busy members below the leader run, if at least two are busy.
fn building<'a>(
    job: &Job,
    work: &Work,
    name_of: &impl Fn(i32) -> Option<&'a str>,
) -> Option<Phase> {
    let busy: Vec<_> = work
        .members
        .iter()
        .filter(|m| m.pid != job.pid && m.own_cpu_ns > 0)
        .collect();
    if busy.len() < 2 {
        return None;
    }
    // Each program's busy processes and the CPU they used between them.
    let mut counts: HashMap<&str, (usize, u64)> = HashMap::new();
    for member in busy {
        if let Some(name) = name_of(member.pid) {
            let entry = counts.entry(name).or_default();
            entry.0 += 1;
            entry.1 += member.own_cpu_ns;
        }
    }
    // A full tie goes to the first name in order, so the label does not flicker.
    let (program, (count, _)) = counts
        .into_iter()
        .max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(a.0)))?;
    Some(Phase::Building {
        program: program.to_string(),
        count,
    })
}

/// The first phase whose rule the job's latest tick meets.
fn phase_of<'a>(
    job: &Job,
    work: &Work,
    open: &HashMap<i32, OpenFiles>,
    name_of: &impl Fn(i32) -> Option<&'a str>,
) -> Option<Phase> {
    if let Some(phase) = building(job, work, name_of) {
        return Some(phase);
    }
    let connected = |pid| open.get(&pid).is_some_and(|o| o.tcp_connections > 0);
    if work.members.iter().any(|m| connected(m.pid)) {
        return Some(Phase::Downloading);
    }
    if work.bytes_written > 0 {
        return Some(Phase::WritingFiles);
    }
    let leader = work.members.iter().find(|m| m.pid == job.pid)?;
    (leader.own_cpu_ns > 0 && leader.own_cpu_ns >= work.cpu_ns.div_ceil(2))
        .then_some(Phase::Computing)
}

impl ActivityTracker {
    /// Returns what each job is doing, in order; call after `Tracker::tick` with its result.
    ///
    /// `open_of` is asked once for each member of each job.
    pub fn tick<'a>(
        &mut self,
        tracker: &Tracker,
        jobs: &[Job],
        liveness: &[Liveness],
        open_of: impl Fn(i32) -> Option<OpenFiles>,
        name_of: impl Fn(i32) -> Option<&'a str>,
    ) -> Vec<Activity> {
        let previous = std::mem::take(&mut self.reading);
        jobs.iter()
            .zip(liveness)
            .map(|(job, liveness)| {
                let mut open = HashMap::new();
                // The size and position of the largest file being read through.
                let mut largest: Option<(u64, u64)> = None;
                for member in &job.members {
                    let Some(files) = open_of(member.pid) else {
                        // An unreadable tick ages the history instead of losing it.
                        let same = |id: &FileId| (id.0, id.1) == (member.pid, member.start_secs);
                        for (id, before) in previous.iter().filter(|(id, _)| same(id)) {
                            let since_rise = before.since_rise.map(|n| n.saturating_add(1));
                            self.reading.insert(
                                *id,
                                Reading {
                                    since_rise,
                                    ..*before
                                },
                            );
                        }
                        continue;
                    };
                    for file in &files.reading {
                        let id = (
                            member.pid,
                            member.start_secs,
                            file.fd,
                            file.device,
                            file.inode,
                        );
                        let since_rise = previous.get(&id).and_then(|before| {
                            if file.position > before.position {
                                Some(0)
                            } else if file.position < before.position {
                                None
                            } else {
                                before.since_rise.map(|n| n.saturating_add(1))
                            }
                        });
                        self.reading.insert(
                            id,
                            Reading {
                                position: file.position,
                                since_rise,
                            },
                        );
                        let moving = since_rise.is_some_and(|n| n < PROGRESS_TICKS);
                        if moving
                            && file.size >= MIN_PROGRESS_BYTES
                            && file.position > 0
                            && file.position < file.size
                        {
                            largest = largest.max(Some((file.size, file.position)));
                        }
                    }
                    open.insert(member.pid, files);
                }
                let phase = tracker
                    .work(&job.key)
                    .filter(|_| *liveness == Liveness::Working)
                    .and_then(|work| phase_of(job, work, &open, &name_of));
                Activity {
                    trace: tracker.trace(&job.key),
                    phase,
                    percent: largest.map(|(size, position)| {
                        (u128::from(position) * 100 / u128::from(size)) as u8
                    }),
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::record::OpenFile;
    use crate::select::{JobKey, Member};
    use crate::tracker::Usage;

    const MS: u64 = 1_000_000;
    const MB: u64 = 1_000_000;

    /// A job led by 20 with the given other members.
    fn job(others: &[i32]) -> Job {
        let member = |pid| Member {
            pid,
            ppid: 20,
            pgid: 20,
            start_secs: 900,
            stopped: false,
        };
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
            members: std::iter::once(20)
                .chain(others.iter().copied())
                .map(member)
                .collect(),
        }
    }

    fn name(pid: i32) -> Option<&'static str> {
        Some(match pid {
            20 => "make",
            21 | 22 => "cc1",
            _ => "ld",
        })
    }

    /// The phase after one tick in which each `(pid, own_cpu_ms, bytes)` rose from nothing.
    fn phase(used: &[(i32, u64, u64)], connected: &[i32]) -> Option<Phase> {
        let others: Vec<i32> = used.iter().map(|u| u.0).filter(|&p| p != 20).collect();
        let j = job(&others);
        let mut tracker = Tracker::default();
        let mut liveness = Vec::new();
        for tick in 0..2 {
            liveness = tracker.tick(
                Duration::from_secs(tick),
                1000 + tick as i64,
                std::slice::from_ref(&j),
                |pid| {
                    let &(_, cpu, bytes) = used.iter().find(|u| u.0 == pid)?;
                    Some(Usage {
                        cpu_ns: tick * cpu * MS,
                        own_cpu_ns: tick * cpu * MS,
                        bytes_written: tick * bytes,
                    })
                },
            );
        }
        let open = |pid| {
            Some(OpenFiles {
                reading: Vec::new(),
                tcp_connections: usize::from(connected.contains(&pid)),
            })
        };
        let mut activity = ActivityTracker::default().tick(
            &tracker,
            std::slice::from_ref(&j),
            &liveness,
            open,
            name,
        );
        activity.remove(0).phase
    }

    fn building_of(program: &str, count: usize) -> Option<Phase> {
        Some(Phase::Building {
            program: program.into(),
            count,
        })
    }

    #[test]
    fn two_busy_members_below_the_leader_are_building() {
        let used = [(20, 10, 5), (21, 100, 5), (22, 100, 0), (23, 100, 0)];
        assert_eq!(phase(&used, &[21]), building_of("cc1", 2));
        assert_eq!(
            phase(&[(21, 100, 0), (23, 100, 0)], &[]),
            building_of("cc1", 1)
        );
        // One busy child, or a child that only writes, is not a build.
        assert_eq!(
            phase(&[(20, 100, 0), (21, 100, 0)], &[]),
            Some(Phase::Computing)
        );
        assert_eq!(
            phase(&[(21, 100, 0), (22, 0, 9)], &[]),
            Some(Phase::WritingFiles)
        );
    }

    #[test]
    fn a_busy_connected_member_is_downloading_before_writing() {
        let used = [(20, 100, 9)];
        assert_eq!(phase(&used, &[20]), Some(Phase::Downloading));
        assert_eq!(phase(&[(20, 0, 9)], &[20]), Some(Phase::Downloading));
        // An idle member's connection says nothing.
        assert_eq!(
            phase(&[(20, 100, 9), (21, 0, 0)], &[21]),
            Some(Phase::WritingFiles)
        );
    }

    #[test]
    fn written_bytes_come_before_computing() {
        assert_eq!(phase(&[(20, 900, 1)], &[]), Some(Phase::WritingFiles));
        assert_eq!(phase(&[(20, 900, 0)], &[]), Some(Phase::Computing));
    }

    #[test]
    fn computing_needs_the_leader_to_use_half_the_cpu() {
        assert_eq!(
            phase(&[(20, 100, 0), (21, 100, 0)], &[]),
            Some(Phase::Computing)
        );
        assert_eq!(phase(&[(20, 99, 0), (21, 100, 0)], &[]), None);
    }

    #[test]
    fn a_job_that_is_not_working_has_no_phase() {
        assert_eq!(phase(&[(20, 0, 0)], &[20]), None);
        // Work too small to count as working.
        assert_eq!(phase(&[(20, 5, 0)], &[20]), None);
    }

    /// The percentages over ticks in which the job reads the given `(position, size)` files.
    fn percents(ticks: &[&[(u64, u64)]]) -> Vec<Option<u8>> {
        let j = job(&[]);
        let mut activity = ActivityTracker::default();
        ticks
            .iter()
            .map(|files| {
                let open = |_| {
                    let reading = files
                        .iter()
                        .enumerate()
                        .map(|(i, &(position, size))| OpenFile {
                            fd: i as i32,
                            device: 1,
                            inode: i as u64,
                            position,
                            size,
                        })
                        .collect();
                    Some(OpenFiles {
                        reading,
                        tcp_connections: 0,
                    })
                };
                let tracker = Tracker::default();
                let jobs = std::slice::from_ref(&j);
                activity.tick(&tracker, jobs, &[Liveness::Quiet(1)], open, name)[0].percent
            })
            .collect()
    }

    #[test]
    fn a_bar_needs_a_position_that_rose_within_three_ticks() {
        let at = |mb| [(mb * MB, 10 * MB)];
        let (one, two) = (at(1), at(2));
        assert_eq!(
            percents(&[&one, &two, &two, &two, &two, &one, &one]),
            [None, Some(20), Some(20), Some(20), None, None, None]
        );
    }

    #[test]
    fn an_unreadable_tick_keeps_the_read_history() {
        let j = job(&[]);
        let mut activity = ActivityTracker::default();
        let mut percent = |position: Option<u64>| {
            let open = |_| {
                Some(OpenFiles {
                    reading: vec![OpenFile {
                        fd: 3,
                        device: 1,
                        inode: 1,
                        position: position?,
                        size: 10 * MB,
                    }],
                    tcp_connections: 0,
                })
            };
            let jobs = std::slice::from_ref(&j);
            let tracker = Tracker::default();
            activity.tick(&tracker, jobs, &[Liveness::Working], open, name)[0].percent
        };
        assert_eq!(percent(Some(MB)), None);
        assert_eq!(percent(None), None);
        assert_eq!(percent(Some(2 * MB)), Some(20));
    }

    #[test]
    fn a_tie_between_programs_goes_to_the_busier_one() {
        let used = [(21, 10, 0), (22, 10, 0), (23, 90, 0), (24, 90, 0)];
        assert_eq!(phase(&used, &[]), building_of("ld", 2));
    }

    #[test]
    fn a_bar_needs_a_large_file_partly_read() {
        let small = percents(&[&[(1, MB - 1)], &[(2, MB - 1)]]);
        assert_eq!(small, [None, None]);
        assert_eq!(percents(&[&[(0, MB)], &[(0, MB)]]), [None, None]);
        assert_eq!(percents(&[&[(1, MB)], &[(MB, MB)]]), [None, None]);
        assert_eq!(percents(&[&[(1, MB)], &[(MB - 1, MB)]]), [None, Some(99)]);
    }

    #[test]
    fn the_largest_moving_file_gives_the_percentage() {
        let before = [(MB, 10 * MB), (MB, 40 * MB), (MB, 90 * MB)];
        let after = [(5 * MB, 10 * MB), (10 * MB, 40 * MB), (MB, 90 * MB)];
        assert_eq!(percents(&[&before, &after]), [None, Some(25)]);
    }
}
