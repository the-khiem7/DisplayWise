//! Motion of the quick panel: hover and press fades and the open motion,
//! with the durations and curves of the `motion.*` tokens. Pure: the time is
//! a number of milliseconds the window passes in.
//!
//! With reduced motion every duration and offset is zero, so a change shows
//! at once and the panel opens in place.

use crate::panel_layout::PanelItem;
use crate::tokens::{motion, Bezier};

/// The value of a CSS `cubic-bezier` easing curve at time `t` (0 to 1).
pub fn ease(curve: Bezier, t: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    let Bezier(x1, y1, x2, y2) = curve;
    let axis = |a: f32, b: f32, s: f32| {
        let u = 1.0 - s;
        3.0 * u * u * s * a + 3.0 * u * s * s * b + s * s * s
    };
    // Find s with x(s) = t by bisection (x is monotonic for valid curves).
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let mid = (lo + hi) * 0.5;
        if axis(x1, x2, mid) < t {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    axis(y1, y2, (lo + hi) * 0.5)
}

/// What a fade shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Channel {
    Hover,
    Press,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Fade {
    from: f32,
    to: f32,
    start: u64,
    duration: u32,
}

impl Fade {
    fn value(&self, now: u64) -> f32 {
        let elapsed = now.saturating_sub(self.start);
        if self.duration == 0 || elapsed >= self.duration as u64 {
            return self.to;
        }
        let t = elapsed as f32 / self.duration as f32;
        self.from + (self.to - self.from) * ease(motion::EASE_STANDARD, t)
    }

    fn done(&self, now: u64) -> bool {
        self.duration == 0 || now.saturating_sub(self.start) >= self.duration as u64
    }
}

/// The hover and press fades of every control (`motion.fast`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Fades {
    list: Vec<(PanelItem, Channel, Fade)>,
    reduced: bool,
}

impl Fades {
    /// No fades; `reduced` makes every change immediate.
    pub fn new(reduced: bool) -> Fades {
        Fades {
            list: Vec::new(),
            reduced,
        }
    }

    /// Fades `item` in (`on`) or out from where it is now.
    pub fn set(&mut self, item: PanelItem, channel: Channel, on: bool, now: u64) {
        let to = if on { 1.0 } else { 0.0 };
        let from = self.value(item, channel, now);
        let duration = if self.reduced { 0 } else { motion::FAST_MS };
        self.list.retain(|(i, c, _)| !(*i == item && *c == channel));
        if from == 0.0 && to == 0.0 {
            return;
        }
        self.list.push((
            item,
            channel,
            Fade {
                from,
                to,
                start: now,
                duration,
            },
        ));
    }

    /// How far a control is faded in (0 rest, 1 full).
    pub fn value(&self, item: PanelItem, channel: Channel, now: u64) -> f32 {
        self.list
            .iter()
            .find(|(i, c, _)| *i == item && *c == channel)
            .map(|(_, _, f)| f.value(now))
            .unwrap_or(0.0)
    }

    /// True while a fade still moves, so the window keeps drawing.
    pub fn animating(&self, now: u64) -> bool {
        self.list.iter().any(|(_, _, f)| !f.done(now))
    }

    /// Forgets the fades that ended at rest.
    pub fn prune(&mut self, now: u64) {
        self.list.retain(|(_, _, f)| !(f.done(now) && f.to == 0.0));
    }

    /// Every non-zero value of a channel at a time, for the drawing.
    pub fn snapshot(&self, channel: Channel, now: u64) -> Vec<(PanelItem, f32)> {
        self.list
            .iter()
            .filter(|(_, c, _)| *c == channel)
            .map(|(i, _, f)| (*i, f.value(now)))
            .filter(|(_, v)| *v > 0.0)
            .collect()
    }
}

/// The open motion: fade in and slide up from the docked edge
/// (`motion.enter`, `motion.ease.decelerate`, `motion.enter-offset`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Enter {
    pub start: u64,
    pub reduced: bool,
}

impl Enter {
    /// Opacity (0 to 1) and downward offset in points at a time.
    pub fn at(&self, now: u64) -> (f32, f32) {
        if self.reduced {
            return (1.0, 0.0);
        }
        let t = now.saturating_sub(self.start) as f32 / motion::ENTER_MS as f32;
        let e = ease(motion::EASE_DECELERATE, t);
        (e, (1.0 - e) * motion::ENTER_OFFSET)
    }

    /// True until the motion has ended.
    pub fn animating(&self, now: u64) -> bool {
        !self.reduced && now.saturating_sub(self.start) < motion::ENTER_MS as u64
    }
}

/// The angle of the busy ring at a time, in radians (one turn a second);
/// still with reduced motion.
pub fn spin(now: u64, reduced: bool) -> f32 {
    if reduced {
        0.0
    } else {
        (now % 1000) as f32 / 1000.0 * std::f32::consts::TAU
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ease_matches_its_end_points_and_is_monotonic() {
        for curve in [
            motion::EASE_STANDARD,
            motion::EASE_DECELERATE,
            motion::EASE_ACCELERATE,
        ] {
            assert!(ease(curve, 0.0).abs() < 1e-3);
            assert!((ease(curve, 1.0) - 1.0).abs() < 1e-3);
            let mut last = 0.0;
            for i in 1..=20 {
                let v = ease(curve, i as f32 / 20.0);
                assert!(v + 1e-4 >= last, "{curve:?} at {i}");
                last = v;
            }
        }
        // decelerate is far along early, accelerate is not
        assert!(ease(motion::EASE_DECELERATE, 0.25) > 0.6);
        assert!(ease(motion::EASE_ACCELERATE, 0.25) < 0.1);
    }

    #[test]
    fn a_hover_fades_in_over_the_fast_duration_and_out_from_where_it_is() {
        let mut f = Fades::new(false);
        f.set(PanelItem::Mic, Channel::Hover, true, 1000);
        assert_eq!(f.value(PanelItem::Mic, Channel::Hover, 1000), 0.0);
        let mid = f.value(PanelItem::Mic, Channel::Hover, 1045);
        assert!(mid > 0.3 && mid < 1.0, "{mid}");
        assert!(f.animating(1045));
        assert_eq!(f.value(PanelItem::Mic, Channel::Hover, 1090), 1.0);
        assert!(!f.animating(1090));
        // turning back halfway through a fade starts from the current value
        f.set(PanelItem::Mic, Channel::Hover, false, 2000);
        f.set(PanelItem::Mic, Channel::Hover, true, 2045);
        let v = f.value(PanelItem::Mic, Channel::Hover, 2045);
        assert!(v > 0.0 && v < 0.7, "{v}");
        assert_eq!(f.value(PanelItem::Mic, Channel::Hover, 2200), 1.0);
        f.set(PanelItem::Mic, Channel::Hover, false, 2200);
        assert_eq!(f.value(PanelItem::Mic, Channel::Hover, 2300), 0.0);
        f.prune(2300);
        assert!(f.snapshot(Channel::Hover, 2300).is_empty());
        assert_eq!(f.value(PanelItem::Record, Channel::Press, 0), 0.0);
    }

    #[test]
    fn reduced_motion_changes_at_once() {
        let mut f = Fades::new(true);
        f.set(PanelItem::Record, Channel::Press, true, 50);
        assert_eq!(f.value(PanelItem::Record, Channel::Press, 50), 1.0);
        assert!(!f.animating(50));
        assert_eq!(
            f.snapshot(Channel::Press, 50),
            vec![(PanelItem::Record, 1.0)]
        );
        f.set(PanelItem::Record, Channel::Press, false, 51);
        assert_eq!(f.value(PanelItem::Record, Channel::Press, 51), 0.0);
        let e = Enter {
            start: 0,
            reduced: true,
        };
        assert_eq!(e.at(0), (1.0, 0.0));
        assert!(!e.animating(0));
        assert_eq!(spin(400, true), 0.0);
    }

    #[test]
    fn the_panel_opens_with_a_fade_and_a_short_slide() {
        let e = Enter {
            start: 100,
            reduced: false,
        };
        let (a0, o0) = e.at(100);
        assert!(a0 < 0.01 && (o0 - motion::ENTER_OFFSET).abs() < 0.01);
        let (a1, o1) = e.at(100 + motion::ENTER_MS as u64);
        assert!((a1 - 1.0).abs() < 1e-3 && o1.abs() < 1e-2);
        assert!(e.animating(200) && !e.animating(400));
        assert!(spin(250, false) > 1.5);
    }
}
