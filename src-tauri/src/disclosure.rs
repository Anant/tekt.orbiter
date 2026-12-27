//! Every `<what> → <where>` disclosure line (Freefall X1–X5) is written here.
//!
//! Offline engines and loopback models send nothing off this computer, so they are
//! not named (X2, X3). A vendor the table does not know is named by its own id (X4).
//! A routed model names both the router and the upstream (X5). Guide never uses a
//! signed-in CLI; that selection is refused rather than disclosed as something else.

use crate::model_clients::{Billing, KeyVendor, ModelPath, Selection};
use crate::voice_settings::{ModelSettings, SttEngine, VoiceSettings};
use serde::Serialize;

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Feature {
    Voice,
    Commands,
    Guide,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct DisclosureLine {
    pub feature: Feature,
    pub what: String,
    #[serde(rename = "where")]
    pub where_: String,
    pub line: String,
}

#[derive(Debug, PartialEq, Eq)]
pub struct DisclosureError {
    pub message: String,
}

impl std::fmt::Display for DisclosureError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

fn line(feature: Feature, what: &str, where_: String) -> DisclosureLine {
    DisclosureLine {
        feature,
        what: what.to_string(),
        where_: where_.clone(),
        line: format!("{what} → {where_}"),
    }
}

/// Company names we can say in plain language. Anything else is the id itself (X4).
fn known_company(id: &str) -> Option<&'static str> {
    match id.to_ascii_lowercase().as_str() {
        "anthropic" => Some("Anthropic"),
        "openai" | "openai-responses" => Some("OpenAI"),
        "deepseek-chat" | "deepseek" => Some("DeepSeek"),
        "openrouter" => Some("OpenRouter"),
        "google" | "gemini" => Some("Google"),
        "claude" | "claude-code" => Some("Claude"),
        _ => None,
    }
}

pub fn company_name(id: &str) -> String {
    known_company(id)
        .map(str::to_string)
        .unwrap_or_else(|| id.to_string())
}

/// Where a hosted call goes. OpenRouter names the upstream too: `OpenRouter (Google model)`.
pub fn where_label(vendor_id: &str, model: Option<&str>) -> String {
    if vendor_id.eq_ignore_ascii_case("openrouter") {
        // A slash is the upstream vendor. `auto` has none, so it is not named as a company.
        let upstream = model.and_then(|model| {
            let (vendor, rest) = model.split_once('/')?;
            if vendor.is_empty() || rest.is_empty() {
                None
            } else {
                Some(vendor)
            }
        });
        return match upstream {
            Some(id) => format!("OpenRouter ({} model)", company_name(id)),
            None => "OpenRouter".into(),
        };
    }
    company_name(vendor_id)
}

fn selection_where(selection: &Selection) -> Option<String> {
    match &selection.path {
        ModelPath::SignedInCli { provider, .. } => Some(company_name(provider)),
        ModelPath::LocalModel { .. } if selection.billing == Billing::Local => None,
        ModelPath::OwnKey { vendor, model } => Some(where_label(vendor.id(), Some(model))),
        ModelPath::LocalModel { endpoint, .. } => Some(company_name(endpoint)),
    }
}

/// Lines for the opted-in recipients, in planner, text, speech-to-text order (X1).
/// Loopback and offline engines are omitted. A Guide selection on a signed-in CLI is an error.
pub fn lines(
    voice: &VoiceSettings,
    models: &ModelSettings,
) -> Result<Vec<DisclosureLine>, DisclosureError> {
    if let Some(guide) = &models.guide {
        if matches!(guide.path, ModelPath::SignedInCli { .. }) {
            return Err(DisclosureError {
                message: "Guide does not use a signed-in CLI. Choose a local vision model or your own API key.".into(),
            });
        }
    }
    let mut out = Vec::new();
    if let Some(where_) = models.guide.as_ref().and_then(selection_where) {
        out.push(line(Feature::Guide, "Screen", where_));
    }
    if let Some(where_) = models.intent.as_ref().and_then(selection_where) {
        out.push(line(Feature::Commands, "Text", where_));
    }
    if voice.stt.engine == SttEngine::OpenRouter {
        out.push(line(
            Feature::Voice,
            "Audio",
            format!(
                "OpenRouter ({})",
                KeyVendor::Openrouter.destination(&voice.stt.openrouter_model)
            ),
        ));
    }
    if voice.stt.engine == SttEngine::OpenAi {
        out.push(line(
            Feature::Voice,
            "Audio",
            where_label(KeyVendor::Openai.id(), None),
        ));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model_clients::{Billing, KeyVendor, ModelPath};
    use crate::voice_settings::{
        ConsentRecord, SttEngine, SttSettings, VoiceSettings, CONSENT_VERSION,
    };

    fn confirmed(path: ModelPath, billing: Billing) -> Selection {
        let mut selection = Selection {
            path,
            billing,
            confirmed_recipient: None,
        };
        selection.confirmed_recipient =
            Some(crate::model_clients::recipient(&selection).unwrap().id);
        selection
    }

    fn voice_openai() -> VoiceSettings {
        VoiceSettings {
            enabled: true,
            consent: Some(ConsentRecord {
                version: CONSENT_VERSION,
                at: 1,
            }),
            dictation: false,
            guide: true,
            guide_excluded: Vec::new(),
            microphone: None,
            stt: SttSettings {
                engine: SttEngine::OpenAi,
                ..SttSettings::default()
            },
        }
    }

    #[test]
    fn fresh_settings_name_no_recipient() {
        assert!(lines(&VoiceSettings::default(), &ModelSettings::default())
            .unwrap()
            .is_empty());
    }

    #[test]
    fn hosted_lines_use_what_arrow_where_and_name_openrouter_upstream() {
        let models = ModelSettings {
            intent: Some(confirmed(
                ModelPath::OwnKey {
                    vendor: KeyVendor::Openrouter,
                    model: "google/gemini-2.5-flash".into(),
                },
                Billing::OwnApiKey,
            )),
            guide: Some(confirmed(
                ModelPath::OwnKey {
                    vendor: KeyVendor::Openrouter,
                    model: "google/gemini-2.5-flash".into(),
                },
                Billing::OwnApiKey,
            )),
        };
        let lines = lines(&voice_openai(), &models).unwrap();
        assert_eq!(
            lines
                .iter()
                .map(|line| line.line.as_str())
                .collect::<Vec<_>>(),
            vec![
                "Screen → OpenRouter (Google model)",
                "Text → OpenRouter (Google model)",
                "Audio → OpenAI",
            ]
        );
        assert_eq!(lines[0].what, "Screen");
        assert_eq!(lines[0].where_, "OpenRouter (Google model)");
        assert_eq!(lines[2].feature, Feature::Voice);
    }

    #[test]
    fn offline_and_loopback_are_omitted() {
        let models = ModelSettings {
            intent: Some(confirmed(
                ModelPath::LocalModel {
                    endpoint: "http://127.0.0.1:11434".into(),
                    api: crate::model_clients::LocalApi::Ollama,
                    model: "llava".into(),
                },
                Billing::Local,
            )),
            guide: Some(confirmed(
                ModelPath::LocalModel {
                    endpoint: "http://localhost:11434".into(),
                    api: crate::model_clients::LocalApi::Ollama,
                    model: "llava".into(),
                },
                Billing::Local,
            )),
        };
        let mut voice = VoiceSettings::default();
        voice.stt.engine = SttEngine::Local;
        voice.stt.confirmed_recipient = Some("local:moonshine".into());
        let lines = lines(&voice, &models).unwrap();
        assert!(lines.is_empty());
        assert!(lines.iter().all(|line| line.line != "Audio → This device"));
        assert!(lines
            .iter()
            .all(|line| !line.where_.contains("This device")));
    }

    #[test]
    fn an_unknown_vendor_is_shown_by_its_id() {
        assert_eq!(where_label("acme", None), "acme");
        assert_eq!(
            where_label("openrouter", Some("acme/widget")),
            "OpenRouter (acme model)"
        );
        assert_eq!(where_label("openrouter", Some("auto")), "OpenRouter");
        assert_eq!(where_label("openrouter", Some("/gemini")), "OpenRouter");
        assert_eq!(company_name("mystery-vendor"), "mystery-vendor");
    }

    #[test]
    fn guide_signed_in_cli_is_refused() {
        let models = ModelSettings {
            intent: None,
            guide: Some(confirmed(
                ModelPath::SignedInCli {
                    provider: "claude-code".into(),
                    model: None,
                },
                Billing::Subscription,
            )),
        };
        let err = lines(&VoiceSettings::default(), &models).unwrap_err();
        assert!(err.message.contains("signed-in CLI"));
    }
}
