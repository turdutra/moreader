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
    let (n,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM authors")
        .fetch_one(db.pool())
        .await
        .unwrap();
    assert_eq!(n, 1);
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
