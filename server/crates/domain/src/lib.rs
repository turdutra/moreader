//! Domain types and rules for moreader. No IO in this crate (see AGENTS.md).

pub mod age;
pub mod author;
pub mod chapters;
pub mod completeness;
pub mod duplicate;
pub mod font;
pub mod genre;
pub mod import;
pub mod in_step;
pub mod link;
pub mod manga;
pub mod repeated;
mod sentences;
pub mod similar;
pub mod words;
pub mod xpointer;

use std::fmt;

use unicode_normalization::UnicodeNormalization;

/// Error for a string that does not name a variant of one of the enums below.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseEnumError {
    pub type_name: &'static str,
    pub value: String,
}

impl fmt::Display for ParseEnumError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unknown {}: {:?}", self.type_name, self.value)
    }
}

impl std::error::Error for ParseEnumError {}

/// Defines an enum with a stable lowercase string form (what the database stores and the API
/// shows): `as_str`, `Display`, `FromStr` and `TryFrom<String>`.
macro_rules! string_enum {
    ($(#[$meta:meta])* $name:ident { $($(#[$vmeta:meta])* $variant:ident => $text:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum $name {
            $($(#[$vmeta])* $variant),+
        }

        impl $name {
            /// The stable string form, e.g. what is stored in the database.
            pub fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $text),+
                }
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(self.as_str())
            }
        }

        impl std::str::FromStr for $name {
            type Err = ParseEnumError;

            fn from_str(s: &str) -> Result<Self, Self::Err> {
                match s {
                    $($text => Ok(Self::$variant),)+
                    _ => Err(ParseEnumError {
                        type_name: stringify!($name),
                        value: s.to_owned(),
                    }),
                }
            }
        }

        impl TryFrom<String> for $name {
            type Error = ParseEnumError;

            fn try_from(s: String) -> Result<Self, Self::Error> {
                s.parse()
            }
        }
    };
}

string_enum! {
    /// The kind of file a library item is made of (`items.kind`).
    MediaKind {
        Epub => "epub",
        Pdf => "pdf",
        Audio => "audio",
        /// A comic or manga: a `.cbz`/`.cbr`/`.cb7`/`.cbt` archive (or the zip/rar/7z/tar it
        /// really is) or a folder of images; pages are served by the server (ADR 0012).
        Comic => "comic",
        /// `.mobi`, `.azw`, `.azw3`, `.kf8` (DRM-free only).
        Mobi => "mobi",
        /// `.fb2` or `.fb2.zip` (FictionBook).
        Fb2 => "fb2",
    }
}

/// An item is a book in one format; the name used by the data model (PLAN.md, ADR 0006).
pub type ItemKind = MediaKind;

impl MediaKind {
    /// Guess the kind from a file extension (without the dot, any case).
    /// Returns `None` for files the scanner ignores.
    ///
    /// `zip` and `rar` count as comics (a zip of images is a comic; one that is not is reported
    /// by the scanner and left out). `fb2.zip` has two extensions: use [`Self::from_file_name`].
    pub fn from_extension(ext: &str) -> Option<Self> {
        match ext.to_ascii_lowercase().as_str() {
            "epub" => Some(Self::Epub),
            "pdf" => Some(Self::Pdf),
            "m4b" | "m4a" | "mp3" | "flac" | "ogg" | "opus" => Some(Self::Audio),
            "cbz" | "zip" | "cbr" | "rar" | "cb7" | "7z" | "cbt" | "tar" => Some(Self::Comic),
            "mobi" | "azw" | "azw3" | "kf8" => Some(Self::Mobi),
            "fb2" => Some(Self::Fb2),
            _ => None,
        }
    }

    /// Guess the kind from a file name. Like [`Self::from_extension`], plus the double extension
    /// `.fb2.zip` (a zipped FictionBook, not a comic).
    pub fn from_file_name(name: &str) -> Option<Self> {
        let lower = name.to_ascii_lowercase();
        if lower.ends_with(".fb2.zip") {
            return Some(Self::Fb2);
        }
        Self::from_extension(lower.rsplit_once('.')?.1)
    }
}

string_enum! {
    /// The direction a comic is read in (`works.reading_direction`).
    ReadingDirection {
        /// Left to right (western comics).
        Ltr => "ltr",
        /// Right to left (manga): the first page is on the right.
        Rtl => "rtl",
        /// One long vertical scroll (webtoons).
        Webtoon => "webtoon",
    }
}

string_enum! {
    /// What a user may do. Admins manage users and the library; users read and listen.
    UserRole {
        Admin => "admin",
        User => "user",
    }
}

string_enum! {
    /// How a person is credited on a work (`work_authors.role`).
    ContributorRole {
        Author => "author",
        Narrator => "narrator",
        Translator => "translator",
    }
}

string_enum! {
    /// What a library folder mostly holds (`libraries.kind_hint`). Only a hint for the scanner;
    /// what a file is comes from its content (ADR 0004).
    LibraryKind {
        Ebooks => "ebooks",
        Audiobooks => "audiobooks",
        Mixed => "mixed",
        Comics => "comics",
    }
}

string_enum! {
    /// Where a user is with a work (`reads.status`). `Want` is the want-to-read list.
    ReadStatus {
        Want => "want",
        Reading => "reading",
        Finished => "finished",
        Abandoned => "abandoned",
    }
}

string_enum! {
    /// What a read was done with (`reads.format_hint`).
    ReadFormat {
        Ebook => "ebook",
        Audiobook => "audiobook",
    }
}

/// The key under which names of people and series are compared (`authors.name_key`,
/// `series.name_key`): Unicode-lowercased, NFC-normalised, whitespace collapsed and trimmed.
///
/// So `"Ursula  K. Le Guin"`, `"URSULA K. LE GUIN"` and a decomposed `"Zoe\u{301}"` / precomposed
/// `"Zoé"` pair each give one key. It does not fold accents (`"Zoe"` and `"Zoé"` stay different)
/// and it does not reorder (`"Le Guin, Ursula"` stays different): that is author
/// disambiguation, which comes later (phase 3).
pub fn normalize_name(name: &str) -> String {
    // Lowercasing can change the composition of a string, so normalise again afterwards.
    let lowered: String = name.nfc().collect::<String>().to_lowercase();
    lowered
        .nfc()
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// `Poe, Edgar Allan` becomes `Edgar Allan Poe`. Anything else is returned trimmed.
pub fn normalise_person(name: &str) -> String {
    let name =
        collapse_spaces(name.trim_matches(|c: char| c == '-' || c == ',' || c.is_whitespace()));
    let parts: Vec<&str> = name.split(',').map(str::trim).collect();
    if parts.len() == 2
        && !parts[0].is_empty()
        && !parts[1].is_empty()
        && word_count(parts[0]) <= 2
        && word_count(parts[1]) <= 3
        && !has_digit(&name)
        && !is_suffix(parts[1])
    {
        format!("{} {}", parts[1], parts[0])
    } else {
        name
    }
}

fn is_suffix(s: &str) -> bool {
    matches!(
        s.to_lowercase().trim_end_matches('.'),
        "jr" | "sr" | "ii" | "iii" | "phd" | "md"
    )
}

/// Spaces collapsed to one, none at the ends.
fn collapse_spaces(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn word_count(s: &str) -> usize {
    s.split_whitespace().count()
}

fn has_digit(s: &str) -> bool {
    s.chars().any(|c| c.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extensions_are_recognised_case_insensitively() {
        assert_eq!(MediaKind::from_extension("EPUB"), Some(MediaKind::Epub));
        assert_eq!(MediaKind::from_extension("pdf"), Some(MediaKind::Pdf));
        assert_eq!(MediaKind::from_extension("M4B"), Some(MediaKind::Audio));
        assert_eq!(MediaKind::from_extension("mp3"), Some(MediaKind::Audio));
        for ext in ["cbz", "CBR", "cb7", "cbt", "zip", "rar", "7z", "tar"] {
            assert_eq!(
                MediaKind::from_extension(ext),
                Some(MediaKind::Comic),
                "{ext}"
            );
        }
        for ext in ["mobi", "AZW", "azw3", "kf8"] {
            assert_eq!(
                MediaKind::from_extension(ext),
                Some(MediaKind::Mobi),
                "{ext}"
            );
        }
        assert_eq!(MediaKind::from_extension("fb2"), Some(MediaKind::Fb2));
    }

    #[test]
    fn a_zipped_fictionbook_is_not_a_comic() {
        assert_eq!(
            MediaKind::from_file_name("Book.fb2.zip"),
            Some(MediaKind::Fb2)
        );
        assert_eq!(
            MediaKind::from_file_name("BOOK.FB2.ZIP"),
            Some(MediaKind::Fb2)
        );
        assert_eq!(
            MediaKind::from_file_name("Book.zip"),
            Some(MediaKind::Comic)
        );
        assert_eq!(
            MediaKind::from_file_name("Book.cbz"),
            Some(MediaKind::Comic)
        );
        assert_eq!(MediaKind::from_file_name("noextension"), None);
        assert_eq!(MediaKind::from_file_name("x.txt"), None);
    }

    #[test]
    fn unknown_extensions_are_ignored() {
        assert_eq!(MediaKind::from_extension("jpg"), None);
        assert_eq!(MediaKind::from_extension("opf"), None);
        assert_eq!(MediaKind::from_extension(""), None);
    }

    #[test]
    fn enums_round_trip_through_their_string_form() {
        for kind in [
            MediaKind::Epub,
            MediaKind::Pdf,
            MediaKind::Audio,
            MediaKind::Comic,
            MediaKind::Mobi,
            MediaKind::Fb2,
        ] {
            assert_eq!(kind.as_str().parse(), Ok(kind));
        }
        for dir in [
            ReadingDirection::Ltr,
            ReadingDirection::Rtl,
            ReadingDirection::Webtoon,
        ] {
            assert_eq!(dir.as_str().parse(), Ok(dir));
        }
        for role in [UserRole::Admin, UserRole::User] {
            assert_eq!(role.to_string().parse(), Ok(role));
        }
        for role in [
            ContributorRole::Author,
            ContributorRole::Narrator,
            ContributorRole::Translator,
        ] {
            assert_eq!(
                ContributorRole::try_from(role.as_str().to_owned()),
                Ok(role)
            );
        }
    }

    #[test]
    fn unknown_strings_are_rejected() {
        let err = "root".parse::<UserRole>().unwrap_err();
        assert_eq!(err.to_string(), "unknown UserRole: \"root\"");
        assert!(
            "EPUB".parse::<MediaKind>().is_err(),
            "stored form is lowercase only"
        );
    }

    #[test]
    fn library_kinds_round_trip() {
        for kind in [
            LibraryKind::Ebooks,
            LibraryKind::Audiobooks,
            LibraryKind::Mixed,
            LibraryKind::Comics,
        ] {
            assert_eq!(kind.as_str().parse(), Ok(kind));
        }
    }

    #[test]
    fn names_are_compared_ignoring_case_unicode_form_and_spacing() {
        assert_eq!(normalize_name("Ursula K. Le Guin"), "ursula k. le guin");
        assert_eq!(
            normalize_name("  URSULA \t K.\u{a0}Le   Guin\n"),
            "ursula k. le guin",
            "any Unicode whitespace is collapsed to one space"
        );
        // Non-ASCII case: SQLite's NOCASE would not fold these.
        assert_eq!(normalize_name("ÉLAN"), normalize_name("élan"));
        assert_eq!(normalize_name("Ünal"), normalize_name("ünal"));
        assert_eq!(normalize_name("Ωmega"), "ωmega");
        // NFC: precomposed and decomposed forms of the same text agree.
        assert_eq!(normalize_name("Zo\u{e9}"), normalize_name("Zoe\u{301}"));
        assert_eq!(normalize_name("Zoe\u{301}"), "zo\u{e9}");
    }

    #[test]
    fn names_that_differ_in_more_than_form_stay_different() {
        assert_ne!(
            normalize_name("Zoe"),
            normalize_name("Zoé"),
            "no accent folding"
        );
        assert_ne!(
            normalize_name("Le Guin, Ursula"),
            normalize_name("Ursula Le Guin")
        );
        assert_eq!(normalize_name(""), "");
        assert_eq!(normalize_name("  \t "), "");
    }
}
