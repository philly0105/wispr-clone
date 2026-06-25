use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct Replacement {
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Config {
    pub model: String,
    pub ai_cleanup: bool,
    pub ollama_url: String,
    #[serde(default)]
    pub input_device: Option<String>,
    #[serde(default = "default_language")]
    pub language: String,
    #[serde(default = "default_ollama_model")]
    pub ollama_model: String,
    #[serde(default)]
    pub replacements: Vec<Replacement>,
    #[serde(default)]
    pub toggle_shortcut: bool,
    #[serde(default = "default_shortcut")]
    pub shortcut: String,
    #[serde(default)]
    pub launch_at_login: bool,
}

/// Applies the user's spoken-phrase replacements to `text`. Matching is
/// case-insensitive (ASCII) and only on whole-word boundaries, so "addr" inside
/// "address" is never touched. Rules with an empty `from` are skipped.
pub fn apply_replacements(text: &str, rules: &[Replacement]) -> String {
    let mut out = text.to_string();
    for r in rules {
        if r.from.trim().is_empty() {
            continue;
        }
        out = replace_word_ci(&out, &r.from, &r.to);
    }
    out
}

fn replace_word_ci(haystack: &str, needle: &str, replacement: &str) -> String {
    let h_low = haystack.to_ascii_lowercase();
    let n_low = needle.to_ascii_lowercase();
    let bytes = h_low.as_bytes();
    let mut result = String::with_capacity(haystack.len());
    let mut last = 0;
    for (abs, m) in h_low.match_indices(&n_low) {
        if abs < last {
            continue; // inside a previous replacement
        }
        let end = abs + m.len();
        let before_ok = abs == 0 || !bytes[abs - 1].is_ascii_alphanumeric();
        let after_ok = end == bytes.len() || !bytes[end].is_ascii_alphanumeric();
        if before_ok && after_ok {
            result.push_str(&haystack[last..abs]);
            result.push_str(replacement);
            last = end;
        }
    }
    result.push_str(&haystack[last..]);
    result
}

fn default_language() -> String {
    "en".to_string()
}

fn default_ollama_model() -> String {
    "llama3.2".to_string()
}

fn default_shortcut() -> String {
    "ctrl+shift+space".to_string()
}

impl Default for Config {
    fn default() -> Self {
        Self {
            model: "base".to_string(),
            ai_cleanup: false,
            ollama_url: "http://localhost:11434".to_string(),
            input_device: None,
            language: default_language(),
            ollama_model: default_ollama_model(),
            replacements: Vec::new(),
            toggle_shortcut: false,
            shortcut: default_shortcut(),
            launch_at_login: false,
        }
    }
}

pub fn config_path() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("wispr-clone")
        .join("config.json")
}

pub fn load() -> Result<Config> {
    let path = config_path();
    if !path.exists() {
        return Ok(Config::default());
    }
    let data = std::fs::read_to_string(&path)?;
    Ok(serde_json::from_str(&data)?)
}

pub fn save(config: &Config) -> Result<()> {
    let path = config_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, serde_json::to_string_pretty(config)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_config_round_trip() {
        let config = Config {
            model: "small".to_string(),
            ai_cleanup: true,
            ollama_url: "http://localhost:11434".to_string(),
            input_device: None,
            language: "en".to_string(),
            ollama_model: "llama3.2".to_string(),
            replacements: vec![Replacement {
                from: "my email".to_string(),
                to: "me@example.com".to_string(),
            }],
            toggle_shortcut: false,
            shortcut: "ctrl+shift+space".to_string(),
            launch_at_login: false,
        };
        let json = serde_json::to_string(&config).unwrap();
        let restored: Config = serde_json::from_str(&json).unwrap();
        assert_eq!(config, restored);
    }

    #[test]
    fn test_replacements_default_empty_on_old_config() {
        let json = r#"{"model":"base","ai_cleanup":false,"ollama_url":"http://localhost:11434"}"#;
        let config: Config = serde_json::from_str(json).unwrap();
        assert!(config.replacements.is_empty());
    }

    #[test]
    fn test_apply_replacements_case_insensitive_whole_word() {
        let rules = vec![Replacement {
            from: "my email".to_string(),
            to: "me@example.com".to_string(),
        }];
        assert_eq!(
            apply_replacements("Send it to My Email please", &rules),
            "Send it to me@example.com please"
        );
    }

    #[test]
    fn test_apply_replacements_skips_partial_words() {
        let rules = vec![Replacement {
            from: "addr".to_string(),
            to: "X".to_string(),
        }];
        assert_eq!(apply_replacements("the address", &rules), "the address");
    }

    #[test]
    fn test_apply_replacements_skips_empty_from() {
        let rules = vec![Replacement {
            from: "  ".to_string(),
            to: "X".to_string(),
        }];
        assert_eq!(apply_replacements("hello", &rules), "hello");
    }

    #[test]
    fn test_default_config() {
        let config = Config::default();
        assert_eq!(config.model, "base");
        assert!(!config.ai_cleanup);
    }

    #[test]
    fn test_input_device_defaults_to_none_on_old_config() {
        let json = r#"{"model":"base","ai_cleanup":false,"ollama_url":"http://localhost:11434"}"#;
        let config: Config = serde_json::from_str(json).unwrap();
        assert_eq!(config.input_device, None);
        // New fields fall back to their defaults, not empty strings.
        assert_eq!(config.language, "en");
        assert_eq!(config.ollama_model, "llama3.2");
    }

    #[test]
    fn test_input_device_round_trip() {
        let config = Config {
            input_device: Some("My USB Mic".to_string()),
            ..Config::default()
        };
        let json = serde_json::to_string(&config).unwrap();
        let restored: Config = serde_json::from_str(&json).unwrap();
        assert_eq!(restored.input_device, Some("My USB Mic".to_string()));
    }
}
