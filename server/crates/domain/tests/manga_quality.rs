//! The acceptance test of the manga matching rules (ADR 0029). `data/manga.json` holds what
//! AniList answered (2026-12-22) for real titles, and for each the entry it must be, written down
//! before the rules were tuned. An automatic match must never be a wrong one.

use domain::manga::{Entry, Local, judge};
use serde_json::Value;

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| s.as_str().map(str::to_owned))
        .collect()
}

fn entry(id: i64, v: &Value) -> Entry {
    Entry {
        id,
        titles: strings(&v["titles"]),
        synonyms: strings(&v["synonyms"]),
        novel: v["format"] == "NOVEL",
        one_shot: v["format"] == "ONE_SHOT",
        volumes: v["volumes"].as_i64(),
        chapters: v["chapters"].as_i64(),
        authors: v["authors"]
            .as_array()
            .into_iter()
            .flatten()
            .map(strings)
            .collect(),
    }
}

#[test]
fn real_titles_are_matched_and_none_wrongly() {
    let data: Value = serde_json::from_str(include_str!("data/manga.json")).unwrap();
    let cases = data["cases"].as_array().unwrap();
    assert!(cases.len() >= 40);
    let (mut wrong, mut missed, mut matched) = (Vec::new(), Vec::new(), 0);
    let mut left = Vec::new();
    for case in cases {
        let entries: Vec<Entry> = case["results"]
            .as_array()
            .unwrap()
            .iter()
            .map(|id| id.as_i64().unwrap())
            .map(|id| entry(id, &data["entries"][id.to_string()]))
            .collect();
        let local = Local {
            title: case["title"].as_str().unwrap().to_owned(),
            authors: strings(&case["authors"]),
            max_volume: case["volume"].as_f64(),
            max_chapter: case["chapter"].as_f64(),
            series: case["series"].as_bool().unwrap(),
        };
        let found = judge(&local, &entries).map(|i| entries[i].id);
        let expected = case["expect"].as_i64();
        let label = format!("{:?} {:?}", local.title, local.authors);
        matched += usize::from(found.is_some());
        match found {
            Some(id) if Some(id) != expected => wrong.push(format!("{label}: {id}")),
            None if expected.is_some() && case["or_none"] != true => missed.push(label),
            None if expected.is_some() => left.push(label),
            _ => {}
        }
    }
    println!(
        "{matched} of {} matched, missed: {missed:#?}, left to a person as allowed: {left:#?}",
        cases.len()
    );
    assert!(wrong.is_empty(), "wrong matches: {wrong:#?}");
    assert!(missed.is_empty(), "not matched: {missed:#?}");
}
