//! The facts shown in `tw top`'s details panel about the selected job.

use std::collections::{BTreeSet, VecDeque};
use std::path::{Path, PathBuf};

use crate::activity::Phase;
use crate::command::masked_command;
use crate::format::width;
use crate::record::{ProcDetails, Snapshot};
use crate::select::{Job, JobKey};
use crate::steps::Finished;
use crate::tracker::{Tracker, Work, TRACE_TICKS};

/// How many connections the panel lists.
const PEERS_SHOWN: usize = 5;
/// How many processes a build lists.
const CHILDREN_SHOWN: usize = 8;

/// What the job's phase is doing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum PanelBody {
    /// The job has no phase.
    #[default]
    Nothing,
    Writing {
        folder: Option<String>,
        files: usize,
        bytes_per_sec: Option<u64>,
    },
    Downloading {
        /// `IP:port state` of the first few connections.
        peers: Vec<String>,
        total: usize,
    },
    Building {
        /// Name and CPU % of each process below the leader, busiest first.
        children: Vec<String>,
        /// How many steps of each program have finished.
        finished: Vec<String>,
    },
    Computing {
        cpu_percent: Option<u64>,
        threads: Option<u32>,
        memory: Option<u64>,
        /// None until memory has been read twice.
        growing: Option<bool>,
    },
}

/// The details panel of one job.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Panel {
    /// The leader's CPU, memory, threads and pid.
    pub process: String,
    /// The leader's command line with anything secret hidden.
    pub command: Option<String>,
    pub body: PanelBody,
}

/// Formats a number of bytes in decimal units.
fn format_bytes(bytes: u64) -> String {
    match bytes {
        0..=999 => format!("{bytes} B"),
        1_000..=999_999 => format!("{} KB", bytes / 1_000),
        1_000_000..=999_999_999 => format!("{} MB", bytes / 1_000_000),
        _ => format!("{:.1} GB", bytes as f64 / 1e9),
    }
}

/// Formats a number of threads.
fn thread_count(threads: u32) -> String {
    let noun = if threads == 1 { "thread" } else { "threads" };
    format!("{threads} {noun}")
}

/// The deepest folder that holds every one of the files.
fn common_folder(files: &BTreeSet<&PathBuf>) -> Option<String> {
    let mut folders = files.iter().filter_map(|f| f.parent());
    let mut common: &Path = folders.next()?;
    for folder in folders {
        while !folder.starts_with(common) {
            common = common.parent()?;
        }
    }
    Some(common.display().to_string())
}

/// Follows the selected job's memory while its panel is open.
#[derive(Default)]
pub struct PanelTracker {
    job: Option<JobKey>,
    /// The job's memory on recent reads, oldest first.
    memory: VecDeque<u64>,
}

impl PanelTracker {
    /// Reads the panel of one job; call once when it opens and then once a tick.
    ///
    /// `details_of` is asked once for each member of the job.
    pub fn read(
        &mut self,
        tracker: &Tracker,
        job: &Job,
        phase: Option<&Phase>,
        finished: &[Finished],
        snapshot: &Snapshot,
        details_of: impl Fn(i32) -> Option<ProcDetails>,
    ) -> Panel {
        if self.job != Some(job.key) {
            self.job = Some(job.key);
            self.memory.clear();
        }
        let details: Vec<(i32, ProcDetails)> = job
            .members
            .iter()
            .filter_map(|m| Some((m.pid, details_of(m.pid)?)))
            .collect();
        let memory: Option<u64> =
            (!details.is_empty()).then(|| details.iter().map(|d| d.1.memory).sum());
        if let Some(memory) = memory {
            self.memory.push_back(memory);
            if self.memory.len() > TRACE_TICKS + 1 {
                self.memory.pop_front();
            }
        }
        let work = tracker.work(&job.key);
        let own_percent = |pid: i32| {
            work.map(|w| {
                let found = w.members.iter().find(|m| m.pid == pid);
                w.percent(found.map_or(0, |m| m.own_cpu_ns))
            })
        };
        let leader = snapshot.procs.iter().find(|p| p.pid == job.pid);

        let mut process = Vec::new();
        process.extend(own_percent(job.pid).map(|p| format!("CPU {p}%")));
        if let Some((_, d)) = details.iter().find(|d| d.0 == job.pid) {
            process.push(format_bytes(d.memory));
            process.push(thread_count(d.threads));
        }
        process.push(format!("pid {}", job.pid));

        let body = match phase {
            None => PanelBody::Nothing,
            Some(Phase::WritingFiles) => {
                // A file shared with a child is one file.
                let files: BTreeSet<&PathBuf> = details.iter().flat_map(|d| &d.1.writing).collect();
                PanelBody::Writing {
                    folder: common_folder(&files),
                    files: files.len(),
                    bytes_per_sec: work.map(Work::bytes_per_sec),
                }
            }
            Some(Phase::Downloading) => {
                let mut seen = BTreeSet::new();
                let mut peers: Vec<_> = details
                    .iter()
                    .flat_map(|d| &d.1.peers)
                    .filter(|p| seen.insert(p.socket))
                    .collect();
                peers.sort_by_key(|p| p.state != "established");
                PanelBody::Downloading {
                    total: peers.len(),
                    peers: peers
                        .iter()
                        .take(PEERS_SHOWN)
                        .map(|p| format!("{} {}", p.address, p.state))
                        .collect(),
                }
            }
            Some(Phase::Building { .. }) => {
                let mut children: Vec<(u64, i32, &str)> = job
                    .members
                    .iter()
                    .filter(|m| m.pid != job.pid)
                    .filter_map(|m| snapshot.procs.iter().find(|p| p.pid == m.pid))
                    .map(|p| (own_percent(p.pid).unwrap_or(0), p.pid, p.comm.as_str()))
                    .collect();
                children.sort_by_key(|c| (std::cmp::Reverse(c.0), c.1));
                PanelBody::Building {
                    children: children
                        .iter()
                        .take(CHILDREN_SHOWN)
                        .map(|(percent, _, name)| format!("{name} {percent}%"))
                        .collect(),
                    finished: finished
                        .iter()
                        .map(|f| format!("{} ×{}", f.program, f.count))
                        .collect(),
                }
            }
            Some(Phase::Computing) => PanelBody::Computing {
                cpu_percent: work.map(|w| w.percent(w.cpu_ns)),
                threads: (!details.is_empty()).then(|| details.iter().map(|d| d.1.threads).sum()),
                memory,
                // A rise of under 1% is noise.
                growing: match (self.memory.front(), self.memory.back()) {
                    (Some(&first), Some(&last)) if self.memory.len() > 1 => {
                        Some(last > first + first / 100)
                    }
                    _ => None,
                },
            },
        };
        Panel {
            process: process.join(" · "),
            command: leader.and_then(|p| masked_command(&p.argv)),
            body,
        }
    }
}

impl PanelBody {
    /// The phase's lines for a box `width` columns wide inside.
    pub(crate) fn lines(&self, width: usize) -> Vec<String> {
        match self {
            PanelBody::Nothing => Vec::new(),
            PanelBody::Writing {
                folder,
                files,
                bytes_per_sec,
            } => {
                let noun = if *files == 1 { "file" } else { "files" };
                let mut counts = format!("{files} {noun} open for writing");
                if let Some(speed) = bytes_per_sec {
                    counts.push_str(&format!(" · disk {}/s", format_bytes(*speed)));
                }
                let into = folder.iter().map(|f| format!("Writing into {f}"));
                into.chain([counts]).collect()
            }
            PanelBody::Downloading { peers, total } => {
                let noun = if *total == 1 {
                    "connection"
                } else {
                    "connections"
                };
                let mut lines = vec![format!("{total} TCP {noun}")];
                lines.extend(flow(peers, width, 4));
                lines
            }
            PanelBody::Building { children, finished } => {
                let mut lines = flow(children, width, 4);
                if !finished.is_empty() {
                    lines.push(format!("Finished  {}", finished.join(" · ")));
                }
                lines
            }
            PanelBody::Computing {
                cpu_percent,
                threads,
                memory,
                growing,
            } => {
                let mut parts = Vec::new();
                parts.extend(cpu_percent.map(|p| format!("CPU {p}%")));
                parts.extend(threads.map(thread_count));
                parts.extend(memory.map(format_bytes));
                parts.extend(growing.map(|g| {
                    let word = if g { "growing" } else { "not growing" };
                    format!("memory {word}")
                }));
                vec![parts.join(" · ")]
            }
        }
    }
}

/// Packs items side by side into at most `max` lines of `room` columns.
fn flow(items: &[String], room: usize, max: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for item in items {
        match lines.last_mut() {
            Some(line) if width(line) + 3 + width(item) <= room => {
                line.push_str(" · ");
                line.push_str(item);
            }
            _ => lines.push(item.clone()),
        }
    }
    lines.truncate(max);
    lines
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::record::{ProcRecord, TcpPeer};
    use crate::select::Member;
    use crate::tracker::Usage;

    const MS: u64 = 1_000_000;

    fn job() -> Job {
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
            members: vec![member(20), member(21), member(22)],
        }
    }

    fn snapshot() -> Snapshot {
        let proc = |pid, comm: &str| ProcRecord {
            pid,
            comm: comm.into(),
            argv: vec![comm.into(), "--token".into(), "s3cret".into()],
            ..Default::default()
        };
        Snapshot {
            procs: vec![proc(20, "make"), proc(21, "cc1"), proc(22, "ld")],
            now_secs: 1000,
        }
    }

    /// A tracker that saw 20, 21 and 22 use 10, 500 and 900 ms and write 3 MB in one second.
    fn tracker() -> Tracker {
        let mut tracker = Tracker::default();
        for tick in 0..2u64 {
            tracker.tick(Duration::from_secs(tick), 1000, &[job()], |pid| {
                let ms = match pid {
                    20 => 10,
                    21 => 500,
                    _ => 900,
                };
                Some(Usage {
                    cpu_ns: tick * ms * MS,
                    own_cpu_ns: tick * ms * MS,
                    bytes_written: tick * 1_000_000,
                })
            });
        }
        tracker
    }

    fn details(pid: i32) -> Option<ProcDetails> {
        let peer = |socket, address: &str, state| TcpPeer {
            socket,
            address: address.parse().expect("address"),
            state,
        };
        Some(ProcDetails {
            memory: 10_000_000,
            threads: 2,
            writing: vec![format!("/w/out/{pid}/a.o").into(), "/w/out/log".into()],
            peers: vec![
                peer(1, "10.0.0.1:80", "close wait"),
                peer(pid as u64, "[::1]:443", "established"),
            ],
        })
    }

    fn read(phase: Option<Phase>) -> Panel {
        let finished = [Finished::sample("cc1", 3, 1)];
        PanelTracker::default().read(
            &tracker(),
            &job(),
            phase.as_ref(),
            &finished,
            &snapshot(),
            details,
        )
    }

    #[test]
    fn every_panel_has_the_process_and_masked_command() {
        let panel = read(None);
        assert_eq!(panel.process, "CPU 1% · 10 MB · 2 threads · pid 20");
        assert_eq!(panel.command.as_deref(), Some("make --token •••"));
        assert_eq!(panel.body, PanelBody::Nothing);
        assert!(panel.body.lines(80).is_empty());
    }

    #[test]
    fn writing_shows_the_folder_files_and_speed() {
        assert_eq!(
            read(Some(Phase::WritingFiles)).body.lines(80),
            [
                "Writing into /w/out",
                "4 files open for writing · disk 3 MB/s",
            ]
        );
    }

    #[test]
    fn downloading_lists_each_connection_once() {
        assert_eq!(
            read(Some(Phase::Downloading)).body.lines(30),
            [
                "4 TCP connections",
                "[::1]:443 established",
                "[::1]:443 established",
                "[::1]:443 established",
                "10.0.0.1:80 close wait",
            ]
        );
    }

    #[test]
    fn building_lists_children_busiest_first_and_finished_counts() {
        let phase = Phase::Building {
            program: "cc1".into(),
            count: 2,
        };
        assert_eq!(
            read(Some(phase)).body.lines(80),
            ["ld 90% · cc1 50%", "Finished  cc1 ×3"]
        );
    }

    #[test]
    fn one_thread_is_singular() {
        assert_eq!(thread_count(1), "1 thread");
        assert_eq!(thread_count(2), "2 threads");
        let body = PanelBody::Computing {
            cpu_percent: None,
            threads: Some(1),
            memory: None,
            growing: None,
        };
        assert_eq!(body.lines(80), ["1 thread"]);
    }

    #[test]
    fn computing_says_whether_memory_grew() {
        let mut panels = PanelTracker::default();
        let mut read = |memory| {
            let one = |_| {
                Some(ProcDetails {
                    memory,
                    threads: 1,
                    ..Default::default()
                })
            };
            let phase = Some(&Phase::Computing);
            let panel = panels.read(&tracker(), &job(), phase, &[], &snapshot(), one);
            panel.body.lines(80).join("\n")
        };
        assert_eq!(read(1_000_000), "CPU 141% · 3 threads · 3 MB");
        assert!(read(1_000_000).ends_with("memory not growing"));
        assert!(read(2_000_000).ends_with("memory growing"));
        // Ten ticks after the rise, the old level is out of the window.
        for _ in 0..10 {
            read(2_000_000);
        }
        assert!(read(2_000_000).ends_with("memory not growing"));
    }
}
