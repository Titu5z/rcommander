use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use crate::util;

#[derive(Clone, Debug)]
pub struct ZipEntry {
    pub name: String, // Normalized forward-slash path, no leading '/', dirs end with '/' or is_dir=true
    pub is_dir: bool,
    pub method: u16,
    pub crc32: u32,
    pub comp_size: u64,
    pub uncomp_size: u64,
    pub local_offset: u64,
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub min: u8,
}

#[derive(Clone, Debug)]
pub struct ZipVirtualItem {
    pub name: String,
    pub full_path: String,
    pub is_dir: bool,
    pub size: u64,
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub min: u8,
    pub entry_index: Option<usize>, // Some(idx) for explicit file/dir entry, None for synthesized dir
}

pub trait ZipSource {
    fn file_len(&self) -> u64;
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<usize, &'static str>;
}

pub trait ZipSink {
    fn write_all(&mut self, data: &[u8]) -> Result<(), &'static str>;
}

impl ZipSink for Vec<u8> {
    fn write_all(&mut self, data: &[u8]) -> Result<(), &'static str> {
        self.extend_from_slice(data);
        Ok(())
    }
}

pub struct SliceSource<'a>(pub &'a [u8]);

impl<'a> ZipSource for SliceSource<'a> {
    fn file_len(&self) -> u64 {
        self.0.len() as u64
    }
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<usize, &'static str> {
        let off = offset as usize;
        if off >= self.0.len() {
            return Ok(0);
        }
        let n = (self.0.len() - off).min(buf.len());
        buf[..n].copy_from_slice(&self.0[off..off + n]);
        Ok(n)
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
fn u64_le(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes([
        b[o],
        b[o + 1],
        b[o + 2],
        b[o + 3],
        b[o + 4],
        b[o + 5],
        b[o + 6],
        b[o + 7],
    ])
}

pub fn crc32_update(mut crc: u32, data: &[u8]) -> u32 {
    crc = !crc;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn decode_zip_name(bytes: &[u8], utf8_flag: bool) -> String {
    if utf8_flag {
        if let Ok(s) = core::str::from_utf8(bytes) {
            return normalize_zip_path(s);
        }
    }
    if let Ok(s) = core::str::from_utf8(bytes) {
        return normalize_zip_path(s);
    }
    // Fallback Latin1/CP437-ish ASCII-safe mapping
    let mut s = String::with_capacity(bytes.len());
    for &b in bytes {
        if b < 0x80 {
            s.push(b as char);
        } else {
            s.push(b as char);
        }
    }
    normalize_zip_path(&s)
}

fn normalize_zip_path(raw: &str) -> String {
    let mut s = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch == '\\' {
            s.push('/');
        } else {
            s.push(ch);
        }
    }
    let trimmed = s.trim_start_matches('/');
    String::from(trimmed)
}

fn dos_datetime(time: u16, date: u16) -> (u16, u8, u8, u8, u8) {
    let year = 1980 + ((date >> 9) & 0x7F);
    let month = ((date >> 5) & 0x0F).clamp(1, 12) as u8;
    let day = (date & 0x1F).clamp(1, 31) as u8;
    let hour = ((time >> 11) & 0x1F).min(23) as u8;
    let min = ((time >> 5) & 0x3F).min(59) as u8;
    (year, month, day, hour, min)
}

pub fn parse_central_directory<S: ZipSource>(src: &mut S) -> Result<Vec<ZipEntry>, &'static str> {
    let file_len = src.file_len();
    if file_len < 22 {
        return Err("File too small to be a ZIP");
    }
    let search_len = file_len.min(65535 + 22) as usize;
    let search_start = file_len - search_len as u64;
    let mut tail = vec![0u8; search_len];
    let n = src.read_at(search_start, &mut tail)?;
    tail.truncate(n);

    let mut eocd_rel = None;
    if tail.len() >= 22 {
        for i in (0..=tail.len() - 22).rev() {
            if tail[i..i + 4] == [0x50, 0x4b, 0x05, 0x06] {
                let cmt_len = u16_le(&tail, i + 20) as usize;
                if i + 22 + cmt_len == tail.len() {
                    eocd_rel = Some(i);
                    break;
                }
            }
        }
    }
    let eocd_pos = eocd_rel.ok_or("ZIP End of Central Directory not found")?;
    let mut cd_size = u32_le(&tail, eocd_pos + 12) as u64;
    let mut cd_offset = u32_le(&tail, eocd_pos + 16) as u64;
    let total_entries16 = u16_le(&tail, eocd_pos + 10);

    // Check ZIP64 EOCD Locator if needed
    if cd_offset == 0xFFFF_FFFF || cd_size == 0xFFFF_FFFF || total_entries16 == 0xFFFF {
        if eocd_pos >= 20 && tail[eocd_pos - 20..eocd_pos - 16] == [0x50, 0x4b, 0x06, 0x07] {
            let z64_off = u64_le(&tail, eocd_pos - 12);
            let mut z64 = [0u8; 56];
            if src.read_at(z64_off, &mut z64)? == 56 && z64[0..4] == [0x50, 0x4b, 0x06, 0x06] {
                cd_size = u64_le(&z64, 40);
                cd_offset = u64_le(&z64, 48);
            }
        }
    }

    if cd_offset + cd_size > file_len || cd_size > 128 * 1024 * 1024 {
        return Err("Invalid ZIP Central Directory bounds");
    }

    let mut cd_buf = vec![0u8; cd_size as usize];
    let mut read_done = 0usize;
    while read_done < cd_buf.len() {
        let got = src.read_at(cd_offset + read_done as u64, &mut cd_buf[read_done..])?;
        if got == 0 {
            break;
        }
        read_done += got;
    }
    cd_buf.truncate(read_done);

    let mut entries = Vec::new();
    let mut pos = 0usize;
    while pos + 46 <= cd_buf.len() {
        if cd_buf[pos..pos + 4] != [0x50, 0x4b, 0x01, 0x02] {
            break;
        }
        let flags = u16_le(&cd_buf, pos + 8);
        let method = u16_le(&cd_buf, pos + 10);
        let mod_time = u16_le(&cd_buf, pos + 12);
        let mod_date = u16_le(&cd_buf, pos + 14);
        let crc32 = u32_le(&cd_buf, pos + 16);
        let mut comp_size = u32_le(&cd_buf, pos + 20) as u64;
        let mut uncomp_size = u32_le(&cd_buf, pos + 24) as u64;
        let name_len = u16_le(&cd_buf, pos + 28) as usize;
        let extra_len = u16_le(&cd_buf, pos + 30) as usize;
        let cmt_len = u16_le(&cd_buf, pos + 32) as usize;
        let ext_attr = u32_le(&cd_buf, pos + 38);
        let mut local_offset = u32_le(&cd_buf, pos + 42) as u64;

        let rec_end = pos + 46 + name_len + extra_len + cmt_len;
        if rec_end > cd_buf.len() {
            break;
        }

        let name_bytes = &cd_buf[pos + 46..pos + 46 + name_len];
        let extra_bytes = &cd_buf[pos + 46 + name_len..pos + 46 + name_len + extra_len];

        // Parse ZIP64 extra field (tag 0x0001)
        if comp_size == 0xFFFF_FFFF || uncomp_size == 0xFFFF_FFFF || local_offset == 0xFFFF_FFFF {
            let mut ep = 0usize;
            while ep + 4 <= extra_bytes.len() {
                let tag = u16_le(extra_bytes, ep);
                let sz = u16_le(extra_bytes, ep + 2) as usize;
                ep += 4;
                if ep + sz > extra_bytes.len() {
                    break;
                }
                if tag == 0x0001 {
                    let mut zp = ep;
                    if uncomp_size == 0xFFFF_FFFF && zp + 8 <= ep + sz {
                        uncomp_size = u64_le(extra_bytes, zp);
                        zp += 8;
                    }
                    if comp_size == 0xFFFF_FFFF && zp + 8 <= ep + sz {
                        comp_size = u64_le(extra_bytes, zp);
                        zp += 8;
                    }
                    if local_offset == 0xFFFF_FFFF && zp + 8 <= ep + sz {
                        local_offset = u64_le(extra_bytes, zp);
                    }
                    break;
                }
                ep += sz;
            }
        }

        let mut name = decode_zip_name(name_bytes, (flags & 0x0800) != 0);
        let is_dir = name.ends_with('/') || (ext_attr & 0x10 != 0);
        if name.ends_with('/') {
            name.pop();
        }
        if !name.is_empty() {
            let (year, month, day, hour, min) = dos_datetime(mod_time, mod_date);
            entries.push(ZipEntry {
                name,
                is_dir,
                method,
                crc32,
                comp_size,
                uncomp_size,
                local_offset,
                year,
                month,
                day,
                hour,
                min,
            });
        }
        pos = rec_end;
    }

    Ok(entries)
}

/// List direct children inside `subpath` (e.g. `""` for zip root, `"a/b"` for subdir).
pub fn list_virtual_dir(entries: &[ZipEntry], subpath: &str) -> Vec<ZipVirtualItem> {
    let prefix = subpath.trim_matches('/');
    let mut items: Vec<ZipVirtualItem> = Vec::new();

    for (idx, e) in entries.iter().enumerate() {
        let rel = if prefix.is_empty() {
            e.name.as_str()
        } else if let Some(rest) = e.name.strip_prefix(prefix) {
            if let Some(stripped) = rest.strip_prefix('/') {
                stripped
            } else {
                continue;
            }
        } else {
            continue;
        };

        if rel.is_empty() {
            continue;
        }

        if let Some(slash) = rel.find('/') {
            let dir_name = &rel[..slash];
            if dir_name.is_empty() {
                continue;
            }
            if !items.iter().any(|x| x.is_dir && util::eq_ignore_ascii_case(&x.name, dir_name)) {
                let mut full_path = String::new();
                if !prefix.is_empty() {
                    full_path.push_str(prefix);
                    full_path.push('/');
                }
                full_path.push_str(dir_name);
                items.push(ZipVirtualItem {
                    name: String::from(dir_name),
                    full_path,
                    is_dir: true,
                    size: 0,
                    year: e.year,
                    month: e.month,
                    day: e.day,
                    hour: e.hour,
                    min: e.min,
                    entry_index: None,
                });
            }
        } else if e.is_dir {
            if !items.iter().any(|x| x.is_dir && util::eq_ignore_ascii_case(&x.name, rel)) {
                items.push(ZipVirtualItem {
                    name: String::from(rel),
                    full_path: e.name.clone(),
                    is_dir: true,
                    size: 0,
                    year: e.year,
                    month: e.month,
                    day: e.day,
                    hour: e.hour,
                    min: e.min,
                    entry_index: Some(idx),
                });
            }
        } else {
            items.push(ZipVirtualItem {
                name: String::from(rel),
                full_path: e.name.clone(),
                is_dir: false,
                size: e.uncomp_size,
                year: e.year,
                month: e.month,
                day: e.day,
                hour: e.hour,
                min: e.min,
                entry_index: Some(idx),
            });
        }
    }

    items
}

pub fn extract_entry<S: ZipSource, W: ZipSink>(
    src: &mut S,
    entry: &ZipEntry,
    sink: &mut W,
) -> Result<(), &'static str> {
    if entry.is_dir {
        return Ok(());
    }
    let mut lfh = [0u8; 30];
    if src.read_at(entry.local_offset, &mut lfh)? != 30 || lfh[0..4] != [0x50, 0x4b, 0x03, 0x04] {
        return Err("Invalid ZIP Local File Header");
    }
    let name_len = u16_le(&lfh, 26) as u64;
    let extra_len = u16_le(&lfh, 28) as u64;
    let data_offset = entry.local_offset + 30 + name_len + extra_len;

    let mut reader = BufferedZipReader::new(src, data_offset, entry.comp_size);
    let mut crc = 0u32;

    match entry.method {
        0 => {
            // Stored
            let mut rem = entry.uncomp_size;
            let mut buf = [0u8; 16384];
            while rem > 0 {
                let want = (rem as usize).min(buf.len());
                let got = reader.read_raw(&mut buf[..want])?;
                if got == 0 {
                    return Err("Unexpected EOF in stored ZIP entry");
                }
                crc = crc32_update(crc, &buf[..got]);
                sink.write_all(&buf[..got])?;
                rem -= got as u64;
            }
        }
        8 => {
            // Deflate (RFC 1951)
            crc = inflate_stream(&mut reader, sink)?;
        }
        _ => return Err("Unsupported ZIP compression method (only Store & Deflate)"),
    }

    if crc != entry.crc32 && entry.uncomp_size > 0 {
        return Err("ZIP CRC32 mismatch");
    }
    Ok(())
}

/// Decompress a zlib-wrapped (RFC 1950) deflate stream (used by PNG IDAT chunks).
pub fn inflate_zlib_bytes(zlib_data: &[u8]) -> Result<Vec<u8>, &'static str> {
    if zlib_data.len() < 6 {
        return Err("Zlib stream too short");
    }
    let cmf = zlib_data[0];
    let flg = zlib_data[1];
    if (cmf & 0x0F) != 8 || (((cmf as u16) << 8 | flg as u16) % 31) != 0 {
        return Err("Invalid zlib header");
    }
    let start = if (flg & 0x20) != 0 { 6 } else { 2 };
    if zlib_data.len() < start + 4 {
        return Err("Truncated zlib payload");
    }
    let deflate_slice = &zlib_data[start..zlib_data.len() - 4];
    let mut src = SliceSource(deflate_slice);
    let mut reader = BufferedZipReader::new(&mut src, 0, deflate_slice.len() as u64);
    let mut out = Vec::new();
    let _crc = inflate_stream(&mut reader, &mut out)?;
    Ok(out)
}

struct BufferedZipReader<'a, S: ZipSource> {
    src: &'a mut S,
    offset: u64,
    remaining: u64,
    buf: Vec<u8>,
    pos: usize,
    len: usize,
    bit_buf: u64,
    bit_cnt: u8,
}

impl<'a, S: ZipSource> BufferedZipReader<'a, S> {
    fn new(src: &'a mut S, start: u64, comp_size: u64) -> Self {
        Self {
            src,
            offset: start,
            remaining: comp_size,
            buf: vec![0u8; 32768],
            pos: 0,
            len: 0,
            bit_buf: 0,
            bit_cnt: 0,
        }
    }

    fn refill(&mut self) -> Result<bool, &'static str> {
        if self.remaining == 0 {
            return Ok(false);
        }
        let want = (self.remaining as usize).min(self.buf.len());
        let got = self.src.read_at(self.offset, &mut self.buf[..want])?;
        if got == 0 {
            self.remaining = 0;
            return Ok(false);
        }
        self.offset += got as u64;
        self.remaining -= got as u64;
        self.pos = 0;
        self.len = got;
        Ok(true)
    }

    #[inline]
    fn next_byte(&mut self) -> Result<u8, &'static str> {
        if self.pos >= self.len && !self.refill()? {
            return Err("Unexpected end of deflate stream");
        }
        let b = self.buf[self.pos];
        self.pos += 1;
        Ok(b)
    }

    fn read_raw(&mut self, out: &mut [u8]) -> Result<usize, &'static str> {
        if self.pos >= self.len && !self.refill()? {
            return Ok(0);
        }
        let n = (self.len - self.pos).min(out.len());
        out[..n].copy_from_slice(&self.buf[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }

    #[inline]
    fn ensure_bits(&mut self, n: u8) -> Result<(), &'static str> {
        while self.bit_cnt < n {
            let b = self.next_byte()? as u64;
            self.bit_buf |= b << self.bit_cnt;
            self.bit_cnt += 8;
        }
        Ok(())
    }

    #[inline]
    fn read_bits(&mut self, n: u8) -> Result<u32, &'static str> {
        if n == 0 {
            return Ok(0);
        }
        self.ensure_bits(n)?;
        let val = (self.bit_buf & ((1u64 << n) - 1)) as u32;
        self.bit_buf >>= n;
        self.bit_cnt -= n;
        Ok(val)
    }

    fn align_byte(&mut self) {
        let drop = self.bit_cnt & 7;
        self.bit_buf >>= drop;
        self.bit_cnt -= drop;
    }

    fn read_aligned_u16(&mut self) -> Result<u16, &'static str> {
        let b0 = if self.bit_cnt >= 8 {
            let v = (self.bit_buf & 0xFF) as u8;
            self.bit_buf >>= 8;
            self.bit_cnt -= 8;
            v
        } else {
            self.next_byte()?
        };
        let b1 = if self.bit_cnt >= 8 {
            let v = (self.bit_buf & 0xFF) as u8;
            self.bit_buf >>= 8;
            self.bit_cnt -= 8;
            v
        } else {
            self.next_byte()?
        };
        Ok(u16::from_le_bytes([b0, b1]))
    }
}

const MAX_BITS: usize = 15;

struct HuffTree {
    counts: [u16; MAX_BITS + 1],
    symbols: Vec<u16>,
}

impl HuffTree {
    fn from_lengths(lengths: &[u8]) -> Result<Self, &'static str> {
        let mut counts = [0u16; MAX_BITS + 1];
        for &l in lengths {
            if (l as usize) > MAX_BITS {
                return Err("Invalid Huffman code length");
            }
            if l > 0 {
                counts[l as usize] += 1;
            }
        }
        let mut offs = [0u16; MAX_BITS + 1];
        let mut total = 0u16;
        for bits in 1..=MAX_BITS {
            offs[bits] = total;
            total += counts[bits];
        }
        let mut symbols = vec![0u16; total as usize];
        for (sym, &l) in lengths.iter().enumerate() {
            if l > 0 {
                let idx = offs[l as usize] as usize;
                offs[l as usize] += 1;
                symbols[idx] = sym as u16;
            }
        }
        Ok(Self { counts, symbols })
    }

    #[inline]
    fn decode<S: ZipSource>(&self, br: &mut BufferedZipReader<'_, S>) -> Result<u16, &'static str> {
        let mut code = 0i32;
        let mut first = 0i32;
        let mut index = 0i32;
        for len in 1..=MAX_BITS {
            code |= br.read_bits(1)? as i32;
            let count = self.counts[len] as i32;
            if code - count < first {
                return Ok(self.symbols[(index + (code - first)) as usize]);
            }
            index += count;
            first += count;
            first <<= 1;
            code <<= 1;
        }
        Err("Invalid Huffman symbol")
    }
}

fn fixed_trees() -> Result<(HuffTree, HuffTree), &'static str> {
    let mut lit = [0u8; 288];
    for i in 0..=143 {
        lit[i] = 8;
    }
    for i in 144..=255 {
        lit[i] = 9;
    }
    for i in 256..=279 {
        lit[i] = 7;
    }
    for i in 280..=287 {
        lit[i] = 8;
    }
    let dist = [5u8; 32];
    Ok((HuffTree::from_lengths(&lit)?, HuffTree::from_lengths(&dist)?))
}

fn dynamic_trees<S: ZipSource>(br: &mut BufferedZipReader<'_, S>) -> Result<(HuffTree, HuffTree), &'static str> {
    const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
    let hlit = br.read_bits(5)? as usize + 257;
    let hdist = br.read_bits(5)? as usize + 1;
    let hclen = br.read_bits(4)? as usize + 4;
    if hlit > 288 || hdist > 32 {
        return Err("Invalid dynamic Huffman header");
    }

    let mut cl_lens = [0u8; 19];
    for i in 0..hclen {
        cl_lens[ORDER[i]] = br.read_bits(3)? as u8;
    }
    let cl_tree = HuffTree::from_lengths(&cl_lens)?;

    let total = hlit + hdist;
    let mut lens = vec![0u8; total];
    let mut i = 0usize;
    while i < total {
        let sym = cl_tree.decode(br)? as usize;
        if sym < 16 {
            lens[i] = sym as u8;
            i += 1;
        } else {
            let (val, rep) = match sym {
                16 => {
                    if i == 0 {
                        return Err("Invalid repeat code in Huffman table");
                    }
                    (lens[i - 1], br.read_bits(2)? as usize + 3)
                }
                17 => (0u8, br.read_bits(3)? as usize + 3),
                18 => (0u8, br.read_bits(7)? as usize + 11),
                _ => return Err("Invalid code length symbol"),
            };
            if i + rep > total {
                return Err("Huffman code length overflow");
            }
            for _ in 0..rep {
                lens[i] = val;
                i += 1;
            }
        }
    }

    Ok((
        HuffTree::from_lengths(&lens[..hlit])?,
        HuffTree::from_lengths(&lens[hlit..])?,
    ))
}

const LEN_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LEN_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];

fn inflate_stream<S: ZipSource, W: ZipSink>(
    br: &mut BufferedZipReader<'_, S>,
    sink: &mut W,
) -> Result<u32, &'static str> {
    const WIN_SIZE: usize = 32768;
    const WIN_MASK: usize = WIN_SIZE - 1;
    let mut win = vec![0u8; WIN_SIZE];
    let mut wpos = 0usize;
    let mut out_chunk = vec![0u8; 16384];
    let mut opos = 0usize;
    let mut crc = 0u32;

    macro_rules! push_byte {
        ($b:expr) => {{
            let byte = $b;
            win[wpos] = byte;
            wpos = (wpos + 1) & WIN_MASK;
            out_chunk[opos] = byte;
            opos += 1;
            if opos == out_chunk.len() {
                crc = crc32_update(crc, &out_chunk);
                sink.write_all(&out_chunk)?;
                opos = 0;
            }
        }};
    }

    loop {
        let bfinal = br.read_bits(1)?;
        let btype = br.read_bits(2)?;

        match btype {
            0 => {
                br.align_byte();
                let len = br.read_aligned_u16()?;
                let nlen = br.read_aligned_u16()?;
                if len != !nlen {
                    return Err("Invalid stored deflate block length");
                }
                for _ in 0..len {
                    let b = if br.bit_cnt >= 8 {
                        let v = (br.bit_buf & 0xFF) as u8;
                        br.bit_buf >>= 8;
                        br.bit_cnt -= 8;
                        v
                    } else {
                        br.next_byte()?
                    };
                    push_byte!(b);
                }
            }
            1 | 2 => {
                let (lit_tree, dist_tree) = if btype == 1 {
                    fixed_trees()?
                } else {
                    dynamic_trees(br)?
                };
                loop {
                    let sym = lit_tree.decode(br)?;
                    if sym < 256 {
                        push_byte!(sym as u8);
                    } else if sym == 256 {
                        break;
                    } else {
                        let lidx = (sym - 257) as usize;
                        if lidx >= LEN_BASE.len() {
                            return Err("Invalid deflate length symbol");
                        }
                        let length = LEN_BASE[lidx] as usize + br.read_bits(LEN_EXTRA[lidx])? as usize;
                        let dsym = dist_tree.decode(br)? as usize;
                        if dsym >= DIST_BASE.len() {
                            return Err("Invalid deflate distance symbol");
                        }
                        let dist = DIST_BASE[dsym] as usize + br.read_bits(DIST_EXTRA[dsym])? as usize;
                        for _ in 0..length {
                            let src_idx = wpos.wrapping_sub(dist) & WIN_MASK;
                            let b = win[src_idx];
                            push_byte!(b);
                        }
                    }
                }
            }
            _ => return Err("Invalid deflate block type"),
        }

        if bfinal != 0 {
            break;
        }
    }

    if opos > 0 {
        crc = crc32_update(crc, &out_chunk[..opos]);
        sink.write_all(&out_chunk[..opos])?;
    }
    Ok(crc)
}

struct BitWriter {
    out: Vec<u8>,
    bit_buf: u64,
    bit_cnt: u8,
}

impl BitWriter {
    fn new(cap: usize) -> Self {
        Self {
            out: Vec::with_capacity(cap),
            bit_buf: 0,
            bit_cnt: 0,
        }
    }

    #[inline]
    fn write_bits(&mut self, val: u32, n: u8) {
        self.bit_buf |= (val as u64) << self.bit_cnt;
        self.bit_cnt += n;
        while self.bit_cnt >= 8 {
            self.out.push((self.bit_buf & 0xFF) as u8);
            self.bit_buf >>= 8;
            self.bit_cnt -= 8;
        }
    }

    #[inline]
    fn write_huff_msb(&mut self, code: u16, n: u8) {
        let mut rev = 0u32;
        let mut c = code as u32;
        for _ in 0..n {
            rev = (rev << 1) | (c & 1);
            c >>= 1;
        }
        self.write_bits(rev, n);
    }

    fn finish(mut self) -> Vec<u8> {
        if self.bit_cnt > 0 {
            self.out.push((self.bit_buf & 0xFF) as u8);
        }
        self.out
    }
}

#[inline]
fn emit_fixed_lit(bw: &mut BitWriter, lit: u8) {
    if lit <= 143 {
        bw.write_huff_msb(0x30 + lit as u16, 8);
    } else {
        bw.write_huff_msb(0x190 + (lit as u16 - 144), 9);
    }
}

fn emit_fixed_match(bw: &mut BitWriter, len: usize, dist: usize) {
    let mut lidx = LEN_BASE.len() - 1;
    for i in 0..LEN_BASE.len() {
        let base = LEN_BASE[i] as usize;
        let max_len = base + ((1usize << LEN_EXTRA[i]) - 1);
        if len >= base && len <= max_len {
            lidx = i;
            break;
        }
    }
    let sym = 257 + lidx as u16;
    if sym <= 279 {
        bw.write_huff_msb(sym - 256, 7);
    } else {
        bw.write_huff_msb(0xC0 + (sym - 280), 8);
    }
    if LEN_EXTRA[lidx] > 0 {
        bw.write_bits((len - LEN_BASE[lidx] as usize) as u32, LEN_EXTRA[lidx]);
    }

    let mut didx = 0usize;
    for i in 0..DIST_BASE.len() {
        let base = DIST_BASE[i] as usize;
        let max_d = base + ((1usize << DIST_EXTRA[i]) - 1);
        if dist >= base && dist <= max_d {
            didx = i;
            break;
        }
    }
    bw.write_huff_msb(didx as u16, 5);
    if DIST_EXTRA[didx] > 0 {
        bw.write_bits((dist - DIST_BASE[didx] as usize) as u32, DIST_EXTRA[didx]);
    }
}

/// Pure-Rust RFC 1951 Deflate compressor (LZ77 hash-chain + Fixed Huffman).
pub fn deflate_compress(data: &[u8]) -> Vec<u8> {
    let mut bw = BitWriter::new(data.len() / 2 + 16);
    bw.write_bits(1, 1); // BFINAL = 1
    bw.write_bits(1, 2); // BTYPE = 01 (Fixed Huffman)

    if data.len() >= 3 {
        const HASH_SIZE: usize = 4096;
        const WIN_MASK: usize = 32767;
        let mut head = vec![u32::MAX; HASH_SIZE];
        let mut prev = vec![u32::MAX; 32768];
        let mut pos = 0usize;

        while pos < data.len() {
            let mut best_len = 0usize;
            let mut best_dist = 0usize;

            if pos + 3 <= data.len() {
                let h = (((data[pos] as usize) << 10)
                    ^ ((data[pos + 1] as usize) << 5)
                    ^ (data[pos + 2] as usize))
                    & (HASH_SIZE - 1);
                let mut cand = head[h];
                prev[pos & WIN_MASK] = cand;
                head[h] = pos as u32;

                let mut steps = 0usize;
                let max_match = (data.len() - pos).min(258);
                while cand != u32::MAX && steps < 24 {
                    let cpos = cand as usize;
                    let dist = pos - cpos;
                    if dist == 0 || dist > 32768 {
                        break;
                    }
                    if data[cpos] == data[pos]
                        && data[cpos + 1] == data[pos + 1]
                        && data[cpos + 2] == data[pos + 2]
                    {
                        let mut mlen = 3usize;
                        while mlen < max_match && data[cpos + mlen] == data[pos + mlen] {
                            mlen += 1;
                        }
                        if mlen > best_len {
                            best_len = mlen;
                            best_dist = dist;
                            if mlen == 258 {
                                break;
                            }
                        }
                    }
                    cand = prev[cpos & WIN_MASK];
                    steps += 1;
                }
            }

            if best_len >= 3 {
                emit_fixed_match(&mut bw, best_len, best_dist);
                let end = (pos + best_len).min(data.len().saturating_sub(2));
                for p in (pos + 1)..end {
                    let h = (((data[p] as usize) << 10)
                        ^ ((data[p + 1] as usize) << 5)
                        ^ (data[p + 2] as usize))
                        & (HASH_SIZE - 1);
                    prev[p & WIN_MASK] = head[h];
                    head[h] = p as u32;
                }
                pos += best_len;
            } else {
                emit_fixed_lit(&mut bw, data[pos]);
                pos += 1;
            }
        }
    } else {
        for &b in data {
            emit_fixed_lit(&mut bw, b);
        }
    }

    bw.write_huff_msb(0, 7); // End of block (256)
    bw.finish()
}

pub fn dos_from_parts(year: u16, month: u8, day: u8, hour: u8, min: u8) -> (u16, u16) {
    let y = year.clamp(1980, 2107) - 1980;
    let m = (month as u16).clamp(1, 12);
    let d = (day as u16).clamp(1, 31);
    let h = (hour as u16).min(23);
    let mi = (min as u16).min(59);
    let date = (y << 9) | (m << 5) | d;
    let time = (h << 11) | (mi << 5);
    (time, date)
}

struct WrittenZipEntry {
    name: String,
    is_dir: bool,
    method: u16,
    mod_time: u16,
    mod_date: u16,
    crc32: u32,
    comp_size: u32,
    uncomp_size: u32,
    local_offset: u32,
}

pub struct ZipWriter<W: ZipSink> {
    sink: W,
    offset: u64,
    entries: Vec<WrittenZipEntry>,
}

impl<W: ZipSink> ZipWriter<W> {
    pub fn new(sink: W) -> Self {
        Self {
            sink,
            offset: 0,
            entries: Vec::new(),
        }
    }

    pub fn add_entry(
        &mut self,
        raw_name: &str,
        is_dir: bool,
        data: &[u8],
        mod_time: u16,
        mod_date: u16,
    ) -> Result<(), &'static str> {
        let mut name = normalize_zip_path(raw_name);
        if is_dir && !name.ends_with('/') {
            name.push('/');
        }
        if name.is_empty() {
            return Ok(());
        }

        let (method, payload_owned, crc) = if is_dir || data.is_empty() {
            (0u16, Vec::new(), crc32_update(0, data))
        } else {
            let crc = crc32_update(0, data);
            let comp = deflate_compress(data);
            if comp.len() < data.len() {
                (8u16, comp, crc)
            } else {
                (0u16, Vec::new(), crc)
            }
        };
        let payload: &[u8] = if method == 8 { &payload_owned } else { data };
        let comp_size = payload.len() as u32;
        let uncomp_size = data.len() as u32;
        let name_bytes = name.as_bytes();
        let local_offset = self.offset as u32;

        let mut lfh = [0u8; 30];
        lfh[0..4].copy_from_slice(&0x0403_4b50u32.to_le_bytes());
        lfh[4..6].copy_from_slice(&20u16.to_le_bytes());
        lfh[6..8].copy_from_slice(&0x0800u16.to_le_bytes()); // UTF-8
        lfh[8..10].copy_from_slice(&method.to_le_bytes());
        lfh[10..12].copy_from_slice(&mod_time.to_le_bytes());
        lfh[12..14].copy_from_slice(&mod_date.to_le_bytes());
        lfh[14..18].copy_from_slice(&crc.to_le_bytes());
        lfh[18..22].copy_from_slice(&comp_size.to_le_bytes());
        lfh[22..26].copy_from_slice(&uncomp_size.to_le_bytes());
        lfh[26..28].copy_from_slice(&(name_bytes.len() as u16).to_le_bytes());

        self.sink.write_all(&lfh)?;
        self.sink.write_all(name_bytes)?;
        if !payload.is_empty() {
            self.sink.write_all(payload)?;
        }
        self.offset += 30 + (name_bytes.len() as u64) + (payload.len() as u64);

        self.entries.push(WrittenZipEntry {
            name,
            is_dir,
            method,
            mod_time,
            mod_date,
            crc32: crc,
            comp_size,
            uncomp_size,
            local_offset,
        });
        Ok(())
    }

    pub fn finish(mut self) -> Result<W, &'static str> {
        let cd_offset = self.offset as u32;
        let mut cd_size = 0u32;

        for e in &self.entries {
            let nb = e.name.as_bytes();
            let mut cd = [0u8; 46];
            cd[0..4].copy_from_slice(&0x0201_4b50u32.to_le_bytes());
            cd[4..6].copy_from_slice(&20u16.to_le_bytes());
            cd[6..8].copy_from_slice(&20u16.to_le_bytes());
            cd[8..10].copy_from_slice(&0x0800u16.to_le_bytes()); // UTF-8
            cd[10..12].copy_from_slice(&e.method.to_le_bytes());
            cd[12..14].copy_from_slice(&e.mod_time.to_le_bytes());
            cd[14..16].copy_from_slice(&e.mod_date.to_le_bytes());
            cd[16..20].copy_from_slice(&e.crc32.to_le_bytes());
            cd[20..24].copy_from_slice(&e.comp_size.to_le_bytes());
            cd[24..28].copy_from_slice(&e.uncomp_size.to_le_bytes());
            cd[28..30].copy_from_slice(&(nb.len() as u16).to_le_bytes());
            let ext_attr: u32 = if e.is_dir { 0x10 } else { 0x20 };
            cd[38..42].copy_from_slice(&ext_attr.to_le_bytes());
            cd[42..46].copy_from_slice(&e.local_offset.to_le_bytes());

            self.sink.write_all(&cd)?;
            self.sink.write_all(nb)?;
            cd_size += 46 + nb.len() as u32;
        }

        let cnt = self.entries.len() as u16;
        let mut eocd = [0u8; 22];
        eocd[0..4].copy_from_slice(&0x0605_4b50u32.to_le_bytes());
        eocd[8..10].copy_from_slice(&cnt.to_le_bytes());
        eocd[10..12].copy_from_slice(&cnt.to_le_bytes());
        eocd[12..16].copy_from_slice(&cd_size.to_le_bytes());
        eocd[16..20].copy_from_slice(&cd_offset.to_le_bytes());
        self.sink.write_all(&eocd)?;
        Ok(self.sink)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_crc32_known() {
        assert_eq!(crc32_update(0, b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn test_parse_and_extract_stored_and_deflate_zip() {
        // Build a minimal valid ZIP in memory containing:
        // 1. stored.txt ("hello world")
        // 2. sub/deflated.txt (deflated via fixed Huffman block)
        let data1 = b"hello world";
        let crc1 = crc32_update(0, data1);

        // Fixed Huffman deflate of "AAAAAAAAAA" (10 bytes):
        // Let's use stored deflate block (BTYPE=00) inside deflate stream OR test fixed/dynamic with real zip in integration test.
        // Actually, let's encode BTYPE=00 deflate stream for data2 = b"deflate block test!"
        let data2 = b"deflate block test!";
        let crc2 = crc32_update(0, data2);
        let mut comp2 = Vec::new();
        comp2.push(0x01); // BFINAL=1, BTYPE=00
        let l = data2.len() as u16;
        comp2.extend_from_slice(&l.to_le_bytes());
        comp2.extend_from_slice(&(!l).to_le_bytes());
        comp2.extend_from_slice(data2);

        let mut zip = Vec::new();
        let off1 = zip.len() as u32;
        // LFH 1
        zip.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        zip.extend_from_slice(&20u16.to_le_bytes());
        zip.extend_from_slice(&0x0800u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes()); // stored
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&crc1.to_le_bytes());
        zip.extend_from_slice(&(data1.len() as u32).to_le_bytes());
        zip.extend_from_slice(&(data1.len() as u32).to_le_bytes());
        let name1 = b"stored.txt";
        zip.extend_from_slice(&(name1.len() as u16).to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(name1);
        zip.extend_from_slice(data1);

        let off2 = zip.len() as u32;
        // LFH 2
        zip.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        zip.extend_from_slice(&20u16.to_le_bytes());
        zip.extend_from_slice(&0x0800u16.to_le_bytes());
        zip.extend_from_slice(&8u16.to_le_bytes()); // deflate
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&crc2.to_le_bytes());
        zip.extend_from_slice(&(comp2.len() as u32).to_le_bytes());
        zip.extend_from_slice(&(data2.len() as u32).to_le_bytes());
        let name2 = b"sub/deflated.txt";
        zip.extend_from_slice(&(name2.len() as u16).to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(name2);
        zip.extend_from_slice(&comp2);

        let cd_off = zip.len() as u32;
        // CD 1
        zip.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        zip.extend_from_slice(&20u16.to_le_bytes());
        zip.extend_from_slice(&20u16.to_le_bytes());
        zip.extend_from_slice(&0x0800u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&crc1.to_le_bytes());
        zip.extend_from_slice(&(data1.len() as u32).to_le_bytes());
        zip.extend_from_slice(&(data1.len() as u32).to_le_bytes());
        zip.extend_from_slice(&(name1.len() as u16).to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u32.to_le_bytes());
        zip.extend_from_slice(&off1.to_le_bytes());
        zip.extend_from_slice(name1);

        // CD 2
        zip.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        zip.extend_from_slice(&20u16.to_le_bytes());
        zip.extend_from_slice(&20u16.to_le_bytes());
        zip.extend_from_slice(&0x0800u16.to_le_bytes());
        zip.extend_from_slice(&8u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&crc2.to_le_bytes());
        zip.extend_from_slice(&(comp2.len() as u32).to_le_bytes());
        zip.extend_from_slice(&(data2.len() as u32).to_le_bytes());
        zip.extend_from_slice(&(name2.len() as u16).to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u32.to_le_bytes());
        zip.extend_from_slice(&off2.to_le_bytes());
        zip.extend_from_slice(name2);

        let cd_size = zip.len() as u32 - cd_off;
        // EOCD
        zip.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&2u16.to_le_bytes());
        zip.extend_from_slice(&2u16.to_le_bytes());
        zip.extend_from_slice(&cd_size.to_le_bytes());
        zip.extend_from_slice(&cd_off.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());

        let mut src = SliceSource(&zip);
        let entries = parse_central_directory(&mut src).unwrap();
        assert_eq!(entries.len(), 2);

        let root = list_virtual_dir(&entries, "");
        assert_eq!(root.len(), 2);
        assert!(root.iter().any(|x| x.is_dir && x.name == "sub"));
        assert!(root.iter().any(|x| !x.is_dir && x.name == "stored.txt"));

        let sub = list_virtual_dir(&entries, "sub");
        assert_eq!(sub.len(), 1);
        assert_eq!(sub[0].name, "deflated.txt");

        let mut out1 = Vec::new();
        extract_entry(&mut src, &entries[0], &mut out1).unwrap();
        assert_eq!(&out1, data1);

        let mut out2 = Vec::new();
        extract_entry(&mut src, &entries[1], &mut out2).unwrap();
        assert_eq!(&out2, data2);
    }

    #[test]
    fn test_inflate_fixed_huffman_with_lz77() {
        // Deflate stream (BFINAL=1, BTYPE=01) encoding "Hello Hello Hello!"
        // Verified fixed-Huffman payload for "Hello Hello Hello!":
        // 'H' 'e' 'l' 'l' 'o' ' ' + match(len=6, dist=6) + match(len=6, dist=6) + '!' + EOB
        // Let's verify using standard raw deflate bytes for "AAAAAAAAAA" (10 * 'A'):
        // Fixed Huffman:
        // BFINAL=1 (1), BTYPE=01 (10 -> bits LSB first: 0,1 => 0b011 = 3)
        // 'A' (65) -> 8-bit fixed code: 65 + 48 = 113 = 0b01110001 (MSB first -> reversed LSB: 10001110)
        // length 9 -> code 263 (7-bit: 263-256=7 = 0b0000111, extra=0), dist 1 -> code 0 (5-bit: 00000)
        // EOB 256 -> 7-bit 0000000
        // Bits (LSB first in byte):
        // [1, 1, 0] (3 bits: bfinal=1, btype=01)
        // [0,1,1,1,0,0,0,1] -> 'A' MSB->LSB: wait, MSB-first 01110001: bits fed MSB first: 0,1,1,1,0,0,0,1
        // [0,0,0,0,1,1,1] -> 263 (7 bits)
        // [0,0,0,0,0] -> dist 0 (5 bits)
        // [0,0,0,0,0,0,0] -> EOB 256 (7 bits)
        // Total = 3 + 8 + 7 + 5 + 7 = 30 bits = 4 bytes:
        // Byte 0: 1 | (1<<1) | (0<<2) | (0<<3) | (1<<4) | (1<<5) | (1<<6) | (0<<7) = 0b01110011 = 0x73
        // Byte 1: 0 | (0<<1) | (1<<2) | (0<<3) | (0<<4) | (0<<5) | (0<<6) | (1<<7) = 0b10000100 = 0x84
        // Byte 2: 1 | (1<<1) | (0<<2) | (0<<3) | (0<<4) | (0<<5) | (0<<6) | (0<<7) = 0x03
        // Byte 3: 0x00
        let deflated = [0x73u8, 0x84, 0x03, 0x00];
        let mut src = SliceSource(&deflated);
        let mut br = BufferedZipReader::new(&mut src, 0, deflated.len() as u64);
        let mut out = Vec::new();
        let crc = inflate_stream(&mut br, &mut out).unwrap();
        assert_eq!(&out, b"AAAAAAAAAA");
        assert_eq!(crc, crc32_update(0, b"AAAAAAAAAA"));
    }

    #[test]
    fn test_zip_writer_deflate_and_roundtrip() {
        let rep = "Rcommander pure-Rust ZIP compressor & Deflate LZ77 test!\r\n".repeat(40);
        let mut zw = ZipWriter::new(Vec::new());
        let (t, d) = dos_from_parts(2026, 12, 16, 12, 0);
        zw.add_entry("docs", true, &[], t, d).unwrap();
        zw.add_entry("docs/readme.txt", false, rep.as_bytes(), t, d).unwrap();
        zw.add_entry("tiny.bin", false, b"abc", t, d).unwrap();
        let zip_bytes = zw.finish().unwrap();

        let mut src = SliceSource(&zip_bytes);
        let entries = parse_central_directory(&mut src).unwrap();
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[1].method, 8); // compressed with Deflate
        assert!(entries[1].comp_size < entries[1].uncomp_size);
        assert_eq!(entries[2].method, 0); // tiny data stored

        let mut out_rep = Vec::new();
        extract_entry(&mut src, &entries[1], &mut out_rep).unwrap();
        assert_eq!(out_rep, rep.as_bytes());

        let mut out_tiny = Vec::new();
        extract_entry(&mut src, &entries[2], &mut out_tiny).unwrap();
        assert_eq!(&out_tiny, b"abc");
    }
}
