use crate::format::format_elapsed;
use crate::select::Job;

const COLUMN_GAP: usize = 2;

/// Cuts text to `width` characters, ending in `…` when something was removed.
fn truncate(text: &str, width: usize) -> String {
    if text.chars().count() <= width {
        return text.to_string();
    }
    match width {
        0 => String::new(),
        1 => "…".to_string(),
        _ => {
            let mut cut: String = text.chars().take(width - 1).collect();
            cut.push('…');
            cut
        }
    }
}

/// The lines `tw top` shows: a header, then one row per job or the empty message.
pub fn top_lines(jobs: &[Job], error: Option<&str>, width: usize) -> Vec<String> {
    let header = match error {
        Some(e) => format!("tw top · error: {e} · q to quit"),
        None => {
            let noun = if jobs.len() == 1 { "job" } else { "jobs" };
            format!("tw top · {} {noun} · q to quit", jobs.len())
        }
    };
    let mut lines = vec![truncate(&header, width)];
    if jobs.is_empty() {
        lines.push(truncate("No jobs running in your terminals.", width));
        return lines;
    }
    let times: Vec<String> = jobs
        .iter()
        .map(|j| format_elapsed(j.elapsed_secs))
        .collect();
    let w_time = times.iter().map(|t| t.len()).max().unwrap_or(0);
    let w_tty = jobs
        .iter()
        .map(|j| j.tty.chars().count())
        .max()
        .unwrap_or(0);
    let fixed = COLUMN_GAP + w_time + COLUMN_GAP + w_tty;
    let w_title = jobs
        .iter()
        .map(|j| j.title.chars().count())
        .max()
        .unwrap_or(0)
        .min(width.saturating_sub(fixed));
    for (job, time) in jobs.iter().zip(&times) {
        let title = truncate(&job.title, w_title);
        let pad = " ".repeat(w_title - title.chars().count());
        let row = format!("{title}{pad}  {time:>w_time$}  {}", job.tty);
        lines.push(truncate(&row, width));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(title: &str, elapsed: i64, start: i64) -> Job {
        Job {
            pid: 1,
            title: title.into(),
            elapsed_secs: elapsed,
            tty: "ttys003".into(),
            start_secs: start,
        }
    }

    #[test]
    fn header_counts_and_rows_have_columns_in_order() {
        let lines = top_lines(&[job("npm install", 7, 1), job("a.py", 754, 2)], None, 80);
        assert_eq!(lines[0], "tw top · 2 jobs · q to quit");
        assert_eq!(lines[1], "npm install   0:07  ttys003");
        assert_eq!(lines[2], "a.py         12:34  ttys003");
    }

    #[test]
    fn empty_and_error_states() {
        let lines = top_lines(&[], None, 80);
        assert_eq!(lines[0], "tw top · 0 jobs · q to quit");
        assert_eq!(lines[1], "No jobs running in your terminals.");
        assert!(top_lines(&[], Some("boom"), 80)[0].contains("error: boom"));
    }

    #[test]
    fn narrow_width_cuts_the_title_and_never_panics() {
        let lines = top_lines(&[job("npm install · web-app", 7, 1)], None, 22);
        assert_eq!(lines[1], "npm in…  0:07  ttys003");
        for w in 0..30 {
            for l in top_lines(&[job("npm install · web-app", 7, 1)], None, w) {
                assert!(l.chars().count() <= w);
            }
        }
    }

    #[test]
    fn rows_keep_the_given_order() {
        let lines = top_lines(&[job("old", 90, 1), job("new", 10, 2)], None, 80);
        assert!(lines[1].starts_with("old"));
        assert!(lines[2].starts_with("new"));
    }
}
