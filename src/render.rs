//! High-contrast 60fps vector renderer (`tiny-skia`) for Obsidian Neon & Candy Pastel themes.
//!
//! Renders glowing rounded bricks with smooth HP color gradients, impact recoil pops,
//! multi-bounce AI laser scanner beams, luminous ball comet trails, shatter shards,
//! screen-shake micro-kicks, and victory rainbow confetti.

use crate::physics::{ARENA_H, ARENA_W, BALL_RADIUS, Brick, FLOOR_Y, GameWorld, TOP_POCKET_H};
use crate::text::TextRenderer;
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
        if self.particles.len() > 650 {
            return;
        }
        for _ in 0..count {
            let ang = self.rng.f32() * std::f32::consts::TAU;
            let spd = 90.0 + self.rng.f32() * 240.0;
            self.particles.push(Particle {
                x: x as f32,
                y: y as f32,
                vx: ang.cos() * spd,
                vy: ang.sin() * spd,
                size: 3.0 + self.rng.f32() * 3.5,
                color,
                life: 0.22 + self.rng.f32() * 0.16,
                max_life: 0.38,
                is_confetti: false,
            });
        }
    }

    pub fn spawn_brick_shatter(&mut self, b: &Brick, color: (u8, u8, u8)) {
        let (cx, cy) = b.center();
        self.shake = (self.shake + 2.8).min(9.5);
        for _ in 0..16 {
            let ox = (self.rng.f32() - 0.5) * 68.0;
            let oy = (self.rng.f32() - 0.5) * 54.0;
            let ang = self.rng.f32() * std::f32::consts::TAU;
            let spd = 160.0 + self.rng.f32() * 440.0;
            self.particles.push(Particle {
                x: cx as f32 + ox,
                y: cy as f32 + oy,
                vx: ang.cos() * spd,
                vy: ang.sin() * spd - 60.0,
                size: 5.5 + self.rng.f32() * 7.5,
                color,
                life: 0.42 + self.rng.f32() * 0.34,
                max_life: 0.76,
                is_confetti: false,
            });
        }
    }

    pub fn spawn_victory_confetti(&mut self) {
        let palette = [
            (255, 75, 115),
            (255, 185, 45),
            (46, 232, 155),
            (40, 215, 255),
            (180, 105, 255),
            (255, 255, 255),
        ];
        self.shake = 10.0;
        for i in 0..160 {
            let x = 80.0 + self.rng.f32() * (ARENA_W as f32 - 160.0);
            let y = 120.0 + self.rng.f32() * 520.0;
            let ang = self.rng.f32() * std::f32::consts::TAU;
            let spd = 120.0 + self.rng.f32() * 520.0;
            self.particles.push(Particle {
                x,
                y,
                vx: ang.cos() * spd,
                vy: ang.sin() * spd - 190.0,
                size: 7.0 + self.rng.f32() * 9.0,
                color: palette[i % palette.len()],
                life: 1.5 + self.rng.f32() * 1.1,
                max_life: 2.6,
                is_confetti: true,
            });
        }
    }

    pub fn update(&mut self, dt: f32) {
        self.shake = (self.shake - dt * 28.0).max(0.0);
        for p in &mut self.particles {
            p.x += p.vx * dt;
            p.y += p.vy * dt;
            p.vy += if p.is_confetti { 520.0 } else { 420.0 } * dt;
            p.vx *= 0.985;
            p.life -= dt;
        }
        self.particles.retain(|p| p.life > 0.0);
    }
}

pub struct LaserOverlay<'a> {
    pub ray_points: &'a [(f64, f64)],
    pub locked: bool,
    pub pulse: f32,
}

pub struct HudOverlay<'a> {
    pub title: &'a str,
    pub subtitle: &'a str,
    pub badge_text: Option<&'a str>,
    pub badge_color: (u8, u8, u8),
    pub footer_left: &'a str,
    pub footer_right: &'a str,
    pub banner: Option<(&'a str, &'a str, (u8, u8, u8))>,
    pub time_sec: f32,
}

/// Smooth vibrant Ballz/Neon HP color gradient.
pub fn brick_color(hp: u32, is_keystone: bool, theme: Theme) -> (u8, u8, u8) {
    if is_keystone {
        return (255, 210, 48); // Radiant gold lock brick!
    }
    let stops: &[(f32, (u8, u8, u8))] = match theme {
        Theme::ObsidianNeon => &[
            (1.0, (46, 238, 160)),  // Mint Emerald (low HP)
            (22.0, (34, 214, 244)), // Electric Cyan
            (40.0, (99, 118, 255)), // Electric Indigo
            (58.0, (196, 72, 255)), // Neon Violet
            (72.0, (255, 56, 122)), // Hot Coral-Magenta
            (84.0, (255, 148, 42)), // Blazing Solar Orange (core HP!)
        ],
        Theme::MidnightPrism => &[
            (1.0, (56, 239, 125)),
            (25.0, (255, 210, 60)),
            (55.0, (255, 120, 50)),
            (85.0, (255, 52, 108)),
            (115.0, (175, 65, 255)),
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
    lerp_rgb(c, (10, 14, 24), amt.clamp(0.0, 1.0))
}

#[allow(clippy::too_many_arguments)]
pub fn render_frame(
    pixmap: &mut Pixmap,
    world: &GameWorld,
    effects: &EffectsState,
    text: &TextRenderer,
    theme: Theme,
    laser: Option<&LaserOverlay<'_>>,
    hud: Option<&HudOverlay<'_>>,
) {
    let pw = pixmap.width() as f32;
    let ph = pixmap.height() as f32;

    // 1. Deep obsidian studio backdrop.
    pixmap.fill(Color::from_rgba8(9, 12, 22, 255));

    // Compute centered arena viewport leaving crisp YouTube Shorts header & footer zones.
    let (board_x, board_y, scale) = if ph > pw * 1.3 {
        // 9:16 portrait Short (`1080×1920`): generous 944px wide arena (`87%` width!), clear of UI buttons.
        let s = (pw * 0.875 / ARENA_W as f32).min((ph * 0.64) / ARENA_H as f32);
        let bw = ARENA_W as f32 * s;
        let bx = (pw - bw) * 0.5;
        let by = ph * 0.168;
        (bx, by, s)
    } else {
        // Interactive desktop window.
        let s = ((pw - 56.0) / ARENA_W as f32).min((ph - 135.0) / ARENA_H as f32);
        let bw = ARENA_W as f32 * s;
        let bh = ARENA_H as f32 * s;
        ((pw - bw) * 0.5, (ph - bh) * 0.5 + 34.0, s)
    };

    // Subtle micro screen-shake during massive multi-brick shatters.
    let (shake_x, shake_y) = if effects.shake > 0.1 {
        let t = hud.map(|h| h.time_sec).unwrap_or(0.0) * 67.0;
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

    // 2. Arena frame glow & interior.
    fill_rounded_rect(
        pixmap,
        ox - 8.0,
        oy - 8.0,
        bw + 16.0,
        bh + 16.0,
        24.0,
        (28, 42, 74),
        255,
    );
    fill_rounded_rect(pixmap, ox, oy, bw, bh, 18.0, (14, 19, 34), 255);

    // Subtle top ceiling pocket highlight band (hints at the secret trap zone!).
    fill_rounded_rect(
        pixmap,
        ox + 4.0,
        oy + 4.0,
        bw - 8.0,
        TOP_POCKET_H as f32 * scale - 6.0,
        14.0,
        (20, 32, 58),
        145,
    );

    // Faint vertical grid guide lines for crisp precision aesthetics.
    let mut grid_paint = Paint::default();
    grid_paint.set_color_rgba8(32, 46, 78, 55);
    for col in 1..9 {
        let gx = ox + (col as f32 * 100.0) * scale;
        if let Some(rect) = Rect::from_xywh(gx, oy + 6.0, 1.5, bh - 12.0) {
            pixmap.fill_rect(rect, &grid_paint, Transform::identity(), None);
        }
    }

    // Subtle floor launch line.
    let floor_py = oy + FLOOR_Y as f32 * scale;
    if let Some(rect) = Rect::from_xywh(ox + 18.0, floor_py + 12.0 * scale, bw - 36.0, 2.5) {
        let mut p = Paint::default();
        p.set_color_rgba8(62, 92, 145, 110);
        pixmap.fill_rect(rect, &p, Transform::identity(), None);
    }

    // 3. Draw bricks with bevel, impact flash, and crisp centered HP text!
    let time_s = hud.map(|h| h.time_sec).unwrap_or(0.0);
    for b in &world.bricks {
        if b.hp == 0 {
            continue;
        }
        let base_col = brick_color(b.hp, b.is_keystone, theme);
        let flash = b.hit_flash;
        let col = brighten(base_col, flash * 0.72);
        let top_hi = brighten(col, 0.30);
        let bot_sh = darken(col, 0.35);

        let pop = flash * 3.5 * scale;
        let rx = ox + b.x0 as f32 * scale - pop * 0.5;
        let ry = oy + b.y0 as f32 * scale - pop * 0.5;
        let rw = (b.x1 - b.x0) as f32 * scale + pop;
        let rh = (b.y1 - b.y0) as f32 * scale + pop;
        let rad = 13.0 * scale;

        // Soft danger glow for row 7+ bricks or keystone brick!
        if b.is_keystone {
            let pulse = (time_s * 7.0).sin() * 0.5 + 0.5;
            fill_rounded_rect(
                pixmap,
                rx - 5.0 * scale,
                ry - 5.0 * scale,
                rw + 10.0 * scale,
                rh + 10.0 * scale,
                rad + 4.0,
                (255, 224, 90),
                (65.0 + pulse * 95.0) as u8,
            );
        } else if b.row >= 7 {
            let pulse = (time_s * 8.0).sin() * 0.5 + 0.5;
            fill_rounded_rect(
                pixmap,
                rx - 4.0 * scale,
                ry - 4.0 * scale,
                rw + 8.0 * scale,
                rh + 8.0 * scale,
                rad + 3.0,
                (255, 50, 82),
                (45.0 + pulse * 85.0) as u8,
            );
        }

        // Drop shadow / bottom bevel
        fill_rounded_rect(pixmap, rx, ry + 3.5 * scale, rw, rh, rad, bot_sh, 255);
        // Main vibrant body
        fill_rounded_rect(pixmap, rx, ry, rw, rh - 2.0 * scale, rad, col, 255);
        // Glossy top specular strip
        fill_rounded_rect(
            pixmap,
            rx + 6.0 * scale,
            ry + 4.0 * scale,
            rw - 12.0 * scale,
            (rh * 0.24).max(4.0),
            6.0 * scale,
            top_hi,
            125,
        );

        // Crisp HP number
        let hp_str = b.hp.to_string();
        let font_px = if b.hp >= 100 { 32.0 } else { 35.0 } * scale;
        let text_col = if b.is_keystone {
            (25, 20, 10)
        } else {
            (255, 255, 255)
        };
        let outline_col = if b.is_keystone {
            None
        } else {
            Some((12, 16, 28, (2.2 * scale).max(1.2)))
        };
        text.draw_centered(
            pixmap,
            rx + rw * 0.5,
            ry + rh * 0.65,
            font_px,
            &hp_str,
            text_col,
            outline_col,
        );
    }

    // 4. AI Laser Scanner / Multi-Bounce Preview Ray!
    if let Some(l) = laser {
        draw_laser_ray(pixmap, ox, oy, scale, l);
    }

    // 5. Launch emitter orb + remaining ball counter.
    let lx = ox + world.launch_x as f32 * scale;
    let ly = floor_py;
    fill_circle(pixmap, lx, ly, 19.0 * scale, (34, 211, 238), 65);
    fill_circle(pixmap, lx, ly, 12.0 * scale, (220, 248, 255), 255);
    fill_circle(pixmap, lx, ly, 6.5 * scale, (255, 255, 255), 255);

    let shown_count = if world.victory {
        0
    } else if world.shot_active {
        world.balls_to_spawn
    } else {
        world.ball_count
    };
    if shown_count > 0 {
        let label = format!("×{shown_count}");
        text.draw_centered(
            pixmap,
            lx,
            ly + 38.0 * scale,
            26.0 * scale,
            &label,
            (165, 243, 252),
            Some((8, 12, 22, 2.0)),
        );
    }

    // 6. Luminous balls + silky comet trails!
    for ball in &world.balls {
        if !ball.active {
            continue;
        }
        // Comet tail (drawn oldest → newest)
        if !ball.returning && ball.trail_filled > 1 {
            for i in (1..ball.trail_filled).rev() {
                let (tx, ty) = ball.trail[i];
                let frac = 1.0 - (i as f32 / ball.trail_filled as f32);
                let r = (BALL_RADIUS as f32 * (0.42 + frac * 0.56)) * scale;
                let alpha = (frac * frac * 145.0) as u8;
                let col = if ball.entered_ceiling {
                    (255, 215, 75) // Golden comet glow when tearing up the ceiling pocket!
                } else {
                    (56, 225, 255) // Electric cyan comet
                };
                fill_circle(
                    pixmap,
                    ox + tx as f32 * scale,
                    oy + ty as f32 * scale,
                    r,
                    col,
                    alpha,
                );
            }
        }
        let bx = ox + ball.x as f32 * scale;
        let by = oy + ball.y as f32 * scale;
        let halo_col = if ball.entered_ceiling {
            (255, 210, 65)
        } else {
            (40, 215, 255)
        };
        fill_circle(
            pixmap,
            bx,
            by,
            (BALL_RADIUS as f32 * 1.48) * scale,
            halo_col,
            70,
        );
        fill_circle(
            pixmap,
            bx,
            by,
            BALL_RADIUS as f32 * scale,
            (245, 252, 255),
            255,
        );
    }

    // 7. Shatter shards & rainbow victory confetti!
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

    // 8. Crisp HUD / Hook Header & Footer (safe zone for Shorts/Reels!).
    if let Some(h) = hud {
        let is_portrait = ph > pw * 1.3;
        if is_portrait {
            // Top bold hook header (`y = 0..310`)
            text.draw_centered(
                pixmap,
                pw * 0.5,
                148.0,
                64.0,
                h.title,
                (255, 255, 255),
                Some((6, 10, 18, 4.5)),
            );
            text.draw_centered(
                pixmap,
                pw * 0.5,
                214.0,
                38.0,
                h.subtitle,
                (125, 235, 255),
                Some((6, 10, 18, 3.0)),
            );

            // Live AI status pill above arena (`y = 240..298`)
            if let Some(badge) = h.badge_text {
                let bw_pill = (text.measure_width(badge, 32.0) + 56.0).clamp(260.0, 880.0);
                let px_pill = (pw - bw_pill) * 0.5;
                fill_rounded_rect(
                    pixmap,
                    px_pill,
                    242.0,
                    bw_pill,
                    56.0,
                    28.0,
                    darken(h.badge_color, 0.72),
                    240,
                );
                stroke_rounded_rect(
                    pixmap,
                    px_pill,
                    242.0,
                    bw_pill,
                    56.0,
                    28.0,
                    h.badge_color,
                    235,
                    3.0,
                );
                text.draw_centered(
                    pixmap,
                    pw * 0.5,
                    281.0,
                    32.0,
                    badge,
                    brighten(h.badge_color, 0.45),
                    Some((8, 12, 20, 2.0)),
                );
            }

            // Bottom telemetry bar (`y = 1585`, strictly inside YouTube Shorts safe zone!)
            let bar_y = oy + bh + 30.0;
            fill_rounded_rect(pixmap, ox, bar_y, bw, 82.0, 20.0, (18, 26, 46), 235);
            stroke_rounded_rect(pixmap, ox, bar_y, bw, 82.0, 20.0, (48, 72, 118), 180, 2.0);
            text.draw_centered(
                pixmap,
                ox + bw * 0.27,
                bar_y + 53.0,
                34.0,
                h.footer_left,
                (255, 224, 102),
                Some((8, 12, 20, 2.2)),
            );
            text.draw_centered(
                pixmap,
                ox + bw * 0.73,
                bar_y + 53.0,
                34.0,
                h.footer_right,
                (110, 245, 200),
                Some((8, 12, 20, 2.2)),
            );

            // Progress bar directly under telemetry pill
            let prog_y = bar_y + 98.0;
            let pct = (world.clear_pct() / 100.0).clamp(0.0, 1.0) as f32;
            fill_rounded_rect(pixmap, ox, prog_y, bw, 16.0, 8.0, (22, 32, 54), 255);
            if pct > 0.01 {
                let fill_col = lerp_rgb((34, 211, 238), (46, 235, 157), pct);
                fill_rounded_rect(
                    pixmap,
                    ox,
                    prog_y,
                    (bw * pct).max(16.0),
                    16.0,
                    8.0,
                    fill_col,
                    255,
                );
            }
        } else {
            // Compact desktop top bar
            text.draw_centered(
                pixmap,
                pw * 0.5,
                40.0,
                28.0,
                h.title,
                (255, 255, 255),
                Some((6, 10, 18, 2.0)),
            );
            text.draw_centered(
                pixmap,
                pw * 0.5,
                68.0,
                19.0,
                h.subtitle,
                (125, 235, 255),
                None,
            );
        }

        // Victory / Event Center Banner!
        if let Some((big, small, accent)) = h.banner {
            let bw_ban = bw * 0.88;
            let bh_ban = 195.0 * scale;
            let bx_ban = ox + (bw - bw_ban) * 0.5;
            let by_ban = oy + bh * 0.40;
            fill_rounded_rect(
                pixmap,
                bx_ban,
                by_ban,
                bw_ban,
                bh_ban,
                26.0,
                (10, 15, 28),
                232,
            );
            stroke_rounded_rect(
                pixmap, bx_ban, by_ban, bw_ban, bh_ban, 26.0, accent, 255, 4.5,
            );
            text.draw_centered(
                pixmap,
                ox + bw * 0.5,
                by_ban + bh_ban * 0.48,
                58.0 * scale,
                big,
                brighten(accent, 0.35),
                Some((6, 10, 18, 3.5)),
            );
            text.draw_centered(
                pixmap,
                ox + bw * 0.5,
                by_ban + bh_ban * 0.80,
                32.0 * scale,
                small,
                (235, 244, 255),
                Some((6, 10, 18, 2.0)),
            );
        }
    }
}

fn draw_laser_ray(pixmap: &mut Pixmap, ox: f32, oy: f32, scale: f32, laser: &LaserOverlay<'_>) {
    if laser.ray_points.len() < 2 {
        return;
    }
    let main_col = if laser.locked {
        (255, 224, 72) // Locked golden-white beam!
    } else {
        (45, 228, 255) // Cyan radar scan beam!
    };

    let mut pb = PathBuilder::new();
    for (i, &(x, y)) in laser.ray_points.iter().enumerate() {
        let sx = ox + x as f32 * scale;
        let sy = oy + y as f32 * scale;
        if i == 0 {
            pb.move_to(sx, sy);
        } else {
            pb.line_to(sx, sy);
        }
    }
    if let Some(path) = pb.finish() {
        // Outer neon glow
        let mut glow = Paint {
            anti_alias: true,
            ..Default::default()
        };
        glow.set_color_rgba8(
            main_col.0,
            main_col.1,
            main_col.2,
            if laser.locked { 95 } else { 52 },
        );
        let stroke_glow = Stroke {
            width: (if laser.locked { 12.0 } else { 7.5 }) * scale,
            ..Stroke::default()
        };
        pixmap.stroke_path(&path, &glow, &stroke_glow, Transform::identity(), None);

        // Core crisp laser line
        let mut core = Paint {
            anti_alias: true,
            ..Default::default()
        };
        let core_c = brighten(main_col, if laser.locked { 0.65 } else { 0.3 });
        core.set_color_rgba8(
            core_c.0,
            core_c.1,
            core_c.2,
            if laser.locked { 245 } else { 195 },
        );
        let stroke_core = Stroke {
            width: (if laser.locked { 4.2 } else { 2.6 }) * scale,
            ..Stroke::default()
        };
        pixmap.stroke_path(&path, &core, &stroke_core, Transform::identity(), None);
    }

    // Animated glowing dots along segments + bright bounce nodes!
    for seg in laser.ray_points.windows(2) {
        let (x0, y0) = seg[0];
        let (x1, y1) = seg[1];
        let dist = (x1 - x0).hypot(y1 - y0);
        let step = 36.0;
        let offset = (laser.pulse as f64 * 120.0) % step;
        let mut d = offset;
        while d < dist {
            let t = d / dist.max(1.0);
            let sx = ox + (x0 + (x1 - x0) * t) as f32 * scale;
            let sy = oy + (y0 + (y1 - y0) * t) as f32 * scale;
            fill_circle(
                pixmap,
                sx,
                sy,
                (if laser.locked { 5.2 } else { 3.5 }) * scale,
                (255, 255, 255),
                if laser.locked { 235 } else { 165 },
            );
            d += step;
        }
    }

    for &(x, y) in laser.ray_points.iter().skip(1) {
        let sx = ox + x as f32 * scale;
        let sy = oy + y as f32 * scale;
        fill_circle(pixmap, sx, sy, 9.5 * scale, main_col, 130);
        fill_circle(pixmap, sx, sy, 4.5 * scale, (255, 255, 255), 240);
    }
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
