//! How a movement speeds up and slows down.

use crate::node::Easing;

/// Control points of the curve from (0, 0) to (1, 1) behind a name.
pub fn points(easing: Easing) -> [f64; 4] {
    match easing {
        Easing::Out => [0.0, 0.0, 0.58, 1.0],
        Easing::In => [0.42, 0.0, 1.0, 1.0],
        Easing::InOut => [0.42, 0.0, 0.58, 1.0],
        Easing::Linear => [0.0, 0.0, 1.0, 1.0],
        Easing::InBack => [0.3, -0.05, 0.7, -0.5],
        Easing::OutBack => [0.45, 1.45, 0.8, 1.0],
        Easing::InOutBack => [0.7, -0.4, 0.4, 1.4],
        Easing::Gentle => [0.34, 1.3, 0.64, 1.0],
    }
}

/// How far a movement is after the share `t` of its time.
pub fn at(easing: Easing, t: f64) -> f64 {
    curve(points(easing), t)
}

pub fn curve([a, b, c, d]: [f64; 4], t: f64) -> f64 {
    if t <= 0.0 || t >= 1.0 {
        return t.clamp(0.0, 1.0);
    }
    let on = |p: f64, q: f64, s: f64| 3.0 * (1.0 - s).powi(2) * s * p + 3.0 * (1.0 - s) * s * s * q + s.powi(3);
    let (mut low, mut high) = (0.0, 1.0);
    // Along the time axis the curve only rises, so halving finds the place.
    for _ in 0..40 {
        let middle = (low + high) / 2.0;
        if on(a, c, middle) < t { low = middle } else { high = middle }
    }
    on(b, d, low)
}

/// A weight on a spring that is let go, by the numbers that Figma describes it with.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spring {
    pub stiffness: f32,
    pub damping: f32,
    pub mass: f32,
}

impl Spring {
    pub const GENTLE: Self = Self { stiffness: 100.0, damping: 15.0, mass: 1.0 };

    /// How it is damped: 1 comes to rest without swinging, and 0 would swing forever. More damping
    /// than that changes nothing in Figma. At 1 the formula divides by zero, so it stays just below.
    fn ratio(self) -> f64 {
        let critical = 2.0 * (f64::from(self.stiffness) * f64::from(self.mass)).sqrt();
        (f64::from(self.damping) / critical).clamp(0.01, 0.9999)
    }

    /// How far it is after the share `t` of the time it takes to come to rest, which is when it
    /// stays within a thousandth of its place.
    pub fn at(self, t: f64) -> f64 {
        if t <= 0.0 || t >= 1.0 {
            return t.clamp(0.0, 1.0);
        }
        let ratio = self.ratio();
        let root = (1.0 - ratio * ratio).sqrt();
        let time = t * (f64::ln(1000.0) + (1.0 + ratio / root).ln()) / ratio;
        1.0 - (-ratio * time).exp() * ((root * time).cos() + ratio / root * (root * time).sin())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn springs_swing_as_their_damping_says_and_come_to_rest() {
        let of = |damping| Spring { stiffness: 100.0, damping, mass: 1.0 };
        for damping in [2.0, 15.0, 20.0, 40.0] {
            let spring = of(damping);
            assert_eq!((spring.at(0.0), spring.at(1.0)), (0.0, 1.0));
            assert!((spring.at(0.9999) - 1.0).abs() < 2e-3, "{damping} is at rest");
            let most = (0..1000).map(|i| spring.at(f64::from(i) / 1000.0)).fold(0.0, f64::max);
            // The first swing of a weight goes past by e^(-pi * ratio / sqrt(1 - ratio^2)).
            let ratio = f64::from(damping) / 20.0;
            let past = if ratio < 1.0 { (-std::f64::consts::PI * ratio / (1.0 - ratio * ratio).sqrt()).exp() } else { 0.0 };
            assert!((most - 1.0 - past).abs() < 2e-3, "{damping}: {most}");
        }
        // What Figma's timeline showed for the slow one after a tenth, a quarter and half of the time.
        let slow = Spring { stiffness: 80.0, damping: 20.0, mass: 1.0 };
        for (t, far) in [(0.1, 0.308), (0.25, 0.7684), (0.5, 0.9756)] {
            assert!((slow.at(t) - far).abs() < 1e-3, "{t}: {}", slow.at(t));
        }
        // Twice as stiff and heavy is the same in a given time.
        let twice = Spring { stiffness: 200.0, damping: 30.0, mass: 2.0 };
        assert!((twice.at(0.3) - Spring::GENTLE.at(0.3)).abs() < 1e-6);
    }

    #[test]
    fn curves_meet_their_ends_and_bend_as_named() {
        for easing in Easing::ALL {
            assert_eq!((at(*easing, 0.0), at(*easing, 1.0)), (0.0, 1.0));
        }
        assert!((at(Easing::Linear, 0.3) - 0.3).abs() < 1e-6);
        // Worked out from the definition: at s = 1/2 the curve is at (0.5, 0.5).
        assert!((at(Easing::InOut, 0.5) - 0.5).abs() < 1e-6);
        assert!(at(Easing::Out, 0.3) > 0.3 && at(Easing::In, 0.3) < 0.3);
        assert!(at(Easing::OutBack, 0.6) > 1.0 && at(Easing::InBack, 0.3) < 0.0);
    }
}
