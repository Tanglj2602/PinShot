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

## P1/P2 第二批：统一进程 GPUI 验证路径

- 正式 Rust workspace 新增 `pinshot-ui-gpui`，固定 GPUI 0.3.0。需显式启用 `gpui-ui` feature。验证模式 `pinshot.exe --gpui-hotkey` 走普通 F1/托盘入口，在同一进程把原生采集帧交给 GPUI UI 线程，无 sibling EXE、标准输出传图或截图临时文件。GPUI 启动返回错误时恢复托盘，余下进程生命周期继续使用原生界面。默认启动和 Lite 没切换。
- 首次框选前全屏 CPU 缓冲移动到 GPUI 的共享图像对象；鼠标移动复用同一图像，四块遮罩只重绘图层。确认时才为选区分配编辑缓冲。GPUI 这一路已接手动框选、按预采集窗口矩形选择、现有基础标注与中文输入组件、撤销重做、使用原有剪贴板和保存对话框；编码及文件写入在后台。取消保存不丢选区。尚未迁移原生历史、贴图、设置、UIA 控件命中、完整标注选项、跨屏物理覆盖、重裁剪、放大镜及取色等，不以验证入口替代完整版。
- 几何/像素单测覆盖负原点窗口、反向小数拖动、窗口优先级和裁切、BGRA 通道及短缓冲拒绝。GNU 目标的 Windows 交叉检查仅验证 Rust 类型/依赖，不是 MSVC 发布包或桌面验收。P4 尚无真实机器数据。

### 实机首验（仅验证包；不要覆盖或卸载已安装版本）

1. 退出已运行的 PinShot 托盘（避免启动命令转发到旧实例）。在一个新 PowerShell 会话内设置隔离目录：

   ```powershell
   $scratch = Join-Path $env:TEMP ("PinShotAcceptance-" + [guid]::NewGuid())
   $env:PINSHOT_CONFIG_DIR = Join-Path $scratch 'config'
   $env:PINSHOT_DATA_DIR = Join-Path $scratch 'data'
   .\pinshot.exe --debug --gpui-hotkey
   ```

2. 用不含隐私的窗口按 F1，拖选或点选一个高亮窗口；确认后标注 `测试 123`、保存至自己选择的位置并打开图片。另测取消保存、Esc、关闭编辑器后托盘和再次 F1；默认原生界面用同一程序不加 `--gpui-hotkey` 测。
3. 退出后，在同一个隔离会话设置 `$env:PINSHOT_DIAGNOSTIC_SNIP_FAULT='capture'`，启动 `.\pinshot.exe --debug`。第一次截图应报错但不退出，第二次应允许重试。退出后改为 `'overlay'` 重做。此变量只在 `--debug` 下被采纳，每次启动只故障注入一次。验证后用 `Remove-Item Env:PINSHOT_DIAGNOSTIC_SNIP_FAULT` 清除该会话变量。
4. 做同机热键对比时，用同一版、同布局分别启动默认模式与 GPUI 验证模式；清空截图会话而不是用户实际数据。日志中的 `overlay_ready ... request_ms=` 只记录软件建立窗口的时刻，不等于实际首帧已经显示。P50/P95 需按计划以可见且可操作首帧测量；也记录 Private Bytes、Working Set 和 100 次取消后的趋势。当前没有基线数据。

## P2/P3/P4 第三批：输出、图标与设置

- GPUI 工具栏为 10 个工具重绘 24 单位矢量图标，分别使用正常与选中色，适配深浅主题；保留基础标注模型。完整属性、全图标实机审查与细节仍待验。
- 从 `--gpui-hotkey` 路径开启的编辑器现在用带会话编号的内部消息请求原生贴图、OCR 与翻译，不经公开 IPC，不传原始全屏，旧的自动化入口保留。它还没有实现 GPUI 贴图窗口或原生截图历史等价；不要用这一路替换生产版。
- 同一验证模式的托盘设置包含语言、主题、截图延迟、最小化启动、取消确认、JPEG 质量和遮罩透明度。保存通过字段级合并，只应用修改项，同一字段冲突拒绝写入，保存后通过宿主事件即时应用。非重叠更新不互相覆盖。其他配置从“打开完整设置”进入原生界面。保留原配置格式；未删除旧配置、历史或贴图会话。旧版原生设置和新 GPUI 设置共用保存路径。
- 验证包中的 `measure-snip-log.ps1` 可从隔离测试日志输出两条路径的样本数及窗口就绪 P50/P95，例如 `./measure-snip-log.ps1 -LogPath $log -ProcessId 1234,5678`（替换为本次测试进程 PID）。脚本不修改配置，不提交日志，也不把软件就绪等同真实首帧。CI 用合成日志校验统计，不是性能实测。
- 本机最后核对：Rust 核心 257 通过、2 忽略，GPUI 几何/颜色/图标 5 通过，会话 4 通过；Windows x64 GNU 目标分别检查 GPUI 和 Lite，MSVC 打包与交互桌面结果以 GitHub CI 和实机验收为准。
