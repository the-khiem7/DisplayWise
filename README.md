# DisplayWise

DisplayWise is a small Windows tray application for people who work with more than one display. It is in early development; the current build only provides the tray icon, a settings window, a configuration file and an autostart option.

## Build

Requires a stable Rust toolchain on Windows.

```
cargo build --release
cargo test --workspace
```

The binary is `target/release/displaywise.exe`.

## Configuration

Settings are stored in `config.toml` inside the `DisplayWise` folder of the user's roaming application data. The file holds a version number and the global hotkeys, which can be edited.

## License

AGPL-3.0-only. See [LICENSE](LICENSE).
