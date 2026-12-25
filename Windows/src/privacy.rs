use super::*;
use windows_sys::Win32::System::Diagnostics::ToolHelp::*;

#[derive(Clone, Debug)]
pub(super) struct Privacy {
    pub preset: usize,
    pub rect: [i32; 4],
    pub exclude: String,
    pub smart: bool,
}
impl Default for Privacy {
    fn default() -> Self {
        Self {
            preset: 0,
            rect: [0, 0, 25, 20],
            exclude: String::new(),
            smart: false,
        }
    }
}
pub(super) struct Snapshot {
    pub data: Vec<u8>,
    pub size: [u32; 2],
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
    fn exclusion(&self, target: &str) -> Result<(), String> {
        let area = Area::resolve(target).ok_or(crate::lang::t(
            "无法确认录制范围",
            "Capture scope unavailable",
        ))?;
        for app in visible_in(Some(area))? {
            if protected(&app) {
                return Err("#protected".into());
            }
            if app.eq_ignore_ascii_case(&self.exclude) {
                return Err("#excluded".into());
            }
        }
        Ok(())
    }
    pub fn snapshot(&self, target: &str, automatic: bool) -> Result<Snapshot, String> {
        self.exclusion(target)?;
        let region = self.region();
        let mut data = null();
        let mut len = 0usize;
        let mut size = [0u32; 2];
        let error = unsafe {
            snap(
                cs(target).as_ptr(),
                region.as_ref().map_or(null(), |r| r.as_ptr()),
                automatic && self.smart,
                &mut data,
                &mut len,
                size.as_mut_ptr(),
            )
        };
        if !error.is_null() {
            return Err(unsafe { read(error) });
        }
        if data.is_null() || len == 0 {
            return Err(crate::lang::t("没有可用画面。", "No capture target available.").into());
        }
        let check = self.exclusion(target);
        let bytes = if check.is_ok() {
            unsafe { std::slice::from_raw_parts(data, len).to_vec() }
        } else {
            Vec::new()
        };
        unsafe {
            release_snap(data, len);
        }
        check?;
        Ok(Snapshot { data: bytes, size })
    }
}
pub fn protected(exe: &str) -> bool {
    // Browsers are recorded like other apps; keep password managers and system
    // credential prompts out of screenshots and window picks.
    matches!(
        exe.to_ascii_lowercase().as_str(),
        "1password.exe"
            | "bitwarden.exe"
            | "keepass.exe"
            | "keepassxc.exe"
            | "credentialuibroker.exe"
            | "logonui.exe"
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn browsers_are_recorded_password_managers_protected() {
        for browser in [
            "chrome.exe", "msedge.exe", "firefox.exe", "brave.exe", "opera.exe", "vivaldi.exe",
            "arc.exe", "chromium.exe", "duckduckgo.exe", "zen.exe",
        ] {
            assert!(!super::protected(browser), "browser must be recorded: {browser}");
        }
        for secret in [
            "1password.exe", "bitwarden.exe", "KeePass.exe", "keepassxc.exe",
            "CredentialUIBroker.exe", "LogonUI.exe",
        ] {
            assert!(super::protected(secret), "credential app must stay protected: {secret}");
        }
    }
}

#[derive(Clone, Copy)]
pub enum Area {
    Window(usize, u32),
    Screen(RECT),
}
impl Area {
    fn resolve(s: &str) -> Option<Self> {
        if let Some(pair) = s.strip_prefix("window:") {
            let (id, pid) = pair.split_once(':')?;
            return Some(Self::Window(id.parse().ok()?, pid.parse().ok()?));
        }
        let mut rect = RECT {
            left: 0,
            right: 0,
            top: 0,
            bottom: 0,
        };
        unsafe { display_bounds(cs(s).as_ptr(), &mut rect) }.then_some(Self::Screen(rect))
    }
    fn matches(&self, window: HWND, pid: u32) -> bool {
        match self {
            Self::Window(w, p) => window as usize == *w && pid == *p,
            Self::Screen(r) => {
                let mut visible = RECT {
                    left: 0,
                    right: 0,
                    top: 0,
                    bottom: 0,
                };
                unsafe {
                    GetWindowRect(window, &mut visible) != 0
                        && visible.left < r.right
                        && visible.right > r.left
                        && visible.top < r.bottom
                        && visible.bottom > r.top
                }
            }
        }
    }
}
struct Visible {
    area: Option<Area>,
    pids: std::collections::HashSet<u32>,
}
unsafe extern "system" fn collect_visible(window: HWND, param: isize) -> i32 {
    let visible = &mut *(param as *mut Visible);
    if IsWindowVisible(window) != 0 && IsIconic(window) == 0 {
        let mut pid = 0;
        GetWindowThreadProcessId(window, &mut pid);
        if pid != 0
            && pid != std::process::id()
            && visible.area.is_none_or(|a| a.matches(window, pid))
        {
            visible.pids.insert(pid);
        }
    }
    1
}

pub fn visible_apps() -> Result<Vec<String>, String> {
    visible_in(None)
}
fn visible_in(area: Option<Area>) -> Result<Vec<String>, String> {
    let mut visible = Visible {
        area,
        pids: Default::default(),
    };
    let mut names = std::collections::BTreeSet::new();
    unsafe {
        if EnumWindows(Some(collect_visible), &mut visible as *mut _ as isize) == 0 {
            return Err(
                crate::lang::t("无法确认排除范围。", "Unable to confirm exclusions.").into(),
            );
        }

        let list = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if list == INVALID_HANDLE_VALUE {
            return Err(crate::lang::t(
                "无法确认应用列表。",
                "Unable to confirm the application list.",
            )
            .into());
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of_val(&entry) as u32;
        let mut ok = Process32FirstW(list, &mut entry);
        while ok != 0 {
            if visible.pids.remove(&entry.th32ProcessID) {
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
    if !visible.pids.is_empty() {
        return Err(crate::lang::t(
            "应用列表已变化，请重新确认范围。",
            "The application list changed. Review the capture scope again.",
        )
        .into());
    }
    Ok(names.into_iter().collect())
}

#[derive(Default, Clone)]
pub struct Targets {
    pub screens: Vec<(String, String)>,
    pub windows: Vec<(String, String)>,
    pub screen: String,
    pub window: String,
    pub scope: usize,
}
impl Targets {
    pub fn refresh(&mut self, initial: bool) {
        self.screens.clear();
        self.windows.clear();
        unsafe {
            for i in 0..32 {
                let id = read(monitor(i, false));
                if id.is_empty() {
                    break;
                }
                let name = read(monitor(i, true));
                self.screens.push((
                    id,
                    if name.is_empty() {
                        translated_format!("显示器 {}", "Display {}", i + 1)
                    } else {
                        name
                    },
                ));
            }
            if initial {
                self.screen = self
                    .screens
                    .first()
                    .map(|p| p.0.clone())
                    .unwrap_or_default()
            }
            for i in 0..256 {
                let id = read(window_option(i, false));
                if id.is_empty() {
                    break;
                }
                let name = read(window_option(i, true));
                if !protected(name.split(" · ").next().unwrap_or("")) {
                    self.windows.push((id, name));
                }
            }
        }
    }
    pub fn contains(&self, window: HWND, pid: u32) -> bool {
        self.selected().is_ok_and(|items| {
            items
                .iter()
                .any(|id| Area::resolve(id).is_some_and(|area| area.matches(window, pid)))
        })
    }
    pub fn selected(&self) -> Result<Vec<String>, String> {
        let list = match self.scope {
            1 => self.screens.iter().map(|p| p.0.clone()).collect(),
            2 => self
                .windows
                .iter()
                .filter(|p| p.0 == self.window)
                .map(|p| p.0.clone())
                .collect(),
            _ => self
                .screens
                .iter()
                .filter(|p| p.0 == self.screen)
                .map(|p| p.0.clone())
                .collect(),
        };
        if Vec::<String>::is_empty(&list) {
            Err(crate::lang::t(
                "录制目标不可用，请重新选择。",
                "Target unavailable. Select it again.",
            )
            .into())
        } else {
            Ok(list)
        }
    }
    pub fn label(&self) -> &str {
        match self.scope {
            1 => crate::lang::t("所有屏幕", "All displays"),
            2 => self
                .windows
                .iter()
                .find(|p| p.0 == self.window)
                .map_or(crate::lang::t("选择窗口", "Choose Window"), |p| &p.1),
            _ => self
                .screens
                .iter()
                .find(|p| p.0 == self.screen)
                .map_or(crate::lang::t("选择显示器", "Choose Display"), |p| {
                    &p.1
                }),
        }
    }
}
impl App {
    pub fn targets(&self) -> Result<Vec<String>, String> {
        self.targets.selected()
    }
    pub fn refresh_targets(&mut self) {
        self.form.target.refresh(false);
        self.form.apps = visible_apps().unwrap_or_default();
        let value = &self.form.options.exclude;
        if !value.is_empty() && !self.form.apps.contains(value) {
            self.form.apps.push(value.clone());
        }
        self.form.apps.insert(0, String::new());
    }
    pub fn check_mask(&mut self) -> Result<(), String> {
        if self.form.options.preset != 4 {
            return Ok(());
        }
        let mut rect = [0; 4];
        for (i, item) in rect.iter_mut().enumerate() {
            *item = self
                .field(Field::Mask(i))
                .parse::<i32>()
                .ok()
                .filter(|n| (0..=100).contains(n))
                .ok_or(crate::lang::t(
                    "请填写 0 至 100 的整数。",
                    "Enter an integer from 0 to 100.",
                ))?;
        }
        let [x, y, w, h] = rect;
        if w == 0 || h == 0 || x + w > 100 || y + h > 100 {
            return Err(crate::lang::t(
                "遮挡区域不能超出画面，宽度和高度必须大于零。",
                "Keep the mask inside the image with positive width and height.",
            )
            .into());
        }
        self.form.options.rect = rect;
        Ok(())
    }
    pub fn mask_drag(&mut self, start: (f32, f32), end: (f32, f32)) {
        let value = |x: f32| (x.clamp(0., 1.) * 100.).round() as i32;
        let (x, y, x2, y2) = (value(start.0), value(start.1), value(end.0), value(end.1));
        if x == x2 || y == y2 {
            return;
        }
        let data = [x.min(x2), y.min(y2), (x - x2).abs(), (y - y2).abs()];
        for (i, v) in data.into_iter().enumerate() {
            self.set(Field::Mask(i), v.to_string());
        }
        self.form.options.rect = data;
        self.changed();
    }
}
