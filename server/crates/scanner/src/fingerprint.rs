//! File fingerprint: size + hash of the first and last 64 KB (ADR 0004).
//!
//! The fingerprint depends only on the content, so renaming or moving a file keeps it.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

/// How many bytes are hashed at each end of the file.
pub const CHUNK: u64 = 64 * 1024;

/// `"{size}-{blake3 hex}"` of the file size followed by its first and last 64 KB.
///
/// Files of 128 KB or less are hashed whole. The size is part of the result (and of the hash
/// input) so that two files with the same ends but different lengths never collide.
pub fn fingerprint(path: impl AsRef<Path>) -> io::Result<String> {
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    let mut hasher = blake3::Hasher::new();
    hasher.update(&size.to_le_bytes());

    let head_len = size.min(CHUNK);
    hash_range(&mut file, &mut hasher, 0, head_len)?;
    if size > CHUNK {
        // Skip the overlap when the file is shorter than two chunks.
        let tail_start = (size - CHUNK).max(CHUNK);
        hash_range(&mut file, &mut hasher, tail_start, size - tail_start)?;
    }
    Ok(format!("{size}-{}", hasher.finalize().to_hex()))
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
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "file changed while it was being fingerprinted",
        ));
    }
    hasher.update(&buf);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn write(dir: &Path, name: &str, data: &[u8]) -> std::path::PathBuf {
        let p = dir.join(name);
        fs::write(&p, data).unwrap();
        p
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
        assert!(fingerprint(&empty).unwrap().starts_with("0-"));
        let small = write(dir.path(), "small", b"hello");
        assert!(fingerprint(&small).unwrap().starts_with("5-"));
        // Between one and two chunks: no byte is hashed twice, none is skipped.
        let mid = write(dir.path(), "mid", &vec![1u8; 100_000]);
        assert!(fingerprint(&mid).unwrap().starts_with("100000-"));
    }

    #[test]
    fn missing_file_is_an_error() {
        assert!(fingerprint("/nonexistent/file").is_err());
    }
}
