//! What the assistant reads out of a file (ADR 0200): PDF, DOCX, ODT and
//! plain text, in the daemon, over a `MemProvider`; what it cannot read is
//! said with a category, never a panic.

use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use lopdf::content::{Content, Operation};
use lopdf::{Document, Object, Stream, dictionary};
use norte_core::Engine;
use norte_core::ai_text::{DocKind, Extracted, Unread, kind_of};
use norte_proto::{Error, VPath};
use norte_testkit::{MemProvider, ZipSmith};
use norte_vfs::Provider;
use tokio_util::sync::CancellationToken;

fn vp(s: &str) -> VPath {
    VPath::parse(s).expect("wire")
}

fn rig() -> (Arc<Engine>, Arc<MemProvider>) {
    let engine = Arc::new(Engine::new());
    let mem = Arc::new(MemProvider::new());
    engine.register_provider(Arc::clone(&mem) as Arc<dyn Provider>);
    (engine, mem)
}

async fn put(mem: &MemProvider, wire: &str, body: &[u8]) {
    let _ = mem.mkdir(&vp("mem:///d")).await;
    let mut sink = mem.write(&vp(wire)).await.expect("write");
    sink.write(Bytes::copy_from_slice(body))
        .await
        .expect("chunk");
    sink.commit().await.expect("commit");
}

/// A one-page PDF; `text` = None draws a line and writes nothing.
pub(crate) fn pdf(text: Option<&str>) -> Vec<u8> {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let font_id = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
    });
    let resources_id = doc.add_object(dictionary! {
        "Font" => dictionary! { "F1" => font_id },
    });
    let operations = match text {
        Some(t) => vec![
            Operation::new("BT", vec![]),
            Operation::new("Tf", vec!["F1".into(), 24.into()]),
            Operation::new("Td", vec![72.into(), 700.into()]),
            Operation::new("Tj", vec![Object::string_literal(t)]),
            Operation::new("ET", vec![]),
        ],
        None => vec![
            Operation::new("m", vec![72.into(), 700.into()]),
            Operation::new("l", vec![300.into(), 700.into()]),
            Operation::new("S", vec![]),
        ],
    };
    let content = Content { operations };
    let content_id = doc.add_object(Stream::new(
        dictionary! {},
        content.encode().expect("encodes"),
    ));
    let the_page = doc.add_object(dictionary! {
        "Type" => "Page", "Parent" => pages_id, "Contents" => content_id,
    });
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages", "Kids" => vec![the_page.into()], "Count" => 1,
            "Resources" => resources_id,
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        }),
    );
    let catalog_id = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog_id);
    let mut out = Vec::new();
    doc.save_to(&mut out).expect("saves");
    out
}

async fn text_of(engine: &Engine, wire: &str, max_chars: usize) -> Result<Extracted, Unread> {
    engine
        .extract_text(&vp(wire), max_chars, &CancellationToken::new())
        .await
        .expect("no engine error")
}

#[tokio::test]
async fn pdf_text_comes_out() {
    let (engine, mem) = rig();
    put(&mem, "mem:///d/a.pdf", &pdf(Some("Total 1234 euros"))).await;
    let got = text_of(&engine, "mem:///d/a.pdf", 10_000)
        .await
        .expect("reads");
    assert!(got.text.contains("Total 1234 euros"), "{:?}", got.text);
    assert!(!got.truncated);
}

#[tokio::test]
async fn a_pdf_without_text_is_no_text() {
    let (engine, mem) = rig();
    put(&mem, "mem:///d/scan.pdf", &pdf(None)).await;
    let got = text_of(&engine, "mem:///d/scan.pdf", 10_000).await;
    assert!(matches!(got, Err(Unread::NoText)), "{got:?}");
}

/// Review Focus 3: one compressed content stream shared by hundreds of
/// pages is decoded once per page. The extraction stops at `max_chars` and
/// at a budget for the whole document, so memory and time stay bounded.
#[tokio::test]
async fn a_content_stream_shared_by_many_pages_is_bounded() {
    // Unbounded, this is 2000 decodes of 1 MiB and ~1 GB of text: minutes.
    const PAGES: i64 = 2000;
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let font_id = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
    });
    let resources_id = doc.add_object(dictionary! { "Font" => dictionary! { "F1" => font_id } });
    let line = b"BT /F1 12 Tf 72 700 Td (aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa) Tj ET\n";
    let body: Vec<u8> = line.repeat((1024 * 1024) / line.len());
    let mut stream = Stream::new(dictionary! {}, body);
    stream.compress().expect("compresses");
    let content_id = doc.add_object(stream);
    let kids: Vec<Object> = (0..PAGES)
        .map(|_| {
            doc.add_object(dictionary! {
                "Type" => "Page", "Parent" => pages_id, "Contents" => content_id,
            })
            .into()
        })
        .collect();
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages", "Kids" => kids, "Count" => PAGES,
            "Resources" => resources_id,
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        }),
    );
    let catalog_id = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog_id);
    let mut bomb = Vec::new();
    doc.save_to(&mut bomb).expect("saves");
    assert!(bomb.len() < 256 * 1024, "small on disk: {}", bomb.len());

    let (engine, mem) = rig();
    put(&mem, "mem:///d/bomb.pdf", &bomb).await;
    let got = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        text_of(&engine, "mem:///d/bomb.pdf", 10_000),
    )
    .await
    .expect("bounded in time");
    let got = got.expect("the first pages read");
    assert!(got.truncated);
    assert!(got.text.chars().count() <= 10_000);
}

#[tokio::test]
async fn a_broken_pdf_is_unreadable_not_a_panic() {
    let (engine, mem) = rig();
    let whole = pdf(Some("hola"));
    put(&mem, "mem:///d/cut.pdf", &whole[..whole.len() / 2]).await;
    let mut garbage = b"%PDF-1.7\n".to_vec();
    garbage.extend((0..4096u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8));
    put(&mem, "mem:///d/garbage.pdf", &garbage).await;
    for wire in ["mem:///d/cut.pdf", "mem:///d/garbage.pdf"] {
        let got = text_of(&engine, wire, 10_000).await;
        assert!(
            matches!(got, Err(Unread::Unreadable(_) | Unread::NoText)),
            "{wire}: {got:?}"
        );
    }
}

#[tokio::test]
async fn docx_paragraphs_become_lines() {
    let (engine, mem) = rig();
    let xml = br#"<?xml version="1.0"?><w:document xmlns:w="w"><w:body><w:p><w:r><w:t>Uno</w:t></w:r><w:r><w:t xml:space="preserve"> dos</w:t></w:r></w:p><w:p><w:r><w:t>Tres &amp; cuatro</w:t></w:r></w:p></w:body></w:document>"#;
    let zip = ZipSmith::new()
        .file(b"[Content_Types].xml", b"<Types/>")
        .file(b"word/document.xml", xml)
        .build();
    put(&mem, "mem:///d/a.docx", &zip).await;
    let got = text_of(&engine, "mem:///d/a.docx", 10_000)
        .await
        .expect("reads");
    assert_eq!(got.text.trim_end(), "Uno dos\nTres & cuatro");
}

#[tokio::test]
async fn odt_paragraphs_become_lines() {
    let (engine, mem) = rig();
    let xml = br#"<?xml version="1.0"?><office:document-content xmlns:office="o" xmlns:text="t"><office:body><office:text><text:h>Titulo</text:h><text:p>Primera <text:span>linea</text:span></text:p><text:p>Segunda</text:p></office:text></office:body></office:document-content>"#;
    let zip = ZipSmith::new()
        .file(b"mimetype", b"application/vnd.oasis.opendocument.text")
        .file(b"content.xml", xml)
        .build();
    put(&mem, "mem:///d/a.odt", &zip).await;
    let got = text_of(&engine, "mem:///d/a.odt", 10_000)
        .await
        .expect("reads");
    assert_eq!(got.text.trim_end(), "Titulo\nPrimera linea\nSegunda");
}

#[tokio::test]
async fn plain_text_drops_its_bom() {
    let (engine, mem) = rig();
    put(
        &mem,
        "mem:///d/a.txt",
        "\u{feff}año,importe\n1,2\n".as_bytes(),
    )
    .await;
    let got = text_of(&engine, "mem:///d/a.txt", 10_000)
        .await
        .expect("reads");
    assert_eq!(got.text, "año,importe\n1,2\n");
}

#[tokio::test]
async fn max_chars_truncates_and_says_so() {
    let (engine, mem) = rig();
    put(&mem, "mem:///d/a.md", "ñandú ".repeat(100).as_bytes()).await;
    let got = text_of(&engine, "mem:///d/a.md", 10).await.expect("reads");
    assert_eq!(got.text, "ñandú ñand");
    assert!(got.truncated);
}

#[tokio::test]
async fn a_file_over_the_byte_cap_is_too_big() {
    let (engine, mem) = rig();
    put(&mem, "mem:///d/big.pdf", &vec![b' '; 4096]).await;
    let got = engine
        .extract_text_capped(
            &vp("mem:///d/big.pdf"),
            10_000,
            1024,
            &CancellationToken::new(),
        )
        .await
        .expect("no engine error");
    assert!(matches!(got, Err(Unread::TooBig)), "{got:?}");
}

/// Spec 2026-12-22 §4: GIF is an image by its magic, both versions.
#[test]
fn gif_is_an_image() {
    for magic in [&b"GIF87a\x01\0"[..], b"GIF89a\x01\0"] {
        assert_eq!(
            kind_of(&vp("mem:///d/anim.bin"), magic),
            DocKind::Image("image/gif")
        );
    }
    assert_eq!(kind_of(&vp("mem:///d/x.gif"), b"GIF8"), DocKind::Other);
}

#[test]
fn kind_by_magic_beats_a_wrong_extension() {
    assert_eq!(kind_of(&vp("mem:///d/a.txt"), b"%PDF-1.7\n"), DocKind::Pdf);
    assert_eq!(kind_of(&vp("mem:///d/A.PDF"), b"%PDF-1.4"), DocKind::Pdf);
    assert_eq!(kind_of(&vp("mem:///d/a.txt"), b"hola"), DocKind::Text);
    assert_eq!(
        kind_of(&vp("mem:///d/foto"), b"\x89PNG\r\n\x1a\n"),
        DocKind::Image("image/png")
    );
    assert_eq!(
        kind_of(&vp("mem:///d/x.jpg"), b"\xff\xd8\xff\xe0"),
        DocKind::Image("image/jpeg")
    );
    assert_eq!(
        kind_of(&vp("mem:///d/x.bin"), b"RIFF\0\0\0\0WEBPVP8 "),
        DocKind::Image("image/webp")
    );
    assert_eq!(
        kind_of(&vp("mem:///d/a.docx"), b"PK\x03\x04"),
        DocKind::Docx
    );
    assert_eq!(kind_of(&vp("mem:///d/a.odt"), b"PK\x03\x04"), DocKind::Odt);
    // A binary named `.txt` is not text.
    assert_eq!(
        kind_of(&vp("mem:///d/a.txt"), b"\0\x01\x02"),
        DocKind::Other
    );
    assert_eq!(kind_of(&vp("mem:///d/a.exe"), b"MZ"), DocKind::Other);
}

#[tokio::test]
async fn an_unsupported_kind_is_said() {
    let (engine, mem) = rig();
    put(&mem, "mem:///d/a.exe", b"MZ\x90\0").await;
    let got = text_of(&engine, "mem:///d/a.exe", 10_000).await;
    assert!(matches!(got, Err(Unread::Unsupported)), "{got:?}");
}

#[tokio::test]
async fn cancel_stops_a_long_extraction() {
    let (engine, mem) = rig();
    put(&mem, "mem:///d/a.txt", b"hola").await;
    mem.faults()
        .set_latency_per_op(Some(Duration::from_hours(1)));
    let cancel = CancellationToken::new();
    let stop = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(50)).await;
        stop.cancel();
    });
    let got = tokio::time::timeout(
        Duration::from_secs(10),
        engine.extract_text(&vp("mem:///d/a.txt"), 10_000, &cancel),
    )
    .await
    .expect("cancel ends it");
    assert!(matches!(got, Err(Error::Cancelled)), "{got:?}");
}
