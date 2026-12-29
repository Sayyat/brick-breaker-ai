//! Direct `1080×1920 @ 60fps` pure-gameplay MP4 + 48kHz stereo soft wooden-marimba ASMR exporter.
//!
//! Captures an authentic, uninterrupted native mobile gameplay clip: smooth natural aim drag
//! with the real white dotted trajectory guide (zero angle numbers, zero artificial video
//! telemetry banners), clean 300-ball stage wipe, and native 3-star `STAGE CLEAR` finale.

use crate::ai::{ShotGoal, find_best_angle, trace_preview_ray};
use crate::audio::{AudioEvent, render_asmr_wav};
use crate::physics::{ARENA_W, GameWorld, LevelFactory, SimEvent};
use crate::render::{AimGuide, EffectsState, GameHud, Theme, brick_color, render_frame};
use crate::text::TextRenderer;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use tiny_skia::Pixmap;

const OUT_W: u32 = 1080;
const OUT_H: u32 = 1920;
const FPS: usize = 60;

#[derive(Clone, Copy, Debug)]
pub enum ExportPreset {
    Vault,
    Razor,
}

pub fn export_short(preset: ExportPreset, theme: Theme, out_mp4: &Path) {
    let text = TextRenderer::load();
    println!("Solving optimal stage shot for preset {preset:?}...");

    let mut world = match preset {
        ExportPreset::Vault => LevelFactory::neon_vault(),
        ExportPreset::Razor => LevelFactory::razor_chimney(),
    };
    let ai = find_best_angle(&world, ShotGoal::MaxClear);
    println!(
        "  Solved ({} balls): angle={:.2}°, tested={}, dmg={}, destroyed={}, ceiling={}, rem={}, cleared={}, dur={:.2}s",
        world.ball_count,
        ai.best_angle_deg,
        ai.angles_tested,
        ai.best_stats.total_damage,
        ai.best_stats.bricks_destroyed,
        ai.best_stats.ceiling_entries,
        ai.best_stats.remaining_bricks,
        ai.best_stats.cleared_all,
        ai.best_stats.duration_sec
    );

    let tmp_dir = out_mp4.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(tmp_dir).expect("failed to create output dir");
    let raw_mp4 = tmp_dir.join("_tmp_brick_video.mp4");
    let wav_path = tmp_dir.join("_tmp_brick_asmr.wav");

    let mut ffmpeg = Command::new("ffmpeg")
        .args([
            "-y",
            "-f",
            "rawvideo",
            "-pixel_format",
            "rgba",
            "-video_size",
            &format!("{OUT_W}x{OUT_H}"),
            "-framerate",
            &FPS.to_string(),
            "-i",
            "-",
            "-c:v",
            "libx264",
            "-preset",
            "medium",
            "-crf",
            "17",
            "-pix_fmt",
            "yuv420p",
            "-movflags",
            "+faststart",
        ])
        .arg(&raw_mp4)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("failed to spawn ffmpeg — is ffmpeg in PATH?");
    let mut stdin = ffmpeg.stdin.take().expect("ffmpeg stdin missing");

    let mut pixmap = Pixmap::new(OUT_W, OUT_H).expect("pixmap alloc failed");
    let mut audio_events: Vec<AudioEvent> = Vec::with_capacity(8192);
    let mut effects = EffectsState::new(42);
    let mut frame_idx: usize = 0;
    let mut combo_step: usize = 0;

    let stage_num = 47u32;
    let best_score = 32_400u64;

    let mut emit_frame = |pm: &Pixmap, idx: &mut usize| {
        stdin
            .write_all(pm.data())
            .expect("failed writing raw frame to ffmpeg");
        *idx += 1;
    };

    // =========================================================================
    // 1. NATURAL AIM DRAG (0.00s..1.15s): Smooth human-like white dotted aim line
    //    gliding smoothly onto the gap, brief natural pause, and clean release!
    // =========================================================================
    let drag_frames = 54usize; // 0.90s smooth curve
    let hold_frames = 15usize; // 0.25s brief natural lock pause before release
    let target = ai.best_angle_deg;
    let start_ang = (target + 34.0).clamp(18.0, 155.0);
    let overshoot = (target - 9.5).clamp(18.0, 155.0);

    for sf in 0..(drag_frames + hold_frames) {
        let t = frame_idx as f64 / FPS as f64;
        let cur_angle = if sf >= drag_frames {
            target
        } else {
            // Smooth cubic-eased thumb drag: start -> slight overshoot -> settle gently on gap!
            let p = sf as f64 / drag_frames as f64;
            if p < 0.62 {
                let u = p / 0.62;
                let ease = u * u * (3.0 - 2.0 * u);
                start_ang + (overshoot - start_ang) * ease
            } else {
                let u = (p - 0.62) / 0.38;
                let ease = 1.0 - (1.0 - u).powi(3);
                overshoot + (target - overshoot) * ease
            }
        };

        let ray = trace_preview_ray(&world.bricks, world.launch_x, cur_angle, 3, 2100.0);
        let aim = AimGuide {
            ray_points: &ray,
            pulse: t as f32,
        };
        let hud = GameHud {
            stage: stage_num,
            best_score,
            time_sec: t as f32,
            show_clear_modal: false,
            footer_hint: None,
        };
        render_frame(
            &mut pixmap,
            &world,
            &effects,
            &text,
            theme,
            Some(&aim),
            &hud,
        );
        emit_frame(&pixmap, &mut frame_idx);
    }

    // Soft tactile release tap + launch!
    audio_events.push(AudioEvent::ReleaseTap {
        time_sec: frame_idx as f64 / FPS as f64,
        pan: ((world.launch_x / ARENA_W) * 2.0 - 1.0) as f32,
    });
    world.start_shot(target);

    // =========================================================================
    // 2. FULL UNINTERRUPTED REAL-TIME GAMEPLAY (including smooth magnetic ball return!)
    // =========================================================================
    let mut evs = Vec::new();
    let mut victory_triggered = false;
    while world.shot_active {
        let t = frame_idx as f64 / FPS as f64;
        evs.clear();
        world.step_frame(true, &mut evs);
        apply_visual_effects(&evs, &world, &mut effects, theme);
        push_audio_from_sim(&evs, &world, t, &mut audio_events, &mut combo_step);
        if !victory_triggered && evs.iter().any(|e| matches!(e, SimEvent::AllCleared)) {
            victory_triggered = true;
            effects.spawn_victory_confetti();
            audio_events.push(AudioEvent::VictoryArpeggio { time_sec: t });
        }
        effects.update(1.0 / FPS as f32);

        let hud = GameHud {
            stage: stage_num,
            best_score,
            time_sec: t as f32,
            show_clear_modal: false,
            footer_hint: None,
        };
        render_frame(&mut pixmap, &world, &effects, &text, theme, None, &hud);
        emit_frame(&pixmap, &mut frame_idx);
    }

    // =========================================================================
    // 3. NATIVE 3-STAR `STAGE CLEAR` CELEBRATION (clean board, all balls home!)
    // =========================================================================
    if !victory_triggered {
        let t_win = frame_idx as f64 / FPS as f64;
        effects.spawn_victory_confetti();
        audio_events.push(AudioEvent::VictoryArpeggio { time_sec: t_win });
    }

    let modal_delay_frames = 8usize;
    let end_frames = (1.85 * FPS as f64) as usize;
    for ef in 0..end_frames {
        let t = frame_idx as f64 / FPS as f64;
        effects.update(1.0 / FPS as f32);
        let hud = GameHud {
            stage: stage_num,
            best_score,
            time_sec: t as f32,
            show_clear_modal: ef >= modal_delay_frames,
            footer_hint: None,
        };
        render_frame(&mut pixmap, &world, &effects, &text, theme, None, &hud);
        emit_frame(&pixmap, &mut frame_idx);
    }

    drop(stdin);
    let status = ffmpeg.wait().expect("ffmpeg wait failed");
    assert!(status.success(), "ffmpeg video encode failed");

    let total_sec = frame_idx as f64 / FPS as f64;
    println!(
        "Synthesizing 48kHz stereo soft wooden-marimba ASMR ({:.2}s, {} events)...",
        total_sec,
        audio_events.len()
    );
    render_asmr_wav(&audio_events, total_sec, &wav_path);

    println!("Muxing final MP4 -> {} ...", out_mp4.display());
    let mux = Command::new("ffmpeg")
        .args(["-y", "-i"])
        .arg(&raw_mp4)
        .args(["-i"])
        .arg(&wav_path)
        .args([
            "-c:v",
            "copy",
            "-c:a",
            "aac",
            "-b:a",
            "192k",
            "-shortest",
            "-movflags",
            "+faststart",
        ])
        .arg(out_mp4)
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .status()
        .expect("ffmpeg mux failed");
    assert!(mux.success(), "ffmpeg mux failed");

    let _ = std::fs::remove_file(&raw_mp4);
    let _ = std::fs::remove_file(&wav_path);
    println!(
        "DONE! Exported {} ({:.2}s @ {OUT_W}x{OUT_H} 60fps)",
        out_mp4.display(),
        total_sec
    );
}

fn apply_visual_effects(evs: &[SimEvent], world: &GameWorld, fx: &mut EffectsState, theme: Theme) {
    for ev in evs {
        match *ev {
            SimEvent::OrbCollected { x, y } => {
                fx.spawn_orb_pickup(x, y);
            }
            SimEvent::BrickHit {
                x,
                y,
                remaining_hp,
                max_hp,
                destroyed,
                ..
            } => {
                let col = brick_color(remaining_hp.max(1), max_hp == 32, theme);
                if destroyed {
                    if let Some(b) = world.bricks.iter().find(|b| {
                        b.hp == 0
                            && (b.center().0 - x).abs() < 60.0
                            && (b.center().1 - y).abs() < 60.0
                    }) {
                        fx.spawn_brick_shatter(b, col);
                    } else {
                        fx.spawn_hit_sparks(x, y, col, 8);
                    }
                } else {
                    fx.spawn_hit_sparks(x, y, col, 2);
                }
            }
            _ => {}
        }
    }
}

fn push_audio_from_sim(
    evs: &[SimEvent],
    world: &GameWorld,
    time_sec: f64,
    audio: &mut Vec<AudioEvent>,
    combo_step: &mut usize,
) {
    let progress = (world.clear_pct() / 100.0) as f32;
    for ev in evs {
        match *ev {
            SimEvent::BallLaunched { x } => {
                let pan = ((x / ARENA_W) * 2.0 - 1.0) as f32;
                audio.push(AudioEvent::LaunchPop { time_sec, pan });
            }
            SimEvent::OrbCollected { x, .. } => {
                let pan = (((x / ARENA_W) * 2.0 - 1.0) * 0.75) as f32;
                audio.push(AudioEvent::OrbPickup { time_sec, pan });
            }
            SimEvent::BrickHit {
                x,
                destroyed,
                in_ceiling,
                ..
            } => {
                let pan = (((x / ARENA_W) * 2.0 - 1.0) * 0.80) as f32;
                if destroyed {
                    audio.push(AudioEvent::BrickBreak {
                        time_sec,
                        pan,
                        progress,
                    });
                } else {
                    audio.push(AudioEvent::BrickPing {
                        time_sec,
                        pan,
                        progress,
                        in_ceiling,
                        combo_step: *combo_step,
                    });
                    *combo_step = combo_step.wrapping_add(1);
                }
            }
            _ => {}
        }
    }
}
