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
        let width = inner.w - 12.;
        let label_w = (width * 0.28).clamp(118., 164.);
        let paragraphs = &consent::docs()[index].paragraphs;
        let measure = |text: &str, f: Font, w: f32| self.d.measure(text, f, w);
        let (rows, total) = policy_layout(paragraphs, width, label_w, &measure);
        self.scroll(inner, zone, total, |s, top| {
            for (paragraph, row) in paragraphs.iter().zip(rows.iter()) {
                let row_y = top + row.y;
                if row_y + row.box_h < inner.y || row_y > inner.y + inner.h {
                    continue;
                }
                let kind = paragraph.kind.as_str();
                if kind == "table_header" || kind == "table_row" {
                    let header = kind == "table_header";
                    let f = if header { font(13).bold().wrap() } else { font(13).wrap() };
                    let box_rect = rect(inner.x, row_y, width, row.box_h);
                    s.d.fill(box_rect, 2., if header { s.p.control } else { s.p.canvas });
                    s.d.border(box_rect, 2., s.p.line, 1.);
                    s.d.text(
                        rect(inner.x + row.text_dx, row_y + row.text_dy, row.text_w, row.text_h),
                        &paragraph.cells[0],
                        f,
                        s.p.text,
                    );
                    if let Some((dx, dy, w, h)) = row.cell2 {
                        s.d.text(
                            rect(inner.x + dx, row_y + dy, w, h),
                            &paragraph.cells[1],
                            f,
                            s.p.text,
                        );
                    }
                    continue;
                }
                let f = policy_font(kind, paragraph.level);
                let color = match kind {
                    "subtitle" | "meta" => s.p.secondary,
                    _ => s.p.text,
                };
                if row.boxed {
                    let box_rect = rect(inner.x, row_y, width, row.box_h);
                    s.d.fill(box_rect, 9., s.p.canvas);
                    s.d.border(box_rect, 9., s.p.line, 1.);
                }
                s.d.text(
                    rect(inner.x + row.text_dx, row_y + row.text_dy, row.text_w, row.text_h),
                    &paragraph.text,
                    f,
                    color,
                );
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
        let b = c.center(736., (c.h - 8.).min(596.));
        self.d.text(b.row(0., 34.), t("录制权限", "Recording permissions"), font(24).bold(), p.text);
        self.d.text(
            b.row(38., 34.),
            t("协议与设备权限相互独立。项目数据保存在本机；截图使用内置采集，无需系统截屏权限开关。", "Agreements and device permissions are separate. Screenshots use built-in capture and need no system capture toggle."),
            font(12).wrap(), p.secondary,
        );
        let items = crate::browser_gate::probe();
        let blockers = self.a.browser_gate_blockers();
        let gate_blocked = !revoke && !blockers.is_empty();
        let status_blockers = crate::browser_gate::blockers(&items);
        let screen_detail = t(
            "浏览器和普通应用窗口都会正常截图记录，密码管理器与系统凭据窗口仍会自动跳过。直接在录制界面选择显示器或窗口即可。",
            "Browsers and normal app windows are captured normally; password managers and credential prompts are skipped. Choose a display or window on the recording screen.",
        );
        let help: String = if !status_blockers.is_empty() && !revoke {
            translated_format!(
                "为防止漏记浏览器 AI 使用，未就绪前「继续」保持锁定。未就绪：{}。点击「浏览器扩展检测与配置」一键注册原生助手并按步骤加载扩展。",
                "Continue stays locked until every installed browser extension is ready to prevent unrecorded browser AI use. Not ready: {}. Open Browser extension setup to register and load extensions.",
                status_blockers.join(", ")
            )
        } else if revoke {
            t("可在下方浏览器扩展设置中撤销网站权限或禁用扩展。退出软件会停止录制。", "Revoke site access or disable extensions in Browser extension settings below. Quitting stops recording.").to_owned()
        } else {
            t("所有已安装浏览器的扩展均已连接并授齐目录网站权限。浏览器授权保留至主动撤销，识别仅在可见录制期间进行。", "All installed browser extensions are connected with catalogued sites granted. Grants stay until revoked; matching runs only during visible recording.").to_owned()
        };
        let step_lines = permission_step_lines();
        let inner_w = b.w - 40.;
        let text_w = inner_w - 24.;
        let sh = self.d.measure(screen_detail, font(12).wrap(), text_w).1;
        let screen_h = sh + 62.0;
        let status_items: Vec<(String, f32)> = items.iter().map(|i| {
            let text = format!("{}  ·  {}", i.kind.label(), i.status_text());
            let h = self.d.measure(&text, font(12).wrap(), text_w).1 + 8.0;
            (text, h)
        }).collect();
        let help_h = self.d.measure(help.as_str(), font(12).wrap(), text_w).1 + 6.0;
        let status_sum: f32 = status_items.iter().map(|(_, h)| *h + 4.0).sum();
        let browser_h = 38.0 + status_sum + help_h + 16.0;
        let steps: Vec<(String, f32)> = step_lines.iter().map(|line| {
            (line.to_string(), self.d.measure(line, font(12).wrap(), text_w).1 + 6.0)
        }).collect();
        let steps_sum: f32 = steps.iter().map(|(_, h)| *h + 3.0).sum();
        let steps_h = 34.0 + steps_sum + 10.0;
        let total_h = screen_h + 12.0 + browser_h + 12.0 + steps_h + 16.0;

        let body = b.row(80., b.h - 80. - 52.);
        self.scroll(body, Zone::Main, total_h, |s, top| {
            let mut y = top;
            // Screen capture block: no fake system-settings toggle.
            let sr = rect(body.x, y, inner_w + 20., screen_h);
            s.d.fill(sr, 12., p.group);
            s.d.text(rect(sr.x + 12., sr.y + 10., text_w, 22.), t("屏幕截图（浏览器画面也会记录）", "Screen capture (browsers included)"), font(13).strong(), p.text);
            s.d.text(rect(sr.x + 12., sr.y + 36., text_w, sh + 6.0), screen_detail, font(12).wrap(), p.secondary);
            y += screen_h + 12.0;

            let br = rect(body.x, y, inner_w + 20., browser_h);
            s.d.fill(br, 12., p.group);
            s.d.text(rect(br.x + 12., br.y + 8., text_w, 24.), t("浏览器扩展覆盖（按已安装浏览器全查）", "Browser extension coverage (all installed browsers)"), font(13).strong(), p.text);
            let mut sy = br.y + 36.0;
            for (text, h) in &status_items {
                s.d.text(rect(br.x + 12., sy, text_w, *h), text, font(12).wrap(), p.text);
                sy += *h + 4.0;
            }
            s.d.text(rect(br.x + 12., sy, text_w, help_h), help.as_str(), font(12).wrap(), if gate_blocked { p.accent } else { p.secondary });

            y += browser_h + 12.0;
            let st = rect(body.x, y, inner_w + 20., steps_h);
            s.d.fill(st, 12., p.group);
            s.d.text(rect(st.x + 12., st.y + 8., text_w, 24.), t("扩展首次安装 4 步（Chrome 与 Edge 都要做）", "First-time extension setup (repeat for Chrome and Edge)"), font(13).strong(), p.text);
            let mut ty = st.y + 34.0;
            for (text, h) in &steps {
                s.d.text(rect(st.x + 12., ty, text_w, *h), text, font(12).wrap(), p.secondary);
                ty += *h + 3.0;
            }
        });

        self.button(
            rect(b.x, b.y + b.h - 36., 228., 36.),
            t("浏览器扩展检测与配置…", "Browser extension setup…"),
            cmd(C::Browser),
        );
        self.button(
            rect(b.x + 240., b.y + b.h - 36., 92., 36.),
            t("刷新", "Refresh"),
            cmd(C::Refresh),
        );
        self.control(
            rect(b.end() - 132., b.y + b.h - 36., 132., 36.),
            if revoke { t("完成", "Done") } else { t("继续", "Continue") },
            None,
            Style::Primary,
            cmd(if revoke { C::Return } else { C::Enter }).when(revoke || !gate_blocked),
        );
    }

    pub(super) fn browser_setup_modal(&mut self) {
        use crate::browser_gate;
        self.dim();
        let w = (self.all.w - 56.).min(804.);
        let h = (self.all.h - 36.).min(692.);
        let r = self.all.center(w, h);
        self.card(r, 20.);
        let c = r.inset(24., 20.);
        self.d.text(c.row(0., 32.), t("浏览器扩展检测与配置", "Browser extension setup"), font(21).bold(), self.p.text);
        self.d.text(
            c.row(36., 30.),
            t("App 内直接注册本机助手并打开扩展页，无需运行外部脚本。Chrome 与 Edge 分别使用独立扩展目录（同一扩展包，扩展 ID 相同）。", "Register the native helper and open extension pages inside this window. Chrome and Edge load separate folders from the same extension bundle."),
            font(12).wrap(), self.p.secondary,
        );

        let buttons_y = c.y + 74.0;
        self.primary(rect(c.x, buttons_y, 244., 32.), t("一键连接全部已安装浏览器", "Connect all installed browsers"), cmd(C::SetupAllBrowsers));
        self.button(rect(c.x + 254., buttons_y, 156., 32.), t("打开扩展根目录", "Open extension root"), cmd(C::OpenExtensionFolder));
        self.button(rect(c.x + 420., buttons_y, 92., 32.), t("刷新状态", "Refresh"), cmd(C::Refresh));

        let items = browser_gate::probe();
        let steps = permission_step_lines();
        let width = c.w - 12.;
        let text_w = width - 24.;
        let card_rows: Vec<(Vec<(String, f32)>, f32)> = items.iter().map(|it| {
            let path_line = format!("{}：{}", t("加载目录", "Load folder"), browser_gate::stable_extension_dir(it.kind).map(|p| p.display().to_string()).unwrap_or_default());
            let l1 = format!("{}  ·  {}", it.kind.label(), it.status_text());
            let h1 = self.d.measure(&l1, font(13).strong().wrap(), text_w).1 + 4.0;
            let h2 = self.d.measure(&path_line, font(12).wrap(), text_w).1 + 6.0;
            (vec![(l1, h1), (path_line, h2)], h1 + h2 + 22.0)
        }).collect();
        let cards_total: f32 = card_rows.iter().map(|(_, h)| *h + 8.0).sum();

        let msg = self.a.gate.browser_msg.clone();
        let msg_h = if msg.is_empty() { 0.0 } else { self.d.measure(&msg, font(12).wrap(), text_w).1 + 22.0 };
        let step_rows: Vec<(String, f32)> = steps.iter().map(|s| (s.to_string(), self.d.measure(s, font(12).wrap(), text_w).1 + 6.0)).collect();
        let steps_sum: f32 = step_rows.iter().map(|(_, h)| *h + 3.0).sum();
        let total_h = 16.0 + cards_total + 34.0 + steps_sum + 18.0 + if msg_h > 0.0 { msg_h + 14.0 } else { 0.0 };

        let area_y = buttons_y + 44.0;
        let area_h = ((c.bottom() - 48.0) - area_y).max(60.0);
        let area = rect(c.x, area_y, c.w, area_h);
        self.scroll(area, Zone::Modal, total_h, |s, top| {
            let mut y = top + 12.0;
            for ((lines, ch), it) in card_rows.iter().zip(items.iter()) {
                let box_r = rect(area.x, y, width, *ch);
                s.d.fill(box_r, 10., s.p.group);
                let mut ly = y + 9.0;
                for (idx, (text, lh)) in lines.iter().enumerate() {
                    s.d.text(rect(box_r.x + 12., ly, text_w - if idx == 0 { 122.0 } else { 0.0 }, *lh), text, if idx == 0 { font(13).strong().wrap() } else { font(12).wrap() }, if idx == 0 { s.p.text } else { s.p.secondary });
                    ly += *lh;
                }
                let btn_label = format!("{} {}", if crate::lang::english() { "Connect" } else { "连接" }, it.kind.label());
                s.button(rect(box_r.end() - 122.0, y + 12.0, 110.0, 30.0), &btn_label, cmd(C::SetupBrowser(it.kind)));
                y += *ch + 8.0;
            }
            y += 4.0;
            s.d.text(rect(area.x, y, text_w, 24.0), t("首次加载步骤（请勿直接拖文件夹）", "First-time loading steps (do not drag folders)"), font(13).strong(), s.p.text);
            y += 30.0;
            for (text, lh) in &step_rows {
                s.d.text(rect(area.x + 12.0, y, text_w - 12.0, *lh), text, font(12).wrap(), s.p.text);
                y += *lh + 3.0;
            }
            if msg_h > 0.0 {
                y += 8.0;
                let mr = rect(area.x, y, width, msg_h);
                s.d.fill(mr, 9., s.p.canvas);
                s.d.border(mr, 9., s.p.line, 1.);
                s.d.text(mr.inset(12., 8.), &msg, font(12).wrap(), s.p.text);
            }
        });

        self.primary(rect(c.end() - 128., c.bottom() - 40.0, 128.0, 32.0), t("完成", "Done"), cmd(C::CloseBrowserSetup));
    }
}

fn policy_font(kind: &str, level: u8) -> Font {
    match kind {
        "heading" if level == 2 => font(17).bold().wrap(),
        "heading" => font(15).strong().wrap(),
        "subtitle" => font(13).strong().wrap(),
        "notice" => font(14).strong().wrap(),
        "meta" => font(12).wrap(),
        _ => font(14).wrap(),
    }
}

#[derive(Debug)]
struct PolicyRow {
    y: f32,
    box_h: f32,
    boxed: bool,
    text_dx: f32,
    text_dy: f32,
    text_w: f32,
    text_h: f32,
    cell2: Option<(f32, f32, f32, f32)>,
}

fn policy_layout(
    paragraphs: &[essay_history::agreements::Paragraph],
    width: f32,
    label_w: f32,
    measure: &dyn Fn(&str, Font, f32) -> (f32, f32),
) -> (Vec<PolicyRow>, f32) {
    let mut out = Vec::new();
    let mut cursor = 6.0;
    for paragraph in paragraphs {
        let kind = paragraph.kind.as_str();
        if paragraph.cells.len() >= 2 {
            let header = kind == "table_header";
            let f = if header { font(13).bold().wrap() } else { font(13).wrap() };
            let col1_x = 10.0;
            let col1_w = (label_w - 20.0).max(40.0);
            let col2_x = label_w + 10.0;
            let col2_w = (width - col2_x - 10.0).max(40.0);
            let h1 = measure(&paragraph.cells[0], f, col1_w).1 + 6.0;
            let h2 = measure(&paragraph.cells[1], f, col2_w).1 + 6.0;
            let inner_h = h1.max(h2);
            let box_h = inner_h + 16.0;
            let y = cursor + if header { 8.0 } else { 1.0 };
            out.push(PolicyRow {
                y,
                box_h,
                boxed: true,
                text_dx: col1_x,
                text_dy: 8.0,
                text_w: col1_w,
                text_h: inner_h,
                cell2: Some((col2_x, 8.0, col2_w, inner_h)),
            });
            cursor = y + box_h + 2.0;
            continue;
        }
        let notice = kind == "notice";
        let f = policy_font(kind, paragraph.level);
        let text_dx = if notice { 13.0 } else { 0.0 };
        let text_w = (width - 2.0 * text_dx).max(40.0);
        let measured_h = measure(&paragraph.text, f, text_w).1;
        let text_h = measured_h + 6.0;
        let box_h = if notice { text_h + 14.0 } else { text_h };
        let spacer = match kind {
            "heading" if paragraph.level == 2 => 16.0,
            "heading" => 10.0,
            "subtitle" => 2.0,
            "notice" => 10.0,
            "meta" => 2.0,
            _ => 5.0,
        };
        let after = if kind == "meta" { 3.0 } else { 8.0 };
        let y = cursor + spacer;
        let text_dy = if notice { 7.0 } else { 0.0 };
        out.push(PolicyRow {
            y,
            box_h,
            boxed: notice,
            text_dx,
            text_dy,
            text_w,
            text_h,
            cell2: None,
        });
        cursor = y + box_h + after;
    }
    (out, cursor + 10.0)
}

fn permission_step_lines() -> Vec<&'static str> {
    vec![
        t("1. 点上方「连接 Chrome / Edge」（或一键全部连接）：App 会自动注册本机助手、打开对应扩展页并选中扩展文件夹。", "1. Click Connect above: the app registers the native helper, opens the extension page and reveals the extension folder."),
        t("2. 在扩展页右上角开启「开发者模式」，点「加载已解压的扩展程序 / Load unpacked」——不要直接把文件夹拖进页面（拖动常无效）。", "2. Turn on Developer mode, click Load unpacked — do not drag folders into the page."),
        t("3. Chrome 选 Extension 下的 chromium 文件夹；Edge 选 Extension 下的 edge 文件夹（两者是不同目录，按按钮旁的「加载目录」路径选择）。", "3. Pick chromium for Chrome and edge for Edge — use the exact Load folder path shown on each browser card."),
        t("4. 点浏览器工具栏的 essay recording 图标 →「一键授权全部目录内 AI 网站」→ 回到本页点「刷新状态」。全部已安装浏览器就绪后才能开始录制。", "4. Click the extension icon and Allow all catalogued AI sites, then Refresh here. Recording starts once every installed browser is ready."),
    ]
}

#[cfg(test)]
mod policy_tests {
    use super::*;

    #[test]
    fn wrapped_rows_never_get_less_height_than_measured_text() {
        // Approximate DirectWrite wrapping: narrower widths wrap into more lines.
        let measure = |text: &str, f: Font, w: f32| {
            let per_line = ((w - 2.0) / (f.size as f32 * 0.95)).max(2.0);
            let chars = text.chars().count().max(1) as f32;
            let lines = (chars / per_line).ceil();
            (w, lines * (f.size as f32 * 1.45))
        };
        for docs in [essay_history::agreements::documents(false), essay_history::agreements::documents(true)] {
            for doc in docs.iter() {
                for width in [360.0_f32, 480.0, 620.0] {
                    let label_w = (width * 0.28_f32).clamp(118., 164.);
                    let (rows, total) = policy_layout(&doc.paragraphs, width, label_w, &measure);
                    assert_eq!(rows.len(), doc.paragraphs.len());
                    let mut prev_bottom = 0.0;
                    for (p, r) in doc.paragraphs.iter().zip(rows.iter()) {
                        assert!(r.y >= prev_bottom - 0.01, "rows must not overlap");
                        assert!(r.text_w <= width);
                        if p.cells.len() >= 2 {
                            let rects = [(r.text_dx, r.text_dy, r.text_w, r.text_h), r.cell2.unwrap()];
                            for (ci, (_, dy, w, h)) in rects.into_iter().enumerate() {
                                assert!(w > 0.0 && dy + h <= r.box_h + 0.01);
                                assert!(h >= measure(&p.cells[ci], font(13).wrap(), w).1 + 5.0);
                            }
                        } else {
                            assert!(r.text_dy + r.text_h <= r.box_h + 0.01);
                            assert!(r.text_h >= measure(&p.text, policy_font(p.kind.as_str(), p.level), r.text_w).1 + 5.0);
                        }
                        prev_bottom = r.y + r.box_h;
                    }
                    assert!(total >= prev_bottom);
                }
            }
        }
    }
}
