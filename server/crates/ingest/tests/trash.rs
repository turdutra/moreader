//! Deleting books (ADR 0030): what happens to the files and to the database, with real scans.

mod common;

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;

use common::*;
use db::access::Access;
use db::{UserRole, trash as rows};
use ingest::trash::{self, Asked, Error, KEEP_SECS, TRASH_DIR};

const T: i64 = 1_000_000;

/// A library that allows deleting, scanned, and an admin.
struct Rig {
    env: Env,
    admin: i64,
    _dir: tempfile::TempDir,
}

impl Rig {
    /// `fill` puts the files there.
    async fn new(fill: impl FnOnce(&Path)) -> Self {
        let dir = tempfile::tempdir().unwrap();
        fill(dir.path());
        let env = Env::new(dir.path()).await;
        let rig = Self {
            admin: db::users::create(&env.db, "admin", "hash", UserRole::Admin)
                .await
                .unwrap()
                .id,
            env,
            _dir: dir,
        };
        rig.allow(true).await;
        rig.scan(T).await;
        rig
    }

    async fn allow(&self, yes: bool) {
        db::libraries::update(
            &self.env.db,
            self.env.library.id,
            &db::libraries::LibraryUpdate {
                allow_delete: Some(yes),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    }

    async fn scan(&self, now: i64) -> ingest::IngestSummary {
        let s = self.env.rescan(now).await;
        assert!(s.errors.is_empty(), "{:?}", s.errors);
        s
    }

    async fn item(&self, root_path: &str) -> db::items::Item {
        let items = self.env.items().await;
        items
            .iter()
            .find(|i| i.root_path == root_path)
            .unwrap_or_else(|| panic!("no {root_path} in {items:#?}"))
            .clone()
    }

    async fn delete(&self, item: i64, now: i64) -> trash::Result<Vec<i64>> {
        trash::delete_items(&self.env.db, &[item], self.admin, now).await
    }

    /// The files under the library folder, relative, sorted.
    fn on_disk(&self) -> Vec<String> {
        fn walk(dir: &Path, root: &Path, out: &mut Vec<String>) {
            for entry in fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() && !path.is_symlink() {
                    walk(&path, root, out);
                } else {
                    let rel = path.strip_prefix(root).unwrap();
                    out.push(rel.to_str().unwrap().to_owned());
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.env.root, &self.env.root, &mut out);
        out.sort();
        out
    }

    async fn titles(&self) -> Vec<String> {
        let page = db::works::search(
            &self.env.db,
            &Access::admin(self.admin),
            &Default::default(),
            100,
            0,
        )
        .await
        .unwrap();
        page.works.into_iter().map(|w| w.work.title).collect()
    }

    fn path(&self, rel: &str) -> std::path::PathBuf {
        self.env.root.join(rel)
    }
}

fn two_books(root: &Path) {
    write_epub(&root.join("Ann/One.epub"), "One", "Ann", "", false);
    write_epub(&root.join("Bob/Two.epub"), "Two", "Bob", "", false);
    fs::write(root.join("Ann/notes.txt"), "mine").unwrap();
}

#[tokio::test]
async fn a_book_goes_to_the_trash_and_comes_back_as_it_was() {
    let rig = Rig::new(two_books).await;
    let item = rig.item("Ann/One.epub").await;
    let bytes = fs::read(rig.path("Ann/One.epub")).unwrap();
    db::progress::put(
        &rig.env.db,
        rig.admin,
        item.id,
        &db::progress::NewProgress {
            locator_json: "{}".into(),
            percent: 40.0,
            position_s: None,
            updated_at: T,
            device_id: None,
        },
        T,
    )
    .await
    .unwrap();

    let entries = rig.delete(item.id, T + 10).await.unwrap();
    assert_eq!(rig.titles().await, ["Two"], "out of the catalogue at once");
    let entry = rows::get(&rig.env.db, entries[0]).await.unwrap().unwrap();
    assert_eq!(
        (entry.title.as_str(), entry.trashed_by.as_deref()),
        ("One", Some("admin"))
    );
    let kept = format!("{TRASH_DIR}/{}/Ann/One.epub", entry.dir);
    assert_eq!(
        rig.on_disk(),
        [kept.as_str(), "Ann/notes.txt", "Bob/Two.epub"],
        "moved, and nothing else touched"
    );
    assert!(
        matches!(rig.delete(item.id, T + 11).await, Err(Error::NotFound)),
        "once"
    );

    // Scans do not look into the trash, and the purge of missing items leaves it alone.
    let s = rig.scan(T + 20).await;
    assert!(s.is_noop(), "{s}");
    ingest::purge_missing(&rig.env.db, T + 100).await.unwrap();
    assert_eq!(rig.env.count("items").await, 2);

    trash::restore(&rig.env.db, entries[0], T + 30)
        .await
        .unwrap();
    assert_eq!(
        rig.on_disk(),
        ["Ann/One.epub", "Ann/notes.txt", "Bob/Two.epub"],
        "and the trash folder is gone"
    );
    assert!(!rig.path(TRASH_DIR).exists());
    assert_eq!(fs::read(rig.path("Ann/One.epub")).unwrap(), bytes);
    assert_eq!(rig.titles().await.len(), 2);
    let back = rig.item("Ann/One.epub").await;
    assert_eq!(
        (back.id, back.missing_since, back.trashed_at),
        (item.id, None, None)
    );
    let progress = db::progress::get(&rig.env.db, rig.admin, item.id)
        .await
        .unwrap();
    assert_eq!(progress.unwrap().percent, 40.0);
    assert!(rows::list(&rig.env.db).await.unwrap().is_empty());
    assert!(rig.scan(T + 40).await.is_noop());
}

#[tokio::test]
async fn an_audiobook_goes_as_a_whole_and_its_folder_stays() {
    let rig = Rig::new(|root| {
        copy_fixture(MP3_0, root, MP3_0);
        copy_fixture(MP3_2, root, MP3_2);
        for image in ["cover.jpg", "folder.jpg"] {
            fs::write(root.join(MP3_DIR).join(image), PNG).unwrap();
        }
    })
    .await;
    let item = rig.item(MP3_DIR).await;
    let entry = rig.delete(item.id, T).await.unwrap()[0];
    let entry = rows::get(&rig.env.db, entry).await.unwrap().unwrap();
    assert_eq!(entry.files.len(), 2);
    let left = [
        format!("{MP3_DIR}/cover.jpg"),
        format!("{MP3_DIR}/folder.jpg"),
    ];
    assert_eq!(rig.on_disk()[2..], left);
    // The covers that are left are not a comic.
    assert!(rig.scan(T + 1).await.is_noop());

    trash::delete_forever(&rig.env.db, entry.id, Asked::ForThisOne)
        .await
        .unwrap();
    assert_eq!(rig.on_disk(), left);
    assert_eq!(rig.env.count("items").await, 0);
    assert_eq!(rig.env.count("works").await, 0);
}

#[tokio::test]
async fn what_is_30_days_old_is_deleted_for_good_and_the_journal_keeps_the_book() {
    let rig = Rig::new(two_books).await;
    let one = rig.item("Ann/One.epub").await;
    let two = rig.item("Bob/Two.epub").await;
    db::reviews::upsert(
        &rig.env.db,
        rig.admin,
        one.work_id,
        &db::reviews::NewReview {
            rating_half_stars: Some(8),
            body: "good".into(),
        },
        T,
    )
    .await
    .unwrap();
    rig.delete(one.id, T).await.unwrap();
    rig.delete(two.id, T + 5).await.unwrap();

    // In the trash it is already "gone" for the Journal, and in no catalogue.
    let access = Access::admin(rig.admin);
    assert!(
        !access
            .can_access_work(&rig.env.db, one.work_id)
            .await
            .unwrap()
    );
    assert!(
        access
            .can_access_own_work(&rig.env.db, one.work_id)
            .await
            .unwrap()
    );
    let journal = db::journal::works(&rig.env.db, &access, &[one.work_id, two.work_id])
        .await
        .unwrap();
    assert_eq!(journal.len(), 1);
    assert!(journal[&one.work_id].gone);
    assert_eq!(journal[&one.work_id].kinds, [db::ItemKind::Epub]);

    let expire = |now| trash::clean_up(&rig.env.db, now);
    assert_eq!(expire(T + KEEP_SECS).await.unwrap(), 0);
    assert_eq!(expire(T + KEEP_SECS + 1).await.unwrap(), 1);
    let left = rows::list(&rig.env.db).await.unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].title, "Two");
    assert_eq!(rig.on_disk().len(), 2, "Two in the trash, and the notes");

    let gone = db::works::get(&rig.env.db, one.work_id).await.unwrap();
    assert!(gone.is_some(), "kept for its review");
    assert!(
        access
            .can_access_own_work(&rig.env.db, one.work_id)
            .await
            .unwrap()
    );
    assert_eq!(expire(T + KEEP_SECS + 100).await.unwrap(), 1);
    assert_eq!(rig.env.count("works").await, 1);
    assert_eq!(rig.on_disk(), ["Ann/notes.txt"]);
}

#[tokio::test]
async fn nothing_is_touched_while_the_library_does_not_allow_it() {
    let rig = Rig::new(two_books).await;
    let one = rig.item("Ann/One.epub").await;
    let two = rig.item("Bob/Two.epub").await;
    let entry = rig.delete(one.id, T).await.unwrap()[0];
    rig.allow(false).await;
    let before = rig.on_disk();
    assert!(matches!(
        rig.delete(two.id, T).await,
        Err(Error::NotAllowed(_))
    ));
    assert!(matches!(
        trash::restore(&rig.env.db, entry, T).await,
        Err(Error::NotAllowed(_))
    ));
    assert!(matches!(
        trash::delete_forever(&rig.env.db, entry, Asked::ForThisOne).await,
        Err(Error::NotAllowed(_))
    ));
    let much_later = T + 10 * KEEP_SECS;
    assert_eq!(trash::clean_up(&rig.env.db, much_later).await.unwrap(), 0);
    ingest::purge_missing(&rig.env.db, much_later)
        .await
        .unwrap();
    assert_eq!(rig.on_disk(), before);
    assert_eq!(rows::list(&rig.env.db).await.unwrap().len(), 1);
    assert_eq!(rig.env.count("items").await, 2);
}

#[tokio::test]
async fn only_the_file_the_scan_saw_is_deleted() {
    let rig = Rig::new(two_books).await;
    let one = rig.item("Ann/One.epub").await;
    let two = rig.item("Bob/Two.epub").await;

    // Replaced by another file since: that one was never looked at.
    fs::write(rig.path("Ann/One.epub"), "something else").unwrap();
    assert!(matches!(
        rig.delete(one.id, T).await,
        Err(Error::FileChanged(_))
    ));
    // All or none: the other one stays too.
    let both = trash::delete_items(&rig.env.db, &[two.id, one.id], rig.admin, T).await;
    assert!(matches!(both, Err(Error::FileChanged(_))));
    // Gone since.
    fs::remove_file(rig.path("Ann/One.epub")).unwrap();
    assert!(matches!(
        rig.delete(one.id, T).await,
        Err(Error::FileMissing(_))
    ));
    // A folder of that name.
    fs::create_dir(rig.path("Ann/One.epub")).unwrap();
    assert!(matches!(
        rig.delete(one.id, T).await,
        Err(Error::IsFolder(_))
    ));

    assert_eq!(rig.on_disk(), ["Ann/notes.txt", "Bob/Two.epub"]);
    assert!(!rig.path(TRASH_DIR).exists());
    assert_eq!(rig.env.count("trash_entries").await, 0);
    assert_eq!(rig.item("Ann/One.epub").await.trashed_at, None);
}

#[tokio::test]
async fn links_do_not_lead_out_of_the_library() {
    let outside = tempfile::tempdir().unwrap();
    write_epub(&outside.path().join("One.epub"), "One", "Ann", "", false);
    let rig = Rig::new(two_books).await;
    let one = rig.item("Ann/One.epub").await;

    // The folder was replaced by a link to elsewhere.
    fs::rename(rig.path("Ann"), outside.path().join("Ann")).unwrap();
    symlink(outside.path().join("Ann"), rig.path("Ann")).unwrap();
    assert!(matches!(rig.delete(one.id, T).await, Err(Error::Unsafe(_))));
    assert!(outside.path().join("Ann/One.epub").exists());

    // So is a trash folder that is a link.
    let two = rig.item("Bob/Two.epub").await;
    symlink(outside.path(), rig.path(TRASH_DIR)).unwrap();
    assert!(matches!(rig.delete(two.id, T).await, Err(Error::Unsafe(_))));
    assert!(rig.path("Bob/Two.epub").exists());
    assert_eq!(rig.env.count("trash_entries").await, 0);
}

#[tokio::test]
async fn deleting_a_linked_file_deletes_the_link_only() {
    let outside = tempfile::tempdir().unwrap();
    let target = outside.path().join("real.epub");
    write_epub(&target, "Linked", "Ann", "", false);
    let link_to = target.clone();
    let rig = Rig::new(move |root| symlink(link_to, root.join("link.epub")).unwrap()).await;
    let item = rig.item("link.epub").await;
    let entry = rig.delete(item.id, T).await.unwrap()[0];
    trash::delete_forever(&rig.env.db, entry, Asked::ForThisOne)
        .await
        .unwrap();
    assert!(rig.on_disk().is_empty());
    assert!(target.exists());
}

#[tokio::test]
async fn a_restore_never_replaces_a_file() {
    let rig = Rig::new(two_books).await;
    let one = rig.item("Ann/One.epub").await;
    let entry = rig.delete(one.id, T).await.unwrap()[0];
    write_epub(&rig.path("Ann/One.epub"), "Newer", "Ann", "", false);
    let newer = fs::read(rig.path("Ann/One.epub")).unwrap();
    assert!(matches!(
        trash::restore(&rig.env.db, entry, T + 1).await,
        Err(Error::PathTaken(_))
    ));
    assert_eq!(fs::read(rig.path("Ann/One.epub")).unwrap(), newer);
    assert_eq!(rows::list(&rig.env.db).await.unwrap().len(), 1);

    // Out of the way (and out of the database, which thinks it is still there): back it comes.
    rig.scan(T + 2).await;
    fs::remove_file(rig.path("Ann/One.epub")).unwrap();
    assert!(
        matches!(
            trash::restore(&rig.env.db, entry, T + 3).await,
            Err(Error::PathTaken(_))
        ),
        "the row of the newer file still has the path"
    );
    assert!(!rig.path("Ann/One.epub").exists(), "moved back");
    rig.scan(T + 4).await;
    trash::restore(&rig.env.db, entry, T + 5).await.unwrap();
    assert_ne!(fs::read(rig.path("Ann/One.epub")).unwrap(), newer);
}

#[tokio::test]
async fn an_audiobook_that_cannot_move_completely_does_not_move() {
    let (first, second) = ("a/CD1/1.mp3", "a/CD2/2.mp3");
    let rig = Rig::new(|root| {
        copy_fixture(MP3_0, root, first);
        copy_fixture(MP3_2, root, second);
    })
    .await;
    let items = rig.env.items().await;
    assert_eq!(items.len(), 1);
    let locked = rig.path("a/CD2");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).unwrap();
    if fs::write(locked.join("probe"), "").is_ok() {
        eprintln!("running as root: permissions do not hold, nothing to test");
        return;
    }
    let r = rig.delete(items[0].id, T).await;
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(matches!(r, Err(Error::NotWritable(_))), "{r:?}");
    assert_eq!(rig.on_disk(), [first, second]);
    assert!(!rig.path(TRASH_DIR).exists());
    assert_eq!(rig.env.count("trash_entries").await, 0);
    let item = &rig.env.items().await[0];
    assert_eq!((item.missing_since, item.trashed_at), (None, None));
    assert!(
        rig.env
            .files()
            .await
            .iter()
            .all(|f| f.missing_since.is_none())
    );
}

#[tokio::test]
async fn a_scan_that_finds_the_file_takes_the_item_out_of_the_trash() {
    // As after a crash between the database and the file, or when somebody copies the book again.
    let rig = Rig::new(two_books).await;
    let one = rig.item("Ann/One.epub").await;
    let bytes = fs::read(rig.path("Ann/One.epub")).unwrap();
    let entry = rig.delete(one.id, T).await.unwrap()[0];
    fs::write(rig.path("One again.epub"), &bytes).unwrap();
    rig.scan(T + 1).await;
    let back = rig.item("One again.epub").await;
    assert_eq!((back.id, back.trashed_at), (one.id, None));
    assert_eq!(rig.titles().await.len(), 2);

    // The copy in the trash can still go, and takes nothing with it.
    trash::delete_forever(&rig.env.db, entry, Asked::ForThisOne)
        .await
        .unwrap();
    assert_eq!(rig.titles().await.len(), 2);
    assert_eq!(
        rig.on_disk(),
        ["Ann/notes.txt", "Bob/Two.epub", "One again.epub"]
    );
}

#[tokio::test]
async fn renaming_one_of_two_copies_does_not_bring_back_the_deleted_one() {
    let rig = Rig::new(|root| {
        write_epub(&root.join("a.epub"), "One", "Ann", "", false);
        fs::copy(root.join("a.epub"), root.join("b.epub")).unwrap();
    })
    .await;
    let (a, b) = (rig.item("a.epub").await, rig.item("b.epub").await);
    assert_eq!(a.work_id, b.work_id);
    rig.delete(a.id, T).await.unwrap();
    assert_eq!(rig.titles().await, ["One"], "one format is left");
    fs::rename(rig.path("b.epub"), rig.path("c.epub")).unwrap();
    rig.scan(T + 1).await;
    assert_eq!(rig.item("c.epub").await.id, b.id);
    assert!(rig.item("a.epub").await.trashed_at.is_some());
}

#[tokio::test]
async fn an_unmounted_library_does_not_empty_its_trash() {
    let rig = Rig::new(two_books).await;
    let one = rig.item("Ann/One.epub").await;
    rig.delete(one.id, T).await.unwrap();
    let away = tempfile::tempdir().unwrap();
    for name in ["Ann", "Bob", TRASH_DIR] {
        fs::rename(rig.path(name), away.path().join(name)).unwrap();
    }
    let later = T + KEEP_SECS + 1;
    assert_eq!(
        trash::clean_up(&rig.env.db, later).await.unwrap(),
        0,
        "an empty folder may be a mount point"
    );
    assert_eq!(rows::list(&rig.env.db).await.unwrap().len(), 1);
    for name in ["Ann", "Bob", TRASH_DIR] {
        fs::rename(away.path().join(name), rig.path(name)).unwrap();
    }
    assert_eq!(trash::clean_up(&rig.env.db, later).await.unwrap(), 1);
}

#[tokio::test]
async fn what_is_missing_already_can_be_deleted_too() {
    let rig = Rig::new(two_books).await;
    let one = rig.item("Ann/One.epub").await;
    fs::remove_file(rig.path("Ann/One.epub")).unwrap();
    rig.scan(T + 1).await;
    let entry = rig.delete(one.id, T + 2).await.unwrap()[0];
    assert_eq!(rig.titles().await, ["Two"]);
    trash::restore(&rig.env.db, entry, T + 3).await.unwrap();
    let back = rig.item("Ann/One.epub").await;
    assert_eq!((back.missing_since, back.trashed_at), (Some(T + 1), None));

    let entry = rig.delete(one.id, T + 4).await.unwrap()[0];
    trash::delete_forever(&rig.env.db, entry, Asked::ForThisOne)
        .await
        .unwrap();
    assert_eq!(rig.env.count("works").await, 1);
}

#[tokio::test]
async fn a_folder_that_cannot_be_written_is_noticed_beforehand() {
    let rig = Rig::new(two_books).await;
    let root = rig.env.root.clone();
    trash::check_writable(root.to_str().unwrap()).await.unwrap();
    assert!(!rig.path(TRASH_DIR).exists(), "it leaves nothing behind");
    assert!(matches!(
        trash::check_writable("/definitely/not/here").await,
        Err(Error::Unavailable(_))
    ));
    fs::set_permissions(&root, fs::Permissions::from_mode(0o555)).unwrap();
    let r = trash::check_writable(root.to_str().unwrap()).await;
    let as_root = fs::write(root.join("probe"), "").is_ok();
    fs::set_permissions(&root, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(as_root || matches!(r, Err(Error::NotWritable(_))), "{r:?}");
}

/// An audiobook of two files, one of them already in the trash when the server died.
async fn half_deleted() -> (Rig, db::items::Item, i64) {
    let rig = Rig::new(|root| {
        copy_fixture(MP3_0, root, MP3_0);
        copy_fixture(MP3_2, root, MP3_2);
        write_epub(&root.join("Other.epub"), "Other", "Ann", "", false);
    })
    .await;
    let item = rig.item(MP3_DIR).await;
    let entry = rig.delete(item.id, T).await.unwrap()[0];
    let dir = rows::get(&rig.env.db, entry).await.unwrap().unwrap().dir;
    fs::rename(
        rig.path(&format!("{TRASH_DIR}/{dir}/{MP3_2}")),
        rig.path(MP3_2),
    )
    .unwrap();
    (rig, item, entry)
}

#[tokio::test]
async fn a_deletion_that_stopped_half_way_is_put_back_not_finished() {
    // `scanned`: a scan has found the file that did not move before the clean-up runs.
    for scanned in [false, true] {
        let (rig, item, entry) = half_deleted().await;
        if scanned {
            rig.scan(T + 1).await;
            let live = db::items::get(&rig.env.db, item.id).await.unwrap().unwrap();
            assert_eq!(live.trashed_at, None);
        }
        for asked in [Asked::ForAll, Asked::ForThisOne] {
            assert!(matches!(
                trash::delete_forever(&rig.env.db, entry, asked).await,
                Err(Error::InLibrary(_))
            ));
        }
        assert_eq!(rig.on_disk().len(), 3, "nothing was deleted");
        // Also when it is long past its 30 days.
        let later = T + 2 * KEEP_SECS;
        assert_eq!(trash::clean_up(&rig.env.db, later).await.unwrap(), 0);
        assert_eq!(rig.on_disk(), ["Other.epub", MP3_0, MP3_2]);
        assert!(rows::list(&rig.env.db).await.unwrap().is_empty());
        let back = rig.item(MP3_DIR).await;
        assert_eq!(
            (back.id, back.missing_since, back.trashed_at),
            (item.id, None, None)
        );
        assert!(
            rig.env
                .files()
                .await
                .iter()
                .all(|f| f.missing_since.is_none())
        );
        assert!(rig.scan(later + 1).await.is_noop());
    }
}

#[tokio::test]
async fn files_that_cannot_be_found_are_not_taken_for_deleted() {
    let rig = Rig::new(two_books).await;
    let one = rig.item("Ann/One.epub").await;
    let entry = rig.delete(one.id, T).await.unwrap()[0];
    // The library is pointed at another folder, which is not empty.
    let elsewhere = tempfile::tempdir().unwrap();
    fs::write(elsewhere.path().join("something.txt"), "").unwrap();
    db::libraries::set_root(
        &rig.env.db,
        rig.env.library.id,
        elsewhere.path().to_str().unwrap(),
    )
    .await
    .unwrap();
    let later = T + KEEP_SECS + 1;
    assert_eq!(trash::clean_up(&rig.env.db, later).await.unwrap(), 0);
    assert!(matches!(
        trash::delete_forever(&rig.env.db, entry, Asked::ForAll).await,
        Err(Error::FilesGone)
    ));
    assert!(matches!(
        trash::restore(&rig.env.db, entry, later).await,
        Err(Error::FilesGone)
    ));
    assert_eq!(rows::list(&rig.env.db).await.unwrap().len(), 1);
    // Deleting that very entry is how to forget it.
    trash::delete_forever(&rig.env.db, entry, Asked::ForThisOne)
        .await
        .unwrap();
    assert!(rows::list(&rig.env.db).await.unwrap().is_empty());
    assert_eq!(rig.env.count("items").await, 1);
}

#[tokio::test]
async fn an_entry_folder_that_became_a_link_is_not_followed() {
    let rig = Rig::new(two_books).await;
    let one = rig.item("Ann/One.epub").await;
    let entry = rig.delete(one.id, T).await.unwrap()[0];
    let dir = rows::get(&rig.env.db, entry).await.unwrap().unwrap().dir;
    let outside = tempfile::tempdir().unwrap();
    let folder = rig.path(&format!("{TRASH_DIR}/{dir}"));
    fs::rename(folder.join("Ann"), outside.path().join("Ann")).unwrap();
    fs::remove_dir(&folder).unwrap();
    symlink(outside.path(), &folder).unwrap();
    for asked in [Asked::ForAll, Asked::ForThisOne] {
        assert!(matches!(
            trash::delete_forever(&rig.env.db, entry, asked).await,
            Err(Error::Unsafe(_))
        ));
    }
    assert!(outside.path().join("Ann/One.epub").exists());
}

#[tokio::test]
async fn formats_deleted_for_good_one_by_one_leave_the_whole_history() {
    // The ebook is in a library the reader may use, the audiobook in one they may not.
    let rig = Rig::new(|root| write_epub(&root.join("One.epub"), "One", "Ann", "", false)).await;
    let db = &rig.env.db;
    let ebook = rig.item("One.epub").await;
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("one.mp3"), "sound").unwrap();
    let other = db::libraries::create(db, "Audio", dir.path().to_str().unwrap(), None)
        .await
        .unwrap()
        .id;
    let change = db::libraries::LibraryUpdate {
        allow_delete: Some(true),
        ..Default::default()
    };
    db::libraries::update(db, other, &change).await.unwrap();
    let audio = db::items::insert(
        db,
        &db::items::NewItem {
            library_id: other,
            work_id: ebook.work_id,
            kind: db::ItemKind::Audio,
            root_path: "one.mp3".into(),
            duration_s: None,
            pages: None,
            files: vec![db::items::NewItemFile {
                path: "one.mp3".into(),
                fingerprint: "fp-audio".into(),
                size: 5,
                track_no: None,
                duration_s: None,
            }],
        },
    )
    .await
    .unwrap();
    let reader = db::users::create(db, "reader", "hash", UserRole::User)
        .await
        .unwrap()
        .id;
    let review = db::reviews::NewReview {
        rating_half_stars: Some(8),
        body: "good".into(),
    };
    db::reviews::upsert(db, reader, ebook.work_id, &review, T)
        .await
        .unwrap();
    let only_ebooks = Access {
        libraries: Some(vec![rig.env.library.id]),
        ..Access::unrestricted(reader)
    };
    let everything = Access::unrestricted(reader);
    let kinds = async |access: &Access| {
        let works = db::journal::works(db, access, &[ebook.work_id])
            .await
            .unwrap();
        works.get(&ebook.work_id).map(|w| (w.gone, w.kinds.clone()))
    };
    let (epub, sound) = (db::ItemKind::Epub, db::ItemKind::Audio);

    let first = rig.delete(ebook.id, T).await.unwrap()[0];
    assert_eq!(
        kinds(&everything).await,
        Some((false, vec![sound])),
        "a format in the trash is not one of the book"
    );
    let second = rig.delete(audio, T).await.unwrap()[0];
    assert_eq!(kinds(&everything).await, Some((true, vec![sound, epub])));
    trash::delete_forever(db, first, Asked::ForThisOne)
        .await
        .unwrap();
    assert_eq!(kinds(&everything).await, Some((true, vec![sound, epub])));
    assert!(kinds(&only_ebooks).await.is_some());
    trash::delete_forever(db, second, Asked::ForThisOne)
        .await
        .unwrap();
    assert_eq!(kinds(&everything).await, Some((true, vec![sound, epub])));
    assert!(kinds(&only_ebooks).await.is_some());
}

#[tokio::test]
async fn a_restored_format_forgets_that_the_book_was_going() {
    let rig = Rig::new(two_books).await;
    let db = &rig.env.db;
    let (one, two) = (
        rig.item("Ann/One.epub").await,
        rig.item("Bob/Two.epub").await,
    );
    db::items::move_to_work(db, two.id, one.work_id, T)
        .await
        .unwrap();
    let review = db::reviews::NewReview {
        rating_half_stars: Some(8),
        body: "good".into(),
    };
    db::reviews::upsert(db, rig.admin, one.work_id, &review, T)
        .await
        .unwrap();
    let first = rig.delete(one.id, T).await.unwrap()[0];
    let second = rig.delete(two.id, T).await.unwrap()[0];
    trash::delete_forever(db, first, Asked::ForThisOne)
        .await
        .unwrap();
    assert_eq!(rig.env.count("gone_work_libraries").await, 1);
    trash::restore(db, second, T).await.unwrap();
    assert_eq!(rig.env.count("gone_work_libraries").await, 0);
    let access = Access::admin(rig.admin);
    assert!(access.can_access_work(db, one.work_id).await.unwrap());
    let works = db::journal::works(db, &access, &[one.work_id])
        .await
        .unwrap();
    assert!(!works[&one.work_id].gone);
}
