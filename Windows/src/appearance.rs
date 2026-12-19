use super::*;
use dialogs::Action;
use windows_sys::Win32::{
    Graphics::{Dwm::*, Gdi::*, GdiPlus as gp},
    UI::{
        Controls::{DRAWITEMSTRUCT, ODS_FOCUS, ODS_NOFOCUSRECT, ODS_SELECTED},
        HiDpi::GetDpiForWindow,
    },
};

pub const TABS: [i32; 4] = [ID_CAPTURE, ID_TIMELINE, ID_WORKSPACE, ID_RESEARCH];
pub const SLOGAN: &str = "Your work. Your process. Your proof.";
pub const SLOGAN_ZH: &str = "你的作品，你的过程，你的佐证。";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub(super) fn rgb(r: u32, g: u32, b: u32) -> u32 {
    r | (g << 8) | (b << 16)
}
pub(super) unsafe fn high_contrast() -> bool {
    use windows_sys::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
    let mut value: HIGHCONTRASTW = std::mem::zeroed();
    value.cbSize = std::mem::size_of_val(&value) as u32;
    SystemParametersInfoW(
        SPI_GETHIGHCONTRAST,
        value.cbSize,
        &mut value as *mut _ as _,
        0,
    );
    value.dwFlags & HCF_HIGHCONTRASTON != 0
}
pub unsafe fn initialize(h: HWND) {
    if !high_contrast() {
        let material = DWMSBT_MAINWINDOW;
        DwmSetWindowAttribute(
            h,
            DWMWA_SYSTEMBACKDROP_TYPE as _,
            &material as *const _ as _,
            4,
        );
    }
    // These fonts belong to their dialog. Release them when that dialog closes.
    for (id, size) in [
        (ID_BRAND, 17),
        (ID_PROJECT_HEADING, 20),
        (ID_EMPTY_TITLE, 21),
        (ID_EXPORT_BOX, 16),
        (601, 24),
        (608, 16),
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
                SendMessageW(item, WM_SETFONT, font as usize, 1);
            }
        }
    }
}
pub unsafe fn release(h: HWND) {
    for id in [
        ID_BRAND,
        ID_PROJECT_HEADING,
        ID_EMPTY_TITLE,
        ID_EXPORT_BOX,
        601,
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
pub unsafe fn tab(l: isize, active: bool) {
    let item = &*(l as *const DRAWITEMSTRUCT);
    let dc = item.hDC;
    let mut rect = item.rcItem;
    let high = high_contrast();
    let selected = active || item.itemState & ODS_SELECTED != 0;
    let saved = SaveDC(dc);
    let outer = if high {
        GetSysColor(COLOR_WINDOW)
    } else {
        rgb(230, 237, 248)
    };
    let inside = if high {
        GetSysColor(COLOR_HIGHLIGHT)
    } else {
        rgb(255, 255, 255)
    };
    let brush = CreateSolidBrush(if high { outer } else { rgb(255, 255, 255) });
    FillRect(dc, &rect, brush);
    DeleteObject(brush);
    let face = CreateSolidBrush(outer);
    let prev = SelectObject(dc, face);
    SelectObject(dc, GetStockObject(NULL_PEN));
    let id = item.CtlID as i32;
    RoundRect(
        dc,
        if id == ID_CAPTURE { 0 } else { -rect.bottom },
        0,
        rect.right + if id == ID_RESEARCH { 0 } else { rect.bottom },
        rect.bottom,
        rect.bottom,
        rect.bottom,
    );
    SelectObject(dc, prev);
    DeleteObject(face);
    if selected {
        let pad = 2 * (GetDpiForWindow(item.hwndItem) as i32) / 96;
        rect.left += pad;
        rect.right -= pad;
        rect.top += pad;
        rect.bottom -= pad;
        let fill = CreateSolidBrush(inside);
        let prev = SelectObject(dc, fill);
        SelectObject(dc, GetStockObject(NULL_PEN));
        RoundRect(
            dc,
            rect.left,
            rect.top,
            rect.right,
            rect.bottom,
            rect.bottom,
            rect.bottom,
        );
        SelectObject(dc, prev);
        DeleteObject(fill);
    }
    let mut label = [0u16; 80];
    let n = GetWindowTextW(item.hwndItem, label.as_mut_ptr(), 80);
    let font = SendMessageW(item.hwndItem, WM_GETFONT, 0, 0);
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
        } else if selected {
            rgb(0, 87, 188)
        } else {
            rgb(46, 61, 83)
        },
    );
    DrawTextW(
        dc,
        label.as_ptr(),
        n,
        &mut rect,
        DT_SINGLELINE | DT_CENTER | DT_VCENTER,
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
    FillRect(
        dc,
        &r,
        GetSysColorBrush(if item.CtlID == ID_PROFILE as u32 || !high_contrast() {
            COLOR_WINDOW
        } else {
            COLOR_BTNFACE
        }),
    );
    let w = r.right.min(r.bottom) - 4;
    let left = (r.right - w) / 2;
    let top = (r.bottom - w) / 2;
    let saved = SaveDC(dc);
    let circle = CreateEllipticRgn(left, top, left + w, top + w);
    SelectClipRgn(dc, circle);
    DeleteObject(circle);
    let color = if high_contrast() {
        GetSysColor(COLOR_HIGHLIGHT)
    } else {
        rgb(20, 109, 218)
    };
    let brush = CreateSolidBrush(color);
    FillRect(dc, &r, brush);
    DeleteObject(brush);
    let mut drawn = false;
    if profile.has_picture {
        let file = if draft {
            base().join("selected.png")
        } else {
            avatar()
        };
        if let Some(_session) = GdiToken::start() {
            let mut image = null_mut();
            if gp::GdipLoadImageFromFile(wide(&file.to_string_lossy()).as_ptr(), &mut image) == 0 {
                let mut graphics = null_mut();
                if gp::GdipCreateFromHDC(dc, &mut graphics) == 0 {
                    gp::GdipSetInterpolationMode(graphics, gp::InterpolationModeHighQualityBicubic);
                    drawn = gp::GdipDrawImageRectI(graphics, image, left, top, w, w) == 0;
                    gp::GdipDeleteGraphics(graphics);
                }
                gp::GdipDisposeImage(image);
            }
        }
    }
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
        SetTextColor(dc, GetSysColor(COLOR_HIGHLIGHTTEXT));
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

pub fn edit(owner: Ui, profile: &mut Author, first: bool) {
    let mut proposed = profile.clone();
    let mut changed = false;
    let _ = fs::create_dir_all(base());
    let saved = dialogs::modal(owner, ID_AUTHOR_DIALOG, |d, a| {
        match a {
            Action::Init => {
                if !first {
                    dialogs::title(d, "个人资料与版本信息");
                    d.set(IDOK, "保存");
                    d.set(IDCANCEL, "取消");
                }
                unsafe {
                    let icon = LoadIconW(GetModuleHandleW(null()), 1 as _);
                    SendMessageW(d.0, WM_SETICON, 1, icon as isize);
                    SendMessageW(d.0, WM_SETICON, 0, icon as isize);
                    SendMessageW(d.0, DM_SETDEFID, IDOK as usize, 0);
                }
                d.set(602, &format!("{VERSION}   ·   本次更新"));
                d.set(604, &proposed.name);
                for s in ["首字母", "铅笔", "叶子", "月亮", "星星", "光芒"] {
                    d.add(607, s);
                }
                d.msg(607, CB_SETCURSEL, proposed.symbol.min(5));
            }
            Action::Draw(603, l) => unsafe { draw_author(l, &proposed, changed) },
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
