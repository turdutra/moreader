//! Smoke tests against the real services. Ignored by default (they need the network, and
//! Hardcover needs a token). Run by hand:
//!
//! ```text
//! MOREADER_HARDCOVER_TOKEN=... MOREADER_GOOGLE_BOOKS_KEY=... \
//!   cargo test -p metadata -- --ignored --nocapture --test-threads=1
//! ```
//!
//! They use public domain books only. A failure here usually means the provider changed its API:
//! compare with `tests/data/` and `docs/providers.md`.

use metadata::providers::{
    audnexus::Audnexus, googlebooks::GoogleBooks, hardcover::Hardcover, openlibrary::OpenLibrary,
};
use metadata::{Error, Kind, MetadataProvider, Query};

const FRANKENSTEIN_ISBN: &str = "9780141439471";

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.trim().is_empty())
}

#[tokio::test]
#[ignore = "network"]
async fn live_openlibrary() {
    let p = OpenLibrary::new().unwrap();
    let c = p
        .lookup_isbn(FRANKENSTEIN_ISBN)
        .await
        .unwrap()
        .expect("known ISBN");
    println!("{c:#?}");
    assert_eq!(c.title, "Frankenstein");
    assert!(c.authors.iter().any(|a| a.contains("Shelley")));
    let found = p
        .search(&Query::new("The Raven", Kind::Ebook).author("Edgar Allan Poe"))
        .await
        .unwrap();
    assert!(!found.is_empty());
    println!("{} search hits, first: {}", found.len(), found[0].title);
}

#[tokio::test]
#[ignore = "network; set MOREADER_GOOGLE_BOOKS_KEY, anonymous calls are often rate limited"]
async fn live_googlebooks() {
    let p = GoogleBooks::new(env("MOREADER_GOOGLE_BOOKS_KEY")).unwrap();
    match p.lookup_isbn(FRANKENSTEIN_ISBN).await {
        Ok(c) => {
            let c = c.expect("known ISBN");
            println!("{c:#?}");
            assert!(c.title.to_lowercase().contains("frankenstein"));
        }
        Err(Error::RateLimited { .. }) if !p.has_key() => {
            println!("rate limited without a key: set MOREADER_GOOGLE_BOOKS_KEY");
            return;
        }
        Err(e) => panic!("{e}"),
    }
    let found = p
        .search(
            &Query::new("Alice's Adventures in Wonderland", Kind::Ebook).author("Lewis Carroll"),
        )
        .await
        .unwrap();
    assert!(!found.is_empty());
}

#[tokio::test]
#[ignore = "network; needs MOREADER_HARDCOVER_TOKEN"]
async fn live_hardcover() {
    let Some(token) = env("MOREADER_HARDCOVER_TOKEN") else {
        println!("MOREADER_HARDCOVER_TOKEN is not set: skipped");
        return;
    };
    let p = Hardcover::new(&token).unwrap();
    let c = p.lookup_isbn(FRANKENSTEIN_ISBN).await.unwrap();
    println!("{c:#?}");
    let found = p
        .search(&Query::new("Frankenstein", Kind::Ebook).author("Mary Shelley"))
        .await
        .unwrap();
    assert!(!found.is_empty());
    println!("{} search hits, first: {}", found.len(), found[0].title);
}

#[tokio::test]
#[ignore = "network"]
async fn live_audnexus() {
    let p = Audnexus::new().unwrap();
    // Frankenstein read by Dan Stevens.
    let c = p
        .lookup_asin("B00FQRCM9O")
        .await
        .unwrap()
        .expect("known ASIN");
    println!("{c:#?}");
    assert_eq!(c.title, "Frankenstein");
    assert!(c.narrators.iter().any(|n| n == "Dan Stevens"));
    let ch = p.chapters("B00FQRCM9O").await.unwrap().expect("chapters");
    assert!(ch.chapters.len() > 5);
}

/// AniList needs no key; only titles are sent.
#[tokio::test]
#[ignore = "network"]
async fn anilist_live() {
    let anilist = metadata::providers::anilist::AniList::new().unwrap();
    for title in ["Vinland Saga", "Solo Leveling", "Goodbye, Eri"] {
        let found = anilist.search(title).await.unwrap();
        let first = &found[0];
        println!(
            "{title}: {} {:?} {:?} {:?} recommendations: {}",
            first.external_id,
            first.title,
            first.authors,
            first.genres,
            metadata::providers::anilist::recommendations(first).len()
        );
    }
    let entry = anilist.entry(30642).await.unwrap().unwrap();
    assert_eq!(entry.external_id, "30642");
    println!("{:?}", entry.description);
}
