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
    Err("Unsupported image format (supports PNG, BMP, ICO, TGA, PPM/PGM)")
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
}
