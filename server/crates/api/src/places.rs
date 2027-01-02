//! Where a KOReader pointer and a place of the web or the app are in an EPUB of the library
//! (ADR 0011, amendment 2027-01-01). The format is `domain::xpointer`'s business, the zip
//! `scanner::epubchapter`'s; this opens the file and puts the two together, away from the async
//! threads, a few at a time, and keeps the spines of the last books.

use std::collections::VecDeque;
use std::fs::File;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use db::items;
use db::libraries;
use domain::xpointer::{Chapter, XPointer, cfi_spine_index};
use scanner::epubchapter::{EpubZip, Spine};
use serde_json::Value;
use tokio::sync::Semaphore;
use tokio::task::JoinError;

use crate::error::ApiError;
use crate::serve::open_in_root_blocking;
use crate::state::AppState;

/// Books whose spine is kept.
const SPINES: usize = 32;
/// Books read at the same time: a large chapter takes some tens of MB while it is parsed.
const AT_ONCE: usize = 2;

/// The file as it was read: a replaced file is read again.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Key {
    file_id: i64,
    len: u64,
    modified: Option<SystemTime>,
}

pub(crate) struct Places {
    pub(crate) turns: Arc<Semaphore>,
    /// The last books first.
    spines: Mutex<VecDeque<(Key, Arc<Spine>)>>,
}

impl Places {
    pub(crate) fn new() -> Self {
        Self {
            turns: Arc::new(Semaphore::new(AT_ONCE)),
            spines: Mutex::default(),
        }
    }

    /// Reads a book on a blocking thread when its turn comes. The turn lasts as long as `work`, not
    /// as long as the request: one that is given up does not stop what it started, and asking
    /// again and again would otherwise have dozens of books in memory.
    pub(crate) async fn read<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Result<Result<T, JoinError>, ApiError> {
        let turn = Arc::clone(&self.turns)
            .acquire_owned()
            .await
            .map_err(ApiError::internal)?;
        let work = move || {
            let _turn = turn;
            work()
        };
        Ok(tokio::task::spawn_blocking(work).await)
    }

    fn spine(&self, key: Key, book: &mut EpubZip) -> Option<Arc<Spine>> {
        let lock = || self.spines.lock().unwrap_or_else(PoisonError::into_inner);
        {
            let mut spines = lock();
            if let Some(at) = spines.iter().position(|(k, _)| *k == key) {
                let found = spines.remove(at)?;
                spines.push_front(found.clone());
                return Some(found.1);
            }
        }
        let spine = Arc::new(book.spine()?);
        let mut spines = lock();
        spines.push_front((key, Arc::clone(&spine)));
        spines.truncate(SPINES);
        Some(spine)
    }
}

/// A place in a book.
#[derive(Debug, Clone)]
pub(crate) struct Spot {
    /// Entry of the spine, from 0, and offset in its text: what places are compared by.
    pub index: usize,
    pub offset: usize,
    /// The chapter's path, the `href` of a locator.
    pub href: String,
    pub progression: f64,
    pub total_progression: Option<f64>,
    pub before: String,
    pub after: String,
}

impl Spot {
    pub fn is_behind(&self, other: &Spot) -> bool {
        (self.index, self.offset) < (other.index, other.offset)
    }
}

/// What a book says about a KOReader pointer and a stored locator. Each is `None` when the book
/// cannot be read as expected or the place cannot be told.
#[derive(Debug, Default)]
pub(crate) struct Survey {
    pub pushed: Option<Spot>,
    pub stored: Option<Spot>,
    /// The stored place as a KOReader pointer.
    pub stored_pointer: Option<String>,
}

struct Book<'a> {
    zip: EpubZip,
    spine: &'a Spine,
    /// The chapter read last.
    chapter: Option<(usize, Chapter)>,
}

impl Book<'_> {
    fn chapter(&mut self, index: usize) -> Option<&Chapter> {
        if self.chapter.as_ref().is_none_or(|(i, _)| *i != index) {
            self.chapter = None;
            let xhtml = self.zip.chapter(self.spine.items.get(index)?)?;
            self.chapter = Some((index, Chapter::parse(&xhtml)?));
        }
        self.chapter.as_ref().map(|(_, c)| c)
    }

    /// Does KOReader number the spine entry `index` as we do? It is not known what it does with an
    /// entry that is no page, so there must be none before it.
    fn numbered(&self, index: usize) -> bool {
        self.spine
            .items
            .get(..=index)
            .is_some_and(|items| items.iter().all(|i| i.markup && i.size > 0))
    }

    fn spot(&mut self, index: usize, offset: usize) -> Option<Spot> {
        let href = self.spine.items.get(index)?.path.clone();
        let spine = self.spine;
        let chapter = self.chapter(index)?;
        let progression = chapter.progression(offset);
        let (before, after) = chapter.around(offset);
        Some(Spot {
            index,
            offset,
            href,
            progression,
            total_progression: spine.total_progression(index, progression),
            before,
            after,
        })
    }

    fn of_pointer(&mut self, pointer: &str) -> Option<Spot> {
        let pointer = XPointer::parse(pointer)?;
        let index = match pointer.fragment {
            Some(n) => n.checked_sub(1)?,
            None if self.spine.items.len() == 1 => 0,
            None => return None,
        };
        if !self.numbered(index) {
            return None;
        }
        let offset = self.chapter(index)?.locate(&pointer)?;
        self.spot(index, offset)
    }

    /// The place of a locator of the web or the app (ADR 0010, 0013), and the pointer to it: by
    /// its CFI, else by the words around it, else by the place in the chapter.
    fn of_locator(&mut self, locator: &Value) -> Option<(Spot, Option<String>)> {
        let locations = &locator["locations"];
        let by_href = self.spine.index_of(locator["href"].as_str()?);
        let cfi = locations["cfi"].as_str();
        let by_cfi = cfi.and_then(cfi_spine_index);
        let index = by_href.or(by_cfi)?;
        let progression = locations["progression"].as_f64();

        let chapter = self.chapter(index)?;
        let exact = cfi
            .filter(|_| by_cfi == Some(index))
            .and_then(|cfi| chapter.locate_cfi(cfi))
            .or_else(|| {
                let text = &locator["text"];
                let word = |key: &str| text[key].as_str().unwrap_or_default();
                let after = format!("{}{}", word("highlight"), word("after"));
                let near = progression.map_or(0, |p| chapter.offset_at(p));
                chapter.find_text(word("before"), &after, near)
            });
        let offset = match exact {
            Some(offset) => offset,
            None => chapter.offset_at(progression?),
        };
        // A place known by its share of the chapter only is about right: from the word's start,
        // KOReader does not open a page later.
        let target = if exact.is_some() {
            offset
        } else {
            chapter.word_start(offset)
        };
        let pointer = self
            .numbered(index)
            .then(|| self.chapter(index).map(|c| c.xpointer(index + 1, target)))
            .flatten();
        Some((self.spot(index, offset)?, pointer))
    }
}

/// [`Survey`] of the EPUB file `file_id` of `item_id`. The caller has checked that the user may
/// see the item. An empty survey when the file cannot be read.
pub(crate) async fn survey(
    state: &AppState,
    item_id: i64,
    file_id: i64,
    pushed: Option<String>,
    stored: Option<Value>,
) -> Result<Survey, ApiError> {
    let Some(file) = items::files(&state.db, item_id)
        .await?
        .into_iter()
        .find(|f| f.id == file_id)
    else {
        return Ok(Survey::default());
    };
    let Some(library) = libraries::get(&state.db, file.library_id).await? else {
        return Ok(Survey::default());
    };
    let places = Arc::clone(&state.places);
    let survey = move || {
        let Ok(opened) = open_in_root_blocking(Path::new(&library.root), &file.path) else {
            return Survey::default();
        };
        read(&places, file_id, opened, pushed.as_deref(), stored.as_ref()).unwrap_or_default()
    };
    let answer = state.places.read(survey).await?;
    // A panic over a hostile file is "not sure", like any other file that cannot be read.
    Ok(answer.unwrap_or_else(|e| {
        tracing::warn!(file_id, error = %e, "cannot read a book for KOReader");
        Survey::default()
    }))
}

fn read(
    places: &Places,
    file_id: i64,
    file: File,
    pushed: Option<&str>,
    stored: Option<&Value>,
) -> Option<Survey> {
    let metadata = file.metadata().ok()?;
    let key = Key {
        file_id,
        len: metadata.len(),
        modified: metadata.modified().ok(),
    };
    let mut zip = EpubZip::open(file)?;
    let spine = places.spine(key, &mut zip)?;
    let mut book = Book {
        zip,
        spine: &spine,
        chapter: None,
    };
    let (stored, stored_pointer) = match stored.and_then(|l| book.of_locator(l)) {
        Some((spot, pointer)) => (Some(spot), pointer),
        None => (None, None),
    };
    Some(Survey {
        pushed: pushed.and_then(|p| book.of_pointer(p)),
        stored,
        stored_pointer,
    })
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[tokio::test]
    async fn a_turn_lasts_as_long_as_the_work_when_the_request_is_given_up() {
        let places = Places::new();
        let (go_on, wait) = std::sync::mpsc::channel::<()>();
        let (started, has_started) = tokio::sync::oneshot::channel();
        let work = places.read(move || {
            started.send(()).ok();
            wait.recv().ok();
        });
        tokio::select! {
            _ = work => panic!("the work cannot have ended"),
            begun = has_started => begun.unwrap(),
        }
        assert_eq!(places.turns.available_permits(), AT_ONCE - 1);
        drop(go_on);
        let given_back = async {
            while places.turns.available_permits() < AT_ONCE {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(10), given_back)
            .await
            .expect("the turn is given back when the work ends");
    }
}
