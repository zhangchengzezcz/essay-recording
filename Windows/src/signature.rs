//! Offline Authenticode chain verification with signer CN, cached per file version.
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

extern "C" {
    fn essay_verify_signature(path: *const u16, subject: *mut u16, cap: u32) -> i32;
    #[cfg(test)]
    fn essay_last_verify_status() -> i32;
}

pub fn check(path: &str) -> (bool, String) {
    if path.is_empty() || !path.to_ascii_lowercase().ends_with(".exe") {
        return (false, String::new());
    }
    let stamp = std::fs::metadata(path)
        .ok()
        .map(|m| {
            let modified = m.modified().ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs()).unwrap_or(0);
            (m.len(), modified)
        })
        .unwrap_or((0, 0));
    type Cache = HashMap<String, ((u64, u64), (bool, String))>;
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(hit) = cache.lock().ok().and_then(|c| c.get(path).filter(|e| e.0 == stamp).cloned()) {
        return hit.1;
    }
    let mut wide: Vec<u16> = path.encode_utf16().collect();
    wide.push(0);
    let mut buf = vec![0u16; 512];
    let code = unsafe { essay_verify_signature(wide.as_ptr(), buf.as_mut_ptr(), buf.len() as u32) };
    let subject = if code == 1 {
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..end]).trim().to_owned()
    } else { String::new() };
    let result = (code == 1 && !subject.is_empty(), subject);
    if let Ok(mut c) = cache.lock() {
        if c.len() > 256 { c.clear(); }
        c.insert(path.to_owned(), (stamp, result.clone()));
    }
    result
}

#[cfg(test)]
mod tests {
    #[test]
    fn system_signed_binary_and_unsigned_temp_file_are_distinguished() {
        let windir = std::env::var("SystemRoot").unwrap();
        // Inbox Windows binaries like notepad.exe may be catalog-signed only;
        // embedded Authenticode is what third-party desktop tools carry.
        let pf = std::env::var("ProgramFiles(x86)").unwrap_or_else(|_| r"C:\Program Files (x86)".into());
        let edge = format!(r"{pf}\Microsoft\Edge\Application\msedge.exe");
        let real = if std::path::Path::new(&edge).exists() { edge } else { format!(r"{windir}\System32\WindowsPowerShell\v1.0\powershell.exe") };
        let (ok, subject) = super::check(&real);
        assert!(ok, "embedded-signed system browser must verify: {real}; WinVerifyTrust code=0x{:08X}", unsafe { super::essay_last_verify_status() } as u32);
        assert!(subject.to_lowercase().contains("microsoft"), "unexpected signer {subject}");
        // Inbox binaries may be catalog-signed; whatever WinVerifyTrust reports
        // must still carry a non-empty subject and must never panic on the path.
        let catalog_only = format!(r"{windir}\System32\notepad.exe");
        let (cat_ok, cat_subject) = super::check(&catalog_only);
        if cat_ok { assert!(!cat_subject.is_empty()); }
        let dir = std::env::temp_dir().join(format!("sig-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let fake = dir.join("Cursor.exe");
        std::fs::write(&fake, b"MZunsigned-placeholder").unwrap();
        let (ok, _) = super::check(&fake.to_string_lossy());
        assert!(!ok, "unsigned placeholder must not pass Authenticode");
        let _ = std::fs::remove_dir_all(dir);
    }
}
