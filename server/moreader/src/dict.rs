//! `moreader dict build`: make an offline dictionary (ADR 0020).
//!
//! ```text
//! moreader dict build --lang en --input FILE [--targets pt,es] [--config-dir DIR]
//! ```
//! FILE is a wiktextract JSON Lines file from <https://kaikki.org> (one language, or all of them),
//! gzipped or not. The dictionary is written to `<config>/dictionaries/<lang>.sqlite`, replacing
//! an older one at once when it is complete; a running server uses it from the next request. The
//! config folder is `--config-dir`, else `MOREADER_CONFIG_DIR`, else `/config`.

use std::path::PathBuf;

use anyhow::{Context, bail};
use dictionary::{BuildOptions, BuildStats};

const USAGE: &str = "usage: moreader dict build --lang <code> --input <file.jsonl[.gz]> [--targets pt,es] [--config-dir <dir>]";

/// The command line after `dict`.
pub fn parse(
    args: &[String],
    config_dir: Option<String>,
    built_at: i64,
) -> anyhow::Result<BuildOptions> {
    let mut args = args.iter();
    if args.next().map(String::as_str) != Some("build") {
        bail!("{USAGE}");
    }
    let (mut lang, mut input, mut targets, mut dir) = (None, None, Vec::new(), config_dir);
    while let Some(arg) = args.next() {
        let (name, value) = match arg.split_once('=') {
            Some((name, value)) => (name, value.to_owned()),
            None => (
                arg.as_str(),
                args.next()
                    .with_context(|| format!("{arg} needs a value\n{USAGE}"))?
                    .clone(),
            ),
        };
        match name {
            "--lang" => lang = Some(value),
            "--input" => input = Some(PathBuf::from(value)),
            "--targets" => {
                targets = value
                    .split(',')
                    .map(str::trim)
                    .filter(|t| !t.is_empty())
                    .map(str::to_owned)
                    .collect();
            }
            "--config-dir" => dir = Some(value),
            other => bail!("unknown option {other}\n{USAGE}"),
        }
    }
    let lang = lang.with_context(|| format!("--lang is missing\n{USAGE}"))?;
    if !dictionary::valid_lang(&lang) {
        bail!("--lang must be a language code such as en, not {lang:?}");
    }
    Ok(BuildOptions {
        lang,
        targets,
        input: input.with_context(|| format!("--input is missing\n{USAGE}"))?,
        dir: PathBuf::from(dir.unwrap_or_else(|| "/config".into())).join(dictionary::DIR),
        built_at,
        max_input_bytes: dictionary::MAX_INPUT_BYTES,
    })
}

/// Build, printing how far it is.
pub async fn run(options: BuildOptions) -> anyhow::Result<()> {
    if options.targets.is_empty() {
        eprintln!("no --targets: the dictionary will have no translations");
    }
    let mut progress = |s: &BuildStats| {
        if s.finishing {
            eprintln!("{} lines read, finishing", s.lines);
        } else if s.lines.is_multiple_of(100_000) {
            eprintln!("{} lines read, {} entries", s.lines, s.entries);
        }
    };
    let stats = dictionary::build(&options, &mut progress).await?;
    println!(
        "built {}: {} entries, {} forms, {} phrases, {} translations, {:.1} MB \
         ({} lines, {} unreadable)",
        options
            .dir
            .join(format!("{}.sqlite", options.lang))
            .display(),
        stats.entries,
        stats.forms,
        stats.phrases,
        stats.translations,
        stats.bytes as f64 / 1e6,
        stats.lines,
        stats.bad_lines,
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::parse;
    use std::path::Path;

    fn args(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn the_command_line() {
        let o = parse(
            &args("build --lang en --input a.jsonl.gz --targets=pt,es"),
            Some("/data".into()),
            5,
        )
        .unwrap();
        assert_eq!(o.lang, "en");
        assert_eq!(o.input, Path::new("a.jsonl.gz"));
        assert_eq!(o.targets, ["pt", "es"]);
        assert_eq!(o.dir, Path::new("/data/dictionaries"));
        assert_eq!(o.built_at, 5);
        let o = parse(&args("build --lang=pt --input x --config-dir /c"), None, 0).unwrap();
        assert_eq!(o.dir, Path::new("/c/dictionaries"));
        assert!(o.targets.is_empty());
        for bad in [
            "",
            "lookup",
            "build --lang en",
            "build --input x",
            "build --lang ../x --input y",
            "build --lang en --input x --colour red",
            "build --lang en --input",
        ] {
            assert!(parse(&args(bad), None, 0).is_err(), "{bad:?}");
        }
    }
}
