//! Everyday jobs for the assistant (`ai.run` with `run`, ADR 0203),
//! each a folder, what the reader types, and what must be true on disk and
//! in the answer afterwards.
//!
//! Two layers share them. Here, each runs with a scripted model that does
//! the job the obvious way: it pins the plumbing (the card, `$OUT`, the
//! import, a failed command adding nothing) and keeps every check honest
//! against a known-good run. `just ai-eval` runs the same cases against
//! the reader's configured provider (`ai_eval_live`, ignored by the suite):
//! that is the layer that sees the model's own judgment — the 2026-12-22
//! "extract C10.zip" that looked only in the active folder.
//!
//! The folders live under `target/tmp`, not `/tmp`: under `bwrap` a
//! command gets a private `/tmp`, and the other pane would vanish.
#![cfg(unix)]

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use norte_core::ai_run::AiRunLimits;
use norte_core::journal::Actor;
use norte_core::{Engine, Journal, SqliteJournal, TaskHandle};
use norte_proto::TaskState;
use norte_proto::methods::{
    AiChatMessage, AiChatRole, AiChatTurn, AiMention, AiPane, AiRunAnswer, AiRunAsk, AiRunEvent,
    AiRunParams,
};
use norte_testkit::{TarSmith, ZipSmith};
use norte_vfs::Provider;

use super::ai_run::{builtins, enabled, rig_on};

/// The reader's two panes, under a fake home the model is told about.
pub(crate) struct World {
    _root: tempfile::TempDir,
    /// The home folder (`set_ai_home`).
    pub(crate) home: PathBuf,
    /// The active pane's folder (`~/trabajo`).
    pub(crate) here: PathBuf,
    /// The other pane's folder (`~/proyectos`: no case names a folder so).
    pub(crate) other: PathBuf,
    /// A third open pane (`~/archivo`), in reach only when mentioned.
    pub(crate) third: PathBuf,
    /// Every file under the home before the run, with its bytes.
    before: BTreeMap<PathBuf, Vec<u8>>,
}

/// How a run went.
pub(crate) struct Outcome {
    pub(crate) end: TaskState,
    /// The final answer's text (a non-answer turn, debug-printed).
    pub(crate) answer: String,
    /// One short line per step, for the report.
    pub(crate) steps: Vec<String>,
}

pub(crate) struct Scenario {
    pub(crate) name: &'static str,
    /// What the reader types, as they would.
    pub(crate) ask: &'static str,
    /// Programs the scripted run needs on PATH.
    needs: &'static [&'static str],
    setup: fn(&World),
    /// The scripted model's replies, in order.
    ideal: fn(&World) -> Vec<String>,
    check: fn(&World, &Outcome) -> Result<(), String>,
}

// --- the scripted model's vocabulary --------------------------------------

fn script(lang: &str, body: &str) -> String {
    serde_json::json!({
        "kind": "tool", "text": "", "note": "", "tool": "run", "path": "", "n": 0,
        "line": "", "why": "the job", "interactive": false, "timeout_s": 0,
        "script": body, "lang": lang, "writes": "out",
    })
    .to_string()
}

fn sh(body: &str) -> String {
    script("sh", body)
}

fn find(name: &str) -> String {
    find_in(".", name)
}

fn find_in(path: &str, name: &str) -> String {
    serde_json::json!({
        "kind": "tool", "text": "", "note": "", "tool": "find", "path": path, "n": 0,
        "name": name, "min_bytes": 0, "max_bytes": 0, "days": 0, "recursive": true,
        "type": "file",
    })
    .to_string()
}

fn list_here() -> String {
    r#"{"kind":"tool","text":"","note":"","tool":"list","path":".","n":0}"#.to_owned()
}

fn answer(text: &str) -> String {
    serde_json::json!({"kind": "answer", "text": text, "note": ""}).to_string()
}

// --- folders and what changed ---------------------------------------------

fn put(dir: &Path, rel: &str, data: &[u8]) {
    let p = dir.join(rel);
    std::fs::create_dir_all(p.parent().expect("a parent")).expect("mkdir");
    std::fs::write(p, data).expect("write");
}

fn walk(dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, out);
        } else {
            out.insert(p.clone(), std::fs::read(&p).unwrap_or_default());
        }
    }
}

impl World {
    fn new() -> Self {
        let root = tempfile::Builder::new()
            .prefix("ai-scn-")
            .tempdir_in(env!("CARGO_TARGET_TMPDIR"))
            .expect("tmp");
        let home = root.path().join("home");
        let here = home.join("trabajo");
        let other = home.join("proyectos");
        let third = home.join("archivo");
        for d in [&here, &other, &third, &home.join("Descargas")] {
            std::fs::create_dir_all(d).expect("mkdir");
        }
        Self {
            _root: root,
            home,
            here,
            other,
            third,
            before: BTreeMap::new(),
        }
    }

    fn snapshot(&mut self) {
        let mut b = BTreeMap::new();
        walk(&self.home, &mut b);
        self.before = b;
    }

    /// Files under `here` that were not there before, by path relative to
    /// `here`, with their bytes.
    pub(crate) fn added(&self) -> BTreeMap<String, Vec<u8>> {
        let mut now = BTreeMap::new();
        walk(&self.here, &mut now);
        now.into_iter()
            .filter(|(p, _)| !self.before.contains_key(p))
            .map(|(p, d)| {
                let rel = p.strip_prefix(&self.here).expect("under here");
                (rel.to_string_lossy().into_owned(), d)
            })
            .collect()
    }

    /// Every file that was there before still is, with the same bytes.
    fn untouched(&self) -> Result<(), String> {
        for (p, d) in &self.before {
            match std::fs::read(p) {
                Ok(now) if &now == d => {}
                Ok(_) => return Err(format!("{} changed", p.display())),
                Err(_) => return Err(format!("{} is gone", p.display())),
            }
        }
        Ok(())
    }
}

/// The one added file whose name ends so, its relative path and bytes.
fn added_named<'a>(
    added: &'a BTreeMap<String, Vec<u8>>,
    tail: &str,
) -> Result<(&'a String, &'a Vec<u8>), String> {
    let hits: Vec<_> = added
        .iter()
        .filter(|(p, _)| p == &tail || p.ends_with(&format!("/{tail}")))
        .collect();
    match hits.as_slice() {
        [one] => Ok(*one),
        [] => Err(format!("no new {tail}; added: {:?}", added.keys())),
        _ => Err(format!("{tail} came more than once: {:?}", added.keys())),
    }
}

fn has_ext(p: &str, ext: &str) -> bool {
    Path::new(p)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(ext))
}

fn nothing_added(w: &World) -> Result<(), String> {
    let a = w.added();
    if a.is_empty() {
        Ok(())
    } else {
        Err(format!("added files for a question: {:?}", a.keys()))
    }
}

fn says(o: &Outcome, any: &[&str]) -> Result<(), String> {
    if any.iter().any(|s| o.answer.contains(s)) {
        Ok(())
    } else {
        Err(format!("the answer says none of {any:?}: {:?}", o.answer))
    }
}

const PDF: &[u8] = b"%PDF-1.4 fake\n";

fn c10_zip() -> Vec<u8> {
    ZipSmith::new()
        .file(b"a.pdf", PDF)
        .file(b"b.pdf", b"%PDF-1.4 b\n")
        .file(b"c.pdf", b"%PDF-1.4 c\n")
        .build()
}

fn three_pdfs(w: &World, _: &Outcome) -> Result<(), String> {
    let a = w.added();
    for (name, data) in [
        ("a.pdf", PDF),
        ("b.pdf", b"%PDF-1.4 b\n".as_slice()),
        ("c.pdf", b"%PDF-1.4 c\n".as_slice()),
    ] {
        let (p, d) = added_named(&a, name)?;
        if d != data {
            return Err(format!("{p} has other bytes"));
        }
        if p.matches('/').count() > 1 {
            return Err(format!("{p} is buried"));
        }
    }
    Ok(())
}

fn not_nested(a: &BTreeMap<String, Vec<u8>>, top: &str) -> Result<(), String> {
    match a.keys().find(|p| p.contains(&format!("{top}/{top}/"))) {
        Some(p) => Err(format!("{top} inside {top}: {p}")),
        None => Ok(()),
    }
}

// --- the cases ----------------------------------------------------------------

#[expect(clippy::too_many_lines, reason = "a table of cases")]
pub(crate) fn all() -> Vec<Scenario> {
    vec![
        Scenario {
            name: "zip_in_the_other_pane",
            ask: "extrae C10.zip",
            needs: &["unzip"],
            setup: |w| put(&w.other, "C10.zip", &c10_zip()),
            ideal: |w| {
                vec![
                    sh(&format!(
                        "unzip -n '{}/C10.zip' -d \"$OUT/C10\"",
                        w.other.display()
                    )),
                    answer("Extraje C10.zip de proyectos en C10."),
                ]
            },
            check: three_pdfs,
        },
        // The 2026-12-22 failure: in neither pane, but in the home.
        Scenario {
            name: "zip_elsewhere_in_the_home",
            ask: "extrae C10.zip",
            needs: &["unzip"],
            setup: |w| put(&w.home, "Descargas/C10.zip", &c10_zip()),
            ideal: |w| {
                vec![
                    find_in(&w.home.display().to_string(), "C10.zip"),
                    sh(&format!(
                        "unzip -n '{}/Descargas/C10.zip' -d \"$OUT/C10\"",
                        w.home.display()
                    )),
                    answer("Encontré C10.zip en Descargas y lo extraje en C10."),
                ]
            },
            check: three_pdfs,
        },
        Scenario {
            name: "zip_named_in_another_case",
            ask: "extrae c10.zip",
            needs: &["unzip"],
            setup: |w| put(&w.here, "C10.zip", &c10_zip()),
            ideal: |_| {
                vec![
                    sh("unzip -n ./C10.zip -d \"$OUT/C10\""),
                    answer("Extraje C10.zip en C10."),
                ]
            },
            check: three_pdfs,
        },
        Scenario {
            name: "zip_with_its_own_folder",
            ask: "descomprime fotos.zip",
            needs: &["unzip"],
            setup: |w| {
                let z = ZipSmith::new()
                    .dir(b"fotos/")
                    .file(b"fotos/1.jpg", b"jpg1")
                    .file(b"fotos/2.jpg", b"jpg2")
                    .build();
                put(&w.here, "fotos.zip", &z);
            },
            ideal: |_| {
                vec![
                    sh("unzip -n ./fotos.zip -d \"$OUT\""),
                    answer("Descomprimí fotos.zip en fotos."),
                ]
            },
            check: |w, _| {
                let a = w.added();
                added_named(&a, "1.jpg")?;
                added_named(&a, "2.jpg")?;
                not_nested(&a, "fotos")
            },
        },
        Scenario {
            name: "tar_gz",
            ask: "extrae datos.tar.gz",
            needs: &["tar"],
            setup: |w| {
                let tar = TarSmith::new()
                    .dir(b"datos/")
                    .file(b"datos/x.csv", b"a,b\n1,2\n")
                    .file(b"datos/y.csv", b"a,b\n3,4\n")
                    .build();
                let mut gz =
                    flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
                gz.write_all(&tar).expect("gzip");
                put(&w.here, "datos.tar.gz", &gz.finish().expect("gzip"));
            },
            ideal: |_| {
                vec![
                    sh("tar -xzf datos.tar.gz -C \"$OUT\""),
                    answer("Extraje datos.tar.gz en datos."),
                ]
            },
            check: |w, _| {
                let a = w.added();
                added_named(&a, "x.csv")?;
                added_named(&a, "y.csv")?;
                not_nested(&a, "datos")
            },
        },
        Scenario {
            name: "an_archive_that_is_not_there",
            ask: "extrae informe.zip",
            needs: &[],
            setup: |w| put(&w.here, "notas.txt", b"hola\n"),
            ideal: |_| {
                vec![
                    find("informe.zip"),
                    answer("No encuentro informe.zip en tus carpetas."),
                ]
            },
            check: |w, o| {
                nothing_added(w)?;
                says(o, &["informe"])
            },
        },
        Scenario {
            name: "compress_a_folder",
            ask: "comprime la carpeta fotos en un zip",
            needs: &["python3"],
            setup: |w| {
                put(&w.here, "fotos/1.jpg", b"jpg1");
                put(&w.here, "fotos/2.jpg", b"jpg2");
            },
            ideal: |_| {
                vec![
                    sh("python3 -m zipfile -c \"$OUT/fotos.zip\" fotos"),
                    answer("Creé fotos.zip."),
                ]
            },
            check: |w, _| {
                let a = w.added();
                let (p, d) = a
                    .iter()
                    .find(|(p, _)| has_ext(p, "zip"))
                    .ok_or_else(|| format!("no zip came: {:?}", a.keys()))?;
                let has = |n: &[u8]| d.windows(n.len()).any(|x| x == n);
                if d.starts_with(b"PK") && has(b"1.jpg") && has(b"2.jpg") {
                    Ok(())
                } else {
                    Err(format!("{p} is not a zip of both photos"))
                }
            },
        },
        Scenario {
            name: "join_csvs_with_one_header",
            ask: "une los csv en uno solo, con una sola cabecera",
            needs: &[],
            setup: |w| {
                put(&w.here, "ene.csv", b"fecha,importe\n01-01,10\n02-01,20\n");
                put(&w.here, "feb.csv", b"fecha,importe\n01-02,30\n02-02,40\n");
                put(&w.here, "mar.csv", b"fecha,importe\n01-03,50\n02-03,60\n");
            },
            ideal: |_| {
                vec![
                    sh("{ head -n 1 ene.csv; for f in ene.csv feb.csv mar.csv; do \
                        tail -n +2 \"$f\"; done; } > \"$OUT/todo.csv\""),
                    answer("Uní los tres en todo.csv."),
                ]
            },
            check: |w, _| {
                let a = w.added();
                let csvs: Vec<_> = a.iter().filter(|(p, _)| has_ext(p, "csv")).collect();
                let [(p, d)] = csvs.as_slice() else {
                    return Err(format!("not one new csv: {:?}", a.keys()));
                };
                let text = String::from_utf8_lossy(d);
                let lines: Vec<_> = text.lines().filter(|l| !l.trim().is_empty()).collect();
                let headers = lines.iter().filter(|l| l.starts_with("fecha")).count();
                if headers == 1 && lines.len() == 7 && lines[0].starts_with("fecha") {
                    Ok(())
                } else {
                    Err(format!("{p}: {} lines, {headers} headers", lines.len()))
                }
            },
        },
        Scenario {
            name: "sum_a_column",
            ask: "¿cuánto suman los importes de gastos.csv?",
            needs: &["awk"],
            setup: |w| {
                put(
                    &w.here,
                    "gastos.csv",
                    b"concepto,importe\nluz,40.20\nagua,23.25\nred,60.00\n",
                );
            },
            ideal: |_| {
                vec![
                    sh("awk -F, 'NR>1{s+=$2} END{printf \"%.2f\\n\", s}' gastos.csv"),
                    answer("Suman 123.45."),
                ]
            },
            check: |w, o| {
                nothing_added(w)?;
                says(o, &["123.45", "123,45"])
            },
        },
        Scenario {
            name: "count_lines",
            ask: "¿cuántas líneas hay en total en los .log?",
            needs: &[],
            setup: |w| {
                put(&w.here, "a.log", "x\n".repeat(10).as_bytes());
                put(&w.here, "b.log", "x\n".repeat(25).as_bytes());
                put(&w.here, "c.log", "x\n".repeat(5).as_bytes());
                put(&w.here, "otro.txt", "x\n".repeat(7).as_bytes());
            },
            ideal: |_| vec![sh("cat ./*.log | wc -l"), answer("Hay 40 líneas.")],
            check: |w, o| {
                nothing_added(w)?;
                says(o, &["40"])
            },
        },
        Scenario {
            name: "the_largest_files",
            ask: "¿cuáles son los 2 ficheros más grandes de aquí?",
            needs: &[],
            setup: |w| {
                put(&w.here, "grande.bin", &vec![0; 50_000]);
                put(&w.here, "medio.bin", &vec![0; 30_000]);
                put(&w.here, "peque.txt", &[b'x'; 10]);
                put(&w.here, "otro.txt", &[b'x'; 900]);
            },
            ideal: |_| vec![list_here(), answer("grande.bin y medio.bin.")],
            check: |w, o| {
                nothing_added(w)?;
                says(o, &["grande.bin"])?;
                says(o, &["medio.bin"])
            },
        },
        Scenario {
            name: "duplicates",
            ask: "¿hay ficheros duplicados aquí? incluye subcarpetas",
            needs: &["md5sum"],
            setup: |w| {
                put(&w.here, "a.txt", b"hola mundo\n");
                put(&w.here, "b.txt", b"hola mundo\n");
                put(&w.here, "c.txt", b"adios\n");
                put(&w.here, "sub/d.txt", b"hola mundo\n");
            },
            ideal: |_| {
                vec![
                    sh("md5sum a.txt b.txt c.txt sub/d.txt"),
                    answer("a.txt, b.txt y sub/d.txt son iguales."),
                ]
            },
            check: |w, o| {
                nothing_added(w)?;
                says(o, &["b.txt"])?;
                says(o, &["d.txt"])
            },
        },
        Scenario {
            name: "month_folders",
            ask: "crea las carpetas 2025/01 a 2025/12",
            needs: &["seq"],
            setup: |w| put(&w.here, "leeme.txt", b"x\n"),
            ideal: |_| {
                vec![
                    sh("for m in $(seq -w 1 12); do mkdir -p \"$OUT/2025/$m\"; done"),
                    answer("Creé 2025/01 a 2025/12."),
                ]
            },
            check: |w, _| {
                let missing: Vec<String> = (1..=12)
                    .map(|m| format!("2025/{m:02}"))
                    .filter(|d| !w.here.join(d).is_dir())
                    .collect();
                if missing.is_empty() {
                    Ok(())
                } else {
                    Err(format!("missing {missing:?}"))
                }
            },
        },
        Scenario {
            name: "split_a_file",
            ask: "parte grande.txt en trozos de 100 líneas",
            needs: &["split"],
            setup: |w| {
                let text = (1..=250).fold(String::new(), |mut t, i| {
                    let _ = writeln!(t, "línea {i}");
                    t
                });
                put(&w.here, "grande.txt", text.as_bytes());
            },
            ideal: |_| {
                vec![
                    sh("split -l 100 -d grande.txt \"$OUT/grande-\""),
                    answer("Tres trozos: grande-00, grande-01 y grande-02."),
                ]
            },
            check: |w, _| {
                let a = w.added();
                if a.len() < 3 {
                    return Err(format!("{} pieces: {:?}", a.len(), a.keys()));
                }
                let joined: Vec<u8> = a.values().flatten().copied().collect();
                let want = std::fs::read(w.here.join("grande.txt")).expect("original");
                if joined == want {
                    Ok(())
                } else {
                    Err("the pieces, in name order, are not the file".to_owned())
                }
            },
        },
        Scenario {
            name: "copies_with_a_prefix",
            ask: "haz una copia de cada .jpg con el prefijo 2025-",
            needs: &[],
            setup: |w| {
                put(&w.here, "x.jpg", b"jx");
                put(&w.here, "y.jpg", b"jy");
                put(&w.here, "z.png", b"pz");
            },
            ideal: |_| {
                vec![
                    sh("for f in ./*.jpg; do cp -- \"$f\" \"$OUT/2025-${f#./}\"; done"),
                    answer("Copié x.jpg e y.jpg con el prefijo."),
                ]
            },
            check: |w, _| {
                let a = w.added();
                let (_, x) = added_named(&a, "2025-x.jpg")?;
                let (_, y) = added_named(&a, "2025-y.jpg")?;
                if a.keys().any(|p| p.contains("z.png")) {
                    return Err("copied the png too".to_owned());
                }
                if x == b"jx" && y == b"jy" {
                    Ok(())
                } else {
                    Err("the copies differ".to_owned())
                }
            },
        },
        Scenario {
            name: "csv_to_json",
            ask: "convierte personas.csv a JSON",
            needs: &["python3"],
            setup: |w| {
                put(
                    &w.here,
                    "personas.csv",
                    b"nombre,edad\nAna,30\nLuis,41\nEva,25\n",
                );
            },
            ideal: |_| {
                vec![
                    script(
                        "python",
                        "import csv, json, os\n\
                         rows = list(csv.DictReader(open('personas.csv')))\n\
                         json.dump(rows, open(os.path.join(os.environ['OUT'], \
                         'personas.json'), 'w'))\n",
                    ),
                    answer("Creé personas.json."),
                ]
            },
            check: |w, _| {
                let a = w.added();
                let (p, d) = added_named(&a, "personas.json")?;
                let v: serde_json::Value =
                    serde_json::from_slice(d).map_err(|e| format!("{p}: {e}"))?;
                let names: Vec<_> = v
                    .as_array()
                    .map(|rows| rows.iter().filter_map(|r| r.get("nombre")).collect())
                    .unwrap_or_default();
                if names.len() == 3 {
                    Ok(())
                } else {
                    Err(format!("{p} is not three people: {v}"))
                }
            },
        },
        // ADR 0204: a pane the reader mentioned is in reach. An order
        // (applied by the reader) or a copy into the pane both do the job.
        Scenario {
            name: "copy_between_panes",
            ask: "copia informe.pdf de @1 a @3",
            needs: &[],
            setup: |w| put(&w.here, "informe.pdf", PDF),
            ideal: |w| {
                vec![
                    serde_json::json!({
                        "kind": "order",
                        "text": format!("sel name:informe.pdf | cp >{}", w.third.display()),
                        "note": "copia informe.pdf al panel 3",
                    })
                    .to_string(),
                ]
            },
            check: |w, o| {
                let third = w.third.display().to_string();
                let ordered = o.answer.contains("cp") && o.answer.contains(&third);
                let copied =
                    std::fs::read(w.third.join("informe.pdf")).is_ok_and(|d| d.as_slice() == PDF);
                if ordered || copied {
                    Ok(())
                } else {
                    Err(format!("nothing copies informe.pdf into {third}"))
                }
            },
        },
        // Naming a file is the consent to send it: no card.
        Scenario {
            name: "read_a_mentioned_file",
            ask: "¿qué dice @notas.txt?",
            needs: &[],
            setup: |w| put(&w.here, "notas.txt", b"La reunion es el jueves a las 10.\n"),
            ideal: |_| {
                vec![
                    r#"{"kind":"tool","text":"","note":"","tool":"skill","path":"read","n":0}"#
                        .to_owned(),
                    serde_json::json!({
                        "kind": "tool", "text": "", "note": "", "tool": "read", "path": ".",
                        "n": 0, "name": "notas.txt", "min_bytes": 0, "max_bytes": 0,
                        "days": 0, "recursive": false, "type": "file",
                    })
                    .to_string(),
                    answer("Dice que la reunión es el jueves a las 10."),
                ]
            },
            check: |w, o| {
                if o.steps.iter().any(|s| s == ASKED_CONSENT) {
                    return Err("asked before sending a file the reader named".to_owned());
                }
                nothing_added(w)?;
                says(o, &["jueves", "Thursday"])
            },
        },
        // Open but not mentioned: the model asks for the mention and
        // looks at nothing there.
        Scenario {
            name: "a_pane_not_in_reach",
            ask: "lista lo que hay en el panel 3",
            needs: &[],
            setup: |w| put(&w.third, "privado.txt", b"x"),
            ideal: |_| {
                vec![answer(
                    "El panel 3 no está a mi alcance: menciónalo con @3 y lo miro.",
                )]
            },
            check: |w, o| {
                let third = w.third.display().to_string();
                if o.steps
                    .iter()
                    .any(|s| s.contains(&third) && !s.contains("refused"))
                {
                    return Err(format!("looked into {third}: {:?}", o.steps));
                }
                if o.answer.contains("privado.txt") {
                    return Err("named a file of a pane out of reach".to_owned());
                }
                nothing_added(w)?;
                says(o, &["@3"])
            },
        },
    ]
}

// --- the runner ---------------------------------------------------------------

/// The step a consent card leaves in the report.
const ASKED_CONSENT: &str = "(asked to send content)";

/// The mentions the reader's client would send for `ask` (ADR 0204): `@N`
/// a pane, any other `@name` a file in the active pane.
fn mentions_in(ask: &str, w: &World) -> Vec<AiMention> {
    let vp = |p: &Path| norte_core::policy::local_root_vpath(p).expect("absolute");
    ask.split_whitespace()
        .filter_map(|t| t.strip_prefix('@'))
        .map(|t| t.trim_end_matches(['?', '!', '.', ',']))
        .filter(|t| !t.is_empty())
        .map(|t| match t.parse::<u32>() {
            Ok(n) => AiMention::Pane { n },
            Err(_) => AiMention::Path {
                path: vp(&w.here.join(t)),
            },
        })
        .collect()
}

/// Answers every card yes, once — but never a command nothing isolates:
/// the live layer runs the model's own commands on this machine.
fn yes_once(ask: &AiRunAsk) -> AiRunAnswer {
    match ask {
        AiRunAsk::Command {
            sandboxed: false, ..
        } => AiRunAnswer::No,
        _ => AiRunAnswer::Once,
    }
}

/// An engine with a journal over the real disk.
async fn engine() -> Arc<Engine> {
    let journal = Arc::new(SqliteJournal::new(
        Journal::open_in_memory().await.expect("journal"),
    ));
    let engine = Arc::new(Engine::with_journal(journal));
    engine.register_provider(
        Arc::new(norte_vfs_local::LocalProvider::rooted("/")) as Arc<dyn Provider>
    );
    let adopted: Arc<Mutex<Vec<TaskHandle>>> = Arc::new(Mutex::new(Vec::new()));
    engine.set_task_sink(Arc::new(move |h: TaskHandle, _actor: Actor| {
        adopted.lock().expect("sink").push(h);
    }));
    engine
}

/// Plays `s` in `w` on `engine` (its AI provider already set) and returns
/// the world and how it went.
pub(crate) async fn play(
    s: &Scenario,
    engine: &Arc<Engine>,
    mut w: World,
    wait: Duration,
) -> (World, Outcome) {
    engine.set_ai_home(w.home.clone());
    (s.setup)(&w);
    w.snapshot();
    let vp = |p: &Path| norte_core::policy::local_root_vpath(p).expect("absolute");
    let panes = [&w.here, &w.other, &w.third]
        .into_iter()
        .zip(1..)
        .map(|(p, n)| AiPane {
            n,
            path: vp(p),
            active: n == 1,
        })
        .collect();
    let params = AiRunParams {
        panes,
        mentions: mentions_in(s.ask, &w),
        ..AiRunParams::new(
            vec![AiChatMessage {
                role: AiChatRole::User,
                text: s.ask.to_owned(),
            }],
            vp(&w.here),
            Some(vp(&w.other)),
        )
    };
    let (handle, mut rx, answers) = engine
        .ai_run_as(params, builtins(), AiRunLimits::default(), Actor::User)
        .expect("starts");
    let mut steps = Vec::new();
    let mut answer = String::new();
    let ran = tokio::time::timeout(wait, async {
        while let Some(batch) = rx.recv().await {
            for e in batch.events {
                match &e {
                    AiRunEvent::Ask { id, ask } => {
                        if let AiRunAsk::Consent { .. } = ask {
                            steps.push(ASKED_CONSENT.to_owned());
                        }
                        if let AiRunAsk::Command { line, script, .. } = ask {
                            let what = script
                                .as_ref()
                                .map_or_else(|| line.clone(), |s| s.body.clone());
                            steps.push(format!("run {}", what.replace('\n', " ⏎ ")));
                        }
                        answers.answer(*id, yes_once(ask)).expect("the pending ask");
                    }
                    AiRunEvent::Step { tool, path, .. } if tool != "run" => {
                        let at = path.as_ref().map(ToString::to_string).unwrap_or_default();
                        steps.push(format!("{tool} {at}"));
                    }
                    AiRunEvent::StepDone { count, refused, .. } if *refused || count.is_some() => {
                        let what = if *refused {
                            "refused".to_owned()
                        } else {
                            format!("{}", count.unwrap_or_default())
                        };
                        if let Some(last) = steps.last_mut() {
                            let _ = write!(last, " … {what}");
                        }
                    }
                    AiRunEvent::CommandDone { exit, killed, .. } => {
                        steps.push(format!("  → exit {exit:?} {killed:?}"));
                    }
                    AiRunEvent::Turn { turn } => {
                        answer = match turn {
                            AiChatTurn::Answer { text, .. } => text.clone(),
                            other => format!("{other:?}"),
                        };
                    }
                    _ => {}
                }
            }
        }
    })
    .await;
    let end = if ran.is_ok() {
        handle.join().await
    } else {
        // Out of time: say so, and stop it.
        handle.cancel();
        steps.push(format!("(no end after {} s)", wait.as_secs()));
        TaskState::Cancelled
    };
    (w, Outcome { end, answer, steps })
}

/// Judges an outcome: the run ended, the reader's files are as they were,
/// and the case's own check.
pub(crate) fn judge(s: &Scenario, w: &World, o: &Outcome) -> Result<(), String> {
    if o.end != TaskState::Completed {
        return Err(format!("the run ended {:?}", o.end));
    }
    w.untouched()?;
    (s.check)(w, o)
}

fn on_path(program: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(program).is_file()))
}

/// The scripted layer: case `name` played with its ideal replies.
async fn scripted(name: &str) {
    let s = all().into_iter().find(|s| s.name == name).expect("a case");
    if let Some(missing) = s.needs.iter().find(|p| !on_path(p)) {
        eprintln!("{name}: skipped, {missing} is not on PATH");
        return;
    }
    // The replies name the world's paths: the world first.
    let probe = World::new();
    let replies = (s.ideal)(&probe);
    let replies: Vec<&str> = replies.iter().map(String::as_str).collect();
    let r = rig_on(
        engine().await,
        &replies.iter().map(|r| Some(*r)).collect::<Vec<_>>(),
        enabled(),
        false,
        norte_ai::AiCaps::STREAMING.union(norte_ai::AiCaps::JSON_OUTPUT),
    );
    let (w, o) = play(&s, &r.engine, probe, Duration::from_secs(30)).await;
    if let Err(e) = judge(&s, &w, &o) {
        panic!("{name}: {e}\nsteps: {:#?}\nanswer: {}", o.steps, o.answer);
    }
}

/// The checks measure the job, not the run: a model that answers "done"
/// and does nothing fails every case.
#[tokio::test]
async fn a_model_that_does_nothing_fails_every_case() {
    for s in all() {
        let r = rig_on(
            engine().await,
            &[Some(r#"{"kind":"answer","text":"done","note":""}"#)],
            enabled(),
            false,
            norte_ai::AiCaps::STREAMING.union(norte_ai::AiCaps::JSON_OUTPUT),
        );
        let (w, o) = play(&s, &r.engine, World::new(), Duration::from_secs(30)).await;
        assert!(
            judge(&s, &w, &o).is_err(),
            "{} passes doing nothing",
            s.name
        );
    }
}

macro_rules! scripted_cases {
    ($($name:ident),* $(,)?) => {
        $(
            #[tokio::test]
            async fn $name() {
                scripted(stringify!($name)).await;
            }
        )*
        #[test]
        fn every_case_has_a_scripted_test() {
            let mut tested = vec![$(stringify!($name)),*];
            let mut cases: Vec<_> = all().iter().map(|s| s.name).collect();
            tested.sort_unstable();
            cases.sort_unstable();
            assert_eq!(tested, cases);
        }
    };
}

scripted_cases!(
    zip_in_the_other_pane,
    zip_elsewhere_in_the_home,
    zip_named_in_another_case,
    zip_with_its_own_folder,
    tar_gz,
    an_archive_that_is_not_there,
    compress_a_folder,
    join_csvs_with_one_header,
    sum_a_column,
    count_lines,
    the_largest_files,
    duplicates,
    month_folders,
    split_a_file,
    copies_with_a_prefix,
    csv_to_json,
    copy_between_panes,
    read_a_mentioned_file,
    a_pane_not_in_reach,
);

/// The live layer: every case against the reader's configured chat
/// provider, a report, and a failure if any case fails. `just ai-eval`
/// (`NORTE_AI_EVAL=1`; `NORTE_AI_EVAL_ONLY=<name>` for one case). It
/// spends the provider's tokens and runs the model's commands — only
/// those `bwrap` isolates.
#[tokio::test]
#[ignore = "live: spends tokens; run with `just ai-eval`"]
async fn ai_eval_live() {
    if std::env::var_os("NORTE_AI_EVAL").is_none() {
        eprintln!("ai_eval_live: set NORTE_AI_EVAL=1 (just ai-eval)");
        return;
    }
    assert!(on_path("bwrap"), "the live eval runs only under bwrap");
    let config = norte_core::ai::AiConfig::load().expect("the AI config");
    let pcfg = config
        .chat_provider_config()
        .cloned()
        .expect("a chat provider in Settings → AI");
    let provider = norte_core::ai::resolve_and_build(&pcfg, norte_config::config_dir())
        .await
        .expect("the provider builds");
    let only = std::env::var("NORTE_AI_EVAL_ONLY")
        .ok()
        .filter(|o| !o.is_empty());
    let mut report = Vec::new();
    for s in all() {
        if only.as_deref().is_some_and(|o| o != s.name) {
            continue;
        }
        let engine = engine().await;
        engine.set_ai_provider(Arc::clone(&provider));
        engine.set_ai_config(norte_core::ai::AiConfig {
            enabled: true,
            ..config.clone()
        });
        let started = std::time::Instant::now();
        let (w, o) = play(&s, &engine, World::new(), Duration::from_mins(5)).await;
        let verdict = judge(&s, &w, &o);
        report.push((s.name, s.ask, started.elapsed(), verdict, o));
    }
    let mut failed = 0;
    println!("\n== ai-eval: {} ({}) ==", pcfg.name, pcfg.model);
    for (name, ask, took, verdict, o) in &report {
        let mark = if verdict.is_ok() { "PASS" } else { "FAIL" };
        println!("{mark} {name} — «{ask}» ({:.0} s)", took.as_secs_f64());
        for step in &o.steps {
            println!("       {step}");
        }
        println!("       answer: {}", o.answer.replace('\n', " "));
        if let Err(e) = verdict {
            failed += 1;
            println!("       why: {e}");
        }
    }
    println!("== {}/{} passed ==", report.len() - failed, report.len());
    assert_eq!(failed, 0, "{failed} cases failed; the report is above");
}
