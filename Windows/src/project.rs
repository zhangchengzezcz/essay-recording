use super::*;

pub(super) fn now() -> String {
    Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false)
}
pub(super) fn stamp() -> String {
    Local::now().format("%Y%m%d-%H%M%S-%f").to_string()
}
pub(super) fn root() -> PathBuf {
    #[cfg(test)]
    let base = std::env::temp_dir().join(format!(
        "essay-ui-test-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    #[cfg(not(test))]
    let base = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap());
    base.join("essay recording").join("writing_process")
}
#[derive(Serialize, Deserialize, Clone)]
pub(super) struct Frame {
    pub(super) file: String,
    #[serde(default)]
    pub(super) preview: Option<String>,
    #[serde(default)]
    pub(super) width: u32,
    #[serde(default)]
    pub(super) height: u32,
    #[serde(default, rename = "displayName")]
    pub(super) display_name: Option<String>,
    pub(super) time: String,
    pub(super) note: String,
    pub(super) included: bool,
    #[serde(default)]
    pub(super) session: Option<String>,
    #[serde(default)]
    pub(super) sha256: String,
}
#[derive(Serialize, Deserialize, Clone, Default)]
pub(super) struct Project {
    pub(super) id: String,
    pub(super) title: String,
    #[serde(default, rename = "createdAt")]
    pub(super) created_at: Option<String>,
    #[serde(default, rename = "updatedAt")]
    pub(super) updated_at: Option<String>,
    #[serde(default, rename = "inputTrackedSeconds")]
    pub(super) tracked_seconds: u64,
    pub(super) interval: usize,
    #[serde(default)]
    pub(super) custom_seconds: Option<u64>,
    #[serde(default)]
    pub(super) archived: bool,
    #[serde(default)]
    pub(super) events: Vec<ProjectEvent>,
    pub(super) seconds: u64,
    pub(super) counts: [i64; 4],
    #[serde(default, rename = "appUsageTrackingAuthorized")]
    pub(super) apps_enabled: bool,
    pub(super) apps: BTreeMap<String, u64>,
    pub(super) frames: Vec<Frame>,
    pub(super) deleted: Vec<String>,
}
#[derive(Serialize, Deserialize, Clone)]
pub(super) struct ProjectEvent {
    pub id: String,
    pub kind: String,
    pub time: String,
    pub detail: String,
    pub session: Option<String>,
}
impl Project {
    pub(super) fn interval_seconds(&self) -> u64 {
        self.custom_seconds
            .filter(|s| (5..=3600).contains(s))
            .unwrap_or(CAPTURE_INTERVALS_SECONDS[self.interval])
    }
    pub(super) fn dir(&self) -> PathBuf {
        root().join(&self.id)
    }
    pub(super) fn save(&self) -> std::io::Result<()> {
        let d = self.dir();
        fs::create_dir_all(&d)?;
        use std::io::Write;
        let mut data = serde_json::to_value(self)?;
        data["updatedAt"] = serde_json::json!(now());
        let mut output = fs::File::create(d.join("project.tmp"))?;
        output.write_all(&serde_json::to_vec_pretty(&data)?)?;
        output.sync_all()?;
        drop(output);
        fs::rename(d.join("project.tmp"), d.join("project.json"))
    }
}
impl Project {
    pub fn recover_session(&mut self) -> bool {
        let Some(last) = self
            .events
            .iter()
            .rev()
            .find(|e| e.kind.starts_with("session."))
        else {
            return false;
        };
        if !matches!(
            last.kind.as_str(),
            "session.started" | "session.resumed" | "session.paused"
        ) {
            return false;
        }
        self.events.push(ProjectEvent {
            id: stamp(),
            time: now(),
            kind: "session.interrupted".into(),
            detail: crate::lang::t(
                "下次启动时发现上次记录未正常结束。",
                "An unfinished recording was discovered on restart.",
            )
            .into(),
            session: last.session.clone(),
        });
        true
    }
    pub fn store_frame(
        &mut self,
        data: &[u8],
        [width, height]: [u32; 2],
        display_name: Option<String>,
        time: String,
        session: Option<String>,
    ) -> std::io::Result<()> {
        use std::io::Write;
        let hash = essay_history::sha256(data);
        let dir = self.dir();
        let prior = self
            .frames
            .iter()
            .rev()
            .find(|f| f.sha256 == hash && fs::read(dir.join(&f.file)).is_ok_and(|b| b == data));
        let new = prior.is_none();
        let file = prior
            .map(|f| f.file.clone())
            .unwrap_or_else(|| format!("{}-{}.jpg", stamp(), self.frames.len()));
        let location = dir.join(&file);
        if new {
            let mut out = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&location)?;
            if let Err(e) = out.write_all(data).and_then(|_| out.sync_all()) {
                drop(out);
                let _ = fs::remove_file(&location);
                return Err(e);
            }
        }
        self.frames.push(Frame {
            file,
            time,
            note: String::new(),
            included: true,
            sha256: hash,
            preview: None,
            display_name,
            width,
            height,
            session,
        });
        if let Err(e) = self.save() {
            self.frames.pop();
            if new {
                let _ = fs::remove_file(location);
            }
            return Err(e);
        }
        Ok(())
    }
    pub fn delete_frame(&mut self, i: usize) -> std::io::Result<()> {
        let frame = self.frames.remove(i);
        self.deleted.push(frame.time.clone());
        if let Err(e) = self.save() {
            self.deleted.pop();
            self.frames.insert(i, frame);
            return Err(e);
        }
        if let Some(preview) = frame.preview {
            if !self
                .frames
                .iter()
                .any(|f| f.preview.as_ref() == Some(&preview))
            {
                let _ = fs::remove_file(self.dir().join(preview));
            }
        }
        if !self.frames.iter().any(|f| f.file == frame.file) {
            if let Err(e) = fs::remove_file(self.dir().join(&frame.file)) {
                if e.kind() != std::io::ErrorKind::NotFound {
                    return Err(std::io::Error::new(
                        e.kind(),
                        translated_format!(
                            "已移除记录，未能清理图片文件。{e}",
                            "Entry removed. Could not remove the image. {e}"
                        ),
                    ));
                }
            }
        }
        Ok(())
    }
}

impl Frame {
    pub fn image_name(&self) -> &str {
        self.preview.as_deref().unwrap_or(&self.file)
    }
    pub fn valid_paths(&self) -> bool {
        let valid = |name: &str| {
            !name.starts_with('.')
                && !name.contains(['/', '\\', ':'])
                && Path::new(name).file_name() == Some(name.as_ref())
                && matches!(
                    name.rsplit('.')
                        .next()
                        .unwrap_or_default()
                        .to_ascii_lowercase()
                        .as_str(),
                    "jpg" | "png" | "jpeg" | "heic" | "bmp"
                )
        };
        valid(&self.file) && self.preview.as_deref().is_none_or(valid)
    }
}

impl Project {
    pub fn load(dir: &Path) -> Result<Self, String> {
        let bytes = fs::read(dir.join("project.json")).map_err(|e| e.to_string())?;
        let project: Self = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        if project.dir() != dir
            || Path::new(&project.id).file_name() != Some(project.id.as_ref())
            || project.interval >= CAPTURE_INTERVALS_SECONDS.len()
            || !project.frames.iter().all(Frame::valid_paths)
        {
            return Err(crate::lang::t(
                "项目路径、截图或记录间隔无效。",
                "Invalid project path, screenshot or capture interval.",
            )
            .into());
        }
        Ok(project)
    }
    pub fn set_interval(&mut self, s: u64) -> Result<(), String> {
        if !(5..=3600).contains(&s) {
            return Err(crate::lang::t(
                "截图间隔必须为 5 至 3600 秒。",
                "Enter an interval of 5–3600 seconds.",
            )
            .into());
        }
        if let Some(index) = CAPTURE_INTERVALS_SECONDS.iter().position(|v| *v == s) {
            self.interval = index;
            self.custom_seconds = None;
        } else {
            self.custom_seconds = Some(s);
        }
        Ok(())
    }
    pub fn selected_count(&self) -> usize {
        self.frames.iter().filter(|f| f.included).count()
    }
    pub fn remove_excluded(&mut self) -> Result<(), String> {
        let mut updated = self.clone();
        updated.deleted.extend(
            self.frames
                .iter()
                .filter(|f| !f.included)
                .map(|f| f.time.clone()),
        );
        updated.frames.retain(|f| f.included);
        updated.updated_at = Some(now());
        updated.save().map_err(|e| e.to_string())?;
        let names = |frames: &[Frame]| {
            frames
                .iter()
                .flat_map(|f| std::iter::once(&f.file).chain(f.preview.iter()))
                .cloned()
                .collect::<std::collections::HashSet<_>>()
        };
        let old = names(&self.frames);
        *self = updated;
        for name in old.difference(&names(&self.frames)) {
            if let Err(e) = fs::remove_file(self.dir().join(name)) {
                if e.kind() != std::io::ErrorKind::NotFound {
                    return Err(translated_format!(
                        "已移除记录，无法清理部分图片。{e}",
                        "Entries removed. Some images could not be removed. {e}"
                    ));
                }
            }
        }
        Ok(())
    }
}
