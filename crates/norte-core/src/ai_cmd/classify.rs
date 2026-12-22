//! What each command of a line is (ADR 0201): dangerous, metadata-only,
//! content, or other — and whether it needs a terminal. A standing grant
//! ("covered") is not decided here: it needs the consent store.

use norte_proto::VPath;

use super::lex::{Part, Redirect};
use super::lists;

/// What a command of the line is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Class {
    /// Asks every time, never "always".
    Dangerous,
    /// Prints no file content, its paths stay in the panes: no question.
    Metadata,
    /// Prints file content: asks every time, never "always".
    Content,
    /// Asks; "always" may be offered.
    Other,
}

/// One command, judged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Judged {
    /// Its class.
    pub class: Class,
    /// What a grant names: the first word, or two for a subcommand program;
    /// `?` for a line that could not be split.
    pub program: String,
    /// It needs a terminal.
    pub interactive: bool,
}

/// Where the line runs, and where the assistant may look.
pub(crate) struct Where<'a> {
    /// The working folder.
    pub cwd: &'a VPath,
    /// `~`, when known.
    pub home: Option<&'a VPath>,
    /// The panes' folders.
    pub roots: &'a [&'a VPath],
    /// The vetoed folders.
    pub denied: &'a [VPath],
    /// A sandbox will hide the vetoed folders. Without one, a vetoed folder
    /// under a pane is one recursive listing away, and nothing there runs
    /// without asking.
    pub sealed: bool,
    /// The command writes to a scratch `$OUT` (spec 2026-12-22 §3): only
    /// then is a redirection into it not a write.
    pub out_mode: bool,
}

/// Every command of `line`; a line the lexer cannot follow is one
/// dangerous command named `?`.
pub(crate) fn judge_line(line: &str, at: &Where<'_>) -> Vec<Judged> {
    match super::lex::split(line) {
        Ok(parts) => parts.iter().map(|p| judge(p, at)).collect(),
        Err(_) => vec![Judged {
            class: Class::Dangerous,
            program: "?".to_owned(),
            interactive: false,
        }],
    }
}

/// One command.
pub(crate) fn judge(part: &Part, at: &Where<'_>) -> Judged {
    let prog = program(&part.words);
    let args = prog.args;
    let has = |flag: &str| args.iter().any(|a| a == flag);
    let first = prog.name.split(' ').next().unwrap_or_default();
    let interactive = !part.piped_in
        && (lists::INTERACTIVE.contains(&first)
            || (lists::INTERACTIVE_BARE.contains(&first) && args.is_empty())
            || (first == "sudo" && !has("-n") && !has("--non-interactive"))
            || first == "su"
            || (first == "ssh" && ssh_has_no_command(args)));
    let class = class(&prog, part, at);
    Judged {
        class,
        program: prog.name,
        interactive,
    }
}

fn class(prog: &Program<'_>, part: &Part, at: &Where<'_>) -> Class {
    let (program, args) = (prog.name.as_str(), prog.args);
    let first = program.split(' ').next().unwrap_or_default();
    let dangerous_flag = lists::DANGEROUS_FLAGS.iter().any(|(p, flags)| {
        *p == program && (flags.is_empty() || flags.iter().any(|f| has_flag(args, f)))
    });
    // The last of `-n`/`-f` wins; any `-f` is taken as winning.
    let clobbers = lists::CLOBBERS.contains(&first)
        && (!(has_flag(args, "-n") || has_flag(args, "--no-clobber"))
            || has_flag(args, "-f")
            || has_flag(args, "--force"));
    // `git push origin +main` forces without a flag.
    let forced_push = program == "git push" && args.iter().any(|a| a.starts_with('+'));
    // A shell or interpreter with no script runs what the pipe feeds it.
    let runs_its_input =
        part.piped_in && lists::SHELLS.contains(&first) && args.iter().all(|a| a.starts_with('-'));
    if program.is_empty()
        || prog.steered
        // Left running: it outlives the run, its cancel and its task.
        || part.background
        // A path (`/bin/rm`, `./x`), or a name the shell expands (`$X`,
        // `*`, `~x`): what it runs is no name the lists know.
        || first.contains(['/', '$', '*', '?', '[', '~'])
        || lists::KEYWORDS.contains(&first)
        || part.redirect == Some(Redirect::File)
        // Without the scratch `$OUT` is unset: `> $OUT/a` writes `/a`.
        || (part.redirect == Some(Redirect::Scratch) && !at.out_mode)
        || lists::DANGEROUS.contains(&first)
        || lists::DANGEROUS_PREFIXES
            .iter()
            .any(|p| first == *p || first.starts_with(&format!("{p}.")))
        || dangerous_flag
        || clobbers
        || forced_push
        || runs_its_input
    {
        return Class::Dangerous;
    }
    if lists::CONTENT.contains(&program) || lists::CONTENT.contains(&first) {
        return Class::Content;
    }
    let metadata = lists::METADATA.contains(&program)
        || (lists::METADATA.contains(&first) && !lists::SUBCOMMAND.contains(&first));
    // Windows: this lexer is POSIX's and PowerShell is not; nothing there
    // runs without asking.
    if metadata
        && !cfg!(windows)
        && part.redirect.is_none_or(|r| r == Redirect::DevNull)
        && (at.sealed || !veto_in_the_panes(at))
        && metadata_args_ok(program, args, at)
    {
        return Class::Metadata;
    }
    Class::Other
}

/// The folder's file a shell or interpreter of `parts` runs (`sh x.sh`,
/// `python3 -u y.py`, `. ./z`), so the card shows its text (spec
/// 2026-12-22 §2). Never a guess: an option it does not know (one may take
/// the next word as its value, or run code inline), more than one part
/// that runs a file, a path outside `cwd` or one the shell expands — and
/// nothing is shown.
pub(crate) fn file_it_runs(parts: &[Part], at: &Where<'_>) -> Option<VPath> {
    // Options that take no value and run no inline code, per family: the
    // same letter means different things (`-O name` and `-s` in a shell
    // take a value or read stdin; in Python they do neither).
    const PYTHON: &[&str] = &["-u", "-B", "-I", "-O", "-OO", "-s", "-S", "-x", "--"];
    const SHELL: &[&str] = &["-x", "-v", "-e", "-u", "--"];
    let mut runs = parts.iter().filter_map(|part| {
        let prog = program(&part.words);
        let first = prog.name.split(' ').next().unwrap_or_default();
        (lists::SHELLS.contains(&first) || first == "." || first == "source")
            .then_some((first.starts_with("python"), prog.args))
    });
    let (python, args) = runs.next()?;
    if runs.next().is_some() {
        return None;
    }
    let plain = if python { PYTHON } else { SHELL };
    let a = args.iter().find(|a| !plain.contains(&a.as_str()))?;
    // `+x`, `+O name`: an option too, in the shells.
    if a.starts_with(['-', '+']) || a.contains(['$', '~', '*', '?', '[', '{']) {
        return None;
    }
    let path = crate::ai_chat::resolve_bytes(at.cwd, a.as_bytes())?;
    crate::ai_run::within(&[at.cwd], at.denied, &path).then_some(path)
}

/// A vetoed folder lies inside a pane.
fn veto_in_the_panes(at: &Where<'_>) -> bool {
    at.denied
        .iter()
        .any(|d| at.roots.iter().any(|r| crate::policy::is_under(r, d)))
}

/// `flag` among `args`: exactly, as `--flag=value`, or — a one-letter flag
/// — inside a cluster (`-fR` has `-R`, `-pi` has `-i`).
fn has_flag(args: &[String], flag: &str) -> bool {
    let letter = flag
        .strip_prefix('-')
        .filter(|l| l.len() == 1)
        .and_then(|l| l.chars().next());
    args.iter().any(|a| {
        a == flag
            || (flag.starts_with("--") && a.starts_with(&format!("{flag}=")))
            || letter.is_some_and(|l| {
                a.strip_prefix('-')
                    .filter(|c| !c.starts_with('-'))
                    .is_some_and(|c| c.contains(l))
            })
    })
}

/// Every option of a metadata program is one [`lists::METADATA_FLAGS`]
/// allows it, and every operand a path that stays inside.
fn metadata_args_ok(program: &str, args: &[String], at: &Where<'_>) -> bool {
    if program == "find" {
        return find_args_ok(args, at);
    }
    let (short, numeric, long): (&str, &str, &[&str]) = lists::METADATA_FLAGS
        .iter()
        .find(|(p, ..)| *p == program)
        .map_or(("", "", &[]), |(_, s, n, l)| (*s, *n, *l));
    let operands = !lists::NO_OPERANDS.contains(&program);
    let mut i = 0;
    let mut options = true;
    while i < args.len() {
        let a = args[i].as_str();
        if options && a == "--" {
            options = false;
        } else if options && a.starts_with("--") {
            let ok = long.contains(&a)
                || a.split_once('=')
                    .is_some_and(|(k, v)| long.contains(&format!("{k}=").as_str()) && is_number(v));
            if !ok {
                return false;
            }
        } else if options && a.len() > 1 && a.starts_with('-') {
            for (k, c) in a[1..].char_indices() {
                if numeric.contains(c) {
                    let rest = &a[1 + k + c.len_utf8()..];
                    let value = if rest.is_empty() {
                        i += 1;
                        args.get(i).map_or("", String::as_str)
                    } else {
                        rest
                    };
                    if !is_number(value) {
                        return false;
                    }
                    break;
                }
                if !short.contains(c) {
                    return false;
                }
            }
        } else if !operands || (options && dash_glob(a)) || !stays_inside(a, at) {
            return false;
        }
        i += 1;
    }
    true
}

/// A glob that may expand to a name starting with `-`, which the program
/// would read as an option (`du *` and a file `--files0-from=F`). `./*`
/// cannot; neither can anything after `--`.
fn dash_glob(arg: &str) -> bool {
    arg.starts_with(['*', '?', '['])
}

/// `find`: starting points inside the panes, then an expression made only
/// of [`lists::FIND_VALUED`] and [`lists::FIND_BARE`].
fn find_args_ok(args: &[String], at: &Where<'_>) -> bool {
    let mut i = 0;
    let mut expression = false;
    while i < args.len() {
        let a = args[i].as_str();
        if lists::FIND_VALUED.contains(&a) {
            let Some(value) = args.get(i + 1) else {
                return false;
            };
            if a == "-newer" && !stays_inside(value, at) {
                return false;
            }
            expression = true;
            i += 2;
            continue;
        }
        if lists::FIND_BARE.contains(&a) {
            expression = true;
        } else if a.starts_with('-') || dash_glob(a) || expression || !stays_inside(a, at) {
            return false;
        }
        i += 1;
    }
    true
}

fn is_number(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

/// What a command runs, as the lists see it.
struct Program<'w> {
    /// One word, or two for a subcommand program.
    name: String,
    args: &'w [String],
    /// Something before it may change what runs or where it writes: a
    /// `VAR=value`, a wrapper's option (`env -S`, `exec -a`), `nohup`, an
    /// option before a subcommand (`git -c`).
    steered: bool,
}

/// The program and its arguments, past `VAR=value` words and wrappers.
fn program(words: &[String]) -> Program<'_> {
    let mut steered = false;
    let mut i = 0;
    while i < words.len() {
        let w = words[i].as_str();
        if is_assignment(w) {
            steered = true;
            i += 1;
        } else if lists::WRAPPERS.contains(&w) {
            // `nohup` writes `nohup.out`.
            steered |= w == "nohup";
            i += 1;
            // The wrapper's own options and, for `timeout`, its duration.
            while i < words.len() && (words[i].starts_with('-') || is_assignment(&words[i])) {
                steered = true;
                // `nice -n 5`, `env -u NAME`: an option with a value.
                let takes_value = matches!(words[i].as_str(), "-n" | "-u" | "-s" | "-k");
                i += if takes_value { 2 } else { 1 };
            }
            if w == "timeout" && i < words.len() {
                i += 1;
            }
        } else {
            break;
        }
    }
    let Some(first) = words.get(i) else {
        return Program {
            name: String::new(),
            args: &[],
            steered,
        };
    };
    if lists::SUBCOMMAND.contains(&first.as_str()) {
        // `git -C repo push`: the subcommand is the first non-option after
        // the program; an option's value may sit between them.
        let mut j = i + 1;
        while j < words.len() && words[j].starts_with('-') {
            steered = true;
            j += if matches!(words[j].as_str(), "-C" | "-c") {
                2
            } else {
                1
            };
        }
        if let Some(sub) = words.get(j) {
            return Program {
                name: format!("{first} {sub}"),
                args: &words[j + 1..],
                steered,
            };
        }
    }
    Program {
        name: first.clone(),
        args: &words[i + 1..],
        steered,
    }
}

fn is_assignment(w: &str) -> bool {
    w.split_once('=').is_some_and(|(name, _)| {
        !name.is_empty()
            && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            && !name.as_bytes()[0].is_ascii_digit()
    })
}

/// `ssh` with options and a host, and nothing to run there.
fn ssh_has_no_command(args: &[String]) -> bool {
    let mut rest = 0;
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if let Some(opt) = a.strip_prefix('-') {
            // Options that take a value, as `ssh(1)` lists them.
            let takes_value = opt.len() == 1 && "BbcDEeFIiJLlmOoPpQRSWw".contains(opt);
            i += if takes_value { 2 } else { 1 };
        } else {
            rest += 1;
            i += 1;
        }
    }
    rest <= 1
}

/// The argument, read as a path, is inside a pane and under no vetoed
/// folder. A glob counts from the folder before it; what cannot be
/// resolved (`$VAR`, `scheme://`) is not inside.
fn stays_inside(arg: &str, at: &Where<'_>) -> bool {
    // `{secre,}t` is two paths to bash and none to this check (`${HOME}`
    // is not a brace expansion).
    if arg
        .match_indices('{')
        .any(|(i, _)| i == 0 || arg.as_bytes()[i - 1] != b'$')
    {
        return false;
    }
    let Some(written) = expand_home(arg, at.home) else {
        return false;
    };
    let path = match written.find(['*', '?', '[']) {
        // `~/d*` matches `~/dsecret`: judge the folder it lists.
        Some(glob) => match written[..glob].rfind('/') {
            Some(0) => "/".to_owned(),
            Some(slash) => written[..slash].to_owned(),
            None => ".".to_owned(),
        },
        None => written,
    };
    crate::ai_chat::resolve_bytes(at.cwd, path.as_bytes())
        .is_some_and(|p| crate::ai_run::within(at.roots, at.denied, &p))
}

/// `~`, `~/x`, `$HOME/x`, `${HOME}/x` as an absolute path; `None` for any
/// other `$` and for `~user`.
fn expand_home(arg: &str, home: Option<&VPath>) -> Option<String> {
    let rest = ["~", "$HOME", "${HOME}"].iter().find_map(|h| {
        arg.strip_prefix(h)
            .filter(|r| r.is_empty() || r.starts_with('/'))
    });
    let written = match rest {
        Some(rest) => {
            let mut written = String::new();
            for s in home?.segments() {
                written.push('/');
                written.push_str(&String::from_utf8_lossy(s));
            }
            written.push_str(rest);
            written
        }
        None if arg.starts_with('~') => return None,
        None => arg.to_owned(),
    };
    (!written.contains('$')).then_some(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vp(s: &str) -> VPath {
        VPath::parse(s).expect("vpath")
    }

    struct Fixture {
        cwd: VPath,
        home: VPath,
        root: VPath,
        denied: Vec<VPath>,
    }

    fn fx() -> Fixture {
        Fixture {
            cwd: vp("file:///home/u/d"),
            home: vp("file:///home/u"),
            root: vp("file:///home/u/d"),
            denied: vec![vp("file:///home/u/d/secret")],
        }
    }

    fn line(f: &Fixture, line: &str) -> Vec<Judged> {
        let roots = [&f.root];
        judge_line(
            line,
            &Where {
                cwd: &f.cwd,
                home: Some(&f.home),
                roots: &roots,
                denied: &f.denied,
                sealed: true,
                out_mode: false,
            },
        )
    }

    fn classes(l: &str) -> Vec<Class> {
        line(&fx(), l).into_iter().map(|j| j.class).collect()
    }

    fn in_mode(l: &str, out_mode: bool) -> Vec<Class> {
        let f = fx();
        let roots = [&f.root];
        judge_line(
            l,
            &Where {
                cwd: &f.cwd,
                home: Some(&f.home),
                roots: &roots,
                denied: &f.denied,
                sealed: true,
                out_mode,
            },
        )
        .into_iter()
        .map(|j| j.class)
        .collect()
    }

    #[test]
    fn scratch_redirect_is_not_dangerous_only_in_out_mode() {
        assert_eq!(in_mode(r#"sort f > "$OUT/s""#, true), [Class::Content]);
        assert_eq!(in_mode(r#"sort f > "$OUT/s""#, false), [Class::Dangerous]);
        assert_eq!(
            in_mode("img2pdf a.png -o x > $OUT/log", true),
            [Class::Other]
        );
        // A metadata program that writes a file is not metadata: it asks.
        assert_eq!(in_mode("ls > $OUT/list", true), [Class::Other]);
        // The program itself named by `$OUT` stays dangerous.
        assert_eq!(in_mode("$OUT/x", true), [Class::Dangerous]);
    }

    #[test]
    fn a_line_names_the_file_it_runs() {
        let f = fx();
        let roots = [&f.root];
        let at = Where {
            cwd: &f.cwd,
            home: Some(&f.home),
            roots: &roots,
            denied: &f.denied,
            sealed: true,
            out_mode: true,
        };
        let runs = |l: &str| file_it_runs(&crate::ai_cmd::lex::split(l).expect("parses"), &at);
        assert_eq!(runs("sh x.sh"), Some(vp("file:///home/u/d/x.sh")));
        assert_eq!(runs("python3 -u y.py a"), Some(vp("file:///home/u/d/y.py")));
        assert_eq!(runs("python3 -O y.py"), Some(vp("file:///home/u/d/y.py")));
        assert_eq!(runs("bash -x x.sh"), Some(vp("file:///home/u/d/x.sh")));
        assert_eq!(runs(". ./z"), Some(vp("file:///home/u/d/z")));
        assert_eq!(
            runs("ls && bash sub/w.sh"),
            Some(vp("file:///home/u/d/sub/w.sh"))
        );
        assert_eq!(runs("python3 -c 'print(1)'"), None);
        assert_eq!(runs("sh -c 'ls'"), None);
        assert_eq!(runs("sh /etc/x"), None);
        assert_eq!(runs("cat x.sh"), None);
        // Security review: an option whose value would be taken for the
        // file, clustered inline flags, and a second script — nothing is
        // shown rather than a decoy.
        for l in [
            "bash -o errexit evil.sh",
            "bash --rcfile f evil.sh",
            "bash -ec 'rm x'",
            "perl -pe 's/a/b/' f",
            "node -r m evil.js",
            "sh ok.sh && sh evil.sh",
            // Final review: bash's `-O name`/`+O name` take a value, `+x`
            // is an option, and `sh -s` reads stdin, its "file" an argument.
            "bash -O globstar evil.sh",
            "bash +O globstar evil.sh",
            "bash +x evil.sh",
            "sh -s x.sh",
        ] {
            assert_eq!(runs(l), None, "{l}");
        }
    }

    fn one(l: &str) -> Judged {
        let mut all = line(&fx(), l);
        assert_eq!(all.len(), 1, "{l:?}");
        all.remove(0)
    }

    #[test]
    fn substitution_makes_it_dangerous() {
        for l in [
            "ls $(rm x)",
            "ls `rm x`",
            "diff <(a) b",
            "cat <<EOF",
            "echo 'open",
        ] {
            assert_eq!(
                line(&fx(), l),
                vec![Judged {
                    class: Class::Dangerous,
                    program: "?".to_owned(),
                    interactive: false
                }],
                "{l:?}"
            );
        }
        assert_eq!(classes("eval ls"), [Class::Dangerous]);
    }

    #[test]
    fn a_redirection_makes_any_program_dangerous() {
        assert_eq!(classes("ls > f"), [Class::Dangerous]);
        assert_eq!(classes("echo hi >> notes"), [Class::Dangerous]);
        assert_eq!(classes("ls 2>/dev/null"), [Class::Metadata]);
        assert_eq!(classes("ls 2>&1"), [Class::Metadata]);
        assert_eq!(classes("wc < f"), [Class::Other], "reading a file on stdin");
    }

    /// One row per list entry: a renamed or dropped entry fails here.
    #[test]
    fn one_row_per_list_entry() {
        for p in lists::DANGEROUS {
            assert_eq!(one(&format!("{p} x")).class, Class::Dangerous, "{p}");
        }
        for p in lists::DANGEROUS_PREFIXES {
            assert_eq!(one(&format!("{p}.ext4 x")).class, Class::Dangerous, "{p}");
        }
        for (p, flags) in lists::DANGEROUS_FLAGS {
            if flags.is_empty() {
                assert_eq!(one(&format!("{p} x")).class, Class::Dangerous, "{p}");
            }
            for flag in *flags {
                assert_eq!(
                    one(&format!("{p} {flag} x")).class,
                    Class::Dangerous,
                    "{p} {flag}"
                );
            }
        }
        for p in lists::KEYWORDS {
            assert_eq!(one(&format!("{p} x")).class, Class::Dangerous, "{p}");
        }
        for p in lists::METADATA {
            let l = if lists::NO_OPERANDS.contains(p) {
                (*p).to_owned()
            } else {
                format!("{p} .")
            };
            assert_eq!(one(&l).class, Class::Metadata, "{l}");
        }
        for p in lists::NO_OPERANDS {
            assert_eq!(one(&format!("{p} x")).class, Class::Other, "{p} x");
        }
    }

    #[test]
    fn one_row_per_allowed_option() {
        for (p, short, numeric, long) in lists::METADATA_FLAGS {
            assert!(lists::METADATA.contains(p), "{p}");
            for c in short.chars() {
                assert_eq!(one(&format!("{p} -{c}")).class, Class::Metadata, "{p} -{c}");
            }
            for c in numeric.chars() {
                assert_eq!(
                    one(&format!("{p} -{c} 1")).class,
                    Class::Metadata,
                    "{p} -{c}"
                );
                assert_eq!(
                    one(&format!("{p} -{c} x")).class,
                    Class::Other,
                    "{p} -{c} x"
                );
            }
            for l in *long {
                let l = if l.ends_with('=') {
                    format!("{l}1")
                } else {
                    (*l).to_owned()
                };
                assert_eq!(one(&format!("{p} {l}")).class, Class::Metadata, "{p} {l}");
            }
            assert_eq!(
                one(&format!("{p} --nope")).class,
                Class::Other,
                "{p} --nope"
            );
        }
        for p in lists::FIND_VALUED {
            if *p != "-newer" {
                assert_eq!(one(&format!("find . {p} 1")).class, Class::Metadata, "{p}");
            }
        }
        for p in lists::FIND_BARE {
            assert_eq!(one(&format!("find . '{p}'")).class, Class::Metadata, "{p}");
        }
        for p in lists::CONTENT {
            assert_eq!(one(&format!("{p} f")).class, Class::Content, "{p}");
        }
        for p in lists::INTERACTIVE {
            assert!(one(&format!("{p} f")).interactive, "{p}");
        }
        for p in lists::INTERACTIVE_BARE {
            assert!(one(p).interactive, "{p} alone");
            assert!(!one(&format!("{p} script")).interactive, "{p} script");
        }
        for p in lists::SUBCOMMAND {
            assert_eq!(
                one(&format!("{p} sub x")).program,
                format!("{p} sub"),
                "{p}"
            );
        }
        for p in lists::WRAPPERS {
            // `timeout` takes its duration before the program.
            let w = if *p == "timeout" { "timeout 5" } else { p };
            assert_eq!(one(&format!("{w} img2pdf x")).program, "img2pdf", "{p}");
        }
        for p in lists::SHELLS {
            assert_eq!(
                classes(&format!("echo x | {p}")),
                [Class::Metadata, Class::Dangerous],
                "{p} fed by a pipe"
            );
        }
        for p in lists::CLOBBERS {
            assert_eq!(one(&format!("{p} a b")).class, Class::Dangerous, "{p}");
            assert_eq!(one(&format!("{p} -n a b")).class, Class::Other, "{p} -n");
            assert_eq!(
                one(&format!("{p} --no-clobber a b")).class,
                Class::Other,
                "{p} --no-clobber"
            );
        }
    }

    #[test]
    fn metadata_outside_the_panes_is_other() {
        assert_eq!(classes("ls /etc"), [Class::Other]);
        assert_eq!(classes("du -sh .."), [Class::Other]);
        assert_eq!(classes("ls ~"), [Class::Other]);
        assert_eq!(classes("ls ~/d/sub"), [Class::Metadata]);
        assert_eq!(classes("ls /home/u/d/sub"), [Class::Metadata]);
    }

    #[test]
    fn metadata_under_a_denied_prefix_is_other() {
        assert_eq!(classes("ls secret"), [Class::Other]);
        assert_eq!(classes("ls secret/x"), [Class::Other]);
        assert_eq!(classes("du ./secret"), [Class::Other]);
    }

    #[test]
    fn a_glob_is_judged_by_its_literal_prefix() {
        assert_eq!(classes("ls ~/d/*.png"), [Class::Metadata]);
        assert_eq!(classes("ls -- *.png"), [Class::Metadata]);
        assert_eq!(classes("ls ./*.png"), [Class::Metadata]);
        assert_eq!(classes("ls ~/d*"), [Class::Other], "matches ~/dsecret too");
        assert_eq!(classes("ls /home/u/*/x"), [Class::Other]);
    }

    #[test]
    fn a_path_it_cannot_resolve_is_other() {
        assert_eq!(classes("ls $DIR"), [Class::Other]);
        assert_eq!(classes("ls $HOME/d"), [Class::Metadata]);
        assert_eq!(classes("ls ${HOME}/d"), [Class::Metadata]);
        assert_eq!(classes("ls sftp://host/x"), [Class::Other]);
    }

    #[test]
    fn wrappers_and_assignments_are_skipped() {
        let j = one("LANG=C nice -n 5 du -sh .");
        assert_eq!(j.program, "du");
        assert_eq!(j.class, Class::Dangerous, "steered: see the security tests");
        assert_eq!(one("timeout 10 rm x").class, Class::Dangerous);
        assert_eq!(one("env -i FOO=1 rm x").program, "rm");
    }

    #[test]
    fn subcommand_programs_take_two_words() {
        assert_eq!(one("git status").program, "git status");
        assert_eq!(one("git commit -m x").class, Class::Other);
        assert_eq!(one("git -C repo push --force").program, "git push");
    }

    #[test]
    fn curl_piped_to_a_shell_is_dangerous() {
        assert_eq!(classes("curl x | sh"), [Class::Other, Class::Dangerous]);
        assert_eq!(
            classes("wget -qO- x | bash -s"),
            [Class::Other, Class::Dangerous]
        );
        assert_eq!(
            classes("cat f | python3 script.py"),
            [Class::Content, Class::Content],
            "a script argument: it runs the script, not the input"
        );
    }

    #[test]
    fn interactive_lines_are_seen() {
        assert!(one("sudo apt install img2pdf").interactive);
        assert!(!one("sudo -n true").interactive);
        assert!(one("su").interactive);
        assert!(one("ssh host").interactive);
        assert!(!one("ssh host uptime").interactive);
        assert!(one("ssh -p 22 host").interactive);
        assert!(
            !line(&fx(), "echo x | python3")[1].interactive,
            "fed by a pipe"
        );
    }

    /// Security review B1: what runs is not always the word the lists see.
    #[test]
    fn a_wrapper_option_or_an_assignment_makes_it_dangerous() {
        for l in [
            "env -S'rm -rf .' ls",
            "exec -a ls rm -rf .",
            "GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0=core.fsmonitor git status",
            "LD_PRELOAD=/tmp/x.so ls",
            "PATH=. ls",
            "env FOO=1 ls",
            "nohup ls",
            "time -o f ls",
            "git -c core.fsmonitor=x status",
            "git -C repo status",
        ] {
            assert_eq!(one(l).class, Class::Dangerous, "{l:?}");
        }
        assert_eq!(one("nice ls").class, Class::Metadata);
        assert_eq!(one("timeout 5 ls").class, Class::Metadata);
    }

    #[test]
    fn git_branch_is_not_metadata() {
        assert_ne!(one("git branch -D main").class, Class::Metadata);
        assert_ne!(one("git branch").class, Class::Metadata);
    }

    /// Security review B3: options are an allowlist, per program.
    #[test]
    fn an_option_not_allowed_asks() {
        for l in [
            "wc --files0-from=/home/u/.aws/credentials",
            "du --files0-from=list",
            "file -f list",
            "date -f notes.txt",
            "date -s 2020-01-01",
            "tree -o notes.txt",
            "ls --hide=x",
            "du --max-depth=$HOME",
            "ls -L .",
            "find -L .",
            "find . -fprint f",
            "find . -newer /etc/shadow",
            "hostname newname",
        ] {
            assert_ne!(one(l).class, Class::Metadata, "{l:?}");
        }
        for l in [
            "ls -la",
            "ls -lh --group-directories-first .",
            "du -sh .",
            "du -h -d 1 .",
            "du -hd1 .",
            "du --max-depth=2 .",
            "tree -L 2",
            "find . -name '*.pdf' -type f",
            "find . -maxdepth 1 -newer ./a",
            "wc -l -- a b",
            "uname -a",
        ] {
            assert_eq!(one(l).class, Class::Metadata, "{l:?}");
        }
    }

    /// Security review M1: a path, combined flags, `+refspec`, launchers.
    #[test]
    fn always_cannot_reach_a_deleter() {
        for l in [
            "/bin/rm -rf .",
            "/usr/bin/sudo ls",
            "./rm x",
            "chmod -fR 700 .",
            "ln -sf a b",
            "sed -ni p f",
            "mv -n -f a b",
            "cp -rf a b",
            "git push origin +main",
            "setsid rm x",
            "flock f rm x",
            "busybox rm x",
            "systemd-run rm x",
            "ssh host rm -rf /",
        ] {
            assert_eq!(one(l).class, Class::Dangerous, "{l:?}");
        }
        assert_eq!(one("mv -n a b").class, Class::Other);
    }

    /// Security review M4: without a sandbox, a vetoed folder under a pane
    /// is one recursive listing away; nothing runs without asking.
    #[test]
    fn unsealed_with_a_veto_in_the_panes_nothing_is_metadata() {
        let f = fx();
        let roots = [&f.root];
        let at = |sealed| Where {
            cwd: &f.cwd,
            home: Some(&f.home),
            roots: &roots,
            denied: &f.denied,
            sealed,
            out_mode: false,
        };
        assert_eq!(judge_line("ls -R .", &at(true))[0].class, Class::Metadata);
        assert_eq!(judge_line("ls -R .", &at(false))[0].class, Class::Other);
        let elsewhere = [vp("file:///etc")];
        let at = Where {
            denied: &elsewhere,
            ..at(false)
        };
        assert_eq!(judge_line("ls -R .", &at)[0].class, Class::Metadata);
    }

    #[test]
    fn brace_expansion_is_not_a_path() {
        assert_eq!(classes("ls /home/u/d/{secre,}t"), [Class::Other]);
    }

    /// A program that runs another one, or a builtin that changes what or
    /// where later parts run, never rides on a grant (final review 3, 4).
    #[test]
    fn launchers_and_steering_builtins_are_dangerous() {
        for l in [
            "tmux new -d make",
            "screen -dm make",
            "at now",
            "batch",
            "run0 ls",
            "toybox rm x",
            "setpriv ls",
            "fakeroot make",
            "proot ls",
            "bwrap ls",
            "expect s.exp",
            "npx cowsay",
            "uvx ruff",
            "trap 'rm x' EXIT",
            "export X=1",
            "set -- rm x",
            "declare -x A=1",
            "typeset A",
            "alias ls=rm",
            "unset PATH",
            "cd ..",
            "pushd /",
            "popd",
        ] {
            assert_eq!(classes(l)[0], Class::Dangerous, "{l:?}");
        }
        assert_eq!(
            classes("cd ..; cd secret; ls -la")[0],
            Class::Dangerous,
            "a later part runs elsewhere than judged"
        );
    }

    #[test]
    fn a_program_not_named_literally_is_dangerous() {
        for l in ["$X a", "$@", "* x", "?s", "[l]s", "~x"] {
            assert_eq!(classes(l), [Class::Dangerous], "{l:?}");
        }
    }

    /// A job left running outlives the run, its cancel and its task.
    #[test]
    fn a_background_job_is_dangerous() {
        assert_eq!(classes("sleep 99999 &"), [Class::Dangerous]);
        assert_eq!(classes("ls & ls"), [Class::Dangerous, Class::Metadata]);
        assert_eq!(classes("ls && ls"), [Class::Metadata, Class::Metadata]);
    }

    /// `du *` with a file named `--files0-from=F` reads F (final review 9).
    #[test]
    fn a_glob_that_may_start_with_a_dash_needs_the_end_of_options() {
        assert_eq!(classes("du *"), [Class::Other]);
        assert_eq!(classes("wc -l ?x"), [Class::Other]);
        assert_eq!(classes("du -- *"), [Class::Metadata]);
        assert_eq!(classes("du ./*"), [Class::Metadata]);
        assert_eq!(classes("find *"), [Class::Other]);
        assert_eq!(classes("find ./* -name x"), [Class::Metadata]);
    }

    /// `git status` runs `core.fsmonitor`; `file` prints titles and
    /// comments a document carries (final review 2, 10).
    #[test]
    fn git_status_runs_code_and_file_prints_content() {
        assert_eq!(classes("git status"), [Class::Other]);
        assert_eq!(classes("file a.pdf"), [Class::Content]);
    }

    #[test]
    fn every_part_of_a_compound_line_is_judged() {
        assert_eq!(classes("ls; rm -rf ~"), [Class::Metadata, Class::Dangerous]);
        assert_eq!(
            classes("img2pdf a.png -o b.pdf && touch x"),
            [Class::Other, Class::Other]
        );
        assert_eq!(
            classes("ls && echo hi > f"),
            [Class::Metadata, Class::Dangerous]
        );
    }
}
