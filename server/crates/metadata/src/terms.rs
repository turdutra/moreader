//! What a provider's own record says about genres, subjects and tags (ADR 0026), as it writes
//! them: `domain::genre` maps them later. Reading it from [`crate::Candidate::raw`] also works
//! for records stored before candidates carried these lists.

use serde_json::Value;

/// The most terms taken from one list (Open Library has works with hundreds of subjects).
const MAX_PER_LIST: usize = 80;
const MAX_CHARS: usize = 120;

/// Text of an entry: a string, or an object with `name` or `tag`.
fn text(v: &Value) -> Option<&str> {
    let s = v
        .as_str()
        .or_else(|| v["name"].as_str())
        .or_else(|| v["tag"].as_str())?
        .trim();
    (!s.is_empty() && s.chars().count() <= MAX_CHARS).then_some(s)
}

fn take(into: &mut Vec<String>, list: &Value) {
    for t in list
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(text)
        .take(MAX_PER_LIST)
    {
        if !into.iter().any(|x| x == t) {
            into.push(t.to_owned());
        }
    }
}

/// `(genres and subjects, tags)` of a provider's record. Unknown providers say nothing.
/// Moods and content warnings are not taken.
pub fn from_raw(provider: &str, raw: &Value) -> (Vec<String>, Vec<String>) {
    let mut genres = Vec::new();
    let mut tags = Vec::new();
    match provider {
        crate::providers::openlibrary::NAME => {
            // A search hit has `subject`; a lookup by ISBN keeps the edition and the work (which
            // write `subjects`, `genres` and places in the singular or the plural); a work
            // fetched by itself is one record.
            take(&mut genres, &raw["subject"]);
            for record in [raw, &raw["work"], &raw["edition"]] {
                take(&mut genres, &record["subjects"]);
                take(&mut genres, &record["genres"]);
                for key in [
                    "subject_place",
                    "subject_places",
                    "subject_time",
                    "subject_times",
                ] {
                    take(&mut tags, &record[key]);
                }
            }
        }
        crate::providers::googlebooks::NAME => {
            let info = &raw["volumeInfo"];
            take(&mut genres, &info["categories"]);
            if let Some(main) = text(&info["mainCategory"])
                && !genres.iter().any(|g| g == main)
            {
                genres.push(main.to_owned());
            }
        }
        crate::providers::hardcover::NAME => {
            // A search hit, or an edition with its book.
            take(&mut genres, &raw["genres"]);
            take(&mut tags, &raw["tags"]);
            take(&mut genres, &raw["book"]["cached_tags"]["Genre"]);
            take(&mut tags, &raw["book"]["cached_tags"]["Tag"]);
        }
        crate::providers::audnexus::NAME => {
            for entry in raw["genres"].as_array().into_iter().flatten() {
                let Some(name) = text(entry) else { continue };
                if entry["type"].as_str() == Some("tag") {
                    tags.push(name.to_owned());
                } else {
                    genres.push(name.to_owned());
                }
            }
        }
        _ => {}
    }
    (genres, tags)
}
