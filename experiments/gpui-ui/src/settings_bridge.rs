//! Apply only fields owned by the GPUI preview, preserving unrelated changes.
use pinshot_core::{config::{self, Config}, hotkey::{bindings_from_config, find_conflicts}};
use std::io::Write;

fn merge(base: &Config, draft: &Config, mut current: Config) -> Result<Config, String> {
    macro_rules! field {
        ($name:ident) => {
            if draft.$name != base.$name {
                if current.$name != base.$name && current.$name != draft.$name {
                    return Err(format!("Setting changed in another window: {}", stringify!($name)));
                }
                current.$name = draft.$name.clone();
            }
        };
    }
    field!(language);
    field!(theme);
    field!(start_minimized);
    field!(skip_abort_confirm);
    field!(snip_delay);
    field!(restore_session);
    field!(history_max);
    field!(image_quality);
    field!(private_mode);
    field!(dim_alpha);
    let current = current.validate();
    if !find_conflicts(&bindings_from_config(&current)).is_empty() {
        return Err("Conflicting hotkeys; resolve them in existing settings first.".into());
    }
    Ok(current)
}

pub fn apply(base: &Config, draft: &Config) -> Result<(Config, String), String> {
    let latest = config::load().map_err(|e| e.to_string())?;
    let updated = merge(base, draft, latest.clone())?;
    if updated != latest {
        config::save(&updated).map_err(|e| e.to_string())?;
    }
    let status = match reload() {
        Ok(()) => "Saved; reload requested / 已保存，已请求重新加载".into(),
        Err(_) => "Saved; restart PinShot to apply / 已保存，请重启 PinShot 生效".into(),
    };
    Ok((updated, status))
}

#[cfg(windows)]
fn reload() -> std::io::Result<()> {
    let mut pipe = std::fs::OpenOptions::new().read(true).write(true)
        .open(r"\\.\pipe\PinShotIpc")?;
    pipe.write_all(br#"{"cmd":"reload-settings"}"#)?;
    Ok(())
}

#[cfg(not(windows))]
fn reload() -> std::io::Result<()> {
    Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "Windows IPC only"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unrelated_changes_survive() {
        let base = Config::default();
        let mut draft = base.clone();
        draft.theme = "dark".into();
        let mut current = base.clone();
        current.quick_save_folder = "another-folder".into();
        let merged = merge(&base, &draft, current).unwrap();
        assert_eq!(merged.theme, "dark");
        assert_eq!(merged.quick_save_folder, "another-folder");
    }

    #[test]
    fn concurrent_edit_of_same_field_is_rejected() {
        let mut base = Config::default();
        base.theme = "system".into();
        let mut draft = base.clone();
        draft.theme = "dark".into();
        let mut current = base.clone();
        current.theme = "light".into();
        assert!(merge(&base, &draft, current).is_err());
    }
}
