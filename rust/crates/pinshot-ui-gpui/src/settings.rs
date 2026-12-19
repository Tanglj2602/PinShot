use std::{cell::Cell, rc::Rc, sync::Arc};

use gpui::{Context, Render, Window, div, prelude::*, rgb};
use pinshot_core::Config;

pub type SettingsApply = Arc<dyn Fn(Config, Config) -> Result<Config, String> + Send + Sync>;

pub(crate) struct Settings {
    base: Config,
    draft: Config,
    apply: SettingsApply,
    open_native: Rc<Cell<bool>>,
    busy: bool,
    status: String,
}

#[derive(Clone, Copy)]
enum Field {
    Lang,
    Theme,
    Delay,
    Minimized,
    Confirm,
    Quality,
    Dim,
}

impl Field {
    fn label(self) -> &'static str {
        match self {
            Self::Lang => "语言",
            Self::Theme => "主题",
            Self::Delay => "截图延迟",
            Self::Minimized => "最小化启动",
            Self::Confirm => "跳过取消确认",
            Self::Quality => "JPEG 质量",
            Self::Dim => "遮罩透明度",
        }
    }

    fn value(self, cfg: &Config) -> String {
        let on_off = |v| if v { "开启" } else { "关闭" }.into();
        match self {
            Self::Lang => cfg.language.clone(),
            Self::Theme => cfg.theme.clone(),
            Self::Delay => format!("{} 秒", cfg.snip_delay),
            Self::Minimized => on_off(cfg.start_minimized),
            Self::Confirm => on_off(cfg.skip_abort_confirm),
            Self::Quality => format!("{}%", cfg.image_quality),
            Self::Dim => format!("{}", cfg.dim_alpha),
        }
    }

    fn change(self, cfg: &mut Config, delta: i32) {
        match self {
            Self::Lang => cfg.language = if cfg.language == "en" { "zh_CN" } else { "en" }.into(),
            Self::Theme => {
                cfg.theme = match cfg.theme.as_str() {
                    "light" => "dark",
                    "dark" => "system",
                    _ => "light",
                }
                .into()
            }
            Self::Delay => cfg.snip_delay = (cfg.snip_delay as i32 + delta).clamp(0, 60) as u32,
            Self::Minimized => cfg.start_minimized = !cfg.start_minimized,
            Self::Confirm => cfg.skip_abort_confirm = !cfg.skip_abort_confirm,
            Self::Quality => {
                cfg.image_quality = (i32::from(cfg.image_quality) + delta).clamp(1, 100) as u8
            }
            Self::Dim => cfg.dim_alpha = (i32::from(cfg.dim_alpha) + delta * 8).clamp(0, 200) as u8,
        }
    }
}

impl Settings {
    pub(crate) fn new(cfg: Config, apply: SettingsApply, open_native: Rc<Cell<bool>>) -> Self {
        Self {
            base: cfg.clone(),
            draft: cfg,
            apply,
            open_native,
            busy: false,
            status: String::new(),
        }
    }

    fn apply(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.status.clear();
        cx.notify();
        let (base, draft, apply) = (self.base.clone(), self.draft.clone(), self.apply.clone());
        let work = cx
            .background_executor()
            .spawn(async move { apply(base, draft) });
        cx.spawn(async move |view, cx| {
            let result = work.await;
            let _ = view.update(cx, |this, cx| {
                this.busy = false;
                this.status = match result {
                    Ok(cfg) => {
                        this.base = cfg.clone();
                        this.draft = cfg;
                        "设置已保存".into()
                    }
                    Err(err) => format!("未保存：{err}"),
                };
                cx.notify();
            });
        })
        .detach();
    }
}

impl Render for Settings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dark = self.draft.theme == "dark";
        let bg = if dark { 0x171620 } else { 0xf3f5f8 };
        let panel = if dark { 0x282b37 } else { 0xffffff };
        let ink = if dark { 0xe7eaf1 } else { 0x20242b };
        let mut form = div()
            .size_full()
            .flex()
            .flex_col()
            .gap_2()
            .p_5()
            .bg(rgb(bg))
            .text_color(rgb(ink))
            .child(div().text_xl().child("PinShot 设置"))
            .child("GPUI 验证版。快捷键、更新、翻译及隐私请使用完整设置。");
        for (i, field) in [
            Field::Lang,
            Field::Theme,
            Field::Delay,
            Field::Minimized,
            Field::Confirm,
            Field::Quality,
            Field::Dim,
        ]
        .into_iter()
        .enumerate()
        {
            let value = field.value(&self.draft);
            let mut controls = div().flex().items_center().gap_3();
            if matches!(field, Field::Delay | Field::Quality | Field::Dim) {
                controls =
                    controls.child(div().id(("minus", i)).cursor_pointer().child("−").on_click(
                        cx.listener(move |this, _, _, cx| {
                            if !this.busy {
                                field.change(&mut this.draft, -1);
                                cx.notify();
                            }
                        }),
                    ));
            }
            controls = controls.child(value).child(
                div()
                    .id(("next", i))
                    .cursor_pointer()
                    .child(
                        if matches!(field, Field::Delay | Field::Quality | Field::Dim) {
                            "+"
                        } else {
                            "更改"
                        },
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.busy {
                            field.change(&mut this.draft, 1);
                            cx.notify();
                        }
                    })),
            );
            form = form.child(
                div()
                    .flex()
                    .justify_between()
                    .p_2()
                    .rounded_md()
                    .bg(rgb(panel))
                    .child(field.label())
                    .child(controls),
            );
        }
        form.child(
            div()
                .flex()
                .gap_4()
                .p_2()
                .child(
                    div()
                        .id("apply")
                        .cursor_pointer()
                        .child(if self.busy { "保存中…" } else { "应用" })
                        .on_click(cx.listener(|this, _, _, cx| this.apply(cx))),
                )
                .child(
                    div()
                        .id("reset")
                        .cursor_pointer()
                        .child("撤销未保存编辑")
                        .on_click(cx.listener(|this, _, _, cx| {
                            if !this.busy {
                                this.draft = this.base.clone();
                                this.status.clear();
                                cx.notify();
                            }
                        })),
                )
                .child(
                    div()
                        .id("open-native")
                        .cursor_pointer()
                        .child("打开完整设置")
                        .on_click(cx.listener(|this, _, window, _| {
                            if !this.busy {
                                this.open_native.set(true);
                                window.remove_window();
                            }
                        })),
                ),
        )
        .child(self.status.clone())
    }
}
