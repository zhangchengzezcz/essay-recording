use super::*;
use menus::{GRID, LANG, RESOLUTION, SPEED};
use report::Item;

impl Studio<'_> {
    pub(super) fn sharing(&mut self, r: Rect, p: &Project) {
        let a = self.a;
        let selected = p.selected_count();
        let media = selected > 0 && a.export.is_none();
        let ready = !a.history.busy();
        let items = [
            (
                Icon::Film,
                "视频 · MP4",
                "将已选截图合成为延时视频，可选时间水印与分辨率。",
                "导出视频…",
                Action::Open(Panel::Video).when(media),
            ),
            (
                Icon::Storyboard,
                "分镜 · PDF / PNG",
                "生成带时间、备注与统计信息的 A4 分镜页面。",
                "导出分镜…",
                Action::Open(Panel::Storyboard).when(media),
            ),
            (
                Icon::Report,
                "创作过程报告 · PDF",
                "自选公开范围、隐藏敏感文字，先逐页预览再保存。",
                "生成报告…",
                Action::Open(Panel::Report).when(ready),
            ),
            (
                Icon::Archive,
                "完整项目归档 · ZIP",
                "打包已保存版本、资料、截图与事件，便于备份或跨端迁移。",
                "导出归档…",
                Action::Open(Panel::Confirm(Confirm::Archive)).when(!a.locked()),
            ),
        ];
        let width = r.w - 44.;
        let cols = (((width + 14.) / 274.).floor() as usize).clamp(1, 4);
        let w = ((width + 14.) / cols as f32 - 14.).min(420.);
        let bottom = 79. + items.len().div_ceil(cols) as f32 * 166.;
        self.scroll(r, Zone::Main, bottom + 112., |u, y| {
            let c = rect(r.x + 22., y, width, r.h);
            u.d.text(c.row(18., 26.), "导出与分享", font(18).bold(), u.p.text);
            u.d.text(
                c.row(44., 19.),
                &format!(
                    "已选 {selected} 张截图 · {} 个版本 · {} 项资料",
                    a.history.state.usage.versions,
                    a.history.state.sources.len()
                ),
                font(12),
                u.p.secondary,
            );
            for (i, (icon, title, summary, caption, action)) in items.into_iter().enumerate() {
                let block = c.at(
                    (i % cols) as f32 * (w + 14.),
                    79. + (i / cols) as f32 * 166.,
                    w,
                    152.,
                );
                u.d.fill(block, 16., u.p.group);
                let inner = block.inset(18., 16.);
                u.d.icon(inner.at(0., 0., 27., 24.), icon, 22., u.p.accent);
                u.d.text(
                    inner.at(37., 0., inner.w - 37., 24.),
                    title,
                    font(14).bold(),
                    u.p.text,
                );
                u.d.text(inner.row(32., 55.), summary, font(12).wrap(), u.p.secondary);
                u.control(
                    inner.at(inner.w - 92., 94., 92., 26.),
                    caption,
                    None,
                    if i == 2 { Style::Primary } else { Style::Quiet },
                    action,
                );
            }
            u.divider(c.x, c.y + bottom + 4., width);
            let storage = c.row(bottom + 23., 64.);
            u.d.fill(storage, 16., u.p.group);
            u.d.text(
                storage.at(16., 13., width - 238., 21.),
                "校验与存储",
                font(13).strong(),
                u.p.text,
            );
            u.d.text(
                storage.at(16., 33., width - 238., 17.),
                "检查版本对象 SHA-256 完整性，或管理本地存储空间。",
                font(11),
                u.p.secondary,
            );
            u.button(
                storage.at(width - 209., 19., 93., 26.),
                "校验完整性",
                Action::Run("verify", String::new()).when(ready),
            );
            u.button(
                storage.at(width - 107., 19., 91., 26.),
                "管理存储…",
                Action::Open(Panel::Storage).when(ready),
            );
        });
    }
    pub(super) fn media_form(&mut self, r: Rect, panel: Panel) {
        let a = self.a;
        let f = &a.form;
        let video = panel == Panel::Video;
        let ready = a.export.is_none();
        let count = a.project().map_or(0, Project::selected_count);
        let body = r.inset(24., 22.);
        self.d.text(
            body.row(0., 25.),
            if video {
                "导出写作视频"
            } else {
                "导出分镜"
            },
            font(17).bold(),
            self.p.text,
        );
        let desc = if video {
            format!("使用 {count} 张截图。优先使用 H.265，不可用时使用 H.264。")
        } else {
            format!("将已选的 {count} 张截图排版为 A4 分镜，包含时间、备注与统计信息。")
        };
        self.d
            .text(body.row(34., 37.), &desc, font(13).wrap(), self.p.secondary);
        let labels = if video {
            ["每张持续时长", "输出分辨率", ""]
        } else {
            ["导出格式", "每页布局", "分镜语言"]
        };
        for (i, label) in labels.into_iter().enumerate() {
            self.d.text(
                body.at(0., 73. + 42. * i as f32, 154., 27.),
                label,
                font(13),
                self.p.text,
            );
        }
        let cell = |i: f32| body.at(166., 73. + i * 42., body.w - 166., 27.);
        let estimates = if video {
            self.picker(cell(0.), SPEED[f.duration], Pick::Duration, ready);
            self.picker(cell(1.), RESOLUTION[f.resolution], Pick::Resolution, ready);
            self.check(
                body.row(157., 26.),
                "在右下角显示时间戳与序号水印",
                f.marks,
                Action::Toggle(Toggle::Watermark).when(ready),
            );
            format!(
                "预计成片时长  {:.1} 秒",
                count as f64 * (f.duration + 1) as f64 * 0.5
            )
        } else {
            self.segments(cell(0.), &["PDF", "PNG"], f.format, |i| {
                Action::Choose(Pick::Format, i).when(ready)
            });
            self.picker(cell(1.), GRID[f.grid], Pick::Grid, ready);
            self.picker(cell(2.), LANG[f.language], Pick::Language, ready);
            format!("预计生成 {} 页", count.div_ceil([4, 6, 9][f.grid]))
        };
        self.d
            .text(body.row(191., 19.), &estimates, font(12), self.p.secondary);
        if !ready {
            self.d.text(
                body.row(224., 39.),
                if video {
                    "正在编码视频…"
                } else {
                    "正在生成分镜…"
                },
                font(13).center(),
                self.p.secondary,
            )
        } else if let Some(path) = &f.output {
            let out = body.row(216., 59.);
            self.d.alpha(out, 10., self.p.add, 0.09);
            self.d.text(
                out.at(13., 7., out.w - 210., 21.),
                "导出成功",
                font(13).strong(),
                self.p.add,
            );
            self.d.text(
                out.at(13., 29., out.w - 210., 20.),
                &path.file_name().unwrap_or_default().to_string_lossy(),
                font(12),
                self.p.secondary,
            );
            self.button(
                out.at(out.w - 196., 16., 116., 27.),
                "在文件夹中显示",
                Action::Exported(false),
            );
            self.button(
                out.at(out.w - 70., 16., 59., 27.),
                "打开",
                Action::Exported(true),
            );
        }
        self.button(
            body.at(body.w - 225., body.h - 29., 62., 29.),
            "关闭",
            Action::Dismiss.when(ready),
        );
        self.primary(
            body.at(body.w - 153., body.h - 29., 153., 29.),
            "选择保存位置并导出",
            Action::Save.when(ready && count > 0),
        );
    }
    pub(super) fn composer(&mut self, r: Rect) {
        let a = self.a;
        let group = a.form.report_group;
        let s = &a.form.report;
        let body = r.inset(20., 20.);
        self.d.text(
            body.row(0., 28.),
            "创作过程报告",
            font(18).bold(),
            self.p.text,
        );
        self.button(
            body.at(body.w - 162., 0., 60., 28.),
            "取消",
            Action::Dismiss,
        );
        self.primary(
            body.at(body.w - 92., 0., 92., 28.),
            "预览 PDF",
            Action::Save.when(!a.history.busy()),
        );
        let left = body.at(0., 46., 232., body.h - 46.);
        self.field(left.row(0., 28.), Field::Alias, "项目别名（默认隐藏名称）");
        self.field(left.row(40., 28.), Field::Byline, "报告署名（选填）");
        let mut y = 80.;
        if !a.author.name.is_empty() {
            self.link(
                left.at(0., y - 2., 104., 25.),
                "使用我的署名",
                Action::UseAuthor,
            );
            y += 33.;
        }
        self.divider(left.x, left.y + y, left.w);
        y += 13.;
        for (caption, flag, value) in [
            ("会话时间与记录缺口", Toggle::Sessions, s.sessions),
            ("AI 使用声明", Toggle::Ai, s.ai),
            ("文件名（不含路径）", Toggle::Names, s.names),
            ("所选版本的正文差异", Toggle::Diffs, s.diffs),
        ] {
            self.check(left.row(y, 22.), caption, value, Action::Toggle(flag));
            y += 30.;
        }
        self.divider(left.x, left.y + y + 1., left.w);
        self.d.text(
            left.row(y + 13., 21.),
            "隐藏指定文字",
            font(14).strong(),
            self.p.text,
        );
        self.field(left.row(y + 45., 88.), Field::Redactions, "每行一项");
        self.d.text(
            left.row(y + 145., 48.),
            "替换报告中的文字，不会遮挡图片。仅分享你逐张选中的画面。",
            font(11).wrap(),
            self.p.secondary,
        );
        self.d.fill(body.at(248., 46., 1., left.h), 0., self.p.line);
        let right = body.at(265., 46., body.w - 265., left.h);
        let mut counts = [0; 3];
        for item in &s.selected {
            counts[match item {
                Item::Version(_) => 0,
                Item::Source(_) => 1,
                Item::Picture(_) => 2,
            }] += 1;
        }
        self.segments(
            right.row(0., 28.),
            &[
                &format!("版本 {}", counts[0]),
                &format!("资料 {}", counts[1]),
                &format!("画面 {}", counts[2]),
            ],
            group,
            Action::ReportGroup,
        );
        let items: Vec<_> = match group {
            0 => a
                .history
                .state
                .entries
                .iter()
                .filter(|e| library::is_version(e))
                .map(|e| {
                    (
                        Item::Version(e.id),
                        format!("{}  ·  {}", file_title(&e.name), display_time(&e.time)),
                    )
                })
                .collect(),
            1 => a
                .history
                .state
                .sources
                .iter()
                .map(|s| (Item::Source(s.id), s.formatted.clone()))
                .collect(),
            _ => a
                .project()
                .into_iter()
                .flat_map(|p| p.frames.iter().enumerate())
                .filter(|(_, f)| f.included)
                .map(|(i, f)| {
                    (
                        Item::Picture(i),
                        format!("#{:02}  ·  {}", i + 1, display_time(&f.time)),
                    )
                })
                .collect(),
        };
        let list = right.row(40., right.h - 74.);
        if items.is_empty() {
            self.d.text(
                list,
                ["暂无已保存版本", "暂无资料", "暂无已选截图"][group],
                font(13).center(),
                self.p.secondary,
            )
        }
        self.scroll(list, Zone::Report, items.len() as f32 * 35., |u, y| {
            for (i, (item, label)) in items.into_iter().enumerate() {
                let row = rect(list.x + 8., y + i as f32 * 35., list.w - 19., 35.);
                if !row.intersection(list).visible() {
                    continue;
                }
                u.check(
                    row,
                    &label,
                    s.selected.contains(&item),
                    Action::ReportItem(item),
                );
                u.divider(row.x + 21., row.bottom() - 1., row.w - 21.);
            }
        });
        self.d.text(
            right.row(right.h - 23., 23.),
            "默认隐藏正文、截图、应用名称、私人备注和绝对路径。",
            font(11).center(),
            self.p.secondary,
        );
    }
}

impl Studio<'_> {
    pub(super) fn reading(&mut self, r: Rect) {
        let a = self.a;
        let doc = &a.reader;
        let report = doc.id == 0;
        let ready = doc.job.is_none() && doc.image.is_some();
        let body = r.inset(20., 20.);
        let bar = body.row(0., 28.);
        if report {
            self.d.text(bar, "分享前预览", font(18).bold(), self.p.text);
            self.button(
                bar.at(bar.w - 194., 0., 86., 28.),
                "返回编辑",
                Action::Dismiss,
            );
            self.primary(
                bar.at(bar.w - 97., 0., 97., 28.),
                "保存 PDF…",
                Action::SaveReport.when(ready),
            );
        } else {
            self.d.text(
                bar.at(0., 0., if doc.pdf { 271. } else { 548. }, 28.),
                &doc.name,
                font(15).bold(),
                self.p.text,
            );
            if doc.pdf {
                self.field(
                    bar.at(280., 0., 152., 28.),
                    Field::PageQuery,
                    "查找 PDF 正文",
                );
                self.button(
                    bar.at(442., 0., 59., 28.),
                    "查找",
                    Action::FindPage.when(
                        ready && !doc.finding() && !a.field(Field::PageQuery).trim().is_empty(),
                    ),
                );
                self.button(
                    bar.at(510., 0., 56., 28.),
                    "摘录",
                    Action::Excerpt.when(ready && !doc.text().is_empty()),
                );
            }
            self.button(
                bar.at(576., 0., 115., 28.),
                "识别当前页文字",
                Action::Ocr.when(ready),
            );
            self.primary(bar.at(701., 0., 63., 28.), "完成", Action::Dismiss);
        }
        let show = doc.show_text && !report && doc.pdf;
        let h = if report { 454. } else { 336. };
        let view = body.at(0., 42., if show { body.w - 245. } else { body.w }, h);
        self.d.fill(view, 12., self.p.group);
        let inner = view.inset(8., 8.);
        if let Some(image) = &doc.image {
            let full = inner.w * image.height as f32 / image.width as f32;
            let height = if doc.zoom { full.max(inner.h) } else { inner.h };
            self.scroll(inner, Zone::Reader, height, |u, y| {
                u.d.raster(rect(inner.x, y, inner.w, height), image);
            });
            self.hit(
                inner,
                if doc.zoom {
                    "显示整页"
                } else {
                    "适合宽度"
                },
                Action::Zoom,
            );
        } else {
            self.d.text(
                inner,
                if doc.job.is_some() {
                    "正在载入…"
                } else {
                    "无法显示预览"
                },
                font(13).center(),
                self.p.secondary,
            )
        }
        if show {
            let side = body.at(view.w + 12., 42., 233., h);
            self.d.text(
                side.row(0., 23.),
                "当前页正文",
                font(13).strong(),
                self.p.text,
            );
            self.icon_button(
                side.at(side.w - 28., 0., 28., 23.),
                Icon::Close,
                "关闭正文",
                Action::HideText,
            );
            let list = side.row(29., side.h - 29.);
            let width = list.w - 10.;
            let text = doc.text();
            let height = self.d.measure(text, font(13).wrap(), width).1;
            let query = a.field(Field::PageQuery).trim();
            let hit = reader::match_range(text, query);
            self.scroll(list, Zone::Details, height, |u, y| {
                let target = rect(list.x, y, width, height);
                if let Some(range) = hit {
                    u.d.change(target, text, range, u.p.text, u.p.accent, false)
                } else {
                    u.d.text(target, text, font(13).wrap(), u.p.text)
                }
            });
        }
        let nav = body.row(h + 47., 28.);
        if doc.pdf {
            self.icon_button(
                nav.at(0., 0., 29., 28.),
                Icon::Left,
                "上一页",
                Action::ReadPage(doc.page.saturating_sub(1)).when(ready && doc.page > 1),
            );
            self.d.text(
                nav.at(31., 0., 101., 28.),
                &format!("{} / {} 页", doc.page, doc.total),
                font(12).center(),
                self.p.secondary,
            );
            self.icon_button(
                nav.at(133., 0., 29., 28.),
                Icon::Right,
                "下一页",
                Action::ReadPage(doc.page + 1).when(ready && doc.page < doc.total),
            );
        }
        if doc.job.is_some() && doc.image.is_some() {
            self.d.text(
                nav.at(180., 0., 339., 28.),
                "正在识别文字…",
                font(12),
                self.p.secondary,
            )
        } else if doc.finding() {
            self.d.text(
                nav.at(180., 0., 339., 28.),
                "正在读取 PDF 正文…",
                font(12),
                self.p.secondary,
            )
        }
        self.link(
            nav.at(nav.w - 78., 0., 78., 28.),
            if doc.zoom {
                "显示整页"
            } else {
                "适合宽度"
            },
            Action::Zoom.when(ready),
        );
        if report {
            return;
        }
        let excerpt = !a.field(Field::Excerpt).is_empty() || a.focus == Some(Field::Excerpt);
        let note = body.row(419., 73.);
        if excerpt {
            self.field(note.at(0., 0., 286., note.h), Field::Excerpt, "摘录");
            self.field(
                note.at(298., 0., note.w - 298., note.h),
                Field::Annotation,
                "输入批注",
            );
        } else {
            self.field(note, Field::Annotation, "输入批注");
        }
        let foot = body.row(body.h - 28., 28.);
        let available = !a.history.busy() && ready;
        self.d.text(
            foot.at(0., 0., 528., 28.),
            if doc.reference {
                "批注单独保存，可从资料库回到这一页。"
            } else {
                "将此版本加入资料库后可以保存批注。"
            },
            font(12),
            self.p.secondary,
        );
        if doc.reference {
            let can_save = available
                && (!a.field(Field::Annotation).trim().is_empty()
                    || !a.field(Field::Excerpt).trim().is_empty());
            if doc.ocr {
                self.button(
                    foot.at(foot.w - 206., 0., 104., 28.),
                    "索引识别文字",
                    Action::IndexPage
                        .when(available && !a.field(Field::Annotation).trim().is_empty()),
                );
            }
            self.control(
                foot.at(foot.w - 90., 0., 90., 28.),
                "保存批注",
                None,
                Style::Primary,
                Action::Annotate.when(can_save),
            );
        } else {
            self.button(
                foot.at(foot.w - 94., 0., 94., 28.),
                "加入资料库",
                Action::Run("collect", doc.id.to_string()).when(available),
            );
        }
    }
}
