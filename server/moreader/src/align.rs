//! `moreader align` (hidden, the trial of ADR 0040): the times of the sentences of an EPUB in its
//! audiobook, as JSON.
//!
//! ```text
//! moreader align --model DIR --epub FILE --audio FILE... --out FILE
//!                [--language en|pt] [--threads 4] [--memory-mb 1500] [--progress]
//! ```
//! With `--progress`, as the server runs it for one job: lines on stdout (`heard <seconds>`,
//! `anchored <n>`, `aligned <n> <of>`, `error <message>`), low priority, and the first to go when
//! memory runs out.
//! DIR is a voice model (see `align::model`). Nothing is downloaded, and no book file is written.

use std::fs::File;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::Instant;

use align::{Chapter, Language, Options, Progress, QuartzNet};
use anyhow::{Context, bail};
use scanner::epubchapter::EpubZip;

const USAGE: &str = "usage: moreader align --model <dir> --epub <file> --audio <file>... --out <json> [--language en|pt] [--threads n] [--memory-mb n] [--progress]";

#[derive(Debug, PartialEq)]
struct Command {
    model: PathBuf,
    epub: PathBuf,
    audio: Vec<PathBuf>,
    out: PathBuf,
    language: Option<String>,
    threads: usize,
    memory_mb: usize,
    progress: bool,
}

fn parse(args: &[String]) -> anyhow::Result<Command> {
    let (mut model, mut epub, mut out, mut language) = (None, None, None, None);
    let mut audio = Vec::new();
    let mut options = Options::default();
    let mut progress = false;
    let mut args = args.iter().peekable();
    while let Some(name) = args.next() {
        if name == "--progress" {
            progress = true;
            continue;
        }
        let value = args
            .next()
            .with_context(|| format!("{name} needs a value\n{USAGE}"))?;
        let number = || {
            value
                .parse::<usize>()
                .ok()
                .filter(|&n| n > 0)
                .with_context(|| format!("{name} needs a number\n{USAGE}"))
        };
        match name.as_str() {
            "--model" => model = Some(PathBuf::from(value)),
            "--epub" => epub = Some(PathBuf::from(value)),
            "--out" => out = Some(PathBuf::from(value)),
            "--language" => language = Some(value.clone()),
            "--threads" => options.threads = number()?,
            "--memory-mb" => options.memory_mb = number()?,
            "--audio" => {
                audio.push(PathBuf::from(value));
                while let Some(file) = args.next_if(|a| !a.starts_with("--")) {
                    audio.push(PathBuf::from(file));
                }
            }
            other => bail!("unknown option {other}\n{USAGE}"),
        }
    }
    if audio.is_empty() {
        bail!("--audio is missing\n{USAGE}");
    }
    Ok(Command {
        model: model.with_context(|| format!("--model is missing\n{USAGE}"))?,
        epub: epub.with_context(|| format!("--epub is missing\n{USAGE}"))?,
        audio,
        out: out.with_context(|| format!("--out is missing\n{USAGE}"))?,
        language,
        threads: options.threads,
        memory_mb: options.memory_mb,
        progress,
    })
}

/// The most text of a book, in bytes as it is unpacked: a spine may name one large file thousands of
/// times. The server reads no more of a book either, so more would be worked on for nothing.
const MAX_TEXT_BYTES: usize = 64 * 1024 * 1024;

/// The files of the spine that are read in order.
fn chapters(epub: &Path, most: usize) -> anyhow::Result<Vec<Chapter>> {
    let file = File::open(epub).with_context(|| format!("cannot open {}", epub.display()))?;
    let mut book = EpubZip::open(file).context("not an EPUB")?;
    let spine = book.spine().context("an EPUB without a spine")?;
    let (mut chapters, mut bytes) = (Vec::new(), 0);
    for item in spine.items.iter().filter(|i| i.linear && i.markup) {
        let Some(xhtml) = book.chapter(item) else {
            continue;
        };
        bytes += xhtml.len();
        if bytes > most {
            bail!("the book has too much text");
        }
        chapters.push(Chapter {
            href: item.path.clone(),
            xhtml,
        });
    }
    Ok(chapters)
}

/// `--language`, else what the model's `voice.json` says.
fn language(command: &Command) -> anyhow::Result<Language> {
    let code = match &command.language {
        Some(code) => code.clone(),
        None => {
            let path = command.model.join("voice.json");
            let json = std::fs::read(&path)
                .with_context(|| format!("no --language and no {}", path.display()))?;
            serde_json::from_slice::<serde_json::Value>(&json)?["language"]
                .as_str()
                .context("voice.json names no language")?
                .to_owned()
        }
    };
    Language::from_code(&code).with_context(|| format!("no rules for the language {code:?}"))
}

/// A line to the server. When the server is gone, so is the reason to go on.
fn tell(line: std::fmt::Arguments<'_>) {
    let mut out = std::io::stdout().lock();
    if writeln!(out, "{line}").and_then(|()| out.flush()).is_err() {
        std::process::exit(1);
    }
}

/// Behind the server in everything. The disk follows the processor's priority, and neither failing
/// is a reason not to work. Threads started later inherit both.
fn yield_to_the_server() {
    let _ = rustix::process::nice(10);
    let _ = std::fs::write("/proc/self/oom_score_adj", "1000");
}

pub fn run(args: &[String]) -> anyhow::Result<()> {
    let command = parse(args)?;
    if !command.progress {
        return work(&command);
    }
    yield_to_the_server();
    work(&command).inspect_err(|e| {
        let message = format!("{e:#}").replace(['\n', '\r'], " ");
        tell(format_args!("error {message}"));
    })
}

fn work(command: &Command) -> anyhow::Result<()> {
    let language = language(command)?;
    let chapters = chapters(&command.epub, MAX_TEXT_BYTES)?;
    let started = Instant::now();
    let model = QuartzNet::load(&command.model)?;
    eprintln!("model loaded in {:.1} s", started.elapsed().as_secs_f64());
    let options = Options {
        threads: command.threads,
        memory_mb: command.memory_mb,
    };
    let mut shown = 0.0;
    let result = align::align(
        &model,
        &chapters,
        language,
        &command.audio,
        options,
        &mut |progress| {
            let now = started.elapsed().as_secs_f64();
            if command.progress {
                match progress {
                    Progress::Heard(seconds) => tell(format_args!("heard {seconds:.0}")),
                    Progress::Anchored(anchors) => tell(format_args!("anchored {anchors}")),
                    Progress::Aligned(n, of) => tell(format_args!("aligned {n} {of}")),
                }
                return;
            }
            match progress {
                Progress::Heard(seconds) if seconds >= shown + 300.0 => {
                    shown = seconds;
                    eprintln!("{now:.0} s: heard {:.0} minutes", seconds / 60.0);
                }
                Progress::Anchored(anchors) => eprintln!("{now:.0} s: {anchors} anchors"),
                _ => {}
            }
        },
    )?;
    let matched = result.sentences.iter().filter(|s| s.matched).count();
    eprintln!(
        "{:.1} s: {:.0} s of audio, {matched} of {} sentences matched",
        started.elapsed().as_secs_f64(),
        result.seconds,
        result.sentences.len()
    );
    std::fs::write(&command.out, serde_json::to_vec(&result)?)
        .with_context(|| format!("cannot write {}", command.out.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(line: &str) -> Vec<String> {
        line.split(' ').map(str::to_owned).collect()
    }

    /// The process would be killed for its memory, and with no limit on the container the machine
    /// would be short of it.
    #[test]
    fn a_book_that_names_one_chapter_again_and_again_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let epub = dir.path().join("b.epub");
        let spine = "<itemref idref=\"c\"/>".repeat(9);
        let package = format!(
            "<package><manifest><item id=\"c\" href=\"c.xhtml\" \
             media-type=\"application/xhtml+xml\"/></manifest><spine>{spine}</spine></package>"
        );
        scanner::testutil::write_zip(
            &epub,
            &[
                (
                    "META-INF/container.xml",
                    b"<container><rootfile full-path=\"p.opf\"/></container>",
                ),
                ("p.opf", package.as_bytes()),
                ("c.xhtml", &[b' '; 1000]),
            ],
        );
        assert_eq!(chapters(&epub, 9_000).unwrap().len(), 9);
        let error = chapters(&epub, 8_999).unwrap_err();
        assert_eq!(error.to_string(), "the book has too much text");
    }

    #[test]
    fn the_command_line() {
        let command = parse(&args(
            "--model m --audio a.mp3 b.mp3 --epub e --out o --threads 2",
        ))
        .unwrap();
        assert_eq!(command.audio, [PathBuf::from("a.mp3"), "b.mp3".into()]);
        assert_eq!((command.threads, command.memory_mb), (2, 1500));
        assert!(parse(&args("--model m --epub e --out o")).is_err());
        assert!(parse(&args("--threads 0")).is_err());
        assert!(parse(&args("--what 1")).is_err());
        let command = parse(&args("--progress --model m --epub e --out o --audio a")).unwrap();
        assert!(command.progress);
    }
}
