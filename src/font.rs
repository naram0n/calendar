//! Reader for the bundled font, stored as a ready-made outline table
//! (`assets/font.bin`, converted once from Optician Sans).
//!
//! Layout, little-endian: units per em (u16), cap height (u16), glyph count
//! n (u16), cmap count m (u16); m × (char u16, glyph u16), sorted; n × (advance
//! u16, offset u32), then the end offset (u32); then the outline commands.
//! A command is a tag byte (0 move, 1 line, 2 cubic, 3 close) and 2, 2, 6 or
//! 0 i16 coordinates in font units, y up. Reads are bounds-checked: bad data
//! gives an error, never a panic.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontError(pub &'static str);

type Result<T> = std::result::Result<T, FontError>;

/// Receives glyph outlines in font units (y axis up).
pub trait OutlineSink {
    fn move_to(&mut self, x: f32, y: f32);
    fn line_to(&mut self, x: f32, y: f32);
    fn cubic_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32);
    fn close(&mut self);
}

pub struct Font {
    data: &'static [u8],
    pub units_per_em: f32,
    /// Height of capital letters, in font units.
    pub cap_height: f32,
    glyphs: usize,
    cmap_at: usize,
    cmap_len: usize,
    table_at: usize,
    outlines_at: usize,
}

fn u16_at(d: &[u8], o: usize) -> Result<u16> {
    match d.get(o..o + 2) {
        Some(b) => Ok(u16::from_le_bytes([b[0], b[1]])),
        None => Err(FontError("read past end")),
    }
}

fn u32_at(d: &[u8], o: usize) -> Result<u32> {
    Ok(u16_at(d, o)? as u32 | (u16_at(d, o + 2)? as u32) << 16)
}

impl Font {
    pub fn parse(data: &'static [u8]) -> Result<Font> {
        let glyphs = u16_at(data, 4)? as usize;
        let cmap_len = u16_at(data, 6)? as usize;
        let table_at = 8 + cmap_len * 4;
        let outlines_at = table_at + glyphs * 6 + 4;
        let f = Font {
            data,
            units_per_em: u16_at(data, 0)? as f32,
            cap_height: u16_at(data, 2)? as f32,
            glyphs,
            cmap_at: 8,
            cmap_len,
            table_at,
            outlines_at,
        };
        let end = u32_at(data, outlines_at - 4)? as usize;
        if glyphs == 0 || f.units_per_em <= 0.0 || outlines_at + end != data.len() {
            return Err(FontError("bad font table"));
        }
        Ok(f)
    }

    pub fn num_glyphs(&self) -> usize {
        self.glyphs
    }

    /// Glyph id for a character, if the font has it.
    pub fn glyph_index(&self, c: char) -> Option<u16> {
        let cp = u16::try_from(c as u32).ok()?;
        let (mut lo, mut hi) = (0, self.cmap_len);
        while lo < hi {
            let mid = (lo + hi) / 2;
            let at = self.cmap_at + mid * 4;
            let k = u16_at(self.data, at).ok()?;
            if k == cp {
                let g = u16_at(self.data, at + 2).ok()?;
                return (g != 0 && (g as usize) < self.glyphs).then_some(g);
            }
            if k < cp {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        None
    }

    /// Glyph id to draw for a character. Missing characters use `.notdef` (0).
    pub fn glyph_or_notdef(&self, c: char) -> u16 {
        self.glyph_index(c).unwrap_or(0)
    }

    pub fn advance(&self, glyph: u16) -> f32 {
        if glyph as usize >= self.glyphs {
            return 0.0;
        }
        u16_at(self.data, self.table_at + glyph as usize * 6).unwrap_or(0) as f32
    }

    /// Emits the outline of `glyph` in font units.
    pub fn outline(&self, glyph: u16, sink: &mut dyn OutlineSink) -> Result<()> {
        let g = glyph as usize;
        if g >= self.glyphs {
            return Err(FontError("no such glyph"));
        }
        // Offset k sits after advance k; the end offset follows the table.
        let offset = |k: usize| {
            let at = if k < self.glyphs {
                self.table_at + k * 6 + 2
            } else {
                self.outlines_at - 4
            };
            u32_at(self.data, at).map(|o| self.outlines_at + o as usize)
        };
        let (start, end) = (offset(g)?, offset(g + 1)?);
        let d = self.data.get(start..end).ok_or(FontError("bad outline"))?;
        let mut i = 0;
        let mut v = [0.0f32; 6];
        while i < d.len() {
            let tag = d[i];
            let n = match tag {
                0 | 1 => 2,
                2 => 6,
                3 => 0,
                _ => return Err(FontError("bad outline command")),
            };
            for (k, slot) in v.iter_mut().take(n).enumerate() {
                *slot = u16_at(d, i + 1 + k * 2)? as i16 as f32;
            }
            match tag {
                0 => sink.move_to(v[0], v[1]),
                1 => sink.line_to(v[0], v[1]),
                2 => sink.cubic_to(v[0], v[1], v[2], v[3], v[4], v[5]),
                _ => sink.close(),
            }
            i += 1 + n * 2;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Count {
        moves: usize,
        closes: usize,
        min: (f32, f32),
        max: (f32, f32),
    }
    impl Count {
        fn add(&mut self, x: f32, y: f32) {
            self.min = (self.min.0.min(x), self.min.1.min(y));
            self.max = (self.max.0.max(x), self.max.1.max(y));
        }
    }
    impl OutlineSink for Count {
        fn move_to(&mut self, x: f32, y: f32) {
            self.moves += 1;
            self.add(x, y);
        }
        fn line_to(&mut self, x: f32, y: f32) {
            self.add(x, y);
        }
        fn cubic_to(&mut self, _: f32, _: f32, _: f32, _: f32, x: f32, y: f32) {
            self.add(x, y);
        }
        fn close(&mut self) {
            self.closes += 1;
        }
    }

    #[test]
    fn parses_bundled_font() {
        let f = Font::parse(crate::FONT_DATA).expect("font parses");
        assert_eq!(f.units_per_em, 1000.0);
        assert_eq!(f.num_glyphs(), 146);
        assert_eq!(f.cap_height, 500.0);
        for c in "0123456789/:-ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz".chars() {
            assert!(f.glyph_index(c).is_some(), "missing {c}");
        }
        assert_eq!(f.advance(f.glyph_or_notdef('2')), 550.0);
        assert_eq!(f.advance(f.glyph_or_notdef(' ')), 250.0);
        // Characters the font does not have.
        assert!(f.glyph_index('<').is_none());
        assert_eq!(f.glyph_or_notdef('\u{4E00}'), 0);
        assert_eq!(f.glyph_or_notdef('\u{1F600}'), 0);
    }

    #[test]
    fn every_glyph_outline_is_valid() {
        let f = Font::parse(crate::FONT_DATA).unwrap();
        for g in 0..f.num_glyphs() as u16 {
            let mut c = Count::default();
            f.outline(g, &mut c)
                .unwrap_or_else(|e| panic!("glyph {g}: {e:?}"));
            assert_eq!(c.moves, c.closes, "glyph {g} contours not closed");
            assert!(c.min.0 > -500.0 && c.max.0 < 2000.0, "glyph {g}");
            assert!(c.min.1 > -500.0 && c.max.1 < 1200.0, "glyph {g}");
        }
        let mut c = Count::default();
        f.outline(f.glyph_or_notdef('O'), &mut c).unwrap();
        assert_eq!(c.moves, 2, "O has an outer and an inner contour");
        assert!(f.outline(999, &mut c).is_err());
    }

    #[test]
    fn rejects_garbage() {
        static JUNK: [u8; 64] = [0x4F; 64];
        assert!(Font::parse(&JUNK).is_err());
        static SHORT: [u8; 2] = [0, 1];
        assert!(Font::parse(&SHORT).is_err());
        // Truncated copies of the real font fail cleanly, never panic.
        let data = crate::FONT_DATA;
        for cut in [7usize, 100, 500, 1000, 4000, 10000, data.len() - 1] {
            let v: &'static [u8] = Box::leak(data[..cut].to_vec().into_boxed_slice());
            assert!(Font::parse(v).is_err(), "cut {cut}");
        }
    }
}
