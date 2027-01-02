//! A recursive inotify watch of one folder, kept small: a folder is remembered as its name and
//! its parent's watch, not as its path (20,000 folders are about 2 MB this way).
//!
//! Hidden folders (the trash among them), linked folders and the config folder are not watched:
//! scans do not look there either.

use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::pin::Pin;

use futures_core::Stream;
use inotify::{EventMask, Inotify, WatchDescriptor, WatchMask, Watches};
use tokio::task::JoinHandle;

/// What a watch reports.
#[derive(Debug)]
pub enum Said {
    Changed(PathBuf),
    /// Changes were lost: anything may have changed.
    Lost,
    /// A new folder could not be watched: the system has no watch left.
    NoWatches,
    /// Some folder cannot be watched.
    Problem(String),
}

pub type Report = Box<dyn FnMut(Said) + Send>;

/// The watch; dropping it ends it.
struct Reader(JoinHandle<()>);

impl Drop for Reader {
    fn drop(&mut self) {
        self.0.abort();
    }
}

struct Folder {
    /// `None` for the watched folder itself.
    parent: Option<WatchDescriptor>,
    name: Box<OsStr>,
}

struct Tree {
    watches: Watches,
    folders: HashMap<WatchDescriptor, Folder>,
    root: PathBuf,
    config_dir: PathBuf,
    report: Report,
}

fn hidden(name: &OsStr) -> bool {
    name.as_bytes().starts_with(b".")
}

impl Tree {
    fn path(&self, wd: &WatchDescriptor) -> Option<PathBuf> {
        let mut names = Vec::new();
        let mut folder = self.folders.get(wd)?;
        while let Some(parent) = &folder.parent {
            names.push(&*folder.name);
            folder = self.folders.get(parent)?;
        }
        let mut path = self.root.clone();
        path.extend(names.iter().rev());
        Some(path)
    }

    /// Watch `path` and everything below it. Fails when `path` itself cannot be watched, or when
    /// there are no watches left.
    fn add(
        &mut self,
        path: PathBuf,
        parent: Option<WatchDescriptor>,
        name: &OsStr,
    ) -> io::Result<()> {
        let mut todo = vec![(path, parent, OsString::from(name))];
        while let Some((path, parent, name)) = todo.pop() {
            let mut mask = WatchMask::CREATE
                | WatchMask::DELETE
                | WatchMask::MOVED_FROM
                | WatchMask::MOVED_TO
                | WatchMask::MODIFY
                | WatchMask::CLOSE_WRITE
                | WatchMask::ATTRIB
                | WatchMask::ONLYDIR;
            // The library folder may be a link; what is linked inside it is not scanned.
            let below = parent.is_some();
            if below {
                mask |= WatchMask::DONT_FOLLOW;
            }
            let added = self.watches.add(&path, mask);
            let entries = added.and_then(|wd| {
                self.folders.insert(
                    wd.clone(),
                    Folder {
                        parent,
                        name: name.into_boxed_os_str(),
                    },
                );
                Ok((wd, std::fs::read_dir(&path)?))
            });
            match entries {
                Ok((wd, entries)) => {
                    for entry in entries.flatten() {
                        let name = entry.file_name();
                        let folder = entry.file_type().is_ok_and(|t| t.is_dir());
                        if folder && !hidden(&name) && entry.path() != self.config_dir {
                            todo.push((entry.path(), Some(wd.clone()), name));
                        }
                    }
                }
                Err(e) if !below || e.kind() == io::ErrorKind::StorageFull => return Err(e),
                // Gone between being listed and being watched.
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => (self.report)(Said::Problem(format!("{}: {e}", path.display()))),
            }
        }
        Ok(())
    }

    /// Forget the folder `name` of `parent` and what is below it (it was moved away).
    fn remove(&mut self, parent: &WatchDescriptor, name: &OsStr) {
        let mut gone: Vec<WatchDescriptor> = self
            .folders
            .iter()
            .filter(|(_, f)| f.parent.as_ref() == Some(parent) && *f.name == *name)
            .map(|(wd, _)| wd.clone())
            .collect();
        let mut next = 0;
        while next < gone.len() {
            let above = gone[next].clone();
            gone.extend(
                self.folders
                    .iter()
                    .filter(|(_, f)| f.parent.as_ref() == Some(&above))
                    .map(|(wd, _)| wd.clone()),
            );
            next += 1;
        }
        for wd in gone {
            self.folders.remove(&wd);
            // It fails when the kernel dropped the watch already.
            let _ = self.watches.remove(wd);
        }
    }

    fn handle(&mut self, wd: &WatchDescriptor, mask: EventMask, name: Option<&OsStr>) {
        if mask.contains(EventMask::Q_OVERFLOW) {
            // New folders may be among what was lost.
            let root = self.root.clone();
            if let Err(e) = self.add(root, None, OsStr::new("")) {
                self.failed(&e);
            }
            (self.report)(Said::Lost);
            return;
        }
        if mask.contains(EventMask::IGNORED) {
            self.folders.remove(wd);
            return;
        }
        if mask.contains(EventMask::UNMOUNT) {
            (self.report)(Said::Lost);
            return;
        }
        let Some(name) = name else { return };
        let Some(mut path) = self.path(wd) else {
            return;
        };
        path.push(name);
        if mask.contains(EventMask::ISDIR) {
            if mask.contains(EventMask::MOVED_FROM) {
                self.remove(wd, name);
            }
            if mask.intersects(EventMask::CREATE | EventMask::MOVED_TO)
                && !hidden(name)
                && path != self.config_dir
                && let Err(e) = self.add(path.clone(), Some(wd.clone()), name)
            {
                self.failed(&e);
            }
        }
        (self.report)(Said::Changed(path));
    }

    fn failed(&mut self, error: &io::Error) {
        (self.report)(if error.kind() == io::ErrorKind::StorageFull {
            Said::NoWatches
        } else {
            Said::Problem(error.to_string())
        });
    }
}

/// Watch the folder `root`. Blocking (thousands of folders take a while), and to be called
/// within the runtime, which reads the events.
pub fn watch(root: &Path, config_dir: &Path, report: Report) -> io::Result<Box<dyn Send>> {
    let inotify = Inotify::init()?;
    let mut tree = Tree {
        watches: inotify.watches(),
        folders: HashMap::new(),
        root: root.to_path_buf(),
        config_dir: config_dir.to_path_buf(),
        report,
    };
    tree.add(tree.root.clone(), None, OsStr::new(""))?;
    let mut events = inotify.into_event_stream([0; 4096])?;
    Ok(Box::new(Reader(tokio::spawn(async move {
        loop {
            let next = std::future::poll_fn(|cx| Pin::new(&mut events).poll_next(cx)).await;
            let event = match next {
                Some(Ok(event)) => event,
                Some(Err(e)) => {
                    (tree.report)(Said::Problem(e.to_string()));
                    return;
                }
                None => return,
            };
            // A folder that appears or goes may hold thousands: not on a thread that serves requests.
            let walks = event.mask.contains(EventMask::Q_OVERFLOW)
                || event.mask.contains(EventMask::ISDIR)
                    && event.mask.intersects(
                        EventMask::CREATE | EventMask::MOVED_TO | EventMask::MOVED_FROM,
                    );
            if !walks {
                tree.handle(&event.wd, event.mask, event.name.as_deref());
                continue;
            }
            let walked = tokio::task::spawn_blocking(move || {
                tree.handle(&event.wd, event.mask, event.name.as_deref());
                tree
            });
            match walked.await {
                Ok(back) => tree = back,
                Err(_) => return,
            }
        }
    }))))
}
