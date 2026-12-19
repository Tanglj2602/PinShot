//! GPUI single-line annotation entry, including the platform IME contract.
//! Text remains a draft until the parent explicitly places the annotation.
use gpui::{
    Bounds, Context, ElementInputHandler, EntityInputHandler, FocusHandle, MouseButton, Pixels,
    ShapedLine, SharedString, TextRun, UTF16Selection, Window, canvas, div, point, prelude::*, px,
    rgb, size,
};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

fn byte_offset(text: &str, units: usize) -> usize {
    let mut count = 0;
    for (byte, ch) in text.char_indices() {
        if count + ch.len_utf16() > units {
            return byte;
        }
        count += ch.len_utf16();
    }
    text.len()
}
fn utf16_offset(text: &str, byte: usize) -> usize {
    text[..byte.min(text.len())].encode_utf16().count()
}
fn byte_range(text: &str, range: Range<usize>) -> Range<usize> {
    let a = byte_offset(text, range.start);
    let b = byte_offset(text, range.end);
    a.min(b)..a.max(b)
}
fn unit_range(text: &str, range: &Range<usize>) -> Range<usize> {
    utf16_offset(text, range.start)..utf16_offset(text, range.end)
}

pub struct TextEntry {
    focus: FocusHandle,
    text: String,
    selection: Range<usize>,
    anchor: usize,
    marked: Option<Range<usize>>,
    layout: Option<ShapedLine>,
    bounds: Option<Bounds<Pixels>>,
}
impl TextEntry {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
            text: String::new(),
            selection: 0..0,
            anchor: 0,
            marked: None,
            layout: None,
            bounds: None,
        }
    }
    pub fn focus(&self) -> FocusHandle {
        self.focus.clone()
    }
    pub fn text(&self) -> &str {
        &self.text
    }
    pub fn composing(&self) -> bool {
        self.marked.is_some()
    }

    fn cursor(&self) -> usize {
        if self.anchor == self.selection.end {
            self.selection.start
        } else {
            self.selection.end
        }
    }
    fn set_cursor(&mut self, byte: usize, extend: bool, window: &Window, cx: &mut Context<Self>) {
        if !extend {
            self.anchor = byte;
        }
        self.selection = self.anchor.min(byte)..self.anchor.max(byte);
        window.notify_text_selection_changed(&self.focus);
        cx.notify();
    }
    fn replace(&mut self, range: Option<Range<usize>>, text: &str) -> Range<usize> {
        let range = range
            .map(|r| byte_range(&self.text, r))
            .or(self.marked.clone())
            .unwrap_or(self.selection.clone());
        // This entry is single line; preserve Unicode while removing controls.
        let insert: String = text
            .chars()
            .map(|c| {
                if c == '\n' || c == '\r' || c == '\t' {
                    ' '
                } else {
                    c
                }
            })
            .filter(|c| !c.is_control())
            .collect();
        let start = range.start;
        self.text.replace_range(range, &insert);
        let end = start + insert.len();
        self.anchor = end;
        self.selection = end..end;
        self.marked = None;
        self.layout = None;
        start..end
    }
    fn changed(&self, window: &Window, cx: &mut Context<Self>) {
        window.notify_text_input_changed(&self.focus);
        cx.notify();
    }
    fn prev(&self, offset: usize) -> usize {
        self.text
            .grapheme_indices(true)
            .rev()
            .find(|(i, _)| *i < offset)
            .map(|(i, _)| i)
            .unwrap_or(0)
    }
    fn next(&self, offset: usize) -> usize {
        self.text
            .grapheme_indices(true)
            .find(|(i, _)| *i > offset)
            .map(|(i, _)| i)
            .unwrap_or(self.text.len())
    }
    fn key(&mut self, event: &gpui::KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // The platform owns keys while an IME composition is active.
        if self.composing() {
            return;
        }
        let k = &event.keystroke;
        let shift = k.modifiers.shift;
        let cursor = self.cursor();
        if k.modifiers.control {
            match k.key.as_str() {
                "a" => {
                    self.anchor = 0;
                    self.set_cursor(self.text.len(), true, window, cx);
                }
                "c" | "x" => {
                    if !self.selection.is_empty() {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                            self.text[self.selection.clone()].to_string(),
                        ));
                        if k.key == "x" {
                            self.replace(None, "");
                            self.changed(window, cx);
                        }
                    }
                }
                "v" => {
                    if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                        self.replace(None, &text);
                        self.changed(window, cx);
                    }
                }
                _ => return,
            }
        } else {
            match k.key.as_str() {
                "left" => self.set_cursor(
                    if !shift && !self.selection.is_empty() {
                        self.selection.start
                    } else {
                        self.prev(cursor)
                    },
                    shift,
                    window,
                    cx,
                ),
                "right" => self.set_cursor(
                    if !shift && !self.selection.is_empty() {
                        self.selection.end
                    } else {
                        self.next(cursor)
                    },
                    shift,
                    window,
                    cx,
                ),
                "home" => self.set_cursor(0, shift, window, cx),
                "end" => self.set_cursor(self.text.len(), shift, window, cx),
                "backspace" | "delete" => {
                    if self.selection.is_empty() {
                        self.selection = if k.key == "backspace" {
                            self.prev(cursor)..cursor
                        } else {
                            cursor..self.next(cursor)
                        };
                    }
                    self.replace(None, "");
                    self.changed(window, cx);
                }
                _ => return,
            }
        }
        window.prevent_default();
        cx.stop_propagation();
    }
}

impl EntityInputHandler for TextEntry {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = byte_range(&self.text, range);
        *actual = Some(unit_range(&self.text, &range));
        Some(self.text[range].to_string())
    }
    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: unit_range(&self.text, &self.selection),
            reversed: self.anchor == self.selection.end && !self.selection.is_empty(),
        })
    }
    fn set_selected_text_range(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.selection = byte_range(&self.text, range);
        self.anchor = self.selection.start;
        window.notify_text_selection_changed(&self.focus);
        cx.notify();
    }
    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.text.encode_utf16().count())
    }
    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked.as_ref().map(|r| unit_range(&self.text, r))
    }
    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        self.changed(window, cx);
    }
    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.replace(range, text);
        self.changed(window, cx);
    }
    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let inserted = self.replace(range, text);
        let start = utf16_offset(&self.text, inserted.start);
        let len = self.text[inserted.clone()].encode_utf16().count();
        self.marked = (!inserted.is_empty()).then_some(inserted.clone());
        if let Some(r) = selected {
            self.selection =
                byte_range(&self.text, start + r.start.min(len)..start + r.end.min(len));
            self.anchor = self.selection.start;
        }
        self.changed(window, cx);
    }
    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let line = self.layout.as_ref()?;
        let range = byte_range(&self.text, range);
        Some(Bounds::from_corners(
            point(bounds.left() + line.x_for_index(range.start), bounds.top()),
            point(
                bounds.left()
                    + line
                        .x_for_index(range.end)
                        .max(line.x_for_index(range.start) + px(1.)),
                bounds.bottom(),
            ),
        ))
    }
    fn selection_bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Bounds<Pixels>> {
        self.bounds_for_range(range, bounds, window, cx)
            .into_iter()
            .collect()
    }
    fn character_index_for_point(
        &mut self,
        p: gpui::Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let line = self.layout.as_ref()?;
        let bounds = self.bounds?;
        Some(utf16_offset(
            &self.text,
            line.closest_index_for_x(p.x - bounds.left()),
        ))
    }
}

impl gpui::Render for TextEntry {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let text: SharedString = self.text.clone().into();
        let selected = self.selection.clone();
        let marked = self.marked.clone();
        let cursor = self.cursor();
        let focus = self.focus.clone();
        let entity = cx.entity();
        div()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &gpui::MouseDownEvent, window, cx| {
                    window.focus(&this.focus, cx);
                    if let (Some(line), Some(bounds)) = (&this.layout, this.bounds) {
                        let byte = line.closest_index_for_x(event.position.x - bounds.left());
                        this.set_cursor(byte, event.modifiers.shift, window, cx);
                    }
                }),
            )
            .w_full()
            .h(px(34.))
            .px_2()
            .bg(rgb(0xffffff))
            .border_1()
            .border_color(rgb(0x3276ee))
            .child(
                canvas(
                    move |_, window, _| {
                        let style = window.text_style();
                        let run = TextRun {
                            len: text.len(),
                            font: style.font(),
                            color: rgb(0x20242b).into(),
                            background_color: None,
                            underline: None,
                            strikethrough: None,
                        };
                        let runs = if let Some(m) = marked {
                            vec![
                                TextRun {
                                    len: m.start,
                                    ..run.clone()
                                },
                                TextRun {
                                    len: m.end - m.start,
                                    underline: Some(gpui::UnderlineStyle {
                                        color: Some(rgb(0x3276ee).into()),
                                        thickness: px(1.),
                                        wavy: false,
                                    }),
                                    ..run.clone()
                                },
                                TextRun {
                                    len: text.len() - m.end,
                                    ..run
                                },
                            ]
                            .into_iter()
                            .filter(|r| r.len > 0)
                            .collect::<Vec<_>>()
                        } else {
                            vec![run]
                        };
                        window.text_system().shape_line(text, px(16.), &runs, None)
                    },
                    move |bounds, line, window, cx| {
                        window.handle_input(
                            &focus,
                            ElementInputHandler::new(bounds, entity.clone()),
                            cx,
                        );
                        if !selected.is_empty() {
                            let x = bounds.left() + line.x_for_index(selected.start);
                            let w =
                                line.x_for_index(selected.end) - line.x_for_index(selected.start);
                            window.paint_quad(gpui::fill(
                                Bounds::new(point(x, bounds.top()), size(w, bounds.size.height)),
                                rgb(0xadd0ff),
                            ));
                        }
                        let _ = line.paint(
                            bounds.origin,
                            bounds.size.height,
                            gpui::TextAlign::Left,
                            None,
                            window,
                            cx,
                        );
                        if focus.is_focused(window) && selected.is_empty() {
                            let x = bounds.left() + line.x_for_index(cursor);
                            window.paint_quad(gpui::fill(
                                Bounds::new(point(x, bounds.top() + px(5.)), size(px(1.), px(23.))),
                                rgb(0x2563eb),
                            ));
                        }
                        entity.update(cx, |entry, _| {
                            entry.layout = Some(line);
                            entry.bounds = Some(bounds);
                        });
                    },
                )
                .size_full(),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn utf16_offsets_never_split_unicode() {
        let s = "A中😀B";
        assert_eq!(byte_offset(s, 2), 4);
        assert_eq!(byte_offset(s, 3), 4);
        assert_eq!(byte_offset(s, 4), 8);
        assert_eq!(utf16_offset(s, 8), 4);
        assert_eq!(byte_range(s, 1..4), 1..8);
    }
}
