//! The one-time code of the first-run setup (ADR 0019). While there are no users, whoever reaches
//! the port first could otherwise make themselves admin. The server therefore makes a random code
//! at startup, shows it to whoever can read its log or its config folder, and `POST /api/v1/setup`
//! asks for it. A new start makes a new code.

use std::fs::{OpenOptions, Permissions};
use std::io::{self, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use db::{Db, users};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

use crate::password::Redacted;

/// The file in the config folder that holds the code, readable by the server's user only.
pub const SETUP_CODE_FILE: &str = "setup-code.txt";

/// Without look-alikes: no `I`, `L`, `O`, `0` or `1`.
const ALPHABET: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";
/// Three groups of four: about 59 bits, far out of reach of the rate-limited guessing.
const GROUPS: usize = 3;
const GROUP_LEN: usize = 4;

/// A setup code, such as `K7QM-3FXA-9TRD`.
#[derive(Clone)]
pub struct SetupCode {
    text: String,
    file: Option<PathBuf>,
}

// Not derived: the code must not end up in logs or panic messages by accident.
impl std::fmt::Debug for SetupCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SetupCode")
            .field("text", &Redacted)
            .field("file", &self.file)
            .finish()
    }
}

impl SetupCode {
    /// A fresh random code that is not written anywhere.
    pub fn generate() -> Self {
        let text = (0..GROUPS)
            .map(|_| {
                (0..GROUP_LEN)
                    .map(|_| char::from(ALPHABET[rand::random_range(0..ALPHABET.len())]))
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("-");
        Self { text, file: None }
    }

    /// The code itself, to show to the person who runs the server.
    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// The file it was written to, if any.
    pub fn file(&self) -> Option<&Path> {
        self.file.as_deref()
    }

    /// Whether `given` is this code, however it was typed (case, spaces, dashes). Constant time:
    /// the digests are compared, so not even the length shows.
    pub(crate) fn matches(&self, given: &str) -> bool {
        let digest = |text: &str| {
            let plain: String = text
                .chars()
                .filter(char::is_ascii_alphanumeric)
                .map(|c| c.to_ascii_uppercase())
                .collect();
            Sha256::digest(plain.as_bytes())
        };
        digest(given)
            .as_slice()
            .ct_eq(digest(&self.text).as_slice())
            .into()
    }

    /// Write the code to `<dir>/setup-code.txt` with mode 0600.
    fn write_to(&mut self, dir: &Path) -> io::Result<()> {
        let path = dir.join(SETUP_CODE_FILE);
        // A new file, so that an old file's mode or a symlink left there has no say.
        remove_if_there(&path)?;
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)?;
        // The umask may have taken bits away.
        file.set_permissions(Permissions::from_mode(0o600))?;
        writeln!(file, "{}", self.text)?;
        self.file = Some(path);
        Ok(())
    }

    pub(crate) fn delete_file(&self) {
        if let Some(path) = &self.file
            && let Err(e) = remove_if_there(path)
        {
            tracing::warn!(file = %path.display(), error = %e, "cannot delete the used setup code");
        }
    }
}

fn remove_if_there(path: &Path) -> io::Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Call at startup, after the admin of the environment (if any) was created. While there are no
/// users: make a code, write it to `<config_dir>/setup-code.txt` and return it (give it to
/// [`AppState::with_setup_code`](crate::AppState::with_setup_code) and log it). Otherwise delete a
/// file left over from before and return `None`.
pub async fn prepare_setup_code(db: &Db, config_dir: &Path) -> io::Result<Option<SetupCode>> {
    if users::count(db).await.map_err(io::Error::other)? > 0 {
        remove_if_there(&config_dir.join(SETUP_CODE_FILE))?;
        return Ok(None);
    }
    let mut code = SetupCode::generate();
    code.write_to(config_dir)?;
    Ok(Some(code))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_three_groups_of_four_and_differ() {
        let a = SetupCode::generate();
        let groups: Vec<&str> = a.as_str().split('-').collect();
        assert_eq!(groups.len(), 3, "{}", a.as_str());
        for group in groups {
            assert_eq!(group.len(), 4);
            assert!(group.bytes().all(|b| ALPHABET.contains(&b)), "{group}");
        }
        assert_ne!(a.as_str(), SetupCode::generate().as_str());
        assert!(!format!("{a:?}").contains(a.as_str()));
    }

    #[test]
    fn typing_style_does_not_matter_but_every_character_does() {
        let code = SetupCode {
            text: "ABCD-EFGH-JKMN".into(),
            file: None,
        };
        for ok in ["ABCD-EFGH-JKMN", "abcdefghjkmn", " abcd efgh\tjkmn\n"] {
            assert!(code.matches(ok), "{ok:?}");
        }
        for bad in [
            "",
            "ABCD-EFGH",
            "ABCD-EFGH-JKMP",
            "ABCD-EFGH-JKMNA",
            "BBCD-EFGH-JKMN",
        ] {
            assert!(!code.matches(bad), "{bad:?}");
        }
    }

    #[tokio::test]
    async fn the_file_is_private_replaced_and_removed_once_there_are_users() {
        let db = Db::open_in_memory().await.unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(SETUP_CODE_FILE);
        // A world-readable leftover does not keep its mode.
        std::fs::write(&path, "old").unwrap();
        std::fs::set_permissions(&path, Permissions::from_mode(0o644)).unwrap();

        let code = prepare_setup_code(&db, dir.path()).await.unwrap().unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            format!("{}\n", code.as_str())
        );
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        assert_eq!(code.file(), Some(path.as_path()));

        users::create(&db, "a", "hash", db::UserRole::Admin)
            .await
            .unwrap();
        assert!(prepare_setup_code(&db, dir.path()).await.unwrap().is_none());
        assert!(!path.exists());
    }
}
