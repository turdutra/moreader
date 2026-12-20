//! ISBN validation and conversion. Pure functions.

/// Strip `ISBN`, `ISBN-13:` prefixes, hyphens and spaces; return digits (and a final `X`).
fn digits(input: &str) -> Option<String> {
    let mut s = input.trim();
    if s.len() >= 4 && s.is_char_boundary(4) && s[..4].eq_ignore_ascii_case("isbn") {
        s = &s[4..];
        // "ISBN-13: 978..." / "ISBN10: ..."
        if let Some(i) = s.find(':')
            && i <= 4
        {
            s = &s[i + 1..];
        }
    }
    let mut out = String::with_capacity(13);
    for c in s.chars() {
        match c {
            '0'..='9' => out.push(c),
            'x' | 'X' => out.push('X'),
            '-' | ' ' | '\u{2010}'..='\u{2015}' | '\u{a0}' => {}
            _ => return None,
        }
    }
    Some(out)
}

pub fn is_valid_isbn10(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 10 {
        return false;
    }
    let mut sum = 0u32;
    for (i, &c) in b.iter().enumerate() {
        let v = match c {
            b'0'..=b'9' => u32::from(c - b'0'),
            b'X' if i == 9 => 10,
            _ => return false,
        };
        sum += v * (10 - i as u32);
    }
    sum.is_multiple_of(11)
}

pub fn is_valid_isbn13(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 13 || !b.iter().all(u8::is_ascii_digit) {
        return false;
    }
    if !(s.starts_with("978") || s.starts_with("979")) {
        return false;
    }
    isbn13_check_digit(&s[..12]) == Some(b[12] - b'0')
}

fn isbn13_check_digit(first12: &str) -> Option<u8> {
    let mut sum = 0u32;
    for (i, c) in first12.bytes().enumerate() {
        if !c.is_ascii_digit() {
            return None;
        }
        let w = if i % 2 == 0 { 1 } else { 3 };
        sum += u32::from(c - b'0') * w;
    }
    Some(((10 - sum % 10) % 10) as u8)
}

/// Canonical form of a valid ISBN (hyphens, spaces and prefix removed, `X` upper-case). The
/// length is kept: an ISBN-10 stays an ISBN-10. `None` if it is not a valid ISBN.
pub fn normalize_isbn(input: &str) -> Option<String> {
    let d = digits(input)?;
    (is_valid_isbn10(&d) || is_valid_isbn13(&d)).then_some(d)
}

/// ISBN-10 to ISBN-13 (prefix 978, new check digit). `None` if the input is not a valid ISBN-10.
pub fn isbn10_to_isbn13(isbn10: &str) -> Option<String> {
    let d = digits(isbn10)?;
    if !is_valid_isbn10(&d) {
        return None;
    }
    let body = format!("978{}", &d[..9]);
    let check = isbn13_check_digit(&body)?;
    Some(format!("{body}{check}"))
}

/// ISBN-13 to ISBN-10. Only possible for the 978 prefix; `None` otherwise or if invalid.
pub fn isbn13_to_isbn10(isbn13: &str) -> Option<String> {
    let d = digits(isbn13)?;
    if !is_valid_isbn13(&d) || !d.starts_with("978") {
        return None;
    }
    let body = &d[3..12];
    let sum: u32 = body
        .bytes()
        .enumerate()
        .map(|(i, c)| u32::from(c - b'0') * (10 - i as u32))
        .sum();
    let check = (11 - sum % 11) % 11;
    let c = if check == 10 {
        'X'
    } else {
        char::from(b'0' + check as u8)
    };
    Some(format!("{body}{c}"))
}

/// Any valid ISBN as an ISBN-13. The key to compare ISBNs from different sources.
pub fn to_isbn13(input: &str) -> Option<String> {
    let n = normalize_isbn(input)?;
    if n.len() == 13 {
        Some(n)
    } else {
        isbn10_to_isbn13(&n)
    }
}

/// Split a valid ISBN into `(isbn10, isbn13)`; the ISBN-10 is `None` for 979 numbers.
pub fn both_forms(input: &str) -> Option<(Option<String>, String)> {
    let n = to_isbn13(input)?;
    let ten = isbn13_to_isbn10(&n);
    Some((ten, n))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Frankenstein, Penguin Classics: 0-14-143947-5 / 978-0-14-143947-1
    #[test]
    fn validates_known_isbns() {
        assert!(is_valid_isbn10("0141439475"));
        assert!(is_valid_isbn13("9780141439471"));
        assert!(is_valid_isbn10("080442957X"));
        assert!(is_valid_isbn13("9780306406157"));
        assert!(is_valid_isbn13("9791090636071"));
    }

    #[test]
    fn rejects_bad_checksums_and_shapes() {
        assert!(!is_valid_isbn10("0141439476"));
        assert!(!is_valid_isbn13("9780141439472"));
        assert!(!is_valid_isbn13("9770141439477")); // wrong prefix, even if the sum works
        assert!(!is_valid_isbn10("014143947")); // too short
        assert!(!is_valid_isbn10("X141439475")); // X only in last place
        assert!(!is_valid_isbn13("97801414394a1"));
        assert_eq!(normalize_isbn(""), None);
        assert_eq!(normalize_isbn("hello"), None);
    }

    #[test]
    fn normalizes_formatting() {
        assert_eq!(
            normalize_isbn("978-0-14-143947-1").as_deref(),
            Some("9780141439471")
        );
        assert_eq!(
            normalize_isbn("ISBN 0-14-143947-5").as_deref(),
            Some("0141439475")
        );
        assert_eq!(
            normalize_isbn("ISBN-13: 978 0 14 143947 1").as_deref(),
            Some("9780141439471")
        );
        assert_eq!(
            normalize_isbn("isbn10: 0141439475").as_deref(),
            Some("0141439475")
        );
        assert_eq!(
            normalize_isbn("  0-8044-2957-x ").as_deref(),
            Some("080442957X")
        );
        assert_eq!(
            normalize_isbn("978\u{2010}0\u{2010}14\u{2010}143947\u{2010}1").as_deref(),
            Some("9780141439471")
        );
        assert_eq!(normalize_isbn("978-0-14-143947-2"), None);
    }

    #[test]
    fn converts_10_to_13() {
        assert_eq!(
            isbn10_to_isbn13("0141439475").as_deref(),
            Some("9780141439471")
        );
        assert_eq!(
            isbn10_to_isbn13("0-8044-2957-X").as_deref(),
            Some("9780804429573")
        );
        assert_eq!(isbn10_to_isbn13("0141439476"), None);
        assert_eq!(isbn10_to_isbn13("9780141439471"), None);
    }

    #[test]
    fn converts_13_to_10() {
        assert_eq!(
            isbn13_to_isbn10("9780141439471").as_deref(),
            Some("0141439475")
        );
        assert_eq!(
            isbn13_to_isbn10("9780804429573").as_deref(),
            Some("080442957X")
        );
        // 979 numbers have no ISBN-10.
        assert_eq!(isbn13_to_isbn10("9791090636071"), None);
        assert_eq!(isbn13_to_isbn10("9780141439472"), None);
    }

    #[test]
    fn round_trip_over_many_numbers() {
        for n in 0..2000u32 {
            let body = format!("{:09}", n * 4999 % 1_000_000_000);
            let sum: u32 = body
                .bytes()
                .enumerate()
                .map(|(i, c)| u32::from(c - b'0') * (10 - i as u32))
                .sum();
            let check = (11 - sum % 11) % 11;
            let c = if check == 10 {
                'X'
            } else {
                char::from(b'0' + check as u8)
            };
            let ten = format!("{body}{c}");
            assert!(is_valid_isbn10(&ten), "{ten}");
            let thirteen = isbn10_to_isbn13(&ten).unwrap();
            assert!(is_valid_isbn13(&thirteen), "{thirteen}");
            assert_eq!(isbn13_to_isbn10(&thirteen).as_deref(), Some(ten.as_str()));
        }
    }

    #[test]
    fn to_isbn13_accepts_both() {
        assert_eq!(to_isbn13("0141439475").as_deref(), Some("9780141439471"));
        assert_eq!(
            to_isbn13("978-0-14-143947-1").as_deref(),
            Some("9780141439471")
        );
        assert_eq!(to_isbn13("12345"), None);
    }

    #[test]
    fn both_forms_works() {
        assert_eq!(
            both_forms("0141439475"),
            Some((Some("0141439475".into()), "9780141439471".into()))
        );
        assert_eq!(
            both_forms("9791090636071"),
            Some((None, "9791090636071".into()))
        );
    }
}
