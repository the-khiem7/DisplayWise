//! The look of the settings window and its dialogs: the egui style built from
//! the design tokens, the system fonts, the icon set and the shared
//! components every screen is built from.
//!
//! This module depends only on egui and `displaywise-platform`, so the gallery
//! examples include it as it is.

pub mod fonts;
pub mod gallery;
pub mod headless;
pub mod icons;
pub mod mark;
pub mod style;
pub mod widgets;

use displaywise_platform::raster::Color;
use eframe::egui::Color32;

/// A token colour as an egui colour (egui keeps premultiplied alpha).
pub fn c32(c: Color) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a)
}
