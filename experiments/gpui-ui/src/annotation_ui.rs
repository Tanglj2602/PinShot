use gpui::{div, prelude::*, px, rgb, Context, Window};
use pinshot_core::{annotation::{Annotator, Tool, ArrowKind, DrawMode, Effect}, color::Rgba, geom::Point};

pub struct AnnotationUi {
    editor: Annotator,
}

impl AnnotationUi {
    pub fn new() -> Self {
        let mut editor = Annotator::new();
        editor.set_tool(Some(Tool::Rect));
        Self { editor }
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
                    this.editor.set_tool(Some(tool)); cx.notify();
                })).child(label));
        }
        let mut properties = div().flex().items_center().gap_3().p_3().bg(rgb(0xffffff));
        if let Some(tool) = self.editor.tool.filter(|t| *t != Tool::Select) {
            let style = self.editor.style(tool).clone();
            for (i, color) in [0xef4444,0xf59e0b,0x16a34a,0x2563eb,0x171717,0xffffff].into_iter().enumerate() {
                properties = properties.child(div().id(("color",i)).size(px(22.)).rounded_md().bg(rgb(color))
                    .border_1().border_color(rgb(0x949ba6)).cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let rgba = Rgba::rgb((color >> 16) as u8, (color >> 8) as u8, color as u8);
                        this.editor.set_style_value(tool, |s| s.color = rgba); cx.notify();
                    })));
            }
            for (id, delta, label) in [("minus",-1,"−"),("plus",1,"+")] {
                properties = properties.child(div().id(id).px_2().py_1().cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| { this.editor.adjust_width(delta); cx.notify(); })).child(label));
            }
            properties = properties.child(format!("{} px", if tool == Tool::Text { style.font_size } else { style.width }));
            if tool == Tool::Line {
                properties = properties.child(div().id("arrow").cursor_pointer().child(format!("{:?}",style.arrow_kind()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.editor.set_style_value(tool, |s| s.set_arrow_kind(match s.arrow_kind() {
                            ArrowKind::None => ArrowKind::Thin, ArrowKind::Thin => ArrowKind::Thick,
                            ArrowKind::Thick => ArrowKind::Hollow, ArrowKind::Hollow => ArrowKind::None,
                        })); cx.notify();
                    })));
            }
            if matches!(tool, Tool::Marker | Tool::Mosaic | Tool::Eraser) {
                properties = properties.child(div().id("mode").cursor_pointer().child(format!("{:?}",style.mode))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.editor.set_style_value(tool, |s| s.mode = if s.mode == DrawMode::Brush { DrawMode::Rect } else { DrawMode::Brush }); cx.notify();
                    })));
            }
            if tool == Tool::Mosaic {
                properties = properties.child(div().id("effect").cursor_pointer().child(format!("{:?}",style.effect))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.editor.set_style_value(tool, |s| s.effect = if s.effect == Effect::Mosaic { Effect::Blur } else { Effect::Mosaic }); cx.notify();
                    })));
            }
        }
        let actions = div().flex().gap_3().p_3()
            .child(div().id("undo").cursor_pointer().child("撤销").on_click(cx.listener(|this, _, _, cx| { this.editor.undo(); cx.notify(); })))
            .child(div().id("redo").cursor_pointer().child("重做").on_click(cx.listener(|this, _, _, cx| { this.editor.redo(); cx.notify(); })))
            .child(div().id("sample").cursor_pointer().child("添加测试图元").on_click(cx.listener(|this, _, _, cx| {
                if let Some(tool) = this.editor.tool.filter(|t| !matches!(t, Tool::Select | Tool::Text)) {
                    let shape = pinshot_core::annotation::Shape::new(tool, vec![Point::new(30.,30.),Point::new(140.,90.)], this.editor.style(tool).clone());
                    this.editor.add(shape);
                }
                cx.notify();
            })));
        div().size_full().flex().flex_col().gap_2().p_3().bg(rgb(0xf3f5f8)).text_color(rgb(0x20242b))
            .child(toolbar).child(properties).child(actions)
            .child(div().p_4().bg(rgb(0xffffff)).rounded_md().child(format!("标注引擎测试 · {} 个对象",self.editor.shapes.len())))
            .child("交互原型：暂未接入桌面截图或画布渲染")
    }
}

impl gpui::Render for AnnotationUi {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.render(window, cx)
    }
}
