//! The `OpenAI` chat protocol, which Ollama, LM Studio, and most hosted services speak.

use crate::AiError;
use crate::http::{Answer, Connection};
use crate::prompt::{Prompt, SYSTEM};
use reqwest::header::{AUTHORIZATION, HeaderMap};
use serde_json::{Value, json};
use url::Url;

/// Enough for a full set of edits, and within what common models allow.
const MAX_TOKENS: u32 = 8_000;
/// Text has about 4 characters to a token, or fewer. Far fewer tokens mean that text was cut.
const MOST_CHARACTERS_PER_TOKEN: usize = 6;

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
    if is_local
        && read
            .is_some_and(|count| count > 0 && count * MOST_CHARACTERS_PER_TOKEN < prompt.length())
    {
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
    Ok(without_thinking(&text).to_owned())
}

/// Some local models write their thinking before the answer.
fn without_thinking(text: &str) -> &str {
    match text.trim_start().strip_prefix("<think>") {
        Some(rest) => rest.split_once("</think>").map_or("", |(_, answer)| answer),
        None => text,
    }
}
