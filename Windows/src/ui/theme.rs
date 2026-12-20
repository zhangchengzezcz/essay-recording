use crate::*;
use windows_sys::Win32::{
    Graphics::{Dwm::*, Gdi::*},
    System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD},
    UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
};

pub type Color = u32; // RRGGBB, alpha is separate.
pub fn swap(c: Color) -> Color {
    (c & 0xff00) | ((c & 255) << 16) | (c >> 16)
}
pub fn mix(a: Color, b: Color, amount: f32) -> Color {
    let channel = |s: u32| {
        ((((a >> s) & 255) as f32) * (1. - amount) + (((b >> s) & 255) as f32) * amount).round()
            as u32
    };
    channel(16) << 16 | channel(8) << 8 | channel(0)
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
    pub canvas: Color,
    pub group: Color,
    pub sidebar: Color,
    pub control: Color,
    pub selected: Color,
    pub line: Color,
    pub text: Color,
    pub secondary: Color,
    pub muted: Color,
    pub accent: Color,
    pub primary: Color,
    pub on_primary: Color,
    pub add: Color,
    pub remove: Color,
}
impl Mode {
    pub fn system() -> Self {
        unsafe {
            let mut info: HIGHCONTRASTW = std::mem::zeroed();
            info.cbSize = std::mem::size_of_val(&info) as u32;
            SystemParametersInfoW(
                SPI_GETHIGHCONTRAST,
                info.cbSize,
                &mut info as *mut _ as _,
                0,
            );
            if info.dwFlags & HCF_HIGHCONTRASTON != 0 {
                return Self::HighContrast;
            }
            let mut value = 1u32;
            let mut size = 4;
            let ok = RegGetValueW(
                HKEY_CURRENT_USER,
                wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize").as_ptr(),
                wide("AppsUseLightTheme").as_ptr(),
                RRF_RT_REG_DWORD,
                null_mut(),
                &mut value as *mut _ as _,
                &mut size,
            );
            if ok == ERROR_SUCCESS && value == 0 {
                Self::Dark
            } else {
                Self::Light
            }
        }
    }
    pub fn apply(self, hwnd: HWND) {
        unsafe {
            let dark = i32::from(self == Self::Dark);
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                &dark as *const _ as _,
                4,
            );
        }
    }
    pub fn colors(self) -> Palette {
        match self {
            Self::Light => Palette {
                mode: self,
                canvas: 0xffffff,
                group: 0xf5f5f5,
                sidebar: 0xf2f2f2,
                control: 0xececee,
                selected: 0xdddddf,
                line: 0xe1e1e3,
                text: 0x202023,
                secondary: 0x68686d,
                muted: 0x909096,
                accent: 0x007aff,
                primary: 0x0075ed,
                on_primary: 0xffffff,
                add: 0x056e38,
                remove: 0xba2429,
            },
            Self::Dark => Palette {
                mode: self,
                canvas: 0x000000,
                group: 0x1c1c1c,
                sidebar: 0x1c1c1c,
                control: 0x303033,
                selected: 0x414144,
                line: 0x37373a,
                text: 0xf5f5f7,
                secondary: 0xafafb5,
                muted: 0x88888e,
                accent: 0x429bff,
                primary: 0x087bf0,
                on_primary: 0xffffff,
                add: 0x5cde91,
                remove: 0xff7a75,
            },
            Self::HighContrast => unsafe {
                let sys = |id| swap(GetSysColor(id));
                let text = sys(COLOR_WINDOWTEXT);
                Palette {
                    mode: self,
                    canvas: sys(COLOR_WINDOW),
                    group: sys(COLOR_WINDOW),
                    sidebar: sys(COLOR_WINDOW),
                    control: sys(COLOR_BTNFACE),
                    selected: sys(COLOR_HIGHLIGHT),
                    line: text,
                    text,
                    secondary: text,
                    muted: sys(COLOR_GRAYTEXT),
                    accent: sys(COLOR_HOTLIGHT),
                    primary: sys(COLOR_HIGHLIGHT),
                    on_primary: sys(COLOR_HIGHLIGHTTEXT),
                    add: text,
                    remove: text,
                }
            },
        }
    }
}
