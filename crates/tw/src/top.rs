use std::io::{self, IsTerminal};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::style::{Color, Modifier, Style as SpanStyle};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::Frame;
use tw_core::{Job, JobSteps, Liveness, StepTracker, Style, StyledLine, Tracker};

const TICK: Duration = Duration::from_secs(1);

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
    let mut steps: Vec<JobSteps> = Vec::new();
    let mut step_tracker = StepTracker::default();
    let started = Instant::now();
    let mut error: Option<String> = None;
    let mut next_tick = Instant::now();
    loop {
        if Instant::now() >= next_tick {
            match crate::current_jobs() {
                Ok((j, snapshot)) => {
                    let now_secs = snapshot.now_secs;
                    liveness = tracker.tick(started.elapsed(), now_secs, &j, tw_platform::usage);
                    let running = tw_core::build_steps(&snapshot, &j);
                    steps = step_tracker.tick(&snapshot, &j, running);
                    jobs = j;
                    error = None;
                }
                Err(e) => error = Some(e.to_string()),
            }
            next_tick = Instant::now() + TICK;
        }
        terminal.draw(|frame| draw(frame, &jobs, &liveness, &steps, error.as_deref()))?;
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
                Style::Title => SpanStyle::new()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
                Style::Name => SpanStyle::new().fg(Color::Cyan),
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
fn draw(
    frame: &mut Frame,
    jobs: &[Job],
    liveness: &[Liveness],
    steps: &[JobSteps],
    error: Option<&str>,
) {
    let area = frame.area();
    let (width, height) = (area.width as usize, area.height as usize);
    let lines: Vec<Line> = tw_core::top_lines(jobs, liveness, steps, error, width, height)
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

    fn screen(width: u16, height: u16, jobs: &[Job]) -> Vec<String> {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|f| draw(f, jobs, &[], &[], None)).unwrap();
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
                style: Style::Title,
            },
            tw_core::Segment {
                text: "d".into(),
                style: Style::Name,
            },
        ]);
        let reverse = line.spans[0].style.add_modifier;
        assert_eq!(reverse, Modifier::REVERSED | Modifier::BOLD);
        assert_eq!(line.spans[1].style.add_modifier, Modifier::DIM);
        assert_eq!(line.spans[2].style.fg, Some(Color::Cyan));
        assert_eq!(line.spans[2].style.add_modifier, Modifier::BOLD);
        assert_eq!(line.spans[3].style.fg, Some(Color::Cyan));
        assert_eq!(line.spans[3].style.add_modifier, Modifier::empty());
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
}
