use super::*;
use capture::interval;
use menus::masks;
impl Studio<'_> {
    pub(super) fn sheet(&mut self, panel: Panel) {
        let (w, h) = match panel {
            Panel::Welcome(_) => (560., 470.),
            Panel::Profile => (490., 474.),
            Panel::Update => (504., if self.a.updates.active() { 274. } else { 216. }),
            Panel::New => (460., 150.),
            Panel::Rename(_) => (380., 150.),
            Panel::Interval => (296., 160.),
            Panel::Options => (
                530.,
                if self.a.form.options.preset == 4 && self.a.form.options_tab == 0 {
                    604.
                } else {
                    536.
                },
            ),
            Panel::Frame(_) => (
                (self.all.w - 54.).clamp(820., 1150.),
                (self.all.h - 48.).clamp(560., 840.),
            ),
            Panel::Policy => (488., 460.),
            Panel::Storage => (510., 527.),
            Panel::Activity | Panel::Statement => {
                ((self.all.w - 54.).min(778.), (self.all.h - 48.).min(594.))
            }
            Panel::Picture => ((self.all.w - 54.).min(904.), (self.all.h - 48.).min(710.)),
            Panel::Paragraphs | Panel::AttachFrame => (672., (self.all.h - 64.).min(536.)),
            Panel::Note(Prompt::Link) => (460., 164.),
            Panel::Note(_) => (460., 274.),
            Panel::Citation(_) => (450., 367.),
            Panel::Associate(_) => (490., 420.),
            Panel::Compare => (738., 528.),
            Panel::Reader => (804., 572.),
            Panel::Video | Panel::Storyboard => (505., 370.),
            Panel::Report => (802., 548.),
            Panel::Confirm(_) => (430., 209.),
        };
        self.dim();
        let r = self.all.center(w, h);
        self.card(r, 20.);
        match panel {
            Panel::Welcome(step) => self.welcome(r, step),
            Panel::Profile => self.profile_form(r),
            Panel::Update => self.software_update(r),
            Panel::New | Panel::Rename(_) | Panel::Interval => self.project_form(r, panel),
            Panel::Options => self.options(r),
            Panel::Frame(i) => self.frame(r, i),
            Panel::Policy => self.policy(r),
            Panel::Storage => self.storage(r),
            Panel::Activity => self.ai_activity(r),
            Panel::Statement => self.ai_editor(r),
            Panel::Picture => self.ai_picture(r),
            Panel::AttachFrame => self.ai_frames(r),
            Panel::Paragraphs => self.ai_paragraphs(r),
            Panel::Note(prompt) => self.prompt(r, prompt),
            Panel::Citation(_) => self.citation(r),
            Panel::Associate(id) => self.associate(r, id),
            Panel::Compare => self.compare(r),
            Panel::Reader => self.reading(r),
            Panel::Video | Panel::Storyboard => self.media_form(r, panel),
            Panel::Report => self.composer(r),
            Panel::Confirm(kind) => self.confirm(r, kind),
        }
    }
    pub(super) fn actions(&mut self, r: Rect, caption: &str, enabled: bool) {
        let w = (self.d.measure(caption, font(13).strong(), 400.).0 + 28.).max(62.);
        self.button(
            r.at(r.w - w - 100., r.h - 50., 62., 28.),
            crate::lang::t("取消", "Cancel"),
            Action::Dismiss,
        );
        self.primary(
            r.at(r.w - w - 26., r.h - 50., w, 28.),
            caption,
            Action::Save.when(enabled),
        );
    }
    fn welcome(&mut self, r: Rect, step: u8) {
        let d = self.d;
        let p = self.p;
        let c = r.inset(44., 0.);
        match step {
            0 => {
                d.app_icon(c.row(65., 108.).center(108., 108.));
                d.text(
                    c.row(190., 19.),
                    crate::lang::t("欢迎使用", "Welcome to"),
                    font(12).center(),
                    p.secondary,
                );
                d.text(
                    c.row(211., 48.),
                    "essay recording",
                    font(34).bold().center(),
                    p.text,
                );
                self.brand(c.row(273., 52.));
                d.text(
                    c.row(341., 22.),
                    &translated_format!(
                        "版本 {} · 资料仅保存在此设备",
                        "Version {} · Stored on this device",
                        appearance::VERSION
                    ),
                    font(11).center(),
                    p.secondary,
                );
            }
            1 => {
                d.text(
                    c.row(34., 38.),
                    crate::lang::t("为写作过程留下清晰记录", "A record of your writing process"),
                    font(24).bold().center(),
                    p.text,
                );
                let box_area = c.row(90., 219.);
                d.fill(box_area, 20., p.group);
                for (i, (icon, title, description)) in [
                    (
                        Icon::Versions,
                        crate::lang::t("文件与版本","Files & Versions"),
                        crate::lang::t("关联写作文件夹，原件留在原处。随时对比任意两版并恢复为新副本。","Link a folder and keep writing in place. Compare any two versions or restore a separate copy."),
                    ),
                    (
                        Icon::Timeline,
                        crate::lang::t("聚合时间线","Timeline by Session"),
                        crate::lang::t("按会话查看截图、文件保存与参考资料，自动合并重复记录。","Review screenshots, file saves and references together. Repeated events are grouped."),
                    ),
                    (
                        Icon::Document,
                        crate::lang::t("过程报告","Process Report"),
                        crate::lang::t("默认分享全部可用证据。省略时需说明理由，导出前可逐页预览。","Review both reports page by page. All shareable evidence is included unless you explain an omission."),
                    ),
                ]
                .into_iter()
                .enumerate()
                {
                    let row = box_area.inset(22., 0.).row(19. + i as f32 * 62., 60.);
                    d.icon(row.at(0., 3., 30., 23.), icon, 21., p.accent);
                    d.text(
                        row.at(44., 0., row.w - 44., 20.),
                        title,
                        font(14).strong(),
                        p.text,
                    );
                    d.text(
                        row.at(44., 22., row.w - 44., 38.),
                        description,
                        font(12).wrap(),
                        p.secondary,
                    )
                }
            }
            2 => {
                d.text(
                    c.row(34., 38.),
                    crate::lang::t("设置你的署名（选填）", "Choose a name (optional)"),
                    font(24).bold().center(),
                    p.text,
                );
                d.text(
                    c.row(69., 21.),
                    crate::lang::t("仅用于本机识别和导出报告时的可选署名，随时可以修改。","For your local profile and an optional report byline. You can change it anytime."),
                    font(12).center(),
                    p.secondary,
                );
                self.avatar(
                    c.row(111., 86.).center(86., 86.),
                    &self.a.form.author,
                    self.a.form.new_photo,
                );
                self.field(
                    c.row(216., 27.).center(300., 27.),
                    Field::Author,
                    crate::lang::t("输入署名（选填）", "Name (optional)"),
                );
                self.presets(c.row(254., 25.).center(204., 25.), 36.);
                self.photo_buttons(c.row(287., 24.).center(188., 24.));
            }
            _ => {
                let check = c.row(131., 56.).center(56., 56.);
                d.circle(check.cx(), check.cy(), 28., p.primary);
                d.icon(check, Icon::Check, 32., p.on_primary);
                d.text(
                    c.row(208., 38.),
                    crate::lang::t("一切就绪", "You’re all set"),
                    font(26).bold().center(),
                    p.text,
                );
                d.text(
                    c.row(259., 23.),
                    crate::lang::t(
                        "继续在 Word、Pages 或 WPS 中写作。",
                        "Keep writing in Word, Pages or WPS.",
                    ),
                    font(13).center(),
                    p.secondary,
                );
                d.text(
                    c.row(290., 85.),
                    crate::lang::t("录制包括所选画面、前台应用和已授权网站。关闭窗口后托盘继续录制，退出即停止。\n记录保存在本机。分享前请预览报告，缺口与排除项会列出。\n前台活动不能判定是否使用 AI。","Recording covers your selection, foreground apps and authorized sites. The tray keeps it visible when the window closes. Quit to stop.\nData stays local. Review gaps and exclusions before sharing.\nForeground activity cannot prove AI use."),
                    font(13).center().wrap(),
                    p.secondary,
                )
            }
        }
        self.divider(r.x + 1., r.y + 409., r.w - 2.);
        for i in 0..4 {
            d.circle(
                r.x + 31.5 + i as f32 * 14.,
                r.y + 440.,
                3.5,
                if i == step {
                    p.accent
                } else {
                    mix(p.canvas, p.secondary, 0.30)
                },
            )
        }
        let width = if step == 3 { 88. } else { 60. };
        let next = r.at(r.w - width - 28., 425., width, 30.);
        let prev = next.at(-72., 0., 60., 30.);
        if step == 0 {
            self.button(prev, crate::lang::t("跳过", "Skip"), Action::Dismiss)
        } else {
            self.button(prev, crate::lang::t("返回", "Back"), Action::Back)
        }
        self.primary(
            next,
            if step == 3 {
                crate::lang::t("开始使用", "Get Started")
            } else {
                crate::lang::t("继续", "Continue")
            },
            Action::Next,
        )
    }
    fn presets(&mut self, area: Rect, spacing: f32) {
        for (i, icon) in AVATARS.into_iter().enumerate() {
            let cell = area.at(i as f32 * spacing, 0., 24., area.h);
            let selected = !self.a.form.author.has_picture && self.a.form.author.symbol == i;
            self.hover(cell, false, 6.);
            self.d.icon(
                cell,
                icon,
                16.,
                if selected {
                    self.p.accent
                } else {
                    self.p.secondary
                },
            );
            self.hit(
                cell,
                &translated_format!("预设头像 {}", "Avatar {}", i + 1),
                Action::Choose(Pick::Avatar, i),
            )
        }
    }
    fn photo_buttons(&mut self, area: Rect) {
        self.control(
            area.at(0., 0., 91., 22.),
            crate::lang::t("照片图库", "Photos"),
            Some(Icon::Image),
            Style::Regular,
            Action::PickPhoto(true),
        );
        self.button(
            area.at(101., 0., 83., 22.),
            crate::lang::t("选取文件…", "Browse…"),
            Action::PickPhoto(false),
        );
    }
    fn profile_form(&mut self, r: Rect) {
        self.d.text(
            r.at(26., 21., 200., 29.),
            crate::lang::t("个人资料", "Profile"),
            font(18).bold(),
            self.p.text,
        );
        self.d.text(
            r.at(r.w - 132., 21., 105., 29.),
            appearance::VERSION,
            font(12).right(),
            self.p.secondary,
        );
        self.avatar(
            r.at(26., 66., 72., 72.),
            &self.a.form.author,
            self.a.form.new_photo,
        );
        self.field(
            r.at(116., 65., 348., 28.),
            Field::Author,
            crate::lang::t("署名（选填）", "Byline (optional)"),
        );
        self.presets(r.at(114., 105., 161., 24.), 27.);
        self.photo_buttons(r.at(280., 106., 184., 22.));
        self.language_options(r.at(26., 154., 438., 32.));
        self.button(
            r.at(26., 198., 210., 29.),
            crate::lang::t("查看协议", "Agreements"),
            Action::Consent(consent::Command::Read(0)),
        );
        self.button(
            r.at(252., 198., 212., 29.),
            crate::lang::t("浏览器扩展", "Browser extension"),
            Action::Consent(consent::Command::Browser),
        );
        self.update_settings(r.at(26., 245., 438., 154.));
        self.d.text(
            r.at(26., 424., 194., 28.),
            crate::lang::t("资料仅存于此设备。", "Your data stays on this device."),
            font(11),
            self.p.secondary,
        );
        self.actions(r, crate::lang::t("保存", "Save"), true);
    }
    fn project_form(&mut self, r: Rect, panel: Panel) {
        let c = r.inset(21., 0.);
        if panel == Panel::Interval {
            self.d.text(
                c.row(17., 26.),
                crate::lang::t("自定义截图间隔", "Custom capture interval"),
                font(15).bold(),
                self.p.text,
            );
            self.field(c.at(0., 54., 98., 29.), Field::Seconds, "5–3600");
            self.d.text(
                c.at(110., 54., 145., 29.),
                crate::lang::t("秒（5–3600）", "seconds (5–3600)"),
                font(13),
                self.p.text,
            );
            self.actions(
                r,
                crate::lang::t("应用", "Apply"),
                self.a
                    .field(Field::Seconds)
                    .trim()
                    .parse::<u64>()
                    .is_ok_and(|s| (5..=3600).contains(&s)),
            );
        } else {
            let new = panel == Panel::New;
            self.d.text(
                c.row(15., 26.),
                if new {
                    crate::lang::t("新建写作项目", "New Writing Project")
                } else {
                    crate::lang::t("重命名写作项目", "Rename Project")
                },
                font(16).bold(),
                self.p.text,
            );
            self.field(
                c.row(52., 28.),
                Field::Title,
                crate::lang::t(
                    "项目名称（例如：物理论文）",
                    "Project name (e.g. Physics essay)",
                ),
            );
            self.actions(
                r,
                if new {
                    crate::lang::t("创建", "Create")
                } else {
                    crate::lang::t("保存", "Save")
                },
                !self.a.field(Field::Title).trim().is_empty() && !self.a.locked(),
            )
        }
    }
    fn frame(&mut self, r: Rect, i: usize) {
        let Some(p) = self.a.project() else { return };
        let Some(f) = p.frames.get(i) else { return };
        let c = r.inset(18., 0.);
        let head = c.row(17., 28.);
        self.d.text(
            head.at(0., 0., 100., 28.),
            &format!("#{:02} / {}", i + 1, p.frames.len()),
            font(14).strong(),
            self.p.text,
        );
        let bytes = fs::metadata(p.dir().join(&f.file)).map_or(0, |m| m.len() as i64);
        self.d.text(
            head.at(108., 0., c.w - 280., 28.),
            &format!(
                "{}    ({}×{}, {})",
                display_time(&f.time),
                f.width,
                f.height,
                file_size(bytes)
            ),
            font(12),
            self.p.secondary,
        );
        self.icon_button(
            head.at(c.w - 153., 0., 34., 28.),
            Icon::Left,
            crate::lang::t("上一张", "Previous"),
            Action::FrameStep(i.saturating_sub(1)).when(i > 0),
        );
        self.icon_button(
            head.at(c.w - 111., 0., 34., 28.),
            Icon::Right,
            crate::lang::t("下一张", "Next"),
            Action::FrameStep(i + 1).when(i + 1 < p.frames.len()),
        );
        self.primary(
            head.at(c.w - 65., 0., 65., 28.),
            crate::lang::t("完成", "Done"),
            Action::Dismiss,
        );
        let image = c.row(57., r.h - 122.);
        self.d.fill(image, 8., 0x121212);
        if !self
            .d
            .file(image.inset(6., 6.), &p.dir().join(f.image_name()), 0.)
        {
            self.d.text(
                image,
                crate::lang::t(
                    "无法预览，图片可能已移动。",
                    "Preview unavailable. The image may have moved.",
                ),
                font(14).center(),
                0xffffff,
            )
        }
        let row = c.row(r.h - 47., 29.);
        self.check(
            row.at(0., 0., 126., 29.),
            crate::lang::t("加入导出清单", "Include in Video & Storyboard"),
            f.included,
            Action::SelectFrames(Selection::Frame(i)),
        );
        self.field(
            row.at(134., 0., row.w - 310., 29.),
            Field::Note,
            crate::lang::t("输入截图备注", "Add a screenshot note"),
        );
        self.button(
            row.at(row.w - 164., 0., 90., 29.),
            crate::lang::t("保存备注", "Save Note"),
            Action::SaveNote,
        );
        self.control(
            row.at(row.w - 65., 0., 65., 29.),
            crate::lang::t("删除", "Delete"),
            None,
            Style::Danger,
            Action::Open(Panel::Confirm(Confirm::DeleteFrame(i))).when(self.a.export.is_none()),
        )
    }
    fn options(&mut self, r: Rect) {
        let c = r.inset(21., 0.);
        let f = &self.a.form;
        let o = &f.options;
        self.d.text(
            c.row(15., 26.),
            crate::lang::t("录制设置", "Settings"),
            font(18).bold(),
            self.p.text,
        );
        self.segments(
            c.row(52., 28.),
            &[
                crate::lang::t("录制范围", "Capture area"),
                crate::lang::t("应用与网站", "Apps and websites"),
            ],
            f.options_tab,
            |i| Action::Choose(Pick::OptionsTab, i),
        );
        if f.options_tab == 1 {
            self.tool_settings(c.row(97., c.h - 160.));
            self.actions(r, crate::lang::t("应用", "Apply"), true);
            return;
        }
        let mut y = 98.;
        self.d.text(
            c.at(0., y, 82., 26.),
            crate::lang::t("来源", "Source"),
            font(13),
            self.p.text,
        );
        self.segments(
            c.at(94., y, c.w - 94., 26.),
            &[
                crate::lang::t("所选屏幕", "Selected display"),
                crate::lang::t("所有屏幕", "All displays"),
                crate::lang::t("指定窗口", "Specific window"),
            ],
            f.target.scope,
            |i| Action::Choose(Pick::Scope, i),
        );
        y += 37.;
        if f.target.scope == 0 {
            self.d.text(
                c.at(0., y, 82., 26.),
                crate::lang::t("显示器", "Display"),
                font(13),
                self.p.text,
            );
            self.picker(
                c.at(94., y, c.w - 94., 26.),
                f.target.label(),
                Pick::Display,
                true,
            );
            y += 37.;
        }
        let window = f.target.scope == 2;
        self.d.text(
            c.at(0., y, 82., 26.),
            if window {
                crate::lang::t("窗口", "Window")
            } else {
                crate::lang::t("排除应用", "Excluded apps")
            },
            font(13),
            self.p.text,
        );
        self.picker(
            c.at(94., y, c.w - 140., 26.),
            if window {
                f.target.label()
            } else if o.exclude.is_empty() {
                crate::lang::t("无", "None")
            } else {
                &o.exclude
            },
            if window { Pick::Window } else { Pick::Exclude },
            true,
        );
        self.icon_button(
            c.at(c.w - 37., y, 37., 26.),
            Icon::Refresh,
            crate::lang::t("刷新屏幕、窗口与应用", "Refresh displays, windows and apps"),
            Action::RefreshTargets,
        );
        y += 37.;
        self.d.text(
            c.at(0., y, 82., 26.),
            crate::lang::t("截图间隔", "Interval"),
            font(13),
            self.p.text,
        );
        self.picker(
            c.at(94., y, c.w - 94., 26.),
            &interval(f.seconds),
            Pick::Interval,
            true,
        );
        y += 37.;
        self.d.text(
            c.at(0., y, 82., 26.),
            crate::lang::t("遮挡区域", "Privacy mask"),
            font(13),
            self.p.text,
        );
        self.picker(
            c.at(94., y, c.w - 94., 26.),
            masks()[o.preset],
            Pick::Mask,
            true,
        );
        y += 37.;
        if o.preset == 4 {
            let region = c.row(y, 99.);
            self.d.fill(region, 9., self.p.group);
            self.d.icon(region, Icon::Image, 28., self.p.muted);
            let [x, top, w, h] = o.rect.map(|v| v as f32 / 100.);
            let mask = region.at(x * region.w, top * region.h, w * region.w, h * region.h);
            self.d.alpha(mask, 0., 0, 0.83);
            self.d.border(mask, 0., self.p.accent, 2.);
            self.hit(
                region,
                crate::lang::t("拖动框选要遮挡的位置", "Drag to mask"),
                Action::MaskDrag,
            );
            y += 108.;
            for (i, label) in [
                crate::lang::t("左", "Left"),
                crate::lang::t("上", "Top"),
                crate::lang::t("宽", "Width"),
                crate::lang::t("高", "Height"),
            ]
            .iter()
            .enumerate()
            {
                let col = c.at(i as f32 * 122., y, 116., 25.);
                self.d.text(col, label, font(12), self.p.secondary);
                self.field(col.at(19., 0., 49., 25.), Field::Mask(i), label);
                self.d
                    .text(col.at(70., 0., 18., 25.), "%", font(11), self.p.secondary)
            }
            self.d.text(
                c.row(y + 30., 20.),
                crate::lang::t(
                    "拖动框选要遮挡的位置，按每个目标的宽高比例应用。",
                    "Drag to mask an area. Its size and position scale with the capture area.",
                ),
                font(11),
                self.p.secondary,
            );
            y += 64.;
        }
        self.divider(c.x, c.y + y, c.w);
        self.check(
            c.row(y + 14., 26.),
            crate::lang::t(
                "智能截图 · 跳过相似画面",
                "Smart capture · Skip similar screenshots",
            ),
            o.smart,
            Action::Toggle(Toggle::Smart),
        );
        self.d.text(c.row(y+47.,43.), crate::lang::t("只在录制中读取画面。浏览器正常录制，仅密码管理器或凭据窗口出现在范围内时跳过截图。请先遮挡其他敏感内容。","Screenshots are taken only during capture. Browsers are recorded; only password managers or credential prompts block a shot. Mask other sensitive areas first."),font(12).wrap(),self.p.secondary);
        self.actions(r, crate::lang::t("应用", "Apply"), true);
    }
}

impl Studio<'_> {
    fn policy(&mut self, r: Rect) {
        let f = &self.a.form;
        let c = r.inset(24., 0.);
        let path = f.pending.as_ref().unwrap_or(&self.a.history.state.root);
        let bind = f.pending.is_some();
        self.d.text(
            c.row(19., 30.),
            if bind {
                crate::lang::t("关联工作空间", "Link workspace")
            } else {
                crate::lang::t("记录范围与容量", "Tracking and Storage")
            },
            font(18).bold(),
            self.p.text,
        );
        self.d
            .icon(c.at(0., 59., 22., 30.), Icon::Folder, 18., self.p.secondary);
        self.d.text(
            c.at(29., 55., c.w - 29., 40.),
            path.trim_start_matches(r"\\?\"),
            font(13).wrap(),
            self.p.secondary,
        );
        self.d.text(
            c.at(0., 109., 80., 28.),
            crate::lang::t("默认方式", "Default mode"),
            font(13),
            self.p.text,
        );
        self.segments(
            c.at(86., 109., c.w - 86., 28.),
            &[
                crate::lang::t("仅索引", "Index only"),
                crate::lang::t("保存版本", "Save versions"),
            ],
            f.mode,
            |i| Action::Choose(Pick::Policy, i),
        );
        self.d.text(
            c.row(151., 52.),
            if f.mode == 1 {
                crate::lang::t("读取常用文档和图片，单文件至多 64 MiB。保存副本用于比较和恢复，原件保持不变。","Reads supported documents and images up to 64 MiB each. Saves copies for comparison and recovery. Originals stay in place.")
            } else {
                crate::lang::t("仅记录文件名、大小、时间和文件标识。已单独指定保存版本的文件沿用自己的设置。","Records only file name, size, time and identifier. Per-file version settings still apply.")
            },
            font(13).wrap(),
            self.p.secondary,
        );
        self.d.text(
            c.at(0., 214., 80., 28.),
            crate::lang::t("排除项目", "Exclusions"),
            font(13),
            self.p.text,
        );
        self.field(
            c.at(86., 214., c.w - 86., 28.),
            Field::Excluded,
            crate::lang::t(
                "例如 私人, *.jpg, 草稿/附件",
                "Example: Personal, *.jpg, Draft/Attachments",
            ),
        );
        self.d.text(
            c.at(0., 258., 180., 28.),
            crate::lang::t("版本库上限", "Version storage limit"),
            font(13),
            self.p.text,
        );
        self.field(c.at(c.w - 139., 258., 97., 28.), Field::Quota, "0");
        self.d.text(
            c.at(c.w - 36., 258., 36., 28.),
            "MiB",
            font(13),
            self.p.secondary,
        );
        self.d.text(
            c.row(303., 43.),
            crate::lang::t("0 表示不设上限。达到上限后仅登记变动，已有版本不会自动删除。","Set 0 for no limit. At the limit, only changes are logged. Previous versions are kept."),
            font(12).wrap(),
            self.p.secondary,
        );
        self.check(
            c.row(350., 24.),
            crate::lang::t(
                "未录制时自动检查文件，重开应用时校验历史",
                "Check files outside recording and verify history on reopen",
            ),
            f.automatic,
            Action::Toggle(Toggle::Automatic),
        );
        self.actions(
            r,
            if bind {
                crate::lang::t("关联", "Linked")
            } else {
                crate::lang::t("应用", "Apply")
            },
            self.a
                .field(Field::Quota)
                .parse::<i64>()
                .is_ok_and(|n| (0..=1_048_576).contains(&n))
                && !self.a.history.busy(),
        );
    }
    fn storage(&mut self, r: Rect) {
        let a = self.a;
        let stats = &a.history.state.usage;
        let c = r.inset(24., 0.);
        self.d.text(
            c.row(18., 30.),
            crate::lang::t("项目存储空间", "Project Storage"),
            font(18).bold(),
            self.p.text,
        );
        self.primary(
            c.at(c.w - 64., 18., 64., 27.),
            crate::lang::t("完成", "Done"),
            Action::Dismiss,
        );
        self.d.text(
            c.row(58., 42.),
            &file_size(stats.database + stats.screenshots + stats.managed + stats.exports),
            font(30).strong(),
            self.p.text,
        );
        let block = c.row(113., 237.);
        self.d.fill(block, 14., self.p.group);
        let inner = block.inset(16., 0.);
        for (i, (key, value)) in [
            (crate::lang::t("截图", "Screenshots"), stats.screenshots),
            (
                crate::lang::t("历史数据库与索引", "History and index"),
                stats.database,
            ),
            (crate::lang::t("托管文件", "Managed files"), stats.managed),
            (
                crate::lang::t("其他项目文件", "Other project files"),
                stats.exports,
            ),
            (
                crate::lang::t("版本及资料原始大小", "Original versions and sources"),
                stats.logical,
            ),
            (
                crate::lang::t("去重压缩后的对象", "Compressed unique objects"),
                stats.stored,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let row = inner.row(11. + i as f32 * 29. + if i > 3 { 12. } else { 0. }, 24.);
            self.d.text(row, key, font(13), self.p.text);
            self.d
                .text(row, &file_size(value), font(13).right(), self.p.secondary);
        }
        self.divider(inner.x, inner.y + 130., inner.w);
        self.d.text(
            inner.row(201., 24.),
            &translated_format!(
                "{} 个版本 · {} 个独立对象 · {} 个增量",
                "{} versions · {} objects · {} deltas",
                stats.versions,
                stats.objects,
                stats.deltas
            ),
            font(12),
            self.p.secondary,
        );
        let idle = !a.history.busy();
        self.button(
            c.at(0., 365., 106., 27.),
            crate::lang::t("校验完整性", "Verify"),
            Action::Run("verify", String::new()).when(idle),
        );
        self.button(
            c.at(117., 365., 192., 27.),
            &translated_format!("清除缓存 · {}", "Clear cache · {}", file_size(stats.cache)),
            Action::Run("clear-cache", String::new()).when(idle),
        );
        self.d.text(
            c.at(0., 406., 125., 29.),
            crate::lang::t("每个文件保留最近", "Keep latest"),
            font(13),
            self.p.text,
        );
        self.field(c.at(126., 406., 75., 29.), Field::Keep, "10");
        self.d.text(
            c.at(209., 406., 38., 29.),
            crate::lang::t("版", "versions per file"),
            font(13),
            self.p.text,
        );
        let keep = a.field(Field::Keep).trim();
        self.button(
            c.at(c.w - 141., 407., 141., 27.),
            crate::lang::t("预览清理范围…", "Review Cleanup…"),
            Action::Run("estimate", keep.into()).when(
                idle && !a.running && keep.parse::<u32>().is_ok_and(|k| (1..=1000).contains(&k)),
            ),
        );
        self.d.text(
            c.row(456., 54.),
            if !idle {
                crate::lang::t("正在处理…", "Working…")
            } else if a.notice.is_empty() {
                crate::lang::t(
                    "容量上限可在工作空间的记录设置中调整。",
                    "Adjust the storage limit in workspace tracking settings.",
                )
            } else {
                &a.notice
            },
            font(12).wrap(),
            self.p.secondary,
        )
    }
    fn prompt(&mut self, r: Rect, prompt: Prompt) {
        let c = r.inset(22., 0.);
        let link = prompt == Prompt::Link;
        self.d.text(
            c.row(17., 30.),
            match prompt {
                Prompt::Link => crate::lang::t("添加网页链接", "Add Web Link"),
                Prompt::Note(_) => crate::lang::t("添加资料笔记", "Add Source Note"),
            },
            font(18).bold(),
            self.p.text,
        );
        let top = 60.;
        self.field(
            c.row(top, if link { 29. } else { r.h - top - 69. }),
            Field::Body,
            if link {
                "https://"
            } else {
                crate::lang::t("输入内容", "Enter text")
            },
        );
        self.actions(
            r,
            crate::lang::t("保存", "Save"),
            !self.a.field(Field::Body).trim().is_empty() && !self.a.history.busy(),
        )
    }
    fn citation(&mut self, r: Rect) {
        let c = r.inset(24., 0.);
        self.d.text(
            c.row(17., 31.),
            crate::lang::t("编辑引用", "Edit citation"),
            font(18).bold(),
            self.p.text,
        );
        for (i, label) in [
            crate::lang::t("标题", "Title"),
            crate::lang::t("作者", "Author"),
            crate::lang::t("日期或年份", "Date or year"),
            crate::lang::t("刊物或出版社", "Publication or publisher"),
            crate::lang::t("页码或章节", "Page or chapter"),
            crate::lang::t("来源网址", "Source URL"),
        ]
        .iter()
        .enumerate()
        {
            let row = c.row(65. + 40. * i as f32, 27.);
            self.d.text(row, label, font(13), self.p.text);
            self.field(
                row.at(103., 0., row.w - 103., row.h),
                Field::Citation(i),
                label,
            );
        }
        self.actions(r, crate::lang::t("保存", "Save"), !self.a.history.busy())
    }
    fn associate(&mut self, r: Rect, id: i64) {
        let a = self.a;
        let c = r.inset(22., 0.);
        self.d.text(
            c.row(17., 31.),
            crate::lang::t("关联到文档版本", "Link a Document Version"),
            font(18).bold(),
            self.p.text,
        );
        self.field(
            c.row(61., 28.),
            Field::Associate,
            crate::lang::t("搜索文件", "Search files"),
        );
        let q = a.field(Field::Associate).to_lowercase();
        let existing = a.history.source(id);
        let items: Vec<_> = a
            .history
            .state
            .entries
            .iter()
            .filter(|v| {
                library::is_version(v)
                    && !existing.is_some_and(|s| s.related.contains(&v.id))
                    && v.name.to_lowercase().contains(&q)
            })
            .collect();
        let view = c.row(104., 251.);
        if items.is_empty() {
            self.empty(
                view,
                Icon::Versions,
                crate::lang::t("没有可关联的版本", "No versions available"),
                "",
            )
        }
        self.scroll(view, Zone::Modal, items.len() as f32 * 57., |u, y| {
            for (i, v) in items.iter().enumerate() {
                let row = rect(view.x, y + 57. * i as f32, view.w, 56.);
                if !row.intersection(view).visible() {
                    continue;
                }
                u.hover(row, false, 9.);
                u.d.icon(row.at(6., 0., 32., row.h), Icon::Document, 21., u.p.accent);
                u.d.text(
                    row.at(46., 6., row.w - 110., 22.),
                    file_title(&v.name),
                    font(13).strong(),
                    u.p.text,
                );
                u.d.text(
                    row.at(46., 29., row.w - 110., 18.),
                    &display_time(&v.time),
                    font(11),
                    u.p.secondary,
                );
                u.d.text(
                    row.inset(12., 0.),
                    crate::lang::t("关联", "Linked"),
                    font(13).right(),
                    u.p.accent,
                );
                u.hit(
                    row,
                    &v.name,
                    Action::Run("associate", format!("{id}\n{}", v.id)).when(!a.history.busy()),
                );
            }
        });
        self.button(
            c.at(c.w - 64., 369., 64., 28.),
            crate::lang::t("取消", "Cancel"),
            Action::Dismiss,
        )
    }
    fn confirm(&mut self, r: Rect, kind: Confirm) {
        let a = self.a;
        let (title,detail,caption,danger):(&str,String,&str,bool)=match kind{
            Confirm::DeleteProject(i)=>(crate::lang::t("删除写作项目？","Delete Writing Project?"),translated_format!("将删除「{}」中的 {} 张截图、版本、资料与项目内导出文件。关联目录中的原件不受影响。","Delete {} and its {} screenshots, versions, sources and local exports? Linked originals stay in place.",a.projects[i].title,a.projects[i].frames.len()),crate::lang::t("删除","Delete"),true),
            Confirm::DeleteFrame(_)=>(crate::lang::t("确认删除截图？","Delete Screenshot?"),crate::lang::t("将永久删除这张截图，分镜仍会保留截图时间。","Permanently delete this screenshot? Its timestamp will remain.").into(),crate::lang::t("删除","Delete"),true),
            Confirm::DeleteExcluded=>(crate::lang::t("删除全部未选截图？","Delete All Excluded Screenshots?"),crate::lang::t("将永久删除未选的截图，分镜仍会保留截图时间。","Permanently delete excluded screenshots? Their timestamps will remain.").into(),crate::lang::t("确认删除","Delete Excluded"),true),
            Confirm::Managed=>(crate::lang::t("使用托管工作空间？","Use a managed workspace?"),crate::lang::t("在项目内使用单独的文件夹，可以选择要复制的文件。切换后保留原工作空间的历史。","Keep a separate folder in this project and choose what to copy. History from your previous workspace will be kept.").into(),crate::lang::t("创建或打开托管文件夹","Create or Open Managed Folder"),false),
            Confirm::CopyFiles=>(crate::lang::t("复制到托管工作空间？","Copy to managed workspace?"),translated_format!("共 {} 个文件，约 {}。原文件保持不变，已有文件不会被覆盖。","{} files, about {}. Originals stay in place. Existing files will be kept.",a.form.batch.len(),file_size(a.form.batch.iter().filter_map(|p|fs::metadata(p).ok()).map(|m|m.len() as i64).sum())),crate::lang::t("复制","Copy"),false),
            Confirm::Unbind=>(crate::lang::t("解除当前工作空间？","Unlink this workspace?"),crate::lang::t("原文件不会被修改，录制时将停止检查此文件夹。","Original files remain unchanged. Folder checks stop.").into(),crate::lang::t("解除关联，保留已有版本","Unlink and keep versions"),false),
            Confirm::Remove(_)=>(crate::lang::t("移除这条资料与批注？","Remove this source and its annotations?"),crate::lang::t("此项将从本项目的资料库和搜索索引中移除，保留其他版本仍在使用的内容。","Remove this item from Research and search. Content needed by other versions is retained.").into(),crate::lang::t("移除","Remove"),true),
            Confirm::Archive=>(crate::lang::t("导出项目归档？","Export project archive?"),crate::lang::t("包含已保存版本、资料、未选截图、备注及统计，不含仅索引的原件或文件夹授权。ZIP 未加密，请妥善保管。","Includes versions, sources, excluded captures, notes and totals. Index-only originals and folder permissions stay out. Keep the unencrypted ZIP private.").into(),crate::lang::t("选择位置…","Choose Location…"),false),
            Confirm::Prune=>(crate::lang::t("清理历史版本？","Remove older versions?"),translated_format!("将移除 {} 个旧版本快照，预计可回收 {} 的对象数据。固定版本、有关联的版本和还原所需的数据会保留。此操作无法撤销。","Remove {} older snapshots and reclaim about {}. Pinned, linked and required data is retained. This cannot be undone.",a.history.state.usage.expiring,file_size(a.history.state.usage.reclaimable)),crate::lang::t("确认清理","Remove Versions"),true),
            Confirm::DiscardNote=>(crate::lang::t("放弃对说明的更改？","Discard note changes?"),crate::lang::t("本次编辑的文字、截图和关联内容将丢失，已保存的版本不受影响。","Unsaved text, images and links will be lost. Saved versions will remain.").into(),crate::lang::t("放弃","Discard"),true),
            Confirm::LeaveReader|Confirm::DiscardPage(_)=>(crate::lang::t("放弃未保存的批注？","Discard unsaved annotations?"),crate::lang::t("此操作会丢弃当前尚未保存的内容。","Unsaved changes will be lost.").into(),crate::lang::t("放弃","Discard"),true)
        };
        let c = r.inset(25., 0.);
        self.d
            .text(c.row(20., 29.), title, font(18).bold(), self.p.text);
        self.d
            .text(c.row(61., 79.), &detail, font(13).wrap(), self.p.secondary);
        if danger {
            self.button(
                c.at(c.w - 178., 156., 77., 29.),
                crate::lang::t("取消", "Cancel"),
                Action::Dismiss,
            );
            self.control(
                c.at(c.w - 88., 156., 88., 29.),
                caption,
                None,
                Style::Danger,
                Action::Save,
            );
            self.scene.default = Action::Dismiss;
        } else {
            self.actions(r, caption, true)
        }
    }
}
