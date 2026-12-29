//! Deterministic swept/substepped Brick Breaker (Ballz) physics engine.
//!
//! Uses `f64` coordinates and 8 substeps per 60Hz frame (`dt = 1/480s`) so
//! `0.01°` AI-discovered launch angles replay bit-for-bit identically between
//! headless AI evaluation and 60fps video rendering.

pub const ARENA_W: f64 = 900.0;
pub const ARENA_H: f64 = 1220.0;
pub const COLS: usize = 9;
pub const CELL_W: f64 = ARENA_W / COLS as f64; // 100.0
pub const CELL_H: f64 = 84.0;
pub const TOP_POCKET_H: f64 = 112.0; // Headroom above row 0
pub const BRICK_PAD_X: f64 = 5.5;
pub const BRICK_PAD_Y: f64 = 5.5;
pub const BRICK_CORNER_R: f64 = 10.0;
pub const BALL_RADIUS: f64 = 10.5;
pub const BALL_SPEED: f64 = 1950.0;
pub const FLOOR_Y: f64 = ARENA_H - BALL_RADIUS - 14.0; // 1195.5
pub const SUBSTEPS: usize = 8;
pub const FRAME_DT: f64 = 1.0 / 60.0;
pub const TRAIL_LEN: usize = 5;

#[derive(Clone, Debug)]
pub struct BonusOrb {
    pub x: f64,
    pub y: f64,
    pub collected: bool,
}

#[derive(Clone, Debug)]
pub struct Brick {
    pub row: usize,
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
    pub hp: u32,
    pub max_hp: u32,
    pub hit_flash: f32, // 0.0..1.0 visual impact glow & micro-scale pop
    pub is_keystone: bool,
}

impl Brick {
    pub fn new(col: usize, row: usize, hp: u32, is_keystone: bool) -> Self {
        let x0 = col as f64 * CELL_W + BRICK_PAD_X;
        let y0 = TOP_POCKET_H + row as f64 * CELL_H + BRICK_PAD_Y;
        let x1 = (col + 1) as f64 * CELL_W - BRICK_PAD_X;
        let y1 = TOP_POCKET_H + (row + 1) as f64 * CELL_H - BRICK_PAD_Y;
        Self {
            row,
            x0,
            y0,
            x1,
            y1,
            hp,
            max_hp: hp,
            hit_flash: 0.0,
            is_keystone,
        }
    }

    #[inline]
    pub fn center(&self) -> (f64, f64) {
        ((self.x0 + self.x1) * 0.5, (self.y0 + self.y1) * 0.5)
    }

    #[inline]
    pub fn is_alive(&self) -> bool {
        self.hp > 0
    }
}

#[derive(Clone, Debug)]
pub struct Ball {
    pub x: f64,
    pub y: f64,
    pub vx: f64,
    pub vy: f64,
    pub active: bool,
    pub returning: bool,
    pub wall_only_bounces: u16,
    pub entered_ceiling: bool,
    pub trail: [(f64, f64); TRAIL_LEN],
    pub trail_filled: usize,
}

impl Ball {
    pub fn launched(x: f64, y: f64, angle_deg: f64) -> Self {
        let rad = angle_deg.to_radians();
        let vx = rad.cos() * BALL_SPEED;
        let vy = -rad.sin() * BALL_SPEED;
        Self {
            x,
            y,
            vx,
            vy,
            active: true,
            returning: false,
            wall_only_bounces: 0,
            entered_ceiling: false,
            trail: [(x, y); TRAIL_LEN],
            trail_filled: 1,
        }
    }

    #[inline]
    pub fn push_trail(&mut self) {
        for i in (1..TRAIL_LEN).rev() {
            self.trail[i] = self.trail[i - 1];
        }
        self.trail[0] = (self.x, self.y);
        if self.trail_filled < TRAIL_LEN {
            self.trail_filled += 1;
        }
    }
}

#[derive(Clone, Debug)]
pub enum SimEvent {
    BallLaunched {
        x: f64,
    },
    OrbCollected {
        x: f64,
        y: f64,
    },
    BrickHit {
        x: f64,
        y: f64,
        remaining_hp: u32,
        max_hp: u32,
        destroyed: bool,
        in_ceiling: bool,
    },
    AllCleared,
}

#[derive(Clone, Debug)]
pub struct VolleyStats {
    pub total_damage: u64,
    pub bricks_destroyed: u32,
    pub remaining_bricks: u32,
    pub ceiling_entries: u32,
    pub ceiling_hits: u32,
    pub lowest_row_damage: u64,
    pub cleared_all: bool,
    pub duration_sec: f64,
}

#[derive(Clone, Debug)]
pub struct GameWorld {
    pub bricks: Vec<Brick>,
    pub orbs: Vec<BonusOrb>,
    pub balls: Vec<Ball>,
    pub launch_x: f64,
    pub next_launch_x: Option<f64>,
    pub ball_count: usize,
    pub bonus_balls_collected: usize,
    pub balls_to_spawn: usize,
    pub spawn_angle_deg: f64,
    pub spawn_timer: f64,
    pub fire_interval: f64,
    pub shot_elapsed: f64,
    pub total_hits: u64,
    pub score: u64,
    pub shot_hits: u64,
    pub shot_bricks_destroyed: u32,
    pub ceiling_entries: u32,
    pub ceiling_hits: u32,
    pub initial_total_hp: u64,
    pub shot_active: bool,
    pub recalling: bool,
    pub victory: bool,
}

impl GameWorld {
    pub fn from_bricks(bricks: Vec<Brick>, launch_x: f64, ball_count: usize) -> Self {
        Self::from_bricks_and_orbs(bricks, Vec::new(), launch_x, ball_count)
    }

    pub fn from_bricks_and_orbs(
        bricks: Vec<Brick>,
        orbs: Vec<BonusOrb>,
        launch_x: f64,
        ball_count: usize,
    ) -> Self {
        let initial_total_hp: u64 = bricks.iter().map(|b| b.hp as u64).sum();
        Self {
            bricks,
            orbs,
            balls: Vec::with_capacity(ball_count),
            launch_x: launch_x.clamp(48.0, ARENA_W - 48.0),
            next_launch_x: None,
            ball_count,
            bonus_balls_collected: 0,
            balls_to_spawn: 0,
            spawn_angle_deg: 60.0,
            spawn_timer: 0.0,
            fire_interval: Self::fire_interval_for(ball_count),
            shot_elapsed: 0.0,
            total_hits: 0,
            score: 0,
            shot_hits: 0,
            shot_bricks_destroyed: 0,
            ceiling_entries: 0,
            ceiling_hits: 0,
            initial_total_hp,
            shot_active: false,
            recalling: false,
            victory: false,
        }
    }

    pub fn fire_interval_for(ball_count: usize) -> f64 {
        if ball_count >= 200 {
            0.015
        } else if ball_count >= 120 {
            0.022
        } else {
            0.028
        }
    }

    pub fn remaining_bricks(&self) -> usize {
        self.bricks.iter().filter(|b| b.is_alive()).count()
    }

    pub fn remaining_hp(&self) -> u64 {
        self.bricks.iter().map(|b| b.hp as u64).sum()
    }

    pub fn clear_pct(&self) -> f64 {
        if self.initial_total_hp == 0 {
            return 100.0;
        }
        let rem = self.remaining_hp();
        ((self.initial_total_hp.saturating_sub(rem)) as f64 / self.initial_total_hp as f64) * 100.0
    }

    pub fn start_shot(&mut self, angle_deg: f64) {
        self.balls.clear();
        self.next_launch_x = None;
        self.balls_to_spawn = self.ball_count;
        self.spawn_angle_deg = angle_deg.clamp(8.0, 172.0);
        self.fire_interval = Self::fire_interval_for(self.ball_count);
        self.spawn_timer = 0.0;
        self.shot_elapsed = 0.0;
        self.shot_hits = 0;
        self.shot_bricks_destroyed = 0;
        self.ceiling_entries = 0;
        self.ceiling_hits = 0;
        self.shot_active = true;
        self.recalling = false;
    }

    /// Advances the simulation by one 60Hz frame (`FRAME_DT`), optionally
    /// collecting events and updating visual trails/flashes.
    pub fn step_frame(&mut self, record_visuals: bool, events: &mut Vec<SimEvent>) {
        if !self.shot_active {
            if record_visuals {
                for b in &mut self.bricks {
                    b.hit_flash = (b.hit_flash - 0.10).max(0.0);
                }
            }
            return;
        }

        if record_visuals {
            for b in &mut self.bricks {
                b.hit_flash = (b.hit_flash - 0.14).max(0.0);
            }
        }

        let dt_sub = FRAME_DT / SUBSTEPS as f64;
        for _ in 0..SUBSTEPS {
            self.step_sub(dt_sub, record_visuals, events);
            if !self.shot_active {
                break;
            }
        }

        if record_visuals {
            for ball in &mut self.balls {
                if ball.active {
                    ball.push_trail();
                }
            }
        }
    }

    fn step_sub(&mut self, dt: f64, record_events: bool, events: &mut Vec<SimEvent>) {
        self.shot_elapsed += dt;

        // Spawn queued balls in a tight, rhythmic stream.
        if self.balls_to_spawn > 0 {
            self.spawn_timer -= dt;
            if self.spawn_timer <= 0.0 {
                self.balls
                    .push(Ball::launched(self.launch_x, FLOOR_Y, self.spawn_angle_deg));
                self.balls_to_spawn -= 1;
                self.spawn_timer += self.fire_interval;
                if record_events {
                    events.push(SimEvent::BallLaunched { x: self.launch_x });
                }
            }
        }

        let mut any_flying = self.balls_to_spawn > 0;
        let target_x = self.next_launch_x.unwrap_or(self.launch_x);

        // Smooth magnetic return when all bricks are cleared (authentic Ballz zip-back!).
        if self.recalling {
            for ball in &mut self.balls {
                if !ball.active {
                    continue;
                }
                let dx = target_x - ball.x;
                let dy = FLOOR_Y - ball.y;
                let dist = dx.hypot(dy);
                let step = 2_800.0 * dt;
                if dist <= step {
                    ball.x = target_x;
                    ball.y = FLOOR_Y;
                    ball.active = false;
                } else {
                    ball.x += (dx / dist) * step;
                    ball.y += (dy / dist) * step;
                    any_flying = true;
                }
            }
            if !any_flying {
                self.shot_active = false;
                self.recalling = false;
                self.launch_x = target_x;
                if self.bonus_balls_collected > 0 {
                    self.ball_count += self.bonus_balls_collected;
                    self.bonus_balls_collected = 0;
                }
                self.balls.clear();
            }
            return;
        }

        // Fast-recall guard if a shot runs extraordinarily long.
        let force_recall = self.shot_elapsed > 19.5;

        for ball in &mut self.balls {
            if !ball.active {
                continue;
            }

            if ball.returning {
                let dx = target_x - ball.x;
                let step = 1400.0 * dt;
                if dx.abs() <= step {
                    ball.x = target_x;
                    ball.active = false;
                } else {
                    ball.x += dx.signum() * step;
                    any_flying = true;
                }
                continue;
            }

            if force_recall {
                ball.vy = ball.vy.abs().max(BALL_SPEED * 0.85);
                let norm = (ball.vx * ball.vx + ball.vy * ball.vy).sqrt();
                ball.vx = ball.vx / norm * BALL_SPEED;
                ball.vy = ball.vy / norm * BALL_SPEED;
            }

            any_flying = true;
            ball.x += ball.vx * dt;
            ball.y += ball.vy * dt;

            // Track whether ball reached the open ceiling pocket.
            if !ball.entered_ceiling && ball.y < TOP_POCKET_H {
                ball.entered_ceiling = true;
                self.ceiling_entries += 1;
            }

            // Left / right arena wall bounce.
            if ball.x < BALL_RADIUS {
                ball.x = BALL_RADIUS;
                if ball.vx < 0.0 {
                    ball.vx = -ball.vx;
                    ball.wall_only_bounces = ball.wall_only_bounces.saturating_add(1);
                }
            } else if ball.x > ARENA_W - BALL_RADIUS {
                ball.x = ARENA_W - BALL_RADIUS;
                if ball.vx > 0.0 {
                    ball.vx = -ball.vx;
                    ball.wall_only_bounces = ball.wall_only_bounces.saturating_add(1);
                }
            }

            // Top ceiling bounce.
            if ball.y < BALL_RADIUS {
                ball.y = BALL_RADIUS;
                if ball.vy < 0.0 {
                    ball.vy = -ball.vy;
                    if !ball.entered_ceiling {
                        ball.entered_ceiling = true;
                        self.ceiling_entries += 1;
                    }
                    ball.wall_only_bounces = ball.wall_only_bounces.saturating_add(1);
                }
            }

            // Prevent near-horizontal infinite wall bounce loops.
            if ball.wall_only_bounces >= 5 && ball.vy.abs() < BALL_SPEED * 0.14 {
                ball.vy += BALL_SPEED * 0.22;
                let norm = (ball.vx * ball.vx + ball.vy * ball.vy).sqrt();
                ball.vx = ball.vx / norm * BALL_SPEED;
                ball.vy = ball.vy / norm * BALL_SPEED;
                ball.wall_only_bounces = 0;
            }

            // Bottom floor catch.
            if ball.y >= FLOOR_Y && ball.vy > 0.0 {
                ball.y = FLOOR_Y;
                ball.vx = 0.0;
                ball.vy = 0.0;
                let clamped = ball.x.clamp(48.0, ARENA_W - 48.0);
                if self.next_launch_x.is_none() {
                    self.next_launch_x = Some(clamped);
                }
                ball.returning = true;
                continue;
            }

            // Collect green `+1` extra-ball pickup orbs on contact (non-blocking pass-through!).
            for orb in &mut self.orbs {
                if orb.collected {
                    continue;
                }
                let d_sq = (ball.x - orb.x).powi(2) + (ball.y - orb.y).powi(2);
                if d_sq <= (BALL_RADIUS + 18.0).powi(2) {
                    orb.collected = true;
                    self.bonus_balls_collected += 1;
                    if record_events {
                        events.push(SimEvent::OrbCollected { x: orb.x, y: orb.y });
                    }
                }
            }

            // Brick collision resolution via shared deterministic helper (bit-exact with preview ray!).
            if let Some((idx, cx, cy)) = resolve_ball_brick_bounce(ball, &self.bricks) {
                let brick = &mut self.bricks[idx];
                ball.wall_only_bounces = 0;

                brick.hp = brick.hp.saturating_sub(1);
                brick.hit_flash = 1.0;
                self.total_hits += 1;
                self.score += 10;
                self.shot_hits += 1;
                let in_ceiling = ball.entered_ceiling || ball.y < TOP_POCKET_H + CELL_H;
                if in_ceiling {
                    self.ceiling_hits += 1;
                }
                let destroyed = brick.hp == 0;
                if destroyed {
                    self.shot_bricks_destroyed += 1;
                    self.score += 50;
                }
                if record_events {
                    events.push(SimEvent::BrickHit {
                        x: cx,
                        y: cy,
                        remaining_hp: brick.hp,
                        max_hp: brick.max_hp,
                        destroyed,
                        in_ceiling,
                    });
                }
            }
        }

        // Trigger victory when the very last brick shatters — in live/visual mode, smoothly
        // zip all remaining flying balls back down to the floor instead of freezing mid-air!
        if !self.victory && self.bricks.iter().all(|b| b.hp == 0) {
            self.victory = true;
            self.balls_to_spawn = 0;
            if record_events {
                events.push(SimEvent::AllCleared);
                self.recalling = true;
            } else {
                self.shot_active = false;
                if let Some(nx) = self.next_launch_x {
                    self.launch_x = nx;
                }
            }
            return;
        }

        if !any_flying {
            self.shot_active = false;
            if let Some(nx) = self.next_launch_x {
                self.launch_x = nx;
            }
            if self.bonus_balls_collected > 0 {
                self.ball_count += self.bonus_balls_collected;
                self.bonus_balls_collected = 0;
            }
            self.balls.clear();
        }
    }

    /// Runs a complete volley headlessly and returns rich telemetry for AI scoring.
    pub fn simulate_volley_headless(&self, angle_deg: f64, proxy_balls: usize) -> VolleyStats {
        let mut sim = self.clone();
        sim.ball_count = proxy_balls.max(1);
        let initial_hp = sim.remaining_hp();
        let initial_alive = sim.remaining_bricks() as u32;
        let max_row = sim
            .bricks
            .iter()
            .filter(|b| b.is_alive())
            .map(|b| b.row)
            .max()
            .unwrap_or(0);
        let low_hp_before: u64 = sim
            .bricks
            .iter()
            .filter(|b| b.is_alive() && b.row + 1 >= max_row)
            .map(|b| b.hp as u64)
            .sum();

        sim.start_shot(angle_deg);
        let mut dummy = Vec::new();
        let max_frames = (21.0 * 60.0) as usize;
        for _ in 0..max_frames {
            sim.step_frame(false, &mut dummy);
            if !sim.shot_active {
                break;
            }
        }

        let rem_hp = sim.remaining_hp();
        let rem_alive = sim.remaining_bricks() as u32;
        let low_hp_after: u64 = sim
            .bricks
            .iter()
            .filter(|b| b.is_alive() && b.row + 1 >= max_row)
            .map(|b| b.hp as u64)
            .sum();
        let ceiling_entries = sim.ceiling_entries;

        VolleyStats {
            total_damage: initial_hp.saturating_sub(rem_hp),
            bricks_destroyed: initial_alive.saturating_sub(rem_alive),
            remaining_bricks: rem_alive,
            ceiling_entries,
            ceiling_hits: sim.ceiling_hits,
            lowest_row_damage: low_hp_before.saturating_sub(low_hp_after),
            cleared_all: rem_alive == 0,
            duration_sec: sim.shot_elapsed,
        }
    }
}

/// Exact circle-vs-rounded-rectangle brick bounce shared by live `GameWorld::step_sub`
/// and `ai::trace_preview_ray` so the aiming laser matches fired balls bit-for-bit!
pub fn resolve_ball_brick_bounce(ball: &mut Ball, bricks: &[Brick]) -> Option<(usize, f64, f64)> {
    let mut hit_idx: Option<(usize, f64, f64, f64, f64, f64)> = None;
    let eff_r = BALL_RADIUS + BRICK_CORNER_R;
    let r_sq = eff_r * eff_r;
    for (idx, brick) in bricks.iter().enumerate() {
        if brick.hp == 0 {
            continue;
        }
        if ball.x + BALL_RADIUS < brick.x0
            || ball.x - BALL_RADIUS > brick.x1
            || ball.y + BALL_RADIUS < brick.y0
            || ball.y - BALL_RADIUS > brick.y1
        {
            continue;
        }
        let ix0 = brick.x0 + BRICK_CORNER_R;
        let ix1 = brick.x1 - BRICK_CORNER_R;
        let iy0 = brick.y0 + BRICK_CORNER_R;
        let iy1 = brick.y1 - BRICK_CORNER_R;
        let cx = ball.x.clamp(ix0, ix1);
        let cy = ball.y.clamp(iy0, iy1);
        let dx = ball.x - cx;
        let dy = ball.y - cy;
        let d_sq = dx * dx + dy * dy;
        if d_sq < r_sq && hit_idx.is_none_or(|(_, _, _, _, _, best_d)| d_sq < best_d) {
            hit_idx = Some((idx, cx, cy, dx, dy, d_sq));
        }
    }

    let (idx, cx, cy, dx, dy, d_sq) = hit_idx?;
    let brick = &bricks[idx];
    let (nx, ny, push) = if d_sq > 1e-9 {
        let dist = d_sq.sqrt();
        (dx / dist, dy / dist, eff_r - dist + 0.05)
    } else {
        let dl = (ball.x - brick.x0).abs();
        let dr = (brick.x1 - ball.x).abs();
        let dt_e = (ball.y - brick.y0).abs();
        let db = (brick.y1 - ball.y).abs();
        let m = dl.min(dr).min(dt_e).min(db);
        if m == dl {
            (-1.0, 0.0, dl + BALL_RADIUS + 0.05)
        } else if m == dr {
            (1.0, 0.0, dr + BALL_RADIUS + 0.05)
        } else if m == dt_e {
            (0.0, -1.0, dt_e + BALL_RADIUS + 0.05)
        } else {
            (0.0, 1.0, db + BALL_RADIUS + 0.05)
        }
    };

    ball.x += nx * push;
    ball.y += ny * push;
    let dot = ball.vx * nx + ball.vy * ny;
    if dot < 0.0 {
        ball.vx -= 2.0 * dot * nx;
        ball.vy -= 2.0 * dot * ny;
        let norm = (ball.vx * ball.vx + ball.vy * ball.vy).sqrt();
        if norm > 1e-9 {
            ball.vx = ball.vx / norm * BALL_SPEED;
            ball.vy = ball.vy / norm * BALL_SPEED;
        }
    }
    Some((idx, cx, cy))
}

/// Curated & procedural fortress levels designed for dramatic ceiling-trap shots.
pub struct LevelFactory;

impl LevelFactory {
    /// Showcase Viral Short #1: **"The Neon Vault"**
    ///
    /// A packed, vibrant 9-column neon fortress sealed across the top with a
    /// narrow right-side chimney locked by a glowing keystone brick, plus
    /// urgent bottom danger bricks.
    /// - Shot 1 (95 balls): Carves open the secret side chimney + saves the bottom danger row.
    /// - Shot 2 (220 balls): AI scans 2,000+ angles down to `0.01°`, threads the needle into
    ///   the open ceiling pocket, and triggers a full 100% board-clearing kalimba avalanche!
    pub fn neon_vault() -> GameWorld {
        let mut bricks = Vec::new();
        let mut add = |col: usize, row: usize, hp: u32, keystone: bool| {
            bricks.push(Brick::new(col, row, hp, keystone));
        };

        // Row 0 (ceiling roof): cols 0..=7 solid fortress roof, col 8 is open chimney entrance!
        let roof_hps = [135, 165, 185, 210, 220, 200, 175, 145];
        for (c, &hp) in roof_hps.iter().enumerate() {
            add(c, 0, hp, false);
        }

        // Row 1: dense upper vault; col 8 has a narrow lower-HP lock brick (keystone) sealing the chimney.
        let r1 = [140, 180, 215, 240, 250, 230, 195, 160];
        for (c, &hp) in r1.iter().enumerate() {
            add(c, 1, hp, false);
        }
        add(8, 1, 32, true); // Keystone lock inside the right chimney!

        // Row 2: inner core with dramatic jewel symmetry (col 8 open chimney corridor).
        let r2 = [130, 170, 220, 260, 275, 250, 210, 165];
        for (c, &hp) in r2.iter().enumerate() {
            add(c, 2, hp, false);
        }

        // Row 3: high-value diamond core + chimney lip at col 7.
        let r3 = [120, 165, 210, 265, 280, 255, 205, 155];
        for (c, &hp) in r3.iter().enumerate() {
            add(c, 3, hp, false);
        }

        // Row 4: mid-fortress wall with a subtle central arch.
        for c in [0, 1, 2, 3, 5, 6, 7] {
            let hp = 115 + (3usize.abs_diff(c) as u32) * 18 + if c == 3 || c == 5 { 65 } else { 0 };
            add(c, 4, hp, false);
        }

        // Row 5: flanking bastions framing the chimney path.
        for c in [0, 1, 2, 6, 7] {
            let hp = 110 + if c == 2 || c == 6 { 55 } else { 20 };
            add(c, 5, hp, false);
        }

        // Row 6: lower pillars.
        for c in [1, 2, 4, 6] {
            add(c, 6, 95 + (c as u32) * 12, false);
        }

        // Row 7: bottom DANGER blocks (visual tension right above the floor!).
        add(2, 7, 68, false);
        add(4, 7, 74, false);
        add(6, 7, 64, false);

        GameWorld::from_bricks(bricks, 320.0, 95)
    }

    /// Showcase 1-Shot Viral Short #1: **"The Razor Chimney"**
    ///
    /// A glowing 44-brick neon fortress sealed across columns `0..=7` with ONLY a single
    /// razor-thin right-wall chimney into the open ceiling pocket. Our `0.01°` AI discovers
    /// the exact bank-shot angle that sends 260 balls behind the ceiling for a 100% wipe!
    pub fn razor_chimney() -> GameWorld {
        let mut bricks = Vec::new();
        let mut add = |col: usize, row: usize, hp: u32| {
            bricks.push(Brick::new(col, row, hp, false));
        };

        // Rows 0..=4: vibrant neon monolith across cols 0..=7 (col 8 is the secret chimney!).
        for row in 0..=4 {
            for col in 0..=7 {
                // Hollow diamond core so balls fan out dynamically across every flank!
                if row == 2 && (col == 3 || col == 4) {
                    continue;
                }
                let dist_center = (col as i32 - 4).abs() + (row as i32 - 2).abs();
                let hp = (94 - dist_center * 10).max(24) as u32;
                add(col, row, hp);
            }
        }
        // Row 5: tapered fortress base.
        for col in [1, 2, 3, 4, 5, 6] {
            let hp = 24 + (3usize.abs_diff(col) as u32) * 2;
            add(col, 5, hp);
        }

        // Authentic `+1` extra-ball pickup orbs tucked inside open cells!
        let orb_pos = |col: usize, row: usize| BonusOrb {
            x: (col as f64 + 0.5) * CELL_W,
            y: TOP_POCKET_H + (row as f64 + 0.5) * CELL_H,
            collected: false,
        };
        let orbs = vec![orb_pos(3, 2), orb_pos(4, 2), orb_pos(8, 3), orb_pos(0, 5)];

        GameWorld::from_bricks_and_orbs(bricks, orbs, 250.0, 300)
    }

    /// Procedural fortress for endless play and AI benchmarks.
    pub fn procedural(seed: u64, stage: u32) -> GameWorld {
        let mut rng =
            fastrand::Rng::with_seed(seed ^ ((stage as u64).wrapping_mul(0x9E3779B97F4A7C15)));
        let mut bricks = Vec::new();
        let base_hp = 50 + stage * 22;
        let open_col = if rng.bool() { 0 } else { COLS - 1 };

        for row in 0..7 {
            for col in 0..COLS {
                if col == open_col && row <= 3 && rng.f32() < 0.85 {
                    continue;
                }
                if rng.f32() < 0.68 {
                    let hp = base_hp + rng.u32(0..=base_hp);
                    bricks.push(Brick::new(col, row, hp, false));
                }
            }
        }

        if bricks.is_empty() {
            bricks.push(Brick::new(4, 2, base_hp, false));
        }

        let launch_x = 180.0 + rng.f64() * (ARENA_W - 360.0);
        let balls = (65 + stage as usize * 25).min(240);
        GameWorld::from_bricks(bricks, launch_x, balls)
    }
}
