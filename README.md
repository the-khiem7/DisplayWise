# DisplayWise

DisplayWise is a small Windows tray application for people who work with more than one display. It is in early development; the current build provides the tray icon, a settings window, a configuration file, an autostart option and the window switcher: drag a window and drop it on a tile (full, half or quarter) on any display, and the quick panel with everyday actions. The cursor tools lock the cursor to its display (hotkey, panel button or tray entry) and show a ring around it after a shake. App groups save a set of open apps with their displays and positions and start them again with one click, from the settings window or the tray menu.

## Build

Requires a stable Rust toolchain on Windows.

```
cargo build --release
cargo test --workspace
```

The binary is `target/release/displaywise.exe`.

## Configuration

Settings are stored in `config.toml` inside the `DisplayWise` folder of the user's roaming application data. The file holds a version number, the global hotkeys (overlay_toggle, lock_cursor, quick_panel), a [panel] section (nabled, display, screenshot_dir), a `[cursor]` section (`lock_enabled`, `shake_enabled`, `shake_sensitivity`), a `[switcher]` section (`enabled`, `halves`, `quarters`), an `[app_groups]` section (`launch_timeout_secs`, the wait for each window) and the saved `[[groups]]`, which can be edited or changed in the settings window.

## License

AGPL-3.0-only. See [LICENSE](LICENSE).
