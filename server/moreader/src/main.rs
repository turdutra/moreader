//! The moreader server binary.
//!
//! `moreader`          start the server
//! `moreader openapi`  print the OpenAPI document (used by `just openapi` and CI)
//! `moreader healthcheck`  exit 0 if the local server is healthy (Docker HEALTHCHECK)
//! `moreader dict build`  build an offline dictionary from a Wiktionary extract (see [`dict`])
//!
//! The web client (`web/build`) is embedded in the binary and served for every non-API path.
//!
//! Configuration comes from environment variables (see `compose.yaml`):
//! - `MOREADER_BIND` (default `0.0.0.0:8080`): address to listen on.
//! - `MOREADER_CONFIG_DIR` (default `/config`): the writable state folder. It is created if
//!   missing and holds the SQLite database `moreader.db`. Only `moreader` (the server) opens it;
//!   `openapi` and `healthcheck` do not touch it.
//! - `MOREADER_ADMIN_USER` + `MOREADER_ADMIN_PASSWORD`: if both are set and there are no users
//!   yet, an admin with these credentials is created at startup. Ignored once any user exists.
//!   Without them, the first admin is created through `POST /api/v1/setup`, which asks for a
//!   one-time setup code: it is logged at startup and written to `<config>/setup-code.txt`
//!   (ADR 0019).
//! - `MOREADER_APP_PASSWORD_MAX_IDLE_DAYS` (default off): revoke app passwords (OPDS, KOReader)
//!   not used for this many days. Sessions idle for 90 days are always deleted, at startup and
//!   once a day.
//! - `MOREADER_TRUST_PROXY` (default off): set to `1`/`true` when a reverse proxy (e.g.
//!   `tailscale serve`) is in front, so `X-Forwarded-For` is used as the client address for the
//!   login rate limit. Leave it off when clients connect directly.
//! - `MOREADER_LIBRARIES` (optional): library folders to create at startup, as comma-separated
//!   `Name=/path` entries, each optionally followed by `|ebooks`, `|audiobooks` or `|mixed`, e.g.
//!   `Books=/books,Audiobooks=/audiobooks`. A folder that is already a library is left alone, so
//!   it is safe to keep set (also while it is not mounted). A new one that does not exist stops the
//!   server with a clear error.
//!   Admins can also manage libraries through `/api/v1/libraries`.
//! - `MOREADER_RESCAN_MINUTES` (default `360`): every library is scanned at startup and then again
//!   every this many minutes; `0` turns the periodic rescan off (admins can still ask for a scan
//!   through `POST /api/v1/libraries/{id}/scan`). Items that have been missing for more than 30
//!   days are purged once a day.
//! - `MOREADER_WATCH` (default on): the library folders are watched (inotify), and a library is
//!   scanned when its files have been quiet for 30 s. Set to `0`/`false`/`off` to turn it off.
//!   Changes that other machines make to a network share are not seen: the rescan finds them.
//! - `MOREADER_FULL_RESCAN` (default off): scans read only new and changed files (by size,
//!   modification time and inode). Set to `1` to make the startup scan read every file again;
//!   `POST /api/v1/libraries/{id}/scan?full=true` does it for one library.
//! - `MOREADER_PARSE_TIMEOUT_SECS` (default `60`): a file whose parser takes longer is set aside
//!   (the Inbox lists it) until an admin retries it. So is a file that was being read when the
//!   process died, the second time.
//! - `MOREADER_PDF_MAX_MB` (default `64`): the biggest PDF loaded into memory for its title and
//!   page count; of a bigger one only the end is read.
//! - `MOREADER_MATCH_THRESHOLD` (default `0.85`): the score (0 to 1) a metadata candidate needs to
//!   be applied without asking; below it the book goes to the Inbox.
//! - `MOREADER_AUTO_MATCH` (default on): set to `0`/`false`/`off` to stop the background job that
//!   asks the metadata providers about new books after each scan (manual matching still works).
//! - `MOREADER_PAGE_CACHE_MB` (default `2048`): how much disk the cache of comic pages
//!   (`<config>/cache/pages`: pages of 7z and RAR comics, resized pages) may use before the least
//!   recently used are deleted. It is only a cache: deleting it loses nothing. A 7z or RAR comic
//!   that unpacks to more than this cannot be read.
//! - `MOREADER_ANILIST` (default on): set to `0`/`false`/`off` to turn AniList (manga, ADR 0029)
//!   off.
//! - `MOREADER_HARDCOVER_TOKEN`, `MOREADER_GOOGLE_BOOKS_KEY`: keys of the metadata providers
//!   (Hardcover is off without its token, Google Books without its key). Open Library and
//!   Audnexus need no key.
//! - `MOREADER_SMTP_HOST`, `MOREADER_SMTP_PORT`, `MOREADER_SMTP_USER`, `MOREADER_SMTP_PASSWORD`,
//!   `MOREADER_SMTP_FROM`, `MOREADER_SMTP_SECURITY` (`starttls`, `tls` or `none`): the mail server
//!   for "send to e-reader" (ADR 0014). Off without `MOREADER_SMTP_HOST`.
//!   `MOREADER_SEND_MAX_MB` (default `50`): the biggest file that may be mailed.
//! - `MOREADER_LIBRETRANSLATE_URL` (optional): the address of a LibreTranslate server of your own
//!   (`http://libretranslate:5000`); it turns on `POST /api/v1/translate` for the web reader.
//!   `MOREADER_LIBRETRANSLATE_KEY`: its API key, if it asks for one (ADR 0020).
//! - `MOREADER_DICT_SOURCE_URL` (tests only): where the dictionary files are downloaded from,
//!   instead of `https://kaikki.org/dictionary`.
//! - `MOREADER_ALIGN_THREADS`, `MOREADER_ALIGN_MEMORY_MB`: how much "Follow the voice" may take
//!   while it aligns a book (ADR 0040).
//! - `RUST_LOG` (default `info`).
//!
//! Memory (ADR 0018): the runtime has few threads (see [`WORKER_THREADS`], [`BLOCKING_THREADS`]),
//! and the image sets the `MALLOC_*` variables of glibc (see the Dockerfile).

mod align;
mod config_dir;
mod connections;
mod dict;
mod purge;
mod scanning;
mod supervise;
mod watching;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use tracing_subscriber::EnvFilter;

use crate::supervise::keep_running;

/// The most threads that serve requests. A household server waits on its disks, not its cores.
const WORKER_THREADS: usize = 4;
/// The most threads for blocking work (file reads, archive and image decoding, password hashes).
/// Tokio's default is 512, each with a stack and, in glibc, a memory pool of its own. More work
/// than this queues. The scan takes one; decodes and hashes are limited far below it.
const BLOCKING_THREADS: usize = 32;

fn main() -> anyhow::Result<()> {
    match std::env::args().nth(1).as_deref() {
        Some("openapi") => {
            print!("{}", api::openapi_json());
            Ok(())
        }
        // Run by Docker every half minute: one thread is plenty.
        Some("healthcheck") => tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?
            .block_on(healthcheck()),
        // Run by the server for one job (ADR 0040); not for people.
        Some("align") => align::run(&std::env::args().skip(2).collect::<Vec<_>>()),
        Some("dict") => {
            let args: Vec<String> = std::env::args().skip(2).collect();
            let built_at = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX));
            let options = dict::parse(&args, non_empty_env("MOREADER_CONFIG_DIR"), built_at)?;
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?
                .block_on(dict::run(options))
        }
        _ => {
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(worker_threads())
                .max_blocking_threads(BLOCKING_THREADS)
                .enable_all()
                .build()?;
            let result = runtime.block_on(serve());
            // A scan (or a parser that hangs) cannot be stopped, and must not be waited for.
            runtime.shutdown_timeout(STOP_THREADS);
            result
        }
    }
}

/// How long a stop waits, step by step: for the requests that are being answered, for the database
/// and for the blocking threads. Together less than the 10 seconds after which `docker stop` kills
/// the server; a download that takes longer goes on where it was after the restart.
const STOP_REQUESTS: Duration = Duration::from_secs(4);
const STOP_DATABASE: Duration = Duration::from_secs(2);
const STOP_THREADS: Duration = Duration::from_secs(2);

/// One per core, at least 2 and at most [`WORKER_THREADS`].
fn worker_threads() -> usize {
    std::thread::available_parallelism()
        .map_or(2, std::num::NonZeroUsize::get)
        .clamp(2, WORKER_THREADS)
}

async fn serve() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();

    let config_dir =
        PathBuf::from(std::env::var("MOREADER_CONFIG_DIR").unwrap_or_else(|_| "/config".into()));
    std::fs::create_dir_all(&config_dir)
        .with_context(|| format!("cannot create the config folder {}", config_dir.display()))?;
    // Held until the process ends.
    let _lock = config_dir::lock(&config_dir).await?;
    // Half a download or half a build of a dictionary that the last process left.
    if let Err(error) = api::clean_up_dictionary_leftovers(&config_dir) {
        tracing::warn!(%error, "cannot delete the leftovers of a dictionary job");
    }
    if let Err(error) = api::clean_up_follow_voice_leftovers(&config_dir) {
        tracing::warn!(%error, "cannot delete the leftovers of an alignment or a voice model");
    }
    let db_path = config_dir.join("moreader.db");
    let db = db::Db::open(&db_path)
        .await
        .with_context(|| format!("cannot open the database {}", db_path.display()))?;
    tracing::info!(path = %db_path.display(), "database ready");
    // Age ratings the normaliser cannot read are restricted for users with an age limit: say which.
    for (text, works) in db::works::unreadable_age_ratings(&db)
        .await
        .unwrap_or_default()
    {
        tracing::warn!(
            age_rating = %text,
            works,
            "unknown age rating: these works are hidden from users with an age limit"
        );
    }

    let admin_user = non_empty_env("MOREADER_ADMIN_USER");
    let admin_password = non_empty_env("MOREADER_ADMIN_PASSWORD");
    match api::bootstrap_admin(&db, admin_user.as_deref(), admin_password.as_deref())
        .await
        .context("cannot create the admin from MOREADER_ADMIN_USER / MOREADER_ADMIN_PASSWORD")?
    {
        api::Bootstrap::Created => tracing::info!("created the first admin from the environment"),
        api::Bootstrap::UsersExist if admin_user.is_some() => tracing::info!(
            "MOREADER_ADMIN_USER is set but users already exist: ignored (you can remove it)"
        ),
        api::Bootstrap::UsersExist | api::Bootstrap::NotConfigured => {}
    }
    // Still no users: only whoever can read this log or the config folder may create the admin.
    let setup_code = api::prepare_setup_code(&db, &config_dir)
        .await
        .with_context(|| {
            format!(
                "cannot write {} in {}",
                api::SETUP_CODE_FILE,
                config_dir.display()
            )
        })?;
    if let Some(code) = &setup_code {
        tracing::warn!(
            file = ?code.file(),
            "no users yet. Open the web page and enter this setup code to create the admin: {}",
            code.as_str()
        );
    }
    let app_password_max_idle =
        purge::parse_max_idle_days(non_empty_env("MOREADER_APP_PASSWORD_MAX_IDLE_DAYS").as_deref())
            .map_err(|e| anyhow::anyhow!("MOREADER_APP_PASSWORD_MAX_IDLE_DAYS: {e}"))?;
    if let Some(text) = non_empty_env("MOREADER_LIBRARIES") {
        let specs = api::parse_library_specs(&text)
            .map_err(|e| anyhow::anyhow!("MOREADER_LIBRARIES: {e}"))?;
        let created = api::ensure_libraries(&db, &config_dir, &specs)
            .await
            .map_err(|e| anyhow::anyhow!("{}", e.message()))?;
        for library in &created {
            tracing::info!(name = %library.name, root = %library.root, "created library");
        }
    }

    // The scanner: one worker takes the queued libraries one at a time, every library is queued
    // now (the startup scan) and again at the rescan interval, and old missing items are purged.
    let rescan =
        scanning::parse_rescan_minutes(non_empty_env("MOREADER_RESCAN_MINUTES").as_deref())
            .map_err(|e| anyhow::anyhow!("MOREADER_RESCAN_MINUTES: {e}"))?;
    // A marker left in the config folder names the file the last process died on (ADR 0017).
    let markers = ingest::MarkerDir::new(&config_dir);
    ingest::record_suspects(&db, &markers, true)
        .await
        .context("cannot record the file the scanner stopped on")?;
    let scan_options = ingest::ScanOptions {
        marker: Some(markers.for_library(0)),
        parse_timeout: parse_timeout(non_empty_env("MOREADER_PARSE_TIMEOUT_SECS").as_deref())?,
        pdf_max_bytes: pdf_max_bytes(non_empty_env("MOREADER_PDF_MAX_MB").as_deref())?,
        ..ingest::ScanOptions::default()
    };
    // Metadata matching: its own task, started by the scan worker after each scan.
    let threshold = non_empty_env("MOREADER_MATCH_THRESHOLD");
    let match_config = matcher::MatcherConfig::with_threshold(threshold.as_deref())
        .map_err(|e| anyhow::anyhow!("MOREADER_MATCH_THRESHOLD: {e}"))?;
    let providers =
        metadata::providers_from_env().context("cannot set up the metadata providers")?;
    tracing::info!(
        providers = ?providers.iter().map(|p| p.name()).collect::<Vec<_>>(),
        threshold = match_config.threshold,
        "metadata providers ready"
    );
    for off in metadata::disabled_from_env() {
        tracing::info!(
            provider = off.name,
            "metadata provider off: {} is not set",
            off.needs
        );
    }
    let anilist = metadata::providers::anilist::AniList::from_env(non_empty_env)
        .context("cannot set up AniList")?;
    if anilist.is_none() {
        tracing::info!("AniList is off (MOREADER_ANILIST)");
    }
    let matcher = Arc::new(
        matcher::Matcher::new(db.clone(), &config_dir, providers, match_config)
            .context("cannot set up metadata matching")?
            .with_anilist(anilist),
    );
    let match_trigger = matcher::job::MatchTrigger::new();
    let auto_match = env_default_on("MOREADER_AUTO_MATCH");
    let watch = env_default_on("MOREADER_WATCH");
    let board = Arc::new(api::ScanBoard::new());
    let (trigger, queue) = api::ChannelScanTrigger::new(board.clone());
    let busy = Arc::new(tokio::sync::Mutex::new(()));
    // Taken now, before any scan can: the one-off linking pass goes first.
    let first = busy.clone().lock_owned().await;
    // The admin's merge of duplicates takes it too.
    let scan_lock = busy.clone();
    let mut background = vec![
        scanning::spawn_link_pass(db.clone(), config_dir.clone(), first),
        scanning::ScanWorker {
            db: db.clone(),
            covers: ingest::FsCoverSink::new(&config_dir),
            board: board.clone(),
            trigger: trigger.clone(),
            options: scan_options,
            busy: busy.clone(),
            after_scan: auto_match.then(|| match_trigger.clone()),
            unfinished_after: watch.then_some(scanning::UNFINISHED_AFTER),
        }
        .spawn(queue),
        scanning::spawn_schedule(
            db.clone(),
            Arc::new(trigger.clone()),
            rescan,
            env_flag("MOREADER_FULL_RESCAN"),
        ),
        {
            let (db, clock) = (db.clone(), config_dir::CleanUpClock::new(&config_dir));
            keep_running("clean-up", move || {
                scanning::spawn_purge(db.clone(), busy.clone(), clock.clone())
            })
        },
        // Idle sessions (and, if asked for, app passwords): now and once a day.
        {
            let db = db.clone();
            let rules = purge::Rules {
                session_idle: api::AuthConfig::default().session_idle,
                app_password_max_idle,
            };
            keep_running("idle sessions", move || purge::spawn(db.clone(), rules))
        },
    ];
    // A new book is found soon after it is copied in, not at the next rescan (ADR 0039).
    if watch {
        let (db, trigger, config_dir) = (db.clone(), trigger.clone(), config_dir.clone());
        background.push(keep_running("watching", move || {
            watching::Watching::new(db.clone(), Arc::new(trigger.clone()), &config_dir).spawn()
        }));
    } else {
        tracing::info!("the library folders are not watched (MOREADER_WATCH)");
    }
    // Genres of books from before they were kept, from the stored provider records (ADR 0026).
    // No network: it runs also with matching off.
    {
        let db = db.clone();
        background.push(tokio::spawn(async move {
            if let Err(e) = matcher::fill::from_records(&db, scanning::unix_now()).await {
                tracing::warn!(error = %e, "cannot fill genres from the stored records");
            }
        }));
    }
    if auto_match {
        // Resumes what a restart interrupted (works not matched yet, failed ones when due).
        let (matcher, trigger) = (matcher.clone(), match_trigger.clone());
        background.push(keep_running("matching", move || {
            matcher::job::spawn(
                matcher.clone(),
                &trigger,
                matcher::job::JobSettings::default(),
            )
        }));
    } else {
        tracing::info!("automatic metadata matching is off (MOREADER_AUTO_MATCH)");
    }
    // Manga (ADR 0029): always, also with AniList or automatic matching off, so that new volumes
    // of matched series are filled (and rated) from the stored answers.
    {
        let (matcher, trigger) = (matcher.clone(), match_trigger.clone());
        background.push(keep_running("matching comics", move || {
            matcher::comics::spawn(matcher.clone(), &trigger, auto_match)
        }));
    }
    // Similar books (ADR 0027): fetched when somebody waits for them. Only with Hardcover.
    if matcher.has_similar() {
        let matcher = matcher.clone();
        background.push(keep_running("similar books", move || {
            matcher::similar::spawn(matcher.clone(), auto_match)
        }));
    }
    match rescan {
        Some(every) => tracing::info!(minutes = every.as_secs() / 60, "libraries are rescanned"),
        None => tracing::info!("periodic rescans are off (MOREADER_RESCAN_MINUTES=0)"),
    }

    let mail = api::mail::MailSettings::from_env(non_empty_env)
        .map_err(|e| anyhow::anyhow!("{e}"))?
        .map(|settings| {
            tracing::info!(host = %settings.host, port = settings.port, "send to e-reader is on");
            api::mail::Mail::smtp(&settings).map_err(|e| anyhow::anyhow!("{e}"))
        })
        .transpose()?;
    let translator = non_empty_env("MOREADER_LIBRETRANSLATE_URL")
        .map(|url| {
            api::Translator::new(&url, non_empty_env("MOREADER_LIBRETRANSLATE_KEY"))
                .map_err(|e| anyhow::anyhow!("MOREADER_LIBRETRANSLATE_URL: {e}"))
        })
        .transpose()?;
    if translator.is_some() {
        tracing::info!("translation through LibreTranslate is on");
    }
    let mut state = api::AppState::with_config(
        db.clone(),
        api::AuthConfig {
            trust_proxy: env_flag("MOREADER_TRUST_PROXY"),
            ..api::AuthConfig::default()
        },
    )
    .with_config_dir(&config_dir)
    .with_page_cache_limit(page_cache_bytes(
        non_empty_env("MOREADER_PAGE_CACHE_MB").as_deref(),
    )?)
    .with_matcher(matcher)
    .with_match_trigger(match_trigger)
    .with_scan_board(board)
    .with_scan_lock(scan_lock)
    .with_scan_trigger(Arc::new(trigger));
    if let Some(mail) = mail {
        state = state.with_mail(mail);
    }
    if let Some(translator) = translator {
        state = state.with_translator(translator);
    }
    if let Some(code) = setup_code {
        state = state.with_setup_code(code);
    }
    // Tests only: a local copy of the files of kaikki.org.
    if let Some(base) = non_empty_env("MOREADER_DICT_SOURCE_URL") {
        tracing::warn!(%base, "dictionaries are downloaded from MOREADER_DICT_SOURCE_URL");
        state = state.with_dictionary_source(&base);
    }
    let dictionaries = state.clone();
    let aligning = aligner()?.map(|config| state.start_alignments(config));

    let bind = std::env::var("MOREADER_BIND").unwrap_or_else(|_| "0.0.0.0:8080".into());
    let listener = tokio::net::TcpListener::bind(&bind)
        .await
        .with_context(|| format!("cannot listen on {bind}"))?;
    tracing::info!(version = env!("CARGO_PKG_VERSION"), %bind, "moreader started");

    let (stopping, stopped) = tokio::sync::oneshot::channel::<()>();
    let server = axum::serve(
        connections::ClosingIdle {
            listener,
            idle: connections::IDLE,
        },
        connections::service(webui::with_security_headers(webui::with_compression(
            api::router(state).merge(webui::router()),
        ))),
    )
    .with_graceful_shutdown(async move {
        shutdown_signal(markers).await;
        tracing::info!("stopping");
        let _ = stopping.send(());
    });
    tokio::select! {
        result = server.into_future() => result?,
        () = async {
            // Without a signal the server ends by itself, or not at all.
            if stopped.await.is_err() {
                std::future::pending::<()>().await;
            }
            tokio::time::sleep(STOP_REQUESTS).await;
        } => tracing::info!("not waiting for the requests that are still being answered"),
    }
    for task in background {
        task.abort();
    }
    dictionaries.cancel_dictionary_job();
    dictionaries.stop_alignments();
    // It kills its process and notes that the job is to be done again.
    if let Some(aligning) = aligning
        && tokio::time::timeout(STOP_DATABASE, aligning).await.is_err()
    {
        tracing::info!("the alignment did not stop in time: stopping anyway");
    }
    // Waits for whoever uses a connection; what a kill would interrupt is safe as well.
    if tokio::time::timeout(STOP_DATABASE, db.close())
        .await
        .is_err()
    {
        tracing::info!("the database is still in use: stopping anyway");
    }
    tracing::info!("moreader stopped");
    Ok(())
}

/// The most the aligner may use (`--memory-mb`): the container has 1 GB, and the server takes up
/// to some hundred MB of it while it scans. The trial of ADR 0040 needed 0.45 GB for a long book.
const ALIGN_MEMORY_MB: usize = 600;
/// The most threads it takes unless told otherwise.
const ALIGN_THREADS: usize = 4;

/// How alignments are run (ADR 0040, level 2): by this same program. `None` if it cannot find
/// itself. `MOREADER_ALIGN_THREADS` (default half the cores, at most [`ALIGN_THREADS`]) and
/// `MOREADER_ALIGN_MEMORY_MB` (default [`ALIGN_MEMORY_MB`]).
fn aligner() -> anyhow::Result<Option<api::AlignerConfig>> {
    let number = |name: &str, default: usize| match non_empty_env(name) {
        None => Ok(default),
        Some(text) => text
            .trim()
            .parse::<usize>()
            .ok()
            .filter(|&n| n > 0)
            .with_context(|| format!("{name} must be a whole number above 0: {text:?}")),
    };
    let half = std::thread::available_parallelism().map_or(1, |n| n.get() / 2);
    let threads = number("MOREADER_ALIGN_THREADS", half.clamp(1, ALIGN_THREADS))?;
    let memory_mb = number("MOREADER_ALIGN_MEMORY_MB", ALIGN_MEMORY_MB)?;
    match std::env::current_exe() {
        Ok(program) => Ok(Some(api::AlignerConfig {
            program,
            args: vec!["align".into()],
            threads,
            memory_mb,
            time_limit: None,
        })),
        Err(error) => {
            tracing::warn!(%error, "books cannot be aligned: this program cannot find itself");
            Ok(None)
        }
    }
}

/// An environment variable, or `None` if it is unset or empty.
fn non_empty_env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

/// True unless the variable is `0`, `false`, `no` or `off` (any case): a switch that is on by default.
fn env_default_on(name: &str) -> bool {
    non_empty_env(name).is_none_or(|v| {
        !matches!(
            v.to_ascii_lowercase().as_str(),
            "0" | "false" | "no" | "off"
        )
    })
}

/// True for `1`, `true`, `yes` or `on` (any case).
fn env_flag(name: &str) -> bool {
    non_empty_env(name)
        .is_some_and(|v| matches!(v.to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on"))
}

/// `moreader healthcheck`: exit 0 if the server on this machine answers `/healthz` with 200.
/// Used by the Docker HEALTHCHECK, because the distroless image has no curl.
async fn healthcheck() -> anyhow::Result<()> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let bind = std::env::var("MOREADER_BIND").unwrap_or_else(|_| "0.0.0.0:8080".into());
    let port = bind.rsplit(':').next().unwrap_or("8080");
    let mut stream = tokio::net::TcpStream::connect(format!("127.0.0.1:{port}")).await?;
    stream
        .write_all(b"GET /healthz HTTP/1.0\r\nHost: localhost\r\n\r\n")
        .await?;
    let mut response = Vec::new();
    stream.read_to_end(&mut response).await?;
    let status_line = String::from_utf8_lossy(&response);
    anyhow::ensure!(
        status_line.starts_with("HTTP/1.0 200") || status_line.starts_with("HTTP/1.1 200"),
        "unhealthy: {}",
        status_line.lines().next().unwrap_or("no response")
    );
    Ok(())
}

/// Resolves on Ctrl+C or SIGTERM (what `docker stop` sends). The scan marker is removed at once:
/// a file read at that moment did not stop the server.
async fn shutdown_signal(markers: Arc<ingest::MarkerDir>) {
    let ctrl_c = async {
        tokio::signal::ctrl_c().await.ok();
    };
    let sigterm = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut s) => {
                s.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    tokio::select! {
        () = ctrl_c => {},
        () = sigterm => {},
    }
    markers.close();
}

/// `MOREADER_PARSE_TIMEOUT_SECS` (default 60, at least 1).
fn parse_timeout(text: Option<&str>) -> anyhow::Result<Duration> {
    let Some(t) = text else {
        return Ok(ingest::ScanOptions::default().parse_timeout);
    };
    t.trim()
        .parse::<u64>()
        .ok()
        .filter(|&s| s > 0)
        .map(Duration::from_secs)
        .ok_or_else(|| {
            anyhow::anyhow!("MOREADER_PARSE_TIMEOUT_SECS must be a whole number of seconds: {t:?}")
        })
}

/// `MOREADER_PDF_MAX_MB` as bytes (default 64 MB; `0` reads every PDF from its end only).
fn pdf_max_bytes(text: Option<&str>) -> anyhow::Result<u64> {
    let Some(t) = text else {
        return Ok(ingest::ScanOptions::default().pdf_max_bytes);
    };
    t.trim()
        .parse::<u64>()
        .ok()
        .and_then(|mb| mb.checked_mul(1024 * 1024))
        .ok_or_else(|| {
            anyhow::anyhow!("MOREADER_PDF_MAX_MB must be a whole number of megabytes: {t:?}")
        })
}

/// `MOREADER_PAGE_CACHE_MB` as bytes (default 2048 MB; `0` keeps almost nothing).
fn page_cache_bytes(text: Option<&str>) -> anyhow::Result<u64> {
    match text {
        None => Ok(api::DEFAULT_CACHE_BYTES),
        Some(t) => t
            .trim()
            .parse::<u64>()
            .ok()
            .and_then(|mb| mb.checked_mul(1024 * 1024))
            .ok_or_else(|| {
                anyhow::anyhow!("MOREADER_PAGE_CACHE_MB must be a whole number of megabytes: {t:?}")
            }),
    }
}

#[cfg(test)]
mod env_tests {
    use super::{page_cache_bytes, parse_timeout, pdf_max_bytes};
    use std::time::Duration;

    #[test]
    fn the_scan_limits_are_read_from_the_environment() {
        assert_eq!(parse_timeout(None).unwrap(), Duration::from_secs(60));
        assert_eq!(parse_timeout(Some(" 5 ")).unwrap(), Duration::from_secs(5));
        assert!(parse_timeout(Some("0")).is_err());
        assert!(parse_timeout(Some("soon")).is_err());
        assert_eq!(pdf_max_bytes(None).unwrap(), 64 * 1024 * 1024);
        assert_eq!(pdf_max_bytes(Some("2")).unwrap(), 2 * 1024 * 1024);
        assert!(pdf_max_bytes(Some("-1")).is_err());
    }

    #[test]
    fn the_page_cache_size_is_read_in_megabytes() {
        assert_eq!(page_cache_bytes(None).unwrap(), 2 * 1024 * 1024 * 1024);
        assert_eq!(page_cache_bytes(Some(" 512 ")).unwrap(), 512 * 1024 * 1024);
        assert_eq!(page_cache_bytes(Some("0")).unwrap(), 0);
        assert!(page_cache_bytes(Some("lots")).is_err());
        assert!(page_cache_bytes(Some("-1")).is_err());
    }
}
