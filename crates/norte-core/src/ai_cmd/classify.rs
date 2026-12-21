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
    let (program, args) = program(&part.words);
    let has = |flag: &str| args.iter().any(|a| a == flag);
    let first = program.split(' ').next().unwrap_or_default();
    let interactive = !part.piped_in
        && (lists::INTERACTIVE.contains(&first)
            || (lists::INTERACTIVE_BARE.contains(&first) && args.is_empty())
            || (first == "sudo" && !has("-n") && !has("--non-interactive"))
            || first == "su"
            || (first == "ssh" && ssh_has_no_command(args)));
    let class = class(&program, args, part, at);
    Judged {
        class,
        program,
        interactive,
    }
}

fn class(program: &str, args: &[String], part: &Part, at: &Where<'_>) -> Class {
    let first = program.split(' ').next().unwrap_or_default();
    let dangerous_flag = lists::DANGEROUS_FLAGS.iter().any(|(p, flags)| {
        *p == program && (flags.is_empty() || args.iter().any(|a| flags.contains(&a.as_str())))
    });
    let clobbers =
        lists::CLOBBERS.contains(&first) && !args.iter().any(|a| a == "-n" || a == "--no-clobber");
    // A shell or interpreter with no script runs what the pipe feeds it.
    let runs_its_input =
        part.piped_in && lists::SHELLS.contains(&first) && args.iter().all(|a| a.starts_with('-'));
    if program.is_empty()
        || lists::KEYWORDS.contains(&first)
        || part.redirect == Some(Redirect::File)
        || lists::DANGEROUS.contains(&first)
        || lists::DANGEROUS_PREFIXES
            .iter()
            .any(|p| first == *p || first.starts_with(&format!("{p}.")))
        || dangerous_flag
        || clobbers
        || runs_its_input
    {
        return Class::Dangerous;
    }
    if lists::CONTENT.contains(&program) || lists::CONTENT.contains(&first) {
        return Class::Content;
    }
    let metadata = lists::METADATA.contains(&program)
        || (lists::METADATA.contains(&first) && !lists::SUBCOMMAND.contains(&first));
    if metadata
        && part.redirect != Some(Redirect::In)
        && args
            .iter()
            .filter(|a| !a.starts_with('-'))
            .all(|a| stays_inside(a, at))
    {
        return Class::Metadata;
    }
    Class::Other
}

/// The program (one word, or two for a subcommand program) and its
/// arguments, past `VAR=value` words and wrappers.
fn program(words: &[String]) -> (String, &[String]) {
    let mut i = 0;
    while i < words.len() {
        let w = words[i].as_str();
        if is_assignment(w) {
            i += 1;
        } else if lists::WRAPPERS.contains(&w) {
            i += 1;
            // The wrapper's own options and, for `timeout`, its duration.
            while i < words.len() && (words[i].starts_with('-') || is_assignment(&words[i])) {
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
        return (String::new(), &[]);
    };
    if lists::SUBCOMMAND.contains(&first.as_str()) {
        // `git -C repo push`: the subcommand is the first non-option after
        // the program; an option's value may sit between them.
        let mut j = i + 1;
        while j < words.len() && words[j].starts_with('-') {
            j += if matches!(words[j].as_str(), "-C" | "-c") {
                2
            } else {
                1
            };
        }
        if let Some(sub) = words.get(j) {
            return (format!("{first} {sub}"), &words[j + 1..]);
        }
    }
    (first.clone(), &words[i + 1..])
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
            },
        )
    }

    fn classes(l: &str) -> Vec<Class> {
        line(&fx(), l).into_iter().map(|j| j.class).collect()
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
            assert_eq!(one(&format!("{p} .")).class, Class::Metadata, "{p}");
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
        assert_eq!(classes("ls *.png"), [Class::Metadata]);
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
        assert_eq!(j.class, Class::Metadata);
        assert_eq!(one("timeout 10 rm x").class, Class::Dangerous);
        assert_eq!(one("env -i FOO=1 rm x").program, "rm");
    }

    #[test]
    fn subcommand_programs_take_two_words() {
        assert_eq!(one("git status").program, "git status");
        assert_eq!(one("git status").class, Class::Metadata);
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
