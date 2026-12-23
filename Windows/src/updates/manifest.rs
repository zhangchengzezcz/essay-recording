//! Trust only the signed, versioned payload. No URL, command-line arguments
//! or executable paths are accepted from the feed.
use base64::{engine::general_purpose::STANDARD, Engine};
use ed25519_dalek::{Signature, VerifyingKey};
use serde::Deserialize;
use sha2::{Digest, Sha256};

const PUBLIC_KEY: &str = "iSXdJHdy0W6/o6ex7EUFYxXp1ngqtV1OXO4WaekZdcE=";
fn invalid() -> &'static str {
    crate::lang::t(
        "无法验证更新。未安装任何内容，请稍后重试。",
        "Update could not be verified. Nothing was installed. Try again later.",
    )
}
pub const RELEASES: &str = "/zhangchengzezcz/essay-recording/releases/";
pub const FEED: &str =
    "/zhangchengzezcz/essay-recording/releases/latest/download/windows-update.json";
pub const MAX_FEED: usize = 16 * 1024;
const MAX_SETUP: usize = 128 * 1024 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    payload: String,
    signature: String,
}

#[derive(Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    schema: u32,
    product: String,
    platform: String,
    pub version: String,
    pub size: usize,
    sha256: String,
    installer_signature: String,
    pub notes: String,
}

fn version(value: &str) -> Result<[u32; 3], String> {
    let mut numbers = [0; 3];
    let mut parts = value.split('.');
    for field in &mut numbers {
        let part = parts.next().ok_or(invalid())?;
        *field = part.parse::<u32>().map_err(|_| invalid())?;
        if field.to_string() != part {
            return Err(invalid().into());
        }
    }
    if parts.next().is_some() {
        return Err(invalid().into());
    }
    Ok(numbers)
}

pub(super) fn obsolete(value: &str) -> bool {
    version(value)
        .is_ok_and(|v| version(crate::appearance::VERSION).is_ok_and(|current| v <= current))
}

fn verify(data: &[u8], signature: &str) -> Result<(), String> {
    let key: [u8; 32] = STANDARD
        .decode(PUBLIC_KEY)
        .map_err(|_| invalid())?
        .try_into()
        .map_err(|_| invalid())?;
    let bytes = STANDARD.decode(signature).map_err(|_| invalid())?;
    let signature = Signature::from_slice(&bytes).map_err(|_| invalid())?;
    VerifyingKey::from_bytes(&key)
        .map_err(|_| invalid())?
        .verify_strict(data, &signature)
        .map_err(|_| invalid().into())
}

impl Manifest {
    pub fn read(raw: &[u8]) -> Result<Self, String> {
        if raw.len() > MAX_FEED {
            return Err(invalid().into());
        }
        let envelope: Envelope = serde_json::from_slice(raw).map_err(|_| invalid())?;
        let payload = STANDARD.decode(envelope.payload).map_err(|_| invalid())?;
        verify(&payload, &envelope.signature)?;
        let data: Self = serde_json::from_slice(&payload).map_err(|_| invalid())?;
        if data.schema != 1
            || data.product != "com.zhangchengze.essayrecording"
            || data.platform != "windows-x64"
            || !(1024..=MAX_SETUP).contains(&data.size)
            || data.sha256.len() != 64
            || data.notes.chars().count() > 400
        {
            return Err(invalid().into());
        }
        version(&data.version)?;
        Ok(data)
    }
    pub fn newer(&self, current: &str) -> Result<bool, String> {
        Ok(version(&self.version)? > version(current)?)
    }
    pub fn filename(&self) -> String {
        format!("essay-recording-{}-Windows-x64-Setup.exe", self.version)
    }
    pub fn path(&self) -> String {
        format!("{RELEASES}download/v{}/{}", self.version, self.filename())
    }
    pub fn validate(&self, bytes: &[u8]) -> Result<(), String> {
        if self.size != bytes.len()
            || !bytes.starts_with(b"MZ")
            || format!("{:x}", Sha256::digest(bytes)) != self.sha256
        {
            return Err(invalid().into());
        }
        verify(bytes, &self.installer_signature)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn numeric_versions_only() {
        assert!(version("1.10.0").unwrap() > version("1.9.99").unwrap());
        for v in [
            "1",
            "1.2",
            "01.0.0",
            "1.0.-1",
            "1.2.3.4",
            "1.3.2/evil",
            "+2.0.0",
            "1.2.3?",
        ] {
            assert!(version(v).is_err());
        }
        assert!(Manifest::read(br#"{"payload":"e30=","signature":"AAAA"}"#).is_err());
        assert!(Manifest::read(&vec![0; MAX_FEED + 1]).is_err());
    }
}
