//! The accessibility tree of the toast window, as an AccessKit update.
//! Pure: built from the stack and the card rectangles, so it is tested
//! without a screen reader; the toast window hands it to the Windows adapter.
//!
//! Window `DisplayWise notification`
//! - a status node per toast on screen, announced politely (errors
//!   assertively): its name is the title and the line as one sentence, so a
//!   screen reader reads the whole notification when the node appears
//!   - the action button, when the toast has one
//!   - button `Close`
//!
//! A toast that is fading out is no longer in the tree.

use crate::geometry::PxRect;
use crate::toast::{CardLayout, Part, Stack, ToastSpec, Tone};
use accesskit::{Action, Live, Node, NodeId, Rect, Role, TreeId, TreeInfo, TreeUpdate};
use std::collections::HashMap;

/// Name of the toast window.
pub const WINDOW_NAME: &str = "DisplayWise notification";
/// Name of the close button of a toast.
pub const CLOSE_LABEL: &str = "Close";

pub const ROOT: NodeId = NodeId(1);
const FIRST: u64 = 100;

/// The node of a toast, or of one of its buttons.
pub fn node_id(toast: u64, part: Part) -> NodeId {
    NodeId(
        FIRST
            + 4 * toast
            + match part {
                Part::Body => 0,
                Part::Action => 1,
                Part::Close => 2,
            },
    )
}

/// The toast and the button a node stands for, for actions from assistive
/// technology. None for the window and the toast nodes themselves.
pub fn part_for(id: NodeId) -> Option<(u64, Part)> {
    let n = id.0.checked_sub(FIRST)?;
    let part = match n % 4 {
        1 => Part::Action,
        2 => Part::Close,
        _ => return None,
    };
    Some((n / 4, part))
}

/// What a screen reader says for a toast: the title and the line as one
/// sentence.
pub fn announcement(spec: &ToastSpec) -> String {
    let title = spec.title.trim();
    let line = spec.line.trim();
    match (title.is_empty(), line.is_empty()) {
        (_, true) => title.to_owned(),
        (true, false) => line.to_owned(),
        (false, false) if title.ends_with(['.', '!', '?']) => format!("{title} {line}"),
        (false, false) => format!("{title}. {line}"),
    }
}

fn bounds(r: PxRect, surface: PxRect) -> Rect {
    Rect {
        x0: (r.left - surface.left) as f64,
        y0: (r.top - surface.top) as f64,
        x1: (r.right - surface.left) as f64,
        y1: (r.bottom - surface.top) as f64,
    }
}

fn offset(part: PxRect, card: PxRect) -> PxRect {
    PxRect {
        left: card.left + part.left,
        top: card.top + part.top,
        right: card.left + part.right,
        bottom: card.top + part.bottom,
    }
}

/// The full tree. `placed` holds the card rectangles on screen, `layouts`
/// the parts of each card and `surface` the window rectangle, all in screen
/// pixels. A toast without a placed card gets no bounds.
pub fn tree(
    stack: &Stack,
    placed: &[(u64, PxRect)],
    layouts: &HashMap<u64, CardLayout>,
    surface: PxRect,
) -> TreeUpdate {
    let mut nodes: Vec<(NodeId, Node)> = Vec::new();
    let mut children = Vec::new();
    for t in stack.toasts().iter().filter(|t| !t.leaving()) {
        let card = placed.iter().find(|(id, _)| *id == t.id).map(|(_, r)| *r);
        let layout = layouts.get(&t.id);
        let mut buttons = Vec::new();
        if let Some((label, _)) = &t.spec.action {
            let mut b = Node::new(Role::Button);
            b.set_label(label.clone());
            b.add_action(Action::Click);
            if let (Some(c), Some(a)) = (card, layout.and_then(|l| l.action)) {
                b.set_bounds(bounds(offset(a, c), surface));
            }
            nodes.push((node_id(t.id, Part::Action), b));
            buttons.push(node_id(t.id, Part::Action));
        }
        let mut close = Node::new(Role::Button);
        close.set_label(CLOSE_LABEL);
        close.add_action(Action::Click);
        if let (Some(c), Some(l)) = (card, layout) {
            close.set_bounds(bounds(offset(l.close, c), surface));
        }
        nodes.push((node_id(t.id, Part::Close), close));
        buttons.push(node_id(t.id, Part::Close));

        let mut status = Node::new(Role::Status);
        status.set_label(announcement(&t.spec));
        status.set_live(if t.spec.tone == Tone::Error {
            Live::Assertive
        } else {
            Live::Polite
        });
        status.set_live_atomic();
        if let Some(c) = card {
            status.set_bounds(bounds(c, surface));
        }
        status.set_children(buttons);
        nodes.push((node_id(t.id, Part::Body), status));
        children.push(node_id(t.id, Part::Body));
    }
    let mut root = Node::new(Role::Window);
    root.set_label(WINDOW_NAME);
    root.set_bounds(bounds(surface, surface));
    root.set_children(children);
    nodes.push((ROOT, root));
    TreeUpdate {
        nodes,
        tree: Some(TreeInfo::new(ROOT)),
        tree_id: TreeId::ROOT,
        focus: ROOT,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panel_a11y::dump;
    use crate::toast::{card_layout, ToastAction};

    fn lock() -> ToastSpec {
        ToastSpec::new(
            Tone::Accent,
            "cursor-lock-filled",
            "Cursor locked to display 2",
            "Press Ctrl+Alt+L to release it.",
        )
    }

    fn error() -> ToastSpec {
        ToastSpec::new(
            Tone::Error,
            "error-filled",
            "Could not launch the group",
            "editor.exe could not start.",
        )
        .with_action("Show details", ToastAction::ShowGroupResult(4))
    }

    fn placed(stack: &Stack) -> (Vec<(u64, PxRect)>, HashMap<u64, CardLayout>, PxRect) {
        let surface = PxRect::from_size(1500, 700, 400, 360);
        let mut layouts = HashMap::new();
        let mut rects = Vec::new();
        let mut top = surface.top + 10;
        for t in stack.toasts() {
            let l = card_layout(&t.spec, 96, 80);
            rects.push((
                t.id,
                PxRect::from_size(surface.left + 10, top, l.width as u32, l.height as u32),
            ));
            top += l.height + 8;
            layouts.insert(t.id, l);
        }
        (rects, layouts, surface)
    }

    fn node(update: &TreeUpdate, id: NodeId) -> &Node {
        &update.nodes.iter().find(|(n, _)| *n == id).unwrap().1
    }

    #[test]
    fn a_toast_is_a_polite_status_that_reads_title_and_line() {
        let mut stack = Stack::new(true);
        let id = stack.push(lock(), 0);
        let (rects, layouts, surface) = placed(&stack);
        let t = tree(&stack, &rects, &layouts, surface);
        assert_eq!(
            dump(&t),
            "Window \"DisplayWise notification\" focused\n  \
             Status \"Cursor locked to display 2. Press Ctrl+Alt+L to release it.\" live=Polite\n    \
             Button \"Close\"\n"
        );
        let status = node(&t, node_id(id, Part::Body));
        assert!(status.is_live_atomic());
        // bounds are relative to the window: the card sits 10 px inside it
        let b = status.bounds().unwrap();
        assert_eq!((b.x0, b.y0), (10.0, 10.0));
        let close = node(&t, node_id(id, Part::Close)).bounds().unwrap();
        assert!(close.x0 > b.x0 && close.x1 <= b.x1 && close.y0 >= b.y0);
        assert!(node(&t, node_id(id, Part::Close)).supports_action(Action::Click));
    }

    #[test]
    fn an_error_is_assertive_and_its_action_button_is_named() {
        let mut stack = Stack::new(true);
        stack.push(lock(), 0);
        let e = stack.push(error(), 10);
        let (rects, layouts, surface) = placed(&stack);
        let t = tree(&stack, &rects, &layouts, surface);
        assert_eq!(
            dump(&t),
            "Window \"DisplayWise notification\" focused\n  \
             Status \"Cursor locked to display 2. Press Ctrl+Alt+L to release it.\" live=Polite\n    \
             Button \"Close\"\n  \
             Status \"Could not launch the group. editor.exe could not start.\" live=Assertive\n    \
             Button \"Show details\"\n    \
             Button \"Close\"\n"
        );
        assert_eq!(part_for(node_id(e, Part::Action)), Some((e, Part::Action)));
        assert_eq!(part_for(node_id(e, Part::Close)), Some((e, Part::Close)));
        assert_eq!(part_for(node_id(e, Part::Body)), None);
        assert_eq!(part_for(ROOT), None);
    }

    #[test]
    fn a_closed_toast_leaves_the_tree_and_an_empty_stack_has_a_bare_window() {
        let mut stack = Stack::new(true);
        let id = stack.push(lock(), 0);
        stack.close(id, 5);
        let t = tree(&stack, &[], &HashMap::new(), PxRect::from_size(0, 0, 0, 0));
        assert_eq!(dump(&t), "Window \"DisplayWise notification\" focused\n");
    }

    #[test]
    fn the_announcement_joins_title_and_line_once() {
        let mut s = lock();
        s.line = String::new();
        assert_eq!(announcement(&s), "Cursor locked to display 2");
        s.title = "Saved!".into();
        s.line = "Shot.png".into();
        assert_eq!(announcement(&s), "Saved! Shot.png");
        s.title = " ".into();
        assert_eq!(announcement(&s), "Shot.png");
    }
}
