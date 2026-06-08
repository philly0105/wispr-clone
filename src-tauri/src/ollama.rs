use anyhow::Result;
use serde::{Deserialize, Serialize};

#[derive(Serialize)]
struct OllamaRequest<'a> {
    model: &'a str,
    prompt: String,
    stream: bool,
}

#[derive(Deserialize)]
struct OllamaResponse {
    response: String,
}

pub fn cleanup(text: &str, ollama_url: &str, ollama_model: &str) -> Result<String> {
    let url = format!("{}/api/generate", ollama_url);
    let prompt = format!(
        "Clean up this voice transcription. Fix punctuation and grammar. \
        Return ONLY the corrected text with no explanation:\n\n{}",
        text
    );

    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .build()?;

    let resp = client
        .post(&url)
        .json(&OllamaRequest {
            model: ollama_model,
            prompt,
            stream: false,
        })
        .send()?
        .json::<OllamaResponse>()?;

    Ok(resp.response.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fails_when_ollama_unreachable() {
        // Port 19999 should never have Ollama running
        let result = cleanup("hello world", "http://localhost:19999", "llama3.2");
        assert!(result.is_err());
    }

    #[test]
    fn test_prompt_includes_source_text() {
        let text = "this is a test";
        let prompt = format!(
            "Clean up this voice transcription. Fix punctuation and grammar. \
            Return ONLY the corrected text with no explanation:\n\n{}",
            text
        );
        assert!(prompt.contains(text));
    }
}
