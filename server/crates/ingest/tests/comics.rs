//! Comics, FB2 and folders of images through the ingest (ADR 0012): works grouped into series
//! with volume and chapter numbers, covers, page counts, moves.

mod common;

use std::fs;
use std::io::Write;
use std::path::Path;

use common::*;
use db::series::{self, SeriesFilter};
use db::works;
use domain::{MediaKind, ReadingDirection};

fn page(n: u32) -> Vec<u8> {
    let mut b = PNG.to_vec();
    b.extend_from_slice(format!("page-{n}").as_bytes());
    b
}

fn write_cbz(path: &Path, pages: u32, info: Option<&str>) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut zip = zip::ZipWriter::new(fs::File::create(path).unwrap());
    let opts =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for i in 1..=pages {
        zip.start_file(format!("{i:03}.png"), opts).unwrap();
        zip.write_all(&page(i)).unwrap();
    }
    if let Some(info) = info {
        zip.start_file("ComicInfo.xml", opts).unwrap();
        zip.write_all(info.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
}

fn user_series_works(env: &Env, name: &str) -> Vec<db::series::SeriesWork> {
    futures_block(async {
        let page = series::list(
            &env.db,
            &db::access::Access::unrestricted(0),
            &SeriesFilter::default(),
            100,
            0,
        )
        .await
        .unwrap();
        let row = page
            .rows
            .iter()
            .find(|r| r.name == name)
            .unwrap_or_else(|| panic!("no series {name}: {:?}", page.rows));
        series::works(&env.db, &db::access::Access::unrestricted(0), row.id, false)
            .await
            .unwrap()
    })
}

fn futures_block<T>(f: impl std::future::Future<Output = T>) -> T {
    tokio::task::block_in_place(|| tokio::runtime::Handle::current().block_on(f))
}

#[tokio::test(flavor = "multi_thread")]
async fn comics_become_works_of_series_with_numbers_and_covers() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let info = "<ComicInfo><Series>Berserk</Series><Title>The Black Swordsman</Title><Number>1</Number>\
        <Volume>1</Volume><Writer>Kentaro Miura</Writer><Genre>Dark Fantasy, Seinen</Genre>\
        <AgeRating>Mature 17+</AgeRating><Manga>YesAndRightToLeft</Manga></ComicInfo>";
    write_cbz(&root.join("Manga/Berserk v01.cbz"), 4, Some(info));
    write_cbz(&root.join("Manga/Berserk v02.cbz"), 3, None);
    write_cbz(&root.join("Manga/Vagabond v01.cbz"), 2, None);
    write_cbz(&root.join("Series X/Vol 1/Chapter 2.cbz"), 2, None);
    write_cbz(&root.join("Series X/Vol 1/Chapter 10.cbz"), 2, None);
    write_cbz(&root.join("Series X/Omake.cbz"), 2, None);
    write_cbz(&root.join("Manga/Akira.cbz"), 5, None);
    let env = Env::new(root).await;
    let s = env.rescan(1_000).await;
    assert!(s.errors.is_empty(), "{:?}", s.errors);
    assert_eq!((s.new_works, s.new_items, s.new_files), (7, 7, 7), "{s}");
    assert_eq!(env.count("series").await, 3, "Berserk, Vagabond, Series X");

    let berserk = user_series_works(&env, "Berserk");
    assert_eq!(berserk.len(), 2);
    let v1 = &berserk[0].work;
    assert_eq!(v1.title, "Berserk - Vol. 1 Ch. 1");
    assert_eq!(v1.subtitle.as_deref(), Some("The Black Swordsman"));
    assert_eq!(
        (v1.volume_number, v1.chapter_number),
        (Some(1.0), Some(1.0))
    );
    assert_eq!(v1.series_index, Some(1.0));
    assert_eq!(v1.direction(), Some(ReadingDirection::Rtl));
    assert_eq!(v1.age_rating.as_deref(), Some("Mature 17+"));
    assert_eq!(v1.genre_list(), ["fantasy"]);
    assert!(v1.tag_list().contains(&"Seinen".to_owned()));
    assert!(berserk[0].has_cover, "the first page is the cover");
    let v2 = &berserk[1].work;
    assert_eq!((v2.volume_number, v2.chapter_number), (Some(2.0), None));
    assert_eq!(v2.direction(), None);
    assert_eq!(v2.title, "Berserk - Vol. 2");

    let item = env
        .items()
        .await
        .into_iter()
        .find(|i| i.work_id == v1.id)
        .unwrap();
    assert_eq!(item.kind, MediaKind::Comic);
    assert_eq!(item.pages, Some(4));
    let credits = works::get(&env.db, v1.id).await.unwrap().unwrap().authors;
    assert_eq!(credits[0].name, "Kentaro Miura");

    // Chapter-only file names take the series and volume from the folders; the special follows
    // the chapters.
    let series_x = user_series_works(&env, "Series X");
    let order: Vec<_> = series_x
        .iter()
        .map(|w| (w.work.volume_number, w.work.chapter_number))
        .collect();
    assert_eq!(
        order,
        [
            (Some(1.0), Some(2.0)),
            (Some(1.0), Some(10.0)),
            (None, None)
        ],
        "chapter 2 before chapter 10, the special last"
    );

    // The standalone title has no series; two series sharing a folder were not merged.
    let all = works::list(&env.db, 100, 0).await.unwrap();
    let akira = all.iter().find(|w| w.work.title == "Akira").unwrap();
    assert_eq!(akira.work.series_id, None);
    assert_eq!(user_series_works(&env, "Vagabond").len(), 1);

    // Nothing changes when nothing changed.
    let before = env.dump().await;
    let again = env.rescan(2_000).await;
    assert!(again.is_noop(), "{again}");
    assert_eq!(env.dump().await, before);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_moved_comic_keeps_its_work_and_a_changed_one_its_page_count() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write_cbz(&root.join("a/Series v01.cbz"), 3, None);
    let env = Env::new(root).await;
    env.rescan(1_000).await;
    let work_id = env.items().await[0].work_id;

    fs::create_dir_all(root.join("b")).unwrap();
    fs::rename(root.join("a/Series v01.cbz"), root.join("b/Renamed.cbz")).unwrap();
    let s = env.rescan(2_000).await;
    assert_eq!((s.relocated, s.new_works), (1, 0), "{s}");
    assert_eq!(env.items().await[0].work_id, work_id);

    // Same path, new content: five pages now.
    write_cbz(&root.join("b/Renamed.cbz"), 5, None);
    let s = env.rescan(3_000).await;
    assert_eq!(s.changed, 1, "{s}");
    assert_eq!(env.items().await[0].pages, Some(5));
}

#[tokio::test(flavor = "multi_thread")]
async fn folders_of_images_and_fb2_books_are_ingested() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for chapter in ["Chapter 1", "Chapter 2"] {
        for n in 1..=3 {
            let p = root.join("Webtoon").join(chapter).join(format!("{n}.jpg"));
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, page(n)).unwrap();
        }
    }
    fs::write(
        root.join("Anna.fb2"),
        r#"<?xml version="1.0" encoding="utf-8"?><FictionBook><description><title-info>
<author><first-name>Leo</first-name><last-name>Tolstoy</last-name></author><book-title>Anna Karenina</book-title>
<lang>ru</lang><sequence name="Novels" number="2"/></title-info></description><body/></FictionBook>"#,
    )
    .unwrap();
    let env = Env::new(root).await;
    let s = env.rescan(1_000).await;
    assert!(s.errors.is_empty(), "{:?}", s.errors);
    assert_eq!((s.new_works, s.new_items), (3, 3), "{s}");

    let chapters = user_series_works(&env, "Webtoon");
    assert_eq!(chapters.len(), 2);
    assert_eq!(chapters[0].work.chapter_number, Some(1.0));
    assert!(chapters[0].has_cover);
    let items = env.items().await;
    let folder = items
        .iter()
        .find(|i| i.root_path == "Webtoon/Chapter 1")
        .unwrap();
    assert_eq!((folder.kind, folder.pages), (MediaKind::Comic, Some(3)));
    let file = &db::items::files(&env.db, folder.id).await.unwrap()[0];
    assert_eq!(file.path, "Webtoon/Chapter 1");
    assert!(file.fingerprint.starts_with("v2:dir:3-"));

    let anna = items.iter().find(|i| i.kind == MediaKind::Fb2).unwrap();
    let work = works::get(&env.db, anna.work_id).await.unwrap().unwrap();
    assert_eq!(work.work.title, "Anna Karenina");
    assert_eq!(work.work.language.as_deref(), Some("ru"));
    assert_eq!(work.work.series_index, Some(2.0));

    // Renaming the folder keeps the comic (its fingerprint does not depend on the name).
    fs::rename(root.join("Webtoon/Chapter 1"), root.join("Webtoon/Ch 1")).unwrap();
    let s = env.rescan(2_000).await;
    assert_eq!((s.relocated, s.new_works, s.missing), (1, 0, 0), "{s}");
}

#[tokio::test(flavor = "multi_thread")]
async fn comics_are_left_out_of_the_book_matcher() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write_cbz(&root.join("Series v01.cbz"), 2, None);
    fs::write(root.join("Anna.fb2"), r#"<FictionBook><description><title-info><book-title>Anna</book-title></title-info></description></FictionBook>"#).unwrap();
    let env = Env::new(root).await;
    env.rescan(1_000).await;
    let pending = db::matching::pending_works(&env.db, i64::MAX, 10)
        .await
        .unwrap();
    let all = works::list(&env.db, 10, 0).await.unwrap();
    let anna = all.iter().find(|w| w.work.title == "Anna").unwrap();
    assert_eq!(pending, [anna.work.id], "only the book is looked up");
}

/// What a file's `ComicInfo.xml` says about the age rating is stored as a name of the scale, so
/// that a spelling nobody anticipated cannot pass an age limit as "unrated" (ADR 0014, review
/// fixes). Text that cannot be read is kept as it is and is restricted.
#[tokio::test(flavor = "multi_thread")]
async fn age_ratings_are_normalised_when_the_files_are_scanned() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for (name, rating) in [
        ("Adult", "R18 +"),
        ("Grownup", "Adults Only 18 +"),
        ("Mature", "Mature (17+)"),
        ("Kids", "Everyone"),
        ("Pending", "Rating Pending"),
        ("Odd", "Spicy"),
    ] {
        let info = format!(
            "<ComicInfo><Series>{name}</Series><Number>1</Number><AgeRating>{rating}</AgeRating></ComicInfo>"
        );
        write_cbz(&root.join(format!("{name} v01.cbz")), 2, Some(&info));
    }
    write_cbz(&root.join("Plain v01.cbz"), 2, None);
    let env = Env::new(root).await;
    let s = env.rescan(1_000).await;
    assert!(s.errors.is_empty(), "{:?}", s.errors);

    let rating_of = |name: &str| user_series_works(&env, name)[0].work.age_rating.clone();
    assert_eq!(rating_of("Adult").as_deref(), Some("R18+"));
    assert_eq!(rating_of("Grownup").as_deref(), Some("Adults Only 18+"));
    assert_eq!(rating_of("Mature").as_deref(), Some("Mature 17+"));
    assert_eq!(rating_of("Kids").as_deref(), Some("Everyone"));
    assert_eq!(rating_of("Pending"), None, "an explicit unknown is unrated");
    assert_eq!(
        rating_of("Odd").as_deref(),
        Some("Spicy"),
        "kept for the admin"
    );

    // A user limited to Teen, with unrated allowed, sees only the kids' book and the unrated ones.
    let limited = db::access::Access {
        max_age_rank: Some(4),
        allow_unrated: true,
        ..db::access::Access::unrestricted(7)
    };
    let page = works::search(&env.db, &limited, &works::WorkFilter::default(), 100, 0)
        .await
        .unwrap();
    let mut seen: Vec<String> = page.works.iter().map(|w| w.work.title.clone()).collect();
    seen.sort();
    assert_eq!(
        seen,
        ["Kids - Vol. 1", "Pending - Vol. 1", "Plain - Vol. 1"]
            .map(str::to_owned)
            .to_vec()
    );
}

/// The state migration 0026 leaves: comics are read again at the next scan (ADR 0039), though
/// their files did not change.
async fn as_before_the_update(env: &Env) {
    for sql in [
        "INSERT INTO comic_reread (item_id) SELECT id FROM items",
        "UPDATE item_files SET mtime_ns = NULL",
    ] {
        sqlx::query(sql).execute(env.db.pool()).await.unwrap();
    }
}

async fn work_titled(env: &Env, like: &str) -> db::works::Work {
    sqlx::query_as("SELECT * FROM works WHERE title LIKE ?")
        .bind(like)
        .fetch_one(env.db.pool())
        .await
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn comics_already_there_get_what_their_names_say_now() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write_cbz(&root.join("Berserk v01-03.cbz"), 2, None);
    write_cbz(&root.join("Monica Cap 12.cbz"), 2, None);
    write_cbz(&root.join("Akira v02.cbz"), 2, None);
    let env = Env::new(root).await;
    env.rescan(1_000).await;
    // What a version before this one made of them: no end, no series for `Cap`, and a person's
    // reading direction, which no file says.
    for sql in [
        "UPDATE works SET volume_end = NULL, title = 'Berserk - Vol. 1' WHERE title LIKE 'Berserk%'",
        "UPDATE works SET title = 'Monica Cap 12', series_id = NULL, series_index = NULL,
             chapter_number = NULL WHERE title LIKE 'Monica%'",
        "UPDATE works SET reading_direction = 'rtl', volume_number = NULL,
             title = 'My Akira', locked_fields = '[\"title\"]' WHERE title LIKE 'Akira%'",
    ] {
        sqlx::query(sql).execute(env.db.pool()).await.unwrap();
    }
    // Without the mark nothing is taken from an unchanged file.
    env.rescan(2_000).await;
    assert_eq!(work_titled(&env, "Berserk%").await.volume_end, None);

    as_before_the_update(&env).await;
    let s = env.rescan(3_000).await;
    assert!(s.errors.is_empty(), "{:?}", s.errors);
    assert_eq!((s.new_works, s.new_items, s.unchanged), (0, 0, 3), "{s}");
    let berserk = work_titled(&env, "Berserk%").await;
    assert_eq!(berserk.title, "Berserk - Vol. 1–3");
    assert_eq!(
        (
            berserk.volume_number,
            berserk.volume_end,
            berserk.updated_at
        ),
        (Some(1.0), Some(3.0), 3_000)
    );
    let monica = work_titled(&env, "Monica%").await;
    assert_eq!(monica.title, "Monica - Ch. 12");
    assert_eq!(monica.chapter_number, Some(12.0));
    assert_eq!(monica.series_index, Some(12.0));
    assert!(monica.series_id.is_some());
    let akira = work_titled(&env, "My Akira").await;
    assert_eq!(akira.volume_number, Some(2.0), "a locked title stays");
    assert_eq!(akira.reading_direction.as_deref(), Some("rtl"));
    assert!(akira.locked().contains(&"reading_direction".to_owned()));
    assert_eq!(env.count("comic_reread").await, 0);
}

/// The items the background pass would have to open.
async fn unnoted(env: &Env) -> Vec<i64> {
    let rows = db::repeated::unread(&env.db, 0, 100).await.unwrap();
    rows.into_iter().map(|(item, _)| item).collect()
}

/// A scan opens every comic once; what the suggestions of repeated pages need is noted then, and no
/// comic is opened a second time for it (for a RAR on a disk that turns, seconds each).
#[tokio::test(flavor = "multi_thread")]
async fn a_scan_notes_the_first_and_last_pages_of_the_comics_it_reads() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write_cbz(&root.join("Saga v01.cbz"), 20, None);
    let pages: Vec<(String, Vec<u8>)> = (1..=3).map(|n| (format!("{n}.png"), page(n))).collect();
    let entries: Vec<(&str, &[u8])> = pages
        .iter()
        .map(|(n, d)| (n.as_str(), d.as_slice()))
        .collect();
    scanner::testutil::write_rar(&root.join("Saga v02.cbr"), &entries, false);
    scanner::testutil::write_tar(&root.join("Saga v03.cbt"), &entries);
    for (name, data) in &pages {
        fs::create_dir_all(root.join("Saga v04")).unwrap();
        fs::write(root.join("Saga v04").join(name), data).unwrap();
    }
    let env = Env::new(root).await;
    let s = env.rescan(1_000).await;
    assert!(s.errors.is_empty(), "{:?}", s.errors);
    assert_eq!(s.new_items, 4, "{s}");
    assert!(unnoted(&env).await.is_empty(), "nothing is left to open");

    let items = env.items().await;
    let item = |path: &str| items.iter().find(|i| i.root_path == path).unwrap().id;
    let noted = async |path: &str| -> Vec<u32> {
        let seen = db::repeated::seen(&env.db, &[item(path)]).await.unwrap();
        let mut pages: Vec<u32> = seen.iter().map(|s| s.index).collect();
        pages.sort_unstable();
        pages
    };
    assert_eq!(
        noted("Saga v01.cbz").await,
        [1, 2, 3, 4, 15, 16, 17, 18, 19]
    );
    assert_eq!(noted("Saga v02.cbr").await, [1, 2]);
    // No checksums in these two, which is known now.
    assert!(noted("Saga v03.cbt").await.is_empty());
    assert!(noted("Saga v04").await.is_empty());

    // A file that was replaced is noted anew by the scan that finds it.
    write_cbz(&root.join("Saga v01.cbz"), 3, None);
    let s = env.rescan(2_000).await;
    assert_eq!(s.changed, 1, "{s}");
    assert!(unnoted(&env).await.is_empty());
    assert_eq!(noted("Saga v01.cbz").await, [1, 2]);
}
