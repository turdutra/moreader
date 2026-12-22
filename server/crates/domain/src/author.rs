//! The name an author is filed under: surname first ("Miller, Madeline"), for sorting. A file's
//! own sort name (EPUB `file-as`) is better than this; this is for names that come without one.

/// Generational suffixes that go after the given names.
const SUFFIXES: [&str; 8] = ["jr", "sr", "ii", "iii", "iv", "phd", "md", "esq"];
/// Portuguese ones, which belong to the surname ("Melo Neto, João Cabral de").
const KINSHIP: [&str; 5] = ["filho", "neto", "júnior", "junior", "sobrinho"];
/// Particles that, written with a capital, begin the surname ("Le Guin"). In lower case they stay
/// with the given names ("Assis, Machado de").
const PARTICLES: [&str; 14] = [
    "le", "la", "van", "von", "der", "den", "di", "du", "de", "del", "della", "el", "st", "san",
];
/// Words that say a name is not a person's.
const ORGANISATION: [&str; 40] = [
    "inc",
    "ltd",
    "llc",
    "gmbh",
    "company",
    "corporation",
    "university",
    "universidade",
    "institute",
    "instituto",
    "society",
    "sociedade",
    "association",
    "associação",
    "foundation",
    "fundação",
    "editora",
    "publishing",
    "publishers",
    "editions",
    "staff",
    "team",
    "studios",
    "collective",
    "coletivo",
    "council",
    "conselho",
    "ministry",
    "ministério",
    "department",
    "committee",
    "library",
    "museum",
    "museu",
    "magazine",
    "authors",
    "autores",
    "various",
    "vários",
    "anonymous",
];

/// A word without its full stops and in lower case.
fn bare(word: &str) -> String {
    word.chars()
        .filter(|c| *c != '.')
        .flat_map(char::to_lowercase)
        .collect()
}

fn is_latin(c: char) -> bool {
    c.is_ascii_alphabetic() || matches!(c, '\u{C0}'..='\u{24F}' | '\u{1E00}'..='\u{1EFF}')
}

/// The sort name of an author. Single names, organisations, names in other scripts and names
/// already written surname first are returned as they are (with their spacing tidied).
pub fn author_sort(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().collect();
    let tidy = words.join(" ");
    if tidy.chars().any(|c| c.is_alphabetic() && !is_latin(c)) {
        return tidy;
    }
    // "Martin Luther King, Jr." is filed by surname; "Miller, Madeline" already is.
    if let Some((head, tail)) = tidy.split_once(',') {
        let tail: Vec<&str> = tail.split([',', ' ']).filter(|w| !w.is_empty()).collect();
        if !tail.is_empty() && tail.iter().all(|w| SUFFIXES.contains(&bare(w).as_str())) {
            let head = author_sort(head);
            return format!("{head}, {}", tail.join(" "));
        }
        return tidy;
    }
    let organisation = words.first().is_some_and(|w| bare(w) == "the")
        || words.iter().any(|w| {
            let w = bare(w);
            ORGANISATION.contains(&w.as_str()) || w == "&" || w == "and"
        })
        || tidy
            .chars()
            .any(|c| c.is_ascii_digit() || matches!(c, ';' | '/' | '(' | ')'));
    if organisation {
        return tidy;
    }
    let mut end = words.len();
    while end > 1 && SUFFIXES.contains(&bare(words[end - 1]).as_str()) {
        end -= 1;
    }
    let (name, suffixes) = words.split_at(end);
    if name.len() < 2 {
        return tidy;
    }
    let mut start = name.len() - 1;
    if name.len() > 2 && KINSHIP.contains(&bare(name[start]).as_str()) {
        start -= 1;
    }
    // Back over particles to the first capitalised one; the first word is always a given name.
    let mut at = start;
    while at > 1 && PARTICLES.contains(&bare(name[at - 1]).as_str()) {
        at -= 1;
        if name[at].starts_with(char::is_uppercase) {
            start = at;
        }
    }
    let mut out = format!("{}, {}", name[start..].join(" "), name[..start].join(" "));
    if !suffixes.is_empty() {
        out.push_str(", ");
        out.push_str(&suffixes.join(" "));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::author_sort;

    #[test]
    fn surname_first() {
        // Shared with the Android app, which derives the same name for the books on the phone.
        let table = include_str!("../../../../fixtures/author_sort.json");
        let cases: serde_json::Value = serde_json::from_str(table).unwrap();
        for case in cases.as_array().unwrap() {
            let name = case["name"].as_str().unwrap();
            assert_eq!(author_sort(name), case["sort"].as_str().unwrap(), "{name}");
        }
    }
}
