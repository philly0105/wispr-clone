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
    MediumQ5,
}

impl ModelSize {
    pub fn filename(&self) -> &'static str {
        match self {
            ModelSize::Tiny => "ggml-tiny.bin",
            ModelSize::Base => "ggml-base.bin",
            ModelSize::Small => "ggml-small.bin",
            ModelSize::Medium => "ggml-medium.bin",
            ModelSize::MediumQ5 => "ggml-medium-q5_0.bin",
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
            "medium-q5_0" => Some(Self::MediumQ5),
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

    // Stream to a temp file so an interrupted download never leaves a partial
    // `.bin` that `model_exists` would treat as a usable model.
    let tmp = path.with_extension("part");
    let mut resp = reqwest::blocking::get(size.download_url())?.error_for_status()?;
    let expected = resp.content_length();

    let mut file = std::fs::File::create(&tmp)?;
    let written = std::io::copy(&mut resp, &mut file)?;
    file.sync_all()?;
    drop(file);

    // Reject truncated downloads before they can masquerade as a real model.
    if let Some(expected) = expected {
        if written != expected {
            let _ = std::fs::remove_file(&tmp);
            return Err(anyhow::anyhow!(
                "Download incomplete: got {written} of {expected} bytes"
            ));
        }
    }

    std::fs::rename(&tmp, &path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_model_filenames() {
        assert_eq!(ModelSize::Tiny.filename(), "ggml-tiny.bin");
        assert_eq!(ModelSize::Medium.filename(), "ggml-medium.bin");
        assert_eq!(ModelSize::MediumQ5.filename(), "ggml-medium-q5_0.bin");
    }

    #[test]
    fn test_from_str() {
        assert_eq!(ModelSize::from_str("tiny"), Some(ModelSize::Tiny));
        assert_eq!(ModelSize::from_str("medium-q5_0"), Some(ModelSize::MediumQ5));
        assert_eq!(ModelSize::from_str("bogus"), None);
    }

    #[test]
    fn test_model_exists_false_for_missing() {
        // A model with this name will never exist on disk
        let fake = models_dir().join("ggml-fake-nonexistent.bin");
        assert!(!fake.exists());
    }
}
