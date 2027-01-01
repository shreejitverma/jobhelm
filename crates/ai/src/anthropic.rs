//! Anthropic's Messages API, called directly.
//!
//! Written from Anthropic's documentation as read on 2027-01-01:
//! <https://platform.claude.com/docs/en/api/messages>.
//! No sampling settings are sent, since this API version rejects them, and no effort, since
//! the default suits this work and some older models do not know the setting.

use crate::AiError;
use crate::http::{Answer, Connection};
use crate::prompt::{Prompt, SYSTEM};
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use serde_json::{Value, json};
use url::Url;

const VERSION: &str = "2026-10-21";
/// Includes the model's thinking, which is why it is far more than the answers need.
const MAX_TOKENS: u32 = 16_000;

/// Models that can hand a request they wrongly decline to another Claude model. A CV in
/// security or biology can trip their filters.
const WITH_FALLBACK: [&str; 7] = [
    "claude-opus-5-6",
    "claude-opus-5-5",
    "claude-opus-5",
    "claude-sonnet-5-6",
    "claude-sonnet-5-5",
    "claude-fable-5-2",
    "claude-fable-5-1",
];
const FALLBACK_FEATURE: &str = "server-side-fallback-2026-07-01";

pub(crate) async fn ask(
    connection: &Connection,
    url: &Url,
    model: &str,
    prompt: &Prompt,
) -> Result<String, AiError> {
    connection
        .in_time(converse(connection, url, model.trim(), prompt))
        .await
}

async fn converse(
    connection: &Connection,
    url: &Url,
    model: &str,
    prompt: &Prompt,
) -> Result<String, AiError> {
    let mut fallback = WITH_FALLBACK.contains(&model);
    let mut second_try = false;
    loop {
        let (headers, body) = request(connection, model, prompt, fallback)?;
        match connection.post(url, &headers, &body).await? {
            Answer::Accepted(reply) => match text_of(&reply, prompt.schema.is_some()) {
                // The model missed the form asked for. Anthropic says that asking again can work.
                Err(AiError::BadReply) if !second_try => second_try = true,
                result => return result,
            },
            // The hand-over is a beta feature, which an account may not have.
            Answer::Refused(refusal) if fallback && refusal.is_about_the_request() => {
                fallback = false;
            }
            Answer::Refused(refusal) => return Err(refusal.error(model, false)),
        }
    }
}

fn request(
    connection: &Connection,
    model: &str,
    prompt: &Prompt,
    fallback: bool,
) -> Result<(HeaderMap, Value), AiError> {
    let mut headers = HeaderMap::new();
    headers.insert(
        HeaderName::from_static("anthropic-version"),
        HeaderValue::from_static(VERSION),
    );
    if let Some(key) = connection.key_header("")? {
        headers.insert(HeaderName::from_static("x-api-key"), key);
    }
    let mut body = json!({
        "model": model,
        "max_tokens": MAX_TOKENS,
        "system": SYSTEM,
        "messages": [{
            "role": "user",
            "content": [
                { "type": "text", "text": prompt.data },
                { "type": "text", "text": prompt.task },
            ],
        }],
    });
    if let Some(schema) = &prompt.schema {
        body["output_config"] = json!({ "format": { "type": "json_schema", "schema": schema } });
    }
    if fallback {
        headers.insert(
            HeaderName::from_static("anthropic-beta"),
            HeaderValue::from_static(FALLBACK_FEATURE),
        );
        body["fallbacks"] = json!("default");
    }
    Ok((headers, body))
}

/// The text of a finished reply. Why it stopped comes first: a refusal or a cut answer can
/// still hold some text.
fn text_of(reply: &Value, is_json: bool) -> Result<String, AiError> {
    match reply["stop_reason"].as_str() {
        Some("refusal") => return Err(AiError::Refused),
        Some("max_tokens") => return Err(AiError::CutOff),
        Some("model_context_window_exceeded") => return Err(AiError::TooLong),
        Some("end_turn" | "stop_sequence") => {}
        _ => return Err(AiError::BadReply),
    }
    let texts: Vec<&str> = reply["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|block| block["type"] == "text")
        .filter_map(|block| block["text"].as_str())
        .collect();
    let text = if is_json {
        texts.last().copied().unwrap_or_default().to_owned()
    } else {
        texts.concat()
    };
    if text.trim().is_empty() {
        return Err(AiError::BadReply);
    }
    Ok(text)
}
