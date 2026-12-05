//! Scroll physics. Pure math with no Windows calls, so all of it is unit-tested.
//!
//! Model: every wheel notch moves a *goal*. A per-axis animator pulls the scroll position
//! toward that goal each frame, and whole wheel units between the position and what has
//! already been sent go out as input. Because the goal moves (instead of each notch playing
//! its own animation), a continuous spin settles into a steady speed with no per-notch pulse.
//!
//! Units are Windows wheel units: 120 = one notch at the user's Windows "lines per notch".
//! Time is in seconds.

/// How the position chases the goal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Curve {
    /// Critically damped spring: speed stays continuous when new notches arrive.
    Spring,
    /// Exponential chase: moves at once on every notch; slightly pulsed when spinning.
    Exponential,
}

/// Acceleration: notches count for more when the wheel spins fast.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Accel {
    /// Largest multiplier.
    pub max: f64,
    /// Spin rate (notches per second) where the boost starts.
    pub start_rate: f64,
    /// Spin rate where the boost reaches `max`.
    pub full_rate: f64,
}

impl Accel {
    /// `sensitivity` 0 (gentle: only very fast spins) .. 1 (aggressive: kicks in early).
    pub fn new(max: f64, sensitivity: f64) -> Self {
        let s = sensitivity.clamp(0.0, 1.0);
        let start_rate = lerp(16.0, 5.0, s);
        let full_rate = start_rate + lerp(30.0, 12.0, s);
        Self {
            max: max.max(1.0),
            start_rate,
            full_rate,
        }
    }

    pub fn multiplier(&self, rate: f64) -> f64 {
        let t = ((rate - self.start_rate) / (self.full_rate - self.start_rate)).clamp(0.0, 1.0);
        let smooth = t * t * (3.0 - 2.0 * t);
        1.0 + (self.max - 1.0) * smooth
    }
}

/// How the scroll is delivered to the app.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Delivery {
    /// Any whole number of wheel units (modern apps scroll by the pixel).
    Precise,
    /// Multiples of this many units (apps that only scroll whole lines or whole notches).
    Quantized(f64),
}

/// Everything the animator needs to know about one notch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    /// Wheel units one notch travels before acceleration.
    pub distance: f64,
    /// Time to cover 95% of the distance.
    pub glide: f64,
    pub curve: Curve,
    pub accel: Option<Accel>,
    /// Coasting time constant after a fast spin stops (None = no momentum).
    pub momentum: Option<f64>,
    pub delivery: Delivery,
}

impl Default for Motion {
    fn default() -> Self {
        Self {
            distance: 120.0,
            glide: 0.22,
            curve: Curve::Spring,
            accel: Some(Accel::new(3.0, 0.5)),
            momentum: None,
            delivery: Delivery::Precise,
        }
    }
}

/// (1 + x)·e^(−x) = 0.05 at x ≈ 4.7439: the spring covers 95% after 4.7439/ω.
const SPRING_T95: f64 = 4.743_864_4;
/// e^(−x) = 0.05 at x ≈ 2.9957.
const EXP_T95: f64 = 2.995_732_3;
/// Spin rate (notches/s) a stream must reach for momentum to coast after it stops.
const FLICK_RATE: f64 = 14.0;
/// Rate meter forgets the spin after this long without a notch.
const RATE_RESET: f64 = 0.35;

/// Measures spin speed in notches per second (smoothed over a few notches).
#[derive(Clone, Copy, Debug, Default)]
pub struct RateMeter {
    rate: f64,
    last: Option<f64>,
}

impl RateMeter {
    pub fn update(&mut self, notches: f64, now: f64) -> f64 {
        if let Some(last) = self.last {
            let dt = (now - last).max(0.004);
            if dt > RATE_RESET {
                self.rate = 0.0;
            } else {
                let r = notches.abs() / dt;
                self.rate = if self.rate == 0.0 {
                    r
                } else {
                    0.6 * self.rate + 0.4 * r
                };
            }
        }
        self.last = Some(now);
        self.rate
    }

    pub fn rate(&self) -> f64 {
        self.rate
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// One scroll axis (vertical or horizontal).
#[derive(Clone, Debug)]
pub struct Axis {
    /// Unquantized goal.
    goal: f64,
    /// Goal the animator chases (goal, snapped for quantized delivery).
    target: f64,
    pos: f64,
    vel: f64,
    /// Units already delivered.
    sent: f64,
    dir: f64,
    motion: Motion,
    rate: RateMeter,
    last_notch: f64,
    /// Effective units per notch of the latest notch (for momentum).
    last_step_units: f64,
    coasted: bool,
    last_t: f64,
    active: bool,
    /// How far ahead of `now` a fresh glide starts, so the first frame already moves.
    lead: f64,
}

impl Axis {
    pub fn new(lead: f64) -> Self {
        Self {
            goal: 0.0,
            target: 0.0,
            pos: 0.0,
            vel: 0.0,
            sent: 0.0,
            dir: 0.0,
            motion: Motion::default(),
            rate: RateMeter::default(),
            last_notch: 0.0,
            last_step_units: 0.0,
            coasted: false,
            last_t: 0.0,
            active: false,
            lead,
        }
    }

    pub fn set_lead(&mut self, lead: f64) {
        self.lead = lead.clamp(0.0, 0.02);
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    /// Units still to be delivered.
    pub fn remaining(&self) -> f64 {
        self.target - self.sent
    }

    pub fn spin_rate(&self) -> f64 {
        self.rate.rate()
    }

    /// A wheel event of `notches` (signed; fractional for high-resolution wheels).
    pub fn notch(&mut self, notches: f64, now: f64, motion: Motion) {
        if notches == 0.0 || !notches.is_finite() {
            return;
        }
        let dir = notches.signum();
        if self.active && dir != self.dir {
            // Reversal: drop the old glide entirely, then go the new way.
            self.stop();
        }
        if !self.active {
            self.rebase();
            self.last_t = now - self.lead;
            self.vel = 0.0;
        }
        self.dir = dir;
        self.motion = motion;
        self.coasted = false;

        let rate = self.rate.update(notches, now);
        let mult = motion.accel.map_or(1.0, |a| a.multiplier(rate));
        let units = notches * motion.distance * mult;
        self.last_step_units = (motion.distance * mult).abs();
        self.last_notch = now;
        self.goal += units;
        self.target = self.snap(self.goal);
        self.active = self.target != self.sent || self.pos != self.target;
    }

    /// Drop whatever is left (a click, Ctrl, or the cursor left the window).
    pub fn stop(&mut self) {
        self.goal = self.sent;
        self.target = self.sent;
        self.pos = self.sent;
        self.vel = 0.0;
        self.active = false;
        self.rate.reset();
    }

    /// Deliver everything left right now.
    pub fn finish(&mut self) -> i32 {
        let out = (self.target - self.sent).round();
        self.sent += out;
        self.goal = self.target;
        self.pos = self.target;
        self.vel = 0.0;
        self.active = false;
        out as i32
    }

    /// Advance to `now`; returns the wheel units to send this frame.
    pub fn step(&mut self, now: f64) -> i32 {
        if !self.active {
            return 0;
        }
        let dt = (now - self.last_t).clamp(0.0, 0.1);
        self.last_t = now;
        self.maybe_coast(now);
        if dt > 0.0 {
            self.integrate(dt);
        }

        let err = self.target - self.pos;
        if err.abs() < 0.5 && self.vel.abs() < 40.0 && self.coast_window_closed(now) {
            self.pos = self.target;
            self.vel = 0.0;
        }

        let raw = self.pos - self.sent;
        let out = match self.motion.delivery {
            Delivery::Precise => raw.trunc(),
            Delivery::Quantized(u) => (raw / u).trunc() * u,
        };
        self.sent += out;
        if self.pos == self.target && (self.target - self.sent).abs() < 1.0 {
            self.active = false;
        }
        out as i32
    }

    fn integrate(&mut self, dt: f64) {
        let e0 = self.pos - self.target;
        let glide = self.motion.glide.max(0.016);
        match self.motion.curve {
            Curve::Spring => {
                // Exact solution of x'' = −ω²x − 2ωx' over dt (stable at any frame rate).
                let w = SPRING_T95 / glide;
                let k = (-w * dt).exp();
                let a = self.vel + w * e0;
                let e1 = (e0 + a * dt) * k;
                self.vel = (self.vel - w * a * dt) * k;
                self.pos = self.target + e1;
            }
            Curve::Exponential => {
                let tau = glide / EXP_T95;
                let e1 = e0 * (-dt / tau).exp();
                self.vel = -e1 / tau;
                self.pos = self.target + e1;
            }
        }
    }

    /// After a fast spin ends, keep going with friction (momentum), once per spin.
    fn maybe_coast(&mut self, now: f64) {
        let Some(tc) = self.motion.momentum else {
            return;
        };
        if self.coasted {
            return;
        }
        let rate = self.rate.rate();
        if rate < FLICK_RATE {
            return;
        }
        let gap = (2.5 / rate).max(0.09);
        if now - self.last_notch < gap {
            return;
        }
        self.coasted = true;
        // Continue at the spin's speed and let it decay exponentially (friction).
        let speed = rate * self.last_step_units * self.dir;
        let coast_goal = self.pos + speed * tc;
        if (coast_goal - self.goal) * self.dir > 0.0 {
            self.goal = coast_goal;
            self.target = self.snap(self.goal);
            self.motion.curve = Curve::Exponential;
            self.motion.glide = tc * EXP_T95;
        }
    }

    fn coast_window_closed(&self, now: f64) -> bool {
        if self.motion.momentum.is_none() || self.coasted || self.rate.rate() < FLICK_RATE {
            return true;
        }
        now - self.last_notch >= (2.5 / self.rate.rate()).max(0.09)
    }

    fn snap(&self, goal: f64) -> f64 {
        match self.motion.delivery {
            Delivery::Precise => goal,
            Delivery::Quantized(u) => self.sent + ((goal - self.sent) / u).round() * u,
        }
    }

    /// Keep numbers small between glides; the sub-unit remainder is kept.
    fn rebase(&mut self) {
        let base = self.sent;
        self.goal -= base;
        self.target -= base;
        self.pos -= base;
        self.sent = 0.0;
    }
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(axis: &mut Axis, from: f64, to: f64, hz: f64) -> (i64, Vec<(f64, i32)>) {
        let mut total = 0i64;
        let mut frames = Vec::new();
        let n = ((to - from) * hz).round() as usize;
        for i in 1..=n {
            let t = from + i as f64 / hz;
            let out = axis.step(t);
            total += out as i64;
            frames.push((t, out));
        }
        (total, frames)
    }

    fn plain(curve: Curve) -> Motion {
        Motion {
            accel: None,
            curve,
            ..Motion::default()
        }
    }

    #[test]
    fn one_notch_delivers_exactly_its_distance() {
        for curve in [Curve::Spring, Curve::Exponential] {
            for hz in [30.0, 60.0, 144.0, 240.0, 500.0] {
                let mut a = Axis::new(0.0);
                a.notch(-1.0, 0.0, plain(curve));
                let (total, _) = run(&mut a, 0.0, 2.0, hz);
                assert_eq!(total, -120, "{curve:?} at {hz} Hz");
                assert!(!a.is_active());
            }
        }
    }

    #[test]
    fn many_notches_add_up_with_fractional_distance() {
        let m = Motion {
            distance: 37.3,
            ..plain(Curve::Spring)
        };
        let mut a = Axis::new(0.004);
        let mut total = 0i64;
        let mut t = 0.0;
        for i in 0..400 {
            if i % 7 == 0 {
                a.notch(1.0, t, m);
            }
            t += 1.0 / 144.0;
            total += a.step(t) as i64;
        }
        total += run(&mut a, t, t + 3.0, 144.0).0;
        let expected = (58.0 * 37.3f64).round() as i64; // 58 notches
        assert!((total - expected).abs() <= 1, "{total} vs {expected}");
    }

    #[test]
    fn frame_rate_independent() {
        // Position after 100 ms should be the same at 60 Hz and 240 Hz.
        let pos_at = |hz: f64| {
            let mut a = Axis::new(0.0);
            a.notch(1.0, 0.0, plain(Curve::Spring));
            let (_, frames) = run(&mut a, 0.0, 0.1, hz);
            frames.iter().map(|f| f.1 as f64).sum::<f64>()
        };
        let (slow, fast) = (pos_at(60.0), pos_at(240.0));
        assert!((slow - fast).abs() <= 2.0, "{slow} vs {fast}");
    }

    #[test]
    fn glide_time_means_95_percent() {
        for curve in [Curve::Spring, Curve::Exponential] {
            let mut a = Axis::new(0.0);
            let m = Motion {
                distance: 1200.0,
                glide: 0.3,
                ..plain(curve)
            };
            a.notch(1.0, 0.0, m);
            let (_, frames) = run(&mut a, 0.0, 0.3, 1000.0);
            let done: i32 = frames.iter().map(|f| f.1).sum();
            assert!((1130..=1150).contains(&done), "{curve:?}: {done}");
        }
    }

    #[test]
    fn steady_spin_has_steady_speed_with_spring() {
        // 12 notches/s for 2 s: once up to speed, per-frame output should barely ripple.
        let mut a = Axis::new(0.0);
        let m = plain(Curve::Spring);
        let hz = 240.0;
        let mut t = 0.0;
        let mut next_notch = 0.0;
        let mut outs = Vec::new();
        while t < 2.0 {
            if t >= next_notch {
                a.notch(1.0, t, m);
                next_notch += 1.0 / 12.0;
            }
            t += 1.0 / hz;
            outs.push(a.step(t));
        }
        let tail = &outs[outs.len() / 2..];
        let mean = tail.iter().map(|&x| x as f64).sum::<f64>() / tail.len() as f64;
        let max_dev = tail
            .iter()
            .map(|&x| (x as f64 - mean).abs())
            .fold(0.0, f64::max);
        // Spring ripple stays well under the per-frame mean (exponential chase would not).
        assert!(max_dev < mean * 0.6, "mean {mean}, max dev {max_dev}");

        let mut b = Axis::new(0.0);
        let m = plain(Curve::Exponential);
        let (mut t, mut next_notch) = (0.0, 0.0);
        let mut outs_e = Vec::new();
        while t < 2.0 {
            if t >= next_notch {
                b.notch(1.0, t, m);
                next_notch += 1.0 / 12.0;
            }
            t += 1.0 / hz;
            outs_e.push(b.step(t));
        }
        let tail_e = &outs_e[outs_e.len() / 2..];
        let max_dev_e = tail_e
            .iter()
            .map(|&x| (x as f64 - mean).abs())
            .fold(0.0, f64::max);
        assert!(
            max_dev < max_dev_e,
            "spring {max_dev} should ripple less than exponential {max_dev_e}"
        );
    }

    #[test]
    fn reversal_is_immediate() {
        let mut a = Axis::new(0.0);
        let m = plain(Curve::Spring);
        a.notch(-3.0, 0.0, m);
        run(&mut a, 0.0, 0.05, 240.0);
        a.notch(1.0, 0.05, m);
        // The very next frames go up, never down.
        let (_, frames) = run(&mut a, 0.05, 0.6, 240.0);
        assert!(frames.iter().all(|f| f.1 >= 0), "{frames:?}");
        assert_eq!(frames.iter().map(|f| f.1).sum::<i32>(), 120);
    }

    #[test]
    fn stop_drops_the_rest() {
        let mut a = Axis::new(0.0);
        a.notch(5.0, 0.0, plain(Curve::Spring));
        run(&mut a, 0.0, 0.03, 240.0);
        a.stop();
        assert!(!a.is_active());
        assert_eq!(a.step(0.5), 0);
    }

    #[test]
    fn finish_sends_the_rest_at_once() {
        let mut a = Axis::new(0.0);
        a.notch(2.0, 0.0, plain(Curve::Spring));
        let (part, _) = run(&mut a, 0.0, 0.03, 240.0);
        let rest = a.finish();
        assert_eq!(part + rest as i64, 240);
    }

    #[test]
    fn quantized_delivery_only_sends_whole_lines() {
        let m = Motion {
            delivery: Delivery::Quantized(40.0),
            ..plain(Curve::Spring)
        };
        let mut a = Axis::new(0.0);
        a.notch(1.0, 0.0, m);
        a.notch(1.0, 0.02, m);
        let (total, frames) = run(&mut a, 0.0, 2.0, 144.0);
        assert!(frames.iter().all(|f| f.1 % 40 == 0), "{frames:?}");
        assert_eq!(total, 240);
    }

    #[test]
    fn small_high_res_deltas_accumulate_in_quantized_mode() {
        let m = Motion {
            delivery: Delivery::Quantized(120.0),
            accel: None,
            ..Motion::default()
        };
        let mut a = Axis::new(0.0);
        let mut total = 0;
        let mut t = 0.0;
        for _ in 0..15 {
            a.notch(1.0 / 15.0 * 2.0, t, m); // 8/120 notch each, 15 of them = 2 notches
            t += 0.01;
            total += a.step(t);
        }
        total += run(&mut a, t, t + 2.0, 144.0).0 as i32;
        assert_eq!(total, 240);
    }

    #[test]
    fn acceleration_grows_with_spin_rate_and_is_bounded() {
        let acc = Accel::new(4.0, 0.5);
        assert_eq!(acc.multiplier(0.0), 1.0);
        assert!(acc.multiplier(15.0) > 1.0);
        assert!(acc.multiplier(15.0) < acc.multiplier(25.0));
        assert!((acc.multiplier(1000.0) - 4.0).abs() < 1e-9);
        // Gentle starts later than aggressive.
        assert!(Accel::new(4.0, 0.0).multiplier(12.0) < Accel::new(4.0, 1.0).multiplier(12.0));
    }

    #[test]
    fn single_quick_double_flick_is_not_boosted_much() {
        // Two notches 30 ms apart: the rate meter needs a stream, not one short gap.
        let m = Motion::default();
        let mut a = Axis::new(0.0);
        a.notch(1.0, 0.0, m);
        a.notch(1.0, 0.03, m);
        let (total, _) = run(&mut a, 0.03, 2.0, 144.0);
        assert!(total <= 240 * 3, "{total}");
    }

    #[test]
    fn momentum_coasts_after_fast_spin_only() {
        let m = Motion {
            momentum: Some(0.4),
            accel: None,
            ..Motion::default()
        };
        // Fast spin: 25 notches/s for 0.4 s.
        let mut a = Axis::new(0.0);
        let mut t = 0.0;
        let mut total = 0i64;
        for _ in 0..10 {
            a.notch(1.0, t, m);
            let (o, _) = run(&mut a, t, t + 0.04, 240.0);
            total += o;
            t += 0.04;
        }
        total += run(&mut a, t, t + 4.0, 240.0).0;
        assert!(total > 1200 + 300, "coasted total {total}");

        // Slow scrolling: no coast.
        let mut b = Axis::new(0.0);
        let mut t = 0.0;
        let mut total = 0i64;
        for _ in 0..5 {
            b.notch(1.0, t, m);
            total += run(&mut b, t, t + 0.25, 240.0).0;
            t += 0.25;
        }
        total += run(&mut b, t, t + 3.0, 240.0).0;
        assert_eq!(total, 600);
    }

    #[test]
    fn lead_makes_the_first_frame_move() {
        let mut a = Axis::new(0.008);
        a.notch(1.0, 1.0, plain(Curve::Spring));
        assert!(a.step(1.0) > 0);
    }

    #[test]
    fn rate_meter_resets_after_pause() {
        let mut r = RateMeter::default();
        r.update(1.0, 0.0);
        r.update(1.0, 0.05);
        assert!(r.rate() > 10.0);
        r.update(1.0, 1.0);
        assert_eq!(r.rate(), 0.0);
    }
}
