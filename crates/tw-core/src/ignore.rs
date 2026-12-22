/// Program names that are never jobs.
const IGNORED_NAMES: &[&str] = &[
    "vim",
    "nvim",
    "vi",
    "view",
    "nano",
    "emacs",
    "less",
    "more",
    "most",
    "man",
    "top",
    "htop",
    "btop",
    "watch",
    "psql",
    "mysql",
    "sqlite3",
    "redis-cli",
    "irb",
    "ghci",
    "claude",
    "tmux",
    "screen",
    "ssh",
    "mosh",
    "mosh-client",
    "login",
];

/// Program-name prefixes that are never jobs.
const IGNORED_PREFIXES: &[&str] = &["gitstatusd"];

/// Editors and pagers; a process group containing one is never a job.
const EDITORS_AND_PAGERS: &[&str] = &[
    "vim", "nvim", "vi", "view", "nano", "emacs", "less", "more", "most", "man",
];

/// True when a program name is an editor or pager.
pub fn is_editor_or_pager(program: &str) -> bool {
    EDITORS_AND_PAGERS.contains(&program)
}

/// True when a program name is on the ignore list.
pub fn is_ignored(program: &str) -> bool {
    IGNORED_NAMES.contains(&program) || IGNORED_PREFIXES.iter().any(|p| program.starts_with(p))
}

/// True for `tw top`, which must not list itself.
pub fn is_tw_top(program: &str, args: &[String]) -> bool {
    program == "tw" && args.first().is_some_and(|a| a == "top")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tw_top_is_recognised() {
        assert!(is_tw_top("tw", &["top".to_string()]));
        assert!(!is_tw_top("tw", &["ls".to_string()]));
        assert!(!is_tw_top("tw", &[]));
        assert!(!is_tw_top("twx", &["top".to_string()]));
    }

    #[test]
    fn matches_names_and_prefixes() {
        assert!(is_ignored("vim"));
        assert!(is_ignored("gitstatusd-darwin-arm64"));
        assert!(!is_ignored("npm"));
    }

    #[test]
    fn editors_and_pagers_are_a_subset() {
        assert!(is_editor_or_pager("less"));
        assert!(is_editor_or_pager("vim"));
        assert!(!is_editor_or_pager("ssh"));
        assert!(!is_editor_or_pager("top"));
    }
}
