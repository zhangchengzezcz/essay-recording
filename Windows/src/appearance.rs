use super::*;
use dialogs::Action;
use windows_sys::Win32::{
    Graphics::{Gdi::*, GdiPlus as gp},
    UI::{
        Controls::{DRAWITEMSTRUCT, ODS_FOCUS, ODS_NOFOCUSRECT, ODS_SELECTED},
        HiDpi::GetDpiForWindow,
    },
};

pub const TABS: [i32; 5] = [ID_CAPTURE, ID_TIMELINE, ID_WORKSPACE, ID_RESEARCH, ID_EXPORT];
pub const SLOGAN: &str = "Your work. Your process. Your proof.";
pub const SLOGAN_ZH: &str = "你的作品，你的过程，你的佐证。";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

use theme::{high_contrast, palette, rgb};

pub unsafe fn initialize(h: HWND) {
    // These fonts belong to their dialog. Release them when that dialog closes.
    for (id, size) in [
        (ID_BRAND, 16),
        (ID_PROJECT_HEADING, 20),
        (ID_EMPTY_TITLE, 21),
        (ID_EXPORT_BOX, 18),
        (601, 24),
        (ID_WIZARD_TITLE, 19),
        (608, 15),
    ] {
        let item = GetDlgItem(h, id);
        if !item.is_null() {
            let height = -((size * GetDpiForWindow(h) as i32) / 96);
            let font = CreateFontW(
                height,
                0,
                0,
                0,
                600,
                0,
                0,
                0,
                1,
                0,
                0,
                5,
                0,
                wide("Microsoft YaHei UI").as_ptr(),
            );
            if !font.is_null() {
                let prev = SendMessageW(item, WM_GETFONT, 0, 0);
                SendMessageW(item, WM_SETFONT, font as usize, 1);
                if prev != 0 {
                    DeleteObject(prev as _);
                }
            }
        }
    }
}
pub unsafe fn refresh_fonts(h: HWND) {
    initialize(h);
}
pub unsafe fn release(h: HWND) {
    for id in [
        ID_BRAND,
        ID_PROJECT_HEADING,
        ID_EMPTY_TITLE,
        ID_EXPORT_BOX,
        601,
        ID_WIZARD_TITLE,
        608,
    ] {
        let item = GetDlgItem(h, id);
        if !item.is_null() {
            let font = SendMessageW(item, WM_GETFONT, 0, 0);
            if font != 0 {
                DeleteObject(font as _);
            }
        }
    }
}
pub unsafe fn sidebar_item(l: isize, active: bool) {
    let item = &*(l as *const DRAWITEMSTRUCT);
    let dc = item.hDC;
    let h = item.hwndItem;
    let mut rect = item.rcItem;
    let high = high_contrast();
    let selected = active || item.itemState & ODS_SELECTED != 0;
    let saved = SaveDC(dc);
    let p = palette();
    let bg = if high { GetSysColor(COLOR_WINDOW) } else { p.group };
    SetDCBrushColor(dc, bg);
    FillRect(dc, &rect, GetStockObject(DC_BRUSH));
    let pad = (GetDpiForWindow(h) as i32) / 96;
    if selected {
        let fill = if high { GetSysColor(COLOR_HIGHLIGHT) } else { p.selected };
        let mut pill = rect;
        InflateRect(&mut pill, -pad, -pad);
        surface::rounded(dc, pill, fill, (8 * GetDpiForWindow(h) as i32) / 96);
    }
    let mut label = [0u16; 80];
    let n = GetWindowTextW(h, label.as_mut_ptr(), 80);
    let font = SendMessageW(h, WM_GETFONT, 0, 0);
    if font != 0 {
        SelectObject(dc, font as _);
    }
    SetBkMode(dc, TRANSPARENT as i32);
    SetTextColor(
        dc,
        if high {
            GetSysColor(if selected {
                COLOR_HIGHLIGHTTEXT
            } else {
                COLOR_WINDOWTEXT
            })
        } else {
            p.text
        },
    );
    rect.left += (12 * GetDpiForWindow(h) as i32) / 96;
    DrawTextW(
        dc,
        label.as_ptr(),
        n,
        &mut rect,
        DT_SINGLELINE | DT_LEFT | DT_VCENTER | DT_NOPREFIX,
    );
    if item.itemState & (ODS_FOCUS | ODS_NOFOCUSRECT) == ODS_FOCUS {
        DrawFocusRect(dc, &rect);
    }
    RestoreDC(dc, saved);
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Author {
    pub name: String,
    pub symbol: usize,
    pub has_picture: bool,
    pub seen: String,
}
fn base() -> PathBuf {
    root().with_file_name("Profile")
}
fn avatar() -> PathBuf {
    base().join("Portrait.png")
}
impl Author {
    pub fn load() -> Self {
        fs::read(base().join("profile.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }
    fn save(&self) -> std::io::Result<()> {
        fs::create_dir_all(base())?;
        fs::write(base().join("profile.tmp"), serde_json::to_vec(self)?)?;
        fs::rename(base().join("profile.tmp"), base().join("profile.json"))
    }
}

struct GdiToken(usize);
impl GdiToken {
    fn start() -> Option<Self> {
        let mut token = 0usize;
        let input = gp::GdiplusStartupInput {
            GdiplusVersion: 1,
            DebugEventCallback: 0,
            SuppressBackgroundThread: 0,
            SuppressExternalCodecs: 1,
        };
        (unsafe { gp::GdiplusStartup(&mut token, &input, null_mut()) } == 0).then_some(Self(token))
    }
}
impl Drop for GdiToken {
    fn drop(&mut self) {
        if self.0 != 0 {
            unsafe {
                gp::GdiplusShutdown(self.0);
            }
        }
    }
}
unsafe fn scale_photo(file: &Path) -> bool {
    let Some(_session) = GdiToken::start() else {
        return false;
    };
    let mut image = null_mut();
    if gp::GdipLoadImageFromFile(wide(&file.to_string_lossy()).as_ptr(), &mut image) != 0 {
        return false;
    }
    let (mut w, mut h) = (0, 0);
    gp::GdipGetImageWidth(image, &mut w);
    gp::GdipGetImageHeight(image, &mut h);
    let edge = w.min(h);
    let mut photo = null_mut();
    let mut ok = false;
    if edge > 0
        && u64::from(w) * u64::from(h) <= 100_000_000
        && gp::GdipCreateBitmapFromScan0(256, 256, 0, 0x26200A, null(), &mut photo) == 0
    {
        let mut graphics = null_mut();
        if gp::GdipGetImageGraphicsContext(photo as _, &mut graphics) == 0 {
            gp::GdipSetInterpolationMode(graphics, gp::InterpolationModeHighQualityBicubic);
            let drawn = gp::GdipDrawImageRectRectI(
                graphics,
                image,
                0,
                0,
                256,
                256,
                ((w - edge) / 2) as i32,
                ((h - edge) / 2) as i32,
                edge as i32,
                edge as i32,
                gp::UnitPixel,
                null(),
                0,
                null_mut(),
            ) == 0;
            gp::GdipDeleteGraphics(graphics);
            let png = windows_sys::core::GUID::from_u128(0x557cf406_1a04_11d3_9a73_0000f81ef32e);
            ok = drawn
                && gp::GdipSaveImageToFile(
                    photo as _,
                    wide(&base().join("selected.png").to_string_lossy()).as_ptr(),
                    &png,
                    null(),
                ) == 0;
        }
        gp::GdipDisposeImage(photo as _);
    }
    gp::GdipDisposeImage(image);
    ok
}
pub unsafe fn draw_author(l: isize, profile: &Author, draft: bool) {
    let item = &*(l as *const DRAWITEMSTRUCT);
    let dc = item.hDC;
    let mut r = item.rcItem;
    let bg = if high_contrast() && item.CtlID != ID_PROFILE as u32 {
        GetSysColor(COLOR_BTNFACE)
    } else {
        palette().canvas
    };
    SetDCBrushColor(dc, bg);
    FillRect(dc, &r, GetStockObject(DC_BRUSH));
    let w = (r.right - r.left).min(r.bottom - r.top) - 4;
    let left = (r.right - w) / 2;
    let top = (r.bottom - w) / 2;
    let saved = SaveDC(dc);
    let color = if high_contrast() {
        GetSysColor(COLOR_HIGHLIGHT)
    } else {
        rgb(20, 109, 218)
    };
    let path_wide = if profile.has_picture {
        let file = if draft {
            base().join("selected.png")
        } else {
            avatar()
        };
        Some(wide(&file.to_string_lossy()))
    } else {
        None
    };
    let drawn = draw_circle_aa(
        dc,
        left,
        top,
        w,
        color,
        path_wide.as_ref().map_or(null(), |p| p.as_ptr()),
    );
    if !drawn {
        let initial = profile.name.chars().next().unwrap_or('E').to_string();
        let symbol = ["", "✎", "☘", "☾", "★", "✦"]
            .get(profile.symbol)
            .copied()
            .unwrap_or("");
        let font = CreateFontW(
            -w / 2,
            0,
            0,
            0,
            600,
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            wide("Segoe UI Symbol").as_ptr(),
        );
        let prev = SelectObject(dc, font);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(
            dc,
            if high_contrast() {
                GetSysColor(COLOR_HIGHLIGHTTEXT)
            } else {
                rgb(255, 255, 255)
            },
        );
        DrawTextW(
            dc,
            wide(if symbol.is_empty() { &initial } else { symbol }).as_ptr(),
            -1,
            &mut r,
            DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
        );
        SelectObject(dc, prev);
        DeleteObject(font);
    }
    RestoreDC(dc, saved);
    if item.itemState & (ODS_FOCUS | ODS_NOFOCUSRECT) == ODS_FOCUS {
        DrawFocusRect(dc, &item.rcItem);
    }
}

unsafe fn show_wizard_step(d: Ui, first: bool, step: usize) {
    let vis = |id: i32, show: bool| {
        ShowWindow(GetDlgItem(d.0, id), if show { SW_SHOWNA } else { SW_HIDE });
    };
    let is_welcome = first && step == 0;
    let is_features = first && step == 1;
    let is_profile = !first || step == 2;
    let is_ready = first && step == 3;
    for id in [ID_WELCOME_ICON, 601, 602, 608, 786] {
        vis(id, is_welcome);
    }
    for id in [780, 781, 782, 783, 784, 785] {
        vis(id, is_features);
    }
    for id in [603, 604, 605, 606, 607] {
        vis(id, is_profile);
    }
    vis(ID_WIZARD_TITLE, is_features || is_profile || is_ready || !first);
    vis(ID_WIZARD_DESC, is_profile || is_ready || !first);
    vis(ID_WIZARD_STEP, first);
    vis(ID_WIZARD_BACK, first && step > 0);
    if !first {
        d.set(ID_WIZARD_TITLE, "个人资料");
        d.set(ID_WIZARD_DESC, &format!("版本 {VERSION} · 资料仅保存在此设备"));
        d.set(IDCANCEL, "取消");
        d.set(IDOK, "保存");
    } else {
        d.set(ID_WIZARD_STEP, &format!("{} / 4", step + 1));
        match step {
            0 => {
                d.set(IDCANCEL, "跳过");
                d.set(IDOK, "继续");
            }
            1 => {
                d.set(ID_WIZARD_TITLE, "为写作过程留下清晰记录");
                d.set(IDCANCEL, "跳过");
                d.set(IDOK, "继续");
            }
            2 => {
                d.set(ID_WIZARD_TITLE, "设置你的署名（选填）");
                d.set(ID_WIZARD_DESC, "仅用于本机识别和导出报告时的可选署名，随时可修改。");
                d.set(IDCANCEL, "跳过");
                d.set(IDOK, "继续");
            }
            _ => {
                d.set(ID_WIZARD_TITLE, "一切就绪");
                d.set(
                    ID_WIZARD_DESC,
                    "继续在 Word、Pages 或 WPS 中写作。\r\n在左侧栏切换录制、时间线、文件与版本、资料库与导出。",
                );
                d.set(IDCANCEL, "取消");
                d.set(IDOK, "开始使用");
            }
        }
    }
    InvalidateRect(d.0, null(), 1);
}

pub fn edit(owner: Ui, profile: &mut Author, first: bool) {
    let mut proposed = profile.clone();
    let mut changed = false;
    let mut step = if first { 0usize } else { 2usize };
    let _ = fs::create_dir_all(base());
    let saved = dialogs::modal(owner, ID_AUTHOR_DIALOG, |d, a| {
        match a {
            Action::Init => {
                if !first {
                    dialogs::title(d, "个人资料与版本信息");
                }
                unsafe {
                    let icon = LoadIconW(GetModuleHandleW(null()), 1 as _);
                    SendMessageW(d.0, WM_SETICON, 1, icon as isize);
                    SendMessageW(d.0, WM_SETICON, 0, icon as isize);
                    SendMessageW(d.0, DM_SETDEFID, IDOK as usize, 0);
                    show_wizard_step(d, first, step);
                }
                d.set(602, &format!("版本 {VERSION} · 资料仅保存在此设备"));
                d.set(604, &proposed.name);
                for s in ["首字母", "铅笔", "叶子", "月亮", "星星", "光芒"] {
                    d.add(607, s);
                }
                d.msg(607, CB_SETCURSEL, proposed.symbol.min(5));
            }
            Action::Draw(603, l) => unsafe { draw_author(l, &proposed, changed) },
            Action::Command(ID_WIZARD_BACK, _) if first && step > 0 => {
                step -= 1;
                unsafe { show_wizard_step(d, first, step); }
            }
            Action::Command(id @ (605 | 606), _) => {
                let selected = history::pick(d, if id == 605 { 3 } else { 4 }, "");
                if !selected.is_empty() {
                    if unsafe { scale_photo(Path::new(&selected)) } {
                        changed = true;
                        proposed.has_picture = true;
                        dialogs::redraw(d, 603);
                    } else {
                        d.error("无法读取这张图片，请选择 JPG、PNG 或 BMP。");
                    }
                }
            }
            Action::Command(607, 1) => {
                proposed.symbol = d.index(607);
                proposed.has_picture = false;
                dialogs::redraw(d, 603);
            }
            Action::Command(604, EN_CHANGE) => {
                proposed.name = d.text(604).chars().take(64).collect();
                dialogs::redraw(d, 603);
            }
            Action::Command(IDOK, _) => {
                if first && step < 3 {
                    if step == 2 {
                        proposed.name = d.text(604).chars().take(64).collect();
                    }
                    step += 1;
                    unsafe { show_wizard_step(d, first, step); }
                    return false;
                }
                proposed.name = d.text(604).chars().take(64).collect();
                return true;
            }
            _ => {}
        }
        false
    });
    if saved {
        if proposed.has_picture && changed {
            if let Err(e) = fs::rename(base().join("selected.png"), avatar()) {
                owner.error(&e.to_string());
                return;
            }
        }
        if !proposed.has_picture {
            let _ = fs::remove_file(avatar());
        }
        *profile = proposed;
    }
    let _ = fs::remove_file(base().join("selected.png"));
    if saved || first {
        profile.seen = VERSION.into();
        if let Err(e) = profile.save() {
            owner.error(&e.to_string());
        }
        dialogs::redraw(owner, ID_PROFILE);
    }
}
