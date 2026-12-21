//! Builders for tiny valid test files: EPUB (zip), MP3 (silence + ID3v2 tags), PDF.

use lofty::config::WriteOptions;
use lofty::picture::{MimeType, Picture, PictureType};
use lofty::tag::{Accessor, Tag, TagExt, TagType};
use lopdf::{Document, Object, Stream, dictionary};
use std::fs;
use std::io::Write;
use std::path::Path;

/// 1x1 PNG.
pub const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xff, 0xff, 0x3f,
    0x00, 0x05, 0xfe, 0x02, 0xfe, 0xdc, 0xcc, 0x59, 0xe7, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e,
    0x44, 0xae, 0x42, 0x60, 0x82,
];

/// The image a cover refers to, read as ingest reads it.
pub fn cover_bytes(cover: &crate::Cover) -> Vec<u8> {
    match &cover.source {
        crate::CoverSource::Embedded { path, kind } => {
            crate::read_cover(*kind, path).unwrap().unwrap().bytes
        }
        crate::CoverSource::Path(path) => fs::read(path).unwrap(),
    }
}

/// Writes a minimal EPUB 3 whose `<metadata>` body is `metadata_xml`. `with_cover` adds a
/// manifest image with the `cover-image` property.
pub fn write_epub(path: &Path, metadata_xml: &str, with_cover: bool) {
    write_epub_inner(path, metadata_xml, with_cover.then_some(PNG));
}

/// Like [`write_epub`] with a cover image of the given bytes (declared as a PNG).
pub fn write_epub_with_cover_bytes(path: &Path, metadata_xml: &str, cover: &[u8]) {
    write_epub_inner(path, metadata_xml, Some(cover));
}

/// Writes a zip (stored, no compression) with the given entries.
pub fn write_zip(path: &Path, entries: &[(&str, &[u8])]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    let mut zip = zip::ZipWriter::new(fs::File::create(path).unwrap());
    let opts =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, data) in entries {
        zip.start_file(*name, opts).unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap();
}

fn write_epub_inner(path: &Path, metadata_xml: &str, cover: Option<&[u8]>) {
    let with_cover = cover.is_some();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    let cover_item = if with_cover {
        r#"<item id="cover" href="cover.png" media-type="image/png" properties="cover-image"/>"#
    } else {
        ""
    };
    let opf = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
<metadata xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:opf="http://www.idpf.org/2007/opf">
{metadata_xml}
</metadata>
<manifest>
<item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>
<item id="c1" href="c1.xhtml" media-type="application/xhtml+xml"/>
{cover_item}
</manifest>
<spine><itemref idref="c1"/></spine>
</package>"#
    );
    let xhtml = r#"<?xml version="1.0" encoding="UTF-8"?><html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><head><title>x</title></head><body><nav epub:type="toc"><ol><li><a href="c1.xhtml">One</a></li></ol></nav><p>Hello</p></body></html>"#;
    let container = r#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#;

    let file = fs::File::create(path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let opts =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let mut add = |name: &str, data: &[u8]| {
        zip.start_file(name, opts).unwrap();
        zip.write_all(data).unwrap();
    };
    add("mimetype", b"application/epub+zip");
    add("META-INF/container.xml", container.as_bytes());
    add("OEBPS/content.opf", opf.as_bytes());
    add("OEBPS/nav.xhtml", xhtml.as_bytes());
    add("OEBPS/c1.xhtml", xhtml.as_bytes());
    if with_cover {
        add("OEBPS/cover.png", cover.unwrap());
    }
    zip.finish().unwrap();
}

/// A valid MPEG-1 Layer III stream of about 0.3 s of silence, tagged with ID3v2.
pub fn write_mp3(
    path: &Path,
    album: Option<&str>,
    track: Option<u32>,
    title: Option<&str>,
    artist: Option<&str>,
) {
    write_mp3_with_picture(path, album, track, title, artist, None);
}

/// Like [`write_mp3`], with an embedded front-cover picture of the given bytes.
pub fn write_mp3_with_picture(
    path: &Path,
    album: Option<&str>,
    track: Option<u32>,
    title: Option<&str>,
    artist: Option<&str>,
    picture: Option<&[u8]>,
) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    // 128 kbps, 44.1 kHz, no padding: 417 bytes per frame.
    let mut data = Vec::new();
    for _ in 0..12 {
        let mut frame = vec![0u8; 417];
        frame[..4].copy_from_slice(&[0xFF, 0xFB, 0x90, 0x00]);
        data.extend_from_slice(&frame);
    }
    fs::write(path, data).unwrap();

    let mut tag = Tag::new(TagType::Id3v2);
    if let Some(a) = album {
        tag.set_album(a.to_string());
    }
    if let Some(t) = track {
        tag.set_track(t);
    }
    if let Some(t) = title {
        tag.set_title(t.to_string());
    }
    if let Some(a) = artist {
        tag.set_artist(a.to_string());
    }
    if let Some(data) = picture {
        tag.push_picture(
            Picture::unchecked(data.to_vec())
                .pic_type(PictureType::CoverFront)
                .mime_type(MimeType::Png)
                .build(),
        );
    }
    if !tag.is_empty() {
        tag.save_to_path(path, WriteOptions::default()).unwrap();
    }
}

/// Builds a tiny valid PDF with `pages` empty pages and the given Info entries.
pub fn make_pdf(path: &Path, pages: u32, title: Option<&str>, author: Option<&str>) {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let mut kids = Vec::new();
    for _ in 0..pages {
        let content = doc.add_object(Stream::new(dictionary! {}, Vec::new()));
        let page = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), 200.into(), 200.into()],
            "Contents" => content,
        });
        kids.push(Object::Reference(page));
    }
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => kids,
            "Count" => pages,
        }),
    );
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog);
    let mut info = dictionary! {};
    if let Some(t) = title {
        info.set("Title", Object::string_literal(t));
    }
    if let Some(a) = author {
        info.set("Author", Object::string_literal(a));
    }
    let info_id = doc.add_object(info);
    doc.trailer.set("Info", info_id);
    doc.save(path).unwrap();
}

/// A valid PDF of about `padding` bytes made as a **sparse** file: one unused stream object whose
/// body is a hole, so it takes almost no disk. Catalog, page tree and Info come before it, the
/// cross-reference table after it, as in a real scanned book.
pub fn write_sparse_pdf(path: &Path, pages: u32, title: &str, author: &str, padding: u64) {
    use std::io::{Seek, SeekFrom};
    let mut file = fs::File::create(path).unwrap();
    let mut offsets = Vec::new();
    let mut at = 0u64;
    let put = |file: &mut fs::File, at: &mut u64, text: String| {
        file.write_all(text.as_bytes()).unwrap();
        *at += text.len() as u64;
    };
    put(&mut file, &mut at, "%PDF-1.5\n".to_string());
    offsets.push(at);
    put(
        &mut file,
        &mut at,
        "1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n".to_string(),
    );
    offsets.push(at);
    put(
        &mut file,
        &mut at,
        format!("2 0 obj\n<< /Type /Pages /Kids [] /Count {pages} >>\nendobj\n"),
    );
    offsets.push(at);
    put(
        &mut file,
        &mut at,
        format!("3 0 obj\n<< /Title ({title}) /Author ({author}) >>\nendobj\n"),
    );
    offsets.push(at);
    put(
        &mut file,
        &mut at,
        format!("4 0 obj\n<< /Length {padding} >>\nstream\n"),
    );
    at += padding;
    file.seek(SeekFrom::Start(at)).unwrap();
    put(&mut file, &mut at, "\nendstream\nendobj\n".to_string());
    let xref = at;
    let mut table = String::from("xref\n0 5\n0000000000 65535 f \n");
    for offset in &offsets {
        table.push_str(&format!("{offset:010} 00000 n \n"));
    }
    table.push_str(&format!(
        "trailer\n<< /Size 5 /Root 1 0 R /Info 3 0 R >>\nstartxref\n{xref}\n%%EOF\n"
    ));
    put(&mut file, &mut at, table);
}

/// What [`write_mobi`] puts in the file.
#[derive(Default)]
pub struct MobiSpec<'a> {
    pub title: &'a str,
    pub authors: &'a [&'a str],
    pub publisher: Option<&'a str>,
    pub description: Option<&'a str>,
    pub isbn: Option<&'a str>,
    pub asin: Option<&'a str>,
    pub subject: Option<&'a str>,
    pub language: Option<&'a str>,
    /// An image, stored as the record `first_image_index` points the cover offset at.
    pub cover: Option<&'a [u8]>,
    /// The PalmDOC header says the text is encrypted (DRM).
    pub encrypted: bool,
}

/// Writes a tiny MOBI: a PalmDB header, record 0 (PalmDOC header, MOBI header, EXTH records,
/// title), one text record and, if given, a cover image record. The text is not compressed or
/// meaningful: only what the scanner reads (the headers and the cover) is real.
pub fn write_mobi(path: &Path, spec: &MobiSpec<'_>) {
    fn be32(out: &mut Vec<u8>, v: u32) {
        out.extend_from_slice(&v.to_be_bytes());
    }
    fn be16(out: &mut Vec<u8>, v: u16) {
        out.extend_from_slice(&v.to_be_bytes());
    }
    let mut exth_records: Vec<(u32, Vec<u8>)> = Vec::new();
    for a in spec.authors {
        exth_records.push((100, a.as_bytes().to_vec()));
    }
    for (id, v) in [
        (101, spec.publisher),
        (103, spec.description),
        (104, spec.isbn),
        (105, spec.subject),
        (113, spec.asin),
        (524, spec.language),
    ] {
        if let Some(v) = v {
            exth_records.push((id, v.as_bytes().to_vec()));
        }
    }
    if spec.cover.is_some() {
        exth_records.push((201, 0u32.to_be_bytes().to_vec()));
    }
    let mut exth = Vec::new();
    exth.extend_from_slice(b"EXTH");
    let exth_len: u32 = 12
        + exth_records
            .iter()
            .map(|(_, d)| 8 + d.len() as u32)
            .sum::<u32>();
    be32(&mut exth, exth_len);
    be32(&mut exth, exth_records.len() as u32);
    for (id, data) in &exth_records {
        be32(&mut exth, *id);
        be32(&mut exth, 8 + data.len() as u32);
        exth.extend_from_slice(data);
    }
    while exth.len() % 4 != 0 {
        exth.push(0);
    }

    let record_count: u16 = if spec.cover.is_some() { 3 } else { 2 };
    let text = b"Call me Ishmael.".to_vec();
    let name_offset = 16 + 232 + exth.len() as u32;

    let mut rec0 = Vec::new();
    // PalmDOC header.
    be16(&mut rec0, 1); // no compression
    be16(&mut rec0, 0);
    be32(&mut rec0, text.len() as u32);
    be16(&mut rec0, 1); // text records
    be16(&mut rec0, 4096);
    be16(&mut rec0, if spec.encrypted { 2 } else { 0 });
    be16(&mut rec0, 0);
    // MOBI header, 232 bytes.
    rec0.extend_from_slice(b"MOBI");
    be32(&mut rec0, 232);
    be32(&mut rec0, 2); // type: book
    be32(&mut rec0, 65001); // UTF-8
    be32(&mut rec0, 1234); // id
    be32(&mut rec0, 6); // version
    for _ in 0..4 {
        be32(&mut rec0, 0xFFFF_FFFF);
    }
    for _ in 0..6 {
        be32(&mut rec0, 0xFFFF_FFFF);
    }
    be32(&mut rec0, 2); // first non-book record
    be32(&mut rec0, name_offset);
    be32(&mut rec0, spec.title.len() as u32);
    be16(&mut rec0, 0);
    rec0.push(0); // locale
    rec0.push(9); // language: English
    be32(&mut rec0, 0);
    be32(&mut rec0, 0);
    be32(&mut rec0, 6);
    be32(&mut rec0, 2); // first image record
    for _ in 0..4 {
        be32(&mut rec0, 0);
    }
    be32(&mut rec0, 0x40); // EXTH present
    rec0.extend_from_slice(&[0u8; 32]);
    be32(&mut rec0, 0xFFFF_FFFF);
    be32(&mut rec0, if spec.encrypted { 0 } else { 0xFFFF_FFFF }); // drm_offset
    be32(&mut rec0, if spec.encrypted { 1 } else { 0 }); // drm_count
    be32(&mut rec0, 0);
    be32(&mut rec0, 0);
    rec0.extend_from_slice(&[0u8; 8]);
    be16(&mut rec0, 1);
    be16(&mut rec0, 1);
    be32(&mut rec0, 1);
    be32(&mut rec0, 0xFFFF_FFFF);
    be32(&mut rec0, 1);
    be32(&mut rec0, 0xFFFF_FFFF);
    be32(&mut rec0, 1);
    rec0.extend_from_slice(&[0u8; 8]);
    be32(&mut rec0, 0xFFFF_FFFF);
    be32(&mut rec0, 0);
    be32(&mut rec0, 0xFFFF_FFFF);
    be32(&mut rec0, 0xFFFF_FFFF);
    be32(&mut rec0, 0);
    be32(&mut rec0, 0xFFFF_FFFF);
    assert_eq!(rec0.len(), 16 + 232, "the MOBI header is 232 bytes");
    rec0.extend_from_slice(&exth);
    rec0.extend_from_slice(spec.title.as_bytes());
    while rec0.len() % 4 != 0 {
        rec0.push(0);
    }

    let mut records: Vec<Vec<u8>> = vec![rec0, text];
    if let Some(cover) = spec.cover {
        records.push(cover.to_vec());
    }
    let mut out = Vec::new();
    let mut name = b"test-book".to_vec();
    name.resize(32, 0);
    out.extend_from_slice(&name);
    be16(&mut out, 0);
    be16(&mut out, 0);
    for _ in 0..6 {
        be32(&mut out, 0);
    }
    out.extend_from_slice(b"BOOK");
    out.extend_from_slice(b"MOBI");
    be32(&mut out, 0);
    be32(&mut out, 0);
    be16(&mut out, record_count);
    assert_eq!(out.len(), 78);
    let mut offset = 78 + 8 * u32::from(record_count) + 2;
    for (i, r) in records.iter().enumerate() {
        be32(&mut out, offset);
        be32(&mut out, 2 * i as u32);
        offset += r.len() as u32;
    }
    be16(&mut out, 0);
    for r in &records {
        out.extend_from_slice(r);
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, out).unwrap();
}

/// A distinct, valid 1x1 PNG for each `n` (a marker is appended after the image data, which
/// decoders ignore), so tests can tell which page they got.
pub fn page_bytes(n: u32) -> Vec<u8> {
    let mut bytes = PNG.to_vec();
    bytes.extend_from_slice(format!("page-{n}").as_bytes());
    bytes
}

/// Writes a plain (ustar) tar with the given entries.
pub fn write_tar(path: &Path, entries: &[(&str, &[u8])]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    let mut builder = tar::Builder::new(fs::File::create(path).unwrap());
    for (name, data) in entries {
        let mut header = tar::Header::new_gnu();
        header.set_size(data.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        builder.append_data(&mut header, name, *data).unwrap();
    }
    builder.finish().unwrap();
}

/// Writes a 7z with the given entries (LZMA2, one solid block).
pub fn write_7z(path: &Path, entries: &[(&str, &[u8])]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    let mut writer = sevenz_rust2::ArchiveWriter::create(path).unwrap();
    for (name, data) in entries {
        writer
            .push_archive_entry(
                sevenz_rust2::ArchiveEntry::new_file(name),
                Some(std::io::Cursor::new(data.to_vec())),
            )
            .unwrap();
    }
    writer.finish().unwrap();
}

/// Writes a RAR 5 archive (compressed, solid if asked) with the given entries.
pub fn write_rar(path: &Path, entries: &[(&str, &[u8])], solid: bool) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    let mut builder = rars::Builder::new(rars::ArchiveVersion::Rar50).solid(solid);
    for (name, data) in entries {
        builder
            .add_bytes(name.as_bytes().to_vec(), data.to_vec(), None, None)
            .unwrap();
    }
    fs::write(path, builder.to_bytes().unwrap()).unwrap();
}
