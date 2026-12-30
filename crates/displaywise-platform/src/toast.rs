//! Native toasts: what one toast says, the stack of at most three toasts in
//! the bottom right of the work area, their timers and motion, the layout of
//! a toast card and the hit test of its buttons.
//!
//! Pure: the time is a number of milliseconds the window passes in, so the
//! model is tested without a window. The window lives in `toast_host`.

use crate::geometry::{logical_to_physical, PxRect};
use crate::panel_motion::ease;
use crate::tokens::{motion, size, space, typography};
use std::path::PathBuf;

/// How long a toast shows (`design-system.md`, Toast: 4 s; errors stay until
/// closed). Hovering any toast pauses every timer.
pub const AUTO_HIDE_MS: u64 = 4000;
/// Toasts shown at once; the oldest leaves first.
pub const STACK_MAX: usize = 3;

/// The colour of the toast icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// `color.accent.text`: a state the person turned on (cursor locked).
    Accent,
    /// `color.text.secondary`: neutral news (cursor released).
    Neutral,
    Success,
    Warning,
    /// Stays until closed.
    Error,
}

/// What the action button of a toast does. The app carries it out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToastAction {
    /// Opens the settings at App groups, where the card shows the result.
    ShowGroupResult(u64),
    /// Opens a folder in the file manager.
    OpenFolder(PathBuf),
}

/// One toast: an icon, a title, one line and an optional action button.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToastSpec {
    pub tone: Tone,
    /// An icon of [`crate::icons::ICONS`].
    pub icon: &'static str,
    pub title: String,
    pub line: String,
    /// The button label and what it does.
    pub action: Option<(String, ToastAction)>,
}

impl ToastSpec {
    pub fn new(
        tone: Tone,
        icon: &'static str,
        title: impl Into<String>,
        line: impl Into<String>,
    ) -> ToastSpec {
        ToastSpec {
            tone,
            icon,
            title: title.into(),
            line: line.into(),
            action: None,
        }
    }

    /// Adds an action button.
    pub fn with_action(mut self, label: impl Into<String>, action: ToastAction) -> ToastSpec {
        self.action = Some((label.into(), action));
        self
    }

    /// True when the toast stays until it is closed.
    pub fn sticky(&self) -> bool {
        self.tone == Tone::Error
    }
}

/// Receives the action of a pressed toast button, on the toast thread.
pub type ToastHandler = std::sync::Arc<dyn Fn(ToastAction) + Send + Sync>;

/// A part of a toast card under the pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Body,
    Close,
    Action,
}

/// The parts of one card, in pixels relative to the card's top left corner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CardLayout {
    pub width: i32,
    pub height: i32,
    pub mark: PxRect,
    pub icon: PxRect,
    /// The title line box (from the right of the icon).
    pub title: PxRect,
    pub line: PxRect,
    pub action: Option<PxRect>,
    pub close: PxRect,
}

fn px(points: f32, dpi: u32) -> i32 {
    logical_to_physical(points, dpi)
}

/// Lays out a card `size.toast-width` wide: `space.md` above and below,
/// `space.lg` on the left, the mark, the icon and the title on one line,
/// the line under it, the action button (`size.control-compact` high,
/// `space.md` padding around a label `action_text` pixels wide) under that,
/// and the close button in the top right corner.
pub fn card_layout(spec: &ToastSpec, dpi: u32, action_text: i32) -> CardLayout {
    let p = |v: f32| px(v, dpi);
    let width = p(size::TOAST_WIDTH);
    let top = p(space::MD);
    let title_h = p(typography::BODY_STRONG.line);
    let line_h = p(typography::CAPTION.line);
    let mid = top + title_h / 2;
    let mark_s = p(size::ICON_LG);
    let mark = PxRect {
        left: p(space::LG),
        top: mid - mark_s / 2,
        right: p(space::LG) + mark_s,
        bottom: mid - mark_s / 2 + mark_s,
    };
    let x = mark.right + p(space::MD);
    let close_s = p(size::CONTROL_COMPACT);
    let close = PxRect {
        left: width - p(space::SM) - close_s,
        top: mid - close_s / 2,
        right: width - p(space::SM),
        bottom: mid - close_s / 2 + close_s,
    };
    let text_right = close.left - p(space::SM);
    let icon_s = p(size::ICON_SM);
    let icon = PxRect {
        left: x,
        top: mid - icon_s / 2,
        right: x + icon_s,
        bottom: mid - icon_s / 2 + icon_s,
    };
    let title = PxRect {
        left: icon.right + p(space::SM),
        top,
        right: text_right,
        bottom: top + title_h,
    };
    let line = PxRect {
        left: x,
        top: title.bottom,
        right: text_right,
        bottom: title.bottom + line_h,
    };
    let mut bottom = line.bottom;
    let action = spec.action.as_ref().map(|_| {
        let t = line.bottom + p(space::SM);
        let w = (action_text + 2 * p(space::MD)).min(text_right - x);
        bottom = t + p(size::CONTROL_COMPACT);
        PxRect {
            left: x,
            top: t,
            right: x + w,
            bottom,
        }
    });
    CardLayout {
        width,
        height: bottom + p(space::MD),
        mark,
        icon,
        title,
        line,
        action,
        close,
    }
}

impl CardLayout {
    /// The part at a point relative to the card, or `None` outside it.
    pub fn hit(&self, x: i32, y: i32) -> Option<Part> {
        if x < 0 || y < 0 || x >= self.width || y >= self.height {
            return None;
        }
        if self.close.contains(x, y) {
            return Some(Part::Close);
        }
        if self.action.is_some_and(|a| a.contains(x, y)) {
            return Some(Part::Action);
        }
        Some(Part::Body)
    }
}

/// Places the cards (heights in pixels, oldest first) in the bottom right of
/// the work area, `space.md` from its edges, `space.sm` apart, the newest at
/// the bottom. When `avoid` (an open quick panel) sits in the same corner,
/// the stack goes above it.
pub fn stack_rects(heights: &[i32], work: PxRect, dpi: u32, avoid: Option<PxRect>) -> Vec<PxRect> {
    let margin = px(space::MD, dpi);
    let gap = px(space::SM, dpi);
    let width = px(size::TOAST_WIDTH, dpi);
    let right = work.right - margin;
    let left = right - width;
    let mut bottom = work.bottom - margin;
    if let Some(a) = avoid {
        let overlaps_x = a.left < right && a.right > left;
        let in_work = a.top < work.bottom && a.bottom > work.top;
        if overlaps_x && in_work && a.top - gap < bottom {
            bottom = a.top - margin;
        }
    }
    let mut out = vec![PxRect::from_size(0, 0, 0, 0); heights.len()];
    for (i, h) in heights.iter().enumerate().rev() {
        out[i] = PxRect {
            left,
            top: bottom - h,
            right,
            bottom,
        };
        bottom -= h + gap;
    }
    out
}

/// One toast on screen.
#[derive(Debug, Clone, PartialEq)]
pub struct Toast {
    pub id: u64,
    pub spec: ToastSpec,
    /// Milliseconds shown with the timer running.
    shown: u64,
    born: u64,
    leaving: Option<u64>,
    /// The part under the pointer.
    pub hover: Option<Part>,
    /// The part the pointer was pressed on.
    pub pressed: Option<Part>,
}

impl Toast {
    /// True once the toast fades out.
    pub fn leaving(&self) -> bool {
        self.leaving.is_some()
    }
}

/// The toasts on screen, oldest first.
#[derive(Debug, Clone, PartialEq)]
pub struct Stack {
    items: Vec<Toast>,
    next: u64,
    last: u64,
    reduced: bool,
}

impl Stack {
    /// An empty stack; with `reduced` motion toasts appear and go at once.
    pub fn new(reduced: bool) -> Stack {
        Stack {
            items: Vec::new(),
            next: 1,
            last: 0,
            reduced,
        }
    }

    /// Turns reduced motion on or off for the toasts that come next.
    pub fn set_reduced(&mut self, reduced: bool) {
        self.reduced = reduced;
    }

    /// Adds a toast at the bottom; the oldest leaves when more than
    /// [`STACK_MAX`] would show.
    pub fn push(&mut self, spec: ToastSpec, now: u64) -> u64 {
        self.advance(now);
        let id = self.next;
        self.next += 1;
        self.items.push(Toast {
            id,
            spec,
            shown: 0,
            born: now,
            leaving: None,
            hover: None,
            pressed: None,
        });
        while self.items.iter().filter(|t| !t.leaving()).count() > STACK_MAX {
            if let Some(old) = self.items.iter_mut().find(|t| !t.leaving()) {
                old.leaving = Some(now);
            }
        }
        self.prune(now);
        id
    }

    fn exit_ms(&self) -> u64 {
        if self.reduced {
            0
        } else {
            motion::EXIT_MS as u64
        }
    }

    fn advance(&mut self, now: u64) {
        let dt = now.saturating_sub(self.last);
        self.last = self.last.max(now);
        let paused = self.items.iter().any(|t| t.hover.is_some());
        for t in self.items.iter_mut().filter(|t| t.leaving.is_none()) {
            if !paused {
                t.shown += dt;
            }
            if !t.spec.sticky() && t.shown >= AUTO_HIDE_MS {
                t.leaving = Some(now);
            }
        }
    }

    fn prune(&mut self, now: u64) {
        let exit = self.exit_ms();
        self.items.retain(|t| {
            t.leaving
                .is_none_or(|at| now.saturating_sub(at) < exit.max(1))
        });
        if exit == 0 {
            self.items.retain(|t| t.leaving.is_none());
        }
    }

    /// Runs the timers to `now` and removes toasts that have faded out.
    pub fn tick(&mut self, now: u64) {
        self.advance(now);
        self.prune(now);
    }

    /// The toasts on screen, oldest first, including those fading out.
    pub fn toasts(&self) -> &[Toast] {
        &self.items
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    fn get(&mut self, id: u64) -> Option<&mut Toast> {
        self.items.iter_mut().find(|t| t.id == id)
    }

    /// Sets the part under the pointer; `None` for every toast when `id` is
    /// `None`. Returns true when something changed.
    pub fn hover(&mut self, id: Option<u64>, part: Option<Part>, now: u64) -> bool {
        self.advance(now);
        let mut changed = false;
        for t in &mut self.items {
            let want = if Some(t.id) == id { part } else { None };
            if t.hover != want {
                t.hover = want;
                changed = true;
            }
            if t.hover.is_none() {
                t.pressed = None;
            }
        }
        changed
    }

    /// A press on a part.
    pub fn press(&mut self, id: u64, part: Part) {
        if let Some(t) = self.get(id) {
            t.pressed = Some(part);
        }
    }

    /// A release on a part: a click when it is the pressed part. The close
    /// button closes the toast; the action button closes it and returns its
    /// action.
    pub fn release(&mut self, id: u64, part: Option<Part>, now: u64) -> Option<ToastAction> {
        let t = self.get(id)?;
        let pressed = t.pressed.take();
        if pressed.is_none() || pressed != part || t.leaving.is_some() {
            return None;
        }
        match part? {
            Part::Body => None,
            Part::Close => {
                self.close(id, now);
                None
            }
            Part::Action => {
                let action = self.get(id)?.spec.action.clone().map(|(_, a)| a);
                self.close(id, now);
                action
            }
        }
    }

    /// Starts the fade out of a toast.
    pub fn close(&mut self, id: u64, now: u64) {
        self.advance(now);
        if let Some(t) = self.get(id) {
            t.leaving.get_or_insert(now);
        }
        self.prune(now);
    }

    /// Esc: closes the newest toast that is not leaving.
    pub fn escape(&mut self, now: u64) {
        if let Some(id) = self.items.iter().rev().find(|t| !t.leaving()).map(|t| t.id) {
            self.close(id, now);
        }
    }

    /// Opacity (0 to 1) and downward offset in points of a toast at a time:
    /// in with `motion.enter`, `motion.ease.decelerate` and
    /// `motion.enter-offset`, out with a `motion.exit` fade.
    pub fn motion(&self, toast: &Toast, now: u64) -> (f32, f32) {
        if self.reduced {
            return (1.0, 0.0);
        }
        if let Some(at) = toast.leaving {
            let t = now.saturating_sub(at) as f32 / motion::EXIT_MS as f32;
            return (1.0 - ease(motion::EASE_ACCELERATE, t), 0.0);
        }
        let t = now.saturating_sub(toast.born) as f32 / motion::ENTER_MS as f32;
        let e = ease(motion::EASE_DECELERATE, t);
        (e, (1.0 - e) * motion::ENTER_OFFSET)
    }

    /// True while a toast moves or fades.
    pub fn animating(&self, now: u64) -> bool {
        !self.reduced
            && self.items.iter().any(|t| match t.leaving {
                Some(at) => now.saturating_sub(at) < motion::EXIT_MS as u64,
                None => now.saturating_sub(t.born) < motion::ENTER_MS as u64,
            })
    }

    /// Milliseconds until the next toast times out, for a timer; `None` when
    /// nothing will time out (empty, errors only, or paused by hover).
    pub fn next_timeout(&self) -> Option<u64> {
        if self.items.iter().any(|t| t.hover.is_some()) {
            return None;
        }
        self.items
            .iter()
            .filter(|t| t.leaving.is_none() && !t.spec.sticky())
            .map(|t| AUTO_HIDE_MS.saturating_sub(t.shown))
            .min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(tone: Tone, title: &str) -> ToastSpec {
        ToastSpec::new(tone, "info-filled", title, "line")
    }

    fn titles(s: &Stack) -> Vec<&str> {
        s.toasts()
            .iter()
            .filter(|t| !t.leaving())
            .map(|t| t.spec.title.as_str())
            .collect()
    }

    #[test]
    fn a_card_is_the_toast_width_and_grows_with_an_action() {
        for dpi in [96u32, 110, 120, 144, 168, 192] {
            let plain = card_layout(&spec(Tone::Accent, "t"), dpi, 0);
            assert_eq!(plain.width, px(size::TOAST_WIDTH, dpi));
            // 12 + 20 + 16 + 12 points
            assert!((plain.height - px(60.0, dpi)).abs() <= 2, "{dpi}");
            let with = card_layout(
                &spec(Tone::Warning, "t")
                    .with_action("Show details", ToastAction::ShowGroupResult(1)),
                dpi,
                px(80.0, dpi),
            );
            // + 8 + 24 points
            assert!((with.height - px(92.0, dpi)).abs() <= 3, "{dpi}");
            let a = with.action.unwrap();
            assert_eq!(a.height(), px(size::CONTROL_COMPACT, dpi));
            assert_eq!(a.left, with.line.left);
            assert!(with.close.right < with.width && with.close.left > with.title.right);
            assert!(with.mark.right < with.icon.left && with.icon.right < with.title.left);
            assert!(a.bottom <= with.height - px(space::MD, dpi) + 1);
        }
    }

    #[test]
    fn the_sketch_positions_hold_at_100_percent() {
        let l = card_layout(
            &spec(Tone::Warning, "t").with_action("Show details", ToastAction::ShowGroupResult(1)),
            96,
            80,
        );
        assert_eq!((l.mark.left, l.mark.top, l.mark.width()), (16, 10, 24));
        assert_eq!((l.icon.left, l.title.left, l.line.left), (52, 76, 52));
        assert_eq!((l.close.left, l.close.top, l.close.width()), (328, 10, 24));
        assert_eq!(
            l.action.unwrap(),
            PxRect {
                left: 52,
                top: 56,
                right: 156,
                bottom: 80
            }
        );
    }

    #[test]
    fn the_hit_test_finds_close_action_and_body() {
        let l = card_layout(
            &spec(Tone::Warning, "t").with_action("Go", ToastAction::ShowGroupResult(1)),
            96,
            20,
        );
        assert_eq!(l.hit(l.close.left + 2, l.close.top + 2), Some(Part::Close));
        let a = l.action.unwrap();
        assert_eq!(l.hit(a.left + 2, a.top + 2), Some(Part::Action));
        assert_eq!(l.hit(4, 4), Some(Part::Body));
        assert_eq!(l.hit(-1, 4), None);
        assert_eq!(l.hit(4, l.height), None);
    }

    #[test]
    fn the_stack_sits_in_the_bottom_right_newest_at_the_bottom() {
        let work = PxRect {
            left: 1920,
            top: 0,
            right: 3840,
            bottom: 1040,
        };
        let r = stack_rects(&[60, 92, 60], work, 96, None);
        assert_eq!(r[2].right, 3840 - 12);
        assert_eq!(r[2].bottom, 1040 - 12);
        assert_eq!(r[2].width(), 360);
        assert_eq!(r[1].bottom, r[2].top - 8);
        assert_eq!(r[0].bottom, r[1].top - 8);
        assert_eq!(r[1].height(), 92);
        // negative coordinates (a display left of the primary one)
        let left = PxRect {
            left: -1920,
            top: -200,
            right: 0,
            bottom: 840,
        };
        let r = stack_rects(&[60], left, 144, None);
        assert_eq!((r[0].right, r[0].bottom), (-18, 822));
        assert_eq!(r[0].width(), 540);
    }

    #[test]
    fn the_stack_goes_above_an_open_quick_panel() {
        let work = PxRect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        };
        let panel = PxRect {
            left: 1548,
            top: 584,
            right: 1908,
            bottom: 1028,
        };
        let r = stack_rects(&[60, 60], work, 96, Some(panel));
        assert_eq!(r[1].bottom, panel.top - 12);
        assert!(r.iter().all(|c| c.bottom <= panel.top));
        // a panel on another display changes nothing
        let other = PxRect {
            left: -400,
            top: 584,
            right: -40,
            bottom: 1028,
        };
        assert_eq!(stack_rects(&[60], work, 96, Some(other))[0].bottom, 1028);
    }

    #[test]
    fn at_most_three_show_and_the_oldest_leaves_first() {
        let mut s = Stack::new(true);
        for i in 0..4 {
            s.push(spec(Tone::Success, &format!("t{i}")), i * 10);
        }
        assert_eq!(titles(&s), ["t1", "t2", "t3"]);
        assert_eq!(s.toasts().len(), 3, "reduced motion removes at once");
        let mut m = Stack::new(false);
        for i in 0..4 {
            m.push(spec(Tone::Success, &format!("t{i}")), i * 10);
        }
        assert_eq!(titles(&m), ["t1", "t2", "t3"]);
        assert_eq!(m.toasts().len(), 4, "t0 fades out");
        m.tick(30 + motion::EXIT_MS as u64);
        assert_eq!(m.toasts().len(), 3);
    }

    #[test]
    fn toasts_time_out_errors_stay_and_hover_pauses() {
        let mut s = Stack::new(true);
        let ok = s.push(spec(Tone::Success, "ok"), 0);
        s.push(spec(Tone::Error, "err"), 0);
        assert_eq!(s.next_timeout(), Some(AUTO_HIDE_MS));
        s.tick(1000);
        assert!(s.hover(Some(ok), Some(Part::Body), 1000));
        assert_eq!(s.next_timeout(), None);
        s.tick(9000);
        assert_eq!(titles(&s), ["ok", "err"], "paused while hovered");
        s.hover(None, None, 9000);
        assert_eq!(s.next_timeout(), Some(AUTO_HIDE_MS - 1000));
        s.tick(9000 + 2999);
        assert_eq!(titles(&s), ["ok", "err"]);
        s.tick(12000);
        assert_eq!(titles(&s), ["err"], "errors stay");
        s.tick(100_000);
        assert_eq!(titles(&s), ["err"]);
    }

    #[test]
    fn close_action_and_escape() {
        let mut s = Stack::new(true);
        let a = s.push(
            spec(Tone::Warning, "a").with_action("Show details", ToastAction::ShowGroupResult(7)),
            0,
        );
        let b = s.push(spec(Tone::Success, "b"), 0);
        // a release without a press on the same part is no click
        s.press(a, Part::Body);
        assert_eq!(s.release(a, Some(Part::Action), 10), None);
        assert_eq!(titles(&s), ["a", "b"]);
        s.press(a, Part::Action);
        assert_eq!(
            s.release(a, Some(Part::Action), 10),
            Some(ToastAction::ShowGroupResult(7))
        );
        assert_eq!(titles(&s), ["b"]);
        let c = s.push(spec(Tone::Error, "c"), 20);
        s.escape(30);
        assert_eq!(titles(&s), ["b"], "Esc closes the newest");
        s.press(b, Part::Close);
        assert_eq!(s.release(b, Some(Part::Close), 40), None);
        assert!(s.is_empty());
        let _ = c;
    }

    #[test]
    fn motion_follows_the_tokens_and_reduced_motion_is_still() {
        let mut s = Stack::new(false);
        let id = s.push(spec(Tone::Success, "a"), 1000);
        let t = s.toasts()[0].clone();
        assert_eq!(s.motion(&t, 1000), (0.0, motion::ENTER_OFFSET));
        let (a, dy) = s.motion(&t, 1000 + motion::ENTER_MS as u64);
        assert!((a - 1.0).abs() < 1e-3 && dy.abs() < 1e-3);
        assert!(s.animating(1100) && !s.animating(1000 + motion::ENTER_MS as u64));
        s.close(id, 2000);
        let t = s.toasts()[0].clone();
        assert!(s.motion(&t, 2000).0 > 0.99);
        assert!(s.motion(&t, 2000 + motion::EXIT_MS as u64).0 < 0.01);
        let mut r = Stack::new(true);
        r.push(spec(Tone::Success, "a"), 0);
        let t = r.toasts()[0].clone();
        assert_eq!(r.motion(&t, 0), (1.0, 0.0));
        assert!(!r.animating(0));
    }
}
