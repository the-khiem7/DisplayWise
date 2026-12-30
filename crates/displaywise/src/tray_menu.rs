//! The tray menu of the picked sketch (15a): actions first, the groups in a
//! sub menu, then Settings and About, then Quit, each entry with its icon.
//!
//! [`entries`] is the pure model of the menu for a state; [`build`] turns it
//! into a native menu with the drawn icons as item bitmaps
//! (`displaywise_platform::windows_menu`).

use tray_icon::menu::{Menu, MenuId, MenuItem, PredefinedMenuItem, Submenu};

/// What an entry does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    QuickPanel,
    ToggleLock,
    Launch(u64),
    NewGroup,
    Settings,
    About,
    Quit,
}

/// One entry of the menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    Item {
        label: String,
        icon: &'static str,
        /// The hotkey shown on the right, or empty.
        accel: String,
        enabled: bool,
        command: Option<Command>,
    },
    Sub {
        label: String,
        icon: &'static str,
        items: Vec<Entry>,
    },
    Separator,
}

/// What the menu shows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TrayState {
    pub panel_enabled: bool,
    pub panel_hotkey: String,
    pub lock_enabled: bool,
    pub locked: bool,
    pub lock_hotkey: String,
    pub groups: Vec<(u64, String)>,
}

fn item(label: &str, icon: &'static str, accel: &str, enabled: bool, c: Command) -> Entry {
    Entry::Item {
        label: label.to_owned(),
        icon,
        accel: accel.trim().to_owned(),
        enabled,
        command: Some(c),
    }
}

/// The entries for a state.
pub fn entries(s: &TrayState) -> Vec<Entry> {
    let lock = if s.locked {
        item(
            "Release cursor",
            "cursor-lock-filled",
            &s.lock_hotkey,
            true,
            Command::ToggleLock,
        )
    } else {
        item(
            "Lock cursor to this display",
            "cursor-lock",
            &s.lock_hotkey,
            s.lock_enabled,
            Command::ToggleLock,
        )
    };
    let groups = if s.groups.is_empty() {
        Entry::Item {
            label: "No app groups yet".to_owned(),
            icon: "app-group",
            accel: String::new(),
            enabled: false,
            command: None,
        }
    } else {
        let mut items: Vec<Entry> = s
            .groups
            .iter()
            .map(|(id, name)| item(name, "launch", "", true, Command::Launch(*id)))
            .collect();
        items.push(Entry::Separator);
        items.push(item("New group...", "add", "", true, Command::NewGroup));
        Entry::Sub {
            label: "Launch group".to_owned(),
            icon: "app-group",
            items,
        }
    };
    vec![
        item(
            "Quick panel",
            "show-desktop",
            &s.panel_hotkey,
            s.panel_enabled,
            Command::QuickPanel,
        ),
        lock,
        groups,
        Entry::Separator,
        item("Settings", "settings", "", true, Command::Settings),
        item("About", "info", "", true, Command::About),
        Entry::Separator,
        item("Quit", "close", "", true, Command::Quit),
    ]
}

/// The text of a native menu item: `&` doubled so it is no mnemonic, tabs
/// replaced, and the hotkey after a tab (drawn right-aligned).
pub fn menu_text(label: &str, accel: &str) -> String {
    let clean = label.replace('&', "&&").replace('\t', " ");
    if accel.is_empty() {
        clean
    } else {
        format!("{clean}\t{accel}")
    }
}

/// A built native menu with what each item does. Field order matters: the
/// menu goes before its bitmaps.
pub struct BuiltMenu {
    pub menu: Menu,
    pub commands: std::collections::HashMap<MenuId, Command>,
    #[cfg(windows)]
    _bitmaps: Vec<displaywise_platform::windows_menu::MenuBitmaps>,
}

/// Builds the native menu; icons are sized for `dpi`.
pub fn build(list: &[Entry], dpi: u32) -> tray_icon::menu::Result<BuiltMenu> {
    let menu = Menu::new();
    let mut commands = std::collections::HashMap::new();
    let mut icons: Vec<(u32, &'static str, bool)> = Vec::new();
    #[cfg(windows)]
    let mut bitmaps = Vec::new();
    for (pos, e) in list.iter().enumerate() {
        match e {
            Entry::Separator => menu.append(&PredefinedMenuItem::separator())?,
            Entry::Item {
                label,
                icon,
                accel,
                enabled,
                command,
            } => {
                let it = MenuItem::new(menu_text(label, accel), *enabled, None);
                menu.append(&it)?;
                if let Some(c) = command {
                    commands.insert(it.id().clone(), *c);
                }
                icons.push((pos as u32, icon, *enabled));
            }
            Entry::Sub { label, icon, items } => {
                let sub = Submenu::new(menu_text(label, ""), true);
                let mut sub_icons = Vec::new();
                for (i, child) in items.iter().enumerate() {
                    match child {
                        Entry::Item {
                            label,
                            icon,
                            accel,
                            enabled,
                            command,
                        } => {
                            let it = MenuItem::new(menu_text(label, accel), *enabled, None);
                            sub.append(&it)?;
                            if let Some(c) = command {
                                commands.insert(it.id().clone(), *c);
                            }
                            sub_icons.push((i as u32, *icon, *enabled));
                        }
                        // one level is enough for this menu
                        _ => sub.append(&PredefinedMenuItem::separator())?,
                    }
                }
                menu.append(&sub)?;
                icons.push((pos as u32, icon, true));
                #[cfg(windows)]
                {
                    use tray_icon::menu::ContextMenu;
                    // SAFETY: the handle of the sub menu just built, alive with it.
                    bitmaps.push(unsafe {
                        displaywise_platform::windows_menu::set_icons(
                            sub.hpopupmenu(),
                            &sub_icons,
                            dpi,
                        )
                    });
                }
                #[cfg(not(windows))]
                let _ = (sub_icons, dpi);
            }
        }
    }
    #[cfg(windows)]
    {
        use tray_icon::menu::ContextMenu;
        // SAFETY: the handle of the menu just built, alive with it.
        bitmaps.push(unsafe {
            displaywise_platform::windows_menu::set_icons(menu.hpopupmenu(), &icons, dpi)
        });
    }
    #[cfg(not(windows))]
    let _ = icons;
    Ok(BuiltMenu {
        menu,
        commands,
        #[cfg(windows)]
        _bitmaps: bitmaps,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(list: &[Entry]) -> Vec<String> {
        list.iter()
            .map(|e| match e {
                Entry::Item { label, enabled, .. } => {
                    format!("{label}{}", if *enabled { "" } else { " (off)" })
                }
                Entry::Sub { label, .. } => format!("{label} >"),
                Entry::Separator => "-".to_owned(),
            })
            .collect()
    }

    fn state() -> TrayState {
        TrayState {
            panel_enabled: true,
            panel_hotkey: "Ctrl+Alt+P".into(),
            lock_enabled: true,
            locked: false,
            lock_hotkey: "Ctrl+Alt+L".into(),
            groups: vec![(1, "Code".into()), (2, "Writing".into())],
        }
    }

    #[test]
    fn free_cursor_with_groups_follows_the_sketch() {
        let list = entries(&state());
        assert_eq!(
            labels(&list),
            [
                "Quick panel",
                "Lock cursor to this display",
                "Launch group >",
                "-",
                "Settings",
                "About",
                "-",
                "Quit"
            ]
        );
        let Entry::Sub { items, icon, .. } = &list[2] else {
            panic!("groups are a sub menu");
        };
        assert_eq!(*icon, "app-group");
        assert_eq!(labels(items), ["Code", "Writing", "-", "New group..."]);
        assert!(matches!(
            &items[1],
            Entry::Item {
                command: Some(Command::Launch(2)),
                icon: "launch",
                ..
            }
        ));
        assert!(matches!(
            &list[0],
            Entry::Item { accel, icon: "show-desktop", .. } if accel == "Ctrl+Alt+P"
        ));
    }

    #[test]
    fn the_lock_entry_names_the_state() {
        let mut s = state();
        s.locked = true;
        let list = entries(&s);
        assert!(matches!(
            &list[1],
            Entry::Item { label, icon: "cursor-lock-filled", accel, enabled: true, command: Some(Command::ToggleLock) }
                if label == "Release cursor" && accel == "Ctrl+Alt+L"
        ));
        s.locked = false;
        s.lock_enabled = false;
        assert_eq!(labels(&entries(&s))[1], "Lock cursor to this display (off)");
    }

    #[test]
    fn no_groups_shows_a_disabled_entry_and_off_features_are_disabled() {
        let mut s = state();
        s.groups.clear();
        s.panel_enabled = false;
        s.panel_hotkey.clear();
        let list = entries(&s);
        assert_eq!(labels(&list)[2], "No app groups yet (off)");
        assert!(matches!(&list[2], Entry::Item { command: None, .. }));
        assert_eq!(labels(&list)[0], "Quick panel (off)");
        assert!(matches!(&list[0], Entry::Item { accel, .. } if accel.is_empty()));
    }

    #[test]
    fn every_icon_exists_and_every_enabled_item_does_something() {
        fn walk(list: &[Entry]) {
            for e in list {
                match e {
                    Entry::Item {
                        icon,
                        enabled,
                        command,
                        ..
                    } => {
                        assert!(displaywise_platform::icons::svg(icon).is_some(), "{icon}");
                        assert!(!(*enabled && command.is_none()));
                    }
                    Entry::Sub { icon, items, .. } => {
                        assert!(displaywise_platform::icons::svg(icon).is_some());
                        walk(items);
                    }
                    Entry::Separator => {}
                }
            }
        }
        for locked in [false, true] {
            let mut s = state();
            s.locked = locked;
            walk(&entries(&s));
            s.groups.clear();
            walk(&entries(&s));
        }
    }

    #[test]
    fn menu_text_escapes_mnemonics_and_adds_the_hotkey() {
        assert_eq!(menu_text("R&D", ""), "R&&D");
        assert_eq!(
            menu_text("Quick panel", "Ctrl+Alt+P"),
            "Quick panel\tCtrl+Alt+P"
        );
        assert_eq!(menu_text("a\tb", ""), "a b");
    }
}
