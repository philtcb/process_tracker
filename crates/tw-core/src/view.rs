use std::collections::{HashMap, HashSet};

use crate::activity::{Activity, Phase};
use crate::format::{fitting, format_duration, format_elapsed, format_quiet, width};
use crate::panel::Panel;
use crate::select::Job;
use crate::steps::{JobSteps, Step, TreeProcess};
use crate::tracker::{Liveness, TRACE_TICKS};

const COLUMN_GAP: usize = 2;
/// How deep the step tree indents; deeper steps are folded into the last level.
const MAX_DEPTH: usize = 3;
/// How many finished entries each job lists before folding the rest.
const FINISHED_SHOWN: usize = 3;
/// How many cells the progress bar is wide.
const BAR_CELLS: usize = 10;
/// How wide the widest percentage, `99%`, is.
const PERCENT_WIDTH: usize = 3;
/// The most lines the details panel takes, its box included.
const PANEL_LINES: usize = 9;
/// The columns the panel's box takes on both sides of its text.
const BOX_WIDTH: usize = 4;
/// The lines the picked job's tree gets ahead of other jobs' trees.
const PICKED_TREE_LINES: usize = 3;
/// The keys listed in the header once a job is selected.
const KEYS: &str = "↑↓ select · enter details · space fold · t tree · q quit";

/// How one piece of a line is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Plain,
    Bold,
    Dim,
    Green,
    Yellow,
    /// Blinking: the newest tick of a full activity trace, so an idle job still reads as live.
    Live,
    /// Dim and blinking: the newest tick of a full trace when that second used no CPU.
    LiveDim,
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
    /// Part of the selected job's row, drawn bold and underlined.
    pub selected: bool,
}

/// One screen line.
pub type StyledLine = Vec<Segment>;

fn segment(text: impl Into<String>, style: Style) -> Segment {
    Segment {
        text: text.into(),
        style,
        selected: false,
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

/// How one job's processes are listed under its row.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Shown {
    #[default]
    Steps,
    /// All its steps on one line.
    Folded,
    /// Every process of the job instead of its steps.
    Tree(Vec<TreeProcess>),
}

/// One line that stands for all of a job's steps.
fn folded_rows(steps: &JobSteps) -> Vec<Row> {
    let running = steps.running.len();
    let total = running + steps.finished.iter().map(|f| f.count).sum::<usize>();
    if total == 0 {
        return Vec::new();
    }
    let noun = if total == 1 { "step" } else { "steps" };
    let text = format!("▸ {total} {noun} ({running} running)");
    vec![Row {
        depth: 0,
        entry: vec![segment(text, Style::Plain)],
        folder: None,
        steps: total,
    }]
}

/// A job's processes as tree entries, `name (pid)`.
fn process_rows(tree: &[TreeProcess], colour: usize) -> Vec<Row> {
    tree.iter()
        .map(|p| Row {
            depth: p.depth,
            entry: vec![
                segment(printable(&p.name), Style::Name(colour)),
                segment(format!(" ({})", p.pid), Style::Dim),
            ],
            folder: None,
            steps: 1,
        })
        .collect()
}

/// Text with anything that would move the cursor replaced.
fn printable(text: &str) -> String {
    text.replace(|c: char| c.is_control(), "?")
}

/// The details panel as a box `max` columns wide, cut from the bottom to `room` lines.
fn panel_lines(panel: &Panel, max: usize, room: usize) -> Vec<StyledLine> {
    let room = room.min(PANEL_LINES);
    if room < 2 || max < BOX_WIDTH {
        return Vec::new();
    }
    let inner = max - BOX_WIDTH;
    let mut text = vec![format!("Process  {}", panel.process)];
    text.extend(panel.command.iter().map(|c| format!("Command  {c}")));
    text.extend(panel.body.lines(inner));
    text.truncate(room - 2);
    let rule = "─".repeat(max - 2);
    let mut lines = vec![vec![segment(format!("┌{rule}┐"), Style::Dim)]];
    for line in text {
        let line = truncate(&printable(&line), inner);
        let pad = " ".repeat(inner - width(&line));
        lines.push(vec![
            segment("│ ", Style::Dim),
            segment(format!("{line}{pad}"), Style::Plain),
            segment(" │", Style::Dim),
        ]);
    }
    lines.push(vec![segment(format!("└{rule}┘"), Style::Dim)]);
    lines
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

/// Shares lines like `share_lines`, first making sure the picked job's tree has a few.
fn share_with_picked(wanted: &[usize], spare: usize, picked: Option<usize>) -> Vec<usize> {
    let given = share_lines(wanted, spare);
    let Some(picked) = picked else {
        return given;
    };
    let least = wanted[picked].min(PICKED_TREE_LINES).min(spare);
    if given[picked] >= least {
        return given;
    }
    let mut others = wanted.to_vec();
    others[picked] = 0;
    let mut given = share_lines(&others, spare - least);
    given[picked] = least;
    given
}

/// Fits one job's rows into `room` lines, counting the entries that did not fit.
fn fit_rows(mut rows: Vec<Row>, room: usize, noun: (&str, &str)) -> Vec<StyledLine> {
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
    let noun = if steps == 1 { noun.0 } else { noun.1 };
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

/// Adds text to a line, joining it to the last segment when the style is the same.
fn push_text(line: &mut StyledLine, text: &str, style: Style) {
    match line.last_mut() {
        Some(last) if last.style == style => last.text.push_str(text),
        _ if !text.is_empty() => line.push(segment(text, style)),
        _ => {}
    }
}

/// One job row: the command before the project name highlighted, then the other columns.
fn job_row(job_title: &str, shown: &str, rest: StyledLine, colour: usize) -> StyledLine {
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
    push_text(&mut line, project, Style::Plain);
    for s in rest {
        push_text(&mut line, &s.text, s.style);
    }
    line
}

/// The colour index of the job at `i`, or the first colour when none was given.
fn colour_of(colours: &[usize], i: usize) -> usize {
    colours.get(i).copied().unwrap_or(0)
}

/// The colour a liveness is drawn in.
fn liveness_style(liveness: Liveness) -> Style {
    match liveness {
        Liveness::Working => Style::Green,
        Liveness::Quiet(_) => Style::Dim,
        Liveness::Paused => Style::Yellow,
        Liveness::Unknown => Style::Plain,
    }
}

/// The text of the phase column.
fn phase_label(phase: &Phase) -> String {
    match phase {
        Phase::Building { program, count: 1 } => format!("building {program}"),
        Phase::Building { program, count } => format!("building {program} ×{count}"),
        Phase::Downloading => "downloading".to_string(),
        Phase::WritingFiles => "writing files".to_string(),
        Phase::Computing => "computing".to_string(),
    }
}

/// The dim cell behind the sparkline and the progress bar.
const BACKGROUND: char = '░';
/// The sparkline level for a second with no CPU.
const IDLE_TICK: char = '▁';

/// The empty bar shown where a job has no measurable progress.
fn no_progress() -> String {
    BACKGROUND.to_string().repeat(BAR_CELLS)
}

/// A progress bar and its percentage.
fn progress_bar(percent: u8) -> String {
    let done = (usize::from(percent) * BAR_CELLS / 100).min(BAR_CELLS);
    format!(
        "{}{} {:>PERCENT_WIDTH$}",
        "▓".repeat(done),
        "░".repeat(BAR_CELLS - done),
        format!("{percent}%")
    )
}

/// The narrowest the optional columns may be, so they do not come and go.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ColumnWidths {
    pub phase: usize,
    pub bar: usize,
}

impl ColumnWidths {
    /// Widens the columns to hold what these jobs are doing.
    pub fn grow(&mut self, activity: &[Activity]) {
        for a in activity {
            let phase = a.phase.as_ref().map_or(0, |p| width(&phase_label(p)));
            let bar = a.percent.map_or(0, |p| width(&progress_bar(p)));
            self.phase = self.phase.max(phase);
            self.bar = self.bar.max(bar);
        }
    }
}

/// Everything `tw top` draws; the lists after `jobs` follow its order.
#[derive(Clone, Copy, Default)]
pub struct TopView<'a> {
    pub jobs: &'a [Job],
    pub liveness: &'a [Liveness],
    pub activity: &'a [Activity],
    pub steps: &'a [JobSteps],
    pub colours: &'a [usize],
    pub error: Option<&'a str>,
    /// Columns already seen, kept at their width.
    pub widths: ColumnWidths,
    /// Which job is picked, if any.
    pub selected: Option<usize>,
    pub shown: &'a [Shown],
    /// The picked job's open details panel.
    pub panel: Option<&'a Panel>,
}

/// The dim row naming columns, given each name's first cell and column width.
fn column_names(columns: &[(&str, usize, usize)], max: usize) -> StyledLine {
    let mut text = String::new();
    for &(name, start, w) in columns {
        let w = w.min(max.saturating_sub(start));
        if w > 0 {
            text.push_str(&" ".repeat(start.saturating_sub(width(&text))));
            text.push_str(&truncate(name, w));
        }
    }
    vec![segment(text, Style::Dim)]
}

/// The header of `tw top`, the column names and one row per job, or the empty message.
fn job_lines(view: &TopView, max: usize) -> Vec<StyledLine> {
    let TopView {
        jobs,
        liveness,
        activity,
        colours,
        error,
        widths,
        selected,
        ..
    } = *view;
    let plain = |line: String| vec![segment(line, Style::Plain)];
    let header = match error {
        Some(e) => format!("tw top · error: {e} · q to quit"),
        None => {
            let noun = if jobs.len() == 1 { "job" } else { "jobs" };
            let keys = if selected.is_some_and(|i| i < jobs.len()) {
                KEYS
            } else {
                "q to quit"
            };
            format!("tw top · {} {noun} · {keys}", jobs.len())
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
    let states: Vec<Liveness> = (0..jobs.len())
        .map(|i| liveness.get(i).copied().unwrap_or(Liveness::Unknown))
        .collect();
    let labels: Vec<String> = states.iter().map(|&s| liveness_label(s)).collect();
    // Never narrower than its column name, so the header row can say "state".
    let w_live = labels
        .iter()
        .map(|l| width(l))
        .max()
        .unwrap_or(0)
        .max(width("state"));
    let w_tty = jobs.iter().map(|j| width(&j.tty)).max().unwrap_or(0);
    let none = Activity::default();
    let doing: Vec<&Activity> = (0..jobs.len())
        .map(|i| activity.get(i).unwrap_or(&none))
        .collect();
    let phases: Vec<String> = doing
        .iter()
        .map(|a| a.phase.as_ref().map_or_else(String::new, phase_label))
        .collect();
    let bars: Vec<String> = doing
        .iter()
        .map(|a| a.percent.map_or_else(String::new, progress_bar))
        .collect();
    // Each optional column's width; zero when no job has anything to put there.
    let mut w_trace = if doing.iter().any(|a| !a.trace.is_empty()) {
        TRACE_TICKS
    } else {
        0
    };
    let mut w_phase = phases
        .iter()
        .map(|p| width(p))
        .fold(widths.phase, usize::max);
    // The bar column is always there, so the row keeps its shape; jobs without progress show it empty.
    let mut w_bar = bars
        .iter()
        .map(|b| width(b))
        .fold(widths.bar.max(width(&no_progress())), usize::max);
    let widest = jobs.iter().map(|j| width(&j.title)).max().unwrap_or(0);
    let fixed = |w_trace: usize, w_phase: usize, w_bar: usize| {
        let extra = |w: usize, gap: usize| if w > 0 { w + gap } else { 0 };
        COLUMN_GAP * 3
            + w_time
            + w_live
            + w_tty
            + extra(w_trace, 1)
            + extra(w_phase, COLUMN_GAP)
            + extra(w_bar, COLUMN_GAP)
    };
    // On a narrow screen columns go one at a time before any title is cut.
    if widest + fixed(w_trace, w_phase, w_bar) > max {
        w_trace = 0;
    }
    if widest + fixed(w_trace, w_phase, w_bar) > max {
        w_bar = 0;
    }
    if widest + fixed(w_trace, w_phase, w_bar) > max {
        w_phase = 0;
    }
    let w_title = widest.min(max.saturating_sub(fixed(w_trace, w_phase, w_bar)));
    let gap = " ".repeat(COLUMN_GAP);
    let padded =
        |text: &str, w: usize| format!("{text}{}", " ".repeat(w.saturating_sub(width(text))));
    let at_trace = w_title + w_time + COLUMN_GAP * 2;
    let at_state = at_trace + if w_trace > 0 { w_trace + 1 } else { 0 };
    let at_phase = at_state + w_live + COLUMN_GAP;
    let at_bar = at_phase + if w_phase > 0 { w_phase + COLUMN_GAP } else { 0 };
    let columns = [
        ("CPU (10 s)", at_trace, w_trace),
        ("state", at_state, w_live),
        ("phase", at_phase, w_phase),
        ("progress", at_bar, w_bar),
    ];
    lines.push(column_names(&columns, max));
    for (i, job) in jobs.iter().enumerate() {
        let title = truncate(&job.title, w_title);
        let pad = " ".repeat(w_title - width(&title));
        let mut rest = vec![segment(
            format!("{pad}{gap}{:>w_time$}{gap}", times[i]),
            Style::Plain,
        )];
        if w_trace > 0 {
            // Oldest tick on the left, filling rightwards over a dim background like the bar;
            // a second with no CPU is background too. Once the trace is full, its newest
            // (rightmost) cell blinks, so an idle job still reads as live.
            let ticks: Vec<char> = doing[i].trace.chars().collect();
            let full = ticks.len() >= w_trace;
            for (n, &tick) in ticks.iter().enumerate() {
                let idle = tick == IDLE_TICK;
                let style = match (full && n + 1 == ticks.len(), idle) {
                    (true, true) => Style::LiveDim,
                    (true, false) => Style::Live,
                    (false, true) => Style::Dim,
                    (false, false) => Style::Plain,
                };
                let cell = if idle { BACKGROUND } else { tick };
                rest.push(segment(cell.to_string(), style));
            }
            let empty = BACKGROUND
                .to_string()
                .repeat(w_trace.saturating_sub(ticks.len()));
            if !empty.is_empty() {
                rest.push(segment(empty, Style::Dim));
            }
            rest.push(segment(" ", Style::Plain));
        }
        rest.push(segment(labels[i].clone(), liveness_style(states[i])));
        let mut tail = padded("", w_live - width(&labels[i]));
        if w_phase > 0 {
            tail.push_str(&gap);
            tail.push_str(&padded(&phases[i], w_phase));
        }
        if w_bar > 0 {
            tail.push_str(&gap);
            if bars[i].is_empty() {
                rest.push(segment(std::mem::take(&mut tail), Style::Plain));
                rest.push(segment(padded(&no_progress(), w_bar), Style::Dim));
            } else {
                tail.push_str(&padded(&bars[i], w_bar));
            }
        }
        rest.push(segment(format!("{tail}{gap}{}", job.tty), Style::Plain));
        let row = job_row(&job.title, &title, rest, colour_of(colours, i));
        let mut row = truncate_line(row, max);
        for s in &mut row {
            s.selected = selected == Some(i);
        }
        lines.push(row);
    }
    lines
}

/// The lines `tw top` shows: the headers, then each job's row, panel and tree, at most `height`.
pub fn top_lines(view: &TopView, width: usize, height: usize) -> Vec<StyledLine> {
    let TopView {
        jobs,
        steps,
        colours,
        selected,
        shown,
        panel,
        error,
        ..
    } = *view;
    let mut text = job_lines(view, width).into_iter();
    let mut lines: Vec<StyledLine> = text.next().into_iter().collect();
    let names = (error.is_none() && !jobs.is_empty())
        .then(|| text.next())
        .flatten();
    // A screen too short for the column names and a job keeps the job.
    lines.extend(names.filter(|_| height > 2));
    let head = lines.len();
    let selected = selected.filter(|&i| error.is_none() && i < jobs.len());
    // The panel may take all that the headers and its job's row leave, ahead of any tree.
    let panel: Option<(usize, Vec<StyledLine>)> = selected
        .zip(panel)
        .map(|(i, p)| (i, panel_lines(p, width, height.saturating_sub(head + 1))));
    let panel_height = panel.as_ref().map_or(0, |(_, l)| l.len());
    // Jobs scrolled off the top so the picked job's row and panel are on screen.
    let first = selected.map_or(0, |i| {
        (i + head + 1 + panel_height).saturating_sub(height).min(i)
    });
    let rows: Vec<(Vec<Row>, (&str, &str))> = (0..jobs.len())
        .map(|i| {
            let colour = colour_of(colours, i);
            let steps_noun = ("step", "steps");
            match (shown.get(i), steps.get(i)) {
                (Some(Shown::Tree(tree)), _) => {
                    (process_rows(tree, colour), ("process", "processes"))
                }
                (Some(Shown::Folded), Some(job_steps)) => (folded_rows(job_steps), steps_noun),
                (_, Some(job_steps)) => {
                    let mut rows = Vec::new();
                    tree_rows(&job_nodes(job_steps), 0, colour, &mut rows);
                    (rows, steps_noun)
                }
                (_, None) => (Vec::new(), steps_noun),
            }
        })
        .collect();
    let wanted: Vec<usize> = rows
        .iter()
        .skip(first)
        .map(|(r, _)| r.iter().map(Row::height).sum())
        .collect();
    let spare = height.saturating_sub(head + jobs.len() - first + panel_height);
    let rooms = share_with_picked(&wanted, spare, selected.map(|i| i - first));
    let mut trees = rows.into_iter().enumerate().skip(first).zip(rooms);
    for line in text.skip(first) {
        lines.push(line);
        if let Some(((i, (rows, noun)), room)) = trees.next() {
            if let Some((_, boxed)) = panel.as_ref().filter(|(at, _)| *at == i) {
                lines.extend(boxed.iter().cloned());
            }
            let tree = fit_rows(rows, room, noun);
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
        let view = TopView {
            jobs,
            liveness,
            error,
            ..Default::default()
        };
        top_lines(&view, width, 100).iter().map(text).collect()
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
        let lines = top_lines(
            &TopView {
                jobs: &jobs,
                steps: &[steps],
                ..Default::default()
            },
            80,
            height,
        );
        lines.iter().skip(3).map(text).collect()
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
        let lines = top_lines(
            &TopView {
                jobs: &[job("make", 9, 1)],
                steps: &[steps],
                ..Default::default()
            },
            80,
            10,
        );
        assert_eq!(
            lines[3],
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
        let lines = top_lines(
            &TopView {
                jobs: &jobs,
                ..Default::default()
            },
            80,
            10,
        );
        assert_eq!(
            lines[2],
            [
                segment("npm install", Style::Title(0)),
                segment(" · web-app  0:07  —      ", Style::Plain),
                segment("░░░░░░░░░░", Style::Dim),
                segment("  ttys003", Style::Plain),
            ]
        );
        assert_eq!(
            lines[3],
            [
                segment("make", Style::Title(0)),
                segment("                   0:09  —      ", Style::Plain),
                segment("░░░░░░░░░░", Style::Dim),
                segment("  ttys003", Style::Plain),
            ]
        );
        let cut = top_lines(
            &TopView {
                jobs: &jobs[..1],
                ..Default::default()
            },
            25,
            10,
        );
        assert_eq!(
            cut[2],
            [
                segment("np…", Style::Title(0)),
                segment("  0:07  —      ttys003", Style::Plain),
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
            let lines = top_lines(
                &TopView {
                    jobs: &jobs,
                    steps: &steps,
                    ..Default::default()
                },
                80,
                height,
            );
            lines.iter().map(text).collect()
        };
        assert_eq!(screen(8).len(), 8);
        let cut = screen(7);
        assert_eq!(cut[3], "├─ ▸ RUNNING x (0:03)");
        assert_eq!(cut[4], "└─ … 2 more steps");
        assert!(cut[5].starts_with('b'));
        assert_eq!(cut[6], "└─ ▸ RUNNING w (0:01)");
        let none = screen(4);
        assert!(none[2].starts_with('a') && none[3].starts_with('b'));
        // Too short for the column names and a job: the job stays.
        assert_eq!(screen(2).len(), 2);
        assert!(screen(2)[1].starts_with('a'));
    }

    #[test]
    fn the_picked_jobs_tree_gets_three_lines_from_other_trees() {
        let jobs = [job("a", 9, 1), job("b", 9, 2), job("c", 9, 3)];
        let steps =
            [1, 2, 3].map(|_| running(["w", "x", "y", "z"].map(|t| step(1, None, t, 3)).to_vec()));
        let tree = [1, 2, 3, 4].map(|pid| TreeProcess {
            depth: 0,
            name: "cc".into(),
            pid,
        });
        let raw = [Shown::Steps, Shown::Steps, Shown::Tree(tree.to_vec())];
        // The tree lines under each job on a screen with four to spare.
        let under = |selected, shown: &[Shown]| -> Vec<usize> {
            let view = TopView {
                jobs: &jobs,
                steps: &steps,
                selected,
                shown,
                ..Default::default()
            };
            let lines: Vec<String> = top_lines(&view, 80, 9).iter().map(text).collect();
            let mut counts = Vec::new();
            for line in &lines[2..] {
                match counts.last_mut() {
                    Some(n) if line.starts_with(['├', '└', '│']) => *n += 1,
                    _ => counts.push(0),
                }
            }
            counts
        };
        assert_eq!(under(None, &[]), [2, 1, 1]);
        assert_eq!(under(Some(2), &[]), [1, 0, 3]);
        assert_eq!(under(Some(2), &raw), [1, 0, 3]);
        assert_eq!(under(Some(0), &[]), [3, 1, 0]);
        // A tree shorter than three lines only takes what it has.
        assert_eq!(share_with_picked(&[5, 1], 2, Some(1)), [1, 1]);
        assert_eq!(share_with_picked(&[5, 5], 2, Some(1)), [0, 2]);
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
            tree(steps(), 7),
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
            tree(inner(), 8),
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
        let lines = top_lines(
            &TopView {
                jobs: &jobs,
                liveness: &live,
                steps: &steps,
                error: Some("boom"),
                ..Default::default()
            },
            80,
            10,
        );
        let shown: Vec<String> = lines.iter().map(text).collect();
        assert_eq!(shown, ["tw top · error: boom · q to quit"]);
        assert_eq!(text_lines(&[], &[], Some("boom"), 80).len(), 1);
    }

    #[test]
    fn wide_titles_keep_columns_aligned_and_are_not_split() {
        let jobs = [job("漢字漢字", 7, 1), job("abc", 7, 2)];
        let lines = text_lines(&jobs, &[], None, 80);
        assert_eq!(lines[2], "漢字漢字  0:07  —      ░░░░░░░░░░  ttys003");
        assert_eq!(lines[3], "abc       0:07  —      ░░░░░░░░░░  ttys003");
        // Seven columns for the title: the fourth character does not fit beside `…`.
        let cut = text_lines(&jobs, &[], None, 7 + 22);
        assert_eq!(cut[2], "漢字漢…  0:07  —      ttys003");
        assert_eq!(cut[3], "abc      0:07  —      ttys003");
        let odd = text_lines(&jobs, &[], None, 6 + 22);
        assert_eq!(odd[2], "漢字…   0:07  —      ttys003");
        assert_eq!(odd[3], "abc     0:07  —      ttys003");
        for max in 0..30 {
            for line in top_lines(
                &TopView {
                    jobs: &jobs,
                    ..Default::default()
                },
                max,
                10,
            ) {
                assert!(line.iter().map(|s| width(&s.text)).sum::<usize>() <= max);
            }
        }
    }

    #[test]
    fn step_lines_are_cut_to_the_width() {
        for width in 0..40 {
            let steps = running(vec![step(1, None, "dist/index.js serve", 3)]);
            for line in top_lines(
                &TopView {
                    jobs: &[job("make", 9, 1)],
                    steps: &[steps],
                    ..Default::default()
                },
                width,
                10,
            ) {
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
        assert_eq!(
            lines[2],
            "npm install   0:07  working    ░░░░░░░░░░  ttys003"
        );
        assert_eq!(
            lines[3],
            "a.py         12:34  quiet 47s  ░░░░░░░░░░  ttys003"
        );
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
        assert_eq!(lines[2], "np…  0:07  —      ttys003");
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
        assert_eq!(lines[2], "a  0:06  paused  ░░░░░░░░░░  ttys003");
        assert_eq!(lines[3], "b  0:07  —       ░░░░░░░░░░  ttys003");
    }

    #[test]
    fn rows_keep_the_given_order() {
        let lines = text_lines(&[job("old", 90, 1), job("new", 10, 2)], &[], None, 80);
        assert!(lines[2].starts_with("old"));
        assert!(lines[3].starts_with("new"));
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
        let lines = top_lines(
            &TopView {
                jobs: &jobs,
                steps: &steps,
                colours: &[1, 4],
                ..Default::default()
            },
            80,
            20,
        );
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

    fn activity(trace: &str, phase: Option<Phase>, percent: Option<u8>) -> Activity {
        Activity {
            trace: trace.into(),
            phase,
            percent,
        }
    }

    /// The job rows for one working copy and one quiet job.
    fn busy_rows(width: usize) -> Vec<String> {
        let jobs = [job("cp big.iso", 7, 1), job("make", 9, 2)];
        let doing = [
            activity("▁▅█", Some(Phase::WritingFiles), Some(45)),
            activity("▁", None, None),
        ];
        let view = TopView {
            jobs: &jobs,
            liveness: &[Liveness::Working, Liveness::Quiet(3)],
            activity: &doing,
            ..Default::default()
        };
        let lines = top_lines(&view, width, 10);
        lines.iter().skip(2).map(text).collect()
    }

    #[test]
    fn rows_show_sparkline_phase_and_bar_between_state_and_terminal() {
        assert_eq!(
            busy_rows(80),
            [
                "cp big.iso  0:07  ░▅█░░░░░░░ working   writing files  ▓▓▓▓░░░░░░ 45%  ttys003",
                "make        0:09  ░░░░░░░░░░ quiet 3s                 ░░░░░░░░░░      ttys003",
            ]
        );
    }

    #[test]
    fn only_a_full_traces_newest_cell_blinks() {
        let styles_of = |trace: &str| {
            let jobs = [job("a", 9, 1)];
            let doing = [activity(trace, None, None)];
            let view = TopView {
                jobs: &jobs,
                liveness: &[Liveness::Working],
                activity: &doing,
                ..Default::default()
            };
            let lines = top_lines(&view, 80, 10);
            lines[2].iter().map(|s| s.style).collect::<Vec<_>>()
        };
        let blinking = |trace: &str| {
            styles_of(trace)
                .into_iter()
                .filter(|s| matches!(s, Style::Live | Style::LiveDim))
                .collect::<Vec<_>>()
        };
        assert_eq!(blinking("▂▂▂▂▂▂▂▂▂█"), [Style::Live]);
        assert_eq!(blinking("▂▂▂▂▂▂▂▂▂▁"), [Style::LiveDim]);
        assert!(blinking("▂▅█").is_empty());
    }

    #[test]
    fn narrow_screens_drop_sparkline_then_bar_then_phase_then_cut_titles() {
        let full = busy_rows(80)[0].chars().count();
        let no_trace = "cp big.iso  0:07  working   writing files  ▓▓▓▓░░░░░░ 45%  ttys003";
        let no_bar = "cp big.iso  0:07  working   writing files  ttys003";
        let no_phase = "cp big.iso  0:07  working   ttys003";
        assert_eq!(busy_rows(full - 1)[0], no_trace);
        assert_eq!(busy_rows(no_trace.chars().count())[0], no_trace);
        assert_eq!(busy_rows(no_trace.chars().count() - 1)[0], no_bar);
        assert_eq!(busy_rows(no_bar.chars().count() - 1)[0], no_phase);
        assert_eq!(
            busy_rows(no_phase.chars().count() - 1)[0],
            "cp big.i…  0:07  working   ttys003"
        );
        for width in 0..full {
            for row in busy_rows(width) {
                assert!(row.chars().count() <= width);
            }
        }
    }

    #[test]
    fn bars_fill_one_cell_per_tenth() {
        assert_eq!(progress_bar(0), "░░░░░░░░░░  0%");
        assert_eq!(progress_bar(9), "░░░░░░░░░░  9%");
        assert_eq!(progress_bar(99), "▓▓▓▓▓▓▓▓▓░ 99%");
    }

    #[test]
    fn building_names_the_program_and_count() {
        let phase = Phase::Building {
            program: "cc1".into(),
            count: 3,
        };
        assert_eq!(phase_label(&phase), "building cc1 ×3");
        let one = Phase::Building {
            program: "cc1".into(),
            count: 1,
        };
        assert_eq!(phase_label(&one), "building cc1");
    }

    #[test]
    fn state_words_are_coloured() {
        let jobs = [
            job("a", 9, 1),
            job("b", 9, 2),
            job("c", 9, 3),
            job("d", 9, 4),
        ];
        let view = TopView {
            jobs: &jobs,
            liveness: &[Liveness::Working, Liveness::Quiet(3), Liveness::Paused],
            ..Default::default()
        };
        let lines = top_lines(&view, 80, 10);
        let style_of = |line: usize, word: &str| {
            let found = lines[line].iter().find(|s| s.text.contains(word));
            found.map(|s| s.style)
        };
        assert_eq!(style_of(2, "working"), Some(Style::Green));
        assert_eq!(style_of(3, "quiet 3s"), Some(Style::Dim));
        assert_eq!(style_of(4, "paused"), Some(Style::Yellow));
        assert_eq!(style_of(5, "—"), Some(Style::Plain));
    }

    fn panel() -> Panel {
        Panel {
            process: "CPU 1% · pid 1".into(),
            command: Some("make 漢字漢字漢字漢字".into()),
            body: crate::panel::PanelBody::Computing {
                cpu_percent: Some(5),
                threads: None,
                memory: None,
                growing: None,
            },
        }
    }

    /// Two jobs with two steps each and the first one's panel open.
    fn panel_screen(width: usize, height: usize) -> Vec<String> {
        let jobs = [job("a", 9, 1), job("b", 9, 2)];
        let steps = [1, 2].map(|_| running(vec![step(1, None, "x", 3), step(2, None, "y", 2)]));
        let panel = panel();
        let view = TopView {
            jobs: &jobs,
            steps: &steps,
            selected: Some(0),
            panel: Some(&panel),
            ..Default::default()
        };
        top_lines(&view, width, height).iter().map(text).collect()
    }

    #[test]
    fn the_panel_sits_between_its_row_and_steps() {
        let lines = panel_screen(30, 40);
        assert!(lines[2].starts_with('a'));
        assert_eq!(lines[3], format!("┌{}┐", "─".repeat(28)));
        assert_eq!(lines[4], "│ Process  CPU 1% · pid 1    │");
        assert_eq!(lines[5], "│ Command  make 漢字漢字漢…  │");
        assert_eq!(lines[6], "│ CPU 5%                     │");
        assert_eq!(lines[7], format!("└{}┘", "─".repeat(28)));
        assert_eq!(lines[8], "├─ ▸ RUNNING x (0:03)");
    }

    #[test]
    fn steps_are_cut_before_the_panel_and_its_box_stays_closed() {
        // Both headers, two rows and a five-line panel leave no room for steps.
        let lines = panel_screen(30, 9);
        assert_eq!(lines.len(), 9);
        assert!(lines[7].starts_with('└') && lines[8].starts_with('b'));
        let short = panel_screen(30, 6);
        assert_eq!(short.len(), 6);
        assert!(short[3].starts_with('┌') && short[5].starts_with('└'));
        // One line cannot hold a box.
        assert!(panel_screen(30, 4)[3].starts_with('b'));
        for w in 0..30 {
            for h in 0..12 {
                let lines = panel_screen(w, h);
                assert!(lines.len() <= h);
                assert!(lines.iter().all(|l| crate::format::width(l) <= w));
            }
        }
    }

    #[test]
    fn a_long_panel_takes_nine_lines() {
        let mut long = panel();
        long.body = crate::panel::PanelBody::Downloading {
            peers: (0..5)
                .map(|i| format!("10.0.0.{i}:80 established"))
                .collect(),
            total: 5,
        };
        let mut many = long.clone();
        many.body = crate::panel::PanelBody::Building {
            children: (0..8).map(|i| format!("compiler{i} 99%")).collect(),
            finished: vec!["cc ×2".into()],
        };
        assert_eq!(panel_lines(&many, 30, 40).len(), PANEL_LINES);
        assert_eq!(panel_lines(&long, 30, 40).len(), PANEL_LINES);
    }

    #[test]
    fn the_selected_row_is_marked_and_the_header_lists_keys() {
        let jobs = [job("a", 9, 1), job("b", 9, 2)];
        let view = TopView {
            jobs: &jobs,
            selected: Some(1),
            ..Default::default()
        };
        let lines = top_lines(&view, 80, 10);
        assert_eq!(text(&lines[0]), format!("tw top · 2 jobs · {KEYS}"));
        assert!(lines[2].iter().all(|s| !s.selected));
        assert!(lines[3]
            .iter()
            .all(|s| s.selected && s.style != Style::Reverse));
    }

    #[test]
    fn the_list_scrolls_to_keep_the_selected_row() {
        let names = ["a", "b", "c", "d", "e", "f"];
        let jobs = names.map(|n| job(n, 9, 1));
        let steps = names.map(|_| running(vec![step(1, None, "x", 3)]));
        let panel = panel();
        let screen = |selected, panel, height| -> Vec<String> {
            let view = TopView {
                jobs: &jobs,
                steps: &steps,
                selected: Some(selected),
                panel,
                ..Default::default()
            };
            top_lines(&view, 30, height).iter().map(text).collect()
        };
        let firsts = |lines: Vec<String>| -> Vec<char> {
            let rows = lines.iter().skip(2);
            rows.map(|l| l.chars().next().unwrap()).collect()
        };
        assert_eq!(firsts(screen(0, None, 5)), ['a', 'b', 'c']);
        assert_eq!(firsts(screen(5, None, 5)), ['d', 'e', 'f']);
        // The panel scrolls the list up as far as it needs, never past its own row.
        let open = screen(5, Some(&panel), 9);
        assert_eq!(firsts(open), ['e', 'f', '┌', '│', '│', '│', '└']);
        for (selected, name) in names.iter().enumerate() {
            for height in 2..20 {
                for panel in [None, Some(&panel)] {
                    let lines = screen(selected, panel, height);
                    assert!(lines.len() <= height);
                    assert!(lines.iter().any(|l| l.starts_with(name)));
                }
            }
        }
    }

    #[test]
    fn folded_steps_take_one_line() {
        let jobs = [job("make", 9, 1)];
        let steps = [JobSteps {
            running: vec![step(1, None, "x", 3), step(2, Some(1), "y", 2)],
            finished: vec![finished("w", 3, 1)],
        }];
        let view = TopView {
            jobs: &jobs,
            steps: &steps,
            shown: &[Shown::Folded],
            ..Default::default()
        };
        let lines: Vec<String> = top_lines(&view, 80, 10).iter().map(text).collect();
        assert_eq!(lines[3..], ["└─ ▸ 5 steps (2 running)"]);
    }

    #[test]
    fn the_raw_tree_names_processes_and_pids() {
        let jobs = [job("make", 9, 1)];
        let process = |depth, name: &str, pid| TreeProcess {
            depth,
            name: name.into(),
            pid,
        };
        let shown = [Shown::Tree(vec![
            process(0, "make", 1),
            process(1, "sh", 2),
            process(2, "cc1", 3),
            process(1, "ld", 4),
        ])];
        let screen = |height| -> Vec<String> {
            let view = TopView {
                jobs: &jobs,
                shown: &shown,
                ..Default::default()
            };
            top_lines(&view, 80, height).iter().map(text).collect()
        };
        assert_eq!(
            screen(10)[3..],
            [
                "└─ make (1)",
                "   ├─ sh (2)",
                "   │  └─ cc1 (3)",
                "   └─ ld (4)",
            ]
        );
        assert_eq!(screen(5)[4], "   └─ … 3 more processes");
    }

    #[test]
    fn seen_columns_keep_their_width() {
        let mut widths = ColumnWidths::default();
        widths.grow(&[activity("▁", Some(Phase::WritingFiles), Some(5))]);
        widths.grow(&[activity("▁", Some(Phase::Computing), None)]);
        assert_eq!(widths, ColumnWidths { phase: 13, bar: 14 });
        let jobs = [job("a", 9, 1)];
        let view = TopView {
            jobs: &jobs,
            widths,
            ..Default::default()
        };
        let row = text(&top_lines(&view, 80, 10)[2]);
        assert_eq!(
            row,
            "a  0:09  —                     ░░░░░░░░░░      ttys003"
        );
    }

    #[test]
    fn a_dim_row_names_the_columns() {
        let jobs = [job("cp big.iso", 7, 1), job("make", 9, 2)];
        let doing = [activity("▁▅█", Some(Phase::WritingFiles), Some(45))];
        let view = TopView {
            jobs: &jobs,
            liveness: &[Liveness::Working, Liveness::Quiet(3)],
            activity: &doing,
            selected: Some(0),
            ..Default::default()
        };
        let lines = top_lines(&view, 80, 10);
        assert_eq!(
            lines[1],
            [segment(
                "                  CPU (10 s) state     phase          progress",
                Style::Dim
            )]
        );
    }

    #[test]
    fn column_names_follow_the_columns_left_on_a_narrow_screen() {
        let jobs = [job("cp big.iso", 7, 1), job("make", 9, 2)];
        let doing = [activity("▁▅█", Some(Phase::WritingFiles), Some(45))];
        let names = |width: usize| {
            let view = TopView {
                jobs: &jobs,
                liveness: &[Liveness::Working, Liveness::Quiet(3)],
                activity: &doing,
                ..Default::default()
            };
            text(&top_lines(&view, width, 10)[1])
        };
        let rows = |width: usize| busy_rows(width)[0].chars().count();
        let no_trace = rows(rows(80) - 1);
        assert_eq!(
            names(no_trace),
            "                  state     phase          progress"
        );
        let no_bar = rows(no_trace - 1);
        assert_eq!(names(no_bar), "                  state     phase");
        assert_eq!(names(rows(no_bar - 1)), "                  state");
        for width in 0..80 {
            assert!(crate::format::width(&names(width)) <= width);
        }
    }

    #[test]
    fn the_state_column_is_never_narrower_than_its_name() {
        let lines = text_lines(&[job("a", 6, 1)], &[], None, 80);
        assert_eq!(lines[1], "         state  progress");
    }

    #[test]
    fn column_names_are_absent_with_no_jobs_or_an_error() {
        let jobs = [job("a", 9, 1)];
        for lines in [
            text_lines(&[], &[], None, 80),
            text_lines(&jobs, &[], Some("boom"), 80),
        ] {
            assert!(lines.iter().all(|l| !l.contains("progress")));
        }
    }
}
