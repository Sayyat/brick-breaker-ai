//! Soft, warm, soothing 48kHz stereo ASMR synthesizer (Felt Wooden Marimba / Raindrop Plucks).
//!
//! Carefully voiced in the warm velvety `C4–G5` (`261–784 Hz`) register with cosine-squared
//! soft mallet attacks, low-pass filtered warm stereo reverb, zero harsh high-frequency
//! metallic overtones, and gentle rate-gating (`<= 22` notes/sec) so dense 300-ball
//! cascades sound like tranquil rain on warm rosewood keys instead of piercing chimes.

use std::f32::consts::{FRAC_PI_2, TAU};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

pub const SAMPLE_RATE: usize = 48_000;

/// Warm velvety C-Major Pentatonic (`C4..G5`) — capped at `784 Hz` so mobile speakers
/// NEVER sound shrill or fatiguing!
const WARM_MARIMBA_HZ: [f32; 9] = [
    261.63, // C4
    293.66, // D4
    329.63, // E4
    392.00, // G4
    440.00, // A4
    523.25, // C5
    587.33, // D5
    659.25, // E5
    783.99, // G5
];

/// Lush warm C-Major-9 felt-piano victory chord (`C3 → G5`).
const VICTORY_CHORD_HZ: [f32; 7] = [
    130.81, // C3 (warm bass foundation)
    261.63, // C4
    329.63, // E4
    392.00, // G4
    493.88, // B4
    587.33, // D5
    783.99, // G5
];

#[derive(Clone, Debug)]
pub enum AudioEvent {
    /// Soft wooden clockwork tick during AI angle sweep.
    ScanTick { time_sec: f64, pitch_norm: f32 },
    /// Plush two-note felt-marimba lock-on chime (`LOCKED: XX.XX°`).
    LockOn { time_sec: f64 },
    /// Subtle warm wooden finger-tap when balls launch.
    LaunchPop { time_sec: f64, pan: f32 },
    /// Silky wooden marimba raindrop on brick impact (gently ascends with clear progress).
    BrickPing {
        time_sec: f64,
        pan: f32,
        progress: f32,
        in_ceiling: bool,
        combo_step: usize,
    },
    /// Warm pillowy wooden bubble-pop + soft harmonic fifth when a brick clears.
    BrickBreak {
        time_sec: f64,
        pan: f32,
        progress: f32,
    },
    /// Soft low airy breath transition.
    Whoosh { time_sec: f64 },
    /// Warm felt-piano / harp Major-9th arpeggio on 100% Perfect Clear!
    VictoryArpeggio { time_sec: f64 },
}

pub fn render_asmr_wav(events: &[AudioEvent], duration_sec: f64, out_path: &Path) {
    let total_samples = ((duration_sec + 0.55) * SAMPLE_RATE as f64).ceil() as usize;
    let mut left = vec![0.0_f32; total_samples];
    let mut right = vec![0.0_f32; total_samples];

    // Gentle ASMR rate gates (~20–24 soft marimba taps/sec max — silky wooden rain, NEVER buzzing!)
    let mut last_ping_sample: isize = -10_000;
    let mut last_break_sample: isize = -10_000;
    let mut last_launch_sample: isize = -10_000;
    let mut ping_stagger: usize = 0;

    for ev in events {
        match *ev {
            AudioEvent::ScanTick {
                time_sec,
                pitch_norm,
            } => {
                let start = (time_sec * SAMPLE_RATE as f64) as usize;
                let freq = 340.0 + pitch_norm.clamp(0.0, 1.0) * 260.0;
                synth_soft_wood_tick(&mut left, &mut right, start, freq, 0.14);
            }
            AudioEvent::LockOn { time_sec } => {
                let start = (time_sec * SAMPLE_RATE as f64) as usize;
                // Warm felt C5 → G5 confirmation bloom
                synth_felt_marimba(&mut left, &mut right, start, 523.25, -0.15, 0.34, 0.22);
                synth_felt_marimba(
                    &mut left,
                    &mut right,
                    start + (0.090 * SAMPLE_RATE as f64) as usize,
                    783.99,
                    0.15,
                    0.38,
                    0.32,
                );
            }
            AudioEvent::LaunchPop { time_sec, pan } => {
                let start = (time_sec * SAMPLE_RATE as f64) as usize;
                if (start as isize) - last_launch_sample < 3_100 {
                    continue;
                }
                last_launch_sample = start as isize;
                synth_soft_wood_tap(&mut left, &mut right, start, pan, 0.085);
            }
            AudioEvent::BrickPing {
                time_sec,
                pan,
                progress,
                in_ceiling,
                combo_step,
            } => {
                let base_start = (time_sec * SAMPLE_RATE as f64) as usize;
                let jitter = (ping_stagger % 5) * 220;
                let start = base_start + jitter;
                ping_stagger = ping_stagger.wrapping_add(1);

                // ~22 notes/sec inside ceiling pocket, ~18/sec below — tranquil rhythmic rain!
                let min_gap: isize = if in_ceiling { 2_150 } else { 2_600 };
                if (start as isize) - last_ping_sample < min_gap {
                    continue;
                }
                last_ping_sample = start as isize;

                // Gentle ascending pentatonic motif as the fortress melts away.
                let base_idx = (progress.clamp(0.0, 1.0) * 4.2) as usize;
                let motif = [0, 1, 2, 3, 2, 4, 3, 1][combo_step % 8];
                let idx = (base_idx + motif).min(WARM_MARIMBA_HZ.len() - 1);
                let freq = WARM_MARIMBA_HZ[idx];
                let gain = if in_ceiling { 0.25 } else { 0.21 };
                let decay = if in_ceiling { 0.095 } else { 0.085 };
                synth_felt_marimba(&mut left, &mut right, start, freq, pan * 0.72, gain, decay);
            }
            AudioEvent::BrickBreak {
                time_sec,
                pan,
                progress,
            } => {
                let start = (time_sec * SAMPLE_RATE as f64) as usize;
                if (start as isize) - last_break_sample < 2_900 {
                    continue;
                }
                last_break_sample = start as isize;

                let idx =
                    (2 + (progress.clamp(0.0, 1.0) * 6.0) as usize).min(WARM_MARIMBA_HZ.len() - 1);
                let freq = WARM_MARIMBA_HZ[idx];
                synth_soft_bubble_pop(&mut left, &mut right, start, freq, pan * 0.75, 0.29);
            }
            AudioEvent::Whoosh { time_sec } => {
                let start = (time_sec * SAMPLE_RATE as f64) as usize;
                synth_soft_breath(&mut left, &mut right, start, 0.14);
            }
            AudioEvent::VictoryArpeggio { time_sec } => {
                let base = (time_sec * SAMPLE_RATE as f64) as usize;
                for (i, &freq) in VICTORY_CHORD_HZ.iter().enumerate() {
                    let offset = (i as f64 * 0.062 * SAMPLE_RATE as f64) as usize;
                    let pan = ((i as f32 / 6.0) * 2.0 - 1.0) * 0.45;
                    let gain = if i == 0 { 0.36 } else { 0.30 };
                    synth_felt_marimba(&mut left, &mut right, base + offset, freq, pan, gain, 0.68);
                }
            }
        }
    }

    // Apply warm, low-pass-damped stereo room ambiance (plush studio hall, zero metallic ringing).
    apply_plush_warm_reverb(&mut left, &mut right, 0.22);

    // Master silky warmth low-pass (~2.8 kHz gentle rolloff) eliminates ANY digital harshness!
    lowpass_in_place(&mut left, 2800.0);
    lowpass_in_place(&mut right, 2800.0);

    // Gentle analog soft-clipping + peak normalization to -1.5 dBFS (`0.84`).
    let mut peak = 0.001_f32;
    for i in 0..total_samples {
        left[i] = (left[i] * 1.05).tanh();
        right[i] = (right[i] * 1.05).tanh();
        peak = peak.max(left[i].abs()).max(right[i].abs());
    }
    let scale = 0.84 / peak;

    let file = File::create(out_path).expect("failed to create ASMR WAV file");
    let mut w = BufWriter::new(file);
    let data_bytes = (total_samples * 4) as u32;
    let riff_size = 36 + data_bytes;

    w.write_all(b"RIFF").unwrap();
    w.write_all(&riff_size.to_le_bytes()).unwrap();
    w.write_all(b"WAVE").unwrap();
    w.write_all(b"fmt ").unwrap();
    w.write_all(&16u32.to_le_bytes()).unwrap();
    w.write_all(&1u16.to_le_bytes()).unwrap();
    w.write_all(&2u16.to_le_bytes()).unwrap();
    w.write_all(&(SAMPLE_RATE as u32).to_le_bytes()).unwrap();
    w.write_all(&((SAMPLE_RATE * 4) as u32).to_le_bytes())
        .unwrap();
    w.write_all(&4u16.to_le_bytes()).unwrap();
    w.write_all(&16u16.to_le_bytes()).unwrap();
    w.write_all(b"data").unwrap();
    w.write_all(&data_bytes.to_le_bytes()).unwrap();

    for i in 0..total_samples {
        let sl = (left[i] * scale * 32767.0).clamp(-32767.0, 32767.0) as i16;
        let sr = (right[i] * scale * 32767.0).clamp(-32767.0, 32767.0) as i16;
        w.write_all(&sl.to_le_bytes()).unwrap();
        w.write_all(&sr.to_le_bytes()).unwrap();
    }
    w.flush().unwrap();
}

#[inline]
fn stereo_gains(pan: f32) -> (f32, f32) {
    let p = pan.clamp(-1.0, 1.0);
    let angle = (p + 1.0) * 0.25 * std::f32::consts::PI;
    (angle.cos(), angle.sin())
}

/// Velvety felt-mallet rosewood marimba tone: pure warm sine fundamental + whisper-soft octave.
/// Uses a smooth 6ms sin² attack so there are zero clicks or harsh transients.
fn synth_felt_marimba(
    left: &mut [f32],
    right: &mut [f32],
    start: usize,
    freq: f32,
    pan: f32,
    gain: f32,
    decay_sec: f32,
) {
    let len = ((decay_sec * 4.5) * SAMPLE_RATE as f32) as usize;
    let end = (start + len).min(left.len());
    if start >= end {
        return;
    }
    let (gl, gr) = stereo_gains(pan);
    let sr = SAMPLE_RATE as f32;
    let atk_sec = 0.0065_f32;
    for i in start..end {
        let t = (i - start) as f32 / sr;
        let atk = if t < atk_sec {
            let s = (FRAC_PI_2 * (t / atk_sec)).sin();
            s * s
        } else {
            1.0
        };
        let env1 = (-t / decay_sec).exp();
        let env2 = (-t / (decay_sec * 0.28).min(0.030)).exp();
        // Pure warm rosewood fundamental + subtle warm octave bloom (zero inharmonic clang!).
        let s1 = (TAU * freq * t).sin() * env1;
        let s2 = (TAU * freq * 2.0 * t).sin() * env2 * 0.11;
        let sample = atk * (s1 + s2) * gain;
        left[i] += sample * gl;
        right[i] += sample * gr;
    }
}

/// Warm wooden bubble-pop (pillowy water drop + gentle resonant bloom, zero arcade "pew").
fn synth_soft_bubble_pop(
    left: &mut [f32],
    right: &mut [f32],
    start: usize,
    freq: f32,
    pan: f32,
    gain: f32,
) {
    let len = (0.28 * SAMPLE_RATE as f32) as usize;
    let end = (start + len).min(left.len());
    if start >= end {
        return;
    }
    let (gl, gr) = stereo_gains(pan);
    let sr = SAMPLE_RATE as f32;
    let mut phase_pop = 0.0_f32;
    for i in start..end {
        let t = (i - start) as f32 / sr;
        let atk = if t < 0.005 {
            let s = (FRAC_PI_2 * (t / 0.005)).sin();
            s * s
        } else {
            1.0
        };
        // Smooth organic water-bubble pitch glide (`185 → 315 Hz` over 24ms, integrated phase!).
        let f_pop = 185.0 + 130.0 * (1.0 - (-t / 0.022).exp());
        phase_pop += TAU * f_pop / sr;
        let bubble = phase_pop.sin() * (-t / 0.026).exp() * 0.42;
        // Soft warm marimba harmonic bloom
        let bloom = (TAU * freq * t).sin() * (-t / 0.11).exp() * 0.65;
        let sample = atk * (bubble + bloom) * gain;
        left[i] += sample * gl;
        right[i] += sample * gr;
    }
}

fn synth_soft_wood_tap(left: &mut [f32], right: &mut [f32], start: usize, pan: f32, gain: f32) {
    let len = (0.048 * SAMPLE_RATE as f32) as usize;
    let end = (start + len).min(left.len());
    if start >= end {
        return;
    }
    let (gl, gr) = stereo_gains(pan * 0.4);
    let sr = SAMPLE_RATE as f32;
    for i in start..end {
        let t = (i - start) as f32 / sr;
        let atk = (t / 0.004).min(1.0);
        let sample = atk * (TAU * 210.0 * t).sin() * (-t / 0.014).exp() * gain;
        left[i] += sample * gl;
        right[i] += sample * gr;
    }
}

fn synth_soft_wood_tick(left: &mut [f32], right: &mut [f32], start: usize, freq: f32, gain: f32) {
    let len = (0.045 * SAMPLE_RATE as f32) as usize;
    let end = (start + len).min(left.len());
    if start >= end {
        return;
    }
    let sr = SAMPLE_RATE as f32;
    for i in start..end {
        let t = (i - start) as f32 / sr;
        let atk = (t / 0.003).min(1.0);
        let sample = atk * (TAU * freq * t).sin() * (-t / 0.014).exp() * gain;
        left[i] += sample * 0.72;
        right[i] += sample * 0.72;
    }
}

fn synth_soft_breath(left: &mut [f32], right: &mut [f32], start: usize, gain: f32) {
    let len = (0.24 * SAMPLE_RATE as f32) as usize;
    let end = (start + len).min(left.len());
    if start >= end {
        return;
    }
    let sr = SAMPLE_RATE as f32;
    let mut phase = 0.0_f32;
    for i in start..end {
        let t = (i - start) as f32 / sr;
        let env = (t / 0.07).min(1.0) * (-(t - 0.07).max(0.0) / 0.07).exp();
        let f = 140.0 + 180.0 * (t / 0.24);
        phase += TAU * f / sr;
        let s = phase.sin() * env * gain;
        left[i] += s * 0.70;
        right[i] += s * 0.70;
    }
}

fn lowpass_in_place(buf: &mut [f32], cutoff_hz: f32) {
    let rc = 1.0 / (TAU * cutoff_hz);
    let dt = 1.0 / SAMPLE_RATE as f32;
    let alpha = dt / (rc + dt);
    let mut y = 0.0_f32;
    for s in buf.iter_mut() {
        y += alpha * (*s - y);
        *s = y;
    }
}

/// Plush warm room reverb: low-pass filtered wet tails avoid metallic comb-filter harshness.
fn apply_plush_warm_reverb(left: &mut [f32], right: &mut [f32], wet: f32) {
    let n = left.len();
    let mut wet_l = left.to_vec();
    let mut wet_r = right.to_vec();
    lowpass_in_place(&mut wet_l, 1500.0);
    lowpass_in_place(&mut wet_r, 1500.0);

    let taps: [(usize, f32, bool); 5] = [
        (1_721, 0.38, true),
        (2_647, 0.28, false),
        (3_803, 0.20, true),
        (5_231, 0.14, false),
        (7_109, 0.09, true),
    ];
    for &(delay, atten, swap) in &taps {
        if delay >= n {
            continue;
        }
        let g = wet * atten;
        for i in delay..n {
            if swap {
                left[i] += wet_r[i - delay] * g;
                right[i] += wet_l[i - delay] * g;
            } else {
                left[i] += wet_l[i - delay] * g;
                right[i] += wet_r[i - delay] * g;
            }
        }
    }
}
