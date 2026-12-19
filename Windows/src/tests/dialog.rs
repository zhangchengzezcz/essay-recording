use super::*;
thread_local! {static PROPOSED: RefCell<String> = const { RefCell::new(String::new()) };}
unsafe extern "system" fn fill_title(parent: HWND, _: u32, id: usize, _: u32) {
    let prompt = GetLastActivePopup(parent);
    if prompt == parent || GetDlgItem(prompt, ID_PROJECT_TITLE).is_null() {
        return;
    }
    KillTimer(parent, id);
    PROPOSED.with(|title| Ui(prompt).set(ID_PROJECT_TITLE, &title.borrow()));
    PostMessageW(prompt, WM_COMMAND, IDOK as usize, 0);
}
unsafe fn name_command(h: HWND, id: i32, title: &str) {
    PROPOSED.with(|v| *v.borrow_mut() = title.into());
    SetTimer(h, 42, 50, Some(fill_title));
    SendMessageW(h, WM_COMMAND, id as usize, 0);
    KillTimer(h, 42);
}
#[test]
fn dialog_project_flow() {
    unsafe {
        initialize_text_controls();
        CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
        let h = CreateDialogParamW(
            GetModuleHandleW(null()),
            ID_MAIN_DIALOG as _,
            null_mut(),
            Some(dialog),
            0,
        );
        assert!(!h.is_null());
        let u = Ui(h);
        use windows_sys::Win32::UI::Controls::{BCM_GETIMAGELIST, BUTTON_IMAGELIST};
        let mut images: BUTTON_IMAGELIST = std::mem::zeroed();
        assert_ne!(
            SendDlgItemMessageW(
                h,
                ID_START_RECORDING,
                BCM_GETIMAGELIST,
                0,
                &mut images as *mut _ as isize
            ),
            0
        );
        assert_ne!(images.himl as usize, 0);
        assert_eq!(
            u.index(ID_CAPTURE_INTERVAL),
            STATE.with(|a| a.borrow().projects.first().map_or(1, |p| p.interval))
        );
        let title = format!("Test {}", stamp());
        name_command(h, ID_CREATE_PROJECT, &title);
        let dir = STATE.with(|a| {
            let a = a.borrow();
            assert_eq!(a.projects[0].title, title);
            a.projects[0].dir()
        });
        name_command(h, ID_RENAME_PROJECT, "论文测试");
        let saved: Project =
            serde_json::from_slice(&fs::read(dir.join("project.json")).unwrap()).unwrap();
        assert_eq!(saved.title, "论文测试");
        u.msg(ID_CAPTURE_INTERVAL, CB_SETCURSEL, 4);
        SendMessageW(h, WM_COMMAND, ID_CAPTURE_INTERVAL as usize | (1 << 16), 0);
        u.set(ID_CUSTOM, "83");
        SendMessageW(
            h,
            WM_COMMAND,
            ID_CUSTOM as usize | ((EN_KILLFOCUS as usize) << 16),
            0,
        );
        SendMessageW(h, WM_COMMAND, ID_ARCHIVE as usize, 0);
        SendMessageW(h, WM_COMMAND, ID_TIMELINE as usize, 0);
        assert_eq!(u.msg(ID_ACTIVITY, LB_GETCOUNT, 0), 1);
        let p: Project =
            serde_json::from_slice(&fs::read(dir.join("project.json")).unwrap()).unwrap();
        assert!(p.archived);
        assert_eq!(p.interval_seconds(), 83);
        let archive = dir.join("session.zip");
        STATE.with(|a| {
            a.borrow_mut()
                .submit(u, "archive", archive.to_string_lossy().into_owned())
        });
        u.msg(ID_CAPTURE_INTERVAL, CB_SETCURSEL, 1);
        SendMessageW(h, WM_COMMAND, ID_CAPTURE_INTERVAL as usize | (1 << 16), 0);
        assert_eq!(u.index(ID_CAPTURE_INTERVAL), 4);
        assert_eq!(u.text(ID_CUSTOM), "83");
        flush_history(u);
        assert!(archive.is_file());
        SendMessageW(h, WM_COMMAND, ID_WORKSPACE as usize, 0);
        show_diff(
            GetDlgItem(h, ID_HISTORY_TEXT),
            cs("- draft\n+ revision").as_ptr(),
        );
        let view = GetDlgItem(h, ID_HISTORY_TEXT);
        let original = u.text(ID_HISTORY_TEXT);
        assert!(original.contains("revision"));
        SendMessageW(view, 0x00B1, 2, 7); // EM_SETSEL
        for mode in [theme::Mode::Dark, theme::Mode::Light] {
            theme::apply(h, mode);
            assert_eq!(theme::palette().mode, mode);
            assert_eq!(u.text(ID_HISTORY_TEXT), original);
            assert_eq!(SendMessageW(view, 0x00B0, 0, 0), 2 | (7 << 16)); // EM_GETSEL
        }
        SendMessageW(h, WM_SETTINGCHANGE, 0, 0);
        let actual = theme::palette().mode;
        theme::apply(
            h,
            if actual == theme::Mode::Light {
                theme::Mode::Dark
            } else {
                theme::Mode::Light
            },
        );
        SendMessageW(h, WM_THEMECHANGED, 0, 0);
        assert_eq!(theme::palette().mode, actual);
        assert_eq!(u.text(ID_HISTORY_TEXT), original);
        DestroyWindow(h);
        CoUninitialize();
        fs::remove_dir_all(dir).unwrap();
    }
}

unsafe fn flush_history(u: Ui) {
    let start = Instant::now();
    while STATE.with(|a| a.borrow().history.job.is_some()) {
        assert!(
            start.elapsed() < Duration::from_secs(15),
            "history task stalled"
        );
        std::thread::sleep(Duration::from_millis(20));
        SendMessageW(u.0, WM_TIMER, 1, 0);
    }
}
#[test]
fn file_sessions_and_reference_navigation() {
    unsafe {
        initialize_text_controls();
        CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
        let h = CreateDialogParamW(
            GetModuleHandleW(null()),
            ID_MAIN_DIALOG as _,
            null_mut(),
            Some(dialog),
            0,
        );
        assert!(!h.is_null());
        let u = Ui(h);
        let click = |id: i32| SendMessageW(h, WM_COMMAND, id as usize, 0);
        name_command(h, ID_CREATE_PROJECT, "城市与河流");
        let dir = STATE.with(|a| a.borrow().projects[0].dir());
        let sample = std::env::temp_dir().join(format!("research-{}", stamp()));
        fs::create_dir(&sample).unwrap();
        let doc = sample.join("初稿.md");
        fs::write(&doc, "初稿").unwrap();
        essay_history::run(&dir, "bind", sample.to_str().unwrap()).unwrap();
        STATE.with(|a| a.borrow_mut().load_history(u));
        flush_history(u);
        click(ID_WORKSPACE);
        assert_eq!(u.msg(ID_LIBRARY, LB_GETCOUNT, 0), 1);
        assert_eq!(u.msg(ID_VERSIONS, CB_GETCOUNT, 0), 1);
        click(ID_FILE_RECORD);
        flush_history(u);
        assert!(STATE.with(|a| a.borrow().files_only));
        click(ID_HUB);
        assert_eq!(u.msg(ID_OVERVIEW, LB_GETCOUNT, 0), 1);
        u.msg(ID_OVERVIEW, LB_SETCURSEL, 0);
        SendMessageW(
            h,
            WM_COMMAND,
            ID_OVERVIEW as usize | ((LBN_DBLCLK as usize) << 16),
            0,
        );
        assert!(STATE.with(|a| {
            let a = a.borrow();
            a.running && a.files_only && a.view == ID_CAPTURE
        }));
        click(ID_WORKSPACE);
        fs::write(&doc, "初稿修改，第二版").unwrap();
        click(ID_REFRESH);
        flush_history(u);
        assert_eq!(u.msg(ID_VERSIONS, CB_GETCOUNT, 0), 2);
        click(ID_PAUSE_RECORDING);
        assert!(STATE.with(|a| a.borrow().paused));
        click(ID_PAUSE_RECORDING);
        flush_history(u);
        click(ID_STOP_RECORDING);
        let project: Project =
            serde_json::from_slice(&fs::read(dir.join("project.json")).unwrap()).unwrap();
        assert!(project.frames.is_empty() && project.apps.is_empty() && project.counts == [0; 4]);
        let state = essay_history::run(&dir, "list", "").unwrap();
        let latest = state
            .entries
            .iter()
            .find(|e| e.kind == "version.saved")
            .unwrap();
        assert_eq!(&latest.session, project.events[0].session.as_ref().unwrap());
        click(ID_TIMELINE);
        u.msg(ID_TIMELINE_FILTER, CB_SETCURSEL, 1);
        SendMessageW(h, WM_COMMAND, ID_TIMELINE_FILTER as usize | (1 << 16), 0);
        assert_eq!(u.msg(ID_ACTIVITY, LB_GETCOUNT, 0), 2);
        essay_history::run(&dir, "collect", &latest.id.to_string()).unwrap();
        STATE.with(|a| a.borrow_mut().load_history(u));
        flush_history(u);
        click(ID_RESEARCH);
        assert_eq!(u.msg(ID_LIBRARY, LB_GETCOUNT, 0), 1);
        u.set(ID_QUERY, "第二版");
        click(ID_SEARCH);
        flush_history(u);
        assert_eq!(u.msg(ID_LIBRARY, LB_GETCOUNT, 0), 1);
        click(ID_DETAIL);
        flush_history(u);
        assert!(u.text(ID_HISTORY_TEXT).contains("第二版"));
        assert_eq!(fs::read_to_string(doc).unwrap(), "初稿修改，第二版");
        DestroyWindow(h);
        CoUninitialize();
        fs::remove_dir_all(dir).unwrap();
        fs::remove_dir_all(sample).unwrap();
    }
}

#[test]
fn duplicate_frames_and_interrupted_session() {
    let mut project = Project {
        id: format!("recovery-{}", stamp()),
        ..Default::default()
    };
    project.save().unwrap();
    let dir = project.dir();
    let data = b"\xff\xd8\xff\xe0synthetic";
    project.store_frame(data, now(), None).unwrap();
    project.store_frame(data, now(), None).unwrap();
    let file = dir.join(&project.frames[0].file);
    assert_eq!(project.frames[0].file, project.frames[1].file);
    project.delete_frame(0).unwrap();
    assert_eq!(fs::read(&file).unwrap(), data);
    project.delete_frame(0).unwrap();
    assert!(!file.exists());
    project.events.push(ProjectEvent {
        id: stamp(),
        time: now(),
        kind: "session.started".into(),
        detail: "".into(),
        session: Some("recording".into()),
    });
    assert!(project.recover_session());
    assert!(!project.recover_session());
    assert_eq!(project.events[1].kind, "session.interrupted");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
#[ignore = "requires a Mac-generated exchange fixture and an interactive desktop"]
fn platform_exchange() {
    let folder = PathBuf::from(std::env::var_os("ESSAY_EXCHANGE").unwrap());
    fs::create_dir_all(root()).unwrap();
    let imported = essay_history::run(
        &root(),
        "import-windows",
        folder.join("from-mac.zip").to_str().unwrap(),
    )
    .unwrap();
    let dir = root().join(imported.message);
    let mut project: Project =
        serde_json::from_slice(&fs::read(dir.join("project.json")).unwrap()).unwrap();
    assert_eq!(project.interval_seconds(), 83);
    assert_eq!(project.frames.len(), 2);
    assert_eq!(project.frames[0].session, project.events[0].session);
    assert_eq!(
        project.frames[0].sha256,
        fs::read_to_string(folder.join("original.sha256")).unwrap()
    );
    assert!(
        project.frames[0].file.ends_with(".heic")
            && project.frames[0].image_name().ends_with(".jpg")
    );
    assert_eq!(project.frames[0].file, project.frames[1].file);
    let state = essay_history::run(&dir, "verify", "").unwrap();
    assert!(state.root.is_empty());
    assert_eq!(state.usage.versions, 2);
    assert_eq!(state.sources.len(), 1);
    let out = export::run(project.clone(), ID_EXPORT_PDF, (1, 0, false, 0, true)).unwrap();
    fs::copy(
        out.join("Storyboard.pdf"),
        folder.join("windows-storyboard.pdf"),
    )
    .unwrap();
    project.delete_frame(1).unwrap();
    assert!(
        dir.join(&project.frames[0].file).is_file()
            && dir.join(project.frames[0].image_name()).is_file()
    );
    essay_history::run(&dir, "declare", "Windows 11 round trip").unwrap();
    essay_history::run(
        &dir,
        "archive",
        folder.join("from-windows.zip").to_str().unwrap(),
    )
    .unwrap();
    unsafe {
        initialize_text_controls();
        CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
        let h = CreateDialogParamW(
            GetModuleHandleW(null()),
            ID_MAIN_DIALOG as _,
            null_mut(),
            Some(dialog),
            0,
        );
        assert!(!h.is_null());
        let u = Ui(h);
        flush_history(u);
        ShowWindow(h, SW_SHOWNOACTIVATE);
        let own = format!("window:{}:{}", h as usize, std::process::id());
        let options = privacy::Privacy::default();
        for (mode, suffix) in [(theme::Mode::Light, ""), (theme::Mode::Dark, "-dark")] {
            theme::apply(h, mode);
            for (id, name) in [
                (ID_CAPTURE, "capture"),
                (ID_WORKSPACE, "files"),
                (ID_RESEARCH, "research"),
                (ID_TIMELINE, "timeline"),
                (ID_EXPORT, "export"),
                (ID_HUB, "hub"),
            ] {
                SendMessageW(h, WM_COMMAND, id as usize, 0);
                windows_sys::Win32::Graphics::Gdi::UpdateWindow(h);
                let bytes = options.snapshot(&own, false).unwrap();
                fs::write(folder.join(format!("win-{name}{suffix}.jpg")), bytes).unwrap();
            }
            SendMessageW(h, WM_COMMAND, ID_WORKSPACE as usize, 0);
            show_diff(
                GetDlgItem(h, ID_HISTORY_TEXT),
                cs("开头\n- 旧段落\n+ 新段落\n结尾").as_ptr(),
            );
            windows_sys::Win32::Graphics::Gdi::UpdateWindow(h);
            fs::write(
                folder.join(format!("win-diff{suffix}.jpg")),
                options.snapshot(&own, false).unwrap(),
            )
            .unwrap();
        }
        // Return to system colors before opening the synthetic app's own dialogs.
        SendMessageW(h, WM_SETTINGCHANGE, 0, 0);
        for (id, name) in [(ID_PROFILE, "welcome"), (ID_PRIVACY, "privacy")] {
            SetTimer(h, 73, 180, Some(inspect_dialog));
            SendMessageW(h, WM_COMMAND, id as usize, 0);
            KillTimer(h, 73);
            assert!(folder.join(format!("win-{name}-dark.jpg")).is_file());
        }
        SendMessageW(h, WM_SETTINGCHANGE, 0, 0);
        SendMessageW(h, WM_COMMAND, ID_HUB as usize, 0);
        let mut mask = options.clone();
        mask.preset = 4;
        mask.rect = [15, 25, 35, 45];
        mask.smart = true;
        let bytes = mask.snapshot(&own, false).unwrap();
        fs::write(folder.join("win-masked.jpg"), bytes).unwrap();
        assert_eq!(mask.snapshot(&own, true).unwrap_err(), "#skip");
        mask.rect = [75, 40, 50, 25];
        assert!(mask.snapshot(&own, false).is_err());
        let title = GetDlgItem(h, ID_PROJECT_HEADING);
        assert!(!title.is_null());
        DestroyWindow(h);
        CoUninitialize();
    }
    fs::remove_dir_all(dir).unwrap();
}

unsafe extern "system" fn inspect_dialog(parent: HWND, _: u32, id: usize, _: u32) {
    let window = GetLastActivePopup(parent);
    if window == parent || window.is_null() {
        return;
    }
    KillTimer(parent, id);
    let mut process_id = 0;
    GetWindowThreadProcessId(window, &mut process_id);
    if process_id != std::process::id() {
        return;
    }
    let name = if !GetDlgItem(window, 601).is_null() {
        "welcome"
    } else {
        "privacy"
    };
    let target = format!("window:{}:{}", window as usize, std::process::id());
    let folder = PathBuf::from(std::env::var_os("ESSAY_EXCHANGE").unwrap_or_default());
    for (mode, suffix) in [(theme::Mode::Light, ""), (theme::Mode::Dark, "-dark")] {
        theme::apply(window, mode);
        windows_sys::Win32::Graphics::Gdi::UpdateWindow(window);
        if let Ok(data) = privacy::Privacy::default().snapshot(&target, false) {
            let _ = fs::write(folder.join(format!("win-{name}{suffix}.jpg")), data);
        }
    }
    PostMessageW(window, WM_COMMAND, IDCANCEL as usize, 0);
}
