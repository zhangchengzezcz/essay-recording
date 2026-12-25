use super::*;
use activity_editor::Command as C;
use essay_history::catalog::CATALOG;
use windows_sys::Win32::Graphics::Gdi::*;

fn ready(app: &mut App) {
    let start = Instant::now();
    while app.busy() {
        app.background_at = Some(Instant::now());
        app.history_tick();
        assert!(start.elapsed() < Duration::from_secs(12));
        std::thread::yield_now();
    }
    assert!(app.error.is_empty(), "{}", app.error);
}

// Draw real controls to an isolated Windows memory DC, never the user's screen.
fn screen(app: &App, name: &str, action: Action) {
    for (scale, mode) in [
        (1., ui::Mode::Light),
        (1.5, ui::Mode::Dark),
        (2., ui::Mode::Light),
        (1.25, ui::Mode::HighContrast),
    ] {
        let (w, h) = ((960. * scale) as i32, (640. * scale) as i32);
        unsafe {
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = w;
            info.bmiHeader.biHeight = -h;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            let dc = CreateCompatibleDC(null_mut());
            let mut pixels = null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut pixels, null_mut(), 0);
            assert!(!dc.is_null() && !bitmap.is_null() && !pixels.is_null());
            let old = SelectObject(dc, bitmap);
            let mut d = ui::Canvas::new().unwrap();
            d.begin(dc, w, h, scale, mode.colors().canvas).unwrap();
            let scene = ui::render(
                app,
                &d,
                mode,
                ui::rect(0., 0., 960., 640.),
                &ui::Pointer::default(),
            );
            d.end().unwrap();
            let hit = scene
                .find(&action)
                .unwrap_or_else(|| panic!("{name}: missing {action:?}"));
            assert_eq!(
                scene.hit((hit.rect.cx(), hit.rect.cy())).unwrap().action,
                action
            );
            if let Some(path) = std::env::var_os("ESSAY_UI_OUTPUT") {
                let output = PathBuf::from(path);
                fs::create_dir_all(&output).unwrap();
                let raw = std::slice::from_raw_parts(pixels.cast::<u8>(), (w * h * 4) as usize);
                let image = image::RgbImage::from_fn(w as u32, h as u32, |x, y| {
                    let i = (y * w as u32 + x) as usize * 4;
                    image::Rgb([raw[i + 2], raw[i + 1], raw[i]])
                });
                image.save(output.join(format!("{name}-{w}.png"))).unwrap();
            }
            drop(d);
            SelectObject(dc, old);
            DeleteObject(bitmap);
            DeleteDC(dc);
        }
    }
}
fn act(app: &mut App, c: C) {
    app.perform(null_mut(), Action::Ai(c)).unwrap();
    ready(app);
}
#[test]
fn activity_studio() {
    unsafe {
        assert!(CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) >= 0);
    }
    let p = Project {
        id: format!("studio-{}", stamp()),
        title: "河流与城市".into(),
        ..Default::default()
    };
    p.save().unwrap();
    let dir = p.dir();
    let mut a = App {
        gate: consent::Gate {
            stage: consent::Stage::Ready,
            ..Default::default()
        },
        projects: vec![p],
        ..Default::default()
    };
    let sample = serde_json::json!({"session":"session-1","observation":{"tool":"Cursor","source":"desktop","started":"2026-12-17T10:20:00+08:00","ended":"2026-12-17T10:22:00+08:00","ms":120000,"rule":CATALOG.revision}});
    a.history.state = essay_history::run(&dir, "ai-visit", &sample.to_string()).unwrap();
    let visit = a.history.state.activity.visits[0].id;
    screen(&a, "capture", Action::Open(Panel::Activity));
    lang::Language::English.apply();
    screen(&a, "en-capture", Action::Open(Panel::Activity));
    a.navigate(Page::Export);
    screen(&a, "en-sharing", Action::Open(Panel::Report));
    a.navigate(Page::Capture);
    lang::Language::Chinese.apply();
    a.open_panel(Panel::Profile);
    screen(&a, "updates", Action::Update(updates::Command::Show));
    a.close_panel();
    a.updates.ready_preview();
    a.open_panel(Panel::Update);
    screen(&a, "ready", Action::Update(updates::Command::Install));
    a.close_panel();
    a.updates = Default::default();
    a.open_panel(Panel::Report);
    screen(&a, "overview", Action::ReportGroup(1));
    a.perform(null_mut(), Action::ReportGroup(1)).unwrap();
    screen(&a, "unconfirmed", Action::Ai(C::Visit(visit)));
    a.perform(null_mut(), Action::Toggle(Toggle::Appendix))
        .unwrap();
    a.compose().unwrap();
    assert!(a.report_job.is_none());
    assert_eq!(a.form.report_group, 6);
    assert_eq!(a.form.report.omissions.len(), 1);
    screen(&a, "reasons", Action::Focus(Field::Omission(0)));
    a.set_field(Field::Omission(0), "    ".into());
    a.compose().unwrap();
    assert!(a.report_job.is_none());
    a.set_field(Field::Omission(0), "与其他项目有关".into());
    a.close_panel();
    assert_eq!(a.scope_flags(), "display,apps,ai,web");
    a.targets.refresh(true);
    let original = a.project().unwrap().interval_seconds();
    a.open_panel(Panel::Options);
    screen(&a, "settings", Action::Choose(Pick::OptionsTab, 1));
    a.perform(null_mut(), Action::Choose(Pick::Interval, 4))
        .unwrap();
    assert_eq!(a.panel(), Some(Panel::Interval));
    a.set_field(Field::Seconds, "83".into());
    a.perform(null_mut(), Action::Save).unwrap();
    assert_eq!(a.form.seconds, 83);
    assert_eq!(a.project().unwrap().interval_seconds(), original);
    a.perform(null_mut(), Action::Choose(Pick::OptionsTab, 1))
        .unwrap();
    screen(&a, "tools", Action::Ai(C::Tool(0)));
    act(&mut a, C::Tool(0));
    assert!(a.ai.consent.excluded.is_empty());
    a.close_panel();
    a.open_panel(Panel::Options);
    assert!(a.form.options_tools.excluded.is_empty());
    assert_eq!(a.form.seconds, original);
    a.form.seconds = 83;
    a.perform(null_mut(), Action::Choose(Pick::Mask, 4))
        .unwrap();
    screen(&a, "settings-mask", Action::MaskDrag);
    a.perform(null_mut(), Action::Choose(Pick::OptionsTab, 1))
        .unwrap();
    act(&mut a, C::Tool(0));
    a.perform(null_mut(), Action::Save).unwrap();
    assert_eq!(a.project().unwrap().interval_seconds(), 83);
    assert!(activity::Consent::load(a.project().unwrap())
        .excluded
        .contains(&CATALOG.tools[0].name));
    a.open_panel(Panel::Options);
    assert_eq!(a.form.seconds, 83);
    assert_eq!(a.form.options.preset, 4);
    a.perform(null_mut(), Action::Choose(Pick::OptionsTab, 1))
        .unwrap();
    act(&mut a, C::Tool(0));
    a.perform(null_mut(), Action::Save).unwrap();
    a.open_panel(Panel::Activity);
    assert_eq!(a.ai.focus, visit);
    assert!(a.ai.expanded.contains("Cursor"));
    screen(&a, "activity", Action::Ai(C::Visit(visit)));
    act(&mut a, C::Visit(visit));
    a.ai_choose(Pick::AiStatus, 1);
    a.ai_choose(Pick::AiPurpose, 1);
    a.set_field(
        Field::AiMarkdown,
        "## 我问了什么\n> 怎样让问题更中立？\n\n## 我如何核实和取舍\n- 保留地点\n- 删除预设结论"
            .into(),
    );
    act(&mut a, C::Preview);
    screen(&a, "markdown", Action::Ai(C::Save(true)));
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(320, 140, image::Rgb([250, 240, 230]))
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    for _ in 0..2 {
        a.projects[0]
            .store_frame(bytes.get_ref(), [320, 140], None, now(), None)
            .unwrap();
    }
    act(&mut a, C::Tab(1));
    act(&mut a, C::Frames);
    act(&mut a, C::Frame(0));
    act(&mut a, C::EditPicture(0));
    let edit = a.editor.picture.as_mut().unwrap();
    edit.drag((0.15, 0.15), (0.62, 0.45), true);
    screen(&a, "mask", Action::ChatDrag);
    act(&mut a, C::Apply);
    act(&mut a, C::Save(true));
    assert_eq!(a.panel(), Some(Panel::Activity));
    let note = a.history.state.activity.notes[0].clone();
    assert_eq!(note.statement.status, "used");
    assert_eq!(a.history.state.prepared, vec![note.id]);
    let saved = essay_history::contents(&dir, note.images[0]).unwrap();
    assert_eq!(
        essay_history::evidence::decode(&saved)
            .unwrap()
            .get_pixel(90, 35)
            .0,
        [30, 30, 30]
    );
    screen(&a, "notes", Action::Ai(C::Edit(note.id)));
    a.close_panel();
    a.open_panel(Panel::Report);
    assert!(
        a.form.report.protected.len() == 2
            && a.form
                .report
                .selected
                .iter()
                .all(|item| !matches!(item, report::Item::Picture(_)))
    );
    screen(&a, "scope", Action::Save);
    a.perform(null_mut(), Action::ReportGroup(1)).unwrap();
    for _ in 0..50 {
        a.report_thumbnails();
        if !a.thumbnails.images.is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(a.thumbnails.images.len(), 1);
    screen(&a, "share", Action::Save);
    a.perform(null_mut(), Action::ReportGroup(3)).unwrap();
    screen(&a, "originals", Action::ReportAll(true));
    a.perform(null_mut(), Action::ReportAll(true)).unwrap();
    assert!(!a.form.report.selected.contains(&report::Item::Picture(0)));
    a.perform(null_mut(), Action::ReportGroup(1)).unwrap();
    let pdf = report::render(a.project().unwrap(), &a.history.state, &a.form.report).unwrap();
    for data in pdf.documents {
        let document = lopdf::Document::load_mem(&data).unwrap();
        let pages = document.get_pages();
        let pictures = pages
            .values()
            .flat_map(|&p| document.get_page_images(p).unwrap())
            .collect::<Vec<_>>();
        assert_eq!(pictures.len(), 1);
        let pic = &pictures[0];
        assert_eq!((pic.width, pic.height), (320, 140));
        let image = document
            .get_object(pic.id)
            .unwrap()
            .as_stream()
            .unwrap()
            .get_plain_content()
            .unwrap();
        assert_eq!(
            &image[(35 * 320 + 90) * 3..(35 * 320 + 91) * 3],
            &[30, 30, 30]
        );
        let mut reader = reader::Reader::report(data);
        let page = reader.job.take().unwrap().join().unwrap().unwrap();
        assert!(page.image.is_some());
        assert_eq!(page.total as usize, pages.len());
    }
    act(&mut a, C::Edit(note.id));
    a.set_field(Field::AiMarkdown, "NEW_DRAFT_PRIVATE".into());
    act(&mut a, C::Save(false));
    assert!(
        a.panel() == Some(Panel::Report)
            && a.form.report.note_ids() == [note.id].into_iter().collect()
    );
    assert_ne!(a.form.report.focus, note.id);
    a.close_panel();
    let newest = a.history.state.saved_note;
    act(&mut a, C::Edit(newest));
    a.ai_choose(Pick::AiStatus, 3);
    act(&mut a, C::Save(false));
    assert!(a.history.state.activity.totals.is_empty() && a.history.state.prepared.is_empty());
    fs::remove_dir_all(dir).unwrap();
    unsafe {
        CoUninitialize();
    }
}

#[test]
fn activity_studio_policy_upgrade_decline_languages_and_restart() {
    use consent::{Command as C, Stage};
    use lang::Language;
    unsafe { assert!(CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) >= 0) }
    let base = root().parent().unwrap().to_owned();
    let act = |a: &mut App, c: C| a.perform(null_mut(), Action::Consent(c)).unwrap();
    let mut a = App::default();
    a.init();
    assert_eq!(a.gate.stage, Stage::Review(0));
    assert!(a.projects.is_empty() && a.background.is_none());
    assert!(!Language::System.resolve(0x0804) && Language::System.resolve(0x0409));
    act(&mut a, C::Language(Language::English));
    screen(&a, "en-terms", Action::Consent(C::Agree(0)));
    assert!(lang::english());
    act(&mut a, C::Decline);
    assert!(!a.gate.data());
    screen(&a, "en-empty", Action::Consent(C::Review));
    let settings = appearance::Author {
        name: "My author".into(),
        seen: "1.3.3".into(),
        symbol: 3,
        ..Default::default()
    };
    settings.save().unwrap();
    let project = Project {
        id: "existing".into(),
        title: "My draft".into(),
        ..Default::default()
    };
    project.save().unwrap();
    let profile = base.join("Profile/profile.json");
    let file = project.dir().join("project.json");
    let before = (fs::read(&profile).unwrap(), fs::read(&file).unwrap());
    let mut a = App::default();
    a.init();
    assert!(lang::english() && a.gate.data());
    assert_eq!(a.gate.stage, Stage::Restricted);
    for action in [
        Action::Open(Panel::New),
        Action::Start,
        Action::Capture,
        Action::Consent(C::Enter),
        Action::Update(updates::Command::Show),
    ] {
        a.perform(null_mut(), action).unwrap();
    }
    a.tick();
    assert!(a.panel().is_none() && !a.running && a.background.is_none() && a.projects.is_empty());
    act(&mut a, C::Manage);
    assert_eq!(a.gate.projects.len(), 1);
    screen(&a, "en-manage", Action::Consent(C::Delete(0)));
    act(&mut a, C::Return);
    act(&mut a, C::Language(Language::Chinese));
    screen(&a, "zh-restricted", Action::Consent(C::Review));
    act(&mut a, C::Review);
    act(&mut a, C::Agree(2));
    assert_eq!(a.gate.stage, Stage::Review(0));
    act(&mut a, C::Agree(0));
    let accepted = consent::accepted(0).unwrap();
    let mut a = App::default();
    a.init();
    assert_eq!(a.gate.stage, Stage::Restricted);
    act(&mut a, C::Review);
    assert!(!lang::english());
    assert_eq!(a.gate.stage, Stage::Review(1));
    screen(&a, "zh-privacy", Action::Consent(C::Agree(1)));
    act(&mut a, C::Agree(1));
    act(&mut a, C::Language(Language::English));
    screen(&a, "en-recording", Action::Consent(C::Agree(2)));
    act(&mut a, C::Agree(2));
    assert_eq!(a.gate.stage, Stage::Permissions);
    screen(&a, "en-permissions", Action::Consent(C::Enter));
    assert_eq!(
        before,
        (fs::read(&profile).unwrap(), fs::read(file).unwrap())
    );
    act(&mut a, C::Enter);
    assert!(a.gate.ready() && a.panel().is_none());
    assert_eq!(a.author.name, settings.name);
    assert_eq!(a.author.symbol, 3);
    assert_eq!(a.project().unwrap().id, "existing");
    a.open_panel(Panel::Profile);
    screen(
        &a,
        "en-preferences",
        Action::Consent(C::Language(Language::System)),
    );
    act(&mut a, C::Language(Language::Chinese));
    act(&mut a, C::Read(1));
    screen(&a, "zh-library", Action::Consent(C::Read(3)));
    act(&mut a, C::Read(3));
    ready(&mut a);
    drop(a);
    let mut a = App::default();
    a.init();
    assert!(!lang::english() && a.gate.ready() && a.panel().is_none());
    assert_eq!(consent::accepted(0).unwrap(), accepted);
    ready(&mut a);
    drop(a);
    let receipts = base.join("Agreements");
    for item in fs::read_dir(receipts).unwrap().flatten() {
        if item.file_name().to_string_lossy().starts_with("privacy-") {
            fs::rename(item.path(), item.path().with_extension("old")).unwrap();
        }
    }
    let mut changed = App::default();
    changed.init();
    assert_eq!(changed.gate.stage, Stage::Review(1));
    assert_eq!(consent::accepted(0).unwrap(), accepted);
    assert!(consent::accepted(2).is_some());
    assert_eq!(before.0, fs::read(profile).unwrap());
    unsafe { CoUninitialize() }
}
#[test]
fn new_user_enters_onboarding_only_after_consent() {
    let mut a = App::default();
    a.init();
    for i in 0..3 {
        assert_eq!(a.gate.stage, consent::Stage::Review(i));
        a.agreement(null_mut(), consent::Command::Agree(i)).unwrap();
    }
    a.agreement(null_mut(), consent::Command::Enter).unwrap();
    assert_eq!(a.panel(), Some(Panel::Welcome(0)));
    assert!(a.projects.is_empty());
}

#[test]
fn browser_setup_and_third_agreement_views_render_without_overlap() {
    unsafe { assert!(CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) >= 0) }
    use consent::Command as C;
    let mut a = App::default();
    for (lang, tag) in [(lang::Language::Chinese, "zh"), (lang::Language::English, "en")] {
        lang.apply();
        a.gate.stage = consent::Stage::Review(2);
        a.gate.browser_setup = false;
        a.gate.browser_msg.clear();
        screen(&a, &format!("{tag}-third-agreement"), Action::Consent(C::Agree(2)));
        a.gate.stage = consent::Stage::Permissions;
        a.gate.browser_setup = false;
        screen(&a, &format!("{tag}-browser-gate"), Action::Consent(C::Enter));
        a.browser_gate_test_enforce = true;
        if !a.browser_gate_blockers().is_empty() {
            // On machines with unready browsers, Continue must not be an actionable hit.
            unsafe {
                let mut info: BITMAPINFO = std::mem::zeroed();
                info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
                info.bmiHeader.biWidth = 960; info.bmiHeader.biHeight = -640;
                info.bmiHeader.biPlanes = 1; info.bmiHeader.biBitCount = 32;
                let dc = CreateCompatibleDC(null_mut());
                let mut pixels = null_mut();
                let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut pixels, null_mut(), 0);
                let old = SelectObject(dc, bmp);
                let mut d = ui::Canvas::new().unwrap();
                d.begin(dc, 960, 640, 1., ui::Mode::Light.colors().canvas).unwrap();
                let scene = ui::render(&a, &d, ui::Mode::Light, ui::rect(0., 0., 960., 640.), &ui::Pointer::default());
                d.end().unwrap();
                assert!(scene.find(&Action::Consent(C::Enter)).is_none(), "locked Continue must not be clickable");
                SelectObject(dc, old);
                DeleteObject(bmp); DeleteDC(dc);
            }
        }
        a.browser_gate_test_enforce = false;
        screen(&a, &format!("{tag}-permissions-open-setup"), Action::Consent(C::Browser));
        a.gate.browser_setup = true;
        screen(&a, &format!("{tag}-browser-modal"), Action::Consent(C::CloseBrowserSetup));
        a.gate.browser_setup = false;
    }
    unsafe { CoUninitialize() }
}
