use alloc::vec;
use alloc::vec::Vec;

use crate::theme::Rgb;
use crate::util;
use crate::zip;

pub struct ImageData {
    pub width: u32,
    pub height: u32,
    /// RGBA8 pixels (width * height * 4)
    pub pixels: Vec<u8>,
    pub format: &'static str,
}

pub fn is_image_ext(name: &str) -> bool {
    let ext = util::file_ext(name);
    ext.eq_ignore_ascii_case("png")
        || ext.eq_ignore_ascii_case("jpg")
        || ext.eq_ignore_ascii_case("jpeg")
        || ext.eq_ignore_ascii_case("gif")
        || ext.eq_ignore_ascii_case("bmp")
        || ext.eq_ignore_ascii_case("ico")
        || ext.eq_ignore_ascii_case("tga")
        || ext.eq_ignore_ascii_case("ppm")
        || ext.eq_ignore_ascii_case("pgm")
}

pub fn decode_image(bytes: &[u8]) -> Result<ImageData, &'static str> {
    if bytes.len() >= 8 && bytes[0..8] == [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A] {
        return decode_png(bytes);
    }
    if bytes.len() >= 4 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        return decode_jpeg(bytes);
    }
    if bytes.len() >= 14 && (bytes[0..6] == *b"GIF87a" || bytes[0..6] == *b"GIF89a") {
        return decode_gif(bytes);
    }
    if bytes.len() >= 26 && bytes[0] == b'B' && bytes[1] == b'M' {
        return decode_bmp_file(bytes);
    }
    if bytes.len() >= 22 && bytes[0..4] == [0, 0, 1, 0] {
        return decode_ico(bytes);
    }
    if bytes.len() >= 7 && bytes[0] == b'P' && (bytes[1] == b'6' || bytes[1] == b'5' || bytes[1] == b'3') {
        return decode_pnm(bytes);
    }
    if bytes.len() >= 18 && (bytes[2] == 2 || bytes[2] == 10) && (bytes[16] == 24 || bytes[16] == 32) {
        return decode_tga(bytes);
    }
    Err("Unsupported image format (supports PNG, JPG, GIF, BMP, ICO, TGA, PPM/PGM)")
}

impl ImageData {
    #[inline]
    pub fn sample_blended(&self, x: u32, y: u32, bg: Rgb) -> Rgb {
        if x >= self.width || y >= self.height {
            return bg;
        }
        let idx = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
        let r = self.pixels[idx];
        let g = self.pixels[idx + 1];
        let b = self.pixels[idx + 2];
        let a = self.pixels[idx + 3];
        if a == 255 {
            Rgb(r, g, b)
        } else if a == 0 {
            bg
        } else {
            let alpha = a as u16;
            let inv = 255 - alpha;
            Rgb(
                ((r as u16 * alpha + bg.0 as u16 * inv) / 255) as u8,
                ((g as u16 * alpha + bg.1 as u16 * inv) / 255) as u8,
                ((b as u16 * alpha + bg.2 as u16 * inv) / 255) as u8,
            )
        }
    }
}

#[inline]
fn u16_le(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}

#[inline]
fn u32_le(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

#[inline]
fn u32_be(b: &[u8], o: usize) -> u32 {
    u32::from_be_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

fn decode_bmp_file(data: &[u8]) -> Result<ImageData, &'static str> {
    if data.len() < 54 {
        return Err("BMP too short");
    }
    let pix_off = u32_le(data, 10) as usize;
    if pix_off >= data.len() {
        return Err("Invalid BMP pixel offset");
    }
    decode_bmp_dib(&data[14..], Some(&data[pix_off..]), false, "BMP")
}

fn decode_ico(data: &[u8]) -> Result<ImageData, &'static str> {
    let count = u16_le(data, 4) as usize;
    if count == 0 || data.len() < 6 + count * 16 {
        return Err("Invalid ICO header");
    }
    let mut best_idx = 0usize;
    let mut best_score = 0usize;
    for i in 0..count {
        let e = 6 + i * 16;
        let w = if data[e] == 0 { 256 } else { data[e] as usize };
        let h = if data[e + 1] == 0 { 256 } else { data[e + 1] as usize };
        let bpp = u16_le(data, e + 6) as usize;
        let score = w * h * (bpp.max(1));
        if score >= best_score {
            best_score = score;
            best_idx = i;
        }
    }
    let e = 6 + best_idx * 16;
    let sz = u32_le(data, e + 8) as usize;
    let off = u32_le(data, e + 12) as usize;
    if off + sz > data.len() {
        return Err("Invalid ICO entry bounds");
    }
    let entry_data = &data[off..off + sz];
    if entry_data.len() >= 8 && entry_data[0..8] == [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A] {
        let mut img = decode_png(entry_data)?;
        img.format = "ICO-PNG";
        return Ok(img);
    }
    decode_bmp_dib(entry_data, None, true, "ICO")
}

fn decode_bmp_dib(
    dib: &[u8],
    ext_pixels: Option<&[u8]>,
    ico_double_height: bool,
    fmt: &'static str,
) -> Result<ImageData, &'static str> {
    if dib.len() < 40 {
        return Err("DIB header too small");
    }
    let hdr_sz = u32_le(dib, 0) as usize;
    if hdr_sz < 40 || hdr_sz > dib.len() {
        return Err("Unsupported DIB header");
    }
    let w = u32_le(dib, 4) as i32;
    let raw_h = u32_le(dib, 8) as i32;
    let h_signed = if ico_double_height { raw_h / 2 } else { raw_h };
    let top_down = h_signed < 0;
    let width = w.max(0) as u32;
    let height = h_signed.unsigned_abs();
    if width == 0 || height == 0 || width > 8192 || height > 8192 {
        return Err("BMP dimensions out of range");
    }
    let bpp = u16_le(dib, 14);
    let comp = u32_le(dib, 16);
    if comp != 0 && comp != 3 {
        return Err("Compressed BMP not supported");
    }
    let clr_used = u32_le(dib, 32) as usize;
    let pal_entries = if bpp <= 8 {
        if clr_used > 0 { clr_used } else { 1usize << bpp }
    } else {
        0
    };
    let pal_start = hdr_sz;
    let pal_end = pal_start + pal_entries * 4;
    if pal_end > dib.len() {
        return Err("Truncated BMP palette");
    }
    let pal = &dib[pal_start..pal_end];
    let pix = ext_pixels.unwrap_or(&dib[pal_end..]);

    let row_bits = (width as usize) * (bpp as usize);
    let stride = ((row_bits + 31) / 32) * 4;
    if pix.len() < stride * (height as usize) {
        return Err("Truncated BMP pixel data");
    }

    let mut out = vec![0u8; (width as usize) * (height as usize) * 4];
    for y in 0..height as usize {
        let src_y = if top_down { y } else { (height as usize) - 1 - y };
        let row = &pix[src_y * stride..src_y * stride + stride];
        for x in 0..width as usize {
            let di = (y * (width as usize) + x) * 4;
            match bpp {
                32 => {
                    let s = x * 4;
                    out[di] = row[s + 2];
                    out[di + 1] = row[s + 1];
                    out[di + 2] = row[s];
                    out[di + 3] = if ico_double_height || row[s + 3] != 0 {
                        row[s + 3]
                    } else {
                        255
                    };
                }
                24 => {
                    let s = x * 3;
                    out[di] = row[s + 2];
                    out[di + 1] = row[s + 1];
                    out[di + 2] = row[s];
                    out[di + 3] = 255;
                }
                8 => {
                    let idx = (row[x] as usize).min(pal_entries.saturating_sub(1)) * 4;
                    out[di] = pal[idx + 2];
                    out[di + 1] = pal[idx + 1];
                    out[di + 2] = pal[idx];
                    out[di + 3] = 255;
                }
                4 => {
                    let byte = row[x / 2];
                    let nib = if (x & 1) == 0 { byte >> 4 } else { byte & 0x0F };
                    let idx = (nib as usize).min(pal_entries.saturating_sub(1)) * 4;
                    out[di] = pal[idx + 2];
                    out[di + 1] = pal[idx + 1];
                    out[di + 2] = pal[idx];
                    out[di + 3] = 255;
                }
                1 => {
                    let byte = row[x / 8];
                    let bit = (byte >> (7 - (x & 7))) & 1;
                    let idx = (bit as usize).min(pal_entries.saturating_sub(1)) * 4;
                    out[di] = pal[idx + 2];
                    out[di + 1] = pal[idx + 1];
                    out[di + 2] = pal[idx];
                    out[di + 3] = 255;
                }
                _ => return Err("Unsupported BMP bit depth"),
            }
        }
    }

    Ok(ImageData {
        width,
        height,
        pixels: out,
        format: fmt,
    })
}

fn decode_png(data: &[u8]) -> Result<ImageData, &'static str> {
    let mut pos = 8usize;
    let mut width = 0u32;
    let mut height = 0u32;
    let mut bit_depth = 0u8;
    let mut color_type = 0u8;
    let mut interlace = 0u8;
    let mut palette: Vec<u8> = Vec::new();
    let mut trns: Vec<u8> = Vec::new();
    let mut idat: Vec<u8> = Vec::new();

    while pos + 12 <= data.len() {
        let len = u32_be(data, pos) as usize;
        let ctype = &data[pos + 4..pos + 8];
        let payload_start = pos + 8;
        let payload_end = payload_start + len;
        if payload_end + 4 > data.len() {
            break;
        }
        let payload = &data[payload_start..payload_end];
        match ctype {
            b"IHDR" => {
                if payload.len() < 13 {
                    return Err("Invalid PNG IHDR");
                }
                width = u32_be(payload, 0);
                height = u32_be(payload, 4);
                bit_depth = payload[8];
                color_type = payload[9];
                interlace = payload[12];
                if width == 0 || height == 0 || width > 8192 || height > 8192 {
                    return Err("PNG dimensions out of range");
                }
                if bit_depth != 8 && !(color_type == 3 && (bit_depth == 1 || bit_depth == 2 || bit_depth == 4)) {
                    if bit_depth != 8 && bit_depth != 16 {
                        return Err("Unsupported PNG bit depth");
                    }
                }
            }
            b"PLTE" => palette.extend_from_slice(payload),
            b"tRNS" => trns.extend_from_slice(payload),
            b"IDAT" => idat.extend_from_slice(payload),
            b"IEND" => break,
            _ => {}
        }
        pos = payload_end + 4;
    }

    if width == 0 || idat.is_empty() {
        return Err("Missing PNG IHDR or IDAT");
    }
    if interlace != 0 {
        return Err("Interlaced PNG not supported");
    }

    let raw = zip::inflate_zlib_bytes(&idat)?;
    let channels: usize = match color_type {
        0 => 1,
        2 => 3,
        3 => 1,
        4 => 2,
        6 => 4,
        _ => return Err("Unsupported PNG color type"),
    };
    let bpp_bytes = if bit_depth == 16 { channels * 2 } else { channels };
    let scan_bits = (width as usize) * channels * (bit_depth as usize);
    let scan_bytes = (scan_bits + 7) / 8;
    let row_stride = scan_bytes + 1;
    if raw.len() < row_stride * (height as usize) {
        return Err("Truncated PNG scanlines");
    }

    let mut prev = vec![0u8; scan_bytes];
    let mut cur = vec![0u8; scan_bytes];
    let mut out = vec![0u8; (width as usize) * (height as usize) * 4];

    for y in 0..height as usize {
        let row = &raw[y * row_stride..(y + 1) * row_stride];
        let filter = row[0];
        let src = &row[1..];
        let fbpp = if bit_depth < 8 { 1 } else { bpp_bytes };

        for i in 0..scan_bytes {
            let x = src[i];
            let a = if i >= fbpp { cur[i - fbpp] } else { 0 };
            let b = prev[i];
            let c = if i >= fbpp { prev[i - fbpp] } else { 0 };
            cur[i] = match filter {
                0 => x,
                1 => x.wrapping_add(a),
                2 => x.wrapping_add(b),
                3 => x.wrapping_add(((a as u16 + b as u16) >> 1) as u8),
                4 => x.wrapping_add(paeth(a, b, c)),
                _ => return Err("Invalid PNG filter"),
            };
        }

        for x in 0..width as usize {
            let di = (y * (width as usize) + x) * 4;
            match (color_type, bit_depth) {
                (6, 8) => {
                    let s = x * 4;
                    out[di..di + 4].copy_from_slice(&cur[s..s + 4]);
                }
                (2, 8) => {
                    let s = x * 3;
                    out[di] = cur[s];
                    out[di + 1] = cur[s + 1];
                    out[di + 2] = cur[s + 2];
                    out[di + 3] = 255;
                }
                (0, 8) => {
                    let g = cur[x];
                    out[di] = g;
                    out[di + 1] = g;
                    out[di + 2] = g;
                    out[di + 3] = 255;
                }
                (4, 8) => {
                    let s = x * 2;
                    let g = cur[s];
                    out[di] = g;
                    out[di + 1] = g;
                    out[di + 2] = g;
                    out[di + 3] = cur[s + 1];
                }
                (3, bd) => {
                    let idx = match bd {
                        8 => cur[x] as usize,
                        4 => ((cur[x / 2] >> (4 * (1 - (x & 1)))) & 0x0F) as usize,
                        2 => ((cur[x / 4] >> (2 * (3 - (x & 3)))) & 0x03) as usize,
                        1 => ((cur[x / 8] >> (7 - (x & 7))) & 0x01) as usize,
                        _ => 0,
                    };
                    if idx * 3 + 2 < palette.len() {
                        out[di] = palette[idx * 3];
                        out[di + 1] = palette[idx * 3 + 1];
                        out[di + 2] = palette[idx * 3 + 2];
                    }
                    out[di + 3] = if idx < trns.len() { trns[idx] } else { 255 };
                }
                (6, 16) => {
                    let s = x * 8;
                    out[di] = cur[s];
                    out[di + 1] = cur[s + 2];
                    out[di + 2] = cur[s + 4];
                    out[di + 3] = cur[s + 6];
                }
                (2, 16) => {
                    let s = x * 6;
                    out[di] = cur[s];
                    out[di + 1] = cur[s + 2];
                    out[di + 2] = cur[s + 4];
                    out[di + 3] = 255;
                }
                _ => return Err("Unsupported PNG format combination"),
            }
        }
        prev.copy_from_slice(&cur);
    }

    Ok(ImageData {
        width,
        height,
        pixels: out,
        format: "PNG",
    })
}

#[inline]
fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let p = (a as i32) + (b as i32) - (c as i32);
    let pa = (p - a as i32).abs();
    let pb = (p - b as i32).abs();
    let pc = (p - c as i32).abs();
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

fn decode_tga(data: &[u8]) -> Result<ImageData, &'static str> {
    let id_len = data[0] as usize;
    let img_type = data[2];
    let width = u16_le(data, 12) as u32;
    let height = u16_le(data, 14) as u32;
    let bpp = data[16];
    let desc = data[17];
    let top_down = (desc & 0x20) != 0;
    if width == 0 || height == 0 || width > 8192 || height > 8192 {
        return Err("TGA dimensions out of range");
    }
    let bytes_pp = (bpp / 8) as usize;
    if bytes_pp != 3 && bytes_pp != 4 {
        return Err("Unsupported TGA bit depth");
    }
    let total = (width as usize) * (height as usize);
    let mut raw = vec![0u8; total * bytes_pp];
    let mut src = 18 + id_len;
    if src > data.len() {
        return Err("Truncated TGA");
    }

    if img_type == 2 {
        let rlen = raw.len();
        if src + rlen > data.len() {
            return Err("Truncated TGA pixels");
        }
        raw.copy_from_slice(&data[src..src + rlen]);
    } else {
        // RLE type 10
        let mut dst = 0usize;
        while dst < total {
            if src >= data.len() {
                return Err("Truncated RLE TGA");
            }
            let hdr = data[src];
            src += 1;
            let count = ((hdr & 0x7F) as usize) + 1;
            if (hdr & 0x80) != 0 {
                if src + bytes_pp > data.len() {
                    return Err("Truncated RLE TGA packet");
                }
                for _ in 0..count {
                    if dst >= total {
                        break;
                    }
                    raw[dst * bytes_pp..(dst + 1) * bytes_pp]
                        .copy_from_slice(&data[src..src + bytes_pp]);
                    dst += 1;
                }
                src += bytes_pp;
            } else {
                let take = count.min(total - dst);
                if src + take * bytes_pp > data.len() {
                    return Err("Truncated RLE TGA raw packet");
                }
                raw[dst * bytes_pp..(dst + take) * bytes_pp]
                    .copy_from_slice(&data[src..src + take * bytes_pp]);
                dst += take;
                src += count * bytes_pp;
            }
        }
    }

    let mut out = vec![0u8; total * 4];
    for y in 0..height as usize {
        let sy = if top_down { y } else { (height as usize) - 1 - y };
        for x in 0..width as usize {
            let si = (sy * (width as usize) + x) * bytes_pp;
            let di = (y * (width as usize) + x) * 4;
            out[di] = raw[si + 2];
            out[di + 1] = raw[si + 1];
            out[di + 2] = raw[si];
            out[di + 3] = if bytes_pp == 4 { raw[si + 3] } else { 255 };
        }
    }
    Ok(ImageData {
        width,
        height,
        pixels: out,
        format: "TGA",
    })
}

fn decode_pnm(data: &[u8]) -> Result<ImageData, &'static str> {
    let kind = data[1];
    let mut i = 2usize;
    let mut tokens = [0u32; 3];
    let mut t_idx = 0usize;
    while t_idx < 3 && i < data.len() {
        while i < data.len() && (data[i].is_ascii_whitespace() || data[i] == b'#') {
            if data[i] == b'#' {
                while i < data.len() && data[i] != b'\n' {
                    i += 1;
                }
            } else {
                i += 1;
            }
        }
        let start = i;
        while i < data.len() && data[i].is_ascii_digit() {
            i += 1;
        }
        if start == i {
            return Err("Invalid PNM header");
        }
        let mut val = 0u32;
        for &b in &data[start..i] {
            val = val.saturating_mul(10).saturating_add((b - b'0') as u32);
        }
        tokens[t_idx] = val;
        t_idx += 1;
    }
    if t_idx < 3 || i >= data.len() {
        return Err("Incomplete PNM header");
    }
    i += 1; // single whitespace byte after maxval
    let (w, h, _maxv) = (tokens[0], tokens[1], tokens[2]);
    if w == 0 || h == 0 || w > 8192 || h > 8192 {
        return Err("PNM dimensions out of range");
    }
    let total = (w as usize) * (h as usize);
    let mut out = vec![255u8; total * 4];
    let pix = &data[i..];
    if kind == b'6' {
        if pix.len() < total * 3 {
            return Err("Truncated PPM");
        }
        for p in 0..total {
            out[p * 4] = pix[p * 3];
            out[p * 4 + 1] = pix[p * 3 + 1];
            out[p * 4 + 2] = pix[p * 3 + 2];
        }
    } else if kind == b'5' {
        if pix.len() < total {
            return Err("Truncated PGM");
        }
        for p in 0..total {
            let g = pix[p];
            out[p * 4] = g;
            out[p * 4 + 1] = g;
            out[p * 4 + 2] = g;
        }
    } else {
        return Err("Unsupported PNM variant");
    }
    Ok(ImageData {
        width: w,
        height: h,
        pixels: out,
        format: if kind == b'6' { "PPM" } else { "PGM" },
    })
}

fn decode_gif(data: &[u8]) -> Result<ImageData, &'static str> {
    if data.len() < 14 {
        return Err("GIF too short");
    }
    let width = u16_le(data, 6) as u32;
    let height = u16_le(data, 8) as u32;
    if width == 0 || height == 0 || width > 8192 || height > 8192 {
        return Err("GIF dimensions out of range");
    }
    let packed = data[10];
    let mut pos = 13usize;
    let gct = if (packed & 0x80) != 0 {
        let sz = 3 * (1usize << ((packed & 0x07) + 1));
        if pos + sz > data.len() {
            return Err("Truncated GIF GCT");
        }
        let s = &data[pos..pos + sz];
        pos += sz;
        Some(s)
    } else {
        None
    };

    let mut trans_idx: Option<u8> = None;
    let mut out = vec![0u8; (width as usize) * (height as usize) * 4];

    while pos < data.len() {
        let block = data[pos];
        pos += 1;
        match block {
            0x3B => break, // Trailer
            0x21 => {
                if pos >= data.len() {
                    break;
                }
                let label = data[pos];
                pos += 1;
                if label == 0xF9 && pos + 5 <= data.len() && data[pos] >= 4 {
                    let gce_flags = data[pos + 1];
                    trans_idx = if (gce_flags & 1) != 0 {
                        Some(data[pos + 4])
                    } else {
                        None
                    };
                }
                while pos < data.len() {
                    let sub_len = data[pos] as usize;
                    pos += 1;
                    if sub_len == 0 {
                        break;
                    }
                    pos = (pos + sub_len).min(data.len());
                }
            }
            0x2C => {
                if pos + 9 > data.len() {
                    return Err("Truncated GIF image descriptor");
                }
                let img_left = u16_le(data, pos) as usize;
                let img_top = u16_le(data, pos + 2) as usize;
                let img_w = u16_le(data, pos + 4) as usize;
                let img_h = u16_le(data, pos + 6) as usize;
                let ipacked = data[pos + 8];
                pos += 9;

                let lct = if (ipacked & 0x80) != 0 {
                    let sz = 3 * (1usize << ((ipacked & 0x07) + 1));
                    if pos + sz > data.len() {
                        return Err("Truncated GIF LCT");
                    }
                    let s = &data[pos..pos + sz];
                    pos += sz;
                    Some(s)
                } else {
                    None
                };
                let pal = lct.or(gct).ok_or("GIF missing color table")?;
                if pos >= data.len() {
                    return Err("Missing GIF LZW min code size");
                }
                let min_code_size = data[pos];
                pos += 1;
                if min_code_size < 2 || min_code_size > 11 {
                    return Err("Invalid GIF LZW min code size");
                }

                let mut lzw_bytes = Vec::new();
                while pos < data.len() {
                    let sub_len = data[pos] as usize;
                    pos += 1;
                    if sub_len == 0 {
                        break;
                    }
                    let end = (pos + sub_len).min(data.len());
                    lzw_bytes.extend_from_slice(&data[pos..end]);
                    pos = end;
                }

                let indices = gif_lzw_decode(min_code_size, &lzw_bytes, img_w * img_h)?;
                let interlaced = (ipacked & 0x40) != 0;
                let mut src_row = 0usize;
                let passes: [(usize, usize); 4] = [(0, 8), (4, 8), (2, 4), (1, 2)];
                let row_order: Vec<usize> = if interlaced {
                    let mut v = Vec::with_capacity(img_h);
                    for &(start, step) in &passes {
                        let mut y = start;
                        while y < img_h {
                            v.push(y);
                            y += step;
                        }
                    }
                    v
                } else {
                    (0..img_h).collect()
                };

                for &dst_y_rel in &row_order {
                    if src_row >= img_h {
                        break;
                    }
                    let gy = img_top + dst_y_rel;
                    if gy < height as usize {
                        for x in 0..img_w {
                            let gx = img_left + x;
                            if gx < width as usize {
                                let ci = indices[src_row * img_w + x];
                                if trans_idx == Some(ci) {
                                    continue;
                                }
                                let pi = (ci as usize) * 3;
                                if pi + 2 < pal.len() {
                                    let di = (gy * (width as usize) + gx) * 4;
                                    out[di] = pal[pi];
                                    out[di + 1] = pal[pi + 1];
                                    out[di + 2] = pal[pi + 2];
                                    out[di + 3] = 255;
                                }
                            }
                        }
                    }
                    src_row += 1;
                }
                break; // First frame is enough for static viewer
            }
            _ => break,
        }
    }

    Ok(ImageData {
        width,
        height,
        pixels: out,
        format: "GIF",
    })
}

fn gif_lzw_decode(min_bits: u8, data: &[u8], expected: usize) -> Result<Vec<u8>, &'static str> {
    let clear_code = 1u16 << min_bits;
    let eoi_code = clear_code + 1;
    let mut code_size = min_bits + 1;
    let mut next_code = eoi_code + 1;

    let mut prefix = vec![0u16; 4096];
    let mut suffix = vec![0u8; 4096];
    let mut first_char = vec![0u8; 4096];
    for i in 0..clear_code as usize {
        suffix[i] = i as u8;
        first_char[i] = i as u8;
    }

    let mut out = Vec::with_capacity(expected);
    let mut stack = Vec::with_capacity(256);

    let mut byte_pos = 0usize;
    let mut bit_buf = 0u32;
    let mut bit_cnt = 0u8;

    let mut read_code = |bits: u8| -> Option<u16> {
        while bit_cnt < bits {
            if byte_pos >= data.len() {
                return None;
            }
            bit_buf |= (data[byte_pos] as u32) << bit_cnt;
            byte_pos += 1;
            bit_cnt += 8;
        }
        let code = (bit_buf & ((1u32 << bits) - 1)) as u16;
        bit_buf >>= bits;
        bit_cnt -= bits;
        Some(code)
    };

    let mut prev_code: Option<u16> = None;
    while out.len() < expected {
        let code = match read_code(code_size) {
            Some(c) => c,
            None => break,
        };
        if code == clear_code {
            code_size = min_bits + 1;
            next_code = eoi_code + 1;
            prev_code = None;
            continue;
        }
        if code == eoi_code {
            break;
        }

        if let Some(prev) = prev_code {
            let mut cur = if code < next_code {
                code
            } else if code == next_code {
                prev
            } else {
                return Err("Invalid GIF LZW code");
            };
            stack.clear();
            let mut guard = 0usize;
            while cur >= clear_code && guard < 4096 {
                stack.push(suffix[cur as usize]);
                cur = prefix[cur as usize];
                guard += 1;
            }
            let fc = first_char[cur as usize];
            stack.push(fc);
            for &b in stack.iter().rev() {
                if out.len() < expected {
                    out.push(b);
                }
            }
            if code == next_code && out.len() < expected {
                out.push(first_char[prev as usize]);
            }
            if next_code < 4096 {
                prefix[next_code as usize] = prev;
                let added_fc = first_char[prev as usize];
                let ch = if code < next_code { fc } else { added_fc };
                suffix[next_code as usize] = ch;
                first_char[next_code as usize] = added_fc;
                next_code += 1;
                if next_code == (1u16 << code_size) && code_size < 12 {
                    code_size += 1;
                }
            }
        } else {
            if code >= clear_code {
                return Err("Invalid initial GIF LZW code");
            }
            out.push(code as u8);
        }
        prev_code = Some(code);
    }

    while out.len() < expected {
        out.push(0);
    }
    Ok(out)
}

// Baseline JPEG (SOF0) Decoder
#[derive(Clone, Default)]
struct JpegHuff {
    counts: [u16; 17],
    symbols: Vec<u8>,
}

impl JpegHuff {
    fn from_counts(counts_16: &[u8], syms: &[u8]) -> Self {
        let mut counts = [0u16; 17];
        for i in 0..16 {
            counts[i + 1] = counts_16[i] as u16;
        }
        Self {
            counts,
            symbols: syms.to_vec(),
        }
    }
}

struct JpegBitReader<'a> {
    data: &'a [u8],
    pos: usize,
    bit_buf: u32,
    bit_cnt: u8,
}

impl<'a> JpegBitReader<'a> {
    fn new(data: &'a [u8], pos: usize) -> Self {
        Self {
            data,
            pos,
            bit_buf: 0,
            bit_cnt: 0,
        }
    }

    fn next_byte_unstuffed(&mut self) -> Result<u8, &'static str> {
        if self.pos >= self.data.len() {
            return Ok(0);
        }
        let b = self.data[self.pos];
        self.pos += 1;
        if b == 0xFF && self.pos < self.data.len() {
            let nxt = self.data[self.pos];
            if nxt == 0x00 {
                self.pos += 1;
            } else if (0xD0..=0xD7).contains(&nxt) {
                self.pos += 1;
                return self.next_byte_unstuffed();
            } else {
                // End of scan marker reached
                self.pos -= 1;
                return Ok(0);
            }
        }
        Ok(b)
    }

    #[inline]
    fn read_bit(&mut self) -> Result<u32, &'static str> {
        if self.bit_cnt == 0 {
            let b = self.next_byte_unstuffed()?;
            self.bit_buf = b as u32;
            self.bit_cnt = 8;
        }
        self.bit_cnt -= 1;
        Ok((self.bit_buf >> self.bit_cnt) & 1)
    }

    #[inline]
    fn read_bits(&mut self, n: u8) -> Result<i32, &'static str> {
        let mut v = 0i32;
        for _ in 0..n {
            v = (v << 1) | (self.read_bit()? as i32);
        }
        Ok(v)
    }

    fn decode_huff(&mut self, h: &JpegHuff) -> Result<u8, &'static str> {
        let mut code = 0i32;
        let mut first = 0i32;
        let mut index = 0i32;
        for len in 1..=16usize {
            code |= self.read_bit()? as i32;
            let count = h.counts[len] as i32;
            if code - count < first {
                let idx = (index + (code - first)) as usize;
                return h.symbols.get(idx).copied().ok_or("JPEG Huffman index error");
            }
            index += count;
            first += count;
            first <<= 1;
            code <<= 1;
        }
        Err("Invalid JPEG Huffman code")
    }

    #[inline]
    fn receive_extend(&mut self, n: u8) -> Result<i32, &'static str> {
        if n == 0 {
            return Ok(0);
        }
        let v = self.read_bits(n)?;
        let vt = 1i32 << (n - 1);
        if v < vt {
            Ok(v - (2 * vt - 1))
        } else {
            Ok(v)
        }
    }

    fn byte_align(&mut self) {
        self.bit_cnt = 0;
        self.bit_buf = 0;
    }
}

const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27,
    20, 13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58,
    59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

#[derive(Clone, Copy, Default)]
struct JpegComp {
    id: u8,
    h_samp: u8,
    v_samp: u8,
    qt_idx: u8,
    dc_tbl: u8,
    ac_tbl: u8,
}

fn decode_jpeg(data: &[u8]) -> Result<ImageData, &'static str> {
    let mut pos = 2usize;
    let mut qtables = [[0i32; 64]; 4];
    let mut dc_huff: [Option<JpegHuff>; 4] = [None, None, None, None];
    let mut ac_huff: [Option<JpegHuff>; 4] = [None, None, None, None];
    let mut width = 0u32;
    let mut height = 0u32;
    let mut comps = [JpegComp::default(); 3];
    let mut num_comps = 0usize;
    let mut restart_interval = 0u16;
    let mut scan_start = None;

    while pos + 4 <= data.len() {
        if data[pos] != 0xFF {
            pos += 1;
            continue;
        }
        while pos < data.len() && data[pos] == 0xFF {
            pos += 1;
        }
        if pos >= data.len() {
            break;
        }
        let marker = data[pos];
        pos += 1;
        if marker == 0xD9 {
            break;
        }
        if marker == 0x00 || (0xD0..=0xD7).contains(&marker) || marker == 0xD8 {
            continue;
        }
        if pos + 2 > data.len() {
            break;
        }
        let seg_len = u16::from_be_bytes([data[pos], data[pos + 1]]) as usize;
        if seg_len < 2 || pos + seg_len > data.len() {
            return Err("Invalid JPEG marker segment");
        }
        let seg = &data[pos + 2..pos + seg_len];
        pos += seg_len;

        match marker {
            0xDB => {
                // DQT
                let mut p = 0usize;
                while p < seg.len() {
                    let info = seg[p];
                    p += 1;
                    let prec = info >> 4;
                    let idx = (info & 0x0F) as usize;
                    if idx >= 4 {
                        return Err("Invalid JPEG DQT index");
                    }
                    if prec == 0 {
                        if p + 64 > seg.len() {
                            return Err("Truncated DQT");
                        }
                        for k in 0..64 {
                            qtables[idx][ZIGZAG[k]] = seg[p + k] as i32;
                        }
                        p += 64;
                    } else {
                        if p + 128 > seg.len() {
                            return Err("Truncated 16-bit DQT");
                        }
                        for k in 0..64 {
                            qtables[idx][ZIGZAG[k]] =
                                u16::from_be_bytes([seg[p + k * 2], seg[p + k * 2 + 1]]) as i32;
                        }
                        p += 128;
                    }
                }
            }
            0xC0 => {
                // SOF0 Baseline
                if seg.len() < 6 || seg[0] != 8 {
                    return Err("Unsupported JPEG precision");
                }
                height = u16::from_be_bytes([seg[1], seg[2]]) as u32;
                width = u16::from_be_bytes([seg[3], seg[4]]) as u32;
                num_comps = seg[5] as usize;
                if width == 0 || height == 0 || width > 8192 || height > 8192 {
                    return Err("JPEG dimensions out of range");
                }
                if (num_comps != 1 && num_comps != 3) || seg.len() < 6 + num_comps * 3 {
                    return Err("Unsupported JPEG component count");
                }
                for c in 0..num_comps {
                    comps[c].id = seg[6 + c * 3];
                    let hv = seg[6 + c * 3 + 1];
                    comps[c].h_samp = (hv >> 4).max(1);
                    comps[c].v_samp = (hv & 0x0F).max(1);
                    comps[c].qt_idx = seg[6 + c * 3 + 2].min(3);
                }
            }
            0xC2 => return Err("Progressive JPEG (SOF2) not supported"),
            0xC4 => {
                // DHT
                let mut p = 0usize;
                while p + 17 <= seg.len() {
                    let tc_th = seg[p];
                    let tc = tc_th >> 4;
                    let th = (tc_th & 0x0F) as usize;
                    if th >= 4 {
                        return Err("Invalid JPEG DHT index");
                    }
                    let counts = &seg[p + 1..p + 17];
                    let sum: usize = counts.iter().map(|&x| x as usize).sum();
                    p += 17;
                    if p + sum > seg.len() {
                        return Err("Truncated JPEG DHT");
                    }
                    let tbl = JpegHuff::from_counts(counts, &seg[p..p + sum]);
                    p += sum;
                    if tc == 0 {
                        dc_huff[th] = Some(tbl);
                    } else {
                        ac_huff[th] = Some(tbl);
                    }
                }
            }
            0xDD => {
                if seg.len() >= 2 {
                    restart_interval = u16::from_be_bytes([seg[0], seg[1]]);
                }
            }
            0xDA => {
                // SOS
                if seg.is_empty() {
                    return Err("Invalid JPEG SOS");
                }
                let n = seg[0] as usize;
                if seg.len() < 1 + n * 2 + 3 {
                    return Err("Truncated JPEG SOS");
                }
                for j in 0..n {
                    let cid = seg[1 + j * 2];
                    let td_ta = seg[1 + j * 2 + 1];
                    for c in 0..num_comps {
                        if comps[c].id == cid {
                            comps[c].dc_tbl = (td_ta >> 4).min(3);
                            comps[c].ac_tbl = (td_ta & 0x0F).min(3);
                        }
                    }
                }
                scan_start = Some(pos);
                break;
            }
            _ => {}
        }
    }

    let scan_pos = scan_start.ok_or("Missing JPEG SOS")?;
    if width == 0 || num_comps == 0 {
        return Err("Missing JPEG SOF0");
    }

    let mut max_h = 1usize;
    let mut max_v = 1usize;
    for c in 0..num_comps {
        max_h = max_h.max(comps[c].h_samp as usize);
        max_v = max_v.max(comps[c].v_samp as usize);
    }
    let mcu_w = max_h * 8;
    let mcu_h = max_v * 8;
    let mcus_x = ((width as usize) + mcu_w - 1) / mcu_w;
    let mcus_y = ((height as usize) + mcu_h - 1) / mcu_h;

    let mut comp_bufs: [Vec<u8>; 3] = [
        vec![0u8; mcus_x * mcu_w * mcus_y * mcu_h],
        vec![128u8; mcus_x * mcu_w * mcus_y * mcu_h],
        vec![128u8; mcus_x * mcu_w * mcus_y * mcu_h],
    ];

    let mut br = JpegBitReader::new(data, scan_pos);
    let mut dc_pred = [0i32; 3];
    let mut mcu_count = 0u32;

    for my in 0..mcus_y {
        for mx in 0..mcus_x {
            if restart_interval > 0 && mcu_count > 0 && (mcu_count % restart_interval as u32) == 0 {
                br.byte_align();
                dc_pred = [0; 3];
            }
            mcu_count += 1;

            for c in 0..num_comps {
                let hs = comps[c].h_samp as usize;
                let vs = comps[c].v_samp as usize;
                let qt = &qtables[comps[c].qt_idx as usize];
                let dch = dc_huff[comps[c].dc_tbl as usize]
                    .as_ref()
                    .ok_or("Missing JPEG DC table")?;
                let ach = ac_huff[comps[c].ac_tbl as usize]
                    .as_ref()
                    .ok_or("Missing JPEG AC table")?;

                for bv in 0..vs {
                    for bh in 0..hs {
                        let mut block = [0i32; 64];
                        let s = br.decode_huff(dch)?;
                        let diff = br.receive_extend(s & 0x0F)?;
                        dc_pred[c] += diff;
                        block[0] = dc_pred[c] * qt[0];

                        let mut k = 1usize;
                        while k < 64 {
                            let rs = br.decode_huff(ach)?;
                            if rs == 0 {
                                break;
                            }
                            let run = (rs >> 4) as usize;
                            let size = rs & 0x0F;
                            if size == 0 {
                                if run == 15 {
                                    k += 16;
                                    continue;
                                } else {
                                    break;
                                }
                            }
                            k += run;
                            if k >= 64 {
                                break;
                            }
                            let val = br.receive_extend(size)?;
                            block[ZIGZAG[k]] = val * qt[ZIGZAG[k]];
                            k += 1;
                        }

                        let pixels_8x8 = idct_8x8(&block);
                        let sx_scale = max_h / hs;
                        let sy_scale = max_v / vs;
                        let base_x = mx * mcu_w + bh * 8 * sx_scale;
                        let base_y = my * mcu_h + bv * 8 * sy_scale;
                        let stride = mcus_x * mcu_w;
                        for py in 0..8 {
                            for px in 0..8 {
                                let val = pixels_8x8[py * 8 + px];
                                for dy in 0..sy_scale {
                                    for dx in 0..sx_scale {
                                        let ox = base_x + px * sx_scale + dx;
                                        let oy = base_y + py * sy_scale + dy;
                                        comp_bufs[c][oy * stride + ox] = val;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let stride = mcus_x * mcu_w;
    let mut out = vec![255u8; (width as usize) * (height as usize) * 4];
    for y in 0..height as usize {
        for x in 0..width as usize {
            let si = y * stride + x;
            let di = (y * (width as usize) + x) * 4;
            if num_comps == 1 {
                let g = comp_bufs[0][si];
                out[di] = g;
                out[di + 1] = g;
                out[di + 2] = g;
            } else {
                let yy = comp_bufs[0][si] as i32;
                let cb = comp_bufs[1][si] as i32 - 128;
                let cr = comp_bufs[2][si] as i32 - 128;
                let r = yy + ((91881 * cr) >> 16);
                let g = yy - ((22554 * cb + 46802 * cr) >> 16);
                let b = yy + ((116130 * cb) >> 16);
                out[di] = r.clamp(0, 255) as u8;
                out[di + 1] = g.clamp(0, 255) as u8;
                out[di + 2] = b.clamp(0, 255) as u8;
            }
        }
    }

    Ok(ImageData {
        width,
        height,
        pixels: out,
        format: "JPEG",
    })
}

fn idct_8x8(block: &[i32; 64]) -> [u8; 64] {
    // Fixed-point 1D+1D Loeffler/standard IDCT (scaled by 1 << 11)
    let mut tmp = [0i32; 64];
    const W1: i32 = 2841; // 2048 * sqrt(2) * cos(1*pi/16)
    const W2: i32 = 2676;
    const W3: i32 = 2408;
    const W5: i32 = 1609;
    const W6: i32 = 1108;
    const W7: i32 = 565;

    for row in 0..8 {
        let i = row * 8;
        let (x0, x1, x2, x3, x4, x5, x6, x7) = (
            block[i],
            block[i + 1],
            block[i + 2],
            block[i + 3],
            block[i + 4],
            block[i + 5],
            block[i + 6],
            block[i + 7],
        );
        if (x1 | x2 | x3 | x4 | x5 | x6 | x7) == 0 {
            let v = x0 << 3;
            tmp[i..i + 8].fill(v);
            continue;
        }
        let mut s0 = (x0 << 11) + 128;
        let mut s1 = x4 << 11;
        let s2 = x6;
        let s3 = x2;
        let s4 = x1;
        let s5 = x7;
        let s6 = x5;
        let s7 = x3;

        let mut x8 = W7 * (s4 + s5);
        let t4 = x8 + (W1 - W7) * s4;
        let t5 = x8 - (W1 + W7) * s5;
        x8 = W3 * (s6 + s7);
        let t6 = x8 - (W3 - W5) * s6;
        let t7 = x8 - (W3 + W5) * s7;

        x8 = s0 + s1;
        s0 -= s1;
        s1 = W6 * (s3 + s2);
        let t2 = s1 - (W2 + W6) * s2;
        let t3 = s1 + (W2 - W6) * s3;
        s1 = t4 + t6;
        let u4 = t4 - t6;
        let u6 = t5 + t7;
        let u5 = t5 - t7;

        let v7 = s1 + u6;
        let v8 = s1 - u6;
        let v3 = u4 + u5;
        let v4 = u4 - u5;
        let v5 = (181 * (v3 + v4) + 128) >> 8;
        let v6 = (181 * (v3 - v4) + 128) >> 8;

        let p0 = x8 + t3;
        let p3 = x8 - t3;
        let p1 = s0 + t2;
        let p2 = s0 - t2;

        tmp[i] = (p0 + v7) >> 8;
        tmp[i + 7] = (p0 - v7) >> 8;
        tmp[i + 1] = (p1 + v5) >> 8;
        tmp[i + 6] = (p1 - v5) >> 8;
        tmp[i + 2] = (p2 + v6) >> 8;
        tmp[i + 5] = (p2 - v6) >> 8;
        tmp[i + 3] = (p3 + v8) >> 8;
        tmp[i + 4] = (p3 - v8) >> 8;
    }

    let mut out = [0u8; 64];
    for col in 0..8 {
        let (x0, x1, x2, x3, x4, x5, x6, x7) = (
            tmp[col],
            tmp[8 + col],
            tmp[16 + col],
            tmp[24 + col],
            tmp[32 + col],
            tmp[40 + col],
            tmp[48 + col],
            tmp[56 + col],
        );
        if (x1 | x2 | x3 | x4 | x5 | x6 | x7) == 0 {
            let v = (((x0 + 32) >> 6) + 128).clamp(0, 255) as u8;
            for r in 0..8 {
                out[r * 8 + col] = v;
            }
            continue;
        }
        let mut s0 = (x0 << 8) + 8192;
        let mut s1 = x4 << 8;
        let s2 = x6;
        let s3 = x2;
        let s4 = x1;
        let s5 = x7;
        let s6 = x5;
        let s7 = x3;

        let mut x8 = W7 * (s4 + s5) + 4;
        let t4 = (x8 + (W1 - W7) * s4) >> 3;
        let t5 = (x8 - (W1 + W7) * s5) >> 3;
        x8 = W3 * (s6 + s7) + 4;
        let t6 = (x8 - (W3 - W5) * s6) >> 3;
        let t7 = (x8 - (W3 + W5) * s7) >> 3;

        x8 = s0 + s1;
        s0 -= s1;
        s1 = W6 * (s3 + s2) + 4;
        let t2 = (s1 - (W2 + W6) * s2) >> 3;
        let t3 = (s1 + (W2 - W6) * s3) >> 3;
        s1 = t4 + t6;
        let u4 = t4 - t6;
        let u6 = t5 + t7;
        let u5 = t5 - t7;

        let v7 = s1 + u6;
        let v8 = s1 - u6;
        let v3 = u4 + u5;
        let v4 = u4 - u5;
        let v5 = (181 * (v3 + v4) + 128) >> 8;
        let v6 = (181 * (v3 - v4) + 128) >> 8;

        let p0 = x8 + t3;
        let p3 = x8 - t3;
        let p1 = s0 + t2;
        let p2 = s0 - t2;

        out[col] = (((p0 + v7) >> 14) + 128).clamp(0, 255) as u8;
        out[56 + col] = (((p0 - v7) >> 14) + 128).clamp(0, 255) as u8;
        out[8 + col] = (((p1 + v5) >> 14) + 128).clamp(0, 255) as u8;
        out[48 + col] = (((p1 - v5) >> 14) + 128).clamp(0, 255) as u8;
        out[16 + col] = (((p2 + v6) >> 14) + 128).clamp(0, 255) as u8;
        out[40 + col] = (((p2 - v6) >> 14) + 128).clamp(0, 255) as u8;
        out[24 + col] = (((p3 + v8) >> 14) + 128).clamp(0, 255) as u8;
        out[32 + col] = (((p3 - v8) >> 14) + 128).clamp(0, 255) as u8;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_decode_embedded_ico_and_ppm() {
        let ppm = b"P6\n2 1\n255\n\xFF\x00\x00\x00\xFF\x00";
        let img = decode_image(ppm).unwrap();
        assert_eq!((img.width, img.height), (2, 1));
        assert_eq!(&img.pixels[0..4], &[255, 0, 0, 255]);
        assert_eq!(&img.pixels[4..8], &[0, 255, 0, 255]);

        let ico_bytes = include_bytes!("../assets/rcommander.ico");
        let ico = decode_image(ico_bytes).unwrap();
        assert_eq!((ico.width, ico.height), (32, 32));
    }

    #[test]
    fn test_decode_real_png_gif_jpg_via_dotnet() {
        let dir = std::env::temp_dir().join("rcommander_img_test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let png_p = dir.join("test.png");
        let gif_p = dir.join("test.gif");
        let jpg_p = dir.join("test.jpg");

        let ps = format!(
            "Add-Type -AssemblyName System.Drawing; \
             $bmp = New-Object System.Drawing.Bitmap(16, 12); \
             $g = [System.Drawing.Graphics]::FromImage($bmp); \
             $g.Clear([System.Drawing.Color]::FromArgb(255, 40, 120, 220)); \
             $bmp.Save('{}', [System.Drawing.Imaging.ImageFormat]::Png); \
             $bmp.Save('{}', [System.Drawing.Imaging.ImageFormat]::Gif); \
             $bmp.Save('{}', [System.Drawing.Imaging.ImageFormat]::Jpeg); \
             $g.Dispose(); $bmp.Dispose()",
            png_p.to_string_lossy(),
            gif_p.to_string_lossy(),
            jpg_p.to_string_lossy(),
        );
        let st = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", &ps])
            .status()
            .unwrap();
        assert!(st.success());

        let png = decode_image(&std::fs::read(&png_p).unwrap()).unwrap();
        assert_eq!((png.width, png.height, png.format), (16, 12, "PNG"));
        assert_eq!(&png.pixels[0..4], &[40, 120, 220, 255]);

        let gif = decode_image(&std::fs::read(&gif_p).unwrap()).unwrap();
        assert_eq!((gif.width, gif.height, gif.format), (16, 12, "GIF"));
        assert!(gif.pixels[3] == 255);

        let jpg = decode_image(&std::fs::read(&jpg_p).unwrap()).unwrap();
        assert_eq!((jpg.width, jpg.height, jpg.format), (16, 12, "JPEG"));
        // JPEG compression is lossy, check close to (40, 120, 220)
        assert!((jpg.pixels[0] as i32 - 40).abs() < 20);
        assert!((jpg.pixels[1] as i32 - 120).abs() < 20);
        assert!((jpg.pixels[2] as i32 - 220).abs() < 20);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
