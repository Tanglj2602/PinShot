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
}

impl AnnotationUi {
    pub fn new() -> Self {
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
                    let rgba = decoded.thumbnail(720, 300).to_rgba8();
                    let (w,h) = rgba.dimensions();
                    if let Some(raster) = Raster::from_rgba(w,h,rgba.into_raw()) { base = raster; }
                }
            }
        }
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
        Self { editor, base, preview, icons, origin: Rc::new(Cell::new(gpui::point(px(0.),px(0.)))), dragging: false }
    }

    fn refresh(&mut self) {
        self.preview = to_image(render::compose(&self.base, &self.editor.visible_shapes()));
    }

    fn local(&self, p: gpui::Point<Pixels>) -> Point {
        let o = self.origin.get();
        Point::new(f32::from(p.x-o.x).clamp(0., self.base.width as f32-1.),
                   f32::from(p.y-o.y).clamp(0., self.base.height as f32-1.))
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
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.editor.set_tool(Some(tool)); this.refresh(); cx.notify();
                })).child(div().flex().flex_col().items_center().gap_1().child(img(self.icons[i].clone()).size(px(20.))).child(label)));
        }
        let mut properties = div().flex().items_center().gap_3().p_3().bg(rgb(0xffffff));
        if let Some(tool) = self.editor.tool.filter(|t| *t != Tool::Select) {
            let style = self.editor.style(tool).clone();
            for (i, color) in [0xef4444,0xf59e0b,0x16a34a,0x2563eb,0x171717,0xffffff].into_iter().enumerate() {
                properties = properties.child(div().id(("color",i)).size(px(22.)).rounded_md().bg(rgb(color))
                    .border_1().border_color(rgb(0x949ba6)).cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let rgba = Rgba::rgb((color >> 16) as u8, (color >> 8) as u8, color as u8);
                        this.editor.set_style_value(tool, |s| s.color = rgba); this.refresh(); cx.notify();
                    })));
            }
            for (id, delta, label) in [("minus",-1,"−"),("plus",1,"+")] {
                properties = properties.child(div().id(id).px_2().py_1().cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| { this.editor.adjust_width(delta); this.refresh(); cx.notify(); })).child(label));
            }
            properties = properties.child(format!("{} px", if tool == Tool::Text { style.font_size } else { style.width }));
            if tool == Tool::Line {
                properties = properties.child(div().id("arrow").cursor_pointer().child(format!("{:?}",style.arrow_kind()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.editor.set_style_value(tool, |s| s.set_arrow_kind(match s.arrow_kind() {
                            ArrowKind::None => ArrowKind::Thin, ArrowKind::Thin => ArrowKind::Thick,
                            ArrowKind::Thick => ArrowKind::Hollow, ArrowKind::Hollow => ArrowKind::None,
                        })); this.refresh(); cx.notify();
                    })));
            }
            if matches!(tool, Tool::Marker | Tool::Mosaic | Tool::Eraser) {
                properties = properties.child(div().id("mode").cursor_pointer().child(format!("{:?}",style.mode))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.editor.set_style_value(tool, |s| s.mode = if s.mode == DrawMode::Brush { DrawMode::Rect } else { DrawMode::Brush }); this.refresh(); cx.notify();
                    })));
            }
            if tool == Tool::Mosaic {
                properties = properties.child(div().id("effect").cursor_pointer().child(format!("{:?}",style.effect))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.editor.set_style_value(tool, |s| s.effect = if s.effect == Effect::Mosaic { Effect::Blur } else { Effect::Mosaic }); this.refresh(); cx.notify();
                    })));
            }
        }
        let actions = div().flex().gap_3().p_3()
            .child(div().id("undo").cursor_pointer().child("撤销").on_click(cx.listener(|this, _, _, cx| { this.editor.undo(); this.refresh(); cx.notify(); })))
            .child(div().id("redo").cursor_pointer().child("重做").on_click(cx.listener(|this, _, _, cx| { this.editor.redo(); this.refresh(); cx.notify(); })))
            .child(div().id("sample").cursor_pointer().child("添加测试图元").on_click(cx.listener(|this, _, _, cx| {
                if let Some(tool) = this.editor.tool.filter(|t| !matches!(t, Tool::Select | Tool::Text)) {
                    let shape = pinshot_core::annotation::Shape::new(tool, vec![Point::new(30.,30.),Point::new(140.,90.)], this.editor.style(tool).clone());
                    this.editor.add(shape);
                }
                this.refresh(); cx.notify();
            })));
        div().size_full().flex().flex_col().gap_2().p_3().bg(rgb(0xf3f5f8)).text_color(rgb(0x20242b))
            .child(toolbar).child(properties).child(actions)
            .child({
                let origin = self.origin.clone();
                div().relative().w(px(self.base.width as f32)).h(px(self.base.height as f32))
                    .child(img(self.preview.clone()).size_full())
                    .child(canvas(move |bounds,_,_| origin.set(bounds.origin), |_,_,_,_| {})
                        .absolute().top_0().left_0().size_full())
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, ev: &gpui::MouseDownEvent, _, cx| {
                        if this.editor.tool == Some(Tool::Text) { return; }
                        let p = this.local(ev.position);
                        this.dragging = this.editor.press(p, ev.modifiers.shift);
                        this.refresh(); cx.notify();
                    }))
                    .on_mouse_move(cx.listener(|this, ev: &gpui::MouseMoveEvent, _, cx| {
                        if this.dragging {
                            let p = this.local(ev.position);
                            if this.editor.move_to(p, ev.modifiers.shift) { this.refresh(); cx.notify(); }
                        }
                    }))
                    .on_mouse_up(MouseButton::Left, cx.listener(|this, ev: &gpui::MouseUpEvent, _, cx| {
                        if this.dragging {
                            let p = this.local(ev.position);
                            this.editor.release(p);
                            this.dragging = false;
                            this.refresh(); cx.notify();
                        }
                    }))
            })
            .child(format!("{} 个对象 · 图像画布实验；文字输入、桌面捕获未接入",self.editor.shapes.len()))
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
