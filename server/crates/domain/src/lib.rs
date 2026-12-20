//! Domain types and rules for moreader. No IO in this crate (see AGENTS.md).

/// The kind of file a library item is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    Epub,
    Pdf,
    Audio,
}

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
}
