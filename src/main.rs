mod ai;
mod audio;
mod export;
mod physics;
mod render;
mod text;

use ai::{ShotGoal, find_best_angle, trace_preview_ray};
use export::{ExportPreset, export_short};
use minifb::{Key, KeyRepeat, MouseButton, MouseMode, Window, WindowOptions};
use physics::{ARENA_H, ARENA_W, FLOOR_Y, LevelFactory, SimEvent};
use render::{EffectsState, HudOverlay, LaserOverlay, Theme, brick_color, render_frame};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use text::TextRenderer;
use tiny_skia::Pixmap;

fn main() {
    let args: Vec<String> = std::env::args().collect();

    if args.iter().any(|a| a == "--bench") {
        run_benchmark();
        return;
    }

    if args.iter().any(|a| a == "--render-short") {
        let mut preset = ExportPreset::Vault;
        let mut theme = Theme::ObsidianNeon;
        let mut out = PathBuf::from("brick_breaker_short.mp4");
        for arg in &args {
            if let Some(v) = arg.strip_prefix("--preset=") {
                preset = match v {
                    "razor" => ExportPreset::Razor,
                    _ => ExportPreset::Vault,
                };
            } else if let Some(v) = arg.strip_prefix("--theme=") {
                theme = match v {
                    "prism" => Theme::MidnightPrism,
                    _ => Theme::ObsidianNeon,
                };
            } else if let Some(v) = arg.strip_prefix("--out=") {
                out = PathBuf::from(v);
            }
        }
        export_short(preset, theme, &out);
        return;
    }

    run_interactive();
}

fn run_benchmark() {
    println!("=== Brick Breaker 0.01° Physics AI Benchmark ===");
    let t0 = Instant::now();

    // 1. Showcase Neon Vault 2-shot test
    let mut vault = LevelFactory::neon_vault();
    let s1 = find_best_angle(&vault, ShotGoal::CarveAndSurvive);
    println!(
        "[Neon Vault Shot 1] balls={} angle={:.2}° tested={} dmg={} destroyed={} keystone={} rem={} dur={:.2}s (naive avg={:.0})",
        vault.ball_count,
        s1.best_angle_deg,
        s1.angles_tested,
        s1.best_stats.total_damage,
        s1.best_stats.bricks_destroyed,
        s1.best_stats.keystone_destroyed,
        s1.best_stats.remaining_bricks,
        s1.best_stats.duration_sec,
        s1.naive_avg_damage
    );
    vault.start_shot(s1.best_angle_deg);
    let mut evs = Vec::new();
    for _ in 0..(21 * 60) {
        vault.step_frame(false, &mut evs);
        if !vault.shot_active {
            break;
        }
    }
    vault.ball_count = 220;
    let s2 = find_best_angle(&vault, ShotGoal::MaxClear);
    println!(
        "[Neon Vault Shot 2] balls={} angle={:.2}° tested={} dmg={} destroyed={} ceiling={} rem={} cleared={} dur={:.2}s (naive avg={:.0})",
        vault.ball_count,
        s2.best_angle_deg,
        s2.angles_tested,
        s2.best_stats.total_damage,
        s2.best_stats.bricks_destroyed,
        s2.best_stats.ceiling_entries,
        s2.best_stats.remaining_bricks,
        s2.best_stats.cleared_all,
        s2.best_stats.duration_sec,
        s2.naive_avg_damage
    );

    // 2. Showcase Razor Chimney 1-shot test
    let razor = LevelFactory::razor_chimney();
    let sr = find_best_angle(&razor, ShotGoal::MaxClear);
    println!(
        "[Razor Chimney 1-Shot] balls={} angle={:.2}° tested={} dmg={} destroyed={} ceiling={} rem={} cleared={} dur={:.2}s (naive avg={:.0})",
        razor.ball_count,
        sr.best_angle_deg,
        sr.angles_tested,
        sr.best_stats.total_damage,
        sr.best_stats.bricks_destroyed,
        sr.best_stats.ceiling_entries,
        sr.best_stats.remaining_bricks,
        sr.best_stats.cleared_all,
        sr.best_stats.duration_sec,
        sr.naive_avg_damage
    );

    // 3. 12 Procedural fortress benchmarks
    let mut ai_sum = 0u64;
    let mut naive_sum = 0.0_f64;
    let mut ceiling_traps = 0usize;
    for seed in 1..=12u64 {
        let w = LevelFactory::procedural(seed, 3);
        let r = find_best_angle(&w, ShotGoal::MaxClear);
        ai_sum += r.best_stats.total_damage;
        naive_sum += r.naive_avg_damage;
        if r.best_stats.ceiling_entries >= 10 {
            ceiling_traps += 1;
        }
    }
    println!(
        "[12 Procedural Fortresses] AI avg dmg={:.0} vs Naive avg={:.0} ({:.2}x stronger!), ceiling traps={}/12, elapsed={:.2}s",
        ai_sum as f64 / 12.0,
        naive_sum / 12.0,
        ai_sum as f64 / naive_sum.max(1.0),
        ceiling_traps,
        t0.elapsed().as_secs_f64()
    );
}

fn run_interactive() {
    const WIN_W: usize = 700;
    const WIN_H: usize = 940;

    let mut window = Window::new(
        "Brick Breaker 0.01° AI — [Space] AI/Manual | [N] Next Level | [T] Theme | [R] Restart",
        WIN_W,
        WIN_H,
        WindowOptions::default(),
    )
    .expect("failed to create window");
    window.set_target_fps(60);

    let text = TextRenderer::load();
    let mut pixmap = Pixmap::new(WIN_W as u32, WIN_H as u32).unwrap();
    let mut fb = vec![0u32; WIN_W * WIN_H];

    let mut stage = 1u32;
    let mut seed = 42u64;
    let mut world = LevelFactory::razor_chimney();
    let mut fx = EffectsState::new(seed);
    let mut theme = Theme::ObsidianNeon;
    let mut ai_mode = true;
    let mut locked_angle: Option<f64> = None;
    let mut ai_cooldown = 0.6_f32;
    let mut events = Vec::new();
    let start = Instant::now();

    while window.is_open() && !window.is_key_down(Key::Escape) {
        let t = start.elapsed().as_secs_f32();
        if window.is_key_pressed(Key::Space, KeyRepeat::No) {
            ai_mode = !ai_mode;
            locked_angle = None;
        }
        if window.is_key_pressed(Key::T, KeyRepeat::No) {
            theme = match theme {
                Theme::ObsidianNeon => Theme::MidnightPrism,
                Theme::MidnightPrism => Theme::ObsidianNeon,
            };
        }
        if window.is_key_pressed(Key::R, KeyRepeat::No) {
            world = LevelFactory::razor_chimney();
            fx.clear();
            locked_angle = None;
            ai_cooldown = 0.5;
        }
        if window.is_key_pressed(Key::N, KeyRepeat::No) {
            stage += 1;
            seed = seed.wrapping_add(17);
            world = LevelFactory::procedural(seed, stage);
            fx.clear();
            locked_angle = None;
            ai_cooldown = 0.5;
        }

        let mut manual_angle = 60.0_f64;
        if !world.shot_active {
            if world.victory {
                ai_cooldown -= 1.0 / 60.0;
                if ai_cooldown <= 0.0 {
                    stage += 1;
                    seed = seed.wrapping_add(13);
                    world = LevelFactory::procedural(seed, stage);
                    fx.clear();
                    locked_angle = None;
                    ai_cooldown = 0.6;
                }
            } else if ai_mode {
                if locked_angle.is_none() {
                    let res = find_best_angle(&world, ShotGoal::MaxClear);
                    locked_angle = Some(res.best_angle_deg);
                    ai_cooldown = 0.75;
                } else {
                    ai_cooldown -= 1.0 / 60.0;
                    if ai_cooldown <= 0.0 {
                        world.start_shot(locked_angle.unwrap());
                        locked_angle = None;
                    }
                }
            } else if let Some((mx, my)) = window.get_mouse_pos(MouseMode::Clamp) {
                let s = ((WIN_W as f32 - 56.0) / ARENA_W as f32)
                    .min((WIN_H as f32 - 135.0) / ARENA_H as f32);
                let ox = (WIN_W as f32 - ARENA_W as f32 * s) * 0.5;
                let oy = (WIN_H as f32 - ARENA_H as f32 * s) * 0.5 + 34.0;
                let lx = ox + world.launch_x as f32 * s;
                let ly = oy + FLOOR_Y as f32 * s;
                let dx = (mx - lx) as f64;
                let dy = (ly - my).max(12.0) as f64;
                manual_angle = dy.atan2(dx).to_degrees().clamp(10.0, 170.0);
                if window.get_mouse_down(MouseButton::Left) {
                    world.start_shot(manual_angle);
                }
            }
        } else {
            events.clear();
            world.step_frame(true, &mut events);
            for ev in &events {
                if let SimEvent::BrickHit {
                    x,
                    y,
                    remaining_hp,
                    destroyed,
                    ..
                } = *ev
                {
                    let col = brick_color(remaining_hp.max(1), false, theme);
                    if destroyed {
                        if let Some(b) = world.bricks.iter().find(|b| {
                            b.hp == 0
                                && (b.center().0 - x).abs() < 60.0
                                && (b.center().1 - y).abs() < 60.0
                        }) {
                            fx.spawn_brick_shatter(b, col);
                        }
                    } else {
                        fx.spawn_hit_sparks(x, y, col, 2);
                    }
                } else if matches!(ev, SimEvent::AllCleared) {
                    fx.spawn_victory_confetti();
                    ai_cooldown = 1.8;
                }
            }
        }
        fx.update(1.0 / 60.0);

        let ray_pts;
        let laser = if !world.shot_active && !world.victory {
            let ang = if ai_mode {
                locked_angle.unwrap_or(60.0)
            } else {
                manual_angle
            };
            ray_pts = trace_preview_ray(&world.bricks, world.launch_x, ang, 4, 2800.0);
            Some(LaserOverlay {
                ray_points: &ray_pts,
                locked: ai_mode,
                pulse: t,
            })
        } else {
            None
        };

        let title = if ai_mode {
            format!("0.01° PHYSICS AI  •  STAGE {stage}")
        } else {
            format!("MANUAL AIM ({manual_angle:.1}°)  •  STAGE {stage}")
        };
        let sub = format!(
            "Balls: {}  |  Bricks: {}  |  Hits: {}  |  [Space] AI  [N] Next  [T] Theme",
            world.ball_count,
            world.remaining_bricks(),
            world.total_hits
        );
        let hud = HudOverlay {
            title: &title,
            subtitle: &sub,
            badge_text: None,
            badge_color: (45, 224, 255),
            footer_left: "",
            footer_right: "",
            banner: if world.victory {
                Some(("100% CLEAR!", "Loading next fortress...", (46, 232, 155)))
            } else {
                None
            },
            time_sec: t,
        };
        render_frame(
            &mut pixmap,
            &world,
            &fx,
            &text,
            theme,
            laser.as_ref(),
            Some(&hud),
        );

        let data = pixmap.data();
        for (i, px) in fb.iter_mut().enumerate() {
            let j = i * 4;
            *px = ((data[j] as u32) << 16) | ((data[j + 1] as u32) << 8) | (data[j + 2] as u32);
        }
        window.update_with_buffer(&fb, WIN_W, WIN_H).unwrap();
        std::thread::sleep(Duration::from_millis(2));
    }
}
