use gpui::{App, Bounds, Context, Window, WindowBounds, WindowOptions, div, prelude::*, px, rgb, size};
use pinshot_core::config::{self, Config};

const TABS: &[&str] = &["General", "Interface", "Snip", "Paste", "Output", "Control", "Translate", "Update", "Privacy", "About"];

struct Preferences {
    config: Config,
    tab: usize,
}

impl Render for Preferences {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dark = self.config.theme == "dark";
        let bg = if dark { 0x17191e } else { 0xf8f9fb };
        let panel = if dark { 0x20232a } else { 0xffffff };
        let ink = if dark { 0xe8eaf0 } else { 0x20242b };
        let muted = if dark { 0xa8aebc } else { 0x647083 };
        let mut nav = div().flex().flex_col().w(px(176.)).p_3().gap_1().bg(rgb(panel));
        for (i, title) in TABS.iter().enumerate() {
            nav = nav.child(div().id(("nav", i)).px_3().py_2().rounded_md()
                .bg(rgb(if i == self.tab { if dark { 0x303e59 } else { 0xe5edff } } else { panel }))
                .cursor_pointer().on_click(cx.listener(move |this, _, _, cx| {
                    this.tab = i;
                    cx.notify();
                })).child(*title));
        }
        let mut body = div().flex().flex_col().flex_1().p_6().gap_3()
            .child(div().text_xl().child(TABS[self.tab]))
            .child(div().text_color(rgb(muted)).child("PinShot · GPUI interface preview"));
        if self.tab == 0 || self.tab == 1 {
            body = body.child(div().p_3().rounded_md().bg(rgb(panel)).child(format!("Language: {}", self.config.language)))
                .child(div().p_3().rounded_md().bg(rgb(panel)).child(format!("Theme: {}", self.config.theme)))
                .child(div().p_3().rounded_md().bg(rgb(panel)).child(format!("Launch at login: {}", self.config.run_at_login)));
        } else {
            body = body.child(div().p_3().rounded_md().bg(rgb(panel)).child("This page is not migrated yet."));
        }
        div().size_full().flex().bg(rgb(bg)).text_color(rgb(ink)).child(nav).child(body)
    }
}

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(820.), px(580.)), cx);
        cx.open_window(WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            ..Default::default()
        }, |_, cx| cx.new(|_| Preferences { config: config::load().unwrap_or_default(), tab: 0 }))
        .expect("open PinShot GPUI preview");
        cx.activate(true);
    });
}
