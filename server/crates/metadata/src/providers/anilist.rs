//! AniList (ADR 0029): manga, manhwa and manhua, over its GraphQL API, without a key. It is not a
//! [`crate::MetadataProvider`]: comics are matched by series and the books' matcher never asks it.
//!
//! **Kind to AniList:** one request at a time and at most 20 a minute. `429` with `Retry-After`
//! and a spent `X-RateLimit-Remaining` are waited out, and after `403` nothing is sent for an
//! hour. While it waits a call answers [`Error::RateLimited`] without sending anything. Only a
//! title or an entry's id is sent.

use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use domain::completeness::{Status, Totals};
use domain::manga::Entry;
use reqwest::StatusCode;
use serde_json::{Value, json};

use crate::error::{Error, Result};
use crate::http::{Http, Redirects, per_minute, str_of};
use crate::model::Candidate;
use crate::text::strip_html;

pub const NAME: &str = "anilist";
/// `0`, `false` or `off` turns AniList off.
pub const SWITCH_ENV: &str = "MOREADER_ANILIST";
pub const ENDPOINT: &str = "https://graphql.anilist.co";
/// Entries asked for by one search.
const RESULTS: u32 = 10;
const PER_MINUTE: u32 = 20;
/// The wait after a `429` that does not say how long.
const DEFAULT_WAIT: Duration = Duration::from_secs(60);
/// The wait after a `403`: the API is switched off, or we are blocked.
const FORBIDDEN_WAIT: Duration = Duration::from_secs(60 * 60);
/// A tag below this rank says too little about the series.
const MIN_TAG_RANK: i64 = 60;
const MAX_DESCRIPTION_CHARS: usize = 4000;

const QUERY: &str = "query($search: String, $id: Int, $perPage: Int) {\
 Page(perPage: $perPage) { media(search: $search, id: $id, type: MANGA, sort: SEARCH_MATCH) {\
 id title { romaji english native } synonyms format countryOfOrigin isAdult \
 description(asHtml: false) genres tags { name rank isGeneralSpoiler isMediaSpoiler } \
 staff(perPage: 8, sort: RELEVANCE) { edges { role node { name { full native alternative } } } } \
 startDate { year } volumes chapters status siteUrl coverImage { extraLarge large } \
 recommendations(sort: RATING_DESC, perPage: 20) { nodes { rating mediaRecommendation {\
 id type format isAdult title { romaji english } startDate { year } description(asHtml: false) \
 coverImage { large } siteUrl \
 staff(perPage: 4, sort: RELEVANCE) { edges { role node { name { full } } } } } } } } } }";

pub struct AniList {
    base: String,
    http: Http,
    /// One request at a time.
    turn: tokio::sync::Mutex<()>,
    /// Nothing is sent before then.
    quiet_until: Mutex<Option<Instant>>,
}

/// A series AniList recommends.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Recommendation {
    pub id: i64,
    pub title: String,
    /// Every title it has, to tell whether the library has it.
    pub titles: Vec<String>,
    pub authors: Vec<String>,
    pub year: Option<i64>,
    pub description: Option<String>,
    /// Its page on anilist.co.
    pub url: String,
    pub image_url: Option<String>,
}

impl AniList {
    pub fn new() -> Result<Self> {
        Ok(Self {
            base: ENDPOINT.to_owned(),
            http: Http::new(NAME, per_minute(PER_MINUTE, 1), Redirects::None)?,
            turn: tokio::sync::Mutex::new(()),
            quiet_until: Mutex::new(None),
        })
    }

    /// `None` when [`SWITCH_ENV`] turns AniList off.
    pub fn from_env(env: impl Fn(&str) -> Option<String>) -> Result<Option<Self>> {
        let off = env(SWITCH_ENV).is_some_and(|v| {
            matches!(
                v.trim().to_ascii_lowercase().as_str(),
                "0" | "false" | "off"
            )
        });
        if off {
            return Ok(None);
        }
        Self::new().map(Some)
    }

    /// Point at a mock server.
    #[must_use]
    pub fn with_base_url(mut self, base: impl Into<String>) -> Self {
        self.base = base.into();
        self
    }

    #[must_use]
    pub fn with_quota(mut self, quota: crate::Quota) -> Self {
        self.http.set_quota(quota);
        self
    }

    /// The entries whose title is like this one, best first. Light novels are left out.
    pub async fn search(&self, title: &str) -> Result<Vec<Candidate>> {
        let title = title.trim();
        if title.is_empty() {
            return Err(Error::InvalidInput("an empty title".to_owned()));
        }
        self.ask(json!({ "search": title, "perPage": RESULTS }))
            .await
    }

    /// The entry with this id.
    pub async fn entry(&self, id: i64) -> Result<Option<Candidate>> {
        Ok(self
            .ask(json!({ "id": id, "perPage": 1 }))
            .await?
            .into_iter()
            .next())
    }

    fn waiting(&self) -> Option<Duration> {
        self.quiet_until
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .and_then(|until| until.checked_duration_since(Instant::now()))
    }

    fn hush(&self, wait: Duration) {
        *self.quiet_until.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now() + wait);
    }

    async fn ask(&self, variables: Value) -> Result<Vec<Candidate>> {
        let _turn = self.turn.lock().await;
        if let Some(wait) = self.waiting() {
            return Err(Error::RateLimited {
                provider: NAME,
                retry_after: Some(wait),
            });
        }
        let request = self
            .http
            .post(&self.base)
            .json(&json!({ "query": QUERY, "variables": variables }));
        let (head, answer) = self.http.exchange(request, "media").await;
        if let Some((status, headers)) = &head {
            let number = |name: &str| {
                headers
                    .get(name)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.trim().parse::<u64>().ok())
            };
            if *status == StatusCode::TOO_MANY_REQUESTS {
                let wait = number("retry-after").map_or(DEFAULT_WAIT, Duration::from_secs);
                self.hush(wait);
                return Err(Error::RateLimited {
                    provider: NAME,
                    retry_after: Some(wait),
                });
            }
            if *status == StatusCode::FORBIDDEN {
                self.hush(FORBIDDEN_WAIT);
                return Err(Error::RateLimited {
                    provider: NAME,
                    retry_after: Some(FORBIDDEN_WAIT),
                });
            }
            if number("x-ratelimit-remaining") == Some(0) {
                let now = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs());
                let wait = number("x-ratelimit-reset")
                    .map_or(DEFAULT_WAIT, |at| {
                        Duration::from_secs(at.saturating_sub(now))
                    })
                    .min(FORBIDDEN_WAIT);
                self.hush(wait);
            }
        }
        let answer = answer?;
        let Some(media) = answer["data"]["Page"]["media"].as_array() else {
            let message = answer["errors"][0]["message"]
                .as_str()
                .unwrap_or("no entries in the answer");
            return Err(Error::Api {
                provider: NAME,
                message: message.chars().take(200).collect(),
            });
        };
        Ok(media
            .iter()
            .filter(|m| m["format"] != "NOVEL")
            .filter_map(candidate)
            .collect())
    }
}

/// The names of the story authors, then of the artists, each once. `spellings`: with every
/// spelling of each.
fn staff(media: &Value) -> Vec<(u8, Vec<String>)> {
    let mut out: Vec<(u8, Vec<String>)> = Vec::new();
    for edge in media["staff"]["edges"].as_array().into_iter().flatten() {
        let role = edge["role"].as_str().unwrap_or_default();
        let role = role.split(" (").next().unwrap_or_default().trim();
        let rank = match role.to_ascii_lowercase().as_str() {
            "story & art" | "story" | "original story" | "original creator" => 0,
            "art" => 1,
            _ => continue,
        };
        let name = &edge["node"]["name"];
        let mut spellings: Vec<String> = [&name["full"], &name["native"]]
            .into_iter()
            .filter_map(str_of)
            .collect();
        spellings.extend(
            name["alternative"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(str_of),
        );
        if !spellings.is_empty() && !out.iter().any(|(_, s)| s[0] == spellings[0]) {
            out.push((rank, spellings));
        }
    }
    out.sort_by_key(|(rank, _)| *rank);
    out
}

fn names(media: &Value) -> Vec<String> {
    staff(media)
        .into_iter()
        .map(|(_, mut s)| s.swap_remove(0))
        .collect()
}

/// The English title, else the romaji one, else the native one.
fn title_of(media: &Value) -> Option<String> {
    let title = &media["title"];
    str_of(&title["english"])
        .or_else(|| str_of(&title["romaji"]))
        .or_else(|| str_of(&title["native"]))
}

fn titles(media: &Value) -> Vec<String> {
    ["romaji", "english", "native"]
        .into_iter()
        .filter_map(|k| str_of(&media["title"][k]))
        .collect()
}

/// A page on anilist.co and nowhere else.
pub fn page_url(media: &Value) -> Option<String> {
    str_of(&media["siteUrl"]).filter(|u| u.starts_with("https://anilist.co/"))
}

/// Plain text without HTML, spoilers, the "(Source: ...)" line and the "Notes:" block.
pub fn clean_description(text: &str) -> Option<String> {
    let mut text = strip_html(text)
        .replace("&mdash;", "—")
        .replace("&ndash;", "–")
        .replace("&rsquo;", "’")
        .replace("&hellip;", "…");
    while let Some(start) = text.find("~!") {
        let Some(length) = text[start..].find("!~") else {
            break;
        };
        text.replace_range(start..start + length + 2, "");
    }
    while let Some(start) = text.find("(Source:").or_else(|| text.find("[Source:")) {
        let close = if text[start..].starts_with('(') {
            ')'
        } else {
            ']'
        };
        let end = text[start..]
            .find(close)
            .map_or(text.len(), |i| start + i + 1);
        text.replace_range(start..end, "");
    }
    let mut lines: Vec<&str> = Vec::new();
    for line in text.lines().map(str::trim) {
        let lower = line.trim_start_matches(['*', '_']).to_ascii_lowercase();
        if lower.starts_with("note:") || lower.starts_with("notes:") {
            break;
        }
        // At most one empty line between paragraphs.
        if !line.is_empty() || lines.last().is_some_and(|l| !l.is_empty()) {
            lines.push(line);
        }
    }
    let text = lines.join("\n");
    let text = text.trim();
    let mut out: String = text.chars().take(MAX_DESCRIPTION_CHARS).collect();
    if out.len() < text.len() {
        out.push('…');
    }
    (!out.is_empty()).then_some(out)
}

/// One entry of an answer as a candidate; the entry itself is its `raw`.
fn candidate(media: &Value) -> Option<Candidate> {
    let id = media["id"].as_i64()?;
    let title = title_of(media)?;
    let tags = media["tags"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|t| {
            t["rank"].as_i64().unwrap_or(0) >= MIN_TAG_RANK
                && t["isGeneralSpoiler"] != true
                && t["isMediaSpoiler"] != true
        })
        .filter_map(|t| str_of(&t["name"]))
        .collect();
    let subtitle = str_of(&media["title"]["romaji"]).filter(|r| !r.eq_ignore_ascii_case(&title));
    Some(Candidate {
        provider: NAME.to_owned(),
        external_id: id.to_string(),
        title,
        subtitle,
        authors: names(media),
        description: media["description"].as_str().and_then(clean_description),
        published_year: media["startDate"]["year"]
            .as_i64()
            .and_then(|y| i32::try_from(y).ok()),
        cover_urls: ["extraLarge", "large"]
            .into_iter()
            .filter_map(|k| str_of(&media["coverImage"][k]))
            .collect(),
        genres: media["genres"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(str_of)
            .collect(),
        tags,
        raw: media.clone(),
        ..Candidate::default()
    })
}

/// What the matching rules look at, from a candidate's `raw`.
pub fn rules_entry(candidate: &Candidate) -> Entry {
    let m = &candidate.raw;
    Entry {
        id: m["id"].as_i64().unwrap_or_default(),
        titles: titles(m),
        synonyms: m["synonyms"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(str_of)
            .collect(),
        novel: m["format"] == "NOVEL",
        one_shot: m["format"] == "ONE_SHOT",
        volumes: m["volumes"].as_i64(),
        chapters: m["chapters"].as_i64(),
        authors: staff(m).into_iter().map(|(_, s)| s).collect(),
    }
}

/// Where it was made: `JP`, `KR`, `CN`, `TW`...
pub fn country(candidate: &Candidate) -> Option<String> {
    str_of(&candidate.raw["countryOfOrigin"])
}

/// Its status and how many volumes and chapters it has in all.
pub fn totals(candidate: &Candidate) -> Totals {
    let m = &candidate.raw;
    Totals {
        status: m["status"].as_str().and_then(Status::from_anilist),
        volumes: m["volumes"].as_i64(),
        chapters: m["chapters"].as_i64(),
    }
}

/// An adult title.
pub fn is_adult(candidate: &Candidate) -> bool {
    candidate.raw["isAdult"] == true
}

/// The comics AniList recommends for this entry, best first, without adult titles.
pub fn recommendations(candidate: &Candidate) -> Vec<Recommendation> {
    candidate.raw["recommendations"]["nodes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|n| n["rating"].as_i64().unwrap_or(0) >= 0)
        .map(|n| &n["mediaRecommendation"])
        // An entry that does not say it is not adult is left out too.
        .filter(|m| m["type"] == "MANGA" && m["format"] != "NOVEL" && m["isAdult"] == false)
        .filter_map(|m| {
            Some(Recommendation {
                id: m["id"].as_i64()?,
                title: title_of(m)?,
                titles: titles(m),
                authors: names(m),
                year: m["startDate"]["year"].as_i64(),
                description: m["description"].as_str().and_then(clean_description),
                url: page_url(m)?,
                image_url: str_of(&m["coverImage"]["large"]),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn descriptions_lose_markup_sources_and_notes() {
        let raw = "Guts, a <i>swordsman</i>.<br>\n<br>\nHe fights &mdash; alone.<br>\n<br>\n\
                   (Source: Dark Horse)<br>\n<br>\n<i>Notes:<br>\n- Volumes 1-5.</i>";
        assert_eq!(
            clean_description(raw).unwrap(),
            "Guts, a swordsman.\n\nHe fights — alone."
        );
        assert_eq!(
            clean_description("A ~!spoiler!~story. [Source: VIZ]").unwrap(),
            "A story."
        );
        assert_eq!(clean_description("<br><br>(Source: x)"), None);
    }

    #[test]
    fn it_is_on_unless_switched_off() {
        for (value, on) in [
            (None, true),
            (Some("1"), true),
            (Some("0"), false),
            (Some("Off"), false),
        ] {
            let made = AniList::from_env(|_| value.map(str::to_owned)).unwrap();
            assert_eq!(made.is_some(), on, "{value:?}");
        }
    }
}
