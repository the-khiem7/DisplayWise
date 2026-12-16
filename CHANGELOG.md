# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Window switcher: while a window is dragged, an overlay on every display offers full, half and quarter tiles; dropping on a tile places the window there, dropping elsewhere leaves it.
- Drag detection for normal top-level windows, placement that restores maximized windows and ignores invisible window borders, and per-display work area and DPI in the display list.
- Settings to turn the switcher off and to turn halves and quarters on or off.

### Fixed

- Window switcher: dragging a maximized window now shows the overlay and places the window; before, the restore at the start of the drag was taken for a resize.

## [0.0.1]

### Added

- Cargo workspace with the `displaywise` application and the `displaywise-platform` crate.
- Platform trait for display listing and autostart, with a Windows implementation and a stub for other systems.
- Per-monitor DPI awareness v2 at startup.
- TOML configuration with a version field and configurable hotkeys.
- Autostart through the current user Run key.
- Tray icon with Settings and Quit, and a settings window.
- AGPL-3.0 license and a Windows CI workflow.
