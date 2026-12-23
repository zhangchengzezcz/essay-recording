use super::*;
use essay_history::{Annotation, Entry};

pub fn is_version(e: &Entry) -> bool {
    !e.hash.is_empty() && matches!(e.kind.as_str(), "file.added" | "version.saved")
}
pub fn detail(e: &Entry) -> String {
    match e.kind.as_str() {
        "reference.annotation" => serde_json::from_str::<Annotation>(&e.detail)
            .map(|a| translated_format!("第 {} 页 · {}", "Page {} · {}", a.page, a.text))
            .unwrap_or_default(),
        "reference.citation" => serde_json::from_str::<essay_history::Citation>(&e.detail)
            .map(|c| c.format(&e.name))
            .unwrap_or_default(),
        _ => e.detail.clone(),
    }
}

#[derive(Default)]
pub struct Browser {
    pub resource: String,
    pub version: i64,
    pub browsing_older: bool,
    pub source: i64,
    pub all: bool,
    pub details: bool,
}
impl App {
    pub fn file_matches(&self) -> Vec<usize> {
        let query = self.field(Field::Query).to_lowercase();
        self.history
            .state
            .files
            .iter()
            .enumerate()
            .filter_map(|(i, f)| {
                (query.is_empty() || f.name.to_lowercase().contains(&query)).then_some(i)
            })
            .collect()
    }
    pub fn sources(&self) -> Vec<&essay_history::Source> {
        let query = self.field(Field::Query);
        let lowered = query.to_lowercase();
        let hits = self.history.search.as_ref().filter(|(q, _)| q == query);
        self.history
            .state
            .sources
            .iter()
            .filter(|s| {
                query.is_empty()
                    || s.formatted.to_lowercase().contains(&lowered)
                    || self
                        .history
                        .entry(s.id)
                        .is_some_and(|e| e.name.to_lowercase().contains(&lowered))
                    || hits.is_some_and(|(_, ids)| ids.contains(&s.id))
            })
            .collect()
    }
    pub fn update_selection(&mut self) {
        self.timeline_rows();
        match self.page {
            Page::Files => {
                let list = self.file_matches();
                let state = &self.history.state;
                if let Some(&idx) = list
                    .iter()
                    .find(|&&i| state.files[i].resource == self.library.resource)
                    .or_else(|| list.first())
                {
                    self.library.resource = state.files[idx].resource.clone();
                    let versions = self.history.versions(&self.library.resource);
                    if !self.library.browsing_older
                        || !versions.iter().any(|e| e.id == self.library.version)
                    {
                        self.library.browsing_older = false;
                        self.library.version = versions.first().map_or(0, |v| v.id);
                    }
                    if !self.panels.contains(&Panel::Compare)
                        && !self.library.all
                        && self.library.version > 0
                    {
                        self.request_diff(self.library.version, -1)
                    }
                } else {
                    self.library.resource.clear();
                    self.library.browsing_older = false;
                    self.library.version = 0;
                }
            }
            Page::Research => {
                let list = self.sources();
                if !list.iter().any(|s| s.id == self.library.source) {
                    self.library.source = list.first().map_or(0, |s| s.id);
                }
            }
            _ => {}
        }
    }
    pub fn file_select(&mut self, index: usize) {
        if let Some(item) = self.history.state.files.get(index) {
            self.library.resource = item.resource.clone();
            self.library.version = 0;
            self.library.details = false;
            self.library.browsing_older = false;
            self.scroll_to(Zone::Details, 0.);
            self.update_selection();
        }
    }
    pub fn source_select(&mut self, id: i64) {
        let current = self
            .history
            .entry(id)
            .and_then(|e| {
                self.history
                    .state
                    .sources
                    .iter()
                    .find(|s| s.resource == e.resource)
            })
            .map(|src| src.id);
        if let Some(current) = current {
            if self.page != Page::Research {
                self.navigate(Page::Research)
            }
            self.library.source = current;
            self.scroll_to(Zone::Details, 0.);
        } else {
            self.fail(crate::lang::t("这项资料已经移除。", "Source removed."))
        }
    }
    pub fn compare(&mut self, id: i64) {
        if self.history.entry(id).is_none_or(|e| e.hash.is_empty()) {
            self.fail(crate::lang::t(
                "此时间点未保留快照。",
                "No snapshot retained at this time.",
            ));
            return;
        }
        self.form.version = id;
        self.form.base = -1;
        self.open_panel(Panel::Compare);
        self.request_diff(id, -1);
    }
    pub fn compare_versions(&self) -> Vec<&Entry> {
        let Some(item) = self.history.entry(self.form.version) else {
            return vec![];
        };
        if is_version(item) {
            self.history.versions(&item.resource)
        } else {
            vec![item]
        }
    }
    pub fn version_label(&self, id: i64) -> String {
        let Some(e) = self.history.entry(id) else {
            return String::new();
        };
        let number = e.ordinal.map_or(String::new(), |n| {
            translated_format!("第 {n} 版 · ", "Version {n} · ")
        });
        format!(
            "{number}{}",
            navigation::display_time(&e.time).replace('-', "/")
        )
    }
    pub fn set_field(&mut self, id: Field, value: String) {
        self.set(id, value);
        match id {
            Field::AiQuery => self.scroll_to(Zone::Modal, 0.),
            Field::AiTool | Field::AiMarkdown | Field::AiExcerpt => self.editor.dirty = true,
            Field::Search => self.scroll_to(Zone::Main, 0.),
            Field::Find | Field::Query => {
                if self.page == Page::Research {
                    self.history.search_due = Some(Instant::now() + Duration::from_millis(360));
                }
                self.timeline.limit = 250;
                self.scroll_to(Zone::Main, 0.);
                self.scroll_to(Zone::Details, 0.);
                self.update_selection();
            }
            Field::Mask(_) => {
                let _ = self.check_mask();
            }
            Field::Associate => self.scroll_to(Zone::Modal, 0.),
            _ => {}
        }
        self.changed()
    }
}
