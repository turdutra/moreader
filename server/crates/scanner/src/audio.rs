//! Audio files: tags, duration, embedded cover, and for MP4 audiobooks the chapters.
//!
//! lofty gives the common tags. Custom tags (ASIN, ISBN, narrator) are not in lofty's generic
//! tag model, so they are read from the native ID3v2 frames (MP3) and `mp4ameta` (M4B/M4A).

use crate::isbn;
use crate::model::{Chapter, Cover, CoverSource, Metadata, Person, Series};
use crate::util::{classify_identifier, push_unique_identifier};
use lofty::config::ParseOptions;
use lofty::file::{AudioFile, FileType, TaggedFileExt};
use lofty::id3::v2::Frame;
use lofty::mpeg::MpegFile;
use lofty::picture::PictureType;
use lofty::tag::{Accessor, ItemKey, Tag};
use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::time::Duration;

/// What one audio file says about itself.
#[derive(Debug, Default)]
pub struct AudioInfo {
    /// Book-level metadata as far as this file knows it (title = album or track title).
    pub metadata: Metadata,
    /// Album tag, trimmed. Files with the same album belong to the same audiobook.
    pub album: Option<String>,
    pub track_title: Option<String>,
    pub track: Option<u32>,
    pub disc: Option<u32>,
    pub duration: Option<Duration>,
    pub cover: Option<Cover>,
    // Explicit custom tags, which beat what is guessed from the common tags.
    custom_narrators: Vec<String>,
    custom_series: Option<String>,
    custom_series_part: Option<String>,
}

/// Reads one audio file. An error here means the file is unreadable as audio.
pub fn read(path: &Path) -> Result<AudioInfo, String> {
    let tagged = lofty::read_from_path(path).map_err(|e| format!("cannot read audio file: {e}"))?;
    let mut info = AudioInfo {
        duration: Some(tagged.properties().duration()).filter(|d| !d.is_zero()),
        ..AudioInfo::default()
    };

    if let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) {
        read_common_tag(tag, &mut info);
    }

    match tagged.file_type() {
        FileType::Mpeg => read_id3_custom(path, &mut info),
        FileType::Mp4 => read_mp4_custom(path, &mut info),
        _ => {}
    }

    // Identifiers written in the comment or description (`ISBN 978-...`), checksum-validated.
    let free_text = info.metadata.description.clone().unwrap_or_default();
    for found in isbn::find_isbns(&free_text) {
        push_unique_identifier(
            &mut info.metadata.identifiers,
            classify_identifier(Some("isbn"), &found),
        );
    }

    if !info.custom_narrators.is_empty() {
        info.metadata.narrators = std::mem::take(&mut info.custom_narrators);
    }
    if let Some(name) = info.custom_series.take() {
        let index = info
            .custom_series_part
            .take()
            .or_else(|| info.metadata.series.as_ref().and_then(|s| s.index.clone()));
        info.metadata.series = Some(Series { name, index });
    } else if let (Some(part), Some(s)) = (
        info.custom_series_part.take(),
        info.metadata.series.as_mut(),
    ) {
        s.index = Some(part);
    }
    info.metadata.duration = info.duration;
    Ok(info)
}

fn text(tag: &Tag, key: ItemKey) -> Option<String> {
    tag.get_strings(key)
        .map(str::trim)
        .find(|s| !s.is_empty())
        .map(str::to_string)
}

fn people(tag: &Tag, key: ItemKey) -> Vec<String> {
    tag.get_strings(key)
        .flat_map(|s| s.split([';', '\0']))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

fn read_common_tag(tag: &Tag, info: &mut AudioInfo) {
    info.album = text(tag, ItemKey::AlbumTitle);
    info.track_title = text(tag, ItemKey::TrackTitle);
    info.track = tag.track();
    info.disc = tag.disk();

    let m = &mut info.metadata;
    m.title = info.album.clone().or_else(|| info.track_title.clone());
    let mut authors = people(tag, ItemKey::AlbumArtist);
    if authors.is_empty() {
        authors = people(tag, ItemKey::TrackArtist);
    }
    m.authors = authors.into_iter().map(Person::author).collect();
    // Many audiobook taggers put the narrator in the composer field.
    m.narrators = people(tag, ItemKey::Composer);
    m.language = text(tag, ItemKey::Language);
    m.description = text(tag, ItemKey::Description).or_else(|| text(tag, ItemKey::Comment));
    m.publisher = text(tag, ItemKey::Publisher).or_else(|| text(tag, ItemKey::Label));
    m.published = tag.date().map(|d| d.to_string());

    // Series: movement name/number is what Audiobookshelf and most taggers use; the content
    // group (`©grp`, TIT1) is only a fallback because it is also used for other things.
    let series_name = text(tag, ItemKey::Movement).or_else(|| text(tag, ItemKey::ContentGroup));
    if let Some(name) = series_name {
        m.series = Some(Series {
            name,
            index: text(tag, ItemKey::MovementNumber),
        });
    }

    let pic = tag
        .get_picture_type(PictureType::CoverFront)
        .or_else(|| tag.pictures().first());
    if let Some(p) = pic {
        info.cover = Some(Cover {
            mime: p
                .mime_type()
                .map_or_else(|| "image/jpeg".to_string(), |m| m.as_str().to_string()),
            source: CoverSource::Bytes(p.data().to_vec()),
        });
    }
}

/// `TXXX:ASIN`, `TXXX:ISBN`, `TXXX:NARRATOR` and friends.
fn read_id3_custom(path: &Path, info: &mut AudioInfo) {
    let Ok(file) = File::open(path) else { return };
    let opts = ParseOptions::new()
        .read_properties(false)
        .read_cover_art(false);
    let Ok(mpeg) = MpegFile::read_from(&mut BufReader::new(file), opts) else {
        return;
    };
    let Some(tag) = mpeg.id3v2() else { return };
    for frame in tag {
        let Frame::UserText(f) = frame else { continue };
        apply_custom(&f.description, &f.content, info);
    }
}

fn read_mp4_custom(path: &Path, info: &mut AudioInfo) {
    use mp4ameta::{Fourcc, FreeformIdent};
    let Ok(tag) = mp4ameta::Tag::read_from_path(path) else {
        return;
    };
    for name in [
        "ASIN",
        "ISBN",
        "NARRATOR",
        "SERIES",
        "SERIES-PART",
        "series-part",
    ] {
        let ident = FreeformIdent::new_borrowed("com.apple.iTunes", name);
        for value in tag.strings_of(&ident) {
            apply_custom(name, value, info);
        }
    }
    // Audible-style narrator atom.
    for value in tag.strings_of(&Fourcc(*b"\xa9nrt")) {
        apply_custom("NARRATOR", value, info);
    }
    info.metadata.chapters = tag
        .chapters()
        .iter()
        .map(|c| Chapter {
            title: c.title.clone(),
            start: c.start,
        })
        .collect();
}

fn apply_custom(name: &str, value: &str, info: &mut AudioInfo) {
    let value = value.trim();
    if value.is_empty() {
        return;
    }
    let ids = &mut info.metadata.identifiers;
    match name.to_ascii_uppercase().as_str() {
        "ASIN" | "AUDIBLE_ASIN" | "MOBI-ASIN" => {
            push_unique_identifier(ids, classify_identifier(Some("asin"), value))
        }
        "ISBN" => push_unique_identifier(ids, classify_identifier(Some("isbn"), value)),
        "NARRATOR" | "NARRATED BY" | "READER" => info.custom_narrators.extend(
            value
                .split([';', '\0'])
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string),
        ),
        "SERIES" => info.custom_series = Some(value.to_string()),
        "SERIES-PART" => info.custom_series_part = Some(value.to_string()),
        _ => {}
    }
}
