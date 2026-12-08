//! Application model without any GUI dependency: file data, position, preset library,
//! options (INI / command line), palette and rendering requests.

use std::fs;
use std::path::{Path, PathBuf};

use super::palette::{self, Palette, PaletteMode, PALETTE_BITS, PALETTE_MODE_STRING};
use super::preset::Preset;
use super::render::{self, GridParams};

pub const APPNAME: &str = "Binxelview";
pub const APPDATA_FOLDER: &str = "Binxelview";
pub const ZOOM_MAX: i32 = 32;
pub const PALETTEBOX_DIM: i32 = 128;
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Colour used for "no data" pixels when the user has not chosen a background.
pub const DEFAULT_BG_LIGHT: u32 = 0xFFF0_F0F0; // same as the original (SystemColors.Control)
pub const DEFAULT_BG_DARK: u32 = 0xFF2B_2B2B;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Theme {
    System,
    Light,
    Dark,
}

impl Theme {
    pub fn name(self) -> &'static str {
        match self {
            Theme::System => "system",
            Theme::Light => "light",
            Theme::Dark => "dark",
        }
    }
    pub fn parse(s: &str) -> Option<Theme> {
        match s.to_ascii_lowercase().as_str() {
            "system" | "auto" => Some(Theme::System),
            "light" => Some(Theme::Light),
            "dark" => Some(Theme::Dark),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Options {
    pub zoom: i32,
    pub hidegrid: bool,
    /// `None` follows the theme (light grey / dark grey), `Some` is a user chosen colour.
    pub background: Option<u32>,
    pub decimal_position: bool,
    pub snap_scroll: bool,
    pub horizontal_layout: bool,
    pub split_view: bool,
    pub split_w: Option<i32>,
    pub split_h: Option<i32>,
    pub preset_dir: String,
    pub save_ini: bool,
    pub theme: Theme,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            zoom: 2,
            hidegrid: false,
            background: None,
            decimal_position: false,
            snap_scroll: true,
            horizontal_layout: false,
            split_view: false,
            split_w: None,
            split_h: None,
            preset_dir: String::new(),
            save_ini: true,
            theme: Theme::System,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Hover {
    pub tile: i32,
    pub pos: i64,
    pub value: i64,
}

pub struct RenderedView {
    pub width: usize,
    pub height: usize,
    /// 0xAARRGGBB
    pub pixels: Vec<u32>,
}

pub struct Model {
    pub data: Vec<u8>,
    pub data_path: String,
    pub data_file: String,
    pub data_generation: u64,
    pub pos_byte: i64,
    pub pos_bit: i32,
    pub preset: Preset,
    pub presets: Vec<Preset>,
    pub pal: Palette,
    pub opts: Options,
    pub grid: GridParams,
    pub selected_tile: i32,
    pub selected_pos: i64,
    pub ini_path: String,
    pub ini_exe: PathBuf,
    pub ini_loc: PathBuf,
    pub dir_exe: PathBuf,
    pub palette_error: String,
    pub option_palette_type: i32,
    /// Effective dark mode, kept in sync by the GUI (used for the automatic background).
    pub dark: bool,
    pub twiddle_cache: Option<(i32, i32, i32, Vec<i32>)>,
}

fn path_is_rooted(p: &str) -> bool {
    Path::new(p).is_absolute()
}

fn join_base(base: &str, p: &str) -> PathBuf {
    if path_is_rooted(p) {
        PathBuf::from(p)
    } else {
        Path::new(base).join(p)
    }
}

impl Model {
    pub fn new() -> Model {
        let exe = std::env::current_exe().ok();
        let dir_exe = exe
            .as_ref()
            .and_then(|e| e.parent().map(|p| p.to_path_buf()))
            .unwrap_or_else(|| PathBuf::from("."));
        let dir_loc = dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join(APPDATA_FOLDER);
        let mut m = Model {
            data: Vec::new(),
            data_path: String::new(),
            data_file: String::new(),
            data_generation: 0,
            pos_byte: 0,
            pos_bit: 0,
            preset: Preset::default(),
            presets: Vec::new(),
            pal: Palette::default(),
            opts: Options::default(),
            grid: GridParams::default(),
            selected_tile: -1,
            selected_pos: -1,
            ini_path: String::new(),
            ini_exe: dir_exe.join("Binxelview.ini"),
            ini_loc: dir_loc.join("Binxelview.ini"),
            dir_exe,
            palette_error: String::new(),
            option_palette_type: -1,
            dark: false,
            twiddle_cache: None,
        };
        m.pal.mode = PaletteMode::Rgb;
        m
    }

    /// Startup sequence of the original: defaults, presets, INI discovery, command line.
    /// Returns accumulated error messages (empty if none).
    pub fn startup(&mut self, args: &[String]) -> Vec<String> {
        let mut errors = Vec::new();
        self.default_option();
        self.preset = Preset::default();
        self.reload_presets();

        // INI: current directory, executable directory, appdata local
        self.ini_path.clear();
        let ini_cwd = PathBuf::from("Binxelview.ini");
        if ini_cwd.is_file() {
            self.ini_path = palette::full_path(&ini_cwd);
        } else if self.ini_exe.is_file() {
            self.ini_path = self.ini_exe.to_string_lossy().to_string();
        } else if self.ini_loc.is_file() {
            self.ini_path = self.ini_loc.to_string_lossy().to_string();
        }
        if !self.ini_path.is_empty() {
            let ini = self.ini_path.clone();
            let e = self.load_ini(&ini);
            if !e.is_empty() {
                errors.push(format!("Error opening options file: {}\n{}", ini, e));
            }
        }

        // command line
        let mut arg_err = String::new();
        self.option_palette_type = -1;
        for arg in args {
            if !arg.starts_with('-') {
                // anything that doesn't start with - is the file to open
                if let Err(e) = self.open_file(Path::new(arg)) {
                    errors.push(e);
                }
            } else {
                let mut sarg = &arg[1..];
                if let Some(s) = sarg.strip_prefix('-') {
                    sarg = s;
                }
                let e = self.parse_option(sarg, ".", false);
                if !e.is_empty() {
                    if !arg_err.is_empty() {
                        arg_err.push('\n');
                    }
                    arg_err += &e;
                }
            }
        }
        if !arg_err.is_empty() {
            errors.push(format!("Command line error:\n{}", arg_err));
        }
        self.finish_setup();
        errors
    }

    /// Equivalent of BinxelviewForm_Shown: settle preset strides and palette.
    pub fn finish_setup(&mut self) {
        self.preset.apply_auto_strides();
        self.pal.auto_palette(self.preset.bpp);
    }

    pub fn default_option(&mut self) {
        let save_ini = self.opts.save_ini; // intentionally not changed by defaults
        self.opts = Options::default();
        self.opts.save_ini = save_ini;
        self.pal.mode = PaletteMode::Rgb;
        self.pal.path.clear();
    }

    // ---------------------------------------------------------------- options

    pub fn parse_option(&mut self, optline: &str, base_path: &str, ini_file: bool) -> String {
        let eqpos = match optline.find('=') {
            Some(p) => p,
            None => return format!("No = in option: {}", optline),
        };
        let opt = optline[..eqpos].to_uppercase();
        let val = &optline[eqpos + 1..];
        let valu = val.to_uppercase();

        let int = |name: &str| -> Result<i32, String> {
            val.trim()
                .parse::<i32>()
                .map_err(|_| format!("Could not parse integer for {}: {}", name, val))
        };
        let flag = |name: &str, cap: &str| -> Result<bool, String> {
            let v = int(name)?;
            if v != 0 && v != 1 {
                return Err(format!("{} value must be 0 or 1: {}", cap, val));
            }
            Ok(v != 0)
        };

        match opt.as_str() {
            "INI" if !ini_file => {
                let path = join_base(base_path, val);
                self.ini_path = path.to_string_lossy().to_string();
                let r = self.load_ini(&self.ini_path.clone());
                if !r.is_empty() {
                    return format!("-ini error: {}\n{}", path.display(), r);
                }
                String::new()
            }
            "SAVEINI" => match flag("saveini", "Saveini") {
                Ok(v) => {
                    self.opts.save_ini = v;
                    String::new()
                }
                Err(e) => e,
            },
            "PRESETDIR" => {
                let path = join_base(base_path, val);
                self.opts.preset_dir = path.to_string_lossy().to_string();
                self.reload_presets();
                String::new()
            }
            "PRESETFILE" => {
                let path = join_base(base_path, val);
                match Preset::load_file(&path) {
                    Ok(p) => {
                        self.preset = p;
                        String::new()
                    }
                    Err(e) => format!("Could not load preset file: {}\n{}", path.display(), e),
                }
            }
            "PRESET" => {
                if let Some(p) = self.presets.iter().find(|p| p.name == val) {
                    self.preset = p.clone();
                    return String::new();
                }
                format!("Preset not found in loaded presets: {}", val)
            }
            "PALTYPE" => match int("paltype") {
                Ok(v) => {
                    self.option_palette_type = v;
                    String::new()
                }
                Err(e) => e,
            },
            "PAL" => {
                let path = join_base(base_path, val);
                let mut paltype = 0;
                if valu.ends_with(".BMP")
                    || valu.ends_with(".GIF")
                    || valu.ends_with(".PNG")
                    || valu.ends_with(".TIF")
                {
                    paltype = 1;
                }
                if valu.ends_with(".VGA") {
                    paltype = 2;
                }
                if valu.ends_with(".RIFF") {
                    paltype = 3;
                }
                if self.option_palette_type != -1 {
                    paltype = self.option_palette_type;
                    self.option_palette_type = -1;
                }
                if let Err(e) = self.pal.load(&path, paltype) {
                    self.palette_error = e.clone();
                    return format!("Could not load palette file: {}\n{}", path.display(), e);
                }
                String::new()
            }
            "AUTOPAL" => {
                for i in 1..PALETTE_MODE_STRING.len() {
                    if valu == PALETTE_MODE_STRING[i].to_uppercase() {
                        self.pal.mode = PaletteMode::from_index(i);
                        return String::new();
                    }
                }
                format!("Unknown autopal value: {}", val)
            }
            "BACKGROUND" => match u32::from_str_radix(val.trim(), 16) {
                Ok(v) => {
                    self.opts.background = Some((v & 0x00FF_FFFF) | 0xFF00_0000);
                    String::new()
                }
                Err(_) => format!("Could not parse hex color for background: {}", val),
            },
            "ZOOM" => match int("zoom") {
                Ok(v) if v >= 1 => {
                    self.opts.zoom = v;
                    String::new()
                }
                Ok(_) => format!("Zoom must be 1 or greater: {}", val),
                Err(e) => e,
            },
            "GRID" => match flag("grid", "Grid") {
                Ok(v) => {
                    self.opts.hidegrid = !v;
                    String::new()
                }
                Err(e) => e,
            },
            "HEXPOS" => match flag("hexpos", "Hexpos") {
                Ok(v) => {
                    self.opts.decimal_position = !v;
                    String::new()
                }
                Err(e) => e,
            },
            "SNAPSCROLL" => match flag("snapscroll", "Snapscroll") {
                Ok(v) => {
                    self.opts.snap_scroll = v;
                    String::new()
                }
                Err(e) => e,
            },
            "SPLITVIEW" => match flag("splitview", "Splitview") {
                Ok(v) => {
                    self.opts.split_view = v;
                    String::new()
                }
                Err(e) => e,
            },
            "SPLITVIEWW" => match int("splitvieww") {
                Ok(v) if v > 0 => {
                    self.opts.split_w = Some(v);
                    String::new()
                }
                Ok(_) => format!("Splitvieww value must be positive: {}", val),
                Err(e) => e,
            },
            "SPLITVIEWH" => match int("splitviewh") {
                Ok(v) if v > 0 => {
                    self.opts.split_h = Some(v);
                    String::new()
                }
                Ok(_) => format!("Splitviewh value must be positive: {}", val),
                Err(e) => e,
            },
            "HORIZONTAL" => match flag("horizontal", "Horizontal") {
                Ok(v) => {
                    self.opts.horizontal_layout = v;
                    String::new()
                }
                Err(e) => e,
            },
            "THEME" => match Theme::parse(val.trim()) {
                Some(t) => {
                    self.opts.theme = t;
                    String::new()
                }
                None => format!("Unknown theme value (system, light or dark): {}", val),
            },
            _ => format!("Invalid option: {}", optline),
        }
    }

    pub fn load_ini(&mut self, path: &str) -> String {
        let ini_base = Path::new(path)
            .parent()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default();
        self.option_palette_type = -1;
        let mut ini_err = String::new();
        let text = match fs::read(path) {
            Ok(b) => String::from_utf8_lossy(&b).to_string(),
            Err(e) => return e.to_string(),
        };
        for l in text.lines() {
            let l = l.trim_start_matches('\u{feff}').trim();
            if l.is_empty() || l.starts_with('#') {
                continue;
            }
            let e = self.parse_option(l, &ini_base, true);
            if !e.is_empty() {
                if !ini_err.is_empty() {
                    ini_err.push('\n');
                }
                ini_err += &e;
            }
        }
        ini_err
    }

    pub fn save_ini(&self, path: &Path) -> String {
        let fullpath = path.canonicalize().unwrap_or_else(|_| {
            if path.is_absolute() {
                path.to_path_buf()
            } else {
                std::env::current_dir()
                    .map(|d| d.join(path))
                    .unwrap_or_else(|_| path.to_path_buf())
            }
        });
        let fulldir = fullpath
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_default();
        let rel = |p: &str| -> String {
            let pb = PathBuf::from(p);
            if pb == fulldir {
                return String::new();
            }
            match pb.strip_prefix(&fulldir) {
                Ok(r) => r.to_string_lossy().to_string(),
                Err(_) => p.to_string(),
            }
        };
        let mut s = String::new();
        s += "# Binxelview options file\n";
        s += &format!("# {}\n", timestamp());
        s += &format!("saveini={}\n", if self.opts.save_ini { 1 } else { 0 });
        if !self.opts.preset_dir.is_empty() {
            let p = palette::full_path(Path::new(&self.opts.preset_dir));
            s += &format!("presetdir={}\n", rel(&p));
        }
        if self.presets.iter().any(|p| p.name == self.preset.name) {
            s += &format!("preset={}\n", self.preset.name);
        }
        if self.pal.mode == PaletteMode::Custom && !self.pal.path.is_empty() {
            s += &format!("paltype={}\n", self.pal.path_type);
            s += &format!("pal={}\n", rel(&self.pal.path));
        } else if self.pal.mode != PaletteMode::Custom {
            s += &format!("autopal={}\n", PALETTE_MODE_STRING[self.pal.mode as usize]);
        }
        if let Some(bg) = self.opts.background {
            s += &format!("background={:06X}\n", bg & 0x00FF_FFFF);
        }
        s += &format!("zoom={}\n", self.opts.zoom);
        s += &format!("grid={}\n", if self.opts.hidegrid { 0 } else { 1 });
        s += &format!(
            "hexpos={}\n",
            if self.opts.decimal_position { 0 } else { 1 }
        );
        s += &format!("snapscroll={}\n", if self.opts.snap_scroll { 1 } else { 0 });
        s += &format!("splitview={}\n", if self.opts.split_view { 1 } else { 0 });
        if self.opts.split_view {
            if let (Some(w), Some(h)) = (self.opts.split_w, self.opts.split_h) {
                s += &format!("splitvieww={}\nsplitviewh={}\n", w, h);
            }
        }
        s += &format!(
            "horizontal={}\n",
            if self.opts.horizontal_layout { 1 } else { 0 }
        );
        s += &format!("theme={}\n", self.opts.theme.name());
        s += "# end\n";
        match fs::write(path, s) {
            Ok(_) => String::new(),
            Err(e) => e.to_string(),
        }
    }

    pub fn save_current_ini(&self) -> String {
        if !self.ini_path.is_empty() {
            // if a default ini was found, or loaded with -ini, save back to it
            let e = self.save_ini(Path::new(&self.ini_path));
            if e.is_empty() {
                return String::new();
            }
            return format!("Save options error: {}\n{}", self.ini_path, e);
        }
        // first try to save in the executable directory
        let e1 = self.save_ini(&self.ini_exe);
        if e1.is_empty() {
            return String::new();
        }
        // if that fails try to save in appdata local (create the directory, ignore errors)
        if let Some(d) = self.ini_loc.parent() {
            let _ = fs::create_dir_all(d);
        }
        let e2 = self.save_ini(&self.ini_loc);
        if e2.is_empty() {
            return String::new();
        }
        format!(
            "Save options attempt 1: {}\n{}\n\nSave options attempt 2: {}\n{}",
            self.ini_exe.display(),
            e1,
            self.ini_loc.display(),
            e2
        )
    }

    // ---------------------------------------------------------------- presets

    fn preset_dirs(&self) -> Vec<PathBuf> {
        if !self.opts.preset_dir.is_empty() {
            return vec![PathBuf::from(&self.opts.preset_dir)];
        }
        // default: next to the executable, then the usual install locations
        let e = &self.dir_exe;
        vec![
            e.clone(),
            e.join("presets"),
            e.join("../share/binxelview/presets"),
            e.join("../Resources/presets"),
            e.join("../Resources"),
            PathBuf::from("/usr/share/binxelview/presets"),
        ]
    }

    pub fn reload_presets(&mut self) {
        self.presets.clear();
        for dir in self.preset_dirs() {
            let mut files: Vec<PathBuf> = match fs::read_dir(&dir) {
                Ok(rd) => rd
                    .filter_map(|e| e.ok())
                    .map(|e| e.path())
                    .filter(|p| {
                        p.is_file()
                            && p.extension()
                                .map(|x| x.to_string_lossy().eq_ignore_ascii_case("bxp"))
                                .unwrap_or(false)
                    })
                    .collect(),
                Err(_) => continue,
            };
            files.sort();
            for f in files {
                if let Ok(p) = Preset::load_file(&f) {
                    if !self.presets.iter().any(|e| e.name == p.name) {
                        self.presets.push(p);
                    }
                }
            }
            if !self.presets.is_empty() {
                break;
            }
        }
        self.presets.sort_by(|a, b| {
            a.name
                .to_lowercase()
                .cmp(&b.name.to_lowercase())
                .then_with(|| b.name.cmp(&a.name))
        });
    }

    /// Call after any change to `preset`.
    pub fn preset_changed(&mut self, palette_dirty: bool) {
        self.preset.apply_auto_strides();
        if palette_dirty {
            self.pal.auto_palette(self.preset.bpp);
        }
    }

    pub fn select_preset(&mut self, index: usize) {
        if let Some(p) = self.presets.get(index) {
            self.preset = p.clone();
            self.preset_changed(true);
        }
    }

    // ------------------------------------------------------------------ files

    pub fn open_file(&mut self, path: &Path) -> Result<(), String> {
        let read = fs::read(path)
            .map_err(|e| format!("Unable to open file:\n{}\n\n{}", path.display(), e))?;
        self.data = read;
        self.data_generation += 1;
        if self.pos_byte >= self.data.len() as i64 {
            self.pos_byte = 0;
        }
        self.pos_bit = 0;
        self.data_path = path.to_string_lossy().to_string();
        self.data_file = path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        Ok(())
    }

    pub fn reload_file(&mut self) -> Result<(), String> {
        if self.data_path.is_empty() {
            return Ok(());
        }
        let p = PathBuf::from(self.data_path.clone());
        self.open_file(&p)
    }

    pub fn window_title(&self) -> String {
        if self.data_file.is_empty() {
            APPNAME.to_string()
        } else {
            format!("{} ({})", APPNAME, self.data_file)
        }
    }

    // --------------------------------------------------------------- position

    pub fn background_raw(&self) -> u32 {
        self.opts.background.unwrap_or(if self.dark {
            DEFAULT_BG_DARK
        } else {
            DEFAULT_BG_LIGHT
        })
    }

    pub fn normalize_pos(&mut self) {
        let nb = self.pos_bit / 8;
        self.pos_byte += nb as i64;
        self.pos_bit -= nb * 8;
    }

    /// Returns (byte, bit) of the "Next" button increment.
    pub fn next_increment(&self) -> (i32, i32) {
        let mul = if self.preset.height == 1 { 16 } else { 1 };
        let mut nb = self.preset.next_stride_byte.wrapping_mul(mul);
        let mut nbit = self.preset.next_stride_bit.wrapping_mul(mul);
        let n = nbit / 8;
        nb = nb.wrapping_add(n);
        nbit -= n * 8;
        (nb, nbit)
    }

    /// (large change, small change) of the vertical scrollbar.
    pub fn scroll_changes(&self) -> (i64, i64) {
        let (nb, _) = self.next_increment();
        let large = (nb as i64).abs();
        let small = if self.opts.snap_scroll { large } else { 1 };
        (large, small)
    }

    pub fn advance(&mut self, inc_byte: i32, inc_bit: i32, retreat: bool) {
        if retreat {
            self.pos_byte -= inc_byte as i64;
            self.pos_bit -= inc_bit;
        } else {
            self.pos_byte += inc_byte as i64;
            self.pos_bit += inc_bit;
        }
        self.normalize_pos();
    }

    /// Scrollbar moved to `new_value` (bytes). Mirrors `pixelScroll_Scroll`.
    pub fn scroll_to(&mut self, new_value: i64) {
        if self.opts.snap_scroll {
            let mut next_stride = self.preset.next_stride() as i64;
            if next_stride < 0 {
                next_stride = -next_stride;
            }
            if next_stride == 0 {
                next_stride = 8;
            }
            let old_pos = self.pos_byte * 8 + self.pos_bit as i64;
            let snap_off = old_pos % next_stride;
            let target_pos = new_value * 8;
            let snap_new = target_pos / next_stride;
            let new_pos = snap_new * next_stride + snap_off;
            self.pos_byte = new_pos / 8;
            self.pos_bit = (new_pos % 8) as i32;
        } else {
            self.pos_byte = new_value;
        }
    }

    pub fn zero_pos(&mut self) {
        self.pos_byte = 0;
        self.pos_bit = 0;
    }

    pub fn set_zoom(&mut self, z: i32) {
        self.opts.zoom = z.clamp(1, ZOOM_MAX.max(self.opts.zoom.min(1_000_000)));
        if self.opts.zoom < 1 {
            self.opts.zoom = 1;
        }
    }

    // -------------------------------------------------------------- rendering

    fn grid_layout(&self, w: i32, h: i32) -> (i32, i32, i32, i32, i32, i32, i32, i32) {
        let zoom = self.opts.zoom.max(1);
        let sx = (w + zoom - 1) / zoom;
        let sy = (h + zoom - 1) / zoom;
        let padx = if self.preset.width == 1 || self.opts.hidegrid {
            0
        } else {
            1
        };
        let pady = if self.preset.height == 1 || self.opts.hidegrid {
            0
        } else {
            1
        };
        let twp = padx + self.preset.width;
        let thp = pady + self.preset.height;
        let mut gx = (sx + twp - 1) / twp; // round up horizontally (data may extend past right side)
        let mut gy = sy / thp; // round down vertically (confine grid to vertical space)
        if self.opts.horizontal_layout {
            gx = sx / twp;
            gy = (sy + thp - 1) / thp;
        }
        if gx < 1 {
            gx = 1;
        }
        if gy < 1 {
            gy = 1;
        }
        (gx, gy, padx, pady, twp, thp, sx, sy)
    }

    /// Renders the view for a `w` x `h` pixel area.
    pub fn render_view(&mut self, w: i32, h: i32) -> RenderedView {
        if w < 1 || h < 1 {
            return RenderedView {
                width: 0,
                height: 0,
                pixels: Vec::new(),
            };
        }
        let (gx, gy, padx, pady, twp, thp, sx, sy) = self.grid_layout(w, h);
        self.grid = GridParams {
            gx,
            gy,
            padx,
            pady,
            twp,
            thp,
        };
        let pos = self.pos_byte * 8 + self.pos_bit as i64;
        let grid = render::render_grid(
            &self.data,
            &self.preset,
            self.opts.horizontal_layout,
            pos,
            gx,
            gy,
            padx,
            pady,
            sx,
            sy,
        );
        let colors = render::grid_colors(&grid, &self.pal, self.preset.bpp, self.background_raw());
        let pixels = render::zoom_colors(
            &colors,
            grid.width,
            w as usize,
            h as usize,
            self.opts.zoom.max(1) as usize,
        );
        RenderedView {
            width: w as usize,
            height: h as usize,
            pixels,
        }
    }

    /// Hit-test at view pixel (ex, ey). Mirrors `pixelBox_MouseMove`.
    pub fn hover(&mut self, ex: i32, ey: i32) -> Option<Hover> {
        self.selected_tile = -1;
        self.selected_pos = -1;
        let g = self.grid;
        let zoom = self.opts.zoom.max(1);
        let x = ex / zoom;
        let y = ey / zoom;
        let tw = self.preset.width;
        let th = self.preset.height;
        if g.twp < 1 || g.thp < 1 {
            return None;
        }
        let tx = x / g.twp;
        let ty = y / g.thp;
        let mut tile = tx * g.gy + ty;
        if self.opts.horizontal_layout {
            tile = ty * g.gx + tx;
        }
        if tx >= g.gx || ty >= g.gy || tile < 0 {
            return None;
        }
        let mut ox = (x - tx * g.twp) - g.padx;
        let mut oy = (y - ty * g.thp) - g.pady;
        if ox < 0 || ox >= tw || oy < 0 || oy >= th {
            return None;
        }
        let row_stride = self.preset.row_stride();
        let pixel_stride = self.preset.pixel_stride();
        if self.preset.twiddle != 0 {
            let order = self.preset.twiddle;
            let stale = match &self.twiddle_cache {
                Some((o, w, h, _)) => *o != order || *w != tw || *h != th,
                None => true,
            };
            if stale {
                self.twiddle_cache = Some((order, tw, th, render::twiddle_table(order, tw, th)));
            }
            let twoxy = self.twiddle_cache.as_ref().unwrap().3[(ox + oy * tw) as usize];
            oy = twoxy / tw;
            ox = twoxy % th; // (sic) the original uses the height here
        }
        let mut pos: i64 = self.pos_byte * 8
            + self.pos_bit as i64
            + self.preset.next_stride().wrapping_mul(tile) as i64
            + row_stride.wrapping_mul(oy) as i64
            + pixel_stride.wrapping_mul(ox) as i64;
        if self.preset.tile_size_x != 0 {
            let s = self
                .preset
                .tile_stride_byte_x
                .wrapping_mul(8)
                .wrapping_add(self.preset.tile_stride_bit_x)
                .wrapping_sub(self.preset.tile_size_x.wrapping_mul(pixel_stride));
            pos += ((ox / self.preset.tile_size_x).wrapping_mul(s)) as i64;
        }
        if self.preset.tile_size_y != 0 {
            let s = self
                .preset
                .tile_stride_byte_y
                .wrapping_mul(8)
                .wrapping_add(self.preset.tile_stride_bit_y)
                .wrapping_sub(self.preset.tile_size_y.wrapping_mul(row_stride));
            pos += ((oy / self.preset.tile_size_y).wrapping_mul(s)) as i64;
        }
        let value = render::read_pixel(&self.data, &self.preset, pos);
        if value < 0 {
            return None;
        }
        self.selected_tile = tile;
        self.selected_pos = pos;
        Some(Hover { tile, pos, value })
    }

    pub fn pixel_info_text(h: &Hover) -> String {
        format!(
            "{}+{} = {}\n{:08X}+{} = {:X}",
            (h.pos >> 3) as i32,
            h.pos & 7,
            h.value,
            (h.pos >> 3) as i32,
            h.pos & 7,
            h.value
        )
    }

    // ---------------------------------------------------------------- palette

    /// Palette box (128x128) index at a point, `x`/`y` clamped to the box.
    pub fn palette_index_at(&self, x: i32, y: i32) -> i64 {
        let x = x.clamp(0, PALETTEBOX_DIM - 1) as i64;
        let y = y.clamp(0, PALETTEBOX_DIM - 1) as i64;
        let bx = self.preset.bpp / 2;
        let by = self.preset.bpp - bx;
        let px = (x * (1i64 << bx)) / PALETTEBOX_DIM as i64;
        let py = (y * (1i64 << by)) / PALETTEBOX_DIM as i64;
        px + py * (1i64 << bx)
    }

    pub fn palette_box_pixels(&self) -> Vec<u32> {
        let mut out = Vec::with_capacity((PALETTEBOX_DIM * PALETTEBOX_DIM) as usize);
        for y in 0..PALETTEBOX_DIM {
            for x in 0..PALETTEBOX_DIM {
                let idx = self.palette_index_at(x, y);
                out.push(self.pal.get(idx, self.preset.bpp));
            }
        }
        out
    }

    pub fn palette_info_text(&self, index: i64) -> String {
        let c = self.pal.get(index, self.preset.bpp);
        let (r, g, b) = (palette::red(c), palette::green(c), palette::blue(c));
        let ch = ((r << 16) | (g << 8) | b) as u32;
        format!(
            "{} = {},{},{}\n{:02X} = {:06X}",
            index as u32, r, g, b, index as u32, ch
        )
    }

    pub fn edit_palette_color(&mut self, index: i64, r: i32, g: i32, b: i32) {
        if self.preset.bpp > PALETTE_BITS || index < 0 {
            return;
        }
        if self.pal.mode != PaletteMode::Custom {
            // copy current palette to custom so that it can be edited
            self.pal.path.clear();
            self.pal.init_custom();
            for i in 0..(1usize << self.preset.bpp) {
                self.pal.custom[i] = self.pal.get(i as i64, self.preset.bpp);
            }
            self.pal.use_custom();
        }
        self.pal.custom[index as usize] = palette::rgb(r, g, b);
        self.pal.set(index as usize, r, g, b);
    }

    pub fn set_palette_mode(&mut self, mode: PaletteMode) {
        self.pal.mode = mode;
        if mode == PaletteMode::Custom {
            self.pal.use_custom();
        }
        self.pal.auto_palette(self.preset.bpp);
        self.pal.generation += 1;
    }

    pub fn reseed_auto_palette(&mut self) {
        if self.pal.mode == PaletteMode::Random {
            self.pal.random_color_seed();
        }
        self.pal.auto_palette(self.preset.bpp);
        self.pal.generation += 1;
    }

    pub fn pixels_to_palette(&mut self) {
        let mut read_pos = self.selected_pos;
        if read_pos < 0 {
            return;
        }
        self.pal.init_custom();
        for i in 0..palette::PALETTE_SIZE {
            let p = render::read_pixel(&self.data, &self.preset, read_pos);
            if p < 0 {
                break;
            }
            self.pal.custom[i] = self.pal.get(p, self.preset.bpp);
            read_pos += self.preset.pixel_stride_bit as i64;
            read_pos += self.preset.pixel_stride_byte as i64 * 8;
        }
        self.pal.use_custom();
    }

    // ---------------------------------------------------------------- exports

    pub fn default_export_name(&self, pos: i64) -> String {
        format!("{}.{:08X}.{}.png", self.data_file, pos >> 3, pos & 7)
    }

    fn write_png(&self, path: &Path, grid: &render::PixelGrid) -> Result<(), String> {
        let file = fs::File::create(path).map_err(|e| e.to_string())?;
        let w = std::io::BufWriter::new(file);
        let bpp = self.preset.bpp;
        let bg = self.background_raw();
        let mut enc = png::Encoder::new(w, grid.width as u32, grid.height as u32);
        enc.set_depth(png::BitDepth::Eight);
        if bpp <= 8 {
            let (idx, rgb) = render::grid_to_indexed(grid, &self.pal, bpp, bg);
            enc.set_color(png::ColorType::Indexed);
            enc.set_palette(rgb);
            let mut wr = enc.write_header().map_err(|e| e.to_string())?;
            wr.write_image_data(&idx).map_err(|e| e.to_string())?;
        } else {
            let colors = render::grid_colors(grid, &self.pal, bpp, bg);
            let mut buf = Vec::with_capacity(colors.len() * 4);
            for c in colors {
                buf.extend_from_slice(&[(c >> 16) as u8, (c >> 8) as u8, c as u8, (c >> 24) as u8]);
            }
            enc.set_color(png::ColorType::Rgba);
            let mut wr = enc.write_header().map_err(|e| e.to_string())?;
            wr.write_image_data(&buf).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// "Save All Visible": everything currently shown, at 1:1 scale.
    pub fn export_all_visible(&self, path: &Path) -> Result<(), String> {
        let pos = self.pos_byte * 8 + self.pos_bit as i64;
        let g = self.grid;
        let w = g.gx * g.twp + g.padx;
        let h = g.gy * g.thp + g.pady;
        let grid = render::render_grid(
            &self.data,
            &self.preset,
            self.opts.horizontal_layout,
            pos,
            g.gx,
            g.gy,
            g.padx,
            g.pady,
            w,
            h,
        );
        self.write_png(path, &grid)
    }

    /// Start position (bits) of the selected image.
    pub fn selected_image_pos(&self) -> i64 {
        self.pos_byte * 8
            + self.pos_bit as i64
            + self.selected_tile as i64 * self.preset.next_stride() as i64
    }

    pub fn export_selected_image(&self, path: &Path) -> Result<(), String> {
        let pos = self.selected_image_pos();
        let grid = render::render_grid(
            &self.data,
            &self.preset,
            self.opts.horizontal_layout,
            pos,
            1,
            1,
            0,
            0,
            self.preset.width,
            self.preset.height,
        );
        self.write_png(path, &grid)
    }

    /// Export Binary Chunk. Mirrors the checks of the original dialog.
    pub fn export_chunk(&self, path: &Path, start: i64, length: i64) -> Result<(), String> {
        let mut start = start;
        let mut length = length;
        if start < 0 {
            start = 0;
        }
        if start + length > self.data.len() as i64 {
            length = self.data.len() as i64 - start;
        }
        if start > 0x7FFF_FFFF || length > 0x7FFF_FFFF {
            return Err(
                "Start address and length must be less than 2,147,483,648. (2^31)".to_string(),
            );
        }
        let bytes: &[u8] = if length > 0 {
            &self.data[start as usize..(start + length) as usize]
        } else {
            &[]
        };
        fs::write(path, bytes).map_err(|e| e.to_string())
    }
}

fn timestamp() -> String {
    // yyyy-MM-dd HH:mm:ss (UTC; no time zone database needed)
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    // civil-from-days (Howard Hinnant)
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        y,
        m,
        d,
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

// keep PaletteMode imports used in all cfgs
#[allow(dead_code)]
fn _unused(_: PaletteMode) {}
