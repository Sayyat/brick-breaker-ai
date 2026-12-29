//! Deterministic `480 Hz` Endless Brick Breaker (Ballz) physics engine.
//!
//! Implements the authentic endless loop:
//! - After every normal turn, bricks and `+1` orbs descend 1 row and 1 new row spawns at the top.
//! - On an **All Clear** (0 bricks remaining), **4 fresh rows** drop from the top and the player's
//!   ball count receives a temporary **`×4` multiplier** for the next shot!
//! - If any brick reaches the red danger line (`row >= DANGER_ROW`), the run ends (`game_over`).

pub const ARENA_W: f64 = 900.0;
pub const ARENA_H: f64 = 1220.0;
pub const COLS: usize = 9;
pub const DANGER_ROW: usize = 9;
pub const CELL_W: f64 = ARENA_W / COLS as f64; // 100.0
pub const CELL_H: f64 = 84.0;
pub const TOP_POCKET_H: f64 = 108.0; // Ceiling headroom above row 0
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
pub struct Brick {
    pub col: usize,
    pub row: usize,
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
    /// Previous `y0` before the latest turn drop, used for smooth slide-down animation.
    pub prev_y0: f64,
    pub hp: u32,
    pub hit_flash: f32,
}

impl Brick {
    pub fn new(col: usize, row: usize, hp: u32) -> Self {
        Self::new_with_drop(col, row, hp, 0)
    }

    pub fn new_with_drop(col: usize, row: usize, hp: u32, dropped_rows: usize) -> Self {
        let x0 = col as f64 * CELL_W + BRICK_PAD_X;
        let y0 = TOP_POCKET_H + row as f64 * CELL_H + BRICK_PAD_Y;
        let x1 = (col + 1) as f64 * CELL_W - BRICK_PAD_X;
        let y1 = TOP_POCKET_H + (row + 1) as f64 * CELL_H - BRICK_PAD_Y;
        Self {
            col,
            row,
            x0,
            y0,
            x1,
            y1,
            prev_y0: y0 - dropped_rows as f64 * CELL_H,
            hp,
            hit_flash: 0.0,
        }
    }

    pub fn shift_down(&mut self, rows: usize) {
        self.prev_y0 = self.y0;
        self.row += rows;
        let dy = rows as f64 * CELL_H;
        self.y0 += dy;
        self.y1 += dy;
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
pub struct BonusOrb {
    pub row: usize,
    pub x: f64,
    pub y: f64,
    pub prev_y: f64,
    pub collected: bool,
}

impl BonusOrb {
    pub fn new_with_drop(col: usize, row: usize, dropped_rows: usize) -> Self {
        let x = (col as f64 + 0.5) * CELL_W;
        let y = TOP_POCKET_H + (row as f64 + 0.5) * CELL_H;
        Self {
            row,
            x,
            y,
            prev_y: y - dropped_rows as f64 * CELL_H,
            collected: false,
        }
    }

    pub fn shift_down(&mut self, rows: usize) {
        self.prev_y = self.y;
        self.row += rows;
        self.y += rows as f64 * CELL_H;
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
        destroyed: bool,
        in_ceiling: bool,
    },
    AllCleared,
    TurnEnded,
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
    pub turn: u32,
    pub rng_state: u64,
    pub bricks: Vec<Brick>,
    pub orbs: Vec<BonusOrb>,
    pub balls: Vec<Ball>,
    pub launch_x: f64,
    pub next_launch_x: Option<f64>,
    /// Permanent base ball count (grows as `+1` orbs are collected).
    pub base_ball_count: usize,
    /// Temporary shot multiplier (`1` normally, `4` for one shot right after an All Clear!).
    pub shot_multiplier: usize,
    pub bonus_balls_collected: usize,
    pub balls_to_spawn: usize,
    pub spawn_angle_deg: f64,
    pub spawn_timer: f64,
    pub fire_interval: f64,
    pub shot_elapsed: f64,
    pub score: u64,
    pub total_hits: u64,
    pub ceiling_entries: u32,
    pub ceiling_hits: u32,
    pub shot_active: bool,
    pub recalling: bool,
    pub cleared_this_turn: bool,
    pub game_over: bool,
    /// `0.0..1.0` smooth downward slide animation timer after bricks drop from top.
    pub drop_anim: f32,
    /// Banner timer for brief native `ALL CLEAR! ×4 BALLS` toast.
    pub all_clear_toast: f32,
}

impl GameWorld {
    /// Starts a fresh endless Brick Breaker run from Turn 1 (`1` ball, 1st row spawned!).
    pub fn new_endless(seed: u64) -> Self {
        let mut w = Self {
            turn: 1,
            rng_state: seed.max(1),
            bricks: Vec::new(),
            orbs: Vec::new(),
            balls: Vec::with_capacity(64),
            launch_x: ARENA_W * 0.5,
            next_launch_x: None,
            base_ball_count: 1,
            shot_multiplier: 1,
            bonus_balls_collected: 0,
            balls_to_spawn: 0,
            spawn_angle_deg: 60.0,
            spawn_timer: 0.0,
            fire_interval: 0.032,
            shot_elapsed: 0.0,
            score: 0,
            total_hits: 0,
            ceiling_entries: 0,
            ceiling_hits: 0,
            shot_active: false,
            recalling: false,
            cleared_this_turn: false,
            game_over: false,
            drop_anim: 1.0,
            all_clear_toast: 0.0,
        };
        w.spawn_rows_from_top(1, false);
        w.drop_anim = 0.0;
        w
    }

    #[allow(clippy::too_many_arguments)]
    pub fn from_custom(
        turn: u32,
        seed: u64,
        bricks: Vec<Brick>,
        orbs: Vec<BonusOrb>,
        launch_x: f64,
        base_ball_count: usize,
        shot_multiplier: usize,
        score: u64,
    ) -> Self {
        let cap = (base_ball_count * shot_multiplier).max(16);
        Self {
            turn,
            rng_state: seed.max(1),
            bricks,
            orbs,
            balls: Vec::with_capacity(cap),
            launch_x: launch_x.clamp(48.0, ARENA_W - 48.0),
            next_launch_x: None,
            base_ball_count,
            shot_multiplier: shot_multiplier.max(1),
            bonus_balls_collected: 0,
            balls_to_spawn: 0,
            spawn_angle_deg: 60.0,
            spawn_timer: 0.0,
            fire_interval: Self::fire_interval_for(base_ball_count * shot_multiplier.max(1)),
            shot_elapsed: 0.0,
            score,
            total_hits: 0,
            ceiling_entries: 0,
            ceiling_hits: 0,
            shot_active: false,
            recalling: false,
            cleared_this_turn: false,
            game_over: false,
            drop_anim: 1.0,
            all_clear_toast: 0.0,
        }
    }

    #[inline]
    pub fn active_ball_count(&self) -> usize {
        self.base_ball_count * self.shot_multiplier.max(1)
    }

    pub fn fire_interval_for(ball_count: usize) -> f64 {
        if ball_count >= 220 {
            0.015
        } else if ball_count >= 120 {
            0.020
        } else if ball_count >= 50 {
            0.026
        } else {
            0.036
        }
    }

    pub fn remaining_bricks(&self) -> usize {
        self.bricks.iter().filter(|b| b.is_alive()).count()
    }

    pub fn remaining_hp(&self) -> u64 {
        self.bricks.iter().map(|b| b.hp as u64).sum()
    }

    pub fn start_shot(&mut self, angle_deg: f64) {
        let count = self.active_ball_count();
        self.balls.clear();
        self.next_launch_x = None;
        self.balls_to_spawn = count;
        self.spawn_angle_deg = angle_deg.clamp(8.0, 172.0);
        self.fire_interval = Self::fire_interval_for(count);
        self.spawn_timer = 0.0;
        self.shot_elapsed = 0.0;
        self.ceiling_entries = 0;
        self.ceiling_hits = 0;
        self.shot_active = true;
        self.recalling = false;
        self.cleared_this_turn = false;
        self.drop_anim = 1.0;
    }

    /// Triggers manual ball recall (just like tapping the `⌄` button in real Ballz).
    pub fn trigger_recall(&mut self) {
        if self.shot_active {
            self.balls_to_spawn = 0;
            self.recalling = true;
        }
    }

    /// Computes how many rows (`1..=4`) drop at the end of a turn:
    /// - **All Clear (0 bricks left):** drops **`4` rows** and grants **`×4` balls** for the next shot.
    /// - **Normal turn:** drops **`1`, `2`, or `3` rows** based on open space at the top of the board,
    ///   capped safely so low bricks aren't unfairly teleported across the danger line from multiple rows up.
    pub fn compute_drop_rows(&self) -> (usize, bool) {
        let mut min_row = usize::MAX;
        let mut max_row = 0usize;
        let mut any = false;
        for b in &self.bricks {
            if b.is_alive() {
                any = true;
                min_row = min_row.min(b.row);
                max_row = max_row.max(b.row);
            }
        }
        if !any {
            return (4, true);
        }
        let desired = if min_row >= 3 {
            3
        } else if min_row == 2 {
            2
        } else {
            1
        };
        let safe_max = (DANGER_ROW - 1).saturating_sub(max_row).max(1);
        (desired.min(safe_max), false)
    }

    /// Advances the turn after all balls have returned:
    /// - Normal turn: drops `1..=3` rows smoothly based on cleared top space (`×1` balls).
    /// - **All Clear:** drops **`4` fresh rows** from the top AND activates **`×4` balls** for the next shot!
    pub fn advance_turn(&mut self) {
        self.bricks.retain(|b| b.is_alive());
        self.orbs.retain(|o| !o.collected);

        let (drop_rows, all_clear) = self.compute_drop_rows();
        self.turn += 1;

        if all_clear {
            self.shot_multiplier = 4;
            self.all_clear_toast = 1.15;
            self.spawn_rows_from_top(4, true);
        } else {
            self.shot_multiplier = 1;
            for b in &mut self.bricks {
                b.shift_down(drop_rows);
            }
            for o in &mut self.orbs {
                o.shift_down(drop_rows);
            }
            self.orbs.retain(|o| o.row < DANGER_ROW);
            self.spawn_rows_from_top(drop_rows, false);
        }

        self.drop_anim = 0.0;
        if self
            .bricks
            .iter()
            .any(|b| b.is_alive() && b.row >= DANGER_ROW)
        {
            self.game_over = true;
        }
    }

    /// Spawns `num_rows` (`1..=4`) at rows `0..num_rows` with realistic Ballz patterns & `+1` orbs.
    pub fn spawn_rows_from_top(&mut self, num_rows: usize, all_clear_wave: bool) {
        let mut rng = fastrand::Rng::with_seed(
            self.rng_state ^ (self.turn as u64).wrapping_mul(0x9E3779B97F4A7C15),
        );
        self.rng_state = rng.u64(..).max(1);

        // On an All-Clear 4-row drop, leave one natural side edge column open (like real Ballz
        // procedural waves where side gaps create epic bank-shot ceiling traps!).
        let side_gap_col = if all_clear_wave {
            Some(if self.launch_x < ARENA_W * 0.5 {
                COLS - 1
            } else {
                0
            })
        } else {
            None
        };

        let base_hp = self.turn.max(1);
        for r in 0..num_rows {
            // Pick one empty column for a green `+1` orb on most rows.
            let mut empty_cols = Vec::with_capacity(COLS);
            let mut placed = 0usize;
            for c in 0..COLS {
                if side_gap_col == Some(c) {
                    empty_cols.push(c);
                    continue;
                }
                let fill_prob = if all_clear_wave { 0.86 } else { 0.58 };
                if rng.f32() < fill_prob {
                    let hp = if all_clear_wave {
                        // Balanced rich HP wave matching `4x` balls!
                        let dist = (c as i32 - 4).abs() + (r as i32 - 1).abs();
                        let scale = (base_hp as f32 * 1.45).max(12.0);
                        let raw = scale * (1.55 - dist as f32 * 0.14);
                        (raw.round() as u32).max((base_hp / 2).max(1))
                    } else {
                        let extra = if rng.f32() < 0.25 { base_hp } else { 0 };
                        (base_hp + extra).max(1)
                    };
                    self.bricks.push(Brick::new_with_drop(c, r, hp, num_rows));
                    placed += 1;
                } else {
                    empty_cols.push(c);
                }
            }
            // Guarantee at least 2 bricks per spawned row.
            while placed < 2 {
                let c = rng.usize(0..COLS);
                if side_gap_col == Some(c) || self.bricks.iter().any(|b| b.row == r && b.col == c) {
                    continue;
                }
                self.bricks
                    .push(Brick::new_with_drop(c, r, base_hp.max(1), num_rows));
                empty_cols.retain(|&x| x != c);
                placed += 1;
            }
            // Place a green `+1` orb in one open slot (preferring non-edge slots if available).
            if !empty_cols.is_empty() && (!all_clear_wave || r == 1 || r == 2) {
                let pick = empty_cols[rng.usize(0..empty_cols.len())];
                self.orbs.push(BonusOrb::new_with_drop(pick, r, num_rows));
            }
        }
    }

    pub fn update_idle_animations(&mut self, dt: f32) {
        if self.drop_anim < 1.0 {
            self.drop_anim = (self.drop_anim + dt / 0.32).min(1.0);
        }
        if self.all_clear_toast > 0.0 {
            self.all_clear_toast = (self.all_clear_toast - dt).max(0.0);
        }
        for b in &mut self.bricks {
            b.hit_flash = (b.hit_flash - 0.12).max(0.0);
        }
    }

    /// Advances simulation by one 60Hz frame (`FRAME_DT`).
    pub fn step_frame(&mut self, record_visuals: bool, events: &mut Vec<SimEvent>) {
        if self.all_clear_toast > 0.0 {
            self.all_clear_toast = (self.all_clear_toast - FRAME_DT as f32).max(0.0);
        }
        if !self.shot_active {
            if record_visuals {
                self.update_idle_animations(FRAME_DT as f32);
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

        // Spawn queued balls along launch angle.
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

        // Smooth magnetic return once all bricks are cleared or recall is triggered!
        if self.recalling {
            for ball in &mut self.balls {
                if !ball.active {
                    continue;
                }
                let dx = target_x - ball.x;
                let dy = FLOOR_Y - ball.y;
                let dist = dx.hypot(dy);
                let step = 2_850.0 * dt;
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
                self.finish_shot(target_x, record_events, events);
            }
            return;
        }

        let force_recall = self.shot_elapsed > 19.5;

        for ball in &mut self.balls {
            if !ball.active {
                continue;
            }

            if ball.returning {
                let dx = target_x - ball.x;
                let step = 1500.0 * dt;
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

            if !ball.entered_ceiling && ball.y < TOP_POCKET_H {
                ball.entered_ceiling = true;
                self.ceiling_entries += 1;
            }

            // Side wall reflections.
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

            // Top ceiling reflection.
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

            // Anti-horizontal infinite bounce guard.
            if ball.wall_only_bounces >= 5 && ball.vy.abs() < BALL_SPEED * 0.14 {
                ball.vy += BALL_SPEED * 0.22;
                let norm = (ball.vx * ball.vx + ball.vy * ball.vy).sqrt();
                ball.vx = ball.vx / norm * BALL_SPEED;
                ball.vy = ball.vy / norm * BALL_SPEED;
                ball.wall_only_bounces = 0;
            }

            // Bottom floor landing & smooth slide to landing spot.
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

            // Collect `+1` extra-ball pickup orbs (pass-through).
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

            // Shared exact circle-vs-rounded-brick collision.
            if let Some((idx, cx, cy)) = resolve_ball_brick_bounce(ball, &self.bricks) {
                let brick = &mut self.bricks[idx];
                ball.wall_only_bounces = 0;

                brick.hp = brick.hp.saturating_sub(1);
                brick.hit_flash = 1.0;
                self.total_hits += 1;
                self.score += 10;
                let in_ceiling = ball.entered_ceiling || ball.y < TOP_POCKET_H + CELL_H;
                if in_ceiling {
                    self.ceiling_hits += 1;
                }
                let destroyed = brick.hp == 0;
                if destroyed {
                    self.score += 50;
                }
                if record_events {
                    events.push(SimEvent::BrickHit {
                        x: cx,
                        y: cy,
                        remaining_hp: brick.hp,
                        destroyed,
                        in_ceiling,
                    });
                }
            }
        }

        // All bricks cleared! Smoothly recall all flying balls back to the floor in visual mode.
        if !self.cleared_this_turn && self.bricks.iter().all(|b| b.hp == 0) {
            self.cleared_this_turn = true;
            self.balls_to_spawn = 0;
            if record_events {
                events.push(SimEvent::AllCleared);
                self.recalling = true;
            } else {
                self.finish_shot(target_x, false, events);
            }
            return;
        }

        if !any_flying {
            self.finish_shot(target_x, record_events, events);
        }
    }

    fn finish_shot(&mut self, target_x: f64, record_events: bool, events: &mut Vec<SimEvent>) {
        self.shot_active = false;
        self.recalling = false;
        self.launch_x = target_x;
        if self.bonus_balls_collected > 0 {
            self.base_ball_count += self.bonus_balls_collected;
            self.bonus_balls_collected = 0;
        }
        self.balls.clear();
        if record_events {
            events.push(SimEvent::TurnEnded);
        }
    }

    pub fn simulate_volley_headless(&self, angle_deg: f64, proxy_balls: usize) -> VolleyStats {
        let mut sim = self.clone();
        sim.base_ball_count = proxy_balls.max(1);
        sim.shot_multiplier = 1;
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

        VolleyStats {
            total_damage: initial_hp.saturating_sub(rem_hp),
            bricks_destroyed: initial_alive.saturating_sub(rem_alive),
            remaining_bricks: rem_alive,
            ceiling_entries: sim.ceiling_entries,
            ceiling_hits: sim.ceiling_hits,
            lowest_row_damage: low_hp_before.saturating_sub(low_hp_after),
            cleared_all: rem_alive == 0,
            duration_sec: sim.shot_elapsed,
        }
    }
}

/// Exact circle-vs-rounded-rectangle brick bounce shared bit-for-bit by live `GameWorld`
/// and `ai::trace_preview_ray`.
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

/// Real endless mid-run snapshot builders & procedural benchmarks.
pub struct LevelFactory;

impl LevelFactory {
    /// Realistic mid-run endless board (`Turn 55`, `75` base balls):
    /// Clearing this remaining cluster triggers the authentic **All Clear → 4 fresh rows drop + `×4` (`300` balls) bonus**
    /// right into a huge 300-ball ceiling wipe!
    pub fn endless_all_clear_showcase() -> GameWorld {
        let mut bricks = Vec::new();
        // Compact late-wave cluster (rows 1..=5, cols 1..=7) with 1 open right side lane!
        let layout: &[(usize, usize, u32)] = &[
            (2, 1, 22),
            (3, 1, 34),
            (4, 1, 38),
            (5, 1, 28),
            (6, 1, 20),
            (1, 2, 18),
            (2, 2, 30),
            (4, 2, 42),
            (5, 2, 32),
            (6, 2, 24),
            (2, 3, 24),
            (3, 3, 30),
            (5, 3, 26),
            (3, 4, 20),
            (4, 4, 22),
        ];
        for &(c, r, hp) in layout {
            bricks.push(Brick::new(c, r, hp));
        }
        let orbs = vec![
            BonusOrb::new_with_drop(3, 2, 0),
            BonusOrb::new_with_drop(7, 3, 0),
        ];
        GameWorld::from_custom(55, 7331, bricks, orbs, 260.0, 75, 1, 18_420)
    }

    /// Procedural endless board for AI benchmarks.
    pub fn procedural(seed: u64, turn: u32) -> GameWorld {
        let mut w = GameWorld::new_endless(seed);
        w.turn = turn;
        w.base_ball_count = (turn as usize * 3 + 25).min(120);
        w.bricks.clear();
        w.orbs.clear();
        w.spawn_rows_from_top(4, true);
        w.drop_anim = 1.0;
        w
    }
}
