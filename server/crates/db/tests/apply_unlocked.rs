//! Writes that must respect the locks as they are *now*, not as the caller last saw them
//! (`edit::apply_unlocked`, `covers::store_cover_unless_locked`).

use db::edit::{self, PatchOutcome, SeriesPatch, WorkPatch};
use db::works::{self, NewWork};
use db::{Db, covers};

async fn work(db: &Db, title: &str) -> i64 {
    works::insert(
        db,
        &NewWork {
            title: title.into(),
            description: Some("old".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap()
}

fn provider_patch() -> WorkPatch {
    WorkPatch {
        title: Some("Provider title".into()),
        description: Some(Some("Provider description".into())),
        language: Some(Some("en".into())),
        series: Some(Some(SeriesPatch {
            name: "Saga".into(),
            index: Some(2.0),
        })),
        authors: Some(vec!["Provider Author".into()]),
        ..Default::default()
    }
}

#[tokio::test]
async fn a_field_locked_after_the_snapshot_is_dropped_from_the_patch() {
    let db = Db::open_in_memory().await.unwrap();
    let id = work(&db, "Old title").await;
    // The caller computed `provider_patch` from a snapshot with no locks...
    let patch = provider_patch();
    // ... then a person edited and locked title, series and authors.
    let mine = WorkPatch {
        title: Some("Mine".into()),
        ..Default::default()
    };
    edit::apply(&db, id, &mine, &["title", "series", "authors"], &[], 5)
        .await
        .unwrap();

    let outcome = edit::apply_unlocked(&db, id, &patch, 9).await.unwrap();
    assert_eq!(
        outcome,
        PatchOutcome::Written(vec!["description", "language"])
    );

    let w = works::get(&db, id).await.unwrap().unwrap();
    assert_eq!(w.work.title, "Mine", "locked: unchanged");
    assert_eq!(w.work.series_id, None, "locked: unchanged");
    assert!(w.authors.is_empty(), "locked: unchanged");
    assert_eq!(w.work.description.as_deref(), Some("Provider description"));
    assert_eq!(w.work.language.as_deref(), Some("en"));
    assert_eq!(w.work.locked(), ["authors", "series", "title"]);
    assert_eq!(w.work.updated_at, 9);
}

#[tokio::test]
async fn a_patch_of_only_locked_fields_writes_nothing() {
    let db = Db::open_in_memory().await.unwrap();
    let id = work(&db, "Old title").await;
    edit::apply(&db, id, &WorkPatch::default(), &["title"], &[], 5)
        .await
        .unwrap();
    let patch = WorkPatch {
        title: Some("Provider title".into()),
        ..Default::default()
    };
    let outcome = edit::apply_unlocked(&db, id, &patch, 9).await.unwrap();
    assert_eq!(outcome, PatchOutcome::Written(Vec::new()));
    let w = works::get(&db, id).await.unwrap().unwrap();
    assert_eq!(w.work.title, "Old title");
    assert_eq!(
        w.work.updated_at, 5,
        "nothing was written, not even updated_at"
    );
}

#[tokio::test]
async fn a_work_that_is_gone_is_reported_and_nothing_is_written() {
    let db = Db::open_in_memory().await.unwrap();
    let id = work(&db, "Doomed").await;
    works::delete(&db, id).await.unwrap();
    let outcome = edit::apply_unlocked(&db, id, &provider_patch(), 9)
        .await
        .unwrap();
    assert_eq!(outcome, PatchOutcome::WorkGone);
    // No author or series rows appeared for it.
    assert_eq!(works::count(&db).await.unwrap(), 0);
}

#[tokio::test]
async fn a_locked_cover_is_not_replaced_and_a_missing_work_gets_none() {
    let db = Db::open_in_memory().await.unwrap();
    let config = tempfile::tempdir().unwrap();
    let id = work(&db, "W").await;
    let jpeg = |n: u8| {
        let mut b = vec![0xFF, 0xD8, 0xFF, 0xE0];
        b.resize(100, n);
        b
    };

    // Not locked: stored.
    let stored =
        covers::store_cover_unless_locked(&db, config.path(), id, &jpeg(1), "image/jpeg", "p")
            .await
            .unwrap()
            .unwrap();
    assert_eq!(stored.source, "p");

    // A person uploads and locks a cover (the lock arrives after the download started).
    covers::store_cover(
        &db,
        config.path(),
        id,
        &jpeg(2),
        "image/jpeg",
        "upload",
        None,
    )
    .await
    .unwrap();
    edit::apply(&db, id, &WorkPatch::default(), &["cover"], &[], 5)
        .await
        .unwrap();
    let again =
        covers::store_cover_unless_locked(&db, config.path(), id, &jpeg(3), "image/png", "p")
            .await
            .unwrap();
    assert!(again.is_none());
    let row = covers::get(&db, id).await.unwrap().unwrap();
    assert_eq!(row.source, "upload");
    assert_eq!(
        std::fs::read(config.path().join(&row.path)).unwrap(),
        jpeg(2)
    );
    assert!(
        !config.path().join(format!("covers/{id}.png")).exists(),
        "no file was written for the refused cover"
    );

    // A work that is gone: nothing written either.
    works::delete(&db, id).await.unwrap();
    let gone =
        covers::store_cover_unless_locked(&db, config.path(), id, &jpeg(4), "image/gif", "p")
            .await
            .unwrap();
    assert!(gone.is_none());
    assert!(!config.path().join(format!("covers/{id}.gif")).exists());
}
