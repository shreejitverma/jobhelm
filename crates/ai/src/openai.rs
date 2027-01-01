//! The `OpenAI` chat protocol, which Ollama, LM Studio, and most hosted services speak.

use crate::AiError;
use crate::http::{Answer, Connection};
use crate::prompt::{Prompt, SYSTEM};
use reqwest::header::{AUTHORIZATION, HeaderMap};
use serde_json::{Value, json};
use url::Url;

/// Enough for a full set of edits, and within what common models allow.
const MAX_TOKENS: u32 = 8_000;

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
    let mut headers = HeaderMap::new();
    if let Some(key) = connection.key_header("Bearer ")? {
        headers.insert(AUTHORIZATION, key);
    }
    let mut schema = prompt.schema.as_ref();
    loop {
        let body = request(url, model, prompt, schema);
        match connection.post(url, &headers, &body).await? {
            Answer::Accepted(reply) => return text_of(&reply, prompt, connection.is_local()),
            // Not every service or model takes a schema. The task also describes the form.
            Answer::Refused(refusal) if schema.is_some() && refusal.is_about_the_request() => {
                schema = None;
            }
            Answer::Refused(refusal) => return Err(refusal.error(model, connection.is_local())),
        }
    }
}

fn request(url: &Url, model: &str, prompt: &Prompt, schema: Option<&Value>) -> Value {
    let mut body = json!({
        "model": model,
        "stream": false,
        "messages": [
            { "role": "system", "content": SYSTEM },
            { "role": "user", "content": format!("{}\n\n{}", prompt.data, prompt.task) },
        ],
    });
    // OpenAI's newer models only take the new name, and many other services only the old one.
    let limit = if url.host_str() == Some("api.openai.com") {
        "max_completion_tokens"
    } else {
        "max_tokens"
    };
    body[limit] = json!(MAX_TOKENS);
    if let Some(schema) = schema {
        body["response_format"] = json!({
            "type": "json_schema",
            "json_schema": { "name": "cv_advice", "strict": true, "schema": schema },
        });
    }
    body
}

fn text_of(reply: &Value, prompt: &Prompt, is_local: bool) -> Result<String, AiError> {
    let choice = &reply["choices"][0];
    let message = &choice["message"];
    if message.is_null() {
        return Err(AiError::WrongAddress);
    }
    // Local servers cut a long request without an error, and the answer would be about a part.
    let read = reply["usage"]["prompt_tokens"]
        .as_u64()
        .and_then(|count| usize::try_from(count).ok());
    if is_local && read.is_some_and(|count| may_be_cut(count, prompt.least_tokens())) {
        return Err(AiError::PartlyRead);
    }
    if choice["finish_reason"] == "content_filter"
        || message["refusal"]
            .as_str()
            .is_some_and(|text| !text.is_empty())
    {
        return Err(AiError::Refused);
    }
    if choice["finish_reason"] == "length" {
        return Err(AiError::CutOff);
    }
    let text = match &message["content"] {
        Value::String(text) => text.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter_map(|part| part["text"].as_str())
            .collect(),
        _ => String::new(),
    };
    Ok(without_thinking(&text)?.to_owned())
}

/// True when a server says it read fewer tokens than the request can be, or exactly as many as
/// fit: a window is a multiple of 1,024 tokens, and a full one most likely cut something.
const fn may_be_cut(read: usize, least: usize) -> bool {
    let is_full = read >= 2_048 && read.is_multiple_of(1_024);
    read > 0 && (read * 10 < least * 9 || is_full)
}

/// Some local models write their thinking before the answer. With only the closing mark, nobody
/// can tell what is missing before it, and thinking could end up in a letter to an employer.
fn without_thinking(text: &str) -> Result<&str, AiError> {
    const END: &str = "</think>";
    let answer = match text.trim_start().strip_prefix("<think>") {
        Some(rest) => rest.split_once(END).map_or("", |(_, answer)| answer),
        None => text,
    };
    if answer.contains(END) {
        return Err(AiError::MaybeIncomplete);
    }
    Ok(answer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cut_request_shows_in_the_count() {
        // A request of 24,500 characters is at least 5,500 tokens, and a window holds 4,096.
        for (read, least) in [
            (4_096, 5_500),
            (2_050, 4_700),
            (4_000, 4_500),
            (4_096, 4_000),
            (1, 900),
        ] {
            assert!(may_be_cut(read, least), "{read} of {least}");
        }
        for (read, least) in [
            (0, 900),
            (900, 900),
            (880, 900),
            (5_500, 5_000),
            (1_024, 1_000),
            (4_095, 4_200),
        ] {
            assert!(!may_be_cut(read, least), "{read} of {least}");
        }
    }

    #[test]
    fn thinking_never_ends_up_in_the_answer() {
        assert_eq!(without_thinking("Dear Ana"), Ok("Dear Ana"));
        assert_eq!(
            without_thinking("<think>Hm</think>Dear Ana"),
            Ok("Dear Ana")
        );
        assert_eq!(without_thinking(" <think>never ends"), Ok(""));
        for text in [
            "Hm, a letter.</think>Dear Ana",
            "</think>Dear Ana",
            "<think>Hm</think>More</think>Dear Ana",
        ] {
            assert_eq!(
                without_thinking(text),
                Err(AiError::MaybeIncomplete),
                "{text}"
            );
        }
    }
}
