# DisplayWise

DisplayWise is a small Windows tray application for people who work with more than one display. It is in early development; the current build provides the tray icon, a settings window, a configuration file, an autostart option and the window switcher: drag a window and drop it on a tile (full, half or quarter) on any display.

## Build

Requires a stable Rust toolchain on Windows.

```
cargo build --release
cargo test --workspace
```

The binary is `target/release/displaywise.exe`.

## Configuration

Settings are stored in `config.toml` inside the `DisplayWise` folder of the user's roaming application data. The file holds a version number, the global hotkeys and a `[switcher]` section (`enabled`, `halves`, `quarters`), which can be edited or changed in the settings window.

## License

AGPL-3.0-only. See [LICENSE](LICENSE).
