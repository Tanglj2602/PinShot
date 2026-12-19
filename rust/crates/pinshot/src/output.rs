//! The only export path for a snip. OCR consumes the same redacted pixels as copy.
use pinshot_core::{
    annotation::Shape,
    config::Config,
    geom::{Point, Rect},
    raster::Raster,
};

pub struct CaptureDocument<'a> {
    pub base: &'a Raster,
    pub shapes: &'a [Shape],
    pub selection: Rect,
    pub cursor: Option<Point>,
}

impl CaptureDocument<'_> {
    pub fn render(&self) -> Raster {
        let img = pinshot_core::render::compose_region(self.base, self.shapes, self.selection);
        if let Some(p) = self.cursor {
            if let Some(mut pm) = img.to_skia() {
                let (x, y, _, _) = self.selection.to_i32();
                crate::draw::paint_pointer(&mut pm, Point::new(p.x - x as f32, p.y - y as f32));
                if let Some(out) = crate::draw::pixmap_to_raster(&pm) {
                    return out;
                }
            }
        }
        img
    }
}

pub struct OutputService<'a>(pub &'a Config);

impl OutputService<'_> {
    pub fn save(&self, img: &Raster) -> Result<bool, String> {
        self.save_path(img).map(|path| path.is_some())
    }

    pub fn save_path(&self, img: &Raster) -> Result<Option<String>, String> {
        let Some(path) = self.pick_save_path() else {
            return Ok(None);
        };
        save_atomic(img, &path, self.0.image_quality)?;
        Ok(Some(path.to_string_lossy().into_owned()))
    }

    pub fn pick_save_path(&self) -> Option<std::path::PathBuf> {
        let cfg = self.0;
        let filename = pinshot_core::config::expand_save_filename(&cfg.save_filename_format);
        let suggested = std::path::Path::new(cfg.quick_save_folder.trim()).join(filename);
        crate::dialog::save_path(&suggested.to_string_lossy()).map(std::path::PathBuf::from)
    }

    pub fn copy(img: &Raster) -> Result<bool, String> {
        crate::clipboard::write_image(img).map(|_| true)
    }
}

/// A failed encode must leave the user's previous file intact.
pub(crate) fn save_atomic(img: &Raster, path: &std::path::Path, quality: u8) -> Result<(), String> {
    use std::{
        fs,
        sync::atomic::{AtomicU64, Ordering},
    };
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("png");
    let temp = loop {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let candidate = path.with_file_name(format!(".pinshot-{}-{id}.{ext}", std::process::id()));
        if candidate == path {
            continue;
        }
        match fs::File::create_new(&candidate) {
            Ok(_) => break candidate,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
    };
    let result = crate::dialog::save_raster(img, &temp.to_string_lossy(), quality)
        .and_then(|_| fs::rename(&temp, path).map_err(|e| e.to_string()));
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

#[cfg(any(windows, test))]
fn fresh_copy(before: u32, after: u32, current: u32, same_source: bool) -> bool {
    after != 0 && before != after && after == current && same_source
}

#[cfg(windows)]
pub fn selected_text() -> Result<String, ()> {
    use clipboard_win::{formats, raw, Clipboard};
    use std::{
        sync::Mutex,
        time::{Duration, Instant},
    };
    use windows::Win32::{
        System::DataExchange::{GetClipboardOwner, GetClipboardSequenceNumber},
        UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId},
    };
    static ACTIVE: Mutex<()> = Mutex::new(());
    let _guard = ACTIVE.try_lock().map_err(|_| ())?;
    let sequence = || unsafe { GetClipboardSequenceNumber() };
    let foreground = unsafe { GetForegroundWindow() };
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(foreground, Some(&mut pid)) };
    if pid == 0 {
        return Err(());
    }
    // Snapshot only memory-backed formats. Do not replace unknown clipboard data.
    let (before, backup) = {
        let _lock = Clipboard::new_attempts(5).map_err(|_| ())?;
        let mut backup = Vec::new();
        let formats = [
            formats::CF_UNICODETEXT,
            formats::CF_HDROP,
            formats::CF_DIBV5,
            formats::CF_DIB,
        ];
        let extra = ["PNG", "HTML Format", "Rich Text Format"]
            .into_iter()
            .filter_map(|name| raw::register_format(name).map(|id| id.get()));
        for format in formats.into_iter().chain(extra) {
            if raw::is_format_avail(format) {
                let mut bytes = Vec::new();
                if raw::get_vec(format, &mut bytes).is_ok() && !bytes.is_empty() {
                    backup.push((format, bytes));
                }
            }
        }
        if backup.is_empty() && raw::count_formats().unwrap_or(0) > 0 {
            return Err(());
        }
        (sequence(), backup)
    };
    if sequence() != before || unsafe { GetForegroundWindow() } != foreground {
        return Err(());
    }
    crate::win32::send_ctrl_c().map_err(|_| ())?;
    let deadline = Instant::now() + Duration::from_millis(900);
    while Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(15));
        let after = sequence();
        if after == before {
            continue;
        }
        // Keep the clipboard locked through validation and restoration. A later
        // copy must never be overwritten between checking the sequence and writing.
        let Ok(_lock) = Clipboard::new() else {
            continue;
        };
        let Ok(text) = clipboard_win::get::<String, _>(clipboard_win::Unicode) else {
            continue;
        };
        let owner = unsafe { GetClipboardOwner() }.map_err(|_| ())?;
        let mut source = 0;
        unsafe { GetWindowThreadProcessId(owner, Some(&mut source)) };
        let same = source == pid && unsafe { GetForegroundWindow() } == foreground;
        if !fresh_copy(before, after, sequence(), same) {
            return Err(());
        }
        raw::empty().map_err(|_| ())?;
        for (format, bytes) in &backup {
            raw::set_without_clear(*format, bytes).map_err(|_| ())?;
        }
        return if text.trim().is_empty() {
            Err(())
        } else {
            Ok(text)
        };
    }
    Err(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn failed_export_does_not_truncate_existing_file() {
        use std::fs;
        let dir = std::env::temp_dir().join(format!(
            "pinshot-export-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("photo.unsupported");
        fs::write(&path, b"previous").unwrap();
        let img = Raster::new(4, 4);
        assert!(save_atomic(&img, &path, 90).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"previous");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        let png = dir.join("photo.png");
        save_atomic(&img, &png, 90).unwrap();
        save_atomic(&Raster::new(5, 5), &png, 90).unwrap();
        assert_eq!(image::image_dimensions(png).unwrap(), (5, 5));
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn exported_region_contains_redaction_and_no_surrounding_pixels() {
        use pinshot_core::{
            annotation::{DrawMode, Style, Tool},
            color::Rgba,
        };
        let mut base = Raster::new(32, 32);
        for y in 0..32 {
            for x in 0..32 {
                base.set(x, y, Rgba::rgb((x * 8) as u8, (y * 8) as u8, 40));
            }
        }
        let shapes = [Shape::new(
            Tool::Mosaic,
            vec![Point::new(0., 0.), Point::new(31., 31.)],
            Style {
                mode: DrawMode::Rect,
                size: 6,
                ..Style::default()
            },
        )];
        let selection = Rect::new(1., 1., 15., 12.);
        let image = CaptureDocument {
            base: &base,
            shapes: &shapes,
            selection,
            cursor: None,
        }
        .render();
        assert_eq!((image.width, image.height), (15, 12));
        assert_ne!(image.get(0, 0), base.get(1, 1));
        assert_eq!(
            image,
            pinshot_core::render::compose(&base, &shapes).crop(selection)
        );
    }
    #[test]
    fn ignores_stale_concurrent_and_foreign_copies() {
        assert!(!fresh_copy(7, 7, 7, true));
        assert!(!fresh_copy(7, 8, 9, true));
        assert!(!fresh_copy(7, 8, 8, false));
        assert!(fresh_copy(7, 8, 8, true));
    }
}
