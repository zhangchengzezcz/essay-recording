use super::*;
use essay_history::{Citation, Entry, Policy};
use windows_sys::Win32::Graphics::Gdi::InvalidateRect;

pub enum Action {
    Init,
    Command(i32, u32),
    Draw(i32, isize),
}

type Callback<'a> = RefCell<&'a mut dyn FnMut(Ui, Action) -> bool>;

unsafe extern "system" fn dispatch(h: HWND, m: u32, w: usize, l: isize) -> isize {
    if m == WM_DESTROY {
        appearance::release(h);
        return 0;
    }
    if m == WM_INITDIALOG {
        SetWindowLongPtrW(h, GWLP_USERDATA, l);
        appearance::initialize(h);
    }
    if matches!(m, WM_ERASEBKGND | WM_CTLCOLORSTATIC | WM_DRAWITEM) && !GetDlgItem(h, 601).is_null()
    {
        if m == WM_DRAWITEM && matches!(w as i32, IDOK | IDCANCEL | 605 | 606) {
            surface::button(l, false);
            return 1;
        }
        if !appearance::high_contrast() {
            if m == WM_ERASEBKGND {
                surface::profile_background(h, w as _);
                return 1;
            }
            if m == WM_CTLCOLORSTATIC {
                return surface::profile_label(w as _, l as _);
            }
        }
    }
    let state = GetWindowLongPtrW(h, GWLP_USERDATA) as *const Callback;
    if state.is_null() {
        return 0;
    }
    if m == WM_CLOSE || (m == WM_COMMAND && w & 0xffff == IDCANCEL as usize) {
        EndDialog(h, 0);
        return 1;
    }
    let Ok(mut callback) = (*state).try_borrow_mut() else {
        return 0;
    };
    let action = match m {
        WM_INITDIALOG => Action::Init,
        WM_COMMAND => Action::Command((w & 0xffff) as i32, (w >> 16) as u32),
        WM_DRAWITEM => Action::Draw(w as i32, l),
        _ => return 0,
    };
    let close = callback(Ui(h), action);
    if close {
        EndDialog(h, 1);
    }
    1
}

pub fn modal(owner: Ui, resource: i32, mut callback: impl FnMut(Ui, Action) -> bool) -> bool {
    let handler: Callback = RefCell::new(&mut callback);
    let result = unsafe {
        DialogBoxParamW(
            GetModuleHandleW(null()),
            resource as _,
            owner.0,
            Some(dispatch),
            &handler as *const _ as isize,
        )
    };
    if result < 0 {
        owner.error(&format!(
            "无法打开窗口 · {}",
            std::io::Error::last_os_error()
        ));
    }
    result == 1
}
pub fn title(u: Ui, s: &str) {
    unsafe {
        SetWindowTextW(u.0, wide(s).as_ptr());
    }
}
pub fn redraw(u: Ui, id: i32) {
    unsafe {
        InvalidateRect(GetDlgItem(u.0, id), null(), 1);
    }
}
pub fn enable(u: Ui, id: i32, yes: bool) {
    unsafe {
        windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow(
            GetDlgItem(u.0, id),
            yes as i32,
        );
    }
}
pub fn input(u: Ui, caption: &str, help: &str, initial: &str) -> Option<String> {
    let mut text = String::new();
    let saved = modal(u, ID_ENTRY_DIALOG, |d, action| {
        match action {
            Action::Init => {
                title(d, caption);
                d.set(611, help);
                d.set(612, initial);
            }
            Action::Command(IDOK, _) => {
                text = d.text(612);
                if text.is_empty() {
                    d.error("请输入内容。");
                } else {
                    return true;
                }
            }
            _ => {}
        }
        false
    });
    saved.then_some(text)
}
pub fn menu(u: Ui, id: i32, labels: &[&str]) -> usize {
    unsafe {
        let popup = CreatePopupMenu();
        if popup.is_null() {
            return 0;
        }
        for (i, s) in labels.iter().enumerate() {
            if !s.is_empty() {
                AppendMenuW(popup, MF_STRING, i + 1, wide(s).as_ptr());
            }
        }
        let mut rect: RECT = std::mem::zeroed();
        GetWindowRect(GetDlgItem(u.0, id), &mut rect);
        let result = TrackPopupMenu(
            popup,
            TPM_RETURNCMD | TPM_NONOTIFY,
            rect.left,
            rect.bottom,
            0,
            u.0,
            null(),
        );
        DestroyMenu(popup);
        result as usize
    }
}
pub fn choose(u: Ui, caption: &str, labels: &[String]) -> Option<usize> {
    if labels.is_empty() {
        u.error("暂无可选择的记录。");
        return None;
    }
    let mut index = 0;
    let ok = modal(u, ID_GALLERY_DIALOG, |d, a| {
        match a {
            Action::Init => {
                title(d, caption);
                for label in labels {
                    unsafe {
                        SendDlgItemMessageW(
                            d.0,
                            751,
                            LB_ADDSTRING,
                            0,
                            wide(label).as_ptr() as isize,
                        );
                    }
                }
                d.msg(751, LB_SETCURSEL, 0);
            }
            Action::Command(IDOK, _) | Action::Command(751, LBN_DBLCLK) => {
                index = d.msg(751, LB_GETCURSEL, 0) as usize;
                return index < labels.len();
            }
            _ => {}
        }
        false
    });
    ok.then_some(index)
}
pub fn policy(u: Ui, folder: &str, mut settings: Policy) -> Option<Policy> {
    let ok = modal(u, ID_POLICY_DIALOG, |d, a| {
        match a {
            Action::Init => {
                d.set(621, folder);
                d.add(622, "仅索引");
                d.add(622, "保存版本");
                d.msg(622, CB_SETCURSEL, usize::from(settings.mode == "versions"));
                d.set(623, &settings.exclude);
                d.set(624, &settings.quota.to_string());
            }
            Action::Command(IDOK, _) => {
                let Some(n) = d
                    .text(624)
                    .parse::<i64>()
                    .ok()
                    .filter(|n| (0..=1_048_576).contains(n))
                else {
                    d.error("请输入有效的容量上限。");
                    return false;
                };
                settings = Policy {
                    mode: if d.index(622) == 0 {
                        "index"
                    } else {
                        "versions"
                    }
                    .into(),
                    exclude: d.text(623),
                    quota: n,
                };
                return true;
            }
            _ => {}
        }
        false
    });
    ok.then_some(settings)
}
pub fn size(n: i64) -> String {
    if n < 1024 {
        format!("{n} B")
    } else if n < 1_048_576 {
        format!("{:.1} KiB", n as f64 / 1024.)
    } else {
        format!("{:.1} MiB", n as f64 / 1_048_576.)
    }
}

pub fn storage(u: Ui, dir: &Path, recording: bool) {
    let run =
        |action: &str, arg: &str| essay_history::run(dir, action, arg).map_err(|e| e.to_string());
    let update = |d: Ui| match run("storage", "") {
        Ok(s) => {
            let v = s.usage;
            d.set(641,&format!("截图   {}      版本库与索引   {}\r\n托管文件   {}      导出与其他   {}\r\n\r\n{} 个版本   ·   {} 个对象   ·   {} 个增量\r\n版本及资料原始大小   {}\r\n去重压缩后的对象   {}      缓存   {}",size(v.screenshots),size(v.database),size(v.managed),size(v.exports),v.versions,v.objects,v.deltas,size(v.logical),size(v.stored),size(v.cache)));
        }
        Err(e) => d.error(&e),
    };
    modal(u, ID_STORAGE_DIALOG, |d, a| {
        match a {
            Action::Init => {
                d.set(644, "10");
                enable(d, 645, !recording);
                update(d);
            }
            Action::Command(IDOK, _) => return true,
            Action::Command(code @ 642..=645, notification)
                if notification == BN_CLICKED && code != 644 =>
            {
                let result = (|| -> Result<String, String> {
                    let reply = match code {
                        642 => run("verify", "")?,
                        643 => run("clear-cache", "")?,
                        _ => {
                            let keep = d.text(644);
                            let result = run("estimate", &keep)?;
                            if result.usage.expiring == 0 {
                                return Ok("没有可清理的版本。".into());
                            }
                            if !d.confirm(&format!("移除 {} 个旧快照，预计回收 {} 对象数据？\n保留最近 {keep} 版、固定和关联版本及其依赖。此操作无法撤销。",result.usage.expiring,size(result.usage.reclaimable))){return Ok(String::new());}
                            run("prune", &format!("{keep}\n{}", result.token))?
                        }
                    };
                    Ok(reply.message)
                })();
                match result {
                    Ok(text) if !text.is_empty() => d.info(&text),
                    Err(e) => d.error(&e),
                    _ => {}
                }
                update(d);
            }
            _ => {}
        }
        false
    });
}
pub fn citation(u: Ui, mut info: Citation) -> Option<Citation> {
    let accepted = modal(u, ID_CITATION_DIALOG, |d, a| {
        match a {
            Action::Init => {
                for (i, value) in [
                    &info.title,
                    &info.author,
                    &info.date,
                    &info.publisher,
                    &info.location,
                    &info.url,
                ]
                .into_iter()
                .enumerate()
                {
                    d.set(661 + i as i32, value);
                }
            }
            Action::Command(IDOK, _) => {
                info = Citation {
                    title: d.text(661),
                    author: d.text(662),
                    date: d.text(663),
                    publisher: d.text(664),
                    location: d.text(665),
                    url: d.text(666),
                };
                return true;
            }
            _ => {}
        }
        false
    });
    accepted.then_some(info)
}
pub fn versions(u: Ui, dir: &Path, items: &[&Entry], selected: i64) {
    if items.is_empty() {
        u.error("此文件尚未保存快照。");
        return;
    }
    let mut pinned: Vec<bool> = items.iter().map(|e| e.pinned).collect();
    modal(u, ID_VERSION_DIALOG, |d, a| {
        match a {
            Action::Init => {
                d.add(682, "上一版");
                d.add(682, "显示全部正文");
                for (i, e) in items.iter().enumerate() {
                    let name = format!("第 {} 版 · {}", items.len() - i, e.time);
                    d.add(682, &name);
                    d.add(684, &name);
                }
                d.msg(682, CB_SETCURSEL, 0);
                d.msg(
                    684,
                    CB_SETCURSEL,
                    items.iter().position(|e| e.id == selected).unwrap_or(0),
                );
            }
            Action::Command(IDOK, _) => return true,
            Action::Command(682 | 684, 1) => {}
            Action::Command(id @ (686 | 687), _) => {
                let i = d.index(684);
                let Some(item) = items.get(i) else {
                    return false;
                };
                if id == 686 {
                    match essay_history::run(
                        dir,
                        if pinned[i] { "unpin" } else { "pin" },
                        &item.id.to_string(),
                    ) {
                        Ok(_) => pinned[i] = !pinned[i],
                        Err(e) => d.error(&e.to_string()),
                    }
                } else {
                    let name = Path::new(&item.name)
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy();
                    let dest = history::pick(d, 2, &format!("副本-{name}"));
                    if !dest.is_empty() {
                        match essay_history::run(dir, "restore", &format!("{}\n{dest}", item.id)) {
                            Ok(reply) => d.info(&reply.message),
                            Err(e) => d.error(&e.to_string()),
                        }
                    }
                }
            }
            _ => return false,
        }
        let i = d.index(684);
        let Some(item) = items.get(i) else {
            return false;
        };
        title(d, &item.name);
        d.set(
            686,
            if pinned[i] {
                "取消固定"
            } else {
                "固定版本"
            },
        );
        let base = match d.index(682) {
            0 => String::new(),
            1 => "\n0".into(),
            j => format!("\n{}", items[j - 2].id),
        };
        match essay_history::run(dir, "diff", &format!("{}{base}", item.id)) {
            Ok(s) => unsafe {
                show_diff(GetDlgItem(d.0, 685), cs(&s.preview).as_ptr());
            },
            Err(e) => d.set(685, &e.to_string()),
        }
        false
    });
}
pub fn project_name(u: Ui, prior: &str) -> Option<String> {
    let mut proposed = prior.to_owned();
    let accepted = modal(u, ID_NAME_DIALOG, |d, a| {
        match a {
            Action::Init => {
                if !prior.is_empty() {
                    title(d, "重命名项目");
                    d.set(IDOK, "保存");
                }
                d.msg(ID_PROJECT_TITLE, 0x00C5, 120);
                d.set(ID_PROJECT_TITLE, prior);
                unsafe {
                    SendDlgItemMessageW(d.0, ID_PROJECT_TITLE, 0x00B1, 0, -1);
                }
            }
            Action::Command(IDOK, _) => {
                proposed = d.text(ID_PROJECT_TITLE);
                if proposed.is_empty() {
                    d.error("请输入项目名称。");
                    return false;
                }
                return true;
            }
            _ => {}
        }
        false
    });
    accepted.then_some(proposed)
}
