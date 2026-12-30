use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use crate::ignore::{is_editor_or_pager, is_ignored, is_tw_top};
use crate::record::{ProcRecord, Snapshot};
use crate::title::{project_name, title};
use crate::unwrap::{is_interactive_shell, program_name, split_rewritten, unwrap, Command};

/// Jobs and steps younger than this are not listed.
pub(crate) const MIN_AGE_SECS: i64 = 5;
/// A group this close to its parent shell's start is a shell startup helper.
const HELPER_WINDOW_SECS: i64 = 1;

const SHELL_NAMES: &[&str] = &["zsh", "bash", "sh", "fish", "dash", "ksh", "tcsh", "csh"];

/// One job to list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Job {
    pub pid: i32,
    pub title: String,
    pub elapsed_secs: i64,
    pub tty: String,
    pub start_secs: i64,
    pub key: JobKey,
    /// The job's process group and everything below it, ordered by pid.
    pub members: Vec<Member>,
}

/// Names a job across scans, even after its group leader exits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct JobKey {
    pub tty_dev: i32,
    pub pgid: i32,
}

/// One process belonging to a job.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Member {
    pub pid: i32,
    pub ppid: i32,
    pub pgid: i32,
    pub start_secs: i64,
    pub stopped: bool,
}

/// The user whose jobs to list: `SUDO_UID` under root, else the real user.
pub fn pick_user(effective_uid: u32, real_uid: u32, sudo_uid: Option<&str>) -> u32 {
    if effective_uid == 0 {
        sudo_uid.and_then(|s| s.parse().ok()).unwrap_or(real_uid)
    } else {
        real_uid
    }
}

/// A set of processes sharing a terminal and a process group.
struct Group<'a> {
    leader: &'a ProcRecord,
    members: Vec<&'a ProcRecord>,
    command: Command,
}

pub(crate) struct Tree<'a> {
    pub(crate) by_pid: HashMap<i32, &'a ProcRecord>,
    children: HashMap<i32, Vec<i32>>,
}

impl<'a> Tree<'a> {
    pub(crate) fn new(procs: &'a [ProcRecord]) -> Self {
        let mut children: HashMap<i32, Vec<i32>> = HashMap::new();
        for p in procs {
            children.entry(p.ppid).or_default().push(p.pid);
        }
        Tree {
            by_pid: procs.iter().map(|p| (p.pid, p)).collect(),
            children,
        }
    }

    /// Every process below `pid`, in no particular order.
    fn descendants(&self, pid: i32) -> Vec<&'a ProcRecord> {
        let mut seen = HashSet::from([pid]);
        let mut stack = vec![pid];
        let mut out = Vec::new();
        while let Some(cur) = stack.pop() {
            for &child in self.children.get(&cur).into_iter().flatten() {
                if seen.insert(child) {
                    if let Some(p) = self.by_pid.get(&child) {
                        out.push(*p);
                    }
                    stack.push(child);
                }
            }
        }
        out
    }

    /// Every process above `pid`, nearest first.
    pub(crate) fn ancestors(&self, pid: i32) -> Vec<&'a ProcRecord> {
        let mut seen = HashSet::from([pid]);
        let mut out = Vec::new();
        let mut cur = self.by_pid.get(&pid).map(|p| p.ppid);
        while let Some(parent) = cur {
            if !seen.insert(parent) {
                break;
            }
            match self.by_pid.get(&parent) {
                Some(p) => {
                    out.push(*p);
                    cur = Some(p.ppid);
                }
                None => break,
            }
        }
        out
    }
}

fn is_shell(p: &ProcRecord) -> bool {
    let name = match split_rewritten(&p.argv).first() {
        Some(a) => program_name(a),
        None => program_name(&p.comm),
    };
    SHELL_NAMES.contains(&name.as_str())
}

/// The oldest descendant that speaks for a leader whose argv is unreadable.
pub(crate) fn stand_in<'a>(leader: &ProcRecord, tree: &Tree<'a>) -> Option<&'a ProcRecord> {
    if !leader.argv.is_empty() {
        return None;
    }
    tree.descendants(leader.pid)
        .into_iter()
        .filter(|d| d.comm != leader.comm)
        .min_by_key(|d| (d.start_secs, d.pid))
}

/// The command a leader really runs, looking at descendants if its argv is unreadable.
fn real_command(leader: &ProcRecord, tree: &Tree) -> Command {
    if !leader.argv.is_empty() {
        return unwrap(&leader.argv);
    }
    match stand_in(leader, tree) {
        Some(d) if !d.argv.is_empty() => unwrap(&d.argv),
        Some(d) if is_ignored(&d.comm) || SHELL_NAMES.contains(&d.comm.as_str()) => Command::Repl,
        Some(d) => Command::Plain {
            program: format!("{} {}", leader.comm, d.comm),
            args: Vec::new(),
        },
        None => Command::Plain {
            program: leader.comm.clone(),
            args: Vec::new(),
        },
    }
}

/// Collects a job's process group and its descendants, leaving out other listed jobs.
fn job_members(
    procs: &[ProcRecord],
    tree: &Tree,
    job_pid: i32,
    pgid: i32,
    claimed: &HashMap<i32, i32>,
) -> Vec<Member> {
    let ours = |pid: i32| claimed.get(&pid).is_none_or(|owner| *owner == job_pid);
    let mut stack: Vec<&ProcRecord> = procs
        .iter()
        .filter(|p| p.pgid == pgid && ours(p.pid))
        .collect();
    let mut seen: HashSet<i32> = stack.iter().map(|p| p.pid).collect();
    let mut members = Vec::new();
    while let Some(p) = stack.pop() {
        members.push(Member {
            pid: p.pid,
            ppid: p.ppid,
            pgid: p.pgid,
            start_secs: p.start_secs,
            stopped: p.stopped,
        });
        for &child in tree.children.get(&p.pid).into_iter().flatten() {
            if ours(child) && seen.insert(child) {
                stack.extend(tree.by_pid.get(&child));
            }
        }
    }
    members.sort_by_key(|m| m.pid);
    members
}

/// Picks the jobs in the user's terminals out of one snapshot, oldest first.
pub fn select_jobs(
    snapshot: &Snapshot,
    user_uid: u32,
    has_git: &dyn Fn(&Path) -> bool,
) -> Vec<Job> {
    let tree = Tree::new(&snapshot.procs);

    // Step 0: the user's processes and everything below them.
    let mut kept: HashSet<i32> = HashSet::new();
    for p in snapshot.procs.iter().filter(|p| p.uid == user_uid) {
        kept.insert(p.pid);
        kept.extend(tree.descendants(p.pid).iter().map(|d| d.pid));
    }

    // Steps 1-2: group terminal processes by (terminal, process group).
    let mut grouped: BTreeMap<(i32, i32), Vec<&ProcRecord>> = BTreeMap::new();
    for p in snapshot.procs.iter().filter(|p| kept.contains(&p.pid)) {
        if let Some(tty) = &p.tty {
            grouped.entry((tty.dev, p.pgid)).or_default().push(p);
        }
    }

    let mut groups: Vec<Group> = Vec::new();
    for ((_, pgid), members) in grouped {
        let leader = members
            .iter()
            .find(|m| m.pid == pgid)
            .or_else(|| members.iter().min_by_key(|m| (m.start_secs, m.pid)))
            .copied()
            .expect("group has a member");

        // Step 3: interactive shells are not jobs.
        let argv_or_comm = if leader.argv.is_empty() {
            vec![leader.comm.clone()]
        } else {
            leader.argv.clone()
        };
        if is_interactive_shell(&argv_or_comm) {
            continue;
        }

        // Step 5: shell startup helpers; a stopped group is one the user paused.
        let foreground = leader.tty.is_some() && leader.pgid == leader.tpgid;
        let stopped = members.iter().all(|m| m.stopped);
        if !foreground && !stopped {
            if let Some(parent) = tree.by_pid.get(&leader.ppid) {
                if is_shell(parent) && leader.start_secs - parent.start_secs <= HELPER_WINDOW_SECS {
                    continue;
                }
            }
        }

        // Step 6: ignore list and REPLs.
        let command = real_command(leader, &tree);
        let ignored = match &command {
            Command::Plain { program, args } => is_ignored(program) || is_tw_top(program, args),
            Command::Script { name, .. } => is_ignored(name),
            Command::Repl => true,
            _ => false,
        };
        if ignored {
            continue;
        }

        // An editor or pager anywhere in the group means the group is interactive.
        let has_editor = members.iter().any(|m| {
            is_editor_or_pager(&m.comm)
                || split_rewritten(&m.argv)
                    .first()
                    .is_some_and(|a| is_editor_or_pager(&program_name(a)))
        });
        if has_editor {
            continue;
        }
        groups.push(Group {
            leader,
            members,
            command,
        });
    }

    // Step 4: a group below another job's process is part of that job.
    let owner: HashMap<i32, i32> = groups
        .iter()
        .flat_map(|g| g.members.iter().map(|m| (m.pid, g.leader.pid)))
        .collect();
    let mut jobs: Vec<Job> = Vec::new();
    let mut listed: Vec<&Group> = Vec::new();
    for g in &groups {
        let nested = tree
            .ancestors(g.leader.pid)
            .iter()
            .any(|a| owner.get(&a.pid).is_some_and(|o| *o != g.leader.pid));
        let elapsed = snapshot.now_secs - g.leader.start_secs;
        // Step 7: too young.
        if nested || elapsed < MIN_AGE_SECS {
            continue;
        }
        let cwd = g.leader.cwd.as_deref().or_else(|| {
            tree.by_pid
                .get(&g.leader.ppid)
                .and_then(|p| p.cwd.as_deref())
        });
        let project = cwd.and_then(|c| project_name(c, has_git));
        jobs.push(Job {
            pid: g.leader.pid,
            title: title(&g.command, project.as_deref()),
            elapsed_secs: elapsed,
            tty: g
                .leader
                .tty
                .as_ref()
                .map(|t| t.name.clone())
                .unwrap_or_default(),
            start_secs: g.leader.start_secs,
            key: JobKey {
                tty_dev: g.leader.tty.as_ref().map_or(0, |t| t.dev),
                pgid: g.leader.pgid,
            },
            members: Vec::new(),
        });
        listed.push(g);
    }
    // Members are gathered last so they cannot change which jobs are listed.
    let claimed: HashMap<i32, i32> = listed
        .iter()
        .flat_map(|g| g.members.iter().map(|m| (m.pid, g.leader.pid)))
        .collect();
    for job in &mut jobs {
        job.members = job_members(&snapshot.procs, &tree, job.pid, job.key.pgid, &claimed);
    }
    jobs.sort_by_key(|j| (j.start_secs, j.pid));
    jobs
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::Tty;
    use std::path::PathBuf;

    fn proc(pid: i32, ppid: i32, pgid: i32, start: i64, argv: &str, comm: &str) -> ProcRecord {
        ProcRecord {
            pid,
            ppid,
            uid: 501,
            pgid,
            tpgid: pgid,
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

    fn run(procs: Vec<ProcRecord>) -> Vec<Job> {
        let snap = Snapshot {
            procs,
            now_secs: 1000,
        };
        select_jobs(&snap, 501, &|p| p == Path::new("/w/web-app"))
    }

    fn shell() -> ProcRecord {
        proc(10, 1, 10, 0, "-zsh", "zsh")
    }

    #[test]
    fn lists_a_plain_job() {
        let jobs = run(vec![shell(), proc(20, 10, 20, 900, "npm install", "npm")]);
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].title, "npm install · web-app");
        assert_eq!(jobs[0].elapsed_secs, 100);
        assert_eq!(jobs[0].tty, "ttys003");
    }

    #[test]
    fn drops_young_ignored_and_other_users() {
        let mut other = proc(30, 1, 30, 100, "make", "make");
        other.uid = 0;
        let jobs = run(vec![
            shell(),
            proc(20, 10, 20, 998, "npm install", "npm"),
            proc(21, 10, 21, 100, "vim a.txt", "vim"),
            proc(22, 10, 22, 100, "python3", "python3"),
            other,
        ]);
        assert!(jobs.is_empty());
    }

    #[test]
    fn child_group_belongs_to_parent_job() {
        let jobs = run(vec![
            shell(),
            proc(20, 10, 20, 900, "npm run build", "npm"),
            proc(21, 20, 21, 901, "node build.js", "node"),
        ]);
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].pid, 20);
    }

    #[test]
    fn startup_helper_dropped_unless_foreground() {
        let mut helper = proc(20, 10, 20, 1, "promptd", "promptd");
        helper.tpgid = 10;
        let mut bg = proc(21, 10, 21, 500, "sleep 400", "sleep");
        bg.tpgid = 10;
        let jobs = run(vec![shell(), helper, bg]);
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].pid, 21);
    }

    #[test]
    fn a_stopped_job_in_a_new_shell_is_not_a_helper() {
        let mut paused = proc(20, 10, 20, 1, "sleep 400", "sleep");
        paused.tpgid = 10;
        paused.stopped = true;
        assert_eq!(run(vec![shell(), paused]).len(), 1);
    }

    #[test]
    fn a_rewritten_title_names_only_the_subcommand() {
        let argv = ["npm publish --otp 123456", "", ""].map(String::from);
        assert_eq!(title(&unwrap(&argv), None), "npm publish");
        let argv = ["npm install @scope/pkg".to_string()];
        assert_eq!(title(&unwrap(&argv), None), "npm install");
    }

    #[test]
    fn sudo_with_unreadable_argv() {
        let jobs = run(vec![
            shell(),
            proc(20, 10, 20, 900, "", "sudo"),
            proc(21, 20, 20, 900, "", "node"),
        ]);
        assert_eq!(jobs[0].title, "sudo node · web-app");
        let jobs = run(vec![
            shell(),
            proc(20, 10, 20, 900, "sudo npm install", "sudo"),
            proc(21, 20, 20, 900, "", "node"),
        ]);
        assert_eq!(jobs[0].title, "npm install · web-app");
    }

    #[test]
    fn sudo_children_owned_by_root_are_kept_as_descendants() {
        let mut sudo = proc(20, 10, 20, 900, "", "sudo");
        sudo.uid = 0;
        let mut node = proc(21, 20, 20, 900, "", "node");
        node.uid = 0;
        let jobs = run(vec![shell(), sudo, node]);
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].title, "sudo node · web-app");
    }

    #[test]
    fn sudo_with_unreadable_editor_shell_or_pager_child_is_dropped() {
        for child in ["vim", "less", "zsh"] {
            let jobs = run(vec![
                shell(),
                proc(20, 10, 20, 900, "", "sudo"),
                proc(21, 20, 20, 900, "", child),
            ]);
            assert!(jobs.is_empty(), "{child}");
        }
    }

    #[test]
    fn runner_script_on_ignore_list_is_dropped() {
        let jobs = run(vec![
            shell(),
            proc(20, 10, 20, 900, "ruby /usr/bin/irb", "ruby"),
        ]);
        assert!(jobs.is_empty());
    }

    #[test]
    fn group_with_editor_or_pager_is_dropped() {
        let jobs = run(vec![
            shell(),
            proc(20, 10, 20, 900, "git log", "git"),
            proc(21, 20, 20, 900, "less", "less"),
            proc(30, 10, 30, 900, "git commit", "git"),
            proc(31, 30, 30, 900, "", "vim"),
        ]);
        assert!(jobs.is_empty());
        let jobs = run(vec![
            shell(),
            proc(20, 10, 20, 900, "git clone x", "git"),
            proc(21, 20, 20, 900, "ssh host", "ssh"),
        ]);
        assert_eq!(jobs.len(), 1);
    }

    #[test]
    fn cwd_falls_back_to_parent() {
        let mut leader = proc(20, 10, 20, 900, "", "sudo");
        leader.cwd = None;
        let jobs = run(vec![shell(), leader]);
        assert_eq!(jobs[0].title, "sudo · web-app");
    }

    #[test]
    fn sudo_uid_picks_user() {
        assert_eq!(pick_user(0, 0, Some("501")), 501);
        assert_eq!(pick_user(0, 0, None), 0);
        assert_eq!(pick_user(501, 501, Some("7")), 501);
    }

    #[test]
    fn tw_top_does_not_list_itself() {
        let jobs = run(vec![shell(), proc(20, 10, 20, 900, "tw top", "tw")]);
        assert!(jobs.is_empty());
        let jobs = run(vec![
            shell(),
            proc(20, 10, 20, 900, "/usr/local/bin/tw top", "tw"),
        ]);
        assert!(jobs.is_empty());
    }

    #[test]
    fn members_cover_the_group_and_descendants_but_not_other_jobs() {
        let mut detached = proc(22, 21, 22, 999, "worker", "worker");
        detached.tty = None;
        let mut orphan = proc(23, 1, 20, 999, "tail -f x", "tail");
        orphan.tty = None;
        orphan.stopped = true;
        let jobs = run(vec![
            shell(),
            proc(20, 10, 20, 900, "make", "make"),
            proc(21, 20, 21, 999, "cc a.c", "cc"),
            detached,
            orphan,
            proc(30, 10, 30, 900, "cargo build", "cargo"),
        ]);
        let pids: Vec<i32> = jobs[0].members.iter().map(|m| m.pid).collect();
        assert_eq!(pids, [20, 21, 22, 23]);
        assert_eq!(
            jobs[0].key,
            JobKey {
                tty_dev: 7,
                pgid: 20
            }
        );
        assert_eq!(jobs[0].members[2].pgid, 22);
        assert!(jobs[0].members[3].stopped);
        assert_eq!(jobs[1].members.len(), 1);
    }

    #[test]
    fn key_survives_the_leader_exiting() {
        let jobs = run(vec![shell(), proc(21, 1, 20, 900, "node a.js", "node")]);
        assert_eq!(
            jobs[0].key,
            JobKey {
                tty_dev: 7,
                pgid: 20
            }
        );
    }

    #[test]
    fn oldest_first() {
        let jobs = run(vec![
            shell(),
            proc(20, 10, 20, 900, "make", "make"),
            proc(21, 10, 21, 800, "cargo build", "cargo"),
        ]);
        assert_eq!(jobs[0].pid, 21);
    }
}
