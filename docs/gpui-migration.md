# GPUI 重构迁移记录

基线：main `d8dfb22d270c04a0fa0b274b887ad9bb6e7a7b20`；不以 PR #28 或预览包为运行基线。
现有官方最低版本：完整版 Windows 10 build 19041、Lite build 17763；在新版本实测前不调整要求。
下面的“原生”指 main 上的 Rust Windows 实现，不是独立 C++ 分支。

| 能力 | main 的实现入口 | 迁移与回归要求 |
|---|---|---|
| 启动、退出、单实例、热键、托盘 | `main.rs`、`app.rs`、`ipc.rs`、`win32.rs`、`tray.rs` | P0：启动路径、两次启动、F1 快速重复、取消及各失败分支；不以关闭截图代替退出 |
| DXGI/GDI、坐标、窗口识别 | `capture.rs`、`detect.rs`、`overlay.rs`、core `geom.rs` | P0/P1：捕获与渲染解耦，混合 DPI/旋转/多屏、锁屏恢复、远程桌面；不使用临时文件传帧 |
| 选区、放大镜、取色、标注 | `overlay.rs`、`toolbar.rs`、`text.rs`、core `selection.rs`、`annotation.rs`、`render.rs` | P1/P2：复用模型；用相同选区及标注比对预览与输出；保留原生回退直到功能等价 |
| 复制、保存、历史与隐私 | `output.rs`、`clipboard.rs`、`dialog.rs`、`persistence.rs` | P2：取消和写入错误保留选区；私密模式不写历史；显式保存保持原有语义 |
| 贴图及会话 | `pin.rs`、`pin_menu.rs`、`persistence.rs`、core `session.rs` | P3：读取现有会话并逐项验证；不得以迁移为由清除旧文件 |
| 设置、更新、OCR、翻译及自动化 | `prefs_win.rs`、`prefs.rs`、`update_run.rs`、`ocr_run.rs`、`translate_run.rs`、`automation.rs` | P3：完整字段及能力清单，Lite 不引入完整版能力；自动化继续使用既有显式入口 |
| Windows 依赖、Full/Lite、交付 | `.github/workflows/build-rust-windows.yml`、`tools/package-windows.ps1`、`tools/test-windows-runtime.ps1` | P4/P5：同场景性能基线、安装和免安装、最小系统运行、用户实机验收；不自动合并或发布 |

## P0 第一批：会话与捕获生命周期

- Windows 采集在独立线程运行，保持同一个线程的 DXGI 缓存；空闲释放，失败后回退 GDI 并允许下次重新初始化。8 秒是界面会话截止时间，不会强行中断卡住的系统调用；采集仍忙时拒绝新的并发请求。
- 状态机给每次截图独立编号。采集截止、初始化错误、取消或关闭浮层会恢复桌面入口；晚到结果不能打开新浮层。保存取消和输出失败保留编辑会话。Linux 仍走原有同步 X11 捕获。
- 这不是 F1 故障根因复现。需要真实 Windows：启动时保存 PID，在非敏感网格上按 F1、Esc、快速重复，从托盘重试；失败时确认进程是否在、托盘是否在，提供 Windows build、时间、触发方式以及 `%APPDATA%\PinShot\pinshot-YYYY-MM-DD.txt` 对应脱敏日志。如进程退出，查看事件查看器“应用程序”里的模块及异常代码。不共享图像、OCR 数据或密钥。
- 本机（Linux）：独立会话测试 4/4；`cargo test --locked --manifest-path rust/Cargo.toml -p pinshot-core --lib` 253 通过、2 忽略。Windows 交叉检查在 `ring` 构建阶段找不到 MSVC 的 `lib.exe`，此结果不代表 Windows 构建通过或失败；由 Windows CI 检查。性能基线与 Windows 桌面验收仍未进行。
