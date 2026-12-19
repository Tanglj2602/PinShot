use gpui::{
    Context, MouseButton, Pixels, RenderImage, Window, canvas, div, img, prelude::*, px, rgb,
};
use pinshot_core::{
    annotation::{Annotator, ArrowKind, DrawMode, Effect, Tool},
    color::Rgba,
    geom::Point,
};
use pinshot_core::{geom::Rect, raster::Raster, render};
use std::{cell::Cell, rc::Rc, sync::Arc};

pub struct AnnotationUi {
    editor: Annotator,
    text_entry: Option<(Point, gpui::Entity<super::text_entry::TextEntry>)>,
    base: Option<Raster>,
    width: u32,
    height: u32,
    output: crate::OutputHandler,
    output_busy: bool,
    on_editing: Rc<dyn Fn()>,
    focus: gpui::FocusHandle,
    windows: Vec<Rect>,
    hover: Option<Rect>,
    preview: Arc<RenderImage>,
    icons: Vec<[Arc<RenderImage>; 2]>,
    dark: bool,
    selection_origin: (i32, i32),
    allow_pin: bool,
    allow_ocr: bool,
    origin: Rc<Cell<gpui::Point<Pixels>>>,
    dragging: bool,
    cropping: bool,
    fullscreen_select: bool,
    viewport: Rc<Cell<gpui::Size<Pixels>>>,
    crop_start: Option<Point>,
    crop_end: Option<Point>,
    status: String,
    last_shapes: Vec<pinshot_core::annotation::Shape>,
}

impl AnnotationUi {
    fn new(view: crate::SnipView, cx: &mut Context<Self>) -> Self {
        let mut editor = Annotator::new();
        editor.set_tool(Some(Tool::Rect));
        let crate::SnipView {
            frame: base,
            dark,
            screen_origin,
            allow_pin,
            allow_ocr,
            windows,
            output,
            on_editing,
            ..
        } = view;
        let (width, height) = (base.width, base.height);
        // Move the full CPU buffer into GPUI's shared texture source. Only the
        // selected portion gets a separate edit raster below.
        let preview = to_image(base);
        let icons = [
            Tool::Select,
            Tool::Rect,
            Tool::Ellipse,
            Tool::Line,
            Tool::Pen,
            Tool::Marker,
            Tool::Mosaic,
            Tool::Text,
            Tool::Number,
            Tool::Eraser,
        ]
        .into_iter()
        .map(|tool| {
            let idle = if dark { [211, 221, 236] } else { [45, 61, 84] };
            let selected = if dark { [160, 201, 255] } else { [20, 73, 156] };
            [
                to_image(crate::icons::glyph(tool, idle)),
                to_image(crate::icons::glyph(tool, selected)),
            ]
        })
        .collect();
        Self {
            editor,
            text_entry: None,
            base: None,
            width,
            height,
            output,
            output_busy: false,
            on_editing,
            focus: cx.focus_handle(),
            windows,
            hover: None,
            preview,
            icons,
            dark,
            selection_origin: screen_origin,
            allow_pin,
            allow_ocr,
            origin: Rc::new(Cell::new(gpui::point(px(0.), px(0.)))),
            dragging: false,
            cropping: false,
            fullscreen_select: false,
            viewport: Rc::new(Cell::new(gpui::size(px(720.), px(300.)))),
            crop_start: None,
            crop_end: None,
            status: String::new(),
            last_shapes: Vec::new(),
        }
    }

    fn refresh(&mut self, window: &mut Window) {
        let shapes = self.editor.visible_shapes();
        if shapes == self.last_shapes {
            return;
        }
        let Some(base) = &self.base else {
            return;
        };
        let next = to_image(render::compose(base, &shapes));
        let previous = std::mem::replace(&mut self.preview, next);
        let _ = window.drop_image(previous);
        self.last_shapes = shapes;
    }

    pub fn fullscreen(capture: crate::SnipView, cx: &mut Context<Self>) -> Self {
        let mut view = Self::new(capture, cx);
        view.fullscreen_select = true;
        view.cropping = true;
        view
    }

    fn scale(&self) -> f32 {
        if self.fullscreen_select {
            let size = self.viewport.get();
            return (f32::from(size.width) / self.width.max(1) as f32)
                .min(f32::from(size.height) / self.height.max(1) as f32)
                .max(0.001);
        }
        (720.0 / self.width.max(1) as f32)
            .min(300.0 / self.height.max(1) as f32)
            .min(1.0)
    }

    fn finish_drag(&mut self, p: gpui::Point<Pixels>, window: &mut Window) {
        if self.cropping {
            if self.crop_start.is_some() {
                self.crop_end = Some(self.local(p));
            }
            self.dragging = false;
            return;
        }
        if self.dragging {
            let p = self.local(p);
            self.editor.release(p);
            self.dragging = false;
            self.refresh(window);
        }
    }

    fn apply_crop(&mut self, window: &mut Window) {
        let (Some(a), Some(b)) = (self.crop_start, self.crop_end) else {
            return;
        };
        let Some(rect) = crate::geometry::drag_crop(a, b, self.bounds()) else {
            return;
        };
        let Some(cropped) = self
            .preview
            .as_bytes(0)
            .and_then(|pixels| crate::geometry::crop_bgra(self.width, self.height, pixels, rect))
        else {
            self.status = "裁剪失败，选区保留".into();
            return;
        };
        let (x, y, _, _) = rect.to_i32();
        self.selection_origin = (
            self.selection_origin.0.saturating_add(x),
            self.selection_origin.1.saturating_add(y),
        );
        self.width = cropped.width;
        self.height = cropped.height;
        let next = to_image(cropped.clone());
        self.base = Some(cropped);
        self.editor = Annotator::new();
        self.editor.set_tool(Some(Tool::Rect));
        self.last_shapes.clear();
        let old = std::mem::replace(&mut self.preview, next);
        let _ = window.drop_image(old);
        self.cropping = false;
        if self.fullscreen_select {
            self.fullscreen_select = false;
            window.toggle_fullscreen();
            (self.on_editing)();
        }
        self.crop_start = None;
        self.crop_end = None;
    }

    fn output(&mut self, action: crate::OutputAction, cx: &mut Context<Self>) {
        if self.output_busy {
            return;
        }
        let Some(base) = &self.base else {
            return;
        };
        let frame = render::compose(base, &self.editor.visible_shapes());
        let Some(job) = (self.output)(action, frame, self.selection_origin) else {
            self.status = "已取消，选区保留".into();
            cx.notify();
            return;
        };
        self.output_busy = true;
        self.status = "正在输出…".into();
        cx.notify();
        let task = cx.background_executor().spawn(async move { job() });
        cx.spawn(async move |view, cx| {
            let result = task.await;
            let _ = view.update(cx, |this, cx| {
                this.output_busy = false;
                this.status = match (action, result) {
                    (crate::OutputAction::Copy, Ok(())) => "已复制图像".into(),
                    (crate::OutputAction::Save, Ok(())) => "已保存图像".into(),
                    (crate::OutputAction::Pin, Ok(())) => "已贴图".into(),
                    (crate::OutputAction::Recognize { .. }, Ok(())) => "已发送识别任务".into(),
                    (_, Err(err)) => format!("输出失败: {err}"),
                };
                cx.notify();
            });
        })
        .detach();
    }

    fn bounds(&self) -> Rect {
        Rect::new(0., 0., self.width as f32, self.height as f32)
    }

    fn local(&self, p: gpui::Point<Pixels>) -> Point {
        let o = self.origin.get();
        let scale = self.scale();
        Point::new(
            (f32::from(p.x - o.x) / scale).clamp(0., self.width as f32 - 1.),
            (f32::from(p.y - o.y) / scale).clamp(0., self.height as f32 - 1.),
        )
    }

    fn selection_view(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let viewport = self.viewport.clone();
        let origin = self.origin.clone();
        let image = self.preview.clone();
        let selection = self.crop_start.zip(self.crop_end).or_else(|| {
            self.hover.map(|r| {
                // Match the crop's inclusive selection endpoints to a half-open window rect.
                (
                    Point::new(r.x, r.y),
                    Point::new(r.right() - 1., r.bottom() - 1.),
                )
            })
        });
        let width = self.width as f32;
        let height = self.height as f32;
        let drawing = canvas(
            move |bounds, _, _| {
                viewport.set(bounds.size);
                let scale = (f32::from(bounds.size.width) / width)
                    .min(f32::from(bounds.size.height) / height);
                let offset = gpui::point(
                    (bounds.size.width - px(width * scale)) / 2.,
                    (bounds.size.height - px(height * scale)) / 2.,
                );
                origin.set(bounds.origin + offset);
                (bounds.origin + offset, scale)
            },
            move |bounds, (origin, scale), window, _| {
                let image_bounds = gpui::Bounds {
                    origin,
                    size: gpui::size(px(width * scale), px(height * scale)),
                };
                let _ = window.paint_image(
                    image_bounds,
                    image_bounds,
                    Default::default(),
                    image,
                    0,
                    false,
                );
                let (left, top, right, bottom) = if let Some((a, b)) = selection {
                    (
                        origin.x + px(a.x.min(b.x) * scale),
                        origin.y + px(a.y.min(b.y) * scale),
                        origin.x + px(a.x.max(b.x) * scale),
                        origin.y + px(a.y.max(b.y) * scale),
                    )
                } else {
                    (
                        bounds.origin.x,
                        bounds.origin.y,
                        bounds.origin.x,
                        bounds.origin.y,
                    )
                };
                let x0 = bounds.origin.x;
                let y0 = bounds.origin.y;
                let x1 = x0 + bounds.size.width;
                let y1 = y0 + bounds.size.height;
                for (x, y, w, h) in [
                    (x0, y0, x1 - x0, top - y0),
                    (x0, bottom, x1 - x0, y1 - bottom),
                    (x0, top, left - x0, bottom - top),
                    (right, top, x1 - right, bottom - top),
                ] {
                    if w > px(0.) && h > px(0.) {
                        window.paint_quad(gpui::quad(
                            gpui::Bounds {
                                origin: gpui::point(x, y),
                                size: gpui::size(w, h),
                            },
                            px(0.),
                            rgb(0x000000).alpha(0.55),
                            px(0.),
                            gpui::transparent_black(),
                            Default::default(),
                        ));
                    }
                }
                if selection.is_some() {
                    window.paint_quad(gpui::quad(
                        gpui::Bounds {
                            origin: gpui::point(left, top),
                            size: gpui::size(right - left, bottom - top),
                        },
                        px(0.),
                        gpui::transparent_black(),
                        px(1.),
                        rgb(0x3276ee),
                        Default::default(),
                    ));
                }
            },
        )
        .size_full();
        div()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|_, ev: &gpui::KeyDownEvent, window, _| {
                if ev.keystroke.key == "escape" {
                    window.remove_window();
                }
            }))
            .relative()
            .size_full()
            .bg(rgb(0x000000))
            .child(
                div()
                    .size_full()
                    .child(drawing)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, ev: &gpui::MouseDownEvent, _, cx| {
                            let p = this.local(ev.position);
                            this.crop_start = Some(p);
                            this.crop_end = Some(p);
                            this.dragging = true;
                            cx.notify();
                        }),
                    )
                    .on_mouse_move(cx.listener(|this, ev: &gpui::MouseMoveEvent, _, cx| {
                        let p = this.local(ev.position);
                        if this.dragging {
                            this.crop_end = Some(p);
                        } else if this.crop_start.is_none() {
                            this.hover =
                                crate::geometry::hover_rect(&this.windows, p, this.bounds());
                        }
                        cx.notify();
                    }))
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|this, ev: &gpui::MouseUpEvent, window, cx| {
                            this.finish_drag(ev.position, window);
                            if let Some((a, b)) = this.crop_start.zip(this.crop_end) {
                                if !Rect::from_points(a, b).is_valid_sel() {
                                    if let Some(r) = this.hover.filter(|r| r.contains(b)) {
                                        this.crop_start = Some(Point::new(r.x, r.y));
                                        this.crop_end =
                                            Some(Point::new(r.right() - 1., r.bottom() - 1.));
                                    }
                                }
                            }
                            cx.notify();
                        }),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .top_2()
                    .left_2()
                    .flex()
                    .gap_3()
                    .p_3()
                    .rounded_md()
                    .bg(rgb(0xffffff))
                    .text_color(rgb(0x20242b))
                    .child("拖动选区")
                    .child(
                        div()
                            .id("full-confirm")
                            .cursor_pointer()
                            .child("确认")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.apply_crop(window);
                                cx.notify();
                            })),
                    )
                    .child(
                        div()
                            .id("full-cancel")
                            .cursor_pointer()
                            .child("取消")
                            .on_click(cx.listener(|_, _, window, _| window.remove_window())),
                    ),
            )
    }

    pub fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let panel = if self.dark { 0x211f2a } else { 0xffffff };
        let surface = if self.dark { 0x171620 } else { 0xf3f5f8 };
        let ink = if self.dark { 0xe7eaf1 } else { 0x20242b };
        let idle = if self.dark { 0x2c2d3b } else { 0xf3f6fa };
        let hover = if self.dark { 0x3c4155 } else { 0xe7eff9 };
        let selected_fill = if self.dark { 0x394d71 } else { 0xdbeafe };
        let selected_outline = if self.dark { 0x668fc9 } else { 0x7fa6da };
        if self.fullscreen_select {
            return self.selection_view(cx);
        }
        let mut toolbar = div().flex().gap_2().p_3().bg(rgb(panel));
        let tools = [
            (Tool::Select, "选择"),
            (Tool::Rect, "矩形"),
            (Tool::Ellipse, "椭圆"),
            (Tool::Line, "线条"),
            (Tool::Pen, "画笔"),
            (Tool::Marker, "高亮"),
            (Tool::Mosaic, "马赛克"),
            (Tool::Text, "文字"),
            (Tool::Number, "编号"),
            (Tool::Eraser, "橡皮擦"),
        ];
        for (i, (tool, label)) in tools.into_iter().enumerate() {
            let selected = self.editor.tool == Some(tool);
            toolbar = toolbar.child(
                div()
                    .id(("tool", i))
                    .px_2()
                    .py_2()
                    .rounded_md()
                    .cursor_pointer()
                    .border_1()
                    .border_color(rgb(if selected { selected_outline } else { idle }))
                    .bg(rgb(if selected { selected_fill } else { idle }))
                    .hover(move |style| {
                        if selected {
                            style.bg(rgb(selected_fill))
                        } else {
                            style.bg(rgb(hover))
                        }
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.text_entry = None;
                        this.editor.set_tool(Some(tool));
                        this.refresh(window);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap_1()
                            .child(img(self.icons[i][usize::from(selected)].clone()).size(px(24.)))
                            .child(label),
                    ),
            );
        }
        let mut properties = div().flex().items_center().gap_3().p_3().bg(rgb(panel));
        if let Some(tool) = self.editor.tool.filter(|t| *t != Tool::Select) {
            let style = self.editor.style(tool).clone();
            for (i, color) in [0xef4444, 0xf59e0b, 0x16a34a, 0x2563eb, 0x171717, 0xffffff]
                .into_iter()
                .enumerate()
            {
                properties = properties.child(
                    div()
                        .id(("color", i))
                        .size(px(22.))
                        .rounded_md()
                        .bg(rgb(color))
                        .border_1()
                        .border_color(rgb(0x949ba6))
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, window, cx| {
                            let rgba =
                                Rgba::rgb((color >> 16) as u8, (color >> 8) as u8, color as u8);
                            this.editor.set_style_value(tool, |s| s.color = rgba);
                            this.refresh(window);
                            cx.notify();
                        })),
                );
            }
            for (id, delta, label) in [("minus", -1, "−"), ("plus", 1, "+")] {
                properties = properties.child(
                    div()
                        .id(id)
                        .px_2()
                        .py_1()
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.editor.adjust_width(delta);
                            this.refresh(window);
                            cx.notify();
                        }))
                        .child(label),
                );
            }
            properties = properties.child(format!(
                "{} px",
                if tool == Tool::Text {
                    style.font_size
                } else {
                    style.width
                }
            ));
            if tool == Tool::Line {
                properties = properties.child(
                    div()
                        .id("arrow")
                        .cursor_pointer()
                        .child(format!("{:?}", style.arrow_kind()))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.editor.set_style_value(tool, |s| {
                                s.set_arrow_kind(match s.arrow_kind() {
                                    ArrowKind::None => ArrowKind::Thin,
                                    ArrowKind::Thin => ArrowKind::Thick,
                                    ArrowKind::Thick => ArrowKind::Hollow,
                                    ArrowKind::Hollow => ArrowKind::None,
                                })
                            });
                            this.refresh(window);
                            cx.notify();
                        })),
                );
            }
            if matches!(tool, Tool::Marker | Tool::Mosaic | Tool::Eraser) {
                properties = properties.child(
                    div()
                        .id("mode")
                        .cursor_pointer()
                        .child(format!("{:?}", style.mode))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.editor.set_style_value(tool, |s| {
                                s.mode = if s.mode == DrawMode::Brush {
                                    DrawMode::Rect
                                } else {
                                    DrawMode::Brush
                                }
                            });
                            this.refresh(window);
                            cx.notify();
                        })),
                );
            }
            if tool == Tool::Mosaic {
                properties = properties.child(
                    div()
                        .id("effect")
                        .cursor_pointer()
                        .child(format!("{:?}", style.effect))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.editor.set_style_value(tool, |s| {
                                s.effect = if s.effect == Effect::Mosaic {
                                    Effect::Blur
                                } else {
                                    Effect::Mosaic
                                }
                            });
                            this.refresh(window);
                            cx.notify();
                        })),
                );
            }
        }
        let text_panel = self.text_entry.as_ref().map(|(_, entry)| {
            div()
                .flex()
                .items_center()
                .gap_2()
                .p_2()
                .bg(rgb(panel))
                .child(div().flex_1().min_w_0().child(entry.clone()))
                .child(
                    div()
                        .id("text-place")
                        .cursor_pointer()
                        .child("确认文字")
                        .on_click(cx.listener(|this, _, window, cx| {
                            if let Some((point, entry)) = this.text_entry.as_ref() {
                                let point = *point;
                                if entry.read(cx).composing() {
                                    return;
                                }
                                let text = entry.read(cx).text().to_owned();
                                this.text_entry = None;
                                this.editor.start_text(point, None);
                                this.editor.insert_str(&text);
                                this.editor.commit_text(false);
                                this.refresh(window);
                                cx.notify();
                            }
                        })),
                )
                .child(
                    div()
                        .id("text-cancel")
                        .cursor_pointer()
                        .child("取消")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.text_entry = None;
                            cx.notify();
                        })),
                )
        });
        let mut actions = div()
            .flex()
            .gap_3()
            .p_3()
            .child(
                div()
                    .id("copy")
                    .cursor_pointer()
                    .child("复制")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.output(crate::OutputAction::Copy, cx);
                    })),
            )
            .child(
                div()
                    .id("undo")
                    .cursor_pointer()
                    .child("撤销")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.editor.undo();
                        this.refresh(window);
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .id("redo")
                    .cursor_pointer()
                    .child("重做")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.editor.redo();
                        this.refresh(window);
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .id("export")
                    .cursor_pointer()
                    .child("保存")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.output(crate::OutputAction::Save, cx);
                    })),
            );
        if self.allow_pin {
            actions = actions.child(
                div()
                    .id("pin-native")
                    .cursor_pointer()
                    .child("贴图")
                    .on_click(
                        cx.listener(|this, _, _, cx| this.output(crate::OutputAction::Pin, cx)),
                    ),
            );
        }
        if self.allow_ocr {
            for (id, label, translate) in [("ocr", "OCR", false), ("translate", "翻译", true)] {
                actions = actions.child(div().id(id).cursor_pointer().child(label).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.output(crate::OutputAction::Recognize { translate }, cx)
                    }),
                ));
            }
        }
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .bg(rgb(surface))
            .text_color(rgb(ink))
            .child(toolbar)
            .child(properties)
            .children(text_panel)
            .child(actions)
            .child({
                let origin = self.origin.clone();
                let selection = self.crop_start.zip(self.crop_end);
                let scale = self.scale();
                div()
                    .relative()
                    .w(px(self.width as f32 * self.scale()))
                    .h(px(self.height as f32 * self.scale()))
                    .child(img(self.preview.clone()).size_full())
                    .child(
                        canvas(
                            move |bounds, _, _| origin.set(bounds.origin),
                            move |bounds, _, window, _| {
                                if let Some((a, b)) = selection {
                                    let x = bounds.origin.x + px(a.x.min(b.x) * scale);
                                    let y = bounds.origin.y + px(a.y.min(b.y) * scale);
                                    let w = px((a.x - b.x).abs() * scale);
                                    let h = px((a.y - b.y).abs() * scale);
                                    window.paint_quad(gpui::quad(
                                        gpui::Bounds {
                                            origin: gpui::point(x, y),
                                            size: gpui::size(w, h),
                                        },
                                        px(0.),
                                        gpui::rgb(0x3276ee).alpha(0.12),
                                        px(1.),
                                        gpui::rgb(0x3276ee),
                                        Default::default(),
                                    ));
                                }
                            },
                        )
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full(),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, ev: &gpui::MouseDownEvent, window, cx| {
                            let p = this.local(ev.position);
                            if this.cropping {
                                this.crop_start = Some(p);
                                this.crop_end = Some(p);
                                this.dragging = true;
                                cx.notify();
                                return;
                            }
                            if this.editor.tool == Some(Tool::Text) {
                                let entry = cx.new(|cx| super::text_entry::TextEntry::new(cx));
                                let focus = entry.read(cx).focus();
                                this.text_entry = Some((p, entry));
                                window.focus(&focus, cx);
                                cx.notify();
                                return;
                            }
                            this.dragging = this.editor.press(p, ev.modifiers.shift);
                            this.refresh(window);
                            cx.notify();
                        }),
                    )
                    .on_mouse_move(cx.listener(|this, ev: &gpui::MouseMoveEvent, window, cx| {
                        if this.dragging {
                            let p = this.local(ev.position);
                            if this.cropping {
                                this.crop_end = Some(p);
                                cx.notify();
                                return;
                            }
                            if this.editor.move_to(p, ev.modifiers.shift) {
                                this.refresh(window);
                                cx.notify();
                            }
                        }
                    }))
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|this, ev: &gpui::MouseUpEvent, window, cx| {
                            this.finish_drag(ev.position, window);
                            cx.notify();
                        }),
                    )
                    .on_mouse_up_out(
                        MouseButton::Left,
                        cx.listener(|this, ev: &gpui::MouseUpEvent, window, cx| {
                            this.finish_drag(ev.position, window);
                            cx.notify();
                        }),
                    )
            })
            .child(format!(
                "{} × {} · {} 个对象 · 显示 {:.0}%",
                self.width,
                self.height,
                self.editor.shapes.len(),
                self.scale() * 100.
            ))
            .child(self.status.clone())
            .child("GPUI 验证入口：截图、标注、复制与保存")
    }
}

impl gpui::Render for AnnotationUi {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.fullscreen_select && !self.focus.contains_focused(window, cx) {
            self.focus.focus(window, cx);
        }
        self.render(window, cx)
    }
}

fn to_image(mut raster: Raster) -> Arc<RenderImage> {
    for px in raster.pixels.chunks_exact_mut(4) {
        px.swap(0, 2);
    }
    let buffer = image::RgbaImage::from_raw(raster.width, raster.height, raster.pixels).unwrap();
    Arc::new(RenderImage::new(smallvec::smallvec![image::Frame::new(
        buffer
    )]))
}
