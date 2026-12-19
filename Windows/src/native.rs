use super::*;

pub(super) type Str = *const c_char;
extern "C" {
    pub(super) fn report_page(out: Str, content: Str) -> bool;
    pub(super) fn monitor(i: i32, name: bool) -> Str;
    pub(super) fn snap(
        id: Str,
        region: *const i32,
        compare: bool,
        data: *mut *const u8,
        size: *mut usize,
        dims: *mut u32,
    ) -> Str;
    pub(super) fn release_snap(data: *const u8, size: usize);
    pub(super) fn reset_samples();
    pub(super) fn window_option(index: i32, name: bool) -> Str;
    pub(super) fn telemetry(mode: i32, counts: *mut i64);
    pub(super) fn foreground() -> Str;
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
