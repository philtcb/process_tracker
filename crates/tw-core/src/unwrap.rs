use std::borrow::Cow;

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

/// Splits a process title that was rewritten into argv[0] back into words.
pub(crate) fn split_rewritten(argv: &[String]) -> Cow<'_, [String]> {
    let rewritten = argv.split_first().is_some_and(|(first, rest)| {
        let mut words = first.split_whitespace();
        // A path with a space in it and no flags is a real program path, not a rewritten title.
        let looks_rewritten =
            words.next().is_some_and(|w| !w.contains('/')) || words.any(|w| w.starts_with('-'));
        first.contains(char::is_whitespace) && looks_rewritten && rest.iter().all(String::is_empty)
    });
    if !rewritten {
        return Cow::Borrowed(argv);
    }
    Cow::Owned(argv[0].split_whitespace().map(String::from).collect())
}

/// True when argv is a shell with no script and no `-c`.
pub fn is_interactive_shell(argv: &[String]) -> bool {
    let argv = split_rewritten(argv);
    let Some(first) = argv.first() else {
        return false;
    };
    SHELLS.contains(&program_name(first).as_str())
        && matches!(scan(&argv[1..], &SHELL_RULES), Scan::Nothing)
}

/// Peels wrappers and interpreters off argv to find the real command.
pub fn unwrap(argv: &[String]) -> Command {
    classify(strip_wrappers(&split_rewritten(argv)))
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

/// The env flags whose value is the next argument.
const ENV_VALUE_FLAGS: &[&str] = &[
    "-u",
    "-C",
    "-S",
    "-P",
    "--unset",
    "--chdir",
    "--split-string",
];

/// Returns what follows a wrapper and its own flags, or None if `name` is no wrapper.
fn skip_wrapper<'a>(name: &str, rest: &'a [String]) -> Option<&'a [String]> {
    match name {
        "sudo" => Some(skip_assignments(skip_flags(rest, SUDO_VALUE_FLAGS))),
        "env" => {
            let mut cur = rest;
            loop {
                let next = skip_assignments(skip_flags(cur, ENV_VALUE_FLAGS));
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

/// True for bunched flags such as `-Eu` or `+eo` whose value is the next argument, not `-uroot`.
fn bunch_takes_next(arg: &str, value_flags: &[&str]) -> bool {
    let Some(sign) = arg.chars().next().filter(|c| matches!(c, '-' | '+')) else {
        return false;
    };
    let letters = &arg[1..];
    if letters.starts_with('-') {
        return false;
    }
    let first_value = letters.char_indices().find(|(_, c)| {
        let short = format!("{sign}{c}");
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
    /// True when short flags can be written together, as in `-eo`.
    bunches: bool,
    /// Letters whose value is the rest of the bunch, as in `-MDBI`.
    attached_letters: &'static str,
    /// Letters that run inline code even inside a bunch, as in `-ne`.
    one_liner_letters: &'static str,
    /// Reads the letters whose joined value is optional, such as Perl's `-l`.
    optional_value: OptionalValue,
}

/// Given a letter and what follows it: None if its value is not optional, else where the bunch resumes.
type OptionalValue = for<'a> fn(char, &'a str) -> Option<Option<&'a str>>;

const NO_OPTIONAL_VALUE: OptionalValue = |_, _| None;

/// Perl's `-l` and `-0` take digits, and `-d` takes `t` or a `:` or `=` value.
fn perl_optional_value(letter: char, rest: &str) -> Option<Option<&str>> {
    match letter {
        'l' | '0' => Some(Some(rest.trim_start_matches(|d: char| d.is_ascii_digit()))),
        'd' if rest.starts_with([':', '=']) => Some(None),
        'd' => Some(Some(rest.strip_prefix('t').unwrap_or(rest))),
        _ => None,
    }
}

/// Ruby's `-W` takes digits or a `:` category, and `-K` takes one character.
fn ruby_optional_value(letter: char, rest: &str) -> Option<Option<&str>> {
    match letter {
        'W' if rest.starts_with(':') => Some(None),
        'W' => Some(Some(rest.trim_start_matches(|d: char| d.is_ascii_digit()))),
        'K' => {
            let mut letters = rest.chars();
            letters.next();
            Some(Some(letters.as_str()))
        }
        _ => None,
    }
}

enum Scan<'a> {
    OneLiner,
    /// Script followed by the arguments after the target flag, for `-m`.
    Target(&'a [String]),
    /// A module written into the flag, as in `-mpytest`, and the arguments after it.
    Module(&'a str, &'a [String]),
    /// The script followed by its arguments.
    Script(&'a [String]),
    Nothing,
}

const NO_ONE_LINER: fn(&str) -> bool = |_| false;

const PYTHON_RULES: Rules = Rules {
    one_liner: |a| a == "-c",
    target_flag: Some("-m"),
    value_flags: &["-W", "-X", "-Q", "--check-hash-based-pycs"],
    bunches: true,
    attached_letters: "",
    one_liner_letters: "c",
    optional_value: NO_OPTIONAL_VALUE,
};
/// Node's value-taking flags, followed by any that a tool built on node adds.
macro_rules! node_value_flags {
    ($($extra:literal),*) => {
        &[
            "-r",
            "--require",
            "--import",
            "--loader",
            "--experimental-loader",
            "--env-file",
            "--env-file-if-exists",
            "--inspect-port",
            "--debug-port",
            "--title",
            "-C",
            "--conditions",
            "--input-type",
            "--watch-path",
            "--redirect-warnings",
            "--icu-data-dir",
            "--openssl-config",
            "--secure-heap",
            "--stack-trace-limit",
            "--disable-warning",
            $($extra),*
        ]
    };
}
const NODE_ONE_LINER: fn(&str) -> bool =
    |a| matches!(a, "-e" | "-p" | "-pe" | "--eval" | "--print");
const NODE_RULES: Rules = Rules {
    one_liner: NODE_ONE_LINER,
    target_flag: None,
    value_flags: node_value_flags!(),
    bunches: false,
    attached_letters: "",
    one_liner_letters: "",
    optional_value: NO_OPTIONAL_VALUE,
};
const RUBY_RULES: Rules = Rules {
    one_liner: |a| a == "-e",
    target_flag: None,
    value_flags: &["-I", "-r", "-C", "-E"],
    bunches: true,
    attached_letters: "FiTx",
    one_liner_letters: "e",
    optional_value: ruby_optional_value,
};
const PERL_RULES: Rules = Rules {
    one_liner: |a| matches!(a, "-e" | "-E"),
    target_flag: None,
    value_flags: &["-I"],
    bunches: true,
    attached_letters: "MmCxdDl0iF",
    one_liner_letters: "eE",
    optional_value: perl_optional_value,
};
const SHELL_RULES: Rules = Rules {
    one_liner: |a| a.starts_with('-') && !a.starts_with("--") && a.contains('c'),
    target_flag: None,
    value_flags: &["-o", "+o", "-O", "+O", "--rcfile", "--init-file"],
    bunches: true,
    attached_letters: "",
    one_liner_letters: "",
    optional_value: NO_OPTIONAL_VALUE,
};
const PLAIN_RULES: Rules = Rules {
    one_liner: NO_ONE_LINER,
    target_flag: None,
    value_flags: &[],
    bunches: false,
    attached_letters: "",
    one_liner_letters: "",
    optional_value: NO_OPTIONAL_VALUE,
};
const TSX_RULES: Rules = Rules {
    one_liner: NODE_ONE_LINER,
    target_flag: None,
    value_flags: node_value_flags!("--tsconfig", "--ignore", "--include", "--exclude"),
    bunches: false,
    attached_letters: "",
    one_liner_letters: "",
    optional_value: NO_OPTIONAL_VALUE,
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
    bunches: false,
    attached_letters: "",
    one_liner_letters: "",
    optional_value: NO_OPTIONAL_VALUE,
};

/// What a bunch of short flags turns out to run.
enum Bunch<'a> {
    OneLiner,
    Module(&'a str),
    /// The bunch ends on a flag whose value is the next argument.
    TakesNext,
    Other,
}

/// Reads bunched short flags up to the first letter that runs code or takes a value.
fn read_bunch<'a>(arg: &'a str, rules: &Rules) -> Bunch<'a> {
    if !rules.bunches {
        return Bunch::Other;
    }
    if rules.one_liner_letters.is_empty() {
        return match bunch_takes_next(arg, rules.value_flags) {
            true => Bunch::TakesNext,
            false => Bunch::Other,
        };
    }
    let Some(mut letters) = arg.strip_prefix('-').filter(|l| !l.starts_with('-')) else {
        return Bunch::Other;
    };
    let is_flag = |flag: &str, c: char| flag.strip_prefix('-').is_some_and(|f| f.chars().eq([c]));
    while let Some(c) = letters.chars().next() {
        letters = &letters[c.len_utf8()..];
        if rules.one_liner_letters.contains(c) {
            return Bunch::OneLiner;
        }
        if let Some(resume) = (rules.optional_value)(c, letters) {
            match resume {
                Some(rest) => letters = rest,
                None => break,
            }
        } else if rules.target_flag.is_some_and(|f| is_flag(f, c)) {
            return match letters {
                "" => Bunch::Other,
                module => Bunch::Module(module),
            };
        } else if rules.value_flags.iter().any(|f| is_flag(f, c)) {
            return match letters {
                "" => Bunch::TakesNext,
                _ => Bunch::Other,
            };
        } else if rules.attached_letters.contains(c) {
            break;
        }
    }
    Bunch::Other
}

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
        let bunch_takes_next = match read_bunch(a, rules) {
            Bunch::OneLiner => return Scan::OneLiner,
            Bunch::Module(module) => return Scan::Module(module, &rest[i + 1..]),
            Bunch::TakesNext => true,
            Bunch::Other => false,
        };
        if (a.starts_with('-') || a.starts_with('+')) && a.len() > 1 {
            let takes_next = rules.value_flags.contains(&a) || bunch_takes_next;
            i += if takes_next { 2 } else { 1 };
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
        Scan::Module(name, after) => {
            let mut argv = vec![name.to_string()];
            argv.extend_from_slice(after);
            unwrap(&argv)
        }
        Scan::Nothing => Command::Repl,
    };
    match name.as_str() {
        n if is_python(n) => from_scan(scan(rest, &PYTHON_RULES), "Python one-liner".into(), true),
        "node" => match scan(rest, &NODE_RULES) {
            Scan::Script(s) if is_tsx_entry(&s[0]) => tsx_command(&s[1..]),
            found => from_scan(found, "Node one-liner".into(), false),
        },
        "ruby" => from_scan(scan(rest, &RUBY_RULES), "Ruby one-liner".into(), false),
        "perl" => from_scan(scan(rest, &PERL_RULES), "Perl one-liner".into(), false),
        "bash" | "sh" | "zsh" => {
            from_scan(scan(rest, &SHELL_RULES), format!("{name} one-liner"), false)
        }
        "tsx" => tsx_command(rest),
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

/// True for the file node runs when you type `tsx`.
fn is_tsx_entry(path: &str) -> bool {
    program_name(path) == "tsx" || path.ends_with("/tsx/dist/cli.mjs")
}

/// The script tsx runs, stepping over its `watch` word.
fn tsx_command(args: &[String]) -> Command {
    let mut found = scan(args, &TSX_RULES);
    if let Scan::Script(s) = found {
        if s[0] == "watch" {
            found = scan(&s[1..], &TSX_RULES);
        }
    }
    match found {
        Scan::OneLiner => Command::OneLiner("tsx one-liner".into()),
        Scan::Script(s) => script_command(s),
        _ => Command::Repl,
    }
}

/// Drops the `user:password@` login from a URL or a `user:password@host` word.
pub(crate) fn without_login(word: &str) -> Cow<'_, str> {
    if let Some(scheme_end) = word.find("://").map(|i| i + 3) {
        let (scheme, rest) = word.split_at(scheme_end);
        let host_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        return match rest[..host_end].rfind('@') {
            Some(at) => Cow::Owned(format!("{scheme}{}", &rest[at + 1..])),
            None => Cow::Borrowed(word),
        };
    }
    let Some((user, after)) = word.split_once('@') else {
        return Cow::Borrowed(word);
    };
    // An image digest such as `name:tag@sha256:...` is not a login.
    if !user.contains(':')
        || user.contains('/')
        || word.contains(char::is_whitespace)
        || after.starts_with("sha256:")
    {
        return Cow::Borrowed(word);
    }
    let host_end = after.find('/').unwrap_or(after.len());
    let start = after[..host_end].rfind('@').map_or(0, |at| at + 1);
    Cow::Borrowed(&after[start..])
}

fn has_script_extension(path: &str) -> bool {
    path.rsplit_once('.')
        .is_some_and(|(_, ext)| SCRIPT_EXTENSIONS.contains(&ext))
}

/// A script path becomes its file name and parent folder, keeping the arguments after it.
fn script_command(argv: &[String]) -> Command {
    let path = without_login(&argv[0]);
    let path = path.as_ref();
    let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    let name = without_login(parts.last().copied().unwrap_or(path)).into_owned();
    let parent = (parts.len() > 1)
        .then(|| parts[parts.len() - 2])
        .filter(|p| *p != "." && *p != "..")
        .map(|p| without_login(p).into_owned());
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
    fn a_spaced_program_path_is_not_split() {
        let argv = vec!["/Applications/My App/bin/tool".to_string()];
        assert_eq!(split_rewritten(&argv).len(), 1);
        let argv = vec!["/usr/local/bin/tool --token s3cret".to_string()];
        assert_eq!(split_rewritten(&argv).len(), 3);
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
    fn a_title_rewritten_into_the_first_word_is_split() {
        let words = |a: &[&str]| -> Vec<String> { a.iter().map(|w| w.to_string()).collect() };
        let split = |a: &[&str]| split_rewritten(&words(a)).into_owned();
        assert_eq!(
            split(&["npm publish --otp 123456", "", ""]),
            argv("npm publish --otp 123456")
        );
        assert_eq!(
            split(&["/usr/local/bin/tool --token s3cret"]),
            argv("/usr/local/bin/tool --token s3cret")
        );
        assert_eq!(
            split(&["npm install @scope/pkg"]),
            argv("npm install @scope/pkg")
        );
        // Real later words mean the first one is a path with a space in it.
        let spaced = words(&["/My Apps/tool", "-v"]);
        assert_eq!(split_rewritten(&spaced).as_ref(), spaced);
        assert_eq!(
            unwrap(&words(&["npm install @scope/pkg"])),
            plain("npm", "install @scope/pkg")
        );
        assert_eq!(
            unwrap(&words(&["python3 -c print(1)", ""])),
            Command::OneLiner("Python one-liner".into())
        );
        assert!(is_interactive_shell(&words(&["bash -i", ""])));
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
    fn env_long_flags_take_their_values() {
        for line in [
            "env --unset FOO make",
            "env --chdir /tmp make",
            "env --split-string x make",
            "env --unset=FOO make",
        ] {
            assert_eq!(unwrap(&argv(line)), plain("make", ""), "{line}");
        }
    }

    #[test]
    fn bunched_interpreter_flags_take_their_value() {
        for (line, name) in [
            ("bash -eo pipefail deploy.sh", "deploy.sh"),
            ("bash -euo pipefail build.sh", "build.sh"),
            ("bash +eo pipefail x.sh", "x.sh"),
            ("python3 -uW ignore job.py", "job.py"),
            ("python3 -Wignore job.py", "job.py"),
            ("ruby -x foo.rb", "foo.rb"),
            ("java -Xshare:dump -jar a.jar", "a.jar"),
        ] {
            assert_eq!(unwrap(&argv(line)), script(name), "{line}");
        }
        assert_eq!(
            unwrap(&argv("bash -ec ls")),
            Command::OneLiner("bash one-liner".into())
        );
    }

    #[test]
    fn node_value_flags_and_tsx_watch() {
        for line in [
            "node --inspect-port 9230 build.js",
            "node --title x build.js",
            "node -C dev build.js",
        ] {
            assert_eq!(unwrap(&argv(line)), script("build.js"), "{line}");
        }
        let index = Command::Script {
            name: "index.ts".into(),
            parent: Some("src".into()),
            args: Vec::new(),
        };
        for line in [
            "tsx watch src/index.ts",
            "tsx --tsconfig x.json watch src/index.ts",
            "node /w/node_modules/.bin/tsx watch src/index.ts",
            "node /w/node_modules/tsx/dist/cli.mjs watch src/index.ts",
        ] {
            assert_eq!(unwrap(&argv(line)), index, "{line}");
        }
    }

    #[test]
    fn ruby_encoding_flag_is_not_a_one_liner() {
        for line in [
            "ruby -Eutf-8 x.rb",
            "ruby -E utf-8 x.rb",
            "ruby -wE utf-8 x.rb",
        ] {
            assert_eq!(unwrap(&argv(line)), script("x.rb"), "{line}");
        }
        assert_eq!(
            unwrap(&argv("ruby -ne code")),
            Command::OneLiner("Ruby one-liner".into())
        );
    }

    #[test]
    fn perl_bunched_c_and_m_take_no_word() {
        for line in [
            "perl -wC x.pl",
            "perl -wM x.pl",
            "perl -I lib x.pl",
            "perl -wI lib x.pl",
            "perl -MDBI x.pl",
            "perl -CI x.pl",
        ] {
            assert_eq!(unwrap(&argv(line)), script("x.pl"), "{line}");
        }
        assert_eq!(
            unwrap(&argv("perl -MCGI -e code")),
            Command::OneLiner("Perl one-liner".into())
        );
    }

    #[test]
    fn tsx_takes_node_flags_and_its_own() {
        let a = Command::Script {
            name: "a.ts".into(),
            parent: Some("src".into()),
            args: Vec::new(),
        };
        for line in [
            "node /w/node_modules/.bin/tsx --env-file .env src/a.ts",
            "tsx watch --ignore x src/a.ts",
            "tsx watch --include x --exclude y src/a.ts",
        ] {
            assert_eq!(unwrap(&argv(line)), a, "{line}");
        }
        for line in [
            "node /w/node_modules/.bin/tsx -e code",
            "tsx --eval code",
            "tsx watch -e code",
        ] {
            assert_eq!(
                unwrap(&argv(line)),
                Command::OneLiner("tsx one-liner".into()),
                "{line}"
            );
        }
    }

    #[test]
    fn bunched_one_liner_flags_are_one_liners() {
        for (line, name) in [
            ("perl -lne code f", "Perl"),
            ("perl -nle code", "Perl"),
            ("perl -lane code", "Perl"),
            ("perl -wle code", "Perl"),
            ("perl -de 0", "Perl"),
            ("perl -i.bak -pe code", "Perl"),
            ("perl -l040 -0777 -dte code", "Perl"),
            ("ruby -ne code", "Ruby"),
            ("ruby -We code", "Ruby"),
            ("ruby -W0e code", "Ruby"),
            ("ruby -Kue code", "Ruby"),
            ("node -pe code", "Node"),
            ("python3 -uc code", "Python"),
        ] {
            assert_eq!(
                unwrap(&argv(line)),
                Command::OneLiner(format!("{name} one-liner")),
                "{line}"
            );
        }
    }

    #[test]
    fn letters_inside_a_flags_value_are_not_one_liners() {
        for (line, name) in [
            ("python3 -Xtracemalloc x.py", "x.py"),
            ("python3 -Wignore::ResourceWarning x.py", "x.py"),
            ("python3 --check-hash-based-pycs always x.py", "x.py"),
            ("ruby -rnet/http x.rb", "x.rb"),
            ("ruby -W:no-experimental x.rb", "x.rb"),
            ("ruby -Wr json x.rb", "x.rb"),
            ("perl -lI lib x.pl", "x.pl"),
            ("perl -I/home/u/lib x.pl", "x.pl"),
            ("perl -MPOSIX x.pl", "x.pl"),
            ("perl -d:Peek x.pl", "x.pl"),
        ] {
            assert_eq!(unwrap(&argv(line)), script(name), "{line}");
        }
        assert_eq!(
            unwrap(&argv("python3 -mcProfile x.py")),
            plain("cProfile", "x.py")
        );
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
