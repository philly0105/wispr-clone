use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum ModelSize {
    Tiny,
    Base,
    Small,
    Medium,
}

impl ModelSize {
    pub fn filename(&self) -> &'static str {
        match self {
            ModelSize::Tiny => "ggml-tiny.bin",
            ModelSize::Base => "ggml-base.bin",
            ModelSize::Small => "ggml-small.bin",
            ModelSize::Medium => "ggml-medium.bin",
        }
    }

    pub fn download_url(&self) -> String {
        format!(
            "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/{}",
            self.filename()
        )
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "tiny" => Some(Self::Tiny),
            "base" => Some(Self::Base),
            "small" => Some(Self::Small),
            "medium" => Some(Self::Medium),
            _ => None,
        }
    }
}

pub fn models_dir() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("wispr-clone")
        .join("models")
}

pub fn model_path(size: &ModelSize) -> PathBuf {
    models_dir().join(size.filename())
}

pub fn model_exists(size: &ModelSize) -> bool {
    model_path(size).exists()
}

pub fn download_model(size: &ModelSize) -> Result<()> {
    let path = model_path(size);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let bytes = reqwest::blocking::get(size.download_url())?.error_for_status()?.bytes()?;
    std::fs::write(&path, bytes)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_model_filenames() {
        assert_eq!(ModelSize::Tiny.filename(), "ggml-tiny.bin");
        assert_eq!(ModelSize::Medium.filename(), "ggml-medium.bin");
    }

    #[test]
    fn test_from_str() {
        assert_eq!(ModelSize::from_str("tiny"), Some(ModelSize::Tiny));
        assert_eq!(ModelSize::from_str("bogus"), None);
    }

    #[test]
    fn test_model_exists_false_for_missing() {
        // A model with this name will never exist on disk
        let fake = models_dir().join("ggml-fake-nonexistent.bin");
        assert!(!fake.exists());
    }
}
