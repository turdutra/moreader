//! The genres and tags taken from the providers' sample records (ADR 0026).

use metadata::terms::from_raw;
use serde_json::{Value, json};

fn sample(name: &str) -> Value {
    let path = format!("{}/tests/data/{name}.json", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn open_library_gives_subjects_places_and_times() {
    let raw = json!({"edition": sample("openlibrary/isbn_edition"), "work": {
        "subjects": ["Fiction, historical, general"],
        "subject_places": ["Troy"],
        "subject_times": ["Bronze Age"]
    }});
    let (genres, tags) = from_raw("openlibrary", &raw);
    assert!(
        genres.contains(&"Scientists -- Fiction".to_owned()),
        "{genres:?}"
    );
    assert!(genres.contains(&"Fiction, historical, general".to_owned()));
    assert!(
        tags.contains(&"Geneva (Switzerland)".to_owned()),
        "{tags:?}"
    );
    assert!(tags.contains(&"Troy".to_owned()) && tags.contains(&"Bronze Age".to_owned()));
    // A search hit has the singular names, a work fetched by itself the plural ones.
    let hit = json!({"subject": ["Fantasy"], "subject_place": ["Greece"]});
    assert_eq!(
        from_raw("openlibrary", &hit),
        (vec!["Fantasy".to_owned()], vec!["Greece".to_owned()])
    );
}

#[test]
fn google_books_gives_categories() {
    let raw = &sample("googlebooks/isbn")["items"][1];
    assert_eq!(from_raw("googlebooks", raw).0, ["Fiction"]);
}

#[test]
fn audnexus_gives_genres_and_tags() {
    let (genres, tags) = from_raw("audnexus", &sample("audnexus/book"));
    assert_eq!(genres, ["Literature & Fiction"]);
    assert_eq!(tags, ["Classics"]);
}

#[test]
fn hardcover_gives_genres_and_tags_but_no_moods_or_warnings() {
    let hit = json!({"genres": ["Fantasy"], "tags": ["Trojan War"], "moods": ["sad"],
        "content_warnings": ["death"]});
    assert_eq!(
        from_raw("hardcover", &hit),
        (vec!["Fantasy".to_owned()], vec!["Trojan War".to_owned()])
    );
    let edition = json!({"book": {"cached_tags": {
        "Genre": [{"tag": "Historical Fiction", "count": 9}],
        "Mood": [{"tag": "emotional"}],
        "Content Warning": [{"tag": "War"}],
        "Tag": [{"tag": "Ancient Greece"}]
    }}});
    assert_eq!(
        from_raw("hardcover", &edition),
        (
            vec!["Historical Fiction".to_owned()],
            vec!["Ancient Greece".to_owned()]
        )
    );
}
