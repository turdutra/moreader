//! A tiny HTTP test harness: the real router over an in-memory database, driven with `oneshot`.
#![allow(dead_code)]

use api::{AppState, AuthConfig, SetupCode};
use axum::Router;
use axum::body::Body;
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use db::items::{NewItem, NewItemFile};
use db::works::{NewContributor, NewWork};
use db::{ContributorRole, ItemKind};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

pub const PASSWORD: &str = "correct horse battery";

pub struct App {
    pub router: Router,
    pub state: AppState,
    /// The config folder (`covers/` goes here). Deleted when the `App` is dropped.
    pub config: tempfile::TempDir,
    /// What `POST /api/v1/setup` asks for.
    pub setup_code: String,
}

pub struct Res {
    pub status: StatusCode,
    pub headers: HeaderMap,
    /// The JSON body, or `Null` if there is none (or it is not JSON).
    pub json: Value,
    /// The raw body.
    pub body: Vec<u8>,
}

impl Res {
    pub fn set_cookie(&self) -> Option<String> {
        self.headers
            .get(header::SET_COOKIE)
            .map(|v| v.to_str().unwrap().to_owned())
    }

    /// The value of the session cookie that `Set-Cookie` sets.
    pub fn cookie_token(&self) -> String {
        let c = self.set_cookie().expect("a Set-Cookie header");
        let first = c.split(';').next().unwrap();
        first
            .strip_prefix("moreader_session=")
            .expect("the session cookie")
            .to_owned()
    }

    pub fn error_code(&self) -> &str {
        self.json["error"].as_str().unwrap_or("<no error code>")
    }
}

/// A request under construction.
pub struct Req {
    builder: axum::http::request::Builder,
    body: Body,
}

impl Req {
    pub fn new(method: Method, uri: &str) -> Self {
        Self {
            builder: Request::builder().method(method).uri(uri),
            body: Body::empty(),
        }
    }
    pub fn get(uri: &str) -> Self {
        Self::new(Method::GET, uri)
    }
    pub fn post(uri: &str) -> Self {
        Self::new(Method::POST, uri)
    }
    pub fn patch(uri: &str) -> Self {
        Self::new(Method::PATCH, uri)
    }
    pub fn put(uri: &str) -> Self {
        Self::new(Method::PUT, uri)
    }
    pub fn delete(uri: &str) -> Self {
        Self::new(Method::DELETE, uri)
    }
    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.builder = self.builder.header(name, value);
        self
    }
    pub fn bearer(self, token: &str) -> Self {
        self.header("authorization", &format!("Bearer {token}"))
    }
    pub fn cookie(self, token: &str) -> Self {
        self.header("cookie", &format!("moreader_session={token}"))
    }
    /// HTTP Basic credentials (OPDS).
    pub fn basic(self, user: &str, password: &str) -> Self {
        use base64::Engine;
        let encoded =
            base64::engine::general_purpose::STANDARD.encode(format!("{user}:{password}"));
        self.header("authorization", &format!("Basic {encoded}"))
    }
    /// The headers KOReader's sync plugin sends: the username and the MD5 hex of the password.
    pub fn kosync(self, user: &str, password: &str) -> Self {
        use md5::{Digest, Md5};
        let key: String = Md5::digest(password.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        self.header("x-auth-user", user)
            .header("x-auth-key", &key)
            .header("accept", "application/vnd.koreader.v1+json")
    }
    pub fn csrf(self) -> Self {
        self.header("x-requested-with", "moreader")
    }
    pub fn ip(self, ip: &str) -> Self {
        self.header("x-forwarded-for", ip)
    }
    pub fn json(mut self, body: Value) -> Self {
        self.builder = self.builder.header("content-type", "application/json");
        self.body = Body::from(body.to_string());
        self
    }
    /// A body of arbitrary bytes (an upload).
    pub fn bytes_body(mut self, content_type: &str, body: Vec<u8>) -> Self {
        self.builder = self.builder.header("content-type", content_type);
        self.body = Body::from(body);
        self
    }
    pub fn raw_body(mut self, content_type: &str, body: &str) -> Self {
        self.builder = self.builder.header("content-type", content_type);
        self.body = Body::from(body.to_owned());
        self
    }
}

impl App {
    pub async fn new() -> Self {
        Self::with_config(test_config()).await
    }

    pub async fn with_config(config: AuthConfig) -> Self {
        let db = db::Db::open_in_memory().await.unwrap();
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::with_config(db, config).with_config_dir(dir.path());
        Self::from_state(state, dir)
    }

    pub fn from_state(state: AppState, config: tempfile::TempDir) -> Self {
        let code = SetupCode::generate();
        let setup_code = code.as_str().to_owned();
        let state = state.with_setup_code(code);
        Self {
            router: api::router(state.clone()),
            state,
            config,
            setup_code,
        }
    }

    pub fn db(&self) -> &db::Db {
        &self.state.db
    }

    pub async fn send(&self, req: Req) -> Res {
        let request = req.builder.body(req.body).unwrap();
        let response = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let json = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        Res {
            status,
            headers,
            json,
            body: bytes.to_vec(),
        }
    }

    /// Send a request from a task of its own; gives the size of the body of a `200`.
    pub fn answer(&self, req: Req) -> impl Future<Output = usize> + Send + 'static {
        let request = req.builder.body(req.body).unwrap();
        let router = self.router.clone();
        async move {
            let response = router.oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            let body = response.into_body().collect().await.unwrap();
            body.to_bytes().len()
        }
    }

    /// First-run setup of an admin named `admin`; returns the bearer token.
    pub async fn setup_admin(&self) -> String {
        let r = self
            .send(Req::post("/api/v1/setup").json(json!({
                "setup_code": self.setup_code, "username": "admin", "password": PASSWORD,
                "device_name": "setup"
            })))
            .await;
        assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.json);
        r.json["token"].as_str().unwrap().to_owned()
    }

    /// Create a user as `admin_token`; returns the new user's id.
    pub async fn create_user(&self, admin_token: &str, name: &str, role: &str) -> i64 {
        let r = self
            .send(
                Req::post("/api/v1/users")
                    .bearer(admin_token)
                    .json(json!({"username": name, "password": PASSWORD, "role": role})),
            )
            .await;
        assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.json);
        r.json["id"].as_i64().unwrap()
    }

    pub async fn login(&self, name: &str, password: &str, device: &str) -> Res {
        self.send(
            Req::post("/api/v1/auth/login")
                .json(json!({"username": name, "password": password, "device_name": device})),
        )
        .await
    }

    /// Log in with the shared test password and return the bearer token.
    pub async fn token(&self, name: &str, device: &str) -> String {
        let r = self.login(name, PASSWORD, device).await;
        assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
        r.json["token"].as_str().unwrap().to_owned()
    }

    /// Create an app password for the owner of `token`; returns `(id, secret)`.
    pub async fn app_password(&self, token: &str, name: &str, purpose: &str) -> (i64, String) {
        let r = self
            .send(
                Req::post("/api/v1/auth/app-passwords")
                    .bearer(token)
                    .json(json!({"name": name, "purpose": purpose})),
            )
            .await;
        assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.json);
        (
            r.json["id"].as_i64().unwrap(),
            r.json["secret"].as_str().unwrap().to_owned(),
        )
    }

    pub async fn me_status(&self, token: &str) -> StatusCode {
        self.send(Req::get("/api/v1/auth/me").bearer(token))
            .await
            .status
    }
}

/// Production defaults, except that `X-Forwarded-For` is believed so tests can pick addresses.
pub fn test_config() -> AuthConfig {
    AuthConfig {
        trust_proxy: true,
        ..AuthConfig::default()
    }
}

impl Res {
    pub fn header(&self, name: &str) -> &str {
        self.headers
            .get(name)
            .unwrap_or_else(|| panic!("no {name} header in {:?}", self.headers))
            .to_str()
            .unwrap()
    }
}

/// An app with an admin, a plain user, a library folder on disk and the library row for it.
pub struct Library {
    pub app: App,
    pub admin: String,
    pub user: String,
    pub dir: tempfile::TempDir,
    pub library_id: i64,
}

impl Library {
    pub async fn new() -> Self {
        let app = App::new().await;
        let admin = app.setup_admin().await;
        app.create_user(&admin, "reader", "user").await;
        let user = app.token("reader", "test").await;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_str().unwrap();
        let library = db::libraries::create(app.db(), "Books", root, None)
            .await
            .unwrap();
        Self {
            app,
            admin,
            user,
            dir,
            library_id: library.id,
        }
    }

    /// Write a file under the library folder.
    pub fn write(&self, relative: &str, bytes: &[u8]) {
        let path = self.dir.path().join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    /// Add a work with one author.
    pub async fn work(&self, title: &str, author: &str) -> i64 {
        db::works::insert(
            self.app.db(),
            &NewWork {
                title: title.into(),
                authors: vec![NewContributor::new(author, ContributorRole::Author)],
                ..Default::default()
            },
        )
        .await
        .unwrap()
    }

    /// Add an item with files `(relative path, size)` and return `(item id, file ids)`.
    pub async fn item(
        &self,
        work_id: i64,
        kind: ItemKind,
        root_path: &str,
        files: &[(&str, i64)],
    ) -> (i64, Vec<i64>) {
        let item_id = db::items::insert(
            self.app.db(),
            &NewItem {
                library_id: self.library_id,
                work_id,
                kind,
                root_path: root_path.into(),
                duration_s: None,
                pages: None,
                files: files
                    .iter()
                    .enumerate()
                    .map(|(i, (path, size))| NewItemFile {
                        path: (*path).into(),
                        fingerprint: format!("fp-{root_path}-{i}"),
                        size: *size,
                        track_no: Some(i as i64 + 1),
                        duration_s: Some(60.0),
                    })
                    .collect(),
            },
        )
        .await
        .unwrap();
        let ids = db::items::files(self.app.db(), item_id)
            .await
            .unwrap()
            .into_iter()
            .map(|f| f.id)
            .collect();
        (item_id, ids)
    }

    /// A GET as the plain user.
    pub async fn get(&self, uri: &str) -> Res {
        self.app.send(Req::get(uri).bearer(&self.user)).await
    }
}

/// The characters of each chapter of [`write_epub`]'s book, read at 15 a second.
pub const EPUB_CHAPTERS: [usize; 6] = [9000, 12000, 15000, 10500, 13500, 7500];

/// A small EPUB with six chapters, a file each, and a table of contents.
pub fn write_epub(path: &std::path::Path) {
    let page = |body: &str| {
        format!(
            "<html xmlns=\"http://www.w3.org/1999/xhtml\" \
             xmlns:epub=\"http://www.idpf.org/2007/ops\"><body>{body}</body></html>"
        )
    };
    let mut manifest = String::from(
        "<item id=\"nav\" href=\"nav.xhtml\" media-type=\"application/xhtml+xml\" properties=\"nav\"/>",
    );
    let (mut spine, mut toc) = (String::new(), String::new());
    let mut files = vec![(
        "META-INF/container.xml".to_owned(),
        "<container><rootfiles><rootfile full-path=\"content.opf\"/></rootfiles></container>"
            .to_owned(),
    )];
    for (i, letters) in EPUB_CHAPTERS.iter().enumerate() {
        let n = i + 1;
        manifest += &format!(
            "<item id=\"c{n}\" href=\"c{n}.xhtml\" media-type=\"application/xhtml+xml\"/>"
        );
        spine += &format!("<itemref idref=\"c{n}\"/>");
        toc += &format!("<li><a href=\"c{n}.xhtml\">Chapter {n}</a></li>");
        let text = "word ".repeat(letters / 5);
        files.push((format!("c{n}.xhtml"), page(&format!("<p>{text}</p>"))));
    }
    files.push((
        "content.opf".into(),
        format!("<package><manifest>{manifest}</manifest><spine>{spine}</spine></package>"),
    ));
    files.push((
        "nav.xhtml".into(),
        page(&format!("<nav epub:type=\"toc\"><ol>{toc}</ol></nav>")),
    ));
    let entries: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(name, text)| (name.as_str(), text.as_bytes()))
        .collect();
    scanner::testutil::write_zip(path, &entries);
}

/// The chapters of the audiobook of [`write_epub`]'s book, and its length.
pub fn audio_chapters() -> (Vec<(String, f64)>, f64) {
    let mut at = 0.0;
    let chapters = EPUB_CHAPTERS
        .iter()
        .enumerate()
        .map(|(i, letters)| {
            let chapter = (format!("Chapter {}", i + 1), at);
            at += *letters as f64 / 15.0;
            chapter
        })
        .collect();
    (chapters, at)
}

/// An audiobook of the same chapters as a new item of `work_id` in `library_id`.
pub async fn add_audiobook(db: &db::Db, library_id: i64, work_id: i64, name: &str) -> i64 {
    let (chapters, seconds) = audio_chapters();
    let item = db::items::insert(
        db,
        &NewItem {
            library_id,
            work_id,
            kind: ItemKind::Audio,
            root_path: format!("{name}.m4b"),
            duration_s: Some(seconds),
            pages: None,
            files: vec![NewItemFile {
                path: format!("{name}.m4b"),
                fingerprint: format!("fp-audio-{name}"),
                size: 100,
                track_no: None,
                duration_s: Some(seconds),
            }],
        },
    )
    .await
    .unwrap();
    db::items::insert_chapters(db, item, &chapters)
        .await
        .unwrap();
    item
}
