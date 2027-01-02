use db::items::{self, NewItem, NewItemFile};
use db::progress::{self, NewListening, NewProgress, PutOutcome};
use db::reads::{self, NewRead, ReadStatus};
use db::works::{self, NewContributor, NewWork};
use db::{ContributorRole, Db, ItemKind, UserRole, libraries, users};

struct Fixture {
    db: Db,
    alice: i64,
    bob: i64,
    epub: i64,
    audio: i64,
}

async fn fixture() -> Fixture {
    let db = Db::open_in_memory().await.unwrap();
    let alice = users::create(&db, "alice", "h", UserRole::User)
        .await
        .unwrap()
        .id;
    let bob = users::create(&db, "bob", "h", UserRole::User)
        .await
        .unwrap()
        .id;
    let lib = libraries::create(&db, "Books", "/library", None)
        .await
        .unwrap()
        .id;
    let work = works::insert(
        &db,
        &NewWork {
            title: "Dune".into(),
            authors: vec![
                NewContributor::new("Frank Herbert", ContributorRole::Author),
                NewContributor::new("Scott Brick", ContributorRole::Narrator),
            ],
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let mk = |kind, root: &str, file: &str| NewItem {
        library_id: lib,
        work_id: work,
        kind,
        root_path: root.into(),
        duration_s: (kind == ItemKind::Audio).then_some(7200.0),
        pages: None,
        files: vec![NewItemFile {
            path: file.into(),
            fingerprint: format!("fp-{file}"),
            size: 10,
            track_no: Some(1),
            duration_s: None,
        }],
    };
    let epub = items::insert(&db, &mk(ItemKind::Epub, "dune.epub", "dune.epub"))
        .await
        .unwrap();
    let audio = items::insert(&db, &mk(ItemKind::Audio, "dune", "dune/1.mp3"))
        .await
        .unwrap();
    Fixture {
        db,
        alice,
        bob,
        epub,
        audio,
    }
}

fn pos(percent: f64, updated_at: i64) -> NewProgress {
    NewProgress {
        locator_json: format!(r#"{{"href":"ch1.xhtml","locations":{{"progression":{percent}}}}}"#),
        percent,
        position_s: None,
        updated_at,
        device_id: None,
    }
}

fn stored(outcome: PutOutcome) -> progress::Progress {
    match outcome {
        PutOutcome::Stored(p) => p,
        PutOutcome::Stale(p) => panic!("expected the write to be stored, got stale {p:?}"),
    }
}

#[tokio::test]
async fn get_is_none_until_something_is_saved_and_put_upserts() {
    let f = fixture().await;
    assert_eq!(progress::get(&f.db, f.alice, f.epub).await.unwrap(), None);

    let first = stored(
        progress::put(&f.db, f.alice, f.epub, &pos(10.0, 100), 105)
            .await
            .unwrap(),
    );
    assert_eq!(
        (first.percent, first.updated_at, first.changed_at),
        (10.0, 100, 105)
    );
    assert!(first.locator_json.contains("ch1.xhtml"));
    assert_eq!(
        progress::get(&f.db, f.alice, f.epub).await.unwrap(),
        Some(first)
    );

    let second = stored(
        progress::put(&f.db, f.alice, f.epub, &pos(20.0, 200), 205)
            .await
            .unwrap(),
    );
    assert_eq!(
        (second.percent, second.updated_at, second.changed_at),
        (20.0, 200, 205)
    );
    let (n,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM progress")
        .fetch_one(f.db.pool())
        .await
        .unwrap();
    assert_eq!(n, 1, "one row per user and item");
}

#[tokio::test]
async fn an_older_write_is_stale_and_changes_nothing() {
    let f = fixture().await;
    stored(
        progress::put(&f.db, f.alice, f.epub, &pos(50.0, 500), 510)
            .await
            .unwrap(),
    );

    let outcome = progress::put(&f.db, f.alice, f.epub, &pos(10.0, 499), 600)
        .await
        .unwrap();
    let PutOutcome::Stale(current) = outcome else {
        panic!("expected stale");
    };
    assert_eq!(
        (current.percent, current.updated_at, current.changed_at),
        (50.0, 500, 510)
    );
    assert_eq!(
        progress::get(&f.db, f.alice, f.epub)
            .await
            .unwrap()
            .unwrap(),
        current
    );

    // The same second is accepted: a client saving twice in one second is not in conflict.
    let same = stored(
        progress::put(&f.db, f.alice, f.epub, &pos(51.0, 500), 611)
            .await
            .unwrap(),
    );
    assert_eq!((same.percent, same.changed_at), (51.0, 611));
}

#[tokio::test]
async fn users_do_not_see_each_others_progress() {
    let f = fixture().await;
    stored(
        progress::put(&f.db, f.alice, f.epub, &pos(30.0, 100), 100)
            .await
            .unwrap(),
    );
    assert_eq!(progress::get(&f.db, f.bob, f.epub).await.unwrap(), None);
    assert!(
        progress::changed_since(&f.db, &db::access::Access::unrestricted(f.bob), 0)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        progress::continue_list(
            &f.db,
            &db::access::Access::unrestricted(f.bob),
            false,
            10,
            0
        )
        .await
        .unwrap()
        .is_empty()
    );
    // Bob's older write is not stale because of Alice's row.
    stored(
        progress::put(&f.db, f.bob, f.epub, &pos(5.0, 50), 101)
            .await
            .unwrap(),
    );
    assert_eq!(
        progress::get(&f.db, f.alice, f.epub)
            .await
            .unwrap()
            .unwrap()
            .percent,
        30.0
    );
}

#[tokio::test]
async fn changed_since_filters_on_the_server_time_and_is_inclusive() {
    let f = fixture().await;
    // The client time is old (an offline device syncing late), the server time is new.
    stored(
        progress::put(&f.db, f.alice, f.epub, &pos(30.0, 10), 1000)
            .await
            .unwrap(),
    );
    let mut audio = pos(5.0, 20);
    audio.position_s = Some(360.0);
    stored(
        progress::put(&f.db, f.alice, f.audio, &audio, 2000)
            .await
            .unwrap(),
    );

    let all = progress::changed_since(&f.db, &db::access::Access::unrestricted(f.alice), 0)
        .await
        .unwrap();
    assert_eq!(
        all.iter().map(|p| p.item_id).collect::<Vec<_>>(),
        [f.epub, f.audio]
    );
    let later = progress::changed_since(&f.db, &db::access::Access::unrestricted(f.alice), 1001)
        .await
        .unwrap();
    assert_eq!(
        later.iter().map(|p| p.item_id).collect::<Vec<_>>(),
        [f.audio]
    );
    assert_eq!(later[0].position_s, Some(360.0));
    let edge = progress::changed_since(&f.db, &db::access::Access::unrestricted(f.alice), 2000)
        .await
        .unwrap();
    assert_eq!(edge.len(), 1, "a row stored exactly at `since` is included");
    assert!(
        progress::changed_since(&f.db, &db::access::Access::unrestricted(f.alice), 2001)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn the_database_rejects_bad_values() {
    let f = fixture().await;
    for bad in [-1.0, 100.5] {
        let r = progress::put(&f.db, f.alice, f.epub, &pos(bad, 1), 1).await;
        assert!(r.is_err(), "percent {bad}");
    }
    let mut not_json = pos(1.0, 1);
    not_json.locator_json = "{oops".into();
    assert!(
        progress::put(&f.db, f.alice, f.epub, &not_json, 1)
            .await
            .is_err()
    );
    // An item that does not exist.
    assert!(
        progress::put(&f.db, f.alice, 9999, &pos(1.0, 1), 1)
            .await
            .is_err()
    );
}

const DAY: i64 = 24 * 60 * 60;
/// The day the Continue row is looked at.
const NOW: i64 = 1000 * DAY;

/// A book with one item of each kind: its work and the items.
async fn book(
    f: &Fixture,
    title: &str,
    place: Option<(i64, f64)>,
    kinds: &[ItemKind],
) -> (i64, Vec<i64>) {
    let library_id = items::get(&f.db, f.epub).await.unwrap().unwrap().library_id;
    let work_id = works::insert(
        &f.db,
        &NewWork {
            title: title.into(),
            series_id: place.map(|(series, _)| series),
            volume_number: place.map(|(_, volume)| volume),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let mut made = Vec::new();
    for kind in kinds {
        let item = NewItem {
            library_id,
            work_id,
            kind: *kind,
            root_path: format!("{title}.{}", kind.as_str()),
            duration_s: None,
            pages: None,
            files: Vec::new(),
        };
        made.push(items::insert(&f.db, &item).await.unwrap());
    }
    (work_id, made)
}

/// The place in an item was `percent`, `ago` seconds before [`NOW`].
async fn read(f: &Fixture, item: i64, percent: f64, ago: i64) {
    let at = NOW - ago;
    stored(
        progress::put(&f.db, f.alice, item, &pos(percent, at), at)
            .await
            .unwrap(),
    );
}

async fn row(f: &Fixture) -> Vec<progress::ContinueEntry> {
    let access = db::access::Access::unrestricted(f.alice);
    progress::continue_list(&f.db, &access, false, 12, NOW)
        .await
        .unwrap()
}

/// The row as (title, percent, next).
async fn cards(f: &Fixture) -> Vec<(String, f64, bool)> {
    row(f)
        .await
        .into_iter()
        .map(|e| (e.title, e.percent, e.next))
        .collect()
}

fn card(title: &str, percent: f64, next: bool) -> (String, f64, bool) {
    (title.to_owned(), percent, next)
}

#[tokio::test]
async fn continue_has_one_entry_for_a_book_with_the_format_used_last() {
    let f = fixture().await;
    assert!(row(&f).await.is_empty());
    let mut audio = pos(40.0, NOW - 7200);
    audio.position_s = Some(2880.0);
    stored(
        progress::put(&f.db, f.alice, f.audio, &audio, NOW)
            .await
            .unwrap(),
    );
    read(&f, f.epub, 12.5, 3600).await;

    let list = row(&f).await;
    assert_eq!(list.len(), 1);
    let dune = &list[0];
    assert_eq!(
        (dune.item_id, dune.kind, dune.percent),
        (f.epub, ItemKind::Epub, 12.5)
    );
    assert_eq!(
        (dune.title.as_str(), dune.has_cover, dune.next),
        ("Dune", false, false)
    );
    let names: Vec<_> = dune.authors.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(names, ["Frank Herbert", "Scott Brick"]);
    let other = dune.other.as_ref().expect("listened to two hours ago");
    assert_eq!(
        (other.item_id, other.kind, other.percent, other.position_s),
        (f.audio, ItemKind::Audio, 40.0, Some(2880.0))
    );

    // Listened to after that: the other way round.
    read(&f, f.audio, 41.0, 600).await;
    let list = row(&f).await;
    assert_eq!(
        (list[0].item_id, list[0].item_duration_s),
        (f.audio, Some(7200.0))
    );
    assert_eq!(list[0].other.as_ref().map(|o| o.item_id), Some(f.epub));

    // "Listen" on the page saves both as it goes: the card is the ebook's, whichever was last.
    read(&f, f.epub, 42.0, 30).await;
    read(&f, f.audio, 42.0, 5).await;
    let list = row(&f).await;
    assert_eq!((list[0].item_id, list[0].percent), (f.epub, 42.0));
    assert_eq!(list[0].other.as_ref().map(|o| o.item_id), Some(f.audio));

    // The book is finished in one format.
    read(&f, f.epub, 100.0, 0).await;
    assert!(row(&f).await.is_empty());
}

#[tokio::test]
async fn continue_offers_the_other_format_only_when_it_was_used_lately() {
    let f = fixture().await;
    for (ago, percent, offered) in [
        (14 * DAY, 30.0, true),
        (14 * DAY + 1, 30.0, false),
        (DAY, 0.0, false),
        (DAY, 100.0, false),
    ] {
        sqlx::query("DELETE FROM progress")
            .execute(f.db.pool())
            .await
            .unwrap();
        read(&f, f.audio, percent, ago).await;
        read(&f, f.epub, 50.0, 60).await;
        let list = row(&f).await;
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].item_id, f.epub);
        assert_eq!(list[0].other.is_some(), offered, "{percent}% {ago} s ago");
    }
}

#[tokio::test]
async fn continue_shows_of_a_series_the_volume_read_last_and_then_the_next_one() {
    let f = fixture().await;
    let series = works::series_get_or_create(&f.db, "Manga").await.unwrap();
    let mut volumes = Vec::new();
    for n in 1..=4 {
        let (_, made) = book(
            &f,
            &format!("Vol. {n}"),
            Some((series, f64::from(n))),
            &[ItemKind::Comic],
        )
        .await;
        volumes.push(made[0]);
    }
    // Left at the credits, each of them.
    read(&f, volumes[0], 97.0, 3 * DAY).await;
    read(&f, volumes[1], 96.0, 2 * DAY).await;
    read(&f, volumes[2], 40.0, DAY).await;
    assert_eq!(cards(&f).await, [card("Vol. 3", 40.0, false)]);

    // Finished: the next one, from its beginning.
    read(&f, volumes[2], 100.0, 9000).await;
    assert_eq!(cards(&f).await, [card("Vol. 4", 0.0, true)]);
    assert_eq!(row(&f).await[0].updated_at, NOW - 9000);

    // The last one they have is finished: nothing to go on with.
    read(&f, volumes[3], 100.0, 8000).await;
    assert!(cards(&f).await.is_empty());

    // Again from the start, and on through volumes that were read before.
    read(&f, volumes[0], 5.0, 7000).await;
    assert_eq!(cards(&f).await, [card("Vol. 1", 5.0, false)]);
    read(&f, volumes[0], 100.0, 6000).await;
    assert_eq!(
        cards(&f).await,
        [card("Vol. 2", 0.0, true)],
        "not at the credits of the first time"
    );
    read(&f, volumes[1], 100.0, 5000).await;
    assert_eq!(
        cards(&f).await,
        [card("Vol. 3", 0.0, true)],
        "read before, and to be read again"
    );

    // Begun, and back to the end of the one before: the place in it is of now.
    read(&f, volumes[2], 30.0, 4000).await;
    read(&f, volumes[1], 100.0, 3000).await;
    assert_eq!(cards(&f).await, [card("Vol. 3", 30.0, false)]);
}

#[tokio::test]
async fn continue_goes_on_only_with_a_volume_that_can_be_opened() {
    let f = fixture().await;
    let series = works::series_get_or_create(&f.db, "Saga").await.unwrap();
    let both = [ItemKind::Epub, ItemKind::Audio];
    let (_, first) = book(&f, "Book 1", Some((series, 1.0)), &both).await;
    let (_, second) = book(&f, "Book 2", Some((series, 2.0)), &both).await;
    let (_, third) = book(&f, "Book 3", Some((series, 3.0)), &both).await;
    read(&f, first[1], 100.0, 60).await;
    let list = row(&f).await;
    assert_eq!(
        (list[0].item_id, list[0].next),
        (second[1], true),
        "the audiobook after an audiobook"
    );

    items::mark_item_missing(&f.db, second[1], NOW)
        .await
        .unwrap();
    assert_eq!(
        row(&f).await[0].item_id,
        second[0],
        "its ebook when that is all there is"
    );
    items::mark_item_missing(&f.db, second[0], NOW)
        .await
        .unwrap();
    assert_eq!(
        row(&f).await[0].item_id,
        third[1],
        "the one after, when it has no files"
    );

    // A library they may not see has nothing for them.
    let mut access = db::access::Access::unrestricted(f.alice);
    access.libraries = Some(Vec::new());
    assert!(
        progress::continue_list(&f.db, &access, true, 12, NOW)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn continue_leaves_out_what_was_said_to_be_finished_or_given_up_after_it_was_read() {
    let f = fixture().await;
    let series = works::series_get_or_create(&f.db, "Saga").await.unwrap();
    let (one, first) = book(&f, "Book 1", Some((series, 1.0)), &[ItemKind::Epub]).await;
    book(&f, "Book 2", Some((series, 2.0)), &[ItemKind::Epub]).await;
    read(&f, first[0], 97.0, DAY).await;

    let say = |status, finished_on: Option<&str>| {
        let mut read = NewRead::new(status);
        read.finished_on = finished_on.map(str::to_owned);
        read
    };
    // Read years ago, and noted only now: it is being read again.
    let long_ago = reads::insert(
        &f.db,
        f.alice,
        one,
        &say(ReadStatus::Finished, Some("1971-01-01")),
        NOW,
    )
    .await
    .unwrap();
    assert_eq!(
        cards(&f).await,
        [card("Book 1", 97.0, false)],
        "{long_ago:?}"
    );

    reads::insert(
        &f.db,
        f.alice,
        one,
        &say(ReadStatus::Finished, None),
        NOW - 3600,
    )
    .await
    .unwrap();
    assert_eq!(
        cards(&f).await,
        [card("Book 2", 0.0, true)],
        "stopped at the notes, and said so"
    );

    // Opened again after that.
    read(&f, first[0], 3.0, 60).await;
    assert_eq!(cards(&f).await, [card("Book 1", 3.0, false)]);
    reads::insert(&f.db, f.alice, one, &say(ReadStatus::Abandoned, None), NOW)
        .await
        .unwrap();
    assert!(
        cards(&f).await.is_empty(),
        "given up: no next volume either"
    );
}

#[tokio::test]
async fn continue_lists_what_was_read_lately_and_always_the_three_latest() {
    let f = fixture().await;
    let reader = db::access::Access::unrestricted(f.alice);
    let mut books = vec![f.epub];
    for i in 0..5 {
        books.push(
            book(&f, &format!("Book {i}"), None, &[ItemKind::Epub])
                .await
                .1[0],
        );
    }
    // How many days ago each was read, and how many are listed.
    for (days, listed) in [
        ([0, 1, 5, 13, 14, 15], 5), // two weeks to the second are still lately
        ([0, 1, 20, 30, 40, 50], 3),
        ([30, 40, 50, 60, 70, 80], 3),
        ([0, 0, 0, 0, 0, 0], 6),
    ] {
        sqlx::query("DELETE FROM progress")
            .execute(f.db.pool())
            .await
            .unwrap();
        for (item, ago) in books.iter().zip(days) {
            read(&f, *item, 50.0, ago * DAY).await;
        }
        let list = row(&f).await;
        assert_eq!(list.len(), listed, "read {days:?} days ago");
        let times: Vec<_> = list.iter().map(|e| e.updated_at).collect();
        assert!(
            times.is_sorted_by(|a, b| a >= b),
            "the latest first: {times:?}"
        );
        let one = progress::continue_list(&f.db, &reader, false, 1, NOW)
            .await
            .unwrap();
        assert_eq!(one.len(), 1, "never more than asked for");
    }
    // What is finished takes no place among the three.
    sqlx::query("DELETE FROM progress")
        .execute(f.db.pool())
        .await
        .unwrap();
    for (i, item) in books.iter().enumerate() {
        let percent = if i < 2 { 100.0 } else { 50.0 };
        read(&f, *item, percent, (30 + i as i64) * DAY).await;
    }
    assert_eq!(row(&f).await.len(), 3);
}

#[tokio::test]
async fn continue_skips_items_that_are_missing() {
    let f = fixture().await;
    read(&f, f.epub, 12.5, 60).await;
    items::mark_item_missing(&f.db, f.epub, 999).await.unwrap();
    assert!(row(&f).await.is_empty());
}

#[tokio::test]
async fn listening_chunks_are_appended_and_retries_with_a_client_id_are_not_doubled() {
    let f = fixture().await;
    let chunk = |started_at, seconds, client_id: Option<&str>| NewListening {
        started_at,
        seconds,
        device_id: None,
        client_id: client_id.map(str::to_owned),
    };
    let (a, new_a) = progress::add_listening(&f.db, f.alice, f.audio, &chunk(100, 15, None))
        .await
        .unwrap();
    assert!(new_a);
    assert_eq!((a.user_id, a.item_id, a.seconds), (f.alice, f.audio, 15));
    progress::add_listening(&f.db, f.alice, f.audio, &chunk(120, 15, None))
        .await
        .unwrap();

    let (b, new_b) = progress::add_listening(&f.db, f.alice, f.audio, &chunk(200, 30, Some("c1")))
        .await
        .unwrap();
    assert!(new_b);
    let (again, new_again) =
        progress::add_listening(&f.db, f.alice, f.audio, &chunk(200, 30, Some("c1")))
            .await
            .unwrap();
    assert!(!new_again);
    assert_eq!(again, b);
    // The same client id from another user is a different chunk.
    let (_, other) = progress::add_listening(&f.db, f.bob, f.audio, &chunk(200, 30, Some("c1")))
        .await
        .unwrap();
    assert!(other);

    let mine = progress::listening_for_item(&f.db, f.alice, f.audio)
        .await
        .unwrap();
    assert_eq!(
        mine.iter().map(|s| s.started_at).collect::<Vec<_>>(),
        [100, 120, 200]
    );
    assert_eq!(
        progress::listening_for_item(&f.db, f.bob, f.audio)
            .await
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn listening_seconds_are_checked_by_the_database_too() {
    let f = fixture().await;
    for seconds in [0, -5, 3601] {
        let new = NewListening {
            started_at: 1,
            seconds,
            device_id: None,
            client_id: None,
        };
        assert!(
            progress::add_listening(&f.db, f.alice, f.audio, &new)
                .await
                .is_err(),
            "{seconds}"
        );
    }
}

#[tokio::test]
async fn deleting_a_user_or_an_item_removes_their_progress() {
    let f = fixture().await;
    stored(
        progress::put(&f.db, f.alice, f.epub, &pos(10.0, 1), 1)
            .await
            .unwrap(),
    );
    stored(
        progress::put(&f.db, f.bob, f.audio, &pos(10.0, 1), 1)
            .await
            .unwrap(),
    );
    progress::add_listening(
        &f.db,
        f.bob,
        f.audio,
        &NewListening {
            started_at: 1,
            seconds: 5,
            device_id: None,
            client_id: None,
        },
    )
    .await
    .unwrap();
    users::delete(&f.db, f.alice).await.unwrap();
    assert_eq!(progress::get(&f.db, f.alice, f.epub).await.unwrap(), None);
    sqlx::query("DELETE FROM items WHERE id = ?")
        .bind(f.audio)
        .execute(f.db.pool())
        .await
        .unwrap();
    assert_eq!(progress::get(&f.db, f.bob, f.audio).await.unwrap(), None);
    assert!(
        progress::listening_for_item(&f.db, f.bob, f.audio)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn chapters_come_back_in_order() {
    let f = fixture().await;
    assert!(items::chapters(&f.db, f.audio).await.unwrap().is_empty());
    items::insert_chapters(
        &f.db,
        f.audio,
        &[
            ("Intro".into(), 0.0),
            ("One".into(), 61.5),
            ("Two".into(), 900.0),
        ],
    )
    .await
    .unwrap();
    let chapters = items::chapters(&f.db, f.audio).await.unwrap();
    let got: Vec<_> = chapters
        .iter()
        .map(|c| (c.position, c.title.as_str(), c.start_s))
        .collect();
    assert_eq!(
        got,
        [
            (0, "Intro", Some(0.0)),
            (1, "One", Some(61.5)),
            (2, "Two", Some(900.0))
        ]
    );
    assert!(items::chapters(&f.db, f.epub).await.unwrap().is_empty());
}

/// A position stored while the server's clock was far ahead.
#[tokio::test]
async fn a_position_from_the_future_does_not_hold_the_book_back() {
    let f = fixture().await;
    let at = |updated_at| NewProgress {
        locator_json: "{}".into(),
        percent: 10.0,
        position_s: None,
        updated_at,
        device_id: None,
    };
    let (now, wrong) = (1_800_000_000, 2_500_000_000);
    progress::put(&f.db, f.alice, f.epub, &at(wrong), wrong)
        .await
        .unwrap();
    let stored = progress::put(&f.db, f.alice, f.epub, &at(now - 5), now)
        .await
        .unwrap();
    assert!(
        matches!(&stored, PutOutcome::Stored(p) if p.updated_at == now - 5),
        "{stored:?}"
    );
    // The rule is as before for any time that can be real.
    let old = progress::put(&f.db, f.alice, f.epub, &at(now - 6), now)
        .await
        .unwrap();
    assert!(matches!(old, PutOutcome::Stale(_)), "{old:?}");
}
