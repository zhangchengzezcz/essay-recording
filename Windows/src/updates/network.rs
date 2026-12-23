use super::manifest::RELEASES;
use crate::wide;
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
};
use windows_sys::Win32::Networking::WinHttp::*;

fn network() -> &'static str {
    crate::lang::t(
        "无法连接 GitHub 更新服务，请检查网络后重试。",
        "Cannot reach GitHub. Check your network and try again.",
    )
}
fn invalid() -> &'static str {
    crate::lang::t(
        "更新服务器返回了异常内容。未安装任何内容。",
        "Unexpected update response. Nothing was installed.",
    )
}

struct Handle(*mut c_void);
impl Handle {
    fn checked(value: *mut c_void) -> Result<Self, String> {
        if value.is_null() {
            Err(network().into())
        } else {
            Ok(Self(value))
        }
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}

// GitHub redirects latest/download to the release and then to a signed CDN
// URL. Resolve only those HTTPS destinations, never forward auth or cookies.
fn destination(url: &str) -> Result<(&str, String), String> {
    let (host, path) = url
        .strip_prefix("https://")
        .and_then(|s| s.split_once('/'))
        .ok_or(invalid())?;
    let path = format!("/{path}");
    if !matches!(
        host,
        "github.com" | "release-assets.githubusercontent.com" | "objects.githubusercontent.com"
    ) || (host == "github.com" && !path.starts_with(RELEASES))
        || path.contains(['\\', '#'])
        || path.chars().any(char::is_control)
    {
        return Err(invalid().into());
    }
    Ok((host, path))
}

pub fn online() -> Option<bool> {
    use windows_sys::Win32::{
        NetworkManagement::IpHelper::GetNetworkConnectivityHint,
        Networking::WinSock::NetworkConnectivityLevelHintInternetAccess,
    };
    unsafe {
        let mut hint = std::mem::zeroed();
        (GetNetworkConnectivityHint(&mut hint) == 0)
            .then_some(hint.ConnectivityLevel == NetworkConnectivityLevelHintInternetAccess)
    }
}

pub fn get(
    path: &str,
    limit: usize,
    cancelled: &AtomicBool,
    received: &AtomicUsize,
) -> Result<Vec<u8>, String> {
    let mut url = format!("https://github.com{path}");
    let started = std::time::Instant::now();
    unsafe {
        let session = Handle::checked(WinHttpOpen(
            wide("essay-recording-updater").as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ))?;
        if WinHttpSetTimeouts(session.0, 10000, 12000, 15000, 30000) == 0 {
            return Err(network().into());
        }
        for _ in 0..5 {
            if cancelled.load(Ordering::Relaxed) {
                break;
            }
            let (host, path) = destination(&url)?;
            let server = Handle::checked(WinHttpConnect(session.0, wide(host).as_ptr(), 443, 0))?;
            let request = Handle::checked(WinHttpOpenRequest(
                server.0,
                wide("GET").as_ptr(),
                wide(&path).as_ptr(),
                null(),
                null(),
                null(),
                WINHTTP_FLAG_SECURE | WINHTTP_FLAG_REFRESH,
            ))?;
            let disabled = WINHTTP_DISABLE_REDIRECTS
                | WINHTTP_DISABLE_COOKIES
                | WINHTTP_DISABLE_AUTHENTICATION;
            if WinHttpSetOption(
                request.0,
                WINHTTP_OPTION_DISABLE_FEATURE,
                (&disabled as *const u32).cast(),
                4,
            ) == 0
                || WinHttpSendRequest(request.0, null(), 0, null(), 0, 0, 0) == 0
                || WinHttpReceiveResponse(request.0, null_mut()) == 0
            {
                return Err(network().into());
            }
            let mut status = 0u32;
            if WinHttpQueryHeaders(
                request.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                null(),
                (&mut status as *mut u32).cast(),
                &mut 4,
                null_mut(),
            ) == 0
            {
                return Err(network().into());
            }
            if matches!(status, 301 | 302 | 303 | 307 | 308) {
                let mut address = vec![0u16; 16384];
                let mut size = (address.len() * 2) as u32;
                if WinHttpQueryHeaders(
                    request.0,
                    WINHTTP_QUERY_LOCATION,
                    null(),
                    address.as_mut_ptr().cast(),
                    &mut size,
                    null_mut(),
                ) == 0
                {
                    return Err(invalid().into());
                }
                let github = host == "github.com";
                url = String::from_utf16(&address[..size as usize / 2]).map_err(|_| invalid())?;
                if url.starts_with(RELEASES) && github {
                    url = format!("https://github.com{url}");
                }
                continue;
            }
            if status != 200 {
                return Err(format!("{} (HTTP {status})", network()));
            }
            let mut data = Vec::with_capacity(limit.min(1024 * 1024 * 16));
            let mut chunk = vec![0u8; 64 * 1024];
            loop {
                if cancelled.load(Ordering::Relaxed) || started.elapsed().as_secs() > 600 {
                    return Err(network().into());
                }
                let mut count = 0;
                if WinHttpReadData(
                    request.0,
                    chunk.as_mut_ptr().cast(),
                    chunk.len() as u32,
                    &mut count,
                ) == 0
                {
                    return Err(network().into());
                }
                if count == 0 {
                    return Ok(data);
                }
                if data.len() + count as usize > limit {
                    return Err(invalid().into());
                }
                data.extend_from_slice(&chunk[..count as usize]);
                received.store(data.len(), Ordering::Relaxed);
            }
        }
    }
    Err(network().into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn allow_only_github_release_redirects() {
        for url in [
            "http://github.com/x",
            "https://github.com.evil/x",
            "https://github.com/user/other",
            "https://github.com@bad.example/x",
            "file:///C:/anything",
            "https://release-assets.githubusercontent.com:90/path",
        ] {
            assert!(destination(url).is_err(), "{url}");
        }
        assert!(destination(&format!(
            "https://github.com{RELEASES}download/v1.3.2/asset"
        ))
        .is_ok());
        assert!(destination(
            "https://release-assets.githubusercontent.com/github-production-release-asset/a?sp=z"
        )
        .is_ok());
    }
}
