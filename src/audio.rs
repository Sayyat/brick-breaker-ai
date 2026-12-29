//! Studio-grade 48kHz stereo ASMR synthesizer (Kalimba / Glass Marimba / Crystal Shatter).
//!
//! All hit notes are mapped onto a D-Major Pentatonic scale spanning 3 octaves so even
//! 50+ simultaneous ceiling-pocket bounces harmonize like crystalline rain rather than
//! harsh noise, enhanced with true X-position stereo panning and a warm stereo echo tail.

use std::f32::consts::TAU;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

pub const SAMPLE_RATE: usize = 48_000;

/// D-Major Pentatonic (`D4..A6`) — zero dissonant intervals at any density!
const PENTATONIC_HZ: [f32; 14] = [
    293.66, 329.63, 369.99, 440.00, 493.88, 587.33, 659.25, 739.99, 880.00, 987.77, 1174.66,
    1318.51, 1479.98, 1760.00,
];

/// Lush D-Major-9 victory harp arpeggio (`D4 → F#6`).
const VICTORY_CHORD_HZ: [f32; 8] = [
    293.66, 369.99, 440.00, 554.37, 659.25, 880.00, 1174.66, 1479.98,
];

#[derive(Clone, Debug)]
pub enum AudioEvent {
    /// Soft futuristic radar tick during AI angle sweep.
    ScanTick { time_sec: f64, pitch_norm: f32 },
    /// Crisp sparkling 2-note lock-on chime (`LOCKED: XX.XX°`).
    LockOn { time_sec: f64 },
    /// Delicate rhythmic soft-thwip when balls launch.
    LaunchPop { time_sec: f64, pan: f32 },
    /// Warm wooden/glass kalimba ping on brick impact (pitch climbs with board progress!).
    BrickPing {
        time_sec: f64,
        pan: f32,
        progress: f32,
        in_ceiling: bool,
        combo_step: usize,
    },
    /// Crystalline harmonic chime + soft pop when a brick shatters to 0 HP.
    BrickBreak {
        time_sec: f64,
        pan: f32,
        progress: f32,
    },
    /// Subtle warm sub-woosh / glassy glint on crisp scene transitions.
    Whoosh { time_sec: f64 },
    /// Euphoric harp arpeggio on 100% Perfect Clear!
    VictoryArpeggio { time_sec: f64 },
}

pub fn render_asmr_wav(events: &[AudioEvent], duration_sec: f64, out_path: &Path) {
    let total_samples = ((duration_sec + 0.35) * SAMPLE_RATE as f64).ceil() as usize;
    let mut left = vec![0.0_f32; total_samples];
    let mut right = vec![0.0_f32; total_samples];

    // Rate-budget gates keep rapid 250-ball avalanches crystalline instead of buzzing!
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
                let freq = 1650.0 + pitch_norm.clamp(0.0, 1.0) * 1450.0;
                synth_scan_tick(&mut left, &mut right, start, freq, 0.13);
            }
            AudioEvent::LockOn { time_sec } => {
                let start = (time_sec * SAMPLE_RATE as f64) as usize;
                synth_kalimba(&mut left, &mut right, start, 880.0, 0.0, 0.42, 0.24, true);
                synth_kalimba(
                    &mut left,
                    &mut right,
                    start + (0.075 * SAMPLE_RATE as f64) as usize,
                    1174.66,
                    0.0,
                    0.50,
                    0.34,
                    true,
                );
            }
            AudioEvent::LaunchPop { time_sec, pan } => {
                let start = (time_sec * SAMPLE_RATE as f64) as usize;
                if (start as isize) - last_launch_sample < 1_750 {
                    continue;
                }
                last_launch_sample = start as isize;
                synth_soft_thwip(&mut left, &mut right, start, pan, 0.09);
            }
            AudioEvent::BrickPing {
                time_sec,
                pan,
                progress,
                in_ceiling,
                combo_step,
            } => {
                // Micro-stagger simultaneous hits by a few ms so dense waves shimmer like rain!
                let base_start = (time_sec * SAMPLE_RATE as f64) as usize;
                let jitter = (ping_stagger % 7) * 140;
                let start = base_start + jitter;
                ping_stagger = ping_stagger.wrapping_add(1);

                // Tight ceiling pocket can shimmer slightly denser (~58 notes/sec max).
                let min_gap: isize = if in_ceiling { 820 } else { 980 };
                if (start as isize) - last_ping_sample < min_gap {
                    continue;
                }
                last_ping_sample = start as isize;

                // Map board clear progress + melodic step smoothly across D-Major Pentatonic.
                let base_idx = (progress.clamp(0.0, 1.0) * 7.0) as usize;
                let motif = [0, 1, 2, 4, 3, 2, 5, 4][combo_step % 8];
                let idx = (base_idx + motif + if in_ceiling { 1 } else { 0 })
                    .min(PENTATONIC_HZ.len() - 1);
                let freq = PENTATONIC_HZ[idx];
                let gain = if in_ceiling { 0.24 } else { 0.20 };
                let decay = if in_ceiling { 0.145 } else { 0.130 };
                synth_kalimba(&mut left, &mut right, start, freq, pan, gain, decay, false);
            }
            AudioEvent::BrickBreak {
                time_sec,
                pan,
                progress,
            } => {
                let start = (time_sec * SAMPLE_RATE as f64) as usize;
                if (start as isize) - last_break_sample < 1_350 {
                    continue;
                }
                last_break_sample = start as isize;

                let idx =
                    (4 + (progress.clamp(0.0, 1.0) * 9.0) as usize).min(PENTATONIC_HZ.len() - 1);
                let freq = PENTATONIC_HZ[idx];
                synth_crystal_break(&mut left, &mut right, start, freq, pan, 0.34);
            }
            AudioEvent::Whoosh { time_sec } => {
                let start = (time_sec * SAMPLE_RATE as f64) as usize;
                synth_whoosh(&mut left, &mut right, start, 0.18);
            }
            AudioEvent::VictoryArpeggio { time_sec } => {
                let base = (time_sec * SAMPLE_RATE as f64) as usize;
                for (i, &freq) in VICTORY_CHORD_HZ.iter().enumerate() {
                    let offset = (i as f64 * 0.044 * SAMPLE_RATE as f64) as usize;
                    let pan = ((i as f32 / 7.0) * 2.0 - 1.0) * 0.55;
                    synth_kalimba(
                        &mut left,
                        &mut right,
                        base + offset,
                        freq,
                        pan,
                        0.40,
                        0.68,
                        true,
                    );
                }
            }
        }
    }

    // Add warm stereo Schroeder-style multi-tap shimmer tail (sounds like studio glass-marimba!).
    apply_warm_stereo_reverb(&mut left, &mut right, 0.20);

    // Gentle analog soft-clipping + peak normalization to -1.0 dBFS.
    let mut peak = 0.001_f32;
    for i in 0..total_samples {
        left[i] = (left[i] * 1.15).tanh();
        right[i] = (right[i] * 1.15).tanh();
        peak = peak.max(left[i].abs()).max(right[i].abs());
    }
    let scale = 0.89 / peak;

    let file = File::create(out_path).expect("failed to create ASMR WAV file");
    let mut w = BufWriter::new(file);
    let data_bytes = (total_samples * 4) as u32;
    let riff_size = 36 + data_bytes;

    w.write_all(b"RIFF").unwrap();
    w.write_all(&riff_size.to_le_bytes()).unwrap();
    w.write_all(b"WAVE").unwrap();
    w.write_all(b"fmt ").unwrap();
    w.write_all(&16u32.to_le_bytes()).unwrap();
    w.write_all(&1u16.to_le_bytes()).unwrap(); // PCM
    w.write_all(&2u16.to_le_bytes()).unwrap(); // Stereo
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

/// Kalimba / Glass-Marimba synthesis: woody fundamental + warm octave + marimba 2.756× attack overtone.
#[allow(clippy::too_many_arguments)]
fn synth_kalimba(
    left: &mut [f32],
    right: &mut [f32],
    start: usize,
    freq: f32,
    pan: f32,
    gain: f32,
    decay_sec: f32,
    sparkle: bool,
) {
    let len = ((decay_sec * 4.2) * SAMPLE_RATE as f32) as usize;
    let end = (start + len).min(left.len());
    if start >= end {
        return;
    }
    let (gl, gr) = stereo_gains(pan);
    let sr = SAMPLE_RATE as f32;
    for i in start..end {
        let t = (i - start) as f32 / sr;
        // 1.5ms silky soft attack prevents harsh clicks.
        let atk = (t / 0.0018).min(1.0);
        let env1 = (-t / decay_sec).exp();
        let env2 = (-t / (decay_sec * 0.34)).exp();
        let env_atk = (-t / 0.009).exp();

        let s1 = (TAU * freq * t).sin() * env1;
        let s2 = (TAU * freq * 2.0 * t).sin() * env2 * if sparkle { 0.36 } else { 0.24 };
        // Characteristic wooden/glass marimba tine ping overtone (~2.756×).
        let s3 = (TAU * freq * 2.756 * t).sin() * env_atk * 0.22;
        let s4 = if sparkle {
            (TAU * freq * 3.0 * t).sin() * (-t / (decay_sec * 0.55)).exp() * 0.14
        } else {
            0.0
        };

        let sample = atk * (s1 + s2 + s3 + s4) * gain;
        left[i] += sample * gl;
        right[i] += sample * gr;
    }
}

/// Crisp crystalline break pop + octave sparkle bell.
fn synth_crystal_break(
    left: &mut [f32],
    right: &mut [f32],
    start: usize,
    freq: f32,
    pan: f32,
    gain: f32,
) {
    let len = (0.36 * SAMPLE_RATE as f32) as usize;
    let end = (start + len).min(left.len());
    if start >= end {
        return;
    }
    let (gl, gr) = stereo_gains(pan);
    let sr = SAMPLE_RATE as f32;
    for i in start..end {
        let t = (i - start) as f32 / sr;
        let atk = (t / 0.0012).min(1.0);
        // Pitch-rising bubbly pop transient (`18ms`).
        let pop_freq = 320.0 + 980.0 * (1.0 - (-t / 0.016).exp());
        let pop = (TAU * pop_freq * t).sin() * (-t / 0.018).exp() * 0.45;
        // High crystalline chime bell (`120ms`).
        let bell1 = (TAU * freq * t).sin() * (-t / 0.11).exp() * 0.60;
        let bell2 = (TAU * freq * 1.5 * t).sin() * (-t / 0.07).exp() * 0.28;
        let sample = atk * (pop + bell1 + bell2) * gain;
        left[i] += sample * gl;
        right[i] += sample * gr;
    }
}

fn synth_soft_thwip(left: &mut [f32], right: &mut [f32], start: usize, pan: f32, gain: f32) {
    let len = (0.045 * SAMPLE_RATE as f32) as usize;
    let end = (start + len).min(left.len());
    if start >= end {
        return;
    }
    let (gl, gr) = stereo_gains(pan * 0.5);
    let sr = SAMPLE_RATE as f32;
    for i in start..end {
        let t = (i - start) as f32 / sr;
        let atk = (t / 0.0015).min(1.0);
        let f = 220.0 + 520.0 * (t / 0.045);
        let sample = atk * (TAU * f * t).sin() * (-t / 0.012).exp() * gain;
        left[i] += sample * gl;
        right[i] += sample * gr;
    }
}

fn synth_scan_tick(left: &mut [f32], right: &mut [f32], start: usize, freq: f32, gain: f32) {
    let len = (0.032 * SAMPLE_RATE as f32) as usize;
    let end = (start + len).min(left.len());
    if start >= end {
        return;
    }
    let sr = SAMPLE_RATE as f32;
    for i in start..end {
        let t = (i - start) as f32 / sr;
        let atk = (t / 0.0008).min(1.0);
        let sample = atk * (TAU * freq * t).sin() * (-t / 0.008).exp() * gain;
        left[i] += sample * 0.72;
        right[i] += sample * 0.72;
    }
}

fn synth_whoosh(left: &mut [f32], right: &mut [f32], start: usize, gain: f32) {
    let len = (0.22 * SAMPLE_RATE as f32) as usize;
    let end = (start + len).min(left.len());
    if start >= end {
        return;
    }
    let sr = SAMPLE_RATE as f32;
    for i in start..end {
        let t = (i - start) as f32 / sr;
        let env = (t / 0.06).min(1.0) * (-(t - 0.06).max(0.0) / 0.065).exp();
        let f = 180.0 + 620.0 * (t / 0.22);
        let s = (TAU * f * t).sin() * env * gain;
        left[i] += s * 0.7;
        right[i] += s * 0.7;
    }
}

fn apply_warm_stereo_reverb(left: &mut [f32], right: &mut [f32], wet: f32) {
    let n = left.len();
    let dry_l = left.to_vec();
    let dry_r = right.to_vec();
    let taps: [(usize, f32, bool); 4] = [
        (1_381, 0.42, true),
        (2_027, 0.30, false),
        (2_897, 0.20, true),
        (3_917, 0.12, false),
    ];
    for &(delay, atten, swap) in &taps {
        if delay >= n {
            continue;
        }
        let g = wet * atten;
        for i in delay..n {
            if swap {
                left[i] += dry_r[i - delay] * g;
                right[i] += dry_l[i - delay] * g;
            } else {
                left[i] += dry_l[i - delay] * g;
                right[i] += dry_r[i - delay] * g;
            }
        }
    }
}
