//! ADR 0026 in the database: the conversion of old free text, the fill of older books (stopped
//! and carried on), locks, merges and splits, and the filter.

mod support;

use db::filter::Filter;
use db::works::{self, NewWork, WorkFilter};
use db::{Db, edit, genres};
use domain::genre::Source;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};

const NOW: i64 = 2_000_000_000;

/// A database from before migration 0019 with free-text genres, a provider record and a locked
/// book.
async fn old_database(path: &std::path::Path) {
    let options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .foreign_keys(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .unwrap();
    sqlx::migrate!("./migrations")
        .run_to(18, &pool)
        .await
        .unwrap();
    for sql in [
        "INSERT INTO works (id, title, genres, tags, title_key) VALUES
            (1, 'Comic', '[\"Dark Fantasy\",\"Seinen\"]', '[\"pirates\"]', 'comic'),
            (2, 'Matched', '[]', '[]', 'matched'),
            (3, 'Nothing', '[]', '[]', 'nothing')",
        "INSERT INTO metadata_sources (work_id, provider, external_id, raw_json, fetched_at,
             applied_at) VALUES (2, 'openlibrary', 'OL1W', '{}', 1, 1)",
        "INSERT INTO work_match (work_id, state, attempts, updated_at)
             VALUES (2, 'auto_matched', 0, 1)",
    ] {
        sqlx::query(sql).execute(&pool).await.unwrap();
    }
    pool.close().await;
}

async fn lists(db: &Db, id: i64) -> (Vec<String>, Vec<String>) {
    let work = works::get(db, id).await.unwrap().unwrap().work;
    (work.genre_list(), work.tag_list())
}

async fn waiting(db: &Db) -> Vec<(i64, String, i64)> {
    sqlx::query_as("SELECT work_id, stage, attempts FROM genre_backfill ORDER BY work_id")
        .fetch_all(db.pool())
        .await
        .unwrap()
}

#[tokio::test]
async fn old_genres_become_slugs_and_the_fill_survives_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("moreader.db");
    old_database(&path).await;

    let db = Db::open(&path).await.unwrap();
    // Converted at once, before anything is served; unmapped words are tags.
    assert_eq!(
        lists(&db, 1).await,
        (
            vec!["fantasy".to_owned()],
            vec!["Seinen".to_owned(), "pirates".to_owned()]
        )
    );
    assert_eq!(genres::pending_local(&db).await.unwrap(), [1, 2]);

    // Stopped after the first book...
    genres::finish_local(&db, 1, &[], NOW).await.unwrap();
    db.pool().close().await;
    // ... and carried on after a restart: only the second is left.
    let db = Db::open(&path).await.unwrap();
    assert_eq!(genres::pending_local(&db).await.unwrap(), [2]);
    // Its record had nothing: it is asked again later.
    genres::finish_local(&db, 2, &[], NOW).await.unwrap();
    assert_eq!(waiting(&db).await, [(2, "ask".to_owned(), 0)]);
    assert_eq!(genres::next_to_ask(&db, NOW).await.unwrap(), Some(2));

    // A provider that fails is waited for, and given up on in the end.
    genres::postpone_ask(&db, 2, NOW + 60, true, 3)
        .await
        .unwrap();
    assert_eq!(genres::next_to_ask(&db, NOW).await.unwrap(), None);
    assert_eq!(genres::next_to_ask(&db, NOW + 60).await.unwrap(), Some(2));
    genres::postpone_ask(&db, 2, NOW + 60, true, 3)
        .await
        .unwrap();
    genres::postpone_ask(&db, 2, NOW + 60, true, 3)
        .await
        .unwrap();
    assert!(waiting(&db).await.is_empty());

    // No match attempt was used.
    let attempts: i64 = sqlx::query_scalar("SELECT attempts FROM work_match WHERE work_id = 2")
        .fetch_one(db.pool())
        .await
        .unwrap();
    assert_eq!(attempts, 0);
}

#[tokio::test]
async fn a_locked_list_stays_until_it_is_handed_back() {
    let db = Db::open_in_memory().await.unwrap();
    let id = works::insert(
        &db,
        &NewWork {
            title: "Circe".into(),
            genres: vec!["Fantasy fiction".into()],
            tags: vec!["Greek gods".into()],
            ..NewWork::default()
        },
    )
    .await
    .unwrap();
    let patch = edit::WorkPatch {
        genres: Some(vec!["mythology".into()]),
        ..edit::WorkPatch::default()
    };
    edit::apply(&db, id, &patch, &["genres"], &[], NOW)
        .await
        .unwrap();
    // A provider's words change the tags, not the locked genres.
    let found = [(
        Source::Hardcover,
        vec!["Classics".to_owned(), "Witches".to_owned()],
    )];
    genres::finish_local(&db, id, &found, NOW).await.unwrap();
    let (g, t) = lists(&db, id).await;
    assert_eq!(g, ["mythology"]);
    assert_eq!(t, ["Witches", "Greek gods"]);
    // Handed back: the better source first.
    edit::apply(&db, id, &edit::WorkPatch::default(), &[], &["genres"], NOW)
        .await
        .unwrap();
    assert_eq!(lists(&db, id).await.0, ["classics", "fantasy"]);
}

#[tokio::test]
async fn merged_and_split_books_keep_what_their_sources_said() {
    let db = Db::open_in_memory().await.unwrap();
    let library = db::libraries::create(&db, "L", "/l", None)
        .await
        .unwrap()
        .id;
    let add = |title: &'static str, genre: &'static str| {
        let db = db.clone();
        async move {
            let id = works::insert(
                &db,
                &NewWork {
                    title: title.into(),
                    genres: vec![genre.into()],
                    ..NewWork::default()
                },
            )
            .await
            .unwrap();
            let item = support::item(&db, id, library, db::ItemKind::Epub, title).await;
            (id, item)
        }
    };
    let (plain, _) = add("Dune", "").await;
    let (rich, item) = add("Dune too", "Science fiction").await;
    edit::merge_works(&db, plain, &[rich], NOW).await.unwrap();
    assert_eq!(lists(&db, plain).await.0, ["science-fiction"]);
    let split = edit::split_item(&db, item, NOW).await.unwrap().unwrap();
    assert_eq!(lists(&db, split.new_work_id).await.0, ["science-fiction"]);
}

#[tokio::test]
async fn filters_take_several_genres_and_languages_and_count_only_what_is_seen() {
    let db = Db::open_in_memory().await.unwrap();
    let open = db::libraries::create(&db, "Open", "/a", None)
        .await
        .unwrap()
        .id;
    let shut = db::libraries::create(&db, "Shut", "/b", None)
        .await
        .unwrap()
        .id;
    for (title, genre, language, library) in [
        ("A", "Fantasy", "en", open),
        ("B", "Horror", "en-GB", open),
        ("C", "Poetry", "pt", open),
        ("D", "Fantasy", "fr", shut),
    ] {
        let id = works::insert(
            &db,
            &NewWork {
                title: title.into(),
                genres: vec![genre.into()],
                language: Some(language.into()),
                ..NewWork::default()
            },
        )
        .await
        .unwrap();
        support::item(&db, id, library, db::ItemKind::Epub, title).await;
    }
    let mut access = db::access::Access::unrestricted(1);
    let titles = async |json: &str, access: &db::access::Access| {
        let filter = WorkFilter {
            expr: Some(Filter::parse(json).unwrap()),
            ..WorkFilter::default()
        };
        works::search(&db, access, &filter, 50, 0)
            .await
            .unwrap()
            .works
            .iter()
            .map(|w| w.work.title.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        titles(r#"{"genre": ["fantasy", "horror"]}"#, &access).await,
        ["A", "B", "D"]
    );
    assert_eq!(
        titles(r#"{"language": ["en", "pt"]}"#, &access).await,
        ["A", "B", "C"]
    );
    assert!(titles(r#"{"genre": "no-such"}"#, &access).await.is_empty());

    access.libraries = Some(vec![open]);
    let facets = works::facets(&db, &access, &WorkFilter::default(), None)
        .await
        .unwrap();
    let genres: Vec<(&str, i64)> = facets.genres.iter().map(|(g, n)| (&**g, *n)).collect();
    assert_eq!(genres, [("fantasy", 1), ("horror", 1), ("poetry", 1)]);
    assert_eq!(
        facets.languages,
        [("en".to_owned(), 2), ("pt".to_owned(), 1)]
    );
    assert_eq!(facets.formats, [(db::ItemKind::Epub, 3)]);
}

/// Library ids are given out again: a deleted one leaves the default filters.
#[tokio::test]
async fn a_deleted_library_leaves_the_default_filters() {
    let db = Db::open_in_memory().await.unwrap();
    let user = support::user(&db, "me", db::UserRole::User).await;
    let keep = db::libraries::create(&db, "Keep", "/a", None)
        .await
        .unwrap()
        .id;
    let gone = db::libraries::create(&db, "Gone", "/b", None)
        .await
        .unwrap()
        .id;
    let patch = db::settings::Patch {
        library_filter: Some(Some(format!(r#"{{"libraries":[{keep},{gone}]}}"#))),
        ..db::settings::Patch::default()
    };
    db::settings::update(&db, user, patch, NOW).await.unwrap();
    db::libraries::delete(&db, gone).await.unwrap();
    let stored = db::settings::get(&db, user).await.unwrap().library_filter;
    assert_eq!(stored, Some(format!(r#"{{"libraries":[{keep}]}}"#)));
}

/// Migration 0020: authors that were already there get a sort name and their works its key.
#[tokio::test]
async fn old_authors_are_filed_at_the_next_start() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("moreader.db");
    old_database(&path).await;
    let options = SqliteConnectOptions::new()
        .filename(&path)
        .foreign_keys(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .unwrap();
    for sql in [
        "INSERT INTO authors (id, name, name_key) VALUES (1, 'Kentaro Miura', 'kentaro miura')",
        "INSERT INTO work_authors (work_id, author_id, role, position) VALUES (1, 1, 'author', 0)",
    ] {
        sqlx::query(sql).execute(&pool).await.unwrap();
    }
    pool.close().await;
    let db = Db::open(&path).await.unwrap();
    let (sort_name, key): (String, String) = sqlx::query_as(
        "SELECT a.sort_name, w.author_sort_key FROM works w, authors a WHERE w.id = 1",
    )
    .fetch_one(db.pool())
    .await
    .unwrap();
    assert_eq!((&*sort_name, &*key), ("Miura, Kentaro", "miura kentaro"));
}

/// The stored lists are made again when the mapping changes; locked ones stay.
#[tokio::test]
async fn a_new_version_of_the_rules_recomputes_the_lists() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("moreader.db");
    let db = Db::open(&path).await.unwrap();
    let add = async |title: &str| {
        works::insert(
            &db,
            &NewWork {
                title: title.into(),
                genres: vec!["Horror".into()],
                ..NewWork::default()
            },
        )
        .await
        .unwrap()
    };
    let free = add("Free").await;
    let locked = add("Locked").await;
    for (id, locks) in [(free, "[]"), (locked, r#"["genres"]"#)] {
        sqlx::query(r#"UPDATE works SET genres = '["poetry"]', locked_fields = ? WHERE id = ?"#)
            .bind(locks)
            .bind(id)
            .execute(db.pool())
            .await
            .unwrap();
    }
    sqlx::query("UPDATE genre_rules SET version = version + 1")
        .execute(db.pool())
        .await
        .unwrap();
    db.pool().close().await;
    let db = Db::open(&path).await.unwrap();
    assert_eq!(lists(&db, free).await.0, ["horror"]);
    assert_eq!(lists(&db, locked).await.0, ["poetry"]);
}

/// `comics` is for comics, an unknown word of an old filter matches tags, and linking keeps what
/// a person set.
#[tokio::test]
async fn comics_old_filters_and_linked_books() {
    let db = Db::open_in_memory().await.unwrap();
    let library = db::libraries::create(&db, "L", "/l", None)
        .await
        .unwrap()
        .id;
    let id = works::insert(
        &db,
        &NewWork {
            title: "Sapiens".into(),
            genres: vec!["Comic books, strips".into(), "History".into()],
            tags: vec!["Re:Zero".into(), "Fate/stay night".into()],
            ..NewWork::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(lists(&db, id).await.0, ["comics", "history"]);
    support::item(&db, id, library, db::ItemKind::Epub, "sapiens").await;
    let (genres_now, tags) = lists(&db, id).await;
    assert_eq!(genres_now, ["history"]);
    assert_eq!(tags, ["Re:Zero", "Fate/stay night"]);

    let filter = WorkFilter {
        expr: Some(Filter::parse(r#"{"genre": "re:zero"}"#).unwrap()),
        ..WorkFilter::default()
    };
    let access = db::access::Access::unrestricted(1);
    let found = works::search(&db, &access, &filter, 10, 0).await.unwrap();
    assert_eq!(found.total, 1);
}
