use gpui::{canvas, div, img, prelude::*, px, rgb, Context, Window, RenderImage, Bounds, Pixels, MouseButton};
use std::{sync::Arc, rc::Rc, cell::Cell};
use pinshot_core::{raster::Raster, icons::{draw_icon, IconKind}, geom::Rect, render};
use pinshot_core::{annotation::{Annotator, Tool, ArrowKind, DrawMode, Effect}, color::Rgba, geom::Point};

pub struct AnnotationUi {
    editor: Annotator,
    text_entry: Option<(Point, gpui::Entity<crate::text_entry::TextEntry>)>,
    base: Raster,
    preview: Arc<RenderImage>,
    icons: Vec<Arc<RenderImage>>,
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
        Self { editor, text_entry: None, base, preview, icons, origin: Rc::new(Cell::new(gpui::point(px(0.),px(0.)))), dragging: false, cropping: false, fullscreen_select: false, viewport: Rc::new(Cell::new(gpui::size(px(720.),px(300.)))), crop_start: None, crop_end: None, status: String::new(), last_shapes: Vec::new() }
    }

    fn refresh(&mut self, window: &mut Window) {
        let shapes = self.editor.visible_shapes();
        if shapes == self.last_shapes { return; }
        let next = to_image(render::compose(&self.base, &shapes));
        let previous = std::mem::replace(&mut self.preview, next);
        let _ = window.drop_image(previous);
        self.last_shapes = shapes;
    }

    pub fn fullscreen(capture: Raster) -> Self {
        let mut view = Self::new(Some(capture));
        view.fullscreen_select = true;
        view.cropping = true;
        view
    }

    fn scale(&self) -> f32 {
        if self.fullscreen_select {
            let size = self.viewport.get();
            return (f32::from(size.width) / self.base.width.max(1) as f32)
                .min(f32::from(size.height) / self.base.height.max(1) as f32).max(0.001);
        }
        (720.0 / self.base.width.max(1) as f32)
            .min(300.0 / self.base.height.max(1) as f32).min(1.0)
    }

    fn finish_drag(&mut self, p: gpui::Point<Pixels>, window: &mut Window) {
        if self.cropping {
            if self.crop_start.is_some() { self.crop_end = Some(self.local(p)); }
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
        let (Some(a), Some(b)) = (self.crop_start, self.crop_end) else { return; };
        let rect = Rect::new(a.x.min(b.x).floor(), a.y.min(b.y).floor(),
            (a.x-b.x).abs().ceil()+1., (a.y-b.y).abs().ceil()+1.);
        let frame = render::compose(&self.base, &self.editor.visible_shapes());
        let cropped = frame.crop(rect);
        if cropped.width < 2 || cropped.height < 2 { return; }
        self.base = cropped;
        self.editor = Annotator::new();
        self.editor.set_tool(Some(Tool::Rect));
        self.last_shapes.clear();
        let old = std::mem::replace(&mut self.preview, to_image(self.base.clone()));
        let _ = window.drop_image(old);
        self.cropping = false;
        if self.fullscreen_select {
            self.fullscreen_select = false;
            window.toggle_fullscreen();
        }
        self.crop_start = None;
        self.crop_end = None;
    }

    fn copy(&mut self, cx: &mut Context<Self>) {
        let frame = render::compose(&self.base, &self.editor.visible_shapes());
        let result = (|| -> Result<(), Box<dyn std::error::Error>> {
            let mut clipboard = arboard::Clipboard::new()?;
            clipboard.set_image(arboard::ImageData {
                width: frame.width as usize, height: frame.height as usize,
                bytes: std::borrow::Cow::Owned(frame.pixels),
            })?;
            Ok(())
        })();
        self.status = match result { Ok(()) => "已复制图像".into(), Err(e) => format!("复制失败: {e}") };
        cx.notify();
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

    fn selection_view(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let viewport = self.viewport.clone();
        let origin = self.origin.clone();
        let image = self.preview.clone();
        let selection = self.crop_start.zip(self.crop_end);
        let width = self.base.width as f32;
        let height = self.base.height as f32;
        let drawing = canvas(move |bounds,_,_| {
            viewport.set(bounds.size);
            let scale = (f32::from(bounds.size.width)/width).min(f32::from(bounds.size.height)/height);
            let offset = gpui::point((bounds.size.width-px(width*scale))/2., (bounds.size.height-px(height*scale))/2.);
            origin.set(bounds.origin+offset);
            (bounds.origin+offset,scale)
        }, move |bounds,(origin,scale),window,_| {
            let image_bounds = gpui::Bounds { origin, size: gpui::size(px(width*scale),px(height*scale)) };
            let _ = window.paint_image(image_bounds,image_bounds,Default::default(),image,0,false);
            let (left,top,right,bottom) = if let Some((a,b)) = selection {
                (origin.x+px(a.x.min(b.x)*scale),origin.y+px(a.y.min(b.y)*scale),
                 origin.x+px(a.x.max(b.x)*scale),origin.y+px(a.y.max(b.y)*scale))
            } else { (bounds.origin.x,bounds.origin.y,bounds.origin.x,bounds.origin.y) };
            let x0=bounds.origin.x; let y0=bounds.origin.y;
            let x1=x0+bounds.size.width; let y1=y0+bounds.size.height;
            for (x,y,w,h) in [(x0,y0,x1-x0,top-y0),(x0,bottom,x1-x0,y1-bottom),
                (x0,top,left-x0,bottom-top),(right,top,x1-right,bottom-top)] {
                if w>px(0.) && h>px(0.) {
                    window.paint_quad(gpui::quad(gpui::Bounds { origin: gpui::point(x,y), size: gpui::size(w,h) },
                        px(0.),rgb(0x000000).alpha(0.55),px(0.),gpui::transparent_black(),Default::default()));
                }
            }
            if selection.is_some() {
                window.paint_quad(gpui::quad(gpui::Bounds { origin: gpui::point(left,top), size: gpui::size(right-left,bottom-top) },
                    px(0.),gpui::transparent_black(),px(1.),rgb(0x3276ee),Default::default()));
            }
        }).size_full();
        div().relative().size_full().bg(rgb(0x000000))
            .child(div().size_full().child(drawing)
                .on_mouse_down(MouseButton::Left,cx.listener(|this,ev:&gpui::MouseDownEvent,_,cx| {
                    let p=this.local(ev.position); this.crop_start=Some(p);this.crop_end=Some(p);this.dragging=true;cx.notify();
                }))
                .on_mouse_move(cx.listener(|this,ev:&gpui::MouseMoveEvent,_,cx| {
                    if this.dragging {this.crop_end=Some(this.local(ev.position));cx.notify();}
                }))
                .on_mouse_up(MouseButton::Left,cx.listener(|this,ev:&gpui::MouseUpEvent,window,cx| {
                    this.finish_drag(ev.position,window);cx.notify();
                })))
            .child(div().absolute().top_2().left_2().flex().gap_3().p_3().rounded_md().bg(rgb(0xffffff)).text_color(rgb(0x20242b))
                .child("拖动选区")
                .child(div().id("full-confirm").cursor_pointer().child("确认").on_click(cx.listener(|this,_,window,cx| {
                    this.apply_crop(window);cx.notify();
                })))
                .child(div().id("full-cancel").cursor_pointer().child("取消").on_click(cx.listener(|_,_,window,_| window.remove_window()))))
    }

    pub fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.fullscreen_select { return self.selection_view(cx); }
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
                    this.text_entry = None; this.editor.set_tool(Some(tool)); this.refresh(window); cx.notify();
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
        let text_panel = self.text_entry.as_ref().map(|(_,entry)| {
            div().flex().items_center().gap_2().p_2().bg(rgb(0xffffff))
                .child(div().flex_1().min_w_0().child(entry.clone()))
                .child(div().id("text-place").cursor_pointer().child("确认文字").on_click(cx.listener(|this,_,window,cx| {
                    if let Some((point,entry)) = this.text_entry.as_ref() {
                        let point=*point;
                        if entry.read(cx).composing() { return; }
                        let text=entry.read(cx).text().to_owned();
                        this.text_entry=None;
                        this.editor.start_text(point,None);
                        this.editor.insert_str(&text);
                        this.editor.commit_text(false);
                        this.refresh(window);cx.notify();
                    }
                })))
                .child(div().id("text-cancel").cursor_pointer().child("取消").on_click(cx.listener(|this,_,_,cx| {
                    this.text_entry=None;cx.notify();
                })))
        });
        let actions = div().flex().gap_3().p_3()
            .child(div().id("crop").cursor_pointer().child(if self.cropping { "取消框选" } else { "框选区域" }).on_click(cx.listener(|this, _, _, cx| { this.cropping = !this.cropping; this.crop_start = None; this.crop_end = None; cx.notify(); })))
            .child(div().id("apply-crop").cursor_pointer().child("确认裁剪").on_click(cx.listener(|this, _, window, cx| { this.apply_crop(window); cx.notify(); })))
            .child(div().id("copy").cursor_pointer().child("复制").on_click(cx.listener(|this, _, _, cx| this.copy(cx))))
            .child(div().id("pin").cursor_pointer().child("贴图").on_click(cx.listener(|this, _, _, cx| {
                let frame = render::compose(&this.base, &this.editor.visible_shapes());
                let scale = (900.0 / frame.width.max(1) as f32).min(650.0 / frame.height.max(1) as f32).min(1.0);
                let bounds = gpui::Bounds::centered(None, gpui::size(px((frame.width as f32 * scale).max(160.)), px((frame.height as f32 * scale + 36.).max(100.))), cx);
                let options = gpui::WindowOptions {
                    window_bounds: Some(gpui::WindowBounds::Windowed(bounds)),
                    kind: gpui::WindowKind::PopUp,
                    titlebar: None,
                    ..Default::default()
                };
                let image = to_image(frame);
                cx.open_window(options, move |_, cx| cx.new(|_| PinPreview { image, scale: 1.0 })).detach_and_log_err(cx);
            })))
            .child(div().id("undo").cursor_pointer().child("撤销").on_click(cx.listener(|this, _, window, cx| { this.editor.undo(); this.refresh(window); cx.notify(); })))
            .child(div().id("redo").cursor_pointer().child("重做").on_click(cx.listener(|this, _, window, cx| { this.editor.redo(); this.refresh(window); cx.notify(); })))
            .child(div().id("export").cursor_pointer().child("导出 PNG").on_click(cx.listener(|this, _, _, cx| {
                this.export(); cx.notify();
            })));
        div().size_full().flex().flex_col().gap_2().p_3().bg(rgb(0xf3f5f8)).text_color(rgb(0x20242b))
            .child(toolbar).child(properties).children(text_panel).child(actions)
            .child({
                let origin = self.origin.clone();
                let selection = self.crop_start.zip(self.crop_end);
                let scale = self.scale();
                div().relative().w(px(self.base.width as f32 * self.scale())).h(px(self.base.height as f32 * self.scale()))
                    .child(img(self.preview.clone()).size_full())
                    .child(canvas(move |bounds,_,_| origin.set(bounds.origin), move |bounds,_,window,_| {
                        if let Some((a,b)) = selection {
                            let x = bounds.origin.x + px(a.x.min(b.x)*scale);
                            let y = bounds.origin.y + px(a.y.min(b.y)*scale);
                            let w = px((a.x-b.x).abs()*scale);
                            let h = px((a.y-b.y).abs()*scale);
                            window.paint_quad(gpui::quad(gpui::Bounds { origin: gpui::point(x,y), size: gpui::size(w,h) },
                                px(0.), gpui::rgb(0x3276ee).alpha(0.12), px(1.), gpui::rgb(0x3276ee), Default::default()));
                        }
                    })
                        .absolute().top_0().left_0().size_full())
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, ev: &gpui::MouseDownEvent, window, cx| {
                        let p = this.local(ev.position);
                        if this.cropping {
                            this.crop_start = Some(p); this.crop_end = Some(p); this.dragging = true; cx.notify(); return;
                        }
                        if this.editor.tool == Some(Tool::Text) {
                            let entry=cx.new(|cx|crate::text_entry::TextEntry::new(cx));
                            let focus=entry.read(cx).focus();
                            this.text_entry=Some((p,entry));
                            window.focus(&focus,cx);
                            cx.notify();
                            return;
                        }
                        this.dragging = this.editor.press(p, ev.modifiers.shift);
                        this.refresh(window); cx.notify();
                    }))
                    .on_mouse_move(cx.listener(|this, ev: &gpui::MouseMoveEvent, window, cx| {
                        if this.dragging {
                            let p = this.local(ev.position);
                            if this.cropping { this.crop_end = Some(p); cx.notify(); return; }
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
            .child("实验编辑器；框选会裁剪并合并已有标注；文字支持平台输入接口，需实机验证")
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

struct PinPreview {
    image: Arc<RenderImage>,
    scale: f32,
}

impl gpui::Render for PinPreview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let bar = div().flex().items_center().gap_3().px_2().h(px(36.)).bg(rgb(0x20242b)).text_color(rgb(0xffffff))
            .child(div().flex_1().child("PinShot").on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move()))
            .child(div().id("pin-minus").cursor_pointer().child("−").on_click(cx.listener(|this, _, _, cx| {
                this.scale = (this.scale / 1.25).max(0.25); cx.notify();
            })))
            .child(format!("{:.0}%", self.scale * 100.))
            .child(div().id("pin-plus").cursor_pointer().child("+").on_click(cx.listener(|this, _, _, cx| {
                this.scale = (this.scale * 1.25).min(4.0); cx.notify();
            })))
            .child(div().id("pin-close").cursor_pointer().child("×").on_click(cx.listener(|_, _, window, _| window.remove_window())));
        div().size_full().flex().flex_col().bg(rgb(0x171717))
            .child(bar)
            .child(div().flex_1().overflow_hidden().flex().items_center().justify_center()
                .child(img(self.image.clone()).w(gpui::relative(self.scale)).h(gpui::relative(self.scale))))
    }
}
