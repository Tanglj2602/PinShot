//! Serialize disk updates. A manifest is published only after all of its images exist.
use super::encode_png;
use pinshot_core::{
    config::data_dir,
    history::{HistoryFile, SnipHistory},
    raster::Raster,
    session::{session_path, PinSnapshot, SessionFile},
};
use std::{
    fs,
    io::{self, Write},
    path::Path,
    sync::{mpsc, Arc, Weak},
    thread,
};

type Pins = Vec<(PinSnapshot, Arc<Raster>)>;
type Cache = Vec<(Weak<Raster>, String)>;

enum Job {
    Pins(Vec<String>, Pins),
    History(SnipHistory, bool, mpsc::Sender<SnipHistory>),
    Flush(mpsc::Sender<()>),
}

pub(super) struct PersistenceService(mpsc::SyncSender<Job>);

impl Default for PersistenceService {
    fn default() -> Self {
        let (tx, rx) = mpsc::sync_channel(3);
        thread::spawn(move || {
            let mut cache = Cache::new();
            let dir = data_dir();
            for job in rx {
                match job {
                    Job::Pins(groups, pins) => {
                        if let Err(e) = save_session(&dir, groups, pins, &mut cache) {
                            crate::logutil::error(&format!("session save: {e}"));
                        }
                    }
                    Job::History(mut history, full, done) => {
                        if let Err(e) = save_history(&mut history, &dir, full) {
                            crate::logutil::error(&format!("history save: {e}"));
                        } else {
                            history.evict_pixels();
                        }
                        let _ = done.send(history);
                    }
                    Job::Flush(done) => {
                        let _ = done.send(());
                    }
                }
            }
        });
        Self(tx)
    }
}

impl PersistenceService {
    pub(super) fn session(&self, groups: Vec<String>, pins: Pins) {
        if self.0.send(Job::Pins(groups, pins)).is_err() {
            crate::logutil::error("session worker stopped");
        }
    }
    pub(super) fn history(&self, history: SnipHistory, full: bool) -> mpsc::Receiver<SnipHistory> {
        let (tx, rx) = mpsc::channel();
        if self.0.send(Job::History(history, full, tx)).is_err() {
            crate::logutil::error("history worker stopped");
        }
        rx
    }
    pub(super) fn flush(&self) {
        let (tx, rx) = mpsc::channel();
        if self.0.send(Job::Flush(tx)).is_ok() {
            let _ = rx.recv();
        }
    }
}

fn save_session(data: &Path, groups: Vec<String>, pins: Pins, cache: &mut Cache) -> io::Result<()> {
    let dir = data.join("session");
    fs::create_dir_all(&dir)?;
    let mut next = Cache::new();
    let mut manifest = SessionFile {
        groups,
        pins: Vec::new(),
    };
    let mut slot = 0u64;
    for (mut pin, image) in pins {
        let key = Arc::downgrade(&image);
        if let Some((_, name)) = cache
            .iter()
            .find(|(old, name)| old.ptr_eq(&key) && dir.join(name).is_file())
        {
            pin.file = name.clone();
        } else {
            let bytes = encode_png(&image);
            if bytes.is_empty() {
                return Err(io::Error::other("pin encoding failed"));
            }
            loop {
                let name = format!("pin-{slot:03}.png");
                slot += 1;
                match fs::File::create_new(dir.join(&name)) {
                    Ok(mut file) => {
                        file.write_all(&bytes)?;
                        file.sync_all()?;
                        pin.file = name;
                        break;
                    }
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                    Err(e) => return Err(e),
                }
            }
        }
        next.push((key, pin.file.clone()));
        manifest.pins.push(pin);
    }
    let path = session_path(data);
    let tmp = path.with_extension("toml.tmp");
    fs::write(&tmp, manifest.to_toml().map_err(io::Error::other)?)?;
    fs::rename(tmp, path)?;
    *cache = next;
    for item in fs::read_dir(dir)? {
        let item = item?;
        let name = item.file_name();
        let Some(name) = name.to_str() else { continue };
        if numbered(name, "pin-") && !manifest.pins.iter().any(|p| p.file == name) {
            fs::remove_file(item.path())?;
        }
    }
    Ok(())
}

pub(super) fn numbered(name: &str, prefix: &str) -> bool {
    name.strip_prefix(prefix)
        .and_then(|s| s.strip_suffix(".png"))
        .is_some_and(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_generation_does_not_replace_images_and_metadata_updates_reuse_pixels() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("pinshot-session-{}-{nonce}", std::process::id()));
        let mut cache = Cache::new();
        let mut pin = PinSnapshot {
            file: String::new(),
            x: 1,
            y: 1,
            scale: 1.,
            opacity: 1.,
            group: "test".into(),
            shapes: vec![],
            shadow: false,
            thumb: false,
        };
        let image = Arc::new(Raster::new(8, 8));
        save_session(&dir, vec![], vec![(pin.clone(), image.clone())], &mut cache).unwrap();
        let first = SessionFile::load(&dir).unwrap().pins[0].file.clone();
        let path = dir.join("session").join(&first);
        let original = fs::read(&path).unwrap();
        pin.x = 45;
        save_session(&dir, vec![], vec![(pin.clone(), image.clone())], &mut cache).unwrap();
        let saved = SessionFile::load(&dir).unwrap();
        assert_eq!(saved.pins[0].file, first);
        assert_eq!(saved.pins[0].x, 45);
        let bad = vec![
            (pin.clone(), Arc::new(Raster::new(4, 4))),
            (pin, Arc::new(Raster::new(0, 0))),
        ];
        assert!(save_session(&dir, vec![], bad, &mut cache).is_err());
        assert_eq!(SessionFile::load(&dir).unwrap(), saved);
        assert_eq!(fs::read(&path).unwrap(), original);
        let user = dir.join("session/notes.png");
        fs::write(&user, b"user").unwrap();
        save_session(&dir, vec![], vec![], &mut cache).unwrap();
        assert!(!path.exists());
        assert!(user.exists());
        fs::remove_dir_all(dir).unwrap();
    }
}

pub(super) fn save_history(
    history: &mut SnipHistory,
    data: &Path,
    full: bool,
) -> std::io::Result<()> {
    use std::fs;
    use std::io::{Error, ErrorKind, Write};

    let dir = HistoryFile::dir(data);
    fs::create_dir_all(&dir)?;
    let mut names = Vec::with_capacity(history.entries.len());
    let mut slot = 0;
    for entry in &mut history.entries {
        if let Some(path) = &entry.disk {
            if path.parent() == Some(dir.as_path()) && path.is_file() {
                names.push(path.file_name().unwrap().to_string_lossy().into_owned());
                continue;
            }
        }
        if !entry.resident() {
            return Err(Error::new(ErrorKind::NotFound, "history image unavailable"));
        }
        let png = encode_png(&entry.image);
        if png.is_empty() {
            return Err(Error::other("history PNG encoding failed"));
        }
        loop {
            let prefix = if full { "hist" } else { "crop" };
            let name = format!("{prefix}-{slot:03}.png");
            slot += 1;
            let path = dir.join(&name);
            match fs::File::create_new(&path) {
                Ok(mut file) => {
                    file.write_all(&png)?;
                    entry.disk = Some(path);
                    names.push(name);
                    break;
                }
                Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
    }

    // Publish the new manifest before reclaiming any image used by the old one.
    let manifest = HistoryFile::path(data);
    let temp = manifest.with_extension("toml.tmp");
    fs::write(
        &temp,
        history.to_file(&names).to_toml().map_err(Error::other)?,
    )?;
    fs::rename(temp, manifest)?;
    for item in fs::read_dir(dir)?.flatten() {
        let name = item.file_name();
        let Some(name) = name.to_str() else { continue };
        let managed = numbered(name, "hist-") || numbered(name, "crop-");
        if managed && !names.iter().any(|keep| keep == name) {
            fs::remove_file(item.path())?;
        }
    }
    Ok(())
}
