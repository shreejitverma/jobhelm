//! Which AI to use, and where it is.

use crate::AiError;
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use url::{Host, Url};

/// An AI provider and a model. The key is kept apart, since this may be saved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "provider", rename_all = "snake_case")]
pub enum Provider {
    /// Anthropic's own service.
    Anthropic {
        /// Model id, such as `claude-opus-5-6`.
        model: String,
    },
    /// Any service that speaks the `OpenAI` chat protocol: Ollama, LM Studio, and most others.
    OpenAiCompatible {
        /// Address up to and including the version, such as `http://localhost:11434/v1`.
        base_url: String,
        /// Model name, as the service lists it.
        model: String,
    },
}

impl Provider {
    /// The model's name.
    #[must_use]
    pub fn model(&self) -> &str {
        match self {
            Self::Anthropic { model } | Self::OpenAiCompatible { model, .. } => model,
        }
    }

    /// Where requests go.
    pub(crate) fn endpoint(&self) -> Result<Url, AiError> {
        match self {
            Self::Anthropic { .. } => Url::parse("https://api.anthropic.com/v1/messages")
                .map_err(|_| AiError::Unreachable),
            Self::OpenAiCompatible { base_url, .. } => chat_endpoint(base_url),
        }
    }
}

/// Checks an address and adds the path for chats. A CV and a key must not cross a network in
/// the clear, so plain `http` is only for this computer.
fn chat_endpoint(base_url: &str) -> Result<Url, AiError> {
    let base = base_url.trim();
    let mut url = Url::parse(base)
        .map_err(|_| AiError::BadAddress("it should look like http://localhost:11434/v1"))?;
    match url.scheme() {
        "https" => {}
        "http" if is_loopback(&url) => {}
        "http" => {
            return Err(AiError::BadAddress(
                "http:// is only safe for a program on this computer, so use https://",
            ));
        }
        _ => {
            return Err(AiError::BadAddress(
                "it must start with https:// or http://",
            ));
        }
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(AiError::BadAddress(
            "it must not hold a user name or password",
        ));
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err(AiError::BadAddress("it must not hold a ? or #"));
    }
    let path = url.path().trim_end_matches('/');
    let path = path.strip_suffix("/chat/completions").unwrap_or(path);
    // People paste the address the program shows, which has no path.
    let path = if path.is_empty() { "/v1" } else { path };
    let path = format!("{path}/chat/completions");
    url.set_path(&path);
    Ok(url)
}

/// True for this computer, by name or number. A name that only starts like one is not enough.
pub(crate) fn is_loopback(url: &Url) -> bool {
    match url.host() {
        Some(Host::Domain(name)) => name.eq_ignore_ascii_case("localhost"),
        Some(Host::Ipv4(address)) => address.is_loopback(),
        Some(Host::Ipv6(address)) => address.is_loopback(),
        None => false,
    }
}

/// A provider's key. It has no way to be printed or saved by accident.
#[derive(Clone)]
pub struct ApiKey(String);

impl ApiKey {
    /// Wraps a key.
    #[must_use]
    pub fn new(key: impl Into<String>) -> Self {
        Self(key.into())
    }

    pub(crate) fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for ApiKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ApiKey(hidden)")
    }
}

/// A model to offer in the settings. Any other name works too.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct SuggestedModel {
    /// The name to send.
    pub model: &'static str,
    /// The address to use with it; empty for Anthropic.
    pub base_url: &'static str,
    /// What to know about it, in plain words.
    pub note: &'static str,
}

/// Models to offer, the recommended one first for each provider.
///
/// Anthropic's are from its models overview, read on 2027-01-01:
/// <https://platform.claude.com/docs/en/about-claude/models/overview>.
/// The local one is an example in Ollama's documentation, read the same day:
/// <https://docs.ollama.com/api/openai-compatibility>.
#[must_use]
pub const fn suggested_models() -> &'static [SuggestedModel] {
    &[
        SuggestedModel {
            model: "claude-opus-5-6",
            base_url: "",
            note: "Anthropic's recommended model for most work. Anthropic keeps what you send for 30 days.",
        },
        SuggestedModel {
            model: "claude-sonnet-5-6",
            base_url: "",
            note: "Faster, at about half the price.",
        },
        SuggestedModel {
            model: "claude-haiku-5-5",
            base_url: "",
            note: "The fastest and cheapest, with simpler writing.",
        },
        SuggestedModel {
            model: "qwen3:8b",
            base_url: "http://localhost:11434/v1",
            note: "Runs on this computer with Ollama, so nothing leaves it. Set the context length to at least 16,000 in Ollama.",
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_people_type_reach_the_chat_path() {
        for (typed, sent) in [
            (
                "http://localhost:11434",
                "http://localhost:11434/v1/chat/completions",
            ),
            (
                "http://localhost:11434/v1/",
                "http://localhost:11434/v1/chat/completions",
            ),
            (
                " http://127.0.0.1:1234/v1 ",
                "http://127.0.0.1:1234/v1/chat/completions",
            ),
            (
                "http://[::1]:8080/v1",
                "http://[::1]:8080/v1/chat/completions",
            ),
            (
                "https://ai.example.com/openai/v1",
                "https://ai.example.com/openai/v1/chat/completions",
            ),
            (
                "https://ai.example.com/v1/chat/completions",
                "https://ai.example.com/v1/chat/completions",
            ),
        ] {
            assert_eq!(chat_endpoint(typed).unwrap().as_str(), sent);
        }
    }

    #[test]
    fn plain_http_is_only_for_this_computer() {
        for address in [
            "http://ai.example.com/v1",
            "http://192.168.1.20:11434/v1",
            "http://localhost.example.com/v1",
            "http://127.0.0.1.example.com/v1",
            "http://0.0.0.0:11434/v1",
            "ftp://localhost/v1",
            "file:///etc/passwd",
            "https://user:secret@ai.example.com/v1",
            "http://localhost@ai.example.com/v1",
            "https://ai.example.com/v1?key=secret",
            "localhost:11434",
            "",
        ] {
            let error = chat_endpoint(address).unwrap_err();
            assert!(matches!(error, AiError::BadAddress(_)), "{address}");
            assert!(!error.to_string().contains("secret"));
        }
    }

    #[test]
    fn a_saved_provider_loads_again() {
        let provider = Provider::OpenAiCompatible {
            base_url: "http://localhost:11434/v1".to_owned(),
            model: "qwen3:8b".to_owned(),
        };
        let saved = serde_json::to_string(&provider).unwrap();
        assert!(
            saved.contains(r#""provider":"open_ai_compatible""#),
            "{saved}"
        );
        assert_eq!(serde_json::from_str::<Provider>(&saved).unwrap(), provider);
    }

    #[test]
    fn suggested_models_have_usable_addresses() {
        for suggestion in suggested_models() {
            if !suggestion.base_url.is_empty() {
                assert!(chat_endpoint(suggestion.base_url).is_ok());
            }
        }
    }
}
