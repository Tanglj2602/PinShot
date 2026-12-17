#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use gpui::{App, Bounds, Context, Window, WindowBounds, WindowOptions, div, prelude::*, px, rgb, size};
use pinshot_core::config::{self, Config};

const TABS: &[(&str, &str)] = &[("General","常规"),("Interface","外观"),("Snip","截图"),("Paste","贴图"),("Output","输出"),("Control","快捷键"),("Translate","翻译"),("Update","更新"),("Privacy","隐私"),("About","关于")];

#[derive(Clone, Copy)]
enum Field { Language, Theme, Minimized, Confirm, Delay, Restore, History, Quality, Privacy, Dim }
impl Field {
    fn change(self, c: &mut Config) {
        match self {
            Self::Language => c.language = if c.language == "en" { "zh_CN" } else { "en" }.into(),
            Self::Theme => c.theme = match c.theme.as_str() { "light" => "dark", "dark" => "system", _ => "light" }.into(),
            Self::Minimized => c.start_minimized = !c.start_minimized,
            Self::Confirm => c.skip_abort_confirm = !c.skip_abort_confirm,
            Self::Delay => c.snip_delay = match c.snip_delay { 0 => 3, 3 => 5, _ => 0 },
            Self::Restore => c.restore_session = !c.restore_session,
            Self::History => c.history_max = match c.history_max { 0 => 10, 10 => 20, 20 => 50, _ => 0 },
            Self::Quality => c.image_quality = match c.image_quality { 100 => 80, 80 => 90, _ => 100 },
            Self::Privacy => c.private_mode = !c.private_mode,
            Self::Dim => c.dim_alpha = match c.dim_alpha { 64 => 128, 128 => 192, _ => 64 },
        }
    }
}
mod settings_bridge;
mod annotation_ui;
mod text_entry;
mod capture_bridge;
// Preview settings must never copy API keys or unrelated production fields.
fn preview_config(source: &Config) -> Config {
    let mut out = Config::default();
    out.language = source.language.clone();
    out.theme = source.theme.clone();
    out.start_minimized = source.start_minimized;
    out.skip_abort_confirm = source.skip_abort_confirm;
    out.snip_delay = source.snip_delay;
    out.restore_session = source.restore_session;
    out.history_max = source.history_max;
    out.image_quality = source.image_quality;
    out.private_mode = source.private_mode;
    out.dim_alpha = source.dim_alpha;
    out
}

struct Preferences { draft: Config, saved: Config, tab: usize, status: String, live: bool }
impl Render for Preferences {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dark = self.draft.theme == "dark";
        let zh = self.draft.language.starts_with("zh");
        let tr = |en: &'static str, cn: &'static str| if zh { cn } else { en };
        let bg = if dark { 0x17191e } else { 0xf8f9fb };
        let panel = if dark { 0x20232a } else { 0xffffff };
        let ink = if dark { 0xe8eaf0 } else { 0x20242b };
        let muted = if dark { 0xa8aebc } else { 0x647083 };
        let onoff = |v: bool| if v { tr("On","开启") } else { tr("Off","关闭") }.to_string();
        let mut nav = div().flex().flex_col().w(px(176.)).p_3().gap_1().bg(rgb(panel));
        for (i, (en, cn)) in TABS.iter().enumerate() {
            nav = nav.child(div().id(("nav", i)).px_3().py_2().rounded_md()
                .bg(rgb(if i == self.tab { if dark { 0x303e59 } else { 0xe5edff } } else { panel }))
                .cursor_pointer().on_click(cx.listener(move |this, _, _, cx| { this.tab = i; cx.notify(); }))
                .child(if zh { *cn } else { *en }));
        }
        let (en, cn) = TABS[self.tab];
        let mut body = div().flex().flex_col().flex_1().p_6().gap_3()
            .child(div().text_xl().child(tr(en, cn)))
            .child(div().text_color(rgb(muted)).child(if self.live {
                tr("Experimental live settings · only edited fields are applied", "实验性正式设置 · 仅应用已修改字段")
            } else { tr("GPUI preview · separate preview file", "GPUI 预览 · 独立预览文件") }));
        let c = &self.draft;
        let rows: Vec<(&str, String, Field)> = match self.tab {
            0 => vec![(tr("Language","语言"),c.language.clone(),Field::Language),(tr("Start minimized","最小化启动"),onoff(c.start_minimized),Field::Minimized)],
            1 => vec![(tr("Theme","主题"),c.theme.clone(),Field::Theme),(tr("Dim opacity","遮罩透明度"),c.dim_alpha.to_string(),Field::Dim)],
            2 => vec![(tr("Capture delay","截图延迟"),c.snip_delay.to_string(),Field::Delay),(tr("Skip abort confirmation","跳过取消确认"),onoff(c.skip_abort_confirm),Field::Confirm),(tr("History limit","历史记录上限"),c.history_max.to_string(),Field::History)],
            3 => vec![(tr("Restore session","恢复贴图"),onoff(c.restore_session),Field::Restore)],
            4 => vec![(tr("Image quality","图像质量"),c.image_quality.to_string(),Field::Quality)],
            8 => vec![(tr("Private mode","隐私模式"),onoff(c.private_mode),Field::Privacy)],
            _ => vec![],
        };
        for (i, (label, value, field)) in rows.into_iter().enumerate() {
            body = body.child(div().flex().justify_between().items_center().p_3().rounded_md().bg(rgb(panel))
                .child(label).child(div().id(("field",i)).px_3().py_2().rounded_md().cursor_pointer()
                    .bg(rgb(if dark { 0x303e59 } else { 0xe5edff }))
                    .on_click(cx.listener(move |this, _, _, cx| { field.change(&mut this.draft); cx.notify(); })).child(value)));
        }
        if matches!(self.tab, 5|6|7) {
            body = body.child(div().text_color(rgb(muted)).child(tr("Not migrated yet; use production settings.", "尚未迁移，请使用正式版设置。")));
        }
        if self.tab == 9 {
            body = body.child(format!("PinShot {}", pinshot_core::VERSION));
        }
        let footer = div().flex().gap_3()
            .child(div().id("reset").cursor_pointer().px_3().py_2().rounded_md().bg(rgb(panel))
                .on_click(cx.listener(|this, _, _, cx| { this.draft = this.saved.clone(); this.status.clear(); cx.notify(); })).child(tr("Revert","还原")))
            .child(div().id("save-preview").cursor_pointer().px_3().py_2().rounded_md().bg(rgb(0x326de0)).text_color(rgb(0xffffff))
                .on_click(cx.listener(|this, _, _, cx| {
                    if this.live {
                        match settings_bridge::apply(&this.saved, &this.draft) {
                            Ok((saved, status)) => { this.saved = saved.clone(); this.draft = saved; this.status = status; }
                            Err(e) => this.status = e,
                        }
                    } else {
                        let path = config::config_dir().join("gpui-preview.toml");
                        let validated = preview_config(&this.draft).validate();
                        match validated.save_to(&path) {
                            Ok(()) => { this.saved = validated.clone(); this.draft = validated; this.status = "Preview saved / 预览已保存".into(); }
                            Err(e) => this.status = e.to_string(),
                        }
                    }
                    cx.notify();
                })).child(if self.live { tr("Apply","应用") } else { tr("Save preview","保存预览") }));
        body = body.child(footer).child(div().text_color(rgb(muted)).child(self.status.clone()));
        div().size_full().flex().bg(rgb(bg)).text_color(rgb(ink)).child(nav).child(body)
    }
}
fn main() {
    let capture = if let Some(exe) = std::env::args().skip_while(|a| a != "--capture-with").nth(1) {
        match capture_bridge::capture(std::path::Path::new(&exe)) {
            Ok(frame) => Some(frame),
            Err(e) => { eprintln!("{e}"); std::process::exit(1); }
        }
    } else { None };
    gpui_platform::application().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(820.), px(580.)), cx);
        let full = std::env::args().any(|arg| arg == "--fullscreen-snip");
        let capture = if full {
            if let Some(frame) = capture {
                cx.open_window(WindowOptions {
                    window_bounds: Some(WindowBounds::Fullscreen(bounds)),
                    titlebar: None,
                    ..Default::default()
                }, move |_, cx| cx.new(|_| annotation_ui::AnnotationUi::fullscreen(frame))).detach_and_log_err(cx);
                cx.activate(true);
                return;
            }
            eprintln!("--fullscreen-snip requires --capture-with <pinshot.exe>");
            cx.quit();
            return;
        } else { capture };
        if capture.is_some() || std::env::args().any(|arg| arg == "--annotation-preview") {
            cx.open_window(WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), ..Default::default() },
                move |_, cx| cx.new(|_| annotation_ui::AnnotationUi::new(capture))).detach_and_log_err(cx);
            cx.activate(true);
            return;
        }
        cx.open_window(WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), ..Default::default() },
            |_, cx| cx.new(|_| {
                let live = std::env::args().any(|arg| arg == "--live-settings");
                let path = config::config_dir().join("gpui-preview.toml");
                let result = if !live && path.exists() { Config::load_from(&path) } else { config::load() };
                let (draft, status, live) = match result {
                    Ok(cfg) => (if live { cfg } else { preview_config(&cfg) }, String::new(), live),
                    Err(e) => (Config::default(), format!("Config load failed; live editing disabled: {e}"), false),
                };
                Preferences { saved: draft.clone(), draft, tab: 0, status, live }
            })).detach_and_log_err(cx);
        cx.activate(true);
    });
}

#[cfg(test)]
mod preview_tests {
    use super::*;
    #[test]
    fn only_supported_fields_are_copied() {
        let mut source = Config::default();
        source.theme = "dark".into();
        source.quick_save_folder = "private-location".into();
        source.translate.api_key = "example-secret".into();
        let projected = preview_config(&source);
        assert_eq!(projected.theme, "dark");
        assert_eq!(projected.quick_save_folder, Config::default().quick_save_folder);
        assert_ne!(projected.translate.api_key, source.translate.api_key);
    }
}
