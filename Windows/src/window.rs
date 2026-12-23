//! Owns Win32 resources and input routing. Commands only address visible controls.
//! No document or capture data is sent to a browser or a remote renderer.
use super::*;
use std::cell::{Cell, RefCell};
use ui::{rect, Canvas, EditBox, Mode, Pointer, Rect, Scene, Scroll};
use windows_sys::Win32::{
    Graphics::Gdi::*,
    System::Threading::CreateMutexW,
    UI::{
        Controls::{EM_SETCUEBANNER, EM_SETLIMITTEXT, EM_SETMARGINS, EM_SETSEL, WM_MOUSELEAVE},
        HiDpi::*,
        Input::{Ime::*, KeyboardAndMouse::*},
    },
};

#[link(name = "Wtsapi32")]
extern "system" {
    fn WTSRegisterSessionNotification(h: HWND, flags: u32) -> i32;
    fn WTSUnRegisterSessionNotification(h: HWND) -> i32;
}
thread_local! {
    static WINDOW:RefCell<Option<Window>>=const{RefCell::new(None)};
    static INTERRUPT:Cell<u8>=const{Cell::new(0)};
    static EDIT_COLORS:Cell<(u32,u32)>=const{Cell::new((0,0xffffff))};
}
const CLASS: &str = "EssayRecording.Studio";
const EDIT_ID: usize = 1101;
const REFRESH: u32 = WM_APP + 2;

struct TextEdit {
    hwnd: HWND,
    font: HFONT,
    id: Field,
    multi: bool,
    scale: f32,
    height: i32,
}
impl Drop for TextEdit {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.hwnd);
            DeleteObject(self.font);
        }
    }
}
impl TextEdit {
    unsafe fn new(
        parent: HWND,
        area: EditBox,
        value: &str,
        label: &str,
        scale: f32,
    ) -> Option<Self> {
        let style = if area.multiline {
            (ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32 | WS_VSCROLL
        } else {
            ES_AUTOHSCROLL as u32
        };
        let hwnd = CreateWindowExW(
            0,
            wide("EDIT").as_ptr(),
            wide(&value.replace('\n', "\r\n")).as_ptr(),
            WS_CHILD | WS_TABSTOP | style,
            0,
            0,
            1,
            1,
            parent,
            EDIT_ID as HMENU,
            GetModuleHandleW(null()),
            null(),
        );
        if hwnd.is_null() {
            return None;
        }
        let font = CreateFontW(
            -(13. * scale).round() as i32,
            0,
            0,
            0,
            FW_NORMAL as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_TT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            CLEARTYPE_QUALITY as u32,
            DEFAULT_PITCH as u32,
            wide("Microsoft YaHei UI").as_ptr(),
        );
        SendMessageW(hwnd, WM_SETFONT, font as usize, 0);
        let dc = GetDC(hwnd);
        let old = SelectObject(dc, font);
        let mut metrics: TEXTMETRICW = std::mem::zeroed();
        GetTextMetricsW(dc, &mut metrics);
        SelectObject(dc, old);
        ReleaseDC(hwnd, dc);
        SendMessageW(hwnd, EM_SETLIMITTEXT, area.id.limit(), 0);
        SendMessageW(hwnd, EM_SETMARGINS, 3, 0);
        if !area.multiline {
            SendMessageW(hwnd, EM_SETCUEBANNER, 1, wide(label).as_ptr() as isize);
        }
        Some(Self {
            hwnd,
            font,
            id: area.id,
            multi: area.multiline,
            scale,
            height: metrics.tmHeight.max(1),
        })
    }
    fn value(&self) -> String {
        unsafe {
            let mut buf = vec![0u16; GetWindowTextLengthW(self.hwnd).max(0) as usize + 1];
            let n = GetWindowTextW(self.hwnd, buf.as_mut_ptr(), buf.len() as i32);
            String::from_utf16_lossy(&buf[..n as usize]).replace("\r\n", "\n")
        }
    }
    fn composing(&self) -> bool {
        unsafe {
            let ctx = ImmGetContext(self.hwnd);
            if ctx.is_null() {
                return false;
            }
            let active = ImmGetCompositionStringW(ctx, GCS_COMPSTR, null_mut(), 0) > 0;
            ImmReleaseContext(self.hwnd, ctx);
            active
        }
    }
    fn position(&self, area: Rect) {
        let px = |v: f32| (v * self.scale).round() as i32;
        let h = if self.multi { px(area.h) } else { self.height };
        let top = if self.multi {
            px(area.y)
        } else {
            (area.cy() * self.scale - h as f32 / 2.).round() as i32
        };
        unsafe {
            SetWindowPos(
                self.hwnd,
                null_mut(),
                px(area.x),
                top,
                px(area.w),
                h,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }
}

enum Drag {
    Scroll(Scroll, f32, f32),
    Mask(Rect, (f32, f32)),
    Picture(Rect, (f32, f32)),
}
pub struct Window {
    hwnd: HWND,
    app: App,
    tray: tray::Tray,
    taskbar_created: u32,
    canvas: Canvas,
    mode: Mode,
    scale: f32,
    scene: Scene,
    pointer: Pointer,
    edit: Option<TextEdit>,
    drag: Option<Drag>,
    mouse_since: Instant,
}
fn client(hwnd: HWND) -> (i32, i32) {
    unsafe {
        let mut r: RECT = std::mem::zeroed();
        GetClientRect(hwnd, &mut r);
        (r.right, r.bottom)
    }
}
fn work(hwnd: HWND) -> RECT {
    unsafe {
        let mut m: MONITORINFO = std::mem::zeroed();
        m.cbSize = std::mem::size_of_val(&m) as u32;
        GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut m);
        m.rcWork
    }
}
fn dpi(hwnd: HWND) -> f32 {
    unsafe { GetDpiForWindow(hwnd).max(96) as f32 / 96. }
}
pub fn layout_scale(width: i32, height: i32, scale: f32) -> f32 {
    // Only reduce logical size on displays whose work area cannot fit the
    // Mac minimum. Never stretch a rasterized window between monitors.
    scale
        .min(width as f32 / 960.)
        .min(height as f32 / 610.)
        .max(0.25)
}
impl Window {
    fn invalidate(&mut self) {
        self.app.redraw = false;
        unsafe {
            InvalidateRect(self.hwnd, null(), 0);
        }
    }
    fn sync_edit(&mut self) {
        let Some(area) = self.scene.edit else {
            if self.edit.is_some() {
                self.edit = None;
                unsafe {
                    SetFocus(self.hwnd);
                }
            }
            return;
        };
        let colors = (ui::swap(self.mode.colors().text), ui::swap(area.background));
        let changed = EDIT_COLORS.with(|v| v.replace(colors) != colors);
        if self
            .edit
            .as_ref()
            .is_some_and(|e| e.id != area.id || e.multi != area.multiline || e.scale != self.scale)
        {
            self.edit = None;
        }
        let value = self.app.field(area.id);
        let create = self.edit.is_none();
        if create {
            let hint = self
                .scene
                .find(&Action::Focus(area.id))
                .map_or("", |h| h.label.as_str());
            self.edit = unsafe { TextEdit::new(self.hwnd, area, value, hint, self.scale) };
        }
        if let Some(edit) = &self.edit {
            edit.position(area.rect);
            unsafe {
                if create {
                    SetFocus(edit.hwnd);
                    if area.id.numeric() || matches!(area.id, Field::Title) {
                        SendMessageW(edit.hwnd, EM_SETSEL, 0, -1);
                    } else {
                        SendMessageW(edit.hwnd, EM_SETSEL, usize::MAX, -1);
                    }
                } else if !edit.composing() && edit.value() != value {
                    SetWindowTextW(edit.hwnd, wide(&value.replace('\n', "\r\n")).as_ptr());
                    SendMessageW(edit.hwnd, EM_SETSEL, usize::MAX, -1);
                }
                if changed {
                    InvalidateRect(edit.hwnd, null(), 1);
                }
            }
        }
    }
    fn paint(&mut self, dc: HDC) {
        let (w, h) = client(self.hwnd);
        if w < 2 || h < 2 {
            return;
        }
        self.scale = layout_scale(w, h, dpi(self.hwnd));
        let area = rect(0., 0., w as f32 / self.scale, h as f32 / self.scale);
        if self.app.reset_images {
            self.canvas.forget_images();
            self.app.reset_images = false;
        }
        for attempt in 0..2 {
            if self
                .canvas
                .begin(dc, w, h, self.scale, self.mode.colors().canvas)
                .is_ok()
            {
                self.scene = ui::render(&self.app, &self.canvas, self.mode, area, &self.pointer);
                if self.canvas.end().is_ok() {
                    break;
                }
            }
            if attempt == 0 {
                if let Ok(canvas) = Canvas::new() {
                    self.canvas = canvas
                }
            }
        }
        if let Some((key, offset)) = self.scene.initial.take() {
            if key == Zone::Modal {
                self.app.ai.focus = 0;
            } else {
                self.app.timeline.focus = None;
            }
            self.app.scroll_to(key, offset);
            unsafe {
                PostMessageW(self.hwnd, REFRESH, 0, 0);
            }
        }
        self.sync_edit();
    }
    fn perform(&mut self, action: Action, anchor: Rect) {
        self.pointer.pressed = Action::None;
        self.pointer.hint = None;
        self.pointer.keyboard = Action::None;
        self.pointer.menu = None;
        self.mouse_since = Instant::now();
        self.app.focus = None;
        if let Action::Menu(popup) = action {
            self.pointer.menu = Some((popup, anchor));
            self.app.scroll_to(Zone::Menu, 0.);
        } else if let Err(e) = self.app.perform(self.hwnd, action) {
            self.app.fail(e)
        }
        self.invalidate();
    }
    fn point(&self, l: isize) -> (f32, f32) {
        (
            (l as i16) as f32 / self.scale,
            ((l >> 16) as i16) as f32 / self.scale,
        )
    }
    // Multiline EDIT may not send EN_CHANGE for a programmatic text change.
    // Commit its current value before a command can replace the focused field.
    fn read_edit(&mut self) {
        if let Some(e) = &self.edit {
            if self.app.focus == Some(e.id) && !e.composing() {
                let value = e.value();
                if self.app.field(e.id) != value {
                    self.app.set_field(e.id, value);
                }
            }
        }
    }
    fn down(&mut self, pos: (f32, f32)) {
        self.read_edit();
        self.pointer.pos = pos;
        self.pointer.hint = None;
        self.pointer.keyboard = Action::None;
        if let Some(scroll) = self
            .scene
            .scrolls
            .iter()
            .rev()
            .find(|s| s.max > 0. && s.thumb.inset(-4., -1.).contains(pos))
        {
            self.drag = Some(Drag::Scroll(
                *scroll,
                pos.1,
                self.app.offset(scroll.zone).min(scroll.max),
            ));
        } else if let Some(hit) = self.scene.hit(pos) {
            if hit.action == Action::MaskDrag {
                self.drag = Some(Drag::Mask(hit.rect, pos));
            } else if hit.action == Action::ChatDrag {
                self.drag = self.scene.picture.map(|r| Drag::Picture(r, pos));
            }
            self.pointer.pressed = hit.action.clone();
        } else {
            self.app.focus = None;
            self.pointer.pressed = Action::None;
            self.pointer.menu = None;
        }
        unsafe {
            SetCapture(self.hwnd);
        }
        self.invalidate();
    }
    fn motion(&mut self, pos: (f32, f32)) {
        let old = self.pointer.pos;
        let hint = self.pointer.hint.take().is_some();
        self.pointer.pos = pos;
        self.mouse_since = Instant::now();
        if let Some(drag) = &self.drag {
            match *drag {
                Drag::Scroll(s, y, base) => {
                    let offset = base + (pos.1 - y) * s.max / (s.area.h - s.thumb.h).max(1.);
                    self.app.scroll_to(s.zone, offset.min(s.max));
                }
                Drag::Picture(r, start) => self.chat_drag(r, start, pos, false),
                Drag::Mask(r, start) => {
                    let local = |(x, y): (f32, f32)| ((x - r.x) / r.w, (y - r.y) / r.h);
                    self.app.mask_drag(local(start), local(pos))
                }
            }
            self.invalidate();
        } else if hint
            || self.scene.hit(old).map(|h| &h.action) != self.scene.hit(pos).map(|h| &h.action)
            || self.scene.area(old).map(|s| s.zone) != self.scene.area(pos).map(|s| s.zone)
        {
            self.invalidate();
        }
    }
    fn chat_drag(&mut self, r: Rect, start: (f32, f32), pos: (f32, f32), finished: bool) {
        if let Some(pic) = &mut self.app.editor.picture {
            let local = |(x, y): (f32, f32)| ((x - r.x) / r.w, (y - r.y) / r.h);
            pic.drag(local(start), local(pos), finished);
        }
    }
    fn up(&mut self, pos: (f32, f32)) {
        if let Some(Drag::Picture(r, start)) = self.drag {
            self.chat_drag(r, start, pos, true);
        }
        let pressed = std::mem::take(&mut self.pointer.pressed);
        self.drag = None;
        unsafe {
            ReleaseCapture();
        }
        if let Some(hit) = self.scene.hit(pos).filter(|h| h.action == pressed).cloned() {
            self.perform(hit.action, hit.rect)
        } else {
            self.invalidate()
        }
    }
    fn scroll(&mut self, pt: (f32, f32), by: f32) {
        if let Some(area) = self
            .scene
            .scrolls
            .iter()
            .rev()
            .find(|s| s.area.contains(pt) && s.max > 0.)
        {
            self.app.scroll_to(
                area.zone,
                (self.app.offset(area.zone).min(area.max) + by).clamp(0., area.max),
            );
            self.pointer.hint = None;
            self.invalidate();
        }
    }
    fn key(&mut self, key: u16) -> bool {
        let ctrl = unsafe { GetKeyState(VK_CONTROL as i32) } < 0;
        let shift = unsafe { GetKeyState(VK_SHIFT as i32) } < 0;
        if let Some(edit) = &self.edit {
            if edit.composing() {
                return false;
            }
            if ctrl && key == VK_A {
                unsafe {
                    SendMessageW(edit.hwnd, EM_SETSEL, 0, -1);
                }
                return true;
            }
            if key == VK_RETURN && edit.multi && !ctrl {
                return false;
            }
            if !matches!(key, VK_RETURN | VK_ESCAPE | VK_TAB) {
                return false;
            }
        }
        self.read_edit();
        let menu = self.pointer.menu.is_some();
        if ctrl && key == VK_U && !menu && self.app.panel().is_none() {
            self.perform(Action::Update(updates::Command::Show), Rect::default());
            return true;
        }
        if key == VK_RETURN && !menu {
            match self.app.focus {
                Some(Field::PageQuery) => {
                    if self.scene.find(&Action::FindPage).is_some() {
                        self.perform(Action::FindPage, Rect::default())
                    }
                    return true;
                }
                Some(
                    Field::Query
                    | Field::Search
                    | Field::Find
                    | Field::Associate
                    | Field::AiQuery
                    | Field::AiTool,
                ) => return true,
                Some(Field::Annotation | Field::Excerpt) if ctrl => {
                    if self.scene.find(&Action::Annotate).is_some() {
                        self.perform(Action::Annotate, Rect::default())
                    }
                    return true;
                }
                _ => {}
            }
        }
        if key == VK_ESCAPE {
            let action = if menu {
                Action::None
            } else if !self.app.error.is_empty() {
                Action::ClearError
            } else if self.app.panel().is_some() {
                Action::Dismiss
            } else if self.app.focus.is_some() {
                Action::None
            } else {
                return false;
            };
            self.perform(action, Rect::default());
            return true;
        }
        if key == VK_TAB || (menu && matches!(key, VK_UP | VK_DOWN)) {
            let items = &self.scene.hits;
            if items.is_empty() {
                return true;
            }
            let next = if key == VK_UP || shift {
                items.len() - 1
            } else {
                1
            };
            let current = self
                .app
                .focus
                .map(Action::Focus)
                .unwrap_or_else(|| self.pointer.keyboard.clone());
            let index = items
                .iter()
                .position(|h| h.action == current)
                .map_or(if shift { items.len() - 1 } else { 0 }, |i| {
                    (i + next) % items.len()
                });
            let hit = items[index].clone();
            self.app.focus = if let Action::Focus(id) = hit.action {
                Some(id)
            } else {
                None
            };
            self.pointer.keyboard = hit.action;
            self.pointer.hint = None;
            self.invalidate();
            return true;
        }
        if key == VK_RETURN || key == VK_SPACE {
            let hit = self
                .scene
                .find(&self.pointer.keyboard)
                .filter(|h| !matches!(h.action, Action::Focus(_)));
            let (action, anchor) = hit.map_or_else(
                || {
                    (
                        if key == VK_RETURN {
                            self.scene.default.clone()
                        } else {
                            Action::None
                        },
                        Rect::default(),
                    )
                },
                |h| (h.action.clone(), h.rect),
            );
            if action != Action::None {
                self.perform(action, anchor);
                return true;
            }
        }
        if !menu && self.app.panel().is_none() && self.app.error.is_empty() && ctrl {
            if key == VK_N && !self.app.locked() {
                self.perform(Action::Open(Panel::New), Rect::default());
                return true;
            }
            if key == VK_F {
                if let Some(h) = self.scene.hits.iter().find(|h| {
                    matches!(
                        h.action,
                        Action::Focus(Field::Search | Field::Find | Field::Query)
                    )
                }) {
                    self.perform(h.action.clone(), h.rect);
                    return true;
                }
            }
        }
        if !menu && matches!(key, VK_PRIOR | VK_NEXT | VK_UP | VK_DOWN | VK_HOME | VK_END) {
            let zone = self
                .scene
                .find(&self.pointer.keyboard)
                .and_then(|h| h.zone)
                .unwrap_or(Zone::Main);
            if let Some(s) = self
                .scene
                .scrolls
                .iter()
                .find(|s| s.max > 0. && s.zone == zone)
                .or_else(|| self.scene.scrolls.iter().rev().find(|s| s.max > 0.))
            {
                let amount = match key {
                    VK_END => s.max,
                    VK_HOME => -s.max,
                    VK_NEXT => s.area.h * 0.8,
                    VK_PRIOR => -s.area.h * 0.8,
                    VK_UP => -44.,
                    _ => 44.,
                };
                self.scroll((s.area.cx(), s.area.cy()), amount);
                return true;
            }
        }
        false
    }
}

unsafe extern "system" fn dispatch(hwnd: HWND, msg: u32, w: usize, l: isize) -> isize {
    let default = || DefWindowProcW(hwnd, msg, w, l);
    // Common dialogs synchronously pump messages. Never drop lock/sleep
    // notifications or resume a stale capture when returning from a picker.
    match msg {
        tray::EVENT => {
            let paused = WINDOW.with(|cell| {
                cell.try_borrow().ok().and_then(|guard| {
                    guard
                        .as_ref()
                        .filter(|win| win.app.running)
                        .map(|win| win.app.paused)
                })
            });
            if let Some(paused) = paused {
                tray::event(hwnd, l as u32, paused);
            }
            return 0;
        }
        WM_DISPLAYCHANGE => INTERRUPT.with(|i| i.set(2)),
        WM_WTSSESSION_CHANGE if matches!(w, 1 | 2 | 3 | 4 | 7) => {
            INTERRUPT.with(|i| i.set(i.get().max(1)))
        }
        WM_POWERBROADCAST if w == 4 => INTERRUPT.with(|i| i.set(i.get().max(1))),
        WM_ERASEBKGND => return 1,
        WM_CTLCOLOREDIT => {
            let (fg, bg) = EDIT_COLORS.with(Cell::get);
            let dc = w as HDC;
            SetTextColor(dc, fg);
            SetBkColor(dc, bg);
            SetDCBrushColor(dc, bg);
            return GetStockObject(DC_BRUSH) as isize;
        }
        WM_GETMINMAXINFO => {
            let min = &mut *(l as *mut MINMAXINFO);
            let work = work(hwnd);
            let scale = dpi(hwnd);
            let mut size = RECT {
                left: 0,
                top: 0,
                right: (960. * scale) as i32,
                bottom: (640. * scale) as i32,
            };
            AdjustWindowRectExForDpi(&mut size, WS_OVERLAPPEDWINDOW, 0, 0, (scale * 96.) as u32);
            min.ptMinTrackSize.x = (size.right - size.left).min(work.right - work.left);
            min.ptMinTrackSize.y = (size.bottom - size.top).min(work.bottom - work.top);
            return 0;
        }
        WM_DESTROY => {
            KillTimer(hwnd, 1);
            WTSUnRegisterSessionNotification(hwnd);
            PostQuitMessage(0);
            return 0;
        }
        _ => {}
    }
    // Default title-bar handling can synchronously dispatch WM_CLOSE.
    // Call it after releasing the mutable borrow of the window state.
    let handled = WINDOW.with(|cell| {
        let Ok(mut guard) = cell.try_borrow_mut() else {
            return if msg == WM_CLOSE { Some(0) } else { None };
        };
        let win = guard.as_mut()?;
        let interrupted = INTERRUPT.with(|i| i.replace(0));
        if interrupted > 0 {
            win.app.interrupt(interrupted == 2);
            win.invalidate();
        }
        match msg {
            _ if win.taskbar_created != 0 && msg == win.taskbar_created => {
                win.tray.reset();
                win.tray.sync(hwnd, &win.app);
                if win.app.running && !win.tray.available() {
                    tray::show(hwnd);
                }
            }
            WM_ENDSESSION if w != 0 => {
                win.app.stop();
                win.tray.remove(hwnd);
            }
            tray::COMMAND => {
                if !win.app.running {
                    return Some(0);
                }
                match w {
                    tray::OPEN => tray::show(hwnd),
                    tray::PAUSE if win.app.paused == (l != 0) => {
                        if win.app.paused {
                            tray::show(hwnd);
                            if let Err(e) = win.app.start() {
                                win.app.fail(e);
                            }
                        } else {
                            win.app.pause("");
                        }
                    }
                    tray::STOP | tray::QUIT => {
                        win.app.stop();
                        win.tray.remove(hwnd);
                        tray::show(hwnd);
                        if w == tray::QUIT {
                            PostMessageW(hwnd, WM_CLOSE, 0, 0);
                        }
                    }
                    _ => {}
                }
                win.invalidate();
            }
            WM_SIZE if w == SIZE_MINIMIZED as usize && win.app.running => {
                win.tray.sync(hwnd, &win.app);
                if !win.tray.available() {
                    win.app.event("capture.hidden", "");
                    win.app.pause(crate::lang::t("系统托盘不可用，录制已暂停。","System tray unavailable. Recording paused."));
                }
                win.invalidate()
            }
            WM_SIZE | REFRESH => win.invalidate(),
            WM_DPICHANGED => {
                let r = &*(l as *const RECT);
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOACTIVATE | SWP_NOZORDER,
                );
                win.canvas.forget_images();
                win.invalidate()
            }
            WM_THEMECHANGED | WM_SYSCOLORCHANGE | WM_SETTINGCHANGE => {
                win.app.gate.language.apply();
                win.mode = Mode::system();
                win.mode.apply(hwnd);
                win.invalidate()
            }
            WM_PAINT => {
                let mut ps: PAINTSTRUCT = std::mem::zeroed();
                let dc = BeginPaint(hwnd, &mut ps);
                win.paint(dc);
                EndPaint(hwnd, &ps);
            }
            WM_PRINTCLIENT => win.paint(w as HDC),
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => win.down(win.point(l)),
            WM_LBUTTONUP => win.up(win.point(l)),
            WM_RBUTTONUP => {
                let pos = win.point(l);
                if let Some(menu) = win.scene.hit(pos).and_then(|h| h.context) {
                    win.perform(Action::Menu(menu), rect(pos.0, pos.1, 1., 1.))
                }
            }
            WM_CAPTURECHANGED | WM_CANCELMODE => {
                win.drag = None;
                win.pointer.pressed = Action::None;
                win.invalidate();
            }
            WM_MOUSEMOVE => {
                let mut track = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut track);
                win.motion(win.point(l));
            }
            WM_MOUSELEAVE => {
                if win.drag.is_none() {
                    win.motion((-1., -1.))
                }
            }
            WM_MOUSEWHEEL => {
                let mut pt = POINT {
                    x: (l as i16) as i32,
                    y: ((l >> 16) as i16) as i32,
                };
                ScreenToClient(hwnd, &mut pt);
                win.scroll(
                    (pt.x as f32 / win.scale, pt.y as f32 / win.scale),
                    -((w >> 16) as i16) as f32 * 0.55,
                );
            }
            WM_SETCURSOR if l & 65535 == HTCLIENT as isize => {
                let icon = match win.scene.hit(win.pointer.pos).map(|h| &h.action) {
                    Some(Action::Focus(_)) => IDC_IBEAM,
                    Some(Action::MaskDrag | Action::ChatDrag) => IDC_CROSS,
                    Some(_) => IDC_HAND,
                    None => IDC_ARROW,
                };
                SetCursor(LoadCursorW(null_mut(), icon));
                return Some(1);
            }
            WM_TIMER => {
                win.read_edit();
                win.app.tick();
                win.tray.sync(hwnd, &win.app);
                if win.app.running
                    && !win.tray.available()
                    && (IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0)
                {
                    if !win.app.paused {
                        win.app.event("capture.hidden", "");
                        win.app.pause(crate::lang::t("系统托盘不可用，录制已暂停。","System tray unavailable. Recording paused."));
                    }
                    tray::show(hwnd);
                }
                win.app.poll_updates(
                    hwnd,
                    false,
                    false,
                    win.pointer.menu.is_some()
                        || win.drag.is_some()
                        || win.pointer.pressed != Action::None,
                );
                if win.pointer.hint.is_none()
                    && win.mouse_since.elapsed() > Duration::from_millis(900)
                    && win.pointer.pressed == Action::None
                {
                    if let Some(hit) = win.scene.hit(win.pointer.pos).filter(|h| {
                        !h.label.is_empty()
                            && (h.rect.w <= 64. || h.label.chars().count() as f32 * 10. > h.rect.w)
                    }) {
                        win.pointer.hint = Some(hit.label.clone());
                        win.app.changed();
                    }
                }
                if win.app.redraw {
                    win.invalidate()
                }
            }
            WM_COMMAND if w & 0xffff == EDIT_ID && (w >> 16) as u32 == EN_CHANGE => {
                if let Some(e) = &win.edit {
                    win.app.set_field(e.id, e.value());
                    win.invalidate();
                }
            }
            WM_ACTIVATE if (w & 65535) == 0 => {
                win.pointer.menu = None;
                win.pointer.hint = None;
                win.invalidate()
            }
            WM_ACTIVATE => {
                if w & 0xffff != 0 {
                    win.app.recheck_workspaces = true;
                }
                win.app.poll_updates(hwnd, true, false, true);
            }
            WM_POWERBROADCAST if w == 18 || w == 7 => {
                win.app.recheck_workspaces = true;
                win.app.poll_updates(hwnd, false, true, true);
                return Some(1);
            }
            WM_CLOSE => {
                if win.app.running {
                    win.tray.sync(hwnd, &win.app);
                    if win.tray.available() {
                        win.read_edit();
                        ShowWindow(hwnd, SW_HIDE);
                    } else {
                        win.app
                            .pause(crate::lang::t("无法显示系统托盘，录制已暂停。请先停止录制再关闭窗口。","Tray unavailable. Recording paused. Stop recording before closing this window."));
                        win.invalidate();
                    }
                    return Some(0);
                }
                if win.app.busy() {
                    win.app.fail(crate::lang::t("正在处理项目，请等当前操作完成后再关闭。","Wait for the current task to finish before closing."));
                    win.invalidate();
                    return Some(0);
                }
                win.read_edit();
                if win.app.panels.contains(&Panel::Statement)
                    && (win.app.editor.dirty || win.app.editor.picture.is_some())
                {
                    if win.app.panel() == Some(Panel::Statement) {
                        win.app.open_panel(Panel::Confirm(Confirm::DiscardNote));
                    } else if win.app.panel() != Some(Panel::Confirm(Confirm::DiscardNote)) {
                        win.app.fail(crate::lang::t("请先完成或取消当前说明的编辑。","Finish or cancel your note first."));
                    }
                    win.invalidate();
                    return Some(0);
                }
                win.app.stop();
                win.tray.remove(hwnd);
                win.edit = None;
                if win.app.gate.ready() {
                    let _ = fs::remove_file(appearance::draft());
                }
                DestroyWindow(hwnd);
            }
            _ => return None,
        }
        if matches!(
            msg,
            WM_LBUTTONUP
                | tray::COMMAND
                | WM_WTSSESSION_CHANGE
                | WM_POWERBROADCAST
                | WM_DISPLAYCHANGE
        ) {
            win.tray.sync(hwnd, &win.app);
        }
        Some(0)
    });
    handled.unwrap_or_else(default)
}
unsafe fn open() -> Result<(), String> {
    let class = wide(CLASS);
    let module = GetModuleHandleW(null());
    let icon = LoadIconW(module, 1usize as _);
    let wc = WNDCLASSW {
        style: CS_DBLCLKS | CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(dispatch),
        hInstance: module,
        hIcon: icon,
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        lpszClassName: class.as_ptr(),
        ..std::mem::zeroed()
    };
    if RegisterClassW(&wc) == 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    let hwnd = CreateWindowExW(
        0,
        class.as_ptr(),
        wide("essay recording").as_ptr(),
        WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        960,
        640,
        null_mut(),
        null_mut(),
        module,
        null(),
    );
    if hwnd.is_null() {
        return Err(std::io::Error::last_os_error().to_string());
    }
    let bounds = work(hwnd);
    let scale = dpi(hwnd);
    let (width, height) = (bounds.right - bounds.left, bounds.bottom - bounds.top);
    let mut client = RECT {
        left: 0,
        top: 0,
        right: (1220. * scale) as i32,
        bottom: (800. * scale) as i32,
    };
    AdjustWindowRectExForDpi(&mut client, WS_OVERLAPPEDWINDOW, 0, 0, (scale * 96.) as u32);
    let (w, h) = (
        (client.right - client.left).min(width),
        (client.bottom - client.top).min(height),
    );
    SetWindowPos(
        hwnd,
        null_mut(),
        bounds.left + (width - w) / 2,
        bounds.top + (height - h) / 2,
        w,
        h,
        SWP_NOZORDER | SWP_NOACTIVATE,
    );
    let mode = Mode::system();
    mode.apply(hwnd);
    let canvas = Canvas::new().map_err(|e| {
        translated_format!(
            "无法初始化 Direct2D。{e}",
            "Cannot initialize Direct2D. {e}"
        )
    })?;
    let mut app = App::default();
    app.init();

    let win = Window {
        hwnd,
        app,
        tray: Default::default(),
        taskbar_created: RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()),
        canvas,
        mode,
        scale,
        scene: Default::default(),
        pointer: Default::default(),
        edit: None,
        drag: None,
        mouse_since: Instant::now(),
    };
    WINDOW.with(|cell| {
        *cell.borrow_mut() = Some(win);
    });
    WTSRegisterSessionNotification(hwnd, 0);
    SetTimer(hwnd, 1, 160, None);
    ShowWindow(hwnd, SW_SHOW);
    UpdateWindow(hwnd);
    let mut msg: MSG = std::mem::zeroed();
    while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
        if msg.message == WM_KEYDOWN
            && WINDOW.with(|cell| {
                cell.borrow_mut()
                    .as_mut()
                    .is_some_and(|win| win.key(msg.wParam as u16))
            })
        {
            continue;
        }
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    WINDOW.with(|cell| {
        if let Some(mut win) = cell.borrow_mut().take() {
            if win.app.running {
                win.app.stop();
            }
            win.tray.remove(hwnd);
        }
    });
    Ok(())
}
pub fn run() -> Result<(), String> {
    unsafe {
        let mutex = CreateMutexW(null(), 0, wide("Local\\EssayRecording.Main").as_ptr());
        if !mutex.is_null() && GetLastError() == ERROR_ALREADY_EXISTS {
            let hwnd = FindWindowW(null(), wide("essay recording").as_ptr());
            if !hwnd.is_null() {
                tray::show(hwnd);
            }
            CloseHandle(mutex);
            return Ok(());
        }
        let init = CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
        if init < 0 {
            return Err(crate::lang::t(
                "无法初始化 Windows COM。",
                "Cannot initialize Windows COM.",
            )
            .into());
        }
        let result = open();
        CoUninitialize();
        if !mutex.is_null() {
            CloseHandle(mutex);
        }
        result
    }
}
