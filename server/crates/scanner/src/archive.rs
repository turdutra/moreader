//! Reading the pages of a comic archive (ADR 0012): zip (`.cbz`), tar (`.cbt`), 7z (`.cb7`) and
//! RAR (`.cbr`), found out by their first bytes, not by the extension (a `.cbr` that is really a
//! zip is common).
//!
//! [`ComicArchive::open`] reads only the directory of the archive: the image entries in natural
//! order and nothing else. A page is then read by index, `ComicInfo.xml` when it is asked for.
//! Everything is bounded by [`crate::limits`]: the number of entries, the declared sizes (a
//! zip-bomb check), and the bytes actually produced when an entry is read, whatever the entry
//! claims.
//!
//! What opening costs (ADR 0037; a library may be on a disk that turns, where each jump takes
//! about 10 ms):
//!
//! - **zip**: the first bytes, and the central directory at the end. The headers in front of the
//!   entries are not looked at.
//! - **7z**: the same, its directory is at the end too.
//! - **tar and RAR** have no directory: the headers are read one by one, all over the file.
//!
//! Zip and tar are random access: [`ComicArchive::read_page`] reads one page, and
//! [`Page::place`] says where it is, so that whoever kept it can read the page with
//! [`read_place`] and without opening the archive again. 7z and RAR are usually *solid* (one
//! compressed stream): reading page 40 means decoding pages 0 to 39 first.
//! [`ComicArchive::extract_pages`] decodes the archive once, writing each page to a file, which
//! is what the server does for those two formats (and caches).
//!
//! What is believed in a zip: the central directory says which entries there are, and their
//! names, sizes, compression and checksums. The local header of an entry only says where its bytes
//! begin. Whether what comes out is the page is settled by its size and checksum.

use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};

use serde::{Deserialize, Serialize};

use crate::limits::{
    BOMB_RATIO_MIN_BYTES, MAX_ARCHIVE_ENTRIES, MAX_ARCHIVE_UNCOMPRESSED_BYTES,
    MAX_COMIC_INFO_BYTES, MAX_COMIC_PAGES, MAX_COMPRESSION_RATIO, MAX_PAGE_BYTES,
};
use crate::util::{catch_panic, natural_cmp};

/// How the archive is packed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Page {
    /// The path inside the archive, with `/` separators.
    pub name: String,
    /// The size the archive declares for the page when unpacked.
    pub size: u64,
    /// Where its bytes are, for [`read_place`]. `None`: it can only be read through the archive.
    pub place: Option<Place>,
    /// The CRC-32 of the page as the directory (zip, 7z) or the header (RAR) gives it. `None`:
    /// the archive has none (tar, RAR5 with another hash). What repeated pages are found by
    /// (ADR 0039 slice 13).
    #[serde(default)]
    pub crc32: Option<u32>,
    /// Where the backend finds it (an entry index, or a position in the entry list).
    #[serde(skip)]
    id: usize,
}

/// Where the bytes of a page are in the archive file. Only true for the very file it was read
/// from: who keeps it must also keep what tells that file from another one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Place {
    /// `size` bytes at `at`, as they are (tar).
    Plain { at: u64, size: u64 },
    /// An entry of a zip that is stored or deflated, as its central directory describes it.
    Zip {
        /// Where the local header starts.
        header: u64,
        /// The compressed size.
        packed: u64,
        size: u64,
        crc32: u32,
        deflated: bool,
    },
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
    place: Option<Place>,
    crc32: Option<u32>,
}

/// What reads the entries that have no [`Place`].
enum Inner {
    Zip(zip::ZipArchive<Window<File>>),
    /// Every entry of a tar has a place.
    Tar,
    SevenZ,
    Rar(Box<rars::Archive>),
}

/// How much [`Window`] reads at once. The central directory of a comic of 200 pages has about
/// 20 KB: it comes in one read with the end of the file.
const WINDOW: u64 = 64 * 1024;

/// The fixed part of a zip entry's local header.
const LOCAL_HEADER: u64 = 30;

/// A reader that keeps the last [`WINDOW`] bytes it read, also when it is told to go somewhere
/// else and back: looking for the end of a zip and reading its directory jumps back and forth in
/// the last few KB of the file. Near the end it reads the last [`WINDOW`] bytes at once.
struct Window<R> {
    inner: R,
    len: u64,
    pos: u64,
    /// Where `kept` starts in the file.
    start: u64,
    kept: Vec<u8>,
}

impl<R: Read + Seek> Window<R> {
    fn new(inner: R, len: u64) -> Self {
        Self {
            inner,
            len,
            pos: 0,
            start: 0,
            kept: Vec::new(),
        }
    }
}

impl<R: Read + Seek> Read for Window<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let kept = |w: &Self| {
            let skip = usize::try_from(w.pos.checked_sub(w.start)?).ok()?;
            (skip < w.kept.len()).then_some(skip)
        };
        let skip = match kept(self) {
            Some(skip) => skip,
            None if self.pos >= self.len || buf.is_empty() => return Ok(0),
            None => {
                self.start = self.pos.min(self.len.saturating_sub(WINDOW));
                self.kept.clear();
                // In one read, not in growing steps.
                let most = WINDOW.min(self.len - self.start);
                self.kept.reserve_exact(usize::try_from(most).unwrap_or(0));
                self.inner.seek(SeekFrom::Start(self.start))?;
                (&mut self.inner).take(WINDOW).read_to_end(&mut self.kept)?;
                match kept(self) {
                    Some(skip) => skip,
                    None => return Ok(0), // the file became shorter
                }
            }
        };
        let there = &self.kept[skip..];
        let n = there.len().min(buf.len());
        buf[..n].copy_from_slice(&there[..n]);
        self.pos += n as u64;
        Ok(n)
    }
}

impl<R> Seek for Window<R> {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        let pos = match to {
            SeekFrom::Start(at) => Some(at),
            SeekFrom::End(by) => self.len.checked_add_signed(by),
            SeekFrom::Current(by) => self.pos.checked_add_signed(by),
        };
        self.pos = pos.ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::InvalidInput, "a seek before the start")
        })?;
        Ok(self.pos)
    }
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
    /// The entry of `ComicInfo.xml`.
    comic_info: Option<(usize, Option<Place>)>,
    file: File,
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
    read_capped_into(Vec::new(), reader, cap)
}

fn read_capped_into(mut out: Vec<u8>, reader: &mut dyn Read, cap: u64) -> Result<Vec<u8>, String> {
    reader
        .take(cap + 1)
        .read_to_end(&mut out)
        .map_err(|e| format!("cannot read an entry: {e}"))?;
    if out.len() as u64 > cap {
        return Err(format!("an entry is larger than {cap} bytes"));
    }
    Ok(out)
}

/// Read the page at `place` of the archive in `file`: one jump on the disk. The same limits hold
/// as for [`ComicArchive::read_page`], whatever `place` says, and a page that is not there, or not
/// what the directory promised, is an error.
pub fn read_place(file: &File, place: &Place) -> Result<Vec<u8>, String> {
    catch_panic("archive parser", || {
        read_place_capped(file, place, MAX_PAGE_BYTES)
    })
}

fn read_place_capped(file: impl Read + Seek, place: &Place, cap: u64) -> Result<Vec<u8>, String> {
    let (at, size) = match *place {
        Place::Plain { at, size } => (at, size),
        Place::Zip { header, size, .. } => (header, size),
    };
    if size > cap {
        return Err(format!("an entry is larger than {cap} bytes"));
    }
    let cannot = |e: std::io::Error| format!("cannot read an entry: {e}");
    let mut reader = BufReader::with_capacity(64 * 1024, file);
    reader.seek(SeekFrom::Start(at)).map_err(cannot)?;
    // Memory for all of it at once: a buffer that grows as it fills ends up twice as big.
    let out = Vec::with_capacity(usize::try_from(size).unwrap_or(0));
    let out = match *place {
        Place::Plain { .. } => read_capped_into(out, &mut reader.take(size), size)?,
        Place::Zip {
            packed, deflated, ..
        } => {
            skip_local_header(&mut reader)?;
            let mut data = reader.take(packed);
            if deflated {
                let mut data = flate2::bufread::DeflateDecoder::new(data);
                read_capped_into(out, &mut data, size)?
            } else {
                read_capped_into(out, &mut data, size)?
            }
        }
    };
    if out.len() as u64 != size {
        return Err("an entry is shorter than the archive says".into());
    }
    if let Place::Zip { crc32, .. } = *place {
        let mut sum = flate2::Crc::new();
        sum.update(&out);
        if sum.sum() != crc32 {
            return Err("an entry is damaged: wrong checksum".into());
        }
    }
    Ok(out)
}

/// Go from the start of a zip entry's local header to its data. The header's own names and sizes
/// are not believed (many programs leave the sizes empty): only how long it is.
fn skip_local_header<R: Read + Seek>(reader: &mut BufReader<R>) -> Result<(), String> {
    let mut header = [0u8; LOCAL_HEADER as usize];
    reader
        .read_exact(&mut header)
        .map_err(|e| format!("cannot read zip entry: {e}"))?;
    if !header.starts_with(b"PK\x03\x04") {
        return Err("cannot read zip entry: it is not where the archive says".into());
    }
    let length = |at: usize| i64::from(u16::from_le_bytes([header[at], header[at + 1]]));
    // The name and the extra field.
    reader
        .seek_relative(length(26) + length(28))
        .map_err(|e| format!("cannot read zip entry: {e}"))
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
        let own = || file.try_clone().map_err(|e| e.to_string());
        let (mut entries, inner) = match format {
            ArchiveFormat::Zip => {
                let (entries, zip) = list_zip(own()?, archive_len)?;
                (entries, Inner::Zip(zip))
            }
            ArchiveFormat::Tar => list_tar(own()?)?,
            ArchiveFormat::SevenZ => list_7z(&file)?,
            ArchiveFormat::Rar => list_rar(own()?)?,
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

        // ComicInfo.xml: the one closest to the root.
        let comic_info = entries
            .iter()
            .filter(|e| e.is_file && is_comic_info_name(&e.name) && e.size <= MAX_COMIC_INFO_BYTES)
            .min_by_key(|e| e.name.matches('/').count())
            .map(|e| (e.id, e.place.clone()));

        entries.retain(|e| e.is_file && is_page_name(&e.name));
        if entries.len() > MAX_COMIC_PAGES {
            return Err(format!("comic has more than {MAX_COMIC_PAGES} pages"));
        }
        let mut pages: Vec<Page> = entries
            .into_iter()
            .map(|e| Page {
                name: e.name,
                size: e.size,
                place: e.place,
                // An empty entry's checksum says nothing.
                crc32: e.crc32.filter(|_| e.size > 0),
                id: e.id,
            })
            .collect();
        pages.sort_by(|a, b| natural_cmp(&a.name, &b.name).then_with(|| a.id.cmp(&b.id)));
        Ok(Self {
            format,
            pages,
            comic_info,
            file,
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

    /// The bytes of `ComicInfo.xml`, if the archive has one that can be read. Read when asked for:
    /// in a solid archive that means decoding what comes before it.
    pub fn comic_info(&mut self) -> Option<Vec<u8>> {
        let (id, place) = self.comic_info.clone()?;
        let Self { file, inner, .. } = self;
        catch_panic("archive parser", move || {
            read_entry(file, inner, id, place.as_ref(), MAX_COMIC_INFO_BYTES)
        })
        .ok()
    }

    /// Read page `index` (0-based). For 7z and RAR this decodes what comes before it.
    pub fn read_page(&mut self, index: usize) -> Result<Vec<u8>, String> {
        let Self {
            pages, file, inner, ..
        } = self;
        let page = pages.get(index).ok_or_else(|| format!("no page {index}"))?;
        catch_panic("archive parser", move || {
            read_entry(file, inner, page.id, page.place.as_ref(), MAX_PAGE_BYTES)
        })
    }

    /// Decode the whole archive once and write page `i` to `dest(i)` for every page (files that
    /// already exist are overwritten). The cheap way to read many pages of a solid archive.
    /// Pages are written through a temporary name and renamed, so a half-written page is never
    /// seen under its final name. They are not synced to disk: they are a cache.
    ///
    /// `written(i)` is called when page `i` is complete, in the order of the archive.
    ///
    /// At most `max_total` bytes are written, whatever the archive declares; the page that would
    /// pass it is not kept and the answer is [`ExtractError::TooLarge`]. Pages written before
    /// stay: the caller removes them.
    pub fn extract_pages(
        &mut self,
        max_total: u64,
        dest: &dyn Fn(usize) -> std::path::PathBuf,
        written: &dyn Fn(usize),
    ) -> Result<(), ExtractError> {
        // `catch_panic` speaks strings: the outer layer is the panic, the inner the extraction.
        catch_panic("archive parser", || {
            Ok(self.extract_all(max_total, dest, written))
        })
        .map_err(ExtractError::Failed)?
    }

    fn extract_all(
        &mut self,
        max_total: u64,
        dest: &dyn Fn(usize) -> std::path::PathBuf,
        written: &dyn Fn(usize),
    ) -> Result<(), ExtractError> {
        let mut total = 0u64;
        let mut write = |reader: &mut dyn Read, page: usize| -> Result<(), ExtractError> {
            total += write_page(reader, &dest(page), max_total.saturating_sub(total))?;
            written(page);
            Ok(())
        };
        let Self {
            pages, file, inner, ..
        } = self;
        // (entry, page)
        let wanted = pages.iter().enumerate().map(|(i, p)| (p.id, i));
        match inner {
            Inner::Zip(_) | Inner::Tar => {
                for (i, page) in pages.iter().enumerate() {
                    let place = page.place.as_ref();
                    let bytes = read_entry(file, inner, page.id, place, MAX_PAGE_BYTES)?;
                    write(&mut bytes.as_slice(), i)?;
                }
                Ok(())
            }
            Inner::SevenZ => {
                let by_id: std::collections::HashMap<usize, usize> = wanted.collect();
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
                let page_of: std::collections::HashMap<usize, usize> = wanted.collect();
                let ids: Vec<usize> = pages.iter().map(|p| p.id).collect();
                let items = archive
                    .read_members_iter(&ids, rar_options())
                    .map_err(|e| format!("cannot read rar entry: {e}"))?;
                for item in items {
                    let (id, bytes) = item.map_err(|e| format!("cannot read rar entry: {e}"))?;
                    if let Some(&page) = page_of.get(&id) {
                        write(&mut bytes.as_slice(), page)?;
                    }
                }
                Ok(())
            }
        }
    }
}

/// Write one extracted page to `path`, through a temporary name. Returns its size, which is at most
/// `room`.
fn write_page(
    reader: &mut dyn Read,
    path: &std::path::Path,
    room: u64,
) -> Result<u64, ExtractError> {
    let cap = MAX_PAGE_BYTES.min(room);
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
        std::fs::rename(&tmp, path).map_err(|e| format!("cannot write a page: {e}"))?;
        Ok(copied)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// Read an entry: from its place if that is known, else through the archive.
fn read_entry(
    file: &File,
    inner: &mut Inner,
    id: usize,
    place: Option<&Place>,
    cap: u64,
) -> Result<Vec<u8>, String> {
    if let Some(place) = place {
        return read_place_capped(file, place, cap);
    }
    match inner {
        Inner::Zip(zip) => {
            let mut entry = zip
                .by_index(id)
                .map_err(|e| format!("cannot read zip entry: {e}"))?;
            read_capped(&mut entry, cap)
        }
        Inner::Tar => Err("no such tar entry".into()),
        Inner::SevenZ => {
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

/// The entries of a zip from its central directory alone: the local headers are all over the file.
/// Of what they could say only one thing is needed here, whether the entry can be there at all, and
/// that the directory and the length of the file tell as well.
fn list_zip<R: Read + Seek>(
    file: R,
    archive_len: u64,
) -> Result<(Vec<RawEntry>, zip::ZipArchive<Window<R>>), String> {
    let zip = zip::ZipArchive::new(Window::new(file, archive_len))
        .map_err(|e| format!("cannot read zip: {e}"))?;
    if zip.len() > MAX_ARCHIVE_ENTRIES {
        return Err(format!(
            "archive has more than {MAX_ARCHIVE_ENTRIES} entries"
        ));
    }
    let mut entries = Vec::with_capacity(zip.len());
    for i in 0..zip.len() {
        let entry = zip
            .by_index_data(i)
            .map_err(|e| format!("cannot read zip entry: {e}"))?;
        let Ok(name) = entry.name() else { continue };
        let (header, packed) = (entry.header_start(), entry.compressed_size());
        if header
            .checked_add(LOCAL_HEADER)
            .and_then(|end| end.checked_add(packed))
            .is_none_or(|end| end > archive_len)
        {
            return Err("cannot read zip entry: the file ends before it (cut short?)".into());
        }
        let deflated = match entry.compression() {
            zip::CompressionMethod::Stored => Some(false),
            zip::CompressionMethod::Deflated => Some(true),
            _ => None,
        };
        entries.push(RawEntry {
            name: normalise_name(&name),
            size: entry.size(),
            id: i,
            is_file: entry.is_file(),
            place: deflated
                .filter(|_| !entry.encrypted())
                .map(|deflated| Place::Zip {
                    header,
                    packed,
                    size: entry.size(),
                    crc32: entry.crc32(),
                    deflated,
                }),
            crc32: Some(entry.crc32()),
        });
    }
    Ok((entries, zip))
}

fn list_tar(file: File) -> Result<(Vec<RawEntry>, Inner), String> {
    let mut archive = tar::Archive::new(file);
    let mut entries = Vec::new();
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
        entries.push(RawEntry {
            name: normalise_name(&name.to_string_lossy()),
            size,
            id: entries.len(),
            is_file,
            place: Some(Place::Plain {
                at: entry.raw_file_position(),
                size,
            }),
            crc32: None,
        });
    }
    Ok((entries, Inner::Tar))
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

fn list_7z(file: &File) -> Result<(Vec<RawEntry>, Inner), String> {
    let reader = sevenz_reader(file)?;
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
            place: None,
            crc32: f.has_crc.then(|| u32::try_from(f.crc).ok()).flatten(),
        })
        .collect();
    Ok((entries, Inner::SevenZ))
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
            place: None,
            crc32: member.crc32(),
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
        // Every format but tar says a checksum, and it is the page's.
        assert_eq!(
            archive.pages()[1].crc32,
            (format != ArchiveFormat::Tar).then(|| crc(&page_bytes(1))),
            "{format:?}"
        );
        assert_eq!(
            archive.comic_info().as_deref(),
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
            .extract_pages(u64::MAX, &|i| out.join(format!("{i:05}")), &|_| ())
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
                .extract_pages(u64::MAX, &|i| out.join(format!("{i:05}")), &|_| ())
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

    /// The reads that reach the file.
    #[derive(Default)]
    struct Reads {
        /// Reads that do not go on where the one before ended: what a disk has to move for.
        places: usize,
        bytes: usize,
        end: Option<u64>,
    }

    struct Counting<'a> {
        inner: std::io::Cursor<&'a [u8]>,
        reads: std::rc::Rc<std::cell::RefCell<Reads>>,
    }

    impl<'a> Counting<'a> {
        fn new(bytes: &'a [u8]) -> (Self, std::rc::Rc<std::cell::RefCell<Reads>>) {
            let reads = std::rc::Rc::<std::cell::RefCell<Reads>>::default();
            let inner = std::io::Cursor::new(bytes);
            let counting = Self {
                inner,
                reads: reads.clone(),
            };
            (counting, reads)
        }
    }

    impl Read for Counting<'_> {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let at = self.inner.position();
            let n = self.inner.read(buf)?;
            let mut reads = self.reads.borrow_mut();
            reads.places += usize::from(reads.end != Some(at));
            reads.bytes += n;
            reads.end = Some(at + n as u64);
            Ok(n)
        }
    }

    impl Seek for Counting<'_> {
        fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
            self.inner.seek(to)
        }
    }

    #[test]
    fn a_zip_is_listed_from_its_end_and_a_page_read_in_one_place() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("long.cbz");
        let pages: Vec<(String, Vec<u8>)> = (0..300u32)
            .map(|i| {
                let mut data = page_bytes(i);
                data.resize(40_000, 7);
                (format!("Chapter 1/page {i:04}.png"), data)
            })
            .collect();
        write_zip(&path, &borrowed(&pages));
        let bytes = std::fs::read(&path).unwrap();
        let len = bytes.len() as u64;

        let (file, reads) = Counting::new(&bytes);
        let (entries, _zip) = list_zip(file, len).unwrap();
        assert_eq!(entries.len(), 300);
        assert_eq!(
            reads.borrow().places,
            1,
            "the end and the directory at once"
        );
        assert!(reads.borrow().bytes as u64 <= WINDOW);

        for i in [0, 150, 299] {
            let (file, reads) = Counting::new(&bytes);
            let place = entries[i].place.as_ref().unwrap();
            assert_eq!(
                read_place_capped(file, place, MAX_PAGE_BYTES).unwrap(),
                pages[i].1
            );
            assert_eq!(reads.borrow().places, 1, "page {i}");
            assert!(reads.borrow().bytes <= 40_000 + 64 * 1024, "page {i}");
        }

        // A directory that is longer than the window is read piece by piece, front to back.
        let many: Vec<(String, Vec<u8>)> = (0..5000)
            .map(|i| (format!("a rather long folder name/{i:05}.png"), vec![1]))
            .collect();
        write_zip(&path, &borrowed(&many));
        let bytes = std::fs::read(&path).unwrap();
        let (file, reads) = Counting::new(&bytes);
        assert_eq!(list_zip(file, bytes.len() as u64).unwrap().0.len(), 5000);
        assert!(reads.borrow().places <= 3, "{}", reads.borrow().places);
        assert!(reads.borrow().bytes < 700_000, "{}", reads.borrow().bytes);
    }

    #[test]
    fn a_window_reads_like_the_file_it_covers() {
        let bytes: Vec<u8> = (0..200_000u32).map(|n| ((n * 31) >> 3) as u8).collect();
        let len = bytes.len() as u64;
        let mut window = Window::new(std::io::Cursor::new(&bytes), len);
        let mut buf = vec![0u8; 700];
        for at in [
            199_990u64, 0, 65_530, 65_536, 140_000, 135_500, 100, 199_300,
        ] {
            window.seek(SeekFrom::Start(at)).unwrap();
            let want = &bytes[usize::try_from(at).unwrap()..];
            let want = &want[..want.len().min(700)];
            window.read_exact(&mut buf[..want.len()]).unwrap();
            assert_eq!(&buf[..want.len()], want, "at {at}");
        }
        assert_eq!(window.seek(SeekFrom::End(-10)).unwrap(), len - 10);
        assert_eq!(window.seek(SeekFrom::Current(-5)).unwrap(), len - 15);
        assert_eq!(window.read(&mut buf).unwrap(), 15);
        assert_eq!(window.read(&mut buf).unwrap(), 0, "the end");
        window.seek(SeekFrom::Start(len + 5)).unwrap();
        assert_eq!(window.read(&mut buf).unwrap(), 0, "past the end");
        assert!(window.seek(SeekFrom::End(-200_001)).is_err());
        // The file became shorter after its length was asked for.
        let mut window = Window::new(std::io::Cursor::new(&bytes[..10]), len);
        window.seek(SeekFrom::Start(500)).unwrap();
        assert_eq!(window.read(&mut buf).unwrap(), 0);
    }

    /// One entry of a zip made by hand, to say what no honest program would.
    #[derive(Clone)]
    struct Entry {
        name: &'static str,
        method: u16,
        /// The bytes as they are in the file.
        packed: Vec<u8>,
        size: u64,
        crc: u32,
        flags: u16,
        /// What the local header says instead: name, method, sizes; and its extra field's length.
        local: (&'static str, u16, u32),
        local_extra: u16,
        /// Sizes and place in a ZIP64 field of the directory.
        zip64: bool,
        /// Added to the place in the directory.
        shift: u64,
    }

    fn crc(data: &[u8]) -> u32 {
        let mut crc = flate2::Crc::new();
        crc.update(data);
        crc.sum()
    }

    impl Entry {
        fn new(name: &'static str, data: &[u8]) -> Self {
            Self {
                name,
                method: 0,
                packed: data.to_vec(),
                size: data.len() as u64,
                crc: crc(data),
                flags: 0,
                local: (name, 0, u32::try_from(data.len()).unwrap()),
                local_extra: 0,
                zip64: false,
                shift: 0,
            }
        }
    }

    fn zip_by_hand(entries: &[Entry]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut directory = Vec::new();
        for e in entries {
            let header = out.len() as u64 + e.shift;
            let (name, method, size) = e.local;
            out.extend(b"PK\x03\x04\x14\0");
            out.extend(e.flags.to_le_bytes());
            out.extend(method.to_le_bytes());
            out.extend([0; 8]);
            out.extend(size.to_le_bytes());
            out.extend(size.to_le_bytes());
            out.extend(u16::try_from(name.len()).unwrap().to_le_bytes());
            out.extend(e.local_extra.to_le_bytes());
            out.extend(name.as_bytes());
            out.extend(vec![0; usize::from(e.local_extra)]);
            out.extend(&e.packed);

            let packed = e.packed.len() as u64;
            let mut extra = Vec::new();
            let mut field = |value: u64| {
                if e.zip64 {
                    extra.extend(value.to_le_bytes());
                    u32::MAX
                } else {
                    u32::try_from(value).unwrap()
                }
            };
            let (size32, packed32, header32) = (field(e.size), field(packed), field(header));
            if e.zip64 {
                let mut tagged = vec![1, 0, 24, 0];
                tagged.append(&mut extra);
                extra = tagged;
            }
            directory.extend(b"PK\x01\x02\x2d\0\x2d\0");
            directory.extend(e.flags.to_le_bytes());
            directory.extend(e.method.to_le_bytes());
            directory.extend([0; 4]);
            directory.extend(e.crc.to_le_bytes());
            directory.extend(packed32.to_le_bytes());
            directory.extend(size32.to_le_bytes());
            directory.extend(u16::try_from(e.name.len()).unwrap().to_le_bytes());
            directory.extend(u16::try_from(extra.len()).unwrap().to_le_bytes());
            directory.extend([0; 10]);
            directory.extend(header32.to_le_bytes());
            directory.extend(e.name.as_bytes());
            directory.extend(extra);
        }
        let count = u16::try_from(entries.len()).unwrap().to_le_bytes();
        let at = u32::try_from(out.len()).unwrap();
        let length = u32::try_from(directory.len()).unwrap();
        out.extend(directory);
        out.extend(b"PK\x05\x06\0\0\0\0");
        out.extend(count);
        out.extend(count);
        out.extend(length.to_le_bytes());
        out.extend(at.to_le_bytes());
        out.extend([0, 0]);
        out
    }

    fn open_zip_by_hand(entries: &[Entry]) -> Result<ComicArchive, String> {
        let mut file = tempfile::tempfile().unwrap();
        std::io::Write::write_all(&mut file, &zip_by_hand(entries)).unwrap();
        ComicArchive::open(file).map(Option::unwrap)
    }

    #[test]
    fn a_zip_is_what_its_directory_says_not_its_local_headers() {
        let page = |n| page_bytes(n);
        let packed = {
            let mut e = flate2::write::DeflateEncoder::new(Vec::new(), Default::default());
            std::io::Write::write_all(&mut e, &page(3)).unwrap();
            e.finish().unwrap()
        };
        let entries = [
            // A local header with no sizes, as programs write that stream (they follow the data),
            // and with more in it than the directory has.
            Entry {
                local: ("1.png", 0, 0),
                local_extra: 77,
                flags: 8,
                ..Entry::new("1.png", &page(1))
            },
            // Another name, another method and another size than in the directory.
            Entry {
                local: ("../../etc/passwd", 8, 5),
                ..Entry::new("2.png", &page(2))
            },
            Entry {
                method: 8,
                packed,
                local: ("3.png", 0, 1),
                ..Entry::new("3.png", &page(3))
            },
            Entry {
                zip64: true,
                ..Entry::new("4.png", &page(4))
            },
        ];
        let mut archive = open_zip_by_hand(&entries).unwrap();
        let names: Vec<&str> = archive.pages().iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["1.png", "2.png", "3.png", "4.png"]);
        for (i, n) in (1..=4).enumerate() {
            assert!(archive.pages()[i].place.is_some());
            assert_eq!(archive.read_page(i).unwrap(), page(n), "page {n}");
            // The zip crate, asked the usual way, says the same.
            let Inner::Zip(zip) = &mut archive.inner else {
                panic!("not a zip")
            };
            let mut there = Vec::new();
            zip.by_index(i).unwrap().read_to_end(&mut there).unwrap();
            assert_eq!(there, page(n));
        }
        assert_eq!(archive.pages()[3].size, page(4).len() as u64);
    }

    #[test]
    fn a_damaged_page_is_an_error_and_the_others_are_read() {
        let good = Entry::new("1.png", &page_bytes(1));
        let with = |bad: Entry| {
            let mut archive = open_zip_by_hand(&[good.clone(), bad]).unwrap();
            assert_eq!(archive.pages().len(), 2);
            assert_eq!(archive.read_page(0).unwrap(), page_bytes(1));
            archive.read_page(1).unwrap_err()
        };
        let page = || Entry::new("2.png", &page_bytes(2));
        for (what, bad, says) in [
            ("checksum", Entry { crc: 1, ..page() }, "checksum"),
            (
                "not a header there",
                Entry { shift: 1, ..page() },
                "not where",
            ),
            (
                "less than it says",
                Entry {
                    size: 5000,
                    ..page()
                },
                "shorter",
            ),
            ("more than it says", Entry { size: 3, ..page() }, "larger"),
            (
                "not deflated",
                Entry {
                    method: 8,
                    ..page()
                },
                "cannot read",
            ),
            ("encrypted", Entry { flags: 1, ..page() }, "assword"),
            (
                "unknown method",
                Entry {
                    method: 77,
                    ..page()
                },
                "not supported",
            ),
        ] {
            let error = with(bad);
            assert!(error.contains(says), "{what}: {error}");
        }
    }

    #[test]
    fn a_zip_whose_directory_points_past_its_end_is_refused() {
        // The last one nearly leaves the numbers (the first entry has less than 1000 bytes).
        assert!(page_bytes(1).len() < 900);
        for shift in [100_000, u64::from(u32::MAX), u64::MAX - 1000] {
            let bad = Entry {
                zip64: true,
                shift,
                ..Entry::new("2.png", &page_bytes(2))
            };
            let error = open_zip_by_hand(&[Entry::new("1.png", &page_bytes(1)), bad]).unwrap_err();
            assert!(error.contains("zip"), "{shift}: {error}");
        }
        // A page of more than 32 MiB, or a bomb, is refused by what the directory says.
        let huge = Entry {
            size: MAX_PAGE_BYTES + 1,
            ..Entry::new("2.png", b"x")
        };
        let error = open_zip_by_hand(std::slice::from_ref(&huge)).unwrap_err();
        assert!(error.contains("32 MiB"), "{error}");
        let bomb = Entry {
            name: "x.bin",
            size: BOMB_RATIO_MIN_BYTES * 2,
            ..huge
        };
        let error = open_zip_by_hand(&[bomb]).unwrap_err();
        assert!(error.contains("zip bomb"), "{error}");
    }

    #[test]
    fn a_place_is_checked_when_it_is_read() {
        let bytes = page_bytes(9);
        let mut file = tempfile::tempfile().unwrap();
        std::io::Write::write_all(&mut file, &bytes).unwrap();
        let size = bytes.len() as u64;
        let read = |at, size| read_place(&file, &Place::Plain { at, size });
        assert_eq!(read(0, size).unwrap(), bytes);
        assert_eq!(read(2, 3).unwrap(), bytes[2..5]);
        // Kept for another file, or made up.
        for (at, size) in [(1, size), (size, 1), (u64::MAX, 1), (0, MAX_PAGE_BYTES + 1)] {
            assert!(read(at, size).is_err(), "{at} {size}");
        }
        let entry = Place::Zip {
            header: 0,
            packed: 4,
            size: 4,
            crc32: 0,
            deflated: false,
        };
        assert!(read_place(&file, &entry).unwrap_err().contains("not where"));
    }

    #[test]
    fn comic_info_is_read_only_when_it_is_asked_for() {
        // It cannot be read: the pages do not mind.
        let info = Entry {
            crc: 1,
            ..Entry::new("ComicInfo.xml", b"<ComicInfo/>")
        };
        let mut archive = open_zip_by_hand(&[info, Entry::new("1.png", &page_bytes(1))]).unwrap();
        assert_eq!(archive.pages().len(), 1);
        assert_eq!(archive.comic_info(), None);
        // The one closest to the root wins.
        let mut archive = open_zip_by_hand(&[
            Entry::new("a/b/ComicInfo.xml", b"deep"),
            Entry::new("a/ComicInfo.xml", b"near"),
            Entry::new("a/1.png", &page_bytes(1)),
        ])
        .unwrap();
        assert_eq!(archive.comic_info().as_deref(), Some(&b"near"[..]));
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
                open(&path).extract_pages(2500, &dest, &|_| ()),
                Err(ExtractError::TooLarge),
                "{name}"
            );
            let written: u64 = std::fs::read_dir(&out)
                .unwrap()
                .map(|e| e.unwrap().metadata().unwrap().len())
                .sum();
            assert!(written <= 2500, "{name}: {written} bytes on disk");
            open(&path).extract_pages(4000, &dest, &|_| ()).unwrap();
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
