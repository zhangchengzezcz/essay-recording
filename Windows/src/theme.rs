//! Opaque content, neutral supporting surfaces and system-controlled high contrast.
//! Keep the palette on the UI thread. Never read preferences from a paint callback.
use super::*;
use std::cell::Cell;
use windows_sys::Win32::{
    Graphics::{Dwm::*, Gdi::*},
    System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD},
    UI::{
        Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
        Controls::SetWindowTheme,
    },
};

pub const fn rgb(r: u32, g: u32, b: u32) -> u32 {
    r | (g << 8) | (b << 16)
}
const fn gray(level: u32) -> u32 {
    rgb(level, level, level)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Light,
    Dark,
    HighContrast,
}
#[derive(Clone, Copy)]
pub struct Palette {
    pub mode: Mode,
    pub canvas: u32,
    pub group: u32,
    pub control: u32,
    pub selected: u32,
    pub tab: u32,
    pub text: u32,
    pub secondary: u32,
    pub disabled: u32,
    pub accent: u32,
    pub added: u32,
    pub removed: u32,
}

impl Mode {
    pub fn colors(self) -> Palette {
        match self {
            Self::Light => Palette {
                mode: self,
                canvas: gray(255),
                group: gray(245),
                control: gray(237),
                selected: gray(221),
                tab: gray(255),
                text: gray(28),
                secondary: gray(94),
                disabled: gray(123),
                accent: rgb(0, 83, 177),
                added: rgb(13, 109, 55),
                removed: rgb(177, 37, 38),
            },
            Self::Dark => Palette {
                mode: self,
                canvas: gray(0),
                group: gray(28),
                control: gray(42),
                selected: gray(65),
                tab: gray(68),
                text: gray(244),
                secondary: gray(182),
                disabled: gray(141),
                accent: rgb(127, 199, 255),
                added: rgb(89, 217, 141),
                removed: rgb(255, 129, 123),
            },
            Self::HighContrast => unsafe {
                let ink = GetSysColor(COLOR_WINDOWTEXT);
                Palette {
                    mode: self,
                    canvas: GetSysColor(COLOR_WINDOW),
                    group: GetSysColor(COLOR_WINDOW),
                    control: GetSysColor(COLOR_BTNFACE),
                    selected: GetSysColor(COLOR_HIGHLIGHT),
                    tab: GetSysColor(COLOR_HIGHLIGHT),
                    text: ink,
                    secondary: ink,
                    disabled: GetSysColor(COLOR_GRAYTEXT),
                    accent: GetSysColor(COLOR_HOTLIGHT),
                    added: ink,
                    removed: ink,
                }
            },
        }
    }

    unsafe fn system() -> Self {
        let mut value: HIGHCONTRASTW = std::mem::zeroed();
        value.cbSize = std::mem::size_of_val(&value) as u32;
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            value.cbSize,
            &mut value as *mut _ as _,
            0,
        );
        if value.dwFlags & HCF_HIGHCONTRASTON != 0 {
            return Self::HighContrast;
        }
        let mut light = 1u32;
        let mut size = std::mem::size_of_val(&light) as u32;
        let result = RegGetValueW(
            HKEY_CURRENT_USER,
            wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize").as_ptr(),
            wide("AppsUseLightTheme").as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            &mut light as *mut _ as _,
            &mut size,
        );
        if result == ERROR_SUCCESS && light == 0 {
            Self::Dark
        } else {
            Self::Light
        }
    }
}

thread_local! {
    static COLORS: Cell<Palette> = Cell::new(Mode::Light.colors());
}
pub fn palette() -> Palette {
    COLORS.with(Cell::get)
}
pub fn high_contrast() -> bool {
    palette().mode == Mode::HighContrast
}

// The document renderer uses the same colors as Rust. Exported files retain their own colors.
#[repr(C)]
pub struct NativeColors {
    canvas: u32,
    group: u32,
    text: u32,
    added: u32,
    removed: u32,
}

#[no_mangle]
pub extern "C" fn essay_native_colors() -> NativeColors {
    let p = palette();
    NativeColors {
        canvas: p.canvas,
        group: p.group,
        text: p.text,
        added: p.added,
        removed: p.removed,
    }
}

unsafe fn attribute(h: HWND, attribute: DWMWINDOWATTRIBUTE, value: u32) {
    DwmSetWindowAttribute(h, attribute as u32, &value as *const _ as _, 4);
}

pub(super) unsafe fn apply(h: HWND, mode: Mode) {
    let p = mode.colors();
    COLORS.with(|current| current.set(p));
    let dark = mode == Mode::Dark;
    let high = mode == Mode::HighContrast;
    attribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, dark as u32);
    attribute(h, DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_NONE as u32);
    attribute(
        h,
        DWMWA_CAPTION_COLOR,
        if high { DWMWA_COLOR_DEFAULT } else { p.canvas },
    );
    attribute(
        h,
        DWMWA_TEXT_COLOR,
        if high { DWMWA_COLOR_DEFAULT } else { p.text },
    );

    let dark_controls = wide("DarkMode_Explorer");
    let dark_combo = wide("DarkMode_CFD");
    let mut child = GetWindow(h, GW_CHILD);
    while !child.is_null() {
        let mut name = [0u16; 32];
        let n = GetClassNameW(child, name.as_mut_ptr(), name.len() as i32);
        let class = String::from_utf16_lossy(&name[..n as usize]).to_ascii_lowercase();
        if matches!(
            class.as_str(),
            "combobox" | "edit" | "listbox" | "richedit50w" | "button"
        ) {
            let style = if !dark {
                null()
            } else if class == "combobox" {
                dark_combo.as_ptr()
            } else {
                dark_controls.as_ptr()
            };
            SetWindowTheme(child, style, null());
        }
        if class == "richedit50w" {
            refresh_history_colors(child);
        }
        child = GetWindow(child, GW_HWNDNEXT);
    }
    RedrawWindow(
        h,
        null(),
        null_mut(),
        RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_ALLCHILDREN,
    );
}

/// Shared by the main window, secondary dialogs, and native document reader.
#[no_mangle]
pub(super) unsafe extern "C" fn essay_dialog_theme(h: HWND, m: u32, w: usize, l: isize) -> isize {
    match m {
        WM_INITDIALOG | WM_THEMECHANGED | WM_SETTINGCHANGE | WM_SYSCOLORCHANGE => {
            apply(h, Mode::system());
            return 0;
        }
        WM_ERASEBKGND | WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX
        | WM_CTLCOLORBTN | WM_CTLCOLORDLG => {}
        _ => return 0,
    }
    if high_contrast() {
        return 0;
    }
    let main = !GetDlgItem(h, ID_PROJECT_HEADING).is_null();
    let welcome = !GetDlgItem(h, 601).is_null();
    if m == WM_ERASEBKGND {
        if main {
            surface::erase(h, w as _);
        } else {
            surface::dialog_background(h, w as _, welcome);
        }
        return 1;
    }
    surface::colors(w as _, l as _, main, welcome, m)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(c: u32) -> f64 {
        let linear = |shift: u32| {
            let v = f64::from((c >> shift) & 255) / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(0) + 0.7152 * linear(8) + 0.0722 * linear(16)
    }

    #[test]
    fn neutral_surfaces_and_readable_text() {
        for (mode, value) in [(Mode::Light, 255), (Mode::Dark, 0)] {
            let p = mode.colors();
            assert_eq!(p.canvas, gray(value));
            for surface in [p.group, p.control, p.selected, p.tab] {
                assert_eq!(surface, gray(surface & 255));
            }
            for (text, paper) in [
                (p.text, p.canvas),
                (p.secondary, p.canvas),
                (p.secondary, p.group),
                (p.secondary, p.selected),
                (p.accent, p.tab),
                (p.accent, p.selected),
                (p.added, p.group),
                (p.removed, p.group),
            ] {
                let (a, b) = (luminance(text), luminance(paper));
                let contrast = (a.max(b) + 0.05) / (a.min(b) + 0.05);
                assert!(
                    contrast >= 4.5,
                    "{mode:?} {text:06x} on {paper:06x} = {contrast}"
                );
            }
        }
    }
}
