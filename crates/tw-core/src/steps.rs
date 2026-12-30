//! The commands running under each job, and the ones that have finished.

use std::collections::{HashMap, HashSet};

use crate::ignore::{is_ignored, is_tw_top};
use crate::record::{ProcRecord, Snapshot};
use crate::select::{stand_in, Job, JobKey, Tree, MIN_AGE_SECS};
use crate::title::title;
use crate::unwrap::{program_name, split_rewritten, strip_wrappers, unwrap, Command};

/// Shells that only glue other commands together.
const PLAIN_SHELLS: &[&str] = &["sh", "bash", "zsh"];
/// Wrappers that are not a command of their own when nothing follows them.
const BARE_WRAPPERS: &[&str] = &["sudo", "env", "time", "nice", "nohup", "npx"];

/// One command running under a job.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub pid: i32,
    pub start_secs: i64,
    /// The step this one runs under; None when it runs directly under the job.
    pub parent: Option<i32>,
    /// What steps are grouped by: the program or script name.
    pub program: String,
    pub title: String,
    pub elapsed_secs: i64,
    /// The name of the step's folder, when that folder is not the job's.
    pub folder: Option<String>,
}

/// Finished steps of one job that ran the same program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finished {
    pub program: String,
    pub title: String,
    pub count: usize,
    /// How long the longest of them ran.
    pub secs: i64,
    pub folder: Option<String>,
    done_at: i64,
    newest_start: i64,
}

#[cfg(test)]
impl Finished {
    /// A finished entry for drawing tests.
    pub(crate) fn sample(title: &str, count: usize, secs: i64) -> Self {
        Finished {
            program: title.split(' ').next().unwrap_or(title).into(),
            title: title.into(),
            count,
            secs,
            folder: None,
            done_at: 0,
            newest_start: 0,
        }
    }
}

/// Everything listed under one job.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JobSteps {
    pub running: Vec<Step>,
    /// Most recently finished first.
    pub finished: Vec<Finished>,
}

/// What one process is running.
struct Running {
    command: Command,
    program: String,
    /// True for a plain shell or a wrapper with nothing to wrap.
    glue: bool,
}

/// Reads a process's argv, falling back to its short name when argv is unreadable.
fn running(p: &ProcRecord) -> Running {
    let argv = split_rewritten(&p.argv);
    let (command, name) = match strip_wrappers(&argv).first() {
        Some(first) => (unwrap(&argv), program_name(first)),
        None => {
            let command = Command::Plain {
                program: p.comm.clone(),
                args: Vec::new(),
            };
            (command, p.comm.clone())
        }
    };
    let shell = PLAIN_SHELLS.contains(&name.as_str())
        && (p.argv.is_empty() || matches!(command, Command::OneLiner(_) | Command::Repl));
    let glue = shell || BARE_WRAPPERS.contains(&name.as_str());
    let program = match &command {
        Command::Plain { program, .. } => program.clone(),
        Command::Script { name, .. } => name.clone(),
        Command::OneLiner(label) => label.clone(),
        Command::Repl => name,
    };
    Running {
        command,
        program,
        glue,
    }
}

fn is_hidden(command: &Command) -> bool {
    match command {
        Command::Plain { program, args } => is_ignored(program) || is_tw_top(program, args),
        Command::Script { name, .. } => is_ignored(name),
        _ => false,
    }
}

/// The steps of one job, parents before their children.
fn job_steps(tree: &Tree, now_secs: i64, job: &Job) -> Vec<Step> {
    let leader = tree.by_pid.get(&job.pid).copied();
    let job_program = leader.map(|p| running(p).program);
    let titled_program = leader
        .and_then(|p| stand_in(p, tree))
        .map(|p| running(p).program);
    let job_cwd = leader.and_then(|p| {
        p.cwd
            .as_deref()
            .or_else(|| tree.by_pid.get(&p.ppid).and_then(|up| up.cwd.as_deref()))
    });
    let mut members: Vec<(&ProcRecord, Vec<&ProcRecord>)> = job
        .members
        .iter()
        .filter(|m| m.pid != job.pid)
        .filter_map(|m| tree.by_pid.get(&m.pid).copied())
        .map(|p| (p, tree.ancestors(p.pid)))
        .collect();
    members.sort_by_key(|(p, above)| (above.len(), p.start_secs, p.pid));

    let mut steps: Vec<Step> = Vec::new();
    // For each member, the index of the step at or above it.
    let mut nearest: HashMap<i32, Option<usize>> = HashMap::new();
    for (p, above) in members {
        let parent = above
            .iter()
            .find_map(|a| nearest.get(&a.pid))
            .copied()
            .flatten();
        let found = running(p);
        let repeats = job_program.as_ref() == Some(&found.program)
            || titled_program.as_ref() == Some(&found.program)
            || parent.is_some_and(|i| steps[i].program == found.program);
        let young = now_secs - p.start_secs < MIN_AGE_SECS;
        if young || found.glue || repeats || is_hidden(&found.command) {
            nearest.insert(p.pid, parent);
            continue;
        }
        let folder = match (p.cwd.as_deref(), job_cwd) {
            (Some(own), Some(job_dir)) if own != job_dir => own
                .file_name()
                .map(|name| name.to_string_lossy().into_owned()),
            _ => None,
        };
        let text = match found.command {
            Command::Repl => found.program.clone(),
            ref command => title(command, None),
        };
        nearest.insert(p.pid, Some(steps.len()));
        steps.push(Step {
            pid: p.pid,
            start_secs: p.start_secs,
            parent: parent.map(|i| steps[i].pid),
            program: found.program,
            title: text,
            elapsed_secs: (now_secs - p.start_secs).max(0),
            folder,
        });
    }
    steps
}

/// The running steps of each job, in job order.
pub fn build_steps(snapshot: &Snapshot, jobs: &[Job]) -> Vec<Vec<Step>> {
    let tree = Tree::new(&snapshot.procs);
    jobs.iter()
        .map(|job| job_steps(&tree, snapshot.now_secs, job))
        .collect()
}

/// One process of a job in its raw tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeProcess {
    /// How many of the job's processes are above it.
    pub depth: usize,
    /// The kernel's name for it, never its arguments.
    pub name: String,
    pub pid: i32,
}

/// Every process of a job, each followed by its children, oldest first.
pub fn process_tree(snapshot: &Snapshot, job: &Job) -> Vec<TreeProcess> {
    let inside: HashSet<i32> = job.members.iter().map(|m| m.pid).collect();
    let mut procs: Vec<&ProcRecord> = snapshot
        .procs
        .iter()
        .filter(|p| inside.contains(&p.pid))
        .collect();
    procs.sort_by_key(|p| (p.start_secs, p.pid));
    let mut children: HashMap<i32, Vec<&ProcRecord>> = HashMap::new();
    let mut stack: Vec<(usize, &ProcRecord)> = Vec::new();
    for &p in &procs {
        if p.ppid != p.pid && inside.contains(&p.ppid) {
            children.entry(p.ppid).or_default().push(p);
        } else {
            stack.push((0, p));
        }
    }
    stack.reverse();
    let mut tree = Vec::new();
    while let Some((depth, p)) = stack.pop() {
        tree.push(TreeProcess {
            depth,
            name: p.comm.clone(),
            pid: p.pid,
        });
        // Taken out, so a loop of parents cannot repeat.
        let below = children.remove(&p.pid).unwrap_or_default();
        stack.extend(below.into_iter().rev().map(|c| (depth + 1, c)));
    }
    tree
}

/// A process identity that a reused pid does not share.
type ProcId = (i32, i64);

/// What is remembered about one job's steps between ticks.
#[derive(Default)]
struct Memory {
    leader_start: Option<i64>,
    /// Steps still alive, with the last time each was seen.
    seen: HashMap<ProcId, (Step, i64)>,
    finished: HashMap<String, Finished>,
}

impl Memory {
    /// Adds a step that has exited to the finished ones.
    fn finish(&mut self, step: Step, last_seen: i64, now_secs: i64) {
        let secs = (last_seen - step.start_secs).max(0);
        match self.finished.get_mut(&step.program) {
            Some(group) => {
                group.count += 1;
                group.secs = group.secs.max(secs);
                group.done_at = now_secs;
                group.newest_start = group.newest_start.max(step.start_secs);
                if group.folder != step.folder {
                    group.folder = None;
                }
            }
            None => {
                let group = Finished {
                    program: step.program.clone(),
                    title: step.title,
                    count: 1,
                    secs,
                    folder: step.folder,
                    done_at: now_secs,
                    newest_start: step.start_secs,
                };
                self.finished.insert(step.program, group);
            }
        }
    }
}

/// Keeps finished steps listed for as long as their job is.
#[derive(Default)]
pub struct StepTracker {
    jobs: HashMap<JobKey, Memory>,
}

impl StepTracker {
    /// Takes each job's running steps and adds its finished ones, forgetting jobs no longer listed.
    pub fn tick(
        &mut self,
        snapshot: &Snapshot,
        jobs: &[Job],
        steps: Vec<Vec<Step>>,
    ) -> Vec<JobSteps> {
        let now_secs = snapshot.now_secs;
        let alive: HashSet<ProcId> = snapshot
            .procs
            .iter()
            .map(|p| (p.pid, p.start_secs))
            .collect();
        let mut previous = std::mem::take(&mut self.jobs);
        jobs.iter()
            .zip(steps)
            .map(|(job, running)| {
                let leader_start = job
                    .members
                    .iter()
                    .find(|m| m.pid == job.key.pgid)
                    .map(|m| m.start_secs);
                // A new start time on the leader's pid means the pid was reused.
                let mut memory = previous
                    .remove(&job.key)
                    .filter(|p| {
                        leader_start.is_none()
                            || p.leader_start.is_none()
                            || p.leader_start == leader_start
                    })
                    .unwrap_or_default();
                memory.leader_start = leader_start.or(memory.leader_start);

                let listed: HashSet<ProcId> =
                    running.iter().map(|s| (s.pid, s.start_secs)).collect();
                for (id, (step, last_seen)) in std::mem::take(&mut memory.seen) {
                    if listed.contains(&id) {
                        continue;
                    }
                    if alive.contains(&id) {
                        // Still running, in the job or not, so it has not finished yet.
                        memory.seen.insert(id, (step, now_secs));
                    } else {
                        memory.finish(step, last_seen, now_secs);
                    }
                }
                for step in &running {
                    let id = (step.pid, step.start_secs);
                    memory.seen.insert(id, (step.clone(), now_secs));
                }

                let mut finished: Vec<Finished> = memory.finished.values().cloned().collect();
                finished.sort_by(|a, b| {
                    (b.done_at, b.newest_start, &a.program).cmp(&(
                        a.done_at,
                        a.newest_start,
                        &b.program,
                    ))
                });
                self.jobs.insert(job.key, memory);
                JobSteps { running, finished }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::Tty;
    use crate::select::select_jobs;
    use std::path::{Path, PathBuf};

    fn proc(pid: i32, ppid: i32, start: i64, argv: &str, comm: &str) -> ProcRecord {
        ProcRecord {
            pid,
            ppid,
            uid: 501,
            pgid: if pid == 10 { 10 } else { 20 },
            tpgid: 20,
            tty: Some(Tty {
                dev: 7,
                name: "ttys003".into(),
            }),
            start_secs: start,
            argv: argv.split_whitespace().map(String::from).collect(),
            comm: comm.into(),
            cwd: Some(PathBuf::from("/w/web-app")),
            stopped: false,
        }
    }

    fn scan(
        now_secs: i64,
        job: &str,
        below: &[ProcRecord],
    ) -> (Snapshot, Vec<Job>, Vec<Vec<Step>>) {
        let mut procs = vec![proc(10, 1, 0, "-zsh", "zsh"), proc(20, 10, 900, job, "job")];
        procs.extend_from_slice(below);
        let snapshot = Snapshot { procs, now_secs };
        let jobs = select_jobs(&snapshot, 501, &|_| false);
        let steps = build_steps(&snapshot, &jobs);
        (snapshot, jobs, steps)
    }

    fn steps(job: &str, below: &[ProcRecord]) -> Vec<Step> {
        scan(1000, job, below).2.remove(0)
    }

    /// Each step as `(pid, parent, title)`.
    fn shape(steps: &[Step]) -> Vec<(i32, Option<i32>, &str)> {
        steps
            .iter()
            .map(|s| (s.pid, s.parent, s.title.as_str()))
            .collect()
    }

    #[test]
    fn ignored_children_are_not_steps() {
        let found = steps(
            "git clone x",
            &[
                proc(21, 20, 995, "ssh host", "ssh"),
                proc(22, 20, 995, "git-remote-https -v origin", "git-remote-http"),
            ],
        );
        assert_eq!(shape(&found), [(22, None, "git-remote-https")]);
        assert_eq!(found[0].elapsed_secs, 5);
    }

    #[test]
    fn a_young_step_is_hidden_and_passes_its_children_up() {
        let found = steps(
            "make",
            &[
                proc(21, 20, 900, "node gyp.js", "node"),
                proc(22, 21, 996, "python3 gen.py", "Python"),
                proc(23, 22, 900, "cc a.c", "cc"),
            ],
        );
        assert_eq!(
            shape(&found),
            [(21, None, "gyp.js"), (23, Some(21), "cc a.c")]
        );
    }

    #[test]
    fn shells_and_bare_wrappers_pass_their_children_up() {
        let found = steps(
            "make",
            &[
                proc(21, 20, 900, "/bin/sh -c cc", "sh"),
                proc(22, 21, 900, "cc a.c", "cc"),
                proc(23, 22, 900, "bash", "bash"),
                proc(24, 23, 900, "as a.s", "as"),
                proc(25, 20, 900, "sudo -v", "sudo"),
                proc(26, 20, 900, "", "zsh"),
                proc(27, 20, 900, "bash build.sh release", "bash"),
            ],
        );
        assert_eq!(
            shape(&found),
            [
                (27, None, "build.sh release"),
                (22, None, "cc a.c"),
                (24, Some(22), "as a.s"),
            ]
        );
    }

    #[test]
    fn repeats_of_the_job_or_parent_program_are_skipped() {
        let found = steps(
            "ruby /opt/brew.rb upgrade",
            &[
                proc(21, 20, 900, "ruby -W1 /opt/brew.rb install", "ruby"),
                proc(22, 21, 900, "node gyp.js", "node"),
                proc(23, 22, 900, "node gyp.js", "node"),
                proc(24, 23, 900, "python3 gen.py", "Python"),
            ],
        );
        assert_eq!(
            shape(&found),
            [(22, None, "gyp.js"), (24, Some(22), "gen.py")]
        );
    }

    #[test]
    fn the_command_that_titles_a_sudo_job_is_not_also_a_step() {
        let found = |below: &[ProcRecord]| {
            let mut procs = vec![proc(10, 1, 0, "-zsh", "zsh"), proc(20, 10, 900, "", "sudo")];
            procs.extend_from_slice(below);
            let snapshot = Snapshot {
                procs,
                now_secs: 1000,
            };
            let jobs = select_jobs(&snapshot, 501, &|_| false);
            build_steps(&snapshot, &jobs).remove(0)
        };
        let sleep = proc(21, 20, 900, "sleep 300", "sleep");
        assert!(found(std::slice::from_ref(&sleep)).is_empty());
        let cat = proc(22, 10, 900, "cat", "cat");
        assert_eq!(shape(&found(&[sleep, cat])), [(22, None, "cat")]);
        let hidden = [proc(21, 20, 900, "", "installer")];
        assert!(found(&hidden).is_empty());
    }

    #[test]
    fn unreadable_argv_uses_the_short_name() {
        let found = steps("make", &[proc(21, 20, 900, "", "installer")]);
        assert_eq!(shape(&found), [(21, None, "installer")]);
        assert_eq!(found[0].program, "installer");
    }

    #[test]
    fn a_folder_other_than_the_jobs_gives_its_name_even_inside_a_repo() {
        let mut child = proc(21, 20, 900, "node-gyp rebuild", "node-gyp");
        child.cwd = Some(PathBuf::from("/w/web-app/node_modules/bcrypt"));
        let procs = vec![
            proc(10, 1, 0, "-zsh", "zsh"),
            proc(20, 10, 900, "npm install", "npm"),
            child,
            proc(22, 20, 900, "cc a.c", "cc"),
        ];
        let snapshot = Snapshot {
            procs,
            now_secs: 1000,
        };
        let jobs = select_jobs(&snapshot, 501, &|p| p == Path::new("/w/web-app"));
        let found = build_steps(&snapshot, &jobs).remove(0);
        assert_eq!(found[0].folder.as_deref(), Some("bcrypt"));
        assert_eq!(found[1].folder, None);
    }

    /// Scans at `now_secs` and feeds the result to the tracker.
    fn tick(t: &mut StepTracker, now_secs: i64, below: &[ProcRecord]) -> JobSteps {
        let (snapshot, jobs, steps) = scan(now_secs, "make", below);
        t.tick(&snapshot, &jobs, steps).remove(0)
    }

    fn done(steps: &JobSteps) -> Vec<(&str, usize, i64)> {
        steps
            .finished
            .iter()
            .map(|f| (f.title.as_str(), f.count, f.secs))
            .collect()
    }

    #[test]
    fn a_step_that_disappears_is_done() {
        let mut t = StepTracker::default();
        let long = proc(21, 20, 1000, "cc a.c", "cc");
        let short = proc(22, 20, 1005, "ld a.o", "ld");
        tick(&mut t, 1010, &[long.clone(), short]);
        let after = tick(&mut t, 1011, std::slice::from_ref(&long));
        assert_eq!(after.running.len(), 1);
        assert_eq!(done(&after), [("ld a.o", 1, 5)]);
        let later = tick(&mut t, 1014, &[]);
        assert_eq!(done(&later), [("cc a.c", 1, 11), ("ld a.o", 1, 5)]);
    }

    #[test]
    fn a_step_that_exits_young_is_never_done() {
        let mut t = StepTracker::default();
        let short = proc(21, 20, 1000, "cc a.c", "cc");
        assert!(tick(&mut t, 1004, &[short]).running.is_empty());
        assert!(tick(&mut t, 1006, &[]).finished.is_empty());
    }

    #[test]
    fn finished_steps_group_by_program() {
        let mut t = StepTracker::default();
        let both = [
            proc(21, 20, 1000, "cc a.c", "cc"),
            proc(22, 20, 1002, "cc b.c", "cc"),
        ];
        tick(&mut t, 1009, &both);
        let after = tick(&mut t, 1010, &[]);
        assert_eq!(after.finished[0].program, "cc");
        assert_eq!(after.finished[0].count, 2);
        assert_eq!(after.finished[0].secs, 9);
    }

    #[test]
    fn a_reused_pid_finishes_the_old_step() {
        let mut t = StepTracker::default();
        tick(&mut t, 1008, &[proc(21, 20, 1000, "cc a.c", "cc")]);
        let after = tick(&mut t, 1014, &[proc(21, 20, 1009, "ld a.o", "ld")]);
        assert_eq!(after.running[0].title, "ld a.o");
        assert_eq!(done(&after), [("cc a.c", 1, 8)]);
    }

    #[test]
    fn a_step_that_is_alive_but_hidden_is_not_done() {
        let mut t = StepTracker::default();
        tick(&mut t, 1005, &[proc(21, 20, 1000, "cc a.c", "cc")]);
        let hidden = tick(&mut t, 1006, &[proc(21, 20, 1000, "sh -c x", "sh")]);
        assert!(hidden.finished.is_empty() && hidden.running.is_empty());
        assert_eq!(done(&tick(&mut t, 1007, &[])), [("cc a.c", 1, 6)]);
    }

    #[test]
    fn a_step_that_leaves_the_job_is_done_only_once_it_exits() {
        let mut t = StepTracker::default();
        let mut step = proc(21, 20, 1000, "cc a.c", "cc");
        tick(&mut t, 1005, std::slice::from_ref(&step));
        (step.ppid, step.pgid, step.tty) = (1, 21, None);
        let detached = tick(&mut t, 1008, std::slice::from_ref(&step));
        assert!(detached.finished.is_empty() && detached.running.is_empty());
        tick(&mut t, 1020, &[step]);
        assert_eq!(done(&tick(&mut t, 1021, &[])), [("cc a.c", 1, 20)]);
    }

    #[test]
    fn a_gone_job_is_forgotten() {
        let mut t = StepTracker::default();
        tick(&mut t, 1005, &[proc(21, 20, 1000, "cc a.c", "cc")]);
        assert_eq!(tick(&mut t, 1006, &[]).finished.len(), 1);
        t.tick(&Snapshot::default(), &[], Vec::new());
        assert!(tick(&mut t, 1008, &[]).finished.is_empty());
    }
}
