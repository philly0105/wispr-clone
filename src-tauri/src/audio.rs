use anyhow::Result;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::SampleFormat;
use parking_lot::Mutex;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

pub struct AudioRecorder {
    stop_flag: Arc<AtomicBool>,
    used_fallback: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<Result<Vec<f32>>>>,
}

impl AudioRecorder {
    pub fn new() -> Self {
        Self {
            stop_flag: Arc::new(AtomicBool::new(false)),
            used_fallback: Arc::new(AtomicBool::new(false)),
            handle: None,
        }
    }

    pub fn start(&mut self, device_name: Option<String>) -> Result<()> {
        if self.handle.is_some() {
            return Err(anyhow::anyhow!("Already recording"));
        }

        let stop = Arc::new(AtomicBool::new(false));
        self.stop_flag = Arc::clone(&stop);
        self.used_fallback.store(false, Ordering::Relaxed);
        let used_fallback = Arc::clone(&self.used_fallback);

        let handle = std::thread::spawn(move || -> Result<Vec<f32>> {
            let host = cpal::default_host();

            let device = match device_name {
                Some(name) => {
                    let found = host
                        .input_devices()?
                        .find(|d| d.name().map(|n| n == name).unwrap_or(false));
                    match found {
                        Some(d) => d,
                        None => {
                            used_fallback.store(true, Ordering::Relaxed);
                            host.default_input_device().ok_or_else(|| {
                                anyhow::anyhow!("No microphone found. Check Windows Settings > Privacy & Security > Microphone.")
                            })?
                        }
                    }
                }
                None => host.default_input_device().ok_or_else(|| {
                    anyhow::anyhow!("No microphone found. Check Windows Settings > Privacy & Security > Microphone.")
                })?,
            };

            let supported = device.default_input_config()?;
            let native_channels = supported.channels() as usize;
            let native_rate = supported.sample_rate().0 as usize;
            let sample_format = supported.sample_format();

            let config = cpal::StreamConfig {
                channels: native_channels as u16,
                sample_rate: supported.sample_rate(),
                buffer_size: cpal::BufferSize::Default,
            };

            let raw: Arc<Mutex<Vec<f32>>> = Arc::new(Mutex::new(Vec::new()));

            macro_rules! build_stream {
                ($t:ty, $convert:expr) => {{
                    let writer = Arc::clone(&raw);
                    device.build_input_stream(
                        &config,
                        move |data: &[$t], _| {
                            writer.lock().extend(data.iter().map($convert));
                        },
                        |err| eprintln!("Audio stream error: {err}"),
                        None,
                    )?
                }};
            }

            let stream = match sample_format {
                SampleFormat::F32 => build_stream!(f32, |&s| s),
                SampleFormat::I16 => build_stream!(i16, |&s| s as f32 / 32768.0),
                SampleFormat::I32 => build_stream!(i32, |&s| s as f32 / 2_147_483_648.0),
                fmt => return Err(anyhow::anyhow!("Unsupported sample format: {fmt:?}")),
            };

            stream.play()?;

            // Cap recording length so a stuck hotkey can't grow the buffer without bound.
            const MAX_RECORDING: std::time::Duration = std::time::Duration::from_secs(300);
            let started = std::time::Instant::now();
            while !stop.load(Ordering::Relaxed) {
                if started.elapsed() >= MAX_RECORDING {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }

            drop(stream);

            let captured = raw.lock().clone();

            let mono: Vec<f32> = captured
                .chunks(native_channels)
                .map(|frame| frame.iter().sum::<f32>() / native_channels as f32)
                .collect();

            if mono.is_empty() {
                return Ok(mono);
            }

            const TARGET_RATE: usize = 16000;
            if native_rate == TARGET_RATE {
                return Ok(mono);
            }

            let ratio = native_rate as f64 / TARGET_RATE as f64;

            // Anti-alias: low-pass with a box filter sized to the decimation ratio
            // before interpolating down, so frequencies above the 16 kHz Nyquist
            // don't fold back as noise and hurt transcription accuracy.
            let window = ratio.round() as usize;
            let filtered = if window > 1 {
                let mut out = Vec::with_capacity(mono.len());
                let half = window / 2;
                for i in 0..mono.len() {
                    let lo = i.saturating_sub(half);
                    let hi = (i + half + 1).min(mono.len());
                    let sum: f32 = mono[lo..hi].iter().sum();
                    out.push(sum / (hi - lo) as f32);
                }
                out
            } else {
                mono
            };

            let out_len = (filtered.len() as f64 / ratio) as usize;
            let mut resampled = Vec::with_capacity(out_len);
            for i in 0..out_len {
                let src = i as f64 * ratio;
                let lo = src.floor() as usize;
                let hi = (lo + 1).min(filtered.len() - 1);
                let frac = src - src.floor();
                resampled.push(filtered[lo] * (1.0 - frac) as f32 + filtered[hi] * frac as f32);
            }
            Ok(resampled)
        });

        self.handle = Some(handle);
        Ok(())
    }

    /// Stops recording. Returns `(samples, fell_back)` where `fell_back` is true
    /// if the requested device was unavailable and the system default was used.
    pub fn stop(&mut self) -> Result<(Vec<f32>, bool)> {
        self.stop_flag.store(true, Ordering::Relaxed);
        let samples = self
            .handle
            .take()
            .ok_or_else(|| anyhow::anyhow!("Not recording"))?
            .join()
            .map_err(|_| anyhow::anyhow!("Recording thread panicked"))??;
        // Read after join() — happens-before guarantees thread's writes are visible
        let fell_back = self.used_fallback.load(Ordering::Relaxed);
        Ok((samples, fell_back))
    }
}
