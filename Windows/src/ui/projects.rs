use super::*;

impl Studio<'_> {
    pub(super) fn main_view(&mut self) {
        let r = self.all.inset(11., 11.);
        let side = 232.;
        self.sidebar(r.at(0., 0., side, r.h));
        let content = r.at(side + 10., 0., r.w - side - 10., r.h);
        if self.a.page.hub() {
            self.projects(content);
            return;
        }
        let Some(project) = self.a.project() else {
            self.welcome_project(content);
            return;
        };
        let view = self.header(content, project);
        match self.a.page {
            Page::Capture => self.captures(view, project),
            Page::Timeline => self.timeline(view, project),
            Page::Files => self.files(view, false),
            Page::Research => self.files(view, true),
            Page::Export => self.sharing(view, project),
            _ => {}
        }
    }
    fn welcome_project(&mut self, r: Rect) {
        self.profile(rect(r.end() - 52., r.y + 20., 32., 32.));
        let area = r.at(0., r.h * 0.43 - 107., r.w, 220.);
        self.d.app_icon(area.row(0., 100.).center(100., 100.));
        self.brand(area.row(114., 52.));
        self.primary(
            rect(r.cx() - 90., area.y + 187., 86., 30.),
            crate::lang::t("新建项目", "New Project"),
            Action::Open(Panel::New),
        );
        self.button(
            rect(r.cx() + 4., area.y + 187., 86., 30.),
            crate::lang::t("导入归档", "Import"),
            Action::Import,
        );
    }
    pub(super) fn profile(&mut self, r: Rect) {
        self.avatar(r, &self.a.author, false);
        if self.a.updates.active() {
            self.d.circle(r.end() - 3., r.y + 3., 5., self.p.canvas);
            self.d.circle(r.end() - 3., r.y + 3., 4., self.p.accent);
        }
        self.hit(
            r,
            if self.a.author.name.is_empty() {
                crate::lang::t("个人资料与版本信息", "Profile and About")
            } else {
                &self.a.author.name
            },
            Action::Open(Panel::Profile),
        )
    }
    pub(super) fn avatar(&self, r: Rect, author: &appearance::Author, draft: bool) {
        if !author.has_picture
            || !self.d.file(
                r,
                &if draft {
                    appearance::draft()
                } else {
                    appearance::avatar()
                },
                r.w / 2.,
            )
        {
            self.d.circle(r.cx(), r.cy(), r.w * 0.5, 0x0785ff);
            self.d
                .icon(r, AVATARS[author.symbol.min(5)], r.w * 0.45, 0xffffff)
        }
        self.d
            .border(r, r.w / 2., mix(self.p.canvas, 0x0785ff, 0.52), 1.);
    }
    pub(super) fn brand(&self, r: Rect) {
        self.d.text(
            r,
            crate::lang::t(appearance::SLOGAN_ZH, appearance::SLOGAN),
            font(19).strong().center(),
            self.p.text,
        )
    }
    fn destination(&mut self, r: Rect, page: Page, icon: Icon, label: &str, count: i64) {
        let current = self.a.page == page;
        self.hover(r, current, 10.);
        let c = self.selected_text(current);
        self.d.icon(
            r.at(11., 0., 19., r.h),
            icon,
            16.,
            if current && !page.hub() {
                self.p.accent
            } else if page.hub() {
                c
            } else {
                self.p.secondary
            },
        );
        self.d.text(
            r.at(38., 0., r.w - 84., r.h),
            label,
            if current { font(13).strong() } else { font(13) },
            c,
        );
        if count > 0 {
            self.d.text(
                r.at(r.w - 52., 0., 40., r.h),
                &count.to_string(),
                font(11).right(),
                self.p.secondary,
            )
        }
        self.hit(r, label, Action::Go(page));
    }
    fn sidebar(&mut self, r: Rect) {
        let a = self.a;
        let p = self.p;
        self.d.fill(r, 23., p.sidebar);
        self.d.border(r, 23., p.line, 1.);
        self.d.text(
            r.at(16., 14., 131., 25.),
            "essay recording",
            font(14).bold(),
            p.text,
        );
        self.icon_button(
            r.at(148., 14., 30., 26.),
            Icon::Import,
            crate::lang::t("导入项目归档", "Import Project Archive"),
            Action::Import.when(!a.locked()),
        );
        let btn = r.at(178., 15., 38., 24.);
        self.d
            .fill(btn, 7., if self.hot(btn) { p.selected } else { p.control });
        self.d.border(btn, 7., p.line, 1.);
        self.icon_button(
            btn,
            Icon::Plus,
            crate::lang::t("新建项目", "New Project"),
            Action::Open(Panel::New).when(!a.locked()),
        );
        let row = r.inset(9., 0.);
        self.destination(
            row.row(47., 34.),
            Page::Projects,
            Icon::Grid,
            crate::lang::t("所有项目", "All Projects"),
            0,
        );
        self.d.text(
            r.at(19., 97., 180., 20.),
            crate::lang::t("最近项目", "Recent"),
            font(12).strong(),
            p.secondary,
        );
        self.destination(
            row.row(r.h - 44., 34.),
            Page::Archived,
            Icon::Archive,
            crate::lang::t("已归档", "Archived"),
            0,
        );
        let mut y = r.bottom() - 54.;
        if let Some(project) = a.project().filter(|_| a.running) {
            y -= 31.;
            let row = rect(r.x + 14., y, r.w - 28., 29.);
            let label = format!(
                "{} · {}",
                if a.paused {
                    crate::lang::t("已暂停", "Paused")
                } else {
                    crate::lang::t("记录中", "Recording")
                },
                project.title
            );
            let c = if a.paused { 0xff9500 } else { p.remove };
            self.d.icon(
                row.at(0., 0., 20., 29.),
                if a.paused { Icon::Pause } else { Icon::Record },
                15.,
                c,
            );
            self.d
                .text(row.at(25., 0., row.w - 25., 29.), &label, font(12), c);
            self.hit(row, &label, Action::Select(a.selected));
        }
        if a.project().is_some() && !a.page.hub() {
            let h = &a.history.state;
            y -= 200.;
            self.divider(r.x + 14., y, r.w - 28.);
            self.d.text(
                rect(r.x + 19., y + 9., 175., 21.),
                crate::lang::t("当前项目", "Current Project"),
                font(11).strong(),
                p.secondary,
            );
            for (i, (page, icon, name, count)) in [
                (
                    Page::Capture,
                    Icon::Capture,
                    crate::lang::t("录制", "Capture"),
                    0,
                ),
                (
                    Page::Timeline,
                    Icon::Timeline,
                    crate::lang::t("时间线", "Timeline"),
                    0,
                ),
                (
                    Page::Files,
                    Icon::Versions,
                    crate::lang::t("文件与版本", "Files & Versions"),
                    h.usage.versions,
                ),
                (
                    Page::Research,
                    Icon::Books,
                    crate::lang::t("资料库", "Research"),
                    h.sources.len() as i64,
                ),
                (
                    Page::Export,
                    Icon::Share,
                    crate::lang::t("导出", "Export"),
                    0,
                ),
            ]
            .into_iter()
            .enumerate()
            {
                self.destination(
                    rect(row.x, y + 37. + i as f32 * 33., row.w, 31.),
                    page,
                    icon,
                    name,
                    count,
                )
            }
        }
        let projects = a.recent(false);
        let list = r.at(0., 125., r.w, y - r.y - 132.);
        if projects.is_empty() {
            self.d.text(
                list.at(19., 0., 185., 20.),
                crate::lang::t("还没有最近项目", "No recent projects"),
                font(13),
                p.secondary,
            );
        } else {
            self.scroll(
                list,
                Zone::Side,
                projects.len() as f32 * 47. + 6.,
                |u, start| {
                    for (i, &id) in projects.iter().enumerate() {
                        let area = rect(row.x, start + 5. + i as f32 * 47., row.w, 45.);
                        if !area.intersection(list).visible() {
                            continue;
                        }
                        let project = &a.projects[id];
                        let selected = !a.page.hub() && id == a.selected;
                        let recording = a.running && id == a.selected;
                        u.hover(area, selected, 9.);
                        if recording {
                            u.d.circle(
                                area.x + 12.,
                                area.y + 14.,
                                4.,
                                if a.paused { 0xff9500 } else { p.remove },
                            )
                        }
                        let x = if recording { 23. } else { 8. };
                        u.d.text(
                            area.at(x, 4., area.w - x - 8., 19.),
                            &project.title,
                            font(13).strong(),
                            u.selected_text(selected),
                        );
                        let mut info = translated_format!(
                            "{} 张   ·   {}s",
                            "{} images   ·   {}s",
                            project.frames.len(),
                            project.interval_seconds()
                        );
                        if project.seconds > 0 {
                            info += &format!("   ·   {}", navigation::duration(project.seconds));
                        }
                        u.d.text(
                            area.at(8., 23., area.w - 16., 17.),
                            &info,
                            font(11),
                            if p.mode == Mode::HighContrast {
                                u.selected_text(selected)
                            } else {
                                p.secondary
                            },
                        );
                        u.register(
                            area,
                            &project.title,
                            Action::Select(id).when(!a.locked() || id == a.selected),
                            Some(Popup::Project(id)),
                        );
                    }
                },
            )
        }
    }
    fn projects(&mut self, r: Rect) {
        let a = self.a;
        let archived = a.page == Page::Archived;
        let p = self.p;
        self.d.text(
            r.at(22., 18., r.w - 426., 36.),
            if archived {
                crate::lang::t("已归档", "Archived")
            } else {
                crate::lang::t("所有项目", "All Projects")
            },
            font(22).bold(),
            p.text,
        );
        self.field(
            r.at(r.w - 372., 22., 200., 28.),
            Field::Search,
            crate::lang::t("搜索项目", "Find a project"),
        );
        self.control(
            r.at(r.w - 163., 23., 100., 26.),
            crate::lang::t("新建项目", "New Project"),
            Some(Icon::Plus),
            Style::Primary,
            Action::Open(Panel::New).when(!a.locked()),
        );
        self.profile(r.at(r.w - 54., 20., 32., 32.));
        let query = a.field(Field::Search).to_lowercase();
        let items: Vec<_> = a
            .recent(archived)
            .into_iter()
            .filter(|i| a.projects[*i].title.to_lowercase().contains(&query))
            .collect();
        let view = r.row(77., r.h - 77.);
        if items.is_empty() {
            self.empty(
                view,
                Icon::Folder,
                if query.is_empty() {
                    crate::lang::t("暂无项目", "No projects")
                } else {
                    crate::lang::t("没有匹配的项目", "No matches")
                },
                "",
            );
            return;
        }
        self.scroll(view, Zone::Main, items.len() as f32 * 77., |u, y| {
            for (i, id) in items.into_iter().enumerate() {
                let row = rect(r.x + 12., y + i as f32 * 77., r.w - 24., 76.);
                if !view.intersection(row).visible() {
                    continue;
                }
                let project = &a.projects[id];
                let info = a.hub.get(&project.id);
                u.hover(row, false, 12.);
                u.d.icon(row.at(4., 0., 30., row.h), Icon::Folder, 26., p.accent);
                let col = row.at(46., 0., row.w - 300., row.h);
                let recent = info.map_or("", |s| &s.recent);
                let top = if recent.is_empty() { 16. } else { 6. };
                u.d.text(col.row(top, 21.), &project.title, font(14).strong(), p.text);
                let meta = translated_format!(
                    "{} 张截图 · {} 个版本 · {} 项资料 · {}",
                    "{} captures · {} versions · {} sources · {}",
                    project.frames.len(),
                    info.map_or(0, |s| s.versions),
                    info.map_or(0, |s| s.sources),
                    file_size(info.map_or(0, |s| s.bytes))
                );
                u.d.text(col.row(top + 22., 18.), &meta, font(11), p.secondary);
                if !recent.is_empty() {
                    u.d.text(
                        col.row(top + 43., 18.),
                        &translated_format!("最近  {recent}", "Recent  {recent}"),
                        font(12),
                        p.secondary,
                    )
                }
                u.d.text(
                    row.at(row.w - 241., 0., 142., row.h),
                    &navigation::short_time(project.updated_at.as_deref().unwrap_or("")),
                    font(13).right(),
                    p.secondary,
                );
                u.register(
                    row.at(0., 0., row.w - 91., row.h),
                    &project.title,
                    Action::Select(id).when(!a.locked() || a.selected == id),
                    Some(Popup::Project(id)),
                );
                u.button(
                    row.at(row.w - 84., 25., 78., 26.),
                    if archived {
                        crate::lang::t("取消归档", "Restore")
                    } else {
                        crate::lang::t("归档", "Archive")
                    },
                    Action::Archive(id).when(!a.locked()),
                );
                u.divider(col.x, row.bottom(), row.w - 52.);
            }
        });
    }
}
