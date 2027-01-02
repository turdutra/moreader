//! Comics and manga (ADR 0012): what the scanner makes of an archive or a folder of images.
//!
//! The metadata comes, field by field, from `ComicInfo.xml` inside the archive, then from the
//! name of the file, then from the names of the folders above it ([`crate::comicname`]). A file
//! is grouped into a series by the first of: the ComicInfo `Series`, the series in the file
//! name, the folder (only for a file whose own name has a number but no series, such as
//! `Chapter 3.cbz`, or a special such as `Omake.cbz`). Two series that merely share a folder
//! therefore stay two series.

use std::fs::File;
use std::path::Path;

#[cfg(test)]
use domain::ReadingDirection;
use domain::repeated::{Content, noted};

use crate::archive::{ComicArchive, Page, image_mime, is_page_name};
use crate::comicinfo::{self, ComicInfo};
use crate::comicname::{self, ComicName, FolderRole};
use crate::fingerprint::CHUNK;
use crate::limits::{MAX_COVER_BYTES, MAX_FOLDER_IMAGES, MAX_PAGE_BYTES};
use crate::model::{ComicMeta, Cover, CoverImage, CoverSource, Metadata, Person, Series};
use crate::util::natural_cmp;

/// What was read from a comic archive.
#[derive(Debug)]
pub struct ArchiveRead {
    /// The kind of image the cover page is; `None` when no page can be the cover. Its bytes are read
    /// when they are wanted ([`read_archive_cover`]).
    pub cover: Option<String>,
    /// The checksums of the first and last pages (ADR 0039 slice 13).
    pub marks: Vec<(u32, Content)>,
    pub info: Option<ComicInfo>,
    /// A problem with `ComicInfo.xml` (the archive is still a comic).
    pub info_error: Option<String>,
    pub page_count: u32,
}

/// Open the archive at `path`: its directory, and `ComicInfo.xml` parsed. No page is read.
/// An error when the file is not a readable archive of a known format, or has no images.
pub fn read_archive(path: &Path) -> Result<ArchiveRead, String> {
    let (archive, info, info_error) = open_archive(path)?;
    let pages = archive.pages();
    Ok(ArchiveRead {
        cover: cover_pages(&archive, info.as_ref())
            .into_iter()
            .find_map(|index| cover_mime(&pages[index]))
            .map(str::to_owned),
        marks: noted(pages.iter().map(|page| {
            page.crc32.map(|crc32| Content {
                crc32,
                size: page.size,
            })
        })),
        info,
        info_error,
        page_count: u32::try_from(pages.len()).unwrap_or(u32::MAX),
    })
}

/// The cover of the archive at `path`: the page `ComicInfo.xml` calls so, else the first one.
pub fn read_archive_cover(path: &Path) -> Result<Option<CoverImage>, String> {
    let (mut archive, info, _) = open_archive(path)?;
    Ok(cover_pages(&archive, info.as_ref())
        .into_iter()
        .find_map(|index| read_cover(&mut archive, index)))
}

type Opened = (ComicArchive, Option<ComicInfo>, Option<String>);

fn open_archive(path: &Path) -> Result<Opened, String> {
    let file = File::open(path).map_err(|e| format!("cannot open the file: {e}"))?;
    let mut archive = ComicArchive::open(file)?
        .ok_or("not a zip, tar, 7z or RAR archive (the file name says it is a comic)")?;
    if archive.pages().is_empty() {
        return Err("the archive has no images".into());
    }
    let (info, info_error) = match archive.comic_info().as_deref().map(comicinfo::parse) {
        Some(Ok(info)) => (Some(info), None),
        Some(Err(e)) => (None, Some(e)),
        None => (None, None),
    };
    Ok((archive, info, info_error))
}

/// The pages that may be the cover, the first choice first: when the designated page is unreadable
/// or too big, the first page may still do.
fn cover_pages(archive: &ComicArchive, info: Option<&ComicInfo>) -> Vec<usize> {
    let designated = info
        .and_then(|i| i.cover_page)
        .filter(|&i| i != 0 && i < archive.pages().len());
    designated.into_iter().chain([0]).collect()
}

/// The MIME type of a page that can be a cover.
fn cover_mime(page: &Page) -> Option<&'static str> {
    image_mime(&page.name).filter(|_| page.size > 0 && page.size <= MAX_COVER_BYTES)
}

fn read_cover(archive: &mut ComicArchive, index: usize) -> Option<CoverImage> {
    let mime = cover_mime(archive.pages().get(index)?)?;
    let bytes = archive.read_page(index).ok()?;
    (!bytes.is_empty() && bytes.len() as u64 <= MAX_COVER_BYTES).then(|| CoverImage {
        mime: mime.to_owned(),
        bytes,
    })
}

/// An image of a folder comic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderImage {
    /// The file name (the folder holds no subfolders).
    pub name: String,
    pub size: u64,
    /// Modification time in nanoseconds since 1970.
    pub mtime_ns: i64,
}

/// A name that is not a page and not worth reporting: `ComicInfo.xml`, thumbnail databases,
/// hidden files. A folder with only these besides its images is still a folder of images.
pub fn is_folder_junk(name: &str) -> bool {
    name.starts_with('.')
        || name.eq_ignore_ascii_case("thumbs.db")
        || name.eq_ignore_ascii_case("desktop.ini")
        || name.eq_ignore_ascii_case("comicinfo.xml")
}

/// The images of a folder in reading order (natural sort of the names), with their sizes.
/// Symlinks to files count; anything that is not a regular file is skipped. At most
/// [`MAX_FOLDER_IMAGES`].
pub fn list_folder_images(dir: &Path) -> std::io::Result<Vec<FolderImage>> {
    let mut images = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if !is_page_name(&name) {
            continue;
        }
        let Ok(meta) = std::fs::metadata(entry.path()) else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        images.push(FolderImage {
            name,
            size: meta.len(),
            mtime_ns: crate::model::FileStat::of(&meta).mtime_ns,
        });
        if images.len() > MAX_FOLDER_IMAGES {
            return Err(too_many_images());
        }
    }
    images.sort_by(|a, b| natural_cmp(&a.name, &b.name));
    Ok(images)
}

/// The names of [`list_folder_images`], in the same order, for who does not need the sizes: it asks
/// the disk for the folder alone and not for each of its images.
pub fn folder_page_names(dir: &Path) -> std::io::Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if !is_page_name(&name) {
            continue;
        }
        let is_file = entry.file_type().is_ok_and(|kind| {
            kind.is_file()
                || kind.is_symlink() && std::fs::metadata(entry.path()).is_ok_and(|m| m.is_file())
        });
        if !is_file {
            continue;
        }
        names.push(name);
        if names.len() > MAX_FOLDER_IMAGES {
            return Err(too_many_images());
        }
    }
    names.sort_by(|a, b| natural_cmp(a, b));
    Ok(names)
}

fn too_many_images() -> std::io::Error {
    std::io::Error::other(format!(
        "more than {MAX_FOLDER_IMAGES} images in one folder"
    ))
}

/// Fingerprint of a folder of images: `v2:dir:{count}-{hash}`. The hash covers the count, the
/// names and sizes of the images, and the first and last [`CHUNK`] bytes of the first and last
/// image. It does not include the folder's own name, so renaming or moving the folder keeps its
/// identity (ADR 0004); adding, removing or replacing a page changes it.
pub fn folder_fingerprint(dir: &Path, images: &[FolderImage]) -> std::io::Result<String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"comic-folder");
    hasher.update(&(images.len() as u64).to_le_bytes());
    for image in images {
        hasher.update(&(image.name.len() as u64).to_le_bytes());
        hasher.update(image.name.as_bytes());
        hasher.update(&image.size.to_le_bytes());
    }
    for image in [images.first(), images.last()].into_iter().flatten() {
        let mut file = File::open(dir.join(&image.name))?;
        let mut buf = vec![0u8; usize::try_from(CHUNK.min(image.size)).unwrap_or(0)];
        file.read_exact(&mut buf)?;
        hasher.update(&buf);
        if image.size > CHUNK {
            file.seek(SeekFrom::Start(image.size - CHUNK.min(image.size)))?;
            file.read_exact(&mut buf)?;
            hasher.update(&buf);
        }
    }
    Ok(format!(
        "v2:dir:{}-{}",
        images.len(),
        hasher.finalize().to_hex()
    ))
}

/// Read the first image of a folder (or the one named `cover.*`) as the cover.
pub fn folder_cover(dir: &Path, images: &[FolderImage]) -> Option<Cover> {
    let first = images.first()?;
    if first.size > MAX_COVER_BYTES.min(MAX_PAGE_BYTES) {
        return None;
    }
    Some(Cover {
        mime: image_mime(&first.name)?.to_owned(),
        source: CoverSource::Path(dir.join(&first.name)),
    })
}

/// What the file name and the folders above it say.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NameContext {
    pub name: ComicName,
    /// The nearest folder that names a series.
    pub folder_series: Option<String>,
    pub folder_volume: Option<f64>,
    pub folder_chapter: Option<f64>,
    pub folder_special: bool,
}

/// Read the file stem and the names of the folders above the file (nearest first, the library
/// root left out).
pub fn name_context(stem: &str, folders: &[String]) -> NameContext {
    let mut ctx = NameContext {
        name: comicname::parse_file_stem(stem),
        ..NameContext::default()
    };
    for folder in folders {
        match comicname::parse_folder(folder) {
            FolderRole::Volume(v) => {
                ctx.folder_volume.get_or_insert(v);
            }
            FolderRole::Chapter(c) => {
                ctx.folder_chapter.get_or_insert(c);
            }
            FolderRole::Special => ctx.folder_special = true,
            FolderRole::Series(name) => {
                if !name.is_empty() {
                    ctx.folder_series = Some(name);
                    break;
                }
            }
        }
    }
    ctx
}

/// `3`, `1.5`: a number as it is written in a title or an index.
pub fn number_text(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e9 {
        format!("{n:.0}")
    } else {
        let mut s = format!("{n}");
        if s.contains('.') {
            s = s.trim_end_matches('0').trim_end_matches('.').to_owned();
        }
        s
    }
}

/// A number, or the range it starts (`1–3`).
pub fn range_text(first: f64, end: Option<f64>) -> String {
    match end {
        Some(end) => format!("{}–{}", number_text(first), number_text(end)),
        None => number_text(first),
    }
}

/// `Series - Vol. 1 Ch. 3` and its parts.
fn label(
    series: &str,
    volume: Option<(f64, Option<f64>)>,
    chapter: Option<(f64, Option<f64>)>,
) -> Option<String> {
    let text = |(first, end)| range_text(first, end);
    let part = match (volume, chapter) {
        (Some(v), Some(c)) => format!("Vol. {} Ch. {}", text(v), text(c)),
        (Some(v), None) => format!("Vol. {}", text(v)),
        (None, Some(c)) => format!("Ch. {}", text(c)),
        (None, None) => return None,
    };
    Some(format!("{series} - {part}"))
}

fn people(names: &[String]) -> impl Iterator<Item = Person> + '_ {
    names.iter().map(|n| Person::author(n.clone()))
}

/// The metadata of a comic: ComicInfo first, then the file name, then the folders.
pub fn metadata(info: Option<&ComicInfo>, ctx: &NameContext, page_count: Option<u32>) -> Metadata {
    let name = &ctx.name;
    let info_series = info.and_then(|i| i.series.clone());
    // The folder names the series only for a file that has a number but no series of its own
    // (`Chapter 3.cbz`, `001.cbz`) or is a special (`Omake.cbz`).
    let use_folder = name.series.is_none() && (name.numbered() || name.special);
    let series = info_series
        .or_else(|| name.series.clone())
        .or_else(|| use_folder.then(|| ctx.folder_series.clone()).flatten());

    let info_volume = info.and_then(ComicInfo::volume_number);
    let info_number = info.and_then(ComicInfo::number_value);
    // A number the name only guessed (`Series 097`) gives way to what ComicInfo says.
    let (name_volume, name_chapter) =
        if name.bare_number && (info_volume.is_some() || info_number.is_some()) {
            (None, None)
        } else {
            (name.volume, name.chapter)
        };
    // `Akira v01.cbz` tagged with only `Number` 1: that number is the volume, not a chapter.
    let number_is_volume = info_volume.is_none() && name_volume.is_some() && name_chapter.is_none();
    let info_chapter = info_number.filter(|_| !number_is_volume);
    let volume = info_volume.or(name_volume).or(ctx.folder_volume);
    let chapter = info_chapter.or(name_chapter).or(ctx.folder_chapter);
    // The end of a range goes with its start: a ComicInfo that says otherwise drops it.
    let volume_end = name.volume_end.filter(|_| volume == name_volume);
    let chapter_end = name.chapter_end.filter(|_| chapter == name_chapter);

    let info_title = info.and_then(|i| i.title.clone());
    let mut m = Metadata {
        page_count,
        ..Metadata::default()
    };
    match &series {
        Some(series) => {
            let volumes = volume.map(|v| (v, volume_end));
            let chapters = chapter.map(|c| (c, chapter_end));
            m.title = label(series, volumes, chapters).or_else(|| {
                // A special or one-shot of a series: its own title, else the series name.
                info_title
                    .clone()
                    .or_else(|| name.title.clone())
                    .map(|t| {
                        if t.to_lowercase().contains(&series.to_lowercase()) {
                            t
                        } else {
                            format!("{series} - {t}")
                        }
                    })
                    .or_else(|| Some(series.clone()))
            });
            // What the file calls this volume or chapter, when it says.
            m.subtitle = info_title
                .or_else(|| name.title.clone())
                .filter(|t| Some(t) != m.title.as_ref());
            m.series = Some(Series {
                name: series.clone(),
                index: volume.or(chapter).map(number_text),
            });
        }
        None => {
            m.title = info_title.or_else(|| name.title.clone());
        }
    }

    let comic = ComicMeta {
        volume,
        chapter,
        volume_end,
        chapter_end,
        count: info.and_then(|i| i.count),
        reading_direction: info.and_then(|i| i.reading_direction),
    };
    m.comic = Some(comic);

    if let Some(i) = info {
        for p in people(&i.writers).chain(people(&i.pencillers)) {
            if !m
                .authors
                .iter()
                .any(|a| a.name.eq_ignore_ascii_case(&p.name))
            {
                m.authors.push(p);
            }
        }
        m.description = i.summary.clone();
        m.publisher = i.publisher.clone();
        m.published = i.published();
        m.language = i.language.clone();
        m.genres = i.genres.clone();
        m.tags = i.tags.clone();
        m.age_rating = i.age_rating.clone();
        if let Some(isbn) = &i.isbn {
            crate::util::push_unique_identifier(
                &mut m.identifiers,
                crate::util::classify_identifier(Some("isbn"), isbn),
            );
        }
    }
    if m.published.is_none()
        && let Some(year) = name.year
    {
        m.published = Some(year.to_string());
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx(stem: &str, folders: &[&str]) -> NameContext {
        name_context(
            stem,
            &folders.iter().map(|f| (*f).to_owned()).collect::<Vec<_>>(),
        )
    }

    fn info(xml: &str) -> ComicInfo {
        comicinfo::parse(xml.as_bytes()).unwrap()
    }

    #[test]
    fn a_file_name_makes_the_series_and_the_title() {
        let m = metadata(None, &ctx("One Piece v01 c001", &[]), Some(20));
        assert_eq!(m.title.as_deref(), Some("One Piece - Vol. 1 Ch. 1"));
        assert_eq!(
            m.series,
            Some(Series {
                name: "One Piece".into(),
                index: Some("1".into())
            })
        );
        let c = m.comic.unwrap();
        assert_eq!((c.volume, c.chapter), (Some(1.0), Some(1.0)));
        assert_eq!(m.page_count, Some(20));

        let m = metadata(None, &ctx("Spy x Family - c044.5", &[]), None);
        assert_eq!(m.title.as_deref(), Some("Spy x Family - Ch. 44.5"));
        assert_eq!(m.series.unwrap().index.as_deref(), Some("44.5"));
    }

    #[test]
    fn a_range_keeps_both_ends_and_shows_them() {
        let m = metadata(None, &ctx("Berserk v01-03", &[]), None);
        assert_eq!(m.title.as_deref(), Some("Berserk - Vol. 1–3"));
        assert_eq!(m.series.unwrap().index.as_deref(), Some("1"));
        let c = m.comic.unwrap();
        assert_eq!((c.volume, c.volume_end), (Some(1.0), Some(3.0)));
        // ComicInfo names another volume: the range of the name is not about it.
        let i = info(
            "<ComicInfo><Series>Berserk</Series><Volume>7</Volume><Count>41</Count></ComicInfo>",
        );
        let c = metadata(Some(&i), &ctx("Berserk v01-03", &[]), None)
            .comic
            .unwrap();
        assert_eq!(
            (c.volume, c.volume_end, c.count),
            (Some(7.0), None, Some(41))
        );
    }

    #[test]
    fn the_folder_names_the_series_only_when_the_file_does_not() {
        // `Series/Vol 1/Chapter 3.cbz`
        let m = metadata(None, &ctx("Chapter 3", &["Vol 1", "Series"]), None);
        assert_eq!(m.series.as_ref().unwrap().name, "Series");
        let c = m.comic.unwrap();
        assert_eq!((c.volume, c.chapter), (Some(1.0), Some(3.0)));
        assert_eq!(m.title.as_deref(), Some("Series - Vol. 1 Ch. 3"));

        // Two series in one folder stay two series.
        let a = metadata(None, &ctx("Berserk v01", &["Manga"]), None);
        let b = metadata(None, &ctx("Vagabond v01", &["Manga"]), None);
        assert_eq!(a.series.unwrap().name, "Berserk");
        assert_eq!(b.series.unwrap().name, "Vagabond");

        // A standalone title in a folder is not made a member of the folder's series.
        let m = metadata(None, &ctx("Akira", &["Manga"]), None);
        assert_eq!(m.series, None);
        assert_eq!(m.title.as_deref(), Some("Akira"));

        // A special in the series folder belongs to it.
        let m = metadata(None, &ctx("Omake", &["Chainsaw Man"]), None);
        assert_eq!(m.series.unwrap().name, "Chainsaw Man");
        let m = metadata(
            None,
            &ctx("Bonus story", &["Chainsaw Man", "Specials"]),
            None,
        );
        assert_eq!(
            m.series, None,
            "no number, no special word: a standalone title"
        );
    }

    #[test]
    fn comic_info_wins_field_by_field() {
        let i = info(
            "<ComicInfo><Series>One Piece</Series><Title>Romance Dawn</Title><Number>1</Number><Volume>1</Volume>\
             <Writer>Eiichiro Oda</Writer><Penciller>Eiichiro Oda</Penciller><Summary>S</Summary>\
             <Year>1997</Year><Genre>Action</Genre><Tags>pirates</Tags><AgeRating>Teen</AgeRating>\
             <LanguageISO>ja</LanguageISO><Manga>YesAndRightToLeft</Manga></ComicInfo>",
        );
        let m = metadata(Some(&i), &ctx("op-01-final-v2", &["Whatever"]), Some(18));
        assert_eq!(m.series.as_ref().unwrap().name, "One Piece");
        assert_eq!(m.title.as_deref(), Some("One Piece - Vol. 1 Ch. 1"));
        assert_eq!(m.subtitle.as_deref(), Some("Romance Dawn"));
        assert_eq!(m.authors, [Person::author("Eiichiro Oda")], "no repeats");
        assert_eq!(m.description.as_deref(), Some("S"));
        assert_eq!(m.published.as_deref(), Some("1997"));
        assert_eq!(
            (m.genres.clone(), m.tags.clone()),
            (vec!["Action".to_owned()], vec!["pirates".to_owned()])
        );
        assert_eq!(m.age_rating.as_deref(), Some("Teen"));
        assert_eq!(m.language.as_deref(), Some("ja"));
        assert_eq!(
            m.comic.unwrap().reading_direction,
            Some(ReadingDirection::Rtl)
        );
    }

    #[test]
    fn comic_info_fills_in_around_the_file_name() {
        // ComicInfo has only the series: the numbers come from the file name.
        let i = info("<ComicInfo><Series>Berserk</Series></ComicInfo>");
        let m = metadata(
            Some(&i),
            &ctx("[Group] Berserk - Vol.02 Ch.010 (Digital)", &[]),
            None,
        );
        let c = m.comic.unwrap();
        assert_eq!((c.volume, c.chapter), (Some(2.0), Some(10.0)));
        // A `Number` that only repeats the volume of the file name is the volume.
        let i = info("<ComicInfo><Series>Akira</Series><Number>1</Number></ComicInfo>");
        let m = metadata(Some(&i), &ctx("Akira v01", &[]), None);
        let c = m.comic.unwrap();
        assert_eq!((c.volume, c.chapter), (Some(1.0), None));
        // Western comics: the Volume is the start year.
        let i = info(
            "<ComicInfo><Series>Batman</Series><Volume>2016</Volume><Number>52</Number></ComicInfo>",
        );
        let m = metadata(Some(&i), &ctx("batman_52", &[]), None);
        let c = m.comic.unwrap();
        assert_eq!((c.volume, c.chapter), (None, Some(52.0)));
    }

    #[test]
    fn specials_and_one_shots_keep_their_own_title() {
        let m = metadata(None, &ctx("Chainsaw Man - Omake", &[]), None);
        assert_eq!(m.series.as_ref().unwrap().name, "Chainsaw Man");
        assert_eq!(m.title.as_deref(), Some("Chainsaw Man - Omake"));
        let c = m.comic.unwrap();
        assert_eq!((c.volume, c.chapter), (None, None));
        let i = info(
            "<ComicInfo><Series>Chainsaw Man</Series><Title>Short Stories</Title></ComicInfo>",
        );
        let m = metadata(Some(&i), &ctx("x", &[]), None);
        assert_eq!(m.title.as_deref(), Some("Chainsaw Man - Short Stories"));
    }

    #[test]
    fn number_text_drops_a_zero_fraction() {
        assert_eq!(number_text(3.0), "3");
        assert_eq!(number_text(44.5), "44.5");
        assert_eq!(number_text(0.0), "0");
        assert_eq!(number_text(10.25), "10.25");
    }

    #[test]
    fn folders_of_images_are_listed_in_reading_order_and_fingerprinted() {
        let dir = tempfile::tempdir().unwrap();
        for (name, data) in [
            ("10.jpg", &b"jjjj"[..]),
            ("2.jpg", b"bb"),
            ("1.png", b"a"),
            ("Thumbs.db", b"x"),
            (".hidden.jpg", b"x"),
            ("notes.txt", b"x"),
        ] {
            std::fs::write(dir.path().join(name), data).unwrap();
        }
        let images = list_folder_images(dir.path()).unwrap();
        assert_eq!(
            images.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(),
            ["1.png", "2.jpg", "10.jpg"]
        );
        // The names alone are the same list.
        std::os::unix::fs::symlink(dir.path().join("1.png"), dir.path().join("3.png")).unwrap();
        std::os::unix::fs::symlink("nowhere", dir.path().join("4.png")).unwrap();
        std::fs::create_dir(dir.path().join("5.png")).unwrap();
        assert_eq!(
            folder_page_names(dir.path()).unwrap(),
            ["1.png", "2.jpg", "3.png", "10.jpg"]
        );
        assert_eq!(list_folder_images(dir.path()).unwrap().len(), 4);
        for name in ["3.png", "4.png"] {
            std::fs::remove_file(dir.path().join(name)).unwrap();
        }
        let fp = folder_fingerprint(dir.path(), &images).unwrap();
        assert!(fp.starts_with("v2:dir:3-"), "{fp}");
        // The folder's own name and place do not matter...
        let moved = tempfile::tempdir().unwrap();
        for name in ["10.jpg", "2.jpg", "1.png"] {
            std::fs::copy(dir.path().join(name), moved.path().join(name)).unwrap();
        }
        let moved_images = list_folder_images(moved.path()).unwrap();
        assert_eq!(folder_fingerprint(moved.path(), &moved_images).unwrap(), fp);
        // ...a changed page does.
        std::fs::write(moved.path().join("10.jpg"), b"jjjx").unwrap();
        assert_ne!(folder_fingerprint(moved.path(), &moved_images).unwrap(), fp);
        let cover = folder_cover(dir.path(), &images).unwrap();
        assert_eq!(cover.mime, "image/png");
    }
}
