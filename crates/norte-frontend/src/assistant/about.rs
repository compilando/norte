//! Questions about norte itself (ADR 0211): whether the reader's message is
//! one, decided here BEFORE the model is asked, and the built-in help pages
//! that answer it, rendered with the reader's own keys.

use norte_help::{Block, ChordResolver, Topic, render_span, rows_of};
use norte_i18n::Lang;
use norte_proto::methods::{AI_MAX_HELP_BYTES, AI_MAX_HELP_PAGES, AiHelpPage};

/// What the reader writes to ask about norte whatever the words.
const TOKEN: &str = "@norte";

/// Words that say "this is about the program", folded (no accents, lower
/// case). They only trigger: matching a topic on "key" would send every
/// question to the topic whose title says "key".
const TRIGGERS: &[&str] = &[
    // en
    "key",
    "keys",
    "keyboard",
    "shortcut",
    "shortcuts",
    "chord",
    "bind",
    "rebind",
    "command",
    "commands",
    "how",
    "menu",
    "setting",
    "settings",
    "option",
    "options",
    "configure",
    "norte",
    // es
    "tecla",
    "teclas",
    "teclado",
    "atajo",
    "atajos",
    "comando",
    "comandos",
    "como",
    "ajuste",
    "ajustes",
    "opcion",
    "opciones",
    "configurar",
    "configuracion",
];

/// Words too common to say which topic.
const STOP: &[&str] = &[
    "the", "what", "which", "does", "with", "this", "that", "for", "and", "are", "can", "you",
    "there", "here", "que", "los", "las", "del", "una", "por", "con", "para", "esto", "esta",
    "hay", "aqui", "cual", "puedo", "hago",
];

/// A topic needs at least this score to answer: one title word, or a
/// command's name.
const THRESHOLD: u32 = 2;

/// Whether a message is about norte, and the topics that answer it, best
/// first.
#[derive(Debug)]
pub(crate) enum Route {
    /// Not about norte: the generic assistant.
    None,
    /// Trigger words and topics that match them.
    Words(Vec<&'static Topic>),
    /// The reader wrote `@norte`.
    Forced(Vec<&'static Topic>),
}

/// Decides, before the model is asked, whether `text` is about norte: with
/// `@norte` always; otherwise only when a trigger word AND a built-in topic
/// of `lang` both match. `r` gives the command labels the topics are
/// matched on.
pub(crate) fn route(text: &str, lang: Lang, r: &impl ChordResolver) -> Route {
    let forced = token_at(text).is_some();
    let query = words(&without_mentions(text));
    let triggered = query.iter().any(|w| TRIGGERS.contains(&w.as_str()));
    let asked: Vec<&String> = query
        .iter()
        .filter(|w| !TRIGGERS.contains(&w.as_str()))
        .collect();
    let mut scored: Vec<(u32, &'static Topic)> = norte_help::topics(lang)
        .iter()
        .map(|t| (score(t, &asked, r), t))
        .filter(|(s, _)| *s >= THRESHOLD)
        .collect();
    // Ties go to the more focused topic: fewer commands.
    scored.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then(a.1.commands.len().cmp(&b.1.commands.len()))
    });
    let best: Vec<&'static Topic> = scored
        .into_iter()
        .take(AI_MAX_HELP_PAGES)
        .map(|(_, t)| t)
        .collect();
    if forced {
        if best.is_empty() {
            return Route::Forced(norte_help::topic(lang, "index").into_iter().collect());
        }
        Route::Forced(best)
    } else if triggered && !best.is_empty() {
        Route::Words(best)
    } else {
        Route::None
    }
}

/// `text` without the `@norte` token (and the space after it).
pub(crate) fn strip_norte(text: &str) -> String {
    match token_at(text) {
        Some(at) => {
            let after = text[at + TOKEN.len()..].trim_start();
            format!("{}{after}", &text[..at]).trim().to_owned()
        }
        None => text.to_owned(),
    }
}

/// Where `@norte` stands as a mention word of its own, as
/// [`super::mentions::reads_as_norte`] says: not `@norte/notas.txt` nor
/// `@norte.txt`, which name files.
fn token_at(text: &str) -> Option<usize> {
    text.match_indices(TOKEN).map(|(i, _)| i).find(|&i| {
        let before = text[..i].chars().next_back();
        let word = &text[i + 1..];
        let word = &word[..word.find(char::is_whitespace).unwrap_or(word.len())];
        before.is_none_or(char::is_whitespace) && super::mentions::reads_as_norte(word)
    })
}

/// `text` without its mention words: what `@settings.json` names is a
/// file, not a question about the settings.
fn without_mentions(text: &str) -> String {
    text.split_whitespace()
        .filter(|w| !w.starts_with('@'))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Lower case, no accents, letters and digits only.
fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            c if c.is_alphanumeric() => c,
            _ => ' ',
        })
        .collect()
}

/// The words that can say which topic: folded, three letters or more, no
/// stop words.
fn words(text: &str) -> Vec<String> {
    fold(text)
        .split_whitespace()
        .filter(|w| w.chars().count() >= 3 && !STOP.contains(w))
        .map(str::to_owned)
        .collect()
}

/// The same word, give or take an ending: "open" and "opens".
fn same(a: &str, b: &str) -> bool {
    a == b || (a.len().min(b.len()) >= 4 && (a.starts_with(b) || b.starts_with(a)))
}

/// How well `t` answers the reader's words: a title word 3, a command's
/// name 2, a tag or a word of a command's label 1.
fn score(t: &Topic, asked: &[&String], r: &impl ChordResolver) -> u32 {
    let title = words(&t.title);
    let tags: Vec<String> = t.tags.iter().map(|s| fold(s)).collect();
    let names: Vec<String> = t
        .commands
        .iter()
        .flat_map(|c| {
            fold(c)
                .split_whitespace()
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
        .collect();
    let labels: Vec<String> = t.commands.iter().flat_map(|c| words(&r.label(c))).collect();
    let hit = |list: &[String], w: &str| list.iter().any(|x| same(x, w));
    asked
        .iter()
        .map(|w| {
            let mut s = 0;
            if hit(&title, w) {
                s += 3;
            }
            if hit(&names, w) {
                s += 2;
            }
            if hit(&tags, w) || hit(&labels, w) {
                s += 1;
            }
            s
        })
        .sum()
}

/// The pages for `topics`, best first, within [`AI_MAX_HELP_PAGES`] and
/// [`AI_MAX_HELP_BYTES`] (titles included, as the daemon counts): a page
/// that does not fit is left out whole; a first page alone over the cap is
/// cut at a line.
pub(crate) fn pages(topics: &[&Topic], r: &impl ChordResolver) -> Vec<AiHelpPage> {
    let mut out: Vec<AiHelpPage> = Vec::new();
    let mut used = 0;
    for t in topics {
        if out.len() == AI_MAX_HELP_PAGES {
            break;
        }
        let title = t.title.clone();
        let mut text = page_text(t, r);
        if out.is_empty() && title.len() + text.len() > AI_MAX_HELP_BYTES {
            text = cut_at_line(&text, AI_MAX_HELP_BYTES.saturating_sub(title.len()));
        }
        let size = title.len() + text.len();
        if used + size > AI_MAX_HELP_BYTES {
            continue;
        }
        used += size;
        out.push(AiHelpPage {
            topic: t.id.as_str().to_owned(),
            title,
            text,
        });
    }
    out
}

/// The longest run of whole lines of `text` within `max` bytes.
fn cut_at_line(text: &str, max: usize) -> String {
    let mut out = String::new();
    for line in text.lines() {
        if out.len() + line.len() + 1 > max {
            break;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// A topic as plain text, as F1 shows it: its blocks, then its commands as
/// `chord — label` with the reader's chords (`—` when nothing is bound).
fn page_text(t: &Topic, r: &impl ChordResolver) -> String {
    let spans = |s: &[norte_help::Span]| s.iter().map(|s| render_span(s, r)).collect::<String>();
    let mut lines: Vec<String> = Vec::new();
    for block in &t.blocks {
        match block {
            Block::Heading { text, .. } | Block::Code { text, .. } => lines.push(text.clone()),
            Block::Paragraph(s) | Block::Callout { spans: s, .. } => lines.push(spans(s)),
            Block::Bullets(items) => {
                lines.extend(items.iter().map(|s| format!("- {}", spans(s))));
            }
            Block::Table { header, rows } => {
                lines.push(header.join(" | "));
                lines.extend(rows.iter().map(|row| row.join(" | ")));
            }
        }
    }
    let rows = rows_of(t, r);
    if !rows.is_empty() {
        lines.push(String::new());
        lines.extend(
            rows.into_iter()
                .map(|row| format!("{} — {}", row.chord.as_deref().unwrap_or("—"), row.label)),
        );
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::help_chords::Chords;
    use crate::keymap::{CATALOGUE, Effective, Screen, parse_keymap, presets};
    use norte_i18n::Lang;
    use norte_proto::methods::{AI_MAX_HELP_BYTES, AI_MAX_HELP_PAGES};

    fn chords_from(src: &str, lang: Lang) -> Chords {
        let kf = parse_keymap(src).expect("parses");
        let known: Vec<&str> = CATALOGUE.iter().map(|d| d.name).collect();
        let eff = |s| Effective::build_for(&kf, &[], &known, s).expect("builds");
        Chords::new(
            &eff(Screen::Browse),
            &eff(Screen::Viewer),
            &eff(Screen::Dialog),
            lang,
        )
    }

    fn default_chords(lang: Lang) -> Chords {
        chords_from(presets::source("orthodox").expect("preset"), lang)
    }

    fn ids(route: &Route) -> Vec<&str> {
        match route {
            Route::None => Vec::new(),
            Route::Words(t) | Route::Forced(t) => t.iter().map(|t| t.id.as_str()).collect(),
        }
    }

    /// The terminal lives in two topics (the shell you drop to, the
    /// terminal panel): both answer, so the shell one must be among them.
    #[test]
    fn a_question_about_a_key_routes_to_its_topic() {
        let es = default_chords(Lang::Es);
        let r = route("¿qué tecla abre la terminal?", Lang::Es, &es);
        assert!(matches!(r, Route::Words(_)), "{:?}", ids(&r));
        assert!(ids(&r).contains(&"shell"), "{:?}", ids(&r));
        let en = default_chords(Lang::En);
        let r = route("what key opens the terminal?", Lang::En, &en);
        assert!(matches!(r, Route::Words(_)), "{:?}", ids(&r));
        assert!(ids(&r).contains(&"shell"), "{:?}", ids(&r));
        let r = route("how do I copy to the other pane?", Lang::En, &en);
        assert!(ids(&r).contains(&"copying"), "{:?}", ids(&r));
    }

    #[test]
    fn a_file_task_without_a_trigger_does_not_route() {
        let es = default_chords(Lang::Es);
        assert!(matches!(
            route("copia los pdf a la otra carpeta", Lang::Es, &es),
            Route::None
        ));
        let en = default_chords(Lang::En);
        assert!(matches!(
            route("find the biggest files here", Lang::En, &en),
            Route::None
        ));
        assert!(
            matches!(route("how many pdf are here?", Lang::En, &en), Route::None),
            "a trigger word alone is not enough"
        );
    }

    #[test]
    fn at_norte_forces_and_alone_gives_the_index() {
        let es = default_chords(Lang::Es);
        assert!(matches!(
            route("@norte temas", Lang::Es, &es),
            Route::Forced(_)
        ));
        let r = route("@norte", Lang::Es, &es);
        assert!(matches!(r, Route::Forced(_)));
        assert_eq!(ids(&r), ["index"]);
        assert!(
            matches!(route("mira @norte/notas.txt", Lang::Es, &es), Route::None),
            "a path is not the token"
        );
        assert_eq!(strip_norte("@norte ¿cómo copio?"), "¿cómo copio?");
        assert_eq!(strip_norte("y esto @norte"), "y esto");
        assert_eq!(
            strip_norte("mira @norte/notas.txt"),
            "mira @norte/notas.txt"
        );
    }

    /// A file whose name starts with `norte` is a file: the token is the
    /// whole mention word, with at most sentence punctuation after it.
    #[test]
    fn a_file_named_norte_something_is_not_the_token() {
        let en = default_chords(Lang::En);
        for file in [
            "summarise @norte.txt",
            "open @norte-plan.md",
            "read @norte_v2",
            "read @norte\\ notes.txt",
        ] {
            assert!(matches!(route(file, Lang::En, &en), Route::None), "{file}");
            assert_eq!(strip_norte(file), file);
        }
        for token in ["@norte?", "what is this, @norte.", "¿y esto @norte?"] {
            assert!(
                matches!(route(token, Lang::En, &en), Route::Forced(_)),
                "{token}"
            );
        }
        assert_eq!(strip_norte("¿y esto @norte?"), "¿y esto ?");
    }

    /// What a mention names is not a question about norte: "copy
    /// @settings.json" names a file, not the settings.
    #[test]
    fn mentions_do_not_count_as_words() {
        let en = default_chords(Lang::En);
        let r = route("copy @settings.json to @2", Lang::En, &en);
        assert!(matches!(r, Route::None), "{:?}", ids(&r));
    }

    #[test]
    fn pages_carry_the_readers_own_chord() {
        let src = "[pane]\nkeymap = [{ on = [\"ctrl+k\"], run = \"pane.copy\" }]\n";
        let mine = chords_from(src, Lang::En);
        let chord = norte_help::ChordResolver::chord(&mine, "pane.copy").expect("bound");
        let copying = norte_help::topic(Lang::En, "copying").expect("topic");
        let p = pages(&[copying], &mine);
        assert!(p[0].text.contains(&format!("{chord} — ")), "{}", p[0].text);
        assert!(!p[0].text.contains("F5 — "), "{}", p[0].text);
        assert_eq!(p[0].topic, "copying");
        assert_eq!(p[0].title, copying.title);
    }

    #[test]
    fn pages_respect_the_caps() {
        let all: Vec<_> = norte_help::topics(Lang::En).iter().collect();
        let p = pages(&all, &default_chords(Lang::En));
        assert!(!p.is_empty() && p.len() <= AI_MAX_HELP_PAGES);
        // As the daemon counts: titles too.
        let bytes: usize = p.iter().map(|p| p.title.len() + p.text.len()).sum();
        assert!(bytes <= AI_MAX_HELP_BYTES, "{bytes}");
        assert_eq!(p[0].topic, all[0].id.as_str(), "the best one is kept first");
    }
}
