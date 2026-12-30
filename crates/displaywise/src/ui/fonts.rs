//! The system font, loaded from the system fonts folder at run time and never
//! built into the program: `Segoe UI Variable` with chosen weight and optical
//! size, else the static `Segoe UI` files, else the built-in font of egui.

use eframe::egui::epaint::text::{FontTweak, VariationCoords};
use eframe::egui::{FontData, FontDefinitions, FontFamily};
use std::path::PathBuf;
use std::sync::Arc;

/// Family of semibold text (weight 600).
pub const STRONG: &str = "dw-strong";
/// Family of page titles (`Display` optical size, weight 600).
pub const DISPLAY: &str = "dw-display";
/// Family of bold text (weight 700).
pub const BOLD: &str = "dw-bold";

/// The variable system font.
pub const VARIABLE_FILE: &str = "SegUIVar.ttf";
/// Static fallbacks: regular, semibold and bold.
pub const STATIC_FILES: [&str; 3] = ["segoeui.ttf", "seguisb.ttf", "segoeuib.ttf"];

/// Reads a font file by its file name. Implemented for the system fonts
/// folder; tests pass their own.
pub trait FontSource {
    fn read(&self, file: &str) -> Option<Vec<u8>>;
}

/// The fonts folder of the running system (`%WINDIR%\Fonts`), read only.
pub struct SystemFonts {
    dir: Option<PathBuf>,
}

impl SystemFonts {
    pub fn new() -> Self {
        let dir = std::env::var_os("WINDIR").map(|w| PathBuf::from(w).join("Fonts"));
        Self { dir }
    }
}

impl Default for SystemFonts {
    fn default() -> Self {
        Self::new()
    }
}

impl FontSource for SystemFonts {
    fn read(&self, file: &str) -> Option<Vec<u8>> {
        std::fs::read(self.dir.as_ref()?.join(file)).ok()
    }
}

/// Which font the definitions use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Loaded {
    /// `Segoe UI Variable`.
    Variable,
    /// The static `Segoe UI` files (some weights may fall back to regular).
    Static,
    /// Only the built-in font of egui.
    BuiltIn,
}

fn variable(bytes: Arc<Vec<u8>>, weight: f32, opsz: f32) -> FontData {
    let blob: Arc<dyn AsRef<[u8]> + Send + Sync> = bytes;
    FontData::from_blob(blob, 0).tweak(FontTweak {
        coords: VariationCoords::new([(b"wght", weight), (b"opsz", opsz)]),
        ..Default::default()
    })
}

/// The font definitions: the egui defaults with the system font in front of
/// every family, and the named families [`STRONG`], [`DISPLAY`] and [`BOLD`],
/// which always exist so the text styles never name a missing family.
pub fn definitions(source: &dyn FontSource) -> (FontDefinitions, Loaded) {
    let mut defs = FontDefinitions::default();
    let fallback = defs
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();

    // (name, data) for regular, strong, display, bold.
    let (faces, loaded): ([Option<(String, FontData)>; 4], Loaded) =
        if let Some(bytes) = source.read(VARIABLE_FILE) {
            let b = Arc::new(bytes);
            (
                [
                    Some(("dw-var-400".into(), variable(b.clone(), 400.0, 10.5))),
                    Some(("dw-var-600".into(), variable(b.clone(), 600.0, 10.5))),
                    Some(("dw-var-display".into(), variable(b.clone(), 600.0, 36.0))),
                    Some(("dw-var-700".into(), variable(b, 700.0, 10.5))),
                ],
                Loaded::Variable,
            )
        } else {
            let read = |file: &str| {
                source
                    .read(file)
                    .map(|b| (format!("dw-{file}"), FontData::from_owned(b)))
            };
            let regular = read(STATIC_FILES[0]);
            if regular.is_some() {
                let strong = read(STATIC_FILES[1]);
                (
                    [regular, strong.clone(), strong, read(STATIC_FILES[2])],
                    Loaded::Static,
                )
            } else {
                ([None, None, None, None], Loaded::BuiltIn)
            }
        };

    let regular = faces[0].as_ref().map(|(n, _)| n.clone());
    let families = [
        (FontFamily::Proportional, 0usize),
        (FontFamily::Name(STRONG.into()), 1),
        (FontFamily::Name(DISPLAY.into()), 2),
        (FontFamily::Name(BOLD.into()), 3),
    ];
    for (name, data) in faces.iter().flatten() {
        defs.font_data.insert(name.clone(), Arc::new(data.clone()));
    }
    for (family, i) in families {
        let mut list = Vec::new();
        // A missing weight falls back to the regular face, then the defaults.
        if let Some((name, _)) = &faces[i] {
            list.push(name.clone());
        } else if let Some(name) = &regular {
            list.push(name.clone());
        }
        list.extend(fallback.iter().cloned());
        list.dedup();
        defs.families.insert(family, list);
    }
    (defs, loaded)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    struct Fake(HashMap<&'static str, Vec<u8>>);

    impl FontSource for Fake {
        fn read(&self, file: &str) -> Option<Vec<u8>> {
            self.0.get(file).cloned()
        }
    }

    fn fake(files: &[&'static str]) -> Fake {
        // The bytes are never parsed by `definitions`.
        Fake(files.iter().map(|f| (*f, vec![0u8; 4])).collect())
    }

    fn first(defs: &FontDefinitions, family: FontFamily) -> String {
        defs.families[&family][0].clone()
    }

    #[test]
    fn the_variable_font_comes_first_in_every_family() {
        let (defs, loaded) = definitions(&fake(&[VARIABLE_FILE, "segoeui.ttf"]));
        assert_eq!(loaded, Loaded::Variable);
        assert_eq!(first(&defs, FontFamily::Proportional), "dw-var-400");
        assert_eq!(first(&defs, FontFamily::Name(STRONG.into())), "dw-var-600");
        assert_eq!(
            first(&defs, FontFamily::Name(DISPLAY.into())),
            "dw-var-display"
        );
        assert_eq!(first(&defs, FontFamily::Name(BOLD.into())), "dw-var-700");
        // The built-in font stays as the fallback.
        let builtin = &FontDefinitions::default().families[&FontFamily::Proportional];
        assert!(defs.families[&FontFamily::Proportional].ends_with(builtin));
    }

    #[test]
    fn static_files_are_the_fallback_and_missing_weights_use_regular() {
        let (defs, loaded) = definitions(&fake(&["segoeui.ttf", "seguisb.ttf"]));
        assert_eq!(loaded, Loaded::Static);
        assert_eq!(
            first(&defs, FontFamily::Name(STRONG.into())),
            "dw-seguisb.ttf"
        );
        assert_eq!(
            first(&defs, FontFamily::Name(BOLD.into())),
            "dw-segoeui.ttf"
        );
    }

    #[test]
    fn without_system_fonts_every_family_still_exists() {
        let (defs, loaded) = definitions(&fake(&[]));
        assert_eq!(loaded, Loaded::BuiltIn);
        for name in [STRONG, DISPLAY, BOLD] {
            assert!(!defs.families[&FontFamily::Name(name.into())].is_empty());
        }
    }
}
