use alloc::vec::Vec;
use core::ptr;

use crate::theme::{Rgb, StyleId, Theme, ThemeId};
use crate::win::*;

#[derive(Clone, Copy)]
pub enum Event {
    Key(KEY_EVENT_RECORD),
    Mouse(MOUSE_EVENT_RECORD),
    Resize(i16, i16),
    Tick,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CellStyle {
    Themed(StyleId),
    Direct(Rgb, Rgb),
}

#[derive(Clone, Copy)]
struct Cell {
    ch: char,
    style: CellStyle,
}

impl Default for Cell {
    fn default() -> Self {
        Self {
            ch: ' ',
            style: CellStyle::Themed(StyleId::PanelNormal),
        }
    }
}

pub struct Screen {
    h_in: HANDLE,
    h_out: HANDLE,
    orig_in_mode: DWORD,
    orig_out_mode: DWORD,
    orig_cp: DWORD,
    orig_cursor: CONSOLE_CURSOR_INFO,
    vt_active: bool,
    pub width: i16,
    pub height: i16,
    pub theme: ThemeId,
    cells: Vec<Cell>,
    vt_buf: Vec<u8>,
    fallback_buf: Vec<CHAR_INFO>,
}

impl Screen {
    pub fn init(theme: ThemeId) -> Result<Self, &'static str> {
        let h_in = unsafe { GetStdHandle(STD_INPUT_HANDLE) };
        let h_out = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
        if h_in == INVALID_HANDLE_VALUE || h_out == INVALID_HANDLE_VALUE {
            return Err("Failed to acquire console handles");
        }

        let mut orig_in_mode = 0u32;
        let mut orig_out_mode = 0u32;
        let mut orig_cursor = CONSOLE_CURSOR_INFO::default();
        let orig_cp = unsafe { GetConsoleOutputCP() };
        unsafe {
            GetConsoleMode(h_in, &mut orig_in_mode);
            GetConsoleMode(h_out, &mut orig_out_mode);
            GetConsoleCursorInfo(h_out, &mut orig_cursor);
        }

        let mut s = Self {
            h_in,
            h_out,
            orig_in_mode,
            orig_out_mode,
            orig_cp,
            orig_cursor,
            vt_active: false,
            width: 80,
            height: 25,
            theme,
            cells: Vec::new(),
            vt_buf: Vec::with_capacity(16384),
            fallback_buf: Vec::new(),
        };
        s.enter_raw_mode();
        s.refresh_size();
        Ok(s)
    }

    pub fn enter_raw_mode(&mut self) {
        unsafe {
            let in_mode = ENABLE_EXTENDED_FLAGS | ENABLE_WINDOW_INPUT | ENABLE_MOUSE_INPUT;
            SetConsoleMode(self.h_in, in_mode);
            if SetConsoleMode(self.h_out, self.orig_out_mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING) != 0 {
                SetConsoleOutputCP(65001);
                let seq = b"\x1b[?1049h\x1b[?25l";
                let mut written = 0u32;
                WriteFile(
                    self.h_out,
                    seq.as_ptr(),
                    seq.len() as DWORD,
                    &mut written,
                    ptr::null_mut(),
                );
                self.vt_active = true;
            }
            let cur = CONSOLE_CURSOR_INFO {
                dwSize: 15,
                bVisible: 0,
            };
            SetConsoleCursorInfo(self.h_out, &cur);
            FlushConsoleInputBuffer(self.h_in);
        }
    }

    pub fn leave_raw_mode(&mut self) {
        unsafe {
            if self.vt_active {
                let seq = b"\x1b[0m\x1b[?25h\x1b[?1049l";
                let mut written = 0u32;
                WriteFile(
                    self.h_out,
                    seq.as_ptr(),
                    seq.len() as DWORD,
                    &mut written,
                    ptr::null_mut(),
                );
                SetConsoleOutputCP(self.orig_cp);
                self.vt_active = false;
            }
            SetConsoleMode(self.h_out, self.orig_out_mode);
            SetConsoleMode(self.h_in, self.orig_in_mode);
            SetConsoleCursorInfo(self.h_out, &self.orig_cursor);
        }
    }

    pub fn refresh_size(&mut self) {
        let mut info = CONSOLE_SCREEN_BUFFER_INFO::default();
        if unsafe { GetConsoleScreenBufferInfo(self.h_out, &mut info) } != 0 {
            let w = (info.srWindow.Right - info.srWindow.Left + 1).max(20);
            let h = (info.srWindow.Bottom - info.srWindow.Top + 1).max(10);
            self.width = w;
            self.height = h;
        }
        let total = (self.width as usize) * (self.height as usize);
        if self.cells.len() != total {
            self.cells.resize(total, Cell::default());
        }
    }

    pub fn clear(&mut self, style: StyleId) {
        let cell = Cell {
            ch: ' ',
            style: CellStyle::Themed(style),
        };
        for c in &mut self.cells {
            *c = cell;
        }
    }

    #[inline]
    pub fn set_cell(&mut self, x: i16, y: i16, ch: char, style: StyleId) {
        if x < 0 || y < 0 || x >= self.width || y >= self.height {
            return;
        }
        let idx = (y as usize) * (self.width as usize) + (x as usize);
        self.cells[idx] = Cell {
            ch,
            style: CellStyle::Themed(style),
        };
    }

    #[inline]
    pub fn set_rgb_cell(&mut self, x: i16, y: i16, ch: char, fg: Rgb, bg: Rgb) {
        if x < 0 || y < 0 || x >= self.width || y >= self.height {
            return;
        }
        let idx = (y as usize) * (self.width as usize) + (x as usize);
        self.cells[idx] = Cell {
            ch,
            style: CellStyle::Direct(fg, bg),
        };
    }

    pub fn fill_rect(&mut self, x: i16, y: i16, w: i16, h: i16, ch: char, style: StyleId) {
        for dy in 0..h {
            for dx in 0..w {
                self.set_cell(x + dx, y + dy, ch, style);
            }
        }
    }

    pub fn draw_shadow(&mut self, x: i16, y: i16, w: i16, h: i16) {
        for dy in 1..=h {
            let sy = y + dy;
            for dx in 0..2 {
                let sx = x + w + dx;
                if sx >= 0 && sy >= 0 && sx < self.width && sy < self.height {
                    let idx = (sy as usize) * (self.width as usize) + (sx as usize);
                    self.cells[idx].style = CellStyle::Themed(StyleId::Shadow);
                }
            }
        }
        for dx in 2..w + 2 {
            let sx = x + dx;
            let sy = y + h;
            if sx >= 0 && sy >= 0 && sx < self.width && sy < self.height {
                let idx = (sy as usize) * (self.width as usize) + (sx as usize);
                self.cells[idx].style = CellStyle::Themed(StyleId::Shadow);
            }
        }
    }

    pub fn draw_text(&mut self, x: i16, y: i16, max_w: i16, text: &str, style: StyleId) {
        if y < 0 || y >= self.height || max_w <= 0 {
            return;
        }
        let mut col = 0i16;
        for ch in text.chars() {
            if col >= max_w {
                break;
            }
            let c = if ch == '\t' || ch < ' ' { ' ' } else { ch };
            self.set_cell(x + col, y, c, style);
            col += 1;
        }
    }

    pub fn draw_text_padded(&mut self, x: i16, y: i16, width: i16, text: &str, style: StyleId) {
        self.fill_rect(x, y, width, 1, ' ', style);
        self.draw_text(x, y, width, text, style);
    }

    pub fn draw_text_right(&mut self, x: i16, y: i16, width: i16, text: &str, style: StyleId) {
        self.fill_rect(x, y, width, 1, ' ', style);
        let len = text.chars().count() as i16;
        let start_x = if len >= width { x } else { x + (width - len) };
        self.draw_text(start_x, y, width, text, style);
    }

    pub fn draw_box(&mut self, x: i16, y: i16, w: i16, h: i16, double: bool, style: StyleId) {
        if w < 2 || h < 2 {
            return;
        }
        let (tl, tr, bl, br, hz, vt) = if double {
            ('╔', '╗', '╚', '╝', '═', '║')
        } else {
            ('┌', '┐', '└', '┘', '─', '│')
        };
        self.set_cell(x, y, tl, style);
        self.set_cell(x + w - 1, y, tr, style);
        self.set_cell(x, y + h - 1, bl, style);
        self.set_cell(x + w - 1, y + h - 1, br, style);
        for dx in 1..w - 1 {
            self.set_cell(x + dx, y, hz, style);
            self.set_cell(x + dx, y + h - 1, hz, style);
        }
        for dy in 1..h - 1 {
            self.set_cell(x, y + dy, vt, style);
            self.set_cell(x + w - 1, y + dy, vt, style);
        }
    }

    pub fn present(&mut self) {
        if self.vt_active {
            self.present_vt();
        } else {
            self.present_fallback();
        }
    }

    fn present_vt(&mut self) {
        let pal = self.theme.palette();
        let w = self.width as usize;
        let h = self.height as usize;

        self.vt_buf.clear();
        self.vt_buf.extend_from_slice(b"\x1b[?2026h\x1b[H");

        let mut last_fg: Option<Rgb> = None;
        let mut last_bg: Option<Rgb> = None;

        for y in 0..h {
            if y > 0 {
                self.vt_buf.extend_from_slice(b"\r\n");
            }
            let row_start = y * w;
            for x in 0..w {
                let cell = self.cells[row_start + x];
                let (fg, bg) = match cell.style {
                    CellStyle::Themed(s) => pal.colors(s),
                    CellStyle::Direct(f, b) => (f, b),
                };
                if last_fg != Some(fg) || last_bg != Some(bg) {
                    if last_fg != Some(fg) {
                        self.vt_buf.extend_from_slice(b"\x1b[38;2;");
                        push_u8_dec(&mut self.vt_buf, fg.0);
                        self.vt_buf.push(b';');
                        push_u8_dec(&mut self.vt_buf, fg.1);
                        self.vt_buf.push(b';');
                        push_u8_dec(&mut self.vt_buf, fg.2);
                        self.vt_buf.push(b'm');
                        last_fg = Some(fg);
                    }
                    if last_bg != Some(bg) {
                        self.vt_buf.extend_from_slice(b"\x1b[48;2;");
                        push_u8_dec(&mut self.vt_buf, bg.0);
                        self.vt_buf.push(b';');
                        push_u8_dec(&mut self.vt_buf, bg.1);
                        self.vt_buf.push(b';');
                        push_u8_dec(&mut self.vt_buf, bg.2);
                        self.vt_buf.push(b'm');
                        last_bg = Some(bg);
                    }
                }
                let mut utf8 = [0u8; 4];
                let s = cell.ch.encode_utf8(&mut utf8);
                self.vt_buf.extend_from_slice(s.as_bytes());
            }
        }
        self.vt_buf.extend_from_slice(b"\x1b[?2026l");

        let mut written = 0u32;
        unsafe {
            WriteFile(
                self.h_out,
                self.vt_buf.as_ptr(),
                self.vt_buf.len() as DWORD,
                &mut written,
                ptr::null_mut(),
            );
        }
    }

    fn present_fallback(&mut self) {
        self.fallback_buf.clear();
        self.fallback_buf.reserve(self.cells.len());
        for c in &self.cells {
            let u = c.ch as u32;
            let attr = match c.style {
                CellStyle::Themed(s) => Theme::fallback_win_attr(s),
                CellStyle::Direct(fg, bg) => {
                    rgb_to_ansi16(fg) | (rgb_to_ansi16(bg) << 4)
                }
            };
            self.fallback_buf.push(CHAR_INFO {
                UnicodeChar: if u <= 0xFFFF { u as u16 } else { b'?' as u16 },
                Attributes: attr,
            });
        }
        let mut info = CONSOLE_SCREEN_BUFFER_INFO::default();
        let (top, left) = if unsafe { GetConsoleScreenBufferInfo(self.h_out, &mut info) } != 0 {
            (info.srWindow.Top, info.srWindow.Left)
        } else {
            (0, 0)
        };
        let buf_size = COORD {
            X: self.width,
            Y: self.height,
        };
        let buf_coord = COORD { X: 0, Y: 0 };
        let mut region = SMALL_RECT {
            Left: left,
            Top: top,
            Right: left + self.width - 1,
            Bottom: top + self.height - 1,
        };
        unsafe {
            WriteConsoleOutputW(
                self.h_out,
                self.fallback_buf.as_ptr(),
                buf_size,
                buf_coord,
                &mut region,
            );
        }
    }

    pub fn read_event(&mut self) -> Option<Event> {
        let mut rec = INPUT_RECORD::default();
        let mut read = 0u32;
        loop {
            let wait = unsafe { WaitForSingleObject(self.h_in, 1000) };
            if wait != WAIT_OBJECT_0 {
                return Some(Event::Tick);
            }
            let mut avail = 0u32;
            if unsafe { GetNumberOfConsoleInputEvents(self.h_in, &mut avail) } == 0 || avail == 0 {
                return Some(Event::Tick);
            }
            if unsafe { ReadConsoleInputW(self.h_in, &mut rec, 1, &mut read) } == 0 || read == 0 {
                return None;
            }
            unsafe {
                match rec.EventType {
                    KEY_EVENT => {
                        let ke = rec.Event.KeyEvent;
                        if ke.bKeyDown != 0 {
                            return Some(Event::Key(ke));
                        }
                    }
                    MOUSE_EVENT => {
                        let me = rec.Event.MouseEvent;
                        if me.dwEventFlags != MOUSE_MOVED {
                            return Some(Event::Mouse(me));
                        }
                    }
                    WINDOW_BUFFER_SIZE_EVENT => {
                        self.refresh_size();
                        return Some(Event::Resize(self.width, self.height));
                    }
                    _ => {}
                }
            }
        }
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        self.leave_raw_mode();
    }
}

#[inline]
fn rgb_to_ansi16(c: Rgb) -> u16 {
    let r = if c.0 >= 128 { 4 } else { 0 };
    let g = if c.1 >= 128 { 2 } else { 0 };
    let b = if c.2 >= 128 { 1 } else { 0 };
    let bright = if c.0 > 192 || c.1 > 192 || c.2 > 192 { 8 } else { 0 };
    r | g | b | bright
}

#[inline]
fn push_u8_dec(buf: &mut Vec<u8>, v: u8) {
    if v >= 100 {
        buf.push(b'0' + v / 100);
        buf.push(b'0' + (v / 10) % 10);
        buf.push(b'0' + v % 10);
    } else if v >= 10 {
        buf.push(b'0' + v / 10);
        buf.push(b'0' + v % 10);
    } else {
        buf.push(b'0' + v);
    }
}
