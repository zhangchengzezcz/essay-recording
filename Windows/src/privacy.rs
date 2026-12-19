use super::*;
use dialogs::Action;
use windows_sys::Win32::System::Diagnostics::ToolHelp::*;

#[derive(Clone)]
pub(super) struct Privacy {
    pub preset: usize,
    pub rect: [i32; 4],
    pub exclude: String,
    pub smart: bool,
    pub input: bool,
    pub apps: bool,
}
impl Default for Privacy {
    fn default() -> Self {
        Self {
            preset: 0,
            rect: [0, 0, 25, 20],
            exclude: String::new(),
            smart: false,
            input: false,
            apps: false,
        }
    }
}
impl Privacy {
    fn region(&self) -> Option<[i32; 4]> {
        match self.preset {
            1 => Some([0, 0, 100, 12]),
            2 => Some([75, 0, 25, 100]),
            3 => Some([0, 85, 100, 15]),
            4 => Some(self.rect),
            _ => None,
        }
    }
    fn excluded(&self) -> Result<bool, String> {
        Ok(!self.exclude.is_empty()
            && visible_apps()?
                .iter()
                .any(|s| s.eq_ignore_ascii_case(&self.exclude)))
    }
    pub fn snapshot(&self, target: &str, automatic: bool) -> Result<Vec<u8>, String> {
        if self.excluded()? {
            return Err("#excluded".into());
        }
        let region = self.region();
        let mut data = null();
        let mut len = 0usize;
        let error = unsafe {
            snap(
                cs(target).as_ptr(),
                region.as_ref().map_or(null(), |r| r.as_ptr()),
                automatic && self.smart,
                &mut data,
                &mut len,
            )
        };
        if !error.is_null() {
            return Err(unsafe { read(error) });
        }
        if data.is_null() || len == 0 {
            return Err("没有可用画面。".into());
        }
        let check = self.excluded();
        let bytes = if matches!(check, Ok(false)) {
            unsafe { std::slice::from_raw_parts(data, len).to_vec() }
        } else {
            Vec::new()
        };
        unsafe {
            release_snap(data, len);
        }
        if check? {
            return Err("#excluded".into());
        }
        Ok(bytes)
    }
}
unsafe extern "system" fn collect_visible(window: HWND, param: isize) -> i32 {
    if IsWindowVisible(window) != 0 && IsIconic(window) == 0 {
        let mut pid = 0;
        GetWindowThreadProcessId(window, &mut pid);
        if pid != 0 && pid != std::process::id() {
            (*(param as *mut std::collections::HashSet<u32>)).insert(pid);
        }
    }
    1
}
// Match executable names so a relaunched or multi-process application stays excluded.
// A failed enumeration must never silently disable an existing exclusion.
fn visible_apps() -> Result<Vec<String>, String> {
    use std::collections::{BTreeSet, HashSet};
    let mut pids = HashSet::<u32>::new();
    let mut names = BTreeSet::new();
    unsafe {
        if EnumWindows(Some(collect_visible), &mut pids as *mut _ as isize) == 0 {
            return Err("无法确认排除范围。".into());
        }
        let list = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if list == INVALID_HANDLE_VALUE {
            return Err("无法确认应用列表。".into());
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of_val(&entry) as u32;
        let mut ok = Process32FirstW(list, &mut entry);
        while ok != 0 {
            if pids.remove(&entry.th32ProcessID) {
                let n = entry
                    .szExeFile
                    .iter()
                    .position(|v| *v == 0)
                    .unwrap_or(entry.szExeFile.len());
                names.insert(String::from_utf16_lossy(&entry.szExeFile[..n]));
            }
            ok = Process32NextW(list, &mut entry);
        }
        CloseHandle(list);
    }
    if !pids.is_empty() {
        return Err("应用列表已变化，请重新确认范围。".into());
    }
    Ok(names.into_iter().collect())
}
fn configure_masks(d: Ui) {
    for id in 702..=705 {
        dialogs::enable(d, id, d.index(701) == 4);
    }
}
fn update_apps(d: Ui, previous: &str) -> Vec<String> {
    let mut names = visible_apps().unwrap_or_default();
    if !previous.is_empty() && !names.iter().any(|s| s == previous) {
        names.push(previous.to_owned());
    }
    names.insert(0, String::new());
    d.msg(706, CB_RESETCONTENT, 0);
    for name in &names {
        d.add(706, if name.is_empty() { "无" } else { name });
    }
    d.msg(
        706,
        CB_SETCURSEL,
        names.iter().position(|s| s == previous).unwrap_or(0),
    );
    names
}
impl App {
    pub(super) fn targets(&self, u: Ui) -> Result<Vec<String>, String> {
        let Some(selected) = self
            .displays
            .get(u.msg(ID_DISPLAY_LIST, CB_GETCURSEL, 0) as usize)
        else {
            return Err("请选择显示器或窗口。".into());
        };
        Ok(if selected == "*" {
            self.displays
                .iter()
                .take_while(|s| *s != "*")
                .cloned()
                .collect()
        } else {
            vec![selected.clone()]
        })
    }
    pub(super) fn edit_privacy(&mut self, u: Ui) {
        if self.running && !self.paused || self.files_only {
            return;
        }
        let mut options = self.privacy.clone();
        let mut names = vec![];
        let saved = dialogs::modal(u, ID_PRIVACY_DIALOG, |d, action| {
            match action {
                Action::Init => {
                    for title in ["无遮挡", "顶部 12%", "右侧 25%", "底部 15%", "自定义区域"]
                    {
                        d.add(701, title);
                    }
                    d.msg(701, CB_SETCURSEL, options.preset);
                    for (i, v) in options.rect.iter().enumerate() {
                        d.set(702 + i as i32, &v.to_string());
                    }
                    configure_masks(d);
                    names = update_apps(d, &options.exclude);
                    for (id, on) in [
                        (707, options.smart),
                        (708, options.input),
                        (709, options.apps),
                    ] {
                        d.msg(id, BM_SETCHECK, usize::from(on));
                    }
                }
                Action::Command(701, 1) => configure_masks(d),
                Action::Command(711, _) => {
                    let prior = names.get(d.index(706)).cloned().unwrap_or_default();
                    names = update_apps(d, &prior);
                    let target = self
                        .displays
                        .get(u.msg(ID_DISPLAY_LIST, CB_GETCURSEL, 0) as usize)
                        .cloned();
                    self.refresh_displays(u);
                    if let Some(i) = self
                        .displays
                        .iter()
                        .position(|s| Some(s) == target.as_ref())
                    {
                        u.msg(ID_DISPLAY_LIST, CB_SETCURSEL, i);
                    }
                    d.info("已更新应用列表和主窗口的录制目标。");
                }
                Action::Command(id @ (IDOK | 710), _) => {
                    options.preset = d.index(701);
                    if options.preset == 4 {
                        for (i, n) in options.rect.iter_mut().enumerate() {
                            let Some(v) = d
                                .text(702 + i as i32)
                                .parse::<i32>()
                                .ok()
                                .filter(|v| (0..=100).contains(v))
                            else {
                                d.error("请填写 0 至 100 的整数。");
                                return false;
                            };
                            *n = v;
                        }
                        let [x, y, w, h] = options.rect;
                        if w == 0 || h == 0 || x + w > 100 || y + h > 100 {
                            d.error("遮挡区域宽高必须大于零，且不能超出画面。");
                            return false;
                        }
                    }
                    options.exclude = names.get(d.index(706)).cloned().unwrap_or_default();
                    options.smart = d.check(707);
                    options.input = d.check(708);
                    options.apps = d.check(709);
                    if id == IDOK {
                        return true;
                    }
                    let targets = match self.targets(u) {
                        Ok(t) => t,
                        Err(e) => {
                            d.error(&e);
                            return false;
                        }
                    };
                    for target in targets {
                        match options.snapshot(&target, false) {
                            Ok(bytes) => unsafe {
                                read_document(d.0, bytes.as_ptr(), bytes.len(), false, 1, 1);
                            },
                            Err(e) if e == "#excluded" => {
                                d.info("排除的应用仍有可见窗口。本次没有截图。");
                                break;
                            }
                            Err(e) => {
                                d.error(&e);
                                break;
                            }
                        }
                    }
                }
                _ => {}
            }
            false
        });
        if saved {
            self.cancel_capture();
            self.privacy = options;
            u.set(ID_EXPORT_STATUS, "录制选项已应用，预览画面不会保存。");
        }
    }
}
