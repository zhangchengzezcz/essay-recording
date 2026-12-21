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
    images: Vec<Result<privacy::Snapshot, String>>,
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
    pub fn pending(&self) -> bool {
        self.pending.is_some()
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
    pub(super) fn capture(&mut self, automatic: bool) {
        if self.files_only || self.paused {
            return;
        }
        let targets = match self.targets() {
            Ok(targets) if !targets.is_empty() => targets,
            _ => {
                self.pause("请选择录制范围");
                self.message("请选择显示器或窗口。");
                return;
            }
        };
        let p = &self.projects[self.selected];
        let worker = &mut self.capture_worker;
        self.next = Some(Instant::now() + Duration::from_secs(p.interval_seconds()));
        if worker.pending.is_some() {
            self.message("正在读取上一个画面。");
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
            self.pause("录制线程已停止，请重新选择录制目标。");
        }
    }
    pub(super) fn finish_capture(&mut self) {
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
                self.redraw = true;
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
                for (target, frame) in result.request.targets.iter().zip(result.images) {
                    // Store the monitor label only. A window title may contain private filenames.
                    let label = self
                        .targets
                        .screens
                        .iter()
                        .find(|(id, _)| id == target)
                        .map(|(_, label)| label.clone());
                    let outcome = match frame {
                        Err(message) if message == "#skip" => {
                            self.event("capture.skipped", "");
                            continue;
                        }
                        Err(message) if message == "#excluded" => {
                            self.event("capture.excluded", "");
                            self.message("已跳过画面，排除的应用仍有可见窗口。");
                            continue;
                        }
                        Err(e) => Err(e),
                        Ok(data) => self.projects[self.selected]
                            .store_frame(
                                &data.data,
                                data.size,
                                label,
                                result.time.clone(),
                                self.session.clone(),
                            )
                            .map_err(|e| e.to_string()),
                    };
                    if let Err(e) = outcome {
                        self.event("capture.failed", "未保存画面");
                        self.pause("截图失败");
                        self.message(&e);
                        break;
                    }
                    saved = true;
                }
                if saved {
                    self.projects[self.selected].updated_at = Some(now());
                    self.timeline_rows();
                    self.changed();
                }
            }
            Err(TryRecvError::Disconnected) => {
                worker.pending = None;
                worker.channels = None;
                self.pause("录制线程已停止。");
            }
            Err(TryRecvError::Empty) => {
                if started.elapsed() > Duration::from_secs(12) && self.running && !self.paused {
                    self.pause("目标窗口响应超时，已丢弃本次画面。");
                }
            }
        }
    }

    pub(super) fn poll(&mut self, stop: bool) {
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
            self.save();
        }
    }
    pub(super) fn pause(&mut self, reason: &str) {
        if !self.running || self.paused {
            return;
        }
        self.cancel_capture();
        self.history.next = None;
        self.poll(true);
        self.finish_ai();
        self.paused = true;
        self.event("session.paused", reason);
        if !reason.is_empty() {
            self.message(reason);
        }
        self.changed();
    }
    pub(super) fn stop(&mut self) {
        self.cancel_capture();
        self.finish_ai();
        self.ai.files_and_ai = false;
        if self.running && !self.paused {
            self.poll(true);
        }
        if self.running {
            self.event("session.ended", "");
        }
        self.session = None;
        self.running = false;
        self.files_only = false;
        self.paused = false;
        self.changed();
    }
    pub(super) fn tick(&mut self) {
        self.finish_capture();
        self.history_tick();
        self.read_tick();
        self.export_tick();
        self.report_thumbnails();
        self.sample_ai();
        if self.running && !self.paused {
            let old = self.projects[self.selected].seconds;
            self.poll(false);
            if !self.files_only && self.next.is_some_and(|v| Instant::now() >= v) {
                self.capture(true)
            }
            if self.projects[self.selected].seconds != old {
                self.changed()
            }
        }
    }
}

impl App {
    pub fn start(&mut self, files_only: bool) -> Result<(), String> {
        if self.project().is_none_or(|p| p.archived)
            || self.capture_worker.pending()
            || self.history.archiving()
        {
            return Err("当前无法开始录制。".into());
        }
        let resume = self.running && self.paused;
        if self.running && !resume {
            return Ok(());
        }
        let files_only = if resume { self.files_only } else { files_only };
        if files_only {
            if !Path::new(&self.history.state.root).is_dir() {
                return Err("工作空间离线，请重新关联。".into());
            }
        } else {
            self.targets()?;
        }
        self.cancel_capture();
        self.notice.clear();
        self.history.next = None;
        self.files_only = files_only;
        self.running = true;
        self.paused = false;
        self.track_input = !files_only && self.privacy.input;
        if !resume {
            self.session = Some(stamp())
        }
        self.last = Some(Instant::now());
        if self.track_input {
            unsafe { telemetry(1, null_mut()) }
        }
        self.event(
            if resume {
                "session.resumed"
            } else {
                "session.started"
            },
            if self.ai.files_and_ai {
                "文件与 AI 活动"
            } else if files_only {
                "仅记录文件"
            } else {
                "屏幕截图"
            },
        );
        if !files_only {
            self.capture(false)
        }
        self.history_tick();
        self.resume_ai();
        Ok(())
    }
    pub fn interrupt(&mut self, display_change: bool) {
        self.cancel_capture();
        self.pause(if display_change {
            "显示器配置已更改，请重新选择录制范围。"
        } else {
            "锁屏、睡眠或会话切换，已暂停录制。"
        });
        if display_change {
            self.targets.refresh(false);
            if self.panel() == Some(Panel::Options) {
                self.refresh_targets()
            }
        }
        self.changed()
    }
}
