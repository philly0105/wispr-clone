use anyhow::{Context, Result, anyhow};
use std::path::Path;
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

/// Loads a Whisper model into a context. This is the expensive step (reads the
/// whole model file), so callers should cache the returned context and reuse it
/// across transcriptions rather than reloading per utterance.
pub fn load_context(model_path: &Path) -> Result<WhisperContext> {
    WhisperContext::new_with_params(model_path, WhisperContextParameters::default())
        .context("Failed to load Whisper model")
}

/// Transcribes `samples` using an already-loaded context. `language` is a
/// Whisper language code (e.g. "en"); "auto" enables automatic detection.
pub fn transcribe_with(ctx: &WhisperContext, samples: &[f32], language: &str) -> Result<String> {
    let mut state = ctx.create_state().context("Failed to create state")?;

    let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
    if language != "auto" {
        params.set_language(Some(language));
    }
    params.set_print_progress(false);
    params.set_print_realtime(false);
    params.set_print_timestamps(false);

    state.full(params, samples).context("Inference failed")?;

    let count = state.full_n_segments();
    let mut text = String::new();
    for i in 0..count {
        let segment = state
            .get_segment(i)
            .ok_or_else(|| anyhow!("Failed to get segment {i}"))?;
        text.push_str(segment.to_str().context("Failed to decode segment text")?);
    }

    Ok(strip_non_speech(&text))
}

/// Removes Whisper's non-speech annotations (e.g. `[BLANK_AUDIO]`, `(silence)`,
/// `[Music]`) which it emits for silent or unclear audio. Anything wrapped in
/// `[...]` or `(...)` is dropped; if nothing is left, the result is empty so the
/// caller can treat the utterance as "nothing was said".
fn strip_non_speech(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut depth = 0u32;
    for c in text.chars() {
        match c {
            '[' | '(' => depth += 1,
            ']' | ')' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::strip_non_speech;

    #[test]
    fn drops_blank_audio_marker() {
        assert_eq!(strip_non_speech("[BLANK_AUDIO]"), "");
        assert_eq!(strip_non_speech(" (silence) "), "");
        assert_eq!(strip_non_speech("[Music]"), "");
    }

    #[test]
    fn keeps_real_speech() {
        assert_eq!(strip_non_speech("hello world"), "hello world");
        assert_eq!(strip_non_speech("[BLANK_AUDIO] hello"), "hello");
    }
}
