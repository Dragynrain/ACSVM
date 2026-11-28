// SPDX-License-Identifier: GPL-3.0-or-later

//! Play Music's cues (client 6): the engine's `Event::Music` choices,
//! played one at a time through `cpal` on the desktop and in the browser.

pub mod cues;
pub mod music;
pub mod synth;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SizedSample};
use cues::Player;
use std::sync::{Arc, Mutex};

/// The sound output and its controls. The device opens at the first cue
/// after an input (a browser plays nothing before one).
pub struct Audio {
    /// Sound on (the Sound checkbox).
    pub on: bool,
    /// 0..=1 (the volume slider).
    pub volume: f32,
    /// An input has been seen.
    unlocked: bool,
    /// The device could not be opened: don't try again.
    failed: bool,
    out: Option<Out>,
}

/// An open output: its stream, the player it pulls from and its rate.
struct Out {
    /// Held: dropping it stops the sound. Only the browser resumes it.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    stream: cpal::Stream,
    player: Arc<Mutex<Player>>,
    rate: u32,
}

impl Default for Audio {
    fn default() -> Self {
        Audio {
            on: true,
            volume: 0.7,
            unlocked: false,
            failed: false,
            out: None,
        }
    }
}

impl Audio {
    /// The player saw an input: from now on a cue may open the device.
    /// In the browser the first input also opens and resumes the output
    /// then, as iOS Safari lets sound start only from an input (best
    /// effort: an egui frame runs just after the input event, not inside
    /// it, and this is untested on an iOS device).
    pub fn unlock(&mut self) {
        #[cfg(target_arch = "wasm32")]
        if !self.unlocked && self.on {
            self.unlocked = true;
            self.open();
            self.resume();
        }
        self.unlocked = true;
    }

    /// Plays cue `n`, replacing what plays (client 6).
    pub fn play(&mut self, n: u8) {
        if !self.on || !self.unlocked || !(1..=cues::CUES).contains(&n) {
            return;
        }
        self.open();
        self.resume();
        if let Some(out) = &self.out {
            // Rendered (or found in the cache) before the player is locked,
            // so the output never waits on a render.
            let samples = samples(n, cues::render_rate(out.rate));
            let mut p = out.player.lock().unwrap();
            p.volume = self.volume;
            p.start(n, samples);
        }
    }

    /// Applies the controls: the volume at once, and muting stops what
    /// plays.
    pub fn apply_controls(&mut self) {
        if let Some(out) = &self.out {
            let mut p = out.player.lock().unwrap();
            p.volume = self.volume;
            if !self.on {
                p.stop();
            }
        }
    }

    /// In the browser, resumes a suspended audio context (iOS suspends it
    /// until an input); elsewhere nothing.
    fn resume(&self) {
        #[cfg(target_arch = "wasm32")]
        if let Some(out) = &self.out {
            if let Err(e) = out.stream.play() {
                log::warn!("sound: {e}");
            }
        }
    }

    fn open(&mut self) {
        // A stream that broke (a device unplugged) is dropped, so this
        // cue opens the default output again.
        if BROKEN.swap(false, std::sync::atomic::Ordering::Relaxed) {
            self.out = None;
        }
        if self.out.is_some() || self.failed {
            return;
        }
        match open_output() {
            Ok(out) => self.out = Some(out),
            Err(e) => {
                log::warn!("no sound: {e}");
                self.failed = true;
            }
        }
    }
}

/// Set by a stream's error callback when the stream is gone: the next cue
/// reopens the output.
static BROKEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether a stream error means the stream no longer plays (cpal's
/// `ErrorKind`): an underrun, a followed route change or a denied realtime
/// priority leave it working, so it is kept.
fn stream_lost(kind: cpal::ErrorKind) -> bool {
    matches!(
        kind,
        cpal::ErrorKind::DeviceNotAvailable
            | cpal::ErrorKind::StreamInvalidated
            | cpal::ErrorKind::BackendError
    )
}

/// Cue `n` rendered at `rate`, rendered on first use and kept for the
/// session (every document's output shares it).
fn samples(n: u8, rate: u32) -> Arc<Vec<f32>> {
    /// (render rate, cue, samples).
    type Cached = (u32, u8, Arc<Vec<f32>>);
    static CACHE: Mutex<Vec<Cached>> = Mutex::new(Vec::new());
    if let Some((_, _, s)) = CACHE
        .lock()
        .unwrap()
        .iter()
        .find(|(r, c, _)| *r == rate && *c == n)
    {
        return s.clone();
    }
    let s = Arc::new(synth::cue(n, rate));
    CACHE.lock().unwrap().push((rate, n, s.clone()));
    s
}

/// The default output device, playing a fresh player's samples.
fn open_output() -> Result<Out, String> {
    let device = cpal::default_host()
        .default_output_device()
        .ok_or("no output device")?;
    let config = device.default_output_config().map_err(|e| e.to_string())?;
    let rate = config.sample_rate();
    let player = Arc::new(Mutex::new(Player::new(rate)));
    let stream = match config.sample_format() {
        cpal::SampleFormat::F32 => build::<f32>(&device, config.into(), player.clone()),
        cpal::SampleFormat::I16 => build::<i16>(&device, config.into(), player.clone()),
        cpal::SampleFormat::U16 => build::<u16>(&device, config.into(), player.clone()),
        cpal::SampleFormat::I8 => build::<i8>(&device, config.into(), player.clone()),
        cpal::SampleFormat::U8 => build::<u8>(&device, config.into(), player.clone()),
        cpal::SampleFormat::I32 => build::<i32>(&device, config.into(), player.clone()),
        cpal::SampleFormat::U32 => build::<u32>(&device, config.into(), player.clone()),
        cpal::SampleFormat::F64 => build::<f64>(&device, config.into(), player.clone()),
        other => return Err(format!("sample format {other} not supported")),
    }?;
    stream.play().map_err(|e| e.to_string())?;
    Ok(Out { stream, player, rate })
}

fn build<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    player: Arc<Mutex<Player>>,
) -> Result<cpal::Stream, String> {
    let channels = config.channels as usize;
    device
        .build_output_stream(
            config,
            move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
                let mut p = player.lock().unwrap();
                for frame in data.chunks_mut(channels) {
                    let v = T::from_sample(p.next_sample());
                    frame.iter_mut().for_each(|s| *s = v);
                }
            },
            |e: cpal::Error| {
                log::warn!("sound: {e}");
                if stream_lost(e.kind()) {
                    BROKEN.store(true, std::sync::atomic::Ordering::Relaxed);
                }
            },
            None,
        )
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_lost_stream_reopens_the_output() {
        use cpal::ErrorKind as K;
        for k in [K::DeviceNotAvailable, K::StreamInvalidated, K::BackendError] {
            assert!(stream_lost(k), "{k:?}");
        }
        for k in [
            K::Xrun,
            K::DeviceChanged,
            K::RealtimeDenied,
            K::DeviceBusy,
            K::Other,
        ] {
            assert!(!stream_lost(k), "{k:?}");
        }
    }

    #[test]
    fn a_cue_renders_once_per_rate_and_matches_the_synth() {
        let a = samples(3, 22_050);
        let b = samples(3, 22_050);
        assert!(Arc::ptr_eq(&a, &b));
        assert_eq!(*a, synth::cue(3, 22_050));
        assert!(!Arc::ptr_eq(&a, &samples(3, 11_025)));
    }

    /// Opens this machine's output and plays theme 13 for two seconds:
    /// `cargo test -p acs-viewer -- --ignored plays_a_cue`.
    #[test]
    #[ignore = "needs a sound device"]
    fn plays_a_cue_on_the_default_output() {
        let mut a = Audio::default();
        a.unlock();
        a.play(13);
        assert!(a.out.is_some(), "the output opened");
        std::thread::sleep(std::time::Duration::from_secs(2));
    }

    /// Writes every cue as `cue-NN.wav` (16-bit, 22,050 Hz) into
    /// `ACSVM_CUES_DIR`, to listen to them.
    #[test]
    #[ignore = "writes files"]
    fn write_cues_as_wav() {
        let Ok(dir) = std::env::var("ACSVM_CUES_DIR") else {
            return;
        };
        const RATE: u32 = 22_050;
        for (i, c) in synth::bank(RATE).iter().enumerate() {
            let data: Vec<u8> = c
                .iter()
                .flat_map(|v| ((v.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes())
                .collect();
            let mut w = Vec::new();
            w.extend_from_slice(b"RIFF");
            w.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
            w.extend_from_slice(b"WAVEfmt ");
            w.extend_from_slice(&16u32.to_le_bytes());
            w.extend_from_slice(&1u16.to_le_bytes());
            w.extend_from_slice(&1u16.to_le_bytes());
            w.extend_from_slice(&RATE.to_le_bytes());
            w.extend_from_slice(&(RATE * 2).to_le_bytes());
            w.extend_from_slice(&2u16.to_le_bytes());
            w.extend_from_slice(&16u16.to_le_bytes());
            w.extend_from_slice(b"data");
            w.extend_from_slice(&(data.len() as u32).to_le_bytes());
            w.extend_from_slice(&data);
            std::fs::write(format!("{dir}/cue-{:02}.wav", i + 1), w).unwrap();
        }
    }
}
