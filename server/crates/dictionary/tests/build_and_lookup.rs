//! A dictionary built from `fixtures/dictionary/en-sample.jsonl`, and what it answers.

use std::io::Write as _;
use std::path::{Path, PathBuf};

use dictionary::{
    BuildOptions, BuildStats, Dictionary, Entry, Error, Lookup, Query, build, build_cancellable,
    installed, remove_leftovers,
};

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/dictionary/en-sample.jsonl")
}

fn options(dir: &Path, input: PathBuf) -> BuildOptions {
    BuildOptions {
        lang: "en".into(),
        targets: vec!["pt".into(), "es".into()],
        input,
        dir: dir.to_owned(),
        built_at: 1_750_000_000,
    }
}

async fn built(dir: &Path) -> BuildStats {
    build(&options(dir, fixture()), &mut |_| {}).await.unwrap()
}

async fn look(dictionary: &mut Dictionary, q: &str, target: Option<&str>) -> Lookup {
    dictionary
        .lookup(&Query::parse(q).unwrap(), target)
        .await
        .unwrap()
}

fn words(entries: &[Entry]) -> Vec<(&str, &str)> {
    entries
        .iter()
        .map(|e| (e.word.as_str(), e.pos.as_str()))
        .collect()
}

#[tokio::test]
async fn builds_and_reports_what_is_in_it() {
    let dir = tempfile::tempdir().unwrap();
    let stats = built(dir.path()).await;
    assert_eq!(stats.bad_lines, 1, "the broken line");
    assert!(stats.entries >= 30, "{stats:?}");
    assert!(stats.forms > 20 && stats.translations > 20, "{stats:?}");
    assert_eq!(stats.phrases, 6, "{stats:?}");
    assert_eq!(
        stats.bytes,
        std::fs::metadata(dir.path().join("en.sqlite"))
            .unwrap()
            .len()
    );
    // Nothing but the dictionary is left behind.
    let names: Vec<String> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(names, ["en.sqlite"]);

    let all = installed(dir.path()).await.unwrap();
    assert_eq!(all.len(), 1);
    let info = &all[0];
    assert_eq!(info.lang, "en");
    assert_eq!(info.entries, stats.entries);
    assert_eq!(info.size, stats.bytes);
    assert_eq!(info.targets, ["pt", "es"]);
    assert_eq!(info.built_at, 1_750_000_000);
    assert!(info.license.contains("CC BY-SA"));
    assert!(info.attribution.contains("Wiktionary"));
}

#[tokio::test]
async fn words_forms_and_translations() {
    let dir = tempfile::tempdir().unwrap();
    built(dir.path()).await;
    let mut d = Dictionary::open(&dir.path().join("en.sqlite"))
        .await
        .unwrap();

    // An inflected form finds its lemma; the form-of record is not an entry of its own.
    let l = look(&mut d, "Kicked,", Some("pt")).await;
    assert_eq!(words(&l.phrase), [("kick", "verb")]);
    assert!(l.words.is_empty(), "one word has no per-word part");
    let kick = &l.phrase[0];
    assert_eq!(kick.translations, ["chutar", "pontapear"]);
    assert_eq!(kick.senses[0].glosses, ["To hit with the foot."]);
    // Made-up examples before quotations, two of them, long ones left out.
    assert_eq!(
        kick.senses[0].examples,
        ["Kick the ball.", "Do not kick the door."]
    );
    // `code` works like `lang_code`; junk forms are not stored.
    let l = look(&mut d, "kicks", Some("pt")).await;
    assert_eq!(words(&l.phrase), [("kick", "verb"), ("kick", "noun")]);
    assert_eq!(l.phrase[1].translations, ["chute"]);
    assert!(look(&mut d, "en-verb", None).await.phrase.is_empty());
    assert!(look(&mut d, "no-table-tags", None).await.phrase.is_empty());

    // Another language asked: no translations, and only the built targets exist.
    assert!(
        look(&mut d, "kick", Some("fr")).await.phrase[0]
            .translations
            .is_empty()
    );
    assert!(
        look(&mut d, "kick", None).await.phrase[0]
            .translations
            .is_empty()
    );

    // "saw" is its own words first, then the past of "see".
    let l = look(&mut d, "saw", None).await;
    assert_eq!(
        words(&l.phrase),
        [("saw", "noun"), ("saw", "verb"), ("see", "verb")]
    );
    // Plural from the forms list and from the form-of record: once.
    assert_eq!(
        words(&look(&mut d, "mice", None).await.phrase),
        [("mouse", "noun")]
    );
    // A spelling variant keeps its entry and leads to the other.
    assert_eq!(
        words(&look(&mut d, "colour", None).await.phrase),
        [("colour", "noun"), ("color", "noun")]
    );
    // The spelling as selected comes first.
    assert_eq!(
        words(&look(&mut d, "May", None).await.phrase),
        [("May", "name"), ("may", "verb")]
    );
    assert_eq!(
        words(&look(&mut d, "may", None).await.phrase),
        [("may", "verb"), ("May", "name")]
    );
    // Other languages were not read, glossless records are not entries.
    assert!(look(&mut d, "casa", None).await.phrase.is_empty());
    assert!(look(&mut d, "glossless", None).await.phrase.is_empty());
    assert_eq!(
        look(&mut d, "running", None).await.phrase[0].senses[0]
            .glosses
            .len(),
        2
    );
    assert_eq!(
        words(&look(&mut d, "well-known", None).await.phrase),
        [("well-known", "adj")]
    );
}

#[tokio::test]
async fn phrases_come_first_then_the_words() {
    let dir = tempfile::tempdir().unwrap();
    built(dir.path()).await;
    let mut d = Dictionary::open(&dir.path().join("en.sqlite"))
        .await
        .unwrap();

    // Listed as a form of the expression.
    let l = look(&mut d, "kicked the bucket", Some("pt")).await;
    assert_eq!(words(&l.phrase), [("kick the bucket", "verb")]);
    assert_eq!(l.phrase[0].translations, ["bater as botas"]);
    assert_eq!(
        l.words.iter().map(|w| w.word.as_str()).collect::<Vec<_>>(),
        ["kicked", "the", "bucket"]
    );
    assert_eq!(words(&l.words[0].entries), [("kick", "verb")]);
    assert_eq!(l.words[2].entries[0].translations, ["balde"]);

    // Not listed as a form: found word by word through the lemmas.
    for q in ["spilled the beans", "Spilt the beans!"] {
        assert_eq!(
            words(&look(&mut d, q, None).await.phrase),
            [("spill the beans", "verb")],
            "{q}"
        );
    }
    assert_eq!(
        words(&look(&mut d, "took off", None).await.phrase),
        [("take off", "verb")]
    );
    // Pronouns stand for the placeholders of Wiktionary.
    for q in ["pulled my leg", "pulling her leg"] {
        assert_eq!(
            words(&look(&mut d, q, None).await.phrase),
            [("pull someone's leg", "verb")],
            "{q}"
        );
    }
    // Not an expression: the words only. No guessing around "it".
    let l = look(&mut d, "figure it out", None).await;
    assert!(l.phrase.is_empty());
    assert_eq!(l.words.len(), 3);
    assert_eq!(words(&l.words[2].entries), [("out", "adv")]);
    // A beginning of an expression is not the expression.
    assert!(look(&mut d, "spill the", None).await.phrase.is_empty());
    // Unknown words are empty, not errors.
    let l = look(&mut d, "zzz qqq", None).await;
    assert!(l.phrase.is_empty() && l.words.iter().all(|w| w.entries.is_empty()));
}

#[tokio::test]
async fn a_gzipped_input_builds_the_same() {
    let dir = tempfile::tempdir().unwrap();
    let plain = built(dir.path()).await;
    let gz = dir.path().join("input.jsonl.gz");
    let mut encoder = flate2::write::GzEncoder::new(
        std::fs::File::create(&gz).unwrap(),
        flate2::Compression::default(),
    );
    encoder
        .write_all(&std::fs::read(fixture()).unwrap())
        .unwrap();
    encoder.finish().unwrap();
    let out = dir.path().join("out");
    let zipped = build(&options(&out, gz), &mut |_| {}).await.unwrap();
    assert_eq!(
        (
            zipped.entries,
            zipped.forms,
            zipped.phrases,
            zipped.translations
        ),
        (
            plain.entries,
            plain.forms,
            plain.phrases,
            plain.translations
        )
    );
}

#[tokio::test]
async fn a_failed_build_leaves_the_old_dictionary() {
    let dir = tempfile::tempdir().unwrap();
    built(dir.path()).await;
    let out = dir.path().join("en.sqlite");
    let before = std::fs::read(&out).unwrap();

    // Nothing of this language in the file.
    let mut wrong = options(dir.path(), fixture());
    wrong.input = dir.path().join("empty.jsonl");
    std::fs::write(
        &wrong.input,
        "{\"word\": \"casa\", \"lang_code\": \"pt\"}\n",
    )
    .unwrap();
    let error = build(&wrong, &mut |_| {}).await.unwrap_err();
    assert!(error.to_string().contains("no entries"), "{error}");
    // A missing input.
    let missing = options(dir.path(), dir.path().join("nope.jsonl"));
    assert!(build(&missing, &mut |_| {}).await.is_err());
    // A language code that would leave the folder.
    let mut bad = options(dir.path(), fixture());
    bad.lang = "../x".into();
    assert!(build(&bad, &mut |_| {}).await.is_err());

    assert_eq!(std::fs::read(&out).unwrap(), before);
    let leftovers: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .filter(|n| n.to_string_lossy().starts_with('.'))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

#[tokio::test]
async fn unusable_files_are_left_out_of_the_list() {
    let dir = tempfile::tempdir().unwrap();
    assert!(
        installed(&dir.path().join("none"))
            .await
            .unwrap()
            .is_empty()
    );
    built(dir.path()).await;
    std::fs::write(dir.path().join("fr.sqlite"), b"not a database").unwrap();
    // A file under the wrong name.
    std::fs::copy(dir.path().join("en.sqlite"), dir.path().join("de.sqlite")).unwrap();
    std::fs::write(dir.path().join("notes.txt"), b"x").unwrap();
    let all = installed(dir.path()).await.unwrap();
    assert_eq!(
        all.iter().map(|i| i.lang.as_str()).collect::<Vec<_>>(),
        ["en"]
    );
}

#[tokio::test]
async fn a_cancelled_build_leaves_the_old_dictionary() {
    let dir = tempfile::tempdir().unwrap();
    built(dir.path()).await;
    let old = std::fs::read(dir.path().join("en.sqlite")).unwrap();
    // Enough lines to be asked in the middle of them.
    let mut big = std::fs::read(fixture()).unwrap();
    let line = br#"{"word":"x","lang_code":"fr","pos":"noun"}
"#;
    for _ in 0..3_000 {
        big.extend_from_slice(line);
    }
    let input = dir.path().join("big.jsonl");
    std::fs::write(&input, big).unwrap();
    let asked = std::cell::Cell::new(0);
    // At the first question (during the file) and at the second-to-last (after it).
    for stop_at in [1, 4] {
        asked.set(0);
        let cancelled = || {
            asked.set(asked.get() + 1);
            asked.get() >= stop_at
        };
        let result =
            build_cancellable(&options(dir.path(), input.clone()), &mut |_| {}, &cancelled).await;
        assert!(matches!(result, Err(Error::Cancelled)), "{result:?}");
        assert_eq!(std::fs::read(dir.path().join("en.sqlite")).unwrap(), old);
        let mut names: Vec<String> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        assert_eq!(names, ["big.jsonl", "en.sqlite"]);
    }
}

#[test]
fn leftovers_of_killed_builds_are_removed() {
    let dir = tempfile::tempdir().unwrap();
    let ours = [".en.sqlite.build", ".en.sqlite.new", ".zh-yue.sqlite.new"];
    let others = [
        "en.sqlite",
        ".hidden",
        ".notes.sqlite.backup",
        "en.sqlite.new",
    ];
    for name in ours.iter().chain(&others) {
        std::fs::write(dir.path().join(name), "x").unwrap();
    }
    remove_leftovers(dir.path()).unwrap();
    for name in ours {
        assert!(!dir.path().join(name).exists(), "{name}");
    }
    for name in others {
        assert!(dir.path().join(name).exists(), "{name}");
    }
    remove_leftovers(&dir.path().join("missing")).unwrap();
}
