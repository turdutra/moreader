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
    /// Comics only (ADR 0029): it never adds to genres or tags the file has.
    Anilist,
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
            Self::Anilist => "anilist",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        [
            Self::Hardcover,
            Self::Audnexus,
            Self::File,
            Self::OpenLibrary,
            Self::GoogleBooks,
            Self::Anilist,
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
    ("apocalyptic fiction", &["dystopian"]),
    ("psychological", &["literary-fiction"]),
    ("novela psicologica", &["literary-fiction"]),
    ("novela policiaca", &["mystery", "crime"]),
    ("novela de misterio", &["mystery"]),
    ("novela historica", &["historical-fiction"]),
    ("ethics", &["philosophy"]),
    ("stoicism", &["philosophy"]),
    ("stoics", &["philosophy"]),
    ("cosmology", &["science"]),
    ("quantum theory", &["science"]),
    ("bandes dessinees", &["comics"]),
    ("superhero graphic novels", &["comics"]),
    ("mangas", &["comics"]),
    ("brazilian fiction", &["literary-fiction"]),
    ("portuguese fiction", &["literary-fiction"]),
    ("brazilian literature", &["literary-fiction"]),
    ("portuguese literature", &["literary-fiction"]),
    ("ficcao brasileira", &["literary-fiction"]),
    ("ficcao portuguesa", &["literary-fiction"]),
    ("literatura brasileira", &["literary-fiction"]),
    ("literatura portuguesa", &["literary-fiction"]),
    ("romance brasileiro", &["literary-fiction"]),
    ("romance portugues", &["literary-fiction"]),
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
    ("young adult works", &["young-adult"]),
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
    (" philosophy", "philosophy"),
    (" psychology", "psychology"),
];

/// Words that say nothing: dropped, neither genre nor tag.
const NOISE: &[&str] = &[
    "romance literature",
    "ficcion",
    "novela",
    "roman",
    "illustrations",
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

/// Genres that only a work of fiction has. A source that says nonfiction loses them.
const OF_FICTION: [&str; 12] = [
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
    "adventure",
    "western",
];

/// Genres that only a work of nonfiction has. A source that says fiction loses them.
const OF_NONFICTION: [&str; 22] = [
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

/// Genres that say little about a book: they rank behind the others.
const BROAD: [&str; 9] = [
    "literary-fiction",
    "classics",
    "adventure",
    "young-adult",
    "children",
    "drama",
    "humor",
    "war",
    "short-stories",
];

/// The most genres taken from a long list of subjects.
const MAX_FROM_SUBJECTS: usize = 3;
/// A list this long has odd subjects in it: a genre needs more than one of them.
const LONG_LIST: usize = 10;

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

/// The prefixes of list names and shelf marks ("nyt:...", "series:...").
const CODE_PREFIXES: [&str; 12] = [
    "nyt",
    "award",
    "collectionid",
    "series",
    "serie",
    "franchise",
    "universe",
    "intended public",
    "place",
    "person",
    "time",
    "open_syllabus",
];

/// A Library of Congress call number ("Qa76.889 .n54 2000") or a numbered code.
fn is_call_number(term: &str) -> bool {
    let mut words = term.split_whitespace();
    let Some(first) = words.next() else {
        return false;
    };
    let letters = first.chars().take_while(char::is_ascii_alphabetic).count();
    if !(1..=3).contains(&letters) {
        return false;
    }
    let rest = first.get(letters..).unwrap_or_default();
    if rest.is_empty() {
        return words
            .next()
            .is_some_and(|w| w.starts_with(|c: char| c.is_ascii_digit()));
    }
    rest.starts_with(|c: char| c.is_ascii_digit())
}

/// Shelf marks, list names and codes that are not words.
fn is_code(term: &str) -> bool {
    term.contains('=')
        || term.contains("://")
        || term.split_once(':').is_some_and(|(prefix, _)| {
            CODE_PREFIXES.contains(&prefix.trim().to_ascii_lowercase().as_str())
        })
        || !term.chars().any(char::is_alphabetic)
        || is_call_number(term)
}

/// Words that say nothing, by table or by pattern (`folded` is in the form of [`key`]).
fn is_noise(folded: &str) -> bool {
    NOISE.contains(&folded)
        || [
            "translations into ",
            "translations from ",
            "new list ",
            "reading level",
        ]
        .iter()
        .any(|p| folded.starts_with(p))
        || [
            " language",
            " language edition",
            " language materials",
            " language books",
        ]
        .iter()
        .any(|p| folded.ends_with(p))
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

/// What a term is cut into: BISAC ("Fiction / Fantasy / Epic", "COMPUTERS/History/") and Library
/// of Congress ("Rome -- Fiction"). Other slashes belong to the words ("Fate/stay night").
fn parts(term: &str) -> Vec<String> {
    let mut text = term
        .replace("--", "\n")
        .replace('—', "\n")
        .replace(" / ", "\n");
    if text
        .split_once('/')
        .is_some_and(|(head, _)| head.len() > 3 && !head.chars().any(char::is_lowercase))
    {
        text = text.replace('/', "\n");
    }
    text.split('\n')
        .map(strip_codes)
        .filter(|p| !p.is_empty())
        .collect()
}

/// One term of a source, cleaned: its parts and their comma segments, folded.
struct Term {
    parts: Vec<(String, String, Vec<String>)>,
}

impl Term {
    fn new(raw: &str) -> Option<Self> {
        let mut term = strip_codes(raw);
        // Some lists write "genre:adventure", "form:manga".
        for prefix in ["genre:", "form:"] {
            if let Some(rest) = term.strip_prefix(prefix) {
                term = rest.to_owned();
            }
        }
        if term.is_empty() || is_code(&term) {
            return None;
        }
        let parts = parts(&term)
            .into_iter()
            .filter(|p| !is_call_number(p))
            .map(|part| {
                let whole = key(&part);
                let segments = part.split(',').map(key).filter(|s| !s.is_empty()).collect();
                (part, whole, segments)
            })
            .collect();
        Some(Self { parts })
    }

    fn phrases(&self) -> impl Iterator<Item = &String> {
        self.parts
            .iter()
            .flat_map(|(_, whole, segments)| std::iter::once(whole).chain(segments))
    }

    fn says_nonfiction(&self) -> bool {
        self.phrases().any(|p| {
            let p = format!(" {p} ");
            [
                " nonfiction ",
                " non fiction ",
                " nao ficcao ",
                " no ficcion ",
                " biography ",
                " autobiography ",
                " biografia ",
                " diaries ",
            ]
            .iter()
            .any(|w| p.contains(w))
        })
    }

    fn says_fiction(&self) -> bool {
        self.phrases().any(|p| {
            let p = format!(" {p} ")
                .replace(" non fiction ", " ")
                .replace(" nao ficcao ", " ")
                .replace(" no ficcion ", " ")
                // Also the heading of comics about anything.
                .replace(" graphic novels ", " ");
            [
                " fiction ",
                " ficcao ",
                " ficcion ",
                " stories ",
                " novels ",
            ]
            .iter()
            .any(|w| p.contains(w))
        })
    }

    fn says_portuguese(&self) -> bool {
        self.phrases().any(|p| {
            [
                "brasileir",
                "brazilian fiction",
                "brazilian literature",
                "portugu",
                "ficcao",
            ]
            .iter()
            .any(|w| p.contains(w))
        })
    }
}

/// What is known about a book while its terms are mapped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Context {
    /// The book's language is Portuguese.
    pub portuguese: bool,
    /// It is a comic, or nothing says it is not: only then can it have `comics`.
    pub comic: bool,
}

impl Default for Context {
    fn default() -> Self {
        Self {
            portuguese: false,
            comic: true,
        }
    }
}

/// The genres of one part of a term, and its tag if it is none.
fn map_part(
    (part, whole, segments): &(String, String, Vec<String>),
    fiction: bool,
    heading_of_fiction: bool,
    portuguese: bool,
) -> (Vec<&'static str>, Option<String>) {
    let mut found = Vec::new();
    if whole.is_empty() || is_noise(whole) {
        return (found, None);
    }
    let thriller = whole.contains("thriller");
    // `None`: not a genre at all; `Some([])`: a known phrase that says nothing here.
    let map = |p: &str| -> Option<Vec<&'static str>> {
        // "Rome -- History -- Fiction" is a historical novel; a lone "History" is not.
        if fiction && matches!(p, "history" | "historia") {
            return Some(if heading_of_fiction {
                vec!["historical-fiction"]
            } else {
                Vec::new()
            });
        }
        // In Portuguese "romance" is a novel.
        if portuguese && matches!(p, "romance" | "romance fiction") {
            return Some(Vec::new());
        }
        if matches!(p, "historical" | "psychological") && !fiction {
            return Some(Vec::new());
        }
        if p == "psychological" && thriller {
            return Some(Vec::new());
        }
        let found = phrase(p);
        (!found.is_empty()).then_some(found)
    };
    if let Some(genres) = map(whole) {
        push_genres(&mut found, &genres);
        return (found, None);
    }
    // "Fiction, historical, general", "Mystery, Thriller & Suspense".
    let mut mapped = false;
    if segments.len() > 1 {
        for segment in segments {
            if let Some(genres) = map(segment) {
                mapped = true;
                push_genres(&mut found, &genres);
            }
        }
        // "Fiction, general" and "Fiction, women" have nothing to keep either.
        mapped |= segments.iter().all(|s| is_noise(s))
            || segments.iter().any(|s| s == "fiction" || s == "ficcao");
    }
    let tag = (!mapped).then(|| tag_text(part)).flatten();
    (found, tag)
}

/// Map the raw terms of one source. A term that is not a genre becomes a tag, unless it is a
/// shelf word or a code. Rather no genre than a wrong one: a source that says fiction loses its
/// nonfiction genres and the other way round, and Open Library's long subject lists are ranked
/// by how many subjects say a genre.
pub fn classify_source<S: AsRef<str>>(source: Source, terms: &[S], context: Context) -> Classified {
    let terms: Vec<Term> = terms.iter().filter_map(|t| Term::new(t.as_ref())).collect();
    let portuguese = context.portuguese || terms.iter().any(Term::says_portuguese);
    let said_fiction = terms.iter().filter(|t| t.says_fiction()).count();
    let said_nonfiction = terms.iter().filter(|t| t.says_nonfiction()).count();
    let true_crime = terms
        .iter()
        .any(|t| t.phrases().any(|p| p == "true crime" || p == "crime real"));
    // With both, the true crime label wins, else the majority.
    let fiction = said_fiction > 0 && !true_crime && said_fiction >= said_nonfiction;
    let nonfiction = !fiction && (said_nonfiction > 0 || true_crime);

    let mut tags = Vec::new();
    // Genre and how many different terms say it, in the order first said.
    let mut support: Vec<(&'static str, usize)> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for term in &terms {
        let name = term
            .parts
            .iter()
            .map(|p| p.1.as_str())
            .collect::<Vec<_>>()
            .join("/");
        if seen.contains(&name) {
            continue;
        }
        seen.push(name);
        let mut genres = Vec::new();
        if term
            .phrases()
            .any(|p| p == "juvenile fiction" || p == "juvenile literature")
        {
            genres.push("children");
        }
        for part in &term.parts {
            let (found, tag) = map_part(part, fiction, term.says_fiction(), portuguese);
            push_genres(&mut genres, &found);
            if let Some(tag) = tag {
                push_tag(&mut tags, tag);
            }
        }
        for genre in genres {
            match support.iter_mut().find(|(g, _)| *g == genre) {
                Some((_, n)) => *n += 1,
                None => support.push((genre, 1)),
            }
        }
    }
    support.retain(|(g, _)| {
        !(fiction && OF_NONFICTION.contains(g))
            && !(nonfiction && OF_FICTION.contains(g))
            && !(true_crime && matches!(*g, "humor" | "romance" | "mystery"))
            && (context.comic || *g != "comics")
    });
    if source == Source::OpenLibrary {
        rank(&mut support, seen.len(), nonfiction);
    }
    Classified {
        genres: support.into_iter().map(|(g, _)| g).collect(),
        tags,
    }
}

/// Rank the genres of a list of subjects and keep the best.
fn rank(support: &mut Vec<(&'static str, usize)>, subjects: usize, nonfiction: bool) {
    // A dystopia is not a fantasy, and a book for young adults is not one for children.
    let has = |support: &[(&str, usize)], genre: &str, least: usize| {
        support.iter().any(|(g, n)| *g == genre && *n >= least)
    };
    if has(support, "dystopian", 1) {
        support.retain(|(g, _)| *g != "fantasy");
    }
    if has(support, "young-adult", 2) {
        support.retain(|(g, _)| *g != "children");
    }
    // "Drama" on a list is mostly an adaptation, and poetry is not a novel.
    let count = |support: &[(&str, usize)], genre: &str| {
        support
            .iter()
            .find(|(g, _)| *g == genre)
            .map_or(0, |(_, n)| *n)
    };
    let most = support.iter().map(|(_, n)| *n).max().unwrap_or(0);
    if count(support, "drama") < most {
        support.retain(|(g, _)| *g != "drama");
    }
    if count(support, "poetry") >= count(support, "literary-fiction").max(1) {
        support.retain(|(g, _)| *g != "literary-fiction");
    }
    // A life or a history "for juvenile readers" is not thereby a children's book.
    if nonfiction && (count(support, "biography") > 0 || count(support, "history") > 0) {
        support.retain(|(g, _)| *g != "children");
    }
    if subjects >= LONG_LIST {
        let most = support.iter().map(|(_, n)| *n).max().unwrap_or(0);
        let least = most.div_ceil(3).max(2);
        // These two are never said of a book by accident.
        support.retain(|(g, n)| *n >= least || matches!(*g, "dystopian" | "true-crime"));
    }
    let weight = |(g, n): &(&str, usize)| {
        if BROAD.contains(g) {
            *n
        } else if matches!(*g, "dystopian" | "comics") {
            n * 4
        } else {
            n * 2
        }
    };
    // Stable: ties stay in the order the source said them, specific genres first.
    support.sort_by_key(|s| (std::cmp::Reverse(weight(s)), BROAD.contains(&s.0)));
    support.truncate(MAX_FROM_SUBJECTS);
}

/// [`classify_source`] for the words of a file, or of a filter.
pub fn classify<S: AsRef<str>>(terms: &[S]) -> Classified {
    classify_source(Source::File, terms, Context::default())
}

/// Join the sources of a work: the better source first ([`Source`] order), at most
/// [`MAX_GENRES`] genres and [`MAX_TAGS`] tags.
pub fn merge(sources: &[(Source, Classified)]) -> Classified {
    let mut ordered: Vec<&(Source, Classified)> = sources.iter().collect();
    ordered.sort_by_key(|(source, _)| *source);
    let file = |part: fn(&Classified) -> bool| {
        sources
            .iter()
            .any(|(source, found)| *source == Source::File && part(found))
    };
    let (file_genres, file_tags) = (file(|f| !f.genres.is_empty()), file(|f| !f.tags.is_empty()));
    let mut out = Classified::default();
    for (source, found) in ordered {
        let anilist = *source == Source::Anilist;
        if !(anilist && file_genres) {
            push_genres(&mut out.genres, &found.genres);
        }
        if anilist && file_tags {
            continue;
        }
        for tag in &found.tags {
            push_tag(&mut out.tags, tag.clone());
        }
    }
    out.genres.truncate(MAX_GENRES);
    out.tags.truncate(MAX_TAGS);
    out
}

/// Raised when the code of the mapping changes; the tables are part of [`rules_version`] anyway.
const RULES_REVISION: u32 = 3;

/// A number that changes with the tables or the rules, so that stored genres are computed again.
pub fn rules_version() -> i64 {
    let mut text = format!("{RULES_REVISION}{GENRES:?}{EXACT:?}{SUFFIXES:?}{NOISE:?}");
    text.push_str(&format!("{OF_FICTION:?}{OF_NONFICTION:?}{BROAD:?}"));
    // FNV-1a: the same on every build.
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    i64::from_ne_bytes(hash.to_ne_bytes())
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

#[cfg(test)]
mod anilist_tests {
    use super::*;

    #[test]
    fn anilist_never_adds_to_what_the_file_has() {
        let of =
            |source, terms: &[&str]| (source, classify_source(source, terms, Context::default()));
        let anilist = of(
            Source::Anilist,
            &["Sci-Fi", "Comedy", "Time Travel Paradox"],
        );
        let alone = merge(std::slice::from_ref(&anilist));
        assert_eq!(alone.genres, ["science-fiction", "humor"]);
        assert_eq!(alone.tags, ["Time Travel Paradox"]);
        let with_genre = merge(&[of(Source::File, &["Horror"]), anilist.clone()]);
        assert_eq!(with_genre.genres, ["horror"]);
        assert_eq!(with_genre.tags, ["Time Travel Paradox"]);
        let with_tag = merge(&[of(Source::File, &["My shelf of robots"]), anilist]);
        assert_eq!(with_tag.genres, ["science-fiction", "humor"]);
        assert_eq!(with_tag.tags, ["My shelf of robots"]);
    }
}
