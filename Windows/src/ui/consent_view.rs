use super::*;
use crate::{
    consent::{self, Command as C, Stage},
    lang::{t, Language},
};
fn cmd(c: C) -> Action {
    Action::Consent(c)
}
impl Studio<'_> {
    pub(super) fn language_options(&mut self, r: Rect) {
        self.d.text(
            r.at(0., 0., 96., r.h),
            t("界面语言", "Language"),
            font(13).strong(),
            self.p.text,
        );
        let group = r.at(100., 0., r.w - 100., r.h);
        self.d.fill(group, 9., self.p.group);
        let w = (group.w - 4.) / 3.;
        for (i, (v, s)) in [
            (Language::System, t("跟随系统", "System")),
            (Language::Chinese, "简体中文"),
            (Language::English, "English"),
        ]
        .into_iter()
        .enumerate()
        {
            let b = group.at(2. + w * i as f32, 2., w, group.h - 4.);
            let selected = self.a.gate.language == v;
            self.hover(b, selected, 7.);
            self.d
                .text(b, s, font(13).center(), self.selected_text(selected));
            self.hit(b, s, cmd(C::Language(v)));
        }
    }
    fn policy_body(&mut self, r: Rect, index: usize, zone: Zone) {
        self.d.fill(r, 16., self.p.group);
        self.d.border(r, 16., self.p.line, 1.);
        let inner = r.inset(22., 12.);
        let mut total = 6.;
        let mut rows = vec![];
        for paragraph in &consent::docs()[index].paragraphs {
            let style = match paragraph.level {
                2 => font(17).bold(),
                3 => font(15).strong(),
                _ => font(14),
            }
            .wrap();
            if paragraph.level > 0 {
                total += 8.;
            }
            let height = self.d.measure(&paragraph.text, style, inner.w - 12.).1 + 4.;
            rows.push((total, height, style, paragraph.text.as_str()));
            total += height + 10.;
        }
        self.scroll(inner, zone, total, |s, top| {
            for (off, h, f, v) in rows {
                let row = rect(inner.x, top + off, inner.w - 12., h);
                if row.intersection(inner).visible() {
                    s.d.text(row, v, f, s.p.text);
                }
            }
        });
    }
    pub(super) fn library_policy(&mut self, i: usize) {
        self.dim();
        let r = self.all.center(790., (self.all.h - 40.).min(720.));
        self.card(r, 20.);
        let c = r.inset(24., 20.);
        self.d.text(
            c.row(0., 32.),
            &consent::docs()[i].title,
            font(21).bold(),
            self.p.text,
        );
        for (j, name) in [
            t("用户协议", "Terms"),
            t("隐私协议", "Privacy"),
            t("后台信息采集协议", "Recording"),
        ]
        .into_iter()
        .enumerate()
        {
            let b = c.at(j as f32 * 150., 46., 142., 30.);
            self.hover(b, j == i, 7.);
            self.d
                .text(b, name, font(13).center(), self.selected_text(j == i));
            self.hit(b, name, cmd(C::Read(j)));
        }
        self.policy_body(c.row(90., c.h - 135.), i, Zone::Modal);
        let when = consent::accepted(i)
            .map(|s| display_time(&s))
            .unwrap_or_default();
        self.d.text(
            c.row(c.h - 30., 30.),
            &format!("{}  {when}", t("同意时间", "Agreed on")),
            font(12),
            self.p.secondary,
        );
        self.primary(
            c.at(c.w - 90., c.h - 30., 90., 30.),
            t("完成", "Done"),
            cmd(C::Read(3)),
        );
    }
    pub(super) fn setup(&mut self) {
        let g = &self.a.gate;
        let p = self.p;
        let r = self
            .all
            .center((self.all.w - 100.).min(810.), (self.all.h - 62.).min(782.));
        let busy = g.backup.is_some();
        self.active = !busy && self.a.error.is_empty();
        self.language_options(r.at(r.w - 410., 0., 410., 32.));
        self.d.text(
            r.at(0., 0., 290., 32.),
            "essay recording",
            font(15).strong(),
            p.secondary,
        );
        let c = r.row(56., r.h - 56.);
        match g.stage {
            Stage::Review(i) => {
                let doc = &consent::docs()[i];
                self.d.icon(
                    c.at(0., 0., 42., 56.),
                    [Icon::Document, Icon::Person, Icon::Capture][i],
                    34.,
                    p.accent,
                );
                self.d.text(
                    c.at(56., 0., c.w - 60., 34.),
                    doc.title.as_str(),
                    font(24).bold(),
                    p.text,
                );
                self.d.text(
                    c.at(56., 34., c.w - 60., 23.),
                    &format!(
                        "{}  {} / 3    ·    v{}",
                        t("协议", "Agreement"),
                        i + 1,
                        doc.version
                    ),
                    font(13),
                    p.secondary,
                );
                self.policy_body(c.row(74., c.h - 131.), i, Zone::Main);
                self.button(
                    c.at(0., c.h - 36., 106., 36.),
                    t("拒绝", "Decline"),
                    cmd(C::Decline),
                );
                // No implicit approval on Return or key repeat. Require a focused button.
                self.control(
                    c.at(c.w - 191., c.h - 36., 191., 36.),
                    t("同意并继续", "Agree and continue"),
                    None,
                    Style::Primary,
                    cmd(C::Agree(i)),
                );
            }
            Stage::Restricted => {
                let b = c.center(740., 350.);
                let (x, y) = (b.cx(), b.y + 34.);
                self.d.circle(x, y, 31., p.text);
                self.d.circle(x, y, 28., p.canvas);
                self.d.line(x - 20., y - 20., x + 20., y + 20., p.text, 3.);
                self.d.text(
                    b.row(92., 42.),
                    t("协议尚未同意", "Agreements not accepted"),
                    font(28).bold().center(),
                    p.text,
                );
                self.d.text(
                    b.row(146., 42.),
                    if g.data() {
                        t(
                            "本机数据仍然可用。录制和文件检查已关闭。",
                            "Your local data is available. Recording and file checks are off.",
                        )
                    } else {
                        t(
                            "暂无可导出的本机数据。",
                            "There is no local data to export.",
                        )
                    },
                    font(14).center().wrap(),
                    p.secondary,
                );
                self.button(
                    b.at(96., 201., 161., 36.),
                    t("导出我的数据…", "Export my data…"),
                    cmd(C::Backup).when(g.data()),
                );
                self.primary(
                    b.at(269., 201., 235., 36.),
                    t("重新阅读并同意三份协议", "Review the three agreements"),
                    cmd(C::Review),
                );
                self.button(
                    b.at(516., 201., 112., 36.),
                    t("退出软件", "Quit"),
                    cmd(C::Quit),
                );
                if g.data() {
                    self.link(
                        b.at(194., 251., 170., 28.),
                        t("管理本机数据…", "Manage local data…"),
                        cmd(C::Manage),
                    );
                    self.d.text(b.row(288.,26.),t("备份包含原始截图。请妥善保管未加密的 ZIP 文件。","The unencrypted ZIP may contain original screenshots. Keep it private."),font(12).center(),p.secondary);
                }
                self.link(
                    b.at(if g.data() { 376. } else { 285. }, 251., 170., 28.),
                    t("管理权限…", "Manage permissions…"),
                    cmd(C::Revoke),
                );
                self.d.text(
                    b.row(320., 30.),
                    if busy {
                        t("正在导出…", "Exporting…")
                    } else {
                        &g.status
                    },
                    font(13).center().wrap(),
                    p.text,
                );
            }
            Stage::Manage => {
                self.d.text(
                    c.row(0., 35.),
                    t("管理本机数据", "Manage local data"),
                    font(23).bold(),
                    p.text,
                );
                self.d.text(c.row(42.,34.),t("仅将此设备上的项目移到回收站。不会删除已关联的原件。","Only local projects go to the Recycle Bin. Linked originals are left in place."),font(14).wrap(),p.secondary);
                let list = c.row(88., c.h - 142.);
                self.scroll(list, Zone::Main, 54. * g.projects.len() as f32, |s, top| {
                    for (i, (title, _)) in g.projects.iter().enumerate() {
                        let r = rect(list.x, top + 54. * i as f32, list.w - 10., 48.);
                        if !r.intersection(list).visible() {
                            continue;
                        }
                        s.d.fill(r, 9., p.group);
                        s.d.text(
                            r.at(16., 0., r.w - 205., 48.),
                            title,
                            font(14).strong(),
                            p.text,
                        );
                        s.button(
                            r.at(r.w - 180., 9., 168., 30.),
                            t("移到回收站…", "Move to Recycle Bin…"),
                            cmd(C::Delete(i)),
                        );
                    }
                });
                if g.profile {
                    self.button(
                        c.at(0., c.h - 34., 216., 34.),
                        t("移除本机资料…", "Remove local profile…"),
                        cmd(C::ForgetAuthor),
                    );
                }
                self.primary(
                    c.at(c.w - 100., c.h - 34., 100., 34.),
                    t("完成", "Done"),
                    cmd(C::Return),
                );
            }
            Stage::Revoke | Stage::Permissions => {
                self.permission_guide(c, g.stage == Stage::Revoke)
            }
            _ => {}
        }
    }
    fn permission_guide(&mut self, c: Rect, revoke: bool) {
        let p = self.p;
        let b = c.center(714., 416.);
        self.d.text(
            b.row(0., 36.),
            t("录制权限", "Recording permissions"),
            font(25).bold(),
            p.text,
        );
        self.d.text(b.row(46.,54.),t("协议与设备权限相互独立。项目数据保存在本机，检查更新时会连接 GitHub。","Agreements and device permissions are separate. Projects stay on this device. Updates connect to GitHub."),font(14).wrap(),p.secondary);
        self.d.fill(b.row(111., 174.), 14., p.group);
        for (i, (title, detail, button, command)) in [
            (
                t("屏幕截图", "Screen capture"),
                t(
                    "在录制前选择显示器或窗口。",
                    "Choose a display or window before recording.",
                ),
                t("系统设置", "System settings"),
                C::System,
            ),
            (
                "Chrome, Edge, Firefox",
                t(
                    "连接和授权状态待检查。",
                    "Connection and access not yet confirmed.",
                ),
                t("浏览器扩展…", "Browser extension…"),
                C::Browser,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let row = b.inset(20., 0.).row(118. + i as f32 * 84., 68.);
            self.d
                .text(row.row(7., 24.), title, font(15).strong(), p.text);
            self.d.text(
                row.at(0., 32., row.w - 186., 26.),
                detail,
                font(13).wrap(),
                p.secondary,
            );
            self.button(row.at(row.w - 164., 19., 164., 31.), button, cmd(command));
        }
        self.divider(b.x + 20., b.y + 198., b.w - 40.);
        self.d.text(b.row(300.,60.),if revoke{t("请在各浏览器的扩展管理中撤回网站访问权限或禁用扩展。退出软件会停止录制。","Remove site access or disable the extension in each browser. Quitting the app stops recording.")}else{t("打开扩展，一次授权已知 AI 网站，再按浏览器提示确认。无法确认的活动会列入记录缺口。","Open the extension and allow AI sites together. Confirm in the browser. Unavailable coverage will be shown as a gap.")},font(13).wrap(),p.secondary);
        self.button(
            b.at(0., 380., 108., 36.),
            t("刷新", "Refresh"),
            cmd(C::Refresh),
        );
        self.primary(
            b.at(b.w - 120., 380., 120., 36.),
            if revoke {
                t("完成", "Done")
            } else {
                t("继续", "Continue")
            },
            cmd(if revoke { C::Return } else { C::Enter }),
        );
    }
}
