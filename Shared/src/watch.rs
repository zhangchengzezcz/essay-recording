// Notifications are hints. The scanner reconciles actual files after a quiet period.
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use std::{
    ffi::{c_char, CStr},
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

pub struct Monitor {
    _handle: RecommendedWatcher,
    last: Arc<Mutex<Option<Instant>>>,
    checked: Instant,
    pub(crate) notified: bool,
    initial: bool,
}

impl Monitor {
    pub fn start(path: &Path) -> notify::Result<Self> {
        let last = Arc::new(Mutex::new(None));
        let signal = last.clone();
        let mut handle =
            notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
                if event.is_ok_and(|e| e.kind.is_access()) {
                    return;
                }
                if let Ok(mut value) = signal.lock() {
                    *value = Some(Instant::now())
                }
            })?;
        handle.watch(path, RecursiveMode::Recursive)?;
        Ok(Self {
            _handle: handle,
            last,
            checked: Instant::now(),
            notified: false,
            initial: true,
        })
    }
    pub fn due(&mut self) -> bool {
        self.notified = false;
        let Ok(mut time) = self.last.lock() else {
            self.notified = true;
            return true;
        };
        if self.initial
            || self.checked.elapsed() >= Duration::from_secs(60)
            || time.is_some_and(|v| v.elapsed() >= Duration::from_millis(750))
        {
            self.notified = time.is_some();
            self.initial = false;
            self.checked = Instant::now();
            *time = None;
            return true;
        }
        false
    }
}

/// # Safety
/// folder must be a valid NUL-terminated UTF-8 path.
#[no_mangle]
pub unsafe extern "C" fn essay_watch_start(folder: *const c_char) -> *mut Monitor {
    let path = CStr::from_ptr(folder).to_string_lossy();
    Monitor::start(Path::new(path.as_ref()))
        .map_or(std::ptr::null_mut(), |m| Box::into_raw(Box::new(m)))
}
/// # Safety
/// handle must be null or a live, exclusively borrowed monitor.
#[no_mangle]
pub unsafe extern "C" fn essay_watch_due(handle: *mut Monitor) -> bool {
    handle.as_mut().is_some_and(Monitor::due)
}
/// # Safety
/// Use a null pointer or a monitor returned by essay_watch_start exactly once.
#[no_mangle]
pub unsafe extern "C" fn essay_watch_stop(handle: *mut Monitor) {
    if !handle.is_null() {
        drop(Box::from_raw(handle))
    }
}
