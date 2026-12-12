use std::time::Duration;

use crate::env;

/// Which AI provider generates the filenames: Ollama (local), Google Gemini or
/// Anthropic Claude.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiProvider {
    Ollama,
    Gemini,
    Claude,
}

pub struct Config {
    pub max_concurrent_documents: usize,
    pub ai: AiProvider,
    pub ollama: OllamaConfig,
    pub gemini: GeminiConfig,
    pub claude: ClaudeConfig,
    pub webdav: WebDavConfig,
    pub samba: SambaConfig,
    pub ftp: crate::ingress::ftp::Config,
    pub sftp: crate::ingress::sftp::Config,
    pub scp: crate::ingress::scp::Config,
    pub smb: crate::ingress::smb::Config,
    pub folder: crate::ingress::folder::Config,
}

#[derive(Clone)]
pub struct OllamaConfig {
    pub host: String,
    pub model: String,
    pub num_ctx: u32,
    pub timeout: Duration,
    pub language: String,
    pub keep_alive: KeepAlive,
    pub think: Option<bool>,
    pub image_max_size: u32,
}

#[derive(Clone)]
pub struct GeminiConfig {
    pub api_key: String,
    pub model: String,
    pub timeout: Duration,
    pub language: String,
    pub image_max_size: u32,
}

#[derive(Clone)]
pub struct ClaudeConfig {
    pub api_key: String,
    pub model: String,
    pub timeout: Duration,
    pub language: String,
    pub image_max_size: u32,
}

pub struct WebDavConfig {
    pub enabled: bool,
    pub url: String,
    pub username: String,
    pub password: String,
    pub path: String,
    pub insecure: bool,
}

pub struct SambaConfig {
    pub enabled: bool,
    pub host: String,
    pub port: u16,
    pub share: String,
    pub username: String,
    pub password: String,
    pub path: String,
}

/// How long Ollama keeps the model loaded after a request. A bare number is
/// seconds (negative keeps it loaded forever); anything else is passed through
/// as a duration string such as `30m`.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(untagged)]
pub enum KeepAlive {
    Seconds(i64),
    Duration(String),
}

impl KeepAlive {
    fn parse(value: &str) -> Self {
        value
            .parse()
            .map_or_else(|_| Self::Duration(value.to_string()), Self::Seconds)
    }
}

/// `true`/`false` force thinking on or off; anything else (e.g. `auto`) leaves
/// it to the model's default.
fn parse_think(value: &str) -> Option<bool> {
    match value {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

/// `AI_PROVIDER` explicitly picks the provider. Otherwise the first provider
/// with an API key wins (Gemini, then Claude), and Ollama is used when there
/// is none. Unknown values are reported and treated as unset.
fn select_provider(
    explicit: Option<&str>,
    has_gemini_key: bool,
    has_claude_key: bool,
) -> AiProvider {
    let explicit = explicit.map(|v| v.trim().to_ascii_lowercase());
    match explicit.as_deref() {
        Some("gemini") => return AiProvider::Gemini,
        Some("claude") => return AiProvider::Claude,
        Some("ollama") => return AiProvider::Ollama,
        Some(other) => tracing::warn!(
            "Unknown AI_PROVIDER \"{other}\" (expected ollama, gemini or claude); \
             picking a provider from the configured API keys"
        ),
        None => {}
    }
    if has_gemini_key {
        AiProvider::Gemini
    } else if has_claude_key {
        AiProvider::Claude
    } else {
        AiProvider::Ollama
    }
}

/// Longest side, in pixels, of the page image sent to a provider.
fn parse_image_max_size(env_key: &str) -> u32 {
    env::parse(env_key, 1536u32).clamp(256, 8192)
}

impl Config {
    pub fn load() -> Self {
        let explicit = env::get("AI_PROVIDER");
        let has_gemini_key = env::get("GEMINI_API_KEY").is_some();
        let has_claude_key = env::get("ANTHROPIC_API_KEY").is_some();
        let ai = select_provider(explicit.as_deref(), has_gemini_key, has_claude_key);
        if explicit.is_none() && has_gemini_key && has_claude_key {
            tracing::warn!(
                "Both GEMINI_API_KEY and ANTHROPIC_API_KEY are set; using Gemini. \
                 Set AI_PROVIDER to choose explicitly."
            );
        }
        Self {
            max_concurrent_documents: env::parse("MAX_CONCURRENT_DOCUMENTS", 1usize).max(1),
            ai,
            ollama: OllamaConfig {
                host: env::string("OLLAMA_HOST", "http://localhost:11434"),
                model: env::string("OLLAMA_MODEL", "qwen3-vl:8b"),
                num_ctx: env::parse("OLLAMA_NUM_CTX", 8192),
                timeout: Duration::from_secs(env::parse("OLLAMA_TIMEOUT", 120)),
                language: env::string("LANGUAGE", "english"),
                keep_alive: KeepAlive::parse(&env::string("OLLAMA_KEEP_ALIVE", "30m")),
                think: parse_think(&env::string("OLLAMA_THINK", "false")),
                image_max_size: parse_image_max_size("OLLAMA_IMAGE_MAX_SIZE"),
            },
            gemini: GeminiConfig {
                api_key: env::string("GEMINI_API_KEY", ""),
                model: env::string("GEMINI_MODEL", "gemini-3.5-flash-lite"),
                timeout: Duration::from_secs(env::parse("GEMINI_TIMEOUT", 120)),
                language: env::string("LANGUAGE", "english"),
                image_max_size: parse_image_max_size("GEMINI_IMAGE_MAX_SIZE"),
            },
            claude: ClaudeConfig {
                api_key: env::string("ANTHROPIC_API_KEY", ""),
                model: env::string("CLAUDE_MODEL", "claude-haiku-5-5"),
                timeout: Duration::from_secs(env::parse("CLAUDE_TIMEOUT", 120)),
                language: env::string("LANGUAGE", "english"),
                image_max_size: parse_image_max_size("CLAUDE_IMAGE_MAX_SIZE"),
            },
            webdav: WebDavConfig {
                enabled: env::flag("WEBDAV_ENABLED", false),
                url: env::string("WEBDAV_URL", ""),
                username: env::string("WEBDAV_USERNAME", ""),
                password: env::string("WEBDAV_PASSWORD", ""),
                path: env::string("WEBDAV_UPLOAD_PATH", "/Documents/Scanned"),
                insecure: env::flag("WEBDAV_INSECURE", false),
            },
            samba: SambaConfig {
                enabled: env::flag("SAMBA_ENABLED", false),
                host: env::string("SAMBA_HOST", "localhost"),
                port: env::parse("SAMBA_PORT", 445),
                share: env::string("SAMBA_SHARE", "scans"),
                username: env::string("SAMBA_USERNAME", ""),
                password: env::string("SAMBA_PASSWORD", ""),
                path: env::string("SAMBA_PATH", "scans"),
            },
            ftp: crate::ingress::ftp::Config::from_env(),
            sftp: crate::ingress::sftp::Config::from_env(),
            scp: crate::ingress::scp::Config::from_env(),
            smb: crate::ingress::smb::Config::from_env(),
            folder: crate::ingress::folder::Config::from_env(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_keep_alive() {
        assert_eq!(KeepAlive::parse("30m"), KeepAlive::Duration("30m".into()));
        assert_eq!(KeepAlive::parse("-1"), KeepAlive::Seconds(-1));
        assert_eq!(
            serde_json::to_value(KeepAlive::Seconds(-1)).unwrap(),
            serde_json::json!(-1)
        );
        assert_eq!(
            serde_json::to_value(KeepAlive::Duration("30m".into())).unwrap(),
            serde_json::json!("30m")
        );
    }

    #[test]
    fn parses_think() {
        assert_eq!(parse_think("false"), Some(false));
        assert_eq!(parse_think("true"), Some(true));
        assert_eq!(parse_think("auto"), None);
    }

    #[test]
    fn selects_provider() {
        use AiProvider::{Claude, Gemini, Ollama};
        assert_eq!(select_provider(None, false, false), Ollama);
        assert_eq!(select_provider(None, true, false), Gemini);
        assert_eq!(select_provider(None, false, true), Claude);
        assert_eq!(select_provider(None, true, true), Gemini);
        assert_eq!(select_provider(Some("claude"), false, false), Claude);
        assert_eq!(select_provider(Some("claude"), true, false), Claude);
        assert_eq!(select_provider(Some("gemini"), false, true), Gemini);
        assert_eq!(select_provider(Some("ollama"), true, true), Ollama);
        assert_eq!(select_provider(Some("Claude"), true, false), Claude);
        assert_eq!(select_provider(Some(" GEMINI "), false, true), Gemini);
        assert_eq!(select_provider(Some("bogus"), false, true), Claude);
        assert_eq!(select_provider(Some("bogus"), false, false), Ollama);
    }

    #[test]
    fn image_max_size_defaults_when_unset() {
        assert_eq!(parse_image_max_size("MONTSCAN_TEST_UNSET_VAR"), 1536);
    }
}
