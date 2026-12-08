//! Palette handling: custom palettes, automatic palettes, palette file formats.
//!
//! Colours are stored as 0xAARRGGBB `u32` values (same layout as the .NET `Color.ToArgb()`).

use std::fs;
use std::path::Path;

pub const PALETTE_BITS: i32 = 16; // maximum bits supported in palette
pub const PALETTE_SIZE: usize = 1 << PALETTE_BITS;
pub const OPAQUE: u32 = 0xFF00_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaletteMode {
    Custom = 0,
    Rgb = 1,
    Random = 2,
    Grey = 3,
    Cubehelix = 4,
}

pub const PALETTE_MODE_STRING: [&str; 5] = ["Custom", "RGB", "Random", "Greyscale", "Cubehelix"];

impl PaletteMode {
    pub fn from_index(i: usize) -> PaletteMode {
        match i {
            0 => PaletteMode::Custom,
            1 => PaletteMode::Rgb,
            2 => PaletteMode::Random,
            3 => PaletteMode::Grey,
            _ => PaletteMode::Cubehelix,
        }
    }
}

pub fn rgb(r: i32, g: i32, b: i32) -> u32 {
    OPAQUE | (((r & 0xFF) as u32) << 16) | (((g & 0xFF) as u32) << 8) | ((b & 0xFF) as u32)
}
pub fn red(c: u32) -> i32 {
    ((c >> 16) & 0xFF) as i32
}
pub fn green(c: u32) -> i32 {
    ((c >> 8) & 0xFF) as i32
}
pub fn blue(c: u32) -> i32 {
    (c & 0xFF) as i32
}

#[derive(Clone)]
pub struct Palette {
    pub mode: PaletteMode,
    pub palette: Vec<u32>,
    pub custom: Vec<u32>,
    pub path: String,
    pub path_type: i32,
    /// Incremented whenever the colours change, so views know to redraw.
    pub generation: u64,
    random_seed: u32,
    // internal range values for automatic palette generation
    rshift: i32,
    gshift: i32,
    bshift: i32,
    rmask: i32,
    gmask: i32,
    bmask: i32,
    greymax: i64,
}

impl Default for Palette {
    fn default() -> Self {
        let mut p = Palette {
            mode: PaletteMode::Rgb,
            palette: vec![OPAQUE; PALETTE_SIZE],
            custom: vec![OPAQUE; PALETTE_SIZE],
            path: String::new(),
            path_type: -1,
            generation: 0,
            random_seed: 0,
            rshift: 0,
            gshift: 0,
            bshift: 0,
            rmask: 1,
            gmask: 1,
            bmask: 1,
            greymax: 1,
        };
        p.init_custom();
        p.random_color_seed();
        p
    }
}

impl Palette {
    pub fn set(&mut self, i: usize, r: i32, g: i32, b: i32) {
        self.palette[i] = rgb(r, g, b);
        self.generation += 1;
    }

    /// Set up range values for the automatic palettes.
    pub fn auto_setup(&mut self, bpp: i32) {
        self.greymax = (1i64 << bpp) - 1;
        let rb = bpp / 3; // assign least bits to blue
        let rr = (bpp - rb) / 2;
        let rg = bpp - (rr + rb); // assign most bits to green
        self.rshift = 0;
        self.gshift = rr;
        self.bshift = rr + rg;
        self.rmask = (1i32 << rr) - 1;
        self.gmask = (1i32 << rg) - 1;
        self.bmask = (1i32 << rb) - 1;
        if self.rmask < 1 {
            self.rmask = 1;
        }
        if self.gmask < 1 {
            self.gmask = 1;
        }
        if self.bmask < 1 {
            self.bmask = 1;
        }
    }

    fn cubehelix(&self, x: i64) -> u32 {
        // Dave Green's cubehelix: https://people.phy.cam.ac.uk/dag9/CUBEHELIX/
        let mut fract = x as f64 / self.greymax as f64;
        const START: f64 = 0.5;
        const ROTATIONS: f64 = -2.0;
        const SATURATION: f64 = 1.8;
        let angle = 2.0 * std::f64::consts::PI * ((START / 3.0) + 1.0 + (ROTATIONS * fract));
        let sin = angle.sin();
        let cos = angle.cos();
        let amp = 255.0 * SATURATION * fract * ((1.0 - fract) / 2.0);
        fract *= 255.0;
        let mut rf = fract + amp * (-0.14861 * cos + 1.78277 * sin);
        let mut gf = fract + amp * (-0.29227 * cos - 0.90649 * sin);
        let mut bf = fract + amp * (1.97294 * cos + 0.00000 * sin);
        rf = if rf >= 0.0 { rf } else { 0.0 };
        gf = if gf >= 0.0 { gf } else { 0.0 };
        bf = if bf >= 0.0 { bf } else { 0.0 };
        let r = if rf < 255.0 { rf as i32 } else { 255 };
        let g = if gf < 255.0 { gf as i32 } else { 255 };
        let b = if bf < 255.0 { bf as i32 } else { 255 };
        rgb(r, g, b)
    }

    /// Reseed the random colour generator.
    pub fn random_color_seed(&mut self) {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x1234_5678);
        // splitmix-style scramble of the clock, only needs to differ between runs
        let mut z = nanos
            .wrapping_add(self.random_seed as u64)
            .wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        self.random_seed = z as u32;
    }

    fn random_color_hash(&self, x: i64) -> u32 {
        // derived from MurmurHash3 (public domain)
        const C1: u32 = 0xCC9E2D51;
        const C2: u32 = 0x1B873593;
        const C3: u32 = 0xE6546B64;
        const C4: u32 = 0x85EBCA6B;
        const C5: u32 = 0xC2B2AE35;
        let mut h = self.random_seed;
        let mut k = x as u32;
        k = k.wrapping_mul(C1);
        k = k.rotate_left(15);
        k = k.wrapping_mul(C2);
        h ^= k;
        h = h.rotate_left(13);
        h = h.wrapping_mul(5).wrapping_add(C3);
        h ^= h >> 16;
        h = h.wrapping_mul(C4);
        h ^= h >> 13;
        h = h.wrapping_mul(C5);
        h ^= h >> 16;
        (h & 0x00FF_FFFF) | OPAQUE
    }

    /// Generated palettes.
    pub fn auto_raw(&self, x: i64) -> u32 {
        match self.mode {
            PaletteMode::Random => self.random_color_hash(x),
            PaletteMode::Grey => {
                let lx = if x >= 0 { x } else { x + (1i64 << 32) };
                let grey = ((lx * 255) / self.greymax) as i32;
                rgb(grey, grey, grey)
            }
            PaletteMode::Cubehelix => self.cubehelix(x),
            _ => {
                let ix = x as i32;
                let r = (((ix >> self.rshift) & self.rmask) * 255) / self.rmask;
                let g = (((ix >> self.gshift) & self.gmask) * 255) / self.gmask;
                let b = (((ix >> self.bshift) & self.bmask) * 255) / self.bmask;
                rgb(r, g, b)
            }
        }
    }

    pub fn get_raw(&self, x: i64, bpp: i32, background: u32) -> u32 {
        if x < 0 {
            return background;
        }
        if bpp <= PALETTE_BITS {
            return self.palette[(x as usize).min(PALETTE_SIZE - 1)];
        }
        self.auto_raw(x)
    }

    pub fn get(&self, x: i64, bpp: i32) -> u32 {
        if bpp <= PALETTE_BITS {
            return self.palette[(x.max(0) as usize).min(PALETTE_SIZE - 1)];
        }
        self.auto_raw(x)
    }

    /// Regenerate automatic palettes.
    pub fn auto_palette(&mut self, bpp: i32) {
        self.auto_setup(bpp);
        if self.mode == PaletteMode::Custom || bpp > PALETTE_BITS {
            return;
        }
        for i in 0..(1usize << bpp) {
            self.palette[i] = self.auto_raw(i as i64);
        }
        self.generation += 1;
    }

    /// Initialise the custom palette to grey stripes.
    pub fn init_custom(&mut self) {
        for i in 0..PALETTE_SIZE {
            let v = if (i & 1) == 1 { 0x84 } else { 0x74 };
            self.custom[i] = rgb(v, v, v);
        }
    }

    pub fn use_custom(&mut self) {
        for i in 0..PALETTE_SIZE {
            self.palette[i] = self.custom[i] | OPAQUE;
        }
        self.mode = PaletteMode::Custom;
        self.generation += 1;
    }

    /// Load a palette.
    /// filetype <=0,>=4: RGB24; 1: image (BMP, GIF, PNG, TIF); 2: VGA RGB18 in the low
    /// 6 bits of each byte; 3: Microsoft RIFF PAL.
    pub fn load(&mut self, path: &Path, filetype: i32) -> Result<(), String> {
        let filetype = if !(0..4).contains(&filetype) {
            0
        } else {
            filetype
        };

        if filetype == 1 {
            let cols = load_image_palette(path)?;
            if cols.is_empty() {
                return Err("Image does not contain a palette.".to_string());
            }
            self.init_custom();
            for (i, c) in cols.iter().enumerate().take(PALETTE_SIZE) {
                self.custom[i] = *c;
            }
            self.path = full_path(path);
            self.path_type = filetype;
            self.use_custom();
            return Ok(());
        }

        let mut read_data = fs::read(path).map_err(|e| e.to_string())?;

        if filetype == 3 {
            // Microsoft RIFF palette format
            let d = &read_data;
            if d.len() < 12 || &d[0..4] != b"RIFF" || &d[8..12] != b"PAL " {
                return Err("Microsoft RIFF PAL has invalid header.".to_string());
            }
            // find data chunk
            let mut chunk_len: i32 = 0;
            let mut riff_pos: i64 = 12;
            while (riff_pos + 8) < d.len() as i64 {
                let rp = riff_pos as usize;
                chunk_len = (d[rp + 4] as i32)
                    | ((d[rp + 5] as i32) << 8)
                    | ((d[rp + 6] as i32) << 16)
                    | ((d[rp + 7] as i32) << 24);
                if chunk_len < 0 {
                    return Err("Microsoft RIFF PAL has invalid chunk size.".to_string());
                }
                if &d[rp..rp + 4] == b"data" {
                    break;
                }
                riff_pos += 8 + chunk_len as i64; // skip to next chunk
            }
            if (riff_pos + 8) >= d.len() as i64 {
                return Err("Microsoft RIFF PAL missing data chunk.".to_string());
            }
            if (riff_pos + 8 + chunk_len as i64) > d.len() as i64 || chunk_len < 4 {
                return Err("Microsoft RIFF PAL data chunk incomplete.".to_string());
            }
            // replace read_data with converted data chunk
            // (8 byte 'data' + size header, 4 bytes ignored: 00 03 00 01)
            let base = (riff_pos + 12) as usize;
            let clen = (chunk_len - 4) as usize;
            let mut conv = vec![0u8; (clen / 4) * 3];
            let mut i = 0usize;
            while (i + 2) < clen {
                let pi = (i / 4) * 3;
                if pi + 2 < conv.len() {
                    conv[pi] = d[base + i];
                    conv[pi + 1] = d[base + i + 1];
                    conv[pi + 2] = d[base + i + 2];
                }
                // 4th byte of each entry is ignored (typically 0)
                i += 4;
            }
            read_data = conv;
        }

        self.init_custom();
        let mut i = 0usize;
        while i < PALETTE_SIZE && (i * 3 + 2) < read_data.len() {
            let mut r = read_data[i * 3] as i32;
            let mut g = read_data[i * 3 + 1] as i32;
            let mut b = read_data[i * 3 + 2] as i32;
            if filetype == 2 {
                // Convert 18-bit VGA palette to 24-bit
                r = r * 255 / 63;
                g = g * 255 / 63;
                b = b * 255 / 63;
                // Clamp, in case the data isn't entirely valid
                r = r.min(255);
                g = g.min(255);
                b = b.min(255);
            }
            self.custom[i] = rgb(r, g, b);
            i += 1;
        }
        self.path = full_path(path);
        self.path_type = filetype;
        self.use_custom();
        Ok(())
    }

    /// Saves as an RGB24 .pal file with (1 << bpp) entries.
    pub fn save(&self, path: &Path, bpp: i32) -> Result<(), String> {
        if bpp > PALETTE_BITS {
            return Err(format!(
                "Custom palettes are limited to {} BPP.",
                PALETTE_BITS
            ));
        }
        let n = 1usize << bpp;
        let mut out = vec![0u8; n * 3];
        for i in 0..n {
            let c = self.get(i as i64, bpp);
            out[i * 3] = red(c) as u8;
            out[i * 3 + 1] = green(c) as u8;
            out[i * 3 + 2] = blue(c) as u8;
        }
        fs::write(path, out).map_err(|e| e.to_string())
    }
}

pub fn full_path(p: &Path) -> String {
    match fs::canonicalize(p) {
        Ok(c) => strip_unc(c.to_string_lossy().to_string()),
        Err(_) => {
            if p.is_absolute() {
                p.to_string_lossy().to_string()
            } else {
                std::env::current_dir()
                    .map(|d| d.join(p).to_string_lossy().to_string())
                    .unwrap_or_else(|_| p.to_string_lossy().to_string())
            }
        }
    }
}

fn strip_unc(s: String) -> String {
    #[cfg(windows)]
    {
        if let Some(r) = s.strip_prefix(r"\\?\") {
            return r.to_string();
        }
    }
    s
}

/// Reads the colour table of an indexed image (PNG, GIF, BMP or TIFF).
fn load_image_palette(path: &Path) -> Result<Vec<u32>, String> {
    let data = fs::read(path).map_err(|e| e.to_string())?;
    if data.len() >= 8 && &data[0..8] == b"\x89PNG\r\n\x1a\n" {
        let dec = png::Decoder::new(std::io::Cursor::new(&data[..]));
        let reader = dec.read_info().map_err(|e| e.to_string())?;
        let info = reader.info();
        return match &info.palette {
            Some(p) => Ok(p
                .chunks_exact(3)
                .map(|c| rgb(c[0] as i32, c[1] as i32, c[2] as i32))
                .collect()),
            None => Ok(Vec::new()),
        };
    }
    if data.len() >= 6 && (&data[0..6] == b"GIF87a" || &data[0..6] == b"GIF89a") {
        let mut opts = gif::DecodeOptions::new();
        opts.set_color_output(gif::ColorOutput::Indexed);
        let mut dec = opts
            .read_info(std::io::Cursor::new(&data[..]))
            .map_err(|e| e.to_string())?;
        if let Some(p) = dec.global_palette() {
            return Ok(p
                .chunks_exact(3)
                .map(|c| rgb(c[0] as i32, c[1] as i32, c[2] as i32))
                .collect());
        }
        if let Some(frame) = dec.read_next_frame().map_err(|e| e.to_string())? {
            if let Some(p) = &frame.palette {
                return Ok(p
                    .chunks_exact(3)
                    .map(|c| rgb(c[0] as i32, c[1] as i32, c[2] as i32))
                    .collect());
            }
        }
        return Ok(Vec::new());
    }
    if data.len() >= 26 && &data[0..2] == b"BM" {
        let dib = u32::from_le_bytes([data[14], data[15], data[16], data[17]]) as usize;
        let (bits, used, entry) = if dib == 12 {
            (
                u16::from_le_bytes([data[24], data[25]]) as u32,
                0u32,
                3usize,
            )
        } else if data.len() >= 54 {
            (
                u16::from_le_bytes([data[28], data[29]]) as u32,
                u32::from_le_bytes([data[46], data[47], data[48], data[49]]),
                4usize,
            )
        } else {
            return Err("Unsupported BMP header.".to_string());
        };
        if bits == 0 || bits > 8 {
            return Ok(Vec::new());
        }
        let count = if used > 0 {
            used as usize
        } else {
            1usize << bits
        };
        let start = 14 + dib;
        let mut out = Vec::new();
        for i in 0..count {
            let o = start + i * entry;
            if o + 2 >= data.len() {
                break;
            }
            // stored as B, G, R(, reserved)
            out.push(rgb(data[o + 2] as i32, data[o + 1] as i32, data[o] as i32));
        }
        return Ok(out);
    }
    if data.len() >= 4 && (&data[0..4] == b"II*\0" || &data[0..4] == b"MM\0*") {
        let mut dec = tiff::decoder::Decoder::new(std::io::Cursor::new(&data[..]))
            .map_err(|e| e.to_string())?;
        let map = dec
            .get_tag_u32_vec(tiff::tags::Tag::ColorMap)
            .map_err(|_| "Image does not contain a palette.".to_string())?;
        let n = map.len() / 3;
        let mut out = Vec::with_capacity(n);
        for i in 0..n {
            out.push(rgb(
                (map[i] >> 8) as i32,
                (map[n + i] >> 8) as i32,
                (map[2 * n + i] >> 8) as i32,
            ));
        }
        return Ok(out);
    }
    Err("Unsupported or unrecognised image format.".to_string())
}
