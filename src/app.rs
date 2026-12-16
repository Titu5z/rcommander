use alloc::string::String;
use alloc::vec::Vec;

use crate::config::{self, AppConfig};
use crate::fs::{self, DriveInfo, FileItem, SortField, WinFile};
use crate::lang::{Lang, Strings};
use crate::theme::{StyleId, ThemeId};
use crate::tui::{Event, Screen};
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
    RenameAttr,
    View,
    Edit,
    Copy,
    Move,
    MkDir,
    Delete,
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
    ShowAbout,
}

const ACTIONS_FILES: [MenuAction; 9] = [
    MenuAction::RenameAttr,
    MenuAction::View,
    MenuAction::Edit,
    MenuAction::Copy,
    MenuAction::Move,
    MenuAction::MkDir,
    MenuAction::Delete,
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
const ACTIONS_HELP: [MenuAction; 2] = [MenuAction::ShowHelp, MenuAction::ShowAbout];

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

fn menu_entries(tr: &'static Strings, menu_idx: usize) -> (&'static [&'static str], &'static [MenuAction]) {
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
    Confirm {
        kind: ConfirmKind,
        title: String,
        message: String,
        danger: bool,
    },
    Viewer(ViewerState),
}

#[derive(Clone, Copy)]
enum InputKind {
    Copy,
    Move,
    MkDir,
    ExtractZip,
    SelectPattern(bool),
}

#[derive(Clone)]
enum ConfirmKind {
    Delete,
    OverwriteCopy { dst_root: String, from_zip: bool },
    OverwriteMove { dst_root: String },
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
}

impl App {
    pub fn new(start_dir: String) -> Result<Self, &'static str> {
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
        })
    }

    #[inline]
    fn tr(&self) -> &'static Strings {
        self.lang.strings()
    }

    pub fn run(&mut self) {
        while self.running {
            self.draw();
            match self.screen.read_event() {
                Some(ev) => self.handle_event(ev),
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
        let mut badge = String::from(" [");
        badge.push_str(self.screen.theme.name());
        badge.push('|');
        badge.push_str(self.lang.code());
        badge.push_str("] ");
        let bw = badge.chars().count() as i16;
        let menu_end = spans[4].0 + spans[4].1;
        if w > menu_end + bw + 1 {
            self.screen
                .draw_text(w - bw - 1, 0, bw, &badge, StyleId::MenuHotkey);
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
                        let take = lbl.chars().count().min(23);
                        for ch in lbl.chars().take(take) {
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
                let mw = 48i16.min(w - 2);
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
                    " Rcommander ",
                    StyleId::DialogTitle,
                );
                // Retro 2-bit dual-pane mini badge on left
                self.screen.draw_text(mx + 3, my + 2, 7, "╔══╦══╗", StyleId::DialogTitle);
                self.screen.draw_text(mx + 3, my + 3, 7, "║▒▒║░░║", StyleId::DialogTitle);
                self.screen.draw_text(mx + 3, my + 4, 7, "╚══╩══╝", StyleId::DialogTitle);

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
            Modal::Help => {
                let mw = 66i16.min(w - 2);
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
        }
    }

    fn handle_event(&mut self, ev: Event) {
        match ev {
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

        if my == 0
            && !matches!(self.modal, Modal::Viewer(_))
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

        if matches!(self.modal, Modal::About) {
            if (me.dwButtonState & (FROM_LEFT_1ST_BUTTON_PRESSED | RIGHTMOST_BUTTON_PRESSED)) != 0 {
                self.modal = Modal::None;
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
            Modal::Confirm { .. } => {
                self.handle_confirm_key(vk, ch);
                return;
            }
            Modal::Viewer(_) => {
                self.handle_viewer_key(vk, ch);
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
            MenuAction::RenameAttr => self.action_rename_attr(),
            MenuAction::View => self.action_view(),
            MenuAction::Edit => self.action_edit(),
            MenuAction::Copy => self.action_copy(false),
            MenuAction::Move => self.action_move(false),
            MenuAction::MkDir => self.action_mkdir(),
            MenuAction::Delete => self.action_delete(),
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
            MenuAction::ShowAbout => self.modal = Modal::About,
        }
    }

    fn set_theme(&mut self, tid: ThemeId) {
        self.screen.theme = tid;
        let mut s = String::from(self.tr().status_theme);
        s.push_str(tid.name());
        self.status = s;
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
            VK_F4 => self.action_edit(),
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
            VK_F9 => self.action_extract_zip(),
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
        } else {
            fs::shell_open(&full, &pane.path);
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
                    VK_LEFT if *focus == 0 => {
                        *name_cursor = name_cursor.saturating_sub(1);
                        return;
                    }
                    VK_RIGHT if *focus == 0 => {
                        let len = new_name.chars().count();
                        if *name_cursor < len {
                            *name_cursor += 1;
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
                    VK_HOME if *focus == 0 => {
                        *name_cursor = 0;
                        return;
                    }
                    VK_END if *focus == 0 => {
                        *name_cursor = new_name.chars().count();
                        return;
                    }
                    VK_BACK if *focus == 0 => {
                        if *name_cursor > 0 {
                            let idx = char_to_byte_idx(new_name, *name_cursor - 1);
                            new_name.remove(idx);
                            *name_cursor -= 1;
                        }
                        return;
                    }
                    VK_DELETE if *focus == 0 => {
                        let len = new_name.chars().count();
                        if *name_cursor < len {
                            let idx = char_to_byte_idx(new_name, *name_cursor);
                            new_name.remove(idx);
                        }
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
                    _ => {
                        if *focus == 0 && ch >= ' ' && ch != '\x7f' {
                            let idx = char_to_byte_idx(new_name, *name_cursor);
                            new_name.insert(idx, ch);
                            *name_cursor += 1;
                        } else if *focus >= 1 {
                            match ch.to_ascii_uppercase() {
                                'R' => *readonly = !*readonly,
                                'H' => *hidden = !*hidden,
                                'S' => *system = !*system,
                                'A' => *archive = !*archive,
                                _ => {}
                            }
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
            let base = fs::get_file_attrs(&full).unwrap_or(0)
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
            if let Err(e) = fs::set_file_attrs(&full, new_attrs) {
                self.status = String::from(e);
                self.panes[self.active].refresh(select_after.as_deref());
                return;
            }
        } else {
            for name in orig_names {
                let full = util::join_path(&dir, name);
                let base = fs::get_file_attrs(&full).unwrap_or(0)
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
                if let Err(e) = fs::set_file_attrs(&full, new_attrs) {
                    self.status = String::from(e);
                    self.panes[self.active].refresh(None);
                    return;
                }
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
            Some(it) if !it.is_parent && !it.is_dir => it,
            _ => return,
        };

        if let Some(ref z) = pane.zip {
            if let Some(eidx) = item.zip_entry_idx {
                let entry = &z.entries[eidx];
                match fs::extract_zip_entry_to_vec(&z.zip_file, entry, 16 * 1024 * 1024) {
                    Ok(data) => {
                        let mut vs =
                            ViewerState::from_bytes(item.name.clone(), entry.uncomp_size, data);
                        vs.rebuild_lines(self.screen.width as usize);
                        self.modal = Modal::Viewer(vs);
                    }
                    Err(e) => self.status = String::from(e),
                }
            }
            return;
        }

        let full = util::join_path(&pane.path, &item.name);
        match fs::read_disk_file_chunk(&full, 0, 2 * 1024 * 1024) {
            Ok((data, total)) => {
                let mut vs = ViewerState::from_bytes(full, total, data);
                vs.rebuild_lines(self.screen.width as usize);
                self.modal = Modal::Viewer(vs);
            }
            Err(e) => self.status = String::from(e),
        }
    }

    fn action_edit(&mut self) {
        let pane = &self.panes[self.active];
        if pane.zip.is_some() {
            self.status = String::from(self.tr().status_no_edit_zip);
            return;
        }
        let item = match pane.items.get(pane.cursor) {
            Some(it) if !it.is_parent && !it.is_dir => it,
            _ => return,
        };
        let full = util::join_path(&pane.path, &item.name);
        let editor = get_env("EDITOR").unwrap_or_else(|| String::from("notepad.exe"));
        let mut cmd = String::new();
        cmd.push_str(&editor);
        cmd.push_str(" \"");
        cmd.push_str(&full);
        cmd.push('"');

        let is_gui_notepad = util::eq_ignore_ascii_case(&editor, "notepad.exe")
            || util::eq_ignore_ascii_case(&editor, "notepad");
        if is_gui_notepad {
            fs::shell_open(&full, &pane.path);
        } else {
            self.screen.leave_raw_mode();
            let res = fs::run_external_wait(&cmd, &pane.path);
            self.screen.enter_raw_mode();
            self.panes[self.active].refresh(None);
            if let Err(e) = res {
                self.status = String::from(e);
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
                VK_LEFT => {
                    *cursor = cursor.saturating_sub(1);
                    return;
                }
                VK_RIGHT => {
                    let len = value.chars().count();
                    if *cursor < len {
                        *cursor += 1;
                    }
                    return;
                }
                VK_HOME => {
                    *cursor = 0;
                    return;
                }
                VK_END => {
                    *cursor = value.chars().count();
                    return;
                }
                VK_BACK => {
                    if *cursor > 0 {
                        let byte_idx = char_to_byte_idx(value, *cursor - 1);
                        value.remove(byte_idx);
                        *cursor -= 1;
                    }
                    return;
                }
                VK_DELETE => {
                    let len = value.chars().count();
                    if *cursor < len {
                        let byte_idx = char_to_byte_idx(value, *cursor);
                        value.remove(byte_idx);
                    }
                    return;
                }
                _ => {
                    if ch >= ' ' && ch != '\x7f' {
                        let byte_idx = char_to_byte_idx(value, *cursor);
                        value.insert(byte_idx, ch);
                        *cursor += 1;
                    }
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
