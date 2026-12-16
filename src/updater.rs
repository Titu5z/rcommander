use alloc::string::String;
use alloc::vec::Vec;
use core::ffi::c_void;
use core::ptr;
use core::sync::atomic::{AtomicU8, Ordering};

use crate::fs;
use crate::win::*;

pub const GITHUB_API_URL: &str = "https://api.github.com/repos/Titu5z/rcommander/releases/latest";

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ReleaseInfo {
    pub tag: String,
    pub download_url: String,
    pub is_newer: bool,
}

struct BgSlot(core::cell::UnsafeCell<Option<Result<ReleaseInfo, &'static str>>>);
unsafe impl Sync for BgSlot {}

// 0 = Idle, 1 = Checking in background, 2 = Result ready
static BG_STATE: AtomicU8 = AtomicU8::new(0);
static BG_RESULT: BgSlot = BgSlot(core::cell::UnsafeCell::new(None));

pub fn cleanup_old_exe() {
    if let Some(exe) = current_exe_path() {
        let mut old = exe;
        old.push_str(".old");
        if fs::file_exists(&old) {
            let w = to_wide(&old);
            unsafe {
                DeleteFileW(w.as_ptr());
            }
        }
    }
}

pub fn start_background_check() {
    if BG_STATE
        .compare_exchange(0, 1, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }
    unsafe extern "system" fn worker(_param: *mut c_void) -> DWORD {
        let res = check_latest_release();
        unsafe {
            *BG_RESULT.0.get() = Some(res);
        }
        BG_STATE.store(2, Ordering::Release);
        0
    }
    let mut tid = 0u32;
    let h = unsafe { CreateThread(ptr::null_mut(), 0, worker, ptr::null_mut(), 0, &mut tid) };
    if h.is_null() {
        BG_STATE.store(0, Ordering::Release);
    } else {
        unsafe {
            CloseHandle(h);
        }
    }
}

pub fn poll_background_check() -> Option<Result<ReleaseInfo, &'static str>> {
    if BG_STATE.load(Ordering::Acquire) == 2 {
        let res = unsafe { (*BG_RESULT.0.get()).take() };
        BG_STATE.store(0, Ordering::Release);
        res
    } else {
        None
    }
}

pub fn parse_semver(tag: &str) -> (u32, u32, u32) {
    let t = tag.trim().trim_start_matches(['v', 'V']);
    let mut parts = [0u32; 3];
    let mut idx = 0usize;
    for seg in t.split('.') {
        if idx >= 3 {
            break;
        }
        let digits: String = seg.chars().take_while(|c| c.is_ascii_digit()).collect();
        let mut v = 0u32;
        for b in digits.as_bytes() {
            v = v.saturating_mul(10).saturating_add((b - b'0') as u32);
        }
        parts[idx] = v;
        idx += 1;
    }
    (parts[0], parts[1], parts[2])
}

pub fn is_newer_version(current_ver: &str, remote_tag: &str) -> bool {
    parse_semver(remote_tag) > parse_semver(current_ver)
}

pub fn parse_https_url(url: &str) -> Option<(&str, &str)> {
    let rest = url.strip_prefix("https://")?;
    match rest.find('/') {
        Some(pos) => Some((&rest[..pos], &rest[pos..])),
        None => Some((rest, "/")),
    }
}

pub fn parse_github_release_json(json: &str) -> Result<ReleaseInfo, &'static str> {
    let tag = extract_json_str(json, "\"tag_name\"").ok_or("Missing tag_name in release JSON")?;
    let mut dl = String::new();

    // Find asset browser_download_url ending with rcommander.exe
    let mut search_from = 0usize;
    while let Some(pos) = json[search_from..].find("\"browser_download_url\"") {
        let abs = search_from + pos;
        if let Some(val) = extract_json_str(&json[abs..], "\"browser_download_url\"") {
            if val.ends_with(".exe") {
                dl = val;
                break;
            }
        }
        search_from = abs + 22;
    }
    if dl.is_empty() {
        return Err("Release asset rcommander.exe not found");
    }
    let is_newer = is_newer_version(env!("CARGO_PKG_VERSION"), &tag);
    Ok(ReleaseInfo {
        tag,
        download_url: dl,
        is_newer,
    })
}

fn extract_json_str(haystack: &str, key: &str) -> Option<String> {
    let kpos = haystack.find(key)?;
    let after_key = &haystack[kpos + key.len()..];
    let colon = after_key.find(':')?;
    let after_colon = after_key[colon + 1..].trim_start();
    if !after_colon.starts_with('"') {
        return None;
    }
    let mut out = String::new();
    let mut esc = false;
    for ch in after_colon[1..].chars() {
        if esc {
            out.push(ch);
            esc = false;
        } else if ch == '\\' {
            esc = true;
        } else if ch == '"' {
            return Some(out);
        } else {
            out.push(ch);
        }
    }
    None
}

pub fn check_latest_release() -> Result<ReleaseInfo, &'static str> {
    let bytes = http_get_bytes(GITHUB_API_URL, 512 * 1024)?;
    let json = core::str::from_utf8(&bytes).map_err(|_| "Invalid UTF-8 from GitHub API")?;
    parse_github_release_json(json)
}

/// Downloads `url`, replaces the currently running executable safely on Windows, and returns `exe_path`.
pub fn download_and_replace_self(url: &str) -> Result<String, &'static str> {
    let exe_path = current_exe_path().ok_or("Cannot determine executable path")?;
    let bytes = http_get_bytes(url, 16 * 1024 * 1024)?;
    if bytes.len() < 8192 || bytes[0..2] != *b"MZ" {
        return Err("Downloaded file is not a valid Windows executable");
    }

    let mut new_path = exe_path.clone();
    new_path.push_str(".new");
    let mut old_path = exe_path.clone();
    old_path.push_str(".old");

    fs::write_disk_file(&new_path, &bytes)?;

    let w_exe = to_wide(&exe_path);
    let w_old = to_wide(&old_path);
    let w_new = to_wide(&new_path);

    unsafe {
        DeleteFileW(w_old.as_ptr());
        if MoveFileExW(w_exe.as_ptr(), w_old.as_ptr(), MOVEFILE_REPLACE_EXISTING) == 0 {
            let _ = DeleteFileW(w_new.as_ptr());
            return Err("Cannot rename running executable");
        }
        if MoveFileExW(w_new.as_ptr(), w_exe.as_ptr(), MOVEFILE_REPLACE_EXISTING) == 0 {
            // Rollback
            let _ = MoveFileExW(w_old.as_ptr(), w_exe.as_ptr(), MOVEFILE_REPLACE_EXISTING);
            return Err("Cannot install new executable");
        }
    }
    Ok(exe_path)
}

fn http_get_bytes(url: &str, max_bytes: usize) -> Result<Vec<u8>, &'static str> {
    let (host, path) = parse_https_url(url).ok_or("Invalid HTTPS URL")?;

    let hmod = unsafe { LoadLibraryA(b"winhttp.dll\0".as_ptr()) };
    if hmod.is_null() {
        return Err("winhttp.dll unavailable");
    }

    type HINTERNET = HANDLE;
    type OpenFn = unsafe extern "system" fn(*const WCHAR, DWORD, *const WCHAR, *const WCHAR, DWORD) -> HINTERNET;
    type ConnectFn = unsafe extern "system" fn(HINTERNET, *const WCHAR, WORD, DWORD) -> HINTERNET;
    type OpenReqFn = unsafe extern "system" fn(HINTERNET, *const WCHAR, *const WCHAR, *const WCHAR, *const WCHAR, *const *const WCHAR, DWORD) -> HINTERNET;
    type SetOptFn = unsafe extern "system" fn(HINTERNET, DWORD, *const c_void, DWORD) -> BOOL;
    type SendReqFn = unsafe extern "system" fn(HINTERNET, *const WCHAR, DWORD, *const c_void, DWORD, DWORD, usize) -> BOOL;
    type RecvRespFn = unsafe extern "system" fn(HINTERNET, *mut c_void) -> BOOL;
    type QueryHdrFn = unsafe extern "system" fn(HINTERNET, DWORD, *const WCHAR, *mut c_void, *mut DWORD, *mut DWORD) -> BOOL;
    type ReadDataFn = unsafe extern "system" fn(HINTERNET, *mut u8, DWORD, *mut DWORD) -> BOOL;
    type CloseFn = unsafe extern "system" fn(HINTERNET) -> BOOL;

    let res = unsafe {
        let p_open = GetProcAddress(hmod, b"WinHttpOpen\0".as_ptr());
        let p_conn = GetProcAddress(hmod, b"WinHttpConnect\0".as_ptr());
        let p_req = GetProcAddress(hmod, b"WinHttpOpenRequest\0".as_ptr());
        let p_opt = GetProcAddress(hmod, b"WinHttpSetOption\0".as_ptr());
        let p_send = GetProcAddress(hmod, b"WinHttpSendRequest\0".as_ptr());
        let p_recv = GetProcAddress(hmod, b"WinHttpReceiveResponse\0".as_ptr());
        let p_qhdr = GetProcAddress(hmod, b"WinHttpQueryHeaders\0".as_ptr());
        let p_read = GetProcAddress(hmod, b"WinHttpReadData\0".as_ptr());
        let p_close = GetProcAddress(hmod, b"WinHttpCloseHandle\0".as_ptr());

        if p_open.is_null()
            || p_conn.is_null()
            || p_req.is_null()
            || p_send.is_null()
            || p_recv.is_null()
            || p_read.is_null()
            || p_close.is_null()
        {
            FreeLibrary(hmod);
            return Err("Missing WinHTTP entrypoints");
        }

        let winhttp_open: OpenFn = core::mem::transmute(p_open);
        let winhttp_connect: ConnectFn = core::mem::transmute(p_conn);
        let winhttp_open_req: OpenReqFn = core::mem::transmute(p_req);
        let winhttp_set_opt: Option<SetOptFn> = if p_opt.is_null() { None } else { Some(core::mem::transmute(p_opt)) };
        let winhttp_send: SendReqFn = core::mem::transmute(p_send);
        let winhttp_recv: RecvRespFn = core::mem::transmute(p_recv);
        let winhttp_qhdr: Option<QueryHdrFn> = if p_qhdr.is_null() { None } else { Some(core::mem::transmute(p_qhdr)) };
        let winhttp_read: ReadDataFn = core::mem::transmute(p_read);
        let winhttp_close: CloseFn = core::mem::transmute(p_close);

        let ua = to_wide(concat!("Rcommander/", env!("CARGO_PKG_VERSION")));
        let h_sess = winhttp_open(ua.as_ptr(), 0, ptr::null(), ptr::null(), 0);
        if h_sess.is_null() {
            FreeLibrary(hmod);
            return Err("WinHttpOpen failed");
        }

        let whost = to_wide(host);
        let h_conn = winhttp_connect(h_sess, whost.as_ptr(), 443, 0);
        if h_conn.is_null() {
            winhttp_close(h_sess);
            FreeLibrary(hmod);
            return Err("WinHttpConnect failed");
        }

        let wverb = to_wide("GET");
        let wpath = to_wide(path);
        const WINHTTP_FLAG_SECURE: DWORD = 0x0080_0000;
        let h_req = winhttp_open_req(
            h_conn,
            wverb.as_ptr(),
            wpath.as_ptr(),
            ptr::null(),
            ptr::null(),
            ptr::null(),
            WINHTTP_FLAG_SECURE,
        );
        if h_req.is_null() {
            winhttp_close(h_conn);
            winhttp_close(h_sess);
            FreeLibrary(hmod);
            return Err("WinHttpOpenRequest failed");
        }

        if let Some(set_opt) = winhttp_set_opt {
            // WINHTTP_OPTION_REDIRECT_POLICY = 88, WINHTTP_OPTION_REDIRECT_POLICY_ALWAYS = 2
            let policy: DWORD = 2;
            set_opt(h_req, 88, &policy as *const DWORD as *const c_void, 4);
        }

        let hdrs = to_wide("Accept: application/vnd.github+json\r\n");
        let sent = winhttp_send(h_req, hdrs.as_ptr(), u32::MAX, ptr::null(), 0, 0, 0);
        if sent == 0 || winhttp_recv(h_req, ptr::null_mut()) == 0 {
            winhttp_close(h_req);
            winhttp_close(h_conn);
            winhttp_close(h_sess);
            FreeLibrary(hmod);
            return Err("HTTPS request failed (offline or blocked)");
        }

        if let Some(qhdr) = winhttp_qhdr {
            let mut status_code: DWORD = 0;
            let mut sz: DWORD = 4;
            // WINHTTP_QUERY_STATUS_CODE (19) | WINHTTP_QUERY_FLAG_NUMBER (0x20000000)
            if qhdr(
                h_req,
                19 | 0x2000_0000,
                ptr::null(),
                &mut status_code as *mut DWORD as *mut c_void,
                &mut sz,
                ptr::null_mut(),
            ) != 0
                && status_code >= 400
            {
                winhttp_close(h_req);
                winhttp_close(h_conn);
                winhttp_close(h_sess);
                FreeLibrary(hmod);
                return Err("GitHub returned HTTP error status");
            }
        }

        let mut body = Vec::new();
        let mut chunk = [0u8; 16384];
        loop {
            let mut got: DWORD = 0;
            if winhttp_read(h_req, chunk.as_mut_ptr(), chunk.len() as DWORD, &mut got) == 0 {
                winhttp_close(h_req);
                winhttp_close(h_conn);
                winhttp_close(h_sess);
                FreeLibrary(hmod);
                return Err("Failed reading HTTPS response");
            }
            if got == 0 {
                break;
            }
            if body.len() + (got as usize) > max_bytes {
                winhttp_close(h_req);
                winhttp_close(h_conn);
                winhttp_close(h_sess);
                FreeLibrary(hmod);
                return Err("Downloaded payload exceeds size limit");
            }
            body.extend_from_slice(&chunk[..got as usize]);
        }

        winhttp_close(h_req);
        winhttp_close(h_conn);
        winhttp_close(h_sess);
        Ok(body)
    };

    unsafe { FreeLibrary(hmod) };
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_semver_and_github_json_parse() {
        assert_eq!(parse_semver("v0.5.0"), (0, 5, 0));
        assert!(is_newer_version("0.5.0", "v0.6.0"));
        assert!(is_newer_version("0.5.0", "v1.0.0"));
        assert!(!is_newer_version("0.6.0", "v0.6.0"));
        assert!(!is_newer_version("0.6.0", "v0.5.9"));

        let sample = r#"{"tag_name":"v9.9.9","assets":[{"name":"rcommander.exe","browser_download_url":"https://github.com/Titu5z/rcommander/releases/download/v9.9.9/rcommander.exe"}]}"#;
        let info = parse_github_release_json(sample).unwrap();
        assert_eq!(info.tag, "v9.9.9");
        assert!(info.is_newer);
        assert_eq!(
            info.download_url,
            "https://github.com/Titu5z/rcommander/releases/download/v9.9.9/rcommander.exe"
        );
    }
}
