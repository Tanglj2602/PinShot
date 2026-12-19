//! PinShot host. Windowing is behind a platform facade (`native`): Win32 on Windows,
//! X11 on Linux. `pinshot-core` stays portable.

mod app;
mod snip_session;
#[cfg(windows)]
mod capture_worker;
mod output;
#[cfg(not(feature = "lite"))]
mod automation;
mod cursor;
mod event;
mod clipboard;
mod draw;
#[cfg(not(feature = "lite"))]
mod ocr_run;
#[cfg(feature = "lite")]
#[path = "ocr_disabled.rs"]
mod ocr_run;
pub mod update_run;
mod overlay;
#[cfg(not(feature = "lite"))]
mod translate_run;
#[cfg(feature = "lite")]
#[path = "translate_disabled.rs"]
mod translate_run;
mod translate_popup;
mod pin;
mod pin_menu;
mod prefs;
mod prefs_win;
mod text;
mod ui_font;
mod toolbar;
mod tray;
mod fallback;
mod countdown;
mod logutil;
mod native;

#[cfg(all(feature = "lite", feature = "ocr"))]
compile_error!("lite cannot be combined with OCR features");

#[cfg(windows)]
mod win32;
#[cfg(unix)]
mod x11util;

#[cfg(windows)]
mod autostart;
#[cfg(unix)]
#[path = "autostart_xdg.rs"]
mod autostart;

#[cfg(windows)]
mod capture;
#[cfg(unix)]
#[path = "capture_x11.rs"]
mod capture;

#[cfg(windows)]
mod detect;
#[cfg(unix)]
#[path = "detect_x11.rs"]
mod detect;

#[cfg(windows)]
mod dialog;
#[cfg(unix)]
#[path = "dialog_unix.rs"]
mod dialog;

#[cfg(windows)]
mod ipc;
#[cfg(unix)]
#[path = "ipc_unix.rs"]
mod ipc;

pub use app::run;
pub use prefs::run_preferences;

/// Explicit Windows validation path for the in-process GPUI port. The normal
/// tray/hotkey continues to use the native path until GPUI reaches parity.
#[cfg(all(windows, feature = "gpui-ui"))]
pub fn run_gpui_snip(args: &[String]) -> Result<(), String> {
    logutil::init(args);
    native::init_process();
    let cfg = pinshot_core::config::load().map_err(|err| err.to_string())?;
    pinshot_core::i18n::set_lang(cfg.lang());
    let cap = capture::Capture::grab(false)?;
    let windows = detect::translated_windows(cap.virtual_origin);
    gpui_view(cap.composed, cap.virtual_origin, windows, cfg, None, || {}, || {})
}

#[cfg(all(windows, feature = "gpui-ui"))]
type GpuiTransfer = std::sync::Arc<
    dyn Fn(pinshot_ui_gpui::OutputAction, pinshot_core::raster::Raster, (i32, i32))
        -> Result<(), String> + Send + Sync,
>;

#[cfg(all(windows, feature = "gpui-ui"))]
fn gpui_view(
    frame: pinshot_core::raster::Raster,
    screen_origin: (i32, i32),
    windows: Vec<pinshot_core::geom::Rect>,
    cfg: pinshot_core::Config,
    transfer: Option<GpuiTransfer>,
    on_ready: impl Fn() + 'static,
    on_editing: impl Fn() + 'static,
) -> Result<(), String> {
    use pinshot_ui_gpui::{OutputAction, OutputJob, SnipView};
    use std::rc::Rc;
    pinshot_ui_gpui::run_snip(SnipView {
        frame,
        dark: cfg.theme == "dark",
        screen_origin,
        allow_pin: transfer.is_some(),
        allow_ocr: transfer.is_some() && !cfg!(feature = "lite"),
        windows,
        on_ready: Rc::new(on_ready),
        on_editing: Rc::new(on_editing),
        output: Rc::new(move |action, image, pos| -> Option<OutputJob> {
            match action {
                OutputAction::Copy => Some(Box::new(move || {
                    output::OutputService::copy(&image).map(|_| ())
                })),
                OutputAction::Save => {
                    let path = output::OutputService(&cfg).pick_save_path()?;
                    let quality = cfg.image_quality;
                    Some(Box::new(move || output::save_atomic(&image, &path, quality)))
                }
                OutputAction::Pin | OutputAction::Recognize { .. } => {
                    let transfer = transfer.clone()?;
                    Some(Box::new(move || transfer(action, image, pos)))
                }
            }
        }),
    })
}

/// Capture the desktop with the application's native backend, without an overlay.
#[cfg(not(feature = "lite"))]
pub fn capture_to_file(path: &std::path::Path) -> Result<(), String> {
    native::init_process();
    let capture = capture::Capture::grab(false)?;
    dialog::save_raster(&capture.composed, &path.to_string_lossy(), 92)
}


/// Internal GPUI capture bridge. The caller must redirect stdout to a pipe.
#[cfg(not(feature = "lite"))]
pub fn capture_to_stream() -> Result<(), String> {
    native::init_process();
    let capture = capture::Capture::grab(false)?;
    pinshot_core::capture_wire::write_frame(std::io::stdout().lock(), &capture.composed)
        .map_err(|e| e.to_string())
}

/// Logging entry points shared by the GUI host and installer helper binary.
pub fn init_diagnostics(args: &[String]) {
    logutil::init(args);
}

pub fn flush_diagnostics() {
    logutil::flush();
}

pub fn report_runtime_error(context: &str, error: &str) {
    logutil::error(&format!("{context}: {error}"));
    logutil::flush();
}

pub fn logutil_ensure() {
    crate::logutil::ensure_stdio();
}

pub fn platform_tag() -> &'static str {
    crate::native::platform_name()
}
