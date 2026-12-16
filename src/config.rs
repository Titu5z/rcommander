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
    let (primary, fallback) = config_file_paths();
    let raw = match read_small_text(&primary) {
        Some(s) => s,
        None => match fallback.as_deref().and_then(read_small_text) {
            Some(s) => s,
            None => return AppConfig::default_with_dir(default_dir),
        },
    };
    parse_config_str(default_dir, &raw)
}

pub fn parse_config_str(default_dir: &str, raw: &str) -> AppConfig {
    let mut cfg = AppConfig::default_with_dir(default_dir);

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

pub fn serialize_config(cfg: &AppConfig) -> String {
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
    out
}

pub fn save_config(cfg: &AppConfig) {
    let out = serialize_config(cfg);

    let (primary, fallback) = config_file_paths();
    if let Ok(mut f) = WinFile::create_write(&primary, true) {
        let _ = f.write_all(out.as_bytes());
    }
    if let Some(fb) = fallback {
        if !util::eq_ignore_ascii_case(&fb, &primary) {
            if let Ok(mut f) = WinFile::create_write(&fb, true) {
                let _ = f.write_all(out.as_bytes());
            }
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

    #[test]
    fn test_config_disk_roundtrip() {
        let dir = std::env::temp_dir().join("rcommander_cfg_test");
        let left_d = dir.join("bal_mappa");
        let right_d = dir.join("jobb_mappa");
        std::fs::create_dir_all(&left_d).unwrap();
        std::fs::create_dir_all(&right_d).unwrap();

        let cfg = AppConfig {
            theme: ThemeId::Vampire,
            lang: Lang::Hu,
            left_path: left_d.to_string_lossy().into_owned(),
            left_cursor: String::from("test.md"),
            right_path: right_d.to_string_lossy().into_owned(),
            right_cursor: String::from("kep.png"),
            active: 1,
            show_hidden: false,
        };
        let ini_path = dir.join("test_rcommander.ini");
        let ini_str = ini_path.to_string_lossy().into_owned();
        let text = serialize_config(&cfg);
        fs::write_disk_file(&ini_str, text.as_bytes()).unwrap();
        let loaded_raw = read_small_text(&ini_str).unwrap();
        let loaded = parse_config_str("C:\\", &loaded_raw);

        assert_eq!(loaded.theme, ThemeId::Vampire);
        assert_eq!(loaded.lang, Lang::Hu);
        assert_eq!(loaded.left_path, cfg.left_path);
        assert_eq!(loaded.left_cursor, "test.md");
        assert_eq!(loaded.right_path, cfg.right_path);
        assert_eq!(loaded.right_cursor, "kep.png");
        assert_eq!(loaded.active, 1);
        assert!(!loaded.show_hidden);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
