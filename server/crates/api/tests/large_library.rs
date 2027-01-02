//! How long the routes take on a large library.
//!
//! The measurement is ignored: it takes a while and only prints. Run it with a release build:
//!
//! ```text
//! cargo test --release -p api --test large_library -- --ignored --nocapture
//! ```
//!
//! - `MOREADER_BENCH_WORKS` (default 20000, at least 8000): how many works to make.
//! - `MOREADER_BENCH_DB`: keep the database in this file, and use it if it is there. A copy of one
//!   made by an older version measures the upgrade too.
//! - `MOREADER_BENCH_ONLY`: only the routes whose name contains this text.
//! - `MOREADER_BENCH_ROUNDS` (default 7): requests per route; the median is printed.

mod common;

use std::path::Path;
use std::time::{Duration, Instant};

use api::AppState;
use common::{App, Req, test_config};
use db::Db;

/// Fill an empty database with `works` works, in the proportions of a home library, and three
/// users: `admin`, `reader` (reads and writes a lot) and `kid` (two libraries, an age limit).
/// Nothing here is random: two runs give the same rows. What SQL cannot compute (sort names,
/// title keys) is left for the server to fill when it opens the database.
async fn populate(db: &Db, works: i64) {
    let hash = {
        // One real password hash for all three.
        let app = App::from_state(
            AppState::with_config(Db::open_in_memory().await.unwrap(), test_config()),
            tempfile::tempdir().unwrap(),
        );
        app.setup_admin().await;
        let hash: String = sqlx::query_scalar("SELECT password_hash FROM users")
            .fetch_one(app.db().pool())
            .await
            .unwrap();
        hash
    };
    let mut tx = db.pool().begin().await.unwrap();
    for sql in [
        "CREATE TEMP TABLE bench (works INTEGER, hash TEXT)".to_owned(),
        format!("INSERT INTO bench VALUES ({works}, '{hash}')"),
        "INSERT INTO users (id, username, password_hash, role, library_access, max_age_rating, allow_unrated)
         SELECT 1, 'admin', hash, 'admin', 'all', NULL, 1 FROM bench
         UNION ALL SELECT 2, 'reader', hash, 'user', 'all', NULL, 1 FROM bench
         UNION ALL SELECT 3, 'kid', hash, 'user', 'some', 'Teen', 1 FROM bench"
            .to_owned(),
        "INSERT INTO libraries (id, name, root, kind_hint) VALUES (1, 'Books', '/b', 'ebooks'),
             (2, 'Comics', '/c', 'comics'), (3, 'Audiobooks', '/a', 'audiobooks')"
            .to_owned(),
        "INSERT INTO user_libraries VALUES (3, 1), (3, 2)".to_owned(),
        "CREATE TEMP TABLE n (i INTEGER PRIMARY KEY)".to_owned(),
        "WITH RECURSIVE c (i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM c WHERE i < (SELECT works * 2 FROM bench))
         INSERT INTO n SELECT i FROM c"
            .to_owned(),
        // 0 to 9: 6 of 10 are books, 3 comics, 1 an audiobook; scattered, as folders are.
        "CREATE TEMP TABLE w (i INTEGER PRIMARY KEY, sort INTEGER, r INTEGER, word TEXT, word2 TEXT)"
            .to_owned(),
        "WITH words (k, word) AS (VALUES (0, 'Água'), (1, 'The Winter'), (2, 'Élan'), (3, 'Shadow'),
             (4, 'O Cortiço'), (5, 'Night'), (6, 'Über'), (7, 'A Memory'), (8, 'Zen'), (9, 'Ilha'),
             (10, 'River'), (11, 'Ação'), (12, 'Glass'), (13, 'Não'), (14, 'Stone'), (15, 'Öde'))
         INSERT INTO w SELECT i, i % 10, (i * 7919) % 10007, a.word, b.word
         FROM n JOIN words a ON a.k = (i * 7919) % 16 JOIN words b ON b.k = (i * 104729 / 16) % 16
         WHERE i <= (SELECT works FROM bench)"
            .to_owned(),
        // Comics 15 to a series, one book in three in a series of 4.
        "INSERT INTO series (id, name, name_key)
         SELECT i, 'Série ' || i, lower('série ' || i) FROM n WHERE i <= (SELECT works / 10 + 2 FROM bench)"
            .to_owned(),
        "INSERT INTO works (id, title, subtitle, description, series_id, series_index, language, isbn,
             published_year, volume_number, age_rating, genres, tags, created_at, updated_at)
         SELECT i, word || ' of ' || word2 || ' ' || r, CASE WHEN r % 4 = 0 THEN 'A ' || word2 || ' story' END,
             CASE WHEN r % 10 < 8 THEN substr(replace(hex(zeroblob(1000)), '00', word || ' and ' || word2 || ', '), 1, 200 + r % 1800) END,
             CASE WHEN sort >= 6 AND sort < 9 THEN i / 50 + 1
                  WHEN sort < 2 THEN (SELECT works / 50 + 2 FROM bench) + i / 20 END,
             CASE WHEN sort >= 6 AND sort < 9 THEN i % 50 WHEN sort < 2 THEN i % 20 / 10 + 1 END,
             CASE r % 5 WHEN 0 THEN 'pt-BR' WHEN 1 THEN 'fr' WHEN 2 THEN NULL ELSE 'en' END,
             CASE WHEN sort < 6 AND r % 2 = 0 THEN printf('978%010d', i) END,
             1950 + r % 75,
             CASE WHEN sort >= 6 AND sort < 9 THEN i % 50 END,
             CASE r % 9 WHEN 0 THEN 'Teen' WHEN 1 THEN 'Mature 17+' WHEN 2 THEN 'Everyone' END,
             CASE r % 6 WHEN 0 THEN '[\"fantasy\",\"adventure\"]' WHEN 1 THEN '[\"history\"]'
                 WHEN 2 THEN '[\"science-fiction\",\"fantasy\",\"horror\"]' WHEN 3 THEN '[\"poetry\"]'
                 WHEN 4 THEN '[\"mystery\",\"thriller\"]' ELSE '[]' END,
             (SELECT json_group_array(CASE k.i % 3 WHEN 0 THEN 'tag ' || ((r + k.i * 31) % 300)
                 WHEN 1 THEN 'tag ' || ((i + k.i * 17) % 2111) ELSE 'Tag ' || ((r + k.i) % 17) END)
              FROM n k WHERE k.i <= 5 + i % 11),
             1600000000 + i * 1000, 1600000000 + i * 1000
         FROM w"
            .to_owned(),
        "INSERT INTO authors (id, name, name_key)
         SELECT i, CASE i % 4 WHEN 0 THEN 'João Álvares ' WHEN 1 THEN 'Ursula Le Guin ' WHEN 2 THEN 'Émile Zola '
             ELSE 'Mary Ann Smith ' END || i, lower('author ' || i)
         FROM n WHERE i <= (SELECT works / 5 FROM bench)"
            .to_owned(),
        "INSERT INTO work_authors (work_id, author_id, role, position)
         SELECT i, r % (SELECT works / 6 FROM bench) + 1, 'author', 0 FROM w
         UNION ALL SELECT i, (r * 31) % (SELECT works / 6 FROM bench) + 1, 'translator', 1 FROM w WHERE r % 5 = 0
         UNION ALL SELECT i, i % 200 + 1, 'narrator', 2 FROM w WHERE sort = 9"
            .to_owned(),
        "INSERT INTO items (id, library_id, work_id, kind, root_path, duration_s, pages, added_at, updated_at)
         SELECT i, CASE WHEN sort < 6 THEN 1 WHEN sort < 9 THEN 2 ELSE 3 END, i,
             CASE WHEN sort < 5 THEN 'epub' WHEN sort < 6 THEN 'pdf' WHEN sort < 9 THEN 'comic' ELSE 'audio' END,
             'folder ' || (i / 40) || '/file ' || i, CASE WHEN sort = 9 THEN 36000 END,
             CASE WHEN sort < 9 THEN 100 + r % 400 END, 1600000000 + i * 1000, 1600000000 + i * 1000
         FROM w
         UNION ALL SELECT i + (SELECT works FROM bench), 1, i, 'pdf', 'other/file ' || i, NULL, 300,
             1600000000 + i * 1000, 1600000000 + i * 1000 FROM w WHERE sort = 1"
            .to_owned(),
        "INSERT INTO item_files (item_id, library_id, path, fingerprint, size, track_no, mtime_ns, inode)
         SELECT it.id, it.library_id, it.root_path || '/' || t.i, 'fp-' || it.id || '-' || t.i, 1000000, t.i, 1, it.id
         FROM items it JOIN n t ON t.i <= CASE WHEN it.kind = 'audio' THEN 12 ELSE 1 END"
            .to_owned(),
        "INSERT INTO chapters (item_id, position, title, start_s)
         SELECT it.id, t.i, 'Chapter ' || t.i, t.i * 600.0 FROM items it JOIN n t ON t.i <= 20 WHERE it.kind = 'audio'"
            .to_owned(),
        "INSERT INTO covers (work_id, path, source) SELECT i, 'covers/' || i || '.jpg', 'file' FROM w WHERE r % 10 > 0"
            .to_owned(),
        "INSERT INTO metadata_sources (work_id, provider, external_id, raw_json, fetched_at, applied_at)
         SELECT i, CASE r % 3 WHEN 0 THEN 'hardcover' ELSE 'openlibrary' END, i,
             json_object('title', word, 'text', substr(replace(hex(zeroblob(400)), '00', word2 || ' '), 1, 2500)), 1, 1
         FROM w WHERE sort < 6 AND r % 10 < 7"
            .to_owned(),
        "INSERT INTO work_genre_sources (work_id, source, terms) SELECT i, 'file', '[\"Fantasy\",\"Tag\"]' FROM w".to_owned(),
        "INSERT INTO work_match (work_id, state, score, updated_at)
         SELECT i, CASE r % 10 WHEN 0 THEN 'needs_review' WHEN 1 THEN 'no_match' ELSE 'auto_matched' END, 0.9, 1
         FROM w WHERE sort < 6"
            .to_owned(),
        // What the readers did: `reader` a lot, the others a little.
        "INSERT INTO reads (user_id, work_id, status, started_on, finished_on, created_at, updated_at)
         SELECT 2, i, CASE WHEN r % 40 = 1 THEN 'reading' WHEN r % 40 = 2 THEN 'want' WHEN r % 40 = 3 THEN 'abandoned' ELSE 'finished' END,
             NULL, CASE WHEN r % 40 > 3 OR r % 40 = 0 THEN date('2010-01-01', '+' || (i * 37 % 6000) || ' days') END,
             1600000000 + i, 1600000000 + i FROM w WHERE i % 10 = 3 AND i <= 20000
         UNION ALL SELECT 1, i, 'finished', NULL, '2024-05-01', 1600000000 + i, 1600000000 + i FROM w WHERE i % 97 = 0"
            .to_owned(),
        "INSERT INTO reviews (user_id, work_id, rating_half_stars, body, private, created_at, updated_at)
         SELECT 2, i, r % 10 + 1, CASE WHEN r % 3 = 0 THEN 'I liked it: ' || word || ' and ' || word2 ELSE '' END, 1,
             1600000000 + i, 1600000000 + i FROM w WHERE i % 20 = 3 AND i <= 20000"
            .to_owned(),
        "INSERT INTO progress (user_id, item_id, locator_json, percent, updated_at, changed_at)
         SELECT 2, i, '{\"href\":\"ch1.xhtml\",\"locations\":{\"progression\":0.5}}', r % 100, 1600000000 + i, 1600000000 + i
         FROM w WHERE i % 15 = 3 AND i <= 20000"
            .to_owned(),
        "INSERT INTO listening_sessions (user_id, item_id, started_at, seconds, client_id)
         SELECT 2, (i % 100) * 10 + 9, 1700000000 + i * 60, 15, 'c' || i FROM n WHERE i <= 20000"
            .to_owned(),
        "INSERT INTO annotations (id, user_id, item_id, kind, locator_json, text, color, created_at, updated_at)
         SELECT 'annotation-' || i, 2, (i % 300) * 10 + 3, 'highlight', '{\"href\":\"ch1.xhtml\"}', 'some words of the book', 'yellow',
             1600000000 + i, 1600000000 + i FROM n WHERE i <= 3000"
            .to_owned(),
        "INSERT INTO clippings (id, user_id, work_id, item_id, library_id, kind, locator_json, quote, note, search_text, created_at, updated_at)
         SELECT 'clipping-' || i, 2, (i % 700) * 10 + 3, (i % 700) * 10 + 3, 1, 'quote', '{\"href\":\"ch1.xhtml\"}',
             'A sentence worth keeping, number ' || i, 'a note', 'a sentence worth keeping number ' || i || ' a note',
             1600000000 + i, 1600000000 + i FROM n WHERE i <= 5000"
            .to_owned(),
        "INSERT INTO hidden_works (user_id, work_id) SELECT 2, i FROM w WHERE i % 200 = 7".to_owned(),
        "INSERT INTO collections (id, user_id, name, kind, filter_json, position)
         SELECT i, 2, 'Folder ' || i, 'folder', NULL, i FROM n WHERE i <= 20
         UNION ALL SELECT i, 2, 'Smart ' || i, 'smart', '{\"all\":[{\"genre\":\"fantasy\"},{\"read_status\":\"unread\"}]}', i
         FROM n WHERE i BETWEEN 21 AND 23"
            .to_owned(),
        "INSERT INTO collection_works (collection_id, work_id, position)
         SELECT c.i, w.i, w.i FROM n c JOIN w ON w.i % 400 = c.i WHERE c.i <= 20"
            .to_owned(),
        // A long reading list: one book in ten.
        "INSERT INTO collections (id, user_id, name, kind, ordered, position, visibility)
         VALUES (30, 2, 'Long', 'folder', 1, 30, 'shared')"
            .to_owned(),
        "INSERT INTO collection_works (collection_id, work_id, position) SELECT 30, i, r FROM w WHERE i % 10 = 4"
            .to_owned(),
        // Time read and listened (ADR 0039, 3): an hour and a half a day in chunks of a minute, for three
        // years, and 200 others with a little each.
        "WITH RECURSIVE c (i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM c WHERE i < 100000)
         INSERT INTO reading_sessions (user_id, item_id, started_at, seconds, words, client_id)
         SELECT 2, (i / 600) % 5000 + 1, 1640995200 + (i / 90) * 86400 + (i % 90) * 60, 60, 250, 'r' || i FROM c"
            .to_owned(),
        "INSERT INTO users (id, username, password_hash, role, library_access, allow_unrated)
         SELECT 1000 + i, 'user ' || i, '', 'user', 'all', 1 FROM n WHERE i <= 200"
            .to_owned(),
        "INSERT INTO reading_sessions (user_id, item_id, started_at, seconds, client_id)
         SELECT 1001 + i % 200, i % 5000 + 1, 1640995200 + i * 600, 60, 'r' || i FROM n"
            .to_owned(),
        "INSERT INTO progress (user_id, item_id, locator_json, percent, updated_at, changed_at)
         SELECT 1000 + u.i, (p.i * 97 + u.i * 31) % 5000 + 1, '{\"href\":\"ch1.xhtml\"}', p.i % 100, 1600000000, 1600000000
         FROM n u JOIN n p ON p.i <= 50 WHERE u.i <= 200 GROUP BY 1, 2"
            .to_owned(),
        // The words of a diligent reader.
        "INSERT INTO user_words (user_id, id, word, language, word_key, lang_key, sentence, work_id, item_id, search,
             created_at, updated_at, looked_at)
         SELECT 2, 'word-' || i, 'word' || i, 'en', 'word' || i, 'en', 'A sentence of the book around it.', i % 5000 + 1,
             i % 5000 + 1, 'word' || i || ' a sentence of the book around it', 1, 1, 1600000000 + i FROM n WHERE i <= 20000"
            .to_owned(),
        // A history that was imported, of books that are not in the library.
        "INSERT INTO works (id, title, genres, tags, title_key, sort_title, gone_at, imported_by, created_at, updated_at)
         SELECT 1000000 + i, 'Imported ' || i, '[]', '[]', 'imported ' || i, 'imported ' || i, 1, 2, 1, 1 FROM n WHERE i <= 2000"
            .to_owned(),
        "INSERT INTO reads (user_id, work_id, status, finished_on, created_at, updated_at)
         SELECT 2, 1000000 + i, 'finished', date('2010-01-01', '+' || i || ' days'), 1, 1 FROM n WHERE i <= 2000"
            .to_owned(),
        // The pages of all comics are noted; the second one is the same in a series. Some are hidden.
        "INSERT INTO page_mark_reads (item_id, fingerprint)
         SELECT it.id, f.fingerprint FROM items it JOIN item_files f ON f.item_id = it.id WHERE it.kind = 'comic'"
            .to_owned(),
        "INSERT INTO page_marks (item_id, page_index, crc32, size)
         SELECT it.id, p.i, CASE p.i WHEN 1 THEN it.work_id / 50 ELSE it.id * 10 + p.i END, 100000
         FROM items it JOIN n p ON p.i <= 9 WHERE it.kind = 'comic'"
            .to_owned(),
        "INSERT INTO hidden_pages (series_id, crc32, size, sample_index, hidden_at)
         SELECT i, i - 1, 100000, 1, 1 FROM n WHERE i <= 100"
            .to_owned(),
        // Every audiobook has an ASIN and was asked about.
        "UPDATE works SET asin = printf('B%09d', id) WHERE id IN (SELECT work_id FROM items WHERE kind = 'audio')"
            .to_owned(),
        "UPDATE item_files SET duration_s = 3000 WHERE item_id IN (SELECT id FROM items WHERE kind = 'audio')"
            .to_owned(),
        "INSERT INTO chapter_lookups (item_id, asin, duration_s)
         SELECT it.id, b.asin, 36000 FROM items it JOIN works b ON b.id = it.work_id WHERE it.kind = 'audio'"
            .to_owned(),
        "DROP TABLE w".to_owned(),
        "DROP TABLE n".to_owned(),
        "DROP TABLE bench".to_owned(),
    ] {
        sqlx::query(sqlx::AssertSqlSafe(sql.clone()))
            .execute(&mut *tx)
            .await
            .unwrap_or_else(|e| panic!("{e}: {sql}"));
    }
    tx.commit().await.unwrap();
}

/// The app over the database file, opened twice: what the first start after an upgrade or an
/// import takes, and what every other start takes.
async fn open(path: &Path, works: i64) -> App {
    if !path.exists() {
        let start = Instant::now();
        let db = Db::open(path).await.unwrap();
        populate(&db, works).await;
        db.close().await;
        println!("made {works} works in {:.1?}", start.elapsed());
    }
    for what in ["first start", "next start"] {
        let start = Instant::now();
        let db = Db::open(path).await.unwrap();
        println!("{what}: {:.0?}", start.elapsed());
        db.close().await;
    }
    let size = std::fs::metadata(path).unwrap().len();
    println!("database: {} MB", size / 1_000_000);
    let config = tempfile::tempdir().unwrap();
    let state = AppState::with_config(Db::open(path).await.unwrap(), test_config())
        .with_config_dir(config.path());
    App::from_state(state, config)
}

fn encoded(filter: &str) -> String {
    filter
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() {
                char::from(b).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "a measurement, not a check"]
async fn timings() {
    let env = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    let number = |name: &str, default: i64| env(name).map_or(default, |v| v.parse().unwrap());
    let works = number("MOREADER_BENCH_WORKS", 20_000);
    let rounds = usize::try_from(number("MOREADER_BENCH_ROUNDS", 7)).unwrap();
    let only = env("MOREADER_BENCH_ONLY").unwrap_or_default();
    let dir = tempfile::tempdir().unwrap();
    let path = env("MOREADER_BENCH_DB").map_or_else(|| dir.path().join("bench.db"), Into::into);

    let app = open(&path, works).await;
    let reader = app.token("reader", "bench").await;
    let kid = app.token("kid", "bench").await;
    let (_, opds) = app.app_password(&reader, "opds", "any").await;

    let filter = |f: &str| format!("/api/v1/works?limit=60&filter={}", encoded(f));
    let deep = works * 3 / 4;
    // Not a time to come: a phone with such a one starts over.
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let routes: Vec<(&str, String)> = [
        ("works, by title", "/api/v1/works?limit=60".to_owned()),
        ("works, 200 of them", "/api/v1/works?limit=200".to_owned()),
        (
            "works, far down",
            format!("/api/v1/works?limit=60&offset={deep}"),
        ),
        (
            "works, by author",
            "/api/v1/works?limit=60&sort=author".to_owned(),
        ),
        (
            "works, newest",
            "/api/v1/works?limit=60&sort=added".to_owned(),
        ),
        (
            "works, by year",
            "/api/v1/works?limit=60&sort=published".to_owned(),
        ),
        (
            "works, by series",
            "/api/v1/works?limit=60&sort=series".to_owned(),
        ),
        (
            "works, by rating",
            "/api/v1/works?limit=60&sort=rating".to_owned(),
        ),
        (
            "works, last read",
            "/api/v1/works?limit=60&sort=last_read".to_owned(),
        ),
        (
            "works, a library",
            "/api/v1/works?limit=60&library_id=1".to_owned(),
        ),
        (
            "works, a kind",
            "/api/v1/works?limit=60&kind=audio".to_owned(),
        ),
        (
            "works, q",
            "/api/v1/works?limit=60&q=winter%2042".to_owned(),
        ),
        ("works, a genre", filter(r#"{"genre":"fantasy"}"#)),
        ("works, a language", filter(r#"{"language":"en"}"#)),
        (
            "works, finished in",
            filter(r#"{"finished_on":{"from":"2012-01-01","to":"2015-06-01"}}"#),
        ),
        ("works, unread", filter(r#"{"read_status":"unread"}"#)),
        (
            "works, needs review",
            filter(r#"{"match_state":"needs_review"}"#),
        ),
        ("works/ids", "/api/v1/works/ids".to_owned()),
        ("library, by title", "/api/v1/library?limit=60".to_owned()),
        (
            "library, 200 of them",
            "/api/v1/library?limit=200".to_owned(),
        ),
        (
            "library, far down",
            format!("/api/v1/library?limit=60&offset={}", deep / 2),
        ),
        (
            "library, by author",
            "/api/v1/library?limit=60&sort=author".to_owned(),
        ),
        (
            "library, newest",
            "/api/v1/library?limit=60&sort=added".to_owned(),
        ),
        (
            "library, by year",
            "/api/v1/library?limit=60&sort=published".to_owned(),
        ),
        (
            "library, by series",
            "/api/v1/library?limit=60&sort=series".to_owned(),
        ),
        (
            "library, by rating",
            "/api/v1/library?limit=60&sort=rating".to_owned(),
        ),
        (
            "library, last read",
            "/api/v1/library?limit=60&sort=last_read".to_owned(),
        ),
        (
            "library, a library",
            "/api/v1/library?limit=60&library_id=1".to_owned(),
        ),
        (
            "library, q",
            "/api/v1/library?limit=60&q=winter%2042".to_owned(),
        ),
        (
            "library, q of a series",
            "/api/v1/library?limit=60&q=s%C3%A9rie%2012".to_owned(),
        ),
        (
            "library, a genre",
            format!(
                "/api/v1/library?limit=60&filter={}",
                encoded(r#"{"genre":"fantasy"}"#)
            ),
        ),
        ("library/ids", "/api/v1/library/ids".to_owned()),
        ("facets", "/api/v1/facets".to_owned()),
        ("genres", "/api/v1/genres".to_owned()),
        ("facets, tag_q", "/api/v1/facets?tag_q=tag%2012".to_owned()),
        (
            "facets, a tag",
            format!("/api/v1/facets?filter={}", encoded(r#"{"tag":"tag 3"}"#)),
        ),
        ("works, a tag", filter(r#"{"tag":"tag 3"}"#)),
        (
            "library, tags",
            format!(
                "/api/v1/library?limit=60&filter={}",
                encoded(r#"{"tag":["tag 3","tag 1000"]}"#)
            ),
        ),
        (
            "library, a long shelf in order",
            format!(
                "/api/v1/library?limit=60&sort=shelf&filter={}",
                encoded(r#"{"in_collection":30}"#)
            ),
        ),
        (
            "library/ids, a long shelf",
            format!(
                "/api/v1/library/ids?sort=shelf&filter={}",
                encoded(r#"{"in_collection":30}"#)
            ),
        ),
        ("series", "/api/v1/series?limit=60".to_owned()),
        (
            "series, last read",
            "/api/v1/series?limit=60&sort=last_read".to_owned(),
        ),
        (
            "series, a library",
            "/api/v1/series?limit=60&library_id=1".to_owned(),
        ),
        ("series/ids", "/api/v1/series/ids".to_owned()),
        ("a series", "/api/v1/series/5".to_owned()),
        ("a work", "/api/v1/works/13".to_owned()),
        ("similar", "/api/v1/works/13/similar".to_owned()),
        ("similar to a series", "/api/v1/series/5/similar".to_owned()),
        ("recommendations", "/api/v1/me/recommendations".to_owned()),
        (
            "journal",
            "/api/v1/me/journal?limit=30&include_clipped=true".to_owned(),
        ),
        (
            "journal, q",
            "/api/v1/me/journal?limit=30&include_clipped=true&q=winter".to_owned(),
        ),
        ("journal summary", "/api/v1/me/journal/summary".to_owned()),
        (
            "clippings of a series",
            "/api/v1/series/5/clippings".to_owned(),
        ),
        ("clippings", "/api/v1/me/clippings?limit=50".to_owned()),
        ("annotations", "/api/v1/me/annotations?limit=50".to_owned()),
        ("reads", "/api/v1/me/reads?limit=50".to_owned()),
        ("stats", "/api/v1/me/stats?year=2024".to_owned()),
        ("activity", "/api/v1/me/activity?year=2024".to_owned()),
        ("words", "/api/v1/me/words?limit=50".to_owned()),
        ("words, q", "/api/v1/me/words?limit=50&q=word199".to_owned()),
        (
            "in step, no audiobook",
            "/api/v1/works/1/in-step?item=1".to_owned(),
        ),
        ("continue", "/api/v1/continue".to_owned()),
        ("sync: progress, all", "/api/v1/progress?since=0".to_owned()),
        (
            "sync: progress, none new",
            format!("/api/v1/progress?since={now}"),
        ),
        (
            "sync: changes, all",
            "/api/v1/me/changes?since=0".to_owned(),
        ),
        (
            "sync: changes, none new",
            format!("/api/v1/me/changes?since={now}"),
        ),
        ("folders", "/api/v1/collections".to_owned()),
        (
            "folders, counted",
            "/api/v1/collections?kind=epub".to_owned(),
        ),
        ("a folder", "/api/v1/collections/3/works".to_owned()),
        ("a smart folder", "/api/v1/collections/21/works".to_owned()),
        ("libraries", "/api/v1/libraries/summary".to_owned()),
        ("hidden", "/api/v1/me/hidden".to_owned()),
        ("auth/me", "/api/v1/auth/me".to_owned()),
        ("chapters", "/api/v1/items/29/chapters".to_owned()),
    ]
    .into();
    let feeds = [
        ("OPDS all", "/opds/all"),
        ("OPDS new", "/opds/new"),
        ("OPDS authors", "/opds/authors"),
        ("OPDS series", "/opds/series"),
        ("OPDS search", "/opds/search?q=winter"),
    ];

    println!("\n| route | reader ms | kid ms | answer KB |\n|---|---|---|---|");
    let mut total = Duration::ZERO;
    for (name, uri) in &routes {
        if !name.contains(&only) {
            continue;
        }
        let (mine, size) = median(&app, rounds, || Req::get(uri).bearer(&reader)).await;
        // A narrower user is asked about lists, not about ids they may not see.
        let (theirs, _) = median(&app, rounds, || Req::get(uri).bearer(&kid)).await;
        total += mine + theirs;
        println!(
            "| {name} | {} | {} | {} |",
            ms(mine),
            ms(theirs),
            size / 1000
        );
    }
    // Finding duplicates (ADR 0039, 12) is for admins only, and has to stay under a second.
    if "duplicates".contains(&only) {
        let admin = app.token("admin", "bench").await;
        let uri = "/api/v1/works/duplicates";
        let (time, size) = median(&app, rounds, || Req::get(uri).bearer(&admin)).await;
        let found = app.send(Req::get(uri).bearer(&admin)).await.json["total"].clone();
        println!(
            "| duplicates ({found} groups), as admin | {} | | {} |",
            ms(time),
            size / 1000
        );
    }
    if "repeated pages".contains(&only) {
        let admin = app.token("admin", "bench").await;
        let uri = "/api/v1/series/5/repeated-pages";
        let (time, size) = median(&app, rounds, || Req::get(uri).bearer(&admin)).await;
        println!(
            "| repeated pages, as admin | {} | | {} |",
            ms(time),
            size / 1000
        );
    }
    // What runs by itself: after each scan, and every few minutes.
    if "background".contains(&only) {
        let db = app.db();
        for what in [
            "comics to note",
            "chapters to fetch",
            "imported books that arrived",
        ] {
            let mut times = Vec::new();
            for _ in 0..rounds {
                let start = Instant::now();
                match what {
                    "comics to note" => {
                        assert!(db::repeated::unread(db, 0, 100).await.unwrap().is_empty());
                    }
                    "chapters to fetch" => {
                        assert!(db::chapters::due(db, 1, 20).await.unwrap().is_empty());
                        assert_eq!(db::chapters::next_retry_at(db).await.unwrap(), None);
                    }
                    _ => assert_eq!(db::imports::join_arrived(db, 1).await.unwrap(), 0),
                }
                times.push(start.elapsed());
            }
            times.sort();
            println!(
                "| background: {what} | {} | | |",
                ms(times[times.len() / 2])
            );
        }
    }
    // The covers of a grid, all asked for at once as a browser does; the thumbnails are there.
    let shown = [13, 23, 33, 43, 63];
    let covers = app.config.path().join("covers");
    std::fs::create_dir_all(&covers).unwrap();
    for work in shown {
        let cover = image::RgbImage::from_fn(600, 900, |x, y| {
            image::Rgb([(x % 251) as u8, (y % 241) as u8, (x * y % 239) as u8])
        });
        cover.save(covers.join(format!("{work}.jpg"))).unwrap();
        let first = app
            .send(Req::get(&format!("/api/v1/works/{work}/cover?size=thumb")).bearer(&reader))
            .await;
        assert_eq!(first.status, 200, "{work}: {:?}", first.json);
    }
    let mut times = Vec::new();
    for _ in 0..rounds {
        let start = Instant::now();
        let mut grid = tokio::task::JoinSet::new();
        for i in 0..60 {
            let request = Req::get(&format!(
                "/api/v1/works/{}/cover?size=thumb",
                shown[i % shown.len()]
            ))
            .bearer(&reader);
            grid.spawn(app.answer(request));
        }
        let bytes: usize = grid.join_all().await.iter().sum();
        times.push((start.elapsed(), bytes));
    }
    times.sort();
    let (time, bytes) = times[times.len() / 2];
    println!("| 60 covers at once | {} | | {} |", ms(time), bytes / 1000);

    for (name, uri) in feeds {
        if !name.contains(&only) {
            continue;
        }
        let (time, size) = median(&app, rounds, || Req::get(uri).basic("reader", &opds)).await;
        total += time;
        println!("| {name} | {} | | {} |", ms(time), size / 1000);
    }
    println!("| all together | {} | | |", ms(total));
    for key in ["VmRSS", "VmHWM", "RssAnon"] {
        let status = std::fs::read_to_string("/proc/self/status").unwrap();
        println!("{}", status.lines().find(|l| l.starts_with(key)).unwrap());
    }
}

fn ms(d: Duration) -> String {
    format!("{:.1}", d.as_secs_f64() * 1000.0)
}

/// The median time of `rounds` requests after one that warms the caches, and the size of the
/// answer.
async fn median(app: &App, rounds: usize, request: impl Fn() -> Req) -> (Duration, usize) {
    let first = app.send(request()).await;
    // 204: a book with nothing to answer. 404: a work the narrower user may not see.
    assert!(
        matches!(first.status.as_u16(), 200 | 204 | 404),
        "{:?}",
        first.json
    );
    let mut times = Vec::with_capacity(rounds);
    for _ in 0..rounds {
        let start = Instant::now();
        app.send(request()).await;
        times.push(start.elapsed());
    }
    times.sort();
    (times[times.len() / 2], first.body.len())
}
