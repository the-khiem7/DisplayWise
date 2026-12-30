//! The accessibility tree of the quick panel window, as an AccessKit update.
//! Pure: built from the layout and the view, so it is tested without a
//! screen reader; the window hands it to the Windows adapter.
//!
//! Window `DisplayWise quick panel`
//! - button `Settings`
//! - group `Quick actions`: a button per tile (a toggle button for the
//!   microphone and the cursor lock), the state caption as description
//! - radio group `Display mode`: a radio button per mode, the current one
//!   checked
//! - link `Edit app groups`
//! - list `App groups`: a list item per group with a `Launch <name>` button,
//!   or the empty state group with its `Open App groups` button
//! - status line, announced politely (errors assertively)

use crate::panel_draw::{EMPTY_ACTION, EMPTY_LINE, EMPTY_TITLE, MODE_LABEL};
use crate::panel_layout::{CellKind, ItemState, Layout, PanelItem, PanelView, StatusKind};
use crate::projection::ProjectionMode;
use accesskit::{Action, Live, Node, NodeId, Rect, Role, Toggled, TreeId, TreeInfo, TreeUpdate};

/// Name of the panel window.
pub const WINDOW_NAME: &str = "DisplayWise quick panel";

pub const ROOT: NodeId = NodeId(1);
const TILES: NodeId = NodeId(2);
const MODES: NodeId = NodeId(3);
const GROUPS: NodeId = NodeId(4);
const STATUS: NodeId = NodeId(5);
const EMPTY: NodeId = NodeId(6);

/// The node of a cell.
pub fn node_id(kind: CellKind) -> NodeId {
    NodeId(match kind {
        CellKind::Settings => 10,
        CellKind::Tile(i) => 20 + i as u64,
        CellKind::Segment(i) => 40 + i as u64,
        CellKind::EditLink => 50,
        CellKind::EmptyAction => 51,
        CellKind::Group(i) => 1001 + 2 * i as u64,
    })
}

fn list_item_id(i: usize) -> NodeId {
    NodeId(1000 + 2 * i as u64)
}

/// The item a node stands for, for actions from assistive technology.
pub fn item_for(layout: &Layout, id: NodeId) -> Option<PanelItem> {
    layout
        .cells
        .iter()
        .find(|c| node_id(c.kind) == id)
        .map(|c| c.item)
}

fn bounds(r: crate::geometry::PxRect, origin: (i32, i32)) -> Rect {
    Rect {
        x0: (r.left + origin.0) as f64,
        y0: (r.top + origin.1) as f64,
        x1: (r.right + origin.0) as f64,
        y1: (r.bottom + origin.1) as f64,
    }
}

fn set_state(node: &mut Node, state: ItemState) {
    match state {
        ItemState::Normal | ItemState::Active => {
            node.add_action(Action::Click);
            node.add_action(Action::Focus);
        }
        ItemState::Busy => {
            node.set_busy();
            node.set_disabled();
        }
        ItemState::Disabled | ItemState::Unavailable => node.set_disabled(),
    }
}

/// The full tree. `origin` is the body position in the window's client
/// area (the shadow margin); `focus` the focused control.
pub fn tree(
    layout: &Layout,
    view: &PanelView,
    focus: Option<PanelItem>,
    origin: (i32, i32),
) -> TreeUpdate {
    let mut nodes: Vec<(NodeId, Node)> = Vec::new();
    let mut root_children = Vec::new();
    let mut tile_children = Vec::new();
    let mut mode_children = Vec::new();
    let mut group_children = Vec::new();
    let mut empty_children = Vec::new();
    let mut focus_id = ROOT;

    for cell in &layout.cells {
        let id = node_id(cell.kind);
        if focus == Some(cell.item) {
            focus_id = id;
        }
        let mut node;
        match cell.kind {
            CellKind::Settings => {
                node = Node::new(Role::Button);
                node.set_label("Settings");
                node.set_description("Open the quick panel settings");
                root_children.push(id);
            }
            CellKind::Tile(i) => {
                let tile = &view.tiles[i];
                node = Node::new(Role::Button);
                node.set_label(tile.label.clone());
                if !tile.caption.is_empty() {
                    node.set_description(tile.caption.clone());
                }
                if tile.toggle {
                    node.set_toggled(Toggled::from(tile.state == ItemState::Active));
                }
                tile_children.push(id);
            }
            CellKind::Segment(i) => {
                let mode = ProjectionMode::ALL[i];
                node = Node::new(Role::RadioButton);
                node.set_label(mode.label());
                node.set_toggled(Toggled::from(view.mode == Some(mode)));
                mode_children.push(id);
            }
            CellKind::EditLink => {
                node = Node::new(Role::Link);
                node.set_label("Edit app groups");
                root_children.push(id);
            }
            CellKind::Group(i) => {
                let row = &view.groups[i];
                let mut item = Node::new(Role::ListItem);
                item.set_label(row.name.clone());
                if !row.caption.is_empty() {
                    item.set_description(row.caption.clone());
                }
                item.set_bounds(bounds(cell.rect, origin));
                item.set_children(vec![id]);
                nodes.push((list_item_id(i), item));
                group_children.push(list_item_id(i));
                node = Node::new(Role::Button);
                node.set_label(format!("Launch {}", row.name));
            }
            CellKind::EmptyAction => {
                node = Node::new(Role::Button);
                node.set_label(EMPTY_ACTION);
                empty_children.push(id);
            }
        }
        node.set_bounds(bounds(cell.rect, origin));
        set_state(&mut node, cell.state);
        nodes.push((id, node));
    }

    // Groups of the order the panel reads in.
    let mut tiles = Node::new(Role::Group);
    tiles.set_label("Quick actions");
    tiles.set_children(tile_children);
    nodes.push((TILES, tiles));
    root_children.insert(1.min(root_children.len()), TILES);

    let mut modes = Node::new(Role::RadioGroup);
    modes.set_label(MODE_LABEL);
    modes.set_bounds(bounds(layout.segmented, origin));
    modes.set_children(mode_children);
    nodes.push((MODES, modes));
    root_children.insert(2.min(root_children.len()), MODES);

    if let Some(card) = layout.empty {
        let mut empty = Node::new(Role::Group);
        empty.set_label(EMPTY_TITLE);
        empty.set_description(EMPTY_LINE);
        empty.set_bounds(bounds(card, origin));
        empty.set_children(empty_children);
        nodes.push((EMPTY, empty));
        root_children.push(EMPTY);
    } else {
        let mut list = Node::new(Role::List);
        list.set_label(view.groups_label.clone());
        list.set_children(group_children);
        nodes.push((GROUPS, list));
        root_children.push(GROUPS);
    }

    if let Some(r) = layout.status {
        let mut status = Node::new(Role::Status);
        status.set_label(view.status.clone());
        status.set_live(if view.status_kind == StatusKind::Error {
            Live::Assertive
        } else {
            Live::Polite
        });
        if view.status_kind == StatusKind::Busy {
            status.set_busy();
        }
        status.set_bounds(bounds(r, origin));
        nodes.push((STATUS, status));
        root_children.push(STATUS);
    }

    let mut root = Node::new(Role::Window);
    root.set_label(WINDOW_NAME);
    root.set_bounds(bounds(layout.body(), origin));
    root.set_children(root_children);
    nodes.push((ROOT, root));

    TreeUpdate {
        nodes,
        tree: Some(TreeInfo::new(ROOT)),
        tree_id: TreeId::ROOT,
        focus: focus_id,
    }
}

/// A readable dump of a full tree: one line per node, indented by depth,
/// with its role, name and states.
pub fn dump(update: &TreeUpdate) -> String {
    let mut out = String::new();
    fn walk(out: &mut String, nodes: &[(NodeId, Node)], id: NodeId, depth: usize, focus: NodeId) {
        let Some(node) = nodes.iter().find(|(n, _)| *n == id).map(|(_, n)| n) else {
            return;
        };
        let mut line = format!("{}{:?}", "  ".repeat(depth), node.role());
        if let Some(label) = node.label() {
            line.push_str(&format!(" \"{label}\""));
        }
        if let Some(d) = node.description() {
            line.push_str(&format!(" desc=\"{d}\""));
        }
        match node.toggled() {
            Some(Toggled::True) => line.push_str(" checked"),
            Some(Toggled::False) => line.push_str(" unchecked"),
            _ => {}
        }
        if node.is_disabled() {
            line.push_str(" disabled");
        }
        if node.is_busy() {
            line.push_str(" busy");
        }
        if let Some(live) = node.live() {
            line.push_str(&format!(" live={live:?}"));
        }
        if id == focus {
            line.push_str(" focused");
        }
        out.push_str(&line);
        out.push('\n');
        for child in node.children() {
            walk(out, nodes, *child, depth + 1, focus);
        }
    }
    let root = update.tree.as_ref().map_or(ROOT, |t| t.root);
    walk(&mut out, &update.nodes, root, 0, update.focus);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panel_layout::tests::sample;
    use crate::panel_layout::{layout, SettingsPage};

    fn node(update: &TreeUpdate, id: NodeId) -> &Node {
        &update.nodes.iter().find(|(n, _)| *n == id).unwrap().1
    }

    fn named_view() -> PanelView {
        let mut v = sample(2, "Cursor locked to Display 1");
        let names = [
            "Desktop",
            "Screenshot",
            "Record",
            "Microphone",
            "Cursor lock",
        ];
        for (t, n) in v.tiles.iter_mut().zip(names) {
            t.label = n.into();
        }
        v.tiles[3].toggle = true;
        v.tiles[3].caption = "On".into();
        v.tiles[4].toggle = true;
        v.tiles[4].caption = "Turned off".into();
        v.groups[0].name = "Code".into();
        v.groups[1].name = "Writing".into();
        v
    }

    #[test]
    fn every_control_has_a_role_and_a_name() {
        let v = named_view();
        let l = layout(&v, 96);
        let t = tree(&l, &v, None, (57, 57));
        for (id, n) in &t.nodes {
            assert!(
                n.label().is_some_and(|s| !s.is_empty()),
                "node {id:?} {:?} has no name",
                n.role()
            );
        }
        // one node per cell, plus the list items and the containers
        for c in &l.cells {
            assert!(t.nodes.iter().any(|(id, _)| *id == node_id(c.kind)));
        }
        let dump = dump(&t);
        let want = "\
Window \"DisplayWise quick panel\" focused
  Button \"Settings\" desc=\"Open the quick panel settings\"
  Group \"Quick actions\"
    Button \"Desktop\"
    Button \"Screenshot\"
    Button \"Record\"
    Button \"Microphone\" desc=\"On\" checked
    Button \"Cursor lock\" desc=\"Turned off\" unchecked disabled
  RadioGroup \"Display mode\"
    RadioButton \"PC only\" unchecked
    RadioButton \"Duplicate\" unchecked
    RadioButton \"Extend\" checked
    RadioButton \"Second only\" unchecked
  Link \"Edit app groups\"
  List \"App groups\"
    ListItem \"Code\"
      Button \"Launch Code\"
    ListItem \"Writing\"
      Button \"Launch Writing\"
  Status \"Cursor locked to Display 1\" live=Polite
";
        assert_eq!(dump, want);
    }

    #[test]
    fn the_empty_state_and_an_error_are_named() {
        let mut v = sample(0, "No microphone found");
        v.status_kind = StatusKind::Error;
        let l = layout(&v, 120);
        let t = tree(
            &l,
            &v,
            Some(PanelItem::Settings(SettingsPage::AppGroups)),
            (0, 0),
        );
        let d = dump(&t);
        assert!(d.contains(
            "  Group \"No app groups yet\" desc=\"Save your open windows as a group in settings.\"\n    Button \"Open App groups\" focused\n"
        ), "{d}");
        assert!(d.contains("Status \"No microphone found\" live=Assertive"));
        assert!(!d.contains("Edit app groups"));
        assert_eq!(t.focus, node_id(CellKind::EmptyAction));
    }

    #[test]
    fn bounds_follow_the_cells_in_client_coordinates() {
        let v = named_view();
        let l = layout(&v, 144);
        let t = tree(&l, &v, None, (86, 86));
        let c = l.cell(PanelItem::Mic).unwrap();
        let b = node(&t, node_id(c.kind)).bounds().unwrap();
        assert_eq!(b.x0, (c.rect.left + 86) as f64);
        assert_eq!(b.y1, (c.rect.bottom + 86) as f64);
        assert_eq!(node(&t, ROOT).bounds().unwrap().x1, (l.width + 86) as f64);
    }

    #[test]
    fn actions_map_back_to_items_and_focus_follows() {
        let v = named_view();
        let l = layout(&v, 96);
        for c in &l.cells {
            assert_eq!(item_for(&l, node_id(c.kind)), Some(c.item));
        }
        assert_eq!(item_for(&l, ROOT), None);
        let t = tree(
            &l,
            &v,
            Some(PanelItem::Projection(ProjectionMode::Extend)),
            (0, 0),
        );
        assert_eq!(t.focus, node_id(CellKind::Segment(2)));
        let n = node(&t, node_id(CellKind::Segment(2)));
        assert!(n.supports_action(Action::Click) && n.supports_action(Action::Focus));
        let off = node(&t, node_id(CellKind::Tile(4)));
        assert!(!off.supports_action(Action::Click), "disabled tile");
        let none = tree(&l, &v, None, (0, 0));
        assert_eq!(none.focus, ROOT);
    }

    #[test]
    fn a_busy_row_is_marked_busy() {
        let mut v = named_view();
        v.groups[0].state = ItemState::Busy;
        v.groups[0].caption = "1 of 3".into();
        v.status_kind = StatusKind::Busy;
        let l = layout(&v, 96);
        let d = dump(&tree(&l, &v, None, (0, 0)));
        assert!(
            d.contains(
                "ListItem \"Code\" desc=\"1 of 3\"\n      Button \"Launch Code\" disabled busy"
            ),
            "{d}"
        );
        assert!(
            d.contains("live=Polite") && d.contains("Status \"Cursor locked to Display 1\" busy")
        );
    }
}
