use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use crate::select::Job;

/// How many terminal columns text takes, measured one visible character at a time.
pub(crate) fn width(text: &str) -> usize {
    text.graphemes(true).map(UnicodeWidthStr::width).sum()
}

/// The longest start of text that fits in `max` columns without splitting a character.
pub(crate) fn fitting(text: &str, max: usize) -> &str {
    let mut used = 0;
    for (start, grapheme) in text.grapheme_indices(true) {
        used += grapheme.width();
        if used > max {
            return &text[..start];
        }
    }
    text
}

/// Formats seconds as `m:ss` or `h:mm:ss`.
pub fn format_elapsed(secs: i64) -> String {
    let s = secs.max(0);
    let (h, m, sec) = (s / 3600, (s / 60) % 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{sec:02}")
    } else {
        format!("{m}:{sec:02}")
    }
}

/// Formats how long a job has been quiet: `47s`, `m:ss` or `h:mm:ss`.
pub fn format_quiet(secs: i64) -> String {
    if secs < 60 {
        format!("{}s", secs.max(0))
    } else {
        format_elapsed(secs)
    }
}

/// Formats how long a finished step ran, with `<1s` for under a second.
pub fn format_duration(secs: i64) -> String {
    if secs < 1 {
        "<1s".to_string()
    } else {
        format_quiet(secs)
    }
}

/// Renders jobs as aligned lines: title, elapsed, terminal.
pub fn render_jobs(jobs: &[Job]) -> String {
    let rows: Vec<(&str, String, &str)> = jobs
        .iter()
        .map(|j| {
            (
                j.title.as_str(),
                format_elapsed(j.elapsed_secs),
                j.tty.as_str(),
            )
        })
        .collect();
    let w_title = rows.iter().map(|r| width(r.0)).max().unwrap_or(0);
    let w_time = rows.iter().map(|r| r.1.len()).max().unwrap_or(0);
    let mut out = String::new();
    for (title, time, tty) in rows {
        let pad = " ".repeat(w_title - width(title));
        out.push_str(&format!("{title}{pad}  {time:>w_time$}  {tty}\n"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elapsed_forms() {
        assert_eq!(format_elapsed(7), "0:07");
        assert_eq!(format_elapsed(754), "12:34");
        assert_eq!(format_elapsed(3723), "1:02:03");
        assert_eq!(format_elapsed(-4), "0:00");
    }

    #[test]
    fn quiet_forms() {
        assert_eq!(format_quiet(47), "47s");
        assert_eq!(format_quiet(125), "2:05");
        assert_eq!(format_quiet(3723), "1:02:03");
    }

    #[test]
    fn duration_forms() {
        assert_eq!(format_duration(0), "<1s");
        assert_eq!(format_duration(3), "3s");
        assert_eq!(format_duration(65), "1:05");
    }

    #[test]
    fn columns_align() {
        let job = |t: &str, e| Job {
            pid: 1,
            title: t.into(),
            elapsed_secs: e,
            tty: "ttys003".into(),
            start_secs: 0,
            key: Default::default(),
            members: Vec::new(),
        };
        let out = render_jobs(&[job("npm install · web-app", 7), job("a.py", 754)]);
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines[0], "npm install · web-app   0:07  ttys003");
        assert_eq!(lines[1], "a.py                   12:34  ttys003");
        // Six columns each: two CJK characters take four, and the emoji family takes two.
        let out = render_jobs(&[job("漢字.sh", 7), job("👨‍👩‍👧 .py", 7), job("abcd.sh", 7)]);
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines[0], "漢字.sh  0:07  ttys003");
        assert_eq!(lines[1], "👨‍👩‍👧 .py   0:07  ttys003");
        assert_eq!(lines[2], "abcd.sh  0:07  ttys003");
    }

    #[test]
    fn widths_count_columns_and_cuts_keep_characters_whole() {
        assert_eq!(width("a漢한"), 5);
        assert_eq!(width("👨‍👩‍👧"), 2);
        assert_eq!(fitting("a漢b", 2), "a");
        assert_eq!(fitting("a👨‍👩‍👧b", 2), "a");
        assert_eq!(fitting("e\u{301}x", 1), "e\u{301}");
        assert_eq!(fitting("漢", 0), "");
    }
}
