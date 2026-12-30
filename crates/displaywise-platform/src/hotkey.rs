//! Global hotkey text: parsing and the values handed to the system. No OS calls.

/// Modifier bit values of the system hotkey call (`MOD_ALT` and friends).
pub const MOD_ALT: u32 = 0x1;
/// Control modifier bit.
pub const MOD_CONTROL: u32 = 0x2;
/// Shift modifier bit.
pub const MOD_SHIFT: u32 = 0x4;
/// Windows logo modifier bit.
pub const MOD_WIN: u32 = 0x8;

/// A parsed hotkey: modifiers plus one virtual key code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hotkey {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    /// Virtual key code of the main key.
    pub vk: u32,
}

/// Why a hotkey text was rejected.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum HotkeyError {
    /// The text is empty.
    #[error("the hotkey is empty")]
    Empty,
    /// A part of the text is not a modifier or a known key.
    #[error("unknown key \"{0}\"")]
    UnknownKey(String),
    /// Only modifiers were given.
    #[error("the hotkey needs a key besides the modifiers")]
    NoKey,
    /// Two keys were given.
    #[error("the hotkey can have only one key besides the modifiers")]
    MoreThanOneKey,
    /// A letter, digit or other key without any modifier would block typing.
    #[error("the hotkey needs Ctrl, Alt, Shift or Win unless it is a function key")]
    NeedsModifier,
}

const NAMED_KEYS: &[(&str, u32)] = &[
    ("Space", 0x20),
    ("Enter", 0x0D),
    ("Tab", 0x09),
    ("Insert", 0x2D),
    ("Delete", 0x2E),
    ("Home", 0x24),
    ("End", 0x23),
    ("PageUp", 0x21),
    ("PageDown", 0x22),
    ("Left", 0x25),
    ("Up", 0x26),
    ("Right", 0x27),
    ("Down", 0x28),
];

const F_KEY_BASE: u32 = 0x70;

fn key_from_name(name: &str) -> Option<u32> {
    let lower = name.to_ascii_lowercase();
    if lower.len() == 1 {
        let c = lower.as_bytes()[0];
        if c.is_ascii_lowercase() {
            return Some(c.to_ascii_uppercase() as u32);
        }
        if c.is_ascii_digit() {
            return Some(c as u32);
        }
    }
    if let Some(n) = lower.strip_prefix('f').and_then(|n| n.parse::<u32>().ok()) {
        if (1..=24).contains(&n) {
            return Some(F_KEY_BASE + n - 1);
        }
    }
    NAMED_KEYS
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, vk)| *vk)
}

fn key_name(vk: u32) -> String {
    if (0x41..=0x5A).contains(&vk) || (0x30..=0x39).contains(&vk) {
        return (vk as u8 as char).to_string();
    }
    if (F_KEY_BASE..F_KEY_BASE + 24).contains(&vk) {
        return format!("F{}", vk - F_KEY_BASE + 1);
    }
    NAMED_KEYS
        .iter()
        .find(|(_, v)| *v == vk)
        .map(|(n, _)| (*n).to_owned())
        .unwrap_or_else(|| format!("0x{vk:02X}"))
}

fn is_function_key(vk: u32) -> bool {
    (F_KEY_BASE..F_KEY_BASE + 24).contains(&vk)
}

/// Parses text such as `Ctrl+Alt+P` or `F9`. Case does not matter.
pub fn parse(text: &str) -> Result<Hotkey, HotkeyError> {
    if text.trim().is_empty() {
        return Err(HotkeyError::Empty);
    }
    let mut hotkey = Hotkey {
        ctrl: false,
        alt: false,
        shift: false,
        win: false,
        vk: 0,
    };
    for part in text.split('+').map(str::trim) {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => hotkey.ctrl = true,
            "alt" => hotkey.alt = true,
            "shift" => hotkey.shift = true,
            "win" | "windows" | "super" => hotkey.win = true,
            _ => {
                let vk =
                    key_from_name(part).ok_or_else(|| HotkeyError::UnknownKey(part.to_owned()))?;
                if hotkey.vk != 0 {
                    return Err(HotkeyError::MoreThanOneKey);
                }
                hotkey.vk = vk;
            }
        }
    }
    if hotkey.vk == 0 {
        return Err(HotkeyError::NoKey);
    }
    if hotkey.modifiers() == 0 && !is_function_key(hotkey.vk) {
        return Err(HotkeyError::NeedsModifier);
    }
    Ok(hotkey)
}

impl Hotkey {
    /// The modifier bits for the system call.
    pub fn modifiers(&self) -> u32 {
        let mut bits = 0;
        if self.alt {
            bits |= MOD_ALT;
        }
        if self.ctrl {
            bits |= MOD_CONTROL;
        }
        if self.shift {
            bits |= MOD_SHIFT;
        }
        if self.win {
            bits |= MOD_WIN;
        }
        bits
    }

    /// The text form with a fixed order of the parts.
    pub fn canonical(&self) -> String {
        let mut parts = Vec::new();
        if self.ctrl {
            parts.push("Ctrl".to_owned());
        }
        if self.alt {
            parts.push("Alt".to_owned());
        }
        if self.shift {
            parts.push("Shift".to_owned());
        }
        if self.win {
            parts.push("Win".to_owned());
        }
        parts.push(key_name(self.vk));
        parts.join("+")
    }
}

/// Parses `text` and rejects it when it equals one of the `others`
/// (hotkeys of other features).
pub fn validate(text: &str, others: &[&str]) -> Result<Hotkey, String> {
    let parsed = parse(text).map_err(|e| e.to_string())?;
    for other in others {
        if parse(other).is_ok_and(|o| o == parsed) {
            return Err(format!(
                "{} is already used by another feature",
                parsed.canonical()
            ));
        }
    }
    Ok(parsed)
}

/// Like [`validate`], with the other hotkeys named by their feature, so a
/// conflict says which feature holds the combination.
pub fn validate_named(text: &str, others: &[(&str, &str)]) -> Result<Hotkey, String> {
    let parsed = parse(text).map_err(|e| e.to_string())?;
    for (feature, other) in others {
        if parse(other).is_ok_and(|o| o == parsed) {
            return Err(format!(
                "{} is already used by {feature}",
                parsed.canonical()
            ));
        }
    }
    Ok(parsed)
}

#[cfg(test)]
mod named_tests {
    use super::*;

    #[test]
    fn a_conflict_names_the_feature() {
        let others = [("Quick panel", "Ctrl+Alt+P"), ("Cursor lock", "Ctrl+Alt+L")];
        assert_eq!(
            validate_named("alt+ctrl+l", &others),
            Err("Ctrl+Alt+L is already used by Cursor lock".to_owned())
        );
        assert!(validate_named("Ctrl+Alt+K", &others).is_ok());
        assert!(validate_named("P", &others).is_err());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_modifiers_and_key() {
        let h = parse("Ctrl+Alt+P").unwrap();
        assert!(h.ctrl && h.alt && !h.shift && !h.win);
        assert_eq!(h.vk, 0x50);
        assert_eq!(h.modifiers(), MOD_CONTROL | MOD_ALT);
    }

    #[test]
    fn ignores_case_and_spaces() {
        assert_eq!(
            parse(" ctrl + SHIFT + f9 ").unwrap(),
            parse("Ctrl+Shift+F9").unwrap()
        );
        assert_eq!(parse("control+windows+space").unwrap().vk, 0x20);
    }

    #[test]
    fn function_key_needs_no_modifier() {
        let h = parse("F12").unwrap();
        assert_eq!((h.modifiers(), h.vk), (0, 0x7B));
        assert_eq!(parse("F24").unwrap().vk, 0x87);
        assert!(parse("F25").is_err());
    }

    #[test]
    fn rejects_bad_text() {
        assert_eq!(parse(""), Err(HotkeyError::Empty));
        assert_eq!(parse("Ctrl+Alt"), Err(HotkeyError::NoKey));
        assert_eq!(parse("Ctrl+A+B"), Err(HotkeyError::MoreThanOneKey));
        assert_eq!(parse("P"), Err(HotkeyError::NeedsModifier));
        assert_eq!(
            parse("Ctrl+Hyper"),
            Err(HotkeyError::UnknownKey("Hyper".into()))
        );
        assert_eq!(parse("Ctrl+"), Err(HotkeyError::UnknownKey(String::new())));
    }

    #[test]
    fn canonical_round_trips() {
        for text in [
            "Ctrl+Alt+P",
            "Shift+Win+Space",
            "F9",
            "Ctrl+Alt+Shift+Win+PageDown",
            "Alt+7",
        ] {
            let h = parse(text).unwrap();
            assert_eq!(h.canonical(), text);
            assert_eq!(parse(&h.canonical()).unwrap(), h);
        }
        assert_eq!(parse("alt+ctrl+p").unwrap().canonical(), "Ctrl+Alt+P");
    }

    #[test]
    fn validate_rejects_a_duplicate() {
        assert!(validate("Ctrl+Alt+P", &["Ctrl+Alt+Space", "Ctrl+Alt+L"]).is_ok());
        let err = validate("alt+ctrl+l", &["Ctrl+Alt+Space", "Ctrl+Alt+L"]).unwrap_err();
        assert!(err.contains("already used"), "{err}");
        assert!(validate("Ctrl+Alt+P", &["not a hotkey"]).is_ok());
    }
}
