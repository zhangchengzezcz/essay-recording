//! Native Win32 controls keep keyboard navigation and accessible names. Only their paint changes.
use super::*;
use theme::{high_contrast, palette, rgb};
use windows_sys::Win32::{
    Graphics::Gdi::*,
    UI::{
        Controls::{DRAWITEMSTRUCT, ODS_DISABLED, ODS_FOCUS, ODS_NOFOCUSRECT, ODS_SELECTED},
        HiDpi::GetDpiForWindow,
    },
};
fn side(id: i32) -> bool {
    matches!(
        id,
        ID_BRAND
            | ID_PROJECT_LIST
            | ID_PROJECTS_LABEL
            | ID_SECTIONS_LABEL
            | ID_HUB
            | ID_ARCHIVES
            | ID_IMPORT
            | ID_CREATE_PROJECT
            | ID_CAPTURE
            | ID_TIMELINE
            | ID_WORKSPACE
            | ID_RESEARCH
            | ID_EXPORT
    )
}
fn paper(id: i32) -> u32 {
    if side(id) {
        palette().group
    } else {
        palette().canvas
    }
}
fn units(h: HWND, n: i32) -> i32 {
    unsafe { (GetDpiForWindow(h) as i32 * n + 48) / 96 }
}
unsafe fn fill(dc: HDC, rect: &RECT, color: u32) {
    SetDCBrushColor(dc, color);
    FillRect(dc, rect, GetStockObject(DC_BRUSH));
}
pub(super) unsafe fn rounded(dc: HDC, r: RECT, color: u32, radius: i32) {
    if high_contrast() {
        let saved = SaveDC(dc);
        SelectObject(dc, GetStockObject(DC_BRUSH));
        SelectObject(dc, GetStockObject(NULL_PEN));
        SetDCBrushColor(dc, color);
        RoundRect(dc, r.left, r.top, r.right, r.bottom, radius * 2, radius * 2);
        RestoreDC(dc, saved);
        return;
    }
    draw_rounded_aa(dc, r.left, r.top, r.right - r.left, r.bottom - r.top, radius, color);
}
pub unsafe fn prepare(h: HWND) {
    for (id, height) in [
        (ID_PROJECT_LIST, 53),
        (ID_LIBRARY, 56),
        (ID_ACTIVITY, 44),
        (ID_OVERVIEW, 70),
    ] {
        SendDlgItemMessageW(h, id, LB_SETITEMHEIGHT, 0, units(h, height) as isize);
    }
    for (id, label) in [
        (ID_QUERY, "搜索"),
        (ID_FIND, "搜索项目或事件"),
        (ID_FRAME_NOTE, "添加截图备注…"),
    ] {
        SendDlgItemMessageW(h, id, 0x1501, 0, wide(label).as_ptr() as isize);
    }
    let inset = units(h, 8);
    for id in [ID_HISTORY_TEXT, ID_QUERY, ID_FIND, ID_FRAME_NOTE, 604] {
        let ctrl = GetDlgItem(h, id);
        if !ctrl.is_null() {
            SendMessageW(ctrl, 0x00d3, 3, (inset | (inset << 16)) as isize);
        }
    }
}
pub unsafe fn erase(h: HWND, dc: HDC) {
    let mut client = std::mem::zeroed();
    GetClientRect(h, &mut client);
    let p = palette();
    fill(dc, &client, p.canvas);
    let mut edge: RECT = std::mem::zeroed();
    GetWindowRect(GetDlgItem(h, ID_PROJECT_LIST), &mut edge);
    MapWindowPoints(null_mut(), h, &mut edge as *mut RECT as _, 2);
    client.left = units(h, 6);
    client.top += units(h, 5);
    client.right = edge.right + units(h, 12);
    client.bottom -= units(h, 6);
    rounded(dc, client, p.group, units(h, 18));
}

// Draw the transparent ICO onto the current canvas. A static ICON control caches
// its initial matte and can leave white corners after a change to dark mode.
pub unsafe fn welcome_icon(l: isize) {
    let item = &*(l as *const DRAWITEMSTRUCT);
    let r = item.rcItem;
    fill(item.hDC, &r, palette().canvas);
    let size = (r.right - r.left).min(r.bottom - r.top);
    let icon = LoadImageW(
        GetModuleHandleW(null()),
        1 as _,
        IMAGE_ICON,
        size,
        size,
        LR_SHARED,
    );
    DrawIconEx(
        item.hDC,
        (r.right + r.left - size) / 2,
        (r.bottom + r.top - size) / 2,
        icon,
        size,
        size,
        0,
        null_mut(),
        DI_NORMAL,
    );
}
pub unsafe fn dialog_background(h: HWND, dc: HDC, welcome: bool) {
    let mut window = std::mem::zeroed();
    GetClientRect(h, &mut window);
    fill(dc, &window, palette().canvas);
    if !welcome {
        return;
    }
    let feature = GetDlgItem(h, 780);
    if !feature.is_null() && IsWindowVisible(feature) != 0 {
        let mut features = RECT {
            left: 20,
            top: 76,
            right: 328,
            bottom: 186,
        };
        MapDialogRect(h, &mut features);
        rounded(dc, features, palette().group, units(h, 16));
    }
}

pub unsafe fn colors(dc: HDC, child: HWND, main: bool, welcome: bool, message: u32) -> isize {
    let p = palette();
    let id = GetDlgCtrlID(child);
    if matches!(id, ID_HISTORY_TEXT | 685) {
        // RichEdit owns its text formatting, including red/green diff ranges.
        return 0;
    }
    let field = message == WM_CTLCOLOREDIT;
    let base = if field || (welcome && (780..=785).contains(&id)) {
        p.group
    } else if main && message != WM_CTLCOLORDLG {
        paper(id)
    } else {
        p.canvas
    };
    let muted = matches!(
        id,
        ID_EXPORT_STATUS
            | ID_INPUT_SUMMARY
            | ID_RECORDING_STATUS
            | ID_LIBRARY_INFO
            | ID_EMPTY_BODY
            | ID_PROJECTS_LABEL
            | ID_SECTIONS_LABEL
            | ID_WIZARD_DESC
            | ID_WIZARD_STEP
            | 602
            | 786
            | 787
    );
    let color = if muted { p.secondary } else { p.text };
    SetTextColor(dc, color);
    SetBkColor(dc, base);
    SetDCBrushColor(dc, base);
    GetStockObject(DC_BRUSH) as isize
}
unsafe fn font_of(dc: HDC, h: HWND) {
    let font = SendMessageW(h, WM_GETFONT, 0, 0);
    if font != 0 {
        SelectObject(dc, font as _);
    }
}
unsafe fn type_line(dc: HDC, text: &str, mut rect: RECT, color: u32, centered: bool) {
    SetBkMode(dc, TRANSPARENT as i32);
    SetTextColor(dc, color);
    DrawTextW(
        dc,
        wide(text).as_ptr(),
        -1,
        &mut rect,
        DT_SINGLELINE
            | DT_NOPREFIX
            | DT_VCENTER
            | DT_END_ELLIPSIS
            | if centered { DT_CENTER } else { DT_LEFT },
    );
}
pub unsafe fn button(l: isize, active: bool) {
    let item = &*(l as *const DRAWITEMSTRUCT);
    let dc = item.hDC;
    let h = item.hwndItem;
    let id = item.CtlID as i32;
    let high = high_contrast();
    let p = palette();
    let disabled = item.itemState & ODS_DISABLED != 0;
    let down = item.itemState & ODS_SELECTED != 0;
    let saved = SaveDC(dc);
    let mut r = item.rcItem;
    let primary = matches!(
        id,
        ID_CREATE_PROJECT
            | ID_GET_STARTED
            | ID_REPORT
            | ID_EXPORT_VIDEO
            | ID_BIND
            | ID_REFERENCE
            | IDOK
    );
    let background = if high {
        GetSysColor(COLOR_BTNFACE)
    } else {
        paper(id)
    };
    let face = if high {
        GetSysColor(if down || active {
            COLOR_HIGHLIGHT
        } else {
            COLOR_BTNFACE
        })
    } else if disabled {
        p.group
    } else if primary {
        if down {
            rgb(0, 78, 167)
        } else {
            rgb(0, 104, 219)
        }
    } else if down || active {
        p.selected
    } else if side(id) && p.mode == theme::Mode::Light {
        p.canvas
    } else {
        p.control
    };
    let color = if high {
        GetSysColor(if disabled {
            COLOR_GRAYTEXT
        } else if down || active {
            COLOR_HIGHLIGHTTEXT
        } else {
            COLOR_BTNTEXT
        })
    } else if disabled {
        p.disabled
    } else if primary {
        rgb(255, 255, 255)
    } else if matches!(id, ID_STOP_RECORDING | ID_DELETE_FRAME) {
        p.removed
    } else if active || id == ID_EXPORT {
        p.accent
    } else {
        p.text
    };
    fill(dc, &r, background);
    let pad = units(h, 1);
    InflateRect(&mut r, -pad, -pad);
    if high {
        rounded(dc, r, GetSysColor(COLOR_BTNTEXT), units(h, 8));
        InflateRect(&mut r, -pad, -pad);
    }
    rounded(
        dc,
        r,
        face,
        if id == ID_START_RECORDING {
            r.bottom / 2
        } else {
            units(h, 8)
        },
    );
    font_of(dc, h);
    if id == ID_START_RECORDING {
        let size = units(h, 16);
        let icon = LoadImageW(
            GetModuleHandleW(null()),
            2 as _,
            IMAGE_ICON,
            size,
            size,
            LR_SHARED,
        );
        DrawIconEx(
            dc,
            units(h, 9),
            (item.rcItem.bottom - size) / 2,
            icon,
            size,
            size,
            0,
            null_mut(),
            DI_NORMAL,
        );
        r.left += size + units(h, 6);
    }
    let mut label = [0u16; 100];
    let n = GetWindowTextW(h, label.as_mut_ptr(), 100);
    type_line(
        dc,
        &String::from_utf16_lossy(&label[..n as usize]),
        r,
        color,
        true,
    );
    if item.itemState & (ODS_FOCUS | ODS_NOFOCUSRECT) == ODS_FOCUS {
        InflateRect(&mut r, -2, -2);
        DrawFocusRect(dc, &r);
    }
    RestoreDC(dc, saved);
}
pub unsafe fn list_row(l: isize) {
    let item = &*(l as *const DRAWITEMSTRUCT);
    if item.itemID == u32::MAX {
        return;
    }
    let h = item.hwndItem;
    let dc = item.hDC;
    let id = item.CtlID as i32;
    let selected = item.itemState & ODS_SELECTED != 0;
    let high = high_contrast();
    let p = palette();
    let n = SendMessageW(h, LB_GETTEXTLEN, item.itemID as usize, 0);
    if !(0..=262144).contains(&n) {
        return;
    }
    let mut chars = vec![0u16; n as usize + 1];
    SendMessageW(
        h,
        LB_GETTEXT,
        item.itemID as usize,
        chars.as_mut_ptr() as isize,
    );
    let text = String::from_utf16_lossy(&chars[..n as usize]);
    let (head, note) = text.split_once('\t').unwrap_or((&text, ""));
    let saved = SaveDC(dc);
    let mut r = item.rcItem;
    let background = if high {
        GetSysColor(COLOR_WINDOW)
    } else {
        paper(id)
    };
    let focus = p.selected;
    let ink = if high {
        GetSysColor(if selected {
            COLOR_HIGHLIGHTTEXT
        } else {
            COLOR_WINDOWTEXT
        })
    } else {
        p.text
    };
    let muted = if high { ink } else { p.secondary };
    fill(dc, &r, background);
    InflateRect(&mut r, -units(h, 1), -units(h, 2));
    if selected {
        rounded(dc, r, focus, units(h, 9));
    }
    let mut content = r;
    content.left += units(h, 12);
    content.right -= units(h, 8);
    font_of(dc, h);
    if id == ID_ACTIVITY {
        let mut stamp = content;
        stamp.right = stamp.left + units(h, 153);
        type_line(dc, head.trim(), stamp, muted, false);
        content.left = stamp.right + units(h, 7);
        let mut mark = content;
        mark.top = (r.top + r.bottom) / 2 - units(h, 3);
        mark.bottom = mark.top + units(h, 6);
        mark.right = mark.left + units(h, 6);
        let color = if high {
            ink
        } else if note.contains("移除") || note.contains("删除") {
            p.removed
        } else if note.contains("版本") || note.contains("新增") {
            p.added
        } else {
            p.accent
        };
        rounded(dc, mark, color, units(h, 3));
        content.left += units(h, 16);
        type_line(dc, note.trim(), content, ink, false);
    } else if note.is_empty() {
        type_line(dc, head.trim(), content, ink, false);
    } else {
        let mid = (content.top + content.bottom) / 2;
        let mut top = content;
        top.top = mid - units(h, 20);
        top.bottom = mid;
        type_line(dc, head.trim(), top, ink, false);
        let mut lower = content;
        lower.top = mid;
        lower.bottom = mid + units(h, 20);
        type_line(dc, note.trim(), lower, muted, false);
    }
    if item.itemState & (ODS_FOCUS | ODS_NOFOCUSRECT) == ODS_FOCUS {
        DrawFocusRect(dc, &r);
    }
    RestoreDC(dc, saved);
}
