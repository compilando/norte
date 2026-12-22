//! A conservative split of one shell line into the commands it runs
//! (ADR 0201): on `&&`, `||`, `;`, `|`, `&`, with quotes and backslashes
//! understood. Whatever it does not understand — a substitution, a
//! here-doc, a subshell, an open quote — is [`Unparsed`], and the caller
//! treats the whole line as dangerous. It never guesses.

/// The line uses something this lexer does not follow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Unparsed;

/// Where a part's output or input is redirected, the worst one it has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Redirect {
    /// Only to `/dev/null`.
    DevNull,
    /// It reads a file on stdin (`< f`).
    In,
    /// Into the run's scratch: a target the shell expands from `$OUT`
    /// (`"$OUT/a"`, `${OUT}/a`), with no `..`, variable or glob after it.
    /// Above `In`: `< f > $OUT/a` must not hide the write in place mode.
    Scratch,
    /// It writes a file (`> f`, `>> f`, `&> f`, `2> f`).
    File,
}

/// One command of the line.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Part {
    /// Its words, quotes removed.
    pub words: Vec<String>,
    /// The worst redirection it has.
    pub redirect: Option<Redirect>,
    /// It reads the previous command's output (`a | b`).
    pub piped_in: bool,
    /// It runs in the background (`a &`): the shell does not wait for it.
    pub background: bool,
}

impl Part {
    fn redirect(&mut self, r: Redirect) {
        self.redirect = self.redirect.max(Some(r));
    }
}

/// What the next word is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Next {
    Word,
    OutTarget,
    InTarget,
}

struct Lexer {
    parts: Vec<Part>,
    part: Part,
    word: String,
    /// A word has started (`''` is a word, though empty).
    started: bool,
    /// The word began with a `$` the shell expands (not quoted with `'`
    /// nor escaped): only then is `$OUT` the scratch.
    expands: bool,
    next: Next,
}

/// `$OUT`, `${OUT}`, alone or followed by `/` and a plain path: no `..`,
/// no further expansion or glob.
fn is_scratch_target(word: &str) -> bool {
    let Some(rest) = word
        .strip_prefix("${OUT}")
        .or_else(|| word.strip_prefix("$OUT"))
    else {
        return false;
    };
    (rest.is_empty() || rest.starts_with('/'))
        && !rest.contains(['$', '*', '?', '[', '~', '{'])
        && !rest.split('/').any(|seg| seg == "..")
}

impl Lexer {
    fn flush(&mut self) {
        if !self.started {
            return;
        }
        let word = std::mem::take(&mut self.word);
        let expands = std::mem::take(&mut self.expands);
        self.started = false;
        match self.next {
            Next::Word => self.part.words.push(word),
            Next::OutTarget => self.part.redirect(if word == "/dev/null" {
                Redirect::DevNull
            } else if expands && is_scratch_target(&word) {
                Redirect::Scratch
            } else {
                Redirect::File
            }),
            Next::InTarget => self.part.redirect(Redirect::In),
        }
        self.next = Next::Word;
    }

    /// Ends the current part at an operator; `pipe` = the next one reads it.
    fn end_part(&mut self, pipe: bool) -> Result<(), Unparsed> {
        self.flush();
        if self.next != Next::Word || self.part.words.is_empty() {
            // `&& b`, `a | | b`, `> ;`: nothing to run, or a target missing.
            return Err(Unparsed);
        }
        self.parts.push(std::mem::take(&mut self.part));
        self.part.piped_in = pipe;
        Ok(())
    }

    /// A word that is only digits right before `>`/`<` is a descriptor.
    fn drop_descriptor(&mut self) {
        if self.started && !self.word.is_empty() && self.word.bytes().all(|b| b.is_ascii_digit()) {
            self.word.clear();
            self.started = false;
            self.expands = false;
        } else {
            self.flush();
        }
    }
}

/// After `>&` or `<&`: a descriptor (`1`, `-`, `2-`) that ends the word,
/// consumed. Anything else (`run.sh`, `1x`, a quote) names a file, and the
/// caller reads it as the target.
fn descriptor_follows(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> bool {
    if !chars
        .peek()
        .is_some_and(|c| c.is_ascii_digit() || *c == '-')
    {
        return false;
    }
    while chars
        .peek()
        .is_some_and(|c| c.is_ascii_digit() || *c == '-')
    {
        chars.next();
    }
    chars
        .peek()
        .is_none_or(|c| c.is_whitespace() || ";|&<>".contains(*c))
}

/// The commands `line` runs, in order.
///
/// # Errors
/// [`Unparsed`] for `$(…)`, backticks, `<(…)`, `>(…)`, here-docs and
/// here-strings, `(`/`)`, a newline, an open quote, a trailing backslash,
/// an operator with nothing on one side.
#[allow(clippy::too_many_lines)]
pub(crate) fn split(line: &str) -> Result<Vec<Part>, Unparsed> {
    let mut lx = Lexer {
        parts: Vec::new(),
        part: Part::default(),
        word: String::new(),
        started: false,
        expands: false,
        next: Next::Word,
    };
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\'' => {
                lx.started = true;
                loop {
                    match chars.next() {
                        Some('\'') => break,
                        Some(ch) => lx.word.push(ch),
                        None => return Err(Unparsed),
                    }
                }
            }
            '"' => {
                lx.started = true;
                loop {
                    match chars.next() {
                        Some('"') => break,
                        Some('\\') => match chars.next() {
                            Some(ch @ ('"' | '\\' | '$' | '`')) => lx.word.push(ch),
                            Some('\n') | None => return Err(Unparsed),
                            Some(ch) => {
                                lx.word.push('\\');
                                lx.word.push(ch);
                            }
                        },
                        Some('`') | None => return Err(Unparsed),
                        Some('$') if chars.peek() == Some(&'(') => return Err(Unparsed),
                        Some(ch) => {
                            // `"$"OUT` is a literal `$`: only a name after it
                            // expands.
                            if ch == '$'
                                && lx.word.is_empty()
                                && matches!(chars.peek(), Some('O' | '{'))
                            {
                                lx.expands = true;
                            }
                            lx.word.push(ch);
                        }
                    }
                }
            }
            '\\' => match chars.next() {
                Some('\n' | '\r') | None => return Err(Unparsed),
                Some(ch) => {
                    lx.started = true;
                    lx.word.push(ch);
                }
            },
            '`' | '(' | ')' | '\n' | '\r' => return Err(Unparsed),
            '$' if chars.peek() == Some(&'(') => return Err(Unparsed),
            '<' => {
                if matches!(chars.peek(), Some('(' | '<')) {
                    return Err(Unparsed);
                }
                lx.drop_descriptor();
                if chars.peek() == Some(&'&') {
                    chars.next();
                }
                // `<&3`: a descriptor, no file; `<&word` is a file.
                if !descriptor_follows(&mut chars) {
                    lx.next = Next::InTarget;
                }
            }
            '>' => {
                if chars.peek() == Some(&'(') {
                    return Err(Unparsed);
                }
                lx.drop_descriptor();
                if matches!(chars.peek(), Some('>' | '|')) {
                    chars.next();
                }
                let dup = chars.peek() == Some(&'&');
                if dup {
                    chars.next();
                }
                // `2>&1`, `>&2`: a descriptor, no file. `>&run.sh` is bash's
                // `&>run.sh`: a file, truncated.
                if !(dup && descriptor_follows(&mut chars)) {
                    lx.next = Next::OutTarget;
                }
            }
            '&' => match chars.peek() {
                Some('&') => {
                    chars.next();
                    lx.end_part(false)?;
                }
                Some('>') => {
                    // `&>f`, `&>>f`: both streams to a file.
                    chars.next();
                    lx.flush();
                    if chars.peek() == Some(&'>') {
                        chars.next();
                    }
                    lx.next = Next::OutTarget;
                }
                _ => {
                    lx.part.background = true;
                    lx.end_part(false)?;
                }
            },
            '|' => match chars.peek() {
                Some('|') => {
                    chars.next();
                    lx.end_part(false)?;
                }
                Some('&') => {
                    chars.next();
                    lx.end_part(true)?;
                }
                _ => lx.end_part(true)?,
            },
            ';' => lx.end_part(false)?,
            ' ' | '\t' => lx.flush(),
            // A comment: the shell runs nothing after it.
            '#' if !lx.started => break,
            _ => {
                if c == '$' && lx.word.is_empty() && matches!(chars.peek(), Some('O' | '{')) {
                    lx.expands = true;
                }
                lx.started = true;
                lx.word.push(c);
            }
        }
    }
    lx.flush();
    if lx.next != Next::Word {
        return Err(Unparsed);
    }
    if lx.part.words.is_empty() {
        // A trailing `;` or `&` ends the line cleanly; a trailing pipe or
        // `&&` does not, and an empty line is nothing to run.
        if lx.part.piped_in || lx.parts.is_empty() || line.trim_end().ends_with("&&") {
            return Err(Unparsed);
        }
    } else {
        lx.parts.push(lx.part);
    }
    Ok(lx.parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &str) -> Vec<Vec<String>> {
        split(line)
            .expect("parses")
            .into_iter()
            .map(|p| p.words)
            .collect()
    }

    #[test]
    fn quoted_operators_do_not_split() {
        assert_eq!(
            words(r#"echo 'a;b' "c|d" e\&f"#),
            vec![vec!["echo", "a;b", "c|d", "e&f"]]
        );
    }

    #[test]
    fn splits_on_every_list_operator() {
        assert_eq!(words("a && b || c ; d | e & f").len(), 6);
        assert_eq!(words("a |& b").len(), 2);
    }

    #[test]
    fn a_pipe_marks_the_reader() {
        let parts = split("curl x | sh").expect("parses");
        assert!(!parts[0].piped_in);
        assert!(parts[1].piped_in);
    }

    #[test]
    fn what_it_does_not_follow_is_unparsed() {
        for line in [
            "ls $(rm x)",
            "ls `rm x`",
            r#"echo "$(rm x)""#,
            "diff <(a) b",
            "tee >(rm x)",
            "cat <<EOF",
            "cat <<< x",
            "(cd x; rm y)",
            "echo 'open",
            "echo \"open",
            "ls \\",
            "ls\nrm x",
            "&& ls",
            "ls &&",
            "ls |",
            "ls >",
            "",
        ] {
            assert_eq!(split(line), Err(Unparsed), "{line:?}");
        }
    }

    #[test]
    fn out_redirect_is_scratch() {
        let r = |line: &str| split(line).expect("parses")[0].redirect;
        for scratch in [
            r#"x > "$OUT/a""#,
            "x >${OUT}/a",
            "x 2>$OUT/e",
            "x >> $OUT/sub/a.txt",
            "x &> $OUT/log",
        ] {
            assert_eq!(r(scratch), Some(Redirect::Scratch), "{scratch}");
        }
        for file in [
            "x > $OUTX/a",
            "x > $HOME/a",
            "x > '$OUT/a'",
            r"x > \$OUT/a",
            "x > $OUT/../a",
            "x > $OUT/$Y",
            "x > $OUT/*.txt",
            "x > a$OUT/b",
            r#"x > "$"OUT/a"#,
            r#"x > $"OUT"/a"#,
        ] {
            assert_eq!(r(file), Some(Redirect::File), "{file}");
        }
        // The worst redirection wins.
        assert_eq!(r("x > $OUT/a > b"), Some(Redirect::File));
    }

    #[test]
    fn redirections_are_seen_and_descriptors_are_not_files() {
        let r = |line: &str| split(line).expect("parses")[0].redirect;
        assert_eq!(r("ls > f"), Some(Redirect::File));
        assert_eq!(r("ls >>f"), Some(Redirect::File));
        assert_eq!(r("ls &> f"), Some(Redirect::File));
        assert_eq!(r("ls 2>/dev/null"), Some(Redirect::DevNull));
        assert_eq!(r("ls 2>&1"), None);
        assert_eq!(r("wc < f"), Some(Redirect::In));
        assert_eq!(r("ls 2>/dev/null > f"), Some(Redirect::File));
        assert_eq!(r("echo '>' x"), None);
        assert_eq!(split("ls 2>/dev/null").expect("parses")[0].words, ["ls"]);
        // bash reads `>&word` as `&>word` when the word is not a number.
        assert_eq!(r("echo x >&run.sh"), Some(Redirect::File));
        assert_eq!(r("echo x >&1run.sh"), Some(Redirect::File));
        assert_eq!(r("echo x >& run.sh"), Some(Redirect::File));
        assert_eq!(r("echo x >&2"), None);
        assert_eq!(r("echo x 2>&1-"), None);
        assert_eq!(r("wc <&f"), Some(Redirect::In));
        assert_eq!(r("wc <&3"), None);
    }

    #[test]
    fn a_comment_ends_the_line_and_a_trailing_separator_is_fine() {
        assert_eq!(words("ls # ; rm x"), vec![vec!["ls"]]);
        assert_eq!(words("ls;"), vec![vec!["ls"]]);
        assert_eq!(words("sleep 1 &"), vec![vec!["sleep", "1"]]);
        assert_eq!(words("echo a#b"), vec![vec!["echo", "a#b"]]);
    }
}
