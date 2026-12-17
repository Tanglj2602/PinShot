# PinShot GPUI migration preview

Independent experimental Windows preferences frontend using official GPUI 0.3.0. General, Interface, Snip, Paste, Output and Privacy have editable controls; About shows the core version. Chinese and English navigation, light/dark palettes, revert and save-preview are implemented. System theme detection, hotkeys, translation, update and production apply/IPC are not migrated.

The preview reads the production configuration only when no preview file exists and writes changes exclusively to gpui-preview.toml in the existing configuration directory. It does not apply changes to the running tray or replace the production settings process. The preview file can contain existing configuration credentials; keep it private and never attach it to bug reports.

Run on Windows with current stable Rust, MSVC and Windows SDK:

```powershell
cargo run --manifest-path experiments/gpui-ui/Cargo.toml
```

The separate workspace keeps the production lockfile and tray process unchanged. Validate dependencies, build and Windows interaction before integration; preserve existing config validation, conflict detection, IPC and privacy semantics. Keep the Lite native fallback until Windows 10 1809 compatibility is validated. Do not ship the experimental binary as production settings.
