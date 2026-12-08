//! Preset (.bxp) data model, loading and saving.
//!
//! The file format is byte-for-byte the same as the original Binxelview
//! (PRESET_VERSION 3, versions 1 and 2 are still readable).

use std::fs;
use std::path::Path;

pub const MAX_BPP: usize = 32;
pub const PRESET_VERSION: i32 = 3;

#[derive(Clone, Debug, PartialEq)]
pub struct Preset {
    pub name: String,
    pub little_endian: bool,
    pub chunky: bool,
    pub bpp: i32,
    pub width: i32,
    pub height: i32,
    pub pixel_stride_byte: i32,
    pub pixel_stride_bit: i32,
    pub pixel_stride_auto: bool,
    pub row_stride_byte: i32,
    pub row_stride_bit: i32,
    pub row_stride_auto: bool,
    pub next_stride_byte: i32,
    pub next_stride_bit: i32,
    pub next_stride_auto: bool,
    pub twiddle: i32,
    pub tile_size_x: i32,
    pub tile_stride_byte_x: i32,
    pub tile_stride_bit_x: i32,
    pub tile_size_y: i32,
    pub tile_stride_byte_y: i32,
    pub tile_stride_bit_y: i32,
    pub bit_stride_byte: [i32; MAX_BPP],
    pub bit_stride_bit: [i32; MAX_BPP],
}

impl Default for Preset {
    fn default() -> Self {
        let mut bsb = [0; MAX_BPP];
        let mut bsbit = [0; MAX_BPP];
        for i in 0..MAX_BPP {
            bsb[i] = (i / 8) as i32;
            bsbit[i] = (i % 8) as i32;
        }
        Preset {
            name: String::new(),
            little_endian: true,
            chunky: true,
            bpp: 8,
            width: 8,
            height: 1,
            pixel_stride_byte: 1,
            pixel_stride_bit: 0,
            pixel_stride_auto: true,
            row_stride_byte: 8,
            row_stride_bit: 0,
            row_stride_auto: true,
            next_stride_byte: 8,
            next_stride_bit: 0,
            next_stride_auto: true,
            twiddle: 0,
            tile_size_x: 0,
            tile_stride_byte_x: 0,
            tile_stride_bit_x: 0,
            tile_size_y: 0,
            tile_stride_byte_y: 0,
            tile_stride_bit_y: 0,
            bit_stride_byte: bsb,
            bit_stride_bit: bsbit,
        }
    }
}

fn b(v: bool) -> i32 {
    if v {
        1
    } else {
        0
    }
}

fn ints<const N: usize>(line: Option<&str>) -> Result<[i32; N], String> {
    let line = line.ok_or_else(|| "unexpected end of file".to_string())?;
    let parts: Vec<&str> = line.split(' ').collect();
    if parts.len() < N {
        return Err(format!("expected {} values: \"{}\"", N, line));
    }
    let mut out = [0i32; N];
    for i in 0..N {
        out[i] = parts[i]
            .trim()
            .parse::<i32>()
            .map_err(|e| format!("invalid integer \"{}\": {}", parts[i], e))?;
    }
    Ok(out)
}

impl Preset {
    /// Serialises to the .bxp text format.
    pub fn to_text(&self) -> String {
        let mut s = String::new();
        s += &format!("{}\n", PRESET_VERSION);
        s += &format!(
            "{} {} {}\n",
            b(self.little_endian),
            b(self.chunky),
            self.twiddle
        );
        s += &format!("{} {} {}\n", self.bpp, self.width, self.height);
        s += &format!(
            "{} {} {}\n",
            self.pixel_stride_byte, self.row_stride_byte, self.next_stride_byte
        );
        s += &format!(
            "{} {} {}\n",
            self.pixel_stride_bit, self.row_stride_bit, self.next_stride_bit
        );
        s += &format!(
            "{} {} {}\n",
            b(self.pixel_stride_auto),
            b(self.row_stride_auto),
            b(self.next_stride_auto)
        );
        s += &format!(
            "{} {} {}\n",
            self.tile_size_x, self.tile_stride_byte_x, self.tile_stride_bit_x
        );
        s += &format!(
            "{} {} {}\n",
            self.tile_size_y, self.tile_stride_byte_y, self.tile_stride_bit_y
        );
        if !self.chunky {
            for i in 0..(self.bpp.max(0) as usize).min(MAX_BPP) {
                s += &format!("{} {}\n", self.bit_stride_byte[i], self.bit_stride_bit[i]);
            }
        }
        s
    }

    pub fn save_file(&self, path: &Path) -> Result<(), String> {
        fs::write(path, self.to_text()).map_err(|e| e.to_string())
    }

    /// Parses the .bxp text format. `name` is the preset name (file stem).
    pub fn from_text(name: &str, text: &str) -> Result<Preset, String> {
        Self::parse_clean(name, text)
    }

    fn parse_clean(name: &str, text: &str) -> Result<Preset, String> {
        let mut p = Preset::default();
        p.name = name.to_string();
        let mut it = text.lines().map(|l| l.trim_end_matches('\r'));
        let mut count = 0usize;
        macro_rules! line {
            () => {{
                count += 1;
                it.next()
            }};
        }
        let wrap = |count: usize, e: String| format!("Line {}: {}", count, e);

        let l = line!();
        let version: i32 = l
            .ok_or_else(|| wrap(count, "unexpected end of file".into()))?
            .trim()
            .parse()
            .map_err(|e| wrap(count, format!("invalid version: {}", e)))?;
        if version > PRESET_VERSION {
            return Err(format!(
                "Unknown preset version: {} > {}",
                version, PRESET_VERSION
            ));
        }

        // endian chunky [twiddle]
        let l = line!().ok_or_else(|| wrap(count, "unexpected end of file".into()))?;
        let ls: Vec<&str> = l.split(' ').collect();
        let pi = |s: &str, count: usize| -> Result<i32, String> {
            s.trim()
                .parse::<i32>()
                .map_err(|e| wrap(count, format!("invalid integer \"{}\": {}", s, e)))
        };
        if ls.len() < 2 {
            return Err(wrap(count, "expected at least 2 values".into()));
        }
        p.little_endian = pi(ls[0], count)? != 0;
        p.chunky = pi(ls[1], count)? != 0;
        if version >= 3 {
            if ls.len() < 3 {
                return Err(wrap(count, "expected 3 values".into()));
            }
            p.twiddle = pi(ls[2], count)?;
        } else {
            p.twiddle = 0;
        }
        if p.twiddle < 0 || p.twiddle > 2 {
            p.twiddle = 0;
        }

        let triple =
            |count: &mut usize, it: &mut dyn Iterator<Item = &str>| -> Result<[i32; 3], String> {
                *count += 1;
                let l = it
                    .next()
                    .ok_or_else(|| wrap(*count, "unexpected end of file".into()))?;
                ints::<3>(Some(l)).map_err(|e| wrap(*count, e))
            };

        let t = triple(&mut count, &mut it)?;
        p.bpp = t[0];
        p.width = t[1];
        p.height = t[2];
        // The original clamps negatives; BPP 0 would be unusable (division by zero in
        // greyscale palette), so 0 is also raised to 1.
        if p.bpp < 1 {
            p.bpp = 1;
        }
        if p.width < 1 {
            p.width = 1;
        }
        if p.height < 1 {
            p.height = 1;
        }

        let t = triple(&mut count, &mut it)?;
        p.pixel_stride_byte = t[0];
        p.row_stride_byte = t[1];
        p.next_stride_byte = t[2];
        let t = triple(&mut count, &mut it)?;
        p.pixel_stride_bit = t[0];
        p.row_stride_bit = t[1];
        p.next_stride_bit = t[2];
        let t = triple(&mut count, &mut it)?;
        p.pixel_stride_auto = t[0] != 0;
        p.row_stride_auto = t[1] != 0;
        p.next_stride_auto = t[2] != 0;
        let t = triple(&mut count, &mut it)?;
        p.tile_size_x = t[0];
        p.tile_stride_byte_x = t[1];
        p.tile_stride_bit_x = t[2];
        let t = triple(&mut count, &mut it)?;
        p.tile_size_y = t[0];
        p.tile_stride_byte_y = t[1];
        p.tile_stride_bit_y = t[2];

        if !p.chunky {
            if p.bpp as usize > MAX_BPP {
                return Err(wrap(
                    count + 1,
                    format!("BPP {} exceeds maximum {}", p.bpp, MAX_BPP),
                ));
            }
            for i in 0..p.bpp as usize {
                count += 1;
                let l = it
                    .next()
                    .ok_or_else(|| wrap(count, "unexpected end of file".into()))?;
                let v = ints::<2>(Some(l)).map_err(|e| wrap(count, e))?;
                p.bit_stride_byte[i] = v[0];
                p.bit_stride_bit[i] = v[1];
            }
        }

        if version == 1 {
            // version 1 used tile stride as an additional "shift" on top of the
            // pixel/row strides: convert the shift to an absolute stride.
            let mut tile_stride_x = p
                .tile_stride_bit_x
                .wrapping_add(p.tile_stride_byte_x.wrapping_mul(8));
            let mut tile_stride_y = p
                .tile_stride_bit_y
                .wrapping_add(p.tile_stride_byte_y.wrapping_mul(8));
            let stride_x = p
                .pixel_stride_bit
                .wrapping_add(p.pixel_stride_byte.wrapping_mul(8));
            let stride_y = p
                .row_stride_bit
                .wrapping_add(p.row_stride_byte.wrapping_mul(8));
            if tile_stride_x == 0 {
                p.tile_size_x = 0;
            } else {
                tile_stride_x = tile_stride_x.wrapping_add(stride_x.wrapping_mul(p.tile_size_x));
                p.tile_stride_byte_x = tile_stride_x >> 3;
                p.tile_stride_bit_x = tile_stride_x & 7;
            }
            if tile_stride_y == 0 {
                p.tile_size_y = 0;
            } else {
                tile_stride_y = tile_stride_y.wrapping_add(stride_y.wrapping_mul(p.tile_size_y));
                p.tile_stride_byte_y = tile_stride_y >> 3;
                p.tile_stride_bit_y = tile_stride_y & 7;
            }
        }
        Ok(p)
    }

    pub fn load_file(path: &Path) -> Result<Preset, String> {
        let name = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let bytes = fs::read(path).map_err(|e| e.to_string())?;
        // tolerate a UTF-8 BOM
        let text = String::from_utf8_lossy(&bytes);
        let text = text.trim_start_matches('\u{feff}');
        Preset::parse_clean(&name, text)
    }

    /// Applies the "auto" stride rules (same as `redrawPreset` in the original).
    pub fn apply_auto_strides(&mut self) {
        if self.pixel_stride_auto {
            self.pixel_stride_byte = self.bpp >> 3;
            self.pixel_stride_bit = self.bpp & 7;
        }
        if self.row_stride_auto {
            let bits =
                (self.pixel_stride_bit + self.pixel_stride_byte * 8).wrapping_mul(self.width);
            self.row_stride_byte = bits >> 3;
            self.row_stride_bit = bits & 7;
        }
        if self.next_stride_auto {
            let bits = (self.row_stride_bit + self.row_stride_byte * 8).wrapping_mul(self.height);
            self.next_stride_byte = bits >> 3;
            self.next_stride_bit = bits & 7;
        }
    }

    pub fn pixel_stride(&self) -> i32 {
        self.pixel_stride_bit
            .wrapping_add(self.pixel_stride_byte.wrapping_mul(8))
    }
    pub fn row_stride(&self) -> i32 {
        self.row_stride_bit
            .wrapping_add(self.row_stride_byte.wrapping_mul(8))
    }
    pub fn next_stride(&self) -> i32 {
        self.next_stride_bit
            .wrapping_add(self.next_stride_byte.wrapping_mul(8))
    }
}
