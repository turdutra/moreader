use db::works::{self, NewContributor, NewWork};
use db::{ContributorRole::*, Db, Error};

fn work(title: &str, authors: &[(&str, db::ContributorRole)]) -> NewWork {
    NewWork {
        title: title.into(),
        authors: authors
            .iter()
            .map(|(n, r)| NewContributor::new(*n, *r))
            .collect(),
        ..Default::default()
    }
}

#[tokio::test]
async fn insert_and_get_a_work_with_its_authors() {
    let db = Db::open_in_memory().await.unwrap();
    let series_id = works::series_get_or_create(&db, "Discworld").await.unwrap();
    let id = works::insert(
        &db,
        &NewWork {
            title: "Guards! Guards!".into(),
            subtitle: Some("A Discworld novel".into()),
            description: Some("Dragons".into()),
            series_id: Some(series_id),
            series_index: Some(8.0),
            language: Some("en".into()),
            isbn: Some("9780552134644".into()),
            asin: Some("B000FC0PBC".into()),
            authors: vec![
                NewContributor::new("Terry Pratchett", Author),
                NewContributor::new("Nigel Planer", Narrator),
            ],
            ..Default::default()
        },
    )
    .await
    .unwrap();

    let got = works::get(&db, id).await.unwrap().unwrap();
    let w = &got.work;
    assert_eq!(w.id, id);
    assert_eq!(w.title, "Guards! Guards!");
    assert_eq!(w.subtitle.as_deref(), Some("A Discworld novel"));
    assert_eq!(w.description.as_deref(), Some("Dragons"));
    assert_eq!(w.series_id, Some(series_id));
    assert_eq!(w.series_index, Some(8.0));
    assert_eq!(w.language.as_deref(), Some("en"));
    assert_eq!(w.isbn.as_deref(), Some("9780552134644"));
    assert_eq!(w.asin.as_deref(), Some("B000FC0PBC"));
    assert!(w.created_at > 0 && w.updated_at > 0);

    let credits: Vec<_> = got
        .authors
        .iter()
        .map(|a| (a.name.as_str(), a.role, a.position))
        .collect();
    assert_eq!(
        credits,
        [
            ("Terry Pratchett", Author, 0),
            ("Nigel Planer", Narrator, 1)
        ]
    );
}

#[tokio::test]
async fn a_work_without_authors_and_a_missing_work() {
    let db = Db::open_in_memory().await.unwrap();
    let id = works::insert(&db, &work("Anonymous", &[])).await.unwrap();
    let got = works::get(&db, id).await.unwrap().unwrap();
    assert!(got.authors.is_empty());
    assert_eq!(got.work.subtitle, None);
    assert_eq!(works::get(&db, id + 1).await.unwrap(), None);
}

async fn author_count(db: &Db) -> i64 {
    let (n,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM authors")
        .fetch_one(db.pool())
        .await
        .unwrap();
    n
}

#[tokio::test]
async fn authors_are_shared_between_works_ignoring_case() {
    let db = Db::open_in_memory().await.unwrap();
    let a = works::insert(&db, &work("One", &[("Ursula K. Le Guin", Author)]))
        .await
        .unwrap();
    let b = works::insert(&db, &work("Two", &[("URSULA K. LE GUIN", Author)]))
        .await
        .unwrap();
    let ga = works::get(&db, a).await.unwrap().unwrap();
    let gb = works::get(&db, b).await.unwrap().unwrap();
    assert_eq!(ga.authors[0].author_id, gb.authors[0].author_id);
    assert_eq!(
        gb.authors[0].name, "Ursula K. Le Guin",
        "the first spelling is kept"
    );
    assert_eq!(author_count(&db).await, 1);
    let (key,): (String,) = sqlx::query_as("SELECT name_key FROM authors")
        .fetch_one(db.pool())
        .await
        .unwrap();
    assert_eq!(key, "ursula k. le guin");
}

#[tokio::test]
async fn authors_match_by_unicode_case_normal_form_and_spacing() {
    // SQLite's NOCASE only folds ASCII, so these need the key computed in Rust.
    let db = Db::open_in_memory().await.unwrap();
    let id = |w: i64| {
        let db = db.clone();
        async move { works::get(&db, w).await.unwrap().unwrap().authors[0].author_id }
    };
    let first = works::insert(&db, &work("1", &[("Éloïse Zoe\u{301}", Author)]))
        .await
        .unwrap();
    for (title, name) in [
        ("2", "éLOÏSE ZOÉ"),
        ("3", "  Éloïse   Zo\u{e9}\t"),
        ("4", "E\u{301}loi\u{308}se Zoé"),
    ] {
        let w = works::insert(&db, &work(title, &[(name, Author)]))
            .await
            .unwrap();
        assert_eq!(id(w).await, id(first).await, "{name:?}");
    }
    assert_eq!(author_count(&db).await, 1);

    // Different letters are different people: no accent folding.
    works::insert(&db, &work("5", &[("Eloise Zoe", Author)]))
        .await
        .unwrap();
    assert_eq!(author_count(&db).await, 2);
}

#[tokio::test]
async fn people_who_share_a_name_are_not_merged_when_it_is_ambiguous() {
    // Two authors with the same key can exist (disambiguation is phase 3). A new credit with that
    // name cannot tell which one is meant, so it gets its own author.
    let db = Db::open_in_memory().await.unwrap();
    let first = works::insert(&db, &work("1", &[("John Smith", Author)]))
        .await
        .unwrap();
    sqlx::query("INSERT INTO authors (name, name_key) VALUES ('John Smith', 'john smith')")
        .execute(db.pool())
        .await
        .unwrap();
    assert_eq!(author_count(&db).await, 2);

    let third = works::insert(&db, &work("2", &[("john smith", Author)]))
        .await
        .unwrap();
    assert_eq!(author_count(&db).await, 3);
    let g1 = works::get(&db, first).await.unwrap().unwrap();
    let g3 = works::get(&db, third).await.unwrap().unwrap();
    assert_ne!(g1.authors[0].author_id, g3.authors[0].author_id);
    assert_eq!(g3.authors[0].name, "john smith");

    // A single match is still reused afterwards.
    works::insert(&db, &work("3", &[("Jane Doe", Author)]))
        .await
        .unwrap();
    works::insert(&db, &work("4", &[("JANE DOE", Author)]))
        .await
        .unwrap();
    assert_eq!(author_count(&db).await, 4);
}

#[tokio::test]
async fn one_person_can_have_two_roles_but_not_the_same_role_twice() {
    let db = Db::open_in_memory().await.unwrap();
    let id = works::insert(&db, &work("Memoir", &[("Ann", Author), ("Ann", Narrator)]))
        .await
        .unwrap();
    assert_eq!(works::get(&db, id).await.unwrap().unwrap().authors.len(), 2);

    let err = works::insert(&db, &work("Dup", &[("Bob", Author), ("bob", Author)]))
        .await
        .unwrap_err();
    assert!(matches!(err, Error::Conflict), "{err:?}");
    assert_eq!(
        works::count(&db).await.unwrap(),
        1,
        "the failed insert is rolled back"
    );
}

#[tokio::test]
async fn list_is_paged_and_ordered_by_title_ignoring_case() {
    let db = Db::open_in_memory().await.unwrap();
    for (title, author) in [
        ("banana", "B"),
        ("Cherry", "C"),
        ("apple", "A"),
        ("Date", "D"),
        ("apple", "A2"),
    ] {
        works::insert(&db, &work(title, &[(author, Author)]))
            .await
            .unwrap();
    }
    assert_eq!(works::count(&db).await.unwrap(), 5);

    let titles = |page: &[works::WorkWithAuthors]| -> Vec<String> {
        page.iter().map(|w| w.work.title.clone()).collect()
    };
    let first = works::list(&db, 3, 0).await.unwrap();
    assert_eq!(titles(&first), ["apple", "apple", "banana"]);
    // Equal titles are ordered by id, and each work carries its own credits.
    assert_eq!(first[0].authors[0].name, "A");
    assert_eq!(first[1].authors[0].name, "A2");
    assert_eq!(first[2].authors[0].name, "B");

    let second = works::list(&db, 3, 3).await.unwrap();
    assert_eq!(titles(&second), ["Cherry", "Date"]);
    assert_eq!(second[1].authors[0].name, "D");
    assert!(works::list(&db, 3, 6).await.unwrap().is_empty());
}

#[tokio::test]
async fn series_get_or_create_reuses_the_series_ignoring_case() {
    let db = Db::open_in_memory().await.unwrap();
    let a = works::series_get_or_create(&db, "Dune").await.unwrap();
    let b = works::series_get_or_create(&db, "dune").await.unwrap();
    let c = works::series_get_or_create(&db, "Foundation")
        .await
        .unwrap();
    assert_eq!(a, b);
    assert_ne!(a, c);
    let (name,): (String,) = sqlx::query_as("SELECT name FROM series WHERE id = ?")
        .bind(a)
        .fetch_one(db.pool())
        .await
        .unwrap();
    assert_eq!(name, "Dune", "the first spelling is kept");
}

#[tokio::test]
async fn series_are_matched_by_the_same_normalised_key() {
    let db = Db::open_in_memory().await.unwrap();
    let a = works::series_get_or_create(&db, "Les Misérables")
        .await
        .unwrap();
    for name in [
        "LES MISÉRABLES",
        "  les   misérables ",
        "Les Mise\u{301}rables",
    ] {
        assert_eq!(
            works::series_get_or_create(&db, name).await.unwrap(),
            a,
            "{name:?}"
        );
    }
    let other = works::series_get_or_create(&db, "Les Miserables")
        .await
        .unwrap();
    assert_ne!(a, other, "no accent folding");
}

#[tokio::test]
async fn a_work_cannot_point_to_a_missing_series() {
    let db = Db::open_in_memory().await.unwrap();
    let err = works::insert(
        &db,
        &NewWork {
            title: "T".into(),
            series_id: Some(42),
            ..Default::default()
        },
    )
    .await
    .unwrap_err();
    assert!(matches!(err, Error::Sqlx(_)), "{err:?}");
}

#[tokio::test]
async fn list_attaches_the_right_credits_to_every_work_of_a_page() {
    let db = Db::open_in_memory().await.unwrap();
    // 12 works with 0..=3 credits each; the page cuts through the middle.
    for n in 0..12 {
        let credits: Vec<(String, db::ContributorRole)> = (0..n % 4)
            .map(|k| {
                (
                    format!("Person {n}-{k}"),
                    if k == 0 { Author } else { Narrator },
                )
            })
            .collect();
        let credits: Vec<(&str, db::ContributorRole)> =
            credits.iter().map(|(n, r)| (n.as_str(), *r)).collect();
        works::insert(&db, &work(&format!("Book {n:02}"), &credits))
            .await
            .unwrap();
    }
    let page = works::list(&db, 5, 4).await.unwrap();
    let titles: Vec<_> = page.iter().map(|w| w.work.title.as_str()).collect();
    assert_eq!(
        titles,
        ["Book 04", "Book 05", "Book 06", "Book 07", "Book 08"]
    );
    for entry in &page {
        let n: usize = entry.work.title[5..].parse().unwrap();
        let names: Vec<_> = entry.authors.iter().map(|a| a.name.clone()).collect();
        let expected: Vec<_> = (0..n % 4).map(|k| format!("Person {n}-{k}")).collect();
        assert_eq!(names, expected, "{}", entry.work.title);
        for (k, a) in entry.authors.iter().enumerate() {
            assert_eq!(a.position, k as i64);
        }
    }
    assert!(works::list(&db, 0, 0).await.unwrap().is_empty());
}

mod search {
    use db::items::{self, NewItem};
    use db::works::{self, NewContributor, NewWork, WorkFilter};
    use db::{ContributorRole::*, Db, ItemKind, libraries};

    struct Fixture {
        db: Db,
        books: i64,
        audio: i64,
    }

    async fn add(f: &Fixture, title: &str, author: &str, items: &[(i64, ItemKind, &str)]) -> i64 {
        let id = works::insert(
            &f.db,
            &NewWork {
                title: title.into(),
                authors: vec![NewContributor::new(author, Author)],
                ..Default::default()
            },
        )
        .await
        .unwrap();
        for (library_id, kind, path) in items {
            items::insert(
                &f.db,
                &NewItem {
                    library_id: *library_id,
                    work_id: id,
                    kind: *kind,
                    root_path: (*path).into(),
                    duration_s: None,
                    pages: None,
                    files: vec![],
                },
            )
            .await
            .unwrap();
        }
        id
    }

    async fn fixture() -> Fixture {
        let db = Db::open_in_memory().await.unwrap();
        let books = libraries::create(&db, "Books", "/books", None)
            .await
            .unwrap()
            .id;
        let audio = libraries::create(&db, "Audio", "/audio", None)
            .await
            .unwrap()
            .id;
        Fixture { db, books, audio }
    }

    fn titles(page: &works::WorkPage) -> Vec<&str> {
        page.works.iter().map(|w| w.work.title.as_str()).collect()
    }

    #[tokio::test]
    async fn pages_are_ordered_by_title_and_report_the_total() {
        let f = fixture().await;
        for t in ["banana", "Cherry", "apple", "Date", "elder"] {
            add(&f, t, "Someone", &[(f.books, ItemKind::Epub, t)]).await;
        }
        let all = works::search(
            &f.db,
            &db::access::Access::unrestricted(0),
            &WorkFilter::default(),
            10,
            0,
        )
        .await
        .unwrap();
        assert_eq!(all.total, 5);
        assert_eq!(titles(&all), ["apple", "banana", "Cherry", "Date", "elder"]);
        let page = works::search(
            &f.db,
            &db::access::Access::unrestricted(0),
            &WorkFilter::default(),
            2,
            2,
        )
        .await
        .unwrap();
        assert_eq!(page.total, 5, "total counts all matches, not the page");
        assert_eq!(titles(&page), ["Cherry", "Date"]);
        let past = works::search(
            &f.db,
            &db::access::Access::unrestricted(0),
            &WorkFilter::default(),
            2,
            10,
        )
        .await
        .unwrap();
        assert_eq!((past.total, past.works.len()), (5, 0));
    }

    #[tokio::test]
    async fn q_matches_title_subtitle_and_author_words_in_any_case() {
        let f = fixture().await;
        add(&f, "The Hobbit", "J. R. R. Tolkien", &[]).await;
        add(&f, "Dune", "Frank Herbert", &[]).await;
        add(&f, "Émile", "Rousseau", &[]).await;
        add(&f, "Émigré", "Zoé Éluard", &[]).await;
        let q = |q: &str| WorkFilter {
            q: Some(q.into()),
            ..Default::default()
        };
        let s = |q_: &str| {
            let filter = q(q_);
            let db = f.db.clone();
            async move {
                works::search(&db, &db::access::Access::unrestricted(0), &filter, 50, 0)
                    .await
                    .unwrap()
            }
        };
        assert_eq!(titles(&s("hobb").await), ["The Hobbit"]);
        assert_eq!(titles(&s("HOBBIT").await), ["The Hobbit"]);
        assert_eq!(titles(&s("tolkien").await), ["The Hobbit"]);
        assert_eq!(
            titles(&s("tolkien hobbit").await),
            ["The Hobbit"],
            "every word must match"
        );
        assert_eq!(s("tolkien dune").await.total, 0);
        assert_eq!(s("   ").await.total, 4, "blank q does not filter");
        assert_eq!(s("%").await.total, 0, "wildcards are literal");
        assert_eq!(s("_une").await.total, 0);
        // Author names fold non-ASCII case; titles fold ASCII case only (documented).
        assert_eq!(titles(&s("éLUARD").await), ["Émigré"]);
        assert_eq!(s("frank").await.total, 1);
    }

    #[tokio::test]
    async fn library_and_kind_filters_use_the_items() {
        let f = fixture().await;
        let both = add(
            &f,
            "Both",
            "A",
            &[
                (f.books, ItemKind::Epub, "both.epub"),
                (f.audio, ItemKind::Audio, "both"),
            ],
        )
        .await;
        let only_epub = add(&f, "OnlyEpub", "A", &[(f.books, ItemKind::Epub, "e.epub")]).await;
        let only_audio = add(&f, "OnlyAudio", "A", &[(f.audio, ItemKind::Audio, "a")]).await;
        add(&f, "NoItems", "A", &[]).await;
        let ids = |p: &works::WorkPage| p.works.iter().map(|w| w.work.id).collect::<Vec<_>>();

        let by_library = WorkFilter {
            library_id: Some(f.books),
            ..Default::default()
        };
        let p = works::search(
            &f.db,
            &db::access::Access::unrestricted(0),
            &by_library,
            50,
            0,
        )
        .await
        .unwrap();
        assert_eq!((p.total, ids(&p)), (2, vec![both, only_epub]));

        let by_kind = WorkFilter {
            kind: Some(ItemKind::Audio),
            ..Default::default()
        };
        let p = works::search(&f.db, &db::access::Access::unrestricted(0), &by_kind, 50, 0)
            .await
            .unwrap();
        assert_eq!(ids(&p), vec![both, only_audio]);

        // Same item must match both: Both has an epub in `books` and an audio in `audio`.
        let mixed = WorkFilter {
            library_id: Some(f.books),
            kind: Some(ItemKind::Audio),
            ..Default::default()
        };
        assert_eq!(
            works::search(&f.db, &db::access::Access::unrestricted(0), &mixed, 50, 0)
                .await
                .unwrap()
                .total,
            0
        );
    }

    #[tokio::test]
    async fn summaries_carry_series_credits_formats_cover_and_missing() {
        let f = fixture().await;
        let series = works::series_get_or_create(&f.db, "Discworld")
            .await
            .unwrap();
        let id = works::insert(
            &f.db,
            &NewWork {
                title: "Guards".into(),
                series_id: Some(series),
                series_index: Some(8.0),
                authors: vec![
                    NewContributor::new("Terry Pratchett", Author),
                    NewContributor::new("Nigel Planer", Narrator),
                ],
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let mk = |kind, path: &str| NewItem {
            library_id: f.books,
            work_id: id,
            kind,
            root_path: path.into(),
            duration_s: None,
            pages: None,
            files: vec![],
        };
        let epub = items::insert(&f.db, &mk(ItemKind::Epub, "g.epub"))
            .await
            .unwrap();
        let audio = items::insert(&f.db, &mk(ItemKind::Audio, "g"))
            .await
            .unwrap();
        items::insert(&f.db, &mk(ItemKind::Epub, "g2.epub"))
            .await
            .unwrap();

        let page = works::search(
            &f.db,
            &db::access::Access::unrestricted(0),
            &WorkFilter::default(),
            10,
            0,
        )
        .await
        .unwrap();
        let s = &page.works[0];
        assert_eq!(s.series_name.as_deref(), Some("Discworld"));
        assert_eq!(s.work.series_index, Some(8.0));
        assert_eq!(
            s.authors
                .iter()
                .map(|a| (a.name.as_str(), a.role))
                .collect::<Vec<_>>(),
            [("Terry Pratchett", Author), ("Nigel Planer", Narrator)]
        );
        assert_eq!(
            s.kinds,
            [ItemKind::Audio, ItemKind::Epub],
            "distinct, sorted"
        );
        assert!(!s.has_cover);
        assert!(!s.missing);

        let dir = tempfile::tempdir().unwrap();
        db::covers::store_cover(&f.db, dir.path(), id, b"x", "image/png", "t", None)
            .await
            .unwrap();
        // Missing only when every item is missing.
        items::mark_item_missing(&f.db, epub, 1).await.unwrap();
        items::mark_item_missing(&f.db, audio, 1).await.unwrap();
        let s = &works::search(
            &f.db,
            &db::access::Access::unrestricted(0),
            &WorkFilter::default(),
            10,
            0,
        )
        .await
        .unwrap()
        .works[0];
        assert!(s.has_cover);
        assert!(!s.missing, "one item is still present");
        let third = items::for_work(&f.db, id).await.unwrap()[2].id;
        items::mark_item_missing(&f.db, third, 1).await.unwrap();
        let s = &works::search(
            &f.db,
            &db::access::Access::unrestricted(0),
            &WorkFilter::default(),
            10,
            0,
        )
        .await
        .unwrap()
        .works[0];
        assert!(s.missing);
        assert_eq!(
            works::series_name(&f.db, series).await.unwrap().as_deref(),
            Some("Discworld")
        );
        assert_eq!(works::series_name(&f.db, 999).await.unwrap(), None);
    }
}

#[tokio::test]
async fn find_by_identifiers_matches_isbn_or_asin_and_prefers_the_oldest() {
    let db = Db::open_in_memory().await.unwrap();
    let with = |title: &str, isbn: Option<&str>, asin: Option<&str>| NewWork {
        title: title.into(),
        isbn: isbn.map(Into::into),
        asin: asin.map(Into::into),
        ..Default::default()
    };
    let first = works::insert(&db, &with("A", Some("9780552134644"), None))
        .await
        .unwrap();
    let second = works::insert(&db, &with("B", None, Some("B000FC0PBC")))
        .await
        .unwrap();
    works::insert(&db, &with("C", None, None)).await.unwrap();

    let find = |isbn, asin| works::find_by_identifiers(&db, isbn, asin);
    assert_eq!(
        find(Some("9780552134644"), None).await.unwrap(),
        Some(first)
    );
    assert_eq!(find(None, Some("B000FC0PBC")).await.unwrap(), Some(second));
    assert_eq!(
        find(Some("9780552134644"), Some("B000FC0PBC"))
            .await
            .unwrap(),
        Some(first),
        "either identifier matches; the oldest work wins"
    );
    assert_eq!(find(Some("9781111111111"), None).await.unwrap(), None);
    assert_eq!(
        find(None, None).await.unwrap(),
        None,
        "no identifier matches nothing"
    );
}

#[tokio::test]
async fn fill_identifiers_adds_what_is_missing_and_never_replaces() {
    let db = Db::open_in_memory().await.unwrap();
    let id = works::insert(
        &db,
        &NewWork {
            title: "A".into(),
            isbn: Some("9780552134644".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let stamp = |db: &Db| {
        let db = db.clone();
        async move { works::get(&db, id).await.unwrap().unwrap().work }
    };

    // Nothing new to add: no write, `updated_at` stays.
    let before = stamp(&db).await;
    works::fill_identifiers(&db, id, Some("9781111111111"), None, 5_000)
        .await
        .unwrap();
    works::fill_identifiers(&db, id, None, None, 5_000)
        .await
        .unwrap();
    assert_eq!(stamp(&db).await, before);

    // The ASIN is new, the ISBN is not replaced.
    works::fill_identifiers(&db, id, Some("9781111111111"), Some("B000FC0PBC"), 6_000)
        .await
        .unwrap();
    let after = stamp(&db).await;
    assert_eq!(after.isbn.as_deref(), Some("9780552134644"));
    assert_eq!(after.asin.as_deref(), Some("B000FC0PBC"));
    assert_eq!(after.updated_at, 6_000);

    // Both are set now: nothing to do, whatever is offered.
    works::fill_identifiers(&db, id, Some("9782222222222"), Some("B000000000"), 7_000)
        .await
        .unwrap();
    assert_eq!(stamp(&db).await, after);
}
