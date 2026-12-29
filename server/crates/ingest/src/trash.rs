//! Deleting books (ADR 0030): the only code of the server that changes a library folder.
//!
//! A deleted file moves to `<library>/.moreader-trash/<entry>/<its old path>` and can be restored
//! for [`KEEP_SECS`]. Scans never look in there (a hidden name).
//!
//! What keeps this safe:
//! - Nothing happens in a library whose `allow_delete` is off, not even emptying its trash.
//! - Only files the database knows are touched, one by one, and only if they still look as the
//!   last scan saw them. No folder is ever deleted with something in it.
//! - Every path is walked from the library folder down through real folders only (no `..`, no
//!   symlink).
//! - Files are renamed, never copied and never over another file.
//! - The database says "in the trash" (on the disk, not only in memory) *before* a file moves there,
//!   and forgets an entry only *after* its files are back or deleted.
//! - A deletion that stopped half way (the server died) is never finished later: an entry with a
//!   file that is still in its place, or whose item a scan took out of the trash because of one,
//!   is not deleted for good but put back, by the daily clean-up or by hand.
//! - Files that cannot be found are not taken for deleted, unless an admin deletes that very entry:
//!   the folder of the library may have been changed or not be mounted.
//!
//! The caller holds the scan lock: none of this may run beside a scan or another of these.

use std::io;
use std::path::{Component, Path, PathBuf};

use db::Db;
use db::items::Purged;
use db::libraries::Library;
use db::trash::{Entry, FileToTrash};

/// The folder in the library that holds the deleted files.
pub const TRASH_DIR: &str = ".moreader-trash";

/// How long a deleted item can be restored.
pub const KEEP_SECS: i64 = 30 * 24 * 60 * 60;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Db(#[from] db::Error),
    #[error("there is no such item or entry")]
    NotFound,
    /// `allow_delete` is off.
    #[error("the library {0:?} does not allow deleting files")]
    NotAllowed(String),
    /// The server may not write there: a read-only mount, or permissions.
    #[error("the library folder cannot be written to: {0}")]
    NotWritable(String),
    /// The library folder is not there, or empty (not mounted).
    #[error("the library folder {0} is not available")]
    Unavailable(String),
    /// A stored path that leads out of the library, or through a symlink.
    #[error("{0} is not a plain path inside the library folder")]
    Unsafe(String),
    #[error("{0} is not on disk any more")]
    FileMissing(String),
    #[error("{0} has changed since the last scan")]
    FileChanged(String),
    /// A comic made of a folder of loose images: this never deletes folders.
    #[error("{0} is a folder")]
    IsFolder(String),
    #[error("there is another file at {0}")]
    PathTaken(String),
    /// The file is on another file system (dataset) than the library folder.
    #[error("{0} is on another file system than the library folder")]
    OtherFilesystem(String),
    /// A file of the entry never left its place, or belongs to a book that is in the library
    /// again: deleting would damage that book.
    #[error("a part of {0:?} is still in the library")]
    InLibrary(String),
    /// None of the entry's files are in the trash folder.
    #[error("the files are not in the trash folder any more")]
    FilesGone,
    #[error("{path}: {source}")]
    Io { path: String, source: io::Error },
    #[error("the task failed: {0}")]
    Task(#[from] tokio::task::JoinError),
}

pub type Result<T> = std::result::Result<T, Error>;

fn io_error(path: impl AsRef<Path>, source: io::Error) -> Error {
    let path = path.as_ref().to_string_lossy().into_owned();
    match source.kind() {
        io::ErrorKind::ReadOnlyFilesystem | io::ErrorKind::PermissionDenied => {
            Error::NotWritable(format!("{path}: {source}"))
        }
        io::ErrorKind::CrossesDevices => Error::OtherFilesystem(path),
        _ => Error::Io { path, source },
    }
}

fn is_not_found(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::NotFound
}

async fn blocking<T: Send + 'static>(
    job: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    tokio::task::spawn_blocking(job).await?
}

// ---------------------------------------------------------------------------------------------
// The file system (blocking)
// ---------------------------------------------------------------------------------------------

/// The real library folder.
fn open_root(root: &str) -> Result<PathBuf> {
    std::fs::canonicalize(root).map_err(|_| Error::Unavailable(root.to_owned()))
}

/// Where the file `relative` is under `base`, which exists: every folder on the way must be a
/// real one. With `create`, folders that do not exist are made. `Ok(None)`: a folder on the way
/// does not exist.
fn walk(base: &Path, relative: &str, create: bool) -> Result<Option<PathBuf>> {
    let unsafe_path = || Error::Unsafe(relative.to_owned());
    let mut names = Vec::new();
    for component in Path::new(relative).components() {
        match component {
            Component::Normal(name) => names.push(name),
            _ => return Err(unsafe_path()),
        }
    }
    let Some(file) = names.pop() else {
        return Err(unsafe_path());
    };
    let mut at = base.to_path_buf();
    for name in names {
        at.push(name);
        match at.symlink_metadata() {
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => return Err(unsafe_path()),
            Err(e) if is_not_found(&e) && create => {
                std::fs::create_dir(&at).map_err(|e| io_error(&at, e))?;
            }
            Err(e) if is_not_found(&e) => return Ok(None),
            Err(e) => return Err(io_error(&at, e)),
        }
    }
    Ok(Some(at.join(file)))
}

/// Is there anything at `path` (a dangling symlink too)?
fn exists(path: &Path) -> Result<bool> {
    match path.symlink_metadata() {
        Ok(_) => Ok(true),
        Err(e) if is_not_found(&e) => Ok(false),
        Err(e) => Err(io_error(path, e)),
    }
}

/// Rename `from` to `to`, never over something that is there.
fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
    use rustix::fs::{CWD, RenameFlags, renameat_with};
    use rustix::io::Errno;
    match renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE) {
        // This file system cannot say "only if it does not exist": look first.
        Err(Errno::INVAL | Errno::NOSYS | Errno::OPNOTSUPP) => match to.symlink_metadata() {
            Err(e) if is_not_found(&e) => std::fs::rename(from, to),
            Err(e) => Err(e),
            Ok(_) => Err(io::ErrorKind::AlreadyExists.into()),
        },
        other => other.map_err(Into::into),
    }
}

/// The trash folder of the library, which must be a real folder; `None` if there is none.
fn trash_dir(root: &Path) -> Result<Option<PathBuf>> {
    let dir = root.join(TRASH_DIR);
    match dir.symlink_metadata() {
        Ok(meta) if meta.is_dir() => Ok(Some(dir)),
        Ok(_) => Err(Error::Unsafe(TRASH_DIR.to_owned())),
        Err(e) if is_not_found(&e) => Ok(None),
        Err(e) => Err(io_error(&dir, e)),
    }
}

fn make_trash_dir(root: &Path) -> Result<PathBuf> {
    if let Some(dir) = trash_dir(root)? {
        return Ok(dir);
    }
    let dir = root.join(TRASH_DIR);
    std::fs::create_dir(&dir).map_err(|e| io_error(&dir, e))?;
    Ok(dir)
}

/// The folder of an entry in the trash folder, which must be a real folder; `None` if there is none.
fn entry_dir(trash: &Path, dir: &str) -> Result<Option<PathBuf>> {
    let folder = trash.join(dir);
    match folder.symlink_metadata() {
        Ok(meta) if meta.is_dir() => Ok(Some(folder)),
        Ok(_) => Err(Error::Unsafe(format!("{TRASH_DIR}/{dir}"))),
        Err(e) if is_not_found(&e) => Ok(None),
        Err(e) => Err(io_error(&folder, e)),
    }
}

/// Is there anything at the relative path `file` under `base`?
fn has(base: &Path, file: &str) -> Result<bool> {
    match walk(base, file, false)? {
        Some(path) => exists(&path),
        None => Ok(false),
    }
}

/// Remove a folder if it is empty.
fn tidy(dir: &Path) {
    // Fails when there is something in it, which is the point.
    let _ = std::fs::remove_dir(dir);
}

/// Remove the folders in the entry's folder that held `files`, the entry's folder and the trash
/// folder, as far as they are empty.
fn tidy_entry(trash: &Path, entry: &Path, files: &[String]) {
    for file in files {
        let mut folder = Path::new(file).parent();
        while let Some(f) = folder.filter(|f| !f.as_os_str().is_empty()) {
            tidy(&entry.join(f));
            folder = f.parent();
        }
    }
    tidy(entry);
    tidy(trash);
}

/// The file can go to the trash: it is there, it is a file, and it is the one the scan saw.
fn check_file(root: &Path, file: &FileToTrash) -> Result<PathBuf> {
    let missing = || Error::FileMissing(file.path.clone());
    let path = walk(root, &file.path, false)?.ok_or_else(missing)?;
    if file.path.split('/').next() == Some(TRASH_DIR) {
        return Err(Error::Unsafe(file.path.clone()));
    }
    // Of the file a symlink leads to, as the scan did. Only the link itself would move.
    let meta = match std::fs::metadata(&path) {
        Ok(meta) => meta,
        Err(e) if is_not_found(&e) => return Err(missing()),
        Err(e) => return Err(io_error(&path, e)),
    };
    if meta.is_dir() {
        return Err(Error::IsFolder(file.path.clone()));
    }
    let stat = scanner::FileStat::of(&meta);
    if !meta.is_file()
        || i64::try_from(stat.size) != Ok(file.size)
        || file.mtime_ns.is_some_and(|t| t != stat.mtime_ns)
    {
        return Err(Error::FileChanged(file.path.clone()));
    }
    Ok(path)
}

/// Move `files` (relative paths) from `from` to `to`, all or none. `Err((error, undone))`:
/// `undone` is false when a file that had moved could not be moved back.
fn move_all(from: &Path, to: &Path, files: &[String]) -> std::result::Result<(), (Error, bool)> {
    let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut one = |file: &String| -> Result<()> {
        let source = walk(from, file, false)?.ok_or_else(|| Error::FileMissing(file.clone()))?;
        let target = walk(to, file, true)?.ok_or_else(|| Error::Unsafe(file.clone()))?;
        rename_new(&source, &target).map_err(|e| match e.kind() {
            io::ErrorKind::AlreadyExists => Error::PathTaken(file.clone()),
            io::ErrorKind::NotFound => Error::FileMissing(file.clone()),
            _ => io_error(&source, e),
        })?;
        moved.push((source, target));
        Ok(())
    };
    let Some(error) = files.iter().find_map(|f| one(f).err()) else {
        return Ok(());
    };
    let mut undone = true;
    for (source, target) in moved.iter().rev() {
        if let Err(e) = rename_new(target, source) {
            undone = false;
            tracing::error!(
                from = %target.display(), to = %source.display(), error = %e,
                "cannot move a file back"
            );
        }
    }
    Err((error, undone))
}

// ---------------------------------------------------------------------------------------------
// What the API and the daily purge do
// ---------------------------------------------------------------------------------------------

/// Can the server create, and so move, files in this library folder? What to ask before
/// `allow_delete` is turned on.
pub async fn check_writable(root: &str) -> Result<()> {
    let root = root.to_owned();
    blocking(move || {
        let trash = make_trash_dir(&open_root(&root)?)?;
        let probe = trash.join("write-test");
        let made = match std::fs::create_dir(&probe) {
            // Left behind by a server that stopped right here.
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(()),
            other => other,
        };
        let removed = made.and_then(|()| std::fs::remove_dir(&probe));
        tidy(&trash);
        removed.map_err(|e| io_error(&probe, e))
    })
    .await
}

async fn library_of(db: &Db, library_id: i64) -> Result<Library> {
    let library = db::libraries::get(db, library_id)
        .await?
        .ok_or(Error::NotFound)?;
    if !library.allow_delete {
        return Err(Error::NotAllowed(library.name));
    }
    Ok(library)
}

/// Put items in the trash, all or none. Returns the ids of the new entries, in the order of the
/// items.
pub async fn delete_items(db: &Db, items: &[i64], user_id: i64, now: i64) -> Result<Vec<i64>> {
    // Everything that can be known beforehand, before anything moves.
    let mut plan = Vec::new();
    for &item_id in items {
        let item = db::items::get(db, item_id)
            .await?
            .filter(|i| i.trashed_at.is_none())
            .ok_or(Error::NotFound)?;
        let library = library_of(db, item.library_id).await?;
        let files = db::trash::files_to_trash(db, item_id).await?;
        let (root, checked) = (library.root.clone(), files.clone());
        blocking(move || {
            let root = open_root(&root)?;
            checked
                .iter()
                .try_for_each(|f| check_file(&root, f).map(|_| ()))
        })
        .await?;
        plan.push((item_id, library, files));
    }

    let mut entries = Vec::new();
    for (item_id, library, files) in &plan {
        match delete_item(db, *item_id, library, files, user_id, now).await {
            Ok(id) => entries.push(id),
            Err(e) => {
                for &id in entries.iter().rev() {
                    if let Err(e) = restore(db, id, now).await {
                        tracing::error!(entry = id, error = %e, "cannot undo a deletion");
                    }
                }
                return Err(e);
            }
        }
    }
    Ok(entries)
}

async fn delete_item(
    db: &Db,
    item_id: i64,
    library: &Library,
    files: &[FileToTrash],
    user_id: i64,
    now: i64,
) -> Result<i64> {
    let paths: Vec<String> = files.iter().map(|f| f.path.clone()).collect();
    let root = library.root.clone();
    // A folder of its own, also when the database was put back to an older copy.
    let dir = blocking(move || {
        let trash = make_trash_dir(&open_root(&root)?)?;
        for n in 0..1000 {
            let name = format!("{now}-{item_id}-{n}");
            match std::fs::create_dir(trash.join(&name)) {
                Ok(()) => return Ok(name),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(io_error(trash.join(&name), e)),
            }
        }
        Err(Error::PathTaken(TRASH_DIR.to_owned()))
    })
    .await?;

    let added = db::trash::add(db, item_id, &dir, files, user_id, now).await;
    let root = library.root.clone();
    let entry_id = match added {
        Ok(Some(id)) => id,
        other => {
            blocking(move || {
                let trash = open_root(&root)?.join(TRASH_DIR);
                tidy_entry(&trash, &trash.join(&dir), &[]);
                Ok(())
            })
            .await?;
            return Err(other.err().map_or(Error::NotFound, Error::Db));
        }
    };
    // On the disk before the files move: after a power cut nobody would know what they are.
    if let Err(e) = db.sync_to_disk().await {
        db::trash::restore(db, entry_id, &paths, now).await?;
        blocking(move || {
            let trash = open_root(&root)?.join(TRASH_DIR);
            tidy_entry(&trash, &trash.join(&dir), &[]);
            Ok(())
        })
        .await?;
        return Err(e.into());
    }
    let (moving, entry_dir) = (paths.clone(), dir.clone());
    let moved = tokio::task::spawn_blocking(move || {
        let root = open_root(&root).map_err(|e| (e, true))?;
        let trash = root.join(TRASH_DIR);
        let entry = trash.join(&entry_dir);
        let moved = move_all(&root, &entry, &moving);
        if moved.is_err() {
            tidy_entry(&trash, &entry, &moving);
        }
        moved
    })
    .await?;
    match moved {
        Ok(()) => {
            tracing::info!(
                library = %library.name, item_id, files = paths.len(), dir,
                "a book was put in the trash"
            );
            Ok(entry_id)
        }
        Err((e, undone)) => {
            // Otherwise the entry stays, with the files that are still in its folder.
            if undone {
                db::trash::restore(db, entry_id, &paths, now).await?;
            }
            Err(e)
        }
    }
}

/// Move the files of an entry back to where they were, and take its item out of the trash.
/// Returns the entry as it was. Ask for a scan of its library afterwards: it sorts out what
/// changed meanwhile.
pub async fn restore(db: &Db, entry_id: i64, now: i64) -> Result<Entry> {
    let entry = db::trash::get(db, entry_id).await?.ok_or(Error::NotFound)?;
    let library = library_of(db, entry.library_id).await?;
    let all: Vec<String> = entry.files.iter().map(|f| f.path.clone()).collect();

    let (root, dir, files) = (library.root.clone(), entry.dir.clone(), all.clone());
    // `(moved, back)`: the files moved now, and all that are where they were.
    let (moved, back) = blocking(move || {
        let root = open_root(&root)?;
        let folder = match trash_dir(&root)? {
            Some(trash) => entry_dir(&trash, &dir)?,
            None => None,
        };
        let (mut to_move, mut back) = (Vec::new(), Vec::new());
        for file in &files {
            let in_trash = match &folder {
                Some(folder) => has(folder, file)?,
                None => false,
            };
            match (in_trash, has(&root, file)?) {
                (true, true) => return Err(Error::PathTaken(file.clone())),
                (true, false) => to_move.push(file.clone()),
                // It never left (the server stopped while deleting), or somebody put it back.
                (false, true) => back.push(file.clone()),
                (false, false) => {}
            }
        }
        if to_move.is_empty() && back.is_empty() && !files.is_empty() {
            return Err(Error::FilesGone);
        }
        if let Some(folder) = &folder {
            move_all(folder, &root, &to_move).map_err(|(e, _)| e)?;
        }
        back.extend(to_move.iter().cloned());
        Ok((to_move, back))
    })
    .await?;

    let stored = db::trash::restore(db, entry_id, &back, now).await;
    let (root, dir) = (library.root.clone(), entry.dir.clone());
    let failed = stored.is_err();
    blocking(move || {
        let root = open_root(&root)?;
        let trash = root.join(TRASH_DIR);
        let folder = trash.join(&dir);
        if failed {
            // The entry is still there: so must its files be.
            return move_all(&root, &folder, &moved).map_err(|(e, _)| e);
        }
        tidy_entry(&trash, &folder, &all);
        Ok(())
    })
    .await?;
    match stored {
        Ok(()) => {
            tracing::info!(library = %library.name, title = %entry.title, "a book was restored");
            Ok(entry)
        }
        Err(db::Error::Conflict) => {
            Err(Error::PathTaken(back.first().cloned().unwrap_or_default()))
        }
        Err(e) => Err(e.into()),
    }
}

/// Who wants an entry deleted for good.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asked {
    /// An admin, for this very entry: also when its files are not in the trash folder any more.
    ForThisOne,
    /// The daily clean-up, or an admin for everything in the trash.
    ForAll,
}

/// Delete the files of an entry for good, then its item (see [`db::trash::purge`]). Of several
/// files, one that is not in the trash folder any more counts as deleted.
pub async fn delete_forever(db: &Db, entry_id: i64, asked: Asked) -> Result<Purged> {
    let entry = db::trash::get(db, entry_id).await?.ok_or(Error::NotFound)?;
    let library = library_of(db, entry.library_id).await?;
    // The item is in the library again, but not with this file.
    let half_back =
        entry.item_id.is_some() && !entry.item_trashed && entry.files.iter().any(|f| f.only_copy);
    if half_back {
        return Err(Error::InLibrary(entry.title));
    }
    let (root, dir) = (library.root.clone(), entry.dir.clone());
    let (title, trashed) = (entry.title.clone(), entry.item_trashed);
    let files: Vec<String> = entry.files.iter().map(|f| f.path.clone()).collect();
    blocking(move || {
        let shown = root;
        let root = open_root(&shown)?;
        let empty = std::fs::read_dir(&root)
            .map_err(|e| io_error(&root, e))?
            .next()
            .is_none();
        if empty && !files.is_empty() {
            // It may be a mount point without its mount.
            return Err(Error::Unavailable(shown));
        }
        let trash = trash_dir(&root)?;
        let folder = match &trash {
            Some(trash) => entry_dir(trash, &dir)?,
            None => None,
        };
        let mut there = Vec::new();
        for file in &files {
            let in_trash = match &folder {
                Some(folder) => has(folder, file)?,
                None => false,
            };
            if in_trash {
                there.push(file.clone());
            } else if trashed && has(&root, file)? {
                // It never left.
                return Err(Error::InLibrary(title));
            }
        }
        if there.is_empty() && !files.is_empty() && asked == Asked::ForAll {
            return Err(Error::FilesGone);
        }
        let (Some(trash), Some(folder)) = (trash, folder) else {
            return Ok(());
        };
        for file in &there {
            let Some(path) = walk(&folder, file, false)? else {
                continue;
            };
            std::fs::remove_file(&path).map_err(|e| io_error(&path, e))?;
        }
        tidy_entry(&trash, &folder, &files);
        Ok(())
    })
    .await?;
    let purged = db::trash::purge(db, entry_id).await?;
    tracing::info!(library = %library.name, title = %entry.title, "a book was deleted for good");
    Ok(purged)
}

/// The daily clean-up. Puts back what was only deleted half way (see the module docs), and deletes
/// for good what has been in the trash for longer than [`KEEP_SECS`] at `now`. Entries of
/// libraries that do not allow deleting (any more) wait. A failure is logged and tried again
/// the next time. Returns how many entries were deleted.
pub async fn clean_up(db: &Db, now: i64) -> db::Result<usize> {
    let mut deleted = 0;
    for entry in db::trash::list(db).await? {
        if !entry.library_allows {
            continue;
        }
        let half = half_deleted(db, &entry).await;
        let result = match half {
            Ok(true) => {
                tracing::warn!(
                    library = %entry.library_name, title = %entry.title,
                    "a book was only partly moved to the trash: putting it back"
                );
                restore(db, entry.id, now).await.map(|_| false)
            }
            Ok(false) if entry.trashed_at < now - KEEP_SECS => {
                delete_forever(db, entry.id, Asked::ForAll)
                    .await
                    .map(|_| true)
            }
            Ok(false) => Ok(false),
            Err(e) => Err(e),
        };
        match result {
            Ok(true) => deleted += 1,
            Ok(false) => {}
            Err(e) => tracing::warn!(
                library = %entry.library_name, title = %entry.title, error = %e,
                "cannot clean up an entry of the trash"
            ),
        }
    }
    Ok(deleted)
}

/// Is a file of the entry where it was, although its item is in the trash, or is its item in the
/// library again without one of the files?
async fn half_deleted(db: &Db, entry: &Entry) -> Result<bool> {
    if entry.item_id.is_none() {
        return Ok(false);
    }
    if !entry.item_trashed {
        return Ok(entry.files.iter().any(|f| f.only_copy));
    }
    let library = library_of(db, entry.library_id).await?;
    let dir = entry.dir.clone();
    let files: Vec<String> = entry.files.iter().map(|f| f.path.clone()).collect();
    blocking(move || {
        let root = open_root(&library.root)?;
        let folder = match trash_dir(&root)? {
            Some(trash) => entry_dir(&trash, &dir)?,
            None => None,
        };
        for file in &files {
            let in_trash = match &folder {
                Some(folder) => has(folder, file)?,
                None => false,
            };
            if !in_trash && has(&root, file)? {
                return Ok(true);
            }
        }
        Ok(false)
    })
    .await
}
