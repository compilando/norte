//! What the assistant reads out of a file (ADR 0200): text from PDF, DOCX,
//! ODT and plain files, in the daemon, through the VFS. What cannot be
//! read is an [`Unread`] with its category, never a guess and never a
//! panic: a PDF is parsed in `spawn_blocking` under `catch_unwind`.

use std::borrow::Cow;

use bytes::Bytes;
use futures::StreamExt;
use norte_proto::{Error, Segment, VPath};
use tokio_util::sync::CancellationToken;

use crate::Engine;

/// The most bytes a file may have for its content to be read or sent.
pub const AI_READ_MAX_FILE_BYTES: u64 = 32 * 1024 * 1024;

/// What a file is, for reading: by its first bytes, then its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocKind {
    /// A PDF.
    Pdf,
    /// A Word document (Office Open XML).
    Docx,
    /// An `OpenDocument` text.
    Odt,
    /// Plain text: Markdown, CSV, logs and the like.
    Text,
    /// An image a vision model may take, with its MIME type.
    Image(&'static str),
    /// Anything else.
    Other,
}

/// Text read out of a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Extracted {
    /// The text, at most the asked number of characters.
    pub text: String,
    /// There was more than that.
    pub truncated: bool,
}

/// Why a file's text could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unread {
    /// It has no text: a scan, an image-only PDF.
    NoText,
    /// A kind this reader does not read.
    Unsupported,
    /// It is broken or protected; the parser's reason.
    Unreadable(String),
    /// Over [`AI_READ_MAX_FILE_BYTES`].
    TooBig,
}

const TEXT_EXTENSIONS: &[&[u8]] = &[
    b"txt",
    b"md",
    b"markdown",
    b"csv",
    b"tsv",
    b"json",
    b"log",
    b"ini",
    b"toml",
    b"yaml",
    b"yml",
    b"xml",
    b"html",
    b"htm",
    b"rst",
    b"tex",
];

/// The kind of `path` whose first bytes are `head`: the magic wins over
/// the name, and a name that says text with a NUL in its head is not text.
#[must_use]
pub fn kind_of(path: &VPath, head: &[u8]) -> DocKind {
    if head.starts_with(b"%PDF-") {
        return DocKind::Pdf;
    }
    if head.starts_with(b"\x89PNG\r\n\x1a\n") {
        return DocKind::Image("image/png");
    }
    if head.starts_with(b"\xff\xd8\xff") {
        return DocKind::Image("image/jpeg");
    }
    if head.len() >= 12 && head.starts_with(b"RIFF") && &head[8..12] == b"WEBP" {
        return DocKind::Image("image/webp");
    }
    let ext = extension(path);
    let zip = head.starts_with(b"PK\x03\x04");
    match ext.as_deref() {
        Some(b"docx") if zip => DocKind::Docx,
        Some(b"odt") if zip => DocKind::Odt,
        Some(b"pdf") => DocKind::Pdf,
        Some(e) if TEXT_EXTENSIONS.contains(&e) && !head.contains(&0) => DocKind::Text,
        _ => DocKind::Other,
    }
}

/// The name's extension, ASCII-lowercased (bytes: names are not UTF-8).
fn extension(path: &VPath) -> Option<Vec<u8>> {
    let name = path.file_name()?.as_bytes();
    let dot = name.iter().rposition(|b| *b == b'.')?;
    (dot > 0).then(|| name[dot + 1..].to_ascii_lowercase())
}

impl Engine {
    /// The first bytes of `path`, enough for [`kind_of`].
    ///
    /// # Errors
    /// The provider's; [`Error::Cancelled`].
    pub async fn doc_kind(
        &self,
        path: &VPath,
        cancel: &CancellationToken,
    ) -> Result<DocKind, Error> {
        let range = norte_proto::ByteRange {
            offset: 0,
            len: Some(16),
        };
        let head = match self.read_upto(path, Some(range), 16, cancel).await? {
            Ok(b) | Err(b) => b,
        };
        Ok(kind_of(path, &head))
    }

    /// At most `cap` bytes of `path`: `Err` with the first `cap + 1` when
    /// there are more.
    async fn read_upto(
        &self,
        path: &VPath,
        range: Option<norte_proto::ByteRange>,
        cap: u64,
        cancel: &CancellationToken,
    ) -> Result<Result<Bytes, Bytes>, Error> {
        let mut stream = tokio::select! {
            () = cancel.cancelled() => return Err(Error::Cancelled),
            s = self.read(path, range) => s?,
        };
        let mut buf = Vec::new();
        loop {
            let next = tokio::select! {
                () = cancel.cancelled() => return Err(Error::Cancelled),
                n = stream.next() => n,
            };
            let Some(chunk) = next else {
                return Ok(Ok(Bytes::from(buf)));
            };
            buf.extend_from_slice(&chunk?);
            if buf.len() as u64 > cap {
                buf.truncate(usize::try_from(cap + 1).unwrap_or(usize::MAX));
                return Ok(Err(Bytes::from(buf)));
            }
        }
    }

    /// The bytes of `path` to send as an attachment, under the file cap.
    ///
    /// # Errors
    /// The provider's; [`Error::Cancelled`].
    pub async fn read_for_ai(
        &self,
        path: &VPath,
        cancel: &CancellationToken,
    ) -> Result<Result<Bytes, Unread>, Error> {
        Ok(self
            .read_upto(path, None, AI_READ_MAX_FILE_BYTES, cancel)
            .await?
            .map_err(|_| Unread::TooBig))
    }

    /// The text of `path`, at most `max_chars` characters, under
    /// [`AI_READ_MAX_FILE_BYTES`].
    ///
    /// # Errors
    /// The provider's (a file that is not there); [`Error::Cancelled`].
    pub async fn extract_text(
        &self,
        path: &VPath,
        max_chars: usize,
        cancel: &CancellationToken,
    ) -> Result<Result<Extracted, Unread>, Error> {
        self.extract_text_capped(path, max_chars, AI_READ_MAX_FILE_BYTES, cancel)
            .await
    }

    /// [`Self::extract_text`] with the byte cap given.
    ///
    /// # Errors
    /// As [`Self::extract_text`].
    pub async fn extract_text_capped(
        &self,
        path: &VPath,
        max_chars: usize,
        max_bytes: u64,
        cancel: &CancellationToken,
    ) -> Result<Result<Extracted, Unread>, Error> {
        match self.doc_kind(path, cancel).await? {
            DocKind::Text => {
                // Four bytes a character at most: never more read than shown.
                let want = u64::try_from(max_chars)
                    .unwrap_or(u64::MAX)
                    .saturating_mul(4)
                    .min(max_bytes);
                let (bytes, more) = match self.read_upto(path, None, want, cancel).await? {
                    Ok(b) => (b, false),
                    Err(b) => (b, true),
                };
                Ok(Ok(plain_text(&bytes, max_chars, more)))
            }
            DocKind::Pdf => {
                let Ok(bytes) = self.read_upto(path, None, max_bytes, cancel).await? else {
                    return Ok(Err(Unread::TooBig));
                };
                let parse = crate::blocking::spawn_blocking(move || {
                    std::panic::catch_unwind(|| pdf_text(&bytes))
                        .unwrap_or_else(|_| Err(Unread::Unreadable("the parser failed".into())))
                });
                let text = tokio::select! {
                    () = cancel.cancelled() => return Err(Error::Cancelled),
                    t = parse => t.map_err(|_| Error::Cancelled)?,
                };
                Ok(text.map(|t| cut(&t, max_chars)))
            }
            kind @ (DocKind::Docx | DocKind::Odt) => {
                let inner: &[u8] = if kind == DocKind::Docx {
                    b"word/document.xml"
                } else {
                    b"content.xml"
                };
                let segments: Vec<Segment> = inner
                    .split(|b| *b == b'/')
                    .map(Segment::new)
                    .collect::<Result<_, _>>()
                    .map_err(|_| Error::InvalidPath)?;
                let xml_path = VPath::archive_compose("zip", path, &segments)
                    .map_err(|_| Error::InvalidPath)?;
                let xml = match self.read_upto(&xml_path, None, max_bytes, cancel).await {
                    Ok(Ok(b)) => b,
                    Ok(Err(_)) => return Ok(Err(Unread::TooBig)),
                    Err(Error::Cancelled) => return Err(Error::Cancelled),
                    Err(e) => return Ok(Err(Unread::Unreadable(e.to_string()))),
                };
                Ok(xml_text(&xml, kind == DocKind::Docx).map(|t| cut(&t, max_chars)))
            }
            DocKind::Image(_) | DocKind::Other => Ok(Err(Unread::Unsupported)),
        }
    }
}

/// Lossy UTF-8 without its BOM, cut at `max_chars`.
fn plain_text(bytes: &[u8], max_chars: usize, more: bool) -> Extracted {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let text = String::from_utf8_lossy(bytes);
    let mut out = cut(&text, max_chars);
    out.truncated |= more;
    out
}

fn cut(text: &str, max_chars: usize) -> Extracted {
    match text.char_indices().nth(max_chars) {
        Some((at, _)) => Extracted {
            text: text[..at].to_owned(),
            truncated: true,
        },
        None => Extracted {
            text: text.to_owned(),
            truncated: false,
        },
    }
}

fn pdf_text(bytes: &[u8]) -> Result<String, Unread> {
    let doc = lopdf::Document::load_mem(bytes).map_err(|e| Unread::Unreadable(e.to_string()))?;
    if doc.is_encrypted() {
        return Err(Unread::Unreadable("encrypted".into()));
    }
    let pages: Vec<u32> = doc.get_pages().keys().copied().collect();
    if pages.is_empty() {
        return Err(Unread::NoText);
    }
    let text = doc
        .extract_text(&pages)
        .map_err(|e| Unread::Unreadable(e.to_string()))?;
    if text.trim().is_empty() {
        Err(Unread::NoText)
    } else {
        Ok(text)
    }
}

/// The text of a DOCX (`w:t` runs) or ODT (paragraph contents) body, a
/// line per paragraph.
fn xml_text(xml: &[u8], docx: bool) -> Result<String, Unread> {
    use quick_xml::events::Event;
    let mut reader = quick_xml::Reader::from_reader(xml);
    let mut out = String::new();
    // DOCX: inside a `w:t`. ODT: inside a `text:p` or `text:h`, nested.
    let mut inside = 0usize;
    loop {
        let event = reader
            .read_event()
            .map_err(|e| Unread::Unreadable(e.to_string()))?;
        match event {
            Event::Start(e) => match (docx, e.local_name().as_ref()) {
                (true, b"t") | (false, b"p" | b"h") => inside += 1,
                _ => {}
            },
            Event::End(e) => match (docx, e.local_name().as_ref()) {
                (true, b"t") => inside = inside.saturating_sub(1),
                (true, b"p") => out.push('\n'),
                (false, b"p" | b"h") => {
                    inside = inside.saturating_sub(1);
                    if inside == 0 {
                        out.push('\n');
                    }
                }
                _ => {}
            },
            Event::Empty(e) => match (docx, e.local_name().as_ref()) {
                (_, b"tab") => out.push('\t'),
                (true, b"br" | b"p") | (false, b"line-break" | b"p" | b"h") => out.push('\n'),
                (false, b"s") if inside > 0 => out.push(' '),
                _ => {}
            },
            Event::Text(t) if inside > 0 => {
                let text = t.decode().map_err(|e| Unread::Unreadable(e.to_string()))?;
                out.push_str(&text);
            }
            Event::CData(t) if inside > 0 => {
                out.push_str(&String::from_utf8_lossy(&t));
            }
            Event::GeneralRef(r) if inside > 0 => out.push_str(&entity(&r)),
            Event::Eof => break,
            _ => {}
        }
    }
    if out.trim().is_empty() {
        Err(Unread::NoText)
    } else {
        Ok(out)
    }
}

/// An `&ref;` inside text: the five predefined entities and character
/// references; anything else is dropped (no DTD is read).
fn entity(r: &quick_xml::events::BytesRef<'_>) -> Cow<'static, str> {
    if let Ok(Some(c)) = r.resolve_char_ref() {
        return Cow::Owned(c.to_string());
    }
    let name = String::from_utf8_lossy(r);
    Cow::Borrowed(quick_xml::escape::resolve_predefined_entity(&name).unwrap_or(""))
}
