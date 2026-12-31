use std::collections::{HashMap, HashSet};
use std::io::{self, IsTerminal};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::style::{Color, Modifier, Style as SpanStyle};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::Frame;
use tw_core::{
    Activity, ActivityTracker, ColumnWidths, Job, JobKey, JobSteps, Liveness, Panel, PanelTracker,
    Shown, Snapshot, StepTracker, Style, StyledLine, TopView, Tracker,
};

const TICK: Duration = Duration::from_secs(1);
/// The colours job titles are drawn in, in the order they are handed out.
const PALETTE: [Color; 6] = [
    Color::Cyan,
    Color::Magenta,
    Color::Yellow,
    Color::Green,
    Color::Blue,
    Color::LightMagenta,
];
/// How long a title's colour is kept after the title was last on screen.
const FORGET_AFTER: Duration = Duration::from_secs(60);

/// The colour given to each job title, and when that title was last on screen.
#[derive(Default)]
struct Colours {
    by_title: HashMap<String, (usize, Duration)>,
}

impl Colours {
    /// Gives each job its title's colour, picking the least-used one for a new title.
    fn assign(&mut self, now: Duration, jobs: &[Job]) -> Vec<usize> {
        let mut used = [0; PALETTE.len()];
        for job in jobs {
            if let Some((colour, seen)) = self.by_title.get_mut(&job.title) {
                *seen = now;
                used[*colour] += 1;
            }
        }
        self.by_title
            .retain(|_, (_, seen)| now.saturating_sub(*seen) < FORGET_AFTER);
        jobs.iter()
            .map(|job| {
                if let Some(&(colour, _)) = self.by_title.get(&job.title) {
                    return colour;
                }
                let colour = (0..PALETTE.len()).min_by_key(|&c| used[c]).unwrap_or(0);
                used[colour] += 1;
                self.by_title.insert(job.title.clone(), (colour, now));
                colour
            })
            .collect()
    }
}

/// What the user has picked and opened with the keyboard.
#[derive(Default)]
struct Picker {
    /// The picked job and where it was in the list.
    selected: Option<(JobKey, usize)>,
    panel: bool,
    folded: HashSet<JobKey>,
    raw: HashSet<JobKey>,
}

/// Adds the key to the set, or takes it out if it was there.
fn toggle(set: &mut HashSet<JobKey>, key: JobKey) {
    if !set.remove(&key) {
        set.insert(key);
    }
}

impl Picker {
    /// Applies one key press; only the arrows do anything before a job is picked.
    fn press(&mut self, key: &KeyEvent, jobs: &[Job]) {
        if key.kind == KeyEventKind::Release || key.modifiers.contains(KeyModifiers::CONTROL) {
            return;
        }
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => self.step(jobs, false),
            KeyCode::Down | KeyCode::Char('j') => self.step(jobs, true),
            code => {
                let Some((job, _)) = self.selected else {
                    return;
                };
                match code {
                    KeyCode::Enter => self.panel = !self.panel,
                    // Folding has nothing to act on while the raw tree is shown.
                    KeyCode::Char(' ') if !self.raw.contains(&job) => toggle(&mut self.folded, job),
                    KeyCode::Char('t') => toggle(&mut self.raw, job),
                    _ => {}
                }
            }
        }
    }

    /// Moves the pick one row; the first move picks the top or bottom job.
    fn step(&mut self, jobs: &[Job], down: bool) {
        let Some(last) = jobs.len().checked_sub(1) else {
            return;
        };
        let at = match self.index() {
            Some(at) if down => (at + 1).min(last),
            Some(at) => at.saturating_sub(1),
            None if down => 0,
            None => last,
        };
        self.selected = Some((jobs[at].key, at));
    }

    /// Stays on the picked job in a new list, or moves to the nearest one if it ended.
    fn follow(&mut self, jobs: &[Job]) {
        let listed: HashSet<JobKey> = jobs.iter().map(|j| j.key).collect();
        self.folded.retain(|k| listed.contains(k));
        self.raw.retain(|k| listed.contains(k));
        let Some((key, was)) = self.selected else {
            return;
        };
        let found = jobs.iter().position(|j| j.key == key);
        self.selected = found
            .or_else(|| jobs.len().checked_sub(1).map(|last| was.min(last)))
            .map(|at| (jobs[at].key, at));
        if self.selected.is_none() {
            self.panel = false;
        }
    }

    /// Where the picked job is in the list.
    fn index(&self) -> Option<usize> {
        self.selected.map(|(_, at)| at)
    }

    /// The job whose panel is open.
    fn panel_job(&self) -> Option<JobKey> {
        self.selected.filter(|_| self.panel).map(|(key, _)| key)
    }

    /// How each job's processes are to be listed.
    fn shown(&self, snapshot: &Snapshot, jobs: &[Job]) -> Vec<Shown> {
        jobs.iter()
            .map(|job| {
                if self.raw.contains(&job.key) {
                    Shown::Tree(tw_core::process_tree(snapshot, job))
                } else if self.folded.contains(&job.key) {
                    Shown::Folded
                } else {
                    Shown::Steps
                }
            })
            .collect()
    }
}

/// Runs the live view until the user quits.
pub fn run() -> ExitCode {
    if !io::stdout().is_terminal() {
        eprintln!("tw: tw top needs a terminal");
        return ExitCode::from(1);
    }
    // Fail before touching the screen where the platform is unsupported.
    if let Err(e) = tw_platform::snapshot() {
        eprintln!("tw: {e}");
        return ExitCode::from(1);
    }
    let mut terminal = match ratatui::try_init() {
        Ok(terminal) => terminal,
        Err(e) => {
            ratatui::restore();
            eprintln!("tw: {e}");
            return ExitCode::from(1);
        }
    };
    let result = event_loop(&mut terminal);
    ratatui::restore();
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("tw: {e}");
            ExitCode::from(1)
        }
    }
}

/// True for q, Esc or Ctrl-C.
fn is_quit(key: &KeyEvent) -> bool {
    key.kind != KeyEventKind::Release
        && match key.code {
            KeyCode::Char('q') | KeyCode::Esc => true,
            KeyCode::Char('c') => key.modifiers.contains(KeyModifiers::CONTROL),
            _ => false,
        }
}

/// Redraws on every tick, resize and key until a quit key arrives.
fn event_loop(terminal: &mut ratatui::DefaultTerminal) -> io::Result<()> {
    let mut snapshot = Snapshot::default();
    let mut jobs: Vec<Job> = Vec::new();
    let mut liveness: Vec<Liveness> = Vec::new();
    let mut tracker = Tracker::default();
    let mut activity: Vec<Activity> = Vec::new();
    let mut activity_tracker = ActivityTracker::default();
    let mut widths = ColumnWidths::default();
    let mut steps: Vec<JobSteps> = Vec::new();
    let mut step_tracker = StepTracker::default();
    let mut palette = Colours::default();
    let mut colours: Vec<usize> = Vec::new();
    let mut picker = Picker::default();
    let mut panel_tracker = PanelTracker::default();
    let mut panel: Option<Panel> = None;
    // The job the panel was last read for.
    let mut panel_of: Option<JobKey> = None;
    let started = Instant::now();
    let mut error: Option<String> = None;
    let mut next_tick = Instant::now();
    loop {
        let mut ticked = false;
        if Instant::now() >= next_tick {
            match crate::current_jobs() {
                Ok((j, read)) => {
                    snapshot = read;
                    let now_secs = snapshot.now_secs;
                    liveness = tracker.tick(started.elapsed(), now_secs, &j, tw_platform::usage);
                    let name_of = |pid| {
                        let found = snapshot.procs.iter().find(|p| p.pid == pid);
                        found.map(|p| p.comm.as_str())
                    };
                    let open_of = tw_platform::open_files;
                    activity = activity_tracker.tick(&tracker, &j, &liveness, open_of, name_of);
                    widths.grow(&activity);
                    let running = tw_core::build_steps(&snapshot, &j);
                    steps = step_tracker.tick(&snapshot, &j, running);
                    colours = palette.assign(started.elapsed(), &j);
                    jobs = j;
                    picker.follow(&jobs);
                    error = None;
                    ticked = true;
                }
                Err(e) => error = Some(e.to_string()),
            }
            next_tick = Instant::now() + TICK;
        }
        // The panel's extra data is read only while it is open: each tick, and when it moves.
        let wanted = picker.panel_job();
        if wanted.is_none() {
            panel_tracker = PanelTracker::default();
            panel = None;
        } else if error.is_none() && (ticked || wanted != panel_of) {
            panel = picker.index().map(|i| {
                let phase = activity.get(i).and_then(|a| a.phase.as_ref());
                let finished = steps.get(i).map_or(&[][..], |s| &s.finished);
                let details_of = tw_platform::details;
                panel_tracker.read(&tracker, &jobs[i], phase, finished, &snapshot, details_of)
            });
        }
        panel_of = wanted;
        let shown = picker.shown(&snapshot, &jobs);
        let view = TopView {
            jobs: &jobs,
            liveness: &liveness,
            activity: &activity,
            steps: &steps,
            colours: &colours,
            error: error.as_deref(),
            widths,
            selected: picker.index(),
            shown: &shown,
            panel: panel.as_ref(),
        };
        terminal.draw(|frame| draw(frame, &view))?;
        let wait = next_tick.saturating_duration_since(Instant::now());
        if event::poll(wait)? {
            if let Event::Key(key) = event::read()? {
                if is_quit(&key) {
                    return Ok(());
                }
                picker.press(&key, &jobs);
            }
        }
    }
}

/// Turns one styled line into terminal spans.
fn to_line(line: StyledLine) -> Line<'static> {
    let spans: Vec<Span> = line
        .into_iter()
        .map(|segment| {
            let style = match segment.style {
                Style::Plain => SpanStyle::new(),
                Style::Bold => SpanStyle::new().add_modifier(Modifier::BOLD),
                Style::Dim => SpanStyle::new().add_modifier(Modifier::DIM),
                Style::Green => SpanStyle::new().fg(Color::Green),
                Style::Yellow => SpanStyle::new().fg(Color::Yellow),
                Style::Live => SpanStyle::new().add_modifier(Modifier::SLOW_BLINK),
                Style::LiveDim => {
                    SpanStyle::new().add_modifier(Modifier::DIM | Modifier::SLOW_BLINK)
                }
                Style::Title(colour) => SpanStyle::new()
                    .fg(PALETTE[colour % PALETTE.len()])
                    .add_modifier(Modifier::BOLD),
                Style::Name(colour) => SpanStyle::new().fg(PALETTE[colour % PALETTE.len()]),
                Style::Reverse => {
                    SpanStyle::new().add_modifier(Modifier::REVERSED | Modifier::BOLD)
                }
            };
            let style = if segment.selected {
                // Dim and bold cancel out on most terminals, so the row is not dimmed.
                style
                    .remove_modifier(Modifier::DIM)
                    .add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
            } else {
                style
            };
            Span::styled(segment.text, style)
        })
        .collect();
    Line::from(spans)
}

/// Draws the header, job rows and their steps, fitted to the window.
fn draw(frame: &mut Frame, view: &TopView) {
    let area = frame.area();
    let (width, height) = (area.width as usize, area.height as usize);
    let lines: Vec<Line> = tw_core::top_lines(view, width, height)
        .into_iter()
        .map(to_line)
        .collect();
    frame.render_widget(Paragraph::new(lines), area);
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    fn job(title: &str, elapsed: i64) -> Job {
        Job {
            pid: 1,
            title: title.into(),
            elapsed_secs: elapsed,
            tty: "ttys003".into(),
            start_secs: 0,
            key: Default::default(),
            members: Vec::new(),
        }
    }

    /// A screen with nothing known about the jobs but themselves.
    fn view(jobs: &[Job]) -> TopView<'_> {
        TopView {
            jobs,
            ..Default::default()
        }
    }

    fn screen(width: u16, height: u16, jobs: &[Job]) -> Vec<String> {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|f| draw(f, &view(jobs))).unwrap();
        let buffer = terminal.backend().buffer().clone();
        (0..height)
            .map(|y| {
                (0..width)
                    .map(|x| buffer[(x, y)].symbol())
                    .collect::<String>()
                    .trim_end()
                    .to_string()
            })
            .collect()
    }

    #[test]
    fn draws_header_and_rows() {
        let rows = screen(40, 5, &[job("npm install", 7), job("a.py", 754)]);
        assert_eq!(rows[0], "tw top · 2 jobs · q to quit");
        assert_eq!(rows[1], "                    state");
        assert_eq!(rows[2], "npm install   0:07  —      ttys003");
        assert_eq!(rows[3], "a.py         12:34  —      ttys003");
        assert_eq!(rows[4], "");
    }

    #[test]
    fn empty_state_and_cut_off_rows() {
        assert_eq!(screen(40, 2, &[])[1], "No jobs running in your terminals.");
        let jobs = [job("a", 6), job("b", 7), job("c", 8)];
        assert_eq!(screen(40, 2, &jobs).len(), 2);
    }

    #[test]
    fn styles_become_terminal_modifiers() {
        let line = to_line(vec![
            tw_core::Segment {
                text: "a".into(),
                style: Style::Reverse,
                selected: false,
            },
            tw_core::Segment {
                text: "b".into(),
                style: Style::Dim,
                selected: false,
            },
            tw_core::Segment {
                text: "c".into(),
                style: Style::Title(0),
                selected: false,
            },
            tw_core::Segment {
                text: "d".into(),
                style: Style::Name(1),
                selected: false,
            },
        ]);
        let reverse = line.spans[0].style.add_modifier;
        assert_eq!(reverse, Modifier::REVERSED | Modifier::BOLD);
        assert_eq!(line.spans[1].style.add_modifier, Modifier::DIM);
        assert_eq!(line.spans[2].style.fg, Some(Color::Cyan));
        assert_eq!(line.spans[2].style.add_modifier, Modifier::BOLD);
        assert_eq!(line.spans[3].style.fg, Some(Color::Magenta));
        assert_eq!(line.spans[3].style.add_modifier, Modifier::empty());
    }

    #[test]
    fn wide_titles_line_up_on_the_terminal() {
        let jobs = [job("漢字 👨‍👩‍👧", 7), job("abc", 754)];
        let mut terminal = Terminal::new(TestBackend::new(40, 4)).unwrap();
        terminal.draw(|f| draw(f, &view(&jobs))).unwrap();
        let buffer = terminal.backend().buffer();
        let tty_column = |y| (0..40).find(|&x| buffer[(x, y)].symbol() == "y");
        assert!(tty_column(2).is_some());
        assert_eq!(tty_column(2), tty_column(3));
    }

    #[test]
    fn narrow_window_does_not_panic() {
        for w in 1..12 {
            screen(w, 3, &[job("npm install · web-app", 7)]);
        }
    }

    #[test]
    fn quit_keys() {
        let key = |code, modifiers| KeyEvent::new(code, modifiers);
        assert!(is_quit(&key(KeyCode::Char('q'), KeyModifiers::NONE)));
        assert!(is_quit(&key(KeyCode::Esc, KeyModifiers::NONE)));
        assert!(is_quit(&key(KeyCode::Char('c'), KeyModifiers::CONTROL)));
        assert!(!is_quit(&key(KeyCode::Char('c'), KeyModifiers::NONE)));
    }

    /// The colours for jobs with these titles, `secs` into the session.
    fn colours_at(colours: &mut Colours, secs: u64, titles: &[&str]) -> Vec<usize> {
        let jobs: Vec<Job> = titles.iter().map(|t| job(t, 7)).collect();
        colours.assign(Duration::from_secs(secs), &jobs)
    }

    #[test]
    fn different_titles_get_different_colours() {
        let mut colours = Colours::default();
        let titles = ["make · a", "make · b", "make · a"];
        assert_eq!(colours_at(&mut colours, 0, &titles), [0, 1, 0]);
    }

    #[test]
    fn a_returning_title_keeps_its_colour_for_a_minute() {
        let mut colours = Colours::default();
        assert_eq!(colours_at(&mut colours, 0, &["a", "b"]), [0, 1]);
        assert_eq!(colours_at(&mut colours, 30, &["a"]), [0]);
        assert_eq!(colours_at(&mut colours, 59, &["a", "b"]), [0, 1]);
        assert_eq!(colours_at(&mut colours, 119, &["c"]), [0]);
        assert_eq!(colours_at(&mut colours, 120, &["c", "b"]), [0, 1]);
        // "b" left at 120, so by 180 its colour is forgotten.
        assert_eq!(colours_at(&mut colours, 180, &["c"]), [0]);
        assert_eq!(colours_at(&mut colours, 181, &["c", "d", "b"]), [0, 1, 2]);
    }

    #[test]
    fn a_seventh_title_reuses_the_least_used_colour() {
        let mut colours = Colours::default();
        let six = ["a", "b", "c", "d", "e", "f"];
        assert_eq!(colours_at(&mut colours, 0, &six), [0, 1, 2, 3, 4, 5]);
        let more = ["a", "b", "c", "d", "e", "f", "g", "h"];
        assert_eq!(colours_at(&mut colours, 1, &more)[6..], [0, 1]);
        // With one job of colour 2 gone, a new title takes it.
        let fewer = ["a", "b", "d", "e", "f", "g", "h", "i"];
        assert_eq!(colours_at(&mut colours, 2, &fewer)[7], 2);
    }

    fn keyed(pgid: i32) -> Job {
        let mut job = job("make", 9);
        job.key = JobKey { tty_dev: 7, pgid };
        job
    }

    fn press(picker: &mut Picker, code: KeyCode, jobs: &[Job]) {
        picker.press(&KeyEvent::new(code, KeyModifiers::NONE), jobs);
    }

    #[test]
    fn nothing_happens_before_a_job_is_picked() {
        let jobs = [keyed(1), keyed(2)];
        let mut picker = Picker::default();
        for code in [KeyCode::Enter, KeyCode::Char(' '), KeyCode::Char('t')] {
            press(&mut picker, code, &jobs);
        }
        assert!(!picker.panel && picker.folded.is_empty() && picker.raw.is_empty());
        press(&mut picker, KeyCode::Down, &[]);
        assert_eq!(picker.index(), None);
    }

    #[test]
    fn arrows_and_letters_move_and_stop_at_the_ends() {
        let jobs = [keyed(1), keyed(2), keyed(3)];
        let mut picker = Picker::default();
        press(&mut picker, KeyCode::Up, &jobs);
        assert_eq!(picker.index(), Some(2));
        let mut picker = Picker::default();
        for (code, at) in [
            (KeyCode::Down, 0),
            (KeyCode::Up, 0),
            (KeyCode::Char('j'), 1),
            (KeyCode::Down, 2),
            (KeyCode::Down, 2),
            (KeyCode::Char('k'), 1),
        ] {
            press(&mut picker, code, &jobs);
            assert_eq!(picker.index(), Some(at));
        }
    }

    #[test]
    fn the_pick_follows_its_job_or_moves_to_the_nearest() {
        let mut picker = Picker::default();
        let jobs = [keyed(1), keyed(2), keyed(3)];
        press(&mut picker, KeyCode::Down, &jobs);
        press(&mut picker, KeyCode::Down, &jobs);
        picker.follow(&[keyed(2), keyed(3)]);
        assert_eq!(picker.selected, Some((keyed(2).key, 0)));
        picker.follow(&[keyed(1), keyed(3), keyed(4)]);
        assert_eq!(picker.selected, Some((keyed(1).key, 0)));
        press(&mut picker, KeyCode::Up, &[keyed(1), keyed(3)]);
        press(&mut picker, KeyCode::Down, &[keyed(1), keyed(3)]);
        picker.follow(&[keyed(1)]);
        assert_eq!(picker.selected, Some((keyed(1).key, 0)));
        press(&mut picker, KeyCode::Enter, &[keyed(1)]);
        picker.follow(&[]);
        assert_eq!((picker.selected, picker.panel_job()), (None, None));
    }

    #[test]
    fn enter_space_and_t_toggle_for_the_picked_job() {
        let jobs = [keyed(1), keyed(2)];
        let mut picker = Picker::default();
        press(&mut picker, KeyCode::Down, &jobs);
        press(&mut picker, KeyCode::Enter, &jobs);
        assert_eq!(picker.panel_job(), Some(jobs[0].key));
        press(&mut picker, KeyCode::Char(' '), &jobs);
        press(&mut picker, KeyCode::Down, &jobs);
        press(&mut picker, KeyCode::Char('t'), &jobs);
        // The panel moves with the pick; folding and the tree stay with their jobs.
        assert_eq!(picker.panel_job(), Some(jobs[1].key));
        let shown = picker.shown(&Snapshot::default(), &jobs);
        assert_eq!(shown, [Shown::Folded, Shown::Tree(Vec::new())]);
        press(&mut picker, KeyCode::Char('t'), &jobs);
        press(&mut picker, KeyCode::Enter, &jobs);
        assert_eq!(picker.panel_job(), None);
        assert_eq!(picker.shown(&Snapshot::default(), &jobs)[1], Shown::Steps);
    }

    #[test]
    fn space_does_nothing_while_the_raw_tree_is_shown() {
        let jobs = [keyed(1)];
        let mut picker = Picker::default();
        for code in [KeyCode::Down, KeyCode::Char('t'), KeyCode::Char(' ')] {
            press(&mut picker, code, &jobs);
        }
        assert!(picker.folded.is_empty());
        // A fold made before the tree was opened is still there after it closes.
        press(&mut picker, KeyCode::Char('t'), &jobs);
        press(&mut picker, KeyCode::Char(' '), &jobs);
        press(&mut picker, KeyCode::Char('t'), &jobs);
        press(&mut picker, KeyCode::Char(' '), &jobs);
        press(&mut picker, KeyCode::Char('t'), &jobs);
        assert_eq!(picker.shown(&Snapshot::default(), &jobs), [Shown::Folded]);
    }

    #[test]
    fn the_selected_row_is_bold_and_underlined() {
        let line = to_line(vec![tw_core::Segment {
            text: "quiet 3s".into(),
            style: Style::Dim,
            selected: true,
        }]);
        let style = line.spans[0].style;
        assert_eq!(style.add_modifier, Modifier::BOLD | Modifier::UNDERLINED);
    }
}
