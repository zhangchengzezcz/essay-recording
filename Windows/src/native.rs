use super::*;

pub(super) type Str = *const c_char;
extern "C" {
    pub(super) fn draw_rounded_aa(
        dc: windows_sys::Win32::Graphics::Gdi::HDC,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        radius: i32,
        color: u32,
    );
    pub(super) fn draw_circle_aa(
        dc: windows_sys::Win32::Graphics::Gdi::HDC,
        x: i32,
        y: i32,
        diameter: i32,
        fill: u32,
        image_path: *const u16,
    ) -> bool;
    pub(super) fn attach_record_icon(button: HWND);
    pub(super) fn release_record_icon(button: HWND);
    pub(super) fn choose_file(owner: HWND, mode: i32, suggested: Str) -> Str;
    pub(super) fn read_document(
        owner: HWND,
        bytes: *const u8,
        size: usize,
        pdf: bool,
        mode: i32,
        page: u32,
    ) -> Str;
    pub(super) fn set_history_text(view: HWND, value: *const u16);
    pub(super) fn refresh_history_colors(view: HWND);
    pub(super) fn show_diff(view: HWND, value: Str);
    pub(super) fn report_page(out: Str, content: Str) -> bool;
    pub(super) fn monitor(i: i32, name: bool) -> Str;
    pub(super) fn snap(
        id: Str,
        region: *const i32,
        compare: bool,
        data: *mut *const u8,
        size: *mut usize,
    ) -> Str;
    pub(super) fn release_snap(data: *const u8, size: usize);
    pub(super) fn reset_samples();
    pub(super) fn window_option(index: i32, name: bool) -> Str;
    pub(super) fn telemetry(mode: i32, counts: *mut i64);
    pub(super) fn foreground() -> Str;
    pub(super) fn remember_layout(window: HWND);
    pub(super) fn constrain_layout(info: isize);
    pub(super) fn resize_layout(window: HWND);
    pub(super) fn set_hub_layout(window: HWND, hub: bool, recording: bool);
    pub(super) fn lock_scope(window: HWND, active: bool);
    pub(super) fn frame_index(item: isize) -> u32;
    pub(super) fn draw_thumbnail(item: isize, file: Str);
    pub(super) fn preview(item: isize, file: Str);
    pub(super) fn video(
        out: Str,
        paths: *const Str,
        titles: *const Str,
        n: i32,
        width: i32,
        seconds: f64,
        marks: bool,
    ) -> Str;
    pub(super) fn page(
        out: Str,
        png: bool,
        title: Str,
        summary: Str,
        paths: *const Str,
        labels: *const Str,
        n: i32,
        cols: i32,
        rows: i32,
    ) -> bool;
}
pub(super) fn cs(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap()
}
pub(super) fn path(s: &Path) -> CString {
    cs(&s.to_string_lossy())
}
pub(super) unsafe fn read(s: Str) -> String {
    if s.is_null() {
        String::new()
    } else {
        CStr::from_ptr(s).to_string_lossy().into_owned()
    }
}
