#[path = "annotation_ui.rs"]
mod annotation_ui;
#[path = "settings.rs"]
mod settings;
#[path = "text_entry.rs"]
mod text_entry;
pub use settings::SettingsApply;

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    App, Application, Bounds, GraphicalEnvironment, WindowBounds, WindowOptions, WindowingRequest,
    prelude::*, px, size,
};
use pinshot_core::{geom::Rect, raster::Raster};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputAction {
    Copy,
    Save,
    Pin,
    Recognize { translate: bool },
}

pub type OutputJob = Box<dyn FnOnce() -> Result<(), String> + Send>;
/// Pick the destination on the UI thread; return `None` on cancellation.
/// Slow work is performed by the caller's background executor.
pub type OutputHandler = Rc<dyn Fn(OutputAction, Raster, (i32, i32)) -> Option<OutputJob>>;

pub struct SnipView {
    pub frame: Raster,
    pub dark: bool,
    pub screen_origin: (i32, i32),
    pub allow_pin: bool,
    pub allow_ocr: bool,
    /// Z-ordered window rectangles captured before the overlay, in image pixels.
    pub windows: Vec<Rect>,
    pub output: OutputHandler,
    pub on_ready: Rc<dyn Fn()>,
    pub on_editing: Rc<dyn Fn()>,
}

pub fn run_snip(view: SnipView) -> Result<(), String> {
    let on_ready = view.on_ready.clone();
    run_window(
        (820., 580.),
        true,
        move |_| on_ready(),
        move |_, cx| annotation_ui::AnnotationUi::fullscreen(view, cx),
    )
}

pub fn run_settings(cfg: pinshot_core::Config, apply: SettingsApply) -> Result<bool, String> {
    let open_native = Rc::new(Cell::new(false));
    let on_action = open_native.clone();
    run_window(
        (550., 480.),
        false,
        |_| {},
        move |_, cx| settings::Settings::new(cfg, apply, on_action),
    )?;
    Ok(open_native.get())
}

fn run_window<V: gpui::Render>(
    size_hint: (f32, f32),
    fullscreen: bool,
    on_ready: impl FnOnce(&mut App) + 'static,
    build: impl FnOnce(&mut gpui::Window, &mut gpui::Context<V>) -> V + 'static,
) -> Result<(), String> {
    let error = Rc::new(Cell::new(None));
    let window_error = error.clone();
    let platform =
        gpui_platform_windows::WindowsPlatform::new(false).map_err(|err| err.to_string())?;
    Application::with_platform(Rc::new(platform))
        .with_windowing(WindowingRequest::Headless)
        .run(move |cx: &mut App| {
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            let attach =
                cx.request_windowing(WindowingRequest::Windowed(GraphicalEnvironment::detect()));
            cx.spawn(async move |cx| {
                if let Err(err) = attach.await {
                    window_error.set(Some(err.to_string()));
                    cx.update(|app| app.quit());
                    return;
                }
                let open = cx.update(|app| {
                    let bounds =
                        Bounds::centered(None, size(px(size_hint.0), px(size_hint.1)), app);
                    let bounds = if fullscreen {
                        WindowBounds::Fullscreen(bounds)
                    } else {
                        WindowBounds::Windowed(bounds)
                    };
                    let mut options = WindowOptions {
                        window_bounds: Some(bounds),
                        ..Default::default()
                    };
                    if fullscreen {
                        options.titlebar = None;
                    }
                    app.open_window(options, move |window, app| {
                        window.activate_window();
                        app.new(|cx| build(window, cx))
                    })
                });
                match open.await {
                    Ok(_) => cx.update(|app| {
                        app.activate(true);
                        on_ready(app);
                    }),
                    Err(err) => {
                        window_error.set(Some(err.to_string()));
                        cx.update(|app| app.quit());
                    }
                }
            })
            .detach();
        });
    error.take().map_or(Ok(()), Err)
}
