use std::path::Path;

use skillloom_ssot_engine::read_skill_metadata;

/// Fixed prompt framing overhead per skill entry (bullet, path label, delimiters).
const ENTRY_FRAMING_TOKENS: u64 = 12;

/// Estimate BPE token count for mixed ASCII/Latin and CJK/non-ASCII text.
///
/// Modern LLM tokenizers (Claude, GPT-4o/o-series, Gemini) average ~4 ASCII chars/token
/// and ~0.7 tokens per CJK / non-ASCII character.
pub fn estimate_text_tokens(text: &str) -> u64 {
    if text.is_empty() {
        return 0;
    }
    let mut ascii_chars: u64 = 0;
    let mut non_ascii_chars: u64 = 0;
    for ch in text.chars() {
        if ch.is_ascii() {
            ascii_chars += 1;
        } else {
            non_ascii_chars += 1;
        }
    }
    let ascii_tokens = (ascii_chars as f64) / 4.0;
    let cjk_tokens = (non_ascii_chars as f64) * 0.7;
    (ascii_tokens + cjk_tokens).ceil() as u64
}

/// Estimate `(startup_tokens, full_tokens)` for a skill directory containing `SKILL.md`.
pub fn estimate_skill_tokens(skill_dir: &Path, fallback_name: &str) -> (u64, u64) {
    let meta = read_skill_metadata(skill_dir);
    let name_text = meta.name.as_deref().unwrap_or(fallback_name);
    let desc_text = meta.description.as_deref().unwrap_or("");
    let startup_tokens =
        ENTRY_FRAMING_TOKENS + estimate_text_tokens(name_text) + estimate_text_tokens(desc_text);

    let full_tokens = std::fs::read_to_string(skill_dir.join("SKILL.md"))
        .map(|raw| estimate_text_tokens(&raw))
        .unwrap_or(startup_tokens);

    (startup_tokens, full_tokens)
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;

    #[test]
    fn estimates_english_chinese_and_mixed_tokens_sensibly() {
        assert_eq!(estimate_text_tokens(""), 0);
        // 40 ASCII chars -> ~10 tokens
        let en = "a".repeat(40);
        assert_eq!(estimate_text_tokens(&en), 10);
        // 20 CJK chars -> ~14 tokens
        let zh = "测试中文字符计算".repeat(2); // 16 chars -> ceil(11.2) = 12
        assert_eq!(estimate_text_tokens(&zh), 12);
    }

    #[test]
    fn estimate_skill_tokens_separates_startup_from_full_body() {
        let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
        let body = "# Huge body\n".repeat(100);
        std::fs::write(
            tmp.path().join("SKILL.md"),
            format!("---\nname: demo\ndescription: Short trigger description\n---\n{body}"),
        )
        .unwrap_or_else(|e| panic!("{e}"));

        let (startup, full) = estimate_skill_tokens(tmp.path(), "demo");
        assert!(startup >= ENTRY_FRAMING_TOKENS);
        assert!(startup < 40);
        assert!(full > startup * 5);
    }
}
