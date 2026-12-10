use anyhow::{Context, bail};
use serde::{Deserialize, Serialize};

use crate::agent::naming;
use crate::config::ClaudeConfig;

const API_URL: &str = "https://api.anthropic.com/v1/messages";
const API_VERSION: &str = "2023-06-01";
/// A filename is a few words; this leaves room without paying for long output.
const MAX_TOKENS: u32 = 100;

#[derive(Serialize)]
struct MessagesRequest<'a> {
    model: &'a str,
    max_tokens: u32,
    messages: [Message<'a>; 1],
}

#[derive(Serialize)]
struct Message<'a> {
    role: &'a str,
    content: [Block<'a>; 2],
}

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum Block<'a> {
    Image { source: ImageSource<'a> },
    Text { text: String },
}

#[derive(Serialize)]
struct ImageSource<'a> {
    #[serde(rename = "type")]
    kind: &'a str,
    media_type: &'a str,
    data: &'a str,
}

#[derive(Deserialize)]
struct MessagesResponse {
    #[serde(default)]
    content: Vec<ResponseBlock>,
    #[serde(default)]
    stop_reason: Option<String>,
}

#[derive(Deserialize)]
struct ResponseBlock {
    #[serde(rename = "type", default)]
    kind: String,
    #[serde(default)]
    text: String,
}

pub async fn generate_filename(
    http: &reqwest::Client,
    cfg: &ClaudeConfig,
    image_b64: &str,
) -> String {
    tracing::info!("Generating filename with Claude...");
    match request(http, cfg, image_b64).await {
        Ok(name) => {
            let filename = format!("{name}.pdf");
            tracing::info!("Agent suggested filename: {filename}");
            filename
        }
        Err(e) => {
            tracing::warn!("{e:#}");
            naming::fallback_filename()
        }
    }
}

fn build_request<'a>(cfg: &'a ClaudeConfig, image_b64: &'a str) -> MessagesRequest<'a> {
    MessagesRequest {
        model: &cfg.model,
        max_tokens: MAX_TOKENS,
        messages: [Message {
            role: "user",
            // The image goes before the text, as Anthropic recommends.
            content: [
                Block::Image {
                    source: ImageSource {
                        kind: "base64",
                        media_type: "image/jpeg",
                        data: image_b64,
                    },
                },
                Block::Text {
                    text: naming::user_prompt(&cfg.language),
                },
            ],
        }],
    }
}

async fn request(
    http: &reqwest::Client,
    cfg: &ClaudeConfig,
    image_b64: &str,
) -> anyhow::Result<String> {
    if cfg.api_key.is_empty() {
        bail!("ANTHROPIC_API_KEY is not set");
    }
    let response = http
        .post(API_URL)
        .header("x-api-key", &cfg.api_key)
        .header("anthropic-version", API_VERSION)
        .timeout(cfg.timeout)
        .json(&build_request(cfg, image_b64))
        .send()
        .await
        .map_err(|e| {
            if e.is_timeout() {
                anyhow::anyhow!(
                    "Claude did not answer within {}s; raise CLAUDE_TIMEOUT or use a faster model",
                    cfg.timeout.as_secs()
                )
            } else {
                anyhow::Error::new(e).context("Error calling Claude")
            }
        })?;

    let status = response.status();
    if !status.is_success() {
        let text = response.text().await.unwrap_or_default();
        bail!("Claude returned status {}: {text}", status.as_u16());
    }
    let parsed: MessagesResponse = response
        .json()
        .await
        .context("Error decoding Claude response")?;
    let name = naming::sanitize_filename(response_text(&parsed).trim());
    if name.is_empty() {
        if parsed.stop_reason.as_deref() == Some("max_tokens") {
            bail!("Claude ran out of output tokens before answering with a filename");
        }
        bail!("Claude returned an empty filename");
    }
    Ok(name)
}

/// Concatenates the text of every `text` block, in order, ignoring other kinds.
fn response_text(parsed: &MessagesResponse) -> String {
    parsed
        .content
        .iter()
        .filter(|block| block.kind == "text")
        .map(|block| block.text.as_str())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn sample_config() -> ClaudeConfig {
        ClaudeConfig {
            api_key: "secret".into(),
            model: "claude-haiku-5-5".into(),
            timeout: Duration::from_secs(1),
            language: "english".into(),
            image_max_size: 1536,
        }
    }

    #[test]
    fn serializes_request_with_image_before_text() {
        let cfg = sample_config();
        let value = serde_json::to_value(build_request(&cfg, "aGk=")).unwrap();
        let content = &value["messages"][0]["content"];
        assert_eq!(value["model"], "claude-haiku-5-5");
        assert_eq!(value["max_tokens"], 100);
        assert_eq!(value["messages"][0]["role"], "user");
        assert_eq!(
            content[0],
            serde_json::json!({
                "type": "image",
                "source": {"type": "base64", "media_type": "image/jpeg", "data": "aGk="}
            })
        );
        assert_eq!(content[1]["type"], "text");
        assert!(
            content[1]["text"]
                .as_str()
                .unwrap()
                .contains("- In english")
        );
    }

    #[test]
    fn request_body_never_contains_the_api_key() {
        let cfg = sample_config();
        let body = serde_json::to_string(&build_request(&cfg, "aGk=")).unwrap();
        assert!(!body.contains("secret"));
    }

    #[test]
    fn parses_response_text() {
        let raw = r#"{
            "content": [{"type": "text", "text": "INVOICE_AMAZON_JOHN_2023-11-15"}],
            "stop_reason": "end_turn"
        }"#;
        let parsed: MessagesResponse = serde_json::from_str(raw).unwrap();
        assert_eq!(response_text(&parsed), "INVOICE_AMAZON_JOHN_2023-11-15");
    }

    #[test]
    fn concatenates_text_blocks_and_ignores_others() {
        let raw = r#"{"content": [
            {"type": "thinking", "thinking": "hmm"},
            {"type": "text", "text": "INVOICE"},
            {"type": "text", "text": "_ACME"}
        ]}"#;
        let parsed: MessagesResponse = serde_json::from_str(raw).unwrap();
        assert_eq!(response_text(&parsed), "INVOICE_ACME");
    }

    #[test]
    fn empty_response_yields_no_text() {
        let parsed: MessagesResponse = serde_json::from_str(r#"{"content": []}"#).unwrap();
        assert_eq!(response_text(&parsed), "");
        assert_eq!(parsed.stop_reason, None);
    }
}
