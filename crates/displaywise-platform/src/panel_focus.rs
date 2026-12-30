//! Keyboard focus of the quick panel. Pure: the window turns key messages
//! into [`Key`] values and does what [`Focus::key`] returns.
//!
//! Tab and Shift+Tab move between the stops in reading order: the settings
//! button, each tile, the display mode control (one stop), the `Edit` link
//! and each group row, or the empty state button. Inside the display mode
//! control the arrow keys move between the segments; they do not apply a
//! mode, Enter or Space does, because a mode change reconfigures the
//! displays. Outside it the arrow keys move to the previous or next stop.
//! Controls that cannot be pressed are skipped. The focus ring shows only
//! after a key moved the focus, never after a mouse press.

use crate::panel_layout::{CellKind, Layout, PanelItem};
use crate::projection::ProjectionMode;

/// A key the panel reacts to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Tab,
    /// Shift+Tab.
    BackTab,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    Enter,
    Space,
    Escape,
}

/// What the window does after a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyAction {
    /// Nothing changed.
    None,
    /// The focus moved; repaint.
    Moved,
    /// Press this item, as a click would.
    Activate(PanelItem),
    /// Close the panel.
    Close,
}

/// The focused control and whether its ring is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Focus {
    pub item: Option<PanelItem>,
    /// True after keyboard navigation; a mouse press hides the ring.
    pub visible: bool,
}

/// One Tab stop: a control, or the segments of the display mode control.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Stop {
    One(PanelItem),
    Segments(Vec<PanelItem>),
}

fn stops(layout: &Layout) -> Vec<Stop> {
    let mut out: Vec<Stop> = Vec::new();
    for c in layout.cells.iter().filter(|c| c.state.pressable()) {
        match c.kind {
            CellKind::Segment(_) => match out.last_mut() {
                Some(Stop::Segments(list)) => list.push(c.item),
                _ => out.push(Stop::Segments(vec![c.item])),
            },
            _ => out.push(Stop::One(c.item)),
        }
    }
    out
}

fn stop_of(stops: &[Stop], item: PanelItem) -> Option<usize> {
    stops.iter().position(|s| match s {
        Stop::One(i) => *i == item,
        Stop::Segments(list) => list.contains(&item),
    })
}

/// The item focus lands on when it enters a stop: for the display mode
/// control the segment of the current mode, else its first segment.
fn landing(stop: &Stop, mode: Option<ProjectionMode>) -> PanelItem {
    match stop {
        Stop::One(item) => *item,
        Stop::Segments(list) => mode
            .map(PanelItem::Projection)
            .filter(|m| list.contains(m))
            .unwrap_or(list[0]),
    }
}

impl Focus {
    /// The focused item when its ring is shown.
    pub fn ring(&self) -> Option<PanelItem> {
        self.item.filter(|_| self.visible)
    }

    /// A mouse or touch press moved the focus to `item` without a ring.
    pub fn pointer(&mut self, item: Option<PanelItem>) {
        if item.is_some() {
            self.item = item;
        }
        self.visible = false;
    }

    /// Drops the focus when its control is gone or can no longer be pressed.
    pub fn sync(&mut self, layout: &Layout) {
        if let Some(item) = self.item {
            let alive = layout
                .cell(item)
                .map(|c| c.state.pressable())
                .unwrap_or(false);
            if !alive {
                self.item = None;
            }
        }
    }

    /// Handles a key; `mode` is the display mode in use.
    pub fn key(&mut self, layout: &Layout, mode: Option<ProjectionMode>, key: Key) -> KeyAction {
        if key == Key::Escape {
            return KeyAction::Close;
        }
        let stops = stops(layout);
        if stops.is_empty() {
            return KeyAction::None;
        }
        let current = self.item.and_then(|i| stop_of(&stops, i));
        match key {
            Key::Enter | Key::Space => {
                return match self.item {
                    Some(item) if current.is_some() => KeyAction::Activate(item),
                    _ => KeyAction::None,
                };
            }
            Key::Escape => unreachable!(),
            _ => {}
        }
        let n = stops.len();
        let step_stop = |forward: bool| -> usize {
            match current {
                None if forward => 0,
                None => n - 1,
                Some(i) if forward => (i + 1) % n,
                Some(i) => (i + n - 1) % n,
            }
        };
        let in_segments = match current.map(|i| &stops[i]) {
            Some(Stop::Segments(list)) => Some(list),
            _ => None,
        };
        let target = match (key, in_segments) {
            (Key::Tab, _) => landing(&stops[step_stop(true)], mode),
            (Key::BackTab, _) => landing(&stops[step_stop(false)], mode),
            (Key::Left | Key::Up | Key::Right | Key::Down | Key::Home | Key::End, Some(list)) => {
                let at = self
                    .item
                    .and_then(|i| list.iter().position(|x| *x == i))
                    .unwrap_or(0);
                let len = list.len();
                list[match key {
                    Key::Left | Key::Up => (at + len - 1) % len,
                    Key::Right | Key::Down => (at + 1) % len,
                    Key::Home => 0,
                    _ => len - 1,
                }]
            }
            (Key::Left | Key::Up, None) => landing(&stops[step_stop(false)], mode),
            (Key::Right | Key::Down, None) => landing(&stops[step_stop(true)], mode),
            (Key::Home, None) => landing(&stops[0], mode),
            (Key::End, None) => landing(&stops[n - 1], mode),
            _ => return KeyAction::None,
        };
        let changed = self.item != Some(target) || !self.visible;
        self.item = Some(target);
        self.visible = true;
        if changed {
            KeyAction::Moved
        } else {
            KeyAction::None
        }
    }

    /// Every focusable item in Tab order (the display mode control counts
    /// as its landing segment), for tests and the accessibility dump.
    pub fn order(layout: &Layout, mode: Option<ProjectionMode>) -> Vec<PanelItem> {
        stops(layout).iter().map(|s| landing(s, mode)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panel_layout::tests::sample;
    use crate::panel_layout::{layout, ItemState, SettingsPage};
    use ProjectionMode::*;

    fn walk(focus: &mut Focus, l: &Layout, keys: &[Key]) -> Vec<Option<PanelItem>> {
        keys.iter()
            .map(|k| {
                focus.key(l, Some(Extend), *k);
                focus.item
            })
            .collect()
    }

    #[test]
    fn tab_walks_every_control_once_and_skips_disabled_ones() {
        let l = layout(&sample(2, ""), 96);
        let order = Focus::order(&l, Some(Extend));
        assert_eq!(
            order,
            vec![
                PanelItem::Settings(SettingsPage::QuickPanel),
                PanelItem::ShowDesktop,
                PanelItem::Screenshot,
                PanelItem::Record,
                PanelItem::Mic,
                // the cursor lock tile of the sample is disabled
                PanelItem::Projection(Extend),
                PanelItem::Settings(SettingsPage::AppGroups),
                PanelItem::Group(7),
                PanelItem::Group(8),
            ]
        );
        let mut f = Focus::default();
        let seen = walk(&mut f, &l, &[Key::Tab; 10]);
        assert_eq!(
            seen.iter().map(|i| i.unwrap()).collect::<Vec<_>>()[..9],
            order[..]
        );
        assert_eq!(seen[9], Some(order[0]), "Tab wraps");
        assert!(f.visible);
        let back = walk(&mut f, &l, &[Key::BackTab, Key::BackTab]);
        assert_eq!(back, vec![Some(order[8]), Some(order[7])]);
    }

    #[test]
    fn arrows_move_between_segments_and_wrap_without_applying_a_mode() {
        let l = layout(&sample(0, ""), 96);
        let mut f = Focus::default();
        // Tab to the control: it lands on the current mode
        for _ in 0..6 {
            f.key(&l, Some(Duplicate), Key::Tab);
        }
        assert_eq!(f.item, Some(PanelItem::Projection(Duplicate)));
        let moves = [
            Key::Right,
            Key::Right,
            Key::Right,
            Key::Left,
            Key::Home,
            Key::End,
        ];
        let got: Vec<_> = moves
            .iter()
            .map(|k| {
                assert_eq!(f.key(&l, Some(Duplicate), *k), KeyAction::Moved);
                f.item.unwrap()
            })
            .collect();
        assert_eq!(
            got,
            [
                Extend,
                SecondScreenOnly,
                PcScreenOnly,
                SecondScreenOnly,
                PcScreenOnly,
                SecondScreenOnly
            ]
            .map(PanelItem::Projection)
        );
        assert_eq!(
            f.key(&l, Some(Duplicate), Key::Up),
            KeyAction::Moved,
            "up is previous"
        );
        assert_eq!(f.item, Some(PanelItem::Projection(Extend)));
        // Tab leaves the control as one stop
        f.key(&l, Some(Duplicate), Key::Tab);
        assert_eq!(f.item, Some(PanelItem::Settings(SettingsPage::AppGroups)));
        // with an unknown mode the control is entered at its first segment
        f.key(&l, None, Key::BackTab);
        assert_eq!(f.item, Some(PanelItem::Projection(PcScreenOnly)));
    }

    #[test]
    fn enter_and_space_press_the_focused_control_and_escape_closes() {
        let l = layout(&sample(1, ""), 96);
        let mut f = Focus::default();
        assert_eq!(
            f.key(&l, None, Key::Enter),
            KeyAction::None,
            "nothing focused"
        );
        f.key(&l, None, Key::Tab);
        f.key(&l, None, Key::Tab);
        assert_eq!(
            f.key(&l, None, Key::Enter),
            KeyAction::Activate(PanelItem::ShowDesktop)
        );
        assert_eq!(
            f.key(&l, None, Key::Space),
            KeyAction::Activate(PanelItem::ShowDesktop)
        );
        assert_eq!(f.key(&l, None, Key::Escape), KeyAction::Close);
        assert_eq!(
            Focus::default().key(&l, None, Key::Escape),
            KeyAction::Close
        );
    }

    #[test]
    fn arrows_outside_the_control_step_through_the_stops() {
        let l = layout(&sample(1, ""), 96);
        let mut f = Focus::default();
        f.key(&l, None, Key::Down);
        assert_eq!(f.item, Some(PanelItem::Settings(SettingsPage::QuickPanel)));
        f.key(&l, None, Key::Right);
        assert_eq!(f.item, Some(PanelItem::ShowDesktop));
        f.key(&l, None, Key::Up);
        assert_eq!(f.item, Some(PanelItem::Settings(SettingsPage::QuickPanel)));
        f.key(&l, None, Key::End);
        assert_eq!(f.item, Some(PanelItem::Group(7)));
    }

    #[test]
    fn a_mouse_press_hides_the_ring_and_a_gone_control_drops_the_focus() {
        let mut view = sample(2, "");
        let l = layout(&view, 96);
        let mut f = Focus::default();
        f.key(&l, None, Key::Tab);
        assert!(f.ring().is_some());
        f.pointer(Some(PanelItem::Group(8)));
        assert_eq!((f.item, f.ring()), (Some(PanelItem::Group(8)), None));
        view.groups[1].state = ItemState::Busy;
        f.sync(&layout(&view, 96));
        assert_eq!(f.item, None);
        f.pointer(Some(PanelItem::Mic));
        view.groups.clear();
        f.sync(&layout(&view, 96));
        assert_eq!(f.item, Some(PanelItem::Mic), "still there");
    }
}
