use super::*;

pub(super) fn interval(s: u64) -> String {
    if CAPTURE_INTERVALS_SECONDS.contains(&s) && s >= 60 {
        format!("{} 分钟", s / 60)
    } else {
        format!("{s} 秒")
    }
}
impl Studio<'_> {
    pub(super) fn header(&mut self, r: Rect, project: &Project) -> Rect {
        let a = self.a;
        let p = self.p;
        let versions = a.history.state.usage.versions;
        let head = r.inset(22., 0.);
        self.d.text(
            head.at(0., 15., head.w - 248., 25.),
            &project.title,
            font(18).bold(),
            p.text,
        );
        let mut label = format!(
            "{}   ·   {} 张截图",
            navigation::duration(project.seconds),
            project.frames.len()
        );
        if versions > 0 {
            label += &format!("   ·   {versions} 个版本");
        }
        if a.history.busy() {
            label += "   ·   正在更新…"
        }
        self.d.text(
            head.at(0., 39., head.w - 212., 18.),
            &label,
            font(11),
            p.secondary,
        );
        if project.archived {
            self.button(
                head.at(head.w - 211., 23., 86., 27.),
                "取消归档",
                Action::Archive(a.selected).when(!a.locked()),
            )
        }
        self.popup(
            head.at(head.w - 110., 24., 62., 26.),
            "",
            Some(Icon::Menu),
            Popup::More,
            true,
        );
        self.profile(head.at(head.w - 32., 20., 32., 32.));
        let row = head.row(66., 31.);
        let mut x = 0.;
        let capturing = a.capture_worker.pending();
        if a.running {
            self.control(
                row.at(x, 2., 73., 27.),
                if a.paused { "继续" } else { "暂停" },
                Some(if a.paused { Icon::Play } else { Icon::Pause }),
                Style::Quiet,
                Action::Pause,
            );
            x += 81.;
            self.control(
                row.at(x, 2., 73., 27.),
                "停止",
                Some(Icon::Stop),
                Style::Quiet,
                Action::Stop,
            );
            x += 82.;
        } else {
            self.control(
                row.at(x, 0., 111., 31.),
                "开始截图",
                Some(Icon::Record),
                Style::Quiet,
                Action::Start(false).when(!project.archived && !capturing),
            );
            x += 120.;
        }
        if !a.files_only {
            self.control(
                row.at(x, 3., 40., 25.),
                "",
                Some(Icon::Options),
                Style::Regular,
                Action::Open(Panel::Options).when((!a.running || a.paused) && !capturing),
            );
            if let Some(h) = self
                .scene
                .hits
                .last_mut()
                .filter(|h| h.action == Action::Open(Panel::Options))
            {
                h.label = "录制范围、智能截图与隐私".into()
            }
            x += 49.;
            if a.running && !a.paused {
                self.d.text(
                    row.at(x, 0., (row.w - x - 272.).min(270.), 31.),
                    a.targets.label(),
                    font(13),
                    p.secondary,
                );
            } else {
                if a.targets.scope == 0 {
                    self.picker(
                        row.at(x, 2.5, 155., 26.),
                        a.targets.label(),
                        Pick::Display,
                        !capturing,
                    )
                } else {
                    self.d.text(
                        row.at(x, 0., 155., 31.),
                        a.targets.label(),
                        font(13),
                        p.secondary,
                    )
                }
                x += 166.;
                self.picker(
                    row.at(x, 2.5, 108., 26.),
                    &interval(project.interval_seconds()),
                    Pick::Interval,
                    !capturing,
                );
            }
            if !a.paused {
                self.control(
                    row.at(row.w - 108., 2., 108., 27.),
                    "立即截图",
                    Some(Icon::Cam),
                    Style::Quiet,
                    Action::Capture.when(!project.archived && !capturing),
                );
            }
        }
        if a.running {
            let status = if a.paused {
                "已暂停".into()
            } else if a.files_only {
                if a.ai.files_and_ai {
                    "文件与 AI 活动"
                } else {
                    "仅记录文件"
                }
                .into()
            } else {
                let secs = a
                    .next
                    .unwrap_or_else(Instant::now)
                    .saturating_duration_since(Instant::now())
                    .as_secs_f32()
                    .ceil() as i32;
                format!("{secs} 秒后截图")
            };
            let w = self.d.measure(&status, font(12), 180.).0 + 18.;
            let right = if a.paused || a.files_only {
                row.end()
            } else {
                row.end() - 122.
            };
            self.d.circle(
                right - w + 4.,
                row.cy(),
                3.5,
                if a.paused { 0xff9500 } else { 0xff3b30 },
            );
            self.d.text(
                rect(right - w + 12., row.y, w - 12., row.h),
                &status,
                font(12),
                p.text,
            );
        }
        let mut top = 110.;
        if a.page == Page::Capture {
            use activity_editor::Command;
            let row = head.row(top - 6., 26.);
            self.link(
                row.at(0., 0., 124., 26.),
                "活动统计与 AI…",
                Action::Open(Panel::Activity),
            );
            let feedback = &a.ai.feedback;
            let label = if !feedback.tool.is_empty() {
                format!(
                    "{} · {}",
                    feedback.tool,
                    essay_history::report::duration(feedback.elapsed)
                )
            } else if !feedback.web.is_empty() {
                format!("网站 · {}", feedback.web)
            } else if a.running && a.files_only && !a.ai.files_and_ai {
                "本次未开启 AI 识别".into()
            } else if a.ai.consent.enabled() {
                "已允许本项目在记录时识别 AI 工具".into()
            } else {
                "可手动添加使用说明".into()
            };
            self.d.text(
                row.at(134., 0., row.w - 365., 26.),
                &label,
                font(12),
                p.secondary,
            );
            if !a.running && !a.history.state.root.is_empty() && !project.archived {
                self.link(
                    row.at(row.w - 227., 0., 100., 26.),
                    "仅记录文件",
                    Action::Start(true).when(!capturing),
                );
                self.link(
                    row.at(row.w - 125., 0., 125., 26.),
                    "文件与 AI 活动",
                    Action::Ai(Command::Start).when(!capturing && a.ai.consent.enabled()),
                );
            }
            top += 32.;
        }
        self.divider(r.x, r.y + top, r.w);
        top += 1.;
        if !a.notice.is_empty() {
            let n = head.row(top + 2., 28.);
            self.d.text(
                n.at(0., 0., n.w - 50., n.h),
                &a.notice,
                font(12),
                p.secondary,
            );
            self.link(n.at(n.w - 42., 2., 42., 24.), "关闭", Action::CloseNotice);
            top += 32.;
        }
        r.row(top, r.h - top)
    }
    pub(super) fn captures(&mut self, area: Rect, p: &Project) {
        if p.frames.is_empty() {
            let note = format!(
                "点击「开始截图」后，每 {} 秒检查一次所选范围。",
                p.interval_seconds()
            );
            self.empty(
                area,
                Icon::Photos,
                "暂无截图",
                if self.a.files_only {
                    "仅记录文件期间不会获取屏幕画面。"
                } else {
                    &note
                },
            );
            return;
        }
        let selected = p.selected_count();
        let total = p.frames.len();
        let row = area.inset(18., 0.).row(10., 27.);
        self.segments(
            row.at(0., 0., 210., 27.),
            &["全部", "已选", "未选"],
            self.a.filter,
            |i| Action::Choose(Pick::Filter, i),
        );
        let text = format!("已选 {selected} / 共 {total} 张");
        let count = (row.w - 490.).clamp(110., 145.);
        self.d.text(
            row.at(221., 0., count, 27.),
            &text,
            font(11),
            self.p.secondary,
        );
        let mut x = 221. + count + 4.;
        for (label, w, selection, enabled) in [
            ("全选", 41., Selection::All, selected != total),
            ("全不选", 56., Selection::None, selected > 0),
            ("反选", 41., Selection::Invert, true),
        ] {
            self.link(
                row.at(x, 0., w, 27.),
                label,
                Action::SelectFrames(selection).when(enabled),
            );
            x += w + 3.;
        }
        if total > selected {
            self.control(
                row.at(x, 0., (row.w - x).min(143.), 27.),
                &format!("删除未选 ({})", total - selected),
                None,
                Style::Danger,
                Action::Open(Panel::Confirm(Confirm::DeleteExcluded)),
            );
        }
        let list = area.row(47., area.h - 47.);
        let cols = (((list.w - 36. + 14.) / 219.).floor() as usize).max(1);
        let w = ((list.w - 36. + 14.) / cols as f32 - 14.).min(260.);
        let image_h = (w - 20.) * 0.625;
        let items: Vec<_> = p
            .frames
            .iter()
            .enumerate()
            .filter(|(_, f)| self.a.filter == 0 || f.included == (self.a.filter == 1))
            .collect();
        if items.is_empty() {
            self.empty(list, Icon::Photos, "当前筛选条件下没有截图", "");
            return;
        }
        let heights: Vec<_> = items
            .chunks(cols)
            .map(|chunk| {
                image_h
                    + 47.
                    + if chunk.iter().any(|(_, f)| !f.note.trim().is_empty()) {
                        20.
                    } else {
                        0.
                    }
            })
            .collect();
        let height = heights.iter().sum::<f32>() + 14. * heights.len() as f32 + 22.;
        let dir = p.dir();
        self.scroll(list, Zone::Main, height, |u, start| {
            let mut y = start + 18.;
            for (chunk, h) in items.chunks(cols).zip(heights) {
                if y + h > list.y && y < list.bottom() {
                    for (col, &(i, frame)) in chunk.iter().enumerate() {
                        let r = rect(list.x + 18. + (w + 14.) * col as f32, y, w, h);
                        let img = r.at(10., 10., w - 20., image_h);
                        u.d.fill(r, 14., u.p.group);
                        u.d.border(
                            r,
                            14.,
                            if frame.included {
                                mix(u.p.accent, u.p.canvas, 0.26)
                            } else {
                                u.p.line
                            },
                            if frame.included { 1.5 } else { 1. },
                        );
                        u.d.fill(img, 6., u.p.control);
                        if !u.d.file(img, &dir.join(frame.image_name()), 5.) {
                            u.d.icon(img, Icon::Image, 30., u.p.secondary)
                        }
                        if !frame.included {
                            u.d.alpha(img, 6., u.p.group, 0.55)
                        }
                        let badge = img.at(7., 7., if frame.included { 44. } else { 78. }, 20.);
                        u.d.alpha(badge, 10., 0, 0.68);
                        u.d.text(
                            badge,
                            &format!(
                                "#{:02}{}",
                                i + 1,
                                if frame.included { "" } else { "  未选" }
                            ),
                            font(11).bold().center(),
                            0xffffff,
                        );
                        u.register(
                            r,
                            "查看大图",
                            Action::Open(Panel::Frame(i)),
                            Some(Popup::Frame(i)),
                        );
                        let check = img.at(img.w - 29., 7., 22., 22.);
                        u.d.alpha(
                            check,
                            11.,
                            if frame.included { u.p.accent } else { 0 },
                            if frame.included { 1. } else { 0.45 },
                        );
                        u.d.border(check, 11., 0xffffff, 1.6);
                        if frame.included {
                            u.d.icon(check, Icon::Check, 15., 0xffffff)
                        }
                        u.hit(
                            check.inset(-3., -3.),
                            if frame.included {
                                "取消选择"
                            } else {
                                "选择截图"
                            },
                            Action::SelectFrames(Selection::Frame(i)),
                        );
                        let bar = rect(img.x, img.bottom() + 5., img.w, 23.);
                        let time = display_time(&frame.time);
                        u.d.text(
                            bar.at(0., 0., 76., 23.),
                            time.split_whitespace().last().unwrap_or(""),
                            font(12).strong(),
                            u.p.text,
                        );
                        if frame.width != 0 {
                            u.d.text(
                                bar.at(75., 0., bar.w - 102., 23.),
                                &format!("{}×{}", frame.width, frame.height),
                                font(11).right(),
                                u.p.secondary,
                            )
                        }
                        let trash = bar.at(bar.w - 22., 0., 22., 23.);
                        u.d.icon(trash, Icon::Trash, 14., u.p.remove);
                        u.hit(
                            trash,
                            "删除此截图",
                            Action::Open(Panel::Confirm(Confirm::DeleteFrame(i)))
                                .when(u.a.export.is_none()),
                        );
                        if !frame.note.is_empty() {
                            u.d.text(bar.row(22., 18.), &frame.note, font(11), u.p.secondary)
                        }
                    }
                }
                y += h + 14.;
                if y >= list.bottom() {
                    break;
                }
            }
        })
    }
}
