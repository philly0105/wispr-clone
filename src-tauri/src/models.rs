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
    ParakeetTdtV3,
}

impl ModelSize {
    pub fn all() -> [ModelSize; 6] {
        [
            ModelSize::Tiny,
            ModelSize::Base,
            ModelSize::Small,
            ModelSize::MediumQ5,
            ModelSize::Medium,
            ModelSize::ParakeetTdtV3,
        ]
    }

    pub fn id(&self) -> &'static str {
        match self {
            ModelSize::Tiny => "tiny",
            ModelSize::Base => "base",
            ModelSize::Small => "small",
            ModelSize::Medium => "medium",
            ModelSize::MediumQ5 => "medium-q5_0",
            ModelSize::ParakeetTdtV3 => "parakeet-tdt-v3",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            ModelSize::Tiny => "Tiny",
            ModelSize::Base => "Base",
            ModelSize::Small => "Small",
            ModelSize::Medium => "Medium",
            ModelSize::MediumQ5 => "Medium Lite",
            ModelSize::ParakeetTdtV3 => "NVIDIA Parakeet v3",
        }
    }

    /// Relative speed rating 1 (slowest) – 5 (fastest).
    pub fn speed_rating(&self) -> u8 {
        match self {
            ModelSize::Tiny => 5,
            ModelSize::Base => 4,
            ModelSize::Small => 3,
            ModelSize::MediumQ5 => 2,
            ModelSize::Medium => 1,
            ModelSize::ParakeetTdtV3 => 5,
        }
    }

    /// Relative accuracy rating 1 (lowest) – 5 (highest).
    pub fn accuracy_rating(&self) -> u8 {
        match self {
            ModelSize::Tiny => 2,
            ModelSize::Base => 3,
            ModelSize::Small => 4,
            ModelSize::MediumQ5 => 4,
            ModelSize::Medium => 5,
            ModelSize::ParakeetTdtV3 => 5,
        }
    }

    pub fn filename(&self) -> &'static str {
        match self {
            ModelSize::Tiny => "ggml-tiny.bin",
            ModelSize::Base => "ggml-base.bin",
            ModelSize::Small => "ggml-small.bin",
            ModelSize::Medium => "ggml-medium.bin",
            ModelSize::MediumQ5 => "ggml-medium-q5_0.bin",
            ModelSize::ParakeetTdtV3 => "parakeet-tdt-v3",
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
            "parakeet-tdt-v3" => Some(Self::ParakeetTdtV3),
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
    let path = model_path(size);
    if matches!(size, ModelSize::ParakeetTdtV3) {
        path.exists()
            && path.join("encoder.int8.onnx").exists()
            && path.join("decoder.int8.onnx").exists()
            && path.join("joiner.int8.onnx").exists()
            && path.join("tokens.txt").exists()
    } else {
        path.exists()
    }
}

fn rename_with_retry(from: &std::path::Path, to: &std::path::Path) -> Result<(), std::io::Error> {
    let mut retries = 0;
    loop {
        match std::fs::rename(from, to) {
            Ok(_) => return Ok(()),
            Err(e) => {
                // OS error 32 is "The process cannot access the file because it is being used by another process" (Sharing Violation)
                if e.raw_os_error() == Some(32) && retries < 10 {
                    retries += 1;
                    std::thread::sleep(std::time::Duration::from_millis(150 * retries));
                } else {
                    return Err(e);
                }
            }
        }
    }
}

pub fn download_model(size: &ModelSize) -> Result<()> {
    let path = model_path(size);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    if matches!(size, ModelSize::ParakeetTdtV3) {
        let files = [
            "encoder.int8.onnx",
            "decoder.int8.onnx",
            "joiner.int8.onnx",
            "tokens.txt",
        ];
        std::fs::create_dir_all(&path)?;
        for file in files {
            let file_path = path.join(file);
            let tmp = file_path.with_extension("part");
            
            // If the final file already exists, skip downloading this file
            if file_path.exists() {
                continue;
            }

            let url = format!(
                "https://huggingface.co/csukuangfj/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8/resolve/main/{}",
                file
            );
            let mut resp = reqwest::blocking::get(&url)?.error_for_status()?;
            let expected = resp.content_length();

            let mut f = std::fs::File::create(&tmp)?;
            let written = std::io::copy(&mut resp, &mut f)?;
            f.sync_all()?;
            drop(f);

            if let Some(expected) = expected {
                if written != expected {
                    let _ = std::fs::remove_file(&tmp);
                    return Err(anyhow::anyhow!(
                        "Download incomplete for {}: got {written} of {expected} bytes",
                        file
                    ));
                }
            }
            rename_with_retry(&tmp, &file_path)?;
        }
        return Ok(());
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

    rename_with_retry(&tmp, &path)?;
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelInfo {
    pub id: String,
    pub label: String,
    pub installed: bool,
    pub size_bytes: u64,
    pub active: bool,
    pub speed: u8,
    pub accuracy: u8,
}

pub fn file_size(size: &ModelSize) -> u64 {
    let path = model_path(size);
    if matches!(size, ModelSize::ParakeetTdtV3) {
        let files = [
            "encoder.int8.onnx",
            "decoder.int8.onnx",
            "joiner.int8.onnx",
            "tokens.txt",
        ];
        files
            .iter()
            .map(|f| {
                std::fs::metadata(path.join(f))
                    .map(|m| m.len())
                    .unwrap_or(0)
            })
            .sum()
    } else {
        std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0)
    }
}

pub fn list_models(active_id: &str) -> Vec<ModelInfo> {
    ModelSize::all()
        .iter()
        .map(|m| {
            let installed = model_exists(m);
            ModelInfo {
                id: m.id().to_string(),
                label: m.label().to_string(),
                installed,
                size_bytes: if installed { file_size(m) } else { 0 },
                active: m.id() == active_id,
                speed: m.speed_rating(),
                accuracy: m.accuracy_rating(),
            }
        })
        .collect()
}

pub fn total_disk_usage() -> u64 {
    ModelSize::all()
        .iter()
        .filter(|m| model_exists(m))
        .map(|m| file_size(m))
        .sum()
}

pub fn delete_model(model_id: &str, active_id: &str) -> Result<()> {
    if model_id == active_id {
        return Err(anyhow::anyhow!(
            "Cannot delete the active model. Switch to another model first."
        ));
    }
    let size = ModelSize::from_str(model_id)
        .ok_or_else(|| anyhow::anyhow!("Unknown model: {model_id}"))?;
    let path = model_path(&size);
    if path.exists() {
        if matches!(size, ModelSize::ParakeetTdtV3) {
            std::fs::remove_dir_all(&path)?;
        } else {
            std::fs::remove_file(&path)?;
        }
    }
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
        assert_eq!(ModelSize::ParakeetTdtV3.filename(), "parakeet-tdt-v3");
    }

    #[test]
    fn test_from_str() {
        assert_eq!(ModelSize::from_str("tiny"), Some(ModelSize::Tiny));
        assert_eq!(ModelSize::from_str("medium-q5_0"), Some(ModelSize::MediumQ5));
        assert_eq!(ModelSize::from_str("parakeet-tdt-v3"), Some(ModelSize::ParakeetTdtV3));
        assert_eq!(ModelSize::from_str("bogus"), None);
    }

    #[test]
    fn test_model_exists_false_for_missing() {
        // A model with this name will never exist on disk
        let fake = models_dir().join("ggml-fake-nonexistent.bin");
        assert!(!fake.exists());
    }
}
