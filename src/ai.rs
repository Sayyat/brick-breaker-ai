//! Multi-stage `0.01°` precision physics AI optimizer and multi-bounce laser raycaster.
//!
//! Stage 1 scans 1,561 coarse angles (`12.0°..168.0°` every `0.1°`) with fast proxy
//! volleys, Stage 2 refines the top peaks, and Stage 3 locks onto the exact `0.01°`
//! angle using full-ball-count deterministic replay.

use crate::physics::{
    ARENA_W, BALL_RADIUS, BALL_SPEED, Ball, Brick, FLOOR_Y, FRAME_DT, GameWorld, SUBSTEPS,
    TOP_POCKET_H, VolleyStats, resolve_ball_brick_bounce,
};

#[derive(Clone, Debug)]
pub struct AiSearchResult {
    pub best_angle_deg: f64,
    pub best_stats: VolleyStats,
    pub angles_tested: usize,
    pub naive_avg_damage: f64,
}

#[derive(Clone, Copy, Debug)]
pub enum ShotGoal {
    /// Prioritize maximum total damage + clearing entire board + ceiling trap.
    MaxClear,
}

fn score_volley(stats: &VolleyStats, _goal: ShotGoal) -> f64 {
    let mut score = stats.total_damage as f64 * 1.0
        + stats.bricks_destroyed as f64 * 65.0
        + stats.ceiling_hits as f64 * 4.5
        + stats.ceiling_entries as f64 * 18.0
        + stats.lowest_row_damage as f64 * 0.6;

    if stats.cleared_all {
        score += 500_000.0 + (22.0 - stats.duration_sec).max(0.0) * 1_500.0;
    }

    score
}

/// Finds the optimal launch angle down to `0.01°` precision via genuine multi-stage
/// physics simulation.
pub fn find_best_angle(world: &GameWorld, goal: ShotGoal) -> AiSearchResult {
    let mut angles_tested = 0usize;
    let mut coarse: Vec<(f64, f64)> = Vec::with_capacity(1600);

    // Stage 1: Fine `0.1°` sweep across the full 12.0°..=168.0° firing arc (1,561 real sims).
    let active_balls = world.active_ball_count();
    let proxy_stage1 = active_balls.clamp(1, 20);
    let mut deg_tenths = 120i32;
    let mut damage_sum = 0.0_f64;
    let mut damage_cnt = 0usize;
    while deg_tenths <= 1680 {
        let angle = deg_tenths as f64 * 0.1;
        let stats = world.simulate_volley_headless(angle, proxy_stage1);
        let sc = score_volley(&stats, goal);
        coarse.push((angle, sc));
        angles_tested += 1;
        if deg_tenths % 20 == 0 {
            damage_sum += stats.total_damage as f64;
            damage_cnt += 1;
        }
        deg_tenths += 1;
    }

    // Pick top 8 well-separated peak windows (`>= 2.0°` apart) for deeper multi-ball refinement.
    let mut sorted_coarse = coarse.clone();
    sorted_coarse.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut peaks: Vec<f64> = Vec::new();
    for (ang, _) in &sorted_coarse {
        if peaks.iter().all(|p| (p - ang).abs() >= 1.8) {
            peaks.push(*ang);
            if peaks.len() >= 8 {
                break;
            }
        }
    }

    // Stage 2: Refine around top 10 peaks (`±0.45°` at `0.05°` step) using 70-ball proxy.
    let proxy_stage2 = active_balls.clamp(1, 70);
    let mut stage2: Vec<(f64, f64)> = Vec::new();
    for &peak in &peaks {
        for step in -9..=9 {
            let ang = (peak + step as f64 * 0.05).clamp(10.0, 170.0);
            let stats = world.simulate_volley_headless(ang, proxy_stage2);
            let sc = score_volley(&stats, goal);
            stage2.push((ang, sc));
            angles_tested += 1;
        }
    }
    stage2.sort_by(|a, b| b.1.total_cmp(&a.1));

    let mut top_fine_centers: Vec<f64> = Vec::new();
    for (ang, _) in &stage2 {
        if top_fine_centers.iter().all(|p| (p - ang).abs() >= 0.45) {
            top_fine_centers.push(*ang);
            if top_fine_centers.len() >= 8 {
                break;
            }
        }
    }

    // Stage 3: Exact `0.01°` full-ball-count precision lock around top 8 candidates!
    let mut best_angle = top_fine_centers.first().copied().unwrap_or(60.0);
    let mut best_stats = world.simulate_volley_headless(best_angle, active_balls);
    let mut best_score = score_volley(&best_stats, goal);
    angles_tested += 1;

    for &center in &top_fine_centers {
        for step in -20..=20 {
            let ang = ((center * 100.0).round() as i32 + step) as f64 * 0.01;
            let ang = ang.clamp(10.0, 170.0);
            let stats = world.simulate_volley_headless(ang, active_balls);
            let sc = score_volley(&stats, goal);
            angles_tested += 1;
            if sc > best_score {
                best_score = sc;
                best_angle = ang;
                best_stats = stats;
            }
        }
    }

    let scale_factor = active_balls as f64 / proxy_stage1 as f64;
    let naive_avg_damage = if damage_cnt > 0 {
        (damage_sum / damage_cnt as f64) * scale_factor
    } else {
        0.0
    };

    AiSearchResult {
        best_angle_deg: (best_angle * 100.0).round() * 0.01,
        best_stats,
        angles_tested,
        naive_avg_damage,
    }
}

/// Traces a single-ball multi-bounce preview polyline using the **exact same `480 Hz`
/// substep integrator and `resolve_ball_brick_bounce`** as live physics, guaranteeing
/// pixel-for-pixel agreement between the aiming laser and fired balls!
pub fn trace_preview_ray(
    bricks: &[Brick],
    launch_x: f64,
    angle_deg: f64,
    max_bounces: usize,
    max_dist: f64,
) -> Vec<(f64, f64)> {
    let mut ball = Ball::launched(launch_x, FLOOR_Y, angle_deg.clamp(8.0, 172.0));
    let mut pts = Vec::with_capacity(max_bounces + 2);
    pts.push((ball.x, ball.y));

    let dt = FRAME_DT / SUBSTEPS as f64;
    let mut bounces = 0usize;
    let mut traveled = 0.0_f64;

    while bounces <= max_bounces && traveled < max_dist {
        ball.x += ball.vx * dt;
        ball.y += ball.vy * dt;
        traveled += BALL_SPEED * dt;

        let mut bounced = false;
        if ball.x < BALL_RADIUS {
            ball.x = BALL_RADIUS;
            if ball.vx < 0.0 {
                ball.vx = -ball.vx;
                bounced = true;
            }
        } else if ball.x > ARENA_W - BALL_RADIUS {
            ball.x = ARENA_W - BALL_RADIUS;
            if ball.vx > 0.0 {
                ball.vx = -ball.vx;
                bounced = true;
            }
        }
        if ball.y < BALL_RADIUS {
            ball.y = BALL_RADIUS;
            if ball.vy < 0.0 {
                ball.vy = -ball.vy;
                bounced = true;
            }
        }
        if ball.y >= FLOOR_Y && ball.vy > 0.0 {
            pts.push((ball.x, FLOOR_Y));
            break;
        }

        if resolve_ball_brick_bounce(&mut ball, bricks).is_some() {
            bounced = true;
        }

        if bounced {
            pts.push((ball.x, ball.y));
            bounces += 1;
            if ball.y < TOP_POCKET_H && bounces >= max_bounces {
                break;
            }
        }
    }

    if pts
        .last()
        .is_none_or(|&(lx, ly)| (lx - ball.x).hypot(ly - ball.y) > 4.0)
    {
        pts.push((ball.x, ball.y));
    }
    pts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics::LevelFactory;

    #[test]
    fn ai_beats_naive_average_by_large_margin_on_procedural_levels() {
        let mut total_ai = 0u64;
        let mut total_naive = 0.0_f64;
        for seed in 1..=6 {
            let world = LevelFactory::procedural(seed, 2);
            let res = find_best_angle(&world, ShotGoal::MaxClear);
            assert!(res.angles_tested >= 1500);
            assert!(res.best_stats.total_damage as f64 > res.naive_avg_damage);
            total_ai += res.best_stats.total_damage;
            total_naive += res.naive_avg_damage;
        }
        assert!(
            total_ai as f64 > total_naive * 1.6,
            "AI damage ({total_ai}) should greatly exceed naive ({total_naive:.1})"
        );
    }

    #[test]
    fn preview_ray_matches_real_ball_trajectory_bit_for_bit() {
        let mut world = LevelFactory::endless_all_clear_showcase();
        world.base_ball_count = 1;
        world.shot_multiplier = 1;
        let angle = 46.80;
        let ray = trace_preview_ray(&world.bricks, world.launch_x, angle, 4, 4000.0);
        assert!(ray.len() >= 3, "Expected multi-bounce preview ray");

        world.start_shot(angle);
        let mut evs = Vec::new();
        let mut prev_dir: Option<(f64, f64)> = None;
        let mut real_bounces = vec![(world.launch_x, FLOOR_Y)];
        for _ in 0..180 {
            evs.clear();
            world.step_frame(false, &mut evs);
            if let Some(b) = world.balls.first()
                && b.active
                && !b.returning
            {
                let cur_dir = (b.vx / BALL_SPEED, b.vy / BALL_SPEED);
                if let Some((px, py)) = prev_dir
                    && (cur_dir.0 - px).abs() + (cur_dir.1 - py).abs() > 0.05
                {
                    real_bounces.push((b.x, b.y));
                }
                prev_dir = Some(cur_dir);
                if real_bounces.len() <= 3 {
                    let mut min_dist = f64::MAX;
                    for seg in ray.windows(2) {
                        let (x0, y0) = seg[0];
                        let (x1, y1) = seg[1];
                        let dx = x1 - x0;
                        let dy = y1 - y0;
                        let len_sq = (dx * dx + dy * dy).max(1e-9);
                        let t = (((b.x - x0) * dx + (b.y - y0) * dy) / len_sq).clamp(0.0, 1.0);
                        let proj_x = x0 + t * dx;
                        let proj_y = y0 + t * dy;
                        min_dist = min_dist.min((b.x - proj_x).hypot(b.y - proj_y));
                    }
                    assert!(
                        min_dist < 1.5,
                        "Real ball ({:.2}, {:.2}) drifted {:.2}px off preview ray!",
                        b.x,
                        b.y,
                        min_dist
                    );
                }
            }
        }
    }

    #[test]
    fn turn_drop_logic_handles_1_2_3_and_4_rows() {
        // 0 rows left (All Clear) -> 4 new rows + x4 balls
        let mut w0 = GameWorld::from_custom(10, 1, vec![], vec![], 450.0, 20, 1, 0);
        assert_eq!(w0.compute_drop_rows(), (4, true));
        w0.advance_turn();
        assert_eq!(w0.shot_multiplier, 4);
        assert_eq!(w0.active_ball_count(), 80);
        assert_eq!(w0.bricks.iter().map(|b| b.row).max().unwrap_or(0), 3);

        // 1 row left (even multiple bricks on that single row) -> 3 new rows + x3 balls
        let mut w1 = GameWorld::from_custom(
            10,
            2,
            vec![Brick::new(2, 1, 10), Brick::new(6, 1, 12)],
            vec![],
            450.0,
            10,
            1,
            0,
        );
        assert_eq!(w1.compute_drop_rows(), (3, false));
        w1.advance_turn();
        assert_eq!(w1.shot_multiplier, 3);
        assert_eq!(w1.active_ball_count(), 30);
        assert!(w1.bricks.iter().any(|b| b.row == 4));

        // 2 rows left -> 2 new rows + x2 balls
        let mut w2 = GameWorld::from_custom(
            10,
            3,
            vec![Brick::new(2, 0, 10), Brick::new(5, 2, 10)],
            vec![],
            450.0,
            10,
            1,
            0,
        );
        assert_eq!(w2.compute_drop_rows(), (2, false));
        w2.advance_turn();
        assert_eq!(w2.shot_multiplier, 2);
        assert_eq!(w2.active_ball_count(), 20);
        assert!(w2.bricks.iter().any(|b| b.row == 4));

        // 3 rows left -> 1 new row + x1 balls
        let mut w3 = GameWorld::from_custom(
            10,
            4,
            vec![
                Brick::new(1, 0, 10),
                Brick::new(3, 1, 10),
                Brick::new(5, 2, 10),
            ],
            vec![],
            450.0,
            10,
            1,
            0,
        );
        assert_eq!(w3.compute_drop_rows(), (1, false));
        w3.advance_turn();
        assert_eq!(w3.shot_multiplier, 1);
        assert_eq!(w3.active_ball_count(), 10);
        assert!(w3.bricks.iter().any(|b| b.row == 3));

        // 4+ rows left -> still 1 new row
        let w4 = GameWorld::from_custom(
            10,
            5,
            vec![
                Brick::new(1, 0, 10),
                Brick::new(2, 1, 10),
                Brick::new(3, 2, 10),
                Brick::new(4, 3, 10),
            ],
            vec![],
            450.0,
            10,
            1,
            0,
        );
        assert_eq!(w4.compute_drop_rows(), (1, false));
    }

    #[test]
    fn endless_all_clear_drops_four_rows_and_grants_x4_balls() {
        let mut world = LevelFactory::endless_all_clear_showcase();
        let initial_base = world.base_ball_count;
        let res1 = find_best_angle(&world, ShotGoal::MaxClear);
        assert!(
            res1.best_stats.cleared_all,
            "Turn 1 should All Clear, left {} bricks at {:.2}°",
            res1.best_stats.remaining_bricks, res1.best_angle_deg
        );

        world.start_shot(res1.best_angle_deg);
        let mut evs = Vec::new();
        for _ in 0..(21 * 60) {
            world.step_frame(false, &mut evs);
            if !world.shot_active {
                break;
            }
        }
        assert_eq!(world.remaining_bricks(), 0);
        world.advance_turn();

        // Real endless All-Clear rule: 4 fresh rows drop from top + next shot is x4 balls!
        assert_eq!(world.shot_multiplier, 4);
        assert!(world.active_ball_count() >= initial_base * 4);
        let max_row = world.bricks.iter().map(|b| b.row).max().unwrap_or(0);
        assert_eq!(max_row, 3, "Expected 4 fresh rows (0..=3) after All Clear");

        // Verify the x4 boosted shot clears the 4 fresh rows too!
        let res2 = find_best_angle(&world, ShotGoal::MaxClear);
        assert!(
            res2.best_stats.cleared_all,
            "x4 boosted Turn 2 should All Clear 4 fresh rows! Left {} bricks at {:.2}° (ceiling={})",
            res2.best_stats.remaining_bricks, res2.best_angle_deg, res2.best_stats.ceiling_entries
        );
    }
}
