//! Direct `1080×1920 @ 60fps` Hook-First MP4 + 48kHz Stereo ASMR WAV exporter.
//!
//! Runs the genuine `0.01°` physics AI, locates the peak ceiling-avalanche moment for
//! a `0.00s` instant visual+audio hook, then streams every frame directly to `ffmpeg`
//! while synthesizing aligned D-Major Pentatonic kalimba/marimba/crystal ASMR audio.

use crate::ai::{AiSearchResult, ShotGoal, find_best_angle, trace_preview_ray};
use crate::audio::{AudioEvent, render_asmr_wav};
use crate::physics::{ARENA_W, GameWorld, LevelFactory, SimEvent};
use crate::render::{EffectsState, HudOverlay, LaserOverlay, Theme, brick_color, render_frame};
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

struct PlannedShot {
    ai: AiSearchResult,
    start_world: GameWorld,
    total_sim_frames: usize,
    peak_frame: usize,
}

fn analyze_shot(world: &GameWorld, goal: ShotGoal) -> PlannedShot {
    let ai = find_best_angle(world, goal);
    let mut sim = world.clone();
    sim.start_shot(ai.best_angle_deg);

    let mut frame_hits: Vec<u32> = Vec::with_capacity(1200);
    let mut events = Vec::new();
    let max_frames = 21 * FPS;
    for _ in 0..max_frames {
        events.clear();
        sim.step_frame(false, &mut events);
        let mut score = 0u32;
        for ev in &events {
            if let SimEvent::BrickHit {
                in_ceiling,
                destroyed,
                ..
            } = *ev
            {
                score += if in_ceiling { 4 } else { 1 };
                if destroyed {
                    score += 8;
                }
            }
        }
        frame_hits.push(score);
        if !sim.shot_active {
            break;
        }
    }

    // Find the hottest 60-frame window (`1.0s`) AFTER balls are already erupting inside
    // the ceiling pocket (`>= 2.4s`), so frame `00:00.000` opens mid-avalanche with
    // blazing golden comet streams and non-stop stereo kalimba rain!
    let win = 60usize;
    let min_start = (frame_hits.len() / 3).min(150);
    let mut best_start = min_start.min(frame_hits.len().saturating_sub(win + 1));
    if frame_hits.len() > min_start + win + 20 {
        let mut cur: u32 = frame_hits[min_start..min_start + win].iter().sum();
        let mut best_sum = cur;
        best_start = min_start;
        for i in (min_start + win)..(frame_hits.len() - 20) {
            cur = cur + frame_hits[i] - frame_hits[i - win];
            if cur > best_sum {
                best_sum = cur;
                best_start = i + 1 - win;
            }
        }
    }

    PlannedShot {
        ai,
        start_world: world.clone(),
        total_sim_frames: frame_hits.len(),
        peak_frame: best_start,
    }
}

pub fn export_short(preset: ExportPreset, theme: Theme, out_mp4: &Path) {
    let text = TextRenderer::load();
    println!("Planning genuine 0.01° AI shots for preset {preset:?}...");

    let mut planned: Vec<(PlannedShot, &str, &str)> = Vec::new();
    match preset {
        ExportPreset::Vault => {
            let w1 = LevelFactory::neon_vault();
            let s1 = analyze_shot(&w1, ShotGoal::CarveAndSurvive);
            println!(
                "  Shot 1 ({} balls): angle={:.2}°, tested={}, dmg={}, destroyed={}, keystone={}, rem={}, dur={:.2}s",
                w1.ball_count,
                s1.ai.best_angle_deg,
                s1.ai.angles_tested,
                s1.ai.best_stats.total_damage,
                s1.ai.best_stats.bricks_destroyed,
                s1.ai.best_stats.keystone_destroyed,
                s1.ai.best_stats.remaining_bricks,
                s1.ai.best_stats.duration_sec
            );

            // Advance world through Shot 1 to get exact Shot 2 starting state!
            let mut w2 = w1.clone();
            w2.start_shot(s1.ai.best_angle_deg);
            let mut dummy = Vec::new();
            for _ in 0..(21 * FPS) {
                w2.step_frame(false, &mut dummy);
                if !w2.shot_active {
                    break;
                }
            }
            w2.ball_count = 220;
            let s2 = analyze_shot(&w2, ShotGoal::MaxClear);
            println!(
                "  Shot 2 ({} balls): angle={:.2}°, tested={}, dmg={}, destroyed={}, ceiling_entries={}, rem={}, cleared={}, dur={:.2}s",
                w2.ball_count,
                s2.ai.best_angle_deg,
                s2.ai.angles_tested,
                s2.ai.best_stats.total_damage,
                s2.ai.best_stats.bricks_destroyed,
                s2.ai.best_stats.ceiling_entries,
                s2.ai.best_stats.remaining_bricks,
                s2.ai.best_stats.cleared_all,
                s2.ai.best_stats.duration_sec
            );
            planned.push((s1, "AI FINDS A 0.01° SHOT", "STEP 1: CARVE THE SECRET GAP"));
            planned.push((s2, "AI FINDS A 0.01° SHOT", "220 BALLS • ONE PIXEL GAP"));
        }
        ExportPreset::Razor => {
            let w1 = LevelFactory::razor_chimney();
            let s1 = analyze_shot(&w1, ShotGoal::MaxClear);
            println!(
                "  Shot 1 ({} balls): angle={:.2}°, tested={}, dmg={}, destroyed={}, ceiling_entries={}, rem={}, cleared={}, dur={:.2}s",
                w1.ball_count,
                s1.ai.best_angle_deg,
                s1.ai.angles_tested,
                s1.ai.best_stats.total_damage,
                s1.ai.best_stats.bricks_destroyed,
                s1.ai.best_stats.ceiling_entries,
                s1.ai.best_stats.remaining_bricks,
                s1.ai.best_stats.cleared_all,
                s1.ai.best_stats.duration_sec
            );
            planned.push((s1, "AI FOUND A 0.01° SHOT", "300 BALLS • 100% BOARD WIPE"));
        }
    }

    // Prepare temporary silent video + stereo ASMR WAV paths.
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
    let mut frame_idx: usize = 0;
    let mut combo_step: usize = 0;

    let mut emit_frame = |pm: &Pixmap, idx: &mut usize| {
        stdin
            .write_all(pm.data())
            .expect("failed writing raw frame to ffmpeg");
        *idx += 1;
    };

    // =========================================================================
    // SEGMENT 0 (0.00s..1.65s): INSTANT PEAK CLIMAX HOOK! (Zero static start!)
    // =========================================================================
    {
        let climax = planned.last().unwrap();
        let mut teaser_world = climax.0.start_world.clone();
        let mut teaser_fx = EffectsState::new(777);
        teaser_world.start_shot(climax.0.ai.best_angle_deg);
        let mut evs = Vec::new();
        // Fast-forward silently right into the hottest ceiling-trap avalanche moment!
        let warmup = climax.0.peak_frame.saturating_sub(18);
        for _ in 0..warmup {
            evs.clear();
            teaser_world.step_frame(true, &mut evs);
        }
        // Populate sparks/flashes over 18 warmup visual frames before frame 0.
        for _ in 0..(climax.0.peak_frame - warmup) {
            evs.clear();
            teaser_world.step_frame(true, &mut evs);
            apply_visual_effects(&evs, &teaser_world, &mut teaser_fx, theme);
            teaser_fx.update(1.0 / FPS as f32);
        }

        let teaser_frames = 96usize; // 1.60s of instant liquid-neon ASMR euphoria!
        for _ in 0..teaser_frames {
            let t = frame_idx as f64 / FPS as f64;
            evs.clear();
            teaser_world.step_frame(true, &mut evs);
            apply_visual_effects(&evs, &teaser_world, &mut teaser_fx, theme);
            push_audio_from_sim(&evs, &teaser_world, t, &mut audio_events, &mut combo_step);
            teaser_fx.update(1.0 / FPS as f32);

            let badge = format!(
                "LOCKED {:.2}° • {} BALLS TRAPPED!",
                climax.0.ai.best_angle_deg, climax.0.start_world.ball_count
            );
            let fl = format!("HITS: {}", teaser_world.total_hits);
            let fr = format!("CLEARED: {:.0}%", teaser_world.clear_pct());
            let hud = HudOverlay {
                title: "AI FOUND A 0.01° SHOT",
                subtitle: "WATCH HOW IT CLEARS 100%",
                badge_text: Some(&badge),
                badge_color: (255, 205, 55),
                footer_left: &fl,
                footer_right: &fr,
                banner: None,
                time_sec: t as f32,
            };
            render_frame(
                &mut pixmap,
                &teaser_world,
                &teaser_fx,
                &text,
                theme,
                None,
                Some(&hud),
            );
            emit_frame(&pixmap, &mut frame_idx);
        }
        audio_events.push(AudioEvent::Whoosh {
            time_sec: frame_idx as f64 / FPS as f64,
        });
    }

    // =========================================================================
    // MAIN STORY: AI 0.01° SCAN → SHOT(S) → 100% PERFECT CLEAR FINALE!
    // =========================================================================
    let mut effects = EffectsState::new(42);
    let total_shots = planned.len();

    for (shot_idx, (shot, title, subtitle)) in planned.iter().enumerate() {
        let is_final_shot = shot_idx + 1 == total_shots;
        let mut world = shot.start_world.clone();
        effects.clear();

        // A) Rapid animated AI angle scan + golden 0.01° Lock-On!
        let scan_frames = if is_final_shot { 56usize } else { 36usize };
        let lock_hold_frames = if is_final_shot { 34usize } else { 20usize };
        let samples = &shot.ai.scan_samples_deg;

        for sf in 0..(scan_frames + lock_hold_frames) {
            let t = frame_idx as f64 / FPS as f64;
            let locked = sf >= scan_frames;
            let cur_angle = if locked {
                shot.ai.best_angle_deg
            } else {
                let frac = sf as f64 / scan_frames as f64;
                let idx = ((frac * (samples.len() - 1) as f64) as usize).min(samples.len() - 1);
                samples[idx]
            };

            if !locked && sf % 4 == 0 {
                audio_events.push(AudioEvent::ScanTick {
                    time_sec: t,
                    pitch_norm: sf as f32 / scan_frames as f32,
                });
            }
            if sf == scan_frames {
                audio_events.push(AudioEvent::LockOn { time_sec: t });
            }

            let ray = trace_preview_ray(
                &world.bricks,
                world.launch_x,
                cur_angle,
                if locked { 7 } else { 3 },
                if locked { 4400.0 } else { 2200.0 },
            );
            let laser = LaserOverlay {
                ray_points: &ray,
                locked,
                pulse: t as f32,
            };

            let tested_progress = if locked {
                shot.ai.angles_tested
            } else {
                ((sf as f64 / scan_frames as f64) * shot.ai.angles_tested as f64) as usize
            };
            let badge = if locked {
                format!(
                    "LOCKED: {:.2}°  ({} ANGLES)",
                    shot.ai.best_angle_deg, shot.ai.angles_tested
                )
            } else {
                format!("AI SCANNING: {:.2}°  ({} SIMS)", cur_angle, tested_progress)
            };
            let badge_col = if locked {
                (255, 212, 62)
            } else {
                (45, 224, 255)
            };
            let fl = format!("BALLS: {}", world.ball_count);
            let fr = format!("BRICKS: {}", world.remaining_bricks());
            let hud = HudOverlay {
                title,
                subtitle,
                badge_text: Some(&badge),
                badge_color: badge_col,
                footer_left: &fl,
                footer_right: &fr,
                banner: None,
                time_sec: t as f32,
            };
            render_frame(
                &mut pixmap,
                &world,
                &effects,
                &text,
                theme,
                Some(&laser),
                Some(&hud),
            );
            emit_frame(&pixmap, &mut frame_idx);
        }

        // B) Live volley execution with smart target pacing (`1×` at launch & climax, gentle boost if long, slow-mo on last brick!).
        world.start_shot(shot.ai.best_angle_deg);
        let mut evs = Vec::new();
        let target_shot_sec = if is_final_shot { 13.5 } else { 5.8 };
        let natural_sec = shot.total_sim_frames as f64 / FPS as f64;
        let base_speed = (natural_sec / target_shot_sec).clamp(1.0, 1.85);
        let mut sim_accum = 0.0_f64;

        while world.shot_active {
            let t = frame_idx as f64 / FPS as f64;
            let rem_bricks = world.remaining_bricks();

            // Dramatic slow-mo on the final 1..2 bricks during the final clear!
            let speed_mult = if is_final_shot && rem_bricks <= 2 && world.shot_elapsed > 3.0 {
                0.55
            } else if world.shot_elapsed < 2.2 {
                1.0
            } else {
                base_speed
            };

            sim_accum += speed_mult;
            let steps = (sim_accum.floor() as usize).min(3);
            sim_accum -= steps as f64;

            for _ in 0..steps {
                evs.clear();
                world.step_frame(true, &mut evs);
                apply_visual_effects(&evs, &world, &mut effects, theme);
                push_audio_from_sim(&evs, &world, t, &mut audio_events, &mut combo_step);
                if !world.shot_active {
                    break;
                }
            }
            effects.update((1.0 / FPS as f32) * (speed_mult as f32).min(1.4));

            // Keep exact locked golden ray visible for the first 0.55s so viewers see the
            // launched balls follow EVERY bounce of the locked laser pixel-for-pixel!
            let faint_ray;
            let laser_opt = if world.shot_elapsed < 0.55 {
                faint_ray = trace_preview_ray(
                    &shot.start_world.bricks,
                    shot.start_world.launch_x,
                    shot.ai.best_angle_deg,
                    7,
                    4400.0,
                );
                Some(LaserOverlay {
                    ray_points: &faint_ray,
                    locked: true,
                    pulse: t as f32,
                })
            } else {
                None
            };

            let badge = if is_final_shot && rem_bricks == 1 {
                "FINAL BRICK!".to_string()
            } else if is_final_shot && rem_bricks <= 3 && rem_bricks > 0 {
                format!("FINAL {rem_bricks} BRICKS!")
            } else if world.ceiling_hits > 40 {
                format!("CEILING TRAP ACTIVE • {:.2}°", shot.ai.best_angle_deg)
            } else {
                format!(
                    "LOCKED {:.2}° • {} BALLS",
                    shot.ai.best_angle_deg, world.ball_count
                )
            };
            let badge_col = if rem_bricks <= 3 && is_final_shot {
                (255, 82, 115)
            } else if world.ceiling_hits > 40 {
                (255, 208, 60)
            } else {
                (46, 229, 157)
            };
            let fl = format!("HITS: {}", world.total_hits);
            let fr = format!("CLEARED: {:.0}%", world.clear_pct());
            let hud = HudOverlay {
                title,
                subtitle,
                badge_text: Some(&badge),
                badge_color: badge_col,
                footer_left: &fl,
                footer_right: &fr,
                banner: None,
                time_sec: t as f32,
            };
            render_frame(
                &mut pixmap,
                &world,
                &effects,
                &text,
                theme,
                laser_opt.as_ref(),
                Some(&hud),
            );
            emit_frame(&pixmap, &mut frame_idx);
        }

        // C) Victory finale after the final shot clears 100%!
        if is_final_shot {
            let t_win = frame_idx as f64 / FPS as f64;
            effects.spawn_victory_confetti();
            audio_events.push(AudioEvent::VictoryArpeggio { time_sec: t_win });

            let hold_frames = (2.1 * FPS as f64) as usize;
            let banner_sub = format!(
                "{:.2}° ANGLE • {} TOTAL HITS",
                shot.ai.best_angle_deg, world.total_hits
            );
            for _ in 0..hold_frames {
                let t = frame_idx as f64 / FPS as f64;
                effects.update(1.0 / FPS as f32);
                let fl = format!("HITS: {}", world.total_hits);
                let fr = if world.victory {
                    "CLEARED: 100%".to_string()
                } else {
                    format!("CLEARED: {:.0}%", world.clear_pct())
                };
                let banner_big = if world.victory {
                    "100% PERFECT!"
                } else {
                    "FORTRESS CRUSHED!"
                };
                let hud = HudOverlay {
                    title: "AI FOUND A 0.01° SHOT",
                    subtitle: "COULD YOU HIT THIS ANGLE?",
                    badge_text: Some("ZERO BRICKS LEFT!"),
                    badge_color: (46, 232, 155),
                    footer_left: &fl,
                    footer_right: &fr,
                    banner: Some((banner_big, &banner_sub, (46, 232, 155))),
                    time_sec: t as f32,
                };
                render_frame(
                    &mut pixmap,
                    &world,
                    &effects,
                    &text,
                    theme,
                    None,
                    Some(&hud),
                );
                emit_frame(&pixmap, &mut frame_idx);
            }
        }
    }

    drop(stdin);
    let status = ffmpeg.wait().expect("ffmpeg wait failed");
    assert!(status.success(), "ffmpeg video encode failed");

    let total_sec = frame_idx as f64 / FPS as f64;
    println!(
        "Synthesizing 48kHz stereo ASMR Kalimba audio ({:.2}s, {} events)...",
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
        if let SimEvent::BrickHit {
            x,
            y,
            remaining_hp,
            max_hp,
            destroyed,
            ..
        } = *ev
        {
            let col = brick_color(remaining_hp.max(1), max_hp == 32, theme);
            if destroyed {
                // Find the brick rectangle that just shattered to burst shards from its center.
                if let Some(b) = world.bricks.iter().find(|b| {
                    b.hp == 0 && (b.center().0 - x).abs() < 60.0 && (b.center().1 - y).abs() < 60.0
                }) {
                    fx.spawn_brick_shatter(b, col);
                } else {
                    fx.spawn_hit_sparks(x, y, col, 10);
                }
            } else {
                fx.spawn_hit_sparks(x, y, col, 2);
            }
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
            SimEvent::BrickHit {
                x,
                destroyed,
                in_ceiling,
                ..
            } => {
                let pan = (((x / ARENA_W) * 2.0 - 1.0) * 0.85) as f32;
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
