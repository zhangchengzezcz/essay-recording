use super::*;

#[derive(Copy, Clone)]
pub(super) struct Ui(pub(super) HWND);
impl Ui {
    pub(super) fn set(self, id: i32, s: &str) {
        unsafe {
            if matches!(id, ID_HISTORY_TEXT | 685) {
                set_history_text(GetDlgItem(self.0, id), wide(s).as_ptr());
            } else {
                SetDlgItemTextW(self.0, id, wide(s).as_ptr());
            }
        }
    }
    pub(super) fn text(self, id: i32) -> String {
        let mut b = vec![0; 65536];
        unsafe {
            let n = GetDlgItemTextW(self.0, id, b.as_mut_ptr(), 65536);
            String::from_utf16_lossy(&b[..n as usize]).trim().to_owned()
        }
    }
    pub(super) fn msg(self, id: i32, m: u32, v: usize) -> isize {
        unsafe { SendDlgItemMessageW(self.0, id, m, v, 0) }
    }
    pub(super) fn add(self, id: i32, s: &str) {
        unsafe {
            SendDlgItemMessageW(
                self.0,
                id,
                if matches!(
                    id,
                    ID_PROJECT_LIST | ID_FRAME_LIST | ID_ACTIVITY | ID_OVERVIEW | ID_LIBRARY
                ) {
                    LB_ADDSTRING
                } else {
                    CB_ADDSTRING
                },
                0,
                wide(s).as_ptr() as isize,
            );
        }
    }
    pub(super) fn index(self, id: i32) -> usize {
        self.msg(id, CB_GETCURSEL, 0).max(0) as usize
    }
    pub(super) fn frame(self) -> usize {
        self.msg(ID_FRAME_LIST, LB_GETCURSEL, 0) as usize
    }
    pub(super) fn check(self, id: i32) -> bool {
        self.msg(id, BM_GETCHECK, 0) == 1
    }
    pub(super) fn confirm(self, s: &str) -> bool {
        unsafe {
            MessageBoxW(
                self.0,
                wide(s).as_ptr(),
                wide("essay recording").as_ptr(),
                MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING,
            ) == IDYES
        }
    }
    pub(super) fn info(self, message: &str) {
        unsafe {
            MessageBoxW(
                self.0,
                wide(message).as_ptr(),
                wide("essay recording").as_ptr(),
                MB_ICONINFORMATION,
            );
        }
    }
    pub(super) fn error(self, s: &str) {
        unsafe {
            MessageBoxW(
                self.0,
                wide(s).as_ptr(),
                wide("essay recording").as_ptr(),
                MB_ICONERROR,
            );
        }
    }
    pub(super) fn redraw(self) {
        unsafe {
            InvalidateRect(GetDlgItem(self.0, ID_FRAME_PREVIEW), null(), 1);
        }
    }
}
