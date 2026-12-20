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
