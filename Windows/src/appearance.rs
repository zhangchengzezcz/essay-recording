use super::*;
use windows_sys::Win32::Graphics::GdiPlus as gp;
pub const SLOGAN: &str = "Your work. Your process. Your proof.";
pub const SLOGAN_ZH: &str = "你的作品，你的过程，你的佐证。";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Author {
    pub name: String,
    pub symbol: usize,
    pub has_picture: bool,
    pub seen: String,
}
fn base() -> PathBuf {
    root().with_file_name("Profile")
}
pub fn avatar() -> PathBuf {
    base().join("Portrait.png")
}
impl Author {
    pub fn load() -> Self {
        fs::read(base().join("profile.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }
    pub fn save(&self) -> std::io::Result<()> {
        fs::create_dir_all(base())?;
        fs::write(base().join("profile.tmp"), serde_json::to_vec(self)?)?;
        fs::rename(base().join("profile.tmp"), base().join("profile.json"))
    }
}

struct GdiToken(usize);
impl GdiToken {
    fn start() -> Option<Self> {
        let mut token = 0usize;
        let input = gp::GdiplusStartupInput {
            GdiplusVersion: 1,
            DebugEventCallback: 0,
            SuppressBackgroundThread: 0,
            SuppressExternalCodecs: 1,
        };
        (unsafe { gp::GdiplusStartup(&mut token, &input, null_mut()) } == 0).then_some(Self(token))
    }
}
impl Drop for GdiToken {
    fn drop(&mut self) {
        if self.0 != 0 {
            unsafe {
                gp::GdiplusShutdown(self.0);
            }
        }
    }
}
unsafe fn scale_photo(file: &Path) -> bool {
    let Some(_session) = GdiToken::start() else {
        return false;
    };
    let mut image = null_mut();
    if gp::GdipLoadImageFromFile(wide(&file.to_string_lossy()).as_ptr(), &mut image) != 0 {
        return false;
    }
    let (mut w, mut h) = (0, 0);
    gp::GdipGetImageWidth(image, &mut w);
    gp::GdipGetImageHeight(image, &mut h);
    let edge = w.min(h);
    let mut photo = null_mut();
    let mut ok = false;
    if edge > 0
        && u64::from(w) * u64::from(h) <= 100_000_000
        && gp::GdipCreateBitmapFromScan0(256, 256, 0, 0x26200A, null(), &mut photo) == 0
    {
        let mut graphics = null_mut();
        if gp::GdipGetImageGraphicsContext(photo as _, &mut graphics) == 0 {
            gp::GdipSetInterpolationMode(graphics, gp::InterpolationModeHighQualityBicubic);
            let drawn = gp::GdipDrawImageRectRectI(
                graphics,
                image,
                0,
                0,
                256,
                256,
                ((w - edge) / 2) as i32,
                ((h - edge) / 2) as i32,
                edge as i32,
                edge as i32,
                gp::UnitPixel,
                null(),
                0,
                null_mut(),
            ) == 0;
            gp::GdipDeleteGraphics(graphics);
            let png = windows_sys::core::GUID::from_u128(0x557cf406_1a04_11d3_9a73_0000f81ef32e);
            ok = drawn
                && gp::GdipSaveImageToFile(
                    photo as _,
                    wide(&base().join("selected.png").to_string_lossy()).as_ptr(),
                    &png,
                    null(),
                ) == 0;
        }
        gp::GdipDisposeImage(photo as _);
    }
    gp::GdipDisposeImage(image);
    ok
}

pub fn draft() -> PathBuf {
    base().join("selected.png")
}
pub fn select(file: &Path) -> Result<(), String> {
    fs::create_dir_all(base()).map_err(|e| e.to_string())?;
    if unsafe { scale_photo(file) } {
        Ok(())
    } else {
        Err(crate::lang::t(
            "这张照片无法读取，请重新选择。",
            "This photo couldn’t be read. Choose another.",
        )
        .into())
    }
}
impl App {
    pub fn prepare_author(&mut self) {
        self.form.author = self.author.clone();
        self.form.new_photo = false;
        self.set(Field::Author, self.author.name.clone());
    }
    pub fn save_author(&mut self, save: bool) -> Result<(), String> {
        let mut value = if save {
            self.form.author.clone()
        } else {
            self.author.clone()
        };
        value.seen = VERSION.to_owned();
        if save {
            value.name = self.field(Field::Author).trim().chars().take(64).collect();
            if value.has_picture && self.form.new_photo {
                fs::rename(draft(), avatar()).map_err(|e| e.to_string())?;
            }
        }
        value.save().map_err(|e| e.to_string())?;
        if !value.has_picture {
            let _ = fs::remove_file(avatar());
        }
        self.author = value;
        self.reset_images = true;
        self.close_panel();
        Ok(())
    }
}
