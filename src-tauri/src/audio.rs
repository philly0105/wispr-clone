use anyhow::Result;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use parking_lot::Mutex;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

pub struct AudioRecorder {
    stop_flag: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<Vec<f32>>>,
}

impl AudioRecorder {
    pub fn new() -> Self {
        Self {
            stop_flag: Arc::new(AtomicBool::new(false)),
            handle: None,
        }
    }

    pub fn start(&mut self) -> Result<()> {
        if self.handle.is_some() {
            return Err(anyhow::anyhow!("Already recording"));
        }

        let stop = Arc::new(AtomicBool::new(false));
        self.stop_flag = Arc::clone(&stop);

        let handle = std::thread::spawn(move || {
            let host = cpal::default_host();
            let device = host
                .default_input_device()
                .expect("No input device found");

            let supported = device
                .default_input_config()
                .expect("No default input config");

            let native_channels = supported.channels() as usize;
            let native_rate = supported.sample_rate().0 as usize;

            let config = cpal::StreamConfig {
                channels: native_channels as u16,
                sample_rate: supported.sample_rate(),
                buffer_size: cpal::BufferSize::Default,
            };

            // Collect raw native samples (stereo, native rate)
            let raw: Arc<Mutex<Vec<f32>>> = Arc::new(Mutex::new(Vec::new()));
            let writer = Arc::clone(&raw);

            let stream = device
                .build_input_stream(
                    &config,
                    move |data: &[f32], _| {
                        writer.lock().extend_from_slice(data);
                    },
                    |err| eprintln!("Audio stream error: {err}"),
                    None,
                )
                .expect("Failed to build input stream");

            stream.play().expect("Failed to play stream");

            while !stop.load(Ordering::Relaxed) {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }

            // stream dropped here — recording stops
            drop(stream);

            let captured = raw.lock().clone();

            // Downmix to mono by averaging channels
            let mono: Vec<f32> = captured
                .chunks(native_channels)
                .map(|frame| frame.iter().sum::<f32>() / native_channels as f32)
                .collect();

            if mono.is_empty() {
                return mono;
            }

            // Resample to 16 kHz using linear interpolation
            const TARGET_RATE: usize = 16000;
            if native_rate == TARGET_RATE {
                return mono;
            }

            let ratio = native_rate as f64 / TARGET_RATE as f64;
            let out_len = (mono.len() as f64 / ratio) as usize;
            let mut resampled = Vec::with_capacity(out_len);
            for i in 0..out_len {
                let src = i as f64 * ratio;
                let lo = src.floor() as usize;
                let hi = (lo + 1).min(mono.len() - 1);
                let frac = src - src.floor();
                resampled.push(mono[lo] * (1.0 - frac) as f32 + mono[hi] * frac as f32);
            }
            resampled
        });

        self.handle = Some(handle);
        Ok(())
    }

    /// Signals the recording thread to stop and returns the captured samples
    /// as 16 kHz mono f32. Blocks until the thread exits.
    pub fn stop(&mut self) -> Vec<f32> {
        self.stop_flag.store(true, Ordering::Relaxed);
        self.handle
            .take()
            .and_then(|h| h.join().ok())
            .unwrap_or_default()
    }
}
