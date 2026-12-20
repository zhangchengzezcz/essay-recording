use super::*;
use activity_editor::{Command as C, TEMPLATE};
use essay_history::{ai, report::interval};

impl Studio<'_> {
    pub(super) fn ai_editor(&mut self, r: Rect) {
        let a = self.a;
        let e = &a.editor;
        let s = &e.statement;
        let c = r.inset(22., 0.);
        let none = s.status == "none";
        let mistake = s.status == "mistake";
        self.d.text(
            c.at(0., 15., c.w - 350., 33.),
            if e.prior == 0 {
                "添加 AI 使用说明"
            } else {
                "修订 AI 使用说明"
            },
            font(19).bold(),
            self.p.text,
        );
        let x = c.w - if mistake { 161. } else { 329. };
        self.button(c.at(x, 17., 64., 29.), "取消", Action::Dismiss);
        self.button(
            c.at(x + 74., 17., 87., 29.),
            "仅保存",
            Action::Ai(C::Save(false)).when(a.valid_statement(false)),
        );
        if !mistake {
            self.primary(
                c.at(x + 171., 17., 158., 29.),
                "保存并加入报告",
                Action::Ai(C::Save(true)).when(a.valid_statement(true)),
            );
        }
        let mut y = 64.;
        if let Some(v) = a.history.state.activity.visit(s.visit) {
            self.d.text(
                c.row(y, 23.),
                &format!("{}   ·   {}", v.observation.tool, interval(v)),
                font(13).strong(),
                self.p.text,
            );
            y += 33.;
        }
        let mut x = 0.;
        if s.visit == 0 {
            let w = c.w - 382.;
            if none {
                self.d.text(
                    c.at(0., y, w, 28.),
                    a.field(Field::AiTool),
                    font(13),
                    self.p.secondary,
                );
            } else {
                self.field(c.at(0., y, w, 28.), Field::AiTool, "工具名称（可选）");
            }
            x = w + 12.;
        }
        self.picker(
            c.at(x, y, 174., 28.),
            ai::label(&s.status),
            Pick::AiStatus,
            true,
        );
        self.picker(
            c.at(x + 187., y, 183., 28.),
            if s.purpose.is_empty() {
                "未指定用途"
            } else {
                &s.purpose
            },
            Pick::AiPurpose,
            !none && !mistake,
        );
        y += 41.;
        if mistake || none {
            let hint = if none {
                "只有你本人能作此声明。请先移除工具、用途和聊天截图。"
            } else {
                "此时段及关联说明、图片不会进入报告。可在活动统计中更正。"
            };
            self.d.text(
                c.at(0., y, c.w - 145., 23.),
                hint,
                font(12),
                self.p.secondary,
            );
            if none && (!a.field(Field::AiTool).is_empty() || !s.purpose.is_empty()) {
                self.link(
                    c.at(c.w - 144., y, 144., 24.),
                    "清除工具和用途",
                    Action::Ai(C::Clear),
                );
            }
            y += 33.;
        }
        let pics = if e.pictures.is_empty() {
            "聊天截图".into()
        } else {
            format!("聊天截图  {}", e.pictures.len())
        };
        self.segments(
            c.row(y, 30.),
            &["学生说明", &pics, "作品与资料"],
            e.page,
            |i| Action::Ai(C::Tab(i)),
        );
        y += 44.;
        let view = c.row(y, c.h - y - 48.);
        match e.page {
            1 => self.chat_list(view),
            2 => self.related_work(view),
            _ => self.markdown_editor(view),
        }
        self.d.text(
            c.row(c.h - 36., 21.),
            "加入报告将包含这份说明、截图、节选和关联信息。选择「仅保存」可保留为私人记录。",
            font(12),
            self.p.secondary,
        );
    }
    fn markdown_editor(&mut self, r: Rect) {
        let a = self.a;
        let source = a.field(Field::AiMarkdown);
        let doc = &a.editor.preview;
        self.button(
            r.at(0., 0., 95., 28.),
            "插入提纲",
            Action::Ai(C::Outline).when(!source.contains(TEMPLATE)),
        );
        self.button(
            r.at(104., 0., 105., 28.),
            "导入 .md…",
            Action::Ai(C::Import),
        );
        self.button(
            r.at(r.w - 248., 0., 116., 28.),
            if doc.is_some() {
                "编辑 Markdown"
            } else {
                "预览"
            },
            Action::Ai(C::Preview),
        );
        self.button(
            r.at(r.w - 123., 0., 123., 28.),
            "另存为 .md…",
            Action::Ai(C::SaveMd).when(
                !source.trim().is_empty()
                    || !a.editor.statement.purpose.is_empty()
                    || matches!(
                        a.editor.statement.status.as_str(),
                        "used" | "browsed" | "none"
                    ),
            ),
        );
        let view = r.row(40., r.h - 40.);
        let Some(doc) = doc else {
            self.field(
                view,
                Field::AiMarkdown,
                "我问了什么，得到了什么回答，如何核实或取舍？支持 Markdown。",
            );
            return;
        };
        if doc.blocks.is_empty() {
            self.empty(view, Icon::Document, "暂无文字", "返回编辑以填写说明。");
            return;
        }
        let mut offset = 8.;
        let mut lines = vec![];
        for block in &doc.blocks {
            let boxed = matches!(block.style.as_str(), "quote" | "code");
            let bullet =
                matches!(block.style.as_str(), "bullet" | "nested") && block.text.starts_with("• ");
            let (f, indent, before) = match block.style.as_str() {
                "question" => (font(18).bold(), 0., 13.),
                "subheading" => (font(15).strong(), 0., 9.),
                "nested" => (font(13), 39., 0.),
                "bullet" => (font(13), 19., 0.),
                "code" => (font(13).mono(), 0., 4.),
                _ => (font(13), 0., 2.),
            };
            let padding = if boxed { 12. } else { 0. };
            let text = if bullet {
                &block.text[4..]
            } else {
                &block.text
            };
            let width = view.w - 32. - indent;
            offset += before;
            let height = self
                .d
                .measure(text, f.wrap(), width - 2. * padding)
                .1
                .max(20.)
                + padding * 2.
                + 2.;
            lines.push((text, f, indent, offset, width, height, padding, bullet));
            offset += height + 6.;
        }
        self.scroll(view, Zone::Modal, offset + 16., |u, y| {
            for (text, f, indent, dy, w, h, pad, bullet) in lines {
                let cell = rect(view.x + 10. + indent, y + dy, w, h);
                if !cell.intersection(view).visible() {
                    continue;
                }
                if pad > 0. {
                    u.d.fill(cell, 8., u.p.group);
                }
                if bullet {
                    u.d.circle(cell.x - 10., cell.y + 10., 2.4, u.p.accent);
                }
                u.d.text(cell.inset(pad, pad), text, f.wrap(), u.p.text);
            }
        });
    }
    fn related_work(&mut self, r: Rect) {
        let a = self.a;
        let s = &a.editor.statement;
        let version = a
            .history
            .entry(s.version)
            .map(|e| format!("{} · {}", file_title(&e.name), a.version_label(e.id)))
            .unwrap_or_else(|| "不关联文件".into());
        let source = a
            .history
            .source(s.source)
            .map_or("不关联资料", |e| e.formatted.as_str());
        for (y, title, val, pick) in [
            (0., "文件版本", version.as_str(), Pick::AiVersion),
            (40., "参考资料", source, Pick::AiSource),
        ] {
            self.d
                .text(r.at(0., y, 90., 28.), title, font(13).strong(), self.p.text);
            self.picker(r.at(92., y, r.w - 92., 28.), val, pick, true);
        }
        self.d.text(
            r.at(0., 85., 125., 27.),
            "作品节选",
            font(14).bold(),
            self.p.text,
        );
        self.button(
            r.at(r.w - 123., 84., 123., 28.),
            "选择段落…",
            Action::Ai(C::Paragraphs).when(s.version > 0),
        );
        self.field(
            r.row(123., r.h - 157.),
            Field::AiExcerpt,
            "只在这里放入希望老师看到的原文。",
        );
        self.d.text(
            r.row(r.h - 24., 23.),
            "关联版本只会展示版次和时间。正文需另选或粘贴，分享前可单独核对。",
            font(12),
            self.p.secondary,
        );
    }
    pub(super) fn ai_paragraphs(&mut self, r: Rect) {
        let c = r.inset(22., 0.);
        self.d.text(
            c.row(18., 29.),
            "选择段落加入节选",
            font(18).bold(),
            self.p.text,
        );
        self.button(c.at(c.w - 82., 18., 82., 27.), "取消", Action::Dismiss);
        let lines = &self.a.editor.paragraphs;
        let area = c.row(60., c.h - 80.);
        self.scroll(area, Zone::Modal, lines.len() as f32 * 80., |u, y| {
            for (i, line) in lines.iter().enumerate() {
                let cell = rect(area.x, y + 80. * i as f32, area.w - 12., 78.);
                if !cell.intersection(area).visible() {
                    continue;
                }
                u.d.text(
                    cell.at(4., 6., cell.w - 97., 65.),
                    line,
                    font(13).wrap(),
                    u.p.text,
                );
                u.button(
                    cell.at(cell.w - 77., 25., 72., 28.),
                    "加入",
                    Action::Ai(C::Insert(i)),
                );
                u.divider(cell.x, cell.bottom(), cell.w);
            }
        });
    }
    fn chat_list(&mut self, r: Rect) {
        let a = self.a;
        let pics = &a.editor.pictures;
        let enabled = a.editor.statement.status != "none" && pics.len() < 20;
        self.button(
            r.at(0., 0., 105., 28.),
            "选择文件…",
            Action::Ai(C::Files).when(enabled),
        );
        self.button(
            r.at(115., 0., 150., 28.),
            "选择项目截图…",
            Action::Ai(C::Frames)
                .when(enabled && a.project().is_some_and(|p| !p.frames.is_empty())),
        );
        self.button(
            r.at(275., 0., 107., 28.),
            "粘贴图片",
            Action::Ai(C::Paste).when(enabled),
        );
        let list = r.row(43., r.h - 43.);
        if pics.is_empty() {
            self.empty(
                list,
                Icon::Photos,
                "尚无聊天截图",
                "只添加你选择的图片。保存前可裁剪或遮挡个人信息。",
            );
            return;
        }
        self.scroll(list, Zone::Modal, pics.len() as f32 * 95., |u, start| {
            for (i, pic) in pics.iter().enumerate() {
                let cell = rect(list.x, start + i as f32 * 95., list.w - 11., 93.);
                if !cell.intersection(list).visible() {
                    continue;
                }
                let thumb = cell.at(0., 6., 126., 79.);
                u.d.raster(thumb, &pic.thumbnail);
                u.hit(thumb, "查看截图", Action::Ai(C::EditPicture(i)));
                u.d.text(
                    cell.at(142., 0., cell.w - 475., 93.),
                    &format!("截图 {}", i + 1),
                    font(14).strong(),
                    u.p.text,
                );
                u.button(
                    cell.at(cell.w - 314., 32., 122., 29.),
                    "裁剪与遮挡…",
                    Action::Ai(C::EditPicture(i)),
                );
                u.button(
                    cell.at(cell.w - 183., 32., 61., 29.),
                    "上移",
                    Action::Ai(C::Move(i, i.saturating_sub(1))).when(i > 0),
                );
                u.button(
                    cell.at(cell.w - 116., 32., 61., 29.),
                    "下移",
                    Action::Ai(C::Move(i, i + 1)).when(i + 1 < pics.len()),
                );
                u.icon_button(
                    cell.at(cell.w - 45., 32., 35., 29.),
                    Icon::Trash,
                    "从说明移除",
                    Action::Ai(C::Remove(i)),
                );
                u.divider(cell.x, cell.bottom(), cell.w);
            }
        });
    }
    pub(super) fn ai_frames(&mut self, r: Rect) {
        let Some(project) = self.a.project() else {
            return;
        };
        let c = r.inset(22., 0.);
        self.d.text(
            c.row(16., 31.),
            "选择项目截图",
            font(18).bold(),
            self.p.text,
        );
        self.button(c.at(c.w - 74., 17., 74., 29.), "取消", Action::Dismiss);
        self.d.text(
            c.row(54., 24.),
            "遮挡只作用于说明中的副本。分享时，请同时检查报告里的项目原图。",
            font(12),
            self.p.secondary,
        );
        let dir = project.dir();
        let list = c.row(90., c.h - 110.);
        self.scroll(
            list,
            Zone::Modal,
            project.frames.len() as f32 * 100.,
            |u, start| {
                for (i, f) in project.frames.iter().enumerate() {
                    let row = rect(list.x, start + i as f32 * 100., list.w - 12., 97.);
                    if !row.intersection(list).visible() {
                        continue;
                    }
                    if f.valid_paths() {
                        u.d.file(row.at(0., 4., 138., 88.), &dir.join(f.image_name()), 6.);
                    }
                    u.d.text(
                        row.at(155., 0., row.w - 248., 97.),
                        &display_time(&f.time),
                        font(13),
                        u.p.text,
                    );
                    u.button(
                        row.at(row.w - 78., 34., 73., 28.),
                        "加入",
                        Action::Ai(C::Frame(i)),
                    );
                    u.divider(row.x, row.bottom(), row.w);
                }
            },
        );
    }
    pub(super) fn ai_picture(&mut self, r: Rect) {
        let Some(pic) = &self.a.editor.picture else {
            return;
        };
        let c = r.inset(20., 0.);
        self.d.text(
            c.at(0., 15., 210., 30.),
            "裁剪与遮挡",
            font(18).bold(),
            self.p.text,
        );
        self.button(c.at(c.w - 159., 15., 72., 29.), "取消", Action::Dismiss);
        self.primary(c.at(c.w - 76., 15., 76., 29.), "应用", Action::Ai(C::Apply));
        self.segments(
            c.at(0., 60., 176., 29.),
            &["裁剪", "遮挡"],
            pic.masking as usize,
            |i| Action::Ai(C::Mask(i == 1)),
        );
        self.button(
            c.at(189., 60., 110., 29.),
            "撤销遮挡",
            Action::Ai(C::Undo).when(!pic.settings.masks.is_empty()),
        );
        self.button(
            c.at(310., 60., 110., 29.),
            "重置裁剪",
            Action::Ai(C::ResetCrop).when(pic.settings.crop.is_some()),
        );
        self.button(
            c.at(c.w - 108., 60., 108., 29.),
            if pic.zoom {
                "适合窗口"
            } else {
                "适合宽度"
            },
            Action::Ai(C::Zoom),
        );
        let view = c.row(105., c.h - 152.);
        self.d.fill(view, 8., self.p.group);
        let (w, h) = (pic.image.width as f32, pic.image.height as f32);
        let scale = if pic.zoom {
            (view.w - 24.) / w
        } else {
            ((view.w - 24.) / w).min(view.h / h)
        };
        let (w, h) = (w * scale, h * scale);
        self.scroll(view, Zone::Modal, h, |u, y| {
            let image = rect(view.cx() - w * 0.5, y + (view.h - h).max(0.) * 0.5, w, h);
            u.d.raster(image, &pic.image);
            let region = |[x, y, r, b]: [f64; 4]| {
                image.at(
                    x as f32 * w,
                    y as f32 * h,
                    (r - x) as f32 * w,
                    (b - y) as f32 * h,
                )
            };
            if let Some(crop) = if pic.masking {
                pic.settings.crop
            } else {
                pic.selection.or(pic.settings.crop)
            } {
                let target = region(crop);
                for area in [
                    rect(image.x, image.y, w, target.y - image.y),
                    rect(
                        image.x,
                        target.bottom(),
                        w,
                        image.bottom() - target.bottom(),
                    ),
                    rect(image.x, target.y, target.x - image.x, target.h),
                    rect(target.end(), target.y, image.end() - target.end(), target.h),
                ] {
                    u.d.alpha(area, 0., 0, 0.53);
                }
                u.d.border(target, 0., u.p.accent, 2.);
            }
            for mask in &pic.settings.masks {
                u.d.fill(region(*mask), 0., 0x1e1e1e);
            }
            if pic.masking {
                if let Some(mask) = pic.selection {
                    u.d.fill(region(mask), 0., 0x1e1e1e);
                }
            }
            u.scene.picture = Some(image);
            u.hit(image, "拖动框选区域", Action::ChatDrag);
        });
        self.d.text(
            c.row(c.h - 36., 22.),
            if pic.masking {
                "拖动框选要遮挡的内容。保存说明后将无法恢复遮挡下的像素。"
            } else {
                "拖动框选要保留的部分。原文件保持不变。"
            },
            font(12),
            self.p.secondary,
        );
    }
}
