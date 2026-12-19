//! The frame planner: for each slice of time, whether to draw a frame and how many model decode steps fit.
//!
//! Both run on one GPU, so the planner hands out time instead of letting them contend. A still board draws
//! nothing; while the model generates, frame rates drop so decode steps fill the gaps between frames.

/// What is on screen, which sets how often a frame is needed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scene {
    /// Nothing moves (the player is choosing): draw only when marked dirty.
    Still,
    /// The tabletop with something animating.
    Board,
    /// A cinematic dialogue shot.
    Dialogue,
}

/// Frame intervals per scene, in milliseconds. Defaults are starting points for the benchmark to tune.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Policy {
    /// Board interval while the model is idle (60 fps).
    pub board_ms: f64,
    /// Board interval while the model generates (30 fps).
    pub board_generating_ms: f64,
    /// Dialogue interval while idle (30 fps).
    pub dialogue_ms: f64,
    /// Dialogue interval while the NPC's line generates (15 fps).
    pub dialogue_generating_ms: f64,
    /// Length of a planning slice when the screen is still.
    pub still_slice_ms: f64,
    /// Time kept free in each slice for the CPU side and jitter.
    pub margin_ms: f64,
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            board_ms: 1000.0 / 60.0,
            board_generating_ms: 1000.0 / 30.0,
            dialogue_ms: 1000.0 / 30.0,
            dialogue_generating_ms: 1000.0 / 15.0,
            still_slice_ms: 50.0,
            margin_ms: 2.0,
        }
    }
}

/// The plan for the next slice.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plan {
    /// Length of the slice in milliseconds.
    pub interval_ms: f64,
    /// Draw a frame in this slice.
    pub render: bool,
    /// Model decode steps to run in this slice.
    pub decode_steps: u32,
}

/// An exponentially weighted moving average of a timing.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Ewma {
    value: Option<f64>,
    alpha: f64,
}

impl Ewma {
    fn record(&mut self, sample: f64) {
        self.value = Some(match self.value {
            Some(v) => v + self.alpha * (sample - v),
            None => sample,
        });
    }
}

/// Plans each slice from the scene, whether the model is generating, and measured timings.
#[derive(Clone, Debug, PartialEq)]
pub struct FramePlanner {
    policy: Policy,
    render_ms: Ewma,
    decode_ms: Ewma,
    dirty: bool,
}

impl FramePlanner {
    /// A planner with no timings yet; the first frame is drawn.
    pub fn new(policy: Policy) -> Self {
        let ewma = Ewma {
            value: None,
            alpha: 0.2,
        };
        Self {
            policy,
            render_ms: ewma,
            decode_ms: ewma,
            dirty: true,
        }
    }

    /// Ask for one frame even if the scene is still (a hover, a UI change).
    pub fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    /// GPU time the last frame took.
    pub fn record_render(&mut self, ms: f64) {
        self.render_ms.record(ms);
    }

    /// GPU time one decode step took.
    pub fn record_decode(&mut self, ms: f64) {
        self.decode_ms.record(ms);
    }

    /// Plan the next slice.
    pub fn plan(&mut self, scene: Scene, generating: bool) -> Plan {
        let p = self.policy;
        let (interval_ms, render) = match (scene, generating) {
            (Scene::Still, _) => (p.still_slice_ms, self.dirty),
            (Scene::Board, false) => (p.board_ms, true),
            (Scene::Board, true) => (p.board_generating_ms, true),
            (Scene::Dialogue, false) => (p.dialogue_ms, true),
            (Scene::Dialogue, true) => (p.dialogue_generating_ms, true),
        };
        if render {
            self.dirty = false;
        }
        let decode_steps = if generating {
            self.steps_that_fit(interval_ms, render)
        } else {
            0
        };
        Plan {
            interval_ms,
            render,
            decode_steps,
        }
    }

    /// Decode steps that fit after the frame and the margin; always at least one so generation progresses.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn steps_that_fit(&self, interval_ms: f64, render: bool) -> u32 {
        let Some(step) = self.decode_ms.value.filter(|&s| s > 0.0) else {
            // No timing yet: one step to measure.
            return 1;
        };
        let frame = if render {
            self.render_ms.value.unwrap_or(0.0)
        } else {
            0.0
        };
        let free = interval_ms - frame - self.policy.margin_ms;
        // `free / step` is finite and clamped to at least 1 before the cast, so truncation is the intent.
        (free / step).floor().clamp(1.0, f64::from(u32::MAX)) as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn planner() -> FramePlanner {
        let mut p = FramePlanner::new(Policy::default());
        p.record_render(6.0);
        p.record_decode(4.0);
        p
    }

    #[test]
    fn idle_model_gets_no_steps_and_the_board_draws_at_60() {
        let plan = planner().plan(Scene::Board, false);
        assert!(plan.render);
        assert_eq!(plan.decode_steps, 0);
        assert!((plan.interval_ms - 16.67).abs() < 0.01);
    }

    #[test]
    fn generating_drops_the_frame_rate_and_fills_the_gap() {
        // 33.3 ms slice, 6 ms frame, 2 ms margin: 25.3 ms free, 4 ms a step.
        let plan = planner().plan(Scene::Board, true);
        assert_eq!(plan.decode_steps, 6);
    }

    #[test]
    fn a_still_board_draws_once_then_gives_the_gpu_to_the_model() {
        let mut p = planner();
        assert!(p.plan(Scene::Still, true).render);
        let plan = p.plan(Scene::Still, true);
        assert!(!plan.render);
        // 50 ms slice, no frame, 2 ms margin: 12 steps.
        assert_eq!(plan.decode_steps, 12);
        p.mark_dirty();
        assert!(p.plan(Scene::Still, true).render);
    }

    #[test]
    fn a_slow_frame_still_leaves_one_step() {
        let mut p = planner();
        p.record_render(500.0);
        assert_eq!(p.plan(Scene::Dialogue, true).decode_steps, 1);
    }

    #[test]
    fn unmeasured_decode_runs_one_probe_step() {
        let mut p = FramePlanner::new(Policy::default());
        assert_eq!(p.plan(Scene::Board, true).decode_steps, 1);
    }
}
