//! `ComicInfo.xml`: the metadata file comic tools (ComicRack, ComicTagger, Mylar, Kavita,
//! Calibre) put inside a comic archive. Only the fields moreader uses are read (ADR 0012).

use crate::limits::MAX_COMIC_INFO_BYTES;
use domain::ReadingDirection;

/// What a `ComicInfo.xml` says. Everything is optional; empty elements are `None`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ComicInfo {
    pub title: Option<String>,
    pub series: Option<String>,
    /// `Number`: the issue or chapter number, as written (`3`, `10.5`, `0`, `Annual 1`).
    pub number: Option<String>,
    /// `Volume`: a number. Western comics put the start year here (`2016`): see
    /// [`ComicInfo::volume_number`].
    pub volume: Option<String>,
    /// `Count`: how many issues or volumes the series has.
    pub count: Option<u32>,
    pub summary: Option<String>,
    pub year: Option<u32>,
    pub month: Option<u32>,
    pub day: Option<u32>,
    pub writers: Vec<String>,
    pub pencillers: Vec<String>,
    pub inkers: Vec<String>,
    pub colorists: Vec<String>,
    pub letterers: Vec<String>,
    pub cover_artists: Vec<String>,
    pub publisher: Option<String>,
    pub genres: Vec<String>,
    pub tags: Vec<String>,
    pub language: Option<String>,
    pub age_rating: Option<String>,
    /// `Manga`: `YesAndRightToLeft` reads right to left; the other values leave it to the
    /// reader (`None`).
    pub reading_direction: Option<ReadingDirection>,
    /// `Manga` was `Yes` or `YesAndRightToLeft`.
    pub is_manga: bool,
    pub page_count: Option<u32>,
    /// `<Pages><Page Image="0" Type="FrontCover"/>`: the index (into the pages in reading order)
    /// of the page that is the front cover, when the file says.
    pub cover_page: Option<usize>,
    pub web: Option<String>,
    pub isbn: Option<String>,
}

impl ComicInfo {
    /// `Volume` as a number, unless it is a year (`2016`), which is no volume.
    pub fn volume_number(&self) -> Option<f64> {
        let v: f64 = self.volume.as_deref()?.trim().parse().ok()?;
        (v.is_finite() && v >= 0.0 && !(1900.0..=2100.0).contains(&v) && v < 10_000.0).then_some(v)
    }

    /// `Number` as a number (the start of `10.5` or `3`); `None` for `Annual 1` and the like.
    pub fn number_value(&self) -> Option<f64> {
        let n = self.number.as_deref()?.trim();
        let v: f64 = n.parse().ok()?;
        (v.is_finite() && (0.0..100_000.0).contains(&v)).then_some(v)
    }

    /// `2019`, `2019-05` or `2019-05-17` from `Year`, `Month` and `Day`.
    pub fn published(&self) -> Option<String> {
        let year = self.year.filter(|y| (1000..=9999).contains(y))?;
        Some(
            match (self.month.filter(|m| (1..=12).contains(m)), self.day) {
                (Some(m), Some(d)) if (1..=31).contains(&d) => format!("{year:04}-{m:02}-{d:02}"),
                (Some(m), _) => format!("{year:04}-{m:02}"),
                _ => format!("{year:04}"),
            },
        )
    }
}

/// Decode the bytes of a `ComicInfo.xml` as text: UTF-8 (with or without BOM) or UTF-16 with a
/// BOM. Anything else is read as UTF-8 with replacement characters.
fn decode(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_be_bytes(*c))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    String::from_utf8_lossy(bytes).into_owned()
}

fn clean(text: Option<&str>) -> Option<String> {
    let t = text?.trim();
    (!t.is_empty()).then(|| t.to_owned())
}

/// Split a comma (or semicolon) separated list of names; empty parts and repeats are dropped.
fn list(text: Option<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for part in text.as_deref().unwrap_or("").split([',', ';']) {
        let part = part.trim();
        if !part.is_empty() && !out.iter().any(|p| p.eq_ignore_ascii_case(part)) {
            out.push(part.to_owned());
        }
    }
    out
}

/// Parse a `ComicInfo.xml`. Larger than [`MAX_COMIC_INFO_BYTES`], not XML, or with a DTD (no
/// entity tricks) is an error.
pub fn parse(bytes: &[u8]) -> Result<ComicInfo, String> {
    if bytes.len() as u64 > MAX_COMIC_INFO_BYTES {
        return Err(format!(
            "ComicInfo.xml is larger than {MAX_COMIC_INFO_BYTES} bytes"
        ));
    }
    let text = decode(bytes);
    let options = roxmltree::ParsingOptions {
        allow_dtd: false,
        nodes_limit: 100_000,
        ..roxmltree::ParsingOptions::default()
    };
    let doc = roxmltree::Document::parse_with_options(&text, options)
        .map_err(|e| format!("ComicInfo.xml is not valid XML: {e}"))?;
    let root = doc.root_element();
    if !root.tag_name().name().eq_ignore_ascii_case("ComicInfo") {
        return Err("ComicInfo.xml has no ComicInfo element".into());
    }
    let field = |name: &str| -> Option<String> {
        root.children()
            .find(|n| n.is_element() && n.tag_name().name().eq_ignore_ascii_case(name))
            .and_then(|n| clean(n.text()))
    };
    let number = |name: &str| field(name).and_then(|v| v.parse::<u32>().ok());

    let manga = field("Manga").map(|m| m.to_ascii_lowercase());
    let mut info = ComicInfo {
        title: field("Title"),
        series: field("Series"),
        number: field("Number"),
        volume: field("Volume"),
        count: number("Count").filter(|c| (1..10_000).contains(c)),
        summary: field("Summary"),
        year: number("Year"),
        month: number("Month"),
        day: number("Day"),
        writers: list(field("Writer")),
        pencillers: list(field("Penciller")),
        inkers: list(field("Inker")),
        colorists: list(field("Colorist")),
        letterers: list(field("Letterer")),
        cover_artists: list(field("CoverArtist")),
        publisher: field("Publisher"),
        genres: list(field("Genre")),
        tags: list(field("Tags")),
        language: field("LanguageISO"),
        age_rating: field("AgeRating").filter(|a| !a.eq_ignore_ascii_case("unknown")),
        reading_direction: (manga.as_deref() == Some("yesandrighttoleft"))
            .then_some(ReadingDirection::Rtl),
        is_manga: matches!(manga.as_deref(), Some("yes" | "yesandrighttoleft")),
        page_count: number("PageCount"),
        web: field("Web"),
        isbn: field("GTIN"),
        ..ComicInfo::default()
    };
    // `<Pages><Page Image="0" Type="FrontCover"/></Pages>`
    if let Some(pages) = root
        .children()
        .find(|n| n.is_element() && n.tag_name().name().eq_ignore_ascii_case("Pages"))
    {
        info.cover_page = pages
            .children()
            .filter(|n| n.is_element())
            .find(|n| {
                n.attribute("Type").is_some_and(|t| {
                    t.split_whitespace()
                        .any(|t| t.eq_ignore_ascii_case("FrontCover"))
                })
            })
            .and_then(|n| n.attribute("Image"))
            .and_then(|i| i.trim().parse().ok());
    }
    Ok(info)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<ComicInfo xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
  <Title>Romance Dawn</Title>
  <Series>One Piece</Series>
  <Number>1</Number>
  <Volume>1</Volume>
  <Count>105</Count>
  <Summary>A boy wants to be king of the pirates.</Summary>
  <Year>1997</Year><Month>12</Month><Day>24</Day>
  <Writer>Eiichiro Oda</Writer>
  <Penciller>Eiichiro Oda, Assistant</Penciller>
  <Publisher>Shueisha</Publisher>
  <Genre>Action, Adventure; action</Genre>
  <Tags>pirates,  </Tags>
  <LanguageISO>ja</LanguageISO>
  <AgeRating>Teen</AgeRating>
  <Manga>YesAndRightToLeft</Manga>
  <PageCount>20</PageCount>
  <Pages>
    <Page Image="0" Type="Story"/>
    <Page Image="1" Type="FrontCover"/>
  </Pages>
</ComicInfo>"#;

    #[test]
    fn the_fields_moreader_uses_are_read() {
        let i = parse(FULL.as_bytes()).unwrap();
        assert_eq!(i.title.as_deref(), Some("Romance Dawn"));
        assert_eq!(i.series.as_deref(), Some("One Piece"));
        assert_eq!(
            (i.number_value(), i.volume_number()),
            (Some(1.0), Some(1.0))
        );
        assert_eq!(
            i.summary.as_deref(),
            Some("A boy wants to be king of the pirates.")
        );
        assert_eq!(i.published().as_deref(), Some("1997-12-24"));
        assert_eq!(i.count, Some(105));
        assert_eq!(i.writers, ["Eiichiro Oda"]);
        assert_eq!(i.pencillers, ["Eiichiro Oda", "Assistant"]);
        assert_eq!(i.publisher.as_deref(), Some("Shueisha"));
        assert_eq!(
            i.genres,
            ["Action", "Adventure"],
            "split on , and ; without repeats"
        );
        assert_eq!(i.tags, ["pirates"]);
        assert_eq!(i.language.as_deref(), Some("ja"));
        assert_eq!(i.age_rating.as_deref(), Some("Teen"));
        assert_eq!(i.reading_direction, Some(ReadingDirection::Rtl));
        assert!(i.is_manga);
        assert_eq!(i.page_count, Some(20));
        assert_eq!(i.cover_page, Some(1));
    }

    #[test]
    fn manga_values_other_than_right_to_left_leave_the_direction_alone() {
        for (value, rtl, manga) in [
            ("Yes", false, true),
            ("No", false, false),
            ("Unknown", false, false),
            ("YesAndRightToLeft", true, true),
        ] {
            let xml = format!("<ComicInfo><Manga>{value}</Manga></ComicInfo>");
            let i = parse(xml.as_bytes()).unwrap();
            assert_eq!(i.reading_direction.is_some(), rtl, "{value}");
            assert_eq!(i.is_manga, manga, "{value}");
        }
    }

    #[test]
    fn volumes_that_are_years_and_numbers_that_are_words() {
        let i = parse(b"<ComicInfo><Series>Batman</Series><Volume>2016</Volume><Number>52</Number></ComicInfo>")
            .unwrap();
        assert_eq!(
            i.volume_number(),
            None,
            "2016 is the start year, not a volume"
        );
        assert_eq!(i.number_value(), Some(52.0));
        let i =
            parse(b"<ComicInfo><Number>Annual 1</Number><Volume>x</Volume></ComicInfo>").unwrap();
        assert_eq!((i.number_value(), i.volume_number()), (None, None));
        let i = parse(b"<ComicInfo><Number>10.5</Number><Volume>0</Volume></ComicInfo>").unwrap();
        assert_eq!(
            (i.number_value(), i.volume_number()),
            (Some(10.5), Some(0.0))
        );
    }

    #[test]
    fn partial_dates_and_empty_elements() {
        let i = parse(
            b"<ComicInfo><Year>2019</Year><Month>05</Month><Title>  </Title><Series/></ComicInfo>",
        )
        .unwrap();
        assert_eq!(i.published().as_deref(), Some("2019-05"));
        assert_eq!((i.title, i.series), (None, None));
        let i = parse(b"<ComicInfo><Year>2019</Year></ComicInfo>").unwrap();
        assert_eq!(i.published().as_deref(), Some("2019"));
        let i = parse(b"<ComicInfo><Year>99999</Year><Month>13</Month></ComicInfo>").unwrap();
        assert_eq!(i.published(), None);
    }

    #[test]
    fn bom_and_utf16_are_understood() {
        let mut with_bom = vec![0xEF, 0xBB, 0xBF];
        with_bom.extend_from_slice("<ComicInfo><Series>Café</Series></ComicInfo>".as_bytes());
        assert_eq!(parse(&with_bom).unwrap().series.as_deref(), Some("Café"));
        let mut utf16 = vec![0xFF, 0xFE];
        for u in "<ComicInfo><Series>日本</Series></ComicInfo>".encode_utf16() {
            utf16.extend_from_slice(&u.to_le_bytes());
        }
        assert_eq!(parse(&utf16).unwrap().series.as_deref(), Some("日本"));
    }

    #[test]
    fn bad_input_is_an_error_not_a_panic() {
        assert!(parse(b"not xml").is_err());
        assert!(parse(b"<Other/>").is_err());
        assert!(parse(b"").is_err());
        let dtd = br#"<!DOCTYPE ComicInfo [<!ENTITY a "aaaa">]><ComicInfo><Series>&a;</Series></ComicInfo>"#;
        assert!(parse(dtd).is_err(), "DTDs are refused");
        let big = vec![b' '; (MAX_COMIC_INFO_BYTES + 1) as usize];
        assert!(parse(&big).unwrap_err().contains("larger"));
    }
}
