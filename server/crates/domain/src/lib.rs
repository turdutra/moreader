//! Domain types and rules for moreader. No IO in this crate (see AGENTS.md).

use std::fmt;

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
    }
}

/// An item is a book in one format; the name used by the data model (PLAN.md, ADR 0006).
pub type ItemKind = MediaKind;

impl MediaKind {
    /// Guess the kind from a file extension (without the dot, any case).
    /// Returns `None` for files the scanner ignores.
    pub fn from_extension(ext: &str) -> Option<Self> {
        match ext.to_ascii_lowercase().as_str() {
            "epub" => Some(Self::Epub),
            "pdf" => Some(Self::Pdf),
            "m4b" | "m4a" | "mp3" | "flac" | "ogg" | "opus" => Some(Self::Audio),
            _ => None,
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extensions_are_recognised_case_insensitively() {
        assert_eq!(MediaKind::from_extension("EPUB"), Some(MediaKind::Epub));
        assert_eq!(MediaKind::from_extension("pdf"), Some(MediaKind::Pdf));
        assert_eq!(MediaKind::from_extension("M4B"), Some(MediaKind::Audio));
        assert_eq!(MediaKind::from_extension("mp3"), Some(MediaKind::Audio));
    }

    #[test]
    fn unknown_extensions_are_ignored() {
        assert_eq!(MediaKind::from_extension("jpg"), None);
        assert_eq!(MediaKind::from_extension("opf"), None);
        assert_eq!(MediaKind::from_extension(""), None);
    }

    #[test]
    fn enums_round_trip_through_their_string_form() {
        for kind in [MediaKind::Epub, MediaKind::Pdf, MediaKind::Audio] {
            assert_eq!(kind.as_str().parse(), Ok(kind));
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
}
