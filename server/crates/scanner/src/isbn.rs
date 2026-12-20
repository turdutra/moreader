//! ISBN and ASIN helpers: normalisation, checksum validation, search in free text.

/// A validated, normalised ISBN-10 (`X` upper case) with no hyphens.
pub fn validate_isbn10(s: &str) -> Option<String> {
    let digits = compact(s);
    if digits.len() != 10 || all_same(&digits) {
        return None;
    }
    let mut sum = 0u32;
    for (i, c) in digits.chars().enumerate() {
        let v = match c {
            '0'..='9' => c.to_digit(10)?,
            'X' if i == 9 => 10,
            _ => return None,
        };
        sum += v * (10 - i as u32);
    }
    sum.is_multiple_of(11).then_some(digits)
}

/// A validated ISBN-13 (prefix 978 or 979) with no hyphens.
pub fn validate_isbn13(s: &str) -> Option<String> {
    let digits = compact(s);
    if digits.len() != 13 || !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    if !(digits.starts_with("978") || digits.starts_with("979")) {
        return None;
    }
    let sum: u32 = digits
        .chars()
        .enumerate()
        .map(|(i, c)| c.to_digit(10).unwrap() * if i % 2 == 0 { 1 } else { 3 })
        .sum();
    sum.is_multiple_of(10).then_some(digits)
}

/// The ISBN-13 form of a valid ISBN-10 (so that both forms can be compared).
pub fn isbn10_to_isbn13(isbn10: &str) -> Option<String> {
    let isbn10 = validate_isbn10(isbn10)?;
    let body = format!("978{}", &isbn10[..9]);
    let sum: u32 = body
        .chars()
        .enumerate()
        .map(|(i, c)| c.to_digit(10).unwrap() * if i % 2 == 0 { 1 } else { 3 })
        .sum();
    let check = (10 - sum % 10) % 10;
    Some(format!("{body}{check}"))
}

/// An ASIN: ten upper-case letters/digits. Book ASINs start with `B0` (Kindle and
/// Audible); print books reuse their ISBN-10 as ASIN, which `validate_isbn10` covers.
pub fn validate_asin(s: &str) -> Option<String> {
    let s = s.trim().to_ascii_uppercase();
    let ok = s.len() == 10
        && s.starts_with('B')
        && s.bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        && s.as_bytes()[1].is_ascii_digit();
    ok.then_some(s)
}

fn all_same(s: &str) -> bool {
    s.chars().all(|c| s.starts_with(c))
}

/// Removes hyphens, spaces and common prefixes, upper-cases.
fn compact(s: &str) -> String {
    let mut s = s.trim();
    let lower = s.to_ascii_lowercase();
    for prefix in [
        "urn:isbn:",
        "isbn-13:",
        "isbn-10:",
        "isbn13:",
        "isbn10:",
        "isbn:",
        "isbn",
    ] {
        if lower.starts_with(prefix) {
            s = s[prefix.len()..].trim();
            break;
        }
    }
    s.chars()
        .filter(|c| !matches!(c, '-' | ' ' | '\u{2010}'..='\u{2015}' | '\u{a0}'))
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

/// Finds valid ISBNs in free text (copyright pages, descriptions). Hyphens and spaces inside
/// the number are tolerated; the checksum filters the false positives. Order of appearance,
/// no duplicates. ISBN-10s are returned as found (10 characters), ISBN-13s with 13.
pub fn find_isbns(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut found: Vec<String> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if !chars[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        // Take a run of digits, hyphens and single spaces, ending on a digit or X.
        let start = i;
        let mut j = i;
        let mut last_good = i;
        while j < chars.len() {
            let c = chars[j];
            if c.is_ascii_digit() || c == 'X' || c == 'x' {
                last_good = j + 1;
                j += 1;
            } else if matches!(c, '-' | ' ' | '\u{2010}'..='\u{2015}') {
                j += 1;
            } else {
                break;
            }
        }
        // Try the longest valid prefix of the run, 13 digits first, then 10.
        let run: String = chars[start..last_good].iter().collect();
        let digit_positions: Vec<usize> = run
            .char_indices()
            .filter(|(_, c)| c.is_ascii_digit() || *c == 'X' || *c == 'x')
            .map(|(p, _)| p)
            .collect();
        let mut matched = None;
        for want in [13usize, 10] {
            if digit_positions.len() >= want {
                let end = digit_positions[want - 1] + 1;
                let candidate = &run[..end];
                let valid = if want == 13 {
                    validate_isbn13(candidate)
                } else if preceded_by_isbn_label(&chars, start) {
                    // A bare 10-digit number is a valid ISBN-10 one time in eleven: only
                    // believe it when the text says "ISBN" just before.
                    validate_isbn10(candidate)
                } else {
                    None
                };
                if let Some(v) = valid {
                    matched = Some((v, start + run[..end].chars().count()));
                    break;
                }
            }
        }
        match matched {
            Some((v, next)) => {
                if !found.contains(&v) {
                    found.push(v);
                }
                i = next;
            }
            None => {
                i = start
                    + run
                        .chars()
                        .take_while(|c| c.is_ascii_digit())
                        .count()
                        .max(1)
            }
        }
    }
    found
}

fn preceded_by_isbn_label(chars: &[char], start: usize) -> bool {
    let from = start.saturating_sub(16);
    let before: String = chars[from..start].iter().collect();
    before.to_ascii_lowercase().contains("isbn")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_isbn10() {
        assert_eq!(
            validate_isbn10("0-306-40615-2").as_deref(),
            Some("0306406152")
        );
        assert_eq!(validate_isbn10("080442957X").as_deref(), Some("080442957X"));
        assert_eq!(
            validate_isbn10("0-8044-2957-x").as_deref(),
            Some("080442957X")
        );
        assert_eq!(
            validate_isbn10("urn:isbn:0306406152").as_deref(),
            Some("0306406152")
        );
    }

    #[test]
    fn invalid_isbn10() {
        assert_eq!(validate_isbn10("0306406153"), None); // bad checksum
        assert_eq!(validate_isbn10("030640615"), None); // too short
        assert_eq!(validate_isbn10("X306406152"), None); // X only allowed last
        assert_eq!(validate_isbn10("abcdefghij"), None);
        assert_eq!(validate_isbn10(""), None);
    }

    #[test]
    fn valid_isbn13() {
        assert_eq!(
            validate_isbn13("978-0-306-40615-7").as_deref(),
            Some("9780306406157")
        );
        assert_eq!(
            validate_isbn13("ISBN 9780306406157").as_deref(),
            Some("9780306406157")
        );
        assert_eq!(
            validate_isbn13("urn:isbn:9780306406157").as_deref(),
            Some("9780306406157")
        );
        assert_eq!(
            validate_isbn13("979-10-90636-07-1").as_deref(),
            Some("9791090636071")
        );
    }

    #[test]
    fn invalid_isbn13() {
        assert_eq!(validate_isbn13("9780306406158"), None); // bad checksum
        assert_eq!(validate_isbn13("1234567890123"), None); // wrong prefix
        assert_eq!(validate_isbn13("978030640615"), None);
        assert_eq!(validate_isbn13("978030640615X"), None);
    }

    #[test]
    fn conversion() {
        assert_eq!(
            isbn10_to_isbn13("0-306-40615-2").as_deref(),
            Some("9780306406157")
        );
        assert_eq!(isbn10_to_isbn13("0306406153"), None);
    }

    #[test]
    fn asin() {
        assert_eq!(validate_asin("b07abcdef1").as_deref(), Some("B07ABCDEF1"));
        assert_eq!(validate_asin("A07ABCDEF1"), None);
        assert_eq!(validate_asin("B07ABC"), None);
        assert_eq!(validate_asin("BXXXXXXXXX"), None);
    }

    #[test]
    fn finds_isbns_in_text() {
        let text = "Copyright 2019. ISBN 978-0-306-40615-7 (hardback)\nISBN-10: 0-306-40615-2 \
                    Printed in 2019 on 123456 pages. Phone 555 1234.";
        assert_eq!(find_isbns(text), vec!["9780306406157", "0306406152"]);
    }

    #[test]
    fn finds_nothing_in_noise_and_deduplicates() {
        assert!(find_isbns("1234567890 9780306406158 0000000000").is_empty());
        assert_eq!(find_isbns("9780306406157, 978-0-306-40615-7").len(), 1);
        assert_eq!(find_isbns("ISBN 080442957X"), vec!["080442957X"]);
        assert!(find_isbns("call 0306406152 now").is_empty());
    }
}
