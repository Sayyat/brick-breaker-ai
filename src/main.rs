mod ai;
mod audio;
mod export;
mod physics;
mod render;
mod text;

use ai::{ShotGoal, find_best_angle, trace_preview_ray};
use export::export_short;
use minifb::{Key, KeyRepeat, MouseButton, MouseMode, Window, WindowOptions};
use physics::{ARENA_H, ARENA_W, FLOOR_Y, GameWorld, LevelFactory, SimEvent};
use render::{AimGuide, EffectsState, GameHud, Theme, brick_color, render_frame};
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
        let mut theme = Theme::ObsidianNeon;
        let mut out = PathBuf::from("brick_breaker_short.mp4");
        for arg in &args {
            if let Some(v) = arg.strip_prefix("--theme=") {
                theme = match v {
                    "prism" => Theme::MidnightPrism,
                    _ => Theme::ObsidianNeon,
                };
            } else if let Some(v) = arg.strip_prefix("--out=") {
                out = PathBuf::from(v);
            }
        }
        export_short(theme, &out);
        return;
    }

    run_interactive();
}

fn run_benchmark() {
    println!("=== Endless Brick Breaker Physics AI Benchmark ===");
    let t0 = Instant::now();

    let mut world = LevelFactory::endless_all_clear_showcase();
    let r1 = find_best_angle(&world, ShotGoal::MaxClear);
    println!(
        "[Turn {} — {} balls] angle={:.2}° tested={} dmg={} destroyed={} rem={} cleared={} dur={:.2}s",
        world.turn,
        world.active_ball_count(),
        r1.best_angle_deg,
        r1.angles_tested,
        r1.best_stats.total_damage,
        r1.best_stats.bricks_destroyed,
        r1.best_stats.remaining_bricks,
        r1.best_stats.cleared_all,
        r1.best_stats.duration_sec
    );
    world.start_shot(r1.best_angle_deg);
    let mut evs = Vec::new();
    for _ in 0..(21 * 60) {
        world.step_frame(false, &mut evs);
        if !world.shot_active {
            break;
        }
    }
    world.advance_turn();

    let r2 = find_best_angle(&world, ShotGoal::MaxClear);
    println!(
        "[Turn {} — {} balls (x{} All-Clear boost!)] angle={:.2}° tested={} dmg={} destroyed={} ceiling={} rem={} cleared={} dur={:.2}s",
        world.turn,
        world.active_ball_count(),
        world.shot_multiplier,
        r2.best_angle_deg,
        r2.angles_tested,
        r2.best_stats.total_damage,
        r2.best_stats.bricks_destroyed,
        r2.best_stats.ceiling_entries,
        r2.best_stats.remaining_bricks,
        r2.best_stats.cleared_all,
        r2.best_stats.duration_sec
    );

    let mut ai_sum = 0u64;
    let mut naive_sum = 0.0_f64;
    let mut ceiling_traps = 0usize;
    for seed in 1..=12u64 {
        let w = LevelFactory::procedural(seed, 35);
        let r = find_best_angle(&w, ShotGoal::MaxClear);
        ai_sum += r.best_stats.total_damage;
        naive_sum += r.naive_avg_damage;
        if r.best_stats.ceiling_entries >= 10 {
            ceiling_traps += 1;
        }
    }
    println!(
        "[12 Procedural Endless Waves] AI avg dmg={:.0} vs Naive avg={:.0} ({:.2}x stronger!), ceiling traps={}/12, elapsed={:.2}s",
        ai_sum as f64 / 12.0,
        naive_sum / 12.0,
        ai_sum as f64 / naive_sum.max(1.0),
        ceiling_traps,
        t0.elapsed().as_secs_f64()
    );
}

fn run_interactive() {
    const WIN_W: usize = 680;
    const WIN_H: usize = 940;

    let mut window = Window::new(
        "Endless Brick Breaker — [Space] Auto/Manual | [C] Recall | [D] High-Wave Demo | [R] Restart",
        WIN_W,
        WIN_H,
        WindowOptions::default(),
    )
    .expect("failed to create window");
    window.set_target_fps(60);

    let text = TextRenderer::load();
    let mut pixmap = Pixmap::new(WIN_W as u32, WIN_H as u32).unwrap();
    let mut fb = vec![0u32; WIN_W * WIN_H];

    let mut seed = 42u64;
    let mut best_score = 0u64;
    let mut world = GameWorld::new_endless(seed);
    let mut fx = EffectsState::new(seed);
    let mut theme = Theme::ObsidianNeon;
    let mut ai_mode = false;
    let mut locked_angle: Option<f64> = None;
    let mut ai_cooldown = 0.5_f32;
    let mut events = Vec::new();
    let start = Instant::now();

    while window.is_open() && !window.is_key_down(Key::Escape) {
        let t = start.elapsed().as_secs_f32();
        if window.is_key_pressed(Key::Space, KeyRepeat::No) {
            ai_mode = !ai_mode;
            locked_angle = None;
            ai_cooldown = 0.35;
        }
        if window.is_key_pressed(Key::T, KeyRepeat::No) {
            theme = match theme {
                Theme::ObsidianNeon => Theme::MidnightPrism,
                Theme::MidnightPrism => Theme::ObsidianNeon,
            };
        }
        if window.is_key_pressed(Key::C, KeyRepeat::No) && world.shot_active {
            world.trigger_recall();
        }
        if window.is_key_pressed(Key::R, KeyRepeat::No) {
            seed = seed.wrapping_add(17);
            world = GameWorld::new_endless(seed);
            fx.clear();
            locked_angle = None;
        }
        if window.is_key_pressed(Key::D, KeyRepeat::No) {
            world = LevelFactory::endless_all_clear_showcase();
            fx.clear();
            locked_angle = None;
            ai_cooldown = 0.4;
        }

        let mut manual_angle = 60.0_f64;
        if !world.game_over {
            if !world.shot_active {
                world.update_idle_animations(1.0 / 60.0);
                if world.drop_anim >= 1.0 {
                    if ai_mode {
                        if locked_angle.is_none() {
                            let res = find_best_angle(&world, ShotGoal::MaxClear);
                            locked_angle = Some(res.best_angle_deg);
                            ai_cooldown = 0.45;
                        } else {
                            ai_cooldown -= 1.0 / 60.0;
                            if ai_cooldown <= 0.0 {
                                world.start_shot(locked_angle.unwrap());
                                locked_angle = None;
                            }
                        }
                    } else if let Some((mx, my)) = window.get_mouse_pos(MouseMode::Clamp) {
                        let s = ((WIN_W as f32 - 44.0) / ARENA_W as f32)
                            .min((WIN_H as f32 - 122.0) / ARENA_H as f32);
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
                }
            } else {
                events.clear();
                world.step_frame(true, &mut events);
                for ev in &events {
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
                                }
                            } else {
                                fx.spawn_hit_sparks(x, y, col, 2);
                            }
                        }
                        SimEvent::AllCleared => {
                            fx.spawn_all_clear_confetti();
                        }
                        SimEvent::TurnEnded => {
                            best_score = best_score.max(world.score);
                            world.advance_turn();
                        }
                        _ => {}
                    }
                }
            }
        }
        fx.update(1.0 / 60.0);

        let ray_pts;
        let aim = if !world.shot_active && !world.game_over && world.drop_anim >= 1.0 {
            let ang = if ai_mode {
                locked_angle.unwrap_or(60.0)
            } else {
                manual_angle
            };
            ray_pts = trace_preview_ray(&world.bricks, world.launch_x, ang, 3, 2100.0);
            Some(AimGuide {
                ray_points: &ray_pts,
                pulse: t,
            })
        } else {
            None
        };

        let hud = GameHud {
            best_score: best_score.max(world.score),
            time_sec: t,
            footer_hint: Some(if ai_mode {
                "[Space] Mouse Aim  |  [C] Recall  |  [D] ×4 Demo  |  [T] Theme  |  [R] Restart"
            } else {
                "Click to Shoot  |  [Space] Auto-Play  |  [C] Recall  |  [D] ×4 Demo  |  [R] Restart"
            }),
        };
        render_frame(&mut pixmap, &world, &fx, &text, theme, aim.as_ref(), &hud);

        let data = pixmap.data();
        for (i, px) in fb.iter_mut().enumerate() {
            let j = i * 4;
            *px = ((data[j] as u32) << 16) | ((data[j + 1] as u32) << 8) | (data[j + 2] as u32);
        }
        window.update_with_buffer(&fb, WIN_W, WIN_H).unwrap();
        std::thread::sleep(Duration::from_millis(2));
    }
}
