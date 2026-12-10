const PROMPT_TEMPLATE: &str = "Based on this scanned document image, generate a concise, descriptive filename (without extension).
The filename should:
- Be 3-6 words maximum
- In {language}
- Use underscores instead of spaces
- Be descriptive of the document's content
- Use uppercase letters
- Not include special characters except underscores and hyphens
- Include relevant name if mentioned in the document
- Include relevant date if mentioned in the document at the end of the filename (format: yyyy-mm-dd)

Example: INVOICE_AMAZON_JOHN_2023-11-15

Respond with ONLY the filename, nothing else.";

/// The naming prompt, with `{language}` replaced by the configured language.
pub fn user_prompt(language: &str) -> String {
    PROMPT_TEMPLATE.replace("{language}", language)
}

/// Cleans up a model-provided filename so it can be used as a file name.
pub fn sanitize_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let cleaned = cleaned.strip_suffix(".pdf").unwrap_or(&cleaned);
    let cleaned = cleaned.strip_suffix(".PDF").unwrap_or(cleaned);
    cleaned.to_string()
}

/// Name used when no AI provider could produce a filename.
pub fn fallback_filename() -> String {
    format!("scan_{}.pdf", chrono::Local::now().format("%Y%m%d_%H%M%S"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_prompt_replaces_the_language() {
        let prompt = user_prompt("french");
        assert!(prompt.contains("- In french"));
        assert!(!prompt.contains("{language}"));
    }

    #[test]
    fn sanitizes_model_output() {
        assert_eq!(
            sanitize_filename("INVOICE_ACME_2024-01-02"),
            "INVOICE_ACME_2024-01-02"
        );
        assert_eq!(
            sanitize_filename("A/B\\C:D*E?F\"G<H>I|J"),
            "A_B_C_D_E_F_G_H_I_J"
        );
        assert_eq!(sanitize_filename("REPORT.pdf"), "REPORT");
        assert_eq!(sanitize_filename("REPORT.PDF"), "REPORT");
        assert_eq!(sanitize_filename("TWO\nLINES"), "TWO_LINES");
    }

    #[test]
    fn fallback_looks_like_a_scan_name() {
        let name = fallback_filename();
        assert!(name.starts_with("scan_") && name.ends_with(".pdf"));
        assert_eq!(name.len(), "scan_YYYYMMDD_HHMMSS.pdf".len());
    }
}
