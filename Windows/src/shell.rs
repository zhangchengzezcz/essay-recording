//! Standard Windows pickers are the only source of external file grants.
use crate::{wide, Path, PathBuf, HWND};
use std::{fs, os::windows::fs::MetadataExt};
use windows::{
    core::{w, Result as WinResult, PCWSTR},
    Win32::{
        Foundation::HWND as Handle,
        System::Com::*,
        UI::Shell::{Common::COMDLG_FILTERSPEC, *},
    },
};
#[derive(Clone, Copy)]
pub enum PickFile<'a> {
    Zip,
    Folder,
    Files,
    Photo(bool),
    Chat,
    Markdown,
    Save(&'a str),
}
fn path(item: &IShellItem) -> WinResult<String> {
    unsafe {
        let name = item.GetDisplayName(SIGDN_FILESYSPATH)?;
        let value = name.to_string();
        CoTaskMemFree(Some(name.0.cast()));
        Ok(value?)
    }
}
fn show(owner: HWND, mode: PickFile) -> WinResult<Vec<String>> {
    unsafe {
        let mut paths = vec![];
        if let PickFile::Save(name) = mode {
            let dlg: IFileSaveDialog =
                CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?;
            dlg.SetOptions(
                dlg.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR | FOS_DONTADDTORECENT,
            )?;
            dlg.SetFileName(PCWSTR(wide(name).as_ptr()))?;
            if let Some((_, ext)) = name.rsplit_once('.') {
                dlg.SetDefaultExtension(PCWSTR(wide(ext).as_ptr()))?;
            }
            dlg.Show(Some(Handle(owner)))?;
            paths.push(path(&dlg.GetResult()?)?);
        } else {
            let dlg: IFileOpenDialog =
                CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            let mut options =
                dlg.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR | FOS_DONTADDTORECENT;
            match mode {
                PickFile::Folder => options |= FOS_PICKFOLDERS,
                PickFile::Files => options |= FOS_ALLOWMULTISELECT,
                PickFile::Zip => dlg.SetFileTypes(&[COMDLG_FILTERSPEC {
                    pszName: if crate::lang::english() {
                        w!("Project archive")
                    } else {
                        w!("项目归档")
                    },
                    pszSpec: w!("*.zip"),
                }])?,
                PickFile::Chat => {
                    options |= FOS_ALLOWMULTISELECT;
                    dlg.SetFileTypes(&[COMDLG_FILTERSPEC {
                        pszName: if crate::lang::english() {
                            w!("Chat Screenshots")
                        } else {
                            w!("聊天截图")
                        },
                        pszSpec: w!("*.png;*.jpg;*.jpeg"),
                    }])?;
                }
                PickFile::Markdown => dlg.SetFileTypes(&[COMDLG_FILTERSPEC {
                    pszName: w!("Markdown"),
                    pszSpec: w!("*.md;*.markdown;*.txt"),
                }])?,
                PickFile::Photo(library) => {
                    dlg.SetFileTypes(&[COMDLG_FILTERSPEC {
                        pszName: if crate::lang::english() {
                            w!("Pictures")
                        } else {
                            w!("图片")
                        },
                        pszSpec: w!("*.jpg;*.jpeg;*.png;*.bmp;*.tif;*.tiff"),
                    }])?;
                    if library {
                        if let Ok(folder) = SHGetKnownFolderItem::<IShellItem>(
                            &FOLDERID_PicturesLibrary,
                            KF_FLAG_DEFAULT,
                            None,
                        ) {
                            let _ = dlg.SetFolder(&folder);
                        }
                    }
                }
                _ => {}
            }
            dlg.SetOptions(options)?;
            dlg.Show(Some(Handle(owner)))?;
            let items = dlg.GetResults()?;
            for i in 0..items.GetCount()? {
                paths.push(path(&items.GetItemAt(i)?)?)
            }
        }
        Ok(paths)
    }
}
pub fn pick(hwnd: HWND, mode: PickFile) -> Result<Vec<String>, String> {
    match show(hwnd, mode) {
        Ok(items) => Ok(items),
        Err(e) if e.code().0 as u32 == 0x800704c7 => Ok(Vec::new()),
        Err(e) => Err(translated_format!(
            "无法打开文件选择器。{e}",
            "Cannot open file picker. {e}"
        )),
    }
}
pub fn one(hwnd: HWND, mode: PickFile) -> Result<Option<String>, String> {
    Ok(pick(hwnd, mode)?.into_iter().next())
}

pub fn expand(paths: Vec<String>, managed: bool) -> Result<Vec<PathBuf>, String> {
    let mut files = vec![];
    let mut pending: Vec<_> = paths.into_iter().map(PathBuf::from).collect();
    let mut visited = 0;
    while let Some(item) = pending.pop() {
        visited += 1;
        if visited > 20000 || pending.len() > 20000 {
            return Err(crate::lang::t(
                "所选目录过大，请选择更具体的文件夹。",
                "Choose a smaller folder.",
            )
            .into());
        }
        let Some(meta) = fs::symlink_metadata(&item).ok() else {
            continue;
        };
        // Exclude hidden, system, reparse points and offline cloud placeholders.
        if meta.file_attributes() & (0x2 | 0x4 | 0x400 | 0x1000 | 0x40000 | 0x400000) != 0
            || item
                .file_name()
                .is_none_or(|n| n.to_string_lossy().starts_with(['.', '~']))
        {
            continue;
        }
        if meta.is_dir() {
            for e in fs::read_dir(item)
                .map_err(|e| e.to_string())?
                .flatten()
                .take(20001)
            {
                pending.push(e.path())
            }
        } else if meta.is_file() {
            let ext = item
                .extension()
                .unwrap_or_default()
                .to_string_lossy()
                .to_ascii_lowercase();
            if matches!(
                ext.as_str(),
                "txt"
                    | "md"
                    | "markdown"
                    | "docx"
                    | "pdf"
                    | "jpg"
                    | "jpeg"
                    | "png"
                    | "heic"
                    | "webp"
                    | "tiff"
                    | "rtf"
            ) || (!managed && ext == "bmp")
                || (managed
                    && matches!(
                        ext.as_str(),
                        "pages" | "doc" | "pptx" | "xlsx" | "odt" | "wps" | "csv" | "tex"
                    ))
            {
                files.push(item);
                if files.len() > 200 {
                    return Err(crate::lang::t(
                        "一次最多添加 200 个文件，请分批选择。",
                        "Add up to 200 files at a time.",
                    )
                    .into());
                }
            }
        }
    }
    if files.is_empty() {
        return Err(crate::lang::t(
            "所选位置没有可添加的本地文档或图片。",
            "No supported local documents or pictures found.",
        )
        .into());
    }
    files.sort();
    files.dedup();
    Ok(files)
}
pub fn folder(path: &Path, select: bool) -> Result<(), String> {
    if !path.is_absolute() || !path.exists() {
        return Err(crate::lang::t("文件或文件夹不可用。", "File or folder unavailable.").into());
    }
    let s = path.to_string_lossy();
    let s = s.strip_prefix(r"\\?\").unwrap_or(&s);
    let mut cmd = std::process::Command::new("explorer.exe");
    if select {
        cmd.arg("/select,");
    }
    cmd.arg(s).spawn().map_err(|e| e.to_string())?;
    Ok(())
}
pub fn open(hwnd: HWND, link: &str) -> Result<(), String> {
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let res = unsafe {
        ShellExecuteW(
            hwnd,
            wide("open").as_ptr(),
            wide(link).as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if res as isize <= 32 {
        Err(crate::lang::t(
            "无法打开，请检查系统默认应用。",
            "Check the default application and try again.",
        )
        .into())
    } else {
        Ok(())
    }
}
pub fn clipboard(hwnd: HWND, text: &str) -> Result<(), String> {
    use windows_sys::Win32::{
        Foundation::GlobalFree,
        System::{DataExchange::*, Memory::*},
    };
    let data = wide(text);
    unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, data.len() * 2);
        if !memory.is_null() {
            let ptr = GlobalLock(memory);
            if !ptr.is_null() {
                std::ptr::copy_nonoverlapping(data.as_ptr(), ptr.cast(), data.len());
                GlobalUnlock(memory);
                if OpenClipboard(hwnd) != 0 {
                    let ok = EmptyClipboard() != 0 && !SetClipboardData(13, memory).is_null();
                    CloseClipboard();
                    if ok {
                        return Ok(());
                    }
                }
            }
            GlobalFree(memory);
        }
    }
    Err(crate::lang::t("无法更新剪贴板。", "Could not update clipboard.").into())
}
