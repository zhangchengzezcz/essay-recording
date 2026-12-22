use super::*;

impl Manager {
    pub(crate) fn ready_preview(&mut self) {
        self.manifest = Some(
            serde_json::from_value(serde_json::json!({
                "schema": 1, "version": "1.3.4", "platform": "windows-x64",
                "product": "com.zhangchengze.essayrecording", "size": 4096,
                "sha256": "", "installer_signature": "",
                "notes": "双语报告默认包含全部可分享记录，预览时可核对记录缺口和省略理由。"
            }))
            .unwrap(),
        );
        self.phase = Phase::Ready;
    }
}

#[test]
fn periodic_checks_and_interruptions() {
    let now = Instant::now();
    let mut policy = Schedule::default();
    assert!(policy.due(now, false, false));
    policy.last = Some(now);
    assert!(!policy.due(now + Duration::from_secs(59), true, false));
    assert!(policy.due(now + Duration::from_secs(60), true, false));
    assert!(!policy.due(now + Duration::from_secs(299), false, false));
    assert!(policy.due(now + Duration::from_secs(300), false, false));
    policy.failures = 2;
    assert!(!policy.due(now + Duration::from_secs(300), true, false));
    assert!(policy.due(now + Duration::from_secs(300), false, true));
    let mut app = App::default();
    app.updates.preferences.automatic = false;
    assert!(!app.updates.poll(true, true));
    assert!(app.updates.job.is_none());
    app.panels.push(Panel::Statement);
    assert!(!app.can_install_update());
    app.panels.clear();
    app.running = true;
    assert!(!app.can_install_update());
    app.paused = true;
    assert!(!app.can_install_update());
    app.running = false;
    app.paused = false;
    assert!(app.can_install_update());
}

#[test]
#[ignore = "requires a signed feed and installer in ESSAY_UPDATE_FIXTURE"]
fn signed_installer() {
    let folder = PathBuf::from(std::env::var_os("ESSAY_UPDATE_FIXTURE").unwrap());
    let feed = fs::read(folder.join("windows-update.json")).unwrap();
    let info = Manifest::read(&feed).unwrap();
    let mut bad = feed.clone();
    let pos = bad.iter().position(|b| *b == b':').unwrap() + 5;
    bad[pos] ^= 1;
    assert!(Manifest::read(&bad).is_err());
    assert!(!info.newer(&info.version).unwrap());
    assert!(!info.newer("99.0.0").unwrap());
    let installer = fs::read(folder.join(info.filename())).unwrap();
    let file = save_download(&directory(), &info, &installer).unwrap();
    let mut manager = Manager::default();
    manager
        .received(ResultItem::Feed(info.clone()), "1.0.0")
        .unwrap();
    assert!(manager.notify && manager.phase == Phase::Available);
    manager.defer(true).unwrap();
    manager
        .received(ResultItem::Feed(info.clone()), "1.0.0")
        .unwrap();
    assert!(!manager.notify && manager.phase == Phase::Idle);
    manager.manual = true;
    manager.preferences.downloads = true;
    manager
        .received(ResultItem::Feed(info.clone()), "1.0.0")
        .unwrap();
    assert!(manager.notify && manager.phase == Phase::Downloading);
    manager.notify = false;
    let start = Instant::now();
    while manager.job.is_some() {
        manager.poll(false, false);
        assert!(start.elapsed().as_secs() < 30);
        std::thread::yield_now();
    }
    assert!(
        manager.notify && manager.phase == Phase::Ready,
        "{}",
        manager.issue
    );
    let lock = verified_file(&file, &info).unwrap();
    assert!(fs::write(&file, b"altered").is_err());
    drop(lock);
    let mut damaged = installer;
    damaged[140] ^= 1;
    fs::write(&file, &damaged).unwrap();
    assert!(verified_file(&file, &info).is_err());
    assert!(save_download(&directory(), &info, &damaged).is_err());
    fs::remove_file(file).unwrap();
    println!("Signed feed, staged file, relaunch protection, deferral, cancellation and integrity checks passed");
}

fn retrieve(path: &str, limit: usize) -> Vec<u8> {
    network::get(path, limit, &AtomicBool::new(false), &AtomicUsize::new(0)).unwrap()
}
#[test]
#[ignore = "requests the public latest SHA256SUMS file via native WinHTTP"]
fn connectivity_test() {
    let path = format!("{}latest/download/SHA256SUMS", manifest::RELEASES);
    let text = String::from_utf8(retrieve(&path, manifest::MAX_FEED)).unwrap();
    assert!(text.contains("Windows-x64-Setup.exe"));
}

#[test]
#[ignore = "only run after publishing the signed feed"]
fn live_feed() {
    let info = Manifest::read(&retrieve(manifest::FEED, manifest::MAX_FEED)).unwrap();
    assert_eq!(info.version, appearance::VERSION);
    let mut app = Manager::default();
    app.received(ResultItem::Feed(info.clone()), appearance::VERSION)
        .unwrap();
    assert_eq!(app.phase, Phase::Current);
    app.received(ResultItem::Feed(info.clone()), "1.0.0")
        .unwrap();
    assert_eq!(app.phase, Phase::Available);
    app.download();
    let start = Instant::now();
    while app.job.is_some() {
        app.poll(false, false);
        assert!(start.elapsed().as_secs() < 240);
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(app.phase, Phase::Ready, "{}", app.issue);
    let path = app.file.unwrap();
    drop(verified_file(&path, &info).unwrap());
    fs::remove_file(path).unwrap();
    println!(
        "Verified public feed, installer and ready state for {}",
        info.version
    );
}
