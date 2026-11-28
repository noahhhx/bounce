use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use bounce_client_core::clock;
use bounce_client_core::player::{Clock, Frames, OpenError, Output, Sink, SinkError};
use bounce_common::audio::AudioFormat;
use bounce_common::ids::StreamId;
use bounce_common::protocol::OutputDevice;
use bounce_common::time::SinceBoot;
use esp_idf_svc::hal::delay::BLOCK;
use esp_idf_svc::hal::i2s::{I2sDriver, I2sTx};

pub struct I2sOutput {
    driver: Arc<Mutex<I2sDriver<'static, I2sTx>>>,
    format: AudioFormat,
}

pub const DEVICE: &str = "i2s";

pub struct I2sSink {
    driver: Arc<Mutex<I2sDriver<'static, I2sTx>>>,
    rate: u32,
    channels: usize,
    ends_at: SinceBoot,
}

static SILENCE: [u8; 4_096] = [0; 4_096];

impl I2sOutput {
    pub fn new(driver: I2sDriver<'static, I2sTx>, format: AudioFormat) -> Self {
        Self {
            driver: Arc::new(Mutex::new(driver)),
            format,
        }
    }
}

impl Output for I2sOutput {
    type Sink = I2sSink;

    fn devices(&self) -> Vec<OutputDevice> {
        vec![OutputDevice {
            id: DEVICE.into(),
            description: format!(
                "MAX98357A on I2S0, {} Hz {}-channel",
                self.format.sample_rate, self.format.channels
            ),
        }]
    }

    fn open(&self, device: &str, _: StreamId, format: AudioFormat) -> Result<I2sSink, OpenError> {
        if device != DEVICE {
            return Err(OpenError(format!("no device {device}")));
        }
        if format != self.format {
            return Err(OpenError(format!(
                "I2S plays {:?}, not {format:?}",
                self.format
            )));
        }
        lock(&self.driver)
            .tx_enable()
            .map_err(|error| OpenError(format!("I2S: {error}")))?;
        Ok(I2sSink {
            driver: Arc::clone(&self.driver),
            rate: format.sample_rate,
            channels: usize::from(format.channels),
            ends_at: clock::now(),
        })
    }
}

impl Sink for I2sSink {
    fn clock(&mut self, now: SinceBoot) -> Result<Clock, SinkError> {
        Ok(Clock::Device {
            queued: self.ends_at.0.saturating_sub(now.0),
        })
    }

    fn write(&mut self, frames: Frames<'_>) -> Result<(), SinkError> {
        match frames {
            Frames::Audio { pcm, .. } => {
                let bytes: Vec<u8> = pcm.iter().flat_map(|s| s.to_le_bytes()).collect();
                self.write_all(&bytes)?;
                self.advance(pcm.len() / self.channels);
            }
            Frames::Silence { frames } => {
                let frames = usize::try_from(frames).expect("fits in memory");
                let frame_len = 2 * self.channels;
                let mut left = frames * frame_len;
                while left > 0 {
                    let n = left.min(SILENCE.len() / frame_len * frame_len);
                    self.write_all(&SILENCE[..n])?;
                    left -= n;
                }
                self.advance(frames);
            }
        }
        Ok(())
    }
}

impl I2sSink {
    fn write_all(&self, bytes: &[u8]) -> Result<(), SinkError> {
        lock(&self.driver)
            .write_all(bytes, BLOCK)
            .map_err(|error| SinkError::Lost(format!("I2S: {error}")))
    }

    fn advance(&mut self, frames: usize) {
        let played = Duration::from_nanos(frames as u64 * 1_000_000_000 / u64::from(self.rate));
        let from = self.ends_at.max(clock::now());
        self.ends_at = SinceBoot(from.0 + played);
    }
}

impl Drop for I2sSink {
    fn drop(&mut self) {
        let _ = lock(&self.driver).tx_disable();
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
