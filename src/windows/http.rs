//! Blocking HTTPS on the operation thread with the Windows trust store.
//! Driver downloads are only made to fixed hosts. Never follow a
//! driver redirect, forward credentials, relax TLS validation or show dialogs.
use super::err;
use ::windows::{
    Win32::Networking::WinHttp::*,
    core::{HSTRING, PCWSTR, w},
};
use std::{
    ffi::c_void,
    io::Write,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};

struct Handle(*mut c_void);
impl Handle {
    fn new(raw: *mut c_void) -> Result<Self, String> {
        if raw.is_null() {
            Err(err(std::io::Error::last_os_error()))
        } else {
            Ok(Self(raw))
        }
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}

pub(super) fn get(
    host: &'static str,
    path: &str,
    max: u64,
    output: &mut impl Write,
    mut received: impl FnMut(u64),
) -> Result<(), String> {
    request(host, path, max, output, &mut received)
}

fn request(
    host: &'static str,
    path: &str,
    max: u64,
    output: &mut impl Write,
    received: &mut impl FnMut(u64),
) -> Result<(), String> {
    let metadata = (host == "api.github.com" && path == crate::release::LATEST)
        || (host == crate::distribution::HOST && path == crate::distribution::PATH);
    let repository = (host == "api.github.com")
        .then(|| crate::distribution::github_asset(path))
        .flatten();
    let asset = repository.is_some();
    if host == "api.github.com" && !metadata && !asset {
        return Err("Ressource GitHub inattendue.".into());
    }
    let deadline = Instant::now() + Duration::from_secs(if metadata { 20 } else { 1800 });
    // SAFETY: handles are not shared, requests are synchronous. Strings and
    // buffers are kept live for the duration of their respective API calls.
    unsafe {
        let session = Handle::new(WinHttpOpen(
            w!("Sentinel-Maintenance"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        ))?;
        let timeout = if metadata { 5000 } else { 30000 };
        WinHttpSetTimeouts(session.0, 5000, timeout, timeout, timeout).map_err(err)?;
        let connection = Handle::new(WinHttpConnect(session.0, &HSTRING::from(host), 443, 0))?;
        let req = Handle::new(WinHttpOpenRequest(
            connection.0,
            w!("GET"),
            &HSTRING::from(path),
            PCWSTR::null(),
            PCWSTR::null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        for (option, value) in [
            (
                WINHTTP_OPTION_REDIRECT_POLICY,
                WINHTTP_OPTION_REDIRECT_POLICY_NEVER,
            ),
            (
                WINHTTP_OPTION_AUTOLOGON_POLICY,
                WINHTTP_AUTOLOGON_SECURITY_LEVEL_HIGH,
            ),
        ] {
            WinHttpSetOption(Some(req.0), option, Some(&value.to_ne_bytes())).map_err(err)?;
        }
        let headers = asset.then(|| {
            "Accept: application/octet-stream\r\n"
                .encode_utf16()
                .collect::<Vec<_>>()
        });
        WinHttpSendRequest(req.0, headers.as_deref(), None, 0, 0, 0).map_err(err)?;
        WinHttpReceiveResponse(req.0, null_mut()).map_err(err)?;
        let mut status = 0u32;
        let mut len = 4;
        WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&raw mut status).cast()),
            &mut len,
            null_mut(),
        )
        .map_err(err)?;
        if let Some(repository) = repository
            && status == 302
        {
            let mut url = vec![0u16; 8192];
            let mut bytes = (url.len() * 2) as u32;
            WinHttpQueryHeaders(
                req.0,
                WINHTTP_QUERY_LOCATION,
                PCWSTR::null(),
                Some(url.as_mut_ptr().cast()),
                &mut bytes,
                null_mut(),
            )
            .map_err(err)?;
            let location = String::from_utf16(&url[..(bytes as usize / 2)]).map_err(err)?;
            let next = location
                .strip_prefix("https://release-assets.githubusercontent.com")
                .filter(|p| {
                    p.starts_with(&format!("/github-production-release-asset/{repository}/"))
                        && !p.contains(['\\', '\r', '\n', '\0'])
                })
                .ok_or("Redirection GitHub inattendue.")?;
            return request(
                "release-assets.githubusercontent.com",
                next,
                max,
                output,
                received,
            );
        }
        if status != 200 {
            return Err(format!("{host} · HTTP {status}"));
        }
        let mut buffer = vec![0u8; 65536];
        let mut total = 0u64;
        loop {
            let mut size = 0;
            if Instant::now() > deadline {
                return Err(format!("{host} · délai dépassé."));
            }
            WinHttpReadData(
                req.0,
                buffer.as_mut_ptr().cast(),
                buffer.len() as u32,
                &mut size,
            )
            .map_err(err)?;
            if size == 0 {
                break;
            }
            total += size as u64;
            if total > max {
                return Err("Téléchargement trop volumineux.".into());
            }
            output.write_all(&buffer[..size as usize]).map_err(err)?;
            received(total);
        }
        Ok(())
    }
}
