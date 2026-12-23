//! `export` in `ai.run` (ADR 0202): the run's table written to a NEW file —
//! CSV, XLSX or Markdown — in a folder the reader is looking at, never over
//! another file, journaled as any creation.

use std::borrow::Cow;
use std::fmt::Write as _;

use norte_proto::methods::AiTable;
use norte_proto::{Error, Segment, TaskState, VPath};

use crate::ai_chat::{ExportArgs, ExportFormat, LINK_REFUSAL, tool_error};
use crate::ai_run::{Outcome, within};
use crate::scheduler::TaskCtx;

/// The largest file an export writes.
pub(crate) const EXPORT_MAX_BYTES: usize = 16 * 1024 * 1024;

/// A cell a spreadsheet would run as a formula, made text: a leading
/// `=`, `+`, `-` or `@` — or their fullwidth forms, which some locales
/// read as those — after blanks or line breaks gets a `'` in front.
pub(crate) fn neutralise(cell: &str) -> Cow<'_, str> {
    let lead = cell.trim_start_matches([' ', '\t', '\r', '\n']);
    if lead.starts_with(['=', '+', '-', '@', '＝', '＋', '－', '＠']) {
        Cow::Owned(format!("'{cell}"))
    } else {
        Cow::Borrowed(cell)
    }
}

/// The category's wire name, as the file writes it.
fn failure_name(f: norte_proto::methods::AiRowFailure) -> String {
    serde_json::to_value(f)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_else(|| "unknown".to_owned())
}

/// The header and every row as text cells: the table's, plus a last
/// `failed` column when some row failed.
fn grid(t: &AiTable) -> Vec<Vec<String>> {
    let failed = t.failed() > 0;
    let width = t.columns.len();
    let mut out = Vec::with_capacity(t.rows.len() + 1);
    let mut head = t.columns.clone();
    if failed {
        head.push("failed".to_owned());
    }
    out.push(head);
    for r in &t.rows {
        let mut cells: Vec<String> = r.cells.iter().take(width).cloned().collect();
        cells.resize(width, String::new());
        if failed {
            cells.push(r.failed.map(failure_name).unwrap_or_default());
        }
        out.push(cells);
    }
    out
}

/// RFC 4180 with CRLF, UTF-8 with a BOM; failed rows say why in a last
/// `failed` column. `;` and tab are quoted too: a spreadsheet in a `;`
/// locale splits on them, and the half after one was never neutralised.
pub(crate) fn csv_bytes(t: &AiTable) -> Vec<u8> {
    let mut s = String::from("\u{feff}");
    for row in grid(t) {
        let line: Vec<String> = row
            .iter()
            .map(|c| {
                let c = neutralise(c);
                if c.contains([',', ';', '\t', '"', '\r', '\n']) {
                    format!("\"{}\"", c.replace('"', "\"\""))
                } else {
                    c.into_owned()
                }
            })
            .collect();
        s.push_str(&line.join(","));
        s.push_str("\r\n");
    }
    s.into_bytes()
}

/// A pipe table, `|` and line breaks escaped, and HTML: a viewer that
/// renders it would otherwise run what a file wrote.
pub(crate) fn markdown_bytes(t: &AiTable) -> Vec<u8> {
    let cell = |c: &str| {
        // `\` first: `x\|y` would otherwise end as an escaped backslash
        // followed by a real separator.
        c.replace('\\', "\\\\")
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('|', "\\|")
            .replace("\r\n", "<br>")
            .replace(['\r', '\n'], "<br>")
    };
    let mut s = String::new();
    for (i, row) in grid(t).iter().enumerate() {
        let cells: Vec<String> = row.iter().map(|c| cell(c)).collect();
        let _ = writeln!(s, "| {} |", cells.join(" | "));
        if i == 0 {
            let _ = writeln!(s, "|{}", " --- |".repeat(row.len()));
        }
    }
    s.into_bytes()
}

/// Text fit for an XML element: escaped, and without the characters XML
/// 1.0 cannot hold at all (a spreadsheet refuses the whole file for one).
fn xml_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' | '\n' | '\r' => out.push(c),
            c if c < ' ' || c == '\u{FFFE}' || c == '\u{FFFF}' => {}
            c => out.push(c),
        }
    }
    out
}

/// `A`, `B`, … `Z`, `AA`, … for column `i` (from 0).
fn column_name(mut i: usize) -> String {
    let mut name = Vec::new();
    loop {
        name.push(b'A' + u8::try_from(i % 26).unwrap_or(0));
        if i < 26 {
            break;
        }
        i = i / 26 - 1;
    }
    name.reverse();
    String::from_utf8(name).unwrap_or_default()
}

fn sheet_xml(t: &AiTable) -> String {
    let mut s = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
    );
    for (r, row) in grid(t).iter().enumerate() {
        let _ = write!(s, r#"<row r="{}">"#, r + 1);
        for (c, cell) in row.iter().enumerate() {
            let _ = write!(
                s,
                r#"<c r="{}{}" t="inlineStr"><is><t xml:space="preserve">{}</t></is></c>"#,
                column_name(c),
                r + 1,
                // Not neutralised: an inline string is never a formula, and
                // a `'` here would be a real character (`'-120.50`).
                xml_text(cell)
            );
        }
        s.push_str("</row>");
    }
    s.push_str("</sheetData></worksheet>");
    s
}

/// The zip's CRC-32 (IEEE, reflected). Bitwise: a few files of a few
/// megabytes, written once; its test checks it against `flate2`'s.
fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// A zip of `files`, every entry STORED (no compression): what a
/// spreadsheet needs and nothing a new dependency would add.
fn stored_zip(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
    fn u16le(v: &mut Vec<u8>, n: usize) {
        v.extend_from_slice(&u16::try_from(n).unwrap_or(u16::MAX).to_le_bytes());
    }
    fn u32le(v: &mut Vec<u8>, n: usize) {
        v.extend_from_slice(&u32::try_from(n).unwrap_or(u32::MAX).to_le_bytes());
    }
    // 1980-01-01 00:00, the zip epoch: a file with no meaningful time.
    const DATE: usize = (1 << 5) | 1;
    // General purpose bit 11: names are UTF-8.
    const UTF8: usize = 0x0800;
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, data) in files {
        let crc = crc32(data);
        let offset = out.len();
        out.extend_from_slice(&0x0403_4b50_u32.to_le_bytes());
        for n in [20, UTF8, 0, 0, DATE] {
            u16le(&mut out, n);
        }
        out.extend_from_slice(&crc.to_le_bytes());
        u32le(&mut out, data.len());
        u32le(&mut out, data.len());
        u16le(&mut out, name.len());
        u16le(&mut out, 0);
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(data);

        central.extend_from_slice(&0x0201_4b50_u32.to_le_bytes());
        for n in [20, 20, UTF8, 0, 0, DATE] {
            u16le(&mut central, n);
        }
        central.extend_from_slice(&crc.to_le_bytes());
        u32le(&mut central, data.len());
        u32le(&mut central, data.len());
        u16le(&mut central, name.len());
        for n in [0, 0, 0, 0] {
            u16le(&mut central, n);
        }
        u32le(&mut central, 0);
        u32le(&mut central, offset);
        central.extend_from_slice(name.as_bytes());
    }
    let at = out.len();
    out.extend_from_slice(&central);
    out.extend_from_slice(&0x0605_4b50_u32.to_le_bytes());
    for n in [0, 0, files.len(), files.len()] {
        u16le(&mut out, n);
    }
    u32le(&mut out, central.len());
    u32le(&mut out, at);
    u16le(&mut out, 0);
    out
}

/// One sheet of inline strings in a STORED zip.
pub(crate) fn xlsx_bytes(t: &AiTable) -> Vec<u8> {
    const RELS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
    const DOC: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    const XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;
    let types = format!(
        r#"{XML}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>"#
    );
    let rels = format!(
        r#"{XML}<Relationships xmlns="{RELS}"><Relationship Id="rId1" Type="{DOC}/officeDocument" Target="xl/workbook.xml"/></Relationships>"#
    );
    let workbook = format!(
        r#"{XML}<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="{DOC}"><sheets><sheet name="norte" sheetId="1" r:id="rId1"/></sheets></workbook>"#
    );
    let workbook_rels = format!(
        r#"{XML}<Relationships xmlns="{RELS}"><Relationship Id="rId1" Type="{DOC}/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#
    );
    stored_zip(&[
        ("[Content_Types].xml", types.into_bytes()),
        ("_rels/.rels", rels.into_bytes()),
        ("xl/workbook.xml", workbook.into_bytes()),
        ("xl/_rels/workbook.xml.rels", workbook_rels.into_bytes()),
        ("xl/worksheets/sheet1.xml", sheet_xml(t).into_bytes()),
    ])
}

/// `stem.ext`, then `stem (2).ext` … `stem (99).ext`.
pub(crate) fn candidate_names(stem: &str, ext: &str) -> impl Iterator<Item = String> {
    let (stem, ext) = (stem.to_owned(), ext.to_owned());
    (1..=99).map(move |i| {
        if i == 1 {
            format!("{stem}.{ext}")
        } else {
            format!("{stem} ({i}).{ext}")
        }
    })
}

impl crate::Engine {
    /// `export`: `table` to a new file in `args.folder`, the first free
    /// name of [`candidate_names`]. A name taken — before or while writing
    /// — is the next one: the provider's write refuses an existing file.
    pub(crate) async fn ai_export(
        &self,
        args: &ExportArgs,
        table: Option<&AiTable>,
        (roots, anchors): (&[&VPath], &[&VPath]),
        config: &crate::ai::AiConfig,
        ctx: &TaskCtx,
    ) -> Result<Outcome, Error> {
        let Some(t) = table else {
            return Ok(Outcome::refused(
                "no table to export yet; classify or extract first",
            ));
        };
        if !within(roots, &config.denied_prefixes, &args.folder) {
            return Ok(Outcome::refused("outside the reader's panes"));
        }
        if self.through_a_link(anchors, &args.folder, true).await {
            return Ok(Outcome::text(LINK_REFUSAL.to_owned()));
        }
        let (bytes, ext) = match args.format {
            ExportFormat::Csv => (csv_bytes(t), "csv"),
            ExportFormat::Xlsx => (xlsx_bytes(t), "xlsx"),
            ExportFormat::Markdown => (markdown_bytes(t), "md"),
        };
        if bytes.len() > EXPORT_MAX_BYTES {
            return Ok(Outcome::refused("the table is too big to export"));
        }
        for name in candidate_names(&args.name, ext) {
            ctx.checkpoint().await?;
            let Ok(segment) = Segment::new(name.clone().into_bytes()) else {
                return Ok(Outcome::refused("not a file name"));
            };
            let path = args.folder.join(segment);
            let handle = match self
                .write_new_file_as(&path, bytes.clone(), ctx.actor.clone())
                .await
            {
                Ok(h) => h,
                Err(e) => return Ok(Outcome::text(tool_error(&e))),
            };
            let stop = handle.cancel_token();
            let state = tokio::select! {
                biased;
                () = ctx.cancel.cancelled() => {
                    stop.cancel();
                    return Err(Error::Cancelled);
                }
                s = handle.join() => s,
            };
            match state {
                TaskState::Completed => {
                    let rows = t.rows.len() as u64;
                    return Ok(Outcome {
                        count: Some(rows),
                        ..Outcome::text(
                            serde_json::json!({"written": name, "rows": rows}).to_string(),
                        )
                    });
                }
                TaskState::Failed {
                    error: Error::Conflict { .. },
                } => {}
                TaskState::Failed { error } => return Ok(Outcome::text(tool_error(&error))),
                _ => return Err(Error::Cancelled),
            }
        }
        Ok(Outcome::refused(&format!(
            "every name from {}.{ext} to {} (99).{ext} is taken",
            args.name, args.name
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use norte_proto::methods::{AiRowFailure, AiTableRow};

    fn table(cells: &[&[&str]], failed_last: bool) -> AiTable {
        let n = cells.len();
        AiTable {
            tool: "extract".to_owned(),
            columns: vec!["file".to_owned(), "issuer".to_owned()],
            rows: cells
                .iter()
                .enumerate()
                .map(|(i, r)| AiTableRow {
                    path: None,
                    cells: r.iter().map(|c| (*c).to_owned()).collect(),
                    failed: (failed_last && i + 1 == n).then_some(AiRowFailure::NoText),
                })
                .collect(),
            at_least: false,
            truncated: false,
        }
    }

    #[test]
    fn formulas_are_neutralised() {
        for f in [
            "=1+1",
            "+cmd",
            "-2",
            "@SUM(A1)",
            "\t=1",
            "  =1",
            "\r=1",
            "\n=1",
            "＝1+1",
            "＋1",
            "－1",
            "＠SUM(A1)",
        ] {
            assert_eq!(neutralise(f), format!("'{f}"), "{f:?}");
        }
        for plain in ["1-2", "a=b", "", "ACME"] {
            assert_eq!(neutralise(plain), plain);
        }
    }

    #[test]
    fn csv_quotes_what_needs_quoting() {
        let t = table(&[&["a.pdf", "a,\"b\"\nc"], &["b.pdf", ""]], true);
        let csv = String::from_utf8(csv_bytes(&t)).expect("utf-8");
        assert!(csv.starts_with('\u{feff}'));
        assert_eq!(
            csv.trim_start_matches('\u{feff}'),
            "file,issuer,failed\r\na.pdf,\"a,\"\"b\"\"\nc\",\r\nb.pdf,,no_text\r\n"
        );
        let clean = table(&[&["a.pdf", "x"]], false);
        let csv = String::from_utf8(csv_bytes(&clean)).expect("utf-8");
        assert_eq!(csv, "\u{feff}file,issuer\r\na.pdf,x\r\n");
        // A `;` locale splits an unquoted cell: the half after it would be
        // a formula nobody neutralised.
        let semi = table(&[&["a.pdf", "x;=1+1"], &["b.pdf", "y\tz"]], false);
        let csv = String::from_utf8(csv_bytes(&semi)).expect("utf-8");
        assert!(csv.contains("a.pdf,\"x;=1+1\"\r\n"), "{csv:?}");
        assert!(csv.contains("b.pdf,\"y\tz\"\r\n"), "{csv:?}");
    }

    #[test]
    fn markdown_escapes_pipes_and_newlines() {
        let t = table(&[&["a|b", "x\ny"], &["<img src=x>", "a&b"]], false);
        let md = String::from_utf8(markdown_bytes(&t)).expect("utf-8");
        assert_eq!(
            md,
            "| file | issuer |\n| --- | --- |\n| a\\|b | x<br>y |\n| &lt;img src=x&gt; | a&amp;b |\n"
        );
        // `x\|y` written as is would be an escaped backslash and then a
        // real separator: one more column, put there by a file.
        let t = table(&[&["a.pdf", "x\\|y"]], false);
        let md = String::from_utf8(markdown_bytes(&t)).expect("utf-8");
        assert!(md.contains("| a.pdf | x\\\\\\|y |"), "{md}");
    }

    fn u16_at(b: &[u8], at: usize) -> usize {
        usize::from(u16::from_le_bytes([b[at], b[at + 1]]))
    }

    fn u32_at(b: &[u8], at: usize) -> u32 {
        u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
    }

    /// (name, data) of every entry, read through the central directory,
    /// each local CRC checked against the data.
    fn unzip(z: &[u8]) -> Vec<(String, Vec<u8>)> {
        let eocd = z.len() - 22;
        assert_eq!(u32_at(z, eocd), 0x0605_4b50, "end of central directory");
        let entries = u16_at(z, eocd + 10);
        let mut at = u32_at(z, eocd + 16) as usize;
        let mut out = Vec::new();
        for _ in 0..entries {
            assert_eq!(u32_at(z, at), 0x0201_4b50, "central header");
            let name_len = u16_at(z, at + 28);
            let local = u32_at(z, at + 42) as usize;
            let name = String::from_utf8(z[at + 46..at + 46 + name_len].to_vec()).expect("name");
            at += 46 + name_len + u16_at(z, at + 30) + u16_at(z, at + 32);
            assert_eq!(u32_at(z, local), 0x0403_4b50, "local header");
            assert_eq!(u16_at(z, local + 8), 0, "stored");
            let size = u32_at(z, local + 18) as usize;
            let start = local + 30 + u16_at(z, local + 26) + u16_at(z, local + 28);
            let data = z[start..start + size].to_vec();
            let mut crc = flate2::Crc::new();
            crc.update(&data);
            assert_eq!(crc.sum(), u32_at(z, local + 14), "{name}");
            out.push((name, data));
        }
        out
    }

    #[test]
    fn xlsx_is_a_zip_a_spreadsheet_opens() {
        let t = table(&[&["a&b.pdf", "=cmd()"], &["b.pdf", ""]], true);
        let z = xlsx_bytes(&t);
        assert!(z.starts_with(b"PK\x03\x04"));
        let entries = unzip(&z);
        let names: Vec<&str> = entries.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names,
            [
                "[Content_Types].xml",
                "_rels/.rels",
                "xl/workbook.xml",
                "xl/_rels/workbook.xml.rels",
                "xl/worksheets/sheet1.xml",
            ]
        );
        let sheet = String::from_utf8(entries[4].1.clone()).expect("utf-8");
        assert!(
            sheet.contains(
                r#"<c r="A2" t="inlineStr"><is><t xml:space="preserve">a&amp;b.pdf</t></is></c>"#
            ),
            "{sheet}"
        );
        // An inline string is never a formula: kept as written, so an
        // amount such as `-120.50` is not turned into `'-120.50`.
        assert!(
            sheet.contains(r#"<t xml:space="preserve">=cmd()</t>"#),
            "{sheet}"
        );
        assert!(
            sheet.contains(r#"<c r="C3" t="inlineStr"><is><t xml:space="preserve">no_text</t>"#),
            "{sheet}"
        );
        let workbook = String::from_utf8(entries[2].1.clone()).expect("utf-8");
        assert!(workbook.contains(r#"name="norte""#));
    }

    #[test]
    fn a_character_xml_cannot_hold_is_dropped() {
        let t = table(&[&["a\u{1}b.pdf", "x"]], false);
        let sheet = String::from_utf8(unzip(&xlsx_bytes(&t))[4].1.clone()).expect("utf-8");
        assert!(sheet.contains(">ab.pdf<"), "{sheet}");
    }

    #[test]
    fn candidate_names_suffix_before_the_extension() {
        let names: Vec<String> = candidate_names("datos", "csv").collect();
        assert_eq!(names.len(), 99);
        assert_eq!(names[0], "datos.csv");
        assert_eq!(names[1], "datos (2).csv");
        assert_eq!(names[98], "datos (99).csv");
    }
}
