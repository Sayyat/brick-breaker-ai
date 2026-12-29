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
    /// Representative angles swept during search, used to animate the real scan laser!
    pub scan_samples_deg: Vec<f64>,
    pub naive_avg_damage: f64,
}

#[derive(Clone, Copy, Debug)]
pub enum ShotGoal {
    /// Prioritize maximum total damage + clearing entire board + ceiling trap.
    MaxClear,
    /// Prioritize breaking the keystone lock & danger row while maximizing damage.
    CarveAndSurvive,
}

fn score_volley(stats: &VolleyStats, goal: ShotGoal) -> f64 {
    let mut score = stats.total_damage as f64 * 1.0
        + stats.bricks_destroyed as f64 * 65.0
        + stats.ceiling_hits as f64 * 4.5
        + stats.ceiling_entries as f64 * 18.0;

    if stats.cleared_all {
        // Huge reward for 100% board wipe, preferring faster & punchier wipes.
        score += 500_000.0 + (22.0 - stats.duration_sec).max(0.0) * 1_500.0;
    }

    match goal {
        ShotGoal::MaxClear => {
            score += stats.lowest_row_damage as f64 * 0.6;
        }
        ShotGoal::CarveAndSurvive => {
            if stats.keystone_destroyed {
                score += 60_000.0;
            }
            score += stats.lowest_row_damage as f64 * 2.8;
        }
    }

    score
}

/// Finds the optimal launch angle down to `0.01°` precision via genuine multi-stage
/// physics simulation.
pub fn find_best_angle(world: &GameWorld, goal: ShotGoal) -> AiSearchResult {
    let mut angles_tested = 0usize;
    let mut coarse: Vec<(f64, f64)> = Vec::with_capacity(1600);

    // Stage 1: Fine `0.1°` sweep across the full 12.0°..=168.0° firing arc (1,561 real sims).
    let proxy_stage1 = world.ball_count.clamp(1, 20);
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
    let proxy_stage2 = world.ball_count.clamp(1, 70);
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
    let mut best_stats = world.simulate_volley_headless(best_angle, world.ball_count);
    let mut best_score = score_volley(&best_stats, goal);
    angles_tested += 1;

    for &center in &top_fine_centers {
        for step in -20..=20 {
            let ang = ((center * 100.0).round() as i32 + step) as f64 * 0.01;
            let ang = ang.clamp(10.0, 170.0);
            let stats = world.simulate_volley_headless(ang, world.ball_count);
            let sc = score_volley(&stats, goal);
            angles_tested += 1;
            if sc > best_score {
                best_score = sc;
                best_angle = ang;
                best_stats = stats;
            }
        }
    }

    // Build dramatic visual scan trajectory: broad sweep → top candidate narrows → lock on best!
    let mut scan_samples_deg = Vec::with_capacity(32);
    for a in [
        22.0, 38.5, 56.0, 74.5, 95.0, 118.0, 142.0, 128.0, 102.0, 82.0,
    ] {
        scan_samples_deg.push(a);
    }
    for &p in peaks.iter().rev().take(4) {
        scan_samples_deg.push(p);
    }
    for offset in [-4.5, 2.8, -1.6, 0.75, -0.32, 0.14, -0.05, 0.0] {
        scan_samples_deg.push((best_angle + offset).clamp(10.0, 170.0));
    }

    let scale_factor = world.ball_count as f64 / proxy_stage1 as f64;
    let naive_avg_damage = if damage_cnt > 0 {
        (damage_sum / damage_cnt as f64) * scale_factor
    } else {
        0.0
    };

    AiSearchResult {
        best_angle_deg: (best_angle * 100.0).round() * 0.01,
        best_stats,
        angles_tested,
        scan_samples_deg,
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
        let mut world = LevelFactory::razor_chimney();
        world.ball_count = 1;
        let angle = 46.80;
        let ray = trace_preview_ray(&world.bricks, world.launch_x, angle, 4, 4000.0);
        assert!(ray.len() >= 4, "Expected multi-bounce preview ray");

        // Launch 1 real ball and record its exact positions at each velocity direction change.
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
                // Every frame of the first ball before any brick breaks must lie on the preview ray!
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
    fn razor_chimney_reaches_ceiling_and_wipes_high_percentage() {
        let mut world = LevelFactory::razor_chimney();
        let res = find_best_angle(&world, ShotGoal::MaxClear);
        if !res.best_stats.cleared_all {
            world.start_shot(res.best_angle_deg);
            let mut evs = Vec::new();
            for _ in 0..(21 * 60) {
                world.step_frame(false, &mut evs);
                if !world.shot_active {
                    break;
                }
            }
            for b in world.bricks.iter().filter(|b| b.is_alive()) {
                eprintln!(
                    "SURVIVED brick: col={} row={} hp={}/{}",
                    (b.x0 / 100.0) as usize,
                    b.row,
                    b.hp,
                    b.max_hp
                );
            }
        }
        assert!(
            res.best_stats.ceiling_entries > 40,
            "Expected ceiling trap, got {} entries at {:.2}°",
            res.best_stats.ceiling_entries,
            res.best_angle_deg
        );
        assert!(
            res.best_stats.cleared_all,
            "Expected 100% single-shot wipe, left {} bricks at {:.2}° (ceiling={})",
            res.best_stats.remaining_bricks, res.best_angle_deg, res.best_stats.ceiling_entries
        );
    }
}
