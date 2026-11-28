// SPDX-License-Identifier: GPL-3.0-or-later

//! Which cue does what, and the one-cue-at-a-time player that the output
//! pulls samples from (client 6). No device here, so it is testable.

use std::sync::Arc;

/// The Play Music choices (magic 3, action 11).
pub const CUES: u8 = 30;

/// Choices 13-30 are themes, 1-12 effects (magic 3.11).
#[cfg(test)]
pub fn is_theme(n: u8) -> bool {
    (13..=CUES).contains(&n)
}

/// Themes 14-17 loop until other music plays (magic 3.11).
pub fn loops(n: u8) -> bool {
    (14..=17).contains(&n)
}

/// One cue at a time: a new one replaces whatever plays (client 6).
pub struct Player {
    /// The cue playing, its samples and the next sample's place in them.
    now: Option<(u8, Arc<Vec<f32>>, f64)>,
    /// Samples of a cue per device sample: the cues are rendered at most
    /// at `RENDER_MAX` a second, so a faster device steps through them
    /// (1 when the rates match, which plays every sample as rendered).
    step: f64,
    /// 0..=1.
    pub volume: f32,
}

/// The fastest rate a cue is rendered at: a 192 or 384 kHz device would
/// otherwise cost seconds and hundreds of megabytes for no audible gain.
pub const RENDER_MAX: u32 = 48_000;

/// The rate cues are rendered at for a device playing `rate` a second.
pub fn render_rate(rate: u32) -> u32 {
    rate.clamp(1, RENDER_MAX)
}

impl Player {
    /// A player for a device at `rate` samples a second.
    pub fn new(rate: u32) -> Self {
        Player {
            now: None,
            step: render_rate(rate) as f64 / rate.max(1) as f64,
            volume: 1.0,
        }
    }

    /// Starts cue `n` with its samples (rendered at `render_rate`),
    /// replacing what plays; other numbers are ignored.
    pub fn start(&mut self, n: u8, samples: Arc<Vec<f32>>) {
        if (1..=CUES).contains(&n) {
            self.now = Some((n, samples, 0.0));
        }
    }

    pub fn stop(&mut self) {
        self.now = None;
    }

    /// The cue playing.
    #[cfg(test)]
    pub fn playing(&self) -> Option<u8> {
        self.now.as_ref().map(|(n, _, _)| *n)
    }

    /// The next sample: a looping theme starts over at its end, any other
    /// cue stops there. Between two rendered samples (a device faster
    /// than `RENDER_MAX`) it takes the line between them.
    pub fn next_sample(&mut self) -> f32 {
        let Some((n, buf, pos)) = self.now.as_mut() else {
            return 0.0;
        };
        let len = buf.len() as f64;
        let looping = loops(*n) && !buf.is_empty();
        if *pos >= len {
            if looping {
                *pos = (*pos - len).min(len - 1.0).max(0.0);
            } else {
                self.now = None;
                return 0.0;
            }
        }
        let i = *pos as usize;
        let frac = (*pos - i as f64) as f32;
        let v = if frac == 0.0 {
            buf[i]
        } else {
            let next = match buf.get(i + 1) {
                Some(&v) => v,
                None if looping => buf[0],
                None => 0.0,
            };
            buf[i] + (next - buf[i]) * frac
        };
        *pos += self.step;
        v * self.volume
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn player() -> Player {
        Player::new(44_100)
    }

    /// Cue n: n samples, each worth n.
    fn cue(n: u8) -> Arc<Vec<f32>> {
        Arc::new(vec![n as f32; n as usize])
    }

    fn take(p: &mut Player, k: usize) -> Vec<f32> {
        (0..k).map(|_| p.next_sample()).collect()
    }

    #[test]
    fn effects_and_themes_split_at_13_and_four_themes_loop() {
        assert!(!is_theme(12) && is_theme(13) && is_theme(30) && !is_theme(31));
        assert_eq!(
            (1..=CUES).filter(|&n| loops(n)).collect::<Vec<_>>(),
            [14, 15, 16, 17]
        );
    }

    #[test]
    fn a_cue_plays_once_and_a_looping_theme_starts_over() {
        let mut p = player();
        p.start(2, cue(2));
        assert_eq!(take(&mut p, 4), [2.0, 2.0, 0.0, 0.0]);
        assert_eq!(p.playing(), None);
        p.start(14, cue(14));
        assert_eq!(take(&mut p, 30).iter().filter(|&&v| v == 14.0).count(), 30);
        assert_eq!(p.playing(), Some(14));
    }

    #[test]
    fn a_new_cue_replaces_a_looping_theme_and_volume_scales() {
        let mut p = player();
        p.start(15, cue(15));
        take(&mut p, 20);
        p.volume = 0.5;
        p.start(1, cue(1));
        assert_eq!(take(&mut p, 2), [0.5, 0.0]);
        p.start(0, cue(0));
        p.start(31, cue(31));
        assert_eq!(p.playing(), None);
        p.start(16, cue(16));
        p.stop();
        assert_eq!(p.next_sample(), 0.0);
    }

    #[test]
    fn cues_render_at_most_at_48k_and_a_faster_device_steps_through_them() {
        assert_eq!(render_rate(44_100), 44_100);
        assert_eq!(render_rate(48_000), 48_000);
        assert_eq!(render_rate(384_000), 48_000);
        // At the device's own rate every sample plays as rendered.
        let mut p = Player::new(48_000);
        p.start(1, Arc::new(vec![0.1, 0.2, 0.3]));
        assert_eq!(take(&mut p, 4), [0.1, 0.2, 0.3, 0.0]);
        // At twice the rate each sample plays twice, the line between.
        let mut p = Player::new(96_000);
        p.start(1, Arc::new(vec![0.0, 1.0]));
        assert_eq!(take(&mut p, 5), [0.0, 0.5, 1.0, 0.5, 0.0]);
        assert_eq!(p.playing(), None);
        // A looping theme wraps without losing its place.
        let mut p = Player::new(96_000);
        p.start(14, Arc::new(vec![1.0, 1.0, 1.0]));
        assert!(take(&mut p, 100).iter().all(|&v| v == 1.0));
        assert_eq!(p.playing(), Some(14));
    }
}
