//! "Follow the voice" of one book (ADR 0040, level 2): the admin's job that lays the text over
//! the audiobook, and what it found.
//!
//! One job at a time, kept in the table `alignments` so that a restart does not lose it (it then
//! starts from the beginning). The work is done by a process of its own, `moreader align`, which
//! reads the book and the audio and writes one file in the config folder; the server reads that
//! file with suspicion, finds every sentence in the EPUB again and keeps times and offsets only.

use std::collections::HashMap;
use std::ffi::OsString;
use std::fs::File;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use db::access::Access;
use db::alignments::{self, Alignment, Outcome, State as JobState};
use db::items::ItemFile;
use db::{ItemKind, in_step, items, libraries, works};
use domain::xpointer::Chapter;
use scanner::epubchapter::EpubZip;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::Command;
use tokio::sync::Notify;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;
use utoipa::ToSchema;

use crate::error::{ApiError, ApiPath, ErrorBody};
use crate::in_step::{
    InStep, InStepChapter, InStepSentence, InStepSentences, InStepTitle, MAX_FILES, MAX_TEXT_BYTES,
    TRIED,
};
use crate::serve::open_in_root_blocking;
use crate::session::AdminUser;
use crate::state::{AppState, unix_now};

/// Part of both fingerprints: raised when the aligner changes so that old results are wrong.
const VERSION: u32 = 1;
/// Part of the `ETag` of what is answered from a result: raised when the same result gives another
/// answer.
const ANSWERS: u32 = 1;
/// The folder, in the config folder, of the running job.
const DIR: &str = "alignments";
/// Below this share of the sentences a result waits for the admin.
const SURE: f64 = 0.8;
/// Bounds of what the aligner's answer may be.
const MAX_RESULT_BYTES: u64 = 32 << 20;
const MAX_SENTENCES: usize = 200_000;
const MAX_SENTENCE_BYTES: usize = 16 * 1024;
/// The longest line of its progress that is read.
const MAX_LINE: usize = 1024;
/// The shortest and longest a job may take; between them, as long as the audiobook plays.
const MIN_TIME: Duration = Duration::from_secs(30 * 60);
const MAX_TIME: Duration = Duration::from_secs(12 * 3600);
/// The longest wait before the end of a job is stored once more, when that failed.
const STORE_AGAIN: Duration = Duration::from_secs(5 * 60);
/// A silence this long ends a run of sentences.
const PAUSE: f64 = 5.0;

/// How the server runs the aligner.
#[derive(Debug, Clone)]
pub struct AlignerConfig {
    /// The program (the server's own binary) and what stands before the job's options.
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub threads: usize,
    pub memory_mb: usize,
    /// Instead of the limit that follows the audiobook's length (tests).
    pub time_limit: Option<Duration>,
}

struct Running {
    run: i64,
    cancel: CancellationToken,
    progress: f64,
}

/// The queue's wake-up call and the running job. Cheap to clone.
#[derive(Clone, Default)]
pub(crate) struct Alignments {
    wake: Arc<Notify>,
    running: Arc<Mutex<Option<Running>>>,
    shutdown: CancellationToken,
}

impl Alignments {
    fn lock(&self) -> MutexGuard<'_, Option<Running>> {
        self.running.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn progress_of(&self, run: i64) -> Option<f64> {
        self.lock()
            .as_ref()
            .filter(|r| r.run == run)
            .map(|r| r.progress)
    }

    fn set_progress(&self, run: i64, progress: f64) {
        if let Some(running) = self.lock().as_mut().filter(|r| r.run == run) {
            running.progress = running.progress.max(progress.clamp(0.0, 1.0));
        }
    }

    fn stop(&self, run: i64) {
        if let Some(running) = self.lock().as_ref().filter(|r| r.run == run) {
            running.cancel.cancel();
        }
    }
}

/// Delete what a restart left half done. Call it at startup, before the worker is started.
pub fn clean_up_follow_voice_leftovers(config_dir: &Path) -> std::io::Result<()> {
    crate::voice_models::clean_up(config_dir)?;
    match std::fs::remove_dir_all(config_dir.join(DIR)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

impl AppState {
    /// Start the one worker that takes the queued alignments. A job the last process left is
    /// queued again and starts from the beginning. [`AppState::stop_alignments`] ends it.
    pub fn start_alignments(&self, config: AlignerConfig) -> JoinHandle<()> {
        let state = self.clone();
        tokio::spawn(async move { state.work(config).await })
    }

    /// Kill the running aligner and end the worker (at shutdown). The job stays queued.
    pub fn stop_alignments(&self) {
        self.alignments.shutdown.cancel();
    }

    async fn work(&self, config: AlignerConfig) {
        let gave_up = "The server stopped every time this was tried.";
        if let Err(error) = alignments::requeue_interrupted(&self.db, gave_up, unix_now()).await {
            tracing::warn!(%error, "cannot look for interrupted alignments");
        }
        let shutdown = self.alignments.shutdown.clone();
        while !shutdown.is_cancelled() {
            match alignments::next(&self.db).await {
                Ok(Some(job)) => self.job(&config, job).await,
                Ok(None) => {
                    shutdown
                        .run_until_cancelled(self.alignments.wake.notified())
                        .await;
                }
                Err(error) => {
                    tracing::warn!(%error, "cannot take the next alignment");
                    shutdown
                        .run_until_cancelled(tokio::time::sleep(Duration::from_secs(60)))
                        .await;
                }
            }
        }
    }

    async fn job(&self, config: &AlignerConfig, job: Alignment) {
        let cancel = self.alignments.shutdown.child_token();
        *self.alignments.lock() = Some(Running {
            run: job.run,
            cancel: cancel.clone(),
            progress: 0.0,
        });
        // Removed or started anew between the queue and here.
        let wanted = alignments::get(&self.db, job.ebook_item_id, job.audio_item_id)
            .await
            .map_or(true, |row| row.is_some_and(|row| row.run == job.run));
        let outcome = if wanted {
            // A task of its own, so that a panic ends the job, not the worker.
            let (state, config, job, cancel) =
                (self.clone(), config.clone(), job.clone(), cancel.clone());
            tokio::spawn(async move { state.align(&config, &job, &cancel).await })
                .await
                .unwrap_or_else(|e| Err(format!("the job stopped unexpectedly: {e}")))
        } else {
            Err(String::new())
        };
        let folder = self.config_dir().join(DIR).join(job.run.to_string());
        tokio::fs::remove_dir_all(folder).await.ok();
        let outcome = outcome.unwrap_or_else(|message| {
            if !cancel.is_cancelled() && wanted {
                tracing::warn!(ebook = job.ebook_item_id, %message, "an alignment failed");
            }
            Outcome::Failed(message)
        });
        // Until it is stored: a row that stays "running" keeps the book from being aligned again until
        // the server is started anew, and an hour of work would be lost to a disk that was full.
        let mut wait = Duration::from_secs(1);
        loop {
            let stopping = self.alignments.shutdown.is_cancelled();
            let stored = if stopping {
                alignments::put_back(&self.db, job.run).await
            } else if cancel.is_cancelled() || !wanted {
                // Stopped by the admin: the row is gone.
                Ok(())
            } else {
                alignments::finish(&self.db, job.run, &outcome, unix_now()).await
            };
            let Err(error) = stored else { break };
            if stopping {
                tracing::warn!(%error, "cannot put an alignment back in the queue");
                break;
            }
            tracing::warn!(%error, again_in_seconds = wait.as_secs(), "cannot store the end of an alignment");
            cancel.run_until_cancelled(tokio::time::sleep(wait)).await;
            wait = (wait * 2).min(STORE_AGAIN);
        }
        *self.alignments.lock() = None;
    }

    async fn align(
        &self,
        config: &AlignerConfig,
        job: &Alignment,
        cancel: &CancellationToken,
    ) -> Result<Outcome, String> {
        let internal = |e: ApiError| e.message().to_owned();
        let pair = pair_files(self, job.ebook_item_id, job.audio_item_id)
            .await
            .map_err(internal)?
            .ok_or("The files of this book are not there.")?;
        alignments::set_files(
            &self.db,
            job.run,
            &pair.ebook_fingerprint,
            &pair.audio_fingerprint,
        )
        .await
        .map_err(|e| e.to_string())?;
        let model = self
            .voice_models()
            .installed(self.config_dir(), &job.language)
            .ok_or("The voice model is not installed.")?;
        let epub = self.inside_library(&pair.epub).await?;
        let mut audio = Vec::with_capacity(pair.audio.len());
        for file in &pair.audio {
            audio.push(self.inside_library(file).await?);
        }
        // As the library says them; all or none.
        let lengths: Option<Vec<f64>> = pair.audio.iter().map(|f| f.duration_s).collect();

        let folder = self.config_dir().join(DIR).join(job.run.to_string());
        tokio::fs::create_dir_all(&folder)
            .await
            .map_err(|e| format!("cannot write in the config folder: {e}"))?;
        let out = folder.join("out.json");
        let heard: f64 = lengths.iter().flatten().sum();
        let limit = config.time_limit.unwrap_or_else(|| {
            Duration::try_from_secs_f64(heard)
                .unwrap_or(MAX_TIME)
                .clamp(MIN_TIME, MAX_TIME)
        });

        let mut command = Command::new(&config.program);
        command
            .args(&config.args)
            .arg("--model")
            .arg(&model)
            .arg("--epub")
            .arg(&epub)
            .arg("--out")
            .arg(&out)
            .args(["--language", &job.language])
            .args(["--threads", &config.threads.to_string()])
            .args(["--memory-mb", &config.memory_mb.to_string()])
            .arg("--progress")
            .arg("--audio")
            .args(&audio)
            // Nothing of the server's environment (its keys) but how memory is handled.
            .env_clear()
            .envs(
                std::env::vars_os()
                    .filter(|(name, _)| name.to_str().is_some_and(|n| n.starts_with("MALLOC_"))),
            )
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        let mut child = command
            .spawn()
            .map_err(|e| format!("cannot start the aligner: {e}"))?;
        let said = Arc::new(Mutex::new(None));
        let mut reader = child.stdout.take().map(|stdout| {
            let (alignments, run, said) = (self.alignments.clone(), job.run, said.clone());
            tokio::spawn(follow(stdout, move |line| {
                match progress_line(line, heard) {
                    Some(Line::Progress(p)) => alignments.set_progress(run, p),
                    Some(Line::Error(message)) => {
                        *said.lock().unwrap_or_else(PoisonError::into_inner) = Some(message);
                    }
                    None => {}
                }
            }))
        });
        let ended = tokio::select! {
            status = child.wait() => Some(status.map_err(|e| format!("the aligner was lost: {e}"))),
            () = cancel.cancelled() => None,
            () = tokio::time::sleep(limit) => {
                Some(Err("It took too long and was stopped.".to_owned()))
            }
        };
        if !matches!(ended, Some(Ok(_))) {
            child.kill().await.ok();
        }
        if let Some(reader) = reader.as_mut()
            && tokio::time::timeout(Duration::from_secs(2), &mut *reader)
                .await
                .is_err()
        {
            reader.abort();
        }
        let status = ended.ok_or("stopped")??;
        if !status.success() {
            let said = said.lock().unwrap_or_else(PoisonError::into_inner).take();
            return Err(said.unwrap_or_else(|| {
                format!("The aligner stopped ({status}), perhaps for lack of memory.")
            }));
        }

        // The chapters' titles, for the words of a place.
        let titles = match crate::in_step::of_pair(self, job.ebook_item_id, job.audio_item_id)
            .await
            .map_err(internal)?
        {
            Some(map) => map.titles,
            None => crate::in_step::heard(self, job.audio_item_id)
                .await
                .map_err(internal)?
                .map(|h| h.audio.chapters)
                .unwrap_or_default()
                .into_iter()
                .map(|(title, seconds)| InStepTitle { seconds, title })
                .collect(),
        };
        tokio::task::spawn_blocking(move || {
            let answer = read_answer(&out)?;
            let epub = File::open(&epub).map_err(|e| format!("cannot open the ebook: {e}"))?;
            outcome(answer, epub, lengths.as_deref(), titles)
        })
        .await
        .map_err(|e| format!("cannot read the aligner's answer: {e}"))?
    }

    /// The path of a library's file, checked to be inside that library.
    async fn inside_library(&self, file: &ItemFile) -> Result<PathBuf, String> {
        let library = libraries::get(&self.db, file.library_id)
            .await
            .map_err(|e| e.to_string())?
            .ok_or("The library is gone.")?;
        let (root, path) = (PathBuf::from(library.root), file.path.clone());
        tokio::task::spawn_blocking(move || {
            open_in_root_blocking(&root, &path)
                .map(|_| root.join(&path))
                .map_err(|_| "A file of this book cannot be opened.".to_owned())
        })
        .await
        .map_err(|e| e.to_string())?
    }
}

/// Hands on the lines of a pipe, none longer than [`MAX_LINE`]: what is beyond is dropped.
async fn follow(mut pipe: impl AsyncRead + Unpin, mut line: impl FnMut(&str)) {
    let mut buffer = [0; 4096];
    let mut current = Vec::new();
    while let Ok(read @ 1..) = pipe.read(&mut buffer).await {
        for &byte in &buffer[..read] {
            if byte == b'\n' {
                line(&String::from_utf8_lossy(&current));
                current.clear();
            } else if current.len() < MAX_LINE {
                current.push(byte);
            }
        }
    }
}

#[derive(Debug, PartialEq)]
enum Line {
    Progress(f64),
    Error(String),
}

/// A line of `moreader align --progress`. Hearing the audio is nine tenths of the work.
fn progress_line(line: &str, seconds: f64) -> Option<Line> {
    let (word, rest) = line.split_once(' ')?;
    let number = |s: &str| s.parse::<f64>().ok().filter(|n| n.is_finite() && *n >= 0.0);
    match word {
        "heard" if seconds > 0.0 => Some(Line::Progress((number(rest)? / seconds).min(1.0) * 0.9)),
        "aligned" => {
            let (done, of) = rest.split_once(' ')?;
            let of = number(of)?;
            (of > 0.0).then_some(())?;
            Some(Line::Progress(0.9 + (number(done)? / of).min(1.0) * 0.1))
        }
        "error" => Some(Line::Error(rest.trim().chars().take(500).collect())),
        _ => None,
    }
}

/// The aligner's `--out`, as far as it is used.
#[derive(Debug, Deserialize)]
struct Answer {
    seconds: f64,
    #[serde(default)]
    files: Vec<f64>,
    sentences: Vec<Heard>,
}

#[derive(Debug, Deserialize)]
struct Heard {
    href: String,
    start: Option<f64>,
    end: Option<f64>,
    matched: bool,
    text: String,
}

fn nonsense() -> String {
    "The aligner's answer makes no sense.".to_owned()
}

fn read_answer(path: &Path) -> Result<Answer, String> {
    let mut json = Vec::new();
    File::open(path)
        .and_then(|f| f.take(MAX_RESULT_BYTES + 1).read_to_end(&mut json))
        .map_err(|_| "The aligner left no answer.".to_owned())?;
    if json.len() as u64 > MAX_RESULT_BYTES {
        return Err(nonsense());
    }
    let answer: Answer = serde_json::from_slice(&json).map_err(|_| nonsense())?;
    let sound = answer.seconds.is_finite()
        && answer.seconds > 0.0
        && answer.sentences.len() <= MAX_SENTENCES
        && answer.files.iter().all(|f| f.is_finite() && *f >= 0.0)
        && answer
            .sentences
            .iter()
            .all(|s| s.text.len() <= MAX_SENTENCE_BYTES);
    sound.then_some(answer).ok_or_else(nonsense)
}

/// Moves a time of the decoded files, one after the other, to the same moment in the library's
/// lengths of them: encoders pad every file, which would add up over many.
fn rebase(seconds: f64, decoded: &[f64], library: &[f64]) -> f64 {
    let (mut from, mut to) = (0.0, 0.0);
    for (i, (&d, &l)) in decoded.iter().zip(library).enumerate() {
        if seconds < from + d || i + 1 == decoded.len() {
            return to + (seconds - from).clamp(0.0, l);
        }
        from += d;
        to += l;
    }
    seconds
}

#[derive(Debug, Serialize, Deserialize)]
struct StoredChapter {
    href: String,
    /// Characters of its text.
    length: usize,
}

/// Chapter, start, end, offset, length, and whether the next sentence of the book follows.
type StoredSentence = (usize, f64, f64, usize, usize, u8);

/// What is kept of a job: times and places.
#[derive(Debug, Serialize, Deserialize)]
struct Stored {
    chapters: Vec<StoredChapter>,
    sentences: Vec<StoredSentence>,
    titles: Vec<InStepTitle>,
}

fn open_epub(file: File) -> Option<(EpubZip, scanner::epubchapter::Spine)> {
    let mut zip = EpubZip::open(file)?;
    let spine = zip.spine()?;
    let size: u64 = spine.items.iter().map(|i| i.size).sum();
    (spine.items.len() <= MAX_FILES && size <= MAX_TEXT_BYTES).then_some((zip, spine))
}

fn hundredths(seconds: f64) -> f64 {
    (seconds * 100.0).round() / 100.0
}

/// Finds the aligner's sentences in the EPUB again and keeps their times and offsets.
fn outcome(
    answer: Answer,
    epub: File,
    lengths: Option<&[f64]>,
    titles: Vec<InStepTitle>,
) -> Result<Outcome, String> {
    if let Some(lengths) = lengths {
        let said: f64 = lengths.iter().sum();
        if (answer.seconds - said).abs() > (said * 0.05).max(60.0) {
            return Err(format!(
                "This recording cannot be read: it decodes to {:.0} minutes, and lasts {:.0}.",
                answer.seconds / 60.0,
                said / 60.0
            ));
        }
    }
    let lengths = lengths.filter(|l| l.len() == answer.files.len());
    let time = |t: f64| match lengths {
        Some(lengths) => rebase(t, &answer.files, lengths),
        None => t,
    };
    let (mut zip, spine) = open_epub(epub).ok_or("The ebook cannot be read.")?;
    let mut by_href: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, sentence) in answer.sentences.iter().enumerate() {
        by_href.entry(&sentence.href).or_default().push(i);
    }
    let mut places = vec![None; answer.sentences.len()];
    let mut chapters = Vec::with_capacity(spine.items.len());
    for (index, item) in spine.items.iter().enumerate() {
        let mut length = 0;
        // Once for a file that the spine names twice.
        if let Some(of_it) = by_href.remove(item.path.as_str())
            && let Some(chapter) = zip.chapter(item).and_then(|x| Chapter::parse(&x))
        {
            length = chapter.len();
            let texts: Vec<&str> = of_it
                .iter()
                .map(|&i| answer.sentences[i].text.as_str())
                .collect();
            for (&i, place) in of_it.iter().zip(chapter.find_sentences(&texts)) {
                places[i] = place.map(|(offset, length)| (index, offset, length));
            }
        }
        chapters.push(StoredChapter {
            href: item.path.clone(),
            length,
        });
    }
    let mut sentences: Vec<StoredSentence> = Vec::new();
    let mut previous = None;
    for (i, (heard, place)) in answer.sentences.iter().zip(places).enumerate() {
        let (Some((chapter, offset, length)), Some(start), Some(end), true) =
            (place, heard.start, heard.end, heard.matched)
        else {
            continue;
        };
        if !(start >= 0.0 && end >= start && end <= answer.seconds + 1.0) {
            return Err(nonsense());
        }
        if previous.is_some_and(|p| p + 1 == i)
            && let Some(last) = sentences.last_mut()
        {
            last.5 = 1;
        }
        previous = Some(i);
        let (start, end) = (hundredths(time(start)), hundredths(time(end)));
        sentences.push((chapter, start, end, offset, length, 0));
    }
    if sentences.is_empty() {
        return Err(
            "No sentence of the book was found in the audio. Are they the same book?".to_owned(),
        );
    }
    let matched = sentences.len() as f64 / answer.sentences.len().max(1) as f64;
    let map_json = serde_json::to_string(&Stored {
        chapters,
        sentences: in_order(sentences),
        titles,
    })
    .map_err(|e| e.to_string())?;
    Ok(Outcome::Made {
        doubtful: matched < SURE,
        matched,
        map_json,
    })
}

/// The most sentences whose times go forwards with the book: one heard out of its place (a title
/// read at the start, a repeated line) would send the reader there and back.
fn in_order(sentences: Vec<StoredSentence>) -> Vec<StoredSentence> {
    // The last of the best run of each length, and for each sentence the one before it.
    let mut ends: Vec<usize> = Vec::new();
    let mut before: Vec<Option<usize>> = vec![None; sentences.len()];
    for (i, sentence) in sentences.iter().enumerate() {
        let length = ends.partition_point(|&e| sentences[e].1 <= sentence.1);
        before[i] = length.checked_sub(1).map(|l| ends[l]);
        match ends.get_mut(length) {
            Some(end) => *end = i,
            None => ends.push(i),
        }
    }
    let mut keep = vec![false; sentences.len()];
    let mut at = ends.last().copied();
    while let Some(i) = at {
        keep[i] = true;
        at = before[i];
    }
    let mut out: Vec<StoredSentence> = Vec::new();
    for (i, mut sentence) in sentences.into_iter().enumerate() {
        if !keep[i] {
            // What was before it no longer has its follower.
            if let Some(last) = out.last_mut() {
                last.5 = 0;
            }
            continue;
        }
        sentence.2 = sentence.2.max(sentence.1);
        out.push(sentence);
    }
    out
}

/// `[seconds, chapter, progression]`: the start of every sentence, and the end of the last one
/// before something that is not in both.
fn anchors(stored: &Stored) -> Vec<(f64, usize, f64)> {
    let progression = |chapter: usize, offset: usize| {
        let length = stored.chapters.get(chapter).map_or(0, |c| c.length);
        // A millionth of a chapter is less than a letter. Written out in full, these digits would be
        // half of an answer that has thousands of them, and the half that does not compress.
        (offset.min(length) as f64 / length.max(1) as f64 * 1e6).round() / 1e6
    };
    let mut out = Vec::with_capacity(stored.sentences.len());
    for (i, &(chapter, start, end, offset, length, follows)) in stored.sentences.iter().enumerate()
    {
        out.push((start, chapter, progression(chapter, offset)));
        let next = stored.sentences.get(i + 1);
        let joined = follows == 1 && next.is_some_and(|n| n.0 == chapter && n.1 - end <= PAUSE);
        if !joined {
            let end = next.map_or(end, |n| end.min(n.1));
            out.push((end, chapter, progression(chapter, offset + length)));
        }
    }
    out
}

/// The files of a pair and what they are recognised by.
struct PairFiles {
    epub: ItemFile,
    audio: Vec<ItemFile>,
    ebook_fingerprint: String,
    audio_fingerprint: String,
}

/// `None` when one of the two has no file to read.
async fn pair_files(
    state: &AppState,
    ebook: i64,
    audio: i64,
) -> Result<Option<PairFiles>, ApiError> {
    let epub = items::files(&state.db, ebook)
        .await?
        .into_iter()
        .find(|f| f.missing_since.is_none() && f.path.to_ascii_lowercase().ends_with(".epub"));
    let audio: Vec<ItemFile> = items::files(&state.db, audio)
        .await?
        .into_iter()
        .filter(|f| f.missing_since.is_none())
        .collect();
    let Some(epub) = epub.filter(|_| !audio.is_empty()) else {
        return Ok(None);
    };
    let ebook_fingerprint = format!("{VERSION}:{}:{}", epub.fingerprint, epub.size);
    let mut hash = Sha256::new();
    hash.update(VERSION.to_string());
    for file in &audio {
        hash.update(format!("|{}:{}", file.fingerprint, file.size));
    }
    let audio_fingerprint = hex(&hash.finalize()[..16]);
    Ok(Some(PairFiles {
        epub,
        audio,
        ebook_fingerprint,
        audio_fingerprint,
    }))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn fresh(row: &Alignment, pair: &PairFiles) -> bool {
    row.ebook_fingerprint.as_ref() == Some(&pair.ebook_fingerprint)
        && row.audio_fingerprint.as_ref() == Some(&pair.audio_fingerprint)
}

/// A finished alignment that is in use, of files that have not changed since. What it found is
/// hundreds of KB, and read only when it is wanted.
pub(crate) struct InUse {
    row: Alignment,
    epub: ItemFile,
}

/// The caller has checked that the user may see both items.
pub(crate) async fn in_use(
    state: &AppState,
    ebook: i64,
    audio: i64,
) -> Result<Option<InUse>, ApiError> {
    let Some(row) = alignments::get(&state.db, ebook, audio)
        .await?
        .filter(|r| JobState::parse(&r.state) == Some(JobState::Done))
    else {
        return Ok(None);
    };
    let Some(pair) = pair_files(state, ebook, audio)
        .await?
        .filter(|p| fresh(&row, p))
    else {
        return Ok(None);
    };
    Ok(Some(InUse {
        row,
        epub: pair.epub,
    }))
}

impl InUse {
    async fn stored(&self, state: &AppState) -> Result<Option<Stored>, ApiError> {
        let (ebook, audio) = (self.row.ebook_item_id, self.row.audio_item_id);
        alignments::map(&state.db, ebook, audio)
            .await?
            .map(|json| serde_json::from_str(&json).map_err(ApiError::internal))
            .transpose()
    }

    /// `None` when it was removed meanwhile.
    pub(crate) async fn in_step(self, state: &AppState) -> Result<Option<InStep>, ApiError> {
        let Some(stored) = self.stored(state).await? else {
            return Ok(None);
        };
        Ok(Some(InStep {
            level: 2,
            ebook_item_id: self.row.ebook_item_id,
            audio_item_id: self.row.audio_item_id,
            anchors: anchors(&stored),
            chapters: stored.chapters.into_iter().map(|c| c.href).collect(),
            titles: stored.titles,
            made_at: self.row.made_at.unwrap_or_default(),
        }))
    }

    /// Of the answer `what` made from it. Everything in the answers comes from this run and these
    /// files, and from the code ([`ANSWERS`]).
    pub(crate) fn etag(&self, what: &str) -> String {
        let hash = Sha256::digest(format!(
            "{ANSWERS}|{}|{:?}|{:?}|{}|{what}",
            self.row.run, self.row.ebook_fingerprint, self.row.audio_fingerprint, self.epub.id,
        ));
        format!("\"{}\"", hex(&hash[..8]))
    }

    /// The sentences with their words, read from the book. `None` if it cannot be opened now.
    pub(crate) async fn sentences(
        self,
        state: &AppState,
        chapter: Option<usize>,
    ) -> Result<Option<InStepSentences>, ApiError> {
        let Some(stored) = self.stored(state).await? else {
            return Ok(None);
        };
        let Some(library) = libraries::get(&state.db, self.epub.library_id).await? else {
            return Ok(None);
        };
        let _turn = state
            .places
            .turns
            .acquire()
            .await
            .map_err(ApiError::internal)?;
        tokio::task::spawn_blocking(move || {
            let file = open_in_root_blocking(Path::new(&library.root), &self.epub.path).ok()?;
            let (mut zip, spine) = open_epub(file)?;
            let mut chapters: Vec<InStepChapter> = Vec::new();
            let mut open: Option<(usize, Option<Chapter>)> = None;
            for &(index, start, end, offset, length, _) in &stored.sentences {
                if chapter.is_some_and(|c| c != index) {
                    continue;
                }
                if open.as_ref().is_none_or(|(i, _)| *i != index) {
                    let parsed = spine
                        .items
                        .get(index)
                        .and_then(|item| zip.chapter(item))
                        .and_then(|x| Chapter::parse(&x));
                    open = Some((index, parsed));
                }
                let (Some((_, Some(text))), Some(known)) =
                    (open.as_ref(), stored.chapters.get(index))
                else {
                    continue;
                };
                if chapters.last().is_none_or(|c| c.chapter != index) {
                    chapters.push(InStepChapter {
                        chapter: index,
                        href: known.href.clone(),
                        length: known.length,
                        sentences: Vec::new(),
                    });
                }
                if let Some(into) = chapters.last_mut() {
                    into.sentences.push(InStepSentence {
                        start,
                        end,
                        offset,
                        length,
                        text: text.text(offset, length),
                    });
                }
            }
            Some(InStepSentences {
                ebook_item_id: self.row.ebook_item_id,
                audio_item_id: self.row.audio_item_id,
                made_at: self.row.made_at.unwrap_or_default(),
                chapters,
            })
        })
        .await
        .map_err(ApiError::internal)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AlignmentState {
    /// Nothing was made, or what was made is stale (`reason` is `stale`).
    None,
    Queued,
    Running,
    /// In use.
    Done,
    /// Too few sentences matched: not used until it is accepted.
    Doubtful,
    Failed,
}

/// Where "follow the voice" stands for one book.
#[derive(Debug, Serialize, ToSchema)]
pub struct AlignmentStatus {
    pub state: AlignmentState,
    /// 0 to 1 while running.
    #[schema(required = true)]
    pub progress: Option<f64>,
    /// The share of the sentences that were found in the audio, 0 to 1.
    #[schema(required = true)]
    pub matched: Option<f64>,
    /// The language of the book (`en`, `pt`).
    #[schema(required = true)]
    pub language: Option<String>,
    pub model_installed: bool,
    /// False: nothing can be done for this book, `reason` says why.
    pub possible: bool,
    /// `no_pair`, `language` (not possible), or `stale` (a file changed since it was made).
    #[schema(required = true)]
    pub reason: Option<String>,
    /// Why the last job failed.
    #[schema(required = true)]
    pub error: Option<String>,
    /// Unix seconds.
    #[schema(required = true)]
    pub made_at: Option<i64>,
}

/// What there is of a book for an alignment.
struct Book {
    /// The pairs with files to read, the one the caller used last first.
    pairs: Vec<(i64, i64, PairFiles)>,
    language: Option<&'static str>,
}

impl Book {
    /// The job that was asked for last.
    async fn job(&self, state: &AppState) -> Result<Option<(Alignment, &PairFiles)>, ApiError> {
        let mut found: Option<(Alignment, &PairFiles)> = None;
        for (ebook, audio, files) in &self.pairs {
            if let Some(row) = alignments::get(&state.db, *ebook, *audio).await?
                && found
                    .as_ref()
                    .is_none_or(|(f, _)| row.queued_at > f.queued_at)
            {
                found = Some((row, files));
            }
        }
        Ok(found)
    }

    fn reason(&self) -> Option<&'static str> {
        if self.pairs.is_empty() {
            Some("no_pair")
        } else if self.language.is_none() {
            Some("language")
        } else {
            None
        }
    }
}

async fn book(state: &AppState, access: &Access, work_id: i64) -> Result<Book, ApiError> {
    crate::access::require_work(state, access, work_id).await?;
    let ebooks = in_step::candidates(&state.db, access, work_id, ItemKind::Epub).await?;
    let audios = in_step::candidates(&state.db, access, work_id, ItemKind::Audio).await?;
    let mut pairs = Vec::new();
    for ebook in ebooks.iter().take(TRIED) {
        for audio in audios.iter().take(TRIED) {
            if let Some(files) = pair_files(state, ebook.item_id, audio.item_id).await? {
                pairs.push((ebook.item_id, audio.item_id, files));
            }
        }
    }
    let language = works::get(&state.db, work_id)
        .await?
        .and_then(|w| w.work.language)
        .and_then(|code| crate::voice_models::model_language(&code));
    Ok(Book { pairs, language })
}

/// Where the alignment of a book stands.
#[utoipa::path(
    get, path = "/api/v1/works/{id}/alignment", operation_id = "alignment", tag = "follow-the-voice",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Work id")),
    responses(
        (status = 200, body = AlignmentStatus),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Not an admin (`admin_required`)", body = ErrorBody),
        (status = 404, description = "No such work", body = ErrorBody),
    )
)]
pub(crate) async fn get(
    State(state): State<AppState>,
    user: AdminUser,
    ApiPath(work_id): ApiPath<i64>,
) -> Result<Json<AlignmentStatus>, ApiError> {
    let book = book(&state, &user.access, work_id).await?;
    let mut status = AlignmentStatus {
        state: AlignmentState::None,
        progress: None,
        matched: None,
        language: book.language.map(str::to_owned),
        model_installed: book.language.is_some_and(|l| {
            state
                .voice_models()
                .installed(state.config_dir(), l)
                .is_some()
        }),
        possible: book.reason().is_none(),
        reason: book.reason().map(str::to_owned),
        error: None,
        made_at: None,
    };
    if let Some((row, files)) = book.job(&state).await?
        && let Some(job) = JobState::parse(&row.state)
    {
        let ended = matches!(job, JobState::Done | JobState::Doubtful | JobState::Failed);
        // A job that failed before it read its files has none to compare.
        if ended && row.ebook_fingerprint.is_some() && !fresh(&row, files) {
            status.reason = status.reason.or_else(|| Some("stale".to_owned()));
        } else {
            status.state = match job {
                JobState::Queued => AlignmentState::Queued,
                JobState::Running => AlignmentState::Running,
                JobState::Done => AlignmentState::Done,
                JobState::Doubtful => AlignmentState::Doubtful,
                JobState::Failed => AlignmentState::Failed,
            };
            status.progress = (job == JobState::Running)
                .then(|| state.alignments.progress_of(row.run).unwrap_or(0.0));
            status.matched = row.matched;
            status.error = row.error;
            status.made_at = row.made_at;
        }
    }
    Ok(Json(status))
}

/// Start the alignment of a book, or do it again.
#[utoipa::path(
    post, path = "/api/v1/works/{id}/alignment", operation_id = "start_alignment", tag = "follow-the-voice",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Work id")),
    responses(
        (status = 202, description = "Queued (or it is queued or running already)"),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Not an admin (`admin_required`)", body = ErrorBody),
        (status = 404, description = "No such work", body = ErrorBody),
        (status = 409, description = "The voice model is not installed (`no_model`), or nothing can be done (`no_pair`, `language`)", body = ErrorBody),
    )
)]
pub(crate) async fn start(
    State(state): State<AppState>,
    user: AdminUser,
    ApiPath(work_id): ApiPath<i64>,
) -> Result<StatusCode, ApiError> {
    let book = book(&state, &user.access, work_id).await?;
    let conflict = |code, message: &str| ApiError::new(StatusCode::CONFLICT, code, message);
    let (Some((ebook, audio, _)), Some(language)) = (book.pairs.first(), book.language) else {
        return Err(match book.reason() {
            Some("language") => conflict(
                "language",
                "There is no voice model for the language of this book.",
            ),
            _ => conflict(
                "no_pair",
                "This book has no EPUB and audiobook that can be aligned.",
            ),
        });
    };
    if state
        .voice_models()
        .installed(state.config_dir(), language)
        .is_none()
    {
        return Err(conflict("no_model", "The voice model is not installed."));
    }
    // The pair it was done for before, so that a book keeps one result.
    let (ebook, audio) = match book.job(&state).await? {
        Some((row, _)) => (row.ebook_item_id, row.audio_item_id),
        None => (*ebook, *audio),
    };
    alignments::enqueue(&state.db, ebook, audio, language, unix_now()).await?;
    state.alignments.wake.notify_one();
    Ok(StatusCode::ACCEPTED)
}

/// Use a doubtful alignment all the same.
#[utoipa::path(
    post, path = "/api/v1/works/{id}/alignment/accept", operation_id = "accept_alignment", tag = "follow-the-voice",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Work id")),
    responses(
        (status = 204, description = "In use"),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Not an admin (`admin_required`)", body = ErrorBody),
        (status = 404, description = "No such work", body = ErrorBody),
        (status = 409, description = "There is no doubtful alignment (`not_doubtful`)", body = ErrorBody),
    )
)]
pub(crate) async fn accept(
    State(state): State<AppState>,
    user: AdminUser,
    ApiPath(work_id): ApiPath<i64>,
) -> Result<StatusCode, ApiError> {
    let book = book(&state, &user.access, work_id).await?;
    if let Some((row, files)) = book.job(&state).await?
        && fresh(&row, files)
        && alignments::accept(&state.db, row.ebook_item_id, row.audio_item_id).await?
    {
        return Ok(StatusCode::NO_CONTENT);
    }
    Err(ApiError::new(
        StatusCode::CONFLICT,
        "not_doubtful",
        "There is no doubtful alignment to accept.",
    ))
}

/// Stop the job, or remove its result: the chapters alone keep the two formats in step again.
#[utoipa::path(
    delete, path = "/api/v1/works/{id}/alignment", operation_id = "remove_alignment", tag = "follow-the-voice",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Work id")),
    responses(
        (status = 204, description = "Stopped or removed"),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Not an admin (`admin_required`)", body = ErrorBody),
        (status = 404, description = "No such work", body = ErrorBody),
    )
)]
pub(crate) async fn remove(
    State(state): State<AppState>,
    user: AdminUser,
    ApiPath(work_id): ApiPath<i64>,
) -> Result<StatusCode, ApiError> {
    crate::access::require_work(&state, &user.access, work_id).await?;
    // Every pair, also of files that are missing now.
    let all = items::for_work(&state.db, work_id).await?;
    for ebook in all.iter().filter(|i| i.kind == ItemKind::Epub) {
        for audio in all.iter().filter(|i| i.kind == ItemKind::Audio) {
            if let Some(row) = alignments::get(&state.db, ebook.id, audio.id).await? {
                alignments::delete(&state.db, ebook.id, audio.id).await?;
                state.alignments.stop(row.run);
            }
        }
    }
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lines_of_the_aligner() {
        assert_eq!(progress_line("heard 50", 100.0), Some(Line::Progress(0.45)));
        assert_eq!(progress_line("heard 500", 100.0), Some(Line::Progress(0.9)));
        assert_eq!(
            progress_line("aligned 1 2", 100.0),
            Some(Line::Progress(0.9 + 0.5 * 0.1))
        );
        assert_eq!(
            progress_line("error no", 100.0),
            Some(Line::Error("no".to_owned()))
        );
        for junk in [
            "heard NaN",
            "heard -1",
            "aligned 1 0",
            "anchored 4",
            "x",
            "",
        ] {
            assert_eq!(progress_line(junk, 100.0), None, "{junk}");
        }
    }

    #[test]
    fn times_follow_the_library_lengths_of_the_files() {
        // Each decoded file is half a second longer than the library says.
        let (decoded, library) = ([10.5, 10.5, 10.5], [10.0, 10.0, 10.0]);
        assert_eq!(rebase(1.0, &decoded, &library), 1.0);
        assert_eq!(rebase(11.5, &decoded, &library), 11.0);
        assert_eq!(rebase(22.0, &decoded, &library), 21.0);
        assert_eq!(rebase(10.4, &decoded, &library), 10.0);
    }

    #[test]
    fn a_sentence_out_of_its_place_is_left_out() {
        let s = |start: f64, follows| (0, start, start + 1.0, 0, 1, follows);
        let kept = in_order(vec![s(1.0, 1), s(90.0, 1), s(3.0, 1), s(4.0, 0)]);
        assert_eq!(kept, [s(1.0, 0), s(3.0, 1), s(4.0, 0)]);
    }
}
