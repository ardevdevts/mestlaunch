use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;

use windows_sys::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable,
    WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts,
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE,
};

fn wide(value: &str) -> Vec<u16> {
    OsStr::new(value).encode_wide().chain(std::iter::once(0)).collect()
}

fn parse_url(url: &str) -> Result<(bool, String, String), String> {
    let (secure, rest) = if let Some(rest) = url.strip_prefix("https://") {
        (true, rest)
    } else if let Some(rest) = url.strip_prefix("http://") {
        (false, rest)
    } else {
        return Err(format!("unsupported URL: {url}"));
    };
    let (host, path) = match rest.find('/') {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, "/"),
    };
    if host.is_empty() {
        return Err(format!("missing host in URL: {url}"));
    }
    Ok((secure, host.to_string(), path.to_string()))
}

pub fn http_get(url: &str) -> Result<String, String> {
    let (secure, host, path) = parse_url(url)?;
    let agent = wide("Mestlauch/0.1");
    let session = unsafe {
        WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            std::ptr::null(),
            std::ptr::null(),
            0,
        )
    };
    if session.is_null() {
        return Err("could not open an HTTP session".to_string());
    }
    let result = (|| {
        unsafe {
            WinHttpSetTimeouts(session, 5_000, 5_000, 5_000, 8_000);
        }
        let host_w = wide(&host);
        let port = if secure { 443 } else { 80 };
        let connect = unsafe { WinHttpConnect(session, host_w.as_ptr(), port, 0) };
        if connect.is_null() {
            return Err(format!("could not connect to {host}"));
        }
        let result = (|| {
            let verb = wide("GET");
            let path_w = wide(&path);
            let flags = if secure { WINHTTP_FLAG_SECURE } else { 0 };
            let request = unsafe {
                WinHttpOpenRequest(
                    connect,
                    verb.as_ptr(),
                    path_w.as_ptr(),
                    std::ptr::null(),
                    std::ptr::null(),
                    std::ptr::null(),
                    flags,
                )
            };
            if request.is_null() {
                return Err(format!("could not create a request for {url}"));
            }
            let result = (|| {
                let sent = unsafe {
                    WinHttpSendRequest(
                        request,
                        std::ptr::null(),
                        0,
                        std::ptr::null(),
                        0,
                        0,
                        0,
                    )
                };
                if sent == 0 {
                    return Err(format!("could not send request for {url}"));
                }
                let received =
                    unsafe { WinHttpReceiveResponse(request, std::ptr::null_mut()) };
                if received == 0 {
                    return Err(format!("could not read response for {url}"));
                }
                let mut body = Vec::new();
                loop {
                    let mut available = 0u32;
                    let ok = unsafe { WinHttpQueryDataAvailable(request, &mut available) };
                    if ok == 0 {
                        return Err(format!("could not read response body for {url}"));
                    }
                    if available == 0 {
                        break;
                    }
                    let mut buffer = vec![0u8; available as usize];
                    let mut read = 0u32;
                    let ok = unsafe {
                        WinHttpReadData(
                            request,
                            buffer.as_mut_ptr().cast(),
                            available,
                            &mut read,
                        )
                    };
                    if ok == 0 {
                        return Err(format!("could not read response body for {url}"));
                    }
                    if read == 0 {
                        break;
                    }
                    body.extend_from_slice(&buffer[..read as usize]);
                    if body.len() > 2_000_000 {
                        break;
                    }
                }
                Ok(String::from_utf8_lossy(&body).into_owned())
            })();
            unsafe {
                WinHttpCloseHandle(request);
            }
            result
        })();
        unsafe {
            WinHttpCloseHandle(connect);
        }
        result
    })();
    unsafe {
        WinHttpCloseHandle(session);
    }
    result
}
