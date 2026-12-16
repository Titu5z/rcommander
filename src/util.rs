use alloc::string::String;

/// Format byte size into compact human-readable form (e.g. `14.2M`, `980K`, `512 B`)
/// or exact comma-less/spaced number for Total Commander columns.
pub fn format_size_col(size: u64, is_dir: bool) -> String {
    if is_dir {
        return String::from("<DIR>");
    }
    if size < 10_000 {
        return fmt_u64(size);
    }
    if size < 10_000 * 1024 {
        let mut s = fmt_u64(size / 1024);
        s.push('K');
        return s;
    }
    if size < 10_000 * 1024 * 1024 {
        let mut s = fmt_u64(size / (1024 * 1024));
        s.push('M');
        return s;
    }
    let mut s = fmt_u64(size / (1024 * 1024 * 1024));
    s.push('G');
    s
}

pub fn format_size_human(size: u64) -> String {
    if size < 1024 {
        let mut s = fmt_u64(size);
        s.push_str(" B");
        return s;
    }
    let units = ["KB", "MB", "GB", "TB"];
    let mut val = size * 10;
    let mut u = 0;
    while val >= 10240 && u + 1 < units.len() {
        val /= 1024;
        u += 1;
    }
    val /= 1024; // wait: let's compute tenths cleanly
    let _ = val;
    let mut divisor = 1024u64;
    let mut idx = 0usize;
    while size / divisor >= 1024 && idx + 1 < units.len() {
        divisor *= 1024;
        idx += 1;
    }
    let whole = size / divisor;
    let frac = ((size % divisor) * 10) / divisor;
    let mut s = fmt_u64(whole);
    s.push('.');
    s.push((b'0' + frac as u8) as char);
    s.push(' ');
    s.push_str(units[idx]);
    s
}

pub fn fmt_u64(mut n: u64) -> String {
    if n == 0 {
        return String::from("0");
    }
    let mut buf = [0u8; 20];
    let mut i = buf.len();
    while n > 0 {
        i -= 1;
        buf[i] = b'0' + (n % 10) as u8;
        n /= 10;
    }
    // SAFETY: buf[i..] contains only ASCII digits
    unsafe { String::from_utf8_unchecked(buf[i..].to_vec()) }
}

pub fn fmt_date_hm(year: u16, month: u8, day: u8, hour: u8, min: u8) -> String {
    let mut s = String::with_capacity(16);
    push_pad(&mut s, year as u64, 4);
    s.push('-');
    push_pad(&mut s, month as u64, 2);
    s.push('-');
    push_pad(&mut s, day as u64, 2);
    s.push(' ');
    push_pad(&mut s, hour as u64, 2);
    s.push(':');
    push_pad(&mut s, min as u64, 2);
    s
}

fn push_pad(s: &mut String, mut val: u64, width: usize) {
    let mut buf = [b'0'; 8];
    let w = width.min(8);
    for i in (0..w).rev() {
        buf[i] = b'0' + (val % 10) as u8;
        val /= 10;
    }
    for &b in &buf[..w] {
        s.push(b as char);
    }
}

/// Join a Windows base directory and child component cleanly.
pub fn join_path(base: &str, child: &str) -> String {
    let mut out = String::with_capacity(base.len() + child.len() + 2);
    out.push_str(base.trim_end_matches(['\\', '/']));
    if out.len() == 2 && out.as_bytes()[1] == b':' {
        out.push('\\');
    } else if !out.ends_with('\\') {
        out.push('\\');
    }
    out.push_str(child.trim_start_matches(['\\', '/']));
    out
}

/// Parent directory of a Windows path, returning `None` if already at drive root (`C:\`) or UNC root.
pub fn parent_path(path: &str) -> Option<(String, String)> {
    let trimmed = path.trim_end_matches(['\\', '/']);
    // Drive root like "C:"
    if trimmed.len() == 2 && trimmed.as_bytes()[1] == b':' {
        return None;
    }
    if let Some(pos) = trimmed.rfind(['\\', '/']) {
        let leaf = String::from(&trimmed[pos + 1..]);
        let mut parent = String::from(&trimmed[..pos]);
        if parent.len() == 2 && parent.as_bytes()[1] == b':' {
            parent.push('\\');
        } else if parent.is_empty() {
            parent.push('\\');
        }
        Some((parent, leaf))
    } else {
        None
    }
}

/// Normalize path so drive roots end with `\`, non-roots do not end with `\`.
pub fn normalize_dir(path: &str) -> String {
    let trimmed = path.trim_end_matches(['\\', '/']);
    if trimmed.len() == 2 && trimmed.as_bytes()[1] == b':' {
        let mut s = String::from(trimmed);
        s.push('\\');
        s
    } else if trimmed.is_empty() {
        String::from("\\")
    } else {
        String::from(trimmed)
    }
}

pub fn file_ext(name: &str) -> &str {
    if name == ".." || name == "." {
        return "";
    }
    match name.rfind('.') {
        Some(pos) if pos > 0 => &name[pos + 1..],
        _ => "",
    }
}

pub fn eq_ignore_ascii_case(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

pub fn cmp_ignore_case(a: &str, b: &str) -> core::cmp::Ordering {
    let mut ia = a.chars();
    let mut ib = b.chars();
    loop {
        match (ia.next(), ib.next()) {
            (None, None) => return core::cmp::Ordering::Equal,
            (None, Some(_)) => return core::cmp::Ordering::Less,
            (Some(_), None) => return core::cmp::Ordering::Greater,
            (Some(ca), Some(cb)) => {
                let la = ca.to_ascii_lowercase();
                let lb = cb.to_ascii_lowercase();
                if la != lb {
                    return la.cmp(&lb);
                }
            }
        }
    }
}

pub fn starts_with_ignore_case(haystack: &str, needle: &str) -> bool {
    let mut ih = haystack.chars();
    for cn in needle.chars() {
        match ih.next() {
            Some(ch) if ch.to_ascii_lowercase() == cn.to_ascii_lowercase() => {}
            _ => return false,
        }
    }
    true
}

/// Glob wildcard matcher supporting `*` and `?` (case-insensitive ASCII).
pub fn wildcard_match(pattern: &str, text: &str) -> bool {
    let p = pattern.as_bytes();
    let t = text.as_bytes();
    let (mut pi, mut ti) = (0usize, 0usize);
    let (mut star_p, mut star_t) = (usize::MAX, 0usize);

    while ti < t.len() {
        if pi < p.len() && (p[pi] == b'?' || p[pi].to_ascii_lowercase() == t[ti].to_ascii_lowercase()) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == b'*' {
            star_p = pi;
            star_t = ti;
            pi += 1;
        } else if star_p != usize::MAX {
            pi = star_p + 1;
            star_t += 1;
            ti = star_t;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == b'*' {
        pi += 1;
    }
    pi == p.len()
}

pub fn is_zip_ext(name: &str) -> bool {
    let ext = file_ext(name);
    ext.eq_ignore_ascii_case("zip")
}

pub fn is_text_ext(name: &str) -> bool {
    const TEXT_EXTS: &[&str] = &[
        "txt", "md", "markdown", "nfo", "diz", "log", "ini", "cfg", "conf", "toml", "json",
        "yaml", "yml", "xml", "csv", "tsv", "rs", "c", "h", "cpp", "hpp", "cc", "py", "js", "ts",
        "jsx", "tsx", "html", "htm", "css", "sql", "sh", "rc", "env", "inf", "reg", "asm", "s",
        "gitignore", "gitattributes",
    ];
    let ext = file_ext(name);
    if !ext.is_empty() {
        return TEXT_EXTS.iter().any(|&e| ext.eq_ignore_ascii_case(e));
    }
    const TEXT_NAMES: &[&str] = &["readme", "license", "changelog", "makefile", "dockerfile"];
    TEXT_NAMES.iter().any(|&n| name.eq_ignore_ascii_case(n))
}

/// Truncate or pad string to exact display column count (UTF-8 char count).
pub fn truncate_left_ellipsis(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        return String::from(s);
    }
    if max_chars <= 3 {
        return s.chars().take(max_chars).collect();
    }
    let skip = count - (max_chars - 3);
    let mut out = String::from("...");
    for ch in s.chars().skip(skip) {
        out.push(ch);
    }
    out
}

pub fn truncate_right_ellipsis(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        return String::from(s);
    }
    if max_chars <= 1 {
        return s.chars().take(max_chars).collect();
    }
    let mut out: String = s.chars().take(max_chars - 1).collect();
    out.push('~');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_paths_and_wildcards() {
        assert_eq!(join_path("C:\\", "foo"), "C:\\foo");
        assert_eq!(join_path("C:\\bar", "baz"), "C:\\bar\\baz");
        assert_eq!(parent_path("C:\\"), None);
        assert_eq!(
            parent_path("C:\\Users\\Admin"),
            Some((String::from("C:\\Users"), String::from("Admin")))
        );
        assert_eq!(
            parent_path("C:\\Users"),
            Some((String::from("C:\\"), String::from("Users")))
        );
        assert!(wildcard_match("*.txt", "HELLO.TXT"));
        assert!(wildcard_match("a?c.*", "AbC.zip"));
        assert!(!wildcard_match("*.rs", "main.txt"));
        assert_eq!(format_size_col(0, true), "<DIR>");
        assert_eq!(format_size_col(512, false), "512");
        assert_eq!(format_size_col(20480, false), "20K");
        assert!(is_text_ext("README.md"));
        assert!(is_text_ext("info.nfo"));
        assert!(is_text_ext("notes.txt"));
        assert!(!is_text_ext("rcommander.exe"));
    }
}

