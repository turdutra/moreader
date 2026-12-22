//! Genres and tags (ADR 0026): the short fixed list of genre slugs and the mapping of what
//! providers and files say (genres, subjects, categories, FB2 codes) to it. No IO.
//!
//! [`classify`] takes the raw terms of **one source**; [`merge`] joins the classified sources,
//! the better source first ([`Source`] order), and applies the limits.

use crate::link::fold;

/// The most genres a work has.
pub const MAX_GENRES: usize = 5;
/// The most tags a work has.
pub const MAX_TAGS: usize = 15;
const MAX_TAG_CHARS: usize = 60;

/// Every genre. The names are `genre.<slug>` in the i18n catalog.
pub const GENRES: [&str; 44] = [
    "fantasy",
    "science-fiction",
    "dystopian",
    "horror",
    "mystery",
    "thriller",
    "crime",
    "romance",
    "historical-fiction",
    "literary-fiction",
    "classics",
    "adventure",
    "war",
    "western",
    "humor",
    "short-stories",
    "poetry",
    "drama",
    "mythology",
    "young-adult",
    "children",
    "comics",
    "biography",
    "history",
    "true-crime",
    "politics",
    "society",
    "philosophy",
    "psychology",
    "religion",
    "science",
    "mathematics",
    "technology",
    "business",
    "self-help",
    "health",
    "art",
    "music",
    "travel",
    "cooking",
    "nature",
    "sports",
    "essays",
    "education",
];

/// True for a name in [`GENRES`].
pub fn is_genre(slug: &str) -> bool {
    GENRES.contains(&slug)
}

/// Who said it, best first (ADR 0026).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Source {
    Hardcover,
    Audnexus,
    File,
    OpenLibrary,
    GoogleBooks,
}

impl Source {
    /// The provider's name in `metadata_sources`, or `file`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Hardcover => "hardcover",
            Self::Audnexus => "audnexus",
            Self::File => "file",
            Self::OpenLibrary => "openlibrary",
            Self::GoogleBooks => "googlebooks",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        [
            Self::Hardcover,
            Self::Audnexus,
            Self::File,
            Self::OpenLibrary,
            Self::GoogleBooks,
        ]
        .into_iter()
        .find(|s| s.as_str() == name)
    }
}

/// What a source's terms amount to, in the order the source gave them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Classified {
    pub genres: Vec<&'static str>,
    pub tags: Vec<String>,
}

/// Terms that mean exactly these genres (folded, `&` read as `and`). Portuguese included.
const EXACT: &[(&str, &[&str])] = &[
    // Fantasy and science fiction.
    ("fantasy", &["fantasy"]),
    ("fantasy fiction", &["fantasy"]),
    ("fantastic fiction", &["fantasy"]),
    ("epic fantasy", &["fantasy"]),
    ("high fantasy", &["fantasy"]),
    ("urban fantasy", &["fantasy"]),
    ("dark fantasy", &["fantasy"]),
    ("magic realism", &["fantasy"]),
    ("magical realism", &["fantasy"]),
    ("fantasia", &["fantasy"]),
    ("literatura fantastica", &["fantasy"]),
    ("ficcao fantastica", &["fantasy"]),
    ("realismo magico", &["fantasy"]),
    ("science fiction", &["science-fiction"]),
    ("fiction science", &["science-fiction"]),
    ("sci fi", &["science-fiction"]),
    ("scifi", &["science-fiction"]),
    ("space opera", &["science-fiction"]),
    ("cyberpunk", &["science-fiction"]),
    ("hard science fiction", &["science-fiction"]),
    ("steampunk", &["science-fiction"]),
    ("time travel", &["science-fiction"]),
    ("ficcao cientifica", &["science-fiction"]),
    (
        "science fiction and fantasy",
        &["science-fiction", "fantasy"],
    ),
    ("sci fi and fantasy", &["science-fiction", "fantasy"]),
    (
        "fantasy and science fiction",
        &["fantasy", "science-fiction"],
    ),
    ("dystopia", &["dystopian"]),
    ("dystopias", &["dystopian"]),
    ("dystopian", &["dystopian"]),
    ("dystopian fiction", &["dystopian"]),
    ("dystopian future", &["dystopian"]),
    ("post apocalyptic", &["dystopian"]),
    ("post apocalyptic fiction", &["dystopian"]),
    ("distopia", &["dystopian"]),
    // Horror, mystery, crime.
    ("horror", &["horror"]),
    ("horror fiction", &["horror"]),
    ("horror tales", &["horror"]),
    ("ghost stories", &["horror"]),
    ("occult fiction", &["horror"]),
    ("gothic fiction", &["horror"]),
    ("psychological fiction", &["literary-fiction"]),
    ("domestic fiction", &["literary-fiction"]),
    ("bildungsromans", &["literary-fiction"]),
    ("fantasy poetry", &["fantasy", "poetry"]),
    ("terror", &["horror"]),
    ("mystery", &["mystery"]),
    ("mysteries", &["mystery"]),
    ("mystery fiction", &["mystery"]),
    ("detective and mystery stories", &["mystery"]),
    ("mystery and detective", &["mystery"]),
    ("mystery and detective stories", &["mystery"]),
    ("detective stories", &["mystery"]),
    ("cozy mystery", &["mystery"]),
    ("misterio", &["mystery"]),
    ("ficcao policial", &["mystery", "crime"]),
    ("romance policial", &["mystery", "crime"]),
    ("policial", &["crime"]),
    ("thriller", &["thriller"]),
    ("thrillers", &["thriller"]),
    ("suspense", &["thriller"]),
    ("suspense fiction", &["thriller"]),
    ("thriller and suspense", &["thriller"]),
    ("thrillers and suspense", &["thriller"]),
    ("mystery thriller", &["mystery", "thriller"]),
    ("psychological thriller", &["thriller"]),
    ("spy stories", &["thriller"]),
    ("espionage", &["thriller"]),
    ("crime", &["crime"]),
    ("crime fiction", &["crime"]),
    ("crime and mystery", &["crime", "mystery"]),
    ("noir", &["crime"]),
    ("true crime", &["true-crime"]),
    ("crime real", &["true-crime"]),
    // Romance and literature.
    ("romance", &["romance"]),
    ("romance fiction", &["romance"]),
    ("love stories", &["romance"]),
    ("contemporary romance", &["romance"]),
    ("historical romance", &["romance", "historical-fiction"]),
    ("paranormal romance", &["romance", "fantasy"]),
    ("chick lit", &["romance"]),
    ("new adult", &["romance"]),
    ("literatura romantica", &["romance"]),
    ("romance de amor", &["romance"]),
    ("historical fiction", &["historical-fiction"]),
    ("fiction historical", &["historical-fiction"]),
    ("historical novel", &["historical-fiction"]),
    ("historical", &["historical-fiction"]),
    ("ficcao historica", &["historical-fiction"]),
    ("romance historico", &["historical-fiction"]),
    ("literary fiction", &["literary-fiction"]),
    ("fiction literary", &["literary-fiction"]),
    ("literary", &["literary-fiction"]),
    ("ficcao literaria", &["literary-fiction"]),
    ("classics", &["classics"]),
    ("classic", &["classics"]),
    ("classic literature", &["classics"]),
    ("classic fiction", &["classics"]),
    ("classicos", &["classics"]),
    ("literatura classica", &["classics"]),
    ("adventure", &["adventure"]),
    ("adventure fiction", &["adventure"]),
    ("adventure stories", &["adventure"]),
    ("adventure and adventurers", &["adventure"]),
    ("action and adventure", &["adventure"]),
    ("action adventure", &["adventure"]),
    ("action", &["adventure"]),
    ("sea stories", &["adventure"]),
    ("aventura", &["adventure"]),
    ("war", &["war"]),
    ("war stories", &["war"]),
    ("war fiction", &["war"]),
    ("war and military", &["war"]),
    ("military", &["war"]),
    ("military fiction", &["war"]),
    ("military history", &["war", "history"]),
    ("military science fiction", &["science-fiction", "war"]),
    ("guerra", &["war"]),
    ("western", &["western"]),
    ("westerns", &["western"]),
    ("western stories", &["western"]),
    ("faroeste", &["western"]),
    ("humor", &["humor"]),
    ("humour", &["humor"]),
    ("humorous fiction", &["humor"]),
    ("humorous stories", &["humor"]),
    ("humorous", &["humor"]),
    ("comedy", &["humor"]),
    ("satire", &["humor"]),
    ("satira", &["humor"]),
    ("comedia", &["humor"]),
    ("short stories", &["short-stories"]),
    ("short story", &["short-stories"]),
    ("anthologies", &["short-stories"]),
    ("contos", &["short-stories"]),
    ("cronicas", &["short-stories"]),
    ("poetry", &["poetry"]),
    ("poems", &["poetry"]),
    ("epic poetry", &["poetry"]),
    ("poesia", &["poetry"]),
    ("drama", &["drama"]),
    ("plays", &["drama"]),
    ("theater", &["drama"]),
    ("theatre", &["drama"]),
    ("teatro", &["drama"]),
    ("mythology", &["mythology"]),
    ("greek mythology", &["mythology"]),
    ("norse mythology", &["mythology"]),
    ("mythology greek", &["mythology"]),
    ("mythology norse", &["mythology"]),
    ("folklore", &["mythology"]),
    ("folk tales", &["mythology"]),
    ("fairy tales", &["mythology"]),
    ("legends", &["mythology"]),
    ("mitologia", &["mythology"]),
    ("folclore", &["mythology"]),
    // Audiences and forms.
    ("young adult", &["young-adult"]),
    ("young adult fiction", &["young-adult"]),
    ("ya", &["young-adult"]),
    ("teen", &["young-adult"]),
    ("teen and young adult", &["young-adult"]),
    ("juvenil", &["young-adult"]),
    ("literatura juvenil", &["young-adult"]),
    ("children", &["children"]),
    ("childrens", &["children"]),
    ("childrens books", &["children"]),
    ("childrens fiction", &["children"]),
    ("childrens literature", &["children"]),
    ("childrens stories", &["children"]),
    ("childrens audiobooks", &["children"]),
    ("juvenile fiction", &["children"]),
    ("juvenile literature", &["children"]),
    ("juvenile nonfiction", &["children"]),
    ("middle grade", &["children"]),
    ("infantil", &["children"]),
    ("literatura infantil", &["children"]),
    ("infantojuvenil", &["children", "young-adult"]),
    ("comics", &["comics"]),
    ("comic", &["comics"]),
    ("comics and graphic novels", &["comics"]),
    ("graphic novels", &["comics"]),
    ("graphic novel", &["comics"]),
    ("comic books strips etc", &["comics"]),
    ("comic books", &["comics"]),
    ("manga", &["comics"]),
    ("quadrinhos", &["comics"]),
    ("historias em quadrinhos", &["comics"]),
    // Nonfiction.
    ("biography", &["biography"]),
    ("biographies", &["biography"]),
    ("biography and autobiography", &["biography"]),
    ("autobiography", &["biography"]),
    ("memoir", &["biography"]),
    ("memoirs", &["biography"]),
    ("biographies and memoirs", &["biography"]),
    ("biografia", &["biography"]),
    ("biografias", &["biography"]),
    ("autobiografia", &["biography"]),
    ("memorias", &["biography"]),
    ("history", &["history"]),
    ("world history", &["history"]),
    ("ancient history", &["history"]),
    ("historia", &["history"]),
    ("politics", &["politics"]),
    ("political science", &["politics"]),
    ("politics and government", &["politics"]),
    ("politics and social sciences", &["politics", "society"]),
    ("political", &["politics"]),
    ("politica", &["politics"]),
    ("ciencia politica", &["politics"]),
    ("social science", &["society"]),
    ("social sciences", &["society"]),
    ("sociology", &["society"]),
    ("society", &["society"]),
    ("anthropology", &["society"]),
    ("society and culture", &["society"]),
    ("law", &["society"]),
    ("sociologia", &["society"]),
    ("ciencias sociais", &["society"]),
    ("antropologia", &["society"]),
    ("direito", &["society"]),
    ("philosophy", &["philosophy"]),
    ("filosofia", &["philosophy"]),
    ("psychology", &["psychology"]),
    ("psicologia", &["psychology"]),
    ("religion", &["religion"]),
    ("religion and spirituality", &["religion"]),
    ("spirituality", &["religion"]),
    ("christianity", &["religion"]),
    ("buddhism", &["religion"]),
    ("bibles", &["religion"]),
    ("theology", &["religion"]),
    ("body mind and spirit", &["religion"]),
    ("religiao", &["religion"]),
    ("espiritualidade", &["religion"]),
    ("teologia", &["religion"]),
    ("science", &["science"]),
    ("popular science", &["science"]),
    ("physics", &["science"]),
    ("astronomy", &["science"]),
    ("chemistry", &["science"]),
    ("biology", &["science"]),
    ("science and math", &["science", "mathematics"]),
    ("science and technology", &["science", "technology"]),
    ("ciencia", &["science"]),
    ("ciencias", &["science"]),
    ("fisica", &["science"]),
    ("divulgacao cientifica", &["science"]),
    ("mathematics", &["mathematics"]),
    ("math", &["mathematics"]),
    ("matematica", &["mathematics"]),
    ("technology", &["technology"]),
    ("technology and engineering", &["technology"]),
    ("engineering", &["technology"]),
    ("computers", &["technology"]),
    ("computer science", &["technology"]),
    ("programming", &["technology"]),
    ("computers and technology", &["technology"]),
    ("tecnologia", &["technology"]),
    ("computacao", &["technology"]),
    ("informatica", &["technology"]),
    ("engenharia", &["technology"]),
    ("business", &["business"]),
    ("business and economics", &["business"]),
    ("business and money", &["business"]),
    ("business and careers", &["business"]),
    ("economics", &["business"]),
    ("management", &["business"]),
    ("money and finance", &["business"]),
    ("negocios", &["business"]),
    ("economia", &["business"]),
    ("administracao", &["business"]),
    ("self help", &["self-help"]),
    ("personal development", &["self-help"]),
    (
        "relationships parenting and personal development",
        &["self-help"],
    ),
    ("autoajuda", &["self-help"]),
    ("auto ajuda", &["self-help"]),
    ("desenvolvimento pessoal", &["self-help"]),
    ("health", &["health"]),
    ("health and fitness", &["health"]),
    ("health and wellness", &["health"]),
    ("medical", &["health"]),
    ("medicine", &["health"]),
    ("saude", &["health"]),
    ("medicina", &["health"]),
    ("art", &["art"]),
    ("arts", &["art"]),
    ("design", &["art"]),
    ("architecture", &["art"]),
    ("photography", &["art"]),
    ("arts and entertainment", &["art"]),
    ("performing arts", &["art"]),
    ("arte", &["art"]),
    ("artes", &["art"]),
    ("music", &["music"]),
    ("musica", &["music"]),
    ("travel", &["travel"]),
    ("travel and tourism", &["travel"]),
    ("viagem", &["travel"]),
    ("turismo", &["travel"]),
    ("cooking", &["cooking"]),
    ("cookbooks", &["cooking"]),
    ("cookery", &["cooking"]),
    ("food and wine", &["cooking"]),
    ("culinaria", &["cooking"]),
    ("gastronomia", &["cooking"]),
    ("nature", &["nature"]),
    ("environment", &["nature"]),
    ("gardening", &["nature"]),
    ("pets", &["nature"]),
    ("natureza", &["nature"]),
    ("meio ambiente", &["nature"]),
    ("sports", &["sports"]),
    ("sports and recreation", &["sports"]),
    ("sports and outdoors", &["sports"]),
    ("esportes", &["sports"]),
    ("desporto", &["sports"]),
    ("essays", &["essays"]),
    ("literary collections", &["essays"]),
    ("ensaios", &["essays"]),
    ("education", &["education"]),
    ("study aids", &["education"]),
    ("reference", &["education"]),
    ("foreign language study", &["education"]),
    ("education and learning", &["education"]),
    ("educacao", &["education"]),
    // FB2 genre codes, as the scanner writes them (`_` becomes a space).
    ("sf", &["science-fiction"]),
    ("sf history", &["science-fiction", "historical-fiction"]),
    ("sf action", &["science-fiction", "adventure"]),
    ("sf epic", &["science-fiction"]),
    ("sf heroic", &["fantasy"]),
    ("sf detective", &["science-fiction", "mystery"]),
    ("sf cyberpunk", &["science-fiction"]),
    ("sf space", &["science-fiction"]),
    ("sf social", &["science-fiction"]),
    ("sf horror", &["horror"]),
    ("sf humor", &["science-fiction", "humor"]),
    ("sf fantasy", &["fantasy"]),
    ("det classic", &["mystery"]),
    ("det police", &["mystery", "crime"]),
    ("det action", &["thriller"]),
    ("det irony", &["mystery", "humor"]),
    ("det history", &["mystery", "historical-fiction"]),
    ("det espionage", &["thriller"]),
    ("det crime", &["crime"]),
    ("det political", &["thriller"]),
    ("det maniac", &["thriller"]),
    ("det hard", &["crime"]),
    ("detective", &["mystery"]),
    ("thriller legal", &["thriller"]),
    ("prose classic", &["classics"]),
    ("prose history", &["historical-fiction"]),
    ("prose military", &["war"]),
    ("love contemporary", &["romance"]),
    ("love history", &["romance", "historical-fiction"]),
    ("love detective", &["romance", "mystery"]),
    ("love short", &["romance"]),
    ("love erotica", &["romance"]),
    ("adv western", &["western"]),
    ("adv history", &["adventure", "historical-fiction"]),
    ("adv indian", &["adventure"]),
    ("adv maritime", &["adventure"]),
    ("adv geo", &["travel"]),
    ("adv animal", &["nature"]),
    ("child tale", &["children"]),
    ("child verse", &["children", "poetry"]),
    ("child prose", &["children"]),
    ("child sf", &["children", "science-fiction"]),
    ("child det", &["children", "mystery"]),
    ("child adv", &["children", "adventure"]),
    ("child education", &["children", "education"]),
    ("antique ant", &["classics"]),
    ("antique myths", &["mythology"]),
    ("sci history", &["history"]),
    ("sci psychology", &["psychology"]),
    ("sci culture", &["society"]),
    ("sci religion", &["religion"]),
    ("sci philosophy", &["philosophy"]),
    ("sci politics", &["politics"]),
    ("sci business", &["business"]),
    ("sci juris", &["society"]),
    ("sci linguistic", &["education"]),
    ("sci medicine", &["health"]),
    ("sci phys", &["science"]),
    ("sci math", &["mathematics"]),
    ("sci chem", &["science"]),
    ("sci biology", &["science"]),
    ("sci tech", &["technology"]),
    ("nonf biography", &["biography"]),
    ("nonf publicism", &["essays"]),
    ("religion rel", &["religion"]),
    ("religion esoterics", &["religion"]),
    ("humor anecdote", &["humor"]),
    ("humor prose", &["humor"]),
    ("humor verse", &["humor", "poetry"]),
    ("dramaturgy", &["drama"]),
    ("comp programming", &["technology"]),
    ("comp soft", &["technology"]),
    ("home cooking", &["cooking"]),
    ("home sport", &["sports"]),
    ("home health", &["health"]),
    ("home garden", &["nature"]),
];

/// Genres a phrase ending in this word belongs to ("Arthurian romances", "Legal thrillers").
const SUFFIXES: &[(&str, &str)] = &[
    (" fantasy", "fantasy"),
    (" science fiction", "science-fiction"),
    (" romance", "romance"),
    (" romances", "romance"),
    (" thriller", "thriller"),
    (" thrillers", "thriller"),
    (" mysteries", "mystery"),
    (" detective stories", "mystery"),
    (" horror", "horror"),
    (" poetry", "poetry"),
    (" short stories", "short-stories"),
    (" mythology", "mythology"),
];

/// Words that say nothing: dropped, neither genre nor tag.
const NOISE: &[&str] = &[
    "fiction",
    "general",
    "literature",
    "literature and fiction",
    "nonfiction",
    "non fiction",
    "novel",
    "novels",
    "ficcao",
    "literatura",
    "geral",
    "nao ficcao",
    "books",
    "book",
    "ebook",
    "ebooks",
    "e book",
    "audiobook",
    "audiobooks",
    "audible",
    "kindle",
    "owned",
    "to read",
    "tbr",
    "favorites",
    "favourites",
    "favorite",
    "library",
    "in library",
    "lending library",
    "accessible book",
    "protected daisy",
    "large type books",
    "large print books",
    "open library staff picks",
    "new york times bestseller",
    "new york times reviewed",
    "bestseller",
    "bestsellers",
    "overdrive",
    "internet archive wishlist",
    "long now manual for civilization",
    "translations into english",
    "english",
    "english literature",
    "american literature",
    "english fiction",
    "american fiction",
    "modern fiction",
    "contemporary fiction",
    "contemporary",
    "specimens",
    "readers",
    "reading level",
    "open syllabus project",
    "criticism",
    "history and criticism",
    "translations",
    "read",
    "unknown",
    "other",
    "misc",
];

fn lookup(folded: &str) -> Option<&'static [&'static str]> {
    EXACT.iter().find(|(k, _)| *k == folded).map(|(_, g)| *g)
}

/// The genres of one folded phrase.
fn phrase(folded: &str) -> Vec<&'static str> {
    if let Some(found) = lookup(folded) {
        return found.to_vec();
    }
    SUFFIXES
        .iter()
        .find(|(suffix, _)| folded.ends_with(suffix))
        .map(|(_, g)| vec![*g])
        .unwrap_or_default()
}

/// The comparison form used by the tables: [`fold`] with `&` as `and`.
fn key(text: &str) -> String {
    fold(&text.replace('&', " and "))
}

/// Genres a heading of a work of fiction can give: its subdivisions about the subject
/// ("Physicists -- Fiction") say nothing about the genre.
fn fits_fiction(genre: &str) -> bool {
    matches!(
        genre,
        "fantasy"
            | "science-fiction"
            | "dystopian"
            | "horror"
            | "mystery"
            | "thriller"
            | "crime"
            | "romance"
            | "historical-fiction"
            | "literary-fiction"
            | "classics"
            | "adventure"
            | "war"
            | "western"
            | "humor"
            | "short-stories"
            | "poetry"
            | "drama"
            | "mythology"
            | "young-adult"
            | "children"
            | "comics"
    )
}

/// Cut off what library catalogues append ("fast (OCoLC)fst01157294", "lcsh", dates).
fn strip_codes(term: &str) -> String {
    let mut t = term.trim();
    let lower = t.to_ascii_lowercase();
    if let Some(at) = lower.find("(ocolc") {
        t = t.get(..at).unwrap_or(t).trim_end();
    }
    let mut t = t.trim_end_matches(['.', ',', ';', ' ']).to_owned();
    for suffix in [" fast", " lcsh", " bisacsh", " sears", " gtlm"] {
        if t.to_ascii_lowercase().ends_with(suffix) {
            t.truncate(t.len() - suffix.len());
            t = t.trim_end_matches(['.', ',', ';', ' ']).to_owned();
        }
    }
    t
}

/// Shelf marks, list names and codes that are not words ("nyt:series_books=2010-01-01").
fn is_code(term: &str) -> bool {
    term.contains('=')
        || term.contains("://")
        || term
            .split_once(':')
            .is_some_and(|(prefix, _)| !prefix.contains(' '))
        || !term.chars().any(char::is_alphabetic)
}

fn tag_text(text: &str) -> Option<String> {
    let t = text.split_whitespace().collect::<Vec<_>>().join(" ");
    (2..=MAX_TAG_CHARS)
        .contains(&t.chars().count())
        .then_some(t)
}

fn push_genres(out: &mut Vec<&'static str>, genres: &[&'static str]) {
    for g in genres {
        if !out.contains(g) {
            out.push(g);
        }
    }
}

fn push_tag(out: &mut Vec<String>, tag: String) {
    let k = key(&tag);
    if !k.is_empty() && !out.iter().any(|t| key(t) == k) {
        out.push(tag);
    }
}

/// One part of a heading (between `--` or `/`).
fn classify_part(part: &str, in_fiction: bool, out: &mut Classified) {
    let whole = key(part);
    if whole.is_empty() || NOISE.contains(&whole.as_str()) {
        return;
    }
    let keep = |g: &[&'static str]| -> Vec<&'static str> {
        g.iter()
            .copied()
            .filter(|g| !in_fiction || fits_fiction(g))
            .collect()
    };
    // In a heading of fiction, "History" means a historical novel.
    let of_fiction = |k: &str| -> Option<Vec<&'static str>> {
        (in_fiction && matches!(k, "history" | "historia")).then(|| vec!["historical-fiction"])
    };
    if let Some(found) = of_fiction(&whole) {
        push_genres(&mut out.genres, &found);
        return;
    }
    let direct = phrase(&whole);
    if !direct.is_empty() {
        push_genres(&mut out.genres, &keep(&direct));
        return;
    }
    // "Fiction, historical, general", "Mystery, Thriller & Suspense".
    let segments: Vec<String> = part.split(',').map(key).filter(|s| !s.is_empty()).collect();
    let mut mapped = false;
    if segments.len() > 1 {
        let fiction = in_fiction || segments.iter().any(|s| s == "fiction" || s == "ficcao");
        for segment in &segments {
            let found = if fiction && matches!(segment.as_str(), "history" | "historia") {
                vec!["historical-fiction"]
            } else {
                phrase(segment)
            };
            if !found.is_empty() {
                mapped = true;
                let found: Vec<_> = found
                    .into_iter()
                    .filter(|g| !fiction || fits_fiction(g))
                    .collect();
                push_genres(&mut out.genres, &found);
            }
        }
        // "Fiction, general" has nothing to keep either.
        mapped |= segments.iter().all(|s| NOISE.contains(&s.as_str())) || fiction;
    }
    if !mapped && let Some(tag) = tag_text(part) {
        push_tag(&mut out.tags, tag);
    }
}

/// Map the raw terms of one source. A term that is not a genre becomes a tag, unless it is a
/// shelf word or a code.
pub fn classify<S: AsRef<str>>(terms: &[S]) -> Classified {
    let mut out = Classified::default();
    for term in terms {
        let term = strip_codes(term.as_ref());
        if term.is_empty() || is_code(&term) {
            continue;
        }
        // BISAC ("Fiction / Fantasy / Epic") and Library of Congress ("Rome -- Fiction").
        let parts: Vec<String> = term
            .replace("--", "/")
            .replace('—', "/")
            .split('/')
            .map(strip_codes)
            .filter(|p| !p.is_empty())
            .collect();
        let has = |word: &str| parts.iter().any(|p| p.split(',').any(|s| key(s) == word));
        if has("juvenile fiction") || has("juvenile literature") {
            push_genres(&mut out.genres, &["children"]);
        }
        let in_fiction = has("fiction")
            || has("juvenile fiction")
            || has("young adult fiction")
            || has("ficcao");
        for part in &parts {
            classify_part(part, in_fiction, &mut out);
        }
    }
    out
}

/// Join the sources of a work: the better source first ([`Source`] order), at most
/// [`MAX_GENRES`] genres and [`MAX_TAGS`] tags.
pub fn merge(sources: &[(Source, Classified)]) -> Classified {
    let mut ordered: Vec<&(Source, Classified)> = sources.iter().collect();
    ordered.sort_by_key(|(source, _)| *source);
    let mut out = Classified::default();
    for (_, found) in ordered {
        push_genres(&mut out.genres, &found.genres);
        for tag in &found.tags {
            push_tag(&mut out.tags, tag.clone());
        }
    }
    out.genres.truncate(MAX_GENRES);
    out.tags.truncate(MAX_TAGS);
    out
}

/// The slugs a filter's `genre` value means: itself when it is a slug, else what the mapping
/// makes of it ("Science Fiction" in an older smart folder).
pub fn slugs_of(value: &str) -> Vec<&'static str> {
    if let Some(slug) = GENRES.iter().find(|g| g.eq_ignore_ascii_case(value.trim())) {
        return vec![slug];
    }
    classify(&[value]).genres
}

#[cfg(test)]
mod tests {
    use super::*;

    fn genres(term: &str) -> Vec<&'static str> {
        classify(&[term]).genres
    }

    fn tags(term: &str) -> Vec<String> {
        classify(&[term]).tags
    }

    #[test]
    fn every_table_genre_is_on_the_list() {
        // A slug read back as a term (a merge, a filter) is itself.
        for slug in GENRES {
            assert!(slugs_of(slug) == [slug], "{slug}");
            let spaced = slug.replace('-', " ");
            assert_eq!(classify(&[slug]).genres, [slug], "{spaced}");
        }
        for (_, g) in EXACT {
            assert!(g.iter().all(|g| is_genre(g)), "{g:?}");
        }
        assert!(SUFFIXES.iter().all(|(_, g)| is_genre(g)));
        let mut sorted = GENRES.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), GENRES.len());
        // The keys are in the form `key` produces, or they would never match.
        for (k, _) in EXACT {
            assert_eq!(&key(k), k, "{k}");
        }
        for k in NOISE {
            assert_eq!(&key(k), k, "{k}");
        }
    }

    /// Subjects, categories and genres as the providers really write them.
    #[test]
    fn provider_terms_map() {
        let cases: &[(&str, &[&str])] = &[
            // Open Library.
            ("Fiction, historical, general", &["historical-fiction"]),
            ("Fiction, fantasy, epic", &["fantasy"]),
            ("Fiction, science fiction, general", &["science-fiction"]),
            ("Fiction, general", &[]),
            ("Fiction", &[]),
            ("Fantasy fiction", &["fantasy"]),
            ("Trojan War -- Fiction", &[]),
            ("Rome -- History -- Fiction", &["historical-fiction"]),
            ("Physicists -- Fiction", &[]),
            ("Juvenile fiction", &["children"]),
            ("Fiction, romance, contemporary", &["romance"]),
            ("Detective and mystery stories", &["mystery"]),
            ("Greek mythology", &["mythology"]),
            ("Arthurian romances", &["romance"]),
            ("Comic books, strips, etc.", &["comics"]),
            ("Science fiction.", &["science-fiction"]),
            // Google Books (BISAC).
            ("Fiction / Fantasy / Epic", &["fantasy"]),
            (
                "Fiction / Science Fiction / Hard Science Fiction",
                &["science-fiction"],
            ),
            ("Fiction / Thrillers / Suspense", &["thriller"]),
            (
                "Biography & Autobiography / Science & Technology",
                &["biography", "science", "technology"],
            ),
            ("Science / Physics / Quantum Theory", &["science"]),
            ("Juvenile Fiction", &["children"]),
            ("Young Adult Fiction / Romance", &["young-adult", "romance"]),
            ("Computers", &["technology"]),
            // Hardcover and Audnexus.
            ("Science Fiction & Fantasy", &["science-fiction", "fantasy"]),
            ("Mystery, Thriller & Suspense", &["mystery", "thriller"]),
            ("Literature & Fiction", &[]),
            ("Classics", &["classics"]),
            ("Young Adult", &["young-adult"]),
            // FB2 codes, as the scanner writes them.
            ("Sf fantasy", &["fantasy"]),
            ("sf_history", &["science-fiction", "historical-fiction"]),
            ("det_police", &["mystery", "crime"]),
            ("Adventure", &["adventure"]),
            // ComicInfo.
            ("Manga", &["comics"]),
            ("Dark Fantasy", &["fantasy"]),
            // Portuguese.
            ("Ficção científica", &["science-fiction"]),
            ("Ficção / Fantasia", &["fantasy"]),
            ("Romance histórico", &["historical-fiction"]),
            ("Romance", &["romance"]),
            ("Literatura infantojuvenil", &[]),
            ("Infantojuvenil", &["children", "young-adult"]),
            ("Poesia", &["poetry"]),
            ("Autoajuda", &["self-help"]),
        ];
        for (term, want) in cases {
            assert_eq!(genres(term), *want, "{term}");
        }
    }

    /// The subjects of the fixture books and of the providers' sample records: what each gives.
    #[test]
    fn the_fixture_and_sample_subjects() {
        let cases: &[(&str, &[&str])] = &[
            // fixtures/library (Project Gutenberg).
            ("Ravens -- Poetry", &["poetry"]),
            ("Fantasy poetry, American", &["fantasy", "poetry"]),
            ("Fantasy fiction", &["fantasy"]),
            ("Children's stories", &["children"]),
            ("Imaginary places -- Juvenile fiction", &["children"]),
            (
                "Alice (Fictitious character from Carroll) -- Juvenile fiction",
                &["children"],
            ),
            ("Science fiction", &["science-fiction"]),
            ("Horror tales", &["horror"]),
            ("Gothic fiction", &["horror"]),
            ("Scientists -- Fiction", &[]),
            ("Monsters -- Fiction", &[]),
            (
                "Frankenstein, Victor (Fictitious character) -- Fiction",
                &[],
            ),
            (
                "Frankenstein's monster (Fictitious character) -- Fiction",
                &[],
            ),
            // server/crates/metadata/tests/data.
            ("Frankenstein (Fictitious character) -- Fiction", &[]),
            ("Geneva (Switzerland) -- Fiction", &[]),
            ("Geneva (Switzerland)", &[]),
            ("Fiction.", &[]),
            ("Fiction", &[]),
            ("Literature & Fiction", &[]),
            ("Classics", &["classics"]),
            ("Children's Audiobooks", &["children"]),
            ("Growing Up & Facts of Life", &[]),
        ];
        for (term, want) in cases {
            assert_eq!(genres(term), *want, "{term}");
        }
        assert_eq!(cases.iter().filter(|(_, g)| !g.is_empty()).count(), 11);
    }

    #[test]
    fn what_is_useful_and_no_genre_is_a_tag() {
        assert_eq!(tags("Trojan War. fast (OCoLC)fst01157294"), ["Trojan War"]);
        assert!(genres("Trojan War. fast (OCoLC)fst01157294").is_empty());
        assert_eq!(tags("Ancient Greece"), ["Ancient Greece"]);
        assert_eq!(tags("Trojan War -- Fiction"), ["Trojan War"]);
        assert_eq!(tags("Rome, Italy"), ["Rome, Italy"]);
        assert_eq!(tags("wizards"), ["wizards"]);
        for shelf in [
            "nyt:combined-print-and-e-book-fiction=2011-02-13",
            "Accessible book",
            "Protected DAISY",
            "Fiction, general",
            "Fiction, historical, general",
            "823/.912",
            "to-read",
        ] {
            assert!(tags(shelf).is_empty(), "{shelf}: {:?}", tags(shelf));
        }
    }

    #[test]
    fn the_better_source_goes_first_and_there_are_limits() {
        let google = classify(&["History", "Science", "Art", "Music"]);
        let hardcover = classify(&["Fantasy", "Trojan War"]);
        let file = classify(&["Poetry", "trojan war"]);
        let merged = merge(&[
            (Source::GoogleBooks, google),
            (Source::File, file),
            (Source::Hardcover, hardcover),
        ]);
        assert_eq!(
            merged.genres,
            ["fantasy", "poetry", "history", "science", "art"]
        );
        assert_eq!(merged.tags, ["Trojan War"]);
        let many: Vec<String> = (0..40).map(|i| format!("Topic {i}")).collect();
        assert_eq!(
            merge(&[(Source::File, classify(&many))]).tags.len(),
            MAX_TAGS
        );
    }

    #[test]
    fn filter_values_from_before_are_understood() {
        assert_eq!(slugs_of("Fantasy"), ["fantasy"]);
        assert_eq!(slugs_of("science-fiction"), ["science-fiction"]);
        assert_eq!(slugs_of("Sci-Fi"), ["science-fiction"]);
        assert!(slugs_of("nonsense").is_empty());
    }
}
