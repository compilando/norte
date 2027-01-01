+++
id = "settings"
title = "Settings and themes"
tags = ["basics"]
see_also = ["appearance", "dialogs", "mouse", "help"]
commands = ["app.settings", "app.theme", "app.setup", "app.setup-reset", "app.tour"]
+++
{{cmd:app.settings}} opens the settings screen: every option norte has, with
its current value and a line saying what it does. Changing one writes it to
`norte.toml`.

That file is the real interface — the screen is a way to edit it without
remembering the key names. Editing it in a text editor is equally supported,
and a save is picked up without a restart.

# Where the file lives

Three layers, each overriding the one before it:

| Layer | Where | When it applies |
|---------|------------------------------|--------------------------------|
| system | `/etc/norte` | always |
| user | `~/.config/norte` | always |
| project | `./.norte` next to your work | only after you trust it |

A project layer is a file in a directory you may have just cloned, so it does
nothing until you say so. The same caution applies to a project `init.lua`,
which is a script and not a setting.

The settings screen writes to your USER layer. A value a trusted project layer
overrides goes on being overridden after you change it: the screen wrote what
you asked, and the more specific file still wins.

> 💡 A few options only take effect on a restart — a font, for one. Their row says so instead of pretending the change landed.

# The welcome, again

The first run opens a welcome that walks through language, look, panels,
keys, the assistant and updates, with a preview of what you are choosing.
{{cmd:app.setup}} (in the Help menu) opens it again on what you use now;
`esc` keeps whatever you have not changed yet.

{{cmd:app.setup-reset}} starts your `norte.toml` over and then opens the
welcome. Your favorites stay, and so do the assistant's limits (denied
folders, local only, commands); the old file is kept next to it as
`norte.toml.bak-<date>` first. It asks before doing anything, and Enter
answers no: only the key the question names resets.

# The tour

{{cmd:app.tour}} (in the Help menu, and offered at the end of the welcome)
lights each part of the screen in turn — the listings, copy and move, the
menu, places, the order box and the assistant, undo — and names YOUR keys
for each. Enter goes on, Backspace back, Esc leaves; a click also goes on.
A part your layout does not show is not lit: the note says where to find it.

# Language

norte speaks English and Spanish. The first run asks which; after that it is
`[ui] lang` in the settings, and changing it switches the whole interface at
once, no restart. Unset, norte follows your system's locale, and anything
that is not Spanish is English. `--lang` and `NORTE_LANG` fix the language
for one run and win over the setting.

Another language is one file: copy `crates/norte-i18n/i18n/en.ftl` from
norte's source, translate it, set its `language-name` to the language's own
name, and save it as `locales/<tag>.ftl` in your config directory —
`locales/fr.ftl`, `locales/pt-BR.ftl`. It shows up in the first-run question
and in the settings on the next start. Whatever it does not translate stays
in English, and the help pages are English for it. A file cannot replace
English or Spanish.

# Getting around the screen

The settings are split into sections: appearance, panes and listing, open
with, keyboard and mouse, behaviour, plugins, and where things live. The
heading of the section you are in stays pinned at the top as you scroll, and
an index on the left says how many options each one is showing — a section
your search emptied stays in the index, dimmed.

`tab` hands the keyboard to the index and back to the list. With the keyboard
on the index the arrows change **section** and the list follows; the cursor on
the side without the keyboard is drawn dimmed, so you can always see where you
are without wondering which half is listening.

| Key       | What it does                                     |
|-----------|--------------------------------------------------|
| tab       | switch sides: index ↔ list                       |
| [ and ]   | previous / next section, skipping the empty ones |
| ctrl+r    | reset the option under the cursor                |
| ctrl+k    | the shortcut editor                              |

Typing filters. Two operators narrow it further: `@modified` leaves only what
is not at its factory value, and `@section:appearance` (or
`@section:apariencia`, which works just as well) keeps one section. They
combine with each other and with the text. An `@` that opens no known
operator is ordinary text.

In the window the index is clickable and the search is a text box.

# The window has real controls

What is a word you cycle with Enter in the terminal is the matching control
in the window: a switch for what turns on and off, a dropdown for a list —
with the themes you have installed already in it — and a number field with
its bounds. Text and command lines are typed in the row and saved when you
leave the field or press Enter; `esc` puts the field back.

Every setting shows its description at all times, and a bar down the left
marks whatever is not at its factory value. An empty field shows that
factory value; if it shows nothing, norte sets none and the system decides.

What a setting admits is decided by the same catalogue on both surfaces and
validated by the same editor: a number out of range is refused the same way
typed in the window as in the terminal.

# Resetting, and what it cannot do

A dot in front of the name means "this is not the factory value". `ctrl+r` —
or the row's button, in the window — **removes the key from your file**, which
is not the same as writing the default: if a layer below sets the same key,
the value changes and still is not the factory one. The dot stays lit and the
status bar says so, rather than leaving you thinking it did not work.

# Themes

{{cmd:app.theme}} lists the themes and previews the highlighted one as you
move: what you are looking at while you choose is what you are choosing.
Confirming keeps it and writes it; cancelling puts back the one you had.

The picker lists the themes that ship with norte. A theme of your own is a TOML
file, and `theme` under `[ui]` takes a path to one as readily as a name — it
just will not be in the list, since the list is what is built in.

Every surface takes its colours from the theme in force: the panes, the
dialogs, this help. A page that ignored your theme would be the one screen that
does not look like the program.

# The two settings people look for first

- **Mouse.** `mouse = false` under `[ui]` gives the terminal its own selection back. See [[mouse]] for what capture costs and for the Shift trick that needs no setting at all.
- **Confirm on quit.** `auto` asks only when work is pending, `always` asks every time, `never` closes straight away. See [[dialogs]].
