use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Config {
    pub model: String,
    pub ai_cleanup: bool,
    pub ollama_url: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            model: "base".to_string(),
            ai_cleanup: false,
            ollama_url: "http://localhost:11434".to_string(),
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
        };
        let json = serde_json::to_string(&config).unwrap();
        let restored: Config = serde_json::from_str(&json).unwrap();
        assert_eq!(config, restored);
    }

    #[test]
    fn test_default_config() {
        let config = Config::default();
        assert_eq!(config.model, "base");
        assert!(!config.ai_cleanup);
    }
}
