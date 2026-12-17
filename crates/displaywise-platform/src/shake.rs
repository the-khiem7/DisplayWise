//! Shake detection from polled cursor positions and the geometry of the
//! highlight ring. No OS calls.
//!
//! A shake is a run of quick direction reversals along one axis inside a short
//! time window. Each reversal needs a swing of a minimum size, measured in
//! logical pixels so a display with a high scale needs a longer swing in
//! physical pixels. A circle is rejected: both axes swing by a similar amount
//! and are not in step.

use crate::geometry::{logical_to_physical, PxRect};
use std::collections::VecDeque;

/// Lowest sensitivity setting.
pub const SENSITIVITY_MIN: u32 = 1;
/// Highest sensitivity setting.
pub const SENSITIVITY_MAX: u32 = 10;
/// Sensitivity used when the settings do not say.
pub const SENSITIVITY_DEFAULT: u32 = 5;

/// Thresholds of the detector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShakeConfig {
    /// Samples older than this are dropped (milliseconds).
    pub window_ms: u64,
    /// Direction reversals needed inside the window.
    pub min_reversals: u32,
    /// Smallest swing between two reversals, in logical pixels (96 DPI).
    pub min_swing: i32,
    /// Time after a detection during which nothing is detected (milliseconds).
    pub cooldown_ms: u64,
}

impl ShakeConfig {
    /// Thresholds for a sensitivity from 1 (hard to trigger) to 10 (easy).
    /// Values outside the range are clamped.
    pub fn from_sensitivity(sensitivity: u32) -> ShakeConfig {
        let s = sensitivity.clamp(SENSITIVITY_MIN, SENSITIVITY_MAX);
        ShakeConfig {
            window_ms: 600,
            min_reversals: if s <= 3 { 4 } else { 3 },
            min_swing: 120 - (s as i32 - 1) * 9,
            cooldown_ms: 1500,
        }
    }
}

impl Default for ShakeConfig {
    fn default() -> Self {
        ShakeConfig::from_sensitivity(SENSITIVITY_DEFAULT)
    }
}

/// Counts direction reversals of a series. A reversal counts when the value
/// moved at least `min_swing` away from the last extreme and back.
pub fn count_reversals(values: &[i32], min_swing: i32) -> u32 {
    let Some(&first) = values.first() else {
        return 0;
    };
    let (mut direction, mut extreme, mut count) = (0i32, first, 0u32);
    for &v in &values[1..] {
        match direction {
            0 => {
                if (v - extreme).abs() >= min_swing {
                    direction = (v - extreme).signum();
                    extreme = v;
                }
            }
            d if d > 0 => {
                if v > extreme {
                    extreme = v;
                } else if extreme - v >= min_swing {
                    count += 1;
                    direction = -1;
                    extreme = v;
                }
            }
            _ => {
                if v < extreme {
                    extreme = v;
                } else if v - extreme >= min_swing {
                    count += 1;
                    direction = 1;
                    extreme = v;
                }
            }
        }
    }
    count
}

fn range(values: impl Iterator<Item = i32>) -> i32 {
    let (mut lo, mut hi) = (i32::MAX, i32::MIN);
    for v in values {
        lo = lo.min(v);
        hi = hi.max(v);
    }
    if hi < lo {
        0
    } else {
        hi - lo
    }
}

/// Pearson correlation of two series; 0 when one of them is constant.
fn correlation(xs: &[i32], ys: &[i32]) -> f64 {
    let n = xs.len() as f64;
    if n < 2.0 {
        return 0.0;
    }
    let mx = xs.iter().map(|v| f64::from(*v)).sum::<f64>() / n;
    let my = ys.iter().map(|v| f64::from(*v)).sum::<f64>() / n;
    let (mut sxy, mut sxx, mut syy) = (0.0, 0.0, 0.0);
    for (x, y) in xs.iter().zip(ys) {
        let (dx, dy) = (f64::from(*x) - mx, f64::from(*y) - my);
        sxy += dx * dy;
        sxx += dx * dx;
        syy += dy * dy;
    }
    if sxx == 0.0 || syy == 0.0 {
        0.0
    } else {
        sxy / (sxx.sqrt() * syy.sqrt())
    }
}

/// Detects a shake from cursor samples.
#[derive(Debug, Clone)]
pub struct ShakeDetector {
    config: ShakeConfig,
    samples: VecDeque<(u64, i32, i32)>,
    cooldown_until: Option<u64>,
}

impl ShakeDetector {
    /// A detector with the given thresholds.
    pub fn new(config: ShakeConfig) -> ShakeDetector {
        ShakeDetector {
            config,
            samples: VecDeque::new(),
            cooldown_until: None,
        }
    }

    /// Replaces the thresholds and forgets the samples.
    pub fn set_config(&mut self, config: ShakeConfig) {
        self.config = config;
        self.samples.clear();
    }

    /// Adds one cursor position taken at `t_ms` (a clock that only grows) on a
    /// display of the given DPI. True when this sample completes a shake.
    pub fn feed(&mut self, t_ms: u64, x: i32, y: i32, dpi: u32) -> bool {
        if let Some(until) = self.cooldown_until {
            if t_ms < until {
                return false;
            }
            self.cooldown_until = None;
        }
        self.samples.push_back((t_ms, x, y));
        while let Some(&(t, _, _)) = self.samples.front() {
            if t_ms.saturating_sub(t) > self.config.window_ms {
                self.samples.pop_front();
            } else {
                break;
            }
        }
        if self.samples.len() < 4 {
            return false;
        }
        let xs: Vec<i32> = self.samples.iter().map(|s| s.1).collect();
        let ys: Vec<i32> = self.samples.iter().map(|s| s.2).collect();
        let swing = logical_to_physical(self.config.min_swing as f32, dpi).max(1);
        let reversals = count_reversals(&xs, swing).max(count_reversals(&ys, swing));
        if reversals < self.config.min_reversals {
            return false;
        }
        if is_circle(&xs, &ys) {
            return false;
        }
        self.samples.clear();
        self.cooldown_until = Some(t_ms + self.config.cooldown_ms);
        true
    }
}

/// Both axes swing by a similar amount and are out of step.
fn is_circle(xs: &[i32], ys: &[i32]) -> bool {
    let rx = range(xs.iter().copied());
    let ry = range(ys.iter().copied());
    let (small, large) = (rx.min(ry), rx.max(ry));
    large > 0 && f64::from(small) >= 0.5 * f64::from(large) && correlation(xs, ys).abs() < 0.5
}

/// Duration of the highlight ring animation.
pub const RING_DURATION_MS: u64 = 600;
const RING_START_RADIUS: i32 = 90;
const RING_END_RADIUS: i32 = 18;
const RING_START_THICKNESS: i32 = 8;
const RING_END_THICKNESS: i32 = 3;
const RING_PAD: i32 = 4;

/// One picture of the animation: the ring shrinks and fades.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RingFrame {
    /// Radius of the ring centre line in physical pixels.
    pub radius: i32,
    /// Line width in physical pixels.
    pub thickness: i32,
    /// Opacity from 0 to 255.
    pub alpha: u8,
}

/// The ring after `elapsed_ms`; `None` once the animation is over.
pub fn ring_frame(elapsed_ms: u64, dpi: u32) -> Option<RingFrame> {
    if elapsed_ms >= RING_DURATION_MS {
        return None;
    }
    let t = elapsed_ms as f32 / RING_DURATION_MS as f32;
    // ease out: fast at first, then settles on the cursor
    let eased = 1.0 - (1.0 - t) * (1.0 - t);
    let lerp = |a: i32, b: i32, k: f32| a as f32 + (b - a) as f32 * k;
    let px = |v: f32| logical_to_physical(v, dpi);
    Some(RingFrame {
        radius: px(lerp(RING_START_RADIUS, RING_END_RADIUS, eased)),
        thickness: px(lerp(RING_START_THICKNESS, RING_END_THICKNESS, t)).max(1),
        alpha: (255.0 * (1.0 - t)).round() as u8,
    })
}

/// The window that holds the ring: a square around the cursor, cut at the
/// edges of the display so the window stays on that display.
pub fn ring_window(center: (i32, i32), display: PxRect, dpi: u32) -> PxRect {
    let half = logical_to_physical(
        (RING_START_RADIUS + RING_START_THICKNESS + RING_PAD) as f32,
        dpi,
    );
    let r = PxRect {
        left: center.0 - half,
        top: center.1 - half,
        right: center.0 + half,
        bottom: center.1 + half,
    };
    PxRect {
        left: r.left.max(display.left),
        top: r.top.max(display.top),
        right: r.right.min(display.right).max(r.left.max(display.left)),
        bottom: r.bottom.min(display.bottom).max(r.top.max(display.top)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STEP: u64 = 16;

    /// Runs positions from `path(t)` for `duration` ms and returns the times
    /// of detections.
    fn run(
        detector: &mut ShakeDetector,
        duration: u64,
        dpi: u32,
        path: impl Fn(f64) -> (i32, i32),
    ) -> Vec<u64> {
        let mut hits = Vec::new();
        let mut t = 0;
        while t <= duration {
            let (x, y) = path(t as f64 / 1000.0);
            if detector.feed(t, x, y, dpi) {
                hits.push(t);
            }
            t += STEP;
        }
        hits
    }

    fn triangle(seconds: f64, hz: f64, amplitude: f64) -> f64 {
        // triangle wave from -amplitude to amplitude
        let phase = (seconds * hz).fract();
        let v = if phase < 0.5 {
            phase * 4.0 - 1.0
        } else {
            3.0 - phase * 4.0
        };
        v * amplitude
    }

    #[test]
    fn a_real_shake_is_detected() {
        let mut d = ShakeDetector::new(ShakeConfig::default());
        let hits = run(&mut d, 1000, 96, |t| {
            (800 + triangle(t, 6.0, 90.0) as i32, 500)
        });
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert!(hits[0] < 700);
    }

    #[test]
    fn a_vertical_and_a_diagonal_shake_are_detected() {
        let mut d = ShakeDetector::new(ShakeConfig::default());
        assert!(!run(&mut d, 1000, 96, |t| (
            300,
            400 + triangle(t, 6.0, 90.0) as i32
        ))
        .is_empty());
        let mut d = ShakeDetector::new(ShakeConfig::default());
        let hits = run(&mut d, 1000, 96, |t| {
            let v = triangle(t, 6.0, 80.0) as i32;
            (500 + v, 500 + v)
        });
        assert!(!hits.is_empty());
    }

    #[test]
    fn slow_movement_is_not_a_shake() {
        let mut d = ShakeDetector::new(ShakeConfig::default());
        // the same swing at 0.7 Hz, one reversal per 700 ms
        let hits = run(&mut d, 5000, 96, |t| {
            (800 + triangle(t, 0.7, 90.0) as i32, 500)
        });
        assert!(hits.is_empty(), "{hits:?}");
    }

    #[test]
    fn a_straight_line_is_not_a_shake() {
        let mut d = ShakeDetector::new(ShakeConfig::default());
        let hits = run(&mut d, 2000, 96, |t| {
            ((t * 1500.0) as i32, 300 + (t * 200.0) as i32)
        });
        assert!(hits.is_empty());
    }

    #[test]
    fn a_stationary_cursor_is_not_a_shake() {
        let mut d = ShakeDetector::new(ShakeConfig::default());
        assert!(run(&mut d, 3000, 96, |_| (100, 100)).is_empty());
    }

    #[test]
    fn one_back_and_forth_is_not_a_shake() {
        let mut d = ShakeDetector::new(ShakeConfig::default());
        let hits = run(&mut d, 600, 96, |t| {
            (800 + triangle(t, 1.6, 120.0) as i32, 500)
        });
        assert!(hits.is_empty());
    }

    #[test]
    fn a_circle_is_not_a_shake() {
        for hz in [1.0, 2.0, 3.0, 4.0] {
            let mut d = ShakeDetector::new(ShakeConfig::default());
            let hits = run(&mut d, 3000, 96, |t| {
                let a = t * hz * std::f64::consts::TAU;
                (
                    800 + (150.0 * a.cos()) as i32,
                    500 + (150.0 * a.sin()) as i32,
                )
            });
            assert!(hits.is_empty(), "circle at {hz} Hz: {hits:?}");
        }
    }

    #[test]
    fn small_jitter_is_not_a_shake() {
        let mut d = ShakeDetector::new(ShakeConfig::default());
        let hits = run(&mut d, 2000, 96, |t| {
            (800 + triangle(t, 12.0, 6.0) as i32, 500)
        });
        assert!(hits.is_empty());
    }

    #[test]
    fn the_swing_scales_with_the_dpi() {
        // 100 px swings: a shake at 100 percent, too small at 300 percent
        let path = |t: f64| (800 + triangle(t, 6.0, 50.0) as i32, 500);
        let mut low = ShakeDetector::new(ShakeConfig::default());
        assert!(!run(&mut low, 1000, 96, path).is_empty());
        let mut high = ShakeDetector::new(ShakeConfig::default());
        assert!(run(&mut high, 1000, 288, path).is_empty());
        // the same gesture in logical size (300 physical px swings) works there
        let big = |t: f64| (2000 + triangle(t, 6.0, 150.0) as i32, 900);
        let mut high = ShakeDetector::new(ShakeConfig::default());
        assert!(!run(&mut high, 1000, 288, big).is_empty());
    }

    #[test]
    fn a_second_shake_inside_the_cooldown_is_ignored() {
        let mut d = ShakeDetector::new(ShakeConfig::default());
        let hits = run(&mut d, 1400, 96, |t| {
            (800 + triangle(t, 6.0, 90.0) as i32, 500)
        });
        assert_eq!(hits.len(), 1, "{hits:?}");
        // keep shaking after the cooldown and it fires again
        let mut d = ShakeDetector::new(ShakeConfig::default());
        let hits = run(&mut d, 4000, 96, |t| {
            (800 + triangle(t, 6.0, 90.0) as i32, 500)
        });
        assert!(hits.len() >= 2, "{hits:?}");
        assert!(hits[1] - hits[0] >= 1500);
    }

    #[test]
    fn higher_sensitivity_needs_less_swing() {
        let path = |t: f64| (800 + triangle(t, 6.0, 25.0) as i32, 500);
        let mut low = ShakeDetector::new(ShakeConfig::from_sensitivity(1));
        let mut high = ShakeDetector::new(ShakeConfig::from_sensitivity(10));
        assert!(run(&mut low, 1000, 96, path).is_empty());
        assert!(!run(&mut high, 1000, 96, path).is_empty());
    }

    #[test]
    fn sensitivity_is_clamped() {
        assert_eq!(
            ShakeConfig::from_sensitivity(0),
            ShakeConfig::from_sensitivity(1)
        );
        assert_eq!(
            ShakeConfig::from_sensitivity(99),
            ShakeConfig::from_sensitivity(10)
        );
        assert_eq!(ShakeConfig::default(), ShakeConfig::from_sensitivity(5));
    }

    #[test]
    fn reversals_are_counted_per_swing() {
        assert_eq!(count_reversals(&[], 10), 0);
        assert_eq!(count_reversals(&[0, 50, 100], 10), 0);
        assert_eq!(count_reversals(&[0, 50, 0, 50, 0], 10), 3);
        assert_eq!(count_reversals(&[0, 5, 0, 5, 0], 10), 0);
    }

    #[test]
    fn the_ring_shrinks_and_fades_then_ends() {
        let first = ring_frame(0, 96).unwrap();
        let mid = ring_frame(300, 96).unwrap();
        let last = ring_frame(RING_DURATION_MS - 1, 96).unwrap();
        assert!(first.radius > mid.radius && mid.radius > last.radius);
        assert!(first.alpha > mid.alpha && mid.alpha > last.alpha);
        assert_eq!(first.alpha, 255);
        assert!(ring_frame(RING_DURATION_MS, 96).is_none());
        assert!(ring_frame(10_000, 96).is_none());
    }

    #[test]
    fn the_ring_scales_with_the_dpi() {
        let a = ring_frame(0, 96).unwrap();
        let b = ring_frame(0, 192).unwrap();
        assert_eq!(b.radius, a.radius * 2);
        assert_eq!(b.thickness, a.thickness * 2);
    }

    #[test]
    fn the_ring_window_is_centred_and_cut_at_the_display() {
        let display = PxRect::from_size(0, 0, 1920, 1080);
        let r = ring_window((960, 540), display, 96);
        assert_eq!(r.width(), r.height());
        assert_eq!((r.left + r.right) / 2, 960);
        let corner = ring_window((5, 5), display, 96);
        assert_eq!((corner.left, corner.top), (0, 0));
        assert!(corner.width() < r.width());
        // a window near the edge between two displays never reaches the next one
        let left = PxRect::from_size(-1920, 0, 1920, 1080);
        let near_edge = ring_window((-3, 500), left, 96);
        assert!(near_edge.right <= 0);
        // a cursor outside the display gives an empty rectangle, never a negative one
        let far = ring_window((9000, 9000), display, 96);
        assert!(far.width() >= 0 && far.height() >= 0);
    }
}
