//! Minimal OpenType (CFF outline) font reader.
//!
//! It reads only what the app needs: `cmap` (Unicode to glyph id), `hmtx`
//! (advance widths), `head`/`hhea`/`OS/2` (metrics) and `CFF ` (glyph
//! outlines as Type 2 charstrings). Every read is bounds-checked: a damaged
//! font gives an error or an empty glyph, never a panic.

use std::ops::Range;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontError(pub &'static str);

type Result<T> = std::result::Result<T, FontError>;

fn err<T>(msg: &'static str) -> Result<T> {
    Err(FontError(msg))
}

fn u8_at(d: &[u8], o: usize) -> Result<u8> {
    d.get(o).copied().ok_or(FontError("read past end"))
}

fn u16_at(d: &[u8], o: usize) -> Result<u16> {
    Ok(((u8_at(d, o)? as u16) << 8) | u8_at(d, o + 1)? as u16)
}

fn i16_at(d: &[u8], o: usize) -> Result<i16> {
    Ok(u16_at(d, o)? as i16)
}

fn u32_at(d: &[u8], o: usize) -> Result<u32> {
    Ok(((u16_at(d, o)? as u32) << 16) | u16_at(d, o + 2)? as u32)
}

/// Receives glyph outlines in font units (y axis up).
pub trait OutlineSink {
    fn move_to(&mut self, x: f32, y: f32);
    fn line_to(&mut self, x: f32, y: f32);
    fn cubic_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32);
    fn close(&mut self);
}

pub struct Font {
    cff: &'static [u8],
    pub units_per_em: f32,
    pub ascender: f32,
    pub descender: f32,
    /// Height of capital letters, in font units (measured from the glyphs).
    pub cap_height: f32,
    cmap: Vec<(u32, u16)>,
    advances: Vec<u16>,
    charstrings: Vec<Range<usize>>,
    gsubrs: Vec<Range<usize>>,
    /// Local subroutines per font dict (one entry for non-CID fonts).
    lsubrs: Vec<Vec<Range<usize>>>,
    /// Font dict index per glyph (empty for non-CID fonts).
    fd_select: Vec<u8>,
}

fn find_table(d: &'static [u8], tag: &[u8; 4]) -> Result<&'static [u8]> {
    let num = u16_at(d, 4)? as usize;
    for i in 0..num {
        let rec = 12 + 16 * i;
        let t = d.get(rec..rec + 4).ok_or(FontError("table directory"))?;
        if t == tag {
            let off = u32_at(d, rec + 8)? as usize;
            let len = u32_at(d, rec + 12)? as usize;
            return d
                .get(off..off.saturating_add(len))
                .ok_or(FontError("table out of range"));
        }
    }
    err("missing table")
}

/// Reads a CFF INDEX at `start`. Returns item ranges and the end offset.
fn parse_index(d: &[u8], start: usize) -> Result<(Vec<Range<usize>>, usize)> {
    let count = u16_at(d, start)? as usize;
    if count == 0 {
        return Ok((Vec::new(), start + 2));
    }
    let off_size = u8_at(d, start + 2)? as usize;
    if !(1..=4).contains(&off_size) {
        return err("bad INDEX offSize");
    }
    let offsets_start = start + 3;
    let data_start = offsets_start + (count + 1) * off_size - 1;
    let read_off = |i: usize| -> Result<usize> {
        let mut v = 0usize;
        for k in 0..off_size {
            v = (v << 8) | u8_at(d, offsets_start + i * off_size + k)? as usize;
        }
        Ok(v)
    };
    let mut items = Vec::with_capacity(count);
    let mut prev = read_off(0)?;
    if prev != 1 {
        return err("bad INDEX first offset");
    }
    for i in 1..=count {
        let cur = read_off(i)?;
        if cur < prev {
            return err("bad INDEX offsets");
        }
        let r = data_start + prev..data_start + cur;
        if r.end > d.len() {
            return err("INDEX item out of range");
        }
        items.push(r);
        prev = cur;
    }
    Ok((items, data_start + prev))
}

/// Reads a CFF DICT into (operator, operands) pairs.
fn parse_dict(d: &[u8], range: Range<usize>) -> Result<Vec<(u16, Vec<f64>)>> {
    let mut out = Vec::new();
    let mut ops: Vec<f64> = Vec::new();
    let mut i = range.start;
    while i < range.end {
        let b0 = u8_at(d, i)?;
        match b0 {
            0..=21 => {
                let op = if b0 == 12 {
                    i += 1;
                    1200 + u8_at(d, i)? as u16
                } else {
                    b0 as u16
                };
                i += 1;
                out.push((op, std::mem::take(&mut ops)));
            }
            28 => {
                ops.push(i16_at(d, i + 1)? as f64);
                i += 3;
            }
            29 => {
                ops.push(u32_at(d, i + 1)? as i32 as f64);
                i += 5;
            }
            30 => {
                i += 1;
                let mut s = String::new();
                'real: loop {
                    let b = u8_at(d, i)?;
                    i += 1;
                    for nib in [b >> 4, b & 0xF] {
                        match nib {
                            0..=9 => s.push((b'0' + nib) as char),
                            0xA => s.push('.'),
                            0xB => s.push('E'),
                            0xC => s.push_str("E-"),
                            0xE => s.push('-'),
                            0xF => break 'real,
                            _ => {}
                        }
                    }
                    if s.len() > 64 {
                        return err("bad real number");
                    }
                }
                ops.push(s.parse::<f64>().unwrap_or(0.0));
            }
            32..=246 => {
                ops.push(b0 as f64 - 139.0);
                i += 1;
            }
            247..=250 => {
                let b1 = u8_at(d, i + 1)? as f64;
                ops.push((b0 as f64 - 247.0) * 256.0 + b1 + 108.0);
                i += 2;
            }
            251..=254 => {
                let b1 = u8_at(d, i + 1)? as f64;
                ops.push(-(b0 as f64 - 251.0) * 256.0 - b1 - 108.0);
                i += 2;
            }
            _ => i += 1,
        }
        if ops.len() > 48 {
            return err("DICT operand overflow");
        }
    }
    Ok(out)
}

fn dict_get(dict: &[(u16, Vec<f64>)], op: u16) -> Option<&[f64]> {
    dict.iter()
        .find(|(o, _)| *o == op)
        .map(|(_, v)| v.as_slice())
}

fn to_offset(v: f64) -> Result<usize> {
    if v.is_finite() && v >= 0.0 && v < (u32::MAX as f64) {
        Ok(v as usize)
    } else {
        err("bad offset")
    }
}

/// Reads the local Subrs INDEX of a Private DICT given as `[size, offset]`.
fn private_subrs(cff: &[u8], private: &[f64]) -> Result<Vec<Range<usize>>> {
    if private.len() < 2 {
        return err("bad Private operator");
    }
    let size = to_offset(private[0])?;
    let off = to_offset(private[1])?;
    let end = off.checked_add(size).ok_or(FontError("bad Private"))?;
    if end > cff.len() {
        return err("Private out of range");
    }
    let pd = parse_dict(cff, off..end)?;
    match dict_get(&pd, 19).and_then(|v| v.first()) {
        Some(&rel) => Ok(parse_index(cff, off + to_offset(rel)?)?.0),
        None => Ok(Vec::new()),
    }
}

impl Font {
    pub fn parse(data: &'static [u8]) -> Result<Font> {
        let tag = data.get(0..4).ok_or(FontError("too short"))?;
        if tag != b"OTTO" {
            return err("not a CFF OpenType font");
        }
        let head = find_table(data, b"head")?;
        let hhea = find_table(data, b"hhea")?;
        let hmtx = find_table(data, b"hmtx")?;
        let cmap = find_table(data, b"cmap")?;
        let cff = find_table(data, b"CFF ")?;

        let units_per_em = u16_at(head, 18)? as f32;
        if units_per_em < 16.0 {
            return err("bad unitsPerEm");
        }
        let ascender = i16_at(hhea, 4)? as f32;
        let descender = i16_at(hhea, 6)? as f32;
        let num_hmetrics = u16_at(hhea, 34)? as usize;

        // --- CFF ---
        let hdr_size = u8_at(cff, 2)? as usize;
        let (_names, after_names) = parse_index(cff, hdr_size)?;
        let (top_dicts, after_top) = parse_index(cff, after_names)?;
        let (_strings, after_strings) = parse_index(cff, after_top)?;
        let (gsubrs, _) = parse_index(cff, after_strings)?;
        let top_range = top_dicts.first().cloned().ok_or(FontError("no Top DICT"))?;
        let top = parse_dict(cff, top_range)?;

        if let Some(cs_type) = dict_get(&top, 1206).and_then(|v| v.first()) {
            if *cs_type != 2.0 {
                return err("unsupported charstring type");
            }
        }
        let cs_off = dict_get(&top, 17)
            .and_then(|v| v.first())
            .ok_or(FontError("no CharStrings"))?;
        let (charstrings, _) = parse_index(cff, to_offset(*cs_off)?)?;
        let num_glyphs = charstrings.len();

        let mut lsubrs = Vec::new();
        let mut fd_select = Vec::new();
        if dict_get(&top, 1230).is_some() {
            // CID-keyed font: one Private DICT per font dict.
            let fda = dict_get(&top, 1236)
                .and_then(|v| v.first())
                .ok_or(FontError("no FDArray"))?;
            let (fds, _) = parse_index(cff, to_offset(*fda)?)?;
            for fd in fds {
                let fdict = parse_dict(cff, fd)?;
                match dict_get(&fdict, 18) {
                    Some(p) => lsubrs.push(private_subrs(cff, p)?),
                    None => lsubrs.push(Vec::new()),
                }
            }
            let fss = dict_get(&top, 1237)
                .and_then(|v| v.first())
                .ok_or(FontError("no FDSelect"))?;
            let fss = to_offset(*fss)?;
            fd_select = vec![0u8; num_glyphs];
            match u8_at(cff, fss)? {
                0 => {
                    for (g, slot) in fd_select.iter_mut().enumerate() {
                        *slot = u8_at(cff, fss + 1 + g)?;
                    }
                }
                3 => {
                    let nr = u16_at(cff, fss + 1)? as usize;
                    for r in 0..nr {
                        let first = u16_at(cff, fss + 3 + r * 3)? as usize;
                        let fd = u8_at(cff, fss + 5 + r * 3)?;
                        let next = u16_at(cff, fss + 6 + r * 3)? as usize;
                        for slot in fd_select.iter_mut().take(next.min(num_glyphs)).skip(first) {
                            *slot = fd;
                        }
                    }
                }
                _ => return err("unsupported FDSelect"),
            }
        } else {
            match dict_get(&top, 18) {
                Some(p) => lsubrs.push(private_subrs(cff, p)?),
                None => lsubrs.push(Vec::new()),
            }
        }

        // --- hmtx ---
        let mut advances = Vec::with_capacity(num_glyphs);
        let mut last = 0u16;
        for g in 0..num_glyphs {
            if g < num_hmetrics {
                last = u16_at(hmtx, g * 4)?;
            }
            advances.push(last);
        }

        // --- cmap (format 4, Unicode BMP) ---
        let cmap_map = parse_cmap(cmap)?;

        let mut font = Font {
            cff,
            units_per_em,
            ascender,
            descender,
            cap_height: units_per_em * 0.7,
            cmap: cmap_map,
            advances,
            charstrings,
            gsubrs,
            lsubrs,
            fd_select,
        };
        // Measure the real cap height from "H"; fall back to OS/2 or 0.7 em.
        let mut measured = None;
        if let Some(g) = font.glyph_index('H') {
            let mut b = BoundsSink::default();
            if font.outline(g, &mut b).is_ok() && b.max_y > b.min_y {
                measured = Some(b.max_y);
            }
        }
        if let Some(h) = measured {
            font.cap_height = h;
        } else if let Ok(os2) = find_table(data, b"OS/2") {
            if u16_at(os2, 0).unwrap_or(0) >= 2 {
                if let Ok(h) = i16_at(os2, 88) {
                    if h > 0 {
                        font.cap_height = h as f32;
                    }
                }
            }
        }
        Ok(font)
    }

    pub fn num_glyphs(&self) -> usize {
        self.charstrings.len()
    }

    /// Glyph id for a character, if the font has it.
    pub fn glyph_index(&self, c: char) -> Option<u16> {
        let cp = c as u32;
        self.cmap
            .binary_search_by_key(&cp, |&(c, _)| c)
            .ok()
            .map(|i| self.cmap[i].1)
            .filter(|&g| g != 0 && (g as usize) < self.charstrings.len())
    }

    /// Glyph id to draw for a character. Missing characters use `.notdef` (0).
    pub fn glyph_or_notdef(&self, c: char) -> u16 {
        self.glyph_index(c).unwrap_or(0)
    }

    pub fn advance(&self, glyph: u16) -> f32 {
        self.advances.get(glyph as usize).copied().unwrap_or(0) as f32
    }

    /// Emits the outline of `glyph` in font units.
    pub fn outline(&self, glyph: u16, sink: &mut dyn OutlineSink) -> Result<()> {
        let range = self
            .charstrings
            .get(glyph as usize)
            .cloned()
            .ok_or(FontError("glyph out of range"))?;
        let fd = self.fd_select.get(glyph as usize).copied().unwrap_or(0) as usize;
        let local: &[Range<usize>] = self.lsubrs.get(fd).map(|v| v.as_slice()).unwrap_or(&[]);
        let mut cs = Charstring {
            font: self,
            local,
            sink,
            stack: [0.0; 48],
            sp: 0,
            x: 0.0,
            y: 0.0,
            nstems: 0,
            in_header: true,
            open: false,
            done: false,
            depth: 0,
        };
        let code = self
            .cff
            .get(range)
            .ok_or(FontError("charstring out of range"))?;
        let r = cs.run(code);
        if cs.open {
            cs.sink.close();
        }
        r
    }
}

fn parse_cmap(cmap: &[u8]) -> Result<Vec<(u32, u16)>> {
    let n = u16_at(cmap, 2)? as usize;
    let mut best: Option<usize> = None;
    for i in 0..n {
        let rec = 4 + 8 * i;
        let pid = u16_at(cmap, rec)?;
        let eid = u16_at(cmap, rec + 2)?;
        let off = u32_at(cmap, rec + 4)? as usize;
        let unicode = (pid == 3 && eid == 1) || pid == 0;
        if unicode && u16_at(cmap, off)? == 4 {
            best = Some(off);
            if pid == 3 {
                break;
            }
        }
    }
    let off = best.ok_or(FontError("no Unicode cmap format 4"))?;
    let seg_x2 = u16_at(cmap, off + 6)? as usize;
    let segs = seg_x2 / 2;
    let ends = off + 14;
    let starts = ends + seg_x2 + 2;
    let deltas = starts + seg_x2;
    let ranges = deltas + seg_x2;
    let mut out = Vec::new();
    for s in 0..segs {
        let end = u16_at(cmap, ends + 2 * s)? as u32;
        let start = u16_at(cmap, starts + 2 * s)? as u32;
        let delta = u16_at(cmap, deltas + 2 * s)?;
        let ro_pos = ranges + 2 * s;
        let ro = u16_at(cmap, ro_pos)? as usize;
        if start > end {
            continue;
        }
        for c in start..=end {
            if c == 0xFFFF {
                continue;
            }
            let g = if ro == 0 {
                (c as u16).wrapping_add(delta)
            } else {
                let addr = ro_pos + ro + 2 * (c - start) as usize;
                let g = u16_at(cmap, addr)?;
                if g == 0 {
                    0
                } else {
                    g.wrapping_add(delta)
                }
            };
            if g != 0 {
                out.push((c, g));
            }
        }
    }
    out.sort_unstable();
    out.dedup_by_key(|e| e.0);
    Ok(out)
}

fn subr_bias(n: usize) -> i32 {
    if n < 1240 {
        107
    } else if n < 33900 {
        1131
    } else {
        32768
    }
}

struct Charstring<'a> {
    font: &'a Font,
    local: &'a [Range<usize>],
    sink: &'a mut dyn OutlineSink,
    stack: [f32; 48],
    sp: usize,
    x: f32,
    y: f32,
    nstems: usize,
    in_header: bool,
    open: bool,
    done: bool,
    depth: usize,
}

impl Charstring<'_> {
    fn push(&mut self, v: f32) -> Result<()> {
        if self.sp >= self.stack.len() {
            return err("charstring stack overflow");
        }
        self.stack[self.sp] = v;
        self.sp += 1;
        Ok(())
    }

    fn need(&self, n: usize) -> Result<()> {
        if self.sp < n {
            err("charstring stack underflow")
        } else {
            Ok(())
        }
    }

    fn move_rel(&mut self, dx: f32, dy: f32) {
        if self.open {
            self.sink.close();
        }
        self.x += dx;
        self.y += dy;
        self.sink.move_to(self.x, self.y);
        self.open = true;
    }

    fn ensure_open(&mut self) {
        if !self.open {
            self.sink.move_to(self.x, self.y);
            self.open = true;
        }
    }

    fn line_rel(&mut self, dx: f32, dy: f32) {
        self.ensure_open();
        self.x += dx;
        self.y += dy;
        self.sink.line_to(self.x, self.y);
    }

    #[allow(clippy::too_many_arguments)]
    fn curve_rel(&mut self, dx1: f32, dy1: f32, dx2: f32, dy2: f32, dx3: f32, dy3: f32) {
        self.ensure_open();
        let x1 = self.x + dx1;
        let y1 = self.y + dy1;
        let x2 = x1 + dx2;
        let y2 = y1 + dy2;
        self.x = x2 + dx3;
        self.y = y2 + dy3;
        self.sink.cubic_to(x1, y1, x2, y2, self.x, self.y);
    }

    fn run(&mut self, code: &[u8]) -> Result<()> {
        if self.depth > 10 {
            return err("subroutine nesting too deep");
        }
        self.depth += 1;
        let mut i = 0usize;
        while i < code.len() && !self.done {
            let b0 = code[i];
            i += 1;
            let s = self.stack;
            let sp = self.sp;
            match b0 {
                // hstem, vstem, hstemhm, vstemhm
                1 | 3 | 18 | 23 => {
                    self.nstems += sp / 2;
                    self.sp = 0;
                }
                // hintmask, cntrmask
                19 | 20 => {
                    if self.in_header {
                        self.nstems += sp / 2;
                    }
                    self.in_header = false;
                    i += self.nstems.div_ceil(8);
                    self.sp = 0;
                }
                21 => {
                    self.in_header = false;
                    self.need(2)?;
                    self.move_rel(s[sp - 2], s[sp - 1]);
                    self.sp = 0;
                }
                22 => {
                    self.in_header = false;
                    self.need(1)?;
                    self.move_rel(s[sp - 1], 0.0);
                    self.sp = 0;
                }
                4 => {
                    self.in_header = false;
                    self.need(1)?;
                    self.move_rel(0.0, s[sp - 1]);
                    self.sp = 0;
                }
                5 => {
                    let mut k = 0;
                    while k + 1 < sp {
                        self.line_rel(s[k], s[k + 1]);
                        k += 2;
                    }
                    self.sp = 0;
                }
                6 | 7 => {
                    self.need(1)?;
                    let mut horizontal = b0 == 6;
                    for &v in &s[..sp] {
                        if horizontal {
                            self.line_rel(v, 0.0);
                        } else {
                            self.line_rel(0.0, v);
                        }
                        horizontal = !horizontal;
                    }
                    self.sp = 0;
                }
                8 => {
                    self.need(6)?;
                    let mut k = 0;
                    while k + 5 < sp {
                        self.curve_rel(s[k], s[k + 1], s[k + 2], s[k + 3], s[k + 4], s[k + 5]);
                        k += 6;
                    }
                    self.sp = 0;
                }
                // rcurveline
                24 => {
                    self.need(8)?;
                    let mut k = 0;
                    while k + 5 < sp - 2 {
                        self.curve_rel(s[k], s[k + 1], s[k + 2], s[k + 3], s[k + 4], s[k + 5]);
                        k += 6;
                    }
                    if k + 1 >= sp {
                        return err("rcurveline");
                    }
                    self.line_rel(s[k], s[k + 1]);
                    self.sp = 0;
                }
                // rlinecurve
                25 => {
                    self.need(8)?;
                    let mut k = 0;
                    while k + 1 < sp - 6 {
                        self.line_rel(s[k], s[k + 1]);
                        k += 2;
                    }
                    if k + 5 >= sp {
                        return err("rlinecurve");
                    }
                    self.curve_rel(s[k], s[k + 1], s[k + 2], s[k + 3], s[k + 4], s[k + 5]);
                    self.sp = 0;
                }
                // vvcurveto
                26 => {
                    self.need(4)?;
                    let mut k = 0;
                    let mut dx1 = 0.0;
                    if sp % 2 == 1 {
                        dx1 = s[0];
                        k = 1;
                    }
                    while k + 3 < sp {
                        self.curve_rel(dx1, s[k], s[k + 1], s[k + 2], 0.0, s[k + 3]);
                        dx1 = 0.0;
                        k += 4;
                    }
                    self.sp = 0;
                }
                // hhcurveto
                27 => {
                    self.need(4)?;
                    let mut k = 0;
                    let mut dy1 = 0.0;
                    if sp % 2 == 1 {
                        dy1 = s[0];
                        k = 1;
                    }
                    while k + 3 < sp {
                        self.curve_rel(s[k], dy1, s[k + 1], s[k + 2], s[k + 3], 0.0);
                        dy1 = 0.0;
                        k += 4;
                    }
                    self.sp = 0;
                }
                // vhcurveto / hvcurveto
                30 | 31 => {
                    self.need(4)?;
                    let mut k = 0;
                    let mut vertical = b0 == 30;
                    while k + 3 < sp {
                        let last = if k + 5 == sp { s[k + 4] } else { 0.0 };
                        if vertical {
                            self.curve_rel(0.0, s[k], s[k + 1], s[k + 2], s[k + 3], last);
                        } else {
                            self.curve_rel(s[k], 0.0, s[k + 1], s[k + 2], last, s[k + 3]);
                        }
                        vertical = !vertical;
                        k += 4;
                    }
                    self.sp = 0;
                }
                // callsubr / callgsubr
                10 | 29 => {
                    self.need(1)?;
                    self.sp -= 1;
                    let subrs: &[Range<usize>] = if b0 == 10 {
                        self.local
                    } else {
                        &self.font.gsubrs
                    };
                    let idx = s[sp - 1] as i32 + subr_bias(subrs.len());
                    if idx < 0 {
                        return err("bad subr index");
                    }
                    let range = subrs
                        .get(idx as usize)
                        .cloned()
                        .ok_or(FontError("subr out of range"))?;
                    let sub = self.font.cff.get(range).ok_or(FontError("subr data"))?;
                    self.run(sub)?;
                }
                // return
                11 => {
                    self.depth -= 1;
                    return Ok(());
                }
                // endchar
                14 => {
                    if self.open {
                        self.sink.close();
                        self.open = false;
                    }
                    self.done = true;
                    self.sp = 0;
                }
                12 => {
                    let b1 = *code.get(i).ok_or(FontError("escape"))?;
                    i += 1;
                    match b1 {
                        // hflex
                        34 => {
                            self.need(7)?;
                            self.curve_rel(s[0], 0.0, s[1], s[2], s[3], 0.0);
                            self.curve_rel(s[4], 0.0, s[5], -s[2], s[6], 0.0);
                        }
                        // flex
                        35 => {
                            self.need(13)?;
                            self.curve_rel(s[0], s[1], s[2], s[3], s[4], s[5]);
                            self.curve_rel(s[6], s[7], s[8], s[9], s[10], s[11]);
                        }
                        // hflex1
                        36 => {
                            self.need(9)?;
                            self.curve_rel(s[0], s[1], s[2], s[3], s[4], 0.0);
                            self.curve_rel(s[5], 0.0, s[6], s[7], s[8], -(s[1] + s[3] + s[7]));
                        }
                        // flex1
                        37 => {
                            self.need(11)?;
                            let dx = s[0] + s[2] + s[4] + s[6] + s[8];
                            let dy = s[1] + s[3] + s[5] + s[7] + s[9];
                            let (mut dx6, mut dy6) = (s[10], s[10]);
                            if dx.abs() > dy.abs() {
                                dy6 = -dy;
                            } else {
                                dx6 = -dx;
                            }
                            self.curve_rel(s[0], s[1], s[2], s[3], s[4], s[5]);
                            self.curve_rel(s[6], s[7], s[8], s[9], dx6, dy6);
                        }
                        _ => {}
                    }
                    self.sp = 0;
                }
                28 => {
                    let hi = *code.get(i).ok_or(FontError("shortint"))? as u16;
                    let lo = *code.get(i + 1).ok_or(FontError("shortint"))? as u16;
                    i += 2;
                    self.push(((hi << 8) | lo) as i16 as f32)?;
                }
                32..=246 => self.push(b0 as f32 - 139.0)?,
                247..=250 => {
                    let b1 = *code.get(i).ok_or(FontError("number"))? as f32;
                    i += 1;
                    self.push((b0 as f32 - 247.0) * 256.0 + b1 + 108.0)?;
                }
                251..=254 => {
                    let b1 = *code.get(i).ok_or(FontError("number"))? as f32;
                    i += 1;
                    self.push(-(b0 as f32 - 251.0) * 256.0 - b1 - 108.0)?;
                }
                255 => {
                    let bytes = code.get(i..i + 4).ok_or(FontError("fixed"))?;
                    i += 4;
                    let v = i32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
                    self.push(v as f32 / 65536.0)?;
                }
                _ => self.sp = 0,
            }
        }
        self.depth = self.depth.saturating_sub(1);
        Ok(())
    }
}

#[derive(Default)]
struct BoundsSink {
    min_x: f32,
    min_y: f32,
    max_x: f32,
    max_y: f32,
    any: bool,
}

impl BoundsSink {
    fn add(&mut self, x: f32, y: f32) {
        if !self.any {
            *self = BoundsSink {
                min_x: x,
                min_y: y,
                max_x: x,
                max_y: y,
                any: true,
            };
        } else {
            self.min_x = self.min_x.min(x);
            self.min_y = self.min_y.min(y);
            self.max_x = self.max_x.max(x);
            self.max_y = self.max_y.max(y);
        }
    }
}

impl OutlineSink for BoundsSink {
    fn move_to(&mut self, x: f32, y: f32) {
        self.add(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.add(x, y);
    }
    fn cubic_to(&mut self, _: f32, _: f32, _: f32, _: f32, x: f32, y: f32) {
        self.add(x, y);
    }
    fn close(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    static DATA: &[u8] = include_bytes!("../assets/OpticianSans-Regular.otf");

    #[derive(Default)]
    struct Count {
        moves: usize,
        segs: usize,
        closes: usize,
        bounds: BoundsSink,
    }
    impl OutlineSink for Count {
        fn move_to(&mut self, x: f32, y: f32) {
            self.moves += 1;
            self.bounds.add(x, y);
        }
        fn line_to(&mut self, x: f32, y: f32) {
            self.segs += 1;
            self.bounds.add(x, y);
        }
        fn cubic_to(&mut self, _: f32, _: f32, _: f32, _: f32, x: f32, y: f32) {
            self.segs += 1;
            self.bounds.add(x, y);
        }
        fn close(&mut self) {
            self.closes += 1;
        }
    }

    #[test]
    fn parses_bundled_font() {
        let f = Font::parse(DATA).expect("font parses");
        assert_eq!(f.units_per_em, 1000.0);
        assert_eq!(f.num_glyphs(), 146);
        assert!((f.cap_height - 500.0).abs() < 1.0, "cap {}", f.cap_height);
        for c in "0123456789/:-ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz".chars() {
            assert!(f.glyph_index(c).is_some(), "missing {c}");
        }
        assert_eq!(f.advance(f.glyph_or_notdef('2')), 550.0);
        assert_eq!(f.advance(f.glyph_or_notdef(' ')), 250.0);
        // Characters the font does not have.
        assert!(f.glyph_index('<').is_none());
        assert_eq!(f.glyph_or_notdef('\u{4E00}'), 0);
    }

    #[test]
    fn every_glyph_outline_is_valid() {
        let f = Font::parse(DATA).unwrap();
        for g in 0..f.num_glyphs() as u16 {
            let mut c = Count::default();
            f.outline(g, &mut c)
                .unwrap_or_else(|e| panic!("glyph {g}: {e:?}"));
            assert_eq!(c.moves, c.closes, "glyph {g} contours not closed");
            if c.bounds.any {
                assert!(
                    c.bounds.min_x > -500.0 && c.bounds.max_x < 2000.0,
                    "glyph {g}"
                );
                assert!(
                    c.bounds.min_y > -500.0 && c.bounds.max_y < 1200.0,
                    "glyph {g}"
                );
            }
        }
        let mut c = Count::default();
        f.outline(f.glyph_or_notdef('O'), &mut c).unwrap();
        assert_eq!(c.moves, 2, "O has an outer and an inner contour");
    }

    #[test]
    fn rejects_garbage() {
        static JUNK: [u8; 64] = [0x4F; 64];
        assert!(Font::parse(&JUNK).is_err());
        static SHORT: [u8; 2] = [0, 1];
        assert!(Font::parse(&SHORT).is_err());
        // Truncated copies of the real font must fail cleanly, never panic.
        for cut in [12usize, 100, 500, 1000, 2000, 4000, 8000, 10000] {
            let v: &'static [u8] = Box::leak(DATA[..cut].to_vec().into_boxed_slice());
            let _ = Font::parse(v);
        }
    }
}
