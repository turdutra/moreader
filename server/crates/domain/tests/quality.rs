//! How good the mapping is on the real Open Library subjects of well-known books (public data,
//! fetched once from its search). The acceptable genres of each book were written before the
//! mapping was tuned. `cargo test -p domain --test quality -- --nocapture` prints the table.

use domain::genre::{Context, Source, classify_source, merge};
use serde_json::Value;

fn list(v: &Value) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| x.as_str().map(str::to_owned))
        .collect()
}

#[test]
fn well_known_books_get_the_right_genres_or_none() {
    let books: Vec<Value> =
        serde_json::from_str(include_str!("data/openlibrary_books.json")).unwrap();
    let (mut good, mut none, mut bad_first, mut wrong) = (0, 0, 0, Vec::new());
    for book in &books {
        let mut terms = list(&book["subjects"]);
        terms.extend(list(&book["places"]));
        terms.extend(list(&book["times"]));
        let context = Context {
            portuguese: book["portuguese"].as_bool().unwrap(),
            comic: book["comic"].as_bool().unwrap(),
        };
        let found = merge(&[(
            Source::OpenLibrary,
            classify_source(Source::OpenLibrary, &terms, context),
        )]);
        let (acceptable, fine) = (list(&book["acceptable"]), list(&book["also_fine"]));
        match found.genres.first() {
            None => none += 1,
            Some(first) if acceptable.iter().any(|a| a == first) => good += 1,
            Some(_) => bad_first += 1,
        }
        if found
            .genres
            .iter()
            .any(|g| !acceptable.iter().chain(&fine).any(|a| a == g))
        {
            wrong.push(book["title"].as_str().unwrap().to_owned());
        }
        println!(
            "| {} | {} | {} |",
            book["title"].as_str().unwrap(),
            found.genres.join(", "),
            found
                .tags
                .iter()
                .take(5)
                .cloned()
                .collect::<Vec<_>>()
                .join("; ")
        );
    }
    let total = books.len();
    println!(
        "{total} books: first genre acceptable {good}, no genre {none}, first not acceptable \
         {bad_first}, with a wrong genre {}: {wrong:?}",
        wrong.len()
    );
    assert!(total >= 40 && books.iter().filter(|b| b["portuguese"] == true).count() >= 12);
    // At least 85 % of the books that get a genre lead with an acceptable one, at most 5 % have a
    // clearly wrong one anywhere, and few get none.
    assert!(
        good * 100 >= (total - none) * 85,
        "first genre: {good} of {total}"
    );
    assert!(wrong.len() * 100 <= total * 5, "wrong: {wrong:?}");
    assert!(none * 100 <= total * 15, "no genre: {none}");
}
