use super::*;

pub(super) fn interval(s: u64) -> String {
    if CAPTURE_INTERVALS_SECONDS.contains(&s) && s >= 60 {
        translated_format!("{} 分钟", "{} min", s / 60)
    } else {
        translated_format!("{s} 秒", "{s} s")
    }
}
impl Studio<'_> {
    pub(super) fn header(&mut self, r: Rect, project: &Project) -> Rect {
        let a = self.a;
        let p = self.p;
        let versions = a.history.state.usage.versions;
        let head = r.inset(22., 0.);
        let capturing = a.capture_worker.pending();
        let preview = !a.running
            && a.page != Page::Export
            && (!project.events.is_empty()
                || !project.frames.is_empty()
                || !project.deleted.is_empty()
                || !a.history.state.entries.is_empty());
        let mut right = head.w - 120.;
        if project.archived {
            right -= 95.;
            self.button(
                head.at(right, 21., 86., 27.),
                crate::lang::t("取消归档", "Restore"),
                Action::Archive(a.selected).when(!a.locked()),
            );
        }
        if preview {
            right -= 110.;
            self.link(
                head.at(right, 21., 104., 27.),
                crate::lang::t("预览报告", "Review report"),
                Action::Open(Panel::Report).when(!a.busy() && !capturing),
            );
        }
        right -= 111.;
        self.link(
            head.at(right, 21., 105., 27.),
            crate::lang::t("AI 活动与声明", "AI activity"),
            Action::Open(Panel::Activity),
        );
        self.d.text(
            head.at(0., 15., right - 10., 25.),
            &project.title,
            font(18).bold(),
            p.text,
        );
        let mut label = translated_format!(
            "{}   ·   {} 张截图",
            "{}   ·   {} captures",
            navigation::duration(project.seconds),
            project.frames.len()
        );
        if versions > 0 {
            label += &translated_format!("   ·   {versions} 个版本", "   ·   {versions} versions");
        }
        if a.history.busy() {
            label += crate::lang::t("   ·   正在更新…", "   ·   Updating…")
        }
        self.d.text(
            head.at(0., 39., right - 8., 18.),
            &label,
            font(11),
            p.secondary,
        );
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
        if a.running {
            self.control(
                row.at(x, 2., 73., 27.),
                if a.paused {
                    crate::lang::t("继续", "Continue")
                } else {
                    crate::lang::t("暂停", "Pause")
                },
                Some(if a.paused { Icon::Play } else { Icon::Pause }),
                Style::Quiet,
                Action::Pause,
            );
            x += 81.;
            self.control(
                row.at(x, 2., 73., 27.),
                crate::lang::t("停止", "Stop"),
                Some(Icon::Stop),
                Style::Quiet,
                Action::Stop,
            );
            x += 82.;
        } else {
            let start_w = if crate::lang::english() { 134. } else { 111. };
            self.control(
                row.at(x, 0., start_w, 31.),
                crate::lang::t("开始录制", "Start recording"),
                Some(Icon::Record),
                Style::Quiet,
                Action::Start.when(!project.archived && !capturing),
            );
            x += start_w + 9.;
        }
        if !a.running || a.paused {
            self.control(
                row.at(x, 2., 107., 27.),
                crate::lang::t("录制设置", "Settings"),
                Some(Icon::Options),
                Style::Regular,
                Action::Open(Panel::Options).when(!capturing && !project.archived),
            );
            x += 120.;
        }
        let width = (row.w
            - x
            - if a.paused {
                82.
            } else if a.running {
                260.
            } else {
                0.
            })
        .max(0.);
        let summary = translated_format!(
            "{}    每 {}",
            "{}    Every {}",
            a.targets.label(),
            interval(project.interval_seconds())
        );
        self.d.text(
            row.at(
                x,
                if a.running { 0. } else { -3. },
                width,
                if a.running { 31. } else { 19. },
            ),
            &summary,
            font(13),
            p.text,
        );
        if !a.running {
            self.d.text(
                row.at(x, 16., width, 18.),
                crate::lang::t(
                    "所选画面、前台应用和已授权网站",
                    "Screen, foreground apps and permitted sites",
                ),
                font(11),
                p.secondary,
            );
        } else if !a.paused {
            self.control(
                row.at(row.w - 108., 2., 108., 27.),
                crate::lang::t("立即截图", "Capture Now"),
                Some(Icon::Cam),
                Style::Quiet,
                Action::Capture.when(!project.archived && !capturing),
            );
        }
        if a.running {
            let status = if a.paused {
                crate::lang::t("已暂停", "Paused").into()
            } else {
                let secs = a
                    .next
                    .unwrap_or_else(Instant::now)
                    .saturating_duration_since(Instant::now())
                    .as_secs_f32()
                    .ceil() as i32;
                translated_format!("{secs} 秒后截图", "Next in {secs} s")
            };
            let w = self.d.measure(&status, font(12), 180.).0 + 18.;
            let right = if a.paused {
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
        if a.running {
            let row = head.row(top - 6., 26.);
            let feedback = &a.ai.feedback;
            let warning = a.running && !a.paused && a.coverage_issue().is_some();
            let label = if a.paused {
                crate::lang::t(
                    "已暂停，屏幕和活动均停止采样。",
                    "Recording paused. No activity is being sampled.",
                )
                .into()
            } else if warning {
                a.coverage_issue().unwrap_or_default().into()
            } else if !feedback.tool.is_empty() {
                format!(
                    "{}   {}     {}",
                    feedback.tool,
                    crate::lang::duration(feedback.elapsed),
                    crate::lang::web_status(&feedback.web_code)
                )
            } else {
                translated_format!(
                    "前台应用和 AI 网站     {}",
                    "Apps and AI sites     {}",
                    crate::lang::web_status(&feedback.web_code)
                )
            };
            self.d.text(
                row,
                &label,
                font(12),
                if warning { p.remove } else { p.secondary },
            );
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
            self.link(
                n.at(n.w - 42., 2., 42., 24.),
                crate::lang::t("关闭", "Close"),
                Action::CloseNotice,
            );
            top += 32.;
        }
        r.row(top, r.h - top)
    }
    pub(super) fn captures(&mut self, area: Rect, p: &Project) {
        if p.frames.is_empty() {
            self.empty(
                area,
                Icon::Photos,
                crate::lang::t("暂无截图", "No screenshots captured yet"),
                if self.a.running {
                    ""
                } else {
                    crate::lang::t(
                        "开始录制后，截图会显示在这里。",
                        "Start recording to save screenshots here.",
                    )
                },
            );
            return;
        }
        let selected = p.selected_count();
        let total = p.frames.len();
        let row = area.inset(18., 0.).row(10., 27.);
        self.segments(
            row.at(0., 0., 210., 27.),
            &[
                crate::lang::t("全部", "All"),
                crate::lang::t("已选", "Selected"),
                crate::lang::t("未选", "Excluded"),
            ],
            self.a.filter,
            |i| Action::Choose(Pick::Filter, i),
        );
        let text = translated_format!(
            "已选 {selected} / 共 {total} 张",
            "{selected} / {total} selected"
        );
        let count = (row.w - 490.).clamp(110., 145.);
        self.d.text(
            row.at(221., 0., count, 27.),
            &text,
            font(11),
            self.p.secondary,
        );
        self.popup(
            row.at(row.w - 119., 0., 119., 27.),
            crate::lang::t("管理截图", "Manage screenshots"),
            None,
            Popup::Screenshots,
            true,
        );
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
            self.empty(
                list,
                Icon::Photos,
                crate::lang::t("当前筛选条件下没有截图", "No screenshots match this filter"),
                "",
            );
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
                                if frame.included {
                                    ""
                                } else {
                                    crate::lang::t("  未选", "  Excluded")
                                }
                            ),
                            font(11).bold().center(),
                            0xffffff,
                        );
                        u.register(
                            r,
                            crate::lang::t("查看大图", "Full size"),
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
                                crate::lang::t("取消选择", "Deselect")
                            } else {
                                crate::lang::t("选择截图", "Select")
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
                            crate::lang::t("删除此截图", "Delete Frame"),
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
