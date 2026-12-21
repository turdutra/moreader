//! Reading the pages of a comic archive (ADR 0012): zip (`.cbz`), tar (`.cbt`), 7z (`.cb7`) and
//! RAR (`.cbr`), found out by their first bytes, not by the extension (a `.cbr` that is really a
//! zip is common).
//!
//! [`ComicArchive::open`] reads only the directory of the archive: the image entries in natural
//! order, `ComicInfo.xml` (if any) and nothing else. A page is then read by index. Everything is
//! bounded by [`crate::limits`]: the number of entries, the declared sizes (a zip-bomb check),
//! and the bytes actually produced when an entry is read, whatever the entry claims.
//!
//! Zip and tar are random access: [`ComicArchive::read_page`] reads one page. 7z and RAR are
//! usually *solid* (one compressed stream): reading page 40 means decoding pages 0 to 39 first.
//! [`ComicArchive::extract_pages`] decodes the archive once, writing each page to a file, which
//! is what the server does for those two formats (and caches).

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

use crate::limits::{
    BOMB_RATIO_MIN_BYTES, MAX_ARCHIVE_ENTRIES, MAX_ARCHIVE_UNCOMPRESSED_BYTES,
    MAX_COMIC_INFO_BYTES, MAX_COMIC_PAGES, MAX_COMPRESSION_RATIO, MAX_PAGE_BYTES,
};
use crate::util::{catch_panic, natural_cmp};

/// How the archive is packed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveFormat {
    Zip,
    Tar,
    SevenZ,
    Rar,
}

impl ArchiveFormat {
    /// Whether one page can be read without decoding the ones before it.
    pub fn random_access(self) -> bool {
        matches!(self, Self::Zip | Self::Tar)
    }

    /// Recognise the format from the first bytes of the file (and, for tar, byte 257).
    pub fn sniff(file: &mut File) -> std::io::Result<Option<Self>> {
        let mut head = [0u8; 512];
        file.seek(SeekFrom::Start(0))?;
        let mut filled = 0;
        while filled < head.len() {
            let n = file.read(&mut head[filled..])?;
            if n == 0 {
                break;
            }
            filled += n;
        }
        file.seek(SeekFrom::Start(0))?;
        let head = &head[..filled];
        Ok(
            if head.starts_with(b"PK\x03\x04") || head.starts_with(b"PK\x05\x06") {
                Some(Self::Zip)
            } else if head.starts_with(b"Rar!\x1a\x07") {
                Some(Self::Rar)
            } else if head.starts_with(&[b'7', b'z', 0xBC, 0xAF, 0x27, 0x1C]) {
                Some(Self::SevenZ)
            } else if head.len() >= 262 && &head[257..262] == b"ustar" {
                Some(Self::Tar)
            } else {
                None
            },
        )
    }
}

/// One image page of an archive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    /// The path inside the archive, with `/` separators.
    pub name: String,
    /// The size the archive declares for the page when unpacked.
    pub size: u64,
    /// Where the backend finds it (an entry index, or a position in the entry list).
    id: usize,
}

/// The kind of image a page name says, as a MIME type. `None` for names that are not images.
pub fn image_mime(name: &str) -> Option<&'static str> {
    let ext = name.rsplit_once('.')?.1.to_ascii_lowercase();
    Some(match ext.as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "gif" => "image/gif",
        _ => return None,
    })
}

/// True for an entry that is a page of the comic: an image that is not hidden, not in
/// `__MACOSX`, not a thumbnail database. `name` uses `/` separators.
pub fn is_page_name(name: &str) -> bool {
    if image_mime(name).is_none() {
        return false;
    }
    !name.split('/').any(|part| {
        part.starts_with('.')
            || part.eq_ignore_ascii_case("__MACOSX")
            || part.eq_ignore_ascii_case("thumbs.db")
    })
}

fn is_comic_info_name(name: &str) -> bool {
    let last = name.rsplit('/').next().unwrap_or(name);
    last.eq_ignore_ascii_case("comicinfo.xml") && !name.split('/').any(|p| p == "__MACOSX")
}

/// The path with `\` turned into `/` (zips made on Windows) and no leading `./` or `/`.
fn normalise_name(raw: &str) -> String {
    let n = raw.replace('\\', "/");
    n.trim_start_matches("./")
        .trim_start_matches('/')
        .to_owned()
}

/// What a backend lists for each entry.
struct RawEntry {
    name: String,
    size: u64,
    id: usize,
    is_file: bool,
}

enum Inner {
    Zip(zip::ZipArchive<File>),
    /// Data offsets of the entries, indexed by `Page::id`.
    Tar {
        file: File,
        spans: Vec<(u64, u64)>,
    },
    SevenZ {
        file: File,
    },
    Rar(Box<rars::Archive>),
}

/// Why [`ComicArchive::extract_pages`] stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExtractError {
    /// The pages add up to more than the caller allowed.
    TooLarge,
    /// The archive cannot be decoded or a page cannot be written.
    Failed(String),
}

impl From<String> for ExtractError {
    fn from(why: String) -> Self {
        Self::Failed(why)
    }
}

impl From<&str> for ExtractError {
    fn from(why: &str) -> Self {
        Self::Failed(why.to_owned())
    }
}

/// An open comic archive: its pages in reading order.
pub struct ComicArchive {
    format: ArchiveFormat,
    pages: Vec<Page>,
    comic_info: Option<Vec<u8>>,
    inner: Inner,
}

impl std::fmt::Debug for ComicArchive {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ComicArchive")
            .field("format", &self.format)
            .field("pages", &self.pages.len())
            .finish()
    }
}

/// Read up to `cap` bytes from `reader`; an entry that has more is an error (its declared size
/// lied, or it is a bomb).
fn read_capped(reader: &mut dyn Read, cap: u64) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    reader
        .take(cap + 1)
        .read_to_end(&mut out)
        .map_err(|e| format!("cannot read an entry: {e}"))?;
    if out.len() as u64 > cap {
        return Err(format!("an entry is larger than {cap} bytes"));
    }
    Ok(out)
}

impl ComicArchive {
    /// Open the archive in `file` (from the start) and list its pages. Parser panics become
    /// errors. `Ok(None)` when the file is not an archive format moreader knows.
    pub fn open(mut file: File) -> Result<Option<Self>, String> {
        let archive_len = file
            .metadata()
            .map_err(|e| format!("cannot read the file: {e}"))?
            .len();
        let Some(format) =
            ArchiveFormat::sniff(&mut file).map_err(|e| format!("cannot read the file: {e}"))?
        else {
            return Ok(None);
        };
        catch_panic("archive parser", move || {
            Self::open_inner(file, format, archive_len)
        })
        .map(Some)
    }

    fn open_inner(file: File, format: ArchiveFormat, archive_len: u64) -> Result<Self, String> {
        let (mut entries, mut inner) = match format {
            ArchiveFormat::Zip => list_zip(file)?,
            ArchiveFormat::Tar => list_tar(file)?,
            ArchiveFormat::SevenZ => list_7z(file)?,
            ArchiveFormat::Rar => list_rar(file)?,
        };
        if entries.len() > MAX_ARCHIVE_ENTRIES {
            return Err(format!(
                "archive has more than {MAX_ARCHIVE_ENTRIES} entries"
            ));
        }
        // Zip-bomb checks on what the directory declares.
        let declared: u64 = entries
            .iter()
            .filter(|e| e.is_file)
            .fold(0u64, |sum, e| sum.saturating_add(e.size));
        if declared > MAX_ARCHIVE_UNCOMPRESSED_BYTES {
            return Err(format!(
                "archive unpacks to more than {MAX_ARCHIVE_UNCOMPRESSED_BYTES} bytes"
            ));
        }
        if declared > BOMB_RATIO_MIN_BYTES && declared / archive_len.max(1) > MAX_COMPRESSION_RATIO
        {
            return Err("archive compresses far better than images do (a zip bomb?)".into());
        }
        if let Some(big) = entries
            .iter()
            .find(|e| e.is_file && e.size > MAX_PAGE_BYTES)
        {
            // A page that large is refused at read time too; for one that is not even an image
            // (a big data file) the archive is still a comic.
            if is_page_name(&big.name) {
                return Err(format!(
                    "page {:?} is larger than {} MiB",
                    big.name,
                    MAX_PAGE_BYTES >> 20
                ));
            }
        }

        let mut pages: Vec<Page> = entries
            .iter()
            .filter(|e| e.is_file && is_page_name(&e.name))
            .map(|e| Page {
                name: e.name.clone(),
                size: e.size,
                id: e.id,
            })
            .collect();
        if pages.len() > MAX_COMIC_PAGES {
            return Err(format!("comic has more than {MAX_COMIC_PAGES} pages"));
        }
        pages.sort_by(|a, b| natural_cmp(&a.name, &b.name).then_with(|| a.id.cmp(&b.id)));

        // ComicInfo.xml: the one closest to the root.
        entries.sort_by_key(|e| e.name.matches('/').count());
        let info_entry = entries
            .iter()
            .find(|e| e.is_file && is_comic_info_name(&e.name) && e.size <= MAX_COMIC_INFO_BYTES);
        let comic_info = match info_entry {
            Some(e) => read_entry(&mut inner, e.id)
                .ok()
                .filter(|b| b.len() as u64 <= MAX_COMIC_INFO_BYTES),
            None => None,
        };
        Ok(Self {
            format,
            pages,
            comic_info,
            inner,
        })
    }

    pub fn format(&self) -> ArchiveFormat {
        self.format
    }

    /// The image pages in reading order (natural sort of their paths).
    pub fn pages(&self) -> &[Page] {
        &self.pages
    }

    /// The bytes of `ComicInfo.xml`, if the archive has one.
    pub fn comic_info(&self) -> Option<&[u8]> {
        self.comic_info.as_deref()
    }

    /// Read page `index` (0-based). For 7z and RAR this decodes what comes before it.
    pub fn read_page(&mut self, index: usize) -> Result<Vec<u8>, String> {
        let page = self
            .pages
            .get(index)
            .ok_or_else(|| format!("no page {index}"))?
            .clone();
        let inner = &mut self.inner;
        catch_panic("archive parser", move || {
            read_entry_capped(inner, page.id, MAX_PAGE_BYTES)
        })
    }

    /// Decode the whole archive once and write page `i` to `dest(i)` for every page (files that
    /// already exist are overwritten). The cheap way to read many pages of a solid archive.
    /// Pages are written through a temporary name and renamed, so a half-written page is never
    /// seen under its final name. They are not synced to disk: they are a cache.
    ///
    /// At most `max_total` bytes are written, whatever the archive declares; the page that would
    /// pass it is not kept and the answer is [`ExtractError::TooLarge`]. Pages written before
    /// stay: the caller removes them.
    pub fn extract_pages(
        &mut self,
        max_total: u64,
        dest: &dyn Fn(usize) -> std::path::PathBuf,
    ) -> Result<(), ExtractError> {
        let wanted: Vec<(usize, usize)> = self
            .pages
            .iter()
            .enumerate()
            .map(|(i, p)| (p.id, i))
            .collect();
        let inner = &mut self.inner;
        // `catch_panic` speaks strings: the outer layer is the panic, the inner the extraction.
        catch_panic("archive parser", move || {
            Ok(extract_all(inner, &wanted, max_total, dest))
        })
        .map_err(ExtractError::Failed)?
    }
}

fn read_entry(inner: &mut Inner, id: usize) -> Result<Vec<u8>, String> {
    read_entry_capped(inner, id, MAX_COMIC_INFO_BYTES)
}

fn read_entry_capped(inner: &mut Inner, id: usize, cap: u64) -> Result<Vec<u8>, String> {
    match inner {
        Inner::Zip(zip) => {
            let mut entry = zip
                .by_index(id)
                .map_err(|e| format!("cannot read zip entry: {e}"))?;
            read_capped(&mut entry, cap)
        }
        Inner::Tar { file, spans } => {
            let (offset, size) = *spans.get(id).ok_or("no such tar entry")?;
            if size > cap {
                return Err(format!("an entry is larger than {cap} bytes"));
            }
            let mut f = file.try_clone().map_err(|e| e.to_string())?;
            f.seek(SeekFrom::Start(offset))
                .map_err(|e| format!("cannot read tar entry: {e}"))?;
            read_capped(&mut f.take(size), cap)
        }
        Inner::SevenZ { file } => {
            let mut out: Option<Result<Vec<u8>, String>> = None;
            let mut reader = sevenz_reader(file)?;
            let mut at = 0usize;
            reader
                .for_each_entries(|_entry, data| {
                    if at == id {
                        out = Some(read_capped(data, cap));
                        at += 1;
                        return Ok(false);
                    }
                    at += 1;
                    Ok(true)
                })
                .map_err(|e| format!("cannot read 7z entry: {e}"))?;
            out.unwrap_or_else(|| Err("no such 7z entry".into()))
        }
        Inner::Rar(archive) => {
            let mut reader = archive
                .open_member(id, rar_options())
                .map_err(|e| format!("cannot read rar entry: {e}"))?;
            read_capped(&mut reader, cap)
        }
    }
}

fn extract_all(
    inner: &mut Inner,
    wanted: &[(usize, usize)],
    max_total: u64,
    dest: &dyn Fn(usize) -> std::path::PathBuf,
) -> Result<(), ExtractError> {
    let mut written = 0u64;
    let mut write = |reader: &mut dyn Read, page: usize| -> Result<(), ExtractError> {
        let room = max_total.saturating_sub(written);
        let cap = MAX_PAGE_BYTES.min(room);
        let path = dest(page);
        let tmp = path.with_extension("tmp");
        let result = (|| {
            let mut out = File::create(&tmp).map_err(|e| format!("cannot write a page: {e}"))?;
            let copied = std::io::copy(&mut reader.take(cap + 1), &mut out)
                .map_err(|e| format!("cannot extract an entry: {e}"))?;
            if copied > cap {
                return Err(if copied > MAX_PAGE_BYTES {
                    ExtractError::Failed(format!(
                        "a page is larger than {} MiB",
                        MAX_PAGE_BYTES >> 20
                    ))
                } else {
                    ExtractError::TooLarge
                });
            }
            std::fs::rename(&tmp, &path).map_err(|e| format!("cannot write a page: {e}"))?;
            Ok(copied)
        })();
        match result {
            Ok(copied) => {
                written += copied;
                Ok(())
            }
            Err(e) => {
                let _ = std::fs::remove_file(&tmp);
                Err(e)
            }
        }
    };
    match inner {
        Inner::Zip(zip) => {
            for &(id, page) in wanted {
                let mut entry = zip
                    .by_index(id)
                    .map_err(|e| format!("cannot read zip entry: {e}"))?;
                write(&mut entry, page)?;
            }
            Ok(())
        }
        Inner::Tar { file, spans } => {
            for &(id, page) in wanted {
                let (offset, size) = *spans.get(id).ok_or("no such tar entry")?;
                let mut f = file.try_clone().map_err(|e| e.to_string())?;
                f.seek(SeekFrom::Start(offset)).map_err(|e| e.to_string())?;
                write(&mut f.take(size), page)?;
            }
            Ok(())
        }
        Inner::SevenZ { file } => {
            let by_id: std::collections::HashMap<usize, usize> = wanted.iter().copied().collect();
            let mut reader = sevenz_reader(file)?;
            let mut at = 0usize;
            let mut failure: Option<ExtractError> = None;
            reader
                .for_each_entries(|_entry, data| {
                    // `false` only skips the rest of the current block: stop writing for good.
                    if failure.is_some() {
                        return Ok(false);
                    }
                    let here = at;
                    at += 1;
                    if let Some(&page) = by_id.get(&here)
                        && let Err(e) = write(data, page)
                    {
                        failure = Some(e);
                        return Ok(false);
                    }
                    Ok(true)
                })
                .map_err(|e| format!("cannot read 7z entry: {e}"))?;
            failure.map_or(Ok(()), Err)
        }
        Inner::Rar(archive) => {
            // One decoder session for all pages: opening them one by one would decode the whole
            // solid stream again for each. It holds one finished page (and one in its queue).
            let ids: Vec<usize> = wanted.iter().map(|w| w.0).collect();
            let page_of: std::collections::HashMap<usize, usize> = wanted.iter().copied().collect();
            let items = archive
                .read_members_iter(&ids, rar_options())
                .map_err(|e| format!("cannot read rar entry: {e}"))?;
            for item in items {
                let (id, bytes) = item.map_err(|e| format!("cannot read rar entry: {e}"))?;
                if let Some(&page) = page_of.get(&id) {
                    write(&mut std::io::Cursor::new(bytes), page)?;
                }
            }
            Ok(())
        }
    }
}

fn list_zip(file: File) -> Result<(Vec<RawEntry>, Inner), String> {
    let mut zip = zip::ZipArchive::new(file).map_err(|e| format!("cannot read zip: {e}"))?;
    if zip.len() > MAX_ARCHIVE_ENTRIES {
        return Err(format!(
            "archive has more than {MAX_ARCHIVE_ENTRIES} entries"
        ));
    }
    let mut entries = Vec::with_capacity(zip.len());
    for i in 0..zip.len() {
        let entry = zip
            .by_index_raw(i)
            .map_err(|e| format!("cannot read zip entry: {e}"))?;
        let Ok(name) = entry.name() else { continue };
        entries.push(RawEntry {
            name: normalise_name(&name),
            size: entry.size(),
            id: i,
            is_file: entry.is_file(),
        });
    }
    Ok((entries, Inner::Zip(zip)))
}

fn list_tar(file: File) -> Result<(Vec<RawEntry>, Inner), String> {
    let mut reader = file.try_clone().map_err(|e| e.to_string())?;
    let mut archive = tar::Archive::new(&mut reader);
    let mut entries = Vec::new();
    let mut spans = Vec::new();
    let listing = archive
        .entries_with_seek()
        .map_err(|e| format!("cannot read tar: {e}"))?;
    for entry in listing {
        let entry = entry.map_err(|e| format!("cannot read tar entry: {e}"))?;
        if entries.len() >= MAX_ARCHIVE_ENTRIES {
            return Err(format!(
                "archive has more than {MAX_ARCHIVE_ENTRIES} entries"
            ));
        }
        let name = entry.path().map_err(|e| format!("bad tar path: {e}"))?;
        let size = entry.size();
        let is_file = entry.header().entry_type().is_file();
        spans.push((entry.raw_file_position(), size));
        entries.push(RawEntry {
            name: normalise_name(&name.to_string_lossy()),
            size,
            id: spans.len() - 1,
            is_file,
        });
    }
    Ok((entries, Inner::Tar { file, spans }))
}

/// The most memory (KiB) the 7z reader may use for headers and decoder dictionaries: 256 MiB. A
/// 7z that asks for a bigger LZMA dictionary is refused instead of exhausting the server.
const SEVENZ_MEMORY_LIMIT_KB: usize = 256 * 1024;

fn sevenz_reader(file: &File) -> Result<sevenz_rust2::ArchiveReader<File>, String> {
    let mut f = file.try_clone().map_err(|e| e.to_string())?;
    f.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
    sevenz_rust2::ArchiveReader::new_with_memory_limit(
        f,
        sevenz_rust2::Password::empty(),
        SEVENZ_MEMORY_LIMIT_KB,
    )
    .map_err(|e| format!("cannot read 7z: {e}"))
}

fn list_7z(file: File) -> Result<(Vec<RawEntry>, Inner), String> {
    let reader = sevenz_reader(&file)?;
    let files = &reader.archive().files;
    if files.len() > MAX_ARCHIVE_ENTRIES {
        return Err(format!(
            "archive has more than {MAX_ARCHIVE_ENTRIES} entries"
        ));
    }
    let entries = files
        .iter()
        .enumerate()
        .map(|(i, f)| RawEntry {
            name: normalise_name(f.name()),
            size: f.size(),
            id: i,
            is_file: !f.is_directory() && f.has_stream(),
        })
        .collect();
    drop(reader);
    Ok((entries, Inner::SevenZ { file }))
}

fn rar_options() -> rars::ArchiveReadOptions<'static> {
    rars::ArchiveReadOptions::new()
        .with_max_member_output_bytes(MAX_PAGE_BYTES)
        .with_max_total_output_bytes(MAX_ARCHIVE_UNCOMPRESSED_BYTES)
        .with_max_rar50_dictionary_bytes(256 * 1024 * 1024)
        .with_threads(1)
}

fn list_rar(file: File) -> Result<(Vec<RawEntry>, Inner), String> {
    let options = rars::ArchiveReadOptions::new()
        .with_max_header_count(MAX_ARCHIVE_ENTRIES as u64 * 2)
        .with_max_header_bytes(64 * 1024 * 1024);
    let archive = rars::ArchiveReader::read_reader_with_options(file, options)
        .map_err(|e| format!("cannot read rar: {e}"))?;
    let mut entries = Vec::new();
    for (i, member) in archive.members().enumerate() {
        if entries.len() >= MAX_ARCHIVE_ENTRIES {
            return Err(format!(
                "archive has more than {MAX_ARCHIVE_ENTRIES} entries"
            ));
        }
        let meta = &member.meta;
        if meta.is_encrypted {
            return Err("the RAR archive is password protected".into());
        }
        entries.push(RawEntry {
            name: normalise_name(&meta.name_lossy()),
            size: meta.unpacked_size,
            id: i,
            is_file: meta.has_payload() && !meta.is_redirection,
        });
    }
    Ok((entries, Inner::Rar(Box::new(archive))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{page_bytes, write_7z, write_rar, write_tar, write_zip};
    use std::path::Path;

    /// One comic in every format, with pages out of natural order and junk entries around them.
    fn entries() -> Vec<(String, Vec<u8>)> {
        vec![
            ("ch1/page10.png".into(), page_bytes(10)),
            ("ch1/page2.png".into(), page_bytes(2)),
            ("ch1/page1.PNG".into(), page_bytes(1)),
            ("ch0/cover.jpg".into(), page_bytes(0)),
            ("__MACOSX/ch1/._page1.png".into(), b"junk".to_vec()),
            ("ch1/.hidden.png".into(), b"junk".to_vec()),
            ("ch1/Thumbs.db".into(), b"junk".to_vec()),
            ("notes.txt".into(), b"notes".to_vec()),
            (
                "ComicInfo.xml".into(),
                b"<ComicInfo><Series>S</Series></ComicInfo>".to_vec(),
            ),
        ]
    }

    fn borrowed(e: &[(String, Vec<u8>)]) -> Vec<(&str, &[u8])> {
        e.iter().map(|(n, d)| (n.as_str(), d.as_slice())).collect()
    }

    fn open(path: &Path) -> ComicArchive {
        ComicArchive::open(File::open(path).unwrap())
            .unwrap()
            .unwrap()
    }

    fn check_every_format(
        name: &str,
        write: impl Fn(&Path, &[(&str, &[u8])]),
        format: ArchiveFormat,
    ) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(name);
        let e = entries();
        write(&path, &borrowed(&e));
        let mut archive = open(&path);
        assert_eq!(archive.format(), format);
        let names: Vec<&str> = archive.pages().iter().map(|p| p.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "ch0/cover.jpg",
                "ch1/page1.PNG",
                "ch1/page2.png",
                "ch1/page10.png"
            ],
            "natural order, junk left out ({format:?})"
        );
        assert_eq!(archive.pages()[1].size, page_bytes(1).len() as u64);
        assert_eq!(
            archive.comic_info(),
            Some(&b"<ComicInfo><Series>S</Series></ComicInfo>"[..]),
            "{format:?}"
        );
        for (i, n) in [0u32, 1, 2, 10].into_iter().enumerate() {
            assert_eq!(
                archive.read_page(i).unwrap(),
                page_bytes(n),
                "{format:?} page {i}"
            );
        }
        assert!(archive.read_page(4).is_err());

        // Extracting everything at once gives the same pages.
        let out = dir.path().join("out");
        std::fs::create_dir(&out).unwrap();
        archive
            .extract_pages(u64::MAX, &|i| out.join(format!("{i:05}")))
            .unwrap();
        for (i, n) in [0u32, 1, 2, 10].into_iter().enumerate() {
            assert_eq!(
                std::fs::read(out.join(format!("{i:05}"))).unwrap(),
                page_bytes(n),
                "{format:?} extracted page {i}"
            );
        }
        assert_eq!(
            std::fs::read_dir(&out).unwrap().count(),
            4,
            "no temporary files left"
        );
    }

    #[test]
    fn zip_pages_are_listed_in_natural_order_and_read() {
        check_every_format("a.cbz", write_zip, ArchiveFormat::Zip);
    }

    #[test]
    fn tar_pages_are_listed_in_natural_order_and_read() {
        check_every_format("a.cbt", write_tar, ArchiveFormat::Tar);
    }

    #[test]
    fn seven_z_pages_are_listed_in_natural_order_and_read() {
        check_every_format("a.cb7", write_7z, ArchiveFormat::SevenZ);
    }

    #[test]
    fn rar_pages_are_listed_in_natural_order_and_read() {
        check_every_format("a.cbr", |p, e| write_rar(p, e, false), ArchiveFormat::Rar);
        check_every_format(
            "solid.cbr",
            |p, e| write_rar(p, e, true),
            ArchiveFormat::Rar,
        );
    }

    #[test]
    fn a_solid_archive_with_many_pages_is_extracted_in_one_pass() {
        // Pages that compress a little, so the solid stream is real work to decode.
        let dir = tempfile::tempdir().unwrap();
        let pages: Vec<(String, Vec<u8>)> = (0..120u32)
            .map(|i| {
                let mut data = page_bytes(i);
                data.extend((0..30_000u32).map(|n| (n.wrapping_mul(i + 7) >> 3) as u8));
                (format!("{i:04}.png"), data)
            })
            .collect();
        let entries: Vec<(&str, &[u8])> = pages
            .iter()
            .map(|(n, d)| (n.as_str(), d.as_slice()))
            .collect();
        for (name, write) in [
            (
                "solid.cbr",
                (|p: &Path, e: &[(&str, &[u8])]| write_rar(p, e, true))
                    as fn(&Path, &[(&str, &[u8])]),
            ),
            ("solid.cb7", write_7z),
        ] {
            let path = dir.path().join(name);
            write(&path, &entries);
            let mut archive = open(&path);
            assert_eq!(archive.pages().len(), 120);
            let out = dir.path().join(format!("out-{name}"));
            std::fs::create_dir(&out).unwrap();
            let started = std::time::Instant::now();
            archive
                .extract_pages(u64::MAX, &|i| out.join(format!("{i:05}")))
                .unwrap();
            assert!(
                started.elapsed() < std::time::Duration::from_secs(30),
                "{name}: {:?}",
                started.elapsed()
            );
            for (i, (_, data)) in pages.iter().enumerate() {
                assert_eq!(
                    &std::fs::read(out.join(format!("{i:05}"))).unwrap(),
                    data,
                    "{name} {i}"
                );
            }
        }
    }

    #[test]
    fn the_format_comes_from_the_content_not_the_extension() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("really-a-zip.cbr");
        write_zip(
            &path,
            &[("1.png", &page_bytes(1)), ("2.png", &page_bytes(2))],
        );
        assert_eq!(open(&path).format(), ArchiveFormat::Zip);
        let text = dir.path().join("x.cbz");
        std::fs::write(&text, b"just text, not an archive").unwrap();
        assert!(
            ComicArchive::open(File::open(&text).unwrap())
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn windows_paths_and_dot_slash_are_normalised() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("w.cbz");
        write_zip(
            &path,
            &[
                (".\\ch\\2.png", &page_bytes(2)),
                ("ch\\10.png", &page_bytes(10)),
                ("/ch/1.png", &page_bytes(1)),
            ],
        );
        let archive = open(&path);
        let names: Vec<&str> = archive.pages().iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["ch/1.png", "ch/2.png", "ch/10.png"]);
    }

    #[test]
    fn an_archive_with_no_images_has_no_pages() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("docs.zip");
        write_zip(&path, &[("a.txt", b"a"), ("b.epub", b"b")]);
        assert!(open(&path).pages().is_empty());
    }

    #[test]
    fn broken_and_hostile_archives_are_errors_not_panics() {
        let dir = tempfile::tempdir().unwrap();
        // Cut in the middle.
        let full = dir.path().join("full.cbz");
        write_zip(
            &full,
            &[("1.png", &page_bytes(1)), ("2.png", &page_bytes(2))],
        );
        let bytes = std::fs::read(&full).unwrap();
        for (name, cut) in [("cut1.cbz", bytes.len() / 2), ("cut2.cbz", 10)] {
            let path = dir.path().join(name);
            std::fs::write(&path, &bytes[..cut]).unwrap();
            let opened = ComicArchive::open(File::open(&path).unwrap());
            assert!(!matches!(opened, Ok(Some(_))), "{name}");
        }
        // Magic bytes followed by noise, for every format.
        for (name, head) in [
            ("noise.rar", &b"Rar!\x1a\x07\x01\x00"[..]),
            ("noise.7z", &[b'7', b'z', 0xBC, 0xAF, 0x27, 0x1C, 0, 4][..]),
            ("noise.zip", b"PK\x03\x04"),
        ] {
            let path = dir.path().join(name);
            let mut data = head.to_vec();
            data.extend(std::iter::repeat_n(0xAB, 300));
            std::fs::write(&path, data).unwrap();
            assert!(
                !matches!(ComicArchive::open(File::open(&path).unwrap()), Ok(Some(_))),
                "{name}"
            );
        }
        // A zip with too many entries.
        let many = dir.path().join("many.cbz");
        let names: Vec<String> = (0..MAX_ARCHIVE_ENTRIES + 1)
            .map(|i| format!("{i:06}.png"))
            .collect();
        let list: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), &b""[..])).collect();
        write_zip(&many, &list);
        let err = ComicArchive::open(File::open(&many).unwrap()).unwrap_err();
        assert!(err.contains("more than"), "{err}");
    }

    #[test]
    fn a_zip_that_declares_far_more_than_it_holds_is_refused() {
        // Highly compressible content: 300 MB of zeros in a few KB of deflate.
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bomb.cbz");
        let mut zip = zip::ZipWriter::new(File::create(&path).unwrap());
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .large_file(true);
        zip.start_file("big.png", opts).unwrap();
        let chunk = vec![0u8; 1024 * 1024];
        for _ in 0..300 {
            zip.write_all(&chunk).unwrap();
        }
        zip.finish().unwrap();
        assert!(std::fs::metadata(&path).unwrap().len() < 1024 * 1024);
        let err = ComicArchive::open(File::open(&path).unwrap()).unwrap_err();
        assert!(err.contains("zip bomb"), "{err}");
    }

    #[test]
    fn a_page_is_cut_off_at_the_cap_whatever_the_archive_declares() {
        let mut data = std::io::Cursor::new(vec![7u8; 1000]);
        assert_eq!(read_capped(&mut data, 1000).unwrap().len(), 1000);
        let mut data = std::io::Cursor::new(vec![7u8; 1001]);
        assert!(read_capped(&mut data, 1000).unwrap_err().contains("larger"));
    }

    #[test]
    fn a_page_over_32_mib_is_refused_by_name() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("big.cbt");
        let big = vec![0u8; usize::try_from(MAX_PAGE_BYTES).unwrap() + 1];
        write_tar(&path, &[("1.png", &page_bytes(1)), ("2.png", &big)]);
        let err = ComicArchive::open(File::open(&path).unwrap()).unwrap_err();
        assert!(err.contains("2.png") && err.contains("32 MiB"), "{err}");
    }

    #[test]
    fn extraction_stops_at_the_total_it_was_given() {
        let dir = tempfile::tempdir().unwrap();
        let pages: Vec<(String, Vec<u8>)> = (0..4)
            .map(|i| (format!("{i}.png"), vec![u8::try_from(i).unwrap(); 1000]))
            .collect();
        let entries: Vec<(&str, &[u8])> = pages
            .iter()
            .map(|(n, d)| (n.as_str(), d.as_slice()))
            .collect();
        for (name, write) in [
            (
                "a.cbr",
                (|p: &Path, e: &[(&str, &[u8])]| write_rar(p, e, true))
                    as fn(&Path, &[(&str, &[u8])]),
            ),
            ("a.cb7", write_7z),
            ("a.cbz", write_zip),
            ("a.cbt", write_tar),
        ] {
            let path = dir.path().join(name);
            write(&path, &entries);
            let out = dir.path().join(format!("out-{name}"));
            std::fs::create_dir(&out).unwrap();
            let dest = |i: usize| out.join(format!("{i:05}"));
            assert_eq!(
                open(&path).extract_pages(2500, &dest),
                Err(ExtractError::TooLarge),
                "{name}"
            );
            let written: u64 = std::fs::read_dir(&out)
                .unwrap()
                .map(|e| e.unwrap().metadata().unwrap().len())
                .sum();
            assert!(written <= 2500, "{name}: {written} bytes on disk");
            open(&path).extract_pages(4000, &dest).unwrap();
            assert_eq!(std::fs::read_dir(&out).unwrap().count(), 4, "{name}");
        }
    }

    #[test]
    fn names_decide_what_is_a_page() {
        for ok in [
            "1.jpg",
            "a/b/2.JPEG",
            "x.webp",
            "x.avif",
            "x.gif",
            "ch 1/001.png",
        ] {
            assert!(is_page_name(ok), "{ok}");
        }
        for bad in [
            "x.txt",
            "x.bmp",
            ".1.jpg",
            "a/.1.jpg",
            "__MACOSX/1.jpg",
            "a/__macosx/1.jpg",
            "thumbs.db",
            "a/Thumbs.db",
            "noext",
            "",
        ] {
            assert!(!is_page_name(bad), "{bad}");
        }
        assert_eq!(image_mime("a.JPG"), Some("image/jpeg"));
        assert_eq!(image_mime("a.txt"), None);
    }
}
