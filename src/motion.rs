//! Interruptible spring physics. No Win32 here.

use std::f32::consts::TAU;

/// The largest step integrated at once, so that stiff springs stay stable
/// whatever the frame rate is.
const STEP: f32 = 1.0 / 480.0;

/// A damped spring. Changing `target` at any moment keeps the velocity, so an
/// animation can always be interrupted.
#[derive(Clone, Copy, Debug)]
pub struct Spring {
    pub x: f32,
    pub v: f32,
    pub target: f32,
    stiffness: f32,
    drag: f32,
    /// Distance under which it counts as arrived.
    precision: f32,
}

impl Spring {
    /// `response` is roughly the duration in seconds; a `damping` below 1
    /// overshoots a little.
    pub fn new(x: f32, response: f32, damping: f32, precision: f32) -> Self {
        let mut spring = Self {
            x,
            v: 0.0,
            target: x,
            stiffness: 0.0,
            drag: 0.0,
            precision,
        };
        spring.tune(response, damping);
        spring
    }

    pub fn tune(&mut self, response: f32, damping: f32) {
        let omega = TAU / response;
        self.stiffness = omega * omega;
        self.drag = 2.0 * damping * omega;
    }

    pub fn moving(&self) -> bool {
        self.x != self.target || self.v != 0.0
    }

    /// Jumps there without any motion.
    pub fn snap(&mut self, x: f32) {
        (self.x, self.target, self.v) = (x, x, 0.0);
    }

    /// Advances by `dt` seconds and returns whether it is still moving.
    pub fn step(&mut self, dt: f32) -> bool {
        if !self.moving() {
            return false;
        }
        let mut left = dt.min(0.1);
        while left > 0.0 {
            let h = left.min(STEP);
            let pull = self.stiffness * (self.target - self.x) - self.drag * self.v;
            self.v += pull * h;
            self.x += self.v * h;
            left -= h;
        }
        if (self.x - self.target).abs() < self.precision && self.v.abs() < self.precision * 20.0 {
            self.snap(self.target);
        }
        self.moving()
    }
}

/// How far a finger or wheel pulls the content past its end: less and less the
/// further it goes, never reaching `limit`.
pub fn rubber(excess: f32, limit: f32) -> f32 {
    let pull = excess.abs() * 0.55 / limit.max(1.0);
    (limit * (1.0 - 1.0 / (pull + 1.0))).copysign(excess)
}

/// Seconds without wheel input before an overscrolled view springs back.
const RELEASE_AFTER: f32 = 0.09;

/// Where scrolling comes to rest near `y`: on a whole line, so that the same
/// number of lines shows, or at the end, which need not be on one. A `line` of
/// zero rests anywhere.
pub fn on_line(y: f32, line: f32, max: f32) -> f32 {
    let y = y.clamp(0.0, max);
    if line <= 0.0 {
        return y;
    }
    let at = (y / line).round() * line;
    if at > max || max - y < (at - y).abs() {
        max
    } else {
        at
    }
}

/// Momentum scrolling with rubber-band ends: input moves a goal, and the view
/// chases it on a spring.
#[derive(Clone, Copy, Debug)]
pub struct Scroller {
    pub spring: Spring,
    /// Where the input has asked to be, which may lie past the ends.
    raw: f32,
    /// Time since the last wheel input that has still to come to rest: past an
    /// end, or part of a line.
    held: Option<f32>,
    /// The height of a line, on which it comes to rest; zero for anywhere.
    line: f32,
}

impl Default for Scroller {
    fn default() -> Self {
        Self {
            spring: Spring::new(0.0, 0.34, 1.0, 0.2),
            raw: 0.0,
            held: None,
            line: 0.0,
        }
    }
}

impl Scroller {
    /// One that comes to rest on whole lines of this height.
    pub fn on_lines(line: f32) -> Self {
        Self {
            line,
            ..Self::default()
        }
    }

    pub fn position(&self) -> f32 {
        self.spring.x
    }

    pub fn moving(&self) -> bool {
        self.spring.moving() || self.held.is_some()
    }

    /// A wheel or touchpad movement in pixels. A precision touchpad sends a
    /// stream of small ones, including its own momentum, and is followed
    /// closely and settles on a line once the fingers stop; a wheel's notches
    /// are smoothed more and head for a line at once.
    pub fn wheel(&mut self, by: f32, precise: bool, max: f32, view: f32) {
        if !self.moving() {
            self.raw = self.spring.x;
        }
        self.spring.tune(if precise { 0.09 } else { 0.34 }, 1.0);
        let reach = view * 0.6;
        self.raw = (self.raw + by).clamp(-reach, max + reach);
        let inside = self.raw.clamp(0.0, max);
        self.spring.target = inside + rubber(self.raw - inside, view * 0.45);
        let past = self.raw != inside;
        if !past && !precise {
            self.raw = on_line(inside, self.line, max);
            self.spring.target = self.raw;
        }
        self.held = (past || precise && self.line > 0.0).then_some(0.0);
    }

    /// Animates to a position, for category jumps and the keyboard.
    pub fn go(&mut self, to: f32) {
        self.spring.tune(0.42, 0.92);
        (self.spring.target, self.raw, self.held) = (to, to, None);
    }

    pub fn snap(&mut self, to: f32) {
        self.spring.snap(to);
        (self.raw, self.held) = (to, None);
    }

    /// Without animations: straight to where it is heading, never past an
    /// end. It still comes to rest on a line once the input stops.
    pub fn arrive(&mut self, max: f32) {
        self.spring.snap(self.spring.target.clamp(0.0, max));
        self.raw = self.raw.clamp(0.0, max);
    }

    pub fn step(&mut self, dt: f32, max: f32) -> bool {
        if let Some(idle) = &mut self.held {
            *idle += dt;
            if *idle >= RELEASE_AFTER {
                self.raw = on_line(self.raw, self.line, max);
                self.spring.tune(0.42, 1.0);
                self.spring.target = self.raw;
                self.held = None;
            }
        }
        self.spring.step(dt);
        self.moving()
    }
}

/// A critically damped rise from 0 to 1 that started `t` seconds ago, for
/// things that appear on a timeline.
pub fn rise(t: f32, speed: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    let k = t * speed;
    1.0 - (1.0 + k) * (-k).exp()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(spring: &mut Spring, dt: f32, limit: f32) -> (f32, f32) {
        let (mut t, mut peak) = (0.0, spring.x);
        while spring.step(dt) {
            t += dt;
            peak = peak.max(spring.x);
            assert!(t < limit, "never settles");
        }
        (t, peak)
    }

    #[test]
    fn springs_arrive_at_any_frame_rate() {
        for hz in [30.0, 60.0, 144.0, 240.0] {
            let mut s = Spring::new(0.0, 0.3, 0.75, 0.001);
            s.target = 1.0;
            let (t, peak) = run(&mut s, 1.0 / hz, 2.0);
            assert_eq!(s.x, 1.0);
            assert!(t > 0.15 && peak > 1.0 && peak < 1.1, "{hz}: {t} {peak}");
        }
    }

    #[test]
    fn retargeting_keeps_the_velocity() {
        let mut s = Spring::new(0.0, 0.3, 1.0, 0.001);
        s.target = 1.0;
        for _ in 0..6 {
            s.step(1.0 / 120.0);
        }
        let v = s.v;
        s.target = 0.0;
        s.step(1.0 / 1000.0);
        assert!(v > 0.0 && s.v > 0.0, "it cannot turn at once");
        run(&mut s, 1.0 / 120.0, 2.0);
        assert_eq!(s.x, 0.0);
    }

    #[test]
    fn overscroll_is_bounded_and_springs_back() {
        let mut s = Scroller::default();
        for _ in 0..40 {
            s.wheel(-60.0, false, 500.0, 200.0);
            s.step(1.0 / 120.0, 500.0);
            assert!(s.position() > -90.0, "{}", s.position());
        }
        assert!(s.position() < -10.0);
        let mut frames = 0;
        while s.step(1.0 / 120.0, 500.0) {
            frames += 1;
            assert!(frames < 400);
        }
        assert_eq!(s.position(), 0.0);
    }

    #[test]
    fn wheel_notches_add_up() {
        let mut s = Scroller::default();
        for _ in 0..3 {
            s.wheel(70.0, false, 1000.0, 200.0);
        }
        while s.step(1.0 / 60.0, 1000.0) {}
        assert_eq!(s.position(), 210.0);
    }

    #[test]
    fn scrolling_comes_to_rest_on_a_line() {
        assert_eq!(on_line(61.0, 44.0, 500.0), 44.0);
        assert_eq!(on_line(70.0, 44.0, 500.0), 88.0);
        // The end is a resting place of its own, half a line off.
        assert_eq!(on_line(490.0, 44.0, 506.0), 484.0);
        assert_eq!(on_line(499.0, 44.0, 506.0), 506.0);
        assert_eq!(on_line(-5.0, 44.0, 500.0), 0.0);
        let mut s = Scroller::on_lines(44.0);
        // A touchpad is followed freely and settles when the fingers stop.
        for _ in 0..5 {
            s.wheel(13.0, true, 500.0, 198.0);
        }
        assert_eq!(s.spring.target, 65.0);
        while s.step(1.0 / 60.0, 500.0) {}
        assert_eq!(s.position(), 44.0);
        // A wheel heads for a line at once.
        s.wheel(88.0, false, 500.0, 198.0);
        assert_eq!(s.spring.target, 132.0);
    }

    #[test]
    fn rise_goes_from_nothing_to_one() {
        assert_eq!(rise(-1.0, 20.0), 0.0);
        assert!(rise(0.05, 20.0) < rise(0.1, 20.0));
        assert!(rise(1.0, 20.0) > 0.999);
    }
}
