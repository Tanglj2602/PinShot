#[path = "annotation_ui.rs"]
mod annotation_ui;
#[path = "text_entry.rs"]
mod text_entry;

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
}

pub type OutputJob = Box<dyn FnOnce() -> Result<(), String> + Send>;
/// Pick the destination on the UI thread; return `None` on cancellation.
/// Slow work is performed by the caller's background executor.
pub type OutputHandler = Rc<dyn Fn(OutputAction, Raster) -> Option<OutputJob>>;

pub struct SnipView {
    pub frame: Raster,
    /// Z-ordered window rectangles captured before the overlay, in image pixels.
    pub windows: Vec<Rect>,
    pub output: OutputHandler,
    pub on_ready: Rc<dyn Fn()>,
    pub on_editing: Rc<dyn Fn()>,
}

pub fn run_snip(view: SnipView) -> Result<(), String> {
    let on_ready = view.on_ready.clone();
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
                    let bounds = Bounds::centered(None, size(px(820.), px(580.)), app);
                    app.open_window(
                        WindowOptions {
                            window_bounds: Some(WindowBounds::Fullscreen(bounds)),
                            titlebar: None,
                            ..Default::default()
                        },
                        move |window, app| {
                            window.activate_window();
                            app.new(|cx| annotation_ui::AnnotationUi::fullscreen(view, cx))
                        },
                    )
                });
                match open.await {
                    Ok(_) => {
                        cx.update(|app| app.activate(true));
                        on_ready();
                    }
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
