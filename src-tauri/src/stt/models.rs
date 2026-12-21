//! Catalog of downloadable local STT models. URLs and hashes stay empty until
//! Lane C2 pins them. Nothing is fetched from this module.

use serde::Deserialize;

pub const CATALOG_JSON: &str = include_str!("../../stt-models.json");

#[derive(Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SttModel {
    pub id: String,
    pub name: String,
    pub language: String,
    pub default: bool,
    pub url: String,
    pub sha256: String,
    pub bytes: u64,
}

#[derive(Deserialize)]
struct Catalog {
    models: Vec<SttModel>,
}

pub fn catalog() -> Vec<SttModel> {
    serde_json::from_str::<Catalog>(CATALOG_JSON)
        .map(|c| c.models)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_lists_moonshine_default_and_parakeet() {
        let models = catalog();
        assert_eq!(models.len(), 2);
        assert_eq!(models[0].id, "moonshine-tiny-en");
        assert!(models[0].default);
        assert!(models[0].url.is_empty());
        assert!(models[0].sha256.is_empty());
        assert_eq!(models[1].id, "parakeet-tdt-0.6b");
        assert!(!models[1].default);
        assert!(models[1].url.is_empty());
        assert!(models[1].sha256.is_empty());
    }
}
