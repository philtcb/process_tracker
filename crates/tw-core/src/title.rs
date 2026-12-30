use std::path::Path;

use crate::unwrap::{without_login, Command};

/// Script stems that say nothing without their folder.
const GENERIC_STEMS: &[&str] = &["index", "main", "app", "server", "run", "start", "cli"];

enum ArgKind {
    Word,
    Path,
    Url,
    Other,
}

fn arg_kind(arg: &str) -> ArgKind {
    if arg.contains("://") {
        ArgKind::Url
    } else if arg.contains('/') {
        ArgKind::Path
    } else if !arg.is_empty()
        && !arg.starts_with('-')
        && arg
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._:@+-".contains(c))
    {
        ArgKind::Word
    } else {
        ArgKind::Other
    }
}

/// Last part of a path or URL, ignoring query, fragment and trailing slashes.
fn last_part(arg: &str) -> Option<String> {
    let end = arg.find(['?', '#']).unwrap_or(arg.len());
    let last = arg[..end].trim_end_matches('/').rsplit('/').next()?;
    (!last.is_empty()).then(|| last.to_string())
}

/// Picks the up-to-two words after a program name that say what it is doing.
pub fn subcommand(args: &[String]) -> Vec<String> {
    let mut words = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let raw = args[i].as_str();
        let arg = without_login(raw);
        i += 1;
        if raw.starts_with('-') {
            let takes_next = args.get(i).is_some_and(|next| !next.starts_with('-'));
            // A flag with `=` or a login in it already carries its value.
            if !raw.contains('=') && arg == raw && takes_next {
                i += 1;
            }
            continue;
        }
        let arg = arg.as_ref();
        match arg_kind(arg) {
            ArgKind::Other => {}
            ArgKind::Path | ArgKind::Url => {
                if let Some(part) = last_part(arg) {
                    words.push(part);
                    return words;
                }
            }
            ArgKind::Word => {
                words.push(arg.to_string());
                let next = args.get(i).filter(|next| !next.starts_with('-'));
                if let Some(next) = next.map(|next| without_login(next)) {
                    if matches!(arg_kind(&next), ArgKind::Word) {
                        words.push(next.into_owned());
                    }
                }
                return words;
            }
        }
    }
    words
}

/// Builds `program + subcommand · project` for a command.
pub fn title(command: &Command, project: Option<&str>) -> String {
    let head = match command {
        Command::Plain { program, args } => {
            let mut parts = vec![program.clone()];
            parts.extend(subcommand(args));
            parts.join(" ")
        }
        Command::Script { name, parent, args } => {
            let stem = name.rsplit_once('.').map_or(name.as_str(), |(s, _)| s);
            let mut parts = vec![match parent {
                Some(p) if GENERIC_STEMS.contains(&stem) => format!("{p}/{name}"),
                _ => name.clone(),
            }];
            parts.extend(subcommand(args));
            parts.join(" ")
        }
        Command::OneLiner(label) => label.clone(),
        Command::Repl => String::new(),
    };
    match project {
        Some(p) => format!("{head} · {p}"),
        None => head,
    }
}

/// Name of the git folder at or above `cwd`, else of `cwd` itself.
pub fn project_name(cwd: &Path, has_git: &dyn Fn(&Path) -> bool) -> Option<String> {
    let folder = cwd.ancestors().find(|a| has_git(a)).unwrap_or(cwd);
    folder.file_name().map(|n| n.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::unwrap::unwrap;
    use std::path::PathBuf;

    fn plain(program: &str, args: &[&str]) -> Command {
        Command::Plain {
            program: program.into(),
            args: args.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn required_examples() {
        let p = Some("web-app");
        assert_eq!(
            title(&plain("npm", &["install"]), p),
            "npm install · web-app"
        );
        assert_eq!(
            title(&plain("npm", &["ci", "--legacy-peer-deps"]), p),
            "npm ci · web-app"
        );
        assert_eq!(
            title(&plain("docker", &["compose", "up", "-d"]), Some("api")),
            "docker compose up · api"
        );
        assert_eq!(
            title(
                &plain(
                    "curl",
                    &["-H", "Authorization: Bearer x", "https://x.com/data.json"]
                ),
                Some("api")
            ),
            "curl data.json · api"
        );
        assert_eq!(title(&plain("sudo node", &[]), p), "sudo node · web-app");
        assert_eq!(title(&plain("make", &[]), None), "make");
    }

    #[test]
    fn a_flag_never_takes_another_flag_as_its_value() {
        let cases = [
            ("curl -s -u admin:hunter2 https://api.x.com/v1", "curl v1"),
            ("curl -fsSL -u user:token https://x.com/a.zip", "curl a.zip"),
        ];
        for (line, expected) in cases {
            let argv: Vec<String> = line.split_whitespace().map(String::from).collect();
            assert_eq!(title(&unwrap(&argv), None), expected, "{line}");
        }
    }

    #[test]
    fn logins_are_never_shown() {
        let cases = [
            ("curl https://user:pass@x.com", "curl x.com"),
            ("curl https://user:pass@x.com/file", "curl file"),
            ("curl user:pass@host", "curl host"),
            ("curl user:p!ss@host", "curl host"),
            ("git push user:pass@host", "git push host"),
            ("deno run https://user:pass@x.com/main.ts", "x.com/main.ts"),
            ("deno run https://user:pass@x.com", "x.com"),
            ("deno run https://TOKEN@x.com/main.ts", "x.com/main.ts"),
            ("bun run https://TOKEN@x.com/build.ts", "build.ts"),
            ("deno run https://TOKEN@x.com", "x.com"),
            ("npm install react@18", "npm install react@18"),
            ("curl -uadmin:P@ssw0rd https://x.com/file", "curl file"),
            (
                "curl --proxy=bob:pw@proxy:8080 https://x.com/file",
                "curl file",
            ),
            ("docker login --password=a:b@c", "docker login"),
            ("git push --repo=a:b@host", "git push"),
        ];
        for (line, expected) in cases {
            let argv: Vec<String> = line.split_whitespace().map(String::from).collect();
            assert_eq!(title(&unwrap(&argv), None), expected, "{line}");
        }
    }

    #[test]
    fn scripts_and_generic_stems() {
        let script = |n: &str, p: Option<&str>| Command::Script {
            name: n.into(),
            parent: p.map(String::from),
            args: Vec::new(),
        };
        assert_eq!(
            title(&script("scrape.py", None), Some("scraper")),
            "scrape.py · scraper"
        );
        assert_eq!(
            title(&script("index.js", Some("dist")), None),
            "dist/index.js"
        );
        assert_eq!(title(&script("index.js", None), None), "index.js");
    }

    #[test]
    fn scripts_keep_their_subcommand() {
        let cases = [
            (
                "ruby -W1 /opt/homebrew/Library/Homebrew/brew.rb upgrade",
                "brew.rb upgrade",
            ),
            ("python3 manage.py runserver", "manage.py runserver"),
            ("python3 scrape.py --pages 50", "scrape.py"),
            ("node dist/index.js serve", "dist/index.js serve"),
            ("python -m pytest -x tests/", "pytest"),
            ("python -m pip install requests", "pip install requests"),
            ("java -jar crawler.jar crawl all", "crawler.jar crawl all"),
            ("java -cp lib com.x.Crawler crawl", "Crawler crawl"),
            ("bun run build.ts prod", "build.ts prod"),
            ("deno run -A main.ts serve", "main.ts serve"),
            ("bash -- deploy.sh staging", "deploy.sh staging"),
            ("python3 -c print(1) upgrade", "Python one-liner"),
        ];
        for (line, expected) in cases {
            let argv: Vec<String> = line.split_whitespace().map(String::from).collect();
            assert_eq!(title(&unwrap(&argv), None), expected, "{line}");
        }
    }

    #[test]
    fn project_walks_to_git_root() {
        let has_git = |p: &Path| p == Path::new("/w/web-app");
        let cwd = PathBuf::from("/w/web-app/src/lib");
        assert_eq!(project_name(&cwd, &has_git).as_deref(), Some("web-app"));
        assert_eq!(
            project_name(Path::new("/tmp/x"), &|_| false).as_deref(),
            Some("x")
        );
        assert_eq!(project_name(Path::new("/"), &|_| false), None);
    }
}
