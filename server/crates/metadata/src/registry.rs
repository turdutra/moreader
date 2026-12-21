use std::sync::Arc;

use crate::error::Result;
use crate::provider::MetadataProvider;
use crate::providers::{
    audnexus::Audnexus, googlebooks, googlebooks::GoogleBooks, hardcover, hardcover::Hardcover,
    openlibrary::OpenLibrary,
};

/// The providers that are on, best source first for ISBN lookups. Reads the API keys from the
/// environment: `MOREADER_HARDCOVER_TOKEN` and `MOREADER_GOOGLE_BOOKS_KEY`; Hardcover and Google
/// Books are left out when theirs is missing or empty ([`disabled_from_env`] says which).
pub fn providers_from_env() -> Result<Vec<Arc<dyn MetadataProvider>>> {
    providers_from(|name| std::env::var(name).ok())
}

/// Same, with the environment injected (tests).
pub fn providers_from(
    env: impl Fn(&str) -> Option<String>,
) -> Result<Vec<Arc<dyn MetadataProvider>>> {
    let non_empty = |name: &str| non_empty(&env, name);
    let mut list: Vec<Arc<dyn MetadataProvider>> = Vec::new();
    if let Some(token) = non_empty(hardcover::TOKEN_ENV) {
        list.push(Arc::new(Hardcover::new(&token)?));
    }
    list.push(Arc::new(OpenLibrary::new()?));
    // Without a key Google answers 429 to nearly every request.
    if let Some(key) = non_empty(googlebooks::KEY_ENV) {
        list.push(Arc::new(GoogleBooks::new(Some(key))?));
    }
    list.push(Arc::new(Audnexus::new()?));
    Ok(list)
}

/// A provider that is off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Disabled {
    pub name: &'static str,
    /// The environment variable that would turn it on.
    pub needs: &'static str,
}

/// The providers that are left out by [`providers_from_env`], for the startup log.
pub fn disabled_from_env() -> Vec<Disabled> {
    disabled_from(|name| std::env::var(name).ok())
}

/// Same, with the environment injected (tests).
pub fn disabled_from(env: impl Fn(&str) -> Option<String>) -> Vec<Disabled> {
    [
        (hardcover::NAME, hardcover::TOKEN_ENV),
        (googlebooks::NAME, googlebooks::KEY_ENV),
    ]
    .into_iter()
    .filter(|(_, needs)| non_empty(&env, needs).is_none())
    .map(|(name, needs)| Disabled { name, needs })
    .collect()
}

fn non_empty(env: &impl Fn(&str) -> Option<String>, name: &str) -> Option<String> {
    env(name)
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: Vec<Arc<dyn MetadataProvider>>) -> Vec<&'static str> {
        list.iter().map(|p| p.name()).collect()
    }

    fn off(env: impl Fn(&str) -> Option<String>) -> Vec<&'static str> {
        disabled_from(env).into_iter().map(|d| d.name).collect()
    }

    #[test]
    fn keyed_providers_are_on_only_with_their_key() {
        let none = providers_from(|_| None).unwrap();
        assert_eq!(names(none), ["openlibrary", "audnexus"]);
        assert_eq!(off(|_| None), ["hardcover", "googlebooks"]);
        let blank = providers_from(|_| Some("  ".into())).unwrap();
        assert_eq!(names(blank), ["openlibrary", "audnexus"]);
        assert_eq!(off(|_| Some("  ".into())), ["hardcover", "googlebooks"]);

        let token = |n: &str| (n == hardcover::TOKEN_ENV).then(|| "abc".to_string());
        let with = providers_from(token).unwrap();
        assert_eq!(names(with), ["hardcover", "openlibrary", "audnexus"]);
        assert_eq!(off(token), ["googlebooks"]);

        let both = |_: &str| Some("abc".to_string());
        let with = providers_from(both).unwrap();
        assert_eq!(
            names(with),
            ["hardcover", "openlibrary", "googlebooks", "audnexus"]
        );
        assert_eq!(off(both), [""; 0]);
    }
}
