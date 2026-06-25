/// Energy-based leading/trailing silence trim for 16 kHz mono PCM.
/// Removes dead air before Whisper without pulling in a VAD dependency.

const SAMPLE_RATE: usize = 16_000;
const FRAME_MS: usize = 20;
const FRAME_SAMPLES: usize = SAMPLE_RATE * FRAME_MS / 1000;
const PAD_START_MS: usize = 120;
const PAD_END_MS: usize = 200;
const MIN_OUTPUT_MS: usize = 80;

fn frame_rms(frame: &[f32]) -> f32 {
    if frame.is_empty() {
        return 0.0;
    }
    let mean_sq: f32 = frame.iter().map(|s| s * s).sum::<f32>() / frame.len() as f32;
    mean_sq.sqrt()
}

/// Trims leading and trailing silence from `samples` (16 kHz mono).
/// Returns an empty vec when the clip is effectively silent.
pub fn trim_leading_trailing_silence(samples: &[f32]) -> Vec<f32> {
    if samples.len() < FRAME_SAMPLES {
        return samples.to_vec();
    }

    let rms: Vec<f32> = samples
        .chunks(FRAME_SAMPLES)
        .map(frame_rms)
        .collect();

    let peak = rms.iter().copied().fold(0.0f32, f32::max);
    if peak < 0.001 {
        return Vec::new();
    }

    // Adaptive threshold: quiet frames are well below the loudest speech frame.
    let threshold = (peak * 0.06).max(0.003);

    let first = match rms.iter().position(|&r| r >= threshold) {
        Some(i) => i,
        None => return Vec::new(),
    };
    let last = match rms.iter().rposition(|&r| r >= threshold) {
        Some(i) => i,
        None => return Vec::new(),
    };

    let pad_start = (PAD_START_MS * SAMPLE_RATE / 1000).min(first * FRAME_SAMPLES);
    let start = first * FRAME_SAMPLES - pad_start;

    let speech_end = ((last + 1) * FRAME_SAMPLES).min(samples.len());
    let pad_end = PAD_END_MS * SAMPLE_RATE / 1000;
    let end = (speech_end + pad_end).min(samples.len());

    let min_len = MIN_OUTPUT_MS * SAMPLE_RATE / 1000;
    if end <= start || end - start < min_len {
        return samples.to_vec();
    }

    samples[start..end].to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(freq_hz: f32, secs: f32, amp: f32) -> Vec<f32> {
        let len = (secs * SAMPLE_RATE as f32) as usize;
        (0..len)
            .map(|i| {
                let t = i as f32 / SAMPLE_RATE as f32;
                amp * (2.0 * std::f32::consts::PI * freq_hz * t).sin()
            })
            .collect()
    }

    fn silence(secs: f32) -> Vec<f32> {
        vec![0.0; (secs * SAMPLE_RATE as f32) as usize]
    }

    #[test]
    fn trims_leading_and_trailing_silence() {
        let mut samples = silence(1.0);
        samples.extend(sine(220.0, 0.5, 0.2));
        samples.extend(silence(1.0));

        let trimmed = trim_leading_trailing_silence(&samples);
        assert!(trimmed.len() < samples.len());
        assert!(trimmed.len() > SAMPLE_RATE / 4);
    }

    #[test]
    fn returns_empty_for_silent_clip() {
        assert!(trim_leading_trailing_silence(&silence(2.0)).is_empty());
    }

    #[test]
    fn keeps_short_utterance_intact() {
        let short = sine(220.0, 0.05, 0.2);
        assert_eq!(trim_leading_trailing_silence(&short), short);
    }
}