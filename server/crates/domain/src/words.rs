//! Comparing the words a reader looked up (ADR 0039 slice 7). No IO.

use unicode_normalization::UnicodeNormalization;

/// `word` as it is compared: NFC, lower case, one kind of apostrophe, single spaces. Accents stay:
/// `pelo` and `pêlo` are two words.
pub fn word_key(word: &str) -> String {
    let folded: String = word
        .nfc()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            '\u{2019}' | '\u{02BC}' => '\'',
            c => c,
        })
        .collect();
    folded.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The primary language of a tag, lower case: a word looked up with `en-US` is the one of `en`.
pub fn language_key(tag: &str) -> String {
    tag.split(['-', '_'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_compare_without_case_but_with_accents() {
        assert_eq!(word_key("  Don\u{2019}t  Panic "), "don't panic");
        assert_eq!(word_key("ÁGUA"), word_key("a\u{301}gua"));
        assert_ne!(word_key("pelo"), word_key("pêlo"));
        assert_eq!(language_key("pt-BR"), "pt");
        assert_eq!(language_key("EN"), "en");
    }
}
