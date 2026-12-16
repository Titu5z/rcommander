use alloc::string::String;
use alloc::vec::Vec;

use crate::config::{self, AppConfig};
use crate::fs::{self, DriveInfo, FileItem, SearchHit, SortField, WinFile};
use crate::img::{self, ImageData};
use crate::lang::{Lang, Strings};
use crate::sysinfo::SystemSnapshot;
use crate::theme::{Rgb, StyleId, ThemeId};
use crate::tui::{Event, Screen};
use crate::updater::{self, ReleaseInfo};
use crate::util;
use crate::win::*;
use crate::zip::{self, ZipEntry};

#[derive(Clone)]
pub struct ZipContext {
    pub zip_file: String,
    pub entries: Vec<ZipEntry>,
    pub subpath: String,
}

pub struct Pane {
    pub path: String,
    pub zip: Option<ZipContext>,
    pub items: Vec<FileItem>,
    pub cursor: usize,
    pub scroll: usize,
    pub sort: SortField,
    pub sort_desc: bool,
    pub show_hidden: bool,
    pub free_bytes: u64,
    pub total_bytes: u64,
}

impl Pane {
    pub fn new(path: String, show_hidden: bool, initial_cursor: Option<&str>) -> Self {
        let mut p = Self {
            path: util::normalize_dir(&path),
            zip: None,
            items: Vec::new(),
            cursor: 0,
            scroll: 0,
            sort: SortField::Name,
            sort_desc: false,
            show_hidden,
            free_bytes: 0,
            total_bytes: 0,
        };
        p.refresh(initial_cursor);
        p
    }

    pub fn display_path(&self) -> String {
        if let Some(ref z) = self.zip {
            if z.subpath.is_empty() {
                z.zip_file.clone()
            } else {
                let mut s = z.zip_file.clone();
                s.push('\\');
                for ch in z.subpath.chars() {
                    s.push(if ch == '/' { '\\' } else { ch });
                }
                s
            }
        } else {
            self.path.clone()
        }
    }

    pub fn saved_disk_pos(&self) -> (String, String) {
        if let Some(ref z) = self.zip {
            if let Some((parent, leaf)) = util::parent_path(&z.zip_file) {
                return (parent, leaf);
            }
        }
        let cur = self
            .items
            .get(self.cursor)
            .filter(|it| !it.is_parent)
            .map(|it| it.name.clone())
            .unwrap_or_default();
        (self.path.clone(), cur)
    }

    pub fn refresh(&mut self, select_name: Option<&str>) {
        if let Some(ref z) = self.zip {
            self.items = fs::list_zip_dir(&z.entries, &z.subpath);
        } else {
            match fs::list_disk_dir(&self.path, self.show_hidden) {
                Ok(items) => self.items = items,
                Err(_) => {
                    self.items = Vec::new();
                    if util::parent_path(&self.path).is_some() {
                        self.items.push(FileItem {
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
                }
            }
            if let Some((free, total)) = fs::disk_space(&self.path) {
                self.free_bytes = free;
                self.total_bytes = total;
            }
        }
        fs::sort_items(&mut self.items, self.sort, self.sort_desc);
        if let Some(target) = select_name.filter(|s| !s.is_empty()) {
            if let Some(pos) = self
                .items
                .iter()
                .position(|x| util::eq_ignore_ascii_case(&x.name, target))
            {
                self.cursor = pos;
            } else {
                self.cursor = 0;
            }
        } else if self.cursor >= self.items.len() {
            self.cursor = self.items.len().saturating_sub(1);
        }
    }

    pub fn ensure_visible(&mut self, list_rows: usize) {
        if list_rows == 0 || self.items.is_empty() {
            self.scroll = 0;
            return;
        }
        if self.cursor < self.scroll {
            self.scroll = self.cursor;
        } else if self.cursor >= self.scroll + list_rows {
            self.scroll = self.cursor - list_rows + 1;
        }
        let max_scroll = self.items.len().saturating_sub(list_rows);
        if self.scroll > max_scroll {
            self.scroll = max_scroll;
        }
    }

    pub fn selected_count_and_bytes(&self) -> (usize, u64) {
        let mut cnt = 0usize;
        let mut bytes = 0u64;
        for it in &self.items {
            if it.selected && !it.is_parent {
                cnt += 1;
                bytes += it.size;
            }
        }
        (cnt, bytes)
    }

    pub fn action_indices(&self) -> Vec<usize> {
        let mut v = Vec::new();
        for (i, it) in self.items.iter().enumerate() {
            if it.selected && !it.is_parent {
                v.push(i);
            }
        }
        if v.is_empty() {
            if let Some(it) = self.items.get(self.cursor) {
                if !it.is_parent {
                    v.push(self.cursor);
                }
            }
        }
        v
    }

    pub fn clear_selection(&mut self) {
        for it in &mut self.items {
            it.selected = false;
        }
    }
}

#[derive(Clone, Copy)]
enum MenuAction {
    SearchFiles,
    RenameAttr,
    View,
    Edit,
    NewFile,
    Copy,
    Move,
    MkDir,
    Delete,
    PackZip,
    ExtractZip,
    Quit,
    SelectPattern,
    DeselectPattern,
    InvertSelection,
    SelectAll,
    SortName,
    SortExt,
    SortDate,
    SortSize,
    SortUnsorted,
    ToggleHidden,
    SwapPanels,
    SetTheme(ThemeId),
    ToggleLang,
    DriveLeft,
    DriveRight,
    ShowHelp,
    ShowFetch,
    CheckUpdates,
    ShowAbout,
}

const ACTIONS_FILES: [MenuAction; 12] = [
    MenuAction::SearchFiles,
    MenuAction::RenameAttr,
    MenuAction::View,
    MenuAction::Edit,
    MenuAction::NewFile,
    MenuAction::Copy,
    MenuAction::Move,
    MenuAction::MkDir,
    MenuAction::Delete,
    MenuAction::PackZip,
    MenuAction::ExtractZip,
    MenuAction::Quit,
];
const ACTIONS_MARK: [MenuAction; 4] = [
    MenuAction::SelectPattern,
    MenuAction::DeselectPattern,
    MenuAction::InvertSelection,
    MenuAction::SelectAll,
];
const ACTIONS_SORT: [MenuAction; 7] = [
    MenuAction::SortName,
    MenuAction::SortExt,
    MenuAction::SortDate,
    MenuAction::SortSize,
    MenuAction::SortUnsorted,
    MenuAction::ToggleHidden,
    MenuAction::SwapPanels,
];
const ACTIONS_SETTINGS: [MenuAction; 8] = [
    MenuAction::SetTheme(ThemeId::Classic),
    MenuAction::SetTheme(ThemeId::Nord),
    MenuAction::SetTheme(ThemeId::Vampire),
    MenuAction::SetTheme(ThemeId::Synthwave),
    MenuAction::SetTheme(ThemeId::Gruvbox),
    MenuAction::ToggleLang,
    MenuAction::DriveLeft,
    MenuAction::DriveRight,
];
const ACTIONS_HELP: [MenuAction; 4] = [
    MenuAction::ShowHelp,
    MenuAction::ShowFetch,
    MenuAction::CheckUpdates,
    MenuAction::ShowAbout,
];

fn menu_header_spans(tr: &Strings) -> [(i16, i16); 5] {
    let mut out = [(0i16, 0i16); 5];
    let mut x = 1i16;
    for i in 0..5 {
        let w = tr.menu_labels[i].chars().count() as i16;
        out[i] = (x, w);
        x += w;
    }
    out
}

fn menu_entries(
    tr: &'static Strings,
    menu_idx: usize,
) -> (&'static [&'static str], &'static [MenuAction]) {
    match menu_idx {
        0 => (&tr.m_files, &ACTIONS_FILES),
        1 => (&tr.m_mark, &ACTIONS_MARK),
        2 => (&tr.m_sort, &ACTIONS_SORT),
        3 => (&tr.m_settings, &ACTIONS_SETTINGS),
        _ => (&tr.m_help, &ACTIONS_HELP),
    }
}

enum Modal {
    None,
    Menu {
        top_idx: usize,
        sub_idx: usize,
    },
    About,
    Fetch(FetchModalState),
    Update(UpdateModalState),
    Help,
    Drives {
        pane_idx: usize,
        drives: Vec<DriveInfo>,
        cursor: usize,
    },
    Input {
        kind: InputKind,
        title: String,
        prompt: String,
        value: String,
        cursor: usize,
    },
    RenameAttr {
        orig_names: Vec<String>,
        new_name: String,
        name_cursor: usize,
        readonly: bool,
        hidden: bool,
        system: bool,
        archive: bool,
        focus: usize,
    },
    Search(SearchState),
    Confirm {
        kind: ConfirmKind,
        title: String,
        message: String,
        danger: bool,
    },
    Viewer(ViewerState),
    ImageViewer(ImageViewerState),
    Editor(EditorState),
}

#[derive(Clone, Copy)]
enum InputKind {
    Copy,
    Move,
    MkDir,
    NewFile,
    PackZip,
    ExtractZip,
    SelectPattern(bool),
}

#[derive(Clone)]
enum ConfirmKind {
    Delete,
    OverwriteCopy { dst_root: String, from_zip: bool },
    OverwriteMove { dst_root: String },
}

struct FetchModalState {
    snap: SystemSnapshot,
    scroll: usize,
}

enum UpdateStatus {
    Checking,
    Ready(ReleaseInfo),
    Error(&'static str),
}

struct UpdateModalState {
    state: UpdateStatus,
}

struct SearchState {
    root: String,
    name_query: String,
    name_cursor: usize,
    text_query: String,
    text_cursor: usize,
    focus: usize, // 0 = name, 1 = text, 2 = results list
    hits: Vec<SearchHit>,
    cursor: usize,
    scroll: usize,
    searched: bool,
}

struct ImageViewerState {
    title: String,
    raw_bytes: Vec<u8>,
    img: ImageData,
    zoom_pct: u32, // 0 = fit-to-screen, else 25..400
    pan_x: i32,
    pan_y: i32,
}

struct EditorState {
    path: String,
    lines: Vec<String>,
    crlf: bool,
    cur_line: usize,
    cur_col: usize,
    scroll_line: usize,
    scroll_col: usize,
    dirty: bool,
    save_prompt: bool,
    searching: bool,
    search_input: String,
    search_query: String,
}

impl EditorState {
    fn from_bytes(path: String, bytes: &[u8]) -> Self {
        let crlf = bytes.windows(2).any(|w| w == b"\r\n");
        let text = String::from_utf8_lossy(bytes);
        let mut lines: Vec<String> = Vec::new();
        for l in text.split('\n') {
            let clean = l.strip_suffix('\r').unwrap_or(l);
            lines.push(String::from(clean));
        }
        if lines.is_empty() {
            lines.push(String::new());
        }
        Self {
            path,
            lines,
            crlf,
            cur_line: 0,
            cur_col: 0,
            scroll_line: 0,
            scroll_col: 0,
            dirty: false,
            save_prompt: false,
            searching: false,
            search_input: String::new(),
            search_query: String::new(),
        }
    }

    fn to_bytes(&self) -> Vec<u8> {
        let sep = if self.crlf { "\r\n" } else { "\n" };
        let mut out = Vec::new();
        for (i, line) in self.lines.iter().enumerate() {
            if i > 0 {
                out.extend_from_slice(sep.as_bytes());
            }
            out.extend_from_slice(line.as_bytes());
        }
        out
    }

    fn ensure_visible(&mut self, rows: usize, cols: usize) {
        if self.cur_line < self.scroll_line {
            self.scroll_line = self.cur_line;
        } else if rows > 0 && self.cur_line >= self.scroll_line + rows {
            self.scroll_line = self.cur_line - rows + 1;
        }
        if self.cur_col < self.scroll_col {
            self.scroll_col = self.cur_col;
        } else if cols > 0 && self.cur_col >= self.scroll_col + cols {
            self.scroll_col = self.cur_col - cols + 1;
        }
    }
}

struct ViewerState {
    title: String,
    total_size: u64,
    data: Vec<u8>,
    lines: Vec<(usize, usize)>,
    scroll_line: usize,
    scroll_col: usize,
    hex_mode: bool,
    wrap: bool,
    search_query: String,
    searching: bool,
    search_input: String,
}

impl ViewerState {
    fn from_bytes(title: String, total_size: u64, data: Vec<u8>) -> Self {
        let mut st = Self {
            title,
            total_size,
            data,
            lines: Vec::new(),
            scroll_line: 0,
            scroll_col: 0,
            hex_mode: false,
            wrap: false,
            search_query: String::new(),
            searching: false,
            search_input: String::new(),
        };
        let check_len = st.data.len().min(1024);
        if st.data[..check_len].contains(&0) {
            st.hex_mode = true;
        }
        st.rebuild_lines(80);
        st
    }

    fn rebuild_lines(&mut self, view_cols: usize) {
        self.lines.clear();
        if self.hex_mode {
            let mut off = 0usize;
            while off < self.data.len() {
                let end = (off + 16).min(self.data.len());
                self.lines.push((off, end));
                off = end;
            }
            if self.lines.is_empty() {
                self.lines.push((0, 0));
            }
            return;
        }
        let mut start = 0usize;
        let max_w = view_cols.max(20);
        let bytes = &self.data;
        let mut i = 0usize;
        let mut col = 0usize;
        while i < bytes.len() {
            let b = bytes[i];
            if b == b'\n' {
                let end = if i > start && bytes[i - 1] == b'\r' {
                    i - 1
                } else {
                    i
                };
                self.lines.push((start, end));
                i += 1;
                start = i;
                col = 0;
                continue;
            }
            if self.wrap && col >= max_w {
                self.lines.push((start, i));
                start = i;
                col = 0;
            }
            if (b & 0xC0) != 0x80 {
                col += 1;
            }
            i += 1;
        }
        if start < bytes.len() || self.lines.is_empty() {
            self.lines.push((start, bytes.len()));
        }
    }
}

pub struct App {
    pub screen: Screen,
    pub panes: [Pane; 2],
    pub active: usize,
    pub lang: Lang,
    pub status: String,
    pub quick_search: String,
    modal: Modal,
    running: bool,
    state_dirty: bool,
    latest_release: Option<ReleaseInfo>,
    last_check_tick: u64,
}

impl App {
    pub fn new(start_dir: String) -> Result<Self, &'static str> {
        install_ctrl_handler();
        updater::cleanup_old_exe();
        updater::start_background_check();
        let cfg = config::load_config(&start_dir);
        let screen = Screen::init(cfg.theme)?;
        set_title("Rcommander");
        let left = Pane::new(cfg.left_path, cfg.show_hidden, Some(&cfg.left_cursor));
        let right = Pane::new(cfg.right_path, cfg.show_hidden, Some(&cfg.right_cursor));
        let status = String::from(cfg.lang.strings().status_default);
        Ok(Self {
            screen,
            panes: [left, right],
            active: cfg.active.min(1),
            lang: cfg.lang,
            status,
            quick_search: String::new(),
            modal: Modal::About,
            running: true,
            state_dirty: false,
            latest_release: None,
            last_check_tick: unsafe { GetTickCount64() },
        })
    }

    #[inline]
    fn tr(&self) -> &'static Strings {
        self.lang.strings()
    }

    pub fn run(&mut self) {
        let mut need_draw = true;
        let mut last_sec = 255u16;
        while self.running && !EXIT_REQUESTED.load(core::sync::atomic::Ordering::SeqCst) {
            if need_draw {
                self.draw();
                last_sec = local_time_now().wSecond;
                need_draw = false;
            }
            match self.screen.read_event() {
                Some(Event::Tick) => {
                    if EXIT_REQUESTED.load(core::sync::atomic::Ordering::SeqCst) {
                        break;
                    }
                    if self.state_dirty {
                        self.save_state();
                        self.state_dirty = false;
                    }
                    self.handle_event(Event::Tick);
                    let now_sec = local_time_now().wSecond;
                    if now_sec != last_sec {
                        need_draw = true;
                    }
                }
                Some(ev) => {
                    self.handle_event(ev);
                    self.state_dirty = true;
                    need_draw = true;
                }
                None => break,
            }
        }
        self.save_state();
    }

    fn save_state(&self) {
        let (left_path, left_cursor) = self.panes[0].saved_disk_pos();
        let (right_path, right_cursor) = self.panes[1].saved_disk_pos();
        let cfg = AppConfig {
            theme: self.screen.theme,
            lang: self.lang,
            left_path,
            left_cursor,
            right_path,
            right_cursor,
            active: self.active,
            show_hidden: self.panes[0].show_hidden,
        };
        config::save_config(&cfg);
    }

    fn pane_list_rows(&self) -> usize {
        (self.screen.height as usize).saturating_sub(6).max(1)
    }

    fn draw(&mut self) {
        self.screen.refresh_size();
        let w = self.screen.width;
        let h = self.screen.height;
        self.screen.clear(StyleId::PanelNormal);

        self.draw_menu_bar(w);

        let left_w = w / 2;
        let right_w = w - left_w;
        let panel_y = 1i16;
        let panel_h = (h - 3).max(4);
        let list_rows = self.pane_list_rows();

        self.panes[0].ensure_visible(list_rows);
        self.panes[1].ensure_visible(list_rows);

        self.draw_pane(0, 0, panel_y, left_w, panel_h);
        self.draw_pane(1, left_w, panel_y, right_w, panel_h);

        let tr = self.tr();
        let status_y = h - 2;
        if !self.quick_search.is_empty() {
            let mut qs = String::from(tr.search_prefix);
            qs.push_str(&self.quick_search);
            self.screen
                .draw_text_padded(0, status_y, w, &qs, StyleId::StatusBar);
        } else {
            let mut line = self.status.clone();
            if let Some(it) = self.panes[self.active]
                .items
                .get(self.panes[self.active].cursor)
            {
                if !it.is_parent {
                    line.push_str("  [");
                    line.push(if it.is_readonly { 'R' } else { '-' });
                    line.push(if it.is_hidden { 'H' } else { '-' });
                    line.push(if it.is_system { 'S' } else { '-' });
                    line.push(if it.is_archive { 'A' } else { '-' });
                    line.push(']');
                }
            }
            self.screen
                .draw_text_padded(0, status_y, w, &line, StyleId::CmdBar);
        }

        self.draw_fkey_bar(h - 1, w);
        self.draw_modal();

        self.screen.present();
    }

    fn draw_menu_bar(&mut self, w: i16) {
        let tr = self.tr();
        let spans = menu_header_spans(tr);
        self.screen.fill_rect(0, 0, w, 1, ' ', StyleId::MenuBar);
        let active_top = match self.modal {
            Modal::Menu { top_idx, .. } => Some(top_idx),
            _ => None,
        };
        for i in 0..5 {
            let st = if active_top == Some(i) {
                StyleId::MenuItemActive
            } else {
                StyleId::MenuBar
            };
            self.screen
                .draw_text(spans[i].0, 0, spans[i].1, tr.menu_labels[i], st);
        }

        // Right-aligned update notice + live date/clock + theme/lang badge
        let st = local_time_now();
        let mut right_str = String::with_capacity(48);
        let upd_badge_len = if let Some(ref rel) = self.latest_release {
            if rel.is_newer {
                let mut b = String::from("[↑");
                b.push_str(&rel.tag);
                b.push_str("] ");
                let len = b.chars().count() as i16;
                right_str.push_str(&b);
                len
            } else {
                0
            }
        } else {
            0
        };
        if w >= 90 {
            right_str.push_str(&util::fmt_date_hm(
                st.wYear,
                st.wMonth as u8,
                st.wDay as u8,
                st.wHour as u8,
                st.wMinute as u8,
            ));
            right_str.push(':');
            push_2d(&mut right_str, st.wSecond as u8);
            right_str.push_str("  ");
        } else if w >= 66 {
            push_2d(&mut right_str, st.wHour as u8);
            right_str.push(':');
            push_2d(&mut right_str, st.wMinute as u8);
            right_str.push(' ');
        }
        let clock_end = right_str.chars().count() as i16;
        right_str.push('[');
        right_str.push_str(self.screen.theme.name());
        right_str.push('|');
        right_str.push_str(self.lang.code());
        right_str.push_str("] ");
        let total_w = right_str.chars().count() as i16;
        let menu_end = spans[4].0 + spans[4].1;
        if w > menu_end + total_w + 1 {
            let rx = w - total_w;
            let chars: Vec<char> = right_str.chars().collect();
            for (ci, &ch) in chars.iter().enumerate() {
                let cx = rx + ci as i16;
                let st_id = if (ci as i16) < upd_badge_len {
                    StyleId::MenuItemActive
                } else if (ci as i16) >= clock_end {
                    StyleId::MenuHotkey
                } else {
                    StyleId::MenuBar
                };
                self.screen.set_cell(cx, 0, ch, st_id);
            }
        }
    }

    fn draw_pane(&mut self, idx: usize, x: i16, y: i16, w: i16, h: i16) {
        let tr = self.tr();
        let is_active = self.active == idx;
        let border_style = if is_active {
            StyleId::BorderActive
        } else {
            StyleId::BorderInactive
        };
        self.screen.draw_box(x, y, w, h, is_active, border_style);

        let inner_w = (w - 4).max(4) as usize;
        let raw_path = self.panes[idx].display_path();
        let disp_path = util::truncate_left_ellipsis(&raw_path, inner_w);
        let title_style = if is_active {
            StyleId::TitleActive
        } else {
            StyleId::TitleInactive
        };
        let mut title = String::with_capacity(disp_path.len() + 2);
        title.push(' ');
        title.push_str(&disp_path);
        title.push(' ');
        self.screen.draw_text(x + 2, y, w - 4, &title, title_style);

        let list_w = (w - 2).max(1);
        let show_date = list_w >= 40;
        let date_w: i16 = if show_date { 16 } else { 0 };
        let size_w: i16 = if list_w >= 24 { 8 } else { 0 };
        let name_w = (list_w
            - size_w
            - date_w
            - if show_date {
                2
            } else if size_w > 0 {
                1
            } else {
                0
            })
        .max(4);

        let hdr_y = y + 1;
        let sort_arrow = if self.panes[idx].sort_desc { "v" } else { "^" };
        let mut hdr_name = String::from(if self.panes[idx].sort == SortField::Ext {
            tr.col_name_ext
        } else {
            tr.col_name
        });
        if self.panes[idx].sort == SortField::Name || self.panes[idx].sort == SortField::Ext {
            hdr_name.push_str(sort_arrow);
        }
        self.screen
            .draw_text_padded(x + 1, hdr_y, name_w, &hdr_name, StyleId::HeaderCol);

        let mut col_x = x + 1 + name_w;
        if size_w > 0 {
            self.screen.set_cell(col_x, hdr_y, '│', border_style);
            col_x += 1;
            let mut hs = String::from(tr.col_size);
            if self.panes[idx].sort == SortField::Size {
                hs.push_str(sort_arrow);
            }
            self.screen
                .draw_text_right(col_x, hdr_y, size_w, &hs, StyleId::HeaderCol);
            col_x += size_w;
        }
        if show_date {
            self.screen.set_cell(col_x, hdr_y, '│', border_style);
            col_x += 1;
            let mut hd = String::from(tr.col_date);
            if self.panes[idx].sort == SortField::Date {
                hd.push_str(sort_arrow);
            }
            self.screen
                .draw_text_padded(col_x, hdr_y, date_w, &hd, StyleId::HeaderCol);
        }

        let rows = (h - 3).max(0) as usize;
        let pane = &self.panes[idx];
        for r in 0..rows {
            let item_idx = pane.scroll + r;
            let ry = y + 2 + r as i16;
            if item_idx >= pane.items.len() {
                let mut cx = x + 1 + name_w;
                if size_w > 0 {
                    self.screen.set_cell(cx, ry, '│', border_style);
                    cx += 1 + size_w;
                }
                if show_date {
                    self.screen.set_cell(cx, ry, '│', border_style);
                }
                continue;
            }
            let it = &pane.items[item_idx];
            let is_cur = item_idx == pane.cursor;
            let row_style = if is_cur {
                if is_active {
                    if it.selected {
                        StyleId::CursorSelected
                    } else {
                        StyleId::CursorActive
                    }
                } else {
                    StyleId::CursorInactive
                }
            } else if it.selected {
                StyleId::PanelSelected
            } else if it.is_dir {
                StyleId::PanelDir
            } else if it.is_zip {
                StyleId::PanelZip
            } else if it.is_hidden {
                StyleId::PanelHidden
            } else {
                let ext = util::file_ext(&it.name);
                if ext.eq_ignore_ascii_case("exe")
                    || ext.eq_ignore_ascii_case("bat")
                    || ext.eq_ignore_ascii_case("cmd")
                    || ext.eq_ignore_ascii_case("ps1")
                {
                    StyleId::PanelExe
                } else {
                    StyleId::PanelNormal
                }
            };

            let mut disp_name = String::with_capacity(it.name.len() + 2);
            if it.selected {
                disp_name.push('*');
            }
            if it.is_dir && !it.is_parent {
                disp_name.push('[');
                disp_name.push_str(&it.name);
                disp_name.push(']');
            } else {
                disp_name.push_str(&it.name);
            }
            let trunc_name = util::truncate_right_ellipsis(&disp_name, name_w as usize);
            self.screen
                .draw_text_padded(x + 1, ry, name_w, &trunc_name, row_style);

            let mut cx = x + 1 + name_w;
            let sep_style = if is_cur { row_style } else { border_style };
            if size_w > 0 {
                self.screen.set_cell(cx, ry, '│', sep_style);
                cx += 1;
                let s_str = if it.is_parent {
                    String::from("<UP>")
                } else {
                    util::format_size_col(it.size, it.is_dir)
                };
                self.screen.draw_text_right(cx, ry, size_w, &s_str, row_style);
                cx += size_w;
            }
            if show_date {
                self.screen.set_cell(cx, ry, '│', sep_style);
                cx += 1;
                let d_str = if it.year == 0 {
                    String::new()
                } else {
                    util::fmt_date_hm(it.year, it.month, it.day, it.hour, it.min)
                };
                self.screen
                    .draw_text_padded(cx, ry, date_w, &d_str, row_style);
            }
        }

        let (sel_cnt, sel_bytes) = pane.selected_count_and_bytes();
        let mut footer = String::new();
        if sel_cnt > 0 {
            footer.push(' ');
            footer.push_str(&util::fmt_u64(sel_cnt as u64));
            footer.push(' ');
            footer.push_str(tr.footer_sel);
            footer.push_str(" (");
            footer.push_str(&util::format_size_human(sel_bytes));
            footer.push_str(") ");
        } else if pane.zip.is_some() {
            footer.push_str(" [ZIP] ");
            footer.push_str(&util::fmt_u64(pane.items.len().saturating_sub(1) as u64));
            footer.push(' ');
            footer.push_str(tr.footer_items);
            footer.push(' ');
        } else {
            footer.push(' ');
            footer.push_str(&util::format_size_human(pane.free_bytes));
            footer.push(' ');
            footer.push_str(tr.footer_free);
            footer.push(' ');
        }
        self.screen
            .draw_text(x + 2, y + h - 1, w - 4, &footer, border_style);
    }

    fn draw_fkey_bar(&mut self, y: i16, w: i16) {
        let tr = self.tr();
        self.screen.fill_rect(0, y, w, 1, ' ', StyleId::FkeyLabel);
        let slot_w = (w / 10).max(6);
        for (i, &(num, lbl)) in tr.fkeys.iter().enumerate() {
            let sx = (i as i16) * slot_w;
            if sx >= w {
                break;
            }
            self.screen.draw_text(sx, y, 2, num, StyleId::FkeyNum);
            let nw = num.len() as i16;
            self.screen
                .draw_text(sx + nw, y, (slot_w - nw).max(0), lbl, StyleId::FkeyLabel);
        }
    }

    fn draw_modal(&mut self) {
        let tr = self.tr();
        let w = self.screen.width;
        let h = self.screen.height;
        match &self.modal {
            Modal::None => {}
            Modal::Menu { top_idx, sub_idx } => {
                let spans = menu_header_spans(tr);
                let (labels, acts) = menu_entries(tr, *top_idx);
                let mw = 27i16;
                let mh = (labels.len() as i16) + 2;
                let mx = spans[*top_idx].0.min(w - mw - 1).max(0);
                let my = 1i16;
                self.screen.fill_rect(mx, my, mw, mh, ' ', StyleId::DialogBg);
                self.screen.draw_box(mx, my, mw, mh, false, StyleId::DialogBg);
                self.screen.draw_shadow(mx, my, mw, mh);
                for (i, &lbl) in labels.iter().enumerate() {
                    let act = acts[i];
                    let st = if i == *sub_idx {
                        StyleId::MenuItemActive
                    } else {
                        StyleId::DialogBg
                    };
                    let mut row = String::with_capacity(26);
                    if let MenuAction::SetTheme(tid) = act {
                        row.push(if tid == self.screen.theme { '*' } else { ' ' });
                        for ch in lbl.chars().take(23) {
                            row.push(ch);
                        }
                    } else {
                        row.push(' ');
                        row.push_str(lbl);
                    }
                    self.screen
                        .draw_text_padded(mx + 1, my + 1 + i as i16, mw - 2, &row, st);
                }
            }
            Modal::About => {
                let mw = 50i16.min(w - 2);
                let mh = 11i16.min(h - 2);
                let mx = (w - mw) / 2;
                let my = (h - mh) / 2;
                self.screen.fill_rect(mx, my, mw, mh, ' ', StyleId::DialogBg);
                self.screen.draw_box(mx, my, mw, mh, true, StyleId::DialogBg);
                self.screen.draw_shadow(mx, my, mw, mh);
                self.screen
                    .draw_text(mx + 2, my, mw - 4, " Rcommander ", StyleId::DialogTitle);
                self.screen
                    .draw_text(mx + 3, my + 2, 7, "╔══╦══╗", StyleId::DialogTitle);
                self.screen
                    .draw_text(mx + 3, my + 3, 7, "║▒▒║░░║", StyleId::DialogTitle);
                self.screen
                    .draw_text(mx + 3, my + 4, 7, "╚══╩══╝", StyleId::DialogTitle);

                self.screen
                    .draw_text(mx + 12, my + 2, mw - 14, tr.about_subtitle, StyleId::DialogBg);
                self.screen
                    .draw_text(mx + 12, my + 4, mw - 14, tr.about_version, StyleId::DialogBg);
                self.screen
                    .draw_text(mx + 12, my + 5, mw - 14, tr.about_author, StyleId::DialogBg);
                self.screen
                    .draw_text(mx + 12, my + 6, mw - 14, tr.about_date, StyleId::DialogBg);
                self.screen
                    .draw_text(mx + 3, my + 8, mw - 6, tr.about_hint, StyleId::DialogBg);
            }
            Modal::Fetch(fs) => {
                let raw_rows = build_fetch_lines(&fs.snap, tr, w, h);
                let max_line_len = raw_rows
                    .iter()
                    .map(|(s, _)| s.chars().count())
                    .max()
                    .unwrap_or(50) as i16;
                let mw = (max_line_len + 24).clamp(68, 120).min(w - 2);
                let ix = 20i16;
                let iw = (mw - 22).max(16) as usize;
                let rows = wrap_fetch_lines(&raw_rows, iw);
                let mh = ((rows.len() as i16) + 4).clamp(15, 32).min(h - 2);
                let mx = (w - mw) / 2;
                let my = (h - mh) / 2;
                self.screen.fill_rect(mx, my, mw, mh, ' ', StyleId::DialogBg);
                self.screen.draw_box(mx, my, mw, mh, true, StyleId::DialogBg);
                self.screen.draw_shadow(mx, my, mw, mh);
                self.screen
                    .draw_text(mx + 2, my, mw - 4, tr.title_fetch, StyleId::DialogTitle);

                let logo = [
                    " ██████  ██████ ",
                    " ██████  ██████ ",
                    " ██████  ██████ ",
                    "                ",
                    " ██████  ██████ ",
                    " ██████  ██████ ",
                    " ██████  ██████ ",
                ];
                let pal = self.screen.theme.palette();
                let (fg1, _) = pal.colors(StyleId::PanelZip);
                let (fg2, _) = pal.colors(StyleId::PanelExe);
                let (fg3, _) = pal.colors(StyleId::PanelSelected);
                let (fg4, _) = pal.colors(StyleId::BorderActive);
                let (_, bg) = pal.colors(StyleId::DialogBg);
                for (r, row) in logo.iter().enumerate() {
                    let ly = my + 3 + r as i16;
                    if ly >= my + mh - 3 {
                        break;
                    }
                    for (c, ch) in row.chars().enumerate() {
                        let fg = match (r < 3, c < 8) {
                            (true, true) => fg4,
                            (true, false) => fg2,
                            (false, true) => fg1,
                            (false, false) => fg3,
                        };
                        self.screen.set_rgb_cell(mx + 2 + c as i16, ly, ch, fg, bg);
                    }
                }

                let swatches = [
                    Rgb(46, 52, 64),
                    Rgb(191, 97, 106),
                    Rgb(163, 190, 140),
                    Rgb(235, 203, 139),
                    Rgb(129, 161, 193),
                    Rgb(180, 142, 173),
                    Rgb(136, 192, 208),
                    Rgb(236, 239, 244),
                ];
                if mh >= 14 {
                    for (si, &sc) in swatches.iter().enumerate() {
                        for dx in 0..2 {
                            self.screen
                                .set_rgb_cell(mx + 2 + (si as i16) * 2 + dx, my + 11, '█', sc, bg);
                        }
                    }
                }

                let vis = (mh - 4).max(1) as usize;
                let max_scroll = rows.len().saturating_sub(vis);
                let scroll = fs.scroll.min(max_scroll);

                for r in 0..vis {
                    let idx = scroll + r;
                    if idx >= rows.len() {
                        break;
                    }
                    let (ref line, is_hdr) = rows[idx];
                    let st = if is_hdr {
                        StyleId::DialogTitle
                    } else {
                        StyleId::DialogBg
                    };
                    self.screen
                        .draw_text(mx + ix, my + 2 + r as i16, iw as i16, line, st);
                }

                self.screen
                    .draw_text(mx + 2, my + mh - 2, mw - 4, tr.fetch_hint, StyleId::DialogBg);
            }
            Modal::Update(us) => {
                let mw = 60i16.min(w - 2);
                let mh = 10i16.min(h - 2);
                let mx = (w - mw) / 2;
                let my = (h - mh) / 2;
                self.screen.fill_rect(mx, my, mw, mh, ' ', StyleId::DialogBg);
                self.screen.draw_box(mx, my, mw, mh, true, StyleId::DialogBg);
                self.screen.draw_shadow(mx, my, mw, mh);
                self.screen
                    .draw_text(mx + 2, my, mw - 4, tr.title_update, StyleId::DialogTitle);

                let mut cur_line = String::from(tr.upd_current);
                cur_line.push_str(env!("CARGO_PKG_VERSION"));
                self.screen
                    .draw_text(mx + 2, my + 2, mw - 4, &cur_line, StyleId::DialogBg);

                match &us.state {
                    UpdateStatus::Checking => {
                        self.screen.draw_text(
                            mx + 2,
                            my + 4,
                            mw - 4,
                            tr.upd_checking,
                            StyleId::DialogBg,
                        );
                    }
                    UpdateStatus::Ready(rel) => {
                        let mut lat = String::from(tr.upd_latest);
                        lat.push_str(&rel.tag);
                        self.screen
                            .draw_text(mx + 2, my + 3, mw - 4, &lat, StyleId::DialogBg);
                        let msg = if rel.is_newer {
                            tr.upd_available
                        } else {
                            tr.upd_uptodate
                        };
                        let mst = if rel.is_newer {
                            StyleId::DialogTitle
                        } else {
                            StyleId::DialogBg
                        };
                        self.screen.draw_text(mx + 2, my + 5, mw - 4, msg, mst);
                        let hint = if rel.is_newer {
                            tr.upd_hint_avail
                        } else {
                            tr.upd_hint_none
                        };
                        self.screen
                            .draw_text(mx + 2, my + 7, mw - 4, hint, StyleId::DialogBg);
                    }
                    UpdateStatus::Error(err) => {
                        self.screen
                            .draw_text(mx + 2, my + 4, mw - 4, err, StyleId::DialogErr);
                        self.screen.draw_text(
                            mx + 2,
                            my + 7,
                            mw - 4,
                            tr.upd_hint_none,
                            StyleId::DialogBg,
                        );
                    }
                }
            }
            Modal::Help => {
                let mw = 68i16.min(w - 2);
                let mh = 20i16.min(h - 2);
                let mx = (w - mw) / 2;
                let my = (h - mh) / 2;
                self.screen.fill_rect(mx, my, mw, mh, ' ', StyleId::DialogBg);
                self.screen.draw_box(mx, my, mw, mh, true, StyleId::DialogBg);
                self.screen.draw_shadow(mx, my, mw, mh);
                self.screen
                    .draw_text(mx + 2, my, mw - 4, tr.title_help, StyleId::DialogTitle);
                for (i, line) in tr.help_lines.iter().enumerate() {
                    if (i as i16) + 2 < mh - 1 {
                        self.screen
                            .draw_text(mx + 2, my + 2 + i as i16, mw - 4, line, StyleId::DialogBg);
                    }
                }
            }
            Modal::Drives { drives, cursor, .. } => {
                let mw = 38i16.min(w - 2);
                let mh = ((drives.len() as i16) + 4).min(h - 2).max(6);
                let mx = (w - mw) / 2;
                let my = (h - mh) / 2;
                self.screen.fill_rect(mx, my, mw, mh, ' ', StyleId::DialogBg);
                self.screen.draw_box(mx, my, mw, mh, true, StyleId::DialogBg);
                self.screen.draw_shadow(mx, my, mw, mh);
                self.screen
                    .draw_text(mx + 2, my, mw - 4, tr.title_drives, StyleId::DialogTitle);
                let vis = (mh - 3).max(1) as usize;
                let start = if *cursor >= vis { *cursor - vis + 1 } else { 0 };
                for r in 0..vis {
                    let idx = start + r;
                    if idx >= drives.len() {
                        break;
                    }
                    let d = &drives[idx];
                    let mut line = String::from(" [");
                    line.push(d.letter);
                    line.push_str(":] ");
                    line.push_str(d.kind_str);
                    if !d.label.is_empty() {
                        line.push_str(" - ");
                        line.push_str(&d.label);
                    }
                    let st = if idx == *cursor {
                        StyleId::CursorActive
                    } else {
                        StyleId::DialogBg
                    };
                    self.screen
                        .draw_text_padded(mx + 2, my + 2 + r as i16, mw - 4, &line, st);
                }
            }
            Modal::Input {
                title,
                prompt,
                value,
                cursor,
                ..
            } => {
                let mw = 64i16.min(w - 2);
                let mh = 7i16.min(h - 2);
                let mx = (w - mw) / 2;
                let my = (h - mh) / 2;
                self.screen.fill_rect(mx, my, mw, mh, ' ', StyleId::DialogBg);
                self.screen.draw_box(mx, my, mw, mh, true, StyleId::DialogBg);
                self.screen.draw_shadow(mx, my, mw, mh);
                let mut t = String::from(" ");
                t.push_str(title);
                t.push(' ');
                self.screen.draw_text(mx + 2, my, mw - 4, &t, StyleId::DialogTitle);
                self.screen
                    .draw_text(mx + 2, my + 2, mw - 4, prompt, StyleId::DialogBg);

                let box_w = (mw - 4).max(6) as usize;
                let chars: Vec<char> = value.chars().collect();
                let start_ch = if *cursor >= box_w {
                    *cursor - box_w + 1
                } else {
                    0
                };
                let visible: String = chars.iter().skip(start_ch).take(box_w).collect();
                self.screen
                    .draw_text_padded(mx + 2, my + 3, box_w as i16, &visible, StyleId::DialogInput);
                let cur_x = mx + 2 + (*cursor - start_ch) as i16;
                if cur_x < mx + 2 + box_w as i16 {
                    let cur_ch = chars.get(*cursor).copied().unwrap_or(' ');
                    self.screen.set_cell(cur_x, my + 3, cur_ch, StyleId::CursorActive);
                }

                self.screen
                    .draw_text(mx + 2, my + 5, mw - 4, tr.prompt_input_hint, StyleId::DialogBg);
            }
            Modal::RenameAttr {
                orig_names,
                new_name,
                name_cursor,
                readonly,
                hidden,
                system,
                archive,
                focus,
            } => {
                let mw = 62i16.min(w - 2);
                let mh = 11i16.min(h - 2);
                let mx = (w - mw) / 2;
                let my = (h - mh) / 2;
                self.screen.fill_rect(mx, my, mw, mh, ' ', StyleId::DialogBg);
                self.screen.draw_box(mx, my, mw, mh, true, StyleId::DialogBg);
                self.screen.draw_shadow(mx, my, mw, mh);
                self.screen.draw_text(
                    mx + 2,
                    my,
                    mw - 4,
                    tr.title_rename_attr,
                    StyleId::DialogTitle,
                );

                if orig_names.len() == 1 {
                    self.screen
                        .draw_text(mx + 2, my + 2, mw - 4, tr.lbl_name, StyleId::DialogBg);
                    let box_w = (mw - 4).max(8) as usize;
                    let chars: Vec<char> = new_name.chars().collect();
                    let start_ch = if *name_cursor >= box_w {
                        *name_cursor - box_w + 1
                    } else {
                        0
                    };
                    let visible: String = chars.iter().skip(start_ch).take(box_w).collect();
                    let box_st = if *focus == 0 {
                        StyleId::DialogInput
                    } else {
                        StyleId::DialogBg
                    };
                    self.screen
                        .draw_text_padded(mx + 2, my + 3, box_w as i16, &visible, box_st);
                    if *focus == 0 {
                        let cur_x = mx + 2 + (*name_cursor - start_ch) as i16;
                        if cur_x < mx + 2 + box_w as i16 {
                            let cur_ch = chars.get(*name_cursor).copied().unwrap_or(' ');
                            self.screen.set_cell(cur_x, my + 3, cur_ch, StyleId::CursorActive);
                        }
                    }
                } else {
                    let mut multi = String::from(tr.lbl_batch_prefix);
                    multi.push_str(&util::fmt_u64(orig_names.len() as u64));
                    multi.push_str(tr.lbl_batch_suffix);
                    self.screen
                        .draw_text(mx + 2, my + 2, mw - 4, &multi, StyleId::DialogBg);
                }

                self.screen
                    .draw_text(mx + 2, my + 5, mw - 4, tr.lbl_attrs, StyleId::DialogBg);
                let flags = [
                    (*readonly, tr.attr_ro.0, tr.attr_ro.1),
                    (*hidden, tr.attr_hid.0, tr.attr_hid.1),
                    (*system, tr.attr_sys.0, tr.attr_sys.1),
                    (*archive, tr.attr_arc.0, tr.attr_arc.1),
                ];
                for (idx, &(val, off_s, on_s)) in flags.iter().enumerate() {
                    let row = my + 6 + (idx / 2) as i16;
                    let col = mx + 2 + ((idx % 2) as i16) * 26;
                    let st = if *focus == idx + 1 {
                        StyleId::CursorActive
                    } else {
                        StyleId::DialogBg
                    };
                    self.screen
                        .draw_text_padded(col, row, 24, if val { on_s } else { off_s }, st);
                }

                self.screen.draw_text(
                    mx + 2,
                    my + 9,
                    mw - 4,
                    tr.hint_rename_attr,
                    StyleId::DialogBg,
                );
            }
            Modal::Search(ss) => {
                let mw = 74i16.min(w - 2);
                let mh = 20i16.min(h - 2);
                let mx = (w - mw) / 2;
                let my = (h - mh) / 2;
                self.screen.fill_rect(mx, my, mw, mh, ' ', StyleId::DialogBg);
                self.screen.draw_box(mx, my, mw, mh, true, StyleId::DialogBg);
                self.screen.draw_shadow(mx, my, mw, mh);
                self.screen
                    .draw_text(mx + 2, my, mw - 4, tr.title_search, StyleId::DialogTitle);

                let box_w = (mw - 16).max(10) as usize;
                self.screen
                    .draw_text(mx + 2, my + 2, 11, tr.search_lbl_name, StyleId::DialogBg);
                draw_input_box(
                    &mut self.screen,
                    mx + 13,
                    my + 2,
                    box_w,
                    &ss.name_query,
                    ss.name_cursor,
                    ss.focus == 0,
                );

                self.screen
                    .draw_text(mx + 2, my + 3, 11, tr.search_lbl_text, StyleId::DialogBg);
                draw_input_box(
                    &mut self.screen,
                    mx + 13,
                    my + 3,
                    box_w,
                    &ss.text_query,
                    ss.text_cursor,
                    ss.focus == 1,
                );

                let mut res_hdr = String::from(tr.search_found);
                if ss.searched {
                    res_hdr.push_str(&util::fmt_u64(ss.hits.len() as u64));
                } else {
                    res_hdr.push_str(&ss.root);
                }
                self.screen
                    .draw_text(mx + 2, my + 5, mw - 4, &res_hdr, StyleId::DialogTitle);

                let list_h = (mh - 8).max(1) as usize;
                for r in 0..list_h {
                    let idx = ss.scroll + r;
                    if idx >= ss.hits.len() {
                        break;
                    }
                    let hit = &ss.hits[idx];
                    let full = util::join_path(&hit.dir, &hit.name);
                    let st = if ss.focus == 2 && idx == ss.cursor {
                        StyleId::CursorActive
                    } else {
                        StyleId::DialogBg
                    };
                    let trunc = util::truncate_left_ellipsis(&full, (mw - 4) as usize);
                    self.screen
                        .draw_text_padded(mx + 2, my + 6 + r as i16, mw - 4, &trunc, st);
                }

                self.screen
                    .draw_text(mx + 2, my + mh - 2, mw - 4, tr.search_hint, StyleId::DialogBg);
            }
            Modal::Confirm {
                title,
                message,
                danger,
                ..
            } => {
                let mw = 58i16.min(w - 2);
                let mh = 7i16.min(h - 2);
                let mx = (w - mw) / 2;
                let my = (h - mh) / 2;
                let bg = if *danger {
                    StyleId::DialogErr
                } else {
                    StyleId::DialogBg
                };
                self.screen.fill_rect(mx, my, mw, mh, ' ', bg);
                self.screen.draw_box(mx, my, mw, mh, true, bg);
                self.screen.draw_shadow(mx, my, mw, mh);
                let mut t = String::from(" ");
                t.push_str(title);
                t.push(' ');
                self.screen.draw_text(mx + 2, my, mw - 4, &t, StyleId::DialogTitle);
                self.screen.draw_text(mx + 2, my + 2, mw - 4, message, bg);
                self.screen
                    .draw_text(mx + 2, my + 4, mw - 4, tr.prompt_confirm_hint, bg);
            }
            Modal::Viewer(v) => {
                self.screen.fill_rect(0, 0, w, h, ' ', StyleId::ViewerText);
                let mut hdr = String::from(tr.viewer_prefix);
                hdr.push_str(&v.title);
                hdr.push_str("  [");
                hdr.push_str(&util::format_size_human(v.total_size));
                if (v.data.len() as u64) < v.total_size {
                    hdr.push_str(tr.viewer_head);
                }
                hdr.push_str(if v.hex_mode { " | HEX]" } else { " | TXT]" });
                self.screen
                    .draw_text_padded(0, 0, w, &hdr, StyleId::ViewerBar);

                let rows = (h - 2).max(1) as usize;
                for r in 0..rows {
                    let li = v.scroll_line + r;
                    if li >= v.lines.len() {
                        break;
                    }
                    let (s, e) = v.lines[li];
                    let ry = 1 + r as i16;
                    if v.hex_mode {
                        let slice = &v.data[s..e];
                        let line = format_hex_line(s, slice);
                        self.screen
                            .draw_text(0, ry, 8, &line[..8], StyleId::ViewerHexAddr);
                        self.screen
                            .draw_text(8, ry, w - 8, &line[8..], StyleId::ViewerText);
                    } else {
                        let line_str = String::from_utf8_lossy(&v.data[s..e]);
                        let vis: String = line_str
                            .chars()
                            .skip(v.scroll_col)
                            .take(w as usize)
                            .collect();
                        self.screen.draw_text(0, ry, w, &vis, StyleId::ViewerText);
                    }
                }

                if v.searching {
                    let mut sb = String::from(tr.viewer_find);
                    sb.push_str(&v.search_input);
                    self.screen
                        .draw_text_padded(0, h - 1, w, &sb, StyleId::ViewerBar);
                } else {
                    let mut fb = String::from(tr.viewer_bar);
                    fb.push_str(&util::fmt_u64((v.scroll_line + 1) as u64));
                    fb.push('/');
                    fb.push_str(&util::fmt_u64(v.lines.len() as u64));
                    self.screen
                        .draw_text_padded(0, h - 1, w, &fb, StyleId::ViewerBar);
                }
            }
            Modal::ImageViewer(iv) => {
                self.screen.fill_rect(0, 0, w, h, ' ', StyleId::ViewerText);
                let mut hdr = String::from(tr.img_prefix);
                hdr.push_str(&iv.title);
                hdr.push_str("  [");
                hdr.push_str(&util::fmt_u64(iv.img.width as u64));
                hdr.push('x');
                hdr.push_str(&util::fmt_u64(iv.img.height as u64));
                hdr.push(' ');
                hdr.push_str(iv.img.format);
                hdr.push_str(" | ");
                if iv.zoom_pct == 0 {
                    hdr.push_str("FIT");
                } else {
                    hdr.push_str(&util::fmt_u64(iv.zoom_pct as u64));
                    hdr.push('%');
                }
                hdr.push(']');
                self.screen
                    .draw_text_padded(0, 0, w, &hdr, StyleId::ViewerBar);

                let view_w = w.max(1) as u32;
                let view_rows = (h - 2).max(1) as u32;
                let view_px_h = view_rows * 2;
                let bg = self.screen.theme.palette().bg_panel;

                let (disp_w, disp_h) = if iv.zoom_pct == 0 {
                    // Fit inside (view_w x view_px_h) preserving aspect ratio
                    let sw = (iv.img.width * view_px_h) <= (view_w * iv.img.height);
                    if sw {
                        let dw = ((iv.img.width * view_px_h) / iv.img.height.max(1)).max(1);
                        (dw, view_px_h)
                    } else {
                        let dh = ((iv.img.height * view_w) / iv.img.width.max(1)).max(1);
                        (view_w, dh)
                    }
                } else {
                    (
                        ((iv.img.width * iv.zoom_pct) / 100).max(1),
                        ((iv.img.height * iv.zoom_pct) / 100).max(1),
                    )
                };

                let off_x = ((view_w as i32 - disp_w as i32) / 2) - iv.pan_x;
                let off_y = ((view_px_h as i32 - disp_h as i32) / 2) - iv.pan_y;

                for row in 0..view_rows {
                    let sy_top = (row * 2) as i32;
                    let sy_bot = sy_top + 1;
                    for col in 0..view_w {
                        let sx = col as i32;
                        let ix = sx - off_x;
                        let iy_top = sy_top - off_y;
                        let iy_bot = sy_bot - off_y;

                        let c_top = if ix >= 0
                            && iy_top >= 0
                            && (ix as u32) < disp_w
                            && (iy_top as u32) < disp_h
                        {
                            let px = ((ix as u64) * (iv.img.width as u64) / (disp_w as u64)) as u32;
                            let py =
                                ((iy_top as u64) * (iv.img.height as u64) / (disp_h as u64)) as u32;
                            iv.img.sample_blended(px, py, bg)
                        } else {
                            bg
                        };
                        let c_bot = if ix >= 0
                            && iy_bot >= 0
                            && (ix as u32) < disp_w
                            && (iy_bot as u32) < disp_h
                        {
                            let px = ((ix as u64) * (iv.img.width as u64) / (disp_w as u64)) as u32;
                            let py =
                                ((iy_bot as u64) * (iv.img.height as u64) / (disp_h as u64)) as u32;
                            iv.img.sample_blended(px, py, bg)
                        } else {
                            bg
                        };
                        self.screen
                            .set_rgb_cell(col as i16, (row + 1) as i16, '▀', c_top, c_bot);
                    }
                }

                self.screen
                    .draw_text_padded(0, h - 1, w, tr.img_bar, StyleId::ViewerBar);
            }
            Modal::Editor(ed) => {
                self.screen.fill_rect(0, 0, w, h, ' ', StyleId::ViewerText);
                let mut hdr = String::from(tr.editor_prefix);
                hdr.push_str(&ed.path);
                if ed.dirty {
                    hdr.push_str(" [*]");
                }
                self.screen
                    .draw_text_padded(0, 0, w, &hdr, StyleId::ViewerBar);

                let gutter_w = 6i16;
                let text_w = (w - gutter_w).max(1) as usize;
                let rows = (h - 2).max(1) as usize;

                for r in 0..rows {
                    let li = ed.scroll_line + r;
                    if li >= ed.lines.len() {
                        break;
                    }
                    let ry = 1 + r as i16;
                    let mut ln = util::fmt_u64((li + 1) as u64);
                    while ln.len() < 4 {
                        ln.insert(0, ' ');
                    }
                    ln.push_str("│ ");
                    self.screen
                        .draw_text(0, ry, gutter_w, &ln, StyleId::ViewerHexAddr);

                    let line_chars: Vec<char> = ed.lines[li].chars().collect();
                    let vis: String = line_chars
                        .iter()
                        .skip(ed.scroll_col)
                        .take(text_w)
                        .collect();
                    self.screen
                        .draw_text(gutter_w, ry, text_w as i16, &vis, StyleId::ViewerText);

                    if li == ed.cur_line && ed.cur_col >= ed.scroll_col {
                        let cx = gutter_w + (ed.cur_col - ed.scroll_col) as i16;
                        if cx < w {
                            let ch = line_chars.get(ed.cur_col).copied().unwrap_or(' ');
                            self.screen.set_cell(cx, ry, ch, StyleId::CursorActive);
                        }
                    }
                }

                if ed.save_prompt {
                    let mut msg = String::from(" ");
                    msg.push_str(tr.msg_save_changes);
                    msg.push(' ');
                    msg.push_str(tr.prompt_confirm_hint);
                    self.screen
                        .draw_text_padded(0, h - 1, w, &msg, StyleId::DialogErr);
                } else if ed.searching {
                    let mut sb = String::from(tr.viewer_find);
                    sb.push_str(&ed.search_input);
                    self.screen
                        .draw_text_padded(0, h - 1, w, &sb, StyleId::ViewerBar);
                } else {
                    let mut fb = String::from(tr.editor_bar);
                    fb.push_str(&util::fmt_u64((ed.cur_line + 1) as u64));
                    fb.push(':');
                    fb.push_str(&util::fmt_u64((ed.cur_col + 1) as u64));
                    self.screen
                        .draw_text_padded(0, h - 1, w, &fb, StyleId::ViewerBar);
                }
            }
        }
    }

    fn handle_event(&mut self, ev: Event) {
        match ev {
            Event::Tick => {
                if let Some(res) = updater::poll_background_check() {
                    match res {
                        Ok(rel) => {
                            let is_new = rel.is_newer;
                            let tag = rel.tag.clone();
                            self.latest_release = Some(rel.clone());
                            if let Modal::Update(ref mut us) = self.modal {
                                us.state = UpdateStatus::Ready(rel);
                            } else if is_new {
                                let mut s = String::from(self.tr().upd_status_avail);
                                s.push_str(&tag);
                                self.status = s;
                            }
                        }
                        Err(e) => {
                            if let Modal::Update(ref mut us) = self.modal {
                                us.state = UpdateStatus::Error(e);
                            }
                        }
                    }
                }
                let now = unsafe { GetTickCount64() };
                if now.saturating_sub(self.last_check_tick) >= 1_800_000 {
                    self.last_check_tick = now;
                    updater::start_background_check();
                }
                if let Modal::Fetch(ref mut fs) = self.modal {
                    fs.snap.refresh_live();
                }
            }
            Event::Resize(w, _h) => {
                if let Modal::Viewer(ref mut v) = self.modal {
                    v.rebuild_lines(w as usize);
                }
            }
            Event::Key(ke) => self.handle_key(ke),
            Event::Mouse(me) => self.handle_mouse(me),
        }
    }

    fn handle_mouse(&mut self, me: MOUSE_EVENT_RECORD) {
        let mx = me.dwMousePosition.X;
        let my = me.dwMousePosition.Y;
        let w = self.screen.width;
        let h = self.screen.height;
        let spans = menu_header_spans(self.tr());

        if matches!(self.modal, Modal::About) {
            if (me.dwButtonState & (FROM_LEFT_1ST_BUTTON_PRESSED | RIGHTMOST_BUTTON_PRESSED)) != 0 {
                self.modal = Modal::None;
            }
            return;
        }
        if let Modal::Fetch(ref mut fs) = self.modal {
            if (me.dwEventFlags & MOUSE_WHEELED) != 0 {
                let delta = (me.dwButtonState >> 16) as i16;
                if delta > 0 {
                    fs.scroll = fs.scroll.saturating_sub(2);
                } else {
                    fs.scroll += 2;
                }
            } else if (me.dwButtonState & (FROM_LEFT_1ST_BUTTON_PRESSED | RIGHTMOST_BUTTON_PRESSED)) != 0 {
                self.modal = Modal::None;
            }
            return;
        }

        if my == 0
            && !matches!(
                self.modal,
                Modal::Viewer(_) | Modal::ImageViewer(_) | Modal::Editor(_)
            )
            && (me.dwButtonState & FROM_LEFT_1ST_BUTTON_PRESSED) != 0
        {
            for (i, &(sx, sw)) in spans.iter().enumerate() {
                if mx >= sx && mx < sx + sw {
                    self.modal = Modal::Menu {
                        top_idx: i,
                        sub_idx: 0,
                    };
                    return;
                }
            }
            if mx >= w - 18 {
                self.cycle_theme();
                return;
            }
        }

        if let Modal::Menu { top_idx, .. } = self.modal {
            if (me.dwButtonState & FROM_LEFT_1ST_BUTTON_PRESSED) != 0 {
                let (_, acts) = menu_entries(self.tr(), top_idx);
                let mw = 27i16;
                let mh = (acts.len() as i16) + 2;
                let menu_x = spans[top_idx].0.min(w - mw - 1).max(0);
                if mx > menu_x && mx < menu_x + mw - 1 && my >= 2 && my < 1 + mh - 1 {
                    let row = (my - 2) as usize;
                    if let Some(&act) = acts.get(row) {
                        self.modal = Modal::None;
                        self.run_menu_action(act);
                        return;
                    }
                } else {
                    self.modal = Modal::None;
                    return;
                }
            }
            return;
        }

        if !matches!(self.modal, Modal::None) {
            if let Modal::Viewer(ref mut v) = self.modal {
                if (me.dwEventFlags & MOUSE_WHEELED) != 0 {
                    let delta = (me.dwButtonState >> 16) as i16;
                    if delta > 0 {
                        v.scroll_line = v.scroll_line.saturating_sub(3);
                    } else {
                        let max_l = v.lines.len().saturating_sub(1);
                        v.scroll_line = (v.scroll_line + 3).min(max_l);
                    }
                }
            }
            return;
        }

        let left_w = w / 2;

        if (me.dwEventFlags & MOUSE_WHEELED) != 0 {
            let target = if mx < left_w { 0 } else { 1 };
            let delta = (me.dwButtonState >> 16) as i16;
            let pane = &mut self.panes[target];
            if delta > 0 {
                pane.cursor = pane.cursor.saturating_sub(3);
            } else if !pane.items.is_empty() {
                pane.cursor = (pane.cursor + 3).min(pane.items.len() - 1);
            }
            return;
        }

        if my == h - 1 && (me.dwButtonState & FROM_LEFT_1ST_BUTTON_PRESSED) != 0 {
            let slot_w = (w / 10).max(6);
            let idx = (mx / slot_w).clamp(0, 9) as WORD;
            self.trigger_fkey(VK_F1 + idx, false);
            return;
        }

        if my >= 3 && my < h - 3 {
            let target = if mx < left_w { 0 } else { 1 };
            self.active = target;
            self.quick_search.clear();
            let row = (my - 3) as usize;
            let idx = self.panes[target].scroll + row;
            if idx < self.panes[target].items.len() {
                if (me.dwButtonState & RIGHTMOST_BUTTON_PRESSED) != 0 {
                    if !self.panes[target].items[idx].is_parent {
                        self.panes[target].items[idx].selected ^= true;
                    }
                    self.panes[target].cursor = idx;
                } else if (me.dwEventFlags & DOUBLE_CLICK) != 0 {
                    self.panes[target].cursor = idx;
                    self.enter_current();
                } else if (me.dwButtonState & FROM_LEFT_1ST_BUTTON_PRESSED) != 0 {
                    self.panes[target].cursor = idx;
                }
            }
        }
    }

    fn handle_key(&mut self, ke: KEY_EVENT_RECORD) {
        let vk = ke.wVirtualKeyCode;
        let ctrl = (ke.dwControlKeyState & (LEFT_CTRL_PRESSED | RIGHT_CTRL_PRESSED)) != 0;
        let alt = (ke.dwControlKeyState & (LEFT_ALT_PRESSED | RIGHT_ALT_PRESSED)) != 0;
        let shift = (ke.dwControlKeyState & SHIFT_PRESSED) != 0;
        let ch = char::from_u32(ke.UnicodeChar as u32).unwrap_or('\0');

        match &mut self.modal {
            Modal::Menu { .. } => {
                self.handle_menu_key(vk);
                return;
            }
            Modal::About => {
                self.modal = Modal::None;
                return;
            }
            Modal::Fetch(fs) => {
                match vk {
                    VK_ESCAPE | VK_RETURN | VK_SPACE => self.modal = Modal::None,
                    VK_UP => fs.scroll = fs.scroll.saturating_sub(1),
                    VK_DOWN => fs.scroll += 1,
                    VK_PRIOR => fs.scroll = fs.scroll.saturating_sub(5),
                    VK_NEXT => fs.scroll += 5,
                    _ => {}
                }
                return;
            }
            Modal::Update(_) => {
                self.handle_update_key(vk, ch);
                return;
            }
            Modal::Help => {
                if vk == VK_ESCAPE || vk == VK_RETURN || vk == VK_F1 {
                    self.modal = Modal::None;
                }
                return;
            }
            Modal::Drives { .. } => {
                self.handle_drives_key(vk, ch);
                return;
            }
            Modal::Input { .. } => {
                self.handle_input_key(vk, ch);
                return;
            }
            Modal::RenameAttr { .. } => {
                self.handle_rename_attr_key(vk, ch, shift);
                return;
            }
            Modal::Search(_) => {
                self.handle_search_key(vk, ch, shift);
                return;
            }
            Modal::Confirm { .. } => {
                self.handle_confirm_key(vk, ch);
                return;
            }
            Modal::Viewer(_) => {
                self.handle_viewer_key(vk, ch);
                return;
            }
            Modal::ImageViewer(_) => {
                self.handle_image_viewer_key(vk, ch);
                return;
            }
            Modal::Editor(_) => {
                self.handle_editor_key(vk, ch, ctrl);
                return;
            }
            Modal::None => {}
        }

        if alt && vk == VK_F1 {
            self.open_drive_menu(0);
            return;
        }
        if alt && vk == VK_F2 {
            self.open_drive_menu(1);
            return;
        }
        if alt && vk == VK_F5 {
            self.action_pack_zip();
            return;
        }
        if alt && vk == VK_F7 {
            self.action_search();
            return;
        }
        if alt && vk == VK_F9 {
            self.action_extract_zip();
            return;
        }
        if alt && vk == VK_RETURN {
            self.action_rename_attr();
            return;
        }
        if alt {
            match ch.to_ascii_lowercase() {
                'x' => {
                    self.running = false;
                    return;
                }
                'f' | 'm' => {
                    self.modal = Modal::Menu {
                        top_idx: 0,
                        sub_idx: 0,
                    };
                    return;
                }
                's' | 'o' | 'b' => {
                    self.modal = Modal::Menu {
                        top_idx: 3,
                        sub_idx: 0,
                    };
                    return;
                }
                _ => {}
            }
        }
        if vk == 0x7B {
            self.modal = Modal::Menu {
                top_idx: 3,
                sub_idx: 0,
            };
            return;
        }

        if ctrl {
            match vk {
                VK_F3 => {
                    self.toggle_sort(SortField::Name);
                    return;
                }
                VK_F4 => {
                    self.toggle_sort(SortField::Ext);
                    return;
                }
                VK_F5 => {
                    self.toggle_sort(SortField::Date);
                    return;
                }
                VK_F6 => {
                    self.toggle_sort(SortField::Size);
                    return;
                }
                VK_F7 => {
                    self.toggle_sort(SortField::Unsorted);
                    return;
                }
                VK_PRIOR => {
                    self.go_parent();
                    return;
                }
                0x41 => {
                    for it in &mut self.panes[self.active].items {
                        if !it.is_parent {
                            it.selected = true;
                        }
                    }
                    return;
                }
                0x46 => {
                    self.action_search();
                    return;
                }
                0x48 => {
                    self.toggle_hidden();
                    return;
                }
                0x4C => {
                    self.toggle_lang();
                    return;
                }
                0x51 => {
                    self.running = false;
                    return;
                }
                0x52 => {
                    self.panes[0].refresh(None);
                    self.panes[1].refresh(None);
                    self.status = String::from(self.tr().status_refreshed);
                    return;
                }
                0x54 => {
                    self.cycle_theme();
                    return;
                }
                0x55 => {
                    self.panes.swap(0, 1);
                    self.active ^= 1;
                    self.status = String::from(self.tr().status_swapped);
                    return;
                }
                _ => {}
            }
        }

        if vk >= VK_F1 && vk <= VK_F10 {
            self.quick_search.clear();
            self.trigger_fkey(vk, shift);
            return;
        }

        let rows = self.pane_list_rows();
        let pane = &mut self.panes[self.active];

        match vk {
            VK_TAB => {
                self.quick_search.clear();
                self.active ^= 1;
            }
            VK_UP => {
                self.quick_search.clear();
                pane.cursor = pane.cursor.saturating_sub(1);
            }
            VK_DOWN => {
                self.quick_search.clear();
                if !pane.items.is_empty() {
                    pane.cursor = (pane.cursor + 1).min(pane.items.len() - 1);
                }
            }
            VK_HOME => {
                self.quick_search.clear();
                pane.cursor = 0;
            }
            VK_END => {
                self.quick_search.clear();
                if !pane.items.is_empty() {
                    pane.cursor = pane.items.len() - 1;
                }
            }
            VK_PRIOR => {
                self.quick_search.clear();
                pane.cursor = pane.cursor.saturating_sub(rows);
            }
            VK_NEXT => {
                self.quick_search.clear();
                if !pane.items.is_empty() {
                    pane.cursor = (pane.cursor + rows).min(pane.items.len() - 1);
                }
            }
            VK_INSERT => {
                self.quick_search.clear();
                if let Some(it) = pane.items.get_mut(pane.cursor) {
                    if !it.is_parent {
                        it.selected = !it.selected;
                    }
                }
                if !pane.items.is_empty() && pane.cursor + 1 < pane.items.len() {
                    pane.cursor += 1;
                }
            }
            VK_SPACE if self.quick_search.is_empty() => {
                if let Some(it) = pane.items.get_mut(pane.cursor) {
                    if !it.is_parent {
                        it.selected = !it.selected;
                    }
                }
            }
            VK_DELETE => {
                self.quick_search.clear();
                self.action_delete();
            }
            VK_RETURN => {
                self.quick_search.clear();
                self.enter_current();
            }
            VK_BACK => {
                if !self.quick_search.is_empty() {
                    self.quick_search.pop();
                    self.jump_quick_search();
                } else {
                    self.go_parent();
                }
            }
            VK_ESCAPE => {
                if !self.quick_search.is_empty() {
                    self.quick_search.clear();
                } else {
                    self.panes[self.active].clear_selection();
                }
            }
            VK_ADD => self.open_pattern_modal(true),
            VK_SUBTRACT => self.open_pattern_modal(false),
            VK_MULTIPLY => {
                for it in &mut self.panes[self.active].items {
                    if !it.is_parent {
                        it.selected = !it.selected;
                    }
                }
            }
            _ => {
                if !alt && !ctrl {
                    if ch == '+' {
                        self.open_pattern_modal(true);
                    } else if ch == '-' && self.quick_search.is_empty() {
                        self.open_pattern_modal(false);
                    } else if ch == '*' {
                        for it in &mut self.panes[self.active].items {
                            if !it.is_parent {
                                it.selected = !it.selected;
                            }
                        }
                    } else if ch >= ' ' && ch != '\x7f' {
                        self.quick_search.push(ch);
                        self.jump_quick_search();
                    }
                }
            }
        }
    }

    fn handle_menu_key(&mut self, vk: WORD) {
        let tr = self.tr();
        let action = match &mut self.modal {
            Modal::Menu { top_idx, sub_idx } => {
                let (_, acts) = menu_entries(tr, *top_idx);
                let len = acts.len();
                match vk {
                    VK_ESCAPE => {
                        self.modal = Modal::None;
                        return;
                    }
                    VK_LEFT => {
                        *top_idx = (*top_idx + 4) % 5;
                        *sub_idx = 0;
                        return;
                    }
                    VK_RIGHT => {
                        *top_idx = (*top_idx + 1) % 5;
                        *sub_idx = 0;
                        return;
                    }
                    VK_UP => {
                        *sub_idx = (*sub_idx + len - 1) % len;
                        return;
                    }
                    VK_DOWN => {
                        *sub_idx = (*sub_idx + 1) % len;
                        return;
                    }
                    VK_RETURN => acts[*sub_idx],
                    _ => return,
                }
            }
            _ => return,
        };
        self.modal = Modal::None;
        self.run_menu_action(action);
    }

    fn run_menu_action(&mut self, act: MenuAction) {
        match act {
            MenuAction::SearchFiles => self.action_search(),
            MenuAction::RenameAttr => self.action_rename_attr(),
            MenuAction::View => self.action_view(),
            MenuAction::Edit => self.action_edit(false),
            MenuAction::NewFile => self.action_edit(true),
            MenuAction::Copy => self.action_copy(false),
            MenuAction::Move => self.action_move(false),
            MenuAction::MkDir => self.action_mkdir(),
            MenuAction::Delete => self.action_delete(),
            MenuAction::PackZip => self.action_pack_zip(),
            MenuAction::ExtractZip => self.action_extract_zip(),
            MenuAction::Quit => self.running = false,
            MenuAction::SelectPattern => self.open_pattern_modal(true),
            MenuAction::DeselectPattern => self.open_pattern_modal(false),
            MenuAction::InvertSelection => {
                for it in &mut self.panes[self.active].items {
                    if !it.is_parent {
                        it.selected = !it.selected;
                    }
                }
            }
            MenuAction::SelectAll => {
                for it in &mut self.panes[self.active].items {
                    if !it.is_parent {
                        it.selected = true;
                    }
                }
            }
            MenuAction::SortName => self.toggle_sort(SortField::Name),
            MenuAction::SortExt => self.toggle_sort(SortField::Ext),
            MenuAction::SortDate => self.toggle_sort(SortField::Date),
            MenuAction::SortSize => self.toggle_sort(SortField::Size),
            MenuAction::SortUnsorted => self.toggle_sort(SortField::Unsorted),
            MenuAction::ToggleHidden => self.toggle_hidden(),
            MenuAction::SwapPanels => {
                self.panes.swap(0, 1);
                self.active ^= 1;
            }
            MenuAction::SetTheme(tid) => self.set_theme(tid),
            MenuAction::ToggleLang => self.toggle_lang(),
            MenuAction::DriveLeft => self.open_drive_menu(0),
            MenuAction::DriveRight => self.open_drive_menu(1),
            MenuAction::ShowHelp => self.modal = Modal::Help,
            MenuAction::ShowFetch => {
                self.modal = Modal::Fetch(FetchModalState {
                    snap: SystemSnapshot::collect_initial(),
                    scroll: 0,
                });
            }
            MenuAction::CheckUpdates => self.action_check_updates(false),
            MenuAction::ShowAbout => self.modal = Modal::About,
        }
    }

    fn set_theme(&mut self, tid: ThemeId) {
        self.screen.theme = tid;
        let mut s = String::from(self.tr().status_theme);
        s.push_str(tid.name());
        self.status = s;
        self.save_state();
    }

    fn cycle_theme(&mut self) {
        let cur = self.screen.theme as usize;
        let next = ThemeId::ALL[(cur + 1) % ThemeId::ALL.len()];
        self.set_theme(next);
    }

    fn toggle_lang(&mut self) {
        self.lang = match self.lang {
            Lang::En => Lang::Hu,
            Lang::Hu => Lang::En,
        };
        let mut s = String::from(self.tr().status_lang);
        s.push_str(self.lang.display_name());
        self.status = s;
        self.save_state();
    }

    fn toggle_hidden(&mut self) {
        let sh = !self.panes[self.active].show_hidden;
        self.panes[0].show_hidden = sh;
        self.panes[1].show_hidden = sh;
        self.panes[0].refresh(None);
        self.panes[1].refresh(None);
        let tr = self.tr();
        self.status = String::from(if sh {
            tr.status_hidden_on
        } else {
            tr.status_hidden_off
        });
    }

    fn jump_quick_search(&mut self) {
        if self.quick_search.is_empty() {
            return;
        }
        let pane = &mut self.panes[self.active];
        if let Some(idx) = pane
            .items
            .iter()
            .position(|x| !x.is_parent && util::starts_with_ignore_case(&x.name, &self.quick_search))
        {
            pane.cursor = idx;
        }
    }

    fn toggle_sort(&mut self, field: SortField) {
        let pane = &mut self.panes[self.active];
        let cur_name = pane.items.get(pane.cursor).map(|x| x.name.clone());
        if pane.sort == field {
            pane.sort_desc = !pane.sort_desc;
        } else {
            pane.sort = field;
            pane.sort_desc = false;
        }
        pane.refresh(cur_name.as_deref());
    }

    fn trigger_fkey(&mut self, vk: WORD, shift: bool) {
        match vk {
            VK_F1 => self.modal = Modal::Help,
            VK_F2 => self.open_drive_menu(self.active),
            VK_F3 => self.action_view(),
            VK_F4 => self.action_edit(shift),
            VK_F5 => self.action_copy(shift),
            VK_F6 => {
                if shift {
                    self.action_rename_attr();
                } else {
                    self.action_move(false);
                }
            }
            VK_F7 => self.action_mkdir(),
            VK_F8 => self.action_delete(),
            VK_F9 => {
                if shift {
                    self.action_pack_zip();
                } else {
                    self.action_extract_zip();
                }
            }
            VK_F10 => self.running = false,
            _ => {}
        }
    }

    fn open_drive_menu(&mut self, pane_idx: usize) {
        let drives = fs::list_drives();
        let cur_letter = self.panes[pane_idx]
            .path
            .chars()
            .next()
            .unwrap_or('C')
            .to_ascii_uppercase();
        let cursor = drives
            .iter()
            .position(|d| d.letter == cur_letter)
            .unwrap_or(0);
        self.modal = Modal::Drives {
            pane_idx,
            drives,
            cursor,
        };
    }

    fn open_pattern_modal(&mut self, select: bool) {
        let tr = self.tr();
        self.modal = Modal::Input {
            kind: InputKind::SelectPattern(select),
            title: String::from(if select {
                tr.title_select
            } else {
                tr.title_deselect
            }),
            prompt: String::from(tr.prompt_wildcard),
            value: String::from("*.*"),
            cursor: 3,
        };
    }

    fn go_parent(&mut self) {
        let pane = &mut self.panes[self.active];
        if let Some(mut z) = pane.zip.take() {
            if z.subpath.is_empty() {
                let leaf = util::parent_path(&z.zip_file)
                    .map(|(_, l)| l)
                    .unwrap_or_default();
                pane.refresh(Some(&leaf));
            } else {
                let (new_sub, leaf) = match z.subpath.rfind('/') {
                    Some(pos) => (
                        String::from(&z.subpath[..pos]),
                        String::from(&z.subpath[pos + 1..]),
                    ),
                    None => (String::new(), z.subpath.clone()),
                };
                z.subpath = new_sub;
                pane.zip = Some(z);
                pane.refresh(Some(&leaf));
            }
            return;
        }
        if let Some((parent, leaf)) = util::parent_path(&pane.path) {
            pane.path = parent;
            pane.refresh(Some(&leaf));
            self.save_state();
        }
    }

    fn enter_current(&mut self) {
        let tr = self.tr();
        let pane = &mut self.panes[self.active];
        let item = match pane.items.get(pane.cursor) {
            Some(it) => it.clone(),
            None => return,
        };
        if item.is_parent {
            self.go_parent();
            return;
        }
        if let Some(ref mut z) = pane.zip {
            if item.is_dir {
                z.subpath = item.zip_path;
                pane.cursor = 0;
                pane.refresh(None);
            } else {
                self.action_view();
            }
            return;
        }
        if item.is_dir {
            pane.path = util::join_path(&pane.path, &item.name);
            pane.cursor = 0;
            pane.refresh(None);
            self.save_state();
            return;
        }
        let full = util::join_path(&pane.path, &item.name);
        if item.is_zip {
            match WinFile::open_read(&full).and_then(|mut f| zip::parse_central_directory(&mut f)) {
                Ok(entries) => {
                    pane.zip = Some(ZipContext {
                        zip_file: full,
                        entries,
                        subpath: String::new(),
                    });
                    pane.cursor = 0;
                    pane.refresh(None);
                    self.status = String::from(tr.status_zip_entered);
                }
                Err(e) => {
                    self.status = String::from(e);
                }
            }
        } else if img::is_image_ext(&item.name) {
            self.action_view();
        } else if util::is_text_ext(&item.name) {
            self.action_edit(false);
        } else {
            fs::shell_open(&full, &pane.path);
        }
    }

    fn action_search(&mut self) {
        let pane = &self.panes[self.active];
        let root = pane.path.clone();
        self.modal = Modal::Search(SearchState {
            root,
            name_query: String::new(),
            name_cursor: 0,
            text_query: String::new(),
            text_cursor: 0,
            focus: 0,
            hits: Vec::new(),
            cursor: 0,
            scroll: 0,
            searched: false,
        });
    }

    fn handle_search_key(&mut self, vk: WORD, ch: char, shift: bool) {
        let jump_to: Option<(String, String, bool)> = match &mut self.modal {
            Modal::Search(ss) => match vk {
                VK_ESCAPE => {
                    self.modal = Modal::None;
                    return;
                }
                VK_TAB => {
                    let max_f = if ss.hits.is_empty() { 1 } else { 2 };
                    if shift {
                        ss.focus = if ss.focus == 0 { max_f } else { ss.focus - 1 };
                    } else {
                        ss.focus = if ss.focus >= max_f { 0 } else { ss.focus + 1 };
                    }
                    return;
                }
                VK_RETURN => {
                    if ss.focus < 2 {
                        ss.hits =
                            fs::search_files(&ss.root, &ss.name_query, &ss.text_query, 400);
                        ss.searched = true;
                        ss.cursor = 0;
                        ss.scroll = 0;
                        if !ss.hits.is_empty() {
                            ss.focus = 2;
                        }
                        return;
                    } else if let Some(hit) = ss.hits.get(ss.cursor) {
                        Some((hit.dir.clone(), hit.name.clone(), false))
                    } else {
                        return;
                    }
                }
                VK_F3 if ss.focus == 2 => {
                    if let Some(hit) = ss.hits.get(ss.cursor) {
                        if !hit.is_dir {
                            Some((hit.dir.clone(), hit.name.clone(), true))
                        } else {
                            return;
                        }
                    } else {
                        return;
                    }
                }
                VK_UP => {
                    if ss.focus == 2 {
                        ss.cursor = ss.cursor.saturating_sub(1);
                        if ss.cursor < ss.scroll {
                            ss.scroll = ss.cursor;
                        }
                    } else if ss.focus == 1 {
                        ss.focus = 0;
                    }
                    return;
                }
                VK_DOWN => {
                    if ss.focus == 0 {
                        ss.focus = 1;
                    } else if ss.focus == 1 && !ss.hits.is_empty() {
                        ss.focus = 2;
                    } else if ss.focus == 2 && !ss.hits.is_empty() {
                        ss.cursor = (ss.cursor + 1).min(ss.hits.len() - 1);
                        let vis = ((self.screen.height as usize).saturating_sub(10)).max(1);
                        if ss.cursor >= ss.scroll + vis {
                            ss.scroll = ss.cursor - vis + 1;
                        }
                    }
                    return;
                }
                _ if ss.focus < 2 => {
                    let (val, cur) = if ss.focus == 0 {
                        (&mut ss.name_query, &mut ss.name_cursor)
                    } else {
                        (&mut ss.text_query, &mut ss.text_cursor)
                    };
                    edit_line_input(val, cur, vk, ch);
                    return;
                }
                _ => return,
            },
            _ => return,
        };

        if let Some((dir, name, view_only)) = jump_to {
            if view_only {
                let full = util::join_path(&dir, &name);
                self.modal = Modal::None;
                self.open_disk_viewer(&full, &name);
            } else {
                self.modal = Modal::None;
                let pane = &mut self.panes[self.active];
                pane.zip = None;
                pane.path = dir;
                pane.refresh(Some(&name));
                self.save_state();
            }
        }
    }

    fn action_rename_attr(&mut self) {
        let pane = &self.panes[self.active];
        if pane.zip.is_some() {
            self.status = String::from(self.tr().status_zip_ro);
            return;
        }
        let indices = pane.action_indices();
        if indices.is_empty() {
            return;
        }
        let orig_names: Vec<String> = indices
            .iter()
            .map(|&i| pane.items[i].name.clone())
            .collect();
        let first = &pane.items[indices[0]];
        let new_name = if orig_names.len() == 1 {
            first.name.clone()
        } else {
            String::new()
        };
        let name_cursor = new_name.chars().count();
        let focus = if orig_names.len() == 1 { 0 } else { 1 };
        self.modal = Modal::RenameAttr {
            orig_names,
            new_name,
            name_cursor,
            readonly: first.is_readonly,
            hidden: first.is_hidden,
            system: first.is_system,
            archive: first.is_archive,
            focus,
        };
    }

    fn handle_rename_attr_key(&mut self, vk: WORD, ch: char, shift: bool) {
        let apply = match &mut self.modal {
            Modal::RenameAttr {
                orig_names,
                new_name,
                name_cursor,
                readonly,
                hidden,
                system,
                archive,
                focus,
            } => {
                let single = orig_names.len() == 1;
                let min_focus = if single { 0 } else { 1 };
                match vk {
                    VK_ESCAPE => {
                        self.modal = Modal::None;
                        return;
                    }
                    VK_RETURN => true,
                    VK_TAB => {
                        if shift {
                            *focus = if *focus <= min_focus { 4 } else { *focus - 1 };
                        } else {
                            *focus = if *focus >= 4 { min_focus } else { *focus + 1 };
                        }
                        return;
                    }
                    VK_UP => {
                        if *focus >= 3 {
                            *focus -= 2;
                        } else if single && *focus >= 1 {
                            *focus = 0;
                        }
                        return;
                    }
                    VK_DOWN => {
                        if *focus == 0 {
                            *focus = 1;
                        } else if *focus <= 2 {
                            *focus += 2;
                        }
                        return;
                    }
                    VK_LEFT if *focus > 1 => {
                        *focus -= 1;
                        return;
                    }
                    VK_RIGHT if *focus >= 1 && *focus < 4 => {
                        *focus += 1;
                        return;
                    }
                    VK_SPACE if *focus >= 1 => {
                        match *focus {
                            1 => *readonly = !*readonly,
                            2 => *hidden = !*hidden,
                            3 => *system = !*system,
                            4 => *archive = !*archive,
                            _ => {}
                        }
                        return;
                    }
                    _ if *focus == 0 => {
                        edit_line_input(new_name, name_cursor, vk, ch);
                        return;
                    }
                    _ => {
                        match ch.to_ascii_uppercase() {
                            'R' => *readonly = !*readonly,
                            'H' => *hidden = !*hidden,
                            'S' => *system = !*system,
                            'A' => *archive = !*archive,
                            _ => {}
                        }
                        return;
                    }
                }
            }
            _ => return,
        };

        if apply {
            let (orig_names, new_name, r, h, s, a) =
                match core::mem::replace(&mut self.modal, Modal::None) {
                    Modal::RenameAttr {
                        orig_names,
                        new_name,
                        readonly,
                        hidden,
                        system,
                        archive,
                        ..
                    } => (orig_names, new_name, readonly, hidden, system, archive),
                    _ => return,
                };
            self.apply_rename_attr(&orig_names, &new_name, r, h, s, a);
        }
    }

    fn apply_rename_attr(
        &mut self,
        orig_names: &[String],
        new_name: &str,
        readonly: bool,
        hidden: bool,
        system: bool,
        archive: bool,
    ) {
        let dir = self.panes[self.active].path.clone();
        let mut select_after: Option<String> = None;

        if orig_names.len() == 1 {
            let old_name = &orig_names[0];
            let trimmed = new_name.trim();
            let target_name = if !trimmed.is_empty() && trimmed != old_name {
                let src = util::join_path(&dir, old_name);
                let dst = util::join_path(&dir, trimmed);
                if let Err(e) = fs::move_disk_item(&src, &dst, false) {
                    self.status = String::from(e);
                    return;
                }
                select_after = Some(String::from(trimmed));
                trimmed
            } else {
                select_after = Some(old_name.clone());
                old_name.as_str()
            };

            let full = util::join_path(&dir, target_name);
            set_rhsa(&full, readonly, hidden, system, archive);
        } else {
            for name in orig_names {
                let full = util::join_path(&dir, name);
                set_rhsa(&full, readonly, hidden, system, archive);
            }
        }

        self.panes[self.active].clear_selection();
        self.panes[self.active].refresh(select_after.as_deref());
        self.panes[self.active ^ 1].refresh(None);
        self.status = String::from(self.tr().status_updated_attr);
    }

    fn action_view(&mut self) {
        let pane = &self.panes[self.active];
        let item = match pane.items.get(pane.cursor) {
            Some(it) if !it.is_parent && !it.is_dir => it.clone(),
            _ => return,
        };

        if let Some(ref z) = pane.zip {
            if let Some(eidx) = item.zip_entry_idx {
                let entry = &z.entries[eidx];
                match fs::extract_zip_entry_to_vec(&z.zip_file, entry, 16 * 1024 * 1024) {
                    Ok(data) => {
                        if img::is_image_ext(&item.name) {
                            if let Ok(decoded) = img::decode_image(&data) {
                                self.modal = Modal::ImageViewer(ImageViewerState {
                                    title: item.name,
                                    raw_bytes: data,
                                    img: decoded,
                                    zoom_pct: 0,
                                    pan_x: 0,
                                    pan_y: 0,
                                });
                                return;
                            }
                        }
                        let mut vs = ViewerState::from_bytes(item.name, entry.uncomp_size, data);
                        vs.rebuild_lines(self.screen.width as usize);
                        self.modal = Modal::Viewer(vs);
                    }
                    Err(e) => self.status = String::from(e),
                }
            }
            return;
        }

        let full = util::join_path(&pane.path, &item.name);
        self.open_disk_viewer(&full, &item.name);
    }

    fn open_disk_viewer(&mut self, full: &str, name: &str) {
        if img::is_image_ext(name) {
            if let Ok((data, _)) = fs::read_disk_file_chunk(full, 0, 16 * 1024 * 1024) {
                if let Ok(decoded) = img::decode_image(&data) {
                    self.modal = Modal::ImageViewer(ImageViewerState {
                        title: String::from(full),
                        raw_bytes: data,
                        img: decoded,
                        zoom_pct: 0,
                        pan_x: 0,
                        pan_y: 0,
                    });
                    return;
                }
            }
        }

        match fs::read_disk_file_chunk(full, 0, 2 * 1024 * 1024) {
            Ok((data, total)) => {
                let mut vs = ViewerState::from_bytes(String::from(full), total, data);
                vs.rebuild_lines(self.screen.width as usize);
                self.modal = Modal::Viewer(vs);
            }
            Err(e) => self.status = String::from(e),
        }
    }

    fn action_edit(&mut self, new_file: bool) {
        let tr = self.tr();
        let pane = &self.panes[self.active];
        if pane.zip.is_some() {
            self.status = String::from(tr.status_no_edit_zip);
            return;
        }
        if new_file {
            self.modal = Modal::Input {
                kind: InputKind::NewFile,
                title: String::from(tr.title_new_file),
                prompt: String::from(tr.prompt_new_file),
                value: String::new(),
                cursor: 0,
            };
            return;
        }
        let item = match pane.items.get(pane.cursor) {
            Some(it) if !it.is_parent && !it.is_dir => it,
            _ => return,
        };
        let full = util::join_path(&pane.path, &item.name);
        match fs::read_disk_file_chunk(&full, 0, 4 * 1024 * 1024) {
            Ok((data, _)) => {
                self.modal = Modal::Editor(EditorState::from_bytes(full, &data));
            }
            Err(e) => self.status = String::from(e),
        }
    }

    fn handle_editor_key(&mut self, vk: WORD, ch: char, ctrl: bool) {
        let rows = (self.screen.height as usize).saturating_sub(2).max(1);
        let cols = (self.screen.width as usize).saturating_sub(6).max(1);
        let tr = self.tr();

        enum EdExit {
            None,
            Save,
            Close(bool), // true = save first
        }
        let mut exit = EdExit::None;

        if let Modal::Editor(ref mut ed) = self.modal {
            if ed.save_prompt {
                let u = ch.to_ascii_uppercase();
                if vk == VK_ESCAPE {
                    ed.save_prompt = false;
                } else if vk == VK_RETURN || u == 'Y' || u == 'I' {
                    exit = EdExit::Close(true);
                } else if u == 'N' {
                    exit = EdExit::Close(false);
                }
            } else if ed.searching {
                match vk {
                    VK_ESCAPE => ed.searching = false,
                    VK_RETURN => {
                        ed.searching = false;
                        ed.search_query = ed.search_input.clone();
                        editor_find_next(ed);
                    }
                    VK_BACK => {
                        ed.search_input.pop();
                    }
                    _ => {
                        if ch >= ' ' && ch != '\x7f' {
                            ed.search_input.push(ch);
                        }
                    }
                }
            } else if ctrl && (vk == 0x53 || vk == 0x46) {
                if vk == 0x53 {
                    exit = EdExit::Save;
                } else {
                    ed.searching = true;
                    ed.search_input.clear();
                }
            } else {
                match vk {
                    VK_F2 => exit = EdExit::Save,
                    VK_F7 => {
                        ed.searching = true;
                        ed.search_input.clear();
                    }
                    VK_ESCAPE | VK_F10 => {
                        if ed.dirty {
                            ed.save_prompt = true;
                        } else {
                            exit = EdExit::Close(false);
                        }
                    }
                    VK_UP => {
                        if ed.cur_line > 0 {
                            ed.cur_line -= 1;
                            let len = ed.lines[ed.cur_line].chars().count();
                            ed.cur_col = ed.cur_col.min(len);
                        }
                    }
                    VK_DOWN => {
                        if ed.cur_line + 1 < ed.lines.len() {
                            ed.cur_line += 1;
                            let len = ed.lines[ed.cur_line].chars().count();
                            ed.cur_col = ed.cur_col.min(len);
                        }
                    }
                    VK_PRIOR => {
                        ed.cur_line = ed.cur_line.saturating_sub(rows);
                        let len = ed.lines[ed.cur_line].chars().count();
                        ed.cur_col = ed.cur_col.min(len);
                    }
                    VK_NEXT => {
                        ed.cur_line = (ed.cur_line + rows).min(ed.lines.len() - 1);
                        let len = ed.lines[ed.cur_line].chars().count();
                        ed.cur_col = ed.cur_col.min(len);
                    }
                    VK_LEFT => {
                        if ed.cur_col > 0 {
                            ed.cur_col -= 1;
                        } else if ed.cur_line > 0 {
                            ed.cur_line -= 1;
                            ed.cur_col = ed.lines[ed.cur_line].chars().count();
                        }
                    }
                    VK_RIGHT => {
                        let len = ed.lines[ed.cur_line].chars().count();
                        if ed.cur_col < len {
                            ed.cur_col += 1;
                        } else if ed.cur_line + 1 < ed.lines.len() {
                            ed.cur_line += 1;
                            ed.cur_col = 0;
                        }
                    }
                    VK_HOME => ed.cur_col = 0,
                    VK_END => ed.cur_col = ed.lines[ed.cur_line].chars().count(),
                    VK_RETURN => {
                        let bidx = char_to_byte_idx(&ed.lines[ed.cur_line], ed.cur_col);
                        let tail = ed.lines[ed.cur_line].split_off(bidx);
                        ed.cur_line += 1;
                        ed.lines.insert(ed.cur_line, tail);
                        ed.cur_col = 0;
                        ed.dirty = true;
                    }
                    VK_BACK => {
                        if ed.cur_col > 0 {
                            let bidx = char_to_byte_idx(&ed.lines[ed.cur_line], ed.cur_col - 1);
                            ed.lines[ed.cur_line].remove(bidx);
                            ed.cur_col -= 1;
                            ed.dirty = true;
                        } else if ed.cur_line > 0 {
                            let removed = ed.lines.remove(ed.cur_line);
                            ed.cur_line -= 1;
                            ed.cur_col = ed.lines[ed.cur_line].chars().count();
                            ed.lines[ed.cur_line].push_str(&removed);
                            ed.dirty = true;
                        }
                    }
                    VK_DELETE => {
                        let len = ed.lines[ed.cur_line].chars().count();
                        if ed.cur_col < len {
                            let bidx = char_to_byte_idx(&ed.lines[ed.cur_line], ed.cur_col);
                            ed.lines[ed.cur_line].remove(bidx);
                            ed.dirty = true;
                        } else if ed.cur_line + 1 < ed.lines.len() {
                            let next = ed.lines.remove(ed.cur_line + 1);
                            ed.lines[ed.cur_line].push_str(&next);
                            ed.dirty = true;
                        }
                    }
                    VK_TAB => {
                        let bidx = char_to_byte_idx(&ed.lines[ed.cur_line], ed.cur_col);
                        ed.lines[ed.cur_line].insert_str(bidx, "    ");
                        ed.cur_col += 4;
                        ed.dirty = true;
                    }
                    _ => {
                        if !ctrl && ch >= ' ' && ch != '\x7f' {
                            let bidx = char_to_byte_idx(&ed.lines[ed.cur_line], ed.cur_col);
                            ed.lines[ed.cur_line].insert(bidx, ch);
                            ed.cur_col += 1;
                            ed.dirty = true;
                        }
                    }
                }
            }
            ed.ensure_visible(rows, cols);
        }

        match exit {
            EdExit::None => {}
            EdExit::Save => {
                if let Modal::Editor(ref mut ed) = self.modal {
                    let bytes = ed.to_bytes();
                    match fs::write_disk_file(&ed.path, &bytes) {
                        Ok(()) => {
                            ed.dirty = false;
                            self.status = String::from(tr.status_saved);
                        }
                        Err(e) => self.status = String::from(e),
                    }
                }
            }
            EdExit::Close(save_first) => {
                let mut leaf_sel: Option<String> = None;
                if save_first {
                    if let Modal::Editor(ref ed) = self.modal {
                        let bytes = ed.to_bytes();
                        if let Err(e) = fs::write_disk_file(&ed.path, &bytes) {
                            self.status = String::from(e);
                            return;
                        }
                        leaf_sel = util::parent_path(&ed.path).map(|(_, l)| l);
                        self.status = String::from(tr.status_saved);
                    }
                } else if let Modal::Editor(ref ed) = self.modal {
                    leaf_sel = util::parent_path(&ed.path).map(|(_, l)| l);
                }
                self.modal = Modal::None;
                self.panes[self.active].refresh(leaf_sel.as_deref());
                self.panes[self.active ^ 1].refresh(None);
            }
        }
    }

    fn handle_image_viewer_key(&mut self, vk: WORD, ch: char) {
        let switch_to_hex = match &mut self.modal {
            Modal::ImageViewer(iv) => {
                match vk {
                    VK_ESCAPE | VK_F3 => {
                        self.modal = Modal::None;
                        return;
                    }
                    VK_SPACE => {
                        iv.zoom_pct = 0;
                        iv.pan_x = 0;
                        iv.pan_y = 0;
                        return;
                    }
                    VK_LEFT => {
                        iv.pan_x -= 4;
                        return;
                    }
                    VK_RIGHT => {
                        iv.pan_x += 4;
                        return;
                    }
                    VK_UP => {
                        iv.pan_y -= 4;
                        return;
                    }
                    VK_DOWN => {
                        iv.pan_y += 4;
                        return;
                    }
                    VK_ADD => {
                        iv.zoom_pct = if iv.zoom_pct == 0 {
                            100
                        } else {
                            (iv.zoom_pct + 25).min(400)
                        };
                        return;
                    }
                    VK_SUBTRACT => {
                        iv.zoom_pct = if iv.zoom_pct == 0 {
                            50
                        } else {
                            iv.zoom_pct.saturating_sub(25).max(25)
                        };
                        return;
                    }
                    _ => match ch {
                        'q' | 'Q' => {
                            self.modal = Modal::None;
                            return;
                        }
                        '+' | '=' => {
                            iv.zoom_pct = if iv.zoom_pct == 0 {
                                100
                            } else {
                                (iv.zoom_pct + 25).min(400)
                            };
                            return;
                        }
                        '-' => {
                            iv.zoom_pct = if iv.zoom_pct == 0 {
                                50
                            } else {
                                iv.zoom_pct.saturating_sub(25).max(25)
                            };
                            return;
                        }
                        'h' | 'H' => true,
                        _ => return,
                    },
                }
            }
            _ => return,
        };

        if switch_to_hex {
            if let Modal::ImageViewer(iv) = core::mem::replace(&mut self.modal, Modal::None) {
                let total = iv.raw_bytes.len() as u64;
                let mut vs = ViewerState::from_bytes(iv.title, total, iv.raw_bytes);
                vs.hex_mode = true;
                vs.rebuild_lines(self.screen.width as usize);
                self.modal = Modal::Viewer(vs);
            }
        }
    }

    fn action_copy(&mut self, copy_in_place: bool) {
        let tr = self.tr();
        let dst_pane = &self.panes[self.active ^ 1];
        if !copy_in_place && dst_pane.zip.is_some() {
            self.status = String::from(tr.status_target_zip_ro);
            return;
        }
        let src_pane = &self.panes[self.active];
        let indices = src_pane.action_indices();
        if indices.is_empty() {
            return;
        }
        let dst_default = if copy_in_place && indices.len() == 1 && src_pane.zip.is_none() {
            src_pane.items[indices[0]].name.clone()
        } else {
            dst_pane.path.clone()
        };
        let prompt = if indices.len() == 1 {
            let mut p = String::from(tr.copy_word);
            p.push('"');
            p.push_str(&src_pane.items[indices[0]].name);
            p.push('"');
            p.push_str(tr.to_word);
            p
        } else {
            let mut p = String::from(tr.copy_word);
            p.push_str(&util::fmt_u64(indices.len() as u64));
            p.push_str(tr.item_s_to);
            p
        };
        let cur = dst_default.chars().count();
        self.modal = Modal::Input {
            kind: InputKind::Copy,
            title: String::from(tr.title_copy),
            prompt,
            value: dst_default,
            cursor: cur,
        };
    }

    fn action_move(&mut self, rename_in_place: bool) {
        let tr = self.tr();
        let src_pane = &self.panes[self.active];
        if src_pane.zip.is_some() {
            self.status = String::from(tr.status_no_move_zip);
            return;
        }
        let dst_pane = &self.panes[self.active ^ 1];
        if !rename_in_place && dst_pane.zip.is_some() {
            self.status = String::from(tr.status_target_zip_ro);
            return;
        }
        let indices = src_pane.action_indices();
        if indices.is_empty() {
            return;
        }
        let default_val = if rename_in_place && indices.len() == 1 {
            src_pane.items[indices[0]].name.clone()
        } else {
            dst_pane.path.clone()
        };
        let prompt = if indices.len() == 1 {
            let mut p = String::from(tr.move_word);
            p.push('"');
            p.push_str(&src_pane.items[indices[0]].name);
            p.push('"');
            p.push_str(tr.to_word);
            p
        } else {
            let mut p = String::from(tr.move_word);
            p.push_str(&util::fmt_u64(indices.len() as u64));
            p.push_str(tr.item_s_to);
            p
        };
        let cur = default_val.chars().count();
        self.modal = Modal::Input {
            kind: InputKind::Move,
            title: String::from(tr.title_move),
            prompt,
            value: default_val,
            cursor: cur,
        };
    }

    fn action_mkdir(&mut self) {
        let tr = self.tr();
        if self.panes[self.active].zip.is_some() {
            self.status = String::from(tr.status_no_mkdir_zip);
            return;
        }
        self.modal = Modal::Input {
            kind: InputKind::MkDir,
            title: String::from(tr.title_mkdir),
            prompt: String::from(tr.prompt_mkdir),
            value: String::new(),
            cursor: 0,
        };
    }

    fn action_delete(&mut self) {
        let tr = self.tr();
        let pane = &self.panes[self.active];
        if pane.zip.is_some() {
            self.status = String::from(tr.status_no_del_zip);
            return;
        }
        let indices = pane.action_indices();
        if indices.is_empty() {
            return;
        }
        let msg = if indices.len() == 1 {
            let mut s = String::from(tr.delete_word);
            s.push('"');
            s.push_str(&pane.items[indices[0]].name);
            s.push_str("\"?");
            s
        } else {
            let mut s = String::from(tr.delete_word);
            s.push_str(&util::fmt_u64(indices.len() as u64));
            s.push_str(tr.selected_items_q);
            s
        };
        self.modal = Modal::Confirm {
            kind: ConfirmKind::Delete,
            title: String::from(tr.title_confirm_del),
            message: msg,
            danger: true,
        };
    }

    fn action_check_updates(&mut self, force: bool) {
        if !force {
            if let Some(ref rel) = self.latest_release {
                self.modal = Modal::Update(UpdateModalState {
                    state: UpdateStatus::Ready(rel.clone()),
                });
                return;
            }
        }
        self.modal = Modal::Update(UpdateModalState {
            state: UpdateStatus::Checking,
        });
        self.draw();
        match updater::check_latest_release() {
            Ok(rel) => {
                self.latest_release = Some(rel.clone());
                self.last_check_tick = unsafe { GetTickCount64() };
                self.modal = Modal::Update(UpdateModalState {
                    state: UpdateStatus::Ready(rel),
                });
            }
            Err(e) => {
                self.modal = Modal::Update(UpdateModalState {
                    state: UpdateStatus::Error(e),
                });
            }
        }
    }

    fn handle_update_key(&mut self, vk: WORD, ch: char) {
        let up = ch.to_ascii_uppercase();
        if vk == VK_ESCAPE {
            self.modal = Modal::None;
            return;
        }
        if up == 'R' {
            self.action_check_updates(true);
            return;
        }
        let dl_url = match &self.modal {
            Modal::Update(us) => match &us.state {
                UpdateStatus::Ready(rel) if rel.is_newer => {
                    if vk == VK_RETURN || up == 'U' || up == 'F' {
                        Some(rel.download_url.clone())
                    } else {
                        None
                    }
                }
                _ => {
                    if vk == VK_RETURN {
                        self.modal = Modal::None;
                    }
                    None
                }
            },
            _ => None,
        };
        if let Some(url) = dl_url {
            self.status = String::from(self.tr().upd_downloading);
            self.draw();
            match updater::download_and_replace_self(&url) {
                Ok(exe_path) => {
                    self.save_state();
                    self.screen.leave_raw_mode();
                    if launch_detached(&exe_path).is_ok() {
                        unsafe { ExitProcess(0) };
                    }
                    self.screen.enter_raw_mode();
                    self.modal = Modal::None;
                    self.status = String::from("Updated! Please restart Rcommander.");
                }
                Err(e) => {
                    self.modal = Modal::Update(UpdateModalState {
                        state: UpdateStatus::Error(e),
                    });
                }
            }
        }
    }

    fn action_pack_zip(&mut self) {
        let tr = self.tr();
        let src_pane = &self.panes[self.active];
        if src_pane.zip.is_some() {
            self.status = String::from(tr.status_zip_ro);
            return;
        }
        let dst_pane = &self.panes[self.active ^ 1];
        if dst_pane.zip.is_some() {
            self.status = String::from(tr.status_target_zip_ro);
            return;
        }
        let indices = src_pane.action_indices();
        if indices.is_empty() {
            return;
        }
        let mut zip_name = if indices.len() == 1 {
            let n = &src_pane.items[indices[0]].name;
            let stem = match n.rfind('.') {
                Some(p) if p > 0 && !src_pane.items[indices[0]].is_dir => &n[..p],
                _ => n.as_str(),
            };
            String::from(stem)
        } else {
            String::from("archive")
        };
        zip_name.push_str(".zip");
        let dst_default = util::join_path(&dst_pane.path, &zip_name);
        let cur = dst_default.chars().count();
        self.modal = Modal::Input {
            kind: InputKind::PackZip,
            title: String::from(tr.title_pack),
            prompt: String::from(tr.prompt_pack),
            value: dst_default,
            cursor: cur,
        };
    }

    fn action_extract_zip(&mut self) {
        let tr = self.tr();
        let src_pane = &self.panes[self.active];
        let dst_pane = &self.panes[self.active ^ 1];
        if dst_pane.zip.is_some() {
            self.status = String::from(tr.status_target_disk);
            return;
        }
        let has_zip_target = if src_pane.zip.is_some() {
            true
        } else {
            src_pane
                .items
                .get(src_pane.cursor)
                .map(|x| x.is_zip)
                .unwrap_or(false)
        };
        if !has_zip_target {
            self.status = String::from(tr.status_select_zip);
            return;
        }
        let dst_default = dst_pane.path.clone();
        let cur = dst_default.chars().count();
        self.modal = Modal::Input {
            kind: InputKind::ExtractZip,
            title: String::from(tr.title_extract),
            prompt: String::from(tr.prompt_extract),
            value: dst_default,
            cursor: cur,
        };
    }

    fn handle_drives_key(&mut self, vk: WORD, ch: char) {
        let (pane_idx, selected_root) = match &mut self.modal {
            Modal::Drives {
                pane_idx,
                drives,
                cursor,
            } => match vk {
                VK_ESCAPE => {
                    self.modal = Modal::None;
                    return;
                }
                VK_UP => {
                    *cursor = cursor.saturating_sub(1);
                    return;
                }
                VK_DOWN => {
                    if !drives.is_empty() {
                        *cursor = (*cursor + 1).min(drives.len() - 1);
                    }
                    return;
                }
                VK_RETURN => {
                    let root = drives.get(*cursor).map(|d| d.root.clone());
                    (*pane_idx, root)
                }
                _ => {
                    let up = ch.to_ascii_uppercase();
                    if up.is_ascii_alphabetic() {
                        let root = drives
                            .iter()
                            .find(|d| d.letter == up)
                            .map(|d| d.root.clone());
                        (*pane_idx, root)
                    } else {
                        return;
                    }
                }
            },
            _ => return,
        };
        if let Some(root) = selected_root {
            self.panes[pane_idx].zip = None;
            self.panes[pane_idx].path = root;
            self.panes[pane_idx].cursor = 0;
            self.panes[pane_idx].refresh(None);
            self.modal = Modal::None;
            self.save_state();
        }
    }

    fn handle_input_key(&mut self, vk: WORD, ch: char) {
        let submitted = match &mut self.modal {
            Modal::Input {
                kind,
                value,
                cursor,
                ..
            } => match vk {
                VK_ESCAPE => {
                    self.modal = Modal::None;
                    return;
                }
                VK_RETURN => Some((*kind, value.clone())),
                _ => {
                    edit_line_input(value, cursor, vk, ch);
                    return;
                }
            },
            _ => return,
        };

        if let Some((kind, val)) = submitted {
            self.modal = Modal::None;
            self.execute_input(kind, val);
        }
    }

    fn execute_input(&mut self, kind: InputKind, val: String) {
        let tr = self.tr();
        let trimmed = val.trim();
        if trimmed.is_empty() {
            return;
        }
        match kind {
            InputKind::SelectPattern(select) => {
                for it in &mut self.panes[self.active].items {
                    if !it.is_parent && util::wildcard_match(trimmed, &it.name) {
                        it.selected = select;
                    }
                }
            }
            InputKind::NewFile => {
                let target = if trimmed.contains(':') || trimmed.starts_with('\\') {
                    String::from(trimmed)
                } else {
                    util::join_path(&self.panes[self.active].path, trimmed)
                };
                if fs::file_exists(&target) {
                    if let Ok((data, _)) = fs::read_disk_file_chunk(&target, 0, 4 * 1024 * 1024) {
                        self.modal = Modal::Editor(EditorState::from_bytes(target, &data));
                    }
                } else {
                    self.modal = Modal::Editor(EditorState::from_bytes(target, &[]));
                }
            }
            InputKind::MkDir => {
                let target = if trimmed.contains(':') || trimmed.starts_with('\\') {
                    String::from(trimmed)
                } else {
                    util::join_path(&self.panes[self.active].path, trimmed)
                };
                match fs::create_dir(&target) {
                    Ok(()) => {
                        let leaf = util::parent_path(&target)
                            .map(|(_, l)| l)
                            .unwrap_or_else(|| String::from(trimmed));
                        self.panes[self.active].refresh(Some(&leaf));
                        self.panes[self.active ^ 1].refresh(None);
                        self.status = String::from(tr.status_dir_created);
                    }
                    Err(e) => self.status = String::from(e),
                }
            }
            InputKind::PackZip => {
                let mut dst_zip = if trimmed.contains('\\') || trimmed.contains(':') {
                    String::from(trimmed)
                } else {
                    util::join_path(&self.panes[self.active ^ 1].path, trimmed)
                };
                if !util::is_zip_ext(&dst_zip) {
                    dst_zip.push_str(".zip");
                }
                let src = &self.panes[self.active];
                let indices = src.action_indices();
                let items: Vec<(&str, bool)> = indices
                    .iter()
                    .map(|&i| (src.items[i].name.as_str(), src.items[i].is_dir))
                    .collect();
                match fs::pack_to_zip(&src.path, &items, &dst_zip) {
                    Ok(n) => {
                        self.panes[self.active].clear_selection();
                        self.panes[0].refresh(None);
                        self.panes[1].refresh(None);
                        let mut s = String::from(tr.status_packed);
                        s.push_str(&util::fmt_u64(n));
                        s.push_str(tr.status_files_suffix);
                        self.status = s;
                    }
                    Err(e) => self.status = String::from(e),
                }
            }
            InputKind::ExtractZip => {
                let dst = util::normalize_dir(trimmed);
                let src = &self.panes[self.active];
                let res = if let Some(ref z) = src.zip {
                    fs::extract_from_zip(&z.zip_file, &z.entries, "", &[], &dst, true)
                } else if let Some(it) = src.items.get(src.cursor) {
                    let zp = util::join_path(&src.path, &it.name);
                    WinFile::open_read(&zp)
                        .and_then(|mut f| zip::parse_central_directory(&mut f))
                        .and_then(|entries| fs::extract_from_zip(&zp, &entries, "", &[], &dst, true))
                } else {
                    Ok(0)
                };
                match res {
                    Ok(n) => {
                        self.panes[0].refresh(None);
                        self.panes[1].refresh(None);
                        let mut s = String::from(tr.status_extracted);
                        s.push_str(&util::fmt_u64(n));
                        s.push_str(tr.status_files_suffix);
                        self.status = s;
                    }
                    Err(e) => self.status = String::from(e),
                }
            }
            InputKind::Copy => {
                let from_zip = self.panes[self.active].zip.is_some();
                let dst_root = String::from(trimmed);
                if self.any_destination_exists(&dst_root, false) {
                    self.modal = Modal::Confirm {
                        kind: ConfirmKind::OverwriteCopy { dst_root, from_zip },
                        title: String::from(tr.title_overwrite),
                        message: String::from(tr.msg_overwrite),
                        danger: false,
                    };
                } else {
                    self.run_copy(&dst_root, from_zip, true);
                }
            }
            InputKind::Move => {
                let dst_root = String::from(trimmed);
                if self.any_destination_exists(&dst_root, true) {
                    self.modal = Modal::Confirm {
                        kind: ConfirmKind::OverwriteMove { dst_root },
                        title: String::from(tr.title_overwrite),
                        message: String::from(tr.msg_overwrite),
                        danger: false,
                    };
                } else {
                    self.run_move(&dst_root, true);
                }
            }
        }
    }

    fn any_destination_exists(&self, dst_root: &str, is_move: bool) -> bool {
        let src = &self.panes[self.active];
        let indices = src.action_indices();
        if indices.len() == 1 && !dst_root.ends_with('\\') && !fs::is_dir_path(dst_root) {
            let full_dst = if is_move && !dst_root.contains('\\') && !dst_root.contains(':') {
                util::join_path(&src.path, dst_root)
            } else {
                String::from(dst_root)
            };
            return fs::file_exists(&full_dst);
        }
        for i in indices {
            let candidate = util::join_path(dst_root, &src.items[i].name);
            if fs::file_exists(&candidate) {
                return true;
            }
        }
        false
    }

    fn run_copy(&mut self, dst_root: &str, from_zip: bool, overwrite: bool) {
        let tr = self.tr();
        let src = &self.panes[self.active];
        let indices = src.action_indices();
        if indices.is_empty() {
            return;
        }
        if from_zip {
            let z = match &src.zip {
                Some(z) => z.clone(),
                None => return,
            };
            let targets: Vec<(&str, bool)> = indices
                .iter()
                .map(|&i| (src.items[i].zip_path.as_str(), src.items[i].is_dir))
                .collect();
            match fs::extract_from_zip(
                &z.zip_file,
                &z.entries,
                &z.subpath,
                &targets,
                dst_root,
                overwrite,
            ) {
                Ok(n) => {
                    self.panes[self.active].clear_selection();
                    self.panes[self.active ^ 1].refresh(None);
                    let mut s = String::from(tr.status_extracted);
                    s.push_str(&util::fmt_u64(n));
                    s.push_str(tr.status_extracted_zip);
                    self.status = s;
                }
                Err(e) => self.status = String::from(e),
            }
            return;
        }

        let single_rename =
            indices.len() == 1 && !dst_root.ends_with('\\') && !fs::is_dir_path(dst_root);
        if !single_rename {
            if let Err(e) = fs::ensure_dir_all(dst_root) {
                self.status = String::from(e);
                return;
            }
        }
        let mut total = 0u64;
        for i in indices {
            let name = &src.items[i].name;
            let s_path = util::join_path(&src.path, name);
            let d_path = if single_rename {
                if !dst_root.contains('\\') && !dst_root.contains(':') {
                    util::join_path(&src.path, dst_root)
                } else {
                    if let Some((p, _)) = util::parent_path(dst_root) {
                        let _ = fs::ensure_dir_all(&p);
                    }
                    String::from(dst_root)
                }
            } else {
                util::join_path(dst_root, name)
            };
            if util::eq_ignore_ascii_case(&s_path, &d_path) {
                continue;
            }
            match fs::copy_disk_recursive(&s_path, &d_path, overwrite) {
                Ok(n) => total += n,
                Err(e) => {
                    self.status = String::from(e);
                    return;
                }
            }
        }
        self.panes[self.active].clear_selection();
        self.panes[0].refresh(None);
        self.panes[1].refresh(None);
        let mut s = String::from(tr.status_copied);
        s.push_str(&util::fmt_u64(total));
        s.push_str(tr.status_files_suffix);
        self.status = s;
    }

    fn run_move(&mut self, dst_root: &str, overwrite: bool) {
        let tr = self.tr();
        let src = &self.panes[self.active];
        let indices = src.action_indices();
        if indices.is_empty() {
            return;
        }
        let single_rename =
            indices.len() == 1 && !dst_root.ends_with('\\') && !fs::is_dir_path(dst_root);
        if !single_rename {
            if let Err(e) = fs::ensure_dir_all(dst_root) {
                self.status = String::from(e);
                return;
            }
        }
        let mut moved = 0u64;
        let mut last_name: Option<String> = None;
        for i in indices {
            let name = &src.items[i].name;
            let s_path = util::join_path(&src.path, name);
            let d_path = if single_rename {
                if !dst_root.contains('\\') && !dst_root.contains(':') {
                    last_name = Some(String::from(dst_root));
                    util::join_path(&src.path, dst_root)
                } else {
                    String::from(dst_root)
                }
            } else {
                util::join_path(dst_root, name)
            };
            if util::eq_ignore_ascii_case(&s_path, &d_path) {
                continue;
            }
            match fs::move_disk_item(&s_path, &d_path, overwrite) {
                Ok(()) => moved += 1,
                Err(e) => {
                    self.status = String::from(e);
                    self.panes[0].refresh(None);
                    self.panes[1].refresh(None);
                    return;
                }
            }
        }
        self.panes[self.active].refresh(last_name.as_deref());
        self.panes[self.active ^ 1].refresh(None);
        let mut s = String::from(tr.status_moved);
        s.push_str(&util::fmt_u64(moved));
        s.push_str(tr.status_items_suffix);
        self.status = s;
    }

    fn handle_confirm_key(&mut self, vk: WORD, ch: char) {
        let yes = match vk {
            VK_RETURN => true,
            VK_ESCAPE => false,
            _ => {
                let u = ch.to_ascii_uppercase();
                if u == 'Y' || u == 'I' {
                    true
                } else if u == 'N' {
                    false
                } else {
                    return;
                }
            }
        };
        let kind = match core::mem::replace(&mut self.modal, Modal::None) {
            Modal::Confirm { kind, .. } => kind,
            _ => return,
        };
        let tr = self.tr();
        if !yes {
            self.status = String::from(tr.status_cancelled);
            return;
        }
        match kind {
            ConfirmKind::Delete => {
                let pane = &self.panes[self.active];
                let indices = pane.action_indices();
                let mut count = 0u64;
                for i in indices {
                    let target = util::join_path(&pane.path, &pane.items[i].name);
                    match fs::delete_disk_recursive(&target) {
                        Ok(n) => count += n,
                        Err(e) => {
                            self.status = String::from(e);
                            self.panes[self.active].refresh(None);
                            return;
                        }
                    }
                }
                self.panes[self.active].refresh(None);
                self.panes[self.active ^ 1].refresh(None);
                let mut s = String::from(tr.status_deleted);
                s.push_str(&util::fmt_u64(count));
                s.push_str(tr.status_items_suffix);
                self.status = s;
            }
            ConfirmKind::OverwriteCopy { dst_root, from_zip } => {
                self.run_copy(&dst_root, from_zip, true);
            }
            ConfirmKind::OverwriteMove { dst_root } => {
                self.run_move(&dst_root, true);
            }
        }
    }

    fn handle_viewer_key(&mut self, vk: WORD, ch: char) {
        let screen_w = self.screen.width as usize;
        let screen_h = (self.screen.height as usize).saturating_sub(2).max(1);
        let v = match &mut self.modal {
            Modal::Viewer(v) => v,
            _ => return,
        };
        if v.searching {
            match vk {
                VK_ESCAPE => {
                    v.searching = false;
                }
                VK_RETURN => {
                    v.searching = false;
                    v.search_query = v.search_input.clone();
                    viewer_find_next(v, true);
                }
                VK_BACK => {
                    v.search_input.pop();
                }
                _ => {
                    if ch >= ' ' && ch != '\x7f' {
                        v.search_input.push(ch);
                    }
                }
            }
            return;
        }

        let max_line = v.lines.len().saturating_sub(1);
        match vk {
            VK_ESCAPE | VK_F3 => {
                self.modal = Modal::None;
                return;
            }
            VK_UP => v.scroll_line = v.scroll_line.saturating_sub(1),
            VK_DOWN => v.scroll_line = (v.scroll_line + 1).min(max_line),
            VK_PRIOR => v.scroll_line = v.scroll_line.saturating_sub(screen_h),
            VK_NEXT => v.scroll_line = (v.scroll_line + screen_h).min(max_line),
            VK_HOME => {
                v.scroll_line = 0;
                v.scroll_col = 0;
            }
            VK_END => v.scroll_line = v.lines.len().saturating_sub(screen_h),
            VK_LEFT => v.scroll_col = v.scroll_col.saturating_sub(4),
            VK_RIGHT => v.scroll_col += 4,
            VK_F4 => {
                v.hex_mode = !v.hex_mode;
                v.scroll_line = 0;
                v.scroll_col = 0;
                v.rebuild_lines(screen_w);
            }
            VK_F7 => {
                v.searching = true;
                v.search_input.clear();
            }
            _ => match ch {
                'q' | 'Q' => {
                    self.modal = Modal::None;
                    return;
                }
                'h' | 'H' => {
                    v.hex_mode = !v.hex_mode;
                    v.scroll_line = 0;
                    v.scroll_col = 0;
                    v.rebuild_lines(screen_w);
                }
                'w' | 'W' => {
                    v.wrap = !v.wrap;
                    v.scroll_col = 0;
                    v.rebuild_lines(screen_w);
                }
                '/' => {
                    v.searching = true;
                    v.search_input.clear();
                }
                'n' => viewer_find_next(v, false),
                _ => {}
            },
        }
    }
}

impl Drop for App {
    fn drop(&mut self) {
        self.save_state();
    }
}

fn build_fetch_lines(snap: &SystemSnapshot, tr: &Strings, w: i16, h: i16) -> Vec<(String, bool)> {
    let mut rows = Vec::new();

    let mut hdr = snap.user.clone();
    hdr.push('@');
    hdr.push_str(&snap.host);
    hdr.push_str("  [Rcommander v");
    hdr.push_str(env!("CARGO_PKG_VERSION"));
    hdr.push(']');
    rows.push((hdr, true));

    let mut os_line = String::from(tr.fetch_lbl_os);
    os_line.push(' ');
    os_line.push_str(&snap.os);
    rows.push((os_line, false));

    let mut up_line = String::from(tr.fetch_lbl_up);
    up_line.push(' ');
    up_line.push_str(&snap.uptime);
    up_line.push_str("  |  ");
    up_line.push_str(&util::fmt_u64(w as u64));
    up_line.push('x');
    up_line.push_str(&util::fmt_u64(h as u64));
    rows.push((up_line, false));

    let mut cpu_line = String::from(tr.fetch_lbl_cpu);
    cpu_line.push(' ');
    cpu_line.push_str(&snap.cpu_name);
    cpu_line.push_str(" (");
    cpu_line.push_str(&util::fmt_u64(snap.cpu_cores as u64));
    cpu_line.push(' ');
    cpu_line.push_str(tr.fetch_cores);
    cpu_line.push(')');
    if let Some(pct) = snap.cpu_pct {
        cpu_line.push_str(" [");
        cpu_line.push_str(&util::fmt_u64(pct as u64));
        cpu_line.push_str("%]");
    }
    rows.push((cpu_line, false));

    let mut ram_line = String::from(tr.fetch_lbl_ram);
    ram_line.push(' ');
    ram_line.push_str(&util::format_size_human(snap.ram_used));
    ram_line.push(' ');
    ram_line.push_str(tr.fetch_used);
    ram_line.push_str(" / ");
    ram_line.push_str(&util::format_size_human(snap.ram_free));
    ram_line.push(' ');
    ram_line.push_str(tr.fetch_free);
    ram_line.push_str(" (");
    ram_line.push_str(&util::format_size_human(snap.ram_total));
    ram_line.push_str(", ");
    ram_line.push_str(&util::fmt_u64(snap.ram_pct as u64));
    ram_line.push_str("%)");
    rows.push((ram_line, false));

    if snap.gpus.is_empty() {
        let mut g = String::from(tr.fetch_lbl_gpu);
        g.push_str(" N/A");
        rows.push((g, false));
    } else {
        for (i, gpu) in snap.gpus.iter().enumerate() {
            let mut line = String::from(if i == 0 { tr.fetch_lbl_gpu } else { "           " });
            if i == 0 {
                line.push(' ');
            }
            line.push_str(&gpu.name);
            line.push_str(" (");
            if gpu.vram_mb >= 512 {
                line.push_str(&util::format_size_human(gpu.vram_mb * 1024 * 1024));
            } else {
                line.push_str(tr.fetch_igpu);
                if gpu.vram_mb > 0 {
                    line.push(' ');
                    line.push_str(&util::fmt_u64(gpu.vram_mb));
                    line.push_str(" MB");
                }
            }
            line.push(')');
            rows.push((line, false));
        }
    }

    // Physical disks summary (SSD vs HDD)
    let mut disk_hdr = String::from(tr.fetch_lbl_disk);
    disk_hdr.push(' ');
    disk_hdr.push_str(&util::fmt_u64(snap.ssd_count as u64));
    disk_hdr.push_str(" SSD, ");
    disk_hdr.push_str(&util::fmt_u64(snap.hdd_count as u64));
    disk_hdr.push_str(" HDD (");
    disk_hdr.push_str(&util::fmt_u64(snap.phys_disks.len() as u64));
    disk_hdr.push(' ');
    disk_hdr.push_str(tr.fetch_disks);
    disk_hdr.push(')');
    rows.push((disk_hdr, false));

    for pd in &snap.phys_disks {
        let mut line = String::from("  #");
        line.push_str(&util::fmt_u64(pd.index as u64));
        line.push_str(" [");
        line.push_str(pd.kind);
        line.push('/');
        line.push_str(pd.bus);
        line.push_str("] ");
        line.push_str(&pd.model);
        if pd.size_bytes > 0 {
            line.push_str(" - ");
            line.push_str(&util::format_size_human(pd.size_bytes));
        }
        rows.push((line, false));
    }

    for (i, vol) in snap.volumes.iter().enumerate() {
        let mut line = String::from(if i == 0 { tr.fetch_lbl_vol } else { "           " });
        if i == 0 {
            line.push(' ');
        }
        line.push_str(&vol.root);
        if !vol.label.is_empty() {
            line.push_str(" [");
            line.push_str(&vol.label);
            line.push(']');
        }
        line.push(' ');
        line.push_str(&util::format_size_human(vol.free_bytes));
        line.push(' ');
        line.push_str(tr.fetch_free);
        line.push_str(" / ");
        line.push_str(&util::format_size_human(vol.total_bytes));
        line.push(' ');
        line.push_str(tr.fetch_total);
        rows.push((line, false));
    }

    if snap.nets.is_empty() {
        let mut nl = String::from(tr.fetch_lbl_net);
        nl.push(' ');
        nl.push_str(tr.fetch_no_net);
        rows.push((nl, false));
    } else {
        for (i, net) in snap.nets.iter().enumerate() {
            let mut line = String::from(if i == 0 { tr.fetch_lbl_net } else { "           " });
            if i == 0 {
                line.push(' ');
            }
            line.push_str(&net.alias);
            line.push_str(" (");
            line.push_str(&util::fmt_u64(net.link_mbps));
            line.push_str(" Mbps)  ↓ ");
            line.push_str(&util::format_size_human(net.rx_bps));
            line.push_str("/s  ↑ ");
            line.push_str(&util::format_size_human(net.tx_bps));
            line.push_str("/s");
            rows.push((line, false));
        }
    }

    rows
}

fn wrap_fetch_lines(raw: &[(String, bool)], max_w: usize) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    let w = max_w.max(12);
    for (line, is_hdr) in raw {
        let chars: Vec<char> = line.chars().collect();
        if chars.len() <= w {
            out.push((line.clone(), *is_hdr));
        } else {
            let mut pos = 0usize;
            while pos < chars.len() {
                let take = if pos == 0 { w } else { w.saturating_sub(12).max(8) };
                let end = (pos + take).min(chars.len());
                let mut seg = String::new();
                if pos > 0 {
                    seg.push_str("            ");
                }
                for &c in &chars[pos..end] {
                    seg.push(c);
                }
                out.push((seg, *is_hdr));
                pos = end;
            }
        }
    }
    out
}

fn set_rhsa(full: &str, readonly: bool, hidden: bool, system: bool, archive: bool) {
    let base = fs::get_file_attrs(full).unwrap_or(0)
        & !(FILE_ATTRIBUTE_READONLY
            | FILE_ATTRIBUTE_HIDDEN
            | FILE_ATTRIBUTE_SYSTEM
            | FILE_ATTRIBUTE_ARCHIVE);
    let mut new_attrs = base;
    if readonly {
        new_attrs |= FILE_ATTRIBUTE_READONLY;
    }
    if hidden {
        new_attrs |= FILE_ATTRIBUTE_HIDDEN;
    }
    if system {
        new_attrs |= FILE_ATTRIBUTE_SYSTEM;
    }
    if archive {
        new_attrs |= FILE_ATTRIBUTE_ARCHIVE;
    }
    let _ = fs::set_file_attrs(full, new_attrs);
}

fn draw_input_box(
    screen: &mut Screen,
    x: i16,
    y: i16,
    box_w: usize,
    value: &str,
    cursor: usize,
    focused: bool,
) {
    let chars: Vec<char> = value.chars().collect();
    let start_ch = if cursor >= box_w {
        cursor - box_w + 1
    } else {
        0
    };
    let visible: String = chars.iter().skip(start_ch).take(box_w).collect();
    let st = if focused {
        StyleId::DialogInput
    } else {
        StyleId::DialogBg
    };
    screen.draw_text_padded(x, y, box_w as i16, &visible, st);
    if focused {
        let cur_x = x + (cursor - start_ch) as i16;
        if cur_x < x + box_w as i16 {
            let cur_ch = chars.get(cursor).copied().unwrap_or(' ');
            screen.set_cell(cur_x, y, cur_ch, StyleId::CursorActive);
        }
    }
}

fn edit_line_input(value: &mut String, cursor: &mut usize, vk: WORD, ch: char) {
    match vk {
        VK_LEFT => *cursor = cursor.saturating_sub(1),
        VK_RIGHT => {
            let len = value.chars().count();
            if *cursor < len {
                *cursor += 1;
            }
        }
        VK_HOME => *cursor = 0,
        VK_END => *cursor = value.chars().count(),
        VK_BACK => {
            if *cursor > 0 {
                let idx = char_to_byte_idx(value, *cursor - 1);
                value.remove(idx);
                *cursor -= 1;
            }
        }
        VK_DELETE => {
            let len = value.chars().count();
            if *cursor < len {
                let idx = char_to_byte_idx(value, *cursor);
                value.remove(idx);
            }
        }
        _ => {
            if ch >= ' ' && ch != '\x7f' {
                let idx = char_to_byte_idx(value, *cursor);
                value.insert(idx, ch);
                *cursor += 1;
            }
        }
    }
}

fn editor_find_next(ed: &mut EditorState) {
    if ed.search_query.is_empty() {
        return;
    }
    let q = ed.search_query.to_ascii_lowercase();
    for i in ed.cur_line..ed.lines.len() {
        let low = ed.lines[i].to_ascii_lowercase();
        let start_col = if i == ed.cur_line {
            char_to_byte_idx(&low, ed.cur_col + 1)
        } else {
            0
        };
        if start_col <= low.len() {
            if let Some(pos) = low[start_col..].find(&q) {
                ed.cur_line = i;
                ed.cur_col = low[..start_col + pos].chars().count();
                return;
            }
        }
    }
}

fn viewer_find_next(v: &mut ViewerState, from_current: bool) {
    if v.search_query.is_empty() {
        return;
    }
    let start = if from_current {
        v.scroll_line
    } else {
        (v.scroll_line + 1).min(v.lines.len().saturating_sub(1))
    };
    let q = v.search_query.to_ascii_lowercase();
    for idx in start..v.lines.len() {
        let (s, e) = v.lines[idx];
        let text = String::from_utf8_lossy(&v.data[s..e]).to_ascii_lowercase();
        if text.contains(&q) {
            v.scroll_line = idx;
            return;
        }
    }
}

fn char_to_byte_idx(s: &str, char_idx: usize) -> usize {
    s.char_indices()
        .nth(char_idx)
        .map(|(i, _)| i)
        .unwrap_or(s.len())
}

fn push_2d(s: &mut String, v: u8) {
    s.push((b'0' + (v / 10) % 10) as char);
    s.push((b'0' + (v % 10)) as char);
}

fn format_hex_line(offset: usize, bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut s = String::with_capacity(80);
    for shift in (0..8).rev() {
        let nib = (offset >> (shift * 4)) & 0xF;
        s.push(HEX[nib] as char);
    }
    s.push_str("  ");
    for i in 0..16 {
        if i == 8 {
            s.push(' ');
        }
        if i < bytes.len() {
            let b = bytes[i];
            s.push(HEX[(b >> 4) as usize] as char);
            s.push(HEX[(b & 0xF) as usize] as char);
            s.push(' ');
        } else {
            s.push_str("   ");
        }
    }
    s.push_str(" |");
    for &b in bytes {
        if b >= 0x20 && b < 0x7F {
            s.push(b as char);
        } else {
            s.push('.');
        }
    }
    s.push('|');
    s
}
