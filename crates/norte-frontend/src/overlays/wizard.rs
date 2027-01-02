//! The first-run welcome (spec 2027-01-01, ADR 0209): a full screen with the
//! steps on the left and a live preview on the right, in the terminal and
//! the window alike. Pure: which step, what it shows, what was chosen. Each
//! frontend paints it and writes the choices through its own settings path.
//!
//! Steps: Welcome → Language → Look → Panels → Keys → Assistant → Privacy →
//! Done. Language only when the frontend offers it (a pinned `--lang` hides
//! it). Esc on the first step writes nothing but the current theme, so the
//! file exists and the welcome is not asked again; Esc later writes every
//! choice made so far.

use norte_i18n::{Lang, t_in};
use norte_proto::methods::{AiProviderSpec, AiProviderTestResult};

use crate::ai_settings::{Preset, ProviderDialog, TestState};

/// The layout presets offered, in order (`crate::layout::presets`).
pub const LAYOUTS: [&str; 5] = ["simple", "orthodox", "krusader", "explorer", "full"];

/// The steps, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// What norte is; start or skip.
    Welcome,
    /// Which language: early, so everything after it is read in it.
    Language,
    /// Theme and icons.
    Look,
    /// Which layout preset.
    Panels,
    /// Which key preset.
    Keys,
    /// The AI assistant's provider and key, or not now.
    Assistant,
    /// Whether to check for new releases (ADR 0183).
    Privacy,
    /// The summary; start, or the tour.
    Done,
}

impl Step {
    /// In order: an index into it is what a renderer sends back.
    pub const ALL: [Self; 8] = [
        Self::Welcome,
        Self::Language,
        Self::Look,
        Self::Panels,
        Self::Keys,
        Self::Assistant,
        Self::Privacy,
        Self::Done,
    ];

    fn name_key(self) -> &'static str {
        match self {
            Self::Welcome => "wizard-step-welcome",
            Self::Language => "wizard-step-language",
            Self::Look => "wizard-step-look",
            Self::Panels => "wizard-step-panels",
            Self::Keys => "wizard-step-keys",
            Self::Assistant => "wizard-step-assistant",
            Self::Privacy => "wizard-step-privacy",
            Self::Done => "wizard-step-done",
        }
    }

    fn lead_key(self) -> &'static str {
        match self {
            Self::Welcome => "wizard-lead-welcome",
            Self::Language => "wizard-lead-language",
            Self::Look => "wizard-lead-look",
            Self::Panels => "wizard-lead-panels",
            Self::Keys => "wizard-lead-keys",
            Self::Assistant => "wizard-lead-assistant",
            Self::Privacy => "wizard-lead-privacy",
            Self::Done => "wizard-lead-done",
        }
    }
}

/// Where a step sits against the current one, for the step list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepState {
    /// Behind: answered, and a click goes back to it.
    Done,
    /// The one shown.
    Current,
    /// Ahead.
    Pending,
}

/// A button under the step's content.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    /// The previous step.
    Back,
    /// Confirm and go on.
    Next,
    /// Leave with the defaults (first step only).
    Skip,
    /// Ask the provider whether the key works (Assistant, with a provider).
    Test,
    /// Finish and start using norte (last step).
    Start,
    /// Finish, then the tour (last step, ADR 0210).
    Tour,
}

impl Button {
    /// Its label, in `lang`.
    #[must_use]
    pub fn label(self, lang: Lang) -> String {
        t_in(
            lang,
            match self {
                Self::Back => "wizard-button-back",
                Self::Next => "wizard-button-next",
                Self::Skip => "wizard-button-skip",
                Self::Test => "wizard-button-test",
                Self::Start => "wizard-button-start",
                Self::Tour => "wizard-button-tour",
            },
        )
    }

    /// Its wire name, for a renderer that sends it back.
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::Back => "back",
            Self::Next => "next",
            Self::Skip => "skip",
            Self::Test => "test",
            Self::Start => "start",
            Self::Tour => "tour",
        }
    }

    /// The button a wire name names.
    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        [
            Self::Back,
            Self::Next,
            Self::Skip,
            Self::Test,
            Self::Start,
            Self::Tour,
        ]
        .into_iter()
        .find(|b| b.id() == id)
    }
}

/// Which part of the step the keys act on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    /// The list of rows.
    Rows,
    /// The assistant's key field: characters go into it.
    Field,
    /// One of the buttons, by index in [`Body::buttons`].
    Button(usize),
}

/// One row of the step's list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BodyRow {
    /// What it is.
    pub label: String,
    /// A line about it (a preset's style, a layout's panels); may be empty.
    pub detail: String,
    /// Keys step: what the preset does with a few everyday keys, as
    /// `(what, chord)`. Empty elsewhere.
    pub keys: Vec<(String, String)>,
}

/// A two-way choice beside the rows (Look: icons or ASCII).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Toggle {
    /// What it chooses.
    pub label: String,
    /// The two options.
    pub options: [String; 2],
    /// Which one is on.
    pub on: usize,
}

/// A text field (Assistant: the key). Never carries what was typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    /// What to type.
    pub label: String,
    /// What was typed, masked.
    pub masked: String,
    /// Whether keys go into it.
    pub focused: bool,
}

/// What the step shows, already translated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Body {
    /// The step's name.
    pub heading: String,
    /// One or two sentences about it.
    pub lead: String,
    /// The rows to choose from (or the summary, on Done).
    pub rows: Vec<BodyRow>,
    /// The row under the cursor.
    pub cursor: usize,
    /// Whether the keys are on the rows.
    pub rows_focused: bool,
    /// Look's icons choice.
    pub toggle: Option<Toggle>,
    /// Assistant's key field.
    pub field: Option<Field>,
    /// A line of state: a test running, passed or failed, or why Next
    /// cannot go on. Empty when there is nothing to say.
    pub status: String,
    /// The buttons, in order.
    pub buttons: Vec<Button>,
    /// The focused button, if the keys are on one.
    pub focused_button: Option<usize>,
    /// The keys line.
    pub hint: String,
}

/// What the preview should look like now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewSpec {
    /// The layout preset's name.
    pub layout: String,
    /// The theme's name.
    pub theme: String,
    /// Icons (`true`) or ASCII badges.
    pub icons: bool,
}

/// What was chosen. `None` = the reader did not get to that step.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Choices {
    /// The language's tag.
    pub lang: Option<String>,
    /// The key preset.
    pub preset: Option<String>,
    /// The theme.
    pub theme: Option<String>,
    /// The layout preset; `None` also for "keep my current panels".
    pub layout: Option<String>,
    /// `Some(true)` = icons; `Some(false)` = ASCII badges.
    pub icons: Option<bool>,
    /// `Some(true)` = check for new releases once a day.
    pub updates: Option<bool>,
    /// The provider to save (its key inside, never displayed): the frontend
    /// turns it into a `SavePlan` against the real AI status.
    pub ai: Option<ProviderDialog>,
    /// "Show me around": the tour opens once this is written.
    pub tour: bool,
}

/// What a key or a click asks the frontend to do.
///
/// Its `Debug` is by hand: [`Outcome::Test`] carries the typed key.
#[derive(Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Nothing beyond repainting.
    Continue,
    /// The language was chosen: write `[ui] lang` NOW, so what follows is
    /// read in it (ADR 0188). The welcome goes on.
    Language(String),
    /// Run `ai.provider_test` with this and feed the answer to
    /// [`Wizard::apply_test`].
    Test(AiProviderSpec, Option<String>),
    /// Finished, or left after the first step: write these.
    Done(Choices),
    /// Left on the first step: write only this theme, so the file exists.
    Dismissed {
        /// The theme it was opened with.
        keep_theme: String,
    },
}

impl std::fmt::Debug for Outcome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Continue => f.write_str("Continue"),
            Self::Language(l) => f.debug_tuple("Language").field(l).finish(),
            Self::Test(spec, key) => f
                .debug_tuple("Test")
                .field(spec)
                .field(&key.as_ref().map(|_| "<redacted>"))
                .finish(),
            Self::Done(c) => f.debug_tuple("Done").field(c).finish(),
            Self::Dismissed { keep_theme } => f
                .debug_struct("Dismissed")
                .field("keep_theme", keep_theme)
                .finish(),
        }
    }
}

/// What a frontend knows when it opens the welcome.
#[derive(Debug, Clone, Default)]
pub struct WizardInit {
    /// The key presets there are.
    pub presets: Vec<String>,
    /// The themes there are.
    pub themes: Vec<String>,
    /// The languages to offer; empty hides the step.
    pub languages: Vec<Lang>,
    /// The language in use.
    pub current_lang: Option<Lang>,
    /// The key preset in use.
    pub current_preset: String,
    /// The theme in use.
    pub current_theme: String,
    /// `[ui] layout`, if set. A value that is not one of [`LAYOUTS`] (or a
    /// saved tree, passed as any non-preset name) adds "keep my panels".
    pub current_layout: Option<String>,
    /// The live tree is no longer the named preset's (split, a panel
    /// added): Panels then also offers "keep my panels", and starts there.
    pub layout_customised: bool,
    /// Whether icons are shown now.
    pub icons: bool,
}

/// The assistant step's state: the provider list, or one provider's form.
#[derive(Debug, Clone)]
struct Assistant {
    dialog: Option<ProviderDialog>,
    /// Fluent id of why Next did not go on.
    error: Option<&'static str>,
}

/// The welcome.
#[derive(Debug, Clone)]
pub struct Wizard {
    step: Step,
    languages: Vec<Lang>,
    presets: Vec<String>,
    themes: Vec<String>,
    /// Whether Panels starts with "keep my current panels".
    keep_row: bool,
    /// Per-step cursor, by `Step::ALL` index.
    cursor: [usize; 8],
    icons_on: usize,
    focus: Focus,
    assistant: Assistant,
    choices: Choices,
    current_theme: String,
    current_layout: String,
    /// The Panels row the step opened on: confirming it changes nothing.
    panels_start: usize,
    /// The Keys row of the preset in use.
    keys_start: usize,
}

fn idx(step: Step) -> usize {
    Step::ALL.iter().position(|s| *s == step).unwrap_or(0)
}

impl Wizard {
    /// With what the frontend knows. Every cursor starts on what is in use,
    /// so Enter without reading keeps everything as it was.
    #[must_use]
    pub fn new(init: WizardInit) -> Self {
        let mut cursor = [0; 8];
        cursor[idx(Step::Language)] = init
            .current_lang
            .and_then(|c| init.languages.iter().position(|l| *l == c))
            .unwrap_or(0);
        cursor[idx(Step::Look)] = init
            .themes
            .iter()
            .position(|t| *t == init.current_theme)
            .unwrap_or(0);
        cursor[idx(Step::Keys)] = init
            .presets
            .iter()
            .position(|p| *p == init.current_preset)
            .unwrap_or(0);
        let keep_row = init.layout_customised
            || init
                .current_layout
                .as_deref()
                .is_some_and(|l| !LAYOUTS.contains(&l));
        cursor[idx(Step::Panels)] = match init.current_layout.as_deref() {
            _ if keep_row => 0,
            Some(l) => LAYOUTS.iter().position(|x| *x == l).unwrap_or(1),
            // No `[ui] layout`: the built-in default is the orthodox pair.
            None => 1,
        };
        let current_layout = init
            .current_layout
            .filter(|l| LAYOUTS.contains(&l.as_str()))
            .unwrap_or_else(|| "orthodox".to_owned());
        Self {
            step: Step::Welcome,
            languages: init.languages,
            presets: init.presets,
            themes: init.themes,
            keep_row,
            cursor,
            icons_on: usize::from(!init.icons),
            focus: Focus::Rows,
            assistant: Assistant {
                dialog: None,
                error: None,
            },
            choices: Choices::default(),
            current_theme: init.current_theme,
            current_layout,
            panels_start: cursor[idx(Step::Panels)],
            keys_start: cursor[idx(Step::Keys)],
        }
    }

    fn steps_shown(&self) -> Vec<Step> {
        Step::ALL
            .into_iter()
            .filter(|s| *s != Step::Language || !self.languages.is_empty())
            .collect()
    }

    /// The current step.
    #[must_use]
    pub fn step(&self) -> Step {
        self.step
    }

    /// Where the keys are.
    #[must_use]
    pub fn focus(&self) -> Focus {
        self.focus
    }

    /// The step list: each step's name and where it sits.
    #[must_use]
    pub fn steps(&self, lang: Lang) -> Vec<(Step, String, StepState)> {
        let shown = self.steps_shown();
        let here = shown.iter().position(|s| *s == self.step).unwrap_or(0);
        shown
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let state = match i.cmp(&here) {
                    std::cmp::Ordering::Less => StepState::Done,
                    std::cmp::Ordering::Equal => StepState::Current,
                    std::cmp::Ordering::Greater => StepState::Pending,
                };
                (*s, t_in(lang, s.name_key()), state)
            })
            .collect()
    }

    /// `3/8`: where the step sits, for a narrow screen with no step list.
    #[must_use]
    pub fn position(&self) -> (usize, usize) {
        let shown = self.steps_shown();
        let here = shown.iter().position(|s| *s == self.step).unwrap_or(0);
        (here + 1, shown.len())
    }

    fn layout_rows(&self) -> Vec<&'static str> {
        let mut rows = Vec::new();
        if self.keep_row {
            rows.push("");
        }
        rows.extend(LAYOUTS);
        rows
    }

    fn len(&self) -> usize {
        match self.step {
            Step::Welcome | Step::Privacy => 2,
            Step::Language => self.languages.len(),
            Step::Look => self.themes.len(),
            Step::Panels => self.layout_rows().len(),
            Step::Keys => self.presets.len(),
            Step::Assistant => match &self.assistant.dialog {
                None => Preset::ALL.len() + 1,
                Some(d) => match &d.test {
                    TestState::Passed { models, .. } => models.len(),
                    _ => 0,
                },
            },
            Step::Done => 0,
        }
    }

    /// The row under the cursor at the current step.
    #[must_use]
    pub fn cursor(&self) -> usize {
        self.cursor[idx(self.step)]
    }

    fn buttons(&self) -> Vec<Button> {
        match self.step {
            Step::Welcome => vec![Button::Skip, Button::Next],
            Step::Assistant if self.assistant.dialog.is_some() => {
                vec![Button::Back, Button::Test, Button::Next]
            }
            Step::Done => vec![Button::Back, Button::Tour, Button::Start],
            _ => vec![Button::Back, Button::Next],
        }
    }

    /// What the step shows, in `lang`.
    #[must_use]
    pub fn body(&self, lang: Lang) -> Body {
        let rows = self.rows(lang);
        let toggle = (self.step == Step::Look).then(|| Toggle {
            label: t_in(lang, "wizard-icons-label"),
            options: [
                t_in(lang, "wizard-icons-yes"),
                t_in(lang, "wizard-icons-no"),
            ],
            on: self.icons_on,
        });
        let field = match (&self.assistant.dialog, self.step) {
            (Some(d), Step::Assistant) => Some(Field {
                label: t_in(lang, "wizard-ai-key"),
                masked: d.key_display(),
                focused: self.focus == Focus::Field,
            }),
            _ => None,
        };
        Body {
            heading: t_in(lang, self.step.name_key()),
            lead: t_in(lang, self.step.lead_key()),
            rows,
            cursor: self.cursor(),
            rows_focused: self.focus == Focus::Rows,
            toggle,
            field,
            status: self.status(lang),
            buttons: self.buttons(),
            focused_button: match self.focus {
                Focus::Button(i) => Some(i),
                _ => None,
            },
            hint: t_in(lang, "wizard-hint"),
        }
    }

    fn status(&self, lang: Lang) -> String {
        if self.step != Step::Assistant {
            return String::new();
        }
        if let Some(e) = self.assistant.error {
            return t_in(lang, e);
        }
        match self.assistant.dialog.as_ref().map(|d| &d.test) {
            Some(TestState::Running) => t_in(lang, "wizard-ai-testing"),
            Some(TestState::Passed { .. }) => t_in(lang, "wizard-ai-passed"),
            Some(TestState::Failed(_)) => t_in(lang, "wizard-ai-failed"),
            _ => String::new(),
        }
    }

    fn rows(&self, lang: Lang) -> Vec<BodyRow> {
        let row = |label: String, detail: String| BodyRow {
            label,
            detail,
            keys: Vec::new(),
        };
        match self.step {
            Step::Welcome => vec![
                row(t_in(lang, "wizard-welcome-start"), String::new()),
                row(t_in(lang, "wizard-welcome-skip"), String::new()),
            ],
            // Each language in ITSELF: whoever cannot read the current one
            // is exactly who is looking for theirs.
            Step::Language => self
                .languages
                .iter()
                .map(|l| row(l.native_name().clone(), l.tag().to_owned()))
                .collect(),
            Step::Look => self
                .themes
                .iter()
                .map(|t| row(t.clone(), String::new()))
                .collect(),
            Step::Panels => self
                .layout_rows()
                .into_iter()
                .map(|l| {
                    if l.is_empty() {
                        row(t_in(lang, "wizard-layout-keep"), String::new())
                    } else {
                        row(l.to_owned(), t_in(lang, &format!("wizard-layout-{l}")))
                    }
                })
                .collect(),
            Step::Keys => self
                .presets
                .iter()
                .map(|p| {
                    let key = format!("wizard-preset-{p}");
                    let line = t_in(lang, &key);
                    BodyRow {
                        label: p.clone(),
                        // A user preset has no sentence: nothing beats its id.
                        detail: if line == key { String::new() } else { line },
                        keys: key_samples(p, lang),
                    }
                })
                .collect(),
            Step::Assistant => match &self.assistant.dialog {
                None => std::iter::once(row(t_in(lang, "wizard-ai-not-now"), String::new()))
                    .chain(
                        Preset::ALL
                            .iter()
                            .map(|p| row(t_in(lang, p.label_key()), String::new())),
                    )
                    .collect(),
                Some(d) => match &d.test {
                    TestState::Passed { models, .. } => models
                        .iter()
                        .map(|m| row(m.clone(), String::new()))
                        .collect(),
                    _ => Vec::new(),
                },
            },
            Step::Privacy => vec![
                row(t_in(lang, "wizard-updates-no"), String::new()),
                row(t_in(lang, "wizard-updates-yes"), String::new()),
            ],
            Step::Done => self.summary(lang),
        }
    }

    fn summary(&self, lang: Lang) -> Vec<BodyRow> {
        let c = &self.choices;
        let yes_no = |b: bool, y: &str, n: &str| t_in(lang, if b { y } else { n });
        let row = |step: Step, detail: String| BodyRow {
            label: t_in(lang, step.name_key()),
            detail,
            keys: Vec::new(),
        };
        let mut out = Vec::new();
        if let Some(l) = &c.lang {
            out.push(row(Step::Language, l.clone()));
        }
        out.push(row(
            Step::Look,
            format!(
                "{} · {}",
                c.theme.as_deref().unwrap_or(&self.current_theme),
                yes_no(
                    c.icons.unwrap_or(self.icons_on == 0),
                    "wizard-icons-yes",
                    "wizard-icons-no"
                )
            ),
        ));
        out.push(row(
            Step::Panels,
            c.layout
                .clone()
                .unwrap_or_else(|| t_in(lang, "wizard-layout-keep")),
        ));
        out.push(row(Step::Keys, c.preset.clone().unwrap_or_default()));
        out.push(row(
            Step::Assistant,
            c.ai.as_ref()
                .map_or_else(|| t_in(lang, "wizard-ai-not-now"), |d| d.name.clone()),
        ));
        out.push(row(
            Step::Privacy,
            yes_no(
                c.updates == Some(true),
                "wizard-updates-yes",
                "wizard-updates-no",
            ),
        ));
        out
    }

    /// What the preview shows now: the row under the cursor where it is
    /// being chosen, else what was chosen, else what is in use.
    #[must_use]
    pub fn preview(&self) -> PreviewSpec {
        let theme = match self.step {
            Step::Look => self.themes.get(self.cursor()).cloned(),
            _ => self.choices.theme.clone(),
        }
        .unwrap_or_else(|| self.current_theme.clone());
        let layout = match self.step {
            Step::Panels => {
                let l = self.layout_rows()[self.cursor().min(self.layout_rows().len() - 1)];
                (!l.is_empty()).then(|| l.to_owned())
            }
            _ => self.choices.layout.clone(),
        }
        .unwrap_or_else(|| self.current_layout.clone());
        let icons = match self.step {
            Step::Look => self.icons_on == 0,
            _ => self.choices.icons.unwrap_or(self.icons_on == 0),
        };
        PreviewSpec {
            layout,
            theme,
            icons,
        }
    }

    /// The theme the frontend should paint itself in now (the live preview
    /// of the Look step, or what was chosen).
    #[must_use]
    pub fn preview_theme(&self) -> Option<String> {
        matches!(self.step, Step::Look).then(|| self.preview().theme)
    }

    /// Up: the previous row.
    pub fn up(&mut self) {
        if self.focus != Focus::Rows && self.focus != Focus::Field {
            return;
        }
        let i = idx(self.step);
        self.cursor[i] = self.cursor[i].saturating_sub(1);
        self.after_move();
    }

    /// Down: the next row.
    pub fn down(&mut self) {
        if self.focus != Focus::Rows && self.focus != Focus::Field {
            return;
        }
        let i = idx(self.step);
        if self.cursor[i] + 1 < self.len() {
            self.cursor[i] += 1;
        }
        self.after_move();
    }

    fn after_move(&mut self) {
        if let (Step::Assistant, Some(d)) = (self.step, self.assistant.dialog.as_mut()) {
            d.pick_model(self.cursor[idx(Step::Assistant)]);
        }
    }

    /// Left: the icons toggle on Look, the previous button elsewhere.
    pub fn left(&mut self) {
        match (self.step, self.focus) {
            (Step::Look, Focus::Rows) => self.icons_on = 0,
            (_, Focus::Button(i)) => self.focus = Focus::Button(i.saturating_sub(1)),
            _ => {}
        }
    }

    /// Right: the icons toggle on Look, the next button elsewhere.
    pub fn right(&mut self) {
        match (self.step, self.focus) {
            (Step::Look, Focus::Rows) => self.icons_on = 1,
            (_, Focus::Button(i)) if i + 1 < self.buttons().len() => {
                self.focus = Focus::Button(i + 1);
            }
            _ => {}
        }
    }

    /// Sets the icons toggle (a click on one of its options).
    pub fn set_toggle(&mut self, on: usize) {
        if self.step == Step::Look && on < 2 {
            self.icons_on = on;
        }
    }

    /// Tab: rows → key field (if any) → each button → rows.
    pub fn tab(&mut self) {
        let buttons = self.buttons().len();
        let field = self.assistant.dialog.is_some() && self.step == Step::Assistant;
        self.focus = match self.focus {
            Focus::Rows if field => Focus::Field,
            Focus::Rows | Focus::Field => Focus::Button(0),
            Focus::Button(i) if i + 1 < buttons => Focus::Button(i + 1),
            Focus::Button(_) => Focus::Rows,
        };
    }

    /// A character typed: into the key field when it has the keys, else
    /// nothing.
    pub fn type_char(&mut self, c: char) {
        if self.focus == Focus::Field
            && let Some(d) = self.assistant.dialog.as_mut()
        {
            d.push_key_char(c);
            self.assistant.error = None;
        }
    }

    /// Pasted text: into the key field, like typing it.
    pub fn paste(&mut self, text: &str) {
        for c in text.chars().filter(|c| !c.is_control()) {
            self.type_char(c);
        }
    }

    /// Backspace: a character of the key field when it has the keys (and
    /// the provider list back when it is empty); the previous step
    /// otherwise.
    pub fn back(&mut self) {
        if self.focus == Focus::Field
            && let Some(d) = self.assistant.dialog.as_mut()
        {
            if d.key_display().is_empty() {
                self.assistant.dialog = None;
                self.focus = Focus::Rows;
            } else {
                d.pop_key_char();
            }
            return;
        }
        self.go_back();
    }

    fn go_back(&mut self) {
        if self.step == Step::Assistant && self.assistant.dialog.is_some() {
            self.assistant.dialog = None;
            self.assistant.error = None;
            self.focus = Focus::Rows;
            return;
        }
        let shown = self.steps_shown();
        let i = shown.iter().position(|s| *s == self.step).unwrap_or(0);
        self.step = shown[i.saturating_sub(1)];
        self.focus = Focus::Rows;
    }

    /// Jumps back to an answered step (a click on the step list). Ahead of
    /// the current step it does nothing: the steps are answered in order.
    pub fn jump(&mut self, step: Step) {
        let shown = self.steps_shown();
        let (Some(to), Some(here)) = (
            shown.iter().position(|s| *s == step),
            shown.iter().position(|s| *s == self.step),
        ) else {
            return;
        };
        if to < here {
            self.step = step;
            self.focus = Focus::Rows;
        }
    }

    /// A click on a row: choose it, like the arrows. It does NOT confirm:
    /// the step stays on screen until Next, so a click never skips one.
    pub fn select_row(&mut self, row: usize) {
        if row >= self.len() {
            return;
        }
        self.cursor[idx(self.step)] = row;
        self.focus = Focus::Rows;
        self.after_move();
    }

    /// Enter: the focused button, or Next.
    pub fn confirm(&mut self) -> Outcome {
        match self.focus {
            Focus::Button(i) => match self.buttons().get(i).copied() {
                Some(b) => self.press(b),
                None => Outcome::Continue,
            },
            _ if self.step == Step::Done => self.press(Button::Start),
            _ => self.press(Button::Next),
        }
    }

    /// A button, clicked or confirmed.
    pub fn press(&mut self, button: Button) -> Outcome {
        if !self.buttons().contains(&button) {
            return Outcome::Continue;
        }
        match button {
            Button::Back => {
                self.go_back();
                Outcome::Continue
            }
            Button::Skip => self.dismiss(),
            Button::Test => match self.assistant.dialog.as_mut() {
                // One at a time: each is a call to a paid provider.
                Some(d) if d.test == TestState::Running => Outcome::Continue,
                Some(d) => {
                    d.test = TestState::Running;
                    let (spec, key) = d.test_request();
                    Outcome::Test(spec, key)
                }
                None => Outcome::Continue,
            },
            Button::Start => Outcome::Done(self.choices.clone()),
            Button::Tour => Outcome::Done(Choices {
                tour: true,
                ..self.choices.clone()
            }),
            Button::Next => self.next(),
        }
    }

    fn advance(&mut self) {
        let shown = self.steps_shown();
        let i = shown.iter().position(|s| *s == self.step).unwrap_or(0);
        if let Some(s) = shown.get(i + 1) {
            self.step = *s;
        }
        self.focus = Focus::Rows;
    }

    fn next(&mut self) -> Outcome {
        let cur = self.cursor();
        let mut out = Outcome::Continue;
        match self.step {
            Step::Welcome if cur == 1 => return self.dismiss(),
            Step::Done => return self.press(Button::Start),
            Step::Welcome => {}
            Step::Language => {
                if let Some(l) = self.languages.get(cur) {
                    let tag = l.tag().to_owned();
                    self.choices.lang = Some(tag.clone());
                    out = Outcome::Language(tag);
                }
            }
            Step::Look => {
                self.choices.theme = self.themes.get(cur).cloned();
                self.choices.icons = Some(self.icons_on == 0);
            }
            Step::Panels => {
                let l = self.layout_rows().get(cur).copied().unwrap_or("");
                // The row it opened on is what is in use — maybe split or
                // rearranged since: re-applying the factory preset would
                // wipe that, so it writes nothing.
                self.choices.layout =
                    (!l.is_empty() && cur != self.panels_start).then(|| l.to_owned());
                // A layout named after a manager brings its keys along —
                // only when it was CHOSEN (walking past the default must not
                // take a vim reader's keys away), and only while Keys has no
                // answer yet. Another layout puts the keys in use back.
                if self.choices.preset.is_none() {
                    self.cursor[idx(Step::Keys)] = (l != self.current_layout)
                        .then(|| self.presets.iter().position(|p| p == l))
                        .flatten()
                        .unwrap_or(self.keys_start);
                }
            }
            Step::Keys => self.choices.preset = self.presets.get(cur).cloned(),
            Step::Assistant => return self.assistant_next(),
            Step::Privacy => self.choices.updates = Some(cur == 1),
        }
        self.advance();
        out
    }

    fn assistant_next(&mut self) -> Outcome {
        let cur = self.cursor();
        match &self.assistant.dialog {
            None if cur == 0 => {
                self.choices.ai = None;
                self.advance();
            }
            None => {
                if let Some(p) = Preset::ALL.get(cur - 1) {
                    self.assistant.dialog = Some(ProviderDialog::new(*p));
                    self.assistant.error = None;
                    self.cursor[idx(Step::Assistant)] = 0;
                    self.focus = Focus::Field;
                }
            }
            Some(d) => match d.validate(&[]) {
                Ok(()) => {
                    self.choices.ai = Some(d.clone());
                    self.assistant.error = None;
                    self.advance();
                }
                Err(e) => self.assistant.error = Some(e.key()),
            },
        }
        Outcome::Continue
    }

    /// The answer to a test the frontend ran for [`Outcome::Test`]. A pass
    /// picks its first model, so Next can go on at once.
    pub fn apply_test(&mut self, r: &AiProviderTestResult) {
        if let Some(d) = self.assistant.dialog.as_mut() {
            d.apply_test(r);
            if matches!(d.test, TestState::Passed { .. }) && d.model.is_empty() {
                d.pick_model(0);
                self.cursor[idx(Step::Assistant)] = 0;
            }
            self.assistant.error = None;
        }
    }

    /// Esc: on the first step, leave writing only the current theme; later,
    /// finish with what was chosen so far.
    #[must_use]
    pub fn dismiss(&self) -> Outcome {
        if self.step == Step::Welcome {
            Outcome::Dismissed {
                keep_theme: self.current_theme.clone(),
            }
        } else {
            let mut c = self.choices.clone();
            // Look not confirmed yet: the theme in use, never a default
            // written over it.
            c.theme.get_or_insert_with(|| self.current_theme.clone());
            Outcome::Done(c)
        }
    }
}

/// `YYYYMMDD-HHMMSS` of `ts` in `tz`: the suffix of the backup
/// `app.setup-reset` leaves (`norte.toml.bak-<stamp>`). Local time, because
/// the reader looks for it by when they pressed it.
#[must_use]
pub fn backup_stamp(ts: jiff::Timestamp, tz: &jiff::tz::TimeZone) -> String {
    ts.to_zoned(tz.clone())
        .strftime("%Y%m%d-%H%M%S")
        .to_string()
}

/// [`backup_stamp`] now, in the system's zone.
#[must_use]
pub fn backup_stamp_now() -> String {
    backup_stamp(jiff::Timestamp::now(), &jiff::tz::TimeZone::system())
}

/// The chords `preset` binds to copy, rename, move down and open the
/// palette, each with its label in `lang`, as the help pages paint them.
/// Copy is F5 everywhere (the anchor); the other three are where presets
/// differ. A command the preset does not bind on its own is left out: this
/// never invents a key.
#[must_use]
pub fn key_samples(preset: &str, lang: Lang) -> Vec<(String, String)> {
    use crate::keymap::{CATALOGUE, Effective, Screen, paint_chord, parse_keymap, presets};
    let Some(eff) = presets::source(preset)
        .and_then(|src| parse_keymap(src).ok())
        .and_then(|kf| {
            let known: Vec<&str> = CATALOGUE.iter().map(|d| d.name).collect();
            Effective::build_for(&kf, &[], &known, Screen::Browse).ok()
        })
    else {
        return Vec::new();
    };
    [
        ("pane.copy", "wizard-key-copy"),
        ("pane.rename", "wizard-key-rename"),
        ("cursor.down", "wizard-key-down"),
        ("app.palette", "wizard-key-palette"),
    ]
    .into_iter()
    .filter_map(|(cmd, label)| {
        // The FIRST lone chord: a preset lists its own key before the
        // arrows every preset shares (vim's `j` before `down`).
        eff.bindings_all_seq()
            .into_iter()
            .find(|(seq, run, _)| seq.len() == 1 && *run == cmd)
            .map(|(seq, _, _)| (t_in(lang, label), paint_chord(&seq[0].to_string())))
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn init() -> WizardInit {
        WizardInit {
            presets: vec!["orthodox".into(), "vim".into(), "krusader".into()],
            themes: vec!["default".into(), "nord".into()],
            languages: vec![Lang::En, Lang::Es],
            current_lang: Some(Lang::En),
            current_preset: "vim".into(),
            current_theme: "default".into(),
            current_layout: None,
            layout_customised: false,
            icons: true,
        }
    }

    fn walk_to(w: &mut Wizard, step: Step) {
        while w.step() != step {
            let _ = w.confirm();
        }
    }

    /// A row chosen and confirmed: a click, then Next.
    fn pick(w: &mut Wizard, row: usize) -> Outcome {
        w.select_row(row);
        w.confirm()
    }

    /// A click chooses; only Next (or Enter) goes on. A click that moved
    /// the welcome forward left the reader on a step they never read, and
    /// a click on Done's summary finished it.
    #[test]
    fn a_click_on_a_row_chooses_and_stays() {
        let mut w = Wizard::new(init());
        walk_to(&mut w, Step::Look);
        w.select_row(1);
        assert_eq!(w.step(), Step::Look, "the click did not move on");
        assert_eq!(w.cursor(), 1);
        assert_eq!(w.preview_theme().as_deref(), Some("nord"), "seen at once");
        w.select_row(99);
        assert_eq!(w.cursor(), 1, "a row that is not there changes nothing");
        let _ = w.confirm();
        assert_eq!(w.choices.theme.as_deref(), Some("nord"));

        walk_to(&mut w, Step::Assistant);
        w.select_row(1);
        assert!(
            w.assistant.dialog.is_none(),
            "choosing a provider opens nothing yet"
        );
        w.select_row(0); // "Not now": Next on a provider would wait for a key

        walk_to(&mut w, Step::Done);
        w.select_row(0);
        assert_eq!(w.step(), Step::Done, "a summary row does not finish");
    }

    #[test]
    fn the_steps_follow_the_agreed_order() {
        let w = Wizard::new(init());
        let names: Vec<Step> = w.steps(Lang::En).into_iter().map(|s| s.0).collect();
        assert_eq!(names, Step::ALL.to_vec());
        let w = Wizard::new(WizardInit {
            languages: Vec::new(),
            ..init()
        });
        assert!(!w.steps(Lang::En).iter().any(|s| s.0 == Step::Language));
    }

    #[test]
    fn panels_preselects_the_matching_key_preset() {
        let mut w = Wizard::new(init());
        walk_to(&mut w, Step::Panels);
        let _ = pick(&mut w, 2); // krusader
        assert_eq!(w.step(), Step::Keys);
        assert_eq!(w.cursor(), 2, "krusader keys pre-selected");

        let mut w = Wizard::new(init());
        walk_to(&mut w, Step::Panels);
        let _ = pick(&mut w, 3); // explorer
        assert_eq!(w.cursor(), 1, "the current preset (vim) stays");
    }

    #[test]
    fn a_custom_layout_starts_on_keep_current() {
        let mut w = Wizard::new(WizardInit {
            current_layout: Some("mine".into()),
            ..init()
        });
        walk_to(&mut w, Step::Panels);
        assert_eq!(w.cursor(), 0);
        assert_eq!(
            w.body(Lang::En).rows[0].label,
            t_in(Lang::En, "wizard-layout-keep")
        );
        let _ = w.confirm();
        assert_eq!(w.choices.layout, None);
        assert_eq!(w.preview().layout, "orthodox");
    }

    #[test]
    fn esc_on_the_first_step_keeps_only_the_theme() {
        let w = Wizard::new(init());
        assert_eq!(
            w.dismiss(),
            Outcome::Dismissed {
                keep_theme: "default".into()
            }
        );
    }

    #[test]
    fn esc_later_saves_what_was_chosen() {
        let mut w = Wizard::new(init());
        walk_to(&mut w, Step::Look);
        w.down();
        let _ = w.confirm(); // nord
        walk_to(&mut w, Step::Keys);
        let _ = w.confirm();
        let Outcome::Done(c) = w.dismiss() else {
            panic!("Done")
        };
        assert_eq!(c.theme.as_deref(), Some("nord"));
        assert_eq!(c.preset.as_deref(), Some("vim"));
        assert_eq!(c.layout, None, "the starting row, confirmed: untouched");
        assert_eq!(c.updates, None, "never reached Privacy");
        assert!(c.ai.is_none());
    }

    /// Enter-through keeps everything: a confirmed Panels row that is the
    /// one the step opened on must not re-apply a factory preset over a
    /// split or customised arrangement.
    #[test]
    fn enter_through_panels_writes_no_layout() {
        for current in [None, Some("krusader")] {
            let mut w = Wizard::new(WizardInit {
                current_layout: current.map(str::to_owned),
                ..init()
            });
            walk_to(&mut w, Step::Keys);
            assert_eq!(w.choices.layout, None, "from {current:?}");
        }
        // Leaving a custom tree for orthodox is a CHANGE, and written.
        let mut w = Wizard::new(WizardInit {
            current_layout: Some("mine".into()),
            ..init()
        });
        walk_to(&mut w, Step::Panels);
        let _ = pick(&mut w, 2); // keep, simple, orthodox
        assert_eq!(w.choices.layout.as_deref(), Some("orthodox"));
    }

    /// The keys follow the LAST layout chosen, and never override a Keys
    /// answer already given.
    #[test]
    fn preselection_follows_the_last_layout_and_respects_keys() {
        let mut w = Wizard::new(init()); // keys in use: vim
        walk_to(&mut w, Step::Panels);
        let _ = pick(&mut w, 2); // krusader → krusader keys
        assert_eq!(w.cursor(), 2);
        w.back(); // to Panels
        let _ = pick(&mut w, 0); // simple: no preset of that name
        assert_eq!(w.step(), Step::Keys);
        assert_eq!(w.cursor(), 1, "back to the preset in use (vim)");
        let _ = pick(&mut w, 0); // orthodox keys, answered
        w.jump(Step::Panels);
        let _ = pick(&mut w, 2); // krusader again
        assert_eq!(w.step(), Step::Keys);
        assert_eq!(w.cursor(), 0, "the Keys answer stands");
    }

    /// A tree rearranged since (split, a panel added) is not the named
    /// preset any more: Panels offers to keep it, and starts there.
    #[test]
    fn a_customised_tree_offers_keep() {
        let mut w = Wizard::new(WizardInit {
            current_layout: Some("krusader".into()),
            layout_customised: true,
            ..init()
        });
        walk_to(&mut w, Step::Panels);
        assert_eq!(w.cursor(), 0);
        assert_eq!(
            w.body(Lang::En).rows[0].label,
            t_in(Lang::En, "wizard-layout-keep")
        );
        let _ = w.confirm();
        assert_eq!(w.choices.layout, None);
    }

    /// `Outcome::Test` carries the typed key to the frontend; its `Debug`
    /// (a log line, a panic, a test failure) must never print it.
    #[test]
    fn outcome_debug_never_shows_the_key() {
        let mut w = Wizard::new(init());
        walk_to(&mut w, Step::Assistant);
        let _ = pick(&mut w, 1);
        w.paste("sk-live-SECRET");
        let o = w.press(Button::Test);
        assert!(matches!(o, Outcome::Test(..)));
        assert!(!format!("{o:?}").contains("SECRET"), "{o:?}");
    }

    /// "Show me around" finishes like Start, and says to start the tour.
    #[test]
    fn done_offers_the_tour_and_it_finishes_with_the_choices() {
        let mut w = Wizard::new(init());
        walk_to(&mut w, Step::Done);
        assert!(w.buttons().contains(&Button::Tour), "{:?}", w.buttons());
        let Outcome::Done(c) = w.press(Button::Tour) else {
            panic!("the tour finishes the welcome first");
        };
        assert!(c.tour);
        walk_to(&mut w, Step::Done);
        let Outcome::Done(c) = w.press(Button::Start) else {
            panic!("start finishes");
        };
        assert!(!c.tour, "Start is not the tour");
        assert_eq!(Button::from_id("tour"), Some(Button::Tour));
    }

    /// Test pressed again while one runs starts nothing: each press is a
    /// call to a paid provider, and the window cannot cancel the first.
    #[test]
    fn test_pressed_while_running_sends_nothing() {
        let mut w = Wizard::new(init());
        walk_to(&mut w, Step::Assistant);
        let _ = pick(&mut w, 1);
        w.type_char('k');
        assert!(matches!(w.press(Button::Test), Outcome::Test(..)));
        assert_eq!(w.press(Button::Test), Outcome::Continue);
    }

    /// Esc past the first step, before Look was confirmed, must not write
    /// `theme = "default"` over the theme in use.
    #[test]
    fn esc_before_look_keeps_the_current_theme() {
        let mut w = Wizard::new(WizardInit {
            current_theme: "nord".into(),
            ..init()
        });
        let _ = w.confirm(); // Welcome → Language
        let Outcome::Done(c) = w.dismiss() else {
            panic!("Done")
        };
        assert_eq!(c.theme.as_deref(), Some("nord"));
    }

    /// A test answer for a form that is no longer waiting for one (the
    /// reader went back, picked another provider, edited the key) is
    /// dropped: it must not pick the old provider's model.
    #[test]
    fn a_stale_test_result_is_dropped() {
        use norte_proto::methods::AiModel;
        let passed = AiProviderTestResult::Ok {
            models: vec![AiModel { id: "gpt".into() }],
            reads_documents: false,
            reads_images: false,
            is_local: false,
        };
        let mut w = Wizard::new(init());
        walk_to(&mut w, Step::Assistant);
        let _ = pick(&mut w, 1);
        w.type_char('k');
        w.apply_test(&passed); // never asked
        let d = w.assistant.dialog.as_ref().expect("form");
        assert_eq!(d.test, TestState::Idle);
        assert!(d.model.is_empty());
        // Asked, then the key edited: the running test no longer applies.
        let _ = w.press(Button::Test);
        assert_eq!(w.focus(), Focus::Field, "Backspace goes to the key");
        w.back(); // Backspace in the key field: one character off
        w.apply_test(&passed);
        let d = w.assistant.dialog.as_ref().expect("form");
        assert_eq!(d.test, TestState::Idle);
        assert!(d.model.is_empty());
    }

    #[test]
    fn typing_in_the_key_field_never_navigates() {
        let mut w = Wizard::new(init());
        walk_to(&mut w, Step::Assistant);
        let _ = pick(&mut w, 1); // Anthropic
        assert_eq!(w.focus(), Focus::Field);
        for c in "sk-secret-d".chars() {
            w.type_char(c);
        }
        w.back();
        assert_eq!(w.step(), Step::Assistant);
        assert!(w.assistant.dialog.is_some(), "still in the form");
        assert!(!format!("{w:?}").contains("sk-secret"), "{w:?}");
        assert!(
            !format!("{:?}", w.body(Lang::En)).contains("sk-secret"),
            "the body masks it"
        );
    }

    #[test]
    fn test_is_only_sent_on_press() {
        let mut w = Wizard::new(init());
        let mut outcomes = Vec::new();
        while w.step() != Step::Assistant {
            outcomes.push(w.confirm());
        }
        let _ = pick(&mut w, 1);
        w.type_char('k');
        w.down();
        w.up();
        outcomes.push(w.confirm()); // Next with no model: refused, no test
        assert!(!outcomes.iter().any(|o| matches!(o, Outcome::Test(..))));
        assert_eq!(w.step(), Step::Assistant, "no model yet");
        assert!(!w.body(Lang::En).status.is_empty(), "and it says why");
        assert!(matches!(w.press(Button::Test), Outcome::Test(..)));
    }

    #[test]
    fn a_passed_test_picks_a_model_and_next_goes_on() {
        use norte_proto::methods::AiModel;
        let mut w = Wizard::new(init());
        walk_to(&mut w, Step::Assistant);
        let _ = pick(&mut w, 1);
        w.type_char('k');
        let _ = w.press(Button::Test);
        w.apply_test(&AiProviderTestResult::Ok {
            models: vec![AiModel { id: "m1".into() }],
            reads_documents: false,
            reads_images: false,
            is_local: false,
        });
        let _ = w.press(Button::Next);
        assert_eq!(w.step(), Step::Privacy);
        assert_eq!(w.choices.ai.as_ref().map(|d| d.model.as_str()), Some("m1"));
    }

    #[test]
    fn privacy_starts_on_no() {
        let mut w = Wizard::new(init());
        walk_to(&mut w, Step::Done);
        let o = w.confirm();
        let Outcome::Done(c) = o else {
            panic!("Done: {o:?}")
        };
        assert_eq!(c.updates, Some(false));
    }

    #[test]
    fn the_backup_stamp_is_local_and_sortable() {
        let ts: jiff::Timestamp = "2027-01-01T23:04:05Z".parse().expect("ts");
        let tz = jiff::tz::TimeZone::fixed(jiff::tz::offset(2));
        assert_eq!(backup_stamp(ts, &tz), "20270102-010405");
    }

    #[test]
    fn jump_only_goes_back() {
        let mut w = Wizard::new(init());
        walk_to(&mut w, Step::Panels);
        w.jump(Step::Privacy);
        assert_eq!(w.step(), Step::Panels);
        w.jump(Step::Language);
        assert_eq!(w.step(), Step::Language);
    }

    #[test]
    fn key_samples_come_from_the_keymap() {
        let orthodox = key_samples("orthodox", Lang::En);
        assert!(
            orthodox.iter().any(|(_, c)| c == "F5"),
            "orthodox copies with F5: {orthodox:?}"
        );
        let vim = key_samples("vim", Lang::En);
        assert!(
            vim.iter().any(|(_, c)| c == "j"),
            "vim moves with j: {vim:?}"
        );
        let krusader = key_samples("krusader", Lang::En);
        assert!(
            krusader.iter().any(|(_, c)| c == "F2"),
            "krusader renames with F2: {krusader:?}"
        );
        assert!(key_samples("no-such-preset", Lang::En).is_empty());
    }
}
