use anyhow::{Context, Result, anyhow};
use std::path::Path;
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

pub fn transcribe(model_path: &Path, samples: &[f32]) -> Result<String> {
    let ctx = WhisperContext::new_with_params(model_path, WhisperContextParameters::default())
        .context("Failed to load Whisper model")?;

    let mut state = ctx.create_state().context("Failed to create state")?;

    let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
    params.set_language(Some("en"));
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

    Ok(text.trim().to_string())
}
