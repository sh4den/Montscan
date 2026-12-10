use anyhow::{Context, bail};
use serde::{Deserialize, Serialize};

use crate::agent::naming;
use crate::config::GeminiConfig;

const API_HOST: &str = "https://generativelanguage.googleapis.com/v1beta";

#[derive(Serialize)]
struct GeminiRequest {
    contents: [GeminiContent; 1],
}

#[derive(Serialize)]
struct GeminiContent {
    role: String,
    parts: [GeminiPart; 2],
}

#[derive(Serialize)]
struct GeminiPart {
    #[serde(skip_serializing_if = "Option::is_none")]
    text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    inline_data: Option<InlineData>,
}

#[derive(Serialize)]
struct InlineData {
    mime_type: String,
    data: String,
}

#[derive(Deserialize)]
struct GeminiResponse {
    #[serde(default)]
    candidates: Vec<GeminiCandidate>,
}

#[derive(Deserialize)]
struct GeminiCandidate {
    #[serde(default)]
    content: Option<GeminiResponseContent>,
}

#[derive(Deserialize)]
struct GeminiResponseContent {
    #[serde(default)]
    parts: Vec<GeminiResponsePart>,
}

#[derive(Deserialize)]
struct GeminiResponsePart {
    #[serde(default)]
    text: String,
}

pub async fn generate_filename(
    http: &reqwest::Client,
    cfg: &GeminiConfig,
    image_b64: &str,
) -> String {
    tracing::info!("Generating filename with Gemini...");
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

async fn request(
    http: &reqwest::Client,
    cfg: &GeminiConfig,
    image_b64: &str,
) -> anyhow::Result<String> {
    if cfg.api_key.is_empty() {
        bail!("GEMINI_API_KEY is not set");
    }
    let url = format!("{API_HOST}/models/{}:generateContent", cfg.model);
    let body = GeminiRequest {
        contents: [GeminiContent {
            role: "user".to_string(),
            parts: [
                GeminiPart {
                    text: Some(naming::user_prompt(&cfg.language)),
                    inline_data: None,
                },
                GeminiPart {
                    text: None,
                    inline_data: Some(InlineData {
                        mime_type: "image/jpeg".to_string(),
                        data: image_b64.to_string(),
                    }),
                },
            ],
        }],
    };
    let response = http
        .post(&url)
        .header("x-goog-api-key", &cfg.api_key)
        .timeout(cfg.timeout)
        .json(&body)
        .send()
        .await
        .map_err(|e| {
            if e.is_timeout() {
                anyhow::anyhow!(
                    "Gemini did not answer within {}s; raise GEMINI_TIMEOUT or use a faster model",
                    cfg.timeout.as_secs()
                )
            } else {
                anyhow::Error::new(e).context("Error calling Gemini")
            }
        })?;

    let status = response.status();
    if !status.is_success() {
        let text = response.text().await.unwrap_or_default();
        bail!("Gemini returned status {}: {text}", status.as_u16());
    }
    let parsed: GeminiResponse = response
        .json()
        .await
        .context("Error decoding Gemini response")?;
    let text = response_text(&parsed);
    let name = naming::sanitize_filename(text.trim());
    if name.is_empty() {
        bail!("Gemini returned an empty filename");
    }
    Ok(name)
}

/// Concatenates the text of every part of every candidate, in order.
fn response_text(parsed: &GeminiResponse) -> String {
    let mut text = String::new();
    for candidate in &parsed.candidates {
        if let Some(content) = &candidate.content {
            for part in &content.parts {
                text.push_str(&part.text);
            }
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_request() -> GeminiRequest {
        GeminiRequest {
            contents: [GeminiContent {
                role: "user".to_string(),
                parts: [
                    GeminiPart {
                        text: Some("hi".into()),
                        inline_data: None,
                    },
                    GeminiPart {
                        text: None,
                        inline_data: Some(InlineData {
                            mime_type: "image/jpeg".into(),
                            data: "aGk=".into(),
                        }),
                    },
                ],
            }],
        }
    }

    #[test]
    fn serializes_request_with_text_and_image() {
        let value = serde_json::to_value(sample_request()).unwrap();
        assert_eq!(
            value,
            serde_json::json!({
                "contents": [{
                    "role": "user",
                    "parts": [
                        {"text": "hi"},
                        {"inline_data": {"mime_type": "image/jpeg", "data": "aGk="}}
                    ]
                }]
            })
        );
    }

    #[test]
    fn parses_response_text() {
        let raw = r#"{
            "candidates": [{
                "content": {
                    "parts": [{"text": "INVOICE_AMAZON_JOHN_2023-11-15"}]
                }
            }]
        }"#;
        let parsed: GeminiResponse = serde_json::from_str(raw).unwrap();
        assert_eq!(response_text(&parsed), "INVOICE_AMAZON_JOHN_2023-11-15");
    }

    #[test]
    fn concatenates_every_part_text() {
        let raw = r#"{
            "candidates": [{
                "content": {
                    "parts": [{"text": "INVOICE"}, {"text": "_ACME"}]
                }
            }]
        }"#;
        let parsed: GeminiResponse = serde_json::from_str(raw).unwrap();
        assert_eq!(response_text(&parsed), "INVOICE_ACME");
    }

    #[test]
    fn empty_response_yields_no_text() {
        let raw = r#"{"candidates": []}"#;
        let parsed: GeminiResponse = serde_json::from_str(raw).unwrap();
        assert_eq!(response_text(&parsed), "");
    }
}
