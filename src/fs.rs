use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::ptr;

use crate::util;
use crate::win::*;
use crate::zip::{self, ZipEntry, ZipSink, ZipSource};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SortField {
    Name,
    Ext,
    Size,
    Date,
    Unsorted,
}

#[derive(Clone)]
pub struct FileItem {
    pub name: String,
    pub is_dir: bool,
    pub is_parent: bool, // ".."
    pub is_zip: bool,
    pub is_hidden: bool,
    pub is_readonly: bool,
    pub is_system: bool,
    pub is_archive: bool,
    pub size: u64,
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub min: u8,
    pub selected: bool,
    /// For virtual ZIP items, full path inside zip + optional entry index
    pub zip_path: String,
    pub zip_entry_idx: Option<usize>,
}

impl FileItem {
    pub fn date_key(&self) -> u64 {
        ((self.year as u64) << 24)
            | ((self.month as u64) << 20)
            | ((self.day as u64) << 15)
            | ((self.hour as u64) << 10)
            | (self.min as u64)
    }
}

pub struct DriveInfo {
    pub letter: char,
    pub root: String,
    pub kind_str: &'static str,
    pub label: String,
}

pub struct WinFile {
    handle: HANDLE,
    len: u64,
}

impl WinFile {
    pub fn open_read(path: &str) -> Result<Self, &'static str> {
        let w = to_wide(path);
        let h = unsafe {
            CreateFileW(
                w.as_ptr(),
                GENERIC_READ,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                ptr::null_mut(),
                OPEN_EXISTING,
                0,
                ptr::null_mut(),
            )
        };
        if h == INVALID_HANDLE_VALUE {
            return Err("Cannot open file for reading");
        }
        let mut sz = 0i64;
        unsafe {
            GetFileSizeEx(h, &mut sz);
        }
        Ok(Self {
            handle: h,
            len: sz.max(0) as u64,
        })
    }

    pub fn create_write(path: &str, overwrite: bool) -> Result<Self, &'static str> {
        let w = to_wide(path);
        let disp = if overwrite { CREATE_ALWAYS } else { CREATE_NEW };
        let h = unsafe {
            CreateFileW(
                w.as_ptr(),
                GENERIC_WRITE,
                FILE_SHARE_READ,
                ptr::null_mut(),
                disp,
                FILE_ATTRIBUTE_ARCHIVE,
                ptr::null_mut(),
            )
        };
        if h == INVALID_HANDLE_VALUE {
            return Err("Cannot create destination file");
        }
        Ok(Self { handle: h, len: 0 })
    }

    pub fn len(&self) -> u64 {
        self.len
    }

    pub fn read_at_exact(&mut self, offset: u64, buf: &mut [u8]) -> Result<usize, &'static str> {
        let mut new_pos = 0i64;
        if unsafe { SetFilePointerEx(self.handle, offset as i64, &mut new_pos, FILE_BEGIN) } == 0 {
            return Err("File seek failed");
        }
        let mut total = 0usize;
        while total < buf.len() {
            let mut read = 0u32;
            let chunk = (buf.len() - total).min(0x4000_0000) as DWORD;
            if unsafe {
                ReadFile(
                    self.handle,
                    buf[total..].as_mut_ptr(),
                    chunk,
                    &mut read,
                    ptr::null_mut(),
                )
            } == 0
            {
                return Err("File read failed");
            }
            if read == 0 {
                break;
            }
            total += read as usize;
        }
        Ok(total)
    }
}

impl Drop for WinFile {
    fn drop(&mut self) {
        if self.handle != INVALID_HANDLE_VALUE && !self.handle.is_null() {
            unsafe {
                CloseHandle(self.handle);
            }
        }
    }
}

impl ZipSource for WinFile {
    fn file_len(&self) -> u64 {
        self.len
    }
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<usize, &'static str> {
        self.read_at_exact(offset, buf)
    }
}

impl ZipSink for WinFile {
    fn write_all(&mut self, data: &[u8]) -> Result<(), &'static str> {
        let mut off = 0usize;
        while off < data.len() {
            let mut written = 0u32;
            let chunk = (data.len() - off).min(0x4000_0000) as DWORD;
            if unsafe {
                WriteFile(
                    self.handle,
                    data[off..].as_ptr(),
                    chunk,
                    &mut written,
                    ptr::null_mut(),
                )
            } == 0
            {
                return Err("File write failed");
            }
            if written == 0 {
                return Err("File write stalled");
            }
            off += written as usize;
        }
        Ok(())
    }
}

pub fn file_exists(path: &str) -> bool {
    let w = to_wide(path);
    unsafe { GetFileAttributesW(w.as_ptr()) != INVALID_FILE_ATTRIBUTES }
}

pub fn is_dir_path(path: &str) -> bool {
    let w = to_wide(path);
    let attrs = unsafe { GetFileAttributesW(w.as_ptr()) };
    attrs != INVALID_FILE_ATTRIBUTES && (attrs & FILE_ATTRIBUTE_DIRECTORY) != 0
}

pub fn get_file_attrs(path: &str) -> Option<DWORD> {
    let w = to_wide(path);
    let attrs = unsafe { GetFileAttributesW(w.as_ptr()) };
    if attrs == INVALID_FILE_ATTRIBUTES {
        None
    } else {
        Some(attrs)
    }
}

pub fn set_file_attrs(path: &str, attrs: DWORD) -> Result<(), &'static str> {
    let w = to_wide(path);
    if unsafe { SetFileAttributesW(w.as_ptr(), attrs) } == 0 {
        Err("SetFileAttributesW failed")
    } else {
        Ok(())
    }
}

pub fn ensure_dir_all(path: &str) -> Result<(), &'static str> {
    if path.is_empty() || is_dir_path(path) {
        return Ok(());
    }
    if let Some((parent, _)) = util::parent_path(path) {
        if parent != path {
            ensure_dir_all(&parent)?;
        }
    }
    let w = to_wide(path);
    if unsafe { CreateDirectoryW(w.as_ptr(), ptr::null_mut()) } == 0 && !is_dir_path(path) {
        return Err("CreateDirectoryW failed");
    }
    Ok(())
}

pub fn create_dir(path: &str) -> Result<(), &'static str> {
    ensure_dir_all(path)
}

pub fn list_drives() -> Vec<DriveInfo> {
    let mask = unsafe { GetLogicalDrives() };
    let mut out = Vec::new();
    for i in 0..26u8 {
        if (mask & (1u32 << i)) != 0 {
            let ch = (b'A' + i) as char;
            let mut root = String::with_capacity(3);
            root.push(ch);
            root.push_str(":\\");
            let wroot = to_wide(&root);
            let dtype = unsafe { GetDriveTypeW(wroot.as_ptr()) };
            let kind_str = match dtype {
                2 => "Removable",
                3 => "Fixed",
                4 => "Network",
                5 => "CD-ROM",
                6 => "RAMDisk",
                _ => "Drive",
            };
            let mut vol = [0u16; 64];
            let label = if dtype != 5
                && unsafe {
                    GetVolumeInformationW(
                        wroot.as_ptr(),
                        vol.as_mut_ptr(),
                        vol.len() as DWORD,
                        ptr::null_mut(),
                        ptr::null_mut(),
                        ptr::null_mut(),
                        ptr::null_mut(),
                        0,
                    )
                } != 0
            {
                from_wide_slice(&vol)
            } else {
                String::new()
            };
            out.push(DriveInfo {
                letter: ch,
                root,
                kind_str,
                label,
            });
        }
    }
    out
}

pub fn disk_space(path: &str) -> Option<(u64, u64)> {
    let w = to_wide(path);
    let mut avail = 0u64;
    let mut total = 0u64;
    let mut free = 0u64;
    if unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut avail, &mut total, &mut free) } != 0 {
        Some((avail, total))
    } else {
        None
    }
}

pub fn list_disk_dir(dir: &str, show_hidden: bool) -> Result<Vec<FileItem>, &'static str> {
    let mut pattern = util::normalize_dir(dir);
    if !pattern.ends_with('\\') {
        pattern.push('\\');
    }
    pattern.push('*');
    let wpat = to_wide(&pattern);

    let mut data = WIN32_FIND_DATAW::default();
    let h = unsafe { FindFirstFileW(wpat.as_ptr(), &mut data) };
    if h == INVALID_HANDLE_VALUE {
        return Err("Cannot open directory");
    }

    let mut items = Vec::new();
    let has_parent = util::parent_path(dir).is_some();
    if has_parent {
        items.push(FileItem {
            name: String::from(".."),
            is_dir: true,
            is_parent: true,
            is_zip: false,
            is_hidden: false,
            is_readonly: false,
            is_system: false,
            is_archive: false,
            size: 0,
            year: 0,
            month: 0,
            day: 0,
            hour: 0,
            min: 0,
            selected: false,
            zip_path: String::new(),
            zip_entry_idx: None,
        });
    }

    loop {
        let name = from_wide_slice(&data.cFileName);
        if name != "." && name != ".." {
            let attrs = data.dwFileAttributes;
            let is_hidden = (attrs & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM)) != 0;
            if show_hidden || !is_hidden {
                let is_dir = (attrs & FILE_ATTRIBUTE_DIRECTORY) != 0;
                let is_readonly = (attrs & FILE_ATTRIBUTE_READONLY) != 0;
                let is_system = (attrs & FILE_ATTRIBUTE_SYSTEM) != 0;
                let is_archive = (attrs & FILE_ATTRIBUTE_ARCHIVE) != 0;
                let size = ((data.nFileSizeHigh as u64) << 32) | (data.nFileSizeLow as u64);
                let (year, month, day, hour, min) = filetime_to_dos_parts(data.ftLastWriteTime);
                let is_zip = !is_dir && util::is_zip_ext(&name);
                items.push(FileItem {
                    name,
                    is_dir,
                    is_parent: false,
                    is_zip,
                    is_hidden,
                    is_readonly,
                    is_system,
                    is_archive,
                    size,
                    year,
                    month,
                    day,
                    hour,
                    min,
                    selected: false,
                    zip_path: String::new(),
                    zip_entry_idx: None,
                });
            }
        }
        if unsafe { FindNextFileW(h, &mut data) } == 0 {
            break;
        }
    }

    unsafe {
        FindClose(h);
    }
    Ok(items)
}

pub fn list_zip_dir(entries: &[ZipEntry], subpath: &str) -> Vec<FileItem> {
    let mut items = Vec::new();
    items.push(FileItem {
        name: String::from(".."),
        is_dir: true,
        is_parent: true,
        is_zip: false,
        is_hidden: false,
        is_readonly: true,
        is_system: false,
        is_archive: false,
        size: 0,
        year: 0,
        month: 0,
        day: 0,
        hour: 0,
        min: 0,
        selected: false,
        zip_path: String::new(),
        zip_entry_idx: None,
    });

    for v in zip::list_virtual_dir(entries, subpath) {
        items.push(FileItem {
            name: v.name,
            is_dir: v.is_dir,
            is_parent: false,
            is_zip: false,
            is_hidden: false,
            is_readonly: true,
            is_system: false,
            is_archive: false,
            size: v.size,
            year: v.year,
            month: v.month,
            day: v.day,
            hour: v.hour,
            min: v.min,
            selected: false,
            zip_path: v.full_path,
            zip_entry_idx: v.entry_index,
        });
    }
    items
}

pub fn sort_items(items: &mut [FileItem], field: SortField, desc: bool) {
    items.sort_by(|a, b| {
        if a.is_parent != b.is_parent {
            return if a.is_parent {
                core::cmp::Ordering::Less
            } else {
                core::cmp::Ordering::Greater
            };
        }
        if a.is_dir != b.is_dir {
            return if a.is_dir {
                core::cmp::Ordering::Less
            } else {
                core::cmp::Ordering::Greater
            };
        }
        let ord = match field {
            SortField::Name => util::cmp_ignore_case(&a.name, &b.name),
            SortField::Ext => {
                let ea = util::file_ext(&a.name);
                let eb = util::file_ext(&b.name);
                util::cmp_ignore_case(ea, eb).then_with(|| util::cmp_ignore_case(&a.name, &b.name))
            }
            SortField::Size => a
                .size
                .cmp(&b.size)
                .then_with(|| util::cmp_ignore_case(&a.name, &b.name)),
            SortField::Date => a
                .date_key()
                .cmp(&b.date_key())
                .then_with(|| util::cmp_ignore_case(&a.name, &b.name)),
            SortField::Unsorted => core::cmp::Ordering::Equal,
        };
        if desc { ord.reverse() } else { ord }
    });
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum OverwriteMode {
    Ask,
    OverwriteAll,
    SkipAll,
}

pub fn copy_disk_recursive(src: &str, dst: &str, overwrite: bool) -> Result<u64, &'static str> {
    if is_dir_path(src) {
        ensure_dir_all(dst)?;
        let mut pat = util::normalize_dir(src);
        if !pat.ends_with('\\') {
            pat.push('\\');
        }
        pat.push('*');
        let wpat = to_wide(&pat);
        let mut data = WIN32_FIND_DATAW::default();
        let h = unsafe { FindFirstFileW(wpat.as_ptr(), &mut data) };
        if h == INVALID_HANDLE_VALUE {
            return Err("Failed listing source directory");
        }
        let mut count = 0u64;
        let mut res = Ok(());
        loop {
            let name = from_wide_slice(&data.cFileName);
            if name != "." && name != ".." {
                let s_child = util::join_path(src, &name);
                let d_child = util::join_path(dst, &name);
                match copy_disk_recursive(&s_child, &d_child, overwrite) {
                    Ok(n) => count += n,
                    Err(e) => {
                        res = Err(e);
                        break;
                    }
                }
            }
            if unsafe { FindNextFileW(h, &mut data) } == 0 {
                break;
            }
        }
        unsafe {
            FindClose(h);
        }
        res?;
        Ok(count)
    } else {
        if !overwrite && file_exists(dst) {
            return Ok(0);
        }
        let ws = to_wide(src);
        let wd = to_wide(dst);
        if unsafe { CopyFileW(ws.as_ptr(), wd.as_ptr(), if overwrite { 0 } else { 1 }) } == 0 {
            return Err("CopyFileW failed");
        }
        Ok(1)
    }
}

pub fn move_disk_item(src: &str, dst: &str, overwrite: bool) -> Result<(), &'static str> {
    if !overwrite && file_exists(dst) {
        return Err("Destination exists");
    }
    let ws = to_wide(src);
    let wd = to_wide(dst);
    let flags = MOVEFILE_COPY_ALLOWED | if overwrite { MOVEFILE_REPLACE_EXISTING } else { 0 };
    if unsafe { MoveFileExW(ws.as_ptr(), wd.as_ptr(), flags) } != 0 {
        return Ok(());
    }
    // Cross-volume directory move fallback: copy + delete
    if is_dir_path(src) {
        copy_disk_recursive(src, dst, overwrite)?;
        delete_disk_recursive(src)?;
        return Ok(());
    }
    Err("MoveFileExW failed")
}

pub fn delete_disk_recursive(path: &str) -> Result<u64, &'static str> {
    let w = to_wide(path);
    let attrs = unsafe { GetFileAttributesW(w.as_ptr()) };
    if attrs == INVALID_FILE_ATTRIBUTES {
        return Err("Path not found");
    }
    if (attrs & FILE_ATTRIBUTE_READONLY) != 0 {
        unsafe {
            SetFileAttributesW(w.as_ptr(), attrs & !FILE_ATTRIBUTE_READONLY);
        }
    }

    if (attrs & FILE_ATTRIBUTE_DIRECTORY) != 0 {
        // Don't recurse into directory symlinks/junctions; just remove reparse point!
        if (attrs & FILE_ATTRIBUTE_REPARSE_POINT) == 0 {
            let mut pat = util::normalize_dir(path);
            if !pat.ends_with('\\') {
                pat.push('\\');
            }
            pat.push('*');
            let wpat = to_wide(&pat);
            let mut data = WIN32_FIND_DATAW::default();
            let h = unsafe { FindFirstFileW(wpat.as_ptr(), &mut data) };
            if h != INVALID_HANDLE_VALUE {
                let mut err: Option<&'static str> = None;
                let mut count = 0u64;
                loop {
                    let name = from_wide_slice(&data.cFileName);
                    if name != "." && name != ".." {
                        let child = util::join_path(path, &name);
                        match delete_disk_recursive(&child) {
                            Ok(n) => count += n,
                            Err(e) => {
                                err = Some(e);
                                break;
                            }
                        }
                    }
                    if unsafe { FindNextFileW(h, &mut data) } == 0 {
                        break;
                    }
                }
                unsafe {
                    FindClose(h);
                }
                if let Some(e) = err {
                    return Err(e);
                }
                if unsafe { RemoveDirectoryW(w.as_ptr()) } == 0 {
                    return Err("RemoveDirectoryW failed");
                }
                return Ok(count + 1);
            }
        }
        if unsafe { RemoveDirectoryW(w.as_ptr()) } == 0 {
            return Err("RemoveDirectoryW failed");
        }
        Ok(1)
    } else {
        if unsafe { DeleteFileW(w.as_ptr()) } == 0 {
            return Err("DeleteFileW failed");
        }
        Ok(1)
    }
}

/// Extract a list of matching entries from an open ZIP file into `dst_dir`.
/// `rel_base` is the virtual directory inside the zip currently viewed (e.g. `""` or `"sub"`).
/// `target_prefixes` are full zip paths (files or directories) to extract; if empty, extracts everything!
pub fn extract_from_zip(
    zip_file_path: &str,
    entries: &[ZipEntry],
    rel_base: &str,
    target_items: &[(&str, bool)], // (zip_full_path, is_dir)
    dst_dir: &str,
    overwrite: bool,
) -> Result<u64, &'static str> {
    let mut zf = WinFile::open_read(zip_file_path)?;
    ensure_dir_all(dst_dir)?;
    let mut count = 0u64;
    let base_prefix = rel_base.trim_matches('/');

    for e in entries {
        let should_extract = if target_items.is_empty() {
            true
        } else {
            target_items.iter().any(|&(tp, is_dir)| {
                if is_dir {
                    e.name == tp
                        || (e.name.len() > tp.len()
                            && e.name.starts_with(tp)
                            && e.name.as_bytes()[tp.len()] == b'/')
                } else {
                    e.name == tp
                }
            })
        };
        if !should_extract {
            continue;
        }

        let rel = if base_prefix.is_empty() {
            e.name.as_str()
        } else if let Some(rest) = e.name.strip_prefix(base_prefix) {
            rest.trim_start_matches('/')
        } else {
            e.name.as_str()
        };
        if rel.is_empty() {
            continue;
        }

        // Convert '/' -> '\' and block path traversal (`..`)
        let mut out_path = String::from(util::normalize_dir(dst_dir));
        for seg in rel.split('/') {
            if seg.is_empty() || seg == "." || seg == ".." {
                continue;
            }
            if !out_path.ends_with('\\') {
                out_path.push('\\');
            }
            out_path.push_str(seg);
        }

        if e.is_dir {
            ensure_dir_all(&out_path)?;
        } else {
            if let Some((parent, _)) = util::parent_path(&out_path) {
                ensure_dir_all(&parent)?;
            }
            if !overwrite && file_exists(&out_path) {
                continue;
            }
            let mut out_file = WinFile::create_write(&out_path, true)?;
            zip::extract_entry(&mut zf, e, &mut out_file)?;
            count += 1;
        }
    }
    Ok(count)
}

pub fn pack_to_zip(
    src_dir: &str,
    items: &[(&str, bool)], // (item_name, is_dir)
    dst_zip: &str,
) -> Result<u64, &'static str> {
    if let Some((parent, _)) = util::parent_path(dst_zip) {
        ensure_dir_all(&parent)?;
    }
    let out_file = WinFile::create_write(dst_zip, true)?;
    let mut zw = zip::ZipWriter::new(out_file);
    let mut count = 0u64;

    for &(name, is_dir) in items {
        let full = util::join_path(src_dir, name);
        if is_dir {
            pack_dir_walk(&full, name, &mut zw, &mut count)?;
        } else {
            pack_single_file(&full, name, &mut zw)?;
            count += 1;
        }
    }
    zw.finish()?;
    Ok(count)
}

fn pack_single_file(
    disk_path: &str,
    zip_rel: &str,
    zw: &mut zip::ZipWriter<WinFile>,
) -> Result<(), &'static str> {
    let mut f = WinFile::open_read(disk_path)?;
    let sz = f.len();
    if sz > 128 * 1024 * 1024 {
        return Err("File too large (>128 MB) to compress in memory");
    }
    let mut data = vec![0u8; sz as usize];
    let n = f.read_at_exact(0, &mut data)?;
    data.truncate(n);
    let st = local_time_now();
    let (mt, md) = zip::dos_from_parts(st.wYear, st.wMonth as u8, st.wDay as u8, st.wHour as u8, st.wMinute as u8);
    zw.add_entry(zip_rel, false, &data, mt, md)
}

fn pack_dir_walk(
    disk_dir: &str,
    zip_prefix: &str,
    zw: &mut zip::ZipWriter<WinFile>,
    count: &mut u64,
) -> Result<(), &'static str> {
    let st = local_time_now();
    let (mt, md) = zip::dos_from_parts(st.wYear, st.wMonth as u8, st.wDay as u8, st.wHour as u8, st.wMinute as u8);
    zw.add_entry(zip_prefix, true, &[], mt, md)?;

    let mut pat = util::normalize_dir(disk_dir);
    if !pat.ends_with('\\') {
        pat.push('\\');
    }
    pat.push('*');
    let wpat = to_wide(&pat);
    let mut data = WIN32_FIND_DATAW::default();
    let h = unsafe { FindFirstFileW(wpat.as_ptr(), &mut data) };
    if h == INVALID_HANDLE_VALUE {
        return Ok(());
    }
    let mut res = Ok(());
    loop {
        let name = from_wide_slice(&data.cFileName);
        if name != "." && name != ".." {
            let child_disk = util::join_path(disk_dir, &name);
            let mut child_zip = String::from(zip_prefix);
            child_zip.push('/');
            child_zip.push_str(&name);
            let is_dir = (data.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY) != 0;
            let is_reparse = (data.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT) != 0;
            if is_dir && !is_reparse {
                if let Err(e) = pack_dir_walk(&child_disk, &child_zip, zw, count) {
                    res = Err(e);
                    break;
                }
            } else if !is_dir {
                if let Err(e) = pack_single_file(&child_disk, &child_zip, zw) {
                    res = Err(e);
                    break;
                }
                *count += 1;
            }
        }
        if unsafe { FindNextFileW(h, &mut data) } == 0 {
            break;
        }
    }
    unsafe {
        FindClose(h);
    }
    res
}

pub fn extract_zip_entry_to_vec(
    zip_file_path: &str,
    entry: &ZipEntry,
    max_bytes: usize,
) -> Result<Vec<u8>, &'static str> {
    if entry.uncomp_size > max_bytes as u64 {
        return Err("File inside ZIP too large to preview in memory");
    }
    let mut zf = WinFile::open_read(zip_file_path)?;
    let mut out = Vec::with_capacity(entry.uncomp_size as usize);
    zip::extract_entry(&mut zf, entry, &mut out)?;
    Ok(out)
}

pub fn read_disk_file_chunk(path: &str, offset: u64, max_len: usize) -> Result<(Vec<u8>, u64), &'static str> {
    let mut f = WinFile::open_read(path)?;
    let total = f.len();
    let to_read = (total.saturating_sub(offset) as usize).min(max_len);
    let mut buf = vec![0u8; to_read];
    let n = f.read_at_exact(offset, &mut buf)?;
    buf.truncate(n);
    Ok((buf, total))
}

pub fn write_disk_file(path: &str, data: &[u8]) -> Result<(), &'static str> {
    let mut f = WinFile::create_write(path, true)?;
    f.write_all(data)
}

pub struct SearchHit {
    pub dir: String,
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
}

pub fn search_files(
    root: &str,
    name_query: &str,
    content_query: &str,
    max_hits: usize,
) -> Vec<SearchHit> {
    let pat = name_query.trim();
    let has_wild = pat.contains('*') || pat.contains('?');
    let mut norm_pat = String::new();
    if pat.is_empty() {
        norm_pat.push('*');
    } else if has_wild {
        norm_pat.push_str(pat);
    } else {
        norm_pat.push('*');
        norm_pat.push_str(pat);
        norm_pat.push('*');
    }
    let content_low = content_query.trim().to_ascii_lowercase();
    let mut hits = Vec::new();
    search_walk(
        &util::normalize_dir(root),
        &norm_pat,
        content_low.as_bytes(),
        max_hits,
        &mut hits,
    );
    hits
}

fn search_walk(
    dir: &str,
    pat: &str,
    content_low: &[u8],
    max_hits: usize,
    hits: &mut Vec<SearchHit>,
) {
    if hits.len() >= max_hits {
        return;
    }
    let mut find_pat = util::normalize_dir(dir);
    if !find_pat.ends_with('\\') {
        find_pat.push('\\');
    }
    find_pat.push('*');
    let wpat = to_wide(&find_pat);
    let mut data = WIN32_FIND_DATAW::default();
    let h = unsafe { FindFirstFileW(wpat.as_ptr(), &mut data) };
    if h == INVALID_HANDLE_VALUE {
        return;
    }
    let mut subdirs = Vec::new();
    loop {
        if hits.len() >= max_hits {
            break;
        }
        let name = from_wide_slice(&data.cFileName);
        if name != "." && name != ".." {
            let attrs = data.dwFileAttributes;
            let is_dir = (attrs & FILE_ATTRIBUTE_DIRECTORY) != 0;
            let is_reparse = (attrs & FILE_ATTRIBUTE_REPARSE_POINT) != 0;
            let size = ((data.nFileSizeHigh as u64) << 32) | (data.nFileSizeLow as u64);

            if util::wildcard_match(pat, &name) {
                let matched = if content_low.is_empty() {
                    true
                } else if is_dir {
                    false
                } else {
                    let full = util::join_path(dir, &name);
                    file_contains_icase(&full, content_low)
                };
                if matched {
                    hits.push(SearchHit {
                        dir: String::from(dir),
                        name: name.clone(),
                        is_dir,
                        size,
                    });
                }
            }
            if is_dir && !is_reparse {
                subdirs.push(util::join_path(dir, &name));
            }
        }
        if unsafe { FindNextFileW(h, &mut data) } == 0 {
            break;
        }
    }
    unsafe {
        FindClose(h);
    }
    for sub in subdirs {
        if hits.len() >= max_hits {
            break;
        }
        search_walk(&sub, pat, content_low, max_hits, hits);
    }
}

fn file_contains_icase(path: &str, needle_low: &[u8]) -> bool {
    if needle_low.is_empty() {
        return true;
    }
    let mut f = match WinFile::open_read(path) {
        Ok(f) => f,
        Err(_) => return false,
    };
    let len = f.len().min(4 * 1024 * 1024) as usize;
    if len < needle_low.len() {
        return false;
    }
    let mut buf = vec![0u8; len];
    let n = match f.read_at_exact(0, &mut buf) {
        Ok(n) => n,
        Err(_) => return false,
    };
    buf.truncate(n);
    if buf.len() < needle_low.len() {
        return false;
    }
    for w in buf.windows(needle_low.len()) {
        let mut ok = true;
        for (i, &nb) in needle_low.iter().enumerate() {
            if w[i].to_ascii_lowercase() != nb {
                ok = false;
                break;
            }
        }
        if ok {
            return true;
        }
    }
    false
}

pub fn shell_open(path: &str, dir: &str) {
    let op = to_wide("open");
    let wp = to_wide(path);
    let wd = to_wide(dir);
    unsafe {
        ShellExecuteW(
            ptr::null_mut(),
            op.as_ptr(),
            wp.as_ptr(),
            ptr::null(),
            wd.as_ptr(),
            1, // SW_SHOWNORMAL
        );
    }
}

pub fn run_external_wait(cmd_line: &str, dir: &str) -> Result<(), &'static str> {
    let mut cmd = to_wide(cmd_line);
    let wd = to_wide(dir);
    let si = STARTUPINFOW {
        cb: core::mem::size_of::<STARTUPINFOW>() as DWORD,
        lpReserved: ptr::null_mut(),
        lpDesktop: ptr::null_mut(),
        lpTitle: ptr::null_mut(),
        dwX: 0,
        dwY: 0,
        dwXSize: 0,
        dwYSize: 0,
        dwXCountChars: 0,
        dwYCountChars: 0,
        dwFillAttribute: 0,
        dwFlags: 0,
        wShowWindow: 0,
        cbReserved2: 0,
        lpReserved2: ptr::null_mut(),
        hStdInput: ptr::null_mut(),
        hStdOutput: ptr::null_mut(),
        hStdError: ptr::null_mut(),
    };
    let mut pi = PROCESS_INFORMATION::default();
    let ok = unsafe {
        CreateProcessW(
            ptr::null(),
            cmd.as_mut_ptr(),
            ptr::null_mut(),
            ptr::null_mut(),
            1,
            0,
            ptr::null_mut(),
            wd.as_ptr(),
            &si,
            &mut pi,
        )
    };
    if ok == 0 {
        return Err("Failed to launch process");
    }
    unsafe {
        WaitForSingleObject(pi.hProcess, INFINITE);
        CloseHandle(pi.hProcess);
        CloseHandle(pi.hThread);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_disk_ops_and_real_powershell_zip() {
        let base = std::env::temp_dir().join("rcommander_test_suite");
        let _ = std::fs::remove_dir_all(&base);
        let src_dir = base.join("src");
        let sub_dir = src_dir.join("nested");
        std::fs::create_dir_all(&sub_dir).unwrap();

        // Create repetitive text to trigger dynamic Huffman deflate in .NET ZipArchive
        let big_text = "Rcommander total commander zip deflate test line 1234567890!\r\n".repeat(200);
        std::fs::write(src_dir.join("hello.txt"), b"Hello Rcommander").unwrap();
        std::fs::write(sub_dir.join("big.txt"), big_text.as_bytes()).unwrap();

        let src_str = src_dir.to_string_lossy().into_owned();
        let copy_dir = base.join("copied");
        let copy_str = copy_dir.to_string_lossy().into_owned();
        let moved_dir = base.join("moved");
        let moved_str = moved_dir.to_string_lossy().into_owned();

        // Test recursive copy, list, move, delete
        let copied_count = copy_disk_recursive(&src_str, &copy_str, true).unwrap();
        assert_eq!(copied_count, 2);
        let listed = list_disk_dir(&copy_str, true).unwrap();
        assert!(listed.iter().any(|x| x.name == "hello.txt"));
        assert!(listed.iter().any(|x| x.is_dir && x.name == "nested"));

        move_disk_item(&copy_str, &moved_str, true).unwrap();
        assert!(!file_exists(&copy_str));
        assert!(file_exists(&moved_dir.join("nested").join("big.txt").to_string_lossy()));

        // Create real ZIP archive via PowerShell Compress-Archive (dynamic Huffman deflate)
        let zip_path = base.join("archive.zip");
        let zip_str = zip_path.to_string_lossy().into_owned();
        let status = std::process::Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                &format!(
                    "Compress-Archive -Path '{}\\*' -DestinationPath '{}' -Force",
                    src_str, zip_str
                ),
            ])
            .status()
            .unwrap();
        assert!(status.success());

        // Parse & list virtual ZIP directory
        let mut zf = WinFile::open_read(&zip_str).unwrap();
        let entries = zip::parse_central_directory(&mut zf).unwrap();
        drop(zf);
        assert!(entries.len() >= 2);

        let vroot = list_zip_dir(&entries, "");
        assert!(vroot.iter().any(|x| x.name == "hello.txt" && !x.is_dir));
        assert!(vroot.iter().any(|x| x.name == "nested" && x.is_dir));

        // Extract single nested folder out of ZIP
        let out_sub = base.join("out_sub");
        let extracted = extract_from_zip(
            &zip_str,
            &entries,
            "",
            &[("nested", true)],
            &out_sub.to_string_lossy(),
            true,
        )
        .unwrap();
        assert_eq!(extracted, 1);
        let extracted_bytes = std::fs::read(out_sub.join("nested").join("big.txt")).unwrap();
        assert_eq!(extracted_bytes, big_text.as_bytes());

        // Extract entire ZIP
        let out_all = base.join("out_all");
        let extracted_all = extract_from_zip(
            &zip_str,
            &entries,
            "",
            &[],
            &out_all.to_string_lossy(),
            true,
        )
        .unwrap();
        assert_eq!(extracted_all, 2);
        assert_eq!(
            std::fs::read(out_all.join("hello.txt")).unwrap(),
            b"Hello Rcommander"
        );

        let hello_path = src_dir.join("hello.txt").to_string_lossy().into_owned();
        let orig_attrs = get_file_attrs(&hello_path).unwrap();
        set_file_attrs(&hello_path, orig_attrs | FILE_ATTRIBUTE_READONLY).unwrap();
        assert_ne!(get_file_attrs(&hello_path).unwrap() & FILE_ATTRIBUTE_READONLY, 0);
        set_file_attrs(&hello_path, orig_attrs & !FILE_ATTRIBUTE_READONLY).unwrap();

        let hits_name = search_files(&src_str, "big", "", 50);
        assert_eq!(hits_name.len(), 1);
        assert_eq!(hits_name[0].name, "big.txt");

        let hits_content = search_files(&src_str, "*.txt", "Rcommander", 50);
        assert_eq!(hits_content.len(), 2);

        // Test internal pack_to_zip + verify with Windows PowerShell Expand-Archive
        let packed_zip = base.join("our_packed.zip");
        let packed_str = packed_zip.to_string_lossy().into_owned();
        let packed_cnt = pack_to_zip(
            &src_str,
            &[("hello.txt", false), ("nested", true)],
            &packed_str,
        )
        .unwrap();
        assert_eq!(packed_cnt, 2);

        let win_expanded = base.join("win_expanded");
        let exp_st = std::process::Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                &format!(
                    "Expand-Archive -Path '{}' -DestinationPath '{}' -Force",
                    packed_str,
                    win_expanded.to_string_lossy()
                ),
            ])
            .status()
            .unwrap();
        assert!(exp_st.success());
        assert_eq!(
            std::fs::read(win_expanded.join("hello.txt")).unwrap(),
            b"Hello Rcommander"
        );
        assert_eq!(
            std::fs::read(win_expanded.join("nested").join("big.txt")).unwrap(),
            big_text.as_bytes()
        );

        // Cleanup via our own recursive deleter
        delete_disk_recursive(&base.to_string_lossy()).unwrap();
        assert!(!file_exists(&base.to_string_lossy()));
    }
}
