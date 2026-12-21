//! Microphone consent (principle 8). Off until the user grants it. A missing or unreadable
//! answer is not a yes.

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum MicConsent {
    #[default]
    Unset,
    Granted,
    Denied,
}

impl MicConsent {
    pub fn parse(raw: &str) -> Self {
        match raw {
            "granted" => Self::Granted,
            "denied" => Self::Denied,
            _ => Self::Unset,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unset => "unset",
            Self::Granted => "granted",
            Self::Denied => "denied",
        }
    }

    /// The microphone may open only after an explicit grant.
    pub fn allows_mic(self) -> bool {
        matches!(self, Self::Granted)
    }
}

/// Why listening was refused before the microphone opened.
pub fn refuse_reason(consent: MicConsent) -> Option<&'static str> {
    match consent {
        MicConsent::Granted => None,
        MicConsent::Denied => Some("The microphone is off. Allow it in Preferences to use voice."),
        MicConsent::Unset => {
            Some("Orbiter needs your consent before it uses the microphone. The microphone stays off until you allow it.")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_microphone_stays_off_until_consent_is_granted() {
        assert!(!MicConsent::Unset.allows_mic());
        assert!(!MicConsent::Denied.allows_mic());
        assert!(MicConsent::Granted.allows_mic());
        assert_eq!(MicConsent::parse("granted"), MicConsent::Granted);
        assert_eq!(MicConsent::parse("yes"), MicConsent::Unset);
        assert_eq!(MicConsent::parse(""), MicConsent::Unset);
        assert!(refuse_reason(MicConsent::Unset)
            .unwrap()
            .contains("consent"));
        assert!(refuse_reason(MicConsent::Granted).is_none());
    }
}
