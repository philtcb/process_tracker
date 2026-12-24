/// What a job's argv really runs, after wrappers and interpreters are peeled off.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// An ordinary program with its arguments.
    Plain { program: String, args: Vec<String> },
    /// A script, jar or class run by an interpreter.
    Script {
        name: String,
        parent: Option<String>,
        /// What follows the script on the command line.
        args: Vec<String>,
    },
    /// An inline program such as `python -c ...`.
    OneLiner(String),
    /// An interpreter waiting for input; never a job.
    Repl,
}

const SHELLS: &[&str] = &["zsh", "bash", "sh", "fish", "dash", "ksh", "tcsh", "csh"];

const SCRIPT_EXTENSIONS: &[&str] = &["js", "ts", "mjs", "cjs", "jsx", "tsx", "mts", "cts"];

/// Last path part of argv[0] without a login-shell dash.
pub fn program_name(arg0: &str) -> String {
    let base = arg0.rsplit('/').next().unwrap_or(arg0);
    base.trim_start_matches('-').to_string()
}

/// True when argv is a shell with no script and no `-c`.
pub fn is_interactive_shell(argv: &[String]) -> bool {
    let Some(first) = argv.first() else {
        return false;
    };
    SHELLS.contains(&program_name(first).as_str())
        && matches!(scan(&argv[1..], &SHELL_RULES), Scan::Nothing)
}

/// Peels wrappers and interpreters off argv to find the real command.
pub fn unwrap(argv: &[String]) -> Command {
    classify(strip_wrappers(argv))
}

/// Drops the leading wrappers and their flags, keeping at least the last program.
pub(crate) fn strip_wrappers(argv: &[String]) -> &[String] {
    let mut args = argv;
    while let Some(first) = args.first() {
        match skip_wrapper(&program_name(first), &args[1..]) {
            Some(rest) if !rest.is_empty() => args = rest,
            _ => break,
        }
    }
    args
}

/// The sudo flags whose value is the next argument.
const SUDO_VALUE_FLAGS: &[&str] = &[
    "-u",
    "-g",
    "-C",
    "-h",
    "-p",
    "-r",
    "-t",
    "-U",
    "-D",
    "-R",
    "-T",
    "--user",
    "--group",
    "--host",
    "--prompt",
    "--close-from",
    "--chdir",
    "--role",
    "--type",
    "--command-timeout",
    "--other-user",
    "--chroot",
];

/// Returns what follows a wrapper and its own flags, or None if `name` is no wrapper.
fn skip_wrapper<'a>(name: &str, rest: &'a [String]) -> Option<&'a [String]> {
    match name {
        "sudo" => Some(skip_assignments(skip_flags(rest, SUDO_VALUE_FLAGS))),
        "env" => {
            let mut cur = rest;
            loop {
                let next = skip_assignments(skip_flags(cur, &["-u", "-C", "-S", "-P"]));
                if next.len() == cur.len() {
                    return Some(cur);
                }
                cur = next;
            }
        }
        "time" => Some(skip_flags(rest, &["-f", "-o"])),
        "nice" => Some(skip_flags(rest, &["-n"])),
        "nohup" => Some(rest),
        "npx" => Some(skip_flags(rest, &["-p", "--package"])),
        "uv" => {
            let r = skip_flags(rest, &[]);
            (r.first().map(String::as_str) == Some("run")).then(|| {
                skip_flags(
                    &r[1..],
                    &[
                        "--with",
                        "-w",
                        "--python",
                        "-p",
                        "--project",
                        "--directory",
                        "--env-file",
                        "--with-requirements",
                        "--extra",
                        "--group",
                        "--package",
                    ],
                )
            })
        }
        "poetry" => {
            let r = skip_flags(rest, &[]);
            (r.first().map(String::as_str) == Some("run")).then(|| skip_flags(&r[1..], &[]))
        }
        _ => None,
    }
}

/// Skips leading flags, and the values of the flags listed in `value_flags`.
fn skip_flags<'a>(args: &'a [String], value_flags: &[&str]) -> &'a [String] {
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "--" {
            i += 1;
            break;
        }
        if a.starts_with('-') && a.len() > 1 {
            let takes_next = value_flags.contains(&a) || bunch_takes_next(a, value_flags);
            i += if takes_next { 2 } else { 1 };
        } else {
            break;
        }
    }
    &args[i.min(args.len())..]
}

/// True for bunched flags such as `-Eu` whose value is the next argument, not `-uroot`.
fn bunch_takes_next(arg: &str, value_flags: &[&str]) -> bool {
    let Some(letters) = arg.strip_prefix('-').filter(|l| !l.starts_with('-')) else {
        return false;
    };
    let first_value = letters.char_indices().find(|(_, c)| {
        let short = format!("-{c}");
        value_flags.contains(&short.as_str())
    });
    first_value.is_some_and(|(i, c)| i > 0 && i + c.len_utf8() == letters.len())
}

/// Skips leading `NAME=value` words.
fn skip_assignments(args: &[String]) -> &[String] {
    let n = args.iter().take_while(|a| is_assignment(a)).count();
    &args[n..]
}

fn is_assignment(word: &str) -> bool {
    match word.split_once('=') {
        Some((name, _)) => {
            !name.is_empty()
                && !name.starts_with(|c: char| c.is_ascii_digit())
                && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        }
        None => false,
    }
}

/// How one interpreter's arguments are scanned.
struct Rules {
    one_liner: fn(&str) -> bool,
    /// A flag whose next argument is the script or module.
    target_flag: Option<&'static str>,
    value_flags: &'static [&'static str],
}

enum Scan<'a> {
    OneLiner,
    /// Script followed by the arguments after the target flag, for `-m`.
    Target(&'a [String]),
    /// The script followed by its arguments.
    Script(&'a [String]),
    Nothing,
}

const NO_ONE_LINER: fn(&str) -> bool = |_| false;

const PYTHON_RULES: Rules = Rules {
    one_liner: |a| a == "-c",
    target_flag: Some("-m"),
    value_flags: &["-W", "-X", "-Q", "--check-hash-based-pycs"],
};
const NODE_RULES: Rules = Rules {
    one_liner: |a| matches!(a, "-e" | "-p" | "--eval" | "--print"),
    target_flag: None,
    value_flags: &["-r", "--require", "--import", "--loader", "--env-file"],
};
const RUBY_RULES: Rules = Rules {
    one_liner: |a| a == "-e",
    target_flag: None,
    value_flags: &["-I", "-r", "-C", "-x"],
};
const PERL_RULES: Rules = Rules {
    one_liner: |a| matches!(a, "-e" | "-E"),
    target_flag: None,
    value_flags: &["-I", "-M", "-C"],
};
const SHELL_RULES: Rules = Rules {
    one_liner: |a| a.starts_with('-') && !a.starts_with("--") && a.contains('c'),
    target_flag: None,
    value_flags: &["-o", "+o", "-O", "+O", "--rcfile", "--init-file"],
};
const PLAIN_RULES: Rules = Rules {
    one_liner: NO_ONE_LINER,
    target_flag: None,
    value_flags: &[],
};
const JAVA_RULES: Rules = Rules {
    one_liner: NO_ONE_LINER,
    target_flag: Some("-jar"),
    value_flags: &[
        "-cp",
        "-classpath",
        "--class-path",
        "-p",
        "--module-path",
        "--add-modules",
        "--add-opens",
        "--add-exports",
    ],
};

/// Finds the script, module or one-liner in an interpreter's arguments.
fn scan<'a>(rest: &'a [String], rules: &Rules) -> Scan<'a> {
    let mut i = 0;
    while i < rest.len() {
        let a = rest[i].as_str();
        if (rules.one_liner)(a) {
            return Scan::OneLiner;
        }
        if Some(a) == rules.target_flag {
            return match rest.get(i + 1) {
                Some(_) => Scan::Target(&rest[i + 1..]),
                None => Scan::Nothing,
            };
        }
        if a == "--" {
            return match rest.get(i + 1) {
                Some(_) => Scan::Script(&rest[i + 1..]),
                None => Scan::Nothing,
            };
        }
        if a == "-" {
            return Scan::Nothing;
        }
        if (a.starts_with('-') || a.starts_with('+')) && a.len() > 1 {
            i += if rules.value_flags.contains(&a) { 2 } else { 1 };
            continue;
        }
        return Scan::Script(&rest[i..]);
    }
    Scan::Nothing
}

fn is_python(name: &str) -> bool {
    name.strip_prefix("python")
        .is_some_and(|v| v.chars().all(|c| c.is_ascii_digit() || c == '.'))
}

/// Maps an argv with no wrappers left onto a Command.
fn classify(args: &[String]) -> Command {
    let Some(first) = args.first() else {
        return Command::Repl;
    };
    let name = program_name(first);
    let rest = &args[1..];
    let plain = || Command::Plain {
        program: name.clone(),
        args: rest.to_vec(),
    };
    let from_scan = |found: Scan, label: String, module: bool| match found {
        Scan::OneLiner => Command::OneLiner(label),
        Scan::Target(t) if module => unwrap(t),
        Scan::Target(t) | Scan::Script(t) => script_command(t),
        Scan::Nothing => Command::Repl,
    };
    match name.as_str() {
        n if is_python(n) => from_scan(scan(rest, &PYTHON_RULES), "Python one-liner".into(), true),
        "node" => from_scan(scan(rest, &NODE_RULES), "Node one-liner".into(), false),
        "ruby" => from_scan(scan(rest, &RUBY_RULES), "Ruby one-liner".into(), false),
        "perl" => from_scan(scan(rest, &PERL_RULES), "Perl one-liner".into(), false),
        "bash" | "sh" | "zsh" => {
            from_scan(scan(rest, &SHELL_RULES), format!("{name} one-liner"), false)
        }
        "tsx" => from_scan(scan(rest, &PLAIN_RULES), String::new(), false),
        "deno" => match skip_flags(rest, &[]).split_first() {
            Some((sub, after)) if sub == "run" => {
                from_scan(scan(after, &PLAIN_RULES), String::new(), false)
            }
            _ => plain(),
        },
        "bun" => match scan(rest, &PLAIN_RULES) {
            Scan::Script(s) if s[0] == "run" => match scan(&s[1..], &PLAIN_RULES) {
                Scan::Script(s) if has_script_extension(&s[0]) => script_command(s),
                _ => plain(),
            },
            Scan::Script(s) if has_script_extension(&s[0]) => script_command(s),
            _ => plain(),
        },
        "java" => match scan(rest, &JAVA_RULES) {
            Scan::Target(t) => script_command(t),
            Scan::Script(s) => class_command(s),
            _ => Command::Repl,
        },
        _ => plain(),
    }
}

fn has_script_extension(path: &str) -> bool {
    path.rsplit_once('.')
        .is_some_and(|(_, ext)| SCRIPT_EXTENSIONS.contains(&ext))
}

/// A script path becomes its file name and parent folder, keeping the arguments after it.
fn script_command(argv: &[String]) -> Command {
    let path = argv[0].as_str();
    let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    let name = parts.last().copied().unwrap_or(path).to_string();
    let parent = (parts.len() > 1)
        .then(|| parts[parts.len() - 2])
        .filter(|p| *p != "." && *p != "..")
        .map(String::from);
    Command::Script {
        name,
        parent,
        args: argv[1..].to_vec(),
    }
}

/// A fully qualified Java class becomes its simple name.
fn class_command(argv: &[String]) -> Command {
    let class = argv[0].as_str();
    if class.ends_with(".jar") || class.contains('/') {
        return script_command(argv);
    }
    Command::Script {
        name: class.rsplit('.').next().unwrap_or(class).to_string(),
        parent: None,
        args: argv[1..].to_vec(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(s: &str) -> Vec<String> {
        s.split_whitespace().map(String::from).collect()
    }

    fn script(name: &str) -> Command {
        script_with(name, "")
    }

    fn script_with(name: &str, args: &str) -> Command {
        Command::Script {
            name: name.into(),
            parent: None,
            args: argv(args),
        }
    }

    fn plain(program: &str, args: &str) -> Command {
        Command::Plain {
            program: program.into(),
            args: argv(args),
        }
    }

    #[test]
    fn python_script() {
        assert_eq!(
            unwrap(&argv("python3 scrape.py --pages 50")),
            script_with("scrape.py", "--pages 50")
        );
        assert_eq!(
            unwrap(&argv("/usr/bin/python3.11 -u a/b/job.py")),
            Command::Script {
                name: "job.py".into(),
                parent: Some("b".into()),
                args: Vec::new()
            }
        );
    }

    #[test]
    fn wrappers_peel() {
        assert_eq!(unwrap(&argv("sudo npm install")), plain("npm", "install"));
        assert_eq!(
            unwrap(&argv("sudo -u bob env A=1 -i time nohup python x.py")),
            script("x.py")
        );
        assert_eq!(unwrap(&argv("nice -n 5 make -j4")), plain("make", "-j4"));
        assert_eq!(
            unwrap(&argv("uv run --with rich python a.py")),
            script("a.py")
        );
        assert_eq!(unwrap(&argv("poetry run pytest -x")), plain("pytest", "-x"));
        assert_eq!(unwrap(&argv("npx -y tsc --watch")), plain("tsc", "--watch"));
        assert_eq!(unwrap(&argv("sudo")), plain("sudo", ""));
    }

    #[test]
    fn sudo_long_flags_take_their_values() {
        assert_eq!(unwrap(&argv("sudo --user bob ls")), plain("ls", ""));
        assert_eq!(unwrap(&argv("sudo --user=bob ls")), plain("ls", ""));
        for flag in SUDO_VALUE_FLAGS.iter().filter(|f| f.starts_with("--")) {
            let line = format!("sudo {flag} x ls");
            assert_eq!(unwrap(&argv(&line)), plain("ls", ""), "{line}");
        }
    }

    #[test]
    fn bunched_wrapper_flags_take_their_value() {
        assert_eq!(unwrap(&argv("sudo -Eu bob make")), plain("make", ""));
        assert_eq!(
            unwrap(&argv("sudo -Hu bob pip install x")),
            plain("pip", "install x")
        );
        assert_eq!(unwrap(&argv("sudo -uroot make")), plain("make", ""));
        assert_eq!(unwrap(&argv("sudo -EH make")), plain("make", ""));
        assert_eq!(unwrap(&argv("env -iu HOME make")), plain("make", ""));
    }

    #[test]
    fn module_reapplies_rules() {
        assert_eq!(unwrap(&argv("python -m pytest -x")), plain("pytest", "-x"));
    }

    #[test]
    fn one_liners_and_repls() {
        assert_eq!(
            unwrap(&argv("python -c print(1)")),
            Command::OneLiner("Python one-liner".into())
        );
        assert_eq!(
            unwrap(&argv("bash -c ls")),
            Command::OneLiner("bash one-liner".into())
        );
        assert_eq!(unwrap(&argv("node")), Command::Repl);
        assert_eq!(unwrap(&argv("python3")), Command::Repl);
    }

    #[test]
    fn java_and_others() {
        assert_eq!(
            unwrap(&argv("java -jar crawler.jar")),
            script("crawler.jar")
        );
        assert_eq!(
            unwrap(&argv("java -Xmx1g -cp lib com.x.Crawler")),
            script("Crawler")
        );
        assert_eq!(unwrap(&argv("deno run -A main.ts")), script("main.ts"));
        assert_eq!(unwrap(&argv("bun run build.ts")), script("build.ts"));
        assert_eq!(unwrap(&argv("bun install")), plain("bun", "install"));
        assert_eq!(unwrap(&argv("-bash build.sh")), script("build.sh"));
    }

    #[test]
    fn interactive_shell_detection() {
        assert!(is_interactive_shell(&argv("-zsh")));
        assert!(is_interactive_shell(&argv("bash --norc")));
        assert!(!is_interactive_shell(&argv("bash build.sh")));
        assert!(!is_interactive_shell(&argv("zsh -lc ls")));
        assert!(!is_interactive_shell(&argv("npm install")));
    }
}
