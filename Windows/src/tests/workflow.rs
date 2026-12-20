use super::*;
#[test]
fn duplicate_frames_and_interrupted_session() {
    let mut project = Project {
        id: format!("recovery-{}", stamp()),
        ..Default::default()
    };
    project.save().unwrap();
    let dir = project.dir();
    let data = b"\xff\xd8\xff\xe0synthetic";
    project
        .store_frame(data, [640, 360], None, now(), None)
        .unwrap();
    project
        .store_frame(data, [640, 360], None, now(), None)
        .unwrap();
    assert_eq!(
        (project.frames[0].width, project.frames[0].height),
        (640, 360)
    );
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
    fs::remove_dir_all(dir).unwrap();
}

#[path = "activity.rs"]
mod activity_tests;
