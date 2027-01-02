//! "Follow the voice" (ADR 0040, level 2): the voice models, the alignment jobs and what the
//! clients read. The aligner is a script that answers what the test says, and the models are a few
//! bytes from a local server: nothing is downloaded.

mod common;

use std::path::{Path, PathBuf};
use std::time::Duration;

use api::{AlignerConfig, AppState, VoiceFile, VoiceSpec};
use axum::http::StatusCode;
use common::{App, EPUB_CHAPTERS, Req, Res, add_audiobook, test_config};
use db::works::{NewContributor, NewWork};
use db::{ContributorRole, ItemKind};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use wiremock::matchers::path;
use wiremock::{Mock, MockServer, ResponseTemplate};

const MODEL: &[u8] = b"a model";
const VOCAB: &[u8] = b"a vocabulary";

fn sum(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn catalogue(server: &MockServer) -> Vec<VoiceSpec> {
    let file = |language: &str, name: &'static str, bytes: &[u8]| VoiceFile {
        name,
        url: format!("{}/{language}/{name}", server.uri()),
        size: bytes.len() as u64,
        sha256: sum(bytes),
    };
    ["en", "pt"]
        .map(|language| VoiceSpec {
            language,
            name: "Made up",
            licence: "CC-BY-4.0",
            licence_url: "https://creativecommons.org/licenses/by/4.0/",
            source_url: server.uri(),
            files: vec![
                file(language, "model.onnx", MODEL),
                file(language, "vocab.txt", VOCAB),
            ],
        })
        .into()
}

struct World {
    app: App,
    state: AppState,
    admin: String,
    user: String,
    /// The library folder.
    books: tempfile::TempDir,
    /// The script and what it answers.
    script: tempfile::TempDir,
    server: MockServer,
    library: i64,
    work: i64,
    ebook: i64,
    audio: i64,
}

const SENTENCES: [&str; 5] = [
    "It was a bright cold day.",
    "The clocks were striking.",
    "Nobody listened at all.",
    "The second chapter begins.",
    "And there it ends.",
];

/// An EPUB of two chapters with those sentences: three, then two, with a note mark in the first.
fn write_book(at: &Path) {
    let page = |body: &str| {
        format!("<html xmlns=\"http://www.w3.org/1999/xhtml\"><body>{body}</body></html>")
    };
    let first = page(&format!(
        "<h1>One</h1>\n<p>{}<sup>1</sup>  {}\n{}</p>",
        SENTENCES[0], SENTENCES[1], SENTENCES[2]
    ));
    let second = page(&format!("<p>{}</p><p>{}</p>", SENTENCES[3], SENTENCES[4]));
    let package = "<package><manifest>\
        <item id=\"a\" href=\"c1.xhtml\" media-type=\"application/xhtml+xml\"/>\
        <item id=\"b\" href=\"c2.xhtml\" media-type=\"application/xhtml+xml\"/>\
        </manifest><spine><itemref idref=\"a\"/><itemref idref=\"b\"/></spine></package>";
    let container =
        "<container><rootfiles><rootfile full-path=\"content.opf\"/></rootfiles></container>";
    scanner::testutil::write_zip(
        at,
        &[
            ("META-INF/container.xml", container.as_bytes()),
            ("content.opf", package.as_bytes()),
            ("c1.xhtml", first.as_bytes()),
            ("c2.xhtml", second.as_bytes()),
        ],
    );
}

/// What `moreader align` writes: sentence `i` at `10 * i` seconds; those in `unheard` not found.
fn answer(seconds: f64, unheard: &[usize]) -> Value {
    let sentences: Vec<Value> = SENTENCES
        .iter()
        .enumerate()
        .map(|(i, text)| {
            let matched = !unheard.contains(&i);
            json!({
                "href": if i < 3 { "c1.xhtml" } else { "c2.xhtml" },
                "progression": 0.0,
                "start": matched.then_some(10.0 * i as f64),
                "end": matched.then_some(10.0 * i as f64 + 9.0),
                "confidence": 1.0,
                "matched": matched,
                "text": text,
                "spoken": "",
            })
        })
        .collect();
    json!({"seconds": seconds, "files": [seconds], "sentences": sentences})
}

/// The length of [`add_audiobook`]'s recording.
fn seconds() -> f64 {
    EPUB_CHAPTERS.iter().map(|&n| n as f64 / 15.0).sum()
}

impl World {
    async fn new() -> Self {
        let server = MockServer::start().await;
        for language in ["en", "pt"] {
            for (name, bytes) in [("model.onnx", MODEL), ("vocab.txt", VOCAB)] {
                Mock::given(path(format!("/{language}/{name}")))
                    .respond_with(ResponseTemplate::new(200).set_body_bytes(bytes))
                    .mount(&server)
                    .await;
            }
        }
        let config = tempfile::tempdir().unwrap();
        let db = db::Db::open_in_memory().await.unwrap();
        let state = AppState::with_config(db, test_config())
            .with_config_dir(config.path())
            .with_voice_catalogue(catalogue(&server));
        let app = App::from_state(state.clone(), config);
        let admin = app.setup_admin().await;
        app.create_user(&admin, "reader", "user").await;
        let user = app.token("reader", "test").await;
        let books = tempfile::tempdir().unwrap();
        let root = books.path().to_str().unwrap();
        let library = db::libraries::create(app.db(), "Books", root, None)
            .await
            .unwrap()
            .id;
        let work = db::works::insert(
            app.db(),
            &NewWork {
                title: "The Book".into(),
                authors: vec![NewContributor::new("Somebody", ContributorRole::Author)],
                language: Some("en-GB".into()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        write_book(&books.path().join("b.epub"));
        let ebook = db::items::insert(
            app.db(),
            &db::items::NewItem {
                library_id: library,
                work_id: work,
                kind: ItemKind::Epub,
                root_path: "b.epub".into(),
                duration_s: None,
                pages: None,
                files: vec![db::items::NewItemFile {
                    path: "b.epub".into(),
                    fingerprint: "fp-ebook".into(),
                    size: 1,
                    track_no: None,
                    duration_s: None,
                }],
            },
        )
        .await
        .unwrap();
        let audio = add_audiobook(app.db(), library, work, "b").await;
        std::fs::write(books.path().join("b.m4b"), b"audio").unwrap();
        Self {
            app,
            state,
            admin,
            user,
            books,
            script: tempfile::tempdir().unwrap(),
            server,
            library,
            work,
            ebook,
            audio,
        }
    }

    /// Another server on the same database and config folder, as after a restart.
    fn restarted(&self) -> AppState {
        AppState::with_config(self.state.db.clone(), test_config())
            .with_config_dir(self.state.config_dir())
            .with_voice_catalogue(catalogue(&self.server))
    }

    fn uri(&self, rest: &str) -> String {
        format!("/api/v1/works/{}/{rest}", self.work)
    }

    async fn get(&self, rest: &str) -> Res {
        self.app
            .send(Req::get(&self.uri(rest)).bearer(&self.user))
            .await
    }

    async fn admin_get(&self, uri: &str) -> Res {
        self.app.send(Req::get(uri).bearer(&self.admin)).await
    }

    async fn post(&self, uri: &str) -> Res {
        self.app.send(Req::post(uri).bearer(&self.admin)).await
    }

    async fn delete(&self, uri: &str) -> Res {
        self.app.send(Req::delete(uri).bearer(&self.admin)).await
    }

    async fn model(&self, language: &str) -> Value {
        let all = self.admin_get("/api/v1/voice-models").await;
        all.json
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["language"] == language)
            .unwrap()
            .clone()
    }

    /// Wait until `ready` says so of the voice model.
    async fn model_until(&self, ready: impl Fn(&Value) -> bool) -> Value {
        for _ in 0..500 {
            let model = self.model("en").await;
            if ready(&model) {
                return model;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("{}", self.model("en").await);
    }

    async fn install(&self) {
        let r = self.post("/api/v1/voice-models/en").await;
        assert_eq!(r.status, StatusCode::ACCEPTED, "{:?}", r.json);
        self.model_until(|m| m["installed"] == true).await;
    }

    /// An aligner that runs `body` (`$out` is where its answer goes, `$answer` the file with
    /// what [`World::answers`] set).
    fn aligner(&self, body: &str) -> AlignerConfig {
        let script = self.script.path().join("align.sh");
        let answer = self.script.path().join("answer.json");
        let log = self.script.path().join("args");
        std::fs::write(
            &script,
            format!(
                "echo \"$@\" >> '{}'\n\
                 while [ $# -gt 0 ]; do [ \"$1\" = --out ] && out=\"$2\"; shift; done\n\
                 answer='{}'\n{body}\n",
                log.display(),
                answer.display()
            ),
        )
        .unwrap();
        AlignerConfig {
            program: PathBuf::from("/bin/sh"),
            args: vec![script.into_os_string()],
            threads: 2,
            memory_mb: 600,
            time_limit: None,
        }
    }

    fn answers(&self, answer: &Value) {
        std::fs::write(self.script.path().join("answer.json"), answer.to_string()).unwrap();
    }

    async fn status(&self) -> Value {
        self.admin_get(&self.uri("alignment")).await.json
    }

    async fn until(&self, state: &str) -> Value {
        for _ in 0..1000 {
            let status = self.status().await;
            if status["state"] == state {
                return status;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("not {state}: {}", self.status().await);
    }

    async fn start(&self) {
        let r = self.post(&self.uri("alignment")).await;
        assert_eq!(r.status, StatusCode::ACCEPTED, "{:?}", r.json);
    }
}

const ANSWERS: &str = "echo 'heard 100'\necho 'aligned 1 2'\ncp \"$answer\" \"$out\"";
/// Works until it is killed (`exec`, so that the kill reaches what holds the pipes).
const HANGS: &str = "echo 'heard 4000'\nexec sleep 60";

#[tokio::test]
async fn a_voice_model_is_installed_checked_and_removed() {
    let w = World::new().await;
    let before = w.model("en").await;
    assert_eq!(before["installed"], false);
    assert_eq!(before["size"], (MODEL.len() + VOCAB.len()) as u64);
    assert_eq!(before["licence"], "CC-BY-4.0");
    assert_eq!(before["error"], Value::Null);
    w.install().await;
    let folder = w.state.config_dir().join("voice-models");
    assert_eq!(std::fs::read(folder.join("en/model.onnx")).unwrap(), MODEL);
    assert_eq!(
        std::fs::read_to_string(folder.join("en/voice.json")).unwrap(),
        "{\"language\":\"en\"}"
    );
    assert!(!folder.join(".download/en").exists());

    let r = w.delete("/api/v1/voice-models/en").await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert!(!folder.join("en").exists());
    let r = w.post("/api/v1/voice-models/xx").await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);

    // Another file than the one expected is not used.
    w.server.reset().await;
    Mock::given(path("/en/model.onnx"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(b"a modem".as_slice()))
        .mount(&w.server)
        .await;
    assert_eq!(
        w.post("/api/v1/voice-models/en").await.status,
        StatusCode::ACCEPTED
    );
    let failed = w.model_until(|m| m["error"].is_string()).await;
    assert_eq!(failed["installed"], false);
    assert!(!folder.join("en").exists());

    // One that does not end can be stopped.
    w.server.reset().await;
    Mock::given(path("/en/model.onnx"))
        .respond_with(ResponseTemplate::new(200).set_delay(Duration::from_secs(60)))
        .mount(&w.server)
        .await;
    assert_eq!(
        w.post("/api/v1/voice-models/en").await.status,
        StatusCode::ACCEPTED
    );
    assert_eq!(w.model("en").await["installing"], true);
    let other = w.post("/api/v1/voice-models/pt").await;
    assert_eq!(other.error_code(), "install_running");
    let r = w.delete("/api/v1/voice-models/en").await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(w.model("en").await["installing"], false);

    // What a restart left is deleted.
    std::fs::create_dir_all(folder.join(".download/en")).unwrap();
    api::clean_up_follow_voice_leftovers(w.state.config_dir()).unwrap();
    assert!(!folder.join(".download").exists());
}

#[tokio::test]
async fn a_book_is_aligned_and_followed() {
    let w = World::new().await;
    let status = w.status().await;
    assert_eq!(status["state"], "none", "{status}");
    assert_eq!(status["possible"], true);
    assert_eq!(status["language"], "en");
    assert_eq!(status["model_installed"], false);
    let r = w.post(&w.uri("alignment")).await;
    assert_eq!(r.error_code(), "no_model", "{:?}", r.json);
    w.install().await;
    assert_eq!(
        w.get("in-step/sentences").await.status,
        StatusCode::NO_CONTENT
    );

    w.answers(&answer(seconds(), &[]));
    let worker = w.state.start_alignments(w.aligner(ANSWERS));
    w.start().await;
    let done = w.until("done").await;
    assert_eq!(done["matched"], 1.0);
    assert!(done["made_at"].as_i64().unwrap() > 0);
    let args = std::fs::read_to_string(w.script.path().join("args")).unwrap();
    for part in [
        "--language en",
        "--threads 2",
        "--memory-mb 600",
        "--progress",
    ] {
        assert!(args.contains(part), "{args}");
    }
    // Nothing is left in the config folder.
    assert!(
        std::fs::read_dir(w.state.config_dir().join("alignments"))
            .unwrap()
            .next()
            .is_none()
    );

    let map = w.get("in-step").await;
    assert_eq!(map.json["level"], 2, "{:?}", map.json);
    assert_eq!(map.json["chapters"], json!(["c1.xhtml", "c2.xhtml"]));
    let anchors = map.json["anchors"].as_array().unwrap();
    let times: Vec<f64> = anchors.iter().map(|a| a[0].as_f64().unwrap()).collect();
    // Every start, and the end of the last sentence of each chapter.
    assert_eq!(times, [0.0, 10.0, 20.0, 29.0, 30.0, 40.0, 49.0]);

    let all = w.get("in-step/sentences").await;
    assert_eq!(all.status, StatusCode::OK, "{:?}", all.json);
    assert_eq!(all.json["ebook_item_id"], w.ebook);
    assert_eq!(all.json["audio_item_id"], w.audio);
    let chapters = all.json["chapters"].as_array().unwrap();
    assert_eq!(chapters.len(), 2);
    // `offset` and `length` count as `domain::xpointer::Chapter` does, over the same file.
    let mut zip = scanner::epubchapter::EpubZip::open(
        std::fs::File::open(w.books.path().join("b.epub")).unwrap(),
    )
    .unwrap();
    let spine = zip.spine().unwrap();
    let mut n = 0;
    for chapter in chapters {
        let index = chapter["chapter"].as_u64().unwrap() as usize;
        let xhtml = zip.chapter(&spine.items[index]).unwrap();
        let text = domain::xpointer::Chapter::parse(&xhtml).unwrap();
        assert_eq!(chapter["length"], text.len());
        assert_eq!(chapter["href"], spine.items[index].path);
        for sentence in chapter["sentences"].as_array().unwrap() {
            let offset = sentence["offset"].as_u64().unwrap() as usize;
            let length = sentence["length"].as_u64().unwrap() as usize;
            assert_eq!(sentence["text"], SENTENCES[n]);
            assert_eq!(text.text(offset, length), SENTENCES[n]);
            let anchor = [10.0 * n as f64, index as f64];
            let progression = offset as f64 / text.len() as f64;
            assert!(
                anchors.iter().any(|a| a[0] == anchor[0]
                    && a[1].as_f64() == Some(anchor[1])
                    && (a[2].as_f64().unwrap() - progression).abs() < 1e-6),
                "{anchors:?}"
            );
            n += 1;
        }
    }
    assert_eq!(n, SENTENCES.len());

    let second = w.get("in-step/sentences?chapter=1").await;
    assert_eq!(second.json["chapters"].as_array().unwrap().len(), 1);
    assert_eq!(second.json["chapters"][0]["chapter"], 1);
    let etag = all.headers["etag"].to_str().unwrap().to_owned();
    assert_ne!(second.headers["etag"].to_str().unwrap(), etag);
    let again = w
        .app
        .send(
            Req::get(&w.uri("in-step/sentences"))
                .bearer(&w.user)
                .header("if-none-match", &etag),
        )
        .await;
    assert_eq!(again.status, StatusCode::NOT_MODIFIED);

    // Both are long and are asked for at every opening: their tags are weak, so that they are
    // compressed (`webui::with_compression`), and who has them is told so without reading them.
    let tag = map.headers["etag"].to_str().unwrap().to_owned();
    assert!(
        tag.starts_with("W/") && etag.starts_with("W/"),
        "{tag} {etag}"
    );
    let kept: String = sqlx::query_scalar("SELECT map_json FROM alignments")
        .fetch_one(w.app.db().pool())
        .await
        .unwrap();
    let set_map = async |json: &str| {
        sqlx::query("UPDATE alignments SET map_json = ?")
            .bind(json)
            .execute(w.app.db().pool())
            .await
            .unwrap();
    };
    set_map("{}").await;
    for (rest, tag) in [("in-step", &tag), ("in-step/sentences", &etag)] {
        let request = Req::get(&w.uri(rest)).bearer(&w.user);
        let r = w.app.send(request.header("if-none-match", tag)).await;
        assert_eq!(r.status, StatusCode::NOT_MODIFIED, "{rest}");
        assert_eq!(r.headers["etag"].to_str().unwrap(), tag);
        let unreadable = w.get(rest).await.status;
        assert_eq!(unreadable, StatusCode::INTERNAL_SERVER_ERROR, "{rest}");
    }
    set_map(&kept).await;

    // A changed file: the chapters serve again, and the admin is told why.
    sqlx::query("UPDATE item_files SET fingerprint = 'other' WHERE item_id = ?")
        .bind(w.audio)
        .execute(w.app.db().pool())
        .await
        .unwrap();
    assert_eq!(
        w.get("in-step/sentences").await.status,
        StatusCode::NO_CONTENT
    );
    assert_ne!(w.get("in-step").await.json["level"], 2);
    let stale = w.status().await;
    assert_eq!(
        (&stale["state"], &stale["reason"]),
        (&json!("none"), &json!("stale"))
    );
    assert_eq!(stale["possible"], true);

    // Done again, then removed.
    w.start().await;
    w.until("done").await;
    let r = w.delete(&w.uri("alignment")).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(w.status().await["state"], "none");
    assert_eq!(
        w.get("in-step/sentences").await.status,
        StatusCode::NO_CONTENT
    );
    let info = w.get("in-step").await;
    assert_ne!(info.json["level"], 2);
    w.state.stop_alignments();
    worker.await.unwrap();
}

#[tokio::test]
async fn a_doubtful_result_waits_for_the_admin() {
    let w = World::new().await;
    w.install().await;
    w.answers(&answer(seconds(), &[1, 3]));
    let worker = w.state.start_alignments(w.aligner(ANSWERS));
    w.start().await;
    let doubtful = w.until("doubtful").await;
    assert_eq!(doubtful["matched"], 0.6);
    assert_eq!(
        w.get("in-step/sentences").await.status,
        StatusCode::NO_CONTENT
    );
    let r = w.post(&w.uri("alignment/accept")).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "{:?}", r.json);
    assert_eq!(w.status().await["state"], "done");
    let found = w.get("in-step/sentences").await;
    assert_eq!(
        found.json["chapters"][0]["sentences"][1]["text"],
        SENTENCES[2]
    );
    let r = w.post(&w.uri("alignment/accept")).await;
    assert_eq!(r.error_code(), "not_doubtful");
    w.state.stop_alignments();
    worker.await.unwrap();
}

#[tokio::test]
async fn what_the_aligner_says_is_not_trusted() {
    let w = World::new().await;
    w.install().await;
    let worker_says = async |body: &str, answer: Value, needle: &str| {
        w.answers(&answer);
        let worker = w.state.start_alignments(w.aligner(body));
        w.start().await;
        let failed = w.until("failed").await;
        assert!(
            failed["error"].as_str().unwrap().contains(needle),
            "{body}: {failed}"
        );
        worker.abort();
    };
    let sound = answer(seconds(), &[]);
    // Its own words for a failure.
    worker_says(
        "echo 'error this recording cannot be read'; exit 1",
        sound.clone(),
        "this recording cannot be read",
    )
    .await;
    // No words at all, and lines without end.
    worker_says("exit 7", sound.clone(), "stopped").await;
    worker_says(
        "head -c 3000000 /dev/zero | tr '\\0' x; exit 1",
        sound.clone(),
        "stopped",
    )
    .await;
    worker_says("true", sound.clone(), "no answer").await;
    worker_says("echo '[' > \"$out\"", sound.clone(), "no sense").await;
    worker_says(
        "head -c 40000000 /dev/zero > \"$out\"",
        sound.clone(),
        "no sense",
    )
    .await;
    // Times outside the recording.
    let mut far = sound.clone();
    far["sentences"][0]["start"] = json!(-5.0);
    worker_says(ANSWERS, far, "no sense").await;
    // A recording that decodes to half its length (HE-AAC read wrongly, say).
    worker_says(ANSWERS, answer(seconds() / 2.0, &[]), "cannot be read").await;
    // Sentences that are not in the book.
    let mut strange = sound.clone();
    for sentence in strange["sentences"].as_array_mut().unwrap() {
        sentence["text"] = json!("Nothing like it.");
    }
    worker_says(ANSWERS, strange, "No sentence").await;
    assert_eq!(
        w.get("in-step/sentences").await.status,
        StatusCode::NO_CONTENT
    );
}

#[tokio::test]
async fn a_job_is_stopped_and_one_survives_a_restart() {
    let w = World::new().await;
    w.install().await;
    let worker = w.state.start_alignments(w.aligner(HANGS));
    w.start().await;
    w.until("running").await;
    let running = async {
        loop {
            let status = w.status().await;
            if status["progress"].as_f64().is_some_and(|p| p > 0.5) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(10), running)
        .await
        .expect("progress");
    // Asked again while it runs: nothing changes.
    w.start().await;
    assert_eq!(w.status().await["state"], "running");

    // The server stops: the job is queued again.
    w.state.stop_alignments();
    tokio::time::timeout(Duration::from_secs(10), worker)
        .await
        .expect("stops")
        .unwrap();
    assert_eq!(w.status().await["state"], "queued");

    // The next server does it from the start.
    let next = w.restarted();
    w.answers(&answer(seconds(), &[]));
    let worker = next.start_alignments(w.aligner(ANSWERS));
    w.until("done").await;
    next.stop_alignments();
    worker.await.unwrap();

    // Stopped by the admin: gone, and the next one is taken.
    let third = w.restarted();
    // Queued through the first server: the worker finds it when it starts.
    w.start().await;
    let worker = third.start_alignments(w.aligner(HANGS));
    w.until("running").await;
    // The stop of a job goes through the state that runs it.
    let router = api::router(third.clone());
    let response = tower::ServiceExt::oneshot(
        router,
        axum::http::Request::delete(w.uri("alignment"))
            .header("authorization", format!("Bearer {}", w.admin))
            .body(axum::body::Body::empty())
            .unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert_eq!(w.status().await["state"], "none");
    third.stop_alignments();
    tokio::time::timeout(Duration::from_secs(10), worker)
        .await
        .expect("stops")
        .unwrap();
}

#[tokio::test]
async fn a_job_that_takes_the_server_down_is_given_up() {
    let w = World::new().await;
    w.install().await;
    w.start().await;
    for _ in 0..db::alignments::MAX_ATTEMPTS {
        db::alignments::requeue_interrupted(w.app.db(), "gave up", 1)
            .await
            .unwrap();
        assert!(db::alignments::next(w.app.db()).await.unwrap().is_some());
    }
    db::alignments::requeue_interrupted(w.app.db(), "gave up", 1)
        .await
        .unwrap();
    let failed = w.status().await;
    assert_eq!(
        (&failed["state"], &failed["error"]),
        (&json!("failed"), &json!("gave up"))
    );
}

#[tokio::test]
async fn a_job_has_a_time_limit() {
    let w = World::new().await;
    w.install().await;
    let mut config = w.aligner(HANGS);
    config.time_limit = Some(Duration::from_millis(200));
    let worker = w.state.start_alignments(config);
    w.start().await;
    let failed = w.until("failed").await;
    assert!(
        failed["error"].as_str().unwrap().contains("too long"),
        "{failed}"
    );
    worker.abort();
}

#[tokio::test]
async fn nothing_can_be_done_without_a_pair_or_a_language() {
    let w = World::new().await;
    sqlx::query("UPDATE works SET language = 'la'")
        .execute(w.app.db().pool())
        .await
        .unwrap();
    let status = w.status().await;
    assert_eq!(
        (&status["possible"], &status["reason"]),
        (&json!(false), &json!("language"))
    );
    assert_eq!(w.post(&w.uri("alignment")).await.error_code(), "language");
    sqlx::query("UPDATE item_files SET missing_since = 1 WHERE item_id = ?")
        .bind(w.audio)
        .execute(w.app.db().pool())
        .await
        .unwrap();
    let status = w.status().await;
    assert_eq!(status["reason"], "no_pair", "{status}");
    assert_eq!(w.post(&w.uri("alignment")).await.error_code(), "no_pair");
    // Somebody who is no admin may not ask.
    let r = w.get("alignment").await;
    assert_eq!(r.error_code(), "admin_required");
    assert!(w.library > 0);
}

/// The work of an hour is not lost to a disk that is full at its end, and the job does not stay
/// "running" with nobody at it.
#[tokio::test]
async fn a_result_that_cannot_be_stored_is_stored_later() {
    let w = World::new().await;
    w.install().await;
    w.answers(&answer(seconds(), &[]));
    let (reached, go) = (w.script.path().join("at"), w.script.path().join("go"));
    let worker = w.state.start_alignments(w.aligner(&format!(
        "touch '{}'\nwhile [ ! -e '{}' ]; do sleep 0.02; done\n{ANSWERS}",
        reached.display(),
        go.display()
    )));
    w.start().await;
    w.until("running").await;
    while !reached.exists() {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let writes = async |pragma: &'static str| {
        sqlx::query(pragma)
            .execute(w.app.db().pool())
            .await
            .unwrap();
    };
    writes("PRAGMA query_only = 1").await;
    std::fs::write(&go, b"").unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(w.status().await["state"], "running");
    writes("PRAGMA query_only = 0").await;
    w.until("done").await;
    worker.abort();
}
