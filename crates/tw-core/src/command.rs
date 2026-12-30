//! A command line safe to show on screen: anything that could be a secret is hidden.

use crate::title::subcommand;
use crate::unwrap::{program_name, split_rewritten, strip_wrappers, unwrap, Command};

/// What stands in for a hidden word or value.
const HIDDEN: &str = "•••";

/// Builds the command line from argv, showing only what is known to be harmless; None when empty.
pub(crate) fn masked_command(argv: &[String]) -> Option<String> {
    let argv = split_rewritten(argv);
    // A title with later words left over still has to be split before it is safe to show.
    let rewritten = argv
        .first()
        .is_some_and(|a| !a.starts_with('/') && a.contains(char::is_whitespace));
    let words: Vec<String> = match argv.split_first() {
        Some((first, rest)) if rewritten => first
            .split_whitespace()
            .map(String::from)
            .chain(rest.iter().cloned())
            .collect(),
        _ => argv.into_owned(),
    };
    let words: Vec<String> = words.into_iter().filter(|w| !w.is_empty()).collect();
    let (first, rest) = words.split_first()?;
    let known = known_words(&words);
    let mut shown = vec![program_word(first)];
    let mut after_flag = false;
    for word in rest {
        let is_flag = word.starts_with('-');
        shown.push(if is_flag {
            flag_word(word)
        } else if after_flag {
            HIDDEN.to_string()
        } else {
            plain_word(word, &known)
        });
        after_flag = is_flag;
    }
    Some(shown.join(" "))
}

/// The words the job's title is made from: the wrapped program, its script and subcommand.
fn known_words(argv: &[String]) -> Vec<String> {
    let mut known = match unwrap(argv) {
        Command::Plain { args, .. } => subcommand(&args),
        Command::Script { name, args, .. } => {
            let mut words = subcommand(&args);
            words.push(name);
            words
        }
        Command::OneLiner(_) | Command::Repl => Vec::new(),
    };
    known.extend(strip_wrappers(argv).first().cloned());
    known
}

/// The program's name, unless the first word could carry a value.
fn program_word(word: &str) -> String {
    if word.contains(['=', '@']) || word.contains("://") {
        HIDDEN.to_string()
    } else {
        program_name(word)
    }
}

/// A flag's name, with any value written into it hidden.
fn flag_word(word: &str) -> String {
    let is_name = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    let end = if word.starts_with("--") {
        word.find(|c| !is_name(c)).unwrap_or(word.len())
    } else {
        // A short flag is one letter; the rest may be its value.
        let letter = word[1..].chars().next();
        1 + usize::from(letter.is_some_and(|c| c.is_ascii_alphanumeric()))
    };
    let (name, value) = word.split_at(end);
    match value {
        "" => name.to_string(),
        v if v.starts_with('=') => format!("{name}={HIDDEN}"),
        _ => format!("{name}{HIDDEN}"),
    }
}

/// A word that is not a flag or a flag's value.
fn plain_word(word: &str, known: &[String]) -> String {
    if word.contains(char::is_whitespace) {
        return HIDDEN.to_string();
    }
    if word.contains("://") {
        return url_word(word);
    }
    let titled = !word.contains('=') && known.iter().any(|k| k == word);
    if titled {
        word.to_string()
    } else {
        file_name(word).unwrap_or(HIDDEN).to_string()
    }
}

/// The last part of a path, only when it is named like a file with an extension.
fn file_name(word: &str) -> Option<&str> {
    if !word.contains('/') || word.contains(['@', ':', '=']) {
        return None;
    }
    let last = word.trim_end_matches('/').rsplit('/').next()?;
    let (stem, extension) = last.rsplit_once('.')?;
    let named = !stem.is_empty()
        && !extension.is_empty()
        && extension.chars().all(|c| c.is_ascii_alphanumeric());
    named.then_some(last)
}

/// A URL cut down to its scheme and host.
fn url_word(word: &str) -> String {
    let Some((scheme, rest)) = word.split_once("://") else {
        return HIDDEN.to_string();
    };
    let is_scheme = |c: char| c.is_ascii_alphanumeric() || "+-.".contains(c);
    if scheme.is_empty() || !scheme.chars().all(is_scheme) {
        return HIDDEN.to_string();
    }
    let (authority, tail) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
    // A later `@` may mean the text before it was a password, so no host is shown.
    if tail.contains('@') {
        return format!("{scheme}://{HIDDEN}");
    }
    let host = authority.rsplit('@').next().unwrap_or(authority);
    format!("{scheme}://{host}/{HIDDEN}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn masked(words: &[&str]) -> String {
        let argv: Vec<String> = words.iter().map(|w| w.to_string()).collect();
        masked_command(&argv).unwrap_or_default()
    }

    fn line(text: &str) -> String {
        masked(&text.split(' ').collect::<Vec<_>>())
    }

    #[test]
    fn secrets_are_never_shown() {
        let cases = [
            (
                "curl -uadmin:pw https://u:p@x.com/f?api_key=S",
                "curl -u••• •••",
            ),
            (
                "curl https://u:p@x.com/f?api_key=S",
                "curl https://x.com/•••",
            ),
            ("mysql -uroot -psecret db", "mysql -u••• -p••• •••"),
            ("docker login -p x", "docker login -p •••"),
            ("sshpass -p pw ssh h", "sshpass -p ••• ssh h"),
            ("redis-cli -a pw", "redis-cli -a •••"),
            ("npm publish --otp 123456", "npm publish --otp •••"),
            ("psql postgres://u:p/w@h/db", "psql postgres://•••"),
            ("AWS_SECRET_ACCESS_KEY=abc cmd", "••• cmd"),
            ("env AWS_SECRET_ACCESS_KEY=abc cmd", "env ••• cmd"),
            ("cmd --api-key=abc", "cmd --api-key=•••"),
            ("--api-key=abc", "•••"),
            (
                "git clone https://tok@github.com/a/b",
                "git clone https://github.com/•••",
            ),
            ("git push user:pw@host", "git push •••"),
            ("x https://h/f?e=a@b&token=S", "x https://•••"),
            ("x https://u:p?w@h/db", "x https://•••"),
            ("x url=https://u:p@h/", "x •••"),
        ];
        for (input, expected) in cases {
            assert_eq!(line(input), expected, "{input}");
        }
        assert_eq!(
            masked(&["curl", "-H", "Authorization: Bearer x", "url"]),
            "curl -H ••• url"
        );
        assert_eq!(masked(&["x", "Bearer a.b"]), "x •••");
    }

    #[test]
    fn harmless_words_are_shown() {
        assert_eq!(line("/usr/bin/make -j 8"), "make -j •••");
        assert_eq!(
            line("sudo npm install react@18"),
            "sudo npm install react@18"
        );
        assert_eq!(
            line("python3 manage.py runserver"),
            "python3 manage.py runserver"
        );
        assert_eq!(line("cp a.iso /mnt/b"), "cp a.iso •••");
        assert_eq!(line("cp a.iso /mnt/b.iso"), "cp a.iso b.iso");
        assert_eq!(line("python3 /srv/app/manage.py"), "python3 manage.py");
    }

    #[test]
    fn url_paths_and_bare_path_words_are_hidden() {
        assert_eq!(
            line("curl https://hooks.slack.com/services/T0/B0/XYZ"),
            "curl https://hooks.slack.com/•••"
        );
        assert_eq!(
            line("aws configure set aws_secret_access_key a/b+c"),
            "aws configure set ••• •••"
        );
        assert_eq!(line("x a.b /etc/.env c/d."), "x a.b ••• •••");
    }

    #[test]
    fn a_rewritten_title_is_hidden_word_by_word() {
        assert_eq!(
            masked(&["npm publish --otp 123456", "", ""]),
            "npm publish --otp •••"
        );
        assert_eq!(
            masked(&["/usr/local/bin/tool --token s3cret"]),
            "tool --token •••"
        );
        assert_eq!(masked(&["npm install @scope/pkg"]), "npm install •••");
        assert_eq!(
            masked(&["npm publish --otp 123456", "extra"]),
            "npm publish --otp ••• •••"
        );
        assert_eq!(masked(&[]), "");
    }

    #[test]
    fn one_liner_code_is_hidden() {
        assert_eq!(masked(&["python3", "-c", "x='pw'"]), "python3 -c •••");
        assert_eq!(masked(&["perl", "-lne", "pw.x"]), "perl -l••• •••");
    }
}
