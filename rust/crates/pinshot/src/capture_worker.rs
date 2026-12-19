//! Windows capture owns its DXGI resources on one worker thread. The UI owns
//! the deadline and always checks the session id before accepting a frame.

use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::{self, RecvTimeoutError, SyncSender},
    Arc,
};
use std::time::{Duration, Instant};

use winit::event_loop::EventLoopProxy;

use crate::{capture::Capture, event::AppEvent, snip_session::SessionId};

pub(crate) const DEADLINE: Duration = Duration::from_secs(8);
const IDLE_RELEASE: Duration = Duration::from_secs(15);

struct Job {
    id: SessionId,
    fresh: bool,
    dump: bool,
}

pub(crate) struct CaptureWorker {
    tx: SyncSender<Job>,
    busy: Arc<AtomicBool>,
}

impl CaptureWorker {
    pub(crate) fn start(proxy: EventLoopProxy<AppEvent>) -> std::io::Result<Self> {
        let (tx, rx) = mpsc::sync_channel::<Job>(1);
        let busy = Arc::new(AtomicBool::new(false));
        let occupied = Arc::clone(&busy);
        std::thread::Builder::new()
            .name("pinshot-capture".into())
            .spawn(move || {
                let _ = Capture::prefetch();
                loop {
                    let job = match rx.recv_timeout(IDLE_RELEASE) {
                        Ok(job) => job,
                        Err(RecvTimeoutError::Timeout) => {
                            Capture::release_idle();
                            match rx.recv() {
                                Ok(job) => job,
                                Err(_) => break,
                            }
                        }
                        Err(RecvTimeoutError::Disconnected) => break,
                    };
                    let start = Instant::now();
                    let result = if job.fresh {
                        Capture::grab_fresh(job.dump)
                    } else {
                        Capture::grab(job.dump)
                    };
                    occupied.store(false, Ordering::Release);
                    let backend = result.as_ref().map_or("none", |c| c.backend.as_str());
                    crate::logutil::log(&format!(
                        "snip {:?} capture backend={backend} elapsed_ms={}",
                        job.id,
                        start.elapsed().as_millis()
                    ));
                    if proxy
                        .send_event(AppEvent::CaptureDone(job.id, result))
                        .is_err()
                    {
                        break;
                    }
                }
            })?;
        Ok(Self { tx, busy })
    }

    pub(crate) fn request(&self, id: SessionId, fresh: bool, dump: bool) -> Result<(), String> {
        if self.busy.swap(true, Ordering::AcqRel) {
            return Err("previous capture is still running".into());
        }
        self.tx.try_send(Job { id, fresh, dump }).map_err(|err| {
            self.busy.store(false, Ordering::Release);
            format!("capture worker unavailable: {err}")
        })
    }
}
