use std::sync::Arc;

use crate::error::Result;
use crate::provider::MetadataProvider;
use crate::providers::{
    audnexus::Audnexus, googlebooks, googlebooks::GoogleBooks, hardcover, hardcover::Hardcover,
    openlibrary::OpenLibrary,
};

/// The providers that are on, best source first for ISBN lookups. Reads the API keys from the
/// environment: `MOREADER_GOOGLE_BOOKS_KEY` (optional), `MOREADER_HARDCOVER_TOKEN` (Hardcover
/// is left out when it is missing or empty).
pub fn providers_from_env() -> Result<Vec<Arc<dyn MetadataProvider>>> {
    providers_from(|name| std::env::var(name).ok())
}

/// Same, with the environment injected (tests).
pub fn providers_from(
    env: impl Fn(&str) -> Option<String>,
) -> Result<Vec<Arc<dyn MetadataProvider>>> {
    let non_empty = |name: &str| {
        env(name)
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    };
    let mut list: Vec<Arc<dyn MetadataProvider>> = Vec::new();
    if let Some(token) = non_empty(hardcover::TOKEN_ENV) {
        list.push(Arc::new(Hardcover::new(&token)?));
    }
    list.push(Arc::new(OpenLibrary::new()?));
    list.push(Arc::new(GoogleBooks::new(non_empty(googlebooks::KEY_ENV))?));
    list.push(Arc::new(Audnexus::new()?));
    Ok(list)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hardcover_only_with_a_token() {
        let names =
            |l: Vec<Arc<dyn MetadataProvider>>| l.iter().map(|p| p.name()).collect::<Vec<_>>();
        let none = providers_from(|_| None).unwrap();
        assert_eq!(names(none), ["openlibrary", "googlebooks", "audnexus"]);
        let blank = providers_from(|_| Some("  ".into())).unwrap();
        assert_eq!(blank.len(), 3);
        let with =
            providers_from(|n| (n == hardcover::TOKEN_ENV).then(|| "abc".to_string())).unwrap();
        assert_eq!(
            names(with),
            ["hardcover", "openlibrary", "googlebooks", "audnexus"]
        );
    }
}
