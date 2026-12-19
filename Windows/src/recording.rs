use super::privacy::Privacy;
use super::*;
use std::sync::{
    atomic::{AtomicU64, Ordering},
    mpsc::{sync_channel, Receiver, SyncSender, TryRecvError},
    Arc,
};

struct Request {
    generation: u64,
    targets: Vec<String>,
    privacy: Privacy,
    automatic: bool,
    project: String,
    session: Option<String>,
}
struct Response {
    request: Request,
    time: String,
    images: Vec<Result<Vec<u8>, String>>,
}
#[derive(Default)]
pub(super) struct Worker {
    generation: Arc<AtomicU64>,
    channels: Option<(SyncSender<Request>, Receiver<Response>)>,
    pending: Option<Instant>,
}
impl Worker {
    pub fn invalidate(&mut self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
    }
    fn launch(&mut self) {
        let (sender, requests) = sync_channel::<Request>(1);
        let (output, results) = sync_channel::<Response>(1);
        let current = self.generation.clone();
        std::thread::spawn(move || {
            let mut generation = None;
            while let Ok(request) = requests.recv() {
                if generation != Some(request.generation) {
                    unsafe {
                        reset_samples();
                    }
                    generation = Some(request.generation);
                }
                let time = now();
                let mut images = Vec::new();
                for target in &request.targets {
                    if current.load(Ordering::SeqCst) != request.generation {
                        break;
                    }
                    images.push(request.privacy.snapshot(target, request.automatic));
                }
                if output
                    .send(Response {
                        request,
                        time,
                        images,
                    })
                    .is_err()
                {
                    break;
                }
            }
        });
        self.channels = Some((sender, results));
    }
}
impl App {
    pub(super) fn cancel_capture(&mut self) {
        self.capture_worker.invalidate();
    }
    pub(super) fn capture(&mut self, u: Ui, automatic: bool) {
        if self.files_only || self.paused {
            return;
        }
        let targets = match self.targets(u) {
            Ok(targets) if !targets.is_empty() => targets,
            _ => {
                self.pause(u, "请选择录制范围");
                u.set(ID_EXPORT_STATUS, "请选择显示器或窗口。");
                return;
            }
        };
        let p = &self.projects[self.selected];
        let worker = &mut self.capture_worker;
        self.next = Some(Instant::now() + Duration::from_secs(p.interval_seconds()));
        if worker.pending.is_some() {
            u.set(ID_EXPORT_STATUS, "正在读取上一个画面。");
            return;
        }
        if worker.channels.is_none() {
            worker.launch();
        }
        let request = Request {
            generation: worker.generation.load(Ordering::SeqCst),
            project: p.id.clone(),
            session: self.session.clone(),
            privacy: self.privacy.clone(),
            automatic,
            targets,
        };
        if worker
            .channels
            .as_ref()
            .is_some_and(|(sender, _)| sender.try_send(request).is_ok())
        {
            worker.pending = Some(Instant::now());
        } else {
            worker.channels = None;
            self.pause(u, "录制线程已停止，请重新选择录制目标。");
        }
    }
    pub(super) fn finish_capture(&mut self, u: Ui) {
        let worker = &mut self.capture_worker;
        let Some(started) = worker.pending else {
            return;
        };
        let Some((_, receiver)) = &worker.channels else {
            return;
        };
        match receiver.try_recv() {
            Ok(result) => {
                worker.pending = None;
                if worker.generation.load(Ordering::SeqCst) != result.request.generation
                    || self.paused
                    || self.files_only
                    || self.session != result.request.session
                    || self
                        .projects
                        .get(self.selected)
                        .is_none_or(|p| p.archived || p.id != result.request.project)
                {
                    return;
                }
                let mut saved = false;
                for frame in result.images {
                    let outcome = match frame {
                        Err(message) if message == "#skip" => {
                            self.event(u, "capture.skipped", "");
                            continue;
                        }
                        Err(message) if message == "#excluded" => {
                            self.event(u, "capture.excluded", "");
                            u.set(ID_EXPORT_STATUS, "已跳过画面，排除的应用仍有可见窗口。");
                            continue;
                        }
                        Err(e) => Err(e),
                        Ok(data) => self.projects[self.selected]
                            .store_frame(&data, result.time.clone(), self.session.clone())
                            .map_err(|e| e.to_string()),
                    };
                    if let Err(e) = outcome {
                        self.event(u, "capture.failed", "未保存画面");
                        self.pause(u, "截图失败");
                        u.set(ID_EXPORT_STATUS, &e);
                        break;
                    }
                    saved = true;
                }
                if saved {
                    self.projects[self.selected].updated_at = Some(now());
                    self.refresh_sidebar(u);
                    let last = self.projects[self.selected].frames.len().saturating_sub(1);
                    self.frames(u, last);
                }
            }
            Err(TryRecvError::Disconnected) => {
                worker.pending = None;
                worker.channels = None;
                self.pause(u, "录制线程已停止。");
            }
            Err(TryRecvError::Empty) => {
                if started.elapsed() > Duration::from_secs(12) && self.running && !self.paused {
                    self.pause(u, "目标窗口响应超时，已丢弃本次画面。");
                }
            }
        }
    }

    pub(super) fn poll(&mut self, u: Ui, stop: bool) {
        let p = &mut self.projects[self.selected];
        let mut counts = [0; 4];
        if self.track_input {
            unsafe { telemetry(if stop { 2 } else { 0 }, counts.as_mut_ptr()) }
        }
        for (a, b) in p.counts.iter_mut().zip(counts) {
            *a += b
        }
        let last = self.last.get_or_insert_with(Instant::now);
        let delta = last.elapsed().as_secs();
        *last += Duration::from_secs(delta);
        p.seconds += delta;
        if self.track_input {
            p.tracked_seconds += delta;
        }
        if !self.files_only && self.privacy.apps && delta > 0 {
            let name = unsafe { read(foreground()) };
            if !name.is_empty() {
                *p.apps.entry(name).or_default() += delta;
            }
        }
        if stop || p.seconds.is_multiple_of(10) && delta > 0 {
            self.save(u);
        }
    }
    pub(super) fn pause(&mut self, u: Ui, reason: &str) {
        if !self.running || self.paused {
            return;
        }
        self.cancel_capture();
        self.history.next = None;
        self.poll(u, true);
        self.paused = true;
        self.event(u, "session.paused", reason);
        u.set(ID_PAUSE_RECORDING, "继续");
        if !reason.is_empty() {
            u.set(ID_EXPORT_STATUS, reason);
        }
        self.status(u);
    }
    pub(super) fn stop(&mut self, u: Ui) {
        self.cancel_capture();
        if self.running && !self.paused {
            self.poll(u, true);
        }
        if self.running {
            self.event(u, "session.ended", "");
        }
        self.session = None;
        self.running = false;
        self.files_only = false;
        self.paused = false;
        u.set(ID_PAUSE_RECORDING, "暂停");
        self.refresh_sidebar(u);
        self.refresh_rows(u);
        self.status(u);
    }
    pub(super) fn tick(&mut self, u: Ui) {
        self.finish_capture(u);
        self.history_tick(u);
        if self.job.as_ref().is_some_and(|j| j.is_finished()) {
            match self.job.take().unwrap().join() {
                Ok(Ok(p)) => {
                    u.set(ID_EXPORT_STATUS, "导出完成");
                    let _ = std::process::Command::new("explorer.exe").arg(p).spawn();
                }
                Ok(Err(e)) => u.error(&e),
                Err(_) => u.error("导出失败"),
            }
        }
        if self.running && !self.paused {
            self.poll(u, false);
            if !self.files_only && self.next.is_some_and(|v| Instant::now() >= v) {
                self.capture(u, true);
            }
            self.update_metrics(u);
        }
    }
}
