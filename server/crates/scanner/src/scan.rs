//! Walking the library folders and building the candidate items.

use crate::audio::{self, AudioInfo};
use crate::clues::{self, Clue};
use crate::companion;
use crate::epub;
use crate::fingerprint::fingerprint;
use crate::group::{AudioCandidate, group_audio};
use crate::model::*;
use crate::pdf;
use crate::util::{natural_cmp, push_unique_identifier};
use domain::MediaKind;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Scans the library roots and returns the candidate items.
///
/// Synchronous and blocking: call it from `spawn_blocking`. It only reads (the library is
/// mounted read-only) and never panics on a broken file: the problem goes to
/// [`ScanReport::errors`] and the scan continues.
pub fn scan(roots: &[PathBuf]) -> ScanReport {
    let mut report = ScanReport::default();
    for root in roots {
        match fs::metadata(root) {
            Ok(m) if m.is_dir() => scan_dir(root, root, &mut report),
            Ok(_) => report
                .errors
                .push((root.clone(), "library root is not a folder".into())),
            Err(e) => report
                .errors
                .push((root.clone(), format!("cannot open library root: {e}"))),
        }
    }
    report
}

/// Names the scanner never enters: hidden entries and NAS housekeeping folders.
fn is_ignored_name(name: &str) -> bool {
    name.starts_with('.')
        || matches!(
            name,
            "@eaDir" | "#recycle" | "$RECYCLE.BIN" | "System Volume Information" | "lost+found"
        )
}

fn scan_dir(root: &Path, dir: &Path, report: &mut ScanReport) {
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) => {
            report
                .errors
                .push((dir.to_path_buf(), format!("cannot read folder: {e}")));
            return;
        }
    };
    let mut files: Vec<PathBuf> = Vec::new();
    let mut subdirs: Vec<PathBuf> = Vec::new();
    for entry in entries {
        let entry = match entry {
            Ok(e) => e,
            Err(e) => {
                report
                    .errors
                    .push((dir.to_path_buf(), format!("cannot read folder entry: {e}")));
                continue;
            }
        };
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            // Non-UTF-8 names cannot be shown or stored as text; report instead of guessing.
            report
                .errors
                .push((entry.path(), "file name is not valid UTF-8".into()));
            continue;
        };
        if is_ignored_name(name) {
            continue;
        }
        let path = entry.path();
        // Follow symlinks to files, but not to folders (loops).
        let Ok(ft) = entry.file_type() else { continue };
        if ft.is_dir() {
            subdirs.push(path);
        } else if ft.is_file()
            || (ft.is_symlink() && fs::metadata(&path).is_ok_and(|m| m.is_file()))
        {
            files.push(path);
        }
    }
    let by_name = |a: &PathBuf, b: &PathBuf| {
        natural_cmp(
            a.file_name().and_then(|n| n.to_str()).unwrap_or(""),
            b.file_name().and_then(|n| n.to_str()).unwrap_or(""),
        )
    };
    files.sort_by(by_name);
    subdirs.sort_by(by_name);

    let mut items = items_in_folder(root, dir, &files, report);
    if items.len() == 1 {
        // Companion files only mean something when the folder holds a single book. In a folder
        // full of loose books a `cover.jpg` could belong to any of them.
        let (companion, errors) = companion::find(&files);
        report.errors.extend(errors);
        attach_companion(&mut items[0], companion);
    }
    report.items.extend(items);

    for sub in subdirs {
        scan_dir(root, &sub, report);
    }
}

fn attach_companion(item: &mut ScannedItem, companion: Companion) {
    if let Some(path) = &companion.cover {
        // A cover placed next to the book wins over the embedded one: somebody chose it.
        item.cover = Some(Cover {
            mime: companion::cover_mime(path).to_string(),
            source: CoverSource::Path(path.clone()),
        });
    }
    if item.metadata.description.is_none() {
        item.metadata.description = companion.description.clone();
    }
    item.companion = companion;
}

/// Everything one folder contributes: one item per EPUB/PDF, one per audiobook group.
fn items_in_folder(
    root: &Path,
    dir: &Path,
    files: &[PathBuf],
    report: &mut ScanReport,
) -> Vec<ScannedItem> {
    let mut items = Vec::new();
    let mut audio_files = Vec::new();
    for path in files {
        let kind = path
            .extension()
            .and_then(|e| e.to_str())
            .and_then(MediaKind::from_extension);
        match kind {
            Some(MediaKind::Epub | MediaKind::Pdf) => {
                if let Some(item) = ebook_item(root, dir, path, kind.unwrap(), report) {
                    items.push(item);
                }
            }
            Some(MediaKind::Audio) => audio_files.push(path.clone()),
            None => {}
        }
    }
    items.extend(audiobook_items(root, dir, &audio_files, report));
    items
}

fn scanned_file(path: &Path, report: &mut ScanReport) -> Option<ScannedFile> {
    let size = match fs::metadata(path) {
        Ok(m) => m.len(),
        Err(e) => {
            report
                .errors
                .push((path.to_path_buf(), format!("cannot read file: {e}")));
            return None;
        }
    };
    match fingerprint(path) {
        Ok(fp) => Some(ScannedFile {
            path: path.to_path_buf(),
            size,
            fingerprint: fp,
            track: None,
            disc: None,
            duration: None,
        }),
        Err(e) => {
            report
                .errors
                .push((path.to_path_buf(), format!("cannot fingerprint file: {e}")));
            None
        }
    }
}

fn file_stem(path: &Path) -> String {
    path.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_string()
}

fn dir_name(path: &Path) -> String {
    path.file_name()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_string()
}

/// Folder clues for the folders between `dir` and the library root (the root is skipped).
/// `first_is_item_name` is true when `dir` is itself an audiobook folder.
fn folder_clues(root: &Path, dir: &Path, first_is_item_name: bool) -> Vec<Clue> {
    let mut out = Vec::new();
    let mut cur = dir;
    let mut depth = 0u8;
    while cur != root && cur.starts_with(root) && depth < 3 {
        let name = dir_name(cur);
        if !name.is_empty() {
            out.push(clues::clue_from_folder(
                &name,
                depth,
                first_is_item_name && depth == 0,
            ));
        }
        match cur.parent() {
            Some(p) => cur = p,
            None => break,
        }
        depth += 1;
    }
    out
}

fn sort_clues(clues: &mut [Clue]) {
    clues.sort_by(|a, b| b.confidence.total_cmp(&a.confidence));
}

fn ebook_item(
    root: &Path,
    dir: &Path,
    path: &Path,
    kind: MediaKind,
    report: &mut ScanReport,
) -> Option<ScannedItem> {
    let file = scanned_file(path, report)?;
    let mut clues = vec![clues::clue_from_file_name(&file_stem(path))];
    clues.extend(folder_clues(root, dir, false));
    sort_clues(&mut clues);

    let mut item = ScannedItem {
        kind,
        root_path: root.to_path_buf(),
        path: path.to_path_buf(),
        files: vec![file],
        metadata: Metadata::default(),
        clues,
        cover: None,
        companion: Companion::default(),
        needs_review: false,
        review_reasons: Vec::new(),
    };

    let extracted = match kind {
        MediaKind::Epub => epub::read(path).map(|i| (i.metadata, i.cover)),
        MediaKind::Pdf => pdf::read(path).map(|m| (m, None)),
        MediaKind::Audio => unreachable!("audio is handled by audiobook_items"),
    };
    match extracted {
        Ok((metadata, cover)) => {
            item.metadata = metadata;
            item.cover = cover;
        }
        Err(e) => {
            report.errors.push((path.to_path_buf(), e));
            item.needs_review = true;
            item.review_reasons.push(ReviewReason::UnreadableMetadata);
        }
    }
    Some(item)
}

struct ReadAudio {
    path: PathBuf,
    file: ScannedFile,
    info: Option<AudioInfo>,
}

fn audiobook_items(
    root: &Path,
    dir: &Path,
    audio_paths: &[PathBuf],
    report: &mut ScanReport,
) -> Vec<ScannedItem> {
    let mut read: Vec<ReadAudio> = Vec::new();
    for path in audio_paths {
        let Some(file) = scanned_file(path, report) else {
            continue;
        };
        let info = match audio::read(path) {
            Ok(i) => Some(i),
            Err(e) => {
                report.errors.push((path.clone(), e));
                None
            }
        };
        read.push(ReadAudio {
            path: path.clone(),
            file,
            info,
        });
    }

    let candidates: Vec<AudioCandidate> = read
        .iter()
        .map(|r| AudioCandidate {
            path: r.path.clone(),
            album: r.info.as_ref().and_then(|i| i.album.clone()),
            track: r.info.as_ref().and_then(|i| i.track),
            disc: r.info.as_ref().and_then(|i| i.disc),
            is_m4b: r
                .path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("m4b")),
        })
        .collect();

    group_audio(&candidates)
        .into_iter()
        .map(|g| build_audiobook(root, dir, &read, &g.members, g.needs_review))
        .collect()
}

fn build_audiobook(
    root: &Path,
    dir: &Path,
    read: &[ReadAudio],
    members: &[usize],
    needs_review: bool,
) -> ScannedItem {
    let multi = members.len() > 1;
    let mut files = Vec::new();
    let mut metadata = Metadata::default();
    let mut cover = None;
    let mut total = Duration::ZERO;
    let mut have_duration = false;
    let mut any_unreadable = false;

    for &i in members {
        let r = &read[i];
        let mut file = r.file.clone();
        match &r.info {
            Some(info) => {
                file.track = info.track;
                file.disc = info.disc;
                file.duration = info.duration;
                if let Some(d) = info.duration {
                    total += d;
                    have_duration = true;
                }
                merge_audio_metadata(&mut metadata, info, multi);
                if cover.is_none() {
                    cover = info.cover.clone();
                }
            }
            None => any_unreadable = true,
        }
        files.push(file);
    }
    if have_duration {
        metadata.duration = Some(total);
    }
    if multi {
        // Chapters of a multi-file book are the files; embedded chapter lists would be partial.
        metadata.chapters.clear();
    }

    let first = &read[members[0]];
    let (path, mut clues) = if multi {
        (dir.to_path_buf(), folder_clues(root, dir, true))
    } else {
        let mut c = vec![clues::clue_from_file_name(&file_stem(&first.path))];
        c.extend(folder_clues(root, dir, false));
        (first.path.clone(), c)
    };
    sort_clues(&mut clues);

    let mut review_reasons = Vec::new();
    if needs_review {
        review_reasons.push(ReviewReason::AmbiguousAudio);
    }
    if any_unreadable {
        review_reasons.push(ReviewReason::UnreadableMetadata);
    }
    ScannedItem {
        kind: MediaKind::Audio,
        root_path: root.to_path_buf(),
        path,
        files,
        metadata,
        clues,
        cover,
        companion: Companion::default(),
        needs_review: needs_review || any_unreadable,
        review_reasons,
    }
}

/// Folds one file's tags into the book's metadata. The first file that has a value wins.
fn merge_audio_metadata(into: &mut Metadata, info: &AudioInfo, multi: bool) {
    let m = &info.metadata;
    // For a multi-file book the book title is the album, never one track's title.
    if into.title.is_none() {
        into.title = if multi {
            info.album.clone()
        } else {
            m.title.clone()
        };
    }
    if into.authors.is_empty() {
        into.authors = m.authors.clone();
    }
    if into.narrators.is_empty() {
        into.narrators = m.narrators.clone();
    }
    macro_rules! first {
        ($f:ident) => {
            if into.$f.is_none() {
                into.$f = m.$f.clone();
            }
        };
    }
    first!(language);
    first!(publisher);
    first!(published);
    first!(series);
    // The description of a track is not the description of the book unless it is the only file.
    if !multi {
        first!(description);
    } else if into.description.is_none() {
        into.description = m.description.clone();
    }
    for id in &m.identifiers {
        push_unique_identifier(&mut into.identifiers, id.clone());
    }
    if into.chapters.is_empty() {
        into.chapters = m.chapters.clone();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clues::ClueSource;
    use crate::testutil::{make_pdf, write_epub, write_mp3};

    fn epub(path: &Path, title: &str, author: &str) {
        write_epub(
            path,
            &format!(
                r#"<dc:identifier id="uid">urn:uuid:1</dc:identifier><dc:title>{title}</dc:title><dc:creator>{author}</dc:creator>"#
            ),
            false,
        );
    }

    fn find<'a>(report: &'a ScanReport, name_part: &str) -> &'a ScannedItem {
        report
            .items
            .iter()
            .find(|i| i.path.to_string_lossy().contains(name_part))
            .unwrap_or_else(|| panic!("no item with {name_part:?} in {:#?}", report.items))
    }

    #[test]
    fn a_messy_library_is_scanned_into_items() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        epub(&root.join("pg11.epub"), "Alice", "Lewis Carroll");
        epub(
            &root.join("Mary Shelley/Frankenstein.epub"),
            "Frankenstein",
            "Mary Shelley",
        );
        make_pdf(
            &root.join("Some Author - Some Book (2019).pdf"),
            4,
            None,
            None,
        );
        fs::write(root.join("notes.txt"), "ignored").unwrap();
        fs::write(root.join(".hidden.epub"), "ignored").unwrap();
        fs::create_dir_all(root.join(".trash")).unwrap();
        epub(&root.join(".trash/deleted.epub"), "Deleted", "Nobody");

        // A tagged, split audiobook inside Author/Title/ with a cover and a description.
        let ab = root.join("Edgar Allan Poe/The Raven");
        write_mp3(
            &ab.join("part10.mp3"),
            Some("The Raven"),
            Some(10),
            Some("Ten"),
            Some("Poe"),
        );
        write_mp3(
            &ab.join("part2.mp3"),
            Some("The Raven"),
            Some(2),
            Some("Two"),
            Some("Poe"),
        );
        write_mp3(
            &ab.join("part1.mp3"),
            Some("The Raven"),
            Some(1),
            Some("One"),
            Some("Poe"),
        );
        fs::write(ab.join("cover.jpg"), b"jpegbytes").unwrap();
        fs::write(ab.join("desc.txt"), "A poem.\n").unwrap();

        let report = scan(&[root.to_path_buf()]);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!(report.items.len(), 4, "{:#?}", report.items);

        let alice = find(&report, "pg11.epub");
        assert_eq!(alice.kind, MediaKind::Epub);
        assert_eq!(alice.display_title().as_deref(), Some("Alice"));
        assert_eq!(alice.display_authors(), vec!["Lewis Carroll"]);
        assert_eq!(alice.root_path, root);
        assert!(!alice.needs_review);
        assert!(
            alice.files[0]
                .fingerprint
                .starts_with(&format!("{}-", alice.files[0].size))
        );
        // Loose book at the root: no folder clues, a file-name clue only.
        assert_eq!(alice.clues.len(), 1);
        assert_eq!(alice.companion, Companion::default());

        let shelley = find(&report, "Frankenstein.epub");
        assert!(
            shelley
                .clues
                .iter()
                .any(|c| c.source == ClueSource::Folder { depth: 0 }
                    && c.authors == vec!["Mary Shelley"]),
            "{:#?}",
            shelley.clues
        );

        let pdf = find(&report, ".pdf");
        assert_eq!(pdf.kind, MediaKind::Pdf);
        assert_eq!(pdf.metadata.page_count, Some(4));
        assert_eq!(pdf.metadata.title, None);
        // No title in the PDF itself: the file name clue gives the best guess.
        assert_eq!(pdf.display_title().as_deref(), Some("Some Book"));
        assert_eq!(pdf.display_authors(), vec!["Some Author"]);
        assert_eq!(pdf.clues[0].year, Some(2019));

        let book = report
            .items
            .iter()
            .find(|i| i.kind == MediaKind::Audio)
            .unwrap();
        assert_eq!(book.path, ab);
        let names: Vec<_> = book
            .files
            .iter()
            .map(|f| f.path.file_name().unwrap().to_str().unwrap().to_string())
            .collect();
        assert_eq!(names, ["part1.mp3", "part2.mp3", "part10.mp3"]);
        assert_eq!(
            book.files.iter().map(|f| f.track).collect::<Vec<_>>(),
            [Some(1), Some(2), Some(10)]
        );
        assert_eq!(book.display_title().as_deref(), Some("The Raven"));
        assert_eq!(book.display_authors(), vec!["Poe"]);
        assert!(book.metadata.duration.unwrap() > Duration::from_millis(100));
        assert!(!book.needs_review);
        // The folder holds exactly one book, so its companion files apply.
        assert_eq!(
            book.cover.as_ref().unwrap().source,
            CoverSource::Path(ab.join("cover.jpg"))
        );
        assert_eq!(book.cover.as_ref().unwrap().mime, "image/jpeg");
        assert_eq!(book.metadata.description.as_deref(), Some("A poem."));
        // Folder clues: the book folder as item name, then the author folder.
        assert!(
            book.clues
                .iter()
                .any(|c| c.title.as_deref() == Some("The Raven"))
        );
        assert!(
            book.clues
                .iter()
                .any(|c| c.authors == vec!["Edgar Allan Poe"])
        );
    }

    #[test]
    fn companions_are_not_applied_in_a_folder_with_several_books() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        epub(&root.join("a.epub"), "A", "X");
        epub(&root.join("b.epub"), "B", "Y");
        fs::write(root.join("cover.jpg"), b"x").unwrap();
        let report = scan(&[root.to_path_buf()]);
        assert_eq!(report.items.len(), 2);
        assert!(
            report
                .items
                .iter()
                .all(|i| i.cover.is_none() && i.companion.cover.is_none())
        );
    }

    #[test]
    fn loose_untagged_audio_is_flagged_for_review() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write_mp3(&root.join("alpha.mp3"), None, None, None, None);
        write_mp3(&root.join("beta.mp3"), None, None, None, None);
        let report = scan(&[root.to_path_buf()]);
        assert_eq!(report.items.len(), 2);
        for item in &report.items {
            assert!(item.needs_review);
            assert_eq!(item.review_reasons, vec![ReviewReason::AmbiguousAudio]);
            assert_eq!(item.files.len(), 1);
        }
    }

    #[test]
    fn a_lone_audio_file_is_an_item_without_review() {
        let dir = tempfile::tempdir().unwrap();
        write_mp3(
            &dir.path().join("book.mp3"),
            Some("Title"),
            None,
            None,
            Some("Writer"),
        );
        let report = scan(&[dir.path().to_path_buf()]);
        assert_eq!(report.items.len(), 1);
        assert!(!report.items[0].needs_review);
        assert_eq!(report.items[0].display_title().as_deref(), Some("Title"));
    }

    #[test]
    fn two_albums_in_one_folder_become_two_audiobooks() {
        let dir = tempfile::tempdir().unwrap();
        let r = dir.path();
        write_mp3(&r.join("a1.mp3"), Some("A"), Some(1), None, None);
        write_mp3(&r.join("b1.mp3"), Some("B"), Some(1), None, None);
        write_mp3(&r.join("a2.mp3"), Some("A"), Some(2), None, None);
        write_mp3(&r.join("b2.mp3"), Some("B"), Some(2), None, None);
        let report = scan(&[r.to_path_buf()]);
        assert_eq!(report.items.len(), 2);
        assert!(
            report
                .items
                .iter()
                .all(|i| i.files.len() == 2 && !i.needs_review)
        );
    }

    #[test]
    fn broken_files_become_errors_not_panics() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("Bad Author - Bad Book.epub"), b"not a zip").unwrap();
        fs::write(root.join("broken.pdf"), b"not a pdf").unwrap();
        fs::write(root.join("broken.mp3"), b"not audio").unwrap();
        epub(&root.join("good.epub"), "Good", "Fine");
        let report = scan(&[root.to_path_buf()]);
        assert_eq!(report.errors.len(), 3, "{:?}", report.errors);
        assert_eq!(report.items.len(), 4);
        let bad = find(&report, "Bad Book.epub");
        assert!(bad.needs_review);
        assert_eq!(bad.review_reasons, vec![ReviewReason::UnreadableMetadata]);
        // The file name still gives a best guess, and the file can be tracked by fingerprint.
        assert_eq!(bad.display_title().as_deref(), Some("Bad Book"));
        assert!(!bad.files[0].fingerprint.is_empty());
        let good = find(&report, "good.epub");
        assert!(!good.needs_review);
    }

    #[test]
    fn missing_and_invalid_roots_are_reported() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("file.txt");
        fs::write(&file, "x").unwrap();
        let report = scan(&[dir.path().join("nope"), file.clone()]);
        assert!(report.items.is_empty());
        assert_eq!(report.errors.len(), 2);
    }

    #[test]
    fn several_roots_and_moves_keep_fingerprints() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        epub(&a.path().join("one.epub"), "One", "A");
        epub(&b.path().join("two.epub"), "Two", "B");
        let report = scan(&[a.path().to_path_buf(), b.path().to_path_buf()]);
        assert_eq!(report.items.len(), 2);
        assert_eq!(report.items[0].root_path, a.path());
        assert_eq!(report.items[1].root_path, b.path());
        let before = report.items[0].files[0].fingerprint.clone();

        fs::create_dir_all(a.path().join("Sorted/Author")).unwrap();
        fs::rename(
            a.path().join("one.epub"),
            a.path().join("Sorted/Author/Renamed.epub"),
        )
        .unwrap();
        let after = scan(&[a.path().to_path_buf()]);
        assert_eq!(after.items.len(), 1);
        assert_eq!(after.items[0].files[0].fingerprint, before);
    }

    #[test]
    fn calibre_opf_next_to_a_single_book_is_read() {
        let dir = tempfile::tempdir().unwrap();
        let book = dir.path().join("Pratchett/Equal Rites");
        epub(
            &book.join("Equal Rites.epub"),
            "Equal Rites",
            "Terry Pratchett",
        );
        fs::write(
            book.join("metadata.opf"),
            r#"<package><metadata><dc:title>OPF Title</dc:title><meta name="calibre:series" content="Discworld"/></metadata></package>"#,
        )
        .unwrap();
        let report = scan(&[dir.path().to_path_buf()]);
        let item = &report.items[0];
        assert_eq!(item.metadata.title.as_deref(), Some("Equal Rites"));
        let opf = item.companion.opf_metadata.as_ref().unwrap();
        assert_eq!(opf.title.as_deref(), Some("OPF Title"));
        assert_eq!(opf.series.as_ref().unwrap().name, "Discworld");
    }
}
