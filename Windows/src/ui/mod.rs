mod draw;
mod icons;
mod theme;
use crate::*;
pub use draw::*;
pub use icons::*;
pub use theme::*;

#[derive(Clone, Copy, Debug, Hash, Eq, PartialEq)]
pub enum Field {
    AiTool,
    AiQuery,
    AiMarkdown,
    AiExcerpt,
    Author,
    Title,
    Seconds,
    Search,
    Query,
    Find,
    Note,
    Body,
    Excluded,
    Quota,
    Keep,
    Mask(usize),
    Citation(usize),
    Associate,
    Alias,
    Byline,
    Redactions,
    Omission(usize),
    GapReason(usize),
    PageQuery,
    Annotation,
    Excerpt,
}
impl Field {
    pub fn multi(self) -> bool {
        matches!(
            self,
            Self::AiMarkdown
                | Self::AiExcerpt
                | Self::Note
                | Self::Body
                | Self::Redactions
                | Self::Annotation
                | Self::Excerpt
        )
    }
    pub fn numeric(self) -> bool {
        matches!(
            self,
            Self::Seconds | Self::Quota | Self::Keep | Self::Mask(_)
        )
    }
    pub fn limit(self) -> usize {
        match self {
            Self::Omission(_) | Self::GapReason(_) => 500,
            Self::AiTool => 160,
            Self::AiMarkdown => 100_000,
            Self::AiExcerpt => 40_000,
            Self::Author => 128,
            Self::Title => 256,
            Self::Seconds => 4,
            Self::Mask(_) => 3,
            Self::Keep => 4,
            Self::Quota => 7,
            _ if self.multi() => 30000,
            _ => 2048,
        }
    }
}
#[derive(Clone, Copy, Debug, Hash, Eq, PartialEq)]
pub enum Zone {
    Side,
    Main,
    Details,
    Diff,
    Modal,
    Menu,
    Report,
    ReportVisits,
    Reader,
}

mod ai_statement;
mod ai_views;
mod capture;
mod consent_view;
mod controls;
mod files;
mod menus;
mod projects;
mod sharing;
mod sheets;
mod software_update;
mod workspace;
use controls::*;

#[derive(Clone)]
pub struct Hit {
    pub rect: Rect,
    pub label: String,
    pub action: Action,
    pub context: Option<Popup>,
    pub zone: Option<Zone>,
}
#[derive(Clone, Copy)]
pub struct Scroll {
    pub area: Rect,
    pub zone: Zone,
    pub max: f32,
    pub thumb: Rect,
}
#[derive(Clone, Copy, PartialEq)]
pub struct EditBox {
    pub rect: Rect,
    pub id: Field,
    pub background: Color,
    pub multiline: bool,
}
#[derive(Default)]
pub struct Scene {
    pub hits: Vec<Hit>,
    pub scrolls: Vec<Scroll>,
    pub edit: Option<EditBox>,
    pub picture: Option<Rect>,
    pub default: Action,
    pub initial: Option<(Zone, f32)>,
}
impl Scene {
    pub fn hit(&self, pt: (f32, f32)) -> Option<&Hit> {
        self.hits.iter().rev().find(|h| h.rect.contains(pt))
    }
    pub fn area(&self, pt: (f32, f32)) -> Option<&Scroll> {
        self.scrolls.iter().rev().find(|s| s.area.contains(pt))
    }
    pub fn find(&self, a: &Action) -> Option<&Hit> {
        self.hits.iter().find(|h| &h.action == a)
    }
}
pub struct Pointer {
    pub pos: (f32, f32),
    pub pressed: Action,
    pub keyboard: Action,
    pub menu: Option<(Popup, Rect)>,
    pub hint: Option<String>,
}
impl Default for Pointer {
    fn default() -> Self {
        Self {
            pos: (-1., -1.),
            pressed: Action::None,
            keyboard: Action::None,
            menu: None,
            hint: None,
        }
    }
}
struct Studio<'a> {
    a: &'a App,
    d: &'a Canvas,
    p: Palette,
    all: Rect,
    pointer: &'a Pointer,
    scene: Scene,
    clip: Rect,
    zone: Option<Zone>,
    active: bool,
}
pub fn render(a: &App, d: &Canvas, mode: Mode, all: Rect, pointer: &Pointer) -> Scene {
    let mut u = Studio {
        a,
        d,
        p: mode.colors(),
        all,
        pointer,
        scene: Scene::default(),
        clip: all,
        zone: None,
        active: a.panel().is_none() && pointer.menu.is_none(),
    };
    if !a.gate.ready() {
        u.setup();
    } else {
        u.main_view();
    }
    if let Some(panel) = a.panel() {
        u.layer(pointer.menu.is_none());
        if let Some(i) = a.gate.reading {
            u.library_policy(i)
        } else {
            u.sheet(panel);
        }
    }
    if a.gate.browser_setup {
        u.layer(pointer.menu.is_none());
        u.browser_setup_modal();
    }
    if a.history.archiving() || a.report_job.is_some() || a.editor.working() {
        u.layer(false);
        u.dim();
        let r = all.center(270., 80.);
        u.card(r, 16.);
        d.text(
            r,
            if a.editor.working() {
                crate::lang::t("正在处理说明…", "Saving note…")
            } else if a.report_job.is_some() {
                crate::lang::t("正在生成报告…", "Generating report…")
            } else {
                crate::lang::t("正在导出项目…", "Exporting project…")
            },
            font(14).center().strong(),
            u.p.text,
        );
    } else if let Some((popup, anchor)) = pointer.menu {
        u.layer(true);
        u.menu(popup, anchor);
    }
    if a.updates.banner && a.error.is_empty() && pointer.menu.is_none() {
        u.update_banner();
    }
    if !a.error.is_empty() {
        u.layer(true);
        u.dim();
        let r = all.center(418., 196.);
        u.card(r, 18.);
        d.text(
            r.at(24., 18., 370., 28.),
            "essay recording",
            font(17).bold(),
            u.p.text,
        );
        d.text(
            r.at(24., 55., 370., 78.),
            &a.error,
            font(13).wrap(),
            u.p.text,
        );
        u.primary(
            r.at(322., 146., 72., 28.),
            crate::lang::t("好", "OK"),
            Action::ClearError,
        );
    } else if let Some(label) = &pointer.hint {
        if let Some(h) = u.scene.hit(pointer.pos).filter(|h| h.label == *label) {
            let width = (d.measure(label, font(12), 420.).0 + 22.).min(446.);
            let x = h.rect.cx().min(all.end() - width - 8.).max(8.);
            let y = if h.rect.bottom() + 42. > all.bottom() {
                h.rect.y - 36.
            } else {
                h.rect.bottom() + 6.
            };
            let r = rect(x, y, width, 28.);
            d.fill(r, 7., u.p.text);
            d.text(r.inset(7., 0.), label, font(12).center(), u.p.canvas);
        }
    }
    u.scene
}
