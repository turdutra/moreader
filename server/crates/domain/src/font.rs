//! Uploaded fonts (ADR 0039 slice 7): is this file a font, and what is its family called. Only what
//! those two need is read: the signature, the table directory and, in TTF and OTF, the `name`
//! table. Everything is bounds checked; a hostile file gives an error or no name, never a panic or
//! a large allocation. No IO.

/// The most tables a directory may list (real fonts have 10 to 50).
const MAX_TABLES: usize = 512;
/// The most records of a `name` table that are looked at.
const MAX_NAME_RECORDS: usize = 512;
/// The longest family name.
pub const MAX_NAME_CHARS: usize = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontFormat {
    Ttf,
    Otf,
    Woff2,
}

impl FontFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ttf => "ttf",
            Self::Otf => "otf",
            Self::Woff2 => "woff2",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [Self::Ttf, Self::Otf, Self::Woff2]
            .into_iter()
            .find(|f| f.as_str() == value)
    }

    pub fn mime(self) -> &'static str {
        match self {
            Self::Ttf => "font/ttf",
            Self::Otf => "font/otf",
            Self::Woff2 => "font/woff2",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontFile {
    pub format: FontFormat,
    /// The family name in the font, made safe; `None` when the file has none that can be read
    /// (always for WOFF2, whose `name` table is compressed).
    pub family: Option<String>,
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(
        b.get(at..at.checked_add(2)?)?.try_into().ok()?,
    ))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(
        b.get(at..at.checked_add(4)?)?.try_into().ok()?,
    ))
}

/// Read a font file. `None`: not a TTF, OTF or WOFF2 file with a sound table directory.
pub fn inspect(bytes: &[u8]) -> Option<FontFile> {
    match bytes.get(..4)? {
        [0, 1, 0, 0] | b"true" => sfnt(bytes, FontFormat::Ttf),
        b"OTTO" => sfnt(bytes, FontFormat::Otf),
        b"wOF2" => woff2(bytes),
        _ => None,
    }
}

/// TTF and OTF: a directory of `(tag, checksum, offset, length)`.
fn sfnt(b: &[u8], format: FontFormat) -> Option<FontFile> {
    let tables = usize::from(u16_at(b, 4)?);
    if tables == 0 || tables > MAX_TABLES {
        return None;
    }
    let directory_end = 12 + tables * 16;
    if b.len() < directory_end {
        return None;
    }
    let mut name = None;
    let mut has_head = false;
    for i in 0..tables {
        let at = 12 + i * 16;
        let tag = b.get(at..at + 4)?;
        let offset = u32_at(b, at + 8)? as usize;
        let length = u32_at(b, at + 12)? as usize;
        let end = offset.checked_add(length)?;
        if offset < directory_end || end > b.len() {
            return None;
        }
        match tag {
            b"name" => name = b.get(offset..end),
            b"head" => has_head = true,
            // Apple's bitmap-only fonts have `bhed` instead.
            b"bhed" => has_head = true,
            _ => {}
        }
    }
    if !has_head {
        return None;
    }
    Some(FontFile {
        format,
        family: name.and_then(family_name),
    })
}

/// The typographic family (name 16), else the family (name 1), preferring English.
fn family_name(table: &[u8]) -> Option<String> {
    let count = usize::from(u16_at(table, 2)?).min(MAX_NAME_RECORDS);
    let strings = usize::from(u16_at(table, 4)?);
    let mut best: Option<(u8, String)> = None;
    for i in 0..count {
        let at = 6 + i * 12;
        let (Some(platform), Some(encoding), Some(language), Some(id)) = (
            u16_at(table, at),
            u16_at(table, at + 2),
            u16_at(table, at + 4),
            u16_at(table, at + 6),
        ) else {
            break;
        };
        if id != 1 && id != 16 {
            continue;
        }
        let (Some(length), Some(offset)) = (u16_at(table, at + 8), u16_at(table, at + 10)) else {
            break;
        };
        let start = strings + usize::from(offset);
        // A record that points outside is skipped, and a very long one is cut.
        let Some(raw) = table.get(start..start + usize::from(length.min(512))) else {
            continue;
        };
        let text = match (platform, encoding) {
            (0, _) | (3, 0 | 1 | 10) => utf16_be(raw),
            // Mac Roman: its ASCII part only.
            (1, 0) => raw
                .iter()
                .filter(|c| c.is_ascii())
                .map(|&c| char::from(c))
                .collect(),
            _ => continue,
        };
        let Some(text) = safe_name(&text) else {
            continue;
        };
        let english = matches!((platform, language), (3, 0x409) | (1, 0) | (0, _));
        let rank = u8::from(id == 16) * 4 + u8::from(platform != 1) * 2 + u8::from(english);
        if best.as_ref().is_none_or(|(r, _)| rank > *r) {
            best = Some((rank, text));
        }
    }
    best.map(|(_, name)| name)
}

fn utf16_be(raw: &[u8]) -> String {
    let units = raw
        .chunks_exact(2)
        .map(|p| u16::from_be_bytes([p[0], p[1]]));
    char::decode_utf16(units)
        .map(|c| c.unwrap_or('\u{FFFD}'))
        .collect()
}

/// WOFF2: the header and the table directory (the tables themselves are Brotli compressed).
fn woff2(b: &[u8]) -> Option<FontFile> {
    const HEADER: usize = 48;
    let flavor = b.get(4..8)?;
    // A collection (`ttcf`) is not taken.
    if !matches!(flavor, [0, 1, 0, 0] | b"OTTO" | b"true") {
        return None;
    }
    let length = u32_at(b, 8)? as usize;
    let tables = usize::from(u16_at(b, 12)?);
    let compressed = u32_at(b, 20)? as usize;
    if b.len() < HEADER || length != b.len() || tables == 0 || tables > MAX_TABLES {
        return None;
    }
    let mut at = HEADER;
    for _ in 0..tables {
        let flags = *b.get(at)?;
        at += 1;
        let known = flags & 0x3f;
        let tag = if known == 0x3f {
            let tag = b.get(at..at + 4)?;
            at += 4;
            Some(tag)
        } else {
            None
        };
        base128(b, &mut at)?;
        // `glyf` (10) and `loca` (11) are transformed unless version 3, others only when not 0.
        let version = flags >> 6;
        let glyphs = matches!(known, 10 | 11) || matches!(tag, Some(b"glyf" | b"loca"));
        let transformed = if glyphs { version != 3 } else { version != 0 };
        if transformed {
            base128(b, &mut at)?;
        }
    }
    if compressed == 0 || at.checked_add(compressed)? > b.len() {
        return None;
    }
    Some(FontFile {
        format: FontFormat::Woff2,
        family: None,
    })
}

/// `UIntBase128` of WOFF2: at most five bytes, no leading zero, no overflow.
fn base128(b: &[u8], at: &mut usize) -> Option<u32> {
    let mut value: u32 = 0;
    for i in 0..5 {
        let byte = *b.get(*at)?;
        *at += 1;
        if (i == 0 && byte == 0x80) || value & 0xfe00_0000 != 0 {
            return None;
        }
        value = (value << 7) | u32::from(byte & 0x7f);
        if byte & 0x80 == 0 {
            return Some(value);
        }
    }
    None
}

/// A name that can be shown and put in a CSS string: no control or direction characters, no quotes
/// or backslashes, single spaces, at most [`MAX_NAME_CHARS`] characters. `None` when nothing is left.
pub fn safe_name(name: &str) -> Option<String> {
    let cleaned: String = name
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|&c| {
            !c.is_control()
                && !matches!(
                    c,
                    '"' | '\'' | '\\' | '`' | '<' | '>' | '{' | '}' | ';'
                        | '\u{2018}'..='\u{201F}'
                        | '\u{00AD}' | '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}'
                        | '\u{2060}'..='\u{206F}' | '\u{FEFF}' | '\u{FFF0}'..='\u{FFFF}'
                )
        })
        .collect();
    let cut: String = cleaned
        .split(' ')
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(MAX_NAME_CHARS)
        .collect();
    let cut = cut.trim_end();
    (!cut.is_empty()).then(|| cut.to_owned())
}

/// `base`, or `base (2)`, `base (3)`, … until it is none of `taken` (case does not count).
pub fn numbered_name(base: &str, taken: &[String]) -> String {
    let used = |n: &str| taken.iter().any(|t| t.to_lowercase() == n.to_lowercase());
    if !used(base) {
        return base.to_owned();
    }
    (2..)
        .map(|i| {
            let suffix = format!(" ({i})");
            let keep: String = base.chars().take(MAX_NAME_CHARS - suffix.len()).collect();
            format!("{}{suffix}", keep.trim_end())
        })
        .find(|n| !used(n))
        // `taken` is finite.
        .unwrap_or_else(|| base.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A font with a `head` and, when given, a `name` table with these records
    /// `(platform, encoding, language, name id, text)`.
    fn font(signature: &[u8; 4], records: &[(u16, u16, u16, u16, &str)]) -> Vec<u8> {
        let mut strings = Vec::new();
        let mut name = vec![0, 0];
        name.extend((records.len() as u16).to_be_bytes());
        name.extend((6 + 12 * records.len() as u16).to_be_bytes());
        for &(platform, encoding, language, id, text) in records {
            let raw: Vec<u8> = if platform == 1 {
                text.bytes().collect()
            } else {
                text.encode_utf16().flat_map(u16::to_be_bytes).collect()
            };
            for v in [
                platform,
                encoding,
                language,
                id,
                raw.len() as u16,
                strings.len() as u16,
            ] {
                name.extend(v.to_be_bytes());
            }
            strings.extend(raw);
        }
        name.extend(strings);
        let mut out = signature.to_vec();
        out.extend([0, 2, 0, 0, 0, 0, 0, 0]);
        let start = 12 + 2 * 16;
        for (tag, offset, length) in [(b"head", start, 4), (b"name", start + 4, name.len())] {
            out.extend(tag);
            out.extend([0; 4]);
            out.extend((offset as u32).to_be_bytes());
            out.extend((length as u32).to_be_bytes());
        }
        out.extend([0; 4]);
        out.extend(name);
        out
    }

    #[test]
    fn the_family_is_the_typographic_one_in_english() {
        let bytes = font(
            &[0, 1, 0, 0],
            &[
                (1, 0, 0, 1, "Mac Name"),
                (3, 1, 0x407, 16, "Deutsch"),
                (3, 1, 0x409, 16, "Literata"),
                (3, 1, 0x409, 1, "Literata Medium"),
            ],
        );
        let found = inspect(&bytes).unwrap();
        assert_eq!(found.format, FontFormat::Ttf);
        assert_eq!(found.family.as_deref(), Some("Literata"));
        let otf = inspect(&font(b"OTTO", &[(1, 0, 0, 1, "Only Mac")])).unwrap();
        assert_eq!(otf.format, FontFormat::Otf);
        assert_eq!(otf.family.as_deref(), Some("Only Mac"));
        assert_eq!(inspect(&font(b"OTTO", &[])).unwrap().family, None);
    }

    #[test]
    fn hostile_files_are_refused_or_nameless() {
        assert_eq!(inspect(b""), None);
        assert_eq!(inspect(b"PK\x03\x04rest"), None);
        assert_eq!(inspect(b"ttcf\0\x01\0\0"), None);
        let good = font(&[0, 1, 0, 0], &[(3, 1, 0x409, 1, "Good")]);
        // Truncated anywhere: never a panic; cut inside a table means refused.
        for len in 0..good.len() {
            assert_eq!(inspect(&good[..len]), None, "cut at {len}");
        }
        // A huge table count, an offset past the end, a length that overflows.
        let mut many = good.clone();
        many[4..6].copy_from_slice(&u16::MAX.to_be_bytes());
        assert_eq!(inspect(&many), None);
        let mut far = good.clone();
        far[20..24].copy_from_slice(&u32::MAX.to_be_bytes());
        far[24..28].copy_from_slice(&u32::MAX.to_be_bytes());
        assert_eq!(inspect(&far), None);
        // A `name` table that claims 65535 records, and records that point outside.
        let start = 12 + 32 + 4;
        let mut records = good.clone();
        records[start + 2..start + 4].copy_from_slice(&u16::MAX.to_be_bytes());
        assert!(inspect(&records).is_some());
        let mut outside = good.clone();
        outside[start + 16..start + 18].copy_from_slice(&u16::MAX.to_be_bytes());
        assert_eq!(inspect(&outside).unwrap().family, None);
    }

    fn woff2_file(tables: u16, directory: &[u8], data: usize) -> Vec<u8> {
        let mut out = b"wOF2".to_vec();
        out.extend([0, 1, 0, 0]);
        out.extend(((48 + directory.len() + data) as u32).to_be_bytes());
        out.extend(tables.to_be_bytes());
        out.extend([0; 6]);
        out.extend((data as u32).to_be_bytes());
        out.extend([0; 24]);
        out.extend(directory);
        out.extend(vec![7; data]);
        out
    }

    #[test]
    fn woff2_needs_a_sound_directory() {
        // `cmap` untransformed, `glyf` transformed (a second length).
        let good = woff2_file(2, &[0, 0x81, 0x00, 10, 20, 30], 16);
        let found = inspect(&good).unwrap();
        assert_eq!(found.format, FontFormat::Woff2);
        assert_eq!(found.family, None);
        for len in 0..good.len() {
            assert_eq!(inspect(&good[..len]), None, "cut at {len}");
        }
        assert_eq!(inspect(&woff2_file(u16::MAX, &[0, 1], 16)), None);
        assert_eq!(inspect(&woff2_file(3, &[0, 1], 0)), None);
        // A number of more than five bytes, and one with a leading zero.
        assert_eq!(
            inspect(&woff2_file(1, &[0, 0xff, 0xff, 0xff, 0xff, 0xff, 1], 16)),
            None
        );
        assert_eq!(inspect(&woff2_file(1, &[0, 0x80, 1], 16)), None);
        // A collection.
        let mut ttc = good.clone();
        ttc[4..8].copy_from_slice(b"ttcf");
        assert_eq!(inspect(&ttc), None);
    }

    #[test]
    fn names_are_safe_for_a_css_string() {
        assert_eq!(
            safe_name("  My\t\"Font\"\u{202e};{}\\ <x>\0 ").as_deref(),
            Some("My Font x")
        );
        assert_eq!(safe_name("\"'\u{0}"), None);
        assert_eq!(safe_name(&"é".repeat(100)).unwrap().chars().count(), 60);
    }

    #[test]
    fn two_of_one_name_are_numbered() {
        let taken = vec!["Literata".to_owned(), "literata (2)".to_owned()];
        assert_eq!(numbered_name("Literata", &taken), "Literata (3)");
        assert_eq!(numbered_name("Vollkorn", &taken), "Vollkorn");
        let long = "x".repeat(60);
        let numbered = numbered_name(&long, std::slice::from_ref(&long));
        assert_eq!(numbered.chars().count(), 60);
        assert!(numbered.ends_with(" (2)"));
    }
}
