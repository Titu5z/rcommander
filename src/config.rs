use alloc::string::String;
use alloc::vec;
use core::ptr;

use crate::fs::{self, WinFile};
use crate::lang::Lang;
use crate::theme::ThemeId;
use crate::util;
use crate::win::*;
use crate::zip::ZipSink;

pub struct AppConfig {
    pub theme: ThemeId,
    pub lang: Lang,
    pub left_path: String,
    pub left_cursor: String,
    pub right_path: String,
    pub right_cursor: String,
    pub active: usize,
    pub show_hidden: bool,
}

impl AppConfig {
    pub fn default_with_dir(dir: &str) -> Self {
        Self {
            theme: ThemeId::Nord,
            lang: if is_system_hungarian() {
                Lang::Hu
            } else {
                Lang::En
            },
            left_path: String::from(dir),
            left_cursor: String::new(),
            right_path: String::from(dir),
            right_cursor: String::new(),
            active: 0,
            show_hidden: true,
        }
    }
}

fn config_file_paths() -> (String, Option<String>) {
    let mut buf = [0u16; 512];
    let len = unsafe { GetModuleFileNameW(ptr::null_mut(), buf.as_mut_ptr(), buf.len() as DWORD) };
    let exe_ini = if len > 0 {
        let exe_path = from_wide_slice(&buf[..len as usize]);
        if let Some((dir, _)) = util::parent_path(&exe_path) {
            util::join_path(&dir, "rcommander.ini")
        } else {
            String::from("rcommander.ini")
        }
    } else {
        String::from("rcommander.ini")
    };

    let fallback = get_env("LOCALAPPDATA").map(|d| util::join_path(&d, "rcommander.ini"));
    (exe_ini, fallback)
}

pub fn load_config(default_dir: &str) -> AppConfig {
    let mut cfg = AppConfig::default_with_dir(default_dir);
    let (primary, fallback) = config_file_paths();

    let raw = match read_small_text(&primary) {
        Some(s) => s,
        None => match fallback.as_deref().and_then(read_small_text) {
            Some(s) => s,
            None => return cfg,
        },
    };

    for line in raw.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some(eq) = line.find('=') {
            let k = line[..eq].trim();
            let v = line[eq + 1..].trim();
            match k {
                "theme" => {
                    if let Some(t) = ThemeId::from_name(v) {
                        cfg.theme = t;
                    }
                }
                "lang" => {
                    if let Some(l) = Lang::from_code(v) {
                        cfg.lang = l;
                    }
                }
                "left_path" => {
                    if !v.is_empty() && fs::is_dir_path(v) {
                        cfg.left_path = util::normalize_dir(v);
                    }
                }
                "left_cursor" => cfg.left_cursor = String::from(v),
                "right_path" => {
                    if !v.is_empty() && fs::is_dir_path(v) {
                        cfg.right_path = util::normalize_dir(v);
                    }
                }
                "right_cursor" => cfg.right_cursor = String::from(v),
                "active" => cfg.active = if v == "1" { 1 } else { 0 },
                "show_hidden" => cfg.show_hidden = v != "0",
                _ => {}
            }
        }
    }
    cfg
}

pub fn save_config(cfg: &AppConfig) {
    let mut out = String::with_capacity(256);
    out.push_str("theme=");
    out.push_str(cfg.theme.name());
    out.push_str("\r\nlang=");
    out.push_str(cfg.lang.code());
    out.push_str("\r\nleft_path=");
    out.push_str(&cfg.left_path);
    out.push_str("\r\nleft_cursor=");
    out.push_str(&cfg.left_cursor);
    out.push_str("\r\nright_path=");
    out.push_str(&cfg.right_path);
    out.push_str("\r\nright_cursor=");
    out.push_str(&cfg.right_cursor);
    out.push_str("\r\nactive=");
    out.push(if cfg.active == 1 { '1' } else { '0' });
    out.push_str("\r\nshow_hidden=");
    out.push(if cfg.show_hidden { '1' } else { '0' });
    out.push_str("\r\n");

    let (primary, fallback) = config_file_paths();
    if let Ok(mut f) = WinFile::create_write(&primary, true) {
        if f.write_all(out.as_bytes()).is_ok() {
            return;
        }
    }
    if let Some(fb) = fallback {
        if let Ok(mut f) = WinFile::create_write(&fb, true) {
            let _ = f.write_all(out.as_bytes());
        }
    }
}

fn read_small_text(path: &str) -> Option<String> {
    let mut f = WinFile::open_read(path).ok()?;
    let len = f.len().min(65536) as usize;
    let mut buf = vec![0u8; len];
    let n = f.read_at_exact(0, &mut buf).ok()?;
    buf.truncate(n);
    String::from_utf8(buf).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_theme_roundtrip() {
        for t in ThemeId::ALL {
            assert_eq!(ThemeId::from_name(t.name()), Some(t));
        }
    }
}
