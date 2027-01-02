//! The assistant's skills (ADR 0199): recipe files the model follows. A
//! skill is DATA plus core tools — instructions and an allow-list of tools
//! the loop enforces — never a program.
//!
//! The format is Markdown with a `+++` TOML front matter (`name`, `title`,
//! `description`, `family`, `params`, `tools`, `content`). Built-ins are
//! embedded; the reader's live in `<config>/skills/*.md` and override a
//! built-in by `name`. A file that cannot be used is LISTED as broken with
//! its reason, never skipped: a skill that vanishes without a word reads as
//! "norte forgot it".

use std::path::Path;

use norte_proto::methods::{
    AI_SKILL_NAME_MAX, AiSkillContent, AiSkillInfo, AiSkillSource, AiSkillsResult,
};
use serde::Deserialize;

/// The tools a skill may list in this version. `read`, `classify` and
/// `extract` only in a skill with `content = "send"`, and the loop never
/// offers them without one.
pub const TOOLS_KNOWN: &[&str] = &[
    "list", "stat", "sizes", "log", "find", "read", "run", "classify", "extract", "export",
];

/// The tools that send file content to the model, so only a skill with
/// `content = "send"` may list them.
const TOOLS_SENDING: &[&str] = &["read", "classify", "extract"];

/// The largest skill file read; a bigger one is broken.
pub const SKILL_MAX_BYTES: u64 = 64 * 1024;

/// A usable skill.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skill {
    /// What `/name` types.
    pub name: String,
    /// The title.
    pub title: String,
    /// One line on what it does.
    pub description: String,
    /// `basic`, `documents`, …
    pub family: String,
    /// The tools the model may call while following it.
    pub tools: Vec<String>,
    /// Whether it may send file content.
    pub content: AiSkillContent,
    /// Where it comes from.
    pub source: AiSkillSource,
    /// Its parameters, with their defaults.
    pub params: Vec<SkillParam>,
    /// The instructions, every `{param}` replaced by its default.
    pub body: String,
    /// SHA-256 of the whole file, hex: what a consent is given to (ADR
    /// 0200), so an edited skill asks again.
    pub hash: String,
    /// Picked by the client, never offered to the reader nor to the model
    /// (ADR 0211).
    pub hidden: bool,
}

/// A skill's parameter.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkillParam {
    /// Its name, as `{name}` in the body.
    pub name: String,
    /// `folder`, `list`, `text`: what a future picker would ask for.
    #[serde(rename = "type", default)]
    pub kind: String,
    /// What it is when nobody says otherwise: a string or a list of them.
    #[serde(default)]
    pub default: ParamDefault,
}

/// A parameter's default.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Default)]
#[serde(untagged)]
pub enum ParamDefault {
    /// One value.
    One(String),
    /// Several, written comma-separated in the body.
    Many(Vec<String>),
    /// None given: the body keeps the empty string.
    #[default]
    #[serde(skip)]
    Empty,
}

/// Built-in and user skills, and the files that could not be used.
#[derive(Debug, Clone, Default)]
pub struct Catalogue {
    /// The usable skills, built-in first, by name within each source.
    pub skills: Vec<Skill>,
    /// `(file name, why)` of each user file that could not be used.
    pub broken: Vec<(String, String)>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Front {
    name: String,
    title: String,
    description: String,
    #[serde(default = "basic")]
    family: String,
    #[serde(default)]
    params: Vec<SkillParam>,
    tools: Vec<String>,
    #[serde(default = "none")]
    content: String,
    #[serde(default)]
    hidden: bool,
}

fn basic() -> String {
    "basic".to_owned()
}

fn none() -> String {
    "none".to_owned()
}

/// One skill file: `Err` says why it cannot be used.
///
/// # Errors
/// The reason, in English, for the broken entry.
pub fn parse(file: &str, bytes: &[u8], source: AiSkillSource) -> Result<Skill, String> {
    let text = std::str::from_utf8(bytes).map_err(|_| format!("{file}: not UTF-8 text"))?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let rest = text
        .strip_prefix("+++\n")
        .or_else(|| text.strip_prefix("+++\r\n"))
        .ok_or_else(|| format!("{file}: no `+++` front matter"))?;
    let end = rest
        .find("\n+++")
        .ok_or_else(|| format!("{file}: the front matter has no closing `+++`"))?;
    let (front, body) = (&rest[..end], &rest[end + 4..]);
    let body = body.trim_start_matches(['\r', '\n']);
    let front: Front = toml::from_str(front).map_err(|e| format!("{file}: {}", e.message()))?;
    let name_ok = !front.name.is_empty()
        && front.name.len() <= AI_SKILL_NAME_MAX
        && front
            .name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    if !name_ok {
        return Err(format!(
            "{file}: the name must be 1 to {AI_SKILL_NAME_MAX} of a-z, 0-9 and -"
        ));
    }
    // A skill the reader cannot see, and the one the router picks on its
    // own, are norte's (ADR 0211): never a file someone else put there.
    if source != AiSkillSource::Builtin
        && (front.hidden || front.name == norte_proto::methods::AI_HELP_SKILL)
    {
        return Err(format!(
            "{file}: `hidden` and the name {} are reserved for norte's own skill",
            norte_proto::methods::AI_HELP_SKILL
        ));
    }
    if let Some(t) = front
        .tools
        .iter()
        .find(|t| !TOOLS_KNOWN.contains(&t.as_str()))
    {
        return Err(format!("{file}: unknown tool: {t}"));
    }
    let content = match front.content.as_str() {
        "none" => AiSkillContent::None,
        "send" => AiSkillContent::Send,
        other => return Err(format!("{file}: content must be none or send, not {other}")),
    };
    if content == AiSkillContent::None
        && let Some(t) = front
            .tools
            .iter()
            .find(|t| TOOLS_SENDING.contains(&t.as_str()))
    {
        return Err(format!("{file}: the tool {t} needs content = \"send\""));
    }
    let mut body = body.to_owned();
    for p in &front.params {
        let value = match &p.default {
            ParamDefault::One(s) => s.clone(),
            ParamDefault::Many(v) => v.join(", "),
            ParamDefault::Empty => String::new(),
        };
        body = body.replace(&format!("{{{}}}", p.name), &value);
    }
    Ok(Skill {
        name: front.name,
        title: front.title,
        description: front.description,
        family: front.family,
        tools: front.tools,
        content,
        source,
        params: front.params,
        body,
        hash: sha256_hex(bytes),
        hidden: front.hidden,
    })
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::Digest as _;
    use std::fmt::Write as _;
    sha2::Sha256::digest(bytes)
        .iter()
        .fold(String::with_capacity(64), |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        })
}

/// The skills norte ships, by name.
///
/// # Panics
/// Never in a build whose tests passed: `the_builtins_all_parse` parses
/// every embedded file.
#[must_use]
pub fn builtins() -> Vec<Skill> {
    [
        ("classify.md", include_str!("../skills/classify.md")),
        ("count.md", include_str!("../skills/count.md")),
        ("export.md", include_str!("../skills/export.md")),
        (
            "extract-fields.md",
            include_str!("../skills/extract-fields.md"),
        ),
        ("find.md", include_str!("../skills/find.md")),
        ("largest.md", include_str!("../skills/largest.md")),
        ("norte-help.md", include_str!("../skills/norte-help.md")),
        ("read.md", include_str!("../skills/read.md")),
        ("summarise.md", include_str!("../skills/summarise.md")),
    ]
    .into_iter()
    .map(|(file, text)| {
        // Invariant: the embedded files are pinned by a test.
        #[expect(clippy::expect_used, reason = "embedded files, tested")]
        parse(file, text.as_bytes(), AiSkillSource::Builtin).expect("a built-in skill parses")
    })
    .collect()
}

/// The most user skill files read; the rest are listed as broken.
pub const SKILL_FILES_MAX: usize = 100;

/// A regular file's bytes, at most [`SKILL_MAX_BYTES`]. A FIFO would hang
/// the blocking thread and `/dev/zero` reports length 0, so the kind is
/// checked before opening and again on the open file, and the read is
/// capped whatever the length said.
fn read_capped(path: &Path) -> Result<Vec<u8>, String> {
    use std::io::Read as _;
    let not_regular = || "not a regular file".to_owned();
    if !std::fs::metadata(path)
        .map_err(|e| e.to_string())?
        .is_file()
    {
        return Err(not_regular());
    }
    let f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    if !f.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err(not_regular());
    }
    let mut bytes = Vec::new();
    f.take(SKILL_MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > SKILL_MAX_BYTES {
        return Err(format!("too big (over {SKILL_MAX_BYTES} bytes)"));
    }
    Ok(bytes)
}

/// The built-ins plus the reader's `<config_dir>/skills/*.md`. Synchronous
/// `std::fs` over the daemon's own config directory; async callers go
/// through `spawn_blocking` (hard rule 2).
#[must_use]
pub fn load(config_dir: &Path) -> Catalogue {
    let mut cat = Catalogue {
        skills: builtins(),
        broken: Vec::new(),
    };
    let Ok(dir) = std::fs::read_dir(config_dir.join("skills")) else {
        return cat;
    };
    let mut files: Vec<_> = dir
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "md"))
        .collect();
    files.sort();
    let mut users: Vec<(String, Skill)> = Vec::new();
    for path in files {
        // Display only: a broken entry names its file.
        let file = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let read = if users.len() + cat.broken.len() >= SKILL_FILES_MAX {
            Err(format!("{file}: over {SKILL_FILES_MAX} skill files"))
        } else {
            read_capped(&path).map_err(|why| format!("{file}: {why}"))
        };
        match read.and_then(|b| parse(&file, &b, AiSkillSource::User)) {
            Ok(skill) => {
                if let Some((first, _)) = users.iter().find(|(_, s)| s.name == skill.name) {
                    cat.broken
                        .push((file.clone(), format!("{file}: duplicate of {first}")));
                } else {
                    users.push((file, skill));
                }
            }
            Err(why) => cat.broken.push((file, why)),
        }
    }
    for (_, mut skill) in users {
        if let Some(i) = cat.skills.iter().position(|s| s.name == skill.name) {
            skill.source = AiSkillSource::Overrides;
            cat.skills[i] = skill;
        } else {
            cat.skills.push(skill);
        }
    }
    cat
}

impl Catalogue {
    /// The usable skill called `name`.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Skill> {
        self.skills.iter().find(|s| s.name == name)
    }

    /// Why `name` cannot be used, when a broken file claims it.
    #[must_use]
    pub fn broken_reason(&self, name: &str) -> Option<&str> {
        self.broken
            .iter()
            .find(|(file, _)| stem(file) == name)
            .map(|(_, why)| why.as_str())
    }

    /// As `ai.skills` answers it: the usable ones, then the broken ones by
    /// file name.
    #[must_use]
    pub fn to_wire(&self) -> AiSkillsResult {
        let usable = self.skills.iter().map(|s| AiSkillInfo {
            name: s.name.clone(),
            title: s.title.clone(),
            description: s.description.clone(),
            family: s.family.clone(),
            content: s.content,
            source: s.source,
            broken: None,
            hidden: s.hidden,
        });
        let broken = self.broken.iter().map(|(file, why)| AiSkillInfo {
            name: stem(file).to_owned(),
            title: file.clone(),
            description: String::new(),
            family: String::new(),
            content: AiSkillContent::None,
            source: AiSkillSource::User,
            broken: Some(why.clone()),
            hidden: false,
        });
        AiSkillsResult {
            skills: usable.chain(broken).collect(),
        }
    }
}

/// A file name without its `.md`: what a reader types after `/`.
fn stem(file: &str) -> &str {
    file.strip_suffix(".md").unwrap_or(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, tools: &str, body: &str) -> String {
        format!(
            "+++\nname = \"{name}\"\ntitle = \"T\"\ndescription = \"D\"\n\
             params = [{{ name = \"where\", type = \"folder\", default = \"here\" }},\
             {{ name = \"fields\", type = \"list\", default = [\"a\", \"b\"] }}]\n\
             tools = [{tools}]\n+++\n{body}\n"
        )
    }

    fn user_dir(files: &[(&str, &str)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::create_dir_all(dir.path().join("skills")).expect("mkdir");
        for (name, text) in files {
            std::fs::write(dir.path().join("skills").join(name), text).expect("write");
        }
        dir
    }

    #[test]
    fn a_skill_file_parses_and_substitutes_its_defaults() {
        let s = parse(
            "x.md",
            file("x", "\"find\"", "Find under {where}: {fields}.").as_bytes(),
            AiSkillSource::User,
        )
        .expect("parses");
        assert_eq!(s.name, "x");
        assert_eq!(s.family, "basic");
        assert_eq!(s.content, AiSkillContent::None);
        assert_eq!(s.tools, ["find"]);
        assert_eq!(s.body.trim(), "Find under here: a, b.");
    }

    #[test]
    fn a_bom_is_not_an_error() {
        let mut bytes = b"\xEF\xBB\xBF".to_vec();
        bytes.extend_from_slice(file("x", "\"list\"", "b").as_bytes());
        assert!(parse("x.md", &bytes, AiSkillSource::User).is_ok());
    }

    #[test]
    fn an_unknown_tool_is_a_broken_skill() {
        let e = parse(
            "x.md",
            file("x", "\"read\"", "b").as_bytes(),
            AiSkillSource::User,
        )
        .expect_err("broken");
        assert!(e.contains("read"), "{e}");
    }

    #[test]
    fn an_unknown_key_is_a_broken_skill() {
        let text = file("x", "\"list\"", "b").replacen("+++\n", "+++\nrun = \"rm\"\n", 1);
        assert!(parse("x.md", text.as_bytes(), AiSkillSource::User).is_err());
    }

    #[test]
    fn a_bad_name_is_a_broken_skill() {
        for name in ["Nóminas", "../x", "", "a b"] {
            let text = file(name, "\"list\"", "b");
            assert!(
                parse("x.md", text.as_bytes(), AiSkillSource::User).is_err(),
                "{name:?}"
            );
        }
        let long = "a".repeat(AI_SKILL_NAME_MAX + 1);
        assert!(
            parse(
                "x.md",
                file(&long, "\"list\"", "b").as_bytes(),
                AiSkillSource::User
            )
            .is_err()
        );
    }

    #[test]
    fn no_front_matter_is_a_broken_skill() {
        assert!(parse("x.md", b"just text", AiSkillSource::User).is_err());
        assert!(parse("x.md", b"+++\nname = \"x\"\n", AiSkillSource::User).is_err());
    }

    /// A consent is keyed on the file's hash: one byte edited is another
    /// skill (ADR 0200).
    #[test]
    fn the_hash_follows_every_byte_of_the_file() {
        let one = "+++\nname = \"x\"\ntitle = \"X\"\ndescription = \"d\"\ntools = [\"list\"]\n+++\nbody\n";
        let a = parse("x.md", one.as_bytes(), AiSkillSource::User).expect("parses");
        let b = parse("x.md", one.as_bytes(), AiSkillSource::User).expect("parses");
        let c = parse(
            "x.md",
            one.replace("body", "body!").as_bytes(),
            AiSkillSource::User,
        )
        .expect("parses");
        assert_eq!(a.hash, b.hash);
        assert_ne!(a.hash, c.hash);
        assert_eq!(a.hash.len(), 64, "sha256 in hex");
    }

    #[test]
    fn the_builtins_all_parse() {
        let b = builtins();
        let names: Vec<&str> = b.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "classify",
                "count",
                "export",
                "extract-fields",
                "find",
                "largest",
                "norte-help",
                "read",
                "summarise"
            ]
        );
        let hidden: Vec<&str> = b
            .iter()
            .filter(|s| s.hidden)
            .map(|s| s.name.as_str())
            .collect();
        assert_eq!(hidden, [norte_proto::methods::AI_HELP_SKILL]);
        // norte routes ANY question with the right words to it, and sticky
        // pages ride the next ones: it must not take away what the generic
        // run can do (ADR 0211).
        let help = b.iter().find(|s| s.hidden).expect("the help skill");
        for tool in ["run", "export"] {
            assert!(help.tools.iter().any(|t| t == tool), "{tool}");
        }
        for s in &b {
            let sends = s.tools.iter().any(|t| TOOLS_SENDING.contains(&t.as_str()));
            assert_eq!(s.content == AiSkillContent::Send, sends, "{}", s.name);
        }
        assert!(b.iter().all(|s| s.source == AiSkillSource::Builtin));
    }

    /// A skill that says it sends nothing cannot reach `read`: the consent
    /// card is what `content = "send"` buys.
    #[test]
    fn read_needs_a_send_skill() {
        let text = "+++\nname = \"x\"\ntitle = \"X\"\ndescription = \"d\"\nfamily = \"basic\"\ntools = [\"read\"]\ncontent = \"none\"\n+++\nbody\n";
        let e = parse("x.md", text.as_bytes(), AiSkillSource::User).expect_err("refused");
        assert!(e.contains("read"), "{e}");
    }

    /// `classify` and `extract` send each file to the model, as `read`
    /// does; `export` sends nothing.
    #[test]
    fn classify_and_extract_need_content_send() {
        let with = |tool: &str| {
            format!(
                "+++\nname = \"x\"\ntitle = \"X\"\ndescription = \"d\"\nfamily = \"basic\"\ntools = [\"{tool}\"]\ncontent = \"none\"\n+++\nbody\n"
            )
        };
        for tool in ["classify", "extract"] {
            let e = parse("x.md", with(tool).as_bytes(), AiSkillSource::User).expect_err("refused");
            assert!(e.contains(tool), "{e}");
        }
        parse("x.md", with("export").as_bytes(), AiSkillSource::User)
            .expect("export sends nothing");
    }

    #[test]
    fn a_user_skill_overrides_a_builtin_by_name() {
        let dir = user_dir(&[("count.md", &file("count", "\"list\"", "mine"))]);
        let c = load(dir.path());
        let count = c.get("count").expect("there");
        assert_eq!(count.source, AiSkillSource::Overrides);
        assert_eq!(count.body.trim(), "mine");
        assert_eq!(c.skills.iter().filter(|s| s.name == "count").count(), 1);
    }

    /// ADR 0211, review: `hidden` and the help skill's name belong to the
    /// built-in. A user file using either is broken, so a skill the reader
    /// cannot see is never theirs, and the router never sends "how do I…"
    /// to a file the reader wrote.
    #[test]
    fn hidden_and_the_help_name_are_the_builtins_own() {
        let hidden = "+++\nname = \"mine\"\ntitle = \"t\"\ndescription = \"d\"\n\
                      tools = [\"list\"]\nhidden = true\n+++\nbody\n";
        let dir = user_dir(&[
            ("mine.md", hidden),
            ("norte-help.md", &file("norte-help", "\"list\"", "mine")),
        ]);
        let c = load(dir.path());
        assert!(c.get("mine").is_none());
        let help = c.get(norte_proto::methods::AI_HELP_SKILL).expect("kept");
        assert_eq!(help.source, AiSkillSource::Builtin);
        assert_eq!(c.broken.len(), 2, "{:?}", c.broken);
    }

    #[test]
    fn two_user_files_with_one_name_are_both_reported() {
        let dir = user_dir(&[
            ("a.md", &file("mine", "\"list\"", "a")),
            ("b.md", &file("mine", "\"list\"", "b")),
        ]);
        let c = load(dir.path());
        assert_eq!(c.get("mine").expect("first wins").body.trim(), "a");
        assert_eq!(c.broken.len(), 1);
        assert!(c.broken[0].1.contains("duplicate"), "{:?}", c.broken);
    }

    #[test]
    fn a_broken_file_is_listed_not_skipped() {
        let dir = user_dir(&[("bad.md", "no front matter"), ("notes.txt", "ignored")]);
        let c = load(dir.path());
        let wire = c.to_wire();
        let bad: Vec<_> = wire.skills.iter().filter(|s| s.broken.is_some()).collect();
        assert_eq!(bad.len(), 1, "{wire:?}");
        assert_eq!(bad[0].name, "bad");
        assert_eq!(
            wire.skills.len(),
            builtins().len() + 1,
            "the built-ins and the broken one"
        );
    }

    #[test]
    fn a_broken_file_names_why_its_skill_cannot_be_used() {
        let dir = user_dir(&[("mine.md", &file("mine", "\"read\"", "b"))]);
        let c = load(dir.path());
        assert!(c.get("mine").is_none());
        assert!(c.broken_reason("mine").is_some_and(|w| w.contains("read")));
    }

    #[test]
    fn a_huge_file_is_broken() {
        let mut big = file("big", "\"list\"", "b");
        big.push_str(&"x".repeat(usize::try_from(SKILL_MAX_BYTES).expect("fits")));
        let dir = user_dir(&[("big.md", &big)]);
        let c = load(dir.path());
        assert!(c.get("big").is_none());
        assert!(c.broken_reason("big").is_some_and(|w| w.contains("big")));
    }

    /// A device behind a skill's name is refused before it is read:
    /// `/dev/zero` reports length 0 and would otherwise be read forever.
    #[cfg(unix)]
    #[test]
    fn a_skill_that_is_not_a_regular_file_is_broken_not_read() {
        let dir = tempfile::tempdir().expect("tempdir");
        let skills = dir.path().join("skills");
        std::fs::create_dir(&skills).expect("mkdir");
        std::os::unix::fs::symlink("/dev/zero", skills.join("zero.md")).expect("symlink");
        let c = load(dir.path());
        assert!(
            c.broken_reason("zero")
                .is_some_and(|w| w.contains("not a regular file")),
            "{:?}",
            c.broken
        );
    }

    #[test]
    fn no_skills_folder_is_only_the_builtins() {
        let dir = tempfile::tempdir().expect("tempdir");
        let c = load(dir.path());
        assert_eq!(c.skills.len(), builtins().len());
        assert!(c.broken.is_empty());
    }
}
