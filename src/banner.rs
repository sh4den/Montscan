use crate::ingress::Ingress;
use colored::Colorize;

use crate::config::{AiProvider, Config, KeepAlive};

pub struct IngressEntry {
    pub icon: &'static str,
    pub enabled: bool,
    pub flag: &'static str,
    pub ingress: Box<dyn Ingress>,
}

fn section(icon: &str, title: &str, lines: &[(&str, String)]) {
    println!("{}", format!("{icon} {title}:").green());
    for (i, (key, value)) in lines.iter().enumerate() {
        let branch = if i + 1 == lines.len() {
            "└─"
        } else {
            "├─"
        };
        println!("   {branch} {key}: {}", value.cyan());
    }
    println!();
}

fn disabled(title: &str, reason: &str) {
    println!("{}", format!("⚠️  {title}:").yellow());
    println!("   └─ {}", reason.yellow());
    println!();
}

pub fn print(cfg: &Config, ingresses: &[IngressEntry]) {
    for entry in ingresses {
        let name = entry.ingress.name();
        if entry.enabled {
            section(entry.icon, name, &entry.ingress.summary());
        } else {
            disabled(name, &format!("Disabled ({}=false)", entry.flag));
        }
    }

    if cfg.webdav.enabled {
        section("☁️ ", "WebDAV Provider", &[("URL", cfg.webdav.url.clone())]);
    } else {
        disabled("WebDAV Provider", "Not configured (WEBDAV_ENABLED=false)");
    }

    if cfg.samba.enabled {
        let s = &cfg.samba;
        section(
            "🗂️ ",
            "Samba Provider",
            &[
                ("Host", s.host.clone()),
                ("Port", s.port.to_string()),
                ("Share", s.share.clone()),
                ("Username", s.username.clone()),
                ("Path", s.path.clone()),
            ],
        );
    } else {
        disabled("Samba Provider", "Not configured (SAMBA_ENABLED=false)");
    }

    let image_max_size = match cfg.ai {
        AiProvider::Ollama => cfg.ollama.image_max_size,
        AiProvider::Gemini => cfg.gemini.image_max_size,
        AiProvider::Claude => cfg.claude.image_max_size,
    };

    match cfg.ai {
        AiProvider::Ollama => section(
            "🤖",
            "AI Processing (Ollama)",
            &[
                ("Host", cfg.ollama.host.clone()),
                ("Model", cfg.ollama.model.clone()),
                ("Timeout", format!("{}s", cfg.ollama.timeout.as_secs())),
                (
                    "Keep alive",
                    match &cfg.ollama.keep_alive {
                        KeepAlive::Seconds(s) if *s < 0 => "forever".to_string(),
                        KeepAlive::Seconds(s) => format!("{s}s"),
                        KeepAlive::Duration(d) => d.clone(),
                    },
                ),
                (
                    "Thinking",
                    match cfg.ollama.think {
                        Some(true) => "on",
                        Some(false) => "off",
                        None => "model default",
                    }
                    .to_string(),
                ),
            ],
        ),
        AiProvider::Gemini => section(
            "🤖",
            "AI Processing (Gemini)",
            &[
                ("Model", cfg.gemini.model.clone()),
                ("Timeout", format!("{}s", cfg.gemini.timeout.as_secs())),
                (
                    "API key",
                    if cfg.gemini.api_key.is_empty() {
                        "missing".to_string()
                    } else {
                        "configured".to_string()
                    },
                ),
            ],
        ),
        AiProvider::Claude => section(
            "🤖",
            "AI Processing (Claude)",
            &[
                ("Model", cfg.claude.model.clone()),
                ("Timeout", format!("{}s", cfg.claude.timeout.as_secs())),
                (
                    "API key",
                    if cfg.claude.api_key.is_empty() {
                        "missing".to_string()
                    } else {
                        "configured".to_string()
                    },
                ),
            ],
        ),
    }

    section(
        "📄",
        "PDF Processing",
        &[
            ("Renderer", "hayro (built-in)".to_string()),
            ("Image size", format!("{}px max", image_max_size)),
            ("Concurrency", cfg.max_concurrent_documents.to_string()),
        ],
    );

    let rule = "──────────────────────────────────────────────────────────────────────".cyan();
    println!("{rule}");
    println!(
        "{}",
        "✅ All systems initialized - Ready to process documents!".green()
    );
    println!("{rule}");
    println!();
}
