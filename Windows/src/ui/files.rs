use super::*;
use essay_history::{Entry, Source};
use menus::METHODS;

fn doc_icon(name: &str) -> Icon {
    if name.starts_with("http://") || name.starts_with("https://") {
        Icon::Link
    } else if reader::readable(name) && !name.to_lowercase().ends_with(".pdf") {
        Icon::Image
    } else {
        Icon::Document
    }
}
impl Studio<'_> {
    pub(super) fn files(&mut self, r: Rect, research: bool) {
        let a = self.a;
        let state = &a.history.state;
        let unbound = state.root.is_empty();
        let ready = !a.history.busy();
        let q = a.field(Field::Query);
        if !research && unbound && !state.entries.iter().any(library::is_version) && q.is_empty() {
            let block = r.center(r.w, 209.);
            self.d
                .icon(block.row(0., 52.), Icon::FolderAdd, 49., self.p.accent);
            self.d.text(
                block.row(65., 27.),
                "从写作文件夹开始",
                font(18).strong().center(),
                self.p.text,
            );
            self.d.text(
                block.row(103., 19.),
                "继续在 Word、Pages 或 WPS 中写作。",
                font(13).center(),
                self.p.secondary,
            );
            self.d.text(
                block.row(125., 19.),
                "在这里对比已保存的版本，原件留在原处。",
                font(13).center(),
                self.p.secondary,
            );
            self.primary(
                rect(block.cx() - 147., block.y + 166., 145., 31.),
                "关联本地文件夹…",
                Action::Bind.when(ready && !a.running),
            );
            self.button(
                rect(block.cx() + 10., block.y + 166., 137., 31.),
                "使用托管文件夹",
                Action::Open(Panel::Confirm(Confirm::Managed)).when(ready && !a.running),
            );
            return;
        }
        let bar = r.inset(18., 0.).row(13., 28.);
        if research {
            self.d.text(
                bar.at(0., 0., 49., 28.),
                "资料库",
                font(14).strong(),
                self.p.text,
            );
            self.d.text(
                bar.at(53., 0., 87., 28.),
                &state.sources.len().to_string(),
                font(13),
                self.p.secondary,
            );
            self.field(
                bar.at(bar.w - 318., 0., 190., 28.),
                Field::Query,
                "搜索资料与正文",
            );
            self.popup(
                bar.at(bar.w - 116., 1., 116., 26.),
                "添加资料",
                Some(Icon::Plus),
                Popup::Add,
                ready,
            );
        } else {
            let root = if unbound {
                "关联文件夹"
            } else {
                file_title(&state.root)
            };
            self.popup(
                bar.at(0., 1., 158., 26.),
                root,
                Some(Icon::Folder),
                Popup::Folder,
                ready,
            );
            let mut right = bar.w;
            if !unbound {
                self.control(
                    bar.at(168., 1., 108., 26.),
                    if a.library.all {
                        "当前文件"
                    } else {
                        "全部历史"
                    },
                    Some(if a.library.all {
                        Icon::Folder
                    } else {
                        Icon::Timeline
                    }),
                    Style::Regular,
                    Action::Toggle(Toggle::AllHistory),
                );
                self.control(
                    bar.at(286., 1., 38., 26.),
                    "",
                    Some(Icon::Refresh),
                    Style::Regular,
                    Action::Run("rescan", a.session.clone().unwrap_or_default()).when(ready),
                );
                if let Some(hit) = self
                    .scene
                    .hits
                    .last_mut()
                    .filter(|h| matches!(h.action, Action::Run("rescan", _)))
                {
                    hit.label = "重新检查全部文件".into()
                }
                if !a.running {
                    right -= 104.;
                    self.control(
                        bar.at(right + 10., 1., 94., 26.),
                        "仅记录文件",
                        None,
                        Style::Quiet,
                        Action::Start(true).when(ready && !a.project().is_some_and(|p| p.archived)),
                    );
                }
            }
            let w = (right - 336.).clamp(102., 190.);
            self.field(bar.at(right - w, 0., w, 28.), Field::Query, "搜索文件")
        }
        self.divider(r.x, r.y + 54., r.w);
        let area = r.row(55., r.h - 55.);
        if research {
            self.research(area)
        } else if unbound || a.library.all {
            self.all_versions(area)
        } else {
            self.file_list(area)
        }
    }
    fn file_list(&mut self, r: Rect) {
        let a = self.a;
        let h = &a.history.state;
        let list = a.file_matches();
        if list.is_empty() {
            if a.field(Field::Query).is_empty() {
                self.empty(
                    r,
                    Icon::Folder,
                    "文件夹中暂无可记录的文件",
                    "将文档保存到所选文件夹，录制时会自动检查。",
                )
            } else {
                self.empty(r, Icon::Folder, "没有匹配的文件", "请尝试其他文件名。")
            }
            return;
        }
        let w = (r.w * 0.45).clamp(308., 410.);
        let left = r.at(0., 0., r.w - w - 1., r.h);
        let detail = r.at(r.w - w, 0., w, r.h);
        let title = format!(
            "{} · {} 个文件",
            if h.managed { "托管" } else { "关联" },
            list.len()
        );
        self.d.text(
            left.at(16., 2., left.w - 32., 25.),
            &title,
            font(12).strong(),
            self.p.secondary,
        );
        self.divider(left.x, left.y + 28., left.w);
        let view = left.row(29., left.h - 29.);
        self.scroll(view, Zone::Main, list.len() as f32 * 60. + 20., |u, y| {
            for (n, &i) in list.iter().enumerate() {
                let row = rect(view.x + 10., y + 10. + n as f32 * 60., view.w - 20., 60.);
                if !row.intersection(view).visible() {
                    continue;
                }
                let f = &h.files[i];
                let subtitle = if f.pending {
                    "等待快照".into()
                } else if f.hash.is_empty() {
                    "仅索引".into()
                } else {
                    format!("{} 个版本", f.versions)
                };
                let selected = f.resource == a.library.resource;
                u.document_row(
                    row,
                    file_title(&f.name),
                    &subtitle,
                    &file_size(f.bytes),
                    selected,
                );
                u.register(row, &f.name, Action::File(i), Some(Popup::File(i)));
            }
        });
        if let Some(&id) = list
            .iter()
            .find(|&&i| h.files[i].resource == a.library.resource)
            .or_else(|| list.first())
        {
            self.inline_history(detail, id)
        }
    }
    fn document_row(
        &mut self,
        row: Rect,
        name: &str,
        description: &str,
        accessory: &str,
        selected: bool,
    ) {
        self.hover(row, selected, 9.);
        self.d
            .icon(row.at(6., 0., 28., 60.), doc_icon(name), 23., self.p.accent);
        let w = self.d.measure(accessory, font(11), 106.).0 + 6.;
        let text = row.at(44., 0., row.w - 60. - w, row.h);
        let secondary = if self.p.mode == Mode::HighContrast {
            self.selected_text(selected)
        } else {
            self.p.secondary
        };
        self.d.text(
            text.row(9., 22.),
            name,
            font(13).strong(),
            self.selected_text(selected),
        );
        self.d
            .text(text.row(32., 18.), description, font(11), secondary);
        self.d.text(
            row.at(row.w - w - 8., 0., w, row.h),
            accessory,
            font(11).right(),
            secondary,
        );
        if !selected {
            self.divider(row.x + 44., row.bottom() - 1., row.w - 50.)
        }
    }
    fn all_versions(&mut self, r: Rect) {
        let a = self.a;
        let query = a.field(Field::Query).to_lowercase();
        let versions: Vec<_> = a
            .history
            .state
            .entries
            .iter()
            .filter(|e| library::is_version(e) && e.name.to_lowercase().contains(&query))
            .collect();
        if versions.is_empty() {
            self.empty(r, Icon::Clock, "暂无已保存版本", "");
            return;
        }
        self.scroll(r, Zone::Main, versions.len() as f32 * 60. + 20., |u, y| {
            for (i, e) in versions.into_iter().enumerate() {
                let row = rect(r.x + 12., y + 10. + i as f32 * 60., r.w - 24., 59.);
                if !r.intersection(row).visible() {
                    continue;
                }
                u.hover(row, false, 9.);
                u.d.icon(
                    row.at(9., 0., 26., row.h),
                    if e.pinned { Icon::Pin } else { Icon::Document },
                    18.,
                    u.p.accent,
                );
                u.d.text(
                    row.at(46., 8., row.w - 129., 21.),
                    &e.name,
                    font(13).strong(),
                    u.p.text,
                );
                u.d.text(
                    row.at(46., 32., row.w - 129., 18.),
                    &display_time(&e.time),
                    font(11),
                    u.p.secondary,
                );
                u.register(
                    row.at(0., 0., row.w - 58., 59.),
                    &e.name,
                    Action::Compare(e.id),
                    Some(Popup::Version(e.id)),
                );
                u.icon_button(
                    row.at(row.w - 50., 14., 38., 30.),
                    Icon::Menu,
                    "版本操作",
                    Action::Menu(Popup::Version(e.id)),
                );
                u.divider(row.x + 46., row.bottom(), row.w - 58.);
            }
        });
    }
    fn inline_history(&mut self, r: Rect, index: usize) {
        let a = self.a;
        let h = &a.history;
        let file = &h.state.files[index];
        let versions = h.versions(&file.resource);
        let c = r.inset(17., 0.);
        let ready = !h.busy();
        self.d.fill(r, 0., self.p.group);
        self.d.fill(r.at(-1., 0., 1., r.h), 0., self.p.line);
        self.d.text(
            c.at(0., 13., c.w - 34., 24.),
            file_title(&file.name),
            font(14).strong(),
            self.p.text,
        );
        self.icon_button(
            c.at(c.w - 28., 12., 28., 25.),
            Icon::Folder,
            "在资源管理器中显示",
            Action::Reveal(index),
        );
        let mut y = 45.;
        if let Some((parent, _)) = file.name.rsplit_once(['/', '\\']) {
            self.d
                .text(c.row(37., 17.), parent, font(11), self.p.secondary);
            y += 18.
        }
        self.picker(
            c.at(0., y, 113., 26.),
            METHODS[a.file_mode()],
            Pick::FileMode,
            ready,
        );
        self.d.text(
            c.at(119., y, c.w - 119., 26.),
            &format!("{} 个版本", versions.len()),
            font(11).right(),
            self.p.secondary,
        );
        y += 39.;
        self.divider(c.x, c.y + y, c.w);
        y += 13.;
        let Some(e) = versions
            .iter()
            .find(|e| e.id == a.library.version)
            .or_else(|| versions.first())
        else {
            self.d.text(
                c.row(y, 22.),
                "没有已保存的版本",
                font(14).strong(),
                self.p.text,
            );
            self.d.text(c.row(y+34.,100.),"仅索引会记录文件名、大小和变动时间。切换为「保存版本」后，这里将直接显示修改摘要和差异预览。",font(13).wrap(),self.p.secondary);
            return;
        };
        let label = a.version_label(e.id);
        let width = (c.w - 40.).min(228.);
        self.picker(c.at(0., y, width, 26.), &label, Pick::Version, true);
        self.icon_button(
            c.at(width + 8., y, 30., 26.),
            Icon::Menu,
            "版本操作",
            Action::Menu(Popup::Version(e.id)),
        );
        y += 38.;
        let preview = h.preview(e.id, -1);
        if let Some(diff) = preview.filter(|d| !e.parent.is_empty() && !d.changes.is_empty()) {
            let plus = diff.changes.iter().filter(|c| c.kind == "add").count();
            let minus = diff.changes.len() - plus;
            self.d.text(
                c.at(0., y, 44., 17.),
                &format!("+{plus}"),
                font(12).strong(),
                self.p.add,
            );
            self.d.text(
                c.at(46., y, 44., 17.),
                &format!("−{minus}"),
                font(12).strong(),
                self.p.remove,
            );
            self.d.text(
                c.at(90., y, c.w - 90., 17.),
                "较上一版",
                font(11),
                self.p.secondary,
            );
            y += 27.;
        }
        let bottom = if a.library.details { 131. } else { 85. };
        let paper = c.row(y, (r.h - y - bottom).max(40.));
        self.d.fill(paper, 12., self.p.canvas);
        self.diff(
            paper.inset(10., 10.),
            preview,
            e.parent.is_empty(),
            16,
            Some(e.id),
        );
        let detail = c.row(r.h - bottom + 9., 24.);
        self.d.icon(
            detail.at(0., 0., 13., 24.),
            if a.library.details {
                Icon::Down
            } else {
                Icon::Right
            },
            12.,
            self.p.secondary,
        );
        self.d.text(
            detail.at(19., 0., 160., 24.),
            "校验与详情",
            font(12),
            self.p.secondary,
        );
        self.hit(detail, "校验与详情", Action::Toggle(Toggle::Details));
        if a.library.details {
            self.d.text(
                detail.row(25., 18.),
                &display_time(&e.time),
                font(11),
                self.p.secondary,
            );
            self.d.text(
                detail.row(44., 18.),
                &format!("SHA-256  {:.24}…", e.hash),
                font(11).mono(),
                self.p.secondary,
            );
            self.hit(
                detail.row(44., 18.),
                "复制 SHA-256",
                Action::Copy(e.hash.clone()),
            );
        }
        self.button(
            c.at(0., r.h - 44., 99., 27.),
            "完整对比…",
            Action::Compare(e.id),
        );
        self.control(
            c.at(c.w - 104., r.h - 44., 104., 27.),
            "恢复副本…",
            None,
            Style::Quiet,
            Action::Restore(e.id).when(ready),
        )
    }
    fn research(&mut self, r: Rect) {
        let a = self.a;
        let list = a.sources();
        if list.is_empty() {
            let first = a.field(Field::Query).is_empty();
            let block = r.center(r.w, 170.);
            self.d
                .icon(block.row(0., 48.), Icon::Books, 45., self.p.accent);
            self.d.text(
                block.row(61., 27.),
                if first {
                    "收集写作资料"
                } else {
                    "没有匹配的资料"
                },
                font(18).strong().center(),
                self.p.text,
            );
            if first {
                self.d.text(
                    block.row(99., 21.),
                    "保存文章、图片和网页链接，将引用关联到写作版本。",
                    font(13).center(),
                    self.p.secondary,
                );
                self.primary(
                    rect(r.cx() - 145., block.y + 136., 172., 30.),
                    "添加文件夹或文件…",
                    Action::Menu(Popup::Add).when(!a.history.busy()),
                );
                self.button(
                    rect(r.cx() + 37., block.y + 136., 108., 30.),
                    "添加链接…",
                    Action::Open(Panel::Note(Prompt::Link)).when(!a.history.busy()),
                );
            }
            return;
        }
        let width = (r.w * 0.46).clamp(305., 384.);
        let view = r.at(0., 0., r.w - width - 1., r.h);
        self.scroll(view, Zone::Main, list.len() as f32 * 60. + 20., |u, y| {
            for (i, source) in list.iter().enumerate() {
                let row = rect(view.x + 10., y + 10. + i as f32 * 60., view.w - 20., 60.);
                if !row.intersection(view).visible() {
                    continue;
                }
                if let Some(item) = a.history.entry(source.id) {
                    let date = display_time(&item.time);
                    let name = if source.citation.title.is_empty() {
                        file_title(&item.name)
                    } else {
                        &source.citation.title
                    };
                    u.document_row(
                        row,
                        name,
                        &format!("{} 条笔记 · {} 个关联", source.notes, source.related.len()),
                        &date.get(..10).unwrap_or("").replace('-', "/"),
                        source.id == a.library.source,
                    );
                    u.register(
                        row,
                        name,
                        Action::Source(source.id),
                        Some(Popup::Source(source.id)),
                    );
                }
            }
        });
        if let Some(src) = list
            .iter()
            .find(|s| s.id == a.library.source)
            .or_else(|| list.first())
        {
            if let Some(entry) = a.history.entry(src.id) {
                self.source_inspector(r.at(r.w - width, 0., width, r.h), entry, src)
            }
        }
    }
    fn source_inspector(&mut self, r: Rect, e: &Entry, src: &Source) {
        let h = &self.a.history;
        let p = self.p;
        let c = r.inset(18., 0.);
        let name = if src.citation.title.is_empty() {
            file_title(&e.name)
        } else {
            &src.citation.title
        };
        let title_h = self
            .d
            .measure(name, font(16).strong().wrap(), c.w)
            .1
            .min(72.);
        let citation_h = self.d.measure(&src.formatted, font(13).wrap(), c.w).1;
        let linked: Vec<_> = h
            .state
            .entries
            .iter()
            .filter(|e| src.related.contains(&e.id))
            .collect();
        let notes: Vec<_> = h
            .state
            .entries
            .iter()
            .filter(|item| {
                item.resource == e.resource
                    && matches!(
                        item.kind.as_str(),
                        "reference.note" | "reference.annotation"
                    )
            })
            .map(|note| {
                let annotation = serde_json::from_str::<essay_history::Annotation>(&note.detail)
                    .ok()
                    .filter(|_| note.kind == "reference.annotation");
                let text = annotation.as_ref().map_or_else(
                    || note.detail.clone(),
                    |a| {
                        if a.selected.is_empty() {
                            a.text.clone()
                        } else {
                            format!("“{}”\n{}", a.selected, a.text)
                        }
                    },
                );
                let h = self.d.measure(&text, font(13).wrap(), c.w).1;
                (text, h, annotation, display_time(&note.time))
            })
            .collect();
        let notes_height = notes
            .iter()
            .map(|(_, h, ann, _)| h + if ann.is_some() { 62. } else { 38. })
            .sum::<f32>();
        let height = title_h
            + citation_h
            + 244.
            + (linked.len() as f32 * 48.).max(28.)
            + notes_height.max(37.)
            + if src.pages > 0 { 23. } else { 0. };
        self.d.fill(r, 0., p.group);
        self.d.fill(r.at(-1., 0., 1., r.h), 0., p.line);
        self.scroll(r, Zone::Details, height, |u, start| {
            let mut y = start + 18.;
            let row = |y, h| rect(c.x, y, c.w, h);
            u.d.text(row(y, title_h), name, font(16).strong().wrap(), p.text);
            y += title_h + 12.;
            u.d.text(
                row(y, citation_h),
                &src.formatted,
                font(13).wrap(),
                p.secondary,
            );
            y += citation_h + 14.;
            if e.hash.is_empty() {
                u.link(rect(c.x, y, 78., 26.), "访问网页", Action::Visit(e.id))
            } else {
                u.control(
                    rect(c.x, y, 78., 26.),
                    "阅读",
                    None,
                    Style::Primary,
                    Action::Read(e.id, 1),
                )
            }
            u.button(
                rect(c.x + 87., y, 87., 26.),
                "复制引用",
                Action::Copy(src.formatted.clone()),
            );
            u.popup(
                rect(c.x + 183., y, 62., 26.),
                "",
                Some(Icon::Menu),
                Popup::Source(e.id),
                true,
            );
            y += 40.;
            if src.pages > 0 {
                u.d.text(
                    row(y, 19.),
                    &format!("已索引 {} 页", src.pages),
                    font(11),
                    p.secondary,
                );
                y += 23.;
            }
            u.divider(c.x, y, c.w);
            y += 11.;
            u.d.text(row(y, 25.), "关联版本", font(14).strong(), p.text);
            u.link(
                rect(c.end() - 65., y, 65., 25.),
                "关联…",
                Action::Open(Panel::Associate(src.id)).when(!h.busy()),
            );
            y += 33.;
            if linked.is_empty() {
                u.d.text(
                    row(y, 22.),
                    "可将资料关联到引用它的文档版本。",
                    font(12),
                    p.secondary,
                );
                y += 28.
            }
            for v in linked {
                let cell = row(y, 45.);
                u.hover(cell, false, 7.);
                u.d.text(
                    cell.at(1., 0., c.w - 43., 21.),
                    file_title(&v.name),
                    font(13),
                    p.text,
                );
                u.d.text(
                    cell.at(1., 22., c.w - 43., 17.),
                    &display_time(&v.time),
                    font(11),
                    p.secondary,
                );
                u.hit(
                    cell.at(0., 0., c.w - 40., 45.),
                    &v.name,
                    Action::Compare(v.id),
                );
                u.icon_button(
                    rect(c.end() - 33., y + 7., 33., 28.),
                    Icon::Close,
                    "解除关联",
                    Action::Run("detach", format!("{}\n{}", src.id, v.id)).when(!h.busy()),
                );
                y += 48.;
            }
            u.divider(c.x, y + 8., c.w);
            y += 20.;
            u.d.text(row(y, 25.), "笔记与批注", font(14).strong(), p.text);
            u.link(
                rect(c.end() - 78., y, 78., 25.),
                "新建笔记",
                Action::Open(Panel::Note(Prompt::Note(src.id))).when(!h.busy()),
            );
            y += 34.;
            if notes.is_empty() {
                u.d.text(
                    row(y, 20.),
                    "阅读时可记录页码、摘录和想法。",
                    font(12),
                    p.secondary,
                );
            }
            for (text, height, annotation, clock) in notes {
                if let Some(ann) = annotation {
                    let label = format!(
                        "第 {} 页{}",
                        ann.page,
                        if ann.source == "ocr" { " · OCR" } else { "" }
                    );
                    u.link(
                        rect(c.x, y, 100., 22.),
                        &label,
                        Action::Read(src.id, ann.page.max(1) as u32),
                    );
                    y += 24.;
                }
                u.d.text(row(y, height), &text, font(13).wrap(), p.text);
                u.hit(row(y, height), "复制笔记", Action::Copy(text));
                y += height + 5.;
                u.d.text(row(y, 18.), &clock, font(11), p.secondary);
                y += 33.;
            }
        });
    }
}
