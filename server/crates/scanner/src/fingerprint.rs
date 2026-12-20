//! File fingerprint: how the library recognises a file after it was moved, renamed or (for MP3)
//! re-tagged (ADR 0004).
//!
//! The fingerprint depends only on content, never on the path. Format, version 2:
//!
//! * `v2:{size}-{hash}`: every format except MP3. `size` is the file size; `hash` is the blake3 of
//!   the size and the first and last 64 KB.
//! * `v2:mp3:{size}-{hash}`: files named `.mp3`. The ID3v2 tag at the start and the ID3v1 /
//!   APEv2 tags at the end are left out, so `size` is the size of the audio payload and the hash
//!   covers the first and last 64 KB of the payload. Editing the tags of an MP3 (or adding the
//!   first tag to an untagged one) therefore keeps its fingerprint.
//!
//! The `v2:` prefix says which scheme made the value: when the scheme changes again the prefix
//! changes too, and old values can be told apart from new ones instead of silently never
//! matching. Re-muxing an M4B or re-encoding any file changes the content and so the fingerprint.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

/// How many bytes are hashed at each end of the file (or of the MP3 payload).
pub const CHUNK: u64 = 64 * 1024;

/// Version prefix of the fingerprints this module produces.
pub const VERSION: &str = "v2";

/// Fingerprint of the file at `path`, reading its size from the file system itself.
///
/// The scanner already knows the size from its own metadata read and uses [`fingerprint_sized`]
/// so that one size is used for the whole file; this is the convenience form.
pub fn fingerprint(path: impl AsRef<Path>) -> io::Result<String> {
    let path = path.as_ref();
    let size = std::fs::metadata(path)?.len();
    fingerprint_sized(path, size)
}

/// Fingerprint of the file at `path`, which the caller measured at `size` bytes. If the file is
/// shorter than `size` by the time it is read, that is an error ("changed while it was being
/// fingerprinted"); bytes beyond `size` are ignored, so the result always matches the size the
/// caller reports.
pub fn fingerprint_sized(path: impl AsRef<Path>, size: u64) -> io::Result<String> {
    let path = path.as_ref();
    let mut file = File::open(path)?;
    if is_mp3(path) {
        let (start, len) = mp3_payload(&mut file, size)?;
        let hash = hash_payload(&mut file, start, len, b"mp3-payload")?;
        return Ok(format!("{VERSION}:mp3:{len}-{hash}"));
    }
    let hash = hash_payload(&mut file, 0, size, b"raw")?;
    Ok(format!("{VERSION}:{size}-{hash}"))
}

fn is_mp3(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("mp3"))
}

/// Where the audio of an MP3 starts and how long it is. A file without tags, or with tags that
/// look wrong (longer than the file, say), is all payload: it is still fingerprinted as an MP3,
/// so that adding the first tag to an untagged file keeps its identity.
fn mp3_payload(file: &mut File, size: u64) -> io::Result<(u64, u64)> {
    let mut start = 0u64;
    let mut end = size;

    // ID3v2 at the start: 10-byte header, syncsafe size, optional 10-byte footer. Some files
    // carry two tags back to back; a few rounds are enough.
    for _ in 0..4 {
        if end.saturating_sub(start) < 10 {
            break;
        }
        let mut header = [0u8; 10];
        read_at(file, start, &mut header)?;
        if &header[..3] != b"ID3" || header[3] == 0xFF || header[4] == 0xFF {
            break;
        }
        if header[6..10].iter().any(|b| b & 0x80 != 0) {
            break; // not a valid syncsafe size
        }
        let body = header[6..10]
            .iter()
            .fold(0u64, |acc, b| (acc << 7) | u64::from(*b));
        let footer = if header[5] & 0x10 != 0 { 10 } else { 0 };
        let next = start + 10 + body + footer;
        if next > end {
            return Ok((0, size)); // tag claims to be longer than the file: do not trust it
        }
        start = next;
    }

    // ID3v1 (last 128 bytes) and APEv2 (footer just before it) at the end.
    if end - start >= 128 {
        let mut tag = [0u8; 3];
        read_at(file, end - 128, &mut tag)?;
        if &tag == b"TAG" {
            end -= 128;
        }
    }
    if end - start >= 32 {
        let mut footer = [0u8; 32];
        read_at(file, end - 32, &mut footer)?;
        if &footer[..8] == b"APETAGEX" {
            let tag_size = u64::from(u32::from_le_bytes(footer[12..16].try_into().unwrap()));
            let flags = u32::from_le_bytes(footer[20..24].try_into().unwrap());
            // `tag_size` counts the items and the footer; a header, if present, comes on top.
            let total = tag_size + if flags & (1 << 31) != 0 { 32 } else { 0 };
            if (32..=end - start).contains(&total) {
                end -= total;
            }
        }
    }

    if end <= start {
        return Ok((0, size)); // nothing but tags: hash the file as it is
    }
    Ok((start, end - start))
}

fn read_at(file: &mut File, pos: u64, buf: &mut [u8]) -> io::Result<()> {
    file.seek(SeekFrom::Start(pos))?;
    file.read_exact(buf).map_err(changed_while_reading)
}

fn changed_while_reading(e: io::Error) -> io::Error {
    if e.kind() == io::ErrorKind::UnexpectedEof {
        io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "file changed while it was being fingerprinted",
        )
    } else {
        e
    }
}

/// Hash of `len`, then the first and last [`CHUNK`] bytes of the `len` bytes at `start`.
/// `domain` keeps the two schemes from ever producing the same hash for the same bytes.
fn hash_payload(file: &mut File, start: u64, len: u64, domain: &[u8]) -> io::Result<String> {
    let mut hasher = blake3::Hasher::new();
    hasher.update(domain);
    hasher.update(&len.to_le_bytes());
    hash_range(file, &mut hasher, start, len.min(CHUNK))?;
    if len > CHUNK {
        // Skip the overlap when the payload is shorter than two chunks.
        let tail_start = (len - CHUNK).max(CHUNK);
        hash_range(file, &mut hasher, start + tail_start, len - tail_start)?;
    }
    Ok(hasher.finalize().to_hex().to_string())
}

fn hash_range(
    file: &mut File,
    hasher: &mut blake3::Hasher,
    start: u64,
    len: u64,
) -> io::Result<()> {
    file.seek(SeekFrom::Start(start))?;
    let mut buf = Vec::with_capacity(len as usize);
    file.take(len).read_to_end(&mut buf)?;
    if (buf.len() as u64) != len {
        return Err(changed_while_reading(io::ErrorKind::UnexpectedEof.into()));
    }
    hasher.update(&buf);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    fn write(dir: &Path, name: &str, data: &[u8]) -> PathBuf {
        let p = dir.join(name);
        fs::write(&p, data).unwrap();
        p
    }

    /// A syncsafe-size ID3v2.3 tag with `body` bytes of padding.
    fn id3v2(body: usize, footer: bool) -> Vec<u8> {
        let mut t = b"ID3\x03\x00".to_vec();
        t.push(if footer { 0x10 } else { 0 });
        t.extend_from_slice(&[
            ((body >> 21) & 0x7f) as u8,
            ((body >> 14) & 0x7f) as u8,
            ((body >> 7) & 0x7f) as u8,
            (body & 0x7f) as u8,
        ]);
        t.extend(std::iter::repeat_n(b'x', body));
        if footer {
            t.extend_from_slice(b"3DI\x03\x00\x10\0\0\0\0");
        }
        t
    }

    fn id3v1() -> Vec<u8> {
        let mut t = vec![0u8; 128];
        t[..3].copy_from_slice(b"TAG");
        t[3..8].copy_from_slice(b"title");
        t
    }

    fn ape(items: usize, with_header: bool) -> Vec<u8> {
        let tag_size = (items + 32) as u32;
        let flags: u32 = if with_header { 1 << 31 } else { 0 };
        let mut footer = b"APETAGEX".to_vec();
        footer.extend_from_slice(&2000u32.to_le_bytes());
        footer.extend_from_slice(&tag_size.to_le_bytes());
        footer.extend_from_slice(&1u32.to_le_bytes());
        footer.extend_from_slice(&flags.to_le_bytes());
        footer.extend_from_slice(&[0u8; 8]);
        let mut out = Vec::new();
        if with_header {
            out.extend_from_slice(&footer); // same layout, header flag set
        }
        out.extend(std::iter::repeat_n(b'i', items));
        out.extend_from_slice(&footer);
        out
    }

    fn audio() -> Vec<u8> {
        (0..300_000u32)
            .map(|i| (i.wrapping_mul(31) >> 3) as u8)
            .collect()
    }

    #[test]
    fn same_content_same_fingerprint_after_rename_and_move() {
        let dir = tempfile::tempdir().unwrap();
        let data: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
        let a = write(dir.path(), "a.bin", &data);
        let before = fingerprint(&a).unwrap();
        fs::create_dir(dir.path().join("sub")).unwrap();
        let b = dir.path().join("sub/renamed.bin");
        fs::rename(&a, &b).unwrap();
        assert_eq!(before, fingerprint(&b).unwrap());
    }

    #[test]
    fn the_format_is_versioned() {
        let dir = tempfile::tempdir().unwrap();
        let a = write(dir.path(), "a.bin", b"hello");
        let fp = fingerprint(&a).unwrap();
        assert!(fp.starts_with("v2:5-"), "{fp}");
        let m = write(
            dir.path(),
            "a.mp3",
            &[&id3v2(50, false)[..], &audio()].concat(),
        );
        let fp = fingerprint(&m).unwrap();
        assert!(fp.starts_with("v2:mp3:300000-"), "{fp}");
    }

    #[test]
    fn middle_changes_are_ignored_but_ends_and_size_count() {
        let dir = tempfile::tempdir().unwrap();
        let mut data = vec![7u8; 400_000];
        let a = write(dir.path(), "a", &data);
        let base = fingerprint(&a).unwrap();

        data[200_000] = 9; // far from both ends
        let b = write(dir.path(), "b", &data);
        assert_eq!(base, fingerprint(&b).unwrap());

        data[10] = 1; // inside the first 64 KB
        let c = write(dir.path(), "c", &data);
        assert_ne!(base, fingerprint(&c).unwrap());

        let mut data = vec![7u8; 400_000];
        data[399_999] = 1; // inside the last 64 KB
        let d = write(dir.path(), "d", &data);
        assert_ne!(base, fingerprint(&d).unwrap());

        let e = write(dir.path(), "e", &vec![7u8; 400_001]);
        assert_ne!(base, fingerprint(&e).unwrap());
    }

    #[test]
    fn small_and_empty_files_work() {
        let dir = tempfile::tempdir().unwrap();
        let empty = write(dir.path(), "empty", b"");
        assert!(fingerprint(&empty).unwrap().starts_with("v2:0-"));
        let small = write(dir.path(), "small", b"hello");
        assert!(fingerprint(&small).unwrap().starts_with("v2:5-"));
        // Between one and two chunks: no byte is hashed twice, none is skipped.
        let mid = write(dir.path(), "mid", &vec![1u8; 100_000]);
        assert!(fingerprint(&mid).unwrap().starts_with("v2:100000-"));
    }

    #[test]
    fn missing_file_is_an_error() {
        assert!(fingerprint("/nonexistent/file").is_err());
    }

    #[test]
    fn a_file_shorter_than_the_given_size_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let a = write(dir.path(), "a.bin", b"hello");
        let e = fingerprint_sized(&a, 500).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::UnexpectedEof);
        assert!(e.to_string().contains("changed"), "{e}");
    }

    #[test]
    fn retagging_an_mp3_keeps_the_fingerprint() {
        let dir = tempfile::tempdir().unwrap();
        let audio = audio();
        let plain = write(dir.path(), "plain.mp3", &audio);
        let small_tag = write(
            dir.path(),
            "small.mp3",
            &[&id3v2(100, false)[..], &audio].concat(),
        );
        let big_tag = write(
            dir.path(),
            "big.mp3",
            &[&id3v2(70_000, true)[..], &audio, &id3v1()].concat(),
        );
        let ape_tag = write(
            dir.path(),
            "ape.mp3",
            &[&id3v2(10, false)[..], &audio, &ape(300, true)].concat(),
        );
        let ape_and_v1 = write(
            dir.path(),
            "ape1.mp3",
            &[&audio[..], &ape(40, false)[..], &id3v1()].concat(),
        );
        let base = fingerprint(&plain).unwrap();
        for p in [&small_tag, &big_tag, &ape_tag, &ape_and_v1] {
            assert_eq!(base, fingerprint(p).unwrap(), "{p:?}");
        }
        // The extension decides the scheme, but the same bytes under another name differ.
        let renamed = dir.path().join("big.bin");
        fs::copy(&big_tag, &renamed).unwrap();
        assert_ne!(base, fingerprint(&renamed).unwrap());
    }

    #[test]
    fn different_mp3_audio_gives_a_different_fingerprint() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = audio();
        let one = write(dir.path(), "1.mp3", &[&id3v2(20, false)[..], &a].concat());
        a[5] ^= 0xff; // inside the first 64 KB of the payload
        let two = write(dir.path(), "2.mp3", &[&id3v2(20, false)[..], &a].concat());
        assert_ne!(fingerprint(&one).unwrap(), fingerprint(&two).unwrap());
        let mut b = audio();
        b.push(0);
        let three = write(dir.path(), "3.mp3", &[&id3v2(20, false)[..], &b].concat());
        assert_ne!(fingerprint(&one).unwrap(), fingerprint(&three).unwrap());
    }

    #[test]
    fn broken_mp3_tags_fall_back_to_hashing_the_whole_file() {
        let dir = tempfile::tempdir().unwrap();
        // The tag claims 1 GB in a 1 KB file.
        let mut bad = b"ID3\x03\x00\x00\x7f\x7f\x7f\x7f".to_vec();
        bad.extend_from_slice(&[1u8; 1000]);
        let p = write(dir.path(), "bad.mp3", &bad);
        let fp = fingerprint(&p).unwrap();
        assert!(fp.starts_with("v2:mp3:1010-"), "{fp}");
        // Only a tag and nothing else, and a tiny file.
        let only_tag = write(dir.path(), "tag.mp3", &id3v2(5, false));
        assert!(fingerprint(&only_tag).unwrap().starts_with("v2:mp3:15-"));
        let tiny = write(dir.path(), "tiny.mp3", b"ID3");
        assert!(fingerprint(&tiny).unwrap().starts_with("v2:mp3:3-"));
    }
}
