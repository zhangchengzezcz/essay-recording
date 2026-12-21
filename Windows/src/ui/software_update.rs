use super::*;
use crate::updates::{Command, Phase};

impl Studio<'_> {
    pub(super) fn update_banner(&mut self) {
        let r = self.all.row(0., 24.).center(316., 24.);
        self.d.fill(r, 9., self.p.primary);
        let message = format!("{}   ·   查看更新", self.a.updates.title());
        self.d.text(
            r.inset(10., 0.),
            &message,
            font(12).strong().center(),
            self.p.on_primary,
        );
        self.hit(r, &message, Action::Update(Command::Show));
    }

    pub(super) fn update_settings(&mut self, r: Rect) {
        let state = &self.a.updates;
        let prefs = &state.preferences;
        let p = self.p;
        self.d.line(r.x, r.y, r.end(), r.y, p.line, 1.);
        self.d
            .text(r.row(12., 22.), &state.title(), font(14).strong(), p.text);
        if let Some(checked) =
            chrono::DateTime::from_timestamp(prefs.last, 0).filter(|_| prefs.last > 0)
        {
            let last = checked
                .with_timezone(&Local)
                .format("上次检查时间 %m 月 %d 日 %H:%M")
                .to_string();
            self.d.text(r.row(35., 18.), &last, font(11), p.secondary);
        }
        self.button(
            r.at(r.w - 107., 15., 107., 28.),
            if state.active() {
                "查看更新…"
            } else {
                "检查更新…"
            },
            Action::Update(Command::Show),
        );
        self.check(
            r.row(59., 23.),
            "自动检查更新",
            prefs.automatic,
            Action::Update(Command::ToggleChecks),
        );
        self.check(
            r.row(85., 23.),
            "自动下载更新",
            prefs.downloads,
            Action::Update(Command::ToggleDownloads).when(prefs.automatic),
        );
        let detail = if prefs.automatic {
            "应用运行时每 5 分钟向 GitHub 检查一次。下载完成后会提示你，安装前需确认。"
        } else {
            "仍可手动检查更新。"
        };
        self.d
            .text(r.row(113., 35.), detail, font(11).wrap(), p.secondary);
        self.d
            .line(r.x, r.y + 154., r.end(), r.y + 154., p.line, 1.);
    }

    pub(super) fn software_update(&mut self, r: Rect) {
        let state = &self.a.updates;
        let c = r.inset(24., 0.);
        let p = self.p;
        self.d.app_icon(c.at(0., 21., 54., 54.));
        self.d.text(
            c.at(70., 22., c.w - 70., 27.),
            &state.title(),
            font(18).bold(),
            p.text,
        );
        self.d.text(
            c.at(70., 50., c.w - 70., 22.),
            &format!("essay recording  ·  {}", appearance::VERSION),
            font(12),
            p.secondary,
        );
        let content = if state.phase == Phase::Failed {
            &state.issue
        } else {
            state.notes()
        };
        self.d
            .text(c.row(88., 80.), content, font(13).wrap(), p.text);
        let row = c.row(r.h - 54., 30.);
        let enabled = self.a.can_install_update();
        let action = Action::Update;
        match state.phase {
            Phase::Available => {
                self.d.text(
                    c.row(168., 32.),
                    "下载后会检查安装包签名。安装时间由你决定。",
                    font(12),
                    p.secondary,
                );
                self.button(
                    row.at(row.w - 244., 0., 115., 30.),
                    "明天提醒我",
                    action(Command::Later),
                );
                self.primary(
                    row.at(row.w - 118., 0., 118., 30.),
                    "下载更新",
                    action(Command::Download),
                );
            }
            Phase::Checking | Phase::Downloading => {
                if state.phase == Phase::Downloading {
                    let track = c.row(180., 5.);
                    self.d.fill(track, 2.5, p.line);
                    if state.progress > 0 {
                        self.d.fill(
                            track.at(0., 0., track.w * state.progress as f32 / 100., 5.),
                            2.5,
                            p.primary,
                        );
                    }
                }
                self.button(row.at(0., 0., 86., 30.), "取消", action(Command::Cancel));
                self.button(
                    row.at(row.w - 84., 0., 84., 30.),
                    "隐藏",
                    action(Command::Hide),
                );
            }
            Phase::Ready => {
                let detail = if enabled {
                    "安装包签名已验证。启动安装程序后将退出应用。"
                } else {
                    "请先结束记录，等待保存或导出完成，并关闭编辑窗口。"
                };
                self.d
                    .text(c.row(168., 36.), detail, font(12).wrap(), p.secondary);
                self.link(
                    row.at(0., 0., 80., 30.),
                    "取消更新",
                    action(Command::Cancel),
                );
                self.button(
                    row.at(row.w - 220., 0., 88., 30.),
                    "稍后",
                    action(Command::Hide),
                );
                // Never treat a stray Enter key as permission to exit and install.
                self.control(
                    row.at(row.w - 122., 0., 122., 30.),
                    "退出并安装",
                    None,
                    super::controls::Style::Primary,
                    action(Command::Install).when(enabled),
                );
            }
            Phase::Idle | Phase::Current | Phase::Failed => {
                if state.phase == Phase::Failed {
                    self.button(
                        row.at(row.w - 190., 0., 94., 30.),
                        "重新检查",
                        action(Command::Show),
                    );
                }
                self.primary(
                    row.at(row.w - 84., 0., 84., 30.),
                    "完成",
                    action(Command::Hide),
                );
            }
        }
    }
}
