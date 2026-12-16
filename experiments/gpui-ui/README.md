# PinShot GPUI migration preview

Standalone experimental Windows preferences frontend. It reads existing configuration without writing it and has functional navigation, with General/Interface read-only previews. Other pages are explicitly placeholders. It does not replace the production settings process yet.

Run on Windows with current stable Rust, MSVC and Windows SDK:
```powershell
cargo run --manifest-path experiments/gpui-ui/Cargo.toml
```

The independent workspace avoids changing the existing production Cargo.lock or loading GPUI into the screenshot/tray process. Before integration: verify GPUI dependency resolution and Windows build, add real settings controls and existing validation/IPC/apply semantics, test CJK/IME/DPI and close-process resource release. Then migrate toolbars without changing DXGI capture or annotation export. Keep Lite Windows 10 1809 compatibility via native fallback until validated. Do not ship this preview as a replacement for the current settings window.
