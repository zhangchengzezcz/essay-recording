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
        projects: vec![p],
        ..Default::default()
    };
    let sample = serde_json::json!({"session":"session-1","observation":{"tool":"Cursor","source":"desktop","started":"2026-12-17T10:20:00+08:00","ended":"2026-12-17T10:22:00+08:00","ms":120000,"rule":CATALOG.revision}});
    a.history.state = essay_history::run(&dir, "ai-visit", &sample.to_string()).unwrap();
    let visit = a.history.state.activity.visits[0].id;
    screen(&a, "capture", Action::Open(Panel::Activity));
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
