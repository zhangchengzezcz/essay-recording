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
        if !self.running || self.session.is_none() || self.paused {
            return;
        }
        let targets = match self.targets() {
            Ok(targets) if !targets.is_empty() => targets,
            _ => {
                self.event("capture.unavailable", "");
                self.pause(crate::lang::t("请选择录制范围", "Choose capture area"));
                self.message(crate::lang::t(
                    "请选择显示器或窗口。",
                    "Select a display or window.",
                ));
                return;
            }
        };
        let p = &self.projects[self.selected];
        let worker = &mut self.capture_worker;
        self.next = Some(Instant::now() + Duration::from_secs(p.interval_seconds()));
        if worker.pending.is_some() {
            if automatic {
                self.event("capture.dropped", "");
            }
            self.message(crate::lang::t(
                "正在读取上一个画面。",
                "Still reading the previous image.",
            ));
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
            self.event("capture.failed", "");
            self.pause(crate::lang::t(
                "录制线程已停止，请重新选择录制目标。",
                "Capture stopped. Choose the target again.",
            ));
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
                    || !self.running
                    || self.session.is_none()
                    || self.paused
                    || self.session != result.request.session
                    || self
                        .projects
                        .get(self.selected)
                        .is_none_or(|p| p.archived || p.id != result.request.project)
                {
                    return;
                }
                self.capture_issue = "";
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
                        Err(message) if message == "#protected" => {
                            self.capture_issue = "capture.protected";
                            self.event("capture.protected", "");
                            self.message(crate::lang::t("受保护窗口可见，本次未保存。可改为单独录制文档窗口。","A protected window is visible. Screenshot skipped. Try capturing one document window."));
                            continue;
                        }
                        Err(message) if message == "#excluded" => {
                            self.capture_issue = "capture.excluded";
                            self.event("capture.excluded", "");
                            self.message(crate::lang::t(
                                "已跳过画面，排除的应用仍有可见窗口。",
                                "Screenshot skipped because an excluded application is visible.",
                            ));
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
                        self.event(
                            "capture.failed",
                            crate::lang::t("未保存画面", "Screenshot missing"),
                        );
                        self.pause(crate::lang::t("截图失败", "Capture failed"));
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
                self.event("capture.failed", "");
                self.pause(crate::lang::t("录制线程已停止。", "Capture stopped."));
            }
            Err(TryRecvError::Empty) => {
                if started.elapsed() > Duration::from_secs(12) && self.running && !self.paused {
                    self.event("capture.dropped", "");
                    self.pause(crate::lang::t(
                        "目标窗口响应超时，已丢弃本次画面。",
                        "The target window timed out. This image was discarded.",
                    ));
                }
            }
        }
    }

    pub(super) fn poll(&mut self, stop: bool) {
        if !self.running || self.paused || self.session.is_none() {
            return;
        }
        let last = self.last.get_or_insert_with(Instant::now);
        let delta = last.elapsed().as_secs();
        *last += Duration::from_secs(delta);
        if delta > 3 {
            if self.next.is_some_and(|next| next <= Instant::now()) {
                self.event("capture.dropped", "");
            }
            self.event("activity.delayed", "");
        }
        let p = &mut self.projects[self.selected];
        p.seconds += delta;
        if (1..=3).contains(&delta) && !self.front_app.is_empty() {
            *p.apps.entry(self.front_app.clone()).or_default() += delta;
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
        self.front_app.clear();
        self.foreground_issue = "";
        self.event("session.paused", reason);
        if !reason.is_empty() {
            self.message(reason);
        }
        self.changed();
    }
    pub(super) fn stop(&mut self) {
        self.cancel_capture();
        self.finish_ai();
        if self.running && !self.paused {
            self.poll(true);
        }
        if self.running {
            self.event("session.ended", "");
        }
        self.front_app.clear();
        self.foreground_issue = "";
        self.session = None;
        self.running = false;
        self.capture_issue = "";
        self.paused = false;
        self.changed();
    }
    pub(super) fn tick(&mut self) {
        if !self.gate.ready() {
            self.poll_backup();
            return;
        }
        if self.running && !self.paused && unsafe { !active_desktop() } {
            self.interrupt(false);
        }
        self.finish_capture();
        self.history_tick();
        self.read_tick();
        self.export_tick();
        self.report_thumbnails();
        self.sample_ai();
        if self.running && !self.paused {
            let old = self.projects[self.selected].seconds;
            self.poll(false);
            if self.next.is_some_and(|v| Instant::now() >= v) {
                self.capture(true)
            }
            if self.projects[self.selected].seconds != old {
                self.changed()
            }
        }
    }
}

impl App {
    pub fn scope_flags(&self) -> String {
        let mut flags = vec![
            match self.targets.scope {
                1 => "all",
                2 => "window",
                _ => "display",
            },
            "apps",
            "ai",
            "web",
        ];
        if self.privacy.preset != 0 {
            flags.push("masked");
        }
        if !self.privacy.exclude.is_empty() || !self.ai.consent.excluded.is_empty() {
            flags.push("filtered");
        }
        if self.privacy.smart {
            flags.push("smart");
        }
        flags.join(",")
    }
    pub fn coverage_issue(&self) -> Option<&'static str> {
        let issue = if !self.foreground_issue.is_empty() {
            self.foreground_issue
        } else if self.ai.feedback.gap {
            &self.ai.feedback.issue
        } else {
            self.capture_issue
        };
        essay_history::coverage::label(issue, crate::lang::english())
    }
    fn confirm_recording(&mut self, flags: &str) -> bool {
        let Some(p) = self.project() else {
            return false;
        };
        let key = format!("{}:{flags}", p.id);
        if self.confirmed_scope == key {
            return true;
        }
        let body=translated_format!("{}\n\n录制时同时保存所选范围的定时截图、前台应用切换和已授权的 AI 网站时段。网站识别需要启用扩展并授权网站。不读取输入或后台标签。浏览器会正常截图记录，仅范围内出现密码管理器或凭据窗口时跳过截图。请先遮挡其他敏感内容。关闭主窗口后托盘继续录制，退出应用即停止。已关联文件单独对账。\n\n分享前可预览中英文 PDF，缺口与排除项会列出。前台活动不能判定是否使用 AI。\n\n本机保存位置\n{}\n\n确定开始记录？","{}\n\nRecording saves periodic screenshots, foreground app changes and authorized AI site intervals in the selected area. Sites require the extension and your browser’s permission. It does not read typed input or background tabs. Browsers are captured in screenshots; screenshots are skipped only when a password manager or credential prompt is in view. Mask other sensitive content before recording. Closing the window keeps recording in the tray. Quit to stop. Linked files are checked separately.\n\nReview both PDFs before sharing. Gaps and exclusions are listed. Foreground activity cannot prove AI use.\n\nLocal storage\n{}\n\nStart recording?",essay_history::coverage::scope(flags,crate::lang::english()),p.dir().display());
        if unsafe {
            MessageBoxW(
                windows_sys::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow(),
                wide(&body).as_ptr(),
                wide(crate::lang::t("开始记录前", "Before recording")).as_ptr(),
                MB_OKCANCEL | MB_ICONINFORMATION,
            )
        } != IDOK
        {
            return false;
        }
        self.confirmed_scope = key;
        true
    }
    pub fn start(&mut self) -> Result<(), String> {
        if !self.gate.ready()
            || self.project().is_none_or(|p| p.archived)
            || self.capture_worker.pending()
            || self.history.archiving()
        {
            return Err(crate::lang::t(
                "当前无法开始录制。",
                "Recording is currently unavailable.",
            )
            .into());
        }
        let resume = self.running && self.paused;
        if self.running && !resume {
            return Ok(());
        }
        let gate_missing = self.browser_gate_blockers();
        if !gate_missing.is_empty() {
            self.event("capture.browser_gate", &gate_missing.join(", "));
            return Err(translated_format!(
                "浏览器 AI 监控未就绪（{}）。请打开「浏览器扩展」检测与配置，启用并连接扩展、一键授齐目录网站后再开始录制。",
                "Browser AI monitoring is not ready ({}). Open Browser Extensions to enable, connect and grant all catalogued sites before recording.",
                gate_missing.join(", ")
            ));
        }
        self.targets()?;
        let flags = self.scope_flags();
        if !self.confirm_recording(&flags) {
            return Ok(());
        }
        if unsafe { !active_desktop() } {
            self.event("capture.permission", "");
            return Err(crate::lang::t(
                "当前桌面不可用，请解锁后重试。",
                "Desktop unavailable. Unlock and try again.",
            )
            .into());
        }
        self.cancel_capture();
        self.notice.clear();
        self.history.next = None;
        self.capture_issue = "";
        self.running = true;
        self.paused = false;
        if !resume {
            self.session = Some(stamp())
        }
        self.last = Some(Instant::now());
        self.event(
            if resume {
                "session.resumed"
            } else {
                "session.started"
            },
            crate::lang::t("屏幕截图", "Screen capture"),
        );
        self.event("scope.changed", &flags);
        self.capture(false);
        self.history_tick();
        self.resume_ai();
        Ok(())
    }
    pub fn interrupt(&mut self, display_change: bool) {
        if !self.gate.ready() {
            return;
        }
        self.cancel_capture();
        if self.running && !self.paused {
            self.event(
                if display_change {
                    "capture.unavailable"
                } else {
                    "capture.locked"
                },
                "",
            );
        }
        self.pause(if display_change {
            crate::lang::t(
                "显示器配置已更改，请重新选择录制范围。",
                "Display configuration changed. Choose a capture area again.",
            )
        } else {
            crate::lang::t(
                "锁屏、睡眠或会话切换，已暂停录制。",
                "Recording paused after locking, sleep or a session switch.",
            )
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
