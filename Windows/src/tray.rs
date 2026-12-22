//! The recording session lives in the main process. No login item, service,
//! global hook or hidden recorder survives an explicit quit.
use super::*;
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
};

pub const EVENT: u32 = WM_APP + 8;
pub const COMMAND: u32 = WM_APP + 9;
pub const OPEN: usize = 1;
pub const PAUSE: usize = 2;
pub const STOP: usize = 3;
pub const QUIT: usize = 4;

#[derive(Default)]
pub struct Tray {
    state: Option<(bool, Option<&'static str>)>,
}

unsafe fn data(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut item: NOTIFYICONDATAW = std::mem::zeroed();
    item.cbSize = std::mem::size_of_val(&item) as u32;
    item.hWnd = hwnd;
    item.uID = 1;
    item
}

impl Tray {
    pub fn available(&self) -> bool {
        self.state.is_some()
    }
    pub fn reset(&mut self) {
        self.state = None;
    }
    pub unsafe fn remove(&mut self, hwnd: HWND) {
        if self.state.take().is_some() {
            Shell_NotifyIconW(NIM_DELETE, &data(hwnd));
        }
    }
    pub unsafe fn sync(&mut self, hwnd: HWND, app: &App) {
        if !app.running {
            self.remove(hwnd);
            return;
        }
        let state = (app.paused, app.coverage_issue());
        if self.state == Some(state) {
            return;
        }
        let mut item = data(hwnd);
        item.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        item.uCallbackMessage = EVENT;
        item.hIcon = LoadIconW(
            GetModuleHandleW(null()),
            if app.paused { 1usize } else { 2usize } as _,
        );
        let status = if app.paused { "已暂停" } else { "录制中" };
        let label = format!(
            "essay recording · {status}\n{}",
            state.1.unwrap_or("截图、前台应用与已授权网站")
        );
        for (dest, src) in item.szTip.iter_mut().take(127).zip(label.encode_utf16()) {
            *dest = src;
        }
        if (self.available() && Shell_NotifyIconW(NIM_MODIFY, &item) != 0)
            || Shell_NotifyIconW(NIM_ADD, &item) != 0
        {
            self.state = Some(state);
        } else {
            self.reset();
        }
    }
}

pub unsafe fn show(hwnd: HWND) {
    ShowWindow(
        hwnd,
        if IsIconic(hwnd) != 0 {
            SW_RESTORE
        } else {
            SW_SHOW
        },
    );
    SetForegroundWindow(hwnd);
}

/// Run outside the window's mutable borrow. The shell menu runs a nested
/// message loop, and timer/lock messages must continue to be dispatched.
pub unsafe fn event(hwnd: HWND, event: u32, paused: bool) {
    if event == WM_LBUTTONUP || event == WM_LBUTTONDBLCLK {
        show(hwnd);
    } else if event == WM_RBUTTONUP || event == WM_CONTEXTMENU {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            show(hwnd);
            return;
        }
        let mut point = POINT { x: 0, y: 0 };
        GetCursorPos(&mut point);
        AppendMenuW(
            menu,
            MF_STRING | MF_GRAYED,
            0,
            wide(if paused {
                "录制已暂停"
            } else {
                "正在录制"
            })
            .as_ptr(),
        );
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        for (id, title) in [
            (OPEN, "显示主窗口"),
            (
                PAUSE,
                if paused {
                    "继续录制"
                } else {
                    "暂停录制"
                },
            ),
            (STOP, "停止录制"),
            (QUIT, "停止并退出"),
        ] {
            AppendMenuW(menu, MF_STRING, id, wide(title).as_ptr());
        }
        SetForegroundWindow(hwnd);
        let command = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
            point.x,
            point.y,
            0,
            hwnd,
            null(),
        );
        DestroyMenu(menu);
        PostMessageW(hwnd, WM_NULL, 0, 0);
        if command > 0 {
            PostMessageW(hwnd, COMMAND, command as usize, paused as isize);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tray_lifecycle() {
        // Exercise the OS shell with a private test window, no real session.
        unsafe {
            let hwnd = CreateWindowExW(
                0,
                wide("STATIC").as_ptr(),
                wide("Fixture").as_ptr(),
                WS_OVERLAPPEDWINDOW,
                -8000,
                -8000,
                300,
                200,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            assert!(!hwnd.is_null());
            let mut tray = Tray::default();
            let mut app = App {
                running: true,
                ..Default::default()
            };
            assert!(!tray.available());
            tray.sync(hwnd, &app);
            assert!(tray.available());
            app.paused = true;
            tray.sync(hwnd, &app);
            assert_eq!(tray.state, Some((true, None)));
            app.running = false;
            tray.sync(hwnd, &app);
            assert!(!tray.available());
            DestroyWindow(hwnd);
        }
    }
}
