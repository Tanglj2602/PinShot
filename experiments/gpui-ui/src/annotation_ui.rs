use gpui::{canvas, div, img, prelude::*, px, rgb, Context, Window, RenderImage, Bounds, Pixels, MouseButton};
use std::{sync::Arc, rc::Rc, cell::Cell};
use pinshot_core::{raster::Raster, icons::{draw_icon, IconKind}, geom::Rect, render};
use pinshot_core::{annotation::{Annotator, Tool, ArrowKind, DrawMode, Effect}, color::Rgba, geom::Point};

pub struct AnnotationUi {
    editor: Annotator,
    base: Raster,
    preview: Arc<RenderImage>,
    icons: Vec<Arc<RenderImage>>,
    origin: Rc<Cell<gpui::Point<Pixels>>>,
    dragging: bool,
    status: String,
    last_shapes: Vec<pinshot_core::annotation::Shape>,
}

impl AnnotationUi {
    pub fn new(capture: Option<Raster>) -> Self {
        let mut editor = Annotator::new();
        editor.set_tool(Some(Tool::Rect));
        let mut base = Raster::new(720, 300);
        for y in 0..300 { for x in 0..720 {
            let c = if (x / 30 + y / 30) % 2 == 0 { 239 } else { 217 };
            base.set(x, y, Rgba::rgb(c, c, c));
        }}
        if let Some(path) = std::env::args().skip_while(|a| a != "--image").nth(1) {
            if let Ok(reader) = image::ImageReader::open(path) {
                if let Ok(decoded) = reader.decode() {
                    let rgba = decoded.to_rgba8();
                    let (w,h) = rgba.dimensions();
                    if let Some(raster) = Raster::from_rgba(w,h,rgba.into_raw()) { base = raster; }
                }
            }
        }
        if let Some(capture) = capture { base = capture; }
        let preview = to_image(base.clone());
        let icons = [Tool::Select,Tool::Rect,Tool::Ellipse,Tool::Line,Tool::Pen,Tool::Marker,Tool::Mosaic,Tool::Text,Tool::Number,Tool::Eraser].into_iter().map(|tool| {
            let mut pm = tiny_skia::Pixmap::new(40,40).unwrap();
            draw_icon(&mut pm, IconKind::from_id(tool.id()).unwrap(), Rect::new(0.,0.,40.,40.), None);
            let mut rgba = Vec::with_capacity(6400);
            for px in pm.pixels() {
                let c = px.demultiply();
                rgba.extend_from_slice(&[c.red(), c.green(), c.blue(), c.alpha()]);
            }
            to_image(Raster::from_rgba(40,40,rgba).unwrap())
        }).collect();
        Self { editor, base, preview, icons, origin: Rc::new(Cell::new(gpui::point(px(0.),px(0.)))), dragging: false, status: String::new(), last_shapes: Vec::new() }
    }

    fn refresh(&mut self, window: &mut Window) {
        let shapes = self.editor.visible_shapes();
        if shapes == self.last_shapes { return; }
        let next = to_image(render::compose(&self.base, &shapes));
        let previous = std::mem::replace(&mut self.preview, next);
        let _ = window.drop_image(previous);
        self.last_shapes = shapes;
    }

    fn scale(&self) -> f32 {
        (720.0 / self.base.width.max(1) as f32)
            .min(300.0 / self.base.height.max(1) as f32).min(1.0)
    }

    fn finish_drag(&mut self, p: gpui::Point<Pixels>, window: &mut Window) {
        if self.dragging {
            let p = self.local(p);
            self.editor.release(p);
            self.dragging = false;
            self.refresh(window);
        }
    }

    fn export(&mut self) {
        let Some(path) = std::env::args().skip_while(|a| a != "--output").nth(1) else {
            self.status = "请通过 --output 指定新的 PNG 路径".into();
            return;
        };
        let result = (|| -> Result<(), Box<dyn std::error::Error>> {
            let frame = render::compose(&self.base, &self.editor.visible_shapes());
            let file = std::fs::OpenOptions::new().write(true).create_new(true).open(&path)?;
            use image::ImageEncoder;
            image::codecs::png::PngEncoder::new(std::io::BufWriter::new(file))
                .write_image(&frame.pixels, frame.width, frame.height, image::ExtendedColorType::Rgba8)?;
            Ok(())
        })();
        self.status = match result { Ok(()) => format!("已导出: {}", path), Err(e) => format!("导出失败: {}", e) };
    }

    fn local(&self, p: gpui::Point<Pixels>) -> Point {
        let o = self.origin.get();
        let scale = self.scale();
        Point::new((f32::from(p.x-o.x)/scale).clamp(0., self.base.width as f32-1.),
                   (f32::from(p.y-o.y)/scale).clamp(0., self.base.height as f32-1.))
    }

    pub fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut toolbar = div().flex().gap_2().p_3().bg(rgb(0xffffff));
        let tools = [
            (Tool::Select, "选择"), (Tool::Rect, "矩形"), (Tool::Ellipse, "椭圆"),
            (Tool::Line, "线条"), (Tool::Pen, "画笔"), (Tool::Marker, "高亮"),
            (Tool::Mosaic, "马赛克"), (Tool::Text, "文字"), (Tool::Number, "编号"),
            (Tool::Eraser, "橡皮擦"),
        ];
        for (i, (tool, label)) in tools.into_iter().enumerate() {
            toolbar = toolbar.child(div().id(("tool",i)).px_2().py_2().rounded_md().cursor_pointer()
                .bg(rgb(if self.editor.tool == Some(tool) { 0xdbeafe } else { 0xf4f5f7 }))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.editor.set_tool(Some(tool)); this.refresh(window); cx.notify();
                })).child(div().flex().flex_col().items_center().gap_1().child(img(self.icons[i].clone()).size(px(20.))).child(label)));
        }
        let mut properties = div().flex().items_center().gap_3().p_3().bg(rgb(0xffffff));
        if let Some(tool) = self.editor.tool.filter(|t| *t != Tool::Select) {
            let style = self.editor.style(tool).clone();
            for (i, color) in [0xef4444,0xf59e0b,0x16a34a,0x2563eb,0x171717,0xffffff].into_iter().enumerate() {
                properties = properties.child(div().id(("color",i)).size(px(22.)).rounded_md().bg(rgb(color))
                    .border_1().border_color(rgb(0x949ba6)).cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let rgba = Rgba::rgb((color >> 16) as u8, (color >> 8) as u8, color as u8);
                        this.editor.set_style_value(tool, |s| s.color = rgba); this.refresh(window); cx.notify();
                    })));
            }
            for (id, delta, label) in [("minus",-1,"−"),("plus",1,"+")] {
                properties = properties.child(div().id(id).px_2().py_1().cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| { this.editor.adjust_width(delta); this.refresh(window); cx.notify(); })).child(label));
            }
            properties = properties.child(format!("{} px", if tool == Tool::Text { style.font_size } else { style.width }));
            if tool == Tool::Line {
                properties = properties.child(div().id("arrow").cursor_pointer().child(format!("{:?}",style.arrow_kind()))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.editor.set_style_value(tool, |s| s.set_arrow_kind(match s.arrow_kind() {
                            ArrowKind::None => ArrowKind::Thin, ArrowKind::Thin => ArrowKind::Thick,
                            ArrowKind::Thick => ArrowKind::Hollow, ArrowKind::Hollow => ArrowKind::None,
                        })); this.refresh(window); cx.notify();
                    })));
            }
            if matches!(tool, Tool::Marker | Tool::Mosaic | Tool::Eraser) {
                properties = properties.child(div().id("mode").cursor_pointer().child(format!("{:?}",style.mode))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.editor.set_style_value(tool, |s| s.mode = if s.mode == DrawMode::Brush { DrawMode::Rect } else { DrawMode::Brush }); this.refresh(window); cx.notify();
                    })));
            }
            if tool == Tool::Mosaic {
                properties = properties.child(div().id("effect").cursor_pointer().child(format!("{:?}",style.effect))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.editor.set_style_value(tool, |s| s.effect = if s.effect == Effect::Mosaic { Effect::Blur } else { Effect::Mosaic }); this.refresh(window); cx.notify();
                    })));
            }
        }
        let actions = div().flex().gap_3().p_3()
            .child(div().id("undo").cursor_pointer().child("撤销").on_click(cx.listener(|this, _, window, cx| { this.editor.undo(); this.refresh(window); cx.notify(); })))
            .child(div().id("redo").cursor_pointer().child("重做").on_click(cx.listener(|this, _, window, cx| { this.editor.redo(); this.refresh(window); cx.notify(); })))
            .child(div().id("export").cursor_pointer().child("导出 PNG").on_click(cx.listener(|this, _, _, cx| {
                this.export(); cx.notify();
            })));
        div().size_full().flex().flex_col().gap_2().p_3().bg(rgb(0xf3f5f8)).text_color(rgb(0x20242b))
            .child(toolbar).child(properties).child(actions)
            .child({
                let origin = self.origin.clone();
                div().relative().w(px(self.base.width as f32 * self.scale())).h(px(self.base.height as f32 * self.scale()))
                    .child(img(self.preview.clone()).size_full())
                    .child(canvas(move |bounds,_,_| origin.set(bounds.origin), |_,_,_,_| {})
                        .absolute().top_0().left_0().size_full())
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, ev: &gpui::MouseDownEvent, window, cx| {
                        if this.editor.tool == Some(Tool::Text) { return; }
                        let p = this.local(ev.position);
                        this.dragging = this.editor.press(p, ev.modifiers.shift);
                        this.refresh(window); cx.notify();
                    }))
                    .on_mouse_move(cx.listener(|this, ev: &gpui::MouseMoveEvent, window, cx| {
                        if this.dragging {
                            let p = this.local(ev.position);
                            if this.editor.move_to(p, ev.modifiers.shift) { this.refresh(window); cx.notify(); }
                        }
                    }))
                    .on_mouse_up(MouseButton::Left, cx.listener(|this, ev: &gpui::MouseUpEvent, window, cx| {
                        this.finish_drag(ev.position, window);
                        cx.notify();
                    }))
                    .on_mouse_up_out(MouseButton::Left, cx.listener(|this, ev: &gpui::MouseUpEvent, window, cx| {
                        this.finish_drag(ev.position, window);
                        cx.notify();
                    }))
            })
            .child(format!("{} × {} · {} 个对象 · 显示 {:.0}%",self.base.width,self.base.height,self.editor.shapes.len(),self.scale()*100.))
            .child(self.status.clone())
            .child("实验编辑器；原生全屏截图桥接已实现，区域选取及文字输入尚未迁移")
    }
}

impl gpui::Render for AnnotationUi {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.render(window, cx)
    }
}

fn to_image(mut raster: Raster) -> Arc<RenderImage> {
    for px in raster.pixels.chunks_exact_mut(4) { px.swap(0,2); }
    let buffer = image::RgbaImage::from_raw(raster.width,raster.height,raster.pixels).unwrap();
    Arc::new(RenderImage::new(smallvec::smallvec![image::Frame::new(buffer)]))
}
