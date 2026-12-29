//! Authentic mobile Brick Breaker / Ballz 60fps vector renderer (`tiny-skia`).
//!
//! Renders a clean native-game UI (`SCORE`, `STAGE`, `BEST`, 3-star progress bar,
//! pulsing `+1` extra-ball pickup orbs, crisp white dotted aim assist, pearl-white
//! balls with subtle motion trails, shatter shards, and native 3-star `STAGE CLEAR` modal)
//! with zero artificial video telemetry or angle overlays.

use crate::physics::{ARENA_H, ARENA_W, BALL_RADIUS, Brick, FLOOR_Y, GameWorld};
use crate::text::TextRenderer;
use std::f32::consts::{FRAC_PI_2, TAU};
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Theme {
    ObsidianNeon,
    MidnightPrism,
}

#[derive(Clone, Debug)]
pub struct Particle {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub size: f32,
    pub color: (u8, u8, u8),
    pub life: f32,
    pub max_life: f32,
    pub is_confetti: bool,
}

pub struct EffectsState {
    pub particles: Vec<Particle>,
    pub shake: f32,
    pub rng: fastrand::Rng,
}

impl EffectsState {
    pub fn new(seed: u64) -> Self {
        Self {
            particles: Vec::with_capacity(512),
            shake: 0.0,
            rng: fastrand::Rng::with_seed(seed),
        }
    }

    pub fn clear(&mut self) {
        self.particles.clear();
        self.shake = 0.0;
    }

    pub fn spawn_hit_sparks(&mut self, x: f64, y: f64, color: (u8, u8, u8), count: usize) {
        if self.particles.len() > 600 {
            return;
        }
        for _ in 0..count {
            let ang = self.rng.f32() * TAU;
            let spd = 80.0 + self.rng.f32() * 210.0;
            self.particles.push(Particle {
                x: x as f32,
                y: y as f32,
                vx: ang.cos() * spd,
                vy: ang.sin() * spd,
                size: 2.8 + self.rng.f32() * 3.0,
                color,
                life: 0.20 + self.rng.f32() * 0.14,
                max_life: 0.34,
                is_confetti: false,
            });
        }
    }

    pub fn spawn_orb_pickup(&mut self, x: f64, y: f64) {
        for _ in 0..14 {
            let ang = self.rng.f32() * TAU;
            let spd = 110.0 + self.rng.f32() * 220.0;
            self.particles.push(Particle {
                x: x as f32,
                y: y as f32,
                vx: ang.cos() * spd,
                vy: ang.sin() * spd,
                size: 4.0 + self.rng.f32() * 4.0,
                color: (72, 240, 155),
                life: 0.35 + self.rng.f32() * 0.20,
                max_life: 0.55,
                is_confetti: false,
            });
        }
    }

    pub fn spawn_brick_shatter(&mut self, b: &Brick, color: (u8, u8, u8)) {
        let (cx, cy) = b.center();
        self.shake = (self.shake + 1.8).min(5.5);
        for _ in 0..14 {
            let ox = (self.rng.f32() - 0.5) * 64.0;
            let oy = (self.rng.f32() - 0.5) * 52.0;
            let ang = self.rng.f32() * TAU;
            let spd = 140.0 + self.rng.f32() * 380.0;
            self.particles.push(Particle {
                x: cx as f32 + ox,
                y: cy as f32 + oy,
                vx: ang.cos() * spd,
                vy: ang.sin() * spd - 50.0,
                size: 5.0 + self.rng.f32() * 6.5,
                color,
                life: 0.38 + self.rng.f32() * 0.30,
                max_life: 0.68,
                is_confetti: false,
            });
        }
    }

    pub fn spawn_victory_confetti(&mut self) {
        let palette = [
            (255, 86, 120),
            (255, 198, 62),
            (62, 232, 160),
            (64, 212, 255),
            (188, 118, 255),
            (255, 255, 255),
        ];
        self.shake = 5.0;
        for i in 0..130 {
            let x = 80.0 + self.rng.f32() * (ARENA_W as f32 - 160.0);
            let y = 120.0 + self.rng.f32() * 480.0;
            let ang = self.rng.f32() * TAU;
            let spd = 110.0 + self.rng.f32() * 460.0;
            self.particles.push(Particle {
                x,
                y,
                vx: ang.cos() * spd,
                vy: ang.sin() * spd - 170.0,
                size: 6.5 + self.rng.f32() * 8.0,
                color: palette[i % palette.len()],
                life: 1.4 + self.rng.f32() * 1.0,
                max_life: 2.4,
                is_confetti: true,
            });
        }
    }

    pub fn update(&mut self, dt: f32) {
        self.shake = (self.shake - dt * 24.0).max(0.0);
        for p in &mut self.particles {
            p.x += p.vx * dt;
            p.y += p.vy * dt;
            p.vy += if p.is_confetti { 480.0 } else { 380.0 } * dt;
            p.vx *= 0.985;
            p.life -= dt;
        }
        self.particles.retain(|p| p.life > 0.0);
    }
}

pub struct AimGuide<'a> {
    pub ray_points: &'a [(f64, f64)],
    pub pulse: f32,
}

pub struct GameHud {
    pub stage: u32,
    pub best_score: u64,
    pub time_sec: f32,
    pub show_clear_modal: bool,
    pub footer_hint: Option<&'static str>,
}

/// Smooth vibrant Ballz / Swipe Brick Breaker HP color gradient.
pub fn brick_color(hp: u32, is_keystone: bool, theme: Theme) -> (u8, u8, u8) {
    if is_keystone {
        return (255, 206, 56);
    }
    let stops: &[(f32, (u8, u8, u8))] = match theme {
        Theme::ObsidianNeon => &[
            (1.0, (52, 218, 152)),  // Mint Emerald
            (22.0, (44, 198, 236)), // Sky Cyan
            (40.0, (98, 122, 248)), // Periwinkle Indigo
            (58.0, (186, 86, 246)), // Soft Violet
            (72.0, (248, 76, 126)), // Coral Rose
            (84.0, (255, 148, 56)), // Warm Tangerine
        ],
        Theme::MidnightPrism => &[
            (1.0, (56, 230, 132)),
            (25.0, (252, 205, 68)),
            (55.0, (252, 124, 58)),
            (85.0, (248, 66, 114)),
            (115.0, (176, 78, 248)),
        ],
    };

    let h = hp as f32;
    if h <= stops[0].0 {
        return stops[0].1;
    }
    for w in stops.windows(2) {
        let (h0, c0) = w[0];
        let (h1, c1) = w[1];
        if h <= h1 {
            let t = ((h - h0) / (h1 - h0)).clamp(0.0, 1.0);
            return lerp_rgb(c0, c1, t);
        }
    }
    stops.last().unwrap().1
}

#[inline]
fn lerp_rgb(a: (u8, u8, u8), b: (u8, u8, u8), t: f32) -> (u8, u8, u8) {
    (
        (a.0 as f32 + (b.0 as f32 - a.0 as f32) * t).round() as u8,
        (a.1 as f32 + (b.1 as f32 - a.1 as f32) * t).round() as u8,
        (a.2 as f32 + (b.2 as f32 - a.2 as f32) * t).round() as u8,
    )
}

#[inline]
fn brighten(c: (u8, u8, u8), amt: f32) -> (u8, u8, u8) {
    lerp_rgb(c, (255, 255, 255), amt.clamp(0.0, 1.0))
}

#[inline]
fn darken(c: (u8, u8, u8), amt: f32) -> (u8, u8, u8) {
    lerp_rgb(c, (12, 16, 26), amt.clamp(0.0, 1.0))
}

pub fn render_frame(
    pixmap: &mut Pixmap,
    world: &GameWorld,
    effects: &EffectsState,
    text: &TextRenderer,
    theme: Theme,
    aim: Option<&AimGuide<'_>>,
    hud: &GameHud,
) {
    let pw = pixmap.width() as f32;
    let ph = pixmap.height() as f32;
    let is_portrait = ph > pw * 1.3;

    // 1. Sleek matte dark-slate native mobile game backdrop.
    pixmap.fill(Color::from_rgba8(15, 20, 31, 255));

    // Layout: full-bleed mobile playfield (`94%` screen width in portrait!) with authentic top header.
    let (board_x, board_y, scale) = if is_portrait {
        let s = (pw * 0.945 / ARENA_W as f32).min((ph * 0.72) / ARENA_H as f32);
        let bw = ARENA_W as f32 * s;
        let bx = (pw - bw) * 0.5;
        let by = 248.0;
        (bx, by, s)
    } else {
        let s = ((pw - 44.0) / ARENA_W as f32).min((ph - 128.0) / ARENA_H as f32);
        let bw = ARENA_W as f32 * s;
        let bh = ARENA_H as f32 * s;
        ((pw - bw) * 0.5, (ph - bh) * 0.5 + 38.0, s)
    };

    let (shake_x, shake_y) = if effects.shake > 0.1 {
        let t = hud.time_sec * 64.0;
        (
            t.sin() * effects.shake * scale,
            (t * 1.37).cos() * effects.shake * scale,
        )
    } else {
        (0.0, 0.0)
    };

    let ox = board_x + shake_x;
    let oy = board_y + shake_y;
    let bw = ARENA_W as f32 * scale;
    let bh = ARENA_H as f32 * scale;

    // 2. Native game header bar (`SCORE`, `STAGE`, 3-star progress bar, `BEST`)
    draw_game_header(pixmap, world, text, hud, pw, is_portrait, ox, bw);

    // 3. Clean playfield arena surface (no artificial ceiling highlight!).
    fill_rounded_rect(pixmap, ox, oy, bw, bh, 14.0, (20, 26, 40), 255);
    stroke_rounded_rect(pixmap, ox, oy, bw, bh, 14.0, (44, 56, 82), 200, 2.5);

    // Subtle dashed danger line near bottom of brick zone + clean launch floor line.
    let floor_py = oy + FLOOR_Y as f32 * scale;
    let danger_py = oy + (ARENA_H as f32 - 220.0) * scale;
    let mut dash_paint = Paint::default();
    dash_paint.set_color_rgba8(220, 72, 92, 55);
    let mut dx = ox + 16.0;
    while dx < ox + bw - 28.0 {
        if let Some(rect) = Rect::from_xywh(dx, danger_py, 14.0 * scale, 2.0) {
            pixmap.fill_rect(rect, &dash_paint, Transform::identity(), None);
        }
        dx += 28.0 * scale;
    }

    if let Some(rect) = Rect::from_xywh(ox + 12.0, floor_py + 15.0 * scale, bw - 24.0, 2.0) {
        let mut p = Paint::default();
        p.set_color_rgba8(62, 78, 108, 130);
        pixmap.fill_rect(rect, &p, Transform::identity(), None);
    }

    // 4. Authentic green `+1` extra-ball pickup orbs!
    for orb in &world.orbs {
        if orb.collected {
            continue;
        }
        let px = ox + orb.x as f32 * scale;
        let py = oy + orb.y as f32 * scale;
        let pulse = (hud.time_sec * 4.5).sin() * 0.5 + 0.5;
        let outer_r = (17.5 + pulse * 3.5) * scale;
        stroke_circle(
            pixmap,
            px,
            py,
            outer_r,
            (72, 238, 152),
            (175.0 + pulse * 70.0) as u8,
            3.2 * scale,
        );
        fill_circle(pixmap, px, py, 10.5 * scale, (88, 245, 162), 255);
        fill_circle(pixmap, px, py, 4.5 * scale, (235, 255, 245), 255);
    }

    // 5. Rounded game bricks with soft bevel, hit pop, and clean centered numbers.
    for b in &world.bricks {
        if b.hp == 0 {
            continue;
        }
        let base_col = brick_color(b.hp, b.is_keystone, theme);
        let flash = b.hit_flash;
        let col = brighten(base_col, flash * 0.65);
        let top_hi = brighten(col, 0.24);
        let bot_sh = darken(col, 0.30);

        let pop = flash * 2.8 * scale;
        let rx = ox + b.x0 as f32 * scale - pop * 0.5;
        let ry = oy + b.y0 as f32 * scale - pop * 0.5;
        let rw = (b.x1 - b.x0) as f32 * scale + pop;
        let rh = (b.y1 - b.y0) as f32 * scale + pop;
        let rad = 12.0 * scale;

        fill_rounded_rect(pixmap, rx, ry + 3.0 * scale, rw, rh, rad, bot_sh, 255);
        fill_rounded_rect(pixmap, rx, ry, rw, rh - 2.0 * scale, rad, col, 255);
        fill_rounded_rect(
            pixmap,
            rx + 5.0 * scale,
            ry + 3.5 * scale,
            rw - 10.0 * scale,
            (rh * 0.20).max(3.5),
            5.0 * scale,
            top_hi,
            105,
        );

        let hp_str = b.hp.to_string();
        let font_px = if b.hp >= 100 { 31.0 } else { 34.0 } * scale;
        text.draw_centered(
            pixmap,
            rx + rw * 0.5,
            ry + rh * 0.65,
            font_px,
            &hp_str,
            (255, 255, 255),
            Some((14, 18, 30, (1.8 * scale).max(1.0))),
        );
    }

    // 6. Authentic real-game clean white dotted aim line (zero angle numbers!).
    if let Some(guide) = aim {
        draw_real_aim_dots(pixmap, ox, oy, scale, guide);
    }

    // 7. Launch point & clean `×300` ball counter (shows live arrived count as balls zip back!).
    let ly = floor_py;
    let arrived_count = world.balls.iter().filter(|b| !b.active).count();
    let parked_x = if world.shot_active {
        if let Some(nx) = world.next_launch_x {
            ox + nx as f32 * scale
        } else {
            ox + world.launch_x as f32 * scale
        }
    } else {
        ox + world.launch_x as f32 * scale
    };

    let show_floor_orb =
        !world.shot_active || world.balls_to_spawn > 0 || arrived_count > 0 || world.recalling;
    if show_floor_orb {
        let orb_x = if world.balls_to_spawn > 0 && !world.recalling {
            ox + world.launch_x as f32 * scale
        } else {
            parked_x
        };
        fill_circle(
            pixmap,
            orb_x,
            ly,
            BALL_RADIUS as f32 * scale,
            (248, 252, 255),
            255,
        );
    }

    let (counter_x, shown_count) = if world.shot_active && !world.recalling {
        if world.balls_to_spawn > 0 {
            (ox + world.launch_x as f32 * scale, world.balls_to_spawn)
        } else {
            (parked_x, arrived_count)
        }
    } else if world.recalling {
        (parked_x, arrived_count)
    } else {
        (parked_x, world.ball_count)
    };
    if shown_count > 0 {
        let label = format!("×{shown_count}");
        text.draw_centered(
            pixmap,
            counter_x,
            ly + 42.0 * scale,
            27.0 * scale,
            &label,
            (225, 234, 248),
            None,
        );
    }
    if world.bonus_balls_collected > 0 {
        let plus = format!("+{}", world.bonus_balls_collected);
        text.draw_centered(
            pixmap,
            counter_x + 58.0 * scale,
            ly + 42.0 * scale,
            24.0 * scale,
            &plus,
            (84, 242, 158),
            None,
        );
    }

    // 8. Clean pearl-white balls with subtle, natural white motion trails (no sci-fi color swap!).
    for ball in &world.balls {
        if !ball.active {
            continue;
        }
        if !ball.returning && ball.trail_filled > 1 {
            for i in (1..ball.trail_filled).rev() {
                let (tx, ty) = ball.trail[i];
                let frac = 1.0 - (i as f32 / ball.trail_filled as f32);
                let r = (BALL_RADIUS as f32 * (0.45 + frac * 0.45)) * scale;
                let alpha = (frac * frac * 90.0) as u8;
                fill_circle(
                    pixmap,
                    ox + tx as f32 * scale,
                    oy + ty as f32 * scale,
                    r,
                    (220, 235, 255),
                    alpha,
                );
            }
        }
        let bx = ox + ball.x as f32 * scale;
        let by = oy + ball.y as f32 * scale;
        fill_circle(
            pixmap,
            bx,
            by,
            BALL_RADIUS as f32 * scale,
            (250, 253, 255),
            255,
        );
    }

    // 9. Brick shatter shards & celebration confetti.
    for p in &effects.particles {
        let alpha = ((p.life / p.max_life).clamp(0.0, 1.0) * 255.0) as u8;
        let px = ox + p.x * scale;
        let py = oy + p.y * scale;
        let sz = p.size * scale;
        if p.is_confetti {
            fill_rounded_rect(
                pixmap,
                px - sz * 0.6,
                py - sz * 0.35,
                sz * 1.2,
                sz * 0.7,
                2.0,
                p.color,
                alpha,
            );
        } else {
            fill_rounded_rect(
                pixmap,
                px - sz * 0.5,
                py - sz * 0.5,
                sz,
                sz,
                2.5,
                p.color,
                alpha,
            );
        }
    }

    // 10. Minimalist mobile bottom bar (authentic game chrome) or desktop controls hint.
    if is_portrait {
        let tray_y = oy + bh + 46.0;
        // Subtle recall / bottom bar pill just like real Bricks Breaker Quest
        if world.shot_active {
            fill_rounded_rect(
                pixmap,
                pw * 0.5 - 64.0,
                tray_y,
                128.0,
                56.0,
                28.0,
                (28, 36, 54),
                210,
            );
            stroke_rounded_rect(
                pixmap,
                pw * 0.5 - 64.0,
                tray_y,
                128.0,
                56.0,
                28.0,
                (58, 72, 102),
                170,
                2.0,
            );
            // Downward double-chevron recall icon
            draw_recall_icon(pixmap, pw * 0.5, tray_y + 28.0, (168, 184, 212));
        }
    } else if let Some(hint) = hud.footer_hint {
        text.draw_centered(
            pixmap,
            pw * 0.5,
            ph - 16.0,
            16.0,
            hint,
            (130, 148, 178),
            None,
        );
    }

    // 11. Native 3-star `STAGE CLEAR` modal when stage finishes!
    if hud.show_clear_modal {
        let mw = bw * 0.78;
        let mh = 290.0 * scale;
        let mx = ox + (bw - mw) * 0.5;
        let my = oy + bh * 0.34;
        fill_rounded_rect(pixmap, mx, my, mw, mh, 28.0, (18, 24, 38), 240);
        stroke_rounded_rect(pixmap, mx, my, mw, mh, 28.0, (74, 96, 138), 235, 3.5);

        // 3 large golden vector stars!
        let star_y = my + 74.0 * scale;
        let star_gap = 86.0 * scale;
        draw_star(
            pixmap,
            ox + bw * 0.5 - star_gap,
            star_y + 10.0 * scale,
            32.0 * scale,
            (255, 206, 62),
        );
        draw_star(
            pixmap,
            ox + bw * 0.5,
            star_y - 4.0 * scale,
            40.0 * scale,
            (255, 218, 82),
        );
        draw_star(
            pixmap,
            ox + bw * 0.5 + star_gap,
            star_y + 10.0 * scale,
            32.0 * scale,
            (255, 206, 62),
        );

        let stage_title = format!("STAGE {} CLEAR", hud.stage);
        text.draw_centered(
            pixmap,
            ox + bw * 0.5,
            my + 180.0 * scale,
            50.0 * scale,
            &stage_title,
            (255, 255, 255),
            None,
        );
        let score_line = format!("SCORE  {}", format_num(world.score));
        text.draw_centered(
            pixmap,
            ox + bw * 0.5,
            my + 236.0 * scale,
            32.0 * scale,
            &score_line,
            (158, 178, 210),
            None,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_game_header(
    pixmap: &mut Pixmap,
    world: &GameWorld,
    text: &TextRenderer,
    hud: &GameHud,
    pw: f32,
    is_portrait: bool,
    ox: f32,
    bw: f32,
) {
    let pct = (world.clear_pct() / 100.0).clamp(0.0, 1.0) as f32;
    let best = hud.best_score.max(world.score);

    if is_portrait {
        // Subtle pause icon button on top-left
        let btn_x = ox + 36.0;
        let btn_y = 112.0;
        fill_circle(pixmap, btn_x, btn_y, 30.0, (28, 36, 54), 255);
        fill_rounded_rect(
            pixmap,
            btn_x - 10.0,
            btn_y - 12.0,
            7.0,
            24.0,
            3.0,
            (175, 192, 220),
            255,
        );
        fill_rounded_rect(
            pixmap,
            btn_x + 3.0,
            btn_y - 12.0,
            7.0,
            24.0,
            3.0,
            (175, 192, 220),
            255,
        );

        // SCORE (left of center)
        text.draw_centered(
            pixmap,
            ox + 178.0,
            96.0,
            24.0,
            "SCORE",
            (128, 146, 178),
            None,
        );
        text.draw_centered(
            pixmap,
            ox + 178.0,
            138.0,
            38.0,
            &format_num(world.score),
            (248, 252, 255),
            None,
        );

        // STAGE (center)
        let st = format!("STAGE {}", hud.stage);
        text.draw_centered(pixmap, pw * 0.5, 122.0, 44.0, &st, (255, 255, 255), None);

        // BEST (right)
        text.draw_centered(
            pixmap,
            ox + bw - 120.0,
            96.0,
            24.0,
            "BEST",
            (128, 146, 178),
            None,
        );
        text.draw_centered(
            pixmap,
            ox + bw - 120.0,
            138.0,
            38.0,
            &format_num(best),
            (255, 208, 86),
            None,
        );

        // Authentic 3-star stage progress bar right above the playfield!
        let bar_w = bw * 0.56;
        let bar_x = (pw - bar_w) * 0.5;
        let bar_y = 186.0;
        fill_rounded_rect(pixmap, bar_x, bar_y, bar_w, 14.0, 7.0, (28, 36, 54), 255);
        if pct > 0.01 {
            fill_rounded_rect(
                pixmap,
                bar_x,
                bar_y,
                (bar_w * pct).max(14.0),
                14.0,
                7.0,
                (255, 202, 68),
                255,
            );
        }
        for (i, thresh) in [0.33_f32, 0.66, 0.99].iter().enumerate() {
            let sx = bar_x + bar_w * ((i + 1) as f32 / 3.0);
            let lit = pct >= *thresh;
            let col = if lit { (255, 212, 72) } else { (64, 78, 108) };
            draw_star(pixmap, sx, bar_y + 7.0, if lit { 18.0 } else { 15.0 }, col);
        }
    } else {
        // Clean compact desktop top bar
        let st = format!("STAGE {}", hud.stage);
        text.draw_centered(pixmap, pw * 0.5, 42.0, 28.0, &st, (255, 255, 255), None);
        let sc = format!("SCORE  {}", format_num(world.score));
        text.draw_left(pixmap, ox + 4.0, 42.0, 22.0, &sc, (195, 210, 235), 1.0);
        let bs = format!("BEST  {}", format_num(best));
        let bw_txt = text.measure_width(&bs, 22.0);
        text.draw_left(
            pixmap,
            ox + bw - bw_txt - 4.0,
            42.0,
            22.0,
            &bs,
            (255, 208, 86),
            1.0,
        );
    }
}

/// Authentic mobile-game pure-white soft-fading dotted aim assist line.
fn draw_real_aim_dots(pixmap: &mut Pixmap, ox: f32, oy: f32, scale: f32, guide: &AimGuide<'_>) {
    if guide.ray_points.len() < 2 {
        return;
    }
    let step = 30.0_f64;
    let max_visible_dist = 1850.0_f64;
    let mut accum_dist = 0.0_f64;
    let anim_offset = (guide.pulse as f64 * 48.0) % step;

    for seg in guide.ray_points.windows(2) {
        let (x0, y0) = seg[0];
        let (x1, y1) = seg[1];
        let seg_len = (x1 - x0).hypot(y1 - y0);
        if seg_len < 1.0 {
            continue;
        }
        let mut d = if accum_dist == 0.0 {
            24.0 + anim_offset * 0.5
        } else {
            step - ((accum_dist - anim_offset * 0.5).rem_euclid(step))
        };
        while d < seg_len {
            let total_d = accum_dist + d;
            if total_d > max_visible_dist {
                return;
            }
            let t = d / seg_len;
            let sx = ox + (x0 + (x1 - x0) * t) as f32 * scale;
            let sy = oy + (y0 + (y1 - y0) * t) as f32 * scale;
            let fade = (1.0 - (total_d / max_visible_dist) as f32).clamp(0.0, 1.0);
            let alpha = (fade * fade * 225.0) as u8;
            let r = (4.2 + fade * 2.4) * scale;
            fill_circle(pixmap, sx, sy, r, (245, 250, 255), alpha);
            d += step;
        }
        accum_dist += seg_len;
        if accum_dist > max_visible_dist {
            break;
        }
    }
}

fn draw_star(pixmap: &mut Pixmap, cx: f32, cy: f32, outer_r: f32, color: (u8, u8, u8)) {
    let inner_r = outer_r * 0.44;
    let mut pb = PathBuilder::new();
    for i in 0..10 {
        let ang = -FRAC_PI_2 + (i as f32) * (TAU / 10.0);
        let r = if i % 2 == 0 { outer_r } else { inner_r };
        let x = cx + ang.cos() * r;
        let y = cy + ang.sin() * r;
        if i == 0 {
            pb.move_to(x, y);
        } else {
            pb.line_to(x, y);
        }
    }
    pb.close();
    if let Some(path) = pb.finish() {
        let mut paint = Paint {
            anti_alias: true,
            ..Default::default()
        };
        paint.set_color_rgba8(color.0, color.1, color.2, 255);
        pixmap.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
}

fn draw_recall_icon(pixmap: &mut Pixmap, cx: f32, cy: f32, color: (u8, u8, u8)) {
    for dy in [-6.0_f32, 6.0] {
        let mut pb = PathBuilder::new();
        pb.move_to(cx - 14.0, cy + dy - 5.0);
        pb.line_to(cx, cy + dy + 6.0);
        pb.line_to(cx + 14.0, cy + dy - 5.0);
        if let Some(path) = pb.finish() {
            let mut paint = Paint {
                anti_alias: true,
                ..Default::default()
            };
            paint.set_color_rgba8(color.0, color.1, color.2, 230);
            let stroke = Stroke {
                width: 4.0,
                ..Stroke::default()
            };
            pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
        }
    }
}

fn format_num(n: u64) -> String {
    let s = n.to_string();
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, &b) in bytes.iter().enumerate() {
        if i > 0 && (bytes.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(b as char);
    }
    out
}

fn fill_circle(pixmap: &mut Pixmap, cx: f32, cy: f32, r: f32, color: (u8, u8, u8), alpha: u8) {
    if r <= 0.3 || alpha == 0 {
        return;
    }
    if let Some(path) = PathBuilder::from_circle(cx, cy, r) {
        let mut paint = Paint {
            anti_alias: true,
            ..Default::default()
        };
        paint.set_color_rgba8(color.0, color.1, color.2, alpha);
        pixmap.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
}

fn stroke_circle(
    pixmap: &mut Pixmap,
    cx: f32,
    cy: f32,
    r: f32,
    color: (u8, u8, u8),
    alpha: u8,
    width: f32,
) {
    if r <= 0.5 || alpha == 0 {
        return;
    }
    if let Some(path) = PathBuilder::from_circle(cx, cy, r) {
        let mut paint = Paint {
            anti_alias: true,
            ..Default::default()
        };
        paint.set_color_rgba8(color.0, color.1, color.2, alpha);
        let stroke = Stroke {
            width,
            ..Stroke::default()
        };
        pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }
}

fn build_rounded_rect_path(x: f32, y: f32, w: f32, h: f32, radius: f32) -> Option<tiny_skia::Path> {
    if w <= 0.5 || h <= 0.5 {
        return None;
    }
    let r = radius.min(w * 0.5).min(h * 0.5).max(0.0);
    let mut pb = PathBuilder::new();
    let k = 0.552_284_8 * r;
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

#[allow(clippy::too_many_arguments)]
fn fill_rounded_rect(
    pixmap: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    color: (u8, u8, u8),
    alpha: u8,
) {
    if let Some(path) = build_rounded_rect_path(x, y, w, h, radius) {
        let mut paint = Paint {
            anti_alias: true,
            ..Default::default()
        };
        paint.set_color_rgba8(color.0, color.1, color.2, alpha);
        pixmap.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn stroke_rounded_rect(
    pixmap: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    color: (u8, u8, u8),
    alpha: u8,
    width: f32,
) {
    if let Some(path) = build_rounded_rect_path(x, y, w, h, radius) {
        let mut paint = Paint {
            anti_alias: true,
            ..Default::default()
        };
        paint.set_color_rgba8(color.0, color.1, color.2, alpha);
        let stroke = Stroke {
            width,
            ..Stroke::default()
        };
        pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }
}
