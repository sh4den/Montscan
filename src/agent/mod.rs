mod claude;
mod gemini;
mod naming;
mod ollama;
mod pdf;

use std::path::PathBuf;

use anyhow::bail;

use crate::config::{AiProvider, ClaudeConfig, Config, GeminiConfig, OllamaConfig};
use crate::egress::Egress;
use crate::ingress::{DocumentProcessor, Outcome};
use async_trait::async_trait;
use tokio::sync::Semaphore;

/// Which AI provider generates the filenames: Ollama (local), Google Gemini or
/// Anthropic Claude.
pub enum NamingProvider {
    Ollama(OllamaConfig),
    Gemini(GeminiConfig),
    Claude(ClaudeConfig),
}

impl NamingProvider {
    pub fn from_config(cfg: &Config) -> Self {
        match cfg.ai {
            AiProvider::Ollama => Self::Ollama(cfg.ollama.clone()),
            AiProvider::Gemini => Self::Gemini(cfg.gemini.clone()),
            AiProvider::Claude => Self::Claude(cfg.claude.clone()),
        }
    }

    /// Fails when the selected provider is missing its credentials.
    pub fn validate(&self) -> anyhow::Result<()> {
        match self {
            Self::Ollama(_) => Ok(()),
            Self::Gemini(g) => {
                if g.api_key.is_empty() {
                    bail!("Gemini provider selected but GEMINI_API_KEY is not set");
                }
                Ok(())
            }
            Self::Claude(c) => {
                if c.api_key.is_empty() {
                    bail!("Claude provider selected but ANTHROPIC_API_KEY is not set");
                }
                Ok(())
            }
        }
    }

    /// Longest side, in pixels, of the page image sent to the provider.
    pub fn image_max_size(&self) -> u32 {
        match self {
            Self::Ollama(c) => c.image_max_size,
            Self::Gemini(c) => c.image_max_size,
            Self::Claude(c) => c.image_max_size,
        }
    }

    pub async fn generate_filename(&self, http: &reqwest::Client, image_b64: &str) -> String {
        match self {
            Self::Ollama(cfg) => ollama::generate_filename(http, cfg, image_b64).await,
            Self::Gemini(cfg) => gemini::generate_filename(http, cfg, image_b64).await,
            Self::Claude(cfg) => claude::generate_filename(http, cfg, image_b64).await,
        }
    }
}

pub struct Agent {
    http: reqwest::Client,
    provider: NamingProvider,
    egress: Option<Egress>,
    /// Bounds how many documents are rendered and sent to the AI provider at
    /// once, so a batch of scans queues here instead of piling up on the
    /// provider and timing out.
    slots: Semaphore,
}

impl Agent {
    pub fn new(
        http: reqwest::Client,
        provider: NamingProvider,
        egress: Option<Egress>,
        max_concurrent: usize,
    ) -> Self {
        Self {
            http,
            provider,
            egress,
            slots: Semaphore::new(max_concurrent.max(1)),
        }
    }
}

#[async_trait]
impl DocumentProcessor for Agent {
    async fn process(&self, path: PathBuf) -> Outcome {
        let _slot = match self.slots.try_acquire() {
            Ok(slot) => slot,
            Err(_) => {
                tracing::info!("Queued document: {}", path.display());
                self.slots
                    .acquire()
                    .await
                    .expect("semaphore is never closed")
            }
        };
        tracing::info!("Processing document: {}", path.display());

        let image = match pdf::extract_first_page(&path, self.provider.image_max_size()).await {
            Ok(image) => image,
            Err(e) => {
                tracing::error!("Error extracting image from PDF: {e:#}");
                return Outcome::Failed;
            }
        };
        let filename = self.provider.generate_filename(&self.http, &image).await;

        let Some(egress) = &self.egress else {
            tracing::warn!(
                "No upload provider configured; leaving {} in place (suggested name: {filename})",
                path.display()
            );
            return Outcome::Kept;
        };

        match egress.deliver(&path, &filename).await {
            Ok(outcome) => {
                tracing::info!("Document processing completed successfully: {filename}");
                outcome
            }
            Err(e) => {
                tracing::error!("Failed to deliver via {}: {e:#}", egress.name());
                Outcome::Failed
            }
        }
    }
}
