use std::collections::{HashMap, HashSet};

use crate::format::{fitting, format_duration, format_elapsed, format_quiet, width};
use crate::select::Job;
use crate::steps::{JobSteps, Step};
use crate::tracker::Liveness;

const COLUMN_GAP: usize = 2;
/// How deep the step tree indents; deeper steps are folded into the last level.
const MAX_DEPTH: usize = 3;
/// How many finished entries each job lists before folding the rest.
const FINISHED_SHOWN: usize = 3;

/// How one piece of a line is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Plain,
    Bold,
    Dim,
    /// Reverse video, bold.
    Reverse,
    /// A job's command name: bold, in the job's colour.
    Title(usize),
    /// A step's command name: in its job's colour, not bold.
    Name(usize),
}

/// A run of text in one style.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Segment {
    pub text: String,
    pub style: Style,
}

/// One screen line.
pub type StyledLine = Vec<Segment>;

fn segment(text: impl Into<String>, style: Style) -> Segment {
    Segment {
        text: text.into(),
        style,
    }
}

/// Cuts text to `max` columns, ending in `…` when something was removed.
fn truncate(text: &str, max: usize) -> String {
    if width(text) <= max {
        return text.to_string();
    }
    match max {
        0 => String::new(),
        _ => format!("{}…", fitting(text, max - 1)),
    }
}

/// The text of the liveness column.
fn liveness_label(liveness: Liveness) -> String {
    match liveness {
        Liveness::Working => "working".to_string(),
        Liveness::Quiet(secs) => format!("quiet {}", format_quiet(secs)),
        Liveness::Paused => "paused".to_string(),
        Liveness::Unknown => "—".to_string(),
    }
}

/// One entry of a job's step tree.
struct Node {
    /// None for the line that counts older finished steps.
    done: Option<bool>,
    title: String,
    time: String,
    /// How many steps this entry stands for.
    count: usize,
    folder: Option<String>,
    children: Vec<Node>,
}

/// One tree entry before its connectors are drawn; its lines are kept or cut together.
struct Row {
    depth: usize,
    entry: Vec<Segment>,
    folder: Option<String>,
    steps: usize,
}

impl Row {
    /// How many screen lines the entry takes.
    fn height(&self) -> usize {
        1 + usize::from(self.folder.is_some())
    }
}

/// A step's title in its job's colour, with the leading folders of any path dimmed.
fn title_segments(title: &str, colour: usize) -> Vec<Segment> {
    let mut out: Vec<Segment> = Vec::new();
    let mut push = |text: &str, style: Style| match out.last_mut() {
        Some(last) if last.style == style => last.text.push_str(text),
        _ if !text.is_empty() => out.push(segment(text, style)),
        _ => {}
    };
    for word in title.split_inclusive(' ') {
        let cut = word.trim_end().rfind('/').map_or(0, |i| i + 1);
        push(&word[..cut], Style::Dim);
        push(&word[cut..], Style::Name(colour));
    }
    out
}

/// Groups sibling steps by program, oldest first, with their children below.
fn running_nodes<'a>(
    mut siblings: Vec<&'a Step>,
    below: &HashMap<i32, Vec<&'a Step>>,
    depth: usize,
) -> Vec<Node> {
    let children_of = |s: &Step| below.get(&s.pid).into_iter().flatten().copied();
    if depth == MAX_DEPTH {
        let mut i = 0;
        while i < siblings.len() {
            let deeper: Vec<&Step> = children_of(siblings[i]).collect();
            siblings.extend(deeper);
            i += 1;
        }
    }
    siblings.sort_by_key(|s| (s.start_secs, s.pid));
    let mut groups: Vec<Vec<&Step>> = Vec::new();
    for step in siblings {
        match groups.iter_mut().find(|g| g[0].program == step.program) {
            Some(group) => group.push(step),
            None => groups.push(vec![step]),
        }
    }
    groups
        .into_iter()
        .map(|group| {
            let first = group[0];
            let count = group.len();
            let children = if depth < MAX_DEPTH {
                let next = group.iter().flat_map(|s| children_of(s)).collect();
                running_nodes(next, below, depth + 1)
            } else {
                Vec::new()
            };
            let same_folder = group.iter().all(|s| s.folder == first.folder);
            Node {
                done: Some(false),
                title: match count {
                    1 => first.title.clone(),
                    n => format!("{} ×{n}", first.program),
                },
                time: format_elapsed(first.elapsed_secs),
                count,
                folder: first.folder.clone().filter(|_| same_folder),
                children,
            }
        })
        .collect()
}

/// The top level of a job's tree: running steps, then finished ones.
fn job_nodes(steps: &JobSteps) -> Vec<Node> {
    let pids: HashSet<i32> = steps.running.iter().map(|s| s.pid).collect();
    let mut roots = Vec::new();
    let mut below: HashMap<i32, Vec<&Step>> = HashMap::new();
    for step in &steps.running {
        match step.parent.filter(|p| pids.contains(p)) {
            Some(parent) => below.entry(parent).or_default().push(step),
            None => roots.push(step),
        }
    }
    let mut nodes = running_nodes(roots, &below, 1);
    for f in steps.finished.iter().take(FINISHED_SHOWN) {
        nodes.push(Node {
            done: Some(true),
            title: match f.count {
                1 => f.title.clone(),
                n => format!("{} ×{n}", f.program),
            },
            time: format_duration(f.secs),
            count: f.count,
            folder: f.folder.clone(),
            children: Vec::new(),
        });
    }
    let older: usize = steps
        .finished
        .iter()
        .skip(FINISHED_SHOWN)
        .map(|f| f.count)
        .sum();
    if older > 0 {
        let noun = if older == 1 { "step" } else { "steps" };
        nodes.push(Node {
            done: None,
            title: format!("✓ {older} earlier {noun}"),
            time: String::new(),
            count: older,
            folder: None,
            children: Vec::new(),
        });
    }
    nodes
}

/// Lists a tree's entries top to bottom, each with how deep it sits.
fn tree_rows(nodes: &[Node], depth: usize, colour: usize, rows: &mut Vec<Row>) {
    for node in nodes {
        let mut entry = Vec::new();
        match node.done {
            Some(done) => {
                let badge = if done { "✓ DONE" } else { "▸ RUNNING" };
                entry.push(segment(badge, Style::Reverse));
                entry.push(segment(" ", Style::Plain));
                entry.extend(title_segments(&node.title, colour));
                entry.push(segment(" ", Style::Plain));
                entry.push(segment(format!("({})", node.time), Style::Dim));
            }
            None => entry.push(segment(node.title.clone(), Style::Dim)),
        }
        rows.push(Row {
            depth,
            entry,
            folder: node.folder.clone(),
            steps: node.count,
        });
        tree_rows(&node.children, depth + 1, colour, rows);
    }
}

/// Draws the entries with `├─`, `└─` and `│` lines joining each one to its later siblings.
fn draw_rows(rows: &[Row]) -> Vec<StyledLine> {
    let mut lines = Vec::new();
    // For each depth down to the current one, whether a sibling still follows.
    let mut open: Vec<bool> = Vec::new();
    let bar = |more: &bool| if *more { "│  " } else { "   " };
    for (i, row) in rows.iter().enumerate() {
        let later = &rows[i + 1..];
        let more = later
            .iter()
            .take_while(|r| r.depth >= row.depth)
            .any(|r| r.depth == row.depth);
        open.truncate(row.depth);
        let indent: String = open.iter().map(bar).collect();
        open.push(more);
        let branch = if more { "├─ " } else { "└─ " };
        let mut line = vec![segment(format!("{indent}{branch}"), Style::Plain)];
        line.extend(row.entry.iter().cloned());
        lines.push(line);
        if let Some(folder) = &row.folder {
            let has_children = later.first().is_some_and(|r| r.depth > row.depth);
            let link = if has_children { "│  " } else { "" };
            lines.push(vec![
                segment(format!("{indent}{}{link}", bar(&more)), Style::Plain),
                segment(folder.clone(), Style::Dim),
            ]);
        }
    }
    lines
}

/// Shares `spare` lines among jobs one at a time, so each gets some before any gets more.
fn share_lines(wanted: &[usize], mut spare: usize) -> Vec<usize> {
    let mut given = vec![0; wanted.len()];
    while spare > 0 && given.iter().zip(wanted).any(|(g, w)| g < w) {
        for (g, w) in given.iter_mut().zip(wanted) {
            if *g < *w && spare > 0 {
                *g += 1;
                spare -= 1;
            }
        }
    }
    given
}

/// Fits one job's rows into `room` lines, counting the steps that did not fit.
fn fit_rows(mut rows: Vec<Row>, room: usize) -> Vec<StyledLine> {
    if rows.iter().map(Row::height).sum::<usize>() <= room {
        return draw_rows(&rows);
    }
    if room == 0 {
        return Vec::new();
    }
    // One line of the room is kept for the count.
    let mut used = 0;
    let shown = rows
        .iter()
        .take_while(|row| {
            used += row.height();
            used < room
        })
        .count();
    let hidden = rows.split_off(shown);
    let steps: usize = hidden.iter().map(|r| r.steps).sum();
    let noun = if steps == 1 { "step" } else { "steps" };
    rows.push(Row {
        depth: hidden.iter().map(|r| r.depth).min().unwrap_or(0),
        entry: vec![segment(format!("… {steps} more {noun}"), Style::Dim)],
        folder: None,
        steps,
    });
    draw_rows(&rows)
}

/// Cuts a styled line to `max` columns, ending in `…` when something was removed.
fn truncate_line(line: StyledLine, max: usize) -> StyledLine {
    if line.iter().map(|s| width(&s.text)).sum::<usize>() <= max {
        return line;
    }
    let mut left = max;
    let mut out = Vec::new();
    for s in line {
        if left == 0 {
            break;
        }
        let n = width(&s.text);
        if n < left {
            left -= n;
            out.push(s);
        } else {
            let text = format!("{}…", fitting(&s.text, left - 1));
            out.push(segment(text, s.style));
            left = 0;
        }
    }
    out
}

/// One job row, with the command before the project name highlighted.
fn job_row(job_title: &str, shown: &str, rest: String, colour: usize) -> StyledLine {
    let head = job_title.rsplit_once(" · ").map_or(job_title, |(h, _)| h);
    let cut = shown
        .char_indices()
        .nth(head.chars().count())
        .map_or(shown.len(), |(i, _)| i);
    let (name, project) = shown.split_at(cut);
    let mut line = Vec::new();
    if !name.is_empty() {
        line.push(segment(name, Style::Title(colour)));
    }
    line.push(segment(format!("{project}{rest}"), Style::Plain));
    line
}

/// The colour index of the job at `i`, or the first colour when none was given.
fn colour_of(colours: &[usize], i: usize) -> usize {
    colours.get(i).copied().unwrap_or(0)
}

/// The header of `tw top` and one row per job, or the empty message.
fn job_lines(
    jobs: &[Job],
    liveness: &[Liveness],
    colours: &[usize],
    error: Option<&str>,
    max: usize,
) -> Vec<StyledLine> {
    let plain = |line: String| vec![segment(line, Style::Plain)];
    let header = match error {
        Some(e) => format!("tw top · error: {e} · q to quit"),
        None => {
            let noun = if jobs.len() == 1 { "job" } else { "jobs" };
            format!("tw top · {} {noun} · q to quit", jobs.len())
        }
    };
    let mut lines = vec![plain(truncate(&header, max))];
    // After a failed scan the last jobs would only be stale.
    if error.is_some() {
        return lines;
    }
    if jobs.is_empty() {
        let empty = truncate("No jobs running in your terminals.", max);
        lines.push(plain(empty));
        return lines;
    }
    let times: Vec<String> = jobs
        .iter()
        .map(|j| format_elapsed(j.elapsed_secs))
        .collect();
    let w_time = times.iter().map(|t| t.len()).max().unwrap_or(0);
    let labels: Vec<String> = (0..jobs.len())
        .map(|i| liveness_label(liveness.get(i).copied().unwrap_or(Liveness::Unknown)))
        .collect();
    let w_live = labels.iter().map(|l| width(l)).max().unwrap_or(0);
    let w_tty = jobs.iter().map(|j| width(&j.tty)).max().unwrap_or(0);
    let fixed = COLUMN_GAP + w_time + COLUMN_GAP + w_live + COLUMN_GAP + w_tty;
    let w_title = jobs
        .iter()
        .map(|j| width(&j.title))
        .max()
        .unwrap_or(0)
        .min(max.saturating_sub(fixed));
    for (i, ((job, time), label)) in jobs.iter().zip(&times).zip(&labels).enumerate() {
        let title = truncate(&job.title, w_title);
        let pad = " ".repeat(w_title - width(&title));
        let rest = format!("{pad}  {time:>w_time$}  {label:<w_live$}  {}", job.tty);
        let row = job_row(&job.title, &title, rest, colour_of(colours, i));
        lines.push(truncate_line(row, max));
    }
    lines
}

/// The lines `tw top` shows: a header, then each job's row and step tree, at most `height`.
pub fn top_lines(
    jobs: &[Job],
    liveness: &[Liveness],
    steps: &[JobSteps],
    colours: &[usize],
    error: Option<&str>,
    width: usize,
    height: usize,
) -> Vec<StyledLine> {
    let mut text = job_lines(jobs, liveness, colours, error, width).into_iter();
    let mut lines: Vec<StyledLine> = text.next().into_iter().collect();
    let rows: Vec<Vec<Row>> = (0..jobs.len())
        .map(|i| {
            let mut rows = Vec::new();
            if let Some(job_steps) = steps.get(i) {
                tree_rows(&job_nodes(job_steps), 0, colour_of(colours, i), &mut rows);
            }
            rows
        })
        .collect();
    let wanted: Vec<usize> = rows
        .iter()
        .map(|r| r.iter().map(Row::height).sum())
        .collect();
    let rooms = share_lines(&wanted, height.saturating_sub(1 + jobs.len()));
    let mut trees = rows.into_iter().zip(rooms);
    for line in text {
        lines.push(line);
        if let Some((rows, room)) = trees.next() {
            let tree = fit_rows(rows, room);
            lines.extend(tree.into_iter().map(|l| truncate_line(l, width)));
        }
    }
    lines.truncate(height);
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::steps::Finished;

    fn job(title: &str, elapsed: i64, start: i64) -> Job {
        Job {
            pid: 1,
            title: title.into(),
            elapsed_secs: elapsed,
            tty: "ttys003".into(),
            start_secs: start,
            key: Default::default(),
            members: Vec::new(),
        }
    }

    fn text(line: &StyledLine) -> String {
        line.iter().map(|s| s.text.as_str()).collect()
    }

    fn text_lines(
        jobs: &[Job],
        liveness: &[Liveness],
        error: Option<&str>,
        width: usize,
    ) -> Vec<String> {
        let lines = top_lines(jobs, liveness, &[], &[], error, width, 100);
        lines.iter().map(text).collect()
    }

    fn step(pid: i32, parent: Option<i32>, title: &str, age: i64) -> Step {
        Step {
            pid,
            start_secs: 1000 - age,
            parent,
            program: title.split(' ').next().unwrap().into(),
            title: title.into(),
            elapsed_secs: age,
            folder: None,
        }
    }

    fn finished(title: &str, count: usize, secs: i64) -> Finished {
        Finished::sample(title, count, secs)
    }

    /// The step lines under one job on a screen of `height` lines.
    fn tree(steps: JobSteps, height: usize) -> Vec<String> {
        let jobs = [job("make", 9, 1)];
        let lines = top_lines(&jobs, &[], &[steps], &[], None, 80, height);
        lines.iter().skip(2).map(text).collect()
    }

    fn running(steps: Vec<Step>) -> JobSteps {
        JobSteps {
            running: steps,
            finished: Vec::new(),
        }
    }

    #[test]
    fn steps_are_joined_by_tree_lines_and_grouped() {
        let mut gyp = step(1, None, "node-gyp rebuild", 30);
        gyp.folder = Some("bcrypt".into());
        let steps = JobSteps {
            running: vec![
                gyp,
                step(2, Some(1), "c++ a.cc", 12),
                step(3, Some(1), "c++ b.cc", 5),
                step(4, Some(2), "cc1plus", 2),
                step(5, None, "curl data.json", 3),
            ],
            finished: vec![finished("ld a.o", 1, 0), finished("ar x", 6, 65)],
        };
        assert_eq!(
            tree(steps, 100),
            [
                "├─ ▸ RUNNING node-gyp rebuild (0:30)",
                "│  │  bcrypt",
                "│  └─ ▸ RUNNING c++ ×2 (0:12)",
                "│     └─ ▸ RUNNING cc1plus (0:02)",
                "├─ ▸ RUNNING curl data.json (0:03)",
                "├─ ✓ DONE ld a.o (<1s)",
                "└─ ✓ DONE ar ×6 (1:05)",
            ]
        );
    }

    #[test]
    fn deep_steps_fold_into_the_third_level() {
        let steps = running(vec![
            step(1, None, "a", 9),
            step(2, Some(1), "b", 8),
            step(3, Some(2), "c", 7),
            step(4, Some(3), "d", 6),
            step(5, Some(4), "c", 5),
        ]);
        assert_eq!(
            tree(steps, 100),
            [
                "└─ ▸ RUNNING a (0:09)",
                "   └─ ▸ RUNNING b (0:08)",
                "      ├─ ▸ RUNNING c ×2 (0:07)",
                "      └─ ▸ RUNNING d (0:06)",
            ]
        );
    }

    #[test]
    fn only_three_finished_entries_are_listed() {
        let steps = JobSteps {
            running: Vec::new(),
            finished: ["a", "b", "c", "d", "e"]
                .map(|n| finished(n, 2, 1))
                .to_vec(),
        };
        let rows = tree(steps, 100);
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[3], "└─ ✓ 4 earlier steps");
    }

    #[test]
    fn badges_are_reversed_and_folders_dimmed() {
        let steps = running(vec![step(1, None, "dist/index.js serve", 3)]);
        let lines = top_lines(&[job("make", 9, 1)], &[], &[steps], &[], None, 80, 10);
        assert_eq!(
            lines[2],
            [
                segment("└─ ", Style::Plain),
                segment("▸ RUNNING", Style::Reverse),
                segment(" ", Style::Plain),
                segment("dist/", Style::Dim),
                segment("index.js serve", Style::Name(0)),
                segment(" ", Style::Plain),
                segment("(0:03)", Style::Dim),
            ]
        );
    }

    #[test]
    fn a_job_rows_command_is_highlighted_and_its_project_is_not() {
        let jobs = [job("npm install · web-app", 7, 1), job("make", 9, 2)];
        let lines = top_lines(&jobs, &[], &[], &[], None, 80, 10);
        assert_eq!(
            lines[1],
            [
                segment("npm install", Style::Title(0)),
                segment(" · web-app  0:07  —  ttys003", Style::Plain),
            ]
        );
        assert_eq!(
            lines[2],
            [
                segment("make", Style::Title(0)),
                segment("                   0:09  —  ttys003", Style::Plain),
            ]
        );
        let cut = top_lines(&jobs[..1], &[], &[], &[], None, 25, 10);
        assert_eq!(
            cut[1],
            [
                segment("npm in…", Style::Title(0)),
                segment("  0:07  —  ttys003", Style::Plain),
            ]
        );
    }

    #[test]
    fn title_split_handles_paths_and_urls() {
        assert_eq!(
            title_segments("curl https://x.com/a/data.json", 0),
            [
                segment("curl ", Style::Name(0)),
                segment("https://x.com/a/", Style::Dim),
                segment("data.json", Style::Name(0)),
            ]
        );
        assert_eq!(
            title_segments("c++ a.cc", 0),
            [segment("c++ a.cc", Style::Name(0))]
        );
    }

    #[test]
    fn steps_are_cut_before_jobs() {
        let jobs = [job("a", 9, 1), job("b", 9, 2)];
        let steps = [
            running(vec![
                step(1, None, "x", 3),
                step(2, None, "y", 2),
                step(3, None, "z", 1),
            ]),
            running(vec![step(4, None, "w", 1)]),
        ];
        let screen = |height| -> Vec<String> {
            let lines = top_lines(&jobs, &[], &steps, &[], None, 80, height);
            lines.iter().map(text).collect()
        };
        assert_eq!(screen(7).len(), 7);
        let cut = screen(6);
        assert_eq!(cut[2], "├─ ▸ RUNNING x (0:03)");
        assert_eq!(cut[3], "└─ … 2 more steps");
        assert!(cut[4].starts_with('b'));
        assert_eq!(cut[5], "└─ ▸ RUNNING w (0:01)");
        let none = screen(3);
        assert!(none[1].starts_with('a') && none[2].starts_with('b'));
        assert_eq!(screen(2).len(), 2);
    }

    #[test]
    fn cut_trees_leave_no_line_without_a_sibling() {
        let mut b = step(2, Some(1), "b", 8);
        b.folder = Some("dir".into());
        let steps = || {
            running(vec![
                step(1, None, "a", 9),
                b.clone(),
                step(3, Some(2), "c", 7),
                step(4, Some(2), "d", 6),
                step(5, Some(1), "e", 5),
                step(6, None, "f", 4),
            ])
        };
        // The hidden rows reach the top level, so the count is a sibling of `a`.
        assert_eq!(
            tree(steps(), 6),
            [
                "├─ ▸ RUNNING a (0:09)",
                "│  └─ ▸ RUNNING b (0:08)",
                "│     dir",
                "└─ … 4 more steps",
            ]
        );
        let inner = || {
            let mut all = steps();
            all.running.pop();
            all
        };
        // The shallowest hidden row is `e`, a sibling of `b`.
        assert_eq!(
            tree(inner(), 7),
            [
                "└─ ▸ RUNNING a (0:09)",
                "   ├─ ▸ RUNNING b (0:08)",
                "   │  │  dir",
                "   │  └─ ▸ RUNNING c (0:07)",
                "   └─ … 2 more steps",
            ]
        );
    }

    #[test]
    fn a_failed_scan_shows_only_the_error() {
        let steps = [running(vec![step(1, None, "x", 3)])];
        let live = [Liveness::Working];
        let jobs = [job("make", 9, 1)];
        let lines = top_lines(&jobs, &live, &steps, &[], Some("boom"), 80, 10);
        let shown: Vec<String> = lines.iter().map(text).collect();
        assert_eq!(shown, ["tw top · error: boom · q to quit"]);
        assert_eq!(text_lines(&[], &[], Some("boom"), 80).len(), 1);
    }

    #[test]
    fn wide_titles_keep_columns_aligned_and_are_not_split() {
        let jobs = [job("漢字漢字", 7, 1), job("abc", 7, 2)];
        let lines = text_lines(&jobs, &[], None, 80);
        assert_eq!(lines[1], "漢字漢字  0:07  —  ttys003");
        assert_eq!(lines[2], "abc       0:07  —  ttys003");
        // Seven columns for the title: the fourth character does not fit beside `…`.
        let cut = text_lines(&jobs, &[], None, 7 + 18);
        assert_eq!(cut[1], "漢字漢…  0:07  —  ttys003");
        assert_eq!(cut[2], "abc      0:07  —  ttys003");
        let odd = text_lines(&jobs, &[], None, 6 + 18);
        assert_eq!(odd[1], "漢字…   0:07  —  ttys003");
        assert_eq!(odd[2], "abc     0:07  —  ttys003");
        for max in 0..30 {
            for line in top_lines(&jobs, &[], &[], &[], None, max, 10) {
                assert!(line.iter().map(|s| width(&s.text)).sum::<usize>() <= max);
            }
        }
    }

    #[test]
    fn step_lines_are_cut_to_the_width() {
        for width in 0..40 {
            let steps = running(vec![step(1, None, "dist/index.js serve", 3)]);
            for line in top_lines(&[job("make", 9, 1)], &[], &[steps], &[], None, width, 10) {
                assert!(text(&line).chars().count() <= width);
            }
        }
    }

    #[test]
    fn header_counts_and_rows_have_columns_in_order() {
        let lines = text_lines(
            &[job("npm install", 7, 1), job("a.py", 754, 2)],
            &[Liveness::Working, Liveness::Quiet(47)],
            None,
            80,
        );
        assert_eq!(lines[0], "tw top · 2 jobs · q to quit");
        assert_eq!(lines[1], "npm install   0:07  working    ttys003");
        assert_eq!(lines[2], "a.py         12:34  quiet 47s  ttys003");
    }

    #[test]
    fn empty_and_error_states() {
        let lines = text_lines(&[], &[], None, 80);
        assert_eq!(lines[0], "tw top · 0 jobs · q to quit");
        assert_eq!(lines[1], "No jobs running in your terminals.");
        assert!(text_lines(&[], &[], Some("boom"), 80)[0].contains("error: boom"));
    }

    #[test]
    fn narrow_width_cuts_the_title_and_never_panics() {
        let lines = text_lines(&[job("npm install · web-app", 7, 1)], &[], None, 25);
        assert_eq!(lines[1], "npm in…  0:07  —  ttys003");
        for w in 0..30 {
            for l in text_lines(&[job("npm install · web-app", 7, 1)], &[], None, w) {
                assert!(l.chars().count() <= w);
            }
        }
    }

    #[test]
    fn paused_and_unreadable_labels() {
        let jobs = [job("a", 6, 1), job("b", 7, 2)];
        let lines = text_lines(&jobs, &[Liveness::Paused, Liveness::Unknown], None, 80);
        assert_eq!(lines[1], "a  0:06  paused  ttys003");
        assert_eq!(lines[2], "b  0:07  —       ttys003");
    }

    #[test]
    fn rows_keep_the_given_order() {
        let lines = text_lines(&[job("old", 90, 1), job("new", 10, 2)], &[], None, 80);
        assert!(lines[1].starts_with("old"));
        assert!(lines[2].starts_with("new"));
    }

    #[test]
    fn a_jobs_steps_share_its_colour() {
        let jobs = [job("a", 9, 1), job("b", 9, 2)];
        let steps = [
            running(vec![step(1, None, "x", 3)]),
            JobSteps {
                running: vec![step(2, None, "y", 3), step(3, Some(2), "z", 2)],
                finished: vec![finished("w", 1, 1)],
            },
        ];
        let lines = top_lines(&jobs, &[], &steps, &[1, 4], None, 80, 20);
        let colours: Vec<Style> = lines
            .iter()
            .flatten()
            .map(|s| s.style)
            .filter(|s| matches!(s, Style::Title(_) | Style::Name(_)))
            .collect();
        assert_eq!(
            colours,
            [
                Style::Title(1),
                Style::Name(1),
                Style::Title(4),
                Style::Name(4),
                Style::Name(4),
                Style::Name(4),
            ]
        );
    }
}
