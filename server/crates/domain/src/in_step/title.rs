//! What a chapter's title says: its number, its part, whether it is a prologue, and the words of
//! its name. English and Portuguese.

/// The most words of a name that are compared. Every name of one side is compared with every one of
/// the other, word by word: with titles of a hundred words that took minutes.
const MAX_NAME: usize = 20;

/// A title, read.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Title {
    /// "Chapter 12", "Capítulo XII".
    pub chapter: Option<u32>,
    /// "Chapters 1-3", "Capítulos I a V", "01 … - 02 …": the last chapter in it.
    pub chapter_end: Option<u32>,
    /// A number at the start with no word for it: "12. The Ship", "XII", "07".
    pub bare: Option<u32>,
    /// A bare Roman numeral with no point after it ("I The Old Sea-dog", but also "I Am Born").
    pub tentative: bool,
    /// "Letter 2", "Carta 2".
    pub letter: Option<u32>,
    /// "Part Two", "Book 2", "Parte II", "Livro 2".
    pub part: Option<u32>,
    /// "Chapter 24, Part 2": which piece of the chapter.
    pub piece: Option<u32>,
    pub prologue: bool,
    pub epilogue: bool,
    /// The words that are left, folded.
    pub name: Vec<String>,
}

impl Title {
    /// The chapter's number, said or bare.
    pub fn number(&self) -> Option<u32> {
        self.chapter.or(self.bare)
    }
}

/// A word of a title.
#[derive(Debug, Clone)]
pub(super) struct Word {
    /// Lower case, without accents.
    pub folded: String,
    /// Punctuation follows it (or nothing at all).
    pub stopped: bool,
}

/// `c` in lower case without its accent (the Latin letters English and Portuguese books use).
fn fold_char(c: char) -> char {
    match c.to_lowercase().next().unwrap_or(c) {
        'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        other => other,
    }
}

const CHAPTER: &[&str] = &[
    "chapter",
    "chapters",
    "chap",
    "ch",
    "capitulo",
    "capitulos",
    "cap",
    "caps",
];
const PART: &[&str] = &["part", "parte", "book", "livro", "volume", "vol"];
const LETTER: &[&str] = &["letter", "carta"];

/// The words of a title: runs of letters and digits. An apostrophe stays inside its word.
pub(super) fn words(title: &str) -> Vec<Word> {
    let mut out: Vec<Word> = Vec::new();
    let mut current = String::new();
    let mut after = false;
    for c in title.chars() {
        if c.is_alphanumeric() {
            current.push(fold_char(c));
            after = true;
        } else if (c == '\'' || c == '’') && after {
            // "Queen's"
        } else {
            if !current.is_empty() {
                out.push(Word {
                    folded: std::mem::take(&mut current),
                    stopped: false,
                });
            }
            after = false;
            if !c.is_whitespace()
                && c != '_'
                && let Some(last) = out.last_mut()
            {
                last.stopped = true;
            }
        }
    }
    if !current.is_empty() {
        out.push(Word {
            folded: current,
            stopped: true,
        });
    }
    if let Some(last) = out.last_mut() {
        last.stopped = true;
    }
    // "CHAPTERXXVII" as one word.
    let mut split = Vec::with_capacity(out.len());
    for word in out {
        let glued = ["chapter", "capitulo"].iter().find_map(|marker| {
            let rest = word.folded.strip_prefix(marker)?;
            (digits(rest).or_else(|| roman(rest)).is_some()).then(|| (*marker, rest.to_owned()))
        });
        match glued {
            Some((marker, rest)) => {
                split.push(Word {
                    folded: marker.to_owned(),
                    stopped: false,
                });
                split.push(Word {
                    folded: rest,
                    stopped: word.stopped,
                });
            }
            None => split.push(word),
        }
    }
    split
}

fn digits(word: &str) -> Option<u32> {
    if word.is_empty() || word.len() > 4 || !word.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    // A larger number is a year, not a chapter.
    word.parse().ok().filter(|n| *n <= 999)
}

/// A Roman numeral up to 399, written as it should be.
fn roman(word: &str) -> Option<u32> {
    const STEPS: [(u32, &str); 9] = [
        (100, "c"),
        (90, "xc"),
        (50, "l"),
        (40, "xl"),
        (10, "x"),
        (9, "ix"),
        (5, "v"),
        (4, "iv"),
        (1, "i"),
    ];
    if word.is_empty() || word.len() > 15 {
        return None;
    }
    let mut rest = word;
    let mut value = 0;
    for (step, letters) in STEPS {
        while let Some(after) = rest.strip_prefix(letters) {
            rest = after;
            value += step;
            if value > 399 {
                return None;
            }
        }
    }
    let mut again = String::new();
    let mut left = value;
    for (step, letters) in STEPS {
        while left >= step {
            again.push_str(letters);
            left -= step;
        }
    }
    (rest.is_empty() && again == word).then_some(value)
}

fn unit(word: &str) -> Option<u32> {
    Some(match word {
        "one" | "first" | "um" | "uma" | "primeiro" | "primeira" => 1,
        "two" | "second" | "dois" | "duas" | "segundo" | "segunda" => 2,
        "three" | "third" | "tres" | "terceiro" | "terceira" => 3,
        "four" | "fourth" | "quatro" | "quarto" | "quarta" => 4,
        "five" | "fifth" | "cinco" | "quinto" | "quinta" => 5,
        "six" | "sixth" | "seis" | "sexto" | "sexta" => 6,
        "seven" | "seventh" | "sete" | "setimo" | "setima" => 7,
        "eight" | "eighth" | "oito" | "oitavo" | "oitava" => 8,
        "nine" | "ninth" | "nove" | "nono" | "nona" => 9,
        _ => return None,
    })
}

fn teen(word: &str) -> Option<u32> {
    Some(match word {
        "ten" | "tenth" | "dez" | "decimo" | "decima" => 10,
        "eleven" | "eleventh" | "onze" => 11,
        "twelve" | "twelfth" | "doze" => 12,
        "thirteen" | "thirteenth" | "treze" => 13,
        "fourteen" | "fourteenth" | "quatorze" | "catorze" => 14,
        "fifteen" | "fifteenth" | "quinze" => 15,
        "sixteen" | "sixteenth" | "dezesseis" | "dezasseis" => 16,
        "seventeen" | "seventeenth" | "dezessete" | "dezassete" => 17,
        "eighteen" | "eighteenth" | "dezoito" => 18,
        "nineteen" | "nineteenth" | "dezenove" | "dezanove" => 19,
        _ => return None,
    })
}

fn ten(word: &str) -> Option<u32> {
    Some(match word {
        "twenty" | "twentieth" | "vinte" | "vigesimo" => 20,
        "thirty" | "thirtieth" | "trinta" | "trigesimo" => 30,
        "forty" | "fortieth" | "quarenta" => 40,
        "fifty" | "fiftieth" | "cinquenta" | "cinquoenta" => 50,
        "sixty" | "sixtieth" | "sessenta" => 60,
        "seventy" | "seventieth" | "setenta" => 70,
        "eighty" | "eightieth" | "oitenta" => 80,
        "ninety" | "ninetieth" | "noventa" => 90,
        _ => return None,
    })
}

fn word_at(words: &[Word], at: usize) -> &str {
    words.get(at).map_or("", |w| w.folded.as_str())
}

/// A number written in words ("one hundred and thirty five", "cento e trinta e cinco") from `at`:
/// its value and how many words it took.
fn spelled(words: &[Word], at: usize) -> Option<(u32, usize)> {
    let and = |i: usize| matches!(word_at(words, i), "and" | "e");
    let mut i = at;
    let mut value = 0;
    // The hundreds.
    let hundreds = match word_at(words, i) {
        "cem" | "cento" => Some((1, 1)),
        "duzentos" => Some((2, 1)),
        "trezentos" => Some((3, 1)),
        "hundred" => Some((1, 1)),
        w => unit(w)
            .filter(|_| word_at(words, i + 1) == "hundred")
            .map(|n| (n, 2)),
    };
    if let Some((n, took)) = hundreds {
        value = n * 100;
        i += took;
        if and(i) && spelled_below_hundred(words, i + 1).is_some() {
            i += 1;
        }
    }
    if let Some((n, took)) = spelled_below_hundred(words, i) {
        value += n;
        i += took;
    }
    (i > at).then_some((value, i - at))
}

fn spelled_below_hundred(words: &[Word], at: usize) -> Option<(u32, usize)> {
    let word = word_at(words, at);
    // "décimo segundo".
    if matches!(word, "decimo" | "decima")
        && let Some(n) = unit(word_at(words, at + 1))
    {
        return Some((10 + n, 2));
    }
    if let Some(n) = teen(word).or_else(|| unit(word)) {
        return Some((n, 1));
    }
    let tens = ten(word)?;
    let next = word_at(words, at + 1);
    if let Some(n) = unit(next) {
        return Some((tens + n, 2));
    }
    if matches!(next, "and" | "e")
        && let Some(n) = unit(word_at(words, at + 2))
    {
        return Some((tens + n, 3));
    }
    Some((tens, 1))
}

/// A number from `at`, in digits, Roman numerals or words, and how many words it took.
fn number(words: &[Word], at: usize) -> Option<(u32, usize)> {
    let word = word_at(words, at);
    digits(word)
        .or_else(|| roman(word))
        .map(|n| (n, 1))
        .or_else(|| spelled(words, at))
}

/// Read one title.
#[cfg(test)]
pub(super) fn read(title: &str) -> Title {
    read_words(&words(title))
}

pub(super) fn read_words(words: &[Word]) -> Title {
    let mut t = Title::default();
    let mut used = vec![false; words.len()];
    let mut i = 0;
    while i < words.len() {
        let word = words[i].folded.as_str();
        let chapter = CHAPTER.contains(&word);
        let part = PART.contains(&word);
        let letter = LETTER.contains(&word);
        if chapter || part || letter {
            let from = if word_at(words, i + 1) == "the" {
                i + 2
            } else {
                i + 1
            };
            // "Part One", else "First Part", "Primeira Parte".
            let found = number(words, from)
                .map(|(n, took)| (n, from + took))
                .or_else(|| {
                    let before = i.checked_sub(1)?;
                    (!used[before])
                        .then(|| {
                            unit(&words[before].folded).or_else(|| teen(&words[before].folded))
                        })
                        .flatten()
                        .map(|n| {
                            used[before] = true;
                            (n, i + 1)
                        })
                });
            if let Some((n, mut end)) = found {
                if chapter && t.chapter.is_none() {
                    t.chapter = Some(n);
                    // "Chapters 1-3", "Capítulos I a V", "Chapter 1 and 2".
                    let from = if matches!(word_at(words, end), "a" | "to" | "and" | "e") {
                        end + 1
                    } else {
                        end
                    };
                    if let Some((last, took)) = number(words, from)
                        && last > n
                        && last <= n + 20
                    {
                        t.chapter_end = Some(last);
                        end = from + took;
                    }
                } else if letter {
                    t.letter = Some(n);
                } else if part {
                    if t.chapter.is_some() {
                        t.piece = Some(n);
                    } else {
                        t.part = Some(n);
                    }
                }
                used[i..end].fill(true);
                i = end;
                continue;
            }
        }
        match word {
            "prologue" | "prologo" => t.prologue = true,
            "epilogue" | "epilogo" => t.epilogue = true,
            _ => {
                i += 1;
                continue;
            }
        }
        used[i] = true;
        i += 1;
    }
    if t.chapter.is_none() && t.letter.is_none() && !words.is_empty() && !used[0] {
        bare(words, &mut t, &mut used);
    }
    // "Part 2" after the chapter's number was read as the book's part: it is a piece.
    if t.chapter.is_some() && t.part.is_some() && t.piece.is_none() {
        let first = words
            .iter()
            .position(|w| CHAPTER.contains(&w.folded.as_str()));
        let last = words
            .iter()
            .rposition(|w| PART.contains(&w.folded.as_str()));
        if first < last {
            t.piece = t.part.take();
        }
    }
    const SMALL: &[&str] = &[
        "the", "a", "an", "of", "and", "in", "to", "o", "os", "as", "de", "do", "da", "e", "um",
        "uma",
    ];
    // What a marker stands before is not the name of anything: after "CHAPTER II" a caption may
    // stand before it.
    let from = match t.chapter {
        Some(_) => words
            .iter()
            .position(|w| CHAPTER.contains(&w.folded.as_str()))
            .unwrap_or(0),
        None => 0,
    };
    t.name = words
        .iter()
        .zip(&used)
        .skip(from)
        .filter(|(w, used)| !**used && !SMALL.contains(&w.folded.as_str()))
        .take(MAX_NAME)
        .map(|(w, _)| w.folded.clone())
        .collect();
    t
}

/// A number at the start with no word before it.
fn bare(words: &[Word], t: &mut Title, used: &mut [bool]) {
    let first = &words[0];
    let (n, took, tentative) = if let Some(n) = digits(&first.folded) {
        (n, 1, false)
    } else if let Some(n) = roman(&first.folded) {
        (n, 1, !first.stopped)
    } else {
        // Words only when they are the whole title: "Twelve", not "One Day".
        match spelled(words, 0) {
            Some((n, took)) if took == words.len() => (n, took, false),
            _ => return,
        }
    };
    t.bare = Some(n);
    t.tentative = tentative;
    used[..took].fill(true);
    // "01 At the Inn - 02 Black Dog": two chapters in one.
    let next = (took + 1..words.len())
        .find(|i| words[i - 1].stopped && digits(&words[*i].folded) == Some(n + 1));
    if let Some(next) = next {
        t.chapter_end = Some(n + 1);
        t.chapter = Some(n);
        used[next] = true;
    }
}

/// The titles of one list, read together: words every title starts or ends with (the book's name
/// in file names) are left out, and a lone "I …" is no number unless the list also counts on.
pub(super) fn read_all(titles: &[&str]) -> Vec<Title> {
    let mut lists: Vec<Vec<Word>> = titles.iter().map(|t| words(t)).collect();
    if lists.len() >= 5 {
        let kept = |w: &Word| {
            let f = w.folded.as_str();
            CHAPTER.contains(&f)
                || PART.contains(&f)
                || LETTER.contains(&f)
                || digits(f).is_some()
                || roman(f).is_some()
        };
        let common = |lists: &[Vec<Word>], at: fn(&[Word]) -> Option<&Word>| {
            let word = lists.first().and_then(|l| at(l))?;
            (!kept(word)
                && lists
                    .iter()
                    .all(|l| l.len() > 1 && at(l).is_some_and(|w| w.folded == word.folded)))
            .then_some(())
        };
        while common(&lists, |l| l.first()).is_some() {
            lists.iter_mut().for_each(|l| {
                l.remove(0);
            });
        }
        while common(&lists, |l| l.last()).is_some() {
            lists.iter_mut().for_each(|l| {
                l.pop();
            });
        }
    }
    let mut read: Vec<Title> = lists.iter().map(|l| read_words(l)).collect();
    if !read.iter().any(|t| t.bare == Some(2)) {
        for t in &mut read {
            if t.tentative {
                t.bare = None;
            }
        }
    }
    read
}

/// A title as it is shown: from "Chapter" on when a picture's caption stands before it.
pub(super) fn shown(title: &str) -> String {
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    let lower: String = title.chars().map(fold_char).collect();
    let chars: Vec<char> = title.chars().collect();
    let cut = ["chapter", "capitulo"]
        .iter()
        .filter_map(|m| lower.find(m))
        .map(|byte| lower[..byte].chars().count())
        .min()
        .filter(|at| *at > 20)
        .unwrap_or(0);
    chars.iter().skip(cut).take(120).collect()
}
