//! Direct `1080×1920 @ 60fps` Endless Brick Breaker ASMR MP4 exporter.
//!
//! Records two consecutive real endless turns showcasing the authentic All-Clear loop:
//! 1. Turn 55 (`75` balls) → **All Clear!** → smooth magnetic ball return → **4 fresh rows**
//!    cascade down from the top and the next shot activates **`×4` (`300+` balls)**!
//! 2. Turn 56 (`×4` boosted volley) → threads the gap behind the ceiling → wipes all 4 fresh rows
//!    → smooth ball return → **4 brand-new rows** cascade down cleanly!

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

pub fn export_short(theme: Theme, out_mp4: &Path) {
    let text = TextRenderer::load();
    let mut world = LevelFactory::endless_all_clear_showcase();
    let best_score = 48_500u64;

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
    let mut evs = Vec::new();

    // Play 2 consecutive real endless turns (Turn 55 All Clear → 4 rows drop + ×4 boost → Turn 56 ×4 All Clear → 4 rows drop!)
    for turn_idx in 0..2 {
        let ai = find_best_angle(&world, ShotGoal::MaxClear);
        println!(
            "  Turn {} ({} balls, x{}): angle={:.2}°, tested={}, dmg={}, destroyed={}, ceiling={}, rem={}, cleared={}, dur={:.2}s",
            world.turn,
            world.active_ball_count(),
            world.shot_multiplier,
            ai.best_angle_deg,
            ai.angles_tested,
            ai.best_stats.total_damage,
            ai.best_stats.bricks_destroyed,
            ai.best_stats.ceiling_entries,
            ai.best_stats.remaining_bricks,
            ai.best_stats.cleared_all,
            ai.best_stats.duration_sec
        );

        // Smooth natural white dotted aim drag (shorter on Turn 1 so action starts within 0.8s!).
        let drag_frames = if turn_idx == 0 { 38usize } else { 44usize };
        let hold_frames = 12usize;
        let target = ai.best_angle_deg;
        let start_ang = (target + 30.0).clamp(18.0, 155.0);
        let overshoot = (target - 8.5).clamp(18.0, 155.0);

        for sf in 0..(drag_frames + hold_frames) {
            let t = frame_idx as f64 / FPS as f64;
            world.update_idle_animations(1.0 / FPS as f32);
            effects.update(1.0 / FPS as f32);

            let cur_angle = if sf >= drag_frames {
                target
            } else {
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
                best_score,
                time_sec: t as f32,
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
            stdin.write_all(pixmap.data()).unwrap();
            frame_idx += 1;
        }

        // Launch volley!
        let initial_hp = world.remaining_hp().max(1);
        audio_events.push(AudioEvent::ReleaseTap {
            time_sec: frame_idx as f64 / FPS as f64,
            pan: ((world.launch_x / ARENA_W) * 2.0 - 1.0) as f32,
        });
        world.start_shot(target);

        let mut all_clear_played = false;
        while world.shot_active {
            let t = frame_idx as f64 / FPS as f64;
            evs.clear();
            world.step_frame(true, &mut evs);
            apply_visual_effects(&evs, &world, &mut effects, theme);
            push_audio_from_sim(
                &evs,
                &world,
                initial_hp,
                t,
                &mut audio_events,
                &mut combo_step,
            );
            if !all_clear_played && evs.iter().any(|e| matches!(e, SimEvent::AllCleared)) {
                all_clear_played = true;
                effects.spawn_all_clear_confetti();
                audio_events.push(AudioEvent::VictoryArpeggio { time_sec: t });
            }
            effects.update(1.0 / FPS as f32);

            let hud = GameHud {
                best_score,
                time_sec: t as f32,
                footer_hint: None,
            };
            render_frame(&mut pixmap, &world, &effects, &text, theme, None, &hud);
            stdin.write_all(pixmap.data()).unwrap();
            frame_idx += 1;
        }

        // Real endless turn transition: all balls are home → advance_turn() drops 4 rows + ×4 boost!
        world.advance_turn();

        // Let the 4 new rows smoothly slide down from the top + show the `×4` ball boost clearly!
        let pause_frames = if turn_idx == 0 { 42usize } else { 78usize };
        for _ in 0..pause_frames {
            let t = frame_idx as f64 / FPS as f64;
            world.update_idle_animations(1.0 / FPS as f32);
            effects.update(1.0 / FPS as f32);
            let hud = GameHud {
                best_score,
                time_sec: t as f32,
                footer_hint: None,
            };
            render_frame(&mut pixmap, &world, &effects, &text, theme, None, &hud);
            stdin.write_all(pixmap.data()).unwrap();
            frame_idx += 1;
        }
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
            SimEvent::OrbCollected { x, y } => fx.spawn_orb_pickup(x, y),
            SimEvent::BrickHit {
                x,
                y,
                remaining_hp,
                destroyed,
                ..
            } => {
                let col = brick_color(remaining_hp.max(1), theme);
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
    initial_hp: u64,
    time_sec: f64,
    audio: &mut Vec<AudioEvent>,
    combo_step: &mut usize,
) {
    let rem = world.remaining_hp();
    let progress = ((initial_hp.saturating_sub(rem)) as f32 / initial_hp as f32).clamp(0.0, 1.0);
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
