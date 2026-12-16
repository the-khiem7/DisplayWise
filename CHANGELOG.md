# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.0.1]

### Added

- Cargo workspace with the `displaywise` application and the `displaywise-platform` crate.
- Platform trait for display listing and autostart, with a Windows implementation and a stub for other systems.
- Per-monitor DPI awareness v2 at startup.
- TOML configuration with a version field and configurable hotkeys.
- Autostart through the current user Run key.
- Tray icon with Settings and Quit, and a settings window.
- AGPL-3.0 license and a Windows CI workflow.
