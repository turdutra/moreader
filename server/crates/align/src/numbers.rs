//! Numbers as they are read aloud, in English and Portuguese.

const EN_ONES: [&str; 20] = [
    "zero",
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
];
const EN_TENS: [&str; 10] = [
    "", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
];
const PT_ONES: [&str; 20] = [
    "zero",
    "um",
    "dois",
    "três",
    "quatro",
    "cinco",
    "seis",
    "sete",
    "oito",
    "nove",
    "dez",
    "onze",
    "doze",
    "treze",
    "quatorze",
    "quinze",
    "dezesseis",
    "dezessete",
    "dezoito",
    "dezenove",
];
const PT_TENS: [&str; 10] = [
    "",
    "",
    "vinte",
    "trinta",
    "quarenta",
    "cinquenta",
    "sessenta",
    "setenta",
    "oitenta",
    "noventa",
];
const PT_HUNDREDS: [&str; 10] = [
    "",
    "cento",
    "duzentos",
    "trezentos",
    "quatrocentos",
    "quinhentos",
    "seiscentos",
    "setecentos",
    "oitocentos",
    "novecentos",
];

fn english(n: u64, out: &mut String) {
    let space = |out: &mut String| {
        if !out.is_empty() {
            out.push(' ');
        }
    };
    for (size, name) in [
        (1_000_000_000, "billion"),
        (1_000_000, "million"),
        (1000, "thousand"),
    ] {
        if n >= size {
            english(n / size, out);
            space(out);
            out.push_str(name);
            if !n.is_multiple_of(size) {
                english(n % size, out);
            }
            return;
        }
    }
    space(out);
    if n >= 100 {
        out.push_str(EN_ONES[(n / 100) as usize]);
        out.push_str(" hundred");
        if n % 100 != 0 {
            english(n % 100, out);
        }
    } else if n >= 20 {
        out.push_str(EN_TENS[(n / 10) as usize]);
        if n % 10 != 0 {
            english(n % 10, out);
        }
    } else {
        out.push_str(EN_ONES[n as usize]);
    }
}

fn portuguese(n: u64, out: &mut String) {
    let space = |out: &mut String| {
        if !out.is_empty() {
            out.push(' ');
        }
    };
    // "mil oitocentos e cinquenta", but "mil e cinquenta" and "mil e quinhentos".
    let joiner = |rest: u64, out: &mut String| {
        if rest < 100 || rest.is_multiple_of(100) {
            space(out);
            out.push('e');
        }
    };
    if n >= 1_000_000 {
        let millions = n / 1_000_000;
        portuguese(millions, out);
        space(out);
        out.push_str(if millions == 1 { "milhão" } else { "milhões" });
        if n % 1_000_000 != 0 {
            joiner(n % 1_000_000, out);
            portuguese(n % 1_000_000, out);
        }
    } else if n >= 1000 {
        if n / 1000 > 1 {
            portuguese(n / 1000, out);
        }
        space(out);
        out.push_str("mil");
        if n % 1000 != 0 {
            joiner(n % 1000, out);
            portuguese(n % 1000, out);
        }
    } else if n == 100 {
        space(out);
        out.push_str("cem");
    } else if n > 100 {
        space(out);
        out.push_str(PT_HUNDREDS[(n / 100) as usize]);
        if n % 100 != 0 {
            out.push_str(" e");
            portuguese(n % 100, out);
        }
    } else if n >= 20 {
        space(out);
        out.push_str(PT_TENS[(n / 10) as usize]);
        if n % 10 != 0 {
            out.push_str(" e");
            portuguese(n % 10, out);
        }
    } else {
        space(out);
        out.push_str(PT_ONES[n as usize]);
    }
}

/// `n` in words. A year of four digits is read in English as two pairs ("eighteen sixty five").
pub fn words(n: u64, portuguese_text: bool, may_be_year: bool) -> String {
    let mut out = String::new();
    if portuguese_text {
        portuguese(n, &mut out);
    } else if may_be_year && (1100..2000).contains(&n) {
        english(n / 100, &mut out);
        match n % 100 {
            0 => out.push_str(" hundred"),
            rest @ 1..=9 => {
                out.push_str(" oh");
                english(rest, &mut out);
            }
            rest => english(rest, &mut out),
        }
    } else {
        english(n, &mut out);
    }
    out
}

/// An ordinal up to 99 ("twenty first", "vigésima primeira").
pub fn ordinal(n: u64, portuguese_text: bool, feminine: bool) -> Option<String> {
    if n == 0 || n > 99 {
        return None;
    }
    let (ones, tens) = ((n % 10) as usize, (n / 10) as usize);
    if portuguese_text {
        const ONES: [&str; 10] = [
            "", "primeiro", "segundo", "terceiro", "quarto", "quinto", "sexto", "sétimo", "oitavo",
            "nono",
        ];
        const TENS: [&str; 10] = [
            "",
            "décimo",
            "vigésimo",
            "trigésimo",
            "quadragésimo",
            "quinquagésimo",
            "sexagésimo",
            "septuagésimo",
            "octogésimo",
            "nonagésimo",
        ];
        let words: Vec<String> = [TENS[tens], ONES[ones]]
            .into_iter()
            .filter(|w| !w.is_empty())
            .map(|w| match w.strip_suffix('o') {
                Some(stem) if feminine => format!("{stem}a"),
                _ => w.to_owned(),
            })
            .collect();
        return Some(words.join(" "));
    }
    const ONES: [&str; 20] = [
        "",
        "first",
        "second",
        "third",
        "fourth",
        "fifth",
        "sixth",
        "seventh",
        "eighth",
        "ninth",
        "tenth",
        "eleventh",
        "twelfth",
        "thirteenth",
        "fourteenth",
        "fifteenth",
        "sixteenth",
        "seventeenth",
        "eighteenth",
        "nineteenth",
    ];
    Some(if n < 20 {
        ONES[n as usize].to_owned()
    } else if ones == 0 {
        format!("{}ieth", EN_TENS[tens].trim_end_matches('y'))
    } else {
        format!("{} {}", EN_TENS[tens], ONES[ones])
    })
}

/// A Roman numeral in capitals, 1 to 399.
pub fn roman(word: &str) -> Option<u64> {
    if word.is_empty() || word.len() > 12 {
        return None;
    }
    let value = |c| match c {
        'I' => Some(1),
        'V' => Some(5),
        'X' => Some(10),
        'L' => Some(50),
        'C' => Some(100),
        _ => None,
    };
    let mut total = 0i64;
    let mut largest = 0;
    for c in word.chars().rev() {
        let v: i64 = value(c)?;
        if v < largest {
            total -= v;
        } else {
            total += v;
            largest = v;
        }
    }
    u64::try_from(total).ok().filter(|t| (1..400).contains(t))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn as_they_are_read() {
        assert_eq!(words(0, false, false), "zero");
        assert_eq!(words(342, false, false), "three hundred forty two");
        assert_eq!(words(1865, false, true), "eighteen sixty five");
        assert_eq!(words(1905, false, true), "nineteen oh five");
        assert_eq!(words(2_000_015, false, false), "two million fifteen");
        assert_eq!(words(1857, true, true), "mil oitocentos e cinquenta e sete");
        assert_eq!(words(1500, true, false), "mil e quinhentos");
        assert_eq!(words(100, true, false), "cem");
        assert_eq!(words(2021, true, false), "dois mil e vinte e um");
        assert_eq!(ordinal(21, false, false).unwrap(), "twenty first");
        assert_eq!(ordinal(30, false, false).unwrap(), "thirtieth");
        assert_eq!(ordinal(21, true, true).unwrap(), "vigésima primeira");
        assert_eq!(ordinal(100, true, false), None);
        assert_eq!(roman("XIV"), Some(14));
        assert_eq!(roman("CXLVIII"), Some(148));
        assert_eq!(roman("Xi"), None);
        assert_eq!(roman(""), None);
    }
}
