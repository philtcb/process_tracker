use std::collections::HashMap;
use std::io::{self, IsTerminal};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::style::{Color, Modifier, Style as SpanStyle};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::Frame;
use tw_core::{
    Activity, ActivityTracker, Job, JobSteps, Liveness, StepTracker, Style, StyledLine, TopView,
    Tracker,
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
    let mut jobs: Vec<Job> = Vec::new();
    let mut liveness: Vec<Liveness> = Vec::new();
    let mut tracker = Tracker::default();
    let mut activity: Vec<Activity> = Vec::new();
    let mut activity_tracker = ActivityTracker::default();
    let mut steps: Vec<JobSteps> = Vec::new();
    let mut step_tracker = StepTracker::default();
    let mut palette = Colours::default();
    let mut colours: Vec<usize> = Vec::new();
    let started = Instant::now();
    let mut error: Option<String> = None;
    let mut next_tick = Instant::now();
    loop {
        if Instant::now() >= next_tick {
            match crate::current_jobs() {
                Ok((j, snapshot)) => {
                    let now_secs = snapshot.now_secs;
                    liveness = tracker.tick(started.elapsed(), now_secs, &j, tw_platform::usage);
                    let name_of = |pid| {
                        let found = snapshot.procs.iter().find(|p| p.pid == pid);
                        found.map(|p| p.comm.as_str())
                    };
                    let open_of = tw_platform::open_files;
                    activity = activity_tracker.tick(&tracker, &j, &liveness, open_of, name_of);
                    let running = tw_core::build_steps(&snapshot, &j);
                    steps = step_tracker.tick(&snapshot, &j, running);
                    colours = palette.assign(started.elapsed(), &j);
                    jobs = j;
                    error = None;
                }
                Err(e) => error = Some(e.to_string()),
            }
            next_tick = Instant::now() + TICK;
        }
        let view = TopView {
            jobs: &jobs,
            liveness: &liveness,
            activity: &activity,
            steps: &steps,
            colours: &colours,
            error: error.as_deref(),
        };
        terminal.draw(|frame| draw(frame, &view))?;
        let wait = next_tick.saturating_duration_since(Instant::now());
        if event::poll(wait)? {
            if let Event::Key(key) = event::read()? {
                if is_quit(&key) {
                    return Ok(());
                }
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
                Style::Title(colour) => SpanStyle::new()
                    .fg(PALETTE[colour % PALETTE.len()])
                    .add_modifier(Modifier::BOLD),
                Style::Name(colour) => SpanStyle::new().fg(PALETTE[colour % PALETTE.len()]),
                Style::Reverse => {
                    SpanStyle::new().add_modifier(Modifier::REVERSED | Modifier::BOLD)
                }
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
        let rows = screen(40, 4, &[job("npm install", 7), job("a.py", 754)]);
        assert_eq!(rows[0], "tw top · 2 jobs · q to quit");
        assert_eq!(rows[1], "npm install   0:07  —  ttys003");
        assert_eq!(rows[2], "a.py         12:34  —  ttys003");
        assert_eq!(rows[3], "");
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
            },
            tw_core::Segment {
                text: "b".into(),
                style: Style::Dim,
            },
            tw_core::Segment {
                text: "c".into(),
                style: Style::Title(0),
            },
            tw_core::Segment {
                text: "d".into(),
                style: Style::Name(1),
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
        let mut terminal = Terminal::new(TestBackend::new(40, 3)).unwrap();
        terminal.draw(|f| draw(f, &view(&jobs))).unwrap();
        let buffer = terminal.backend().buffer();
        let tty_column = |y| (0..40).find(|&x| buffer[(x, y)].symbol() == "y");
        assert!(tty_column(1).is_some());
        assert_eq!(tty_column(1), tty_column(2));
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
}
