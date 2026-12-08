//! egui front-end.

use std::path::{Path, PathBuf};

use binxelview::core::model::{
    Hover, Model, RenderedView, Theme, APPNAME, PALETTEBOX_DIM, VERSION, ZOOM_MAX,
};
use binxelview::core::palette::{self, PaletteMode, PALETTE_BITS, PALETTE_MODE_STRING};
use binxelview::core::preset::{Preset, MAX_BPP};
use eframe::egui::{self, Color32, RichText, Sense, TextureHandle, TextureOptions, Vec2};

#[derive(PartialEq, Clone)]
struct RenderKey {
    w: i32,
    h: i32,
    zoom: i32,
    hidegrid: bool,
    horizontal: bool,
    pos_byte: i64,
    pos_bit: i32,
    preset: Preset,
    pal_generation: u64,
    bg: u32,
    data_generation: u64,
}

enum ColorTarget {
    Palette(i64),
    Background,
}

struct ColorEdit {
    target: ColorTarget,
    color: Color32,
}

struct ChunkExport {
    start: i64,
    length: i64,
}

pub struct BinxelviewApp {
    m: Model,
    messages: Vec<String>,
    show_about: bool,
    chunk: Option<ChunkExport>,
    color_edit: Option<ColorEdit>,
    view_tex: Option<TextureHandle>,
    view_key: Option<RenderKey>,
    pal_tex: Option<TextureHandle>,
    pal_key: Option<(u64, i32)>,
    pixel_info: String,
    pal_info: String,
    pal_format: i32, // -1 auto by extension, 0 RGB24, 1 image, 2 VGA, 3 RIFF
    last_theme: Option<(Theme, bool)>,
    last_title: String,
}

impl BinxelviewApp {
    pub fn new(cc: &eframe::CreationContext<'_>, args: Vec<String>) -> Self {
        let mut m = Model::new();
        let errors = m.startup(&args);
        setup_style(&cc.egui_ctx);
        BinxelviewApp {
            m,
            messages: errors,
            show_about: false,
            chunk: None,
            color_edit: None,
            view_tex: None,
            view_key: None,
            pal_tex: None,
            pal_key: None,
            pixel_info: "(Pixel Info)".to_string(),
            pal_info: "(Palette Info)".to_string(),
            pal_format: -1,
            last_theme: None,
            last_title: String::new(),
        }
    }

    // ------------------------------------------------------------------ theme

    fn apply_theme(&mut self, ctx: &egui::Context) {
        let pref = match self.m.opts.theme {
            Theme::System => egui::ThemePreference::System,
            Theme::Light => egui::ThemePreference::Light,
            Theme::Dark => egui::ThemePreference::Dark,
        };
        ctx.set_theme(pref);
        let dark = ctx.global_style().visuals.dark_mode;
        if self.last_theme != Some((self.m.opts.theme, dark)) {
            self.last_theme = Some((self.m.opts.theme, dark));
            self.m.dark = dark;
            setup_visuals(ctx, dark);
        }
        self.m.dark = dark;
    }

    // ---------------------------------------------------------------- actions

    fn error(&mut self, msg: String) {
        self.messages.push(msg);
    }

    fn open_dialog(&mut self) {
        if let Some(p) = rfd::FileDialog::new()
            .set_title("Load Binary File")
            .pick_file()
        {
            if let Err(e) = self.m.open_file(&p) {
                self.error(e);
            }
        }
    }

    fn reload_file(&mut self) {
        if let Err(e) = self.m.reload_file() {
            self.error(e);
        }
    }

    fn save_all_visible(&mut self) {
        let pos = self.m.pos_byte * 8 + self.m.pos_bit as i64;
        let name = self.m.default_export_name(pos);
        if let Some(p) = rfd::FileDialog::new()
            .set_title("Save All Visible")
            .add_filter("PNG Image (*.png)", &["png"])
            .set_file_name(name)
            .save_file()
        {
            if let Err(e) = self.m.export_all_visible(&p) {
                self.error(format!("Unable to save image:\n{}\n\n{}", p.display(), e));
            }
        }
    }

    fn save_selected_image(&mut self) {
        if self.m.preset.width == 1 || self.m.preset.height == 1 {
            // if height is 1, we need to save everything seen anyway
            self.save_all_visible();
            return;
        }
        if self.m.selected_tile < 0 {
            self.error("No image selected?".to_string());
            return;
        }
        let name = self.m.default_export_name(self.m.selected_image_pos());
        if let Some(p) = rfd::FileDialog::new()
            .set_title("Save Image")
            .add_filter("PNG Image (*.png)", &["png"])
            .set_file_name(name)
            .save_file()
        {
            if let Err(e) = self.m.export_selected_image(&p) {
                self.error(format!("Unable to save image:\n{}\n\n{}", p.display(), e));
            }
        }
    }

    fn load_preset_dialog(&mut self) {
        if let Some(p) = rfd::FileDialog::new()
            .set_title("Load Preset")
            .add_filter("Binxelview Preset (*.bxp)", &["bxp"])
            .pick_file()
        {
            match Preset::load_file(&p) {
                Ok(pr) => {
                    self.m.preset = pr;
                    self.m.preset_changed(true);
                }
                Err(e) => self.error(format!("Unable to load preset:\n{}\n\n{}", p.display(), e)),
            }
        }
    }

    fn save_preset_dialog(&mut self) {
        let name = if self.m.preset.name.is_empty() {
            "preset".to_string()
        } else {
            self.m.preset.name.clone()
        };
        if let Some(p) = rfd::FileDialog::new()
            .set_title("Save Preset")
            .add_filter("Binxelview Preset (*.bxp)", &["bxp"])
            .set_file_name(format!("{}.bxp", name))
            .save_file()
        {
            match self.m.preset.save_file(&p) {
                Ok(_) => {
                    // update name for saved options
                    self.m.preset.name = p
                        .file_stem()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_default();
                    self.m.reload_presets();
                }
                Err(e) => self.error(format!("Unable to save preset:\n{}\n\n{}", p.display(), e)),
            }
        }
    }

    fn load_palette_dialog(&mut self) {
        if self.m.preset.bpp > PALETTE_BITS {
            return;
        }
        let mut d = rfd::FileDialog::new().set_title("Load Palette");
        match self.pal_format {
            1 => d = d.add_filter("Image", &["bmp", "gif", "png", "tif"]),
            2 => d = d.add_filter("VGA Palette", &["vga"]),
            3 => d = d.add_filter("Microsoft RIFF", &["riff", "pal"]),
            _ => {}
        }
        if let Some(p) = d.pick_file() {
            let ext = p
                .extension()
                .map(|e| e.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            let ty = if self.pal_format >= 0 {
                self.pal_format
            } else {
                match ext.as_str() {
                    "bmp" | "gif" | "png" | "tif" => 1,
                    "vga" => 2,
                    "riff" => 3,
                    _ => 0,
                }
            };
            if let Err(e) = self.m.pal.load(&p, ty) {
                self.error(format!("Unable to load palette:\n{}\n\n{}", p.display(), e));
            }
        }
    }

    fn save_palette_dialog(&mut self) {
        if self.m.preset.bpp > PALETTE_BITS {
            return;
        }
        if let Some(p) = rfd::FileDialog::new()
            .set_title("Save Palette")
            .add_filter("RGB Palette (*.pal)", &["pal"])
            .set_file_name("palette.pal")
            .save_file()
        {
            if let Err(e) = self.m.pal.save(&p, self.m.preset.bpp) {
                self.error(format!("Unable to save palette:\n{}\n\n{}", p.display(), e));
            }
        }
    }

    fn load_options_dialog(&mut self) {
        if let Some(p) = rfd::FileDialog::new()
            .set_title("Load Options")
            .add_filter("Binxelview Options (*.ini)", &["ini"])
            .pick_file()
        {
            let path = p.to_string_lossy().to_string();
            let e = self.m.load_ini(&path);
            if !e.is_empty() {
                self.error(format!("Options load errors:\n{}\n\n{}", path, e));
            }
            self.m.reload_presets();
            self.m.finish_setup();
        }
    }

    fn save_options_dialog(&mut self) {
        if let Some(p) = rfd::FileDialog::new()
            .set_title("Save Options")
            .add_filter("Binxelview Options (*.ini)", &["ini"])
            .set_file_name("Binxelview.ini")
            .save_file()
        {
            let e = self.m.save_ini(&p);
            if !e.is_empty() {
                self.error(format!("Unable to save options:\n{}\n\n{}", p.display(), e));
            }
        }
    }

    fn set_preset_dir_dialog(&mut self) {
        if let Some(p) = rfd::FileDialog::new()
            .set_title("Select Preset Folder")
            .pick_folder()
        {
            self.m.opts.preset_dir = p.to_string_lossy().to_string();
            self.m.reload_presets();
        }
    }

    fn handle_hotkeys(&mut self, ctx: &egui::Context) {
        use egui::Key;
        let (cmd_o, cmd_r, cmd_w) = ctx.input(|i| {
            (
                i.modifiers.command && i.key_pressed(Key::O),
                i.modifiers.command && i.key_pressed(Key::R),
                i.modifiers.command && i.key_pressed(Key::W),
            )
        });
        if cmd_o {
            self.open_dialog();
        }
        if cmd_r {
            self.reload_file();
        }
        if cmd_w {
            self.m.opts.split_view = !self.m.opts.split_view;
        }
        // Alt+0 / Alt+B,I,X,R,N (Shift = retreat)
        let (alt, shift) =
            ctx.input(|i| (i.modifiers.alt && !i.modifiers.command, i.modifiers.shift));
        if alt {
            let pressed = |k: Key| ctx.input(|i| i.key_pressed(k));
            if pressed(Key::Num0) {
                self.m.zero_pos();
            }
            if pressed(Key::B) {
                self.m.advance(1, 0, shift);
            }
            if pressed(Key::I) {
                self.m.advance(0, 1, shift);
            }
            if pressed(Key::X) {
                let (b, bit) = (
                    self.m.preset.pixel_stride_byte,
                    self.m.preset.pixel_stride_bit,
                );
                self.m.advance(b, bit, shift);
            }
            if pressed(Key::R) {
                let (b, bit) = (self.m.preset.row_stride_byte, self.m.preset.row_stride_bit);
                self.m.advance(b, bit, shift);
            }
            if pressed(Key::N) {
                let (b, bit) = self.m.next_increment();
                self.m.advance(b, bit, shift);
            }
        }
    }

    // ------------------------------------------------------------------- menu

    fn menu_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("File", |ui| {
                if ui
                    .add(egui::Button::new("Open...").shortcut_text("Ctrl+O"))
                    .clicked()
                {
                    ui.close();
                    self.open_dialog();
                }
                if ui
                    .add(egui::Button::new("Reload").shortcut_text("Ctrl+R"))
                    .clicked()
                {
                    ui.close();
                    self.reload_file();
                }
                if ui.button("Save All Visible...").clicked() {
                    ui.close();
                    self.save_all_visible();
                }
                if ui.button("Export Binary Chunk...").clicked() {
                    ui.close();
                    self.chunk = Some(ChunkExport {
                        start: self.m.pos_byte,
                        length: 0,
                    });
                }
                ui.separator();
                if ui.button("Exit").clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
            ui.menu_button("Preset", |ui| {
                if ui.button("Reload").clicked() {
                    self.m.reload_presets();
                }
                if ui.button("Set Directory...").clicked() {
                    ui.close();
                    self.set_preset_dir_dialog();
                }
                ui.separator();
                let mut chosen = None;
                egui::ScrollArea::vertical()
                    .max_height(420.0)
                    .show(ui, |ui| {
                        for (i, p) in self.m.presets.iter().enumerate() {
                            let sel = p.name == self.m.preset.name;
                            if ui.selectable_label(sel, &p.name).clicked() {
                                chosen = Some(i);
                            }
                        }
                    });
                if let Some(i) = chosen {
                    self.m.select_preset(i);
                    ui.close();
                }
            });
            ui.menu_button("Advanced", |ui| {
                let tz = self.m.preset.twiddle == 1;
                if ui.selectable_label(tz, "Twiddle Z").clicked() {
                    self.m.preset.twiddle = if tz { 0 } else { 1 };
                }
                let tn = self.m.preset.twiddle == 2;
                if ui.selectable_label(tn, "Twiddle N").clicked() {
                    self.m.preset.twiddle = if tn { 0 } else { 2 };
                }
            });
            ui.menu_button("Options", |ui| {
                let o = &mut self.m.opts;
                if ui.radio(o.decimal_position, "Decimal Position").clicked() {
                    o.decimal_position = true;
                }
                if ui
                    .radio(!o.decimal_position, "Hexadecimal Position")
                    .clicked()
                {
                    o.decimal_position = false;
                }
                ui.separator();
                if ui.radio(!o.horizontal_layout, "Vertical layout").clicked() {
                    o.horizontal_layout = false;
                }
                if ui.radio(o.horizontal_layout, "Horizontal layout").clicked() {
                    o.horizontal_layout = true;
                }
                ui.separator();
                let mut grid = !o.hidegrid;
                if ui.checkbox(&mut grid, "Grid Padding").clicked() {
                    o.hidegrid = !grid;
                }
                ui.checkbox(&mut o.snap_scroll, "Snap scroll to next stride");
                ui.checkbox(&mut o.split_view, "Pixel Window  (Ctrl+W)");
                ui.separator();
                ui.menu_button("Theme", |ui| {
                    for (t, label) in [
                        (Theme::System, "System"),
                        (Theme::Light, "Light"),
                        (Theme::Dark, "Dark"),
                    ] {
                        if ui.radio(o.theme == t, label).clicked() {
                            o.theme = t;
                        }
                    }
                });
                if ui.button("Background Colour...").clicked() {
                    ui.close();
                    let c = self.m.background_raw();
                    self.color_edit = Some(ColorEdit {
                        target: ColorTarget::Background,
                        color: Color32::from_rgb(
                            palette::red(c) as u8,
                            palette::green(c) as u8,
                            palette::blue(c) as u8,
                        ),
                    });
                }
                ui.separator();
                if ui.button("Load Options File...").clicked() {
                    ui.close();
                    self.load_options_dialog();
                }
                if ui.button("Save Options File...").clicked() {
                    ui.close();
                    self.save_options_dialog();
                }
                if ui.button("Save Current Options").clicked() {
                    ui.close();
                    let e = self.m.save_current_ini();
                    if !e.is_empty() {
                        self.error(format!("Unable to save current options:\n\n{}", e));
                    }
                }
                ui.checkbox(&mut self.m.opts.save_ini, "Save Options on Exit");
                ui.separator();
                if ui.button("Reset to Default").clicked() {
                    ui.close();
                    self.m.default_option();
                    self.m.reload_presets();
                    self.m.finish_setup();
                }
            });
            ui.menu_button("Help", |ui| {
                if ui.button("About").clicked() {
                    ui.close();
                    self.show_about = true;
                }
            });
        });
    }

    // --------------------------------------------------------------- controls

    fn controls_ui(&mut self, ui: &mut egui::Ui) {
        self.position_ui(ui);
        ui.add_space(6.0);
        self.packing_ui(ui);
        ui.add_space(6.0);
        self.tiling_ui(ui);
        ui.add_space(6.0);
        self.palette_ui(ui);
    }

    fn position_ui(&mut self, ui: &mut egui::Ui) {
        section(ui, "Position", |ui| {
            let hex = !self.m.opts.decimal_position && self.m.pos_byte >= 0;
            egui::Grid::new("pos_grid")
                .num_columns(2)
                .spacing([8.0, 6.0])
                .show(ui, |ui| {
                    // Byte
                    let r = ui.add_sized([70.0, 22.0], egui::Button::new("Byte"));
                    step_response(&mut self.m, &r, ui, 1, 0);
                    let mut v = self.m.pos_byte;
                    let mut dv = egui::DragValue::new(&mut v)
                        .range(i32::MIN as i64..=i32::MAX as i64)
                        .speed(1.0);
                    if hex {
                        dv = dv
                            .prefix("0x")
                            .custom_formatter(|n, _| format!("{:X}", n as i64))
                            .custom_parser(|s| {
                                i64::from_str_radix(s.trim().trim_start_matches("0x"), 16)
                                    .ok()
                                    .map(|n| n as f64)
                            });
                    }
                    if ui.add(dv).changed() {
                        self.m.pos_byte = v;
                    }
                    ui.end_row();
                    // Bit
                    let r = ui.add_sized([70.0, 22.0], egui::Button::new("Bit"));
                    step_response(&mut self.m, &r, ui, 0, 1);
                    let mut bit = self.m.pos_bit;
                    if ui
                        .add(
                            egui::DragValue::new(&mut bit)
                                .range(-i32::MAX..=i32::MAX)
                                .speed(0.1),
                        )
                        .changed()
                    {
                        self.m.pos_bit = bit;
                    }
                    ui.end_row();
                    // Zoom
                    let r = ui.add_sized([70.0, 22.0], egui::Button::new("Zoom"));
                    let shift = ui.input(|i| i.modifiers.shift);
                    if r.clicked() {
                        self.m.opts.zoom =
                            (self.m.opts.zoom + if shift { -1 } else { 1 }).clamp(1, ZOOM_MAX);
                    }
                    if r.secondary_clicked() {
                        self.m.opts.zoom = (self.m.opts.zoom - 1).clamp(1, ZOOM_MAX);
                    }
                    ui.add(
                        egui::DragValue::new(&mut self.m.opts.zoom)
                            .range(1..=ZOOM_MAX)
                            .speed(0.1),
                    );
                    ui.end_row();
                });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui
                    .button("0")
                    .on_hover_text("Return to the start of the file (Alt+0)")
                    .clicked()
                {
                    self.m.zero_pos();
                }
                ui.label(RichText::new(&self.pixel_info).monospace().weak());
            });
        });
    }

    fn packing_ui(&mut self, ui: &mut egui::Ui) {
        section(ui, "Packing", |ui| {
            let mut bpp_changed = false;
            let mut changed = false;
            {
                let p = &mut self.m.preset;
                egui::Grid::new("pack_grid")
                    .num_columns(2)
                    .spacing([8.0, 6.0])
                    .show(ui, |ui| {
                        ui.label("BPP");
                        bpp_changed |= ui
                            .add(
                                egui::DragValue::new(&mut p.bpp)
                                    .range(1..=MAX_BPP as i32)
                                    .speed(0.1),
                            )
                            .changed();
                        ui.end_row();
                        ui.label("Width");
                        changed |= ui
                            .add(
                                egui::DragValue::new(&mut p.width)
                                    .range(1..=65536)
                                    .speed(0.2),
                            )
                            .changed();
                        ui.end_row();
                        ui.label("Height");
                        changed |= ui
                            .add(
                                egui::DragValue::new(&mut p.height)
                                    .range(1..=i32::MAX)
                                    .speed(0.2),
                            )
                            .changed();
                        ui.end_row();
                    });
                let mut reverse = !p.little_endian;
                if ui.checkbox(&mut reverse, "Reverse Byte").changed() {
                    p.little_endian = !reverse;
                }
                changed |= ui.checkbox(&mut p.chunky, "Chunky").changed();
            }
            ui.add_space(4.0);
            ui.label(RichText::new("Strides").strong());
            let (pb, pbit) = (
                self.m.preset.pixel_stride_byte,
                self.m.preset.pixel_stride_bit,
            );
            let (rb, rbit) = (self.m.preset.row_stride_byte, self.m.preset.row_stride_bit);
            let (nb, nbit) = self.m.next_increment();
            let mut adv: Option<(i32, i32, bool)> = None;
            egui::Grid::new("stride_grid")
                .num_columns(5)
                .spacing([6.0, 6.0])
                .show(ui, |ui| {
                    ui.label("");
                    ui.weak("Byte");
                    ui.weak("Bit");
                    ui.weak("Auto");
                    ui.end_row();
                    let shift = ui.input(|i| i.modifiers.shift);
                    let p = &mut self.m.preset;
                    for (name, which) in [("Pixel", 0), ("Row", 1), ("Next", 2)] {
                        let r = ui.add_sized([52.0, 22.0], egui::Button::new(name));
                        let (inc_b, inc_bit) = match which {
                            0 => (pb, pbit),
                            1 => (rb, rbit),
                            _ => (nb, nbit),
                        };
                        if r.clicked() {
                            adv = Some((inc_b, inc_bit, shift));
                        }
                        if r.secondary_clicked() {
                            adv = Some((inc_b, inc_bit, true));
                        }
                        let (byte, bit, auto) = match which {
                            0 => (
                                &mut p.pixel_stride_byte,
                                &mut p.pixel_stride_bit,
                                &mut p.pixel_stride_auto,
                            ),
                            1 => (
                                &mut p.row_stride_byte,
                                &mut p.row_stride_bit,
                                &mut p.row_stride_auto,
                            ),
                            _ => (
                                &mut p.next_stride_byte,
                                &mut p.next_stride_bit,
                                &mut p.next_stride_auto,
                            ),
                        };
                        let en = !*auto;
                        changed |= ui
                            .add_enabled(en, egui::DragValue::new(byte).speed(0.2))
                            .changed();
                        changed |= ui
                            .add_enabled(en, egui::DragValue::new(bit).speed(0.1))
                            .changed();
                        changed |= ui.checkbox(auto, "").changed();
                        ui.end_row();
                    }
                });
            if let Some((b, bit, retreat)) = adv {
                self.m.advance(b, bit, retreat);
            }

            // bit order table
            let chunky = self.m.preset.chunky;
            ui.add_space(4.0);
            egui::CollapsingHeader::new("Bit order")
                .default_open(false)
                .show(ui, |ui| {
                    if chunky {
                        ui.weak("Uncheck Chunky to edit the bit table.");
                    }
                    egui::ScrollArea::vertical()
                        .max_height(170.0)
                        .show(ui, |ui| {
                            egui::Grid::new("bit_grid")
                                .num_columns(3)
                                .spacing([10.0, 3.0])
                                .striped(true)
                                .show(ui, |ui| {
                                    ui.weak("Order");
                                    ui.weak("Byte");
                                    ui.weak("Bit");
                                    ui.end_row();
                                    let n = self.m.preset.bpp.max(0) as usize;
                                    for i in 0..n.min(MAX_BPP) {
                                        ui.label(i.to_string());
                                        let p = &mut self.m.preset;
                                        let (bb, bbit) = if chunky {
                                            (i as i32 / 8, i as i32 % 8)
                                        } else {
                                            (p.bit_stride_byte[i], p.bit_stride_bit[i])
                                        };
                                        let (mut vb, mut vbit) = (bb, bbit);
                                        let r1 = ui.add_enabled(
                                            !chunky,
                                            egui::DragValue::new(&mut vb).speed(0.1),
                                        );
                                        let r2 = ui.add_enabled(
                                            !chunky,
                                            egui::DragValue::new(&mut vbit).speed(0.1),
                                        );
                                        if !chunky && (r1.changed() || r2.changed()) {
                                            p.bit_stride_byte[i] = vb;
                                            p.bit_stride_bit[i] = vbit;
                                        }
                                        ui.end_row();
                                    }
                                });
                        });
                });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label("Preset");
                if ui.button("Load...").clicked() {
                    self.load_preset_dialog();
                }
                if ui.button("Save...").clicked() {
                    self.save_preset_dialog();
                }
            });
            if bpp_changed {
                self.m.preset_changed(true);
            } else if changed {
                self.m.preset_changed(false);
            } else {
                self.m.preset.apply_auto_strides();
            }
        });
    }

    fn tiling_ui(&mut self, ui: &mut egui::Ui) {
        section(ui, "Tiling", |ui| {
            let p = &mut self.m.preset;
            egui::Grid::new("tile_grid")
                .num_columns(4)
                .spacing([6.0, 6.0])
                .show(ui, |ui| {
                    ui.label("");
                    ui.weak("Size");
                    ui.weak("Stride B");
                    ui.weak("Stride b");
                    ui.end_row();
                    ui.label("X");
                    ui.add(
                        egui::DragValue::new(&mut p.tile_size_x)
                            .range(0..=i32::MAX)
                            .speed(0.1),
                    );
                    ui.add(egui::DragValue::new(&mut p.tile_stride_byte_x).speed(0.2));
                    ui.add(egui::DragValue::new(&mut p.tile_stride_bit_x).speed(0.1));
                    ui.end_row();
                    ui.label("Y");
                    ui.add(
                        egui::DragValue::new(&mut p.tile_size_y)
                            .range(0..=i32::MAX)
                            .speed(0.1),
                    );
                    ui.add(egui::DragValue::new(&mut p.tile_stride_byte_y).speed(0.2));
                    ui.add(egui::DragValue::new(&mut p.tile_stride_bit_y).speed(0.1));
                    ui.end_row();
                });
            ui.weak("Size 0 disables tiling on that axis.");
        });
    }

    fn palette_ui(&mut self, ui: &mut egui::Ui) {
        section(ui, "Palette", |ui| {
            // palette box
            let key = (self.m.pal.generation, self.m.preset.bpp);
            if self.pal_key != Some(key) || self.pal_tex.is_none() {
                let px = self.m.palette_box_pixels();
                let mut bytes = Vec::with_capacity(px.len() * 4);
                for c in px {
                    bytes.extend_from_slice(&[(c >> 16) as u8, (c >> 8) as u8, c as u8, 255]);
                }
                let img = egui::ColorImage::from_rgba_unmultiplied(
                    [PALETTEBOX_DIM as usize, PALETTEBOX_DIM as usize],
                    &bytes,
                );
                match &mut self.pal_tex {
                    Some(t) => t.set(img, TextureOptions::NEAREST),
                    None => {
                        self.pal_tex = Some(ui.ctx().load_texture(
                            "palette",
                            img,
                            TextureOptions::NEAREST,
                        ))
                    }
                }
                self.pal_key = Some(key);
            }
            let size = Vec2::splat(PALETTEBOX_DIM as f32 * 1.5);
            let can_edit = self.m.preset.bpp <= PALETTE_BITS;
            ui.horizontal(|ui| {
                let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
                if let Some(t) = &self.pal_tex {
                    ui.painter().image(
                        t.id(),
                        rect,
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }
                ui.painter().rect_stroke(
                    rect,
                    2.0,
                    egui::Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color),
                    egui::StrokeKind::Outside,
                );
                if let Some(pos) = resp.hover_pos() {
                    let x = ((pos.x - rect.min.x) / 1.5) as i32;
                    let y = ((pos.y - rect.min.y) / 1.5) as i32;
                    let idx = self.m.palette_index_at(x, y);
                    self.pal_info = self.m.palette_info_text(idx);
                    if can_edit {
                        resp.clone().on_hover_cursor(egui::CursorIcon::PointingHand);
                    }
                    if resp.clicked() && can_edit {
                        let c = self.m.pal.get(idx, self.m.preset.bpp);
                        self.color_edit = Some(ColorEdit {
                            target: ColorTarget::Palette(idx),
                            color: Color32::from_rgb(
                                palette::red(c) as u8,
                                palette::green(c) as u8,
                                palette::blue(c) as u8,
                            ),
                        });
                    }
                }
            });
            ui.label(RichText::new(&self.pal_info).monospace().weak());
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let mut mode = self.m.pal.mode as usize;
                egui::ComboBox::from_id_salt("pal_mode")
                    .selected_text(PALETTE_MODE_STRING[mode])
                    .show_ui(ui, |ui| {
                        for (i, name) in PALETTE_MODE_STRING.iter().enumerate() {
                            ui.selectable_value(&mut mode, i, *name);
                        }
                    });
                if mode != self.m.pal.mode as usize {
                    self.m.set_palette_mode(PaletteMode::from_index(mode));
                }
                let auto_en = self.m.pal.mode != PaletteMode::Custom;
                if ui.add_enabled(auto_en, egui::Button::new("Auto")).clicked() {
                    self.m.reseed_auto_palette();
                }
            });
            ui.horizontal(|ui| {
                ui.add_enabled_ui(can_edit, |ui| {
                    if ui.button("Load...").clicked() {
                        self.load_palette_dialog();
                    }
                    if ui.button("Save...").clicked() {
                        self.save_palette_dialog();
                    }
                });
                egui::ComboBox::from_id_salt("pal_fmt")
                    .selected_text(match self.pal_format {
                        0 => "RGB24",
                        1 => "Image",
                        2 => "VGA 6-bit",
                        3 => "RIFF",
                        _ => "Auto",
                    })
                    .width(90.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.pal_format, -1, "Auto (by extension)");
                        ui.selectable_value(&mut self.pal_format, 0, "RGB24 (.pal)");
                        ui.selectable_value(&mut self.pal_format, 1, "Image (bmp/gif/png/tif)");
                        ui.selectable_value(&mut self.pal_format, 2, "VGA 6-bit RGB18");
                        ui.selectable_value(&mut self.pal_format, 3, "Microsoft RIFF");
                    });
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label("Background");
                let c = self.m.background_raw();
                let col = Color32::from_rgb(
                    palette::red(c) as u8,
                    palette::green(c) as u8,
                    palette::blue(c) as u8,
                );
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(40.0, 20.0), Sense::click());
                ui.painter().rect_filled(rect, 4.0, col);
                ui.painter().rect_stroke(
                    rect,
                    4.0,
                    egui::Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color),
                    egui::StrokeKind::Outside,
                );
                if resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    self.color_edit = Some(ColorEdit {
                        target: ColorTarget::Background,
                        color: col,
                    });
                }
                if ui
                    .small_button("Auto")
                    .on_hover_text("Follow the light/dark theme")
                    .clicked()
                {
                    self.m.opts.background = None;
                }
            });
        });
    }

    // ------------------------------------------------------------- pixel view

    fn pixel_view_ui(&mut self, ui: &mut egui::Ui) {
        let avail = ui.available_size();
        let bar_w = 16.0;
        let view_w = (avail.x - bar_w - 6.0).max(1.0);
        let view_h = avail.y.max(1.0);
        let w = view_w.floor() as i32;
        let h = view_h.floor() as i32;

        let key = RenderKey {
            w,
            h,
            zoom: self.m.opts.zoom,
            hidegrid: self.m.opts.hidegrid,
            horizontal: self.m.opts.horizontal_layout,
            pos_byte: self.m.pos_byte,
            pos_bit: self.m.pos_bit,
            preset: self.m.preset.clone(),
            pal_generation: self.m.pal.generation,
            bg: self.m.background_raw(),
            data_generation: self.m.data_generation,
        };
        if self.view_key.as_ref() != Some(&key) || self.view_tex.is_none() {
            let RenderedView {
                width,
                height,
                pixels,
            } = self.m.render_view(w, h);
            if width > 0 {
                let mut bytes = Vec::with_capacity(pixels.len() * 4);
                for c in pixels {
                    bytes.extend_from_slice(&[(c >> 16) as u8, (c >> 8) as u8, c as u8, 255]);
                }
                let img = egui::ColorImage::from_rgba_unmultiplied([width, height], &bytes);
                match &mut self.view_tex {
                    Some(t) => t.set(img, TextureOptions::NEAREST),
                    None => {
                        self.view_tex =
                            Some(ui.ctx().load_texture("view", img, TextureOptions::NEAREST))
                    }
                }
            }
            self.view_key = Some(key);
        }

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let (rect, resp) =
                ui.allocate_exact_size(Vec2::new(view_w, view_h), Sense::click_and_drag());
            if let Some(t) = &self.view_tex {
                let size = t.resolution_vec2();
                let r = egui::Rect::from_min_size(rect.min, size);
                ui.painter().with_clip_rect(rect).image(
                    t.id(),
                    r,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
            // hover
            if resp.hovered() {
                if let Some(p) = resp.hover_pos() {
                    let (ex, ey) = ((p.x - rect.min.x) as i32, (p.y - rect.min.y) as i32);
                    if let Some(hv) = self.m.hover(ex, ey) {
                        self.pixel_info = Model::pixel_info_text(&hv);
                    }
                }
                // mouse wheel
                let dy = ui.input(|i| i.smooth_scroll_delta.y);
                if dy.abs() > 0.5 {
                    let steps = (dy.abs() / 30.0).ceil() as i64;
                    let (_, small) = self.m.scroll_changes();
                    let cur = self.m.pos_byte.clamp(0, self.m.data.len() as i64);
                    let delta = steps * small.max(1) * if dy > 0.0 { -1 } else { 1 };
                    let target = (cur + delta).clamp(0, self.m.data.len() as i64);
                    self.m.scroll_to(target);
                }
            }
            let has_sel = self.m.selected_tile >= 0 && self.m.selected_pos >= 0;
            let selected_pos = self.m.selected_pos;
            let can_pal = has_sel && self.m.preset.bpp <= PALETTE_BITS;
            resp.context_menu(|ui| {
                if ui
                    .add_enabled(has_sel, egui::Button::new("Save Image"))
                    .clicked()
                {
                    ui.close();
                    self.save_selected_image();
                }
                if ui.button("Save All Visible").clicked() {
                    ui.close();
                    self.save_all_visible();
                }
                if ui
                    .add_enabled(has_sel, egui::Button::new("Position to Pixel"))
                    .clicked()
                {
                    ui.close();
                    if selected_pos >= 0 && selected_pos < self.m.data.len() as i64 * 8 {
                        self.m.pos_byte = selected_pos >> 3;
                        self.m.pos_bit = (selected_pos & 7) as i32;
                    }
                }
                if ui
                    .add_enabled(can_pal, egui::Button::new("Pixels to Palette"))
                    .clicked()
                {
                    ui.close();
                    self.m.pixels_to_palette();
                }
            });
            self.scrollbar_ui(ui, view_h);
        });
    }

    fn scrollbar_ui(&mut self, ui: &mut egui::Ui, height: f32) {
        let (large, small) = self.m.scroll_changes();
        let len = self.m.data.len() as i64;
        let eff_max = (len - large + 1).max(0);
        let value = self.m.pos_byte.clamp(0, len.max(0));
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(16.0, height), Sense::click_and_drag());
        let arrow = 16.0;
        let track = egui::Rect::from_min_max(
            egui::pos2(rect.min.x, rect.min.y + arrow),
            egui::pos2(rect.max.x, rect.max.y - arrow),
        );
        let th = track.height().max(1.0);
        let thumb_h = if len + 1 > 0 {
            (th * (large.max(1) as f32 / (len + 1) as f32)).clamp(20.0, th)
        } else {
            th
        };
        let frac = if eff_max > 0 {
            (value.min(eff_max) as f32 / eff_max as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let thumb_top = track.min.y + (th - thumb_h) * frac;
        let thumb =
            egui::Rect::from_min_size(egui::pos2(track.min.x, thumb_top), Vec2::new(16.0, thumb_h));

        let vis = ui.visuals().clone();
        let p = ui.painter();
        p.rect_filled(rect, 3.0, vis.extreme_bg_color);
        let hot = resp.hovered() || resp.dragged();
        let thumb_col = if hot {
            vis.widgets.hovered.bg_fill
        } else {
            vis.widgets.inactive.bg_fill
        };
        p.rect_filled(thumb.shrink2(Vec2::new(3.0, 0.0)), 4.0, thumb_col);
        let arrow_col = vis.widgets.inactive.fg_stroke.color;
        let up = egui::Rect::from_min_size(rect.min, Vec2::splat(arrow));
        let down = egui::Rect::from_min_size(
            egui::pos2(rect.min.x, rect.max.y - arrow),
            Vec2::splat(arrow),
        );
        p.text(
            up.center(),
            egui::Align2::CENTER_CENTER,
            "▴",
            egui::FontId::proportional(12.0),
            arrow_col,
        );
        p.text(
            down.center(),
            egui::Align2::CENTER_CENTER,
            "▾",
            egui::FontId::proportional(12.0),
            arrow_col,
        );

        if let Some(pos) = resp.interact_pointer_pos() {
            if resp.drag_started() || resp.dragged() {
                if track.contains(pos) || resp.dragged() {
                    if eff_max > 0 && th > thumb_h {
                        let f = ((pos.y - track.min.y - thumb_h / 2.0) / (th - thumb_h))
                            .clamp(0.0, 1.0);
                        let v = (f * eff_max as f32).round() as i64;
                        self.m.scroll_to(v);
                    }
                }
            } else if resp.clicked() {
                if up.contains(pos) {
                    self.m.scroll_to((value - small).clamp(0, eff_max));
                } else if down.contains(pos) {
                    self.m.scroll_to((value + small).clamp(0, eff_max));
                } else if pos.y < thumb.min.y {
                    self.m.scroll_to((value - large).clamp(0, eff_max));
                } else if pos.y > thumb.max.y {
                    self.m.scroll_to((value + large).clamp(0, eff_max));
                }
            }
        }
    }

    // ---------------------------------------------------------------- dialogs

    fn dialogs(&mut self, ctx: &egui::Context) {
        // messages
        if !self.messages.is_empty() {
            let mut close = false;
            egui::Window::new(APPNAME)
                .collapsible(false)
                .resizable(true)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(260.0)
                        .show(ui, |ui| {
                            for m in &self.messages {
                                ui.label(m);
                                ui.separator();
                            }
                        });
                    if ui.button("OK").clicked() {
                        close = true;
                    }
                });
            if close {
                self.messages.clear();
            }
        }
        // about
        if self.show_about {
            let mut open = true;
            egui::Window::new("About Binxelview")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.heading("Binxelview binary image explorer");
                    ui.label(format!("Rust rewrite {}", VERSION));
                    ui.label("Compatible with Binxelview 1.6.6 by Brad Smith et al.");
                    ui.add_space(4.0);
                    ui.hyperlink("https://github.com/bbbradsmith/binxelview");
                    ui.label("Licensed under Creative Commons Attribution 4.0.");
                });
            self.show_about = open;
        }
        // export chunk
        if self.chunk.is_some() {
            let hex = !self.m.opts.decimal_position;
            let mut close = false;
            let mut save = false;
            let mut open = true;
            if let Some(c) = &mut self.chunk {
                egui::Window::new("Export Binary Chunk")
                    .open(&mut open)
                    .collapsible(false)
                    .resizable(false)
                    .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                    .show(ctx, |ui| {
                        egui::Grid::new("chunk_grid")
                            .num_columns(2)
                            .spacing([10.0, 8.0])
                            .show(ui, |ui| {
                                ui.label("Start Address");
                                hex_drag(ui, &mut c.start, hex, 0, i32::MAX as i64);
                                ui.end_row();
                                ui.label("Length");
                                hex_drag(ui, &mut c.length, hex, 0, i32::MAX as i64);
                                ui.end_row();
                            });
                        ui.add_space(6.0);
                        if ui.button("Save...").clicked() {
                            save = true;
                        }
                    });
            }
            if save {
                if let Some(p) = rfd::FileDialog::new()
                    .set_title("Export Binary Chunk")
                    .save_file()
                {
                    let (s, l) = self.chunk.as_ref().map(|c| (c.start, c.length)).unwrap();
                    if let Err(e) = self.m.export_chunk(&p, s, l) {
                        self.error(e);
                    }
                    close = true;
                }
            }
            if close || !open {
                self.chunk = None;
            }
        }
        // colour editor
        if self.color_edit.is_some() {
            let mut apply = false;
            let mut cancel = false;
            if let Some(ce) = &mut self.color_edit {
                egui::Window::new("Colour")
                    .collapsible(false)
                    .resizable(false)
                    .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                    .show(ctx, |ui| {
                        egui::color_picker::color_picker_color32(
                            ui,
                            &mut ce.color,
                            egui::color_picker::Alpha::Opaque,
                        );
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if ui.button("OK").clicked() {
                                apply = true;
                            }
                            if ui.button("Cancel").clicked() {
                                cancel = true;
                            }
                        });
                    });
            }
            if apply {
                if let Some(ce) = self.color_edit.take() {
                    let (r, g, b) = (
                        ce.color.r() as i32,
                        ce.color.g() as i32,
                        ce.color.b() as i32,
                    );
                    match ce.target {
                        ColorTarget::Palette(i) => self.m.edit_palette_color(i, r, g, b),
                        ColorTarget::Background => {
                            self.m.opts.background = Some(palette::rgb(r, g, b))
                        }
                    }
                }
            } else if cancel {
                self.color_edit = None;
            }
        }
    }
}

impl eframe::App for BinxelviewApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.apply_theme(ctx);

        // drag and drop
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        for p in dropped {
            if let Err(e) = self.m.open_file(&p) {
                self.error(e);
            }
        }
        self.handle_hotkeys(ctx);

        let title = self.m.window_title();
        if title != self.last_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.last_title = title;
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        egui::Panel::top("menu").show(ui, |ui| {
            self.menu_bar(ui, &ctx);
        });

        let split = self.m.opts.split_view;
        if split {
            egui::CentralPanel::default().show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.set_max_width(460.0);
                    self.controls_ui(ui);
                });
            });
            let mut close = false;
            let mut builder = egui::ViewportBuilder::default()
                .with_title(format!("Pixel ({})", self.m.data_file));
            builder = builder.with_inner_size([
                self.m.opts.split_w.unwrap_or(640) as f32,
                self.m.opts.split_h.unwrap_or(480) as f32,
            ]);
            ctx.show_viewport_immediate(
                egui::ViewportId::from_hash_of("pixel_window"),
                builder,
                |ui, _class| {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::new().inner_margin(6.0))
                        .show(ui, |ui| {
                            self.pixel_view_ui(ui);
                        });
                    let vctx = ui.ctx().clone();
                    self.handle_hotkeys(&vctx);
                    if let Some(r) = vctx.input(|i| i.viewport().inner_rect) {
                        self.m.opts.split_w = Some(r.width().round() as i32);
                        self.m.opts.split_h = Some(r.height().round() as i32);
                    }
                    if vctx.input(|i| i.viewport().close_requested()) {
                        close = true;
                    }
                },
            );
            if close {
                self.m.opts.split_view = false;
            }
        } else {
            egui::Panel::left("controls")
                .resizable(true)
                .default_size(340.0)
                .size_range(300.0..=520.0)
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            self.controls_ui(ui);
                        });
                });
            egui::CentralPanel::default()
                .frame(egui::Frame::new().inner_margin(8.0))
                .show(ui, |ui| {
                    self.pixel_view_ui(ui);
                });
        }

        self.dialogs(&ctx);
    }

    fn on_exit(&mut self) {
        if self.m.opts.save_ini {
            let _ = self.m.save_current_ini(); // no errors reported, like the original
        }
    }
}

// ------------------------------------------------------------------ helpers

fn step_response(m: &mut Model, r: &egui::Response, ui: &egui::Ui, b: i32, bit: i32) {
    let shift = ui.input(|i| i.modifiers.shift);
    if r.clicked() {
        m.advance(b, bit, shift);
    }
    if r.secondary_clicked() {
        m.advance(b, bit, true);
    }
}

fn hex_drag(ui: &mut egui::Ui, v: &mut i64, hex: bool, min: i64, max: i64) {
    let mut dv = egui::DragValue::new(v).range(min..=max).speed(1.0);
    if hex {
        dv = dv
            .prefix("0x")
            .custom_formatter(|n, _| format!("{:X}", n as i64))
            .custom_parser(|s| {
                i64::from_str_radix(s.trim().trim_start_matches("0x"), 16)
                    .ok()
                    .map(|n| n as f64)
            });
    }
    ui.add(dv);
}

fn section(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    let frame = egui::Frame::group(ui.style())
        .corner_radius(8.0)
        .inner_margin(10.0)
        .fill(ui.visuals().faint_bg_color);
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(title).strong().size(14.0));
        ui.add_space(4.0);
        add(ui);
    });
}

fn setup_style(ctx: &egui::Context) {
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = Vec2::new(8.0, 6.0);
        style.spacing.button_padding = Vec2::new(10.0, 4.0);
        style.spacing.interact_size.y = 22.0;
        style.visuals.widgets.noninteractive.corner_radius = 6.0.into();
        style.visuals.widgets.inactive.corner_radius = 6.0.into();
        style.visuals.widgets.hovered.corner_radius = 6.0.into();
        style.visuals.widgets.active.corner_radius = 6.0.into();
        style.visuals.window_corner_radius = 10.0.into();
        style.visuals.menu_corner_radius = 8.0.into();
    });
}

fn setup_visuals(ctx: &egui::Context, dark: bool) {
    let accent = if dark {
        Color32::from_rgb(94, 129, 244)
    } else {
        Color32::from_rgb(52, 98, 224)
    };
    ctx.all_styles_mut(|style| {
        style.visuals.selection.bg_fill = accent;
        style.visuals.hyperlink_color = accent;
        if dark {
            style.visuals.panel_fill = Color32::from_rgb(24, 26, 33);
            style.visuals.window_fill = Color32::from_rgb(30, 33, 42);
            style.visuals.extreme_bg_color = Color32::from_rgb(17, 18, 24);
            style.visuals.faint_bg_color = Color32::from_rgb(31, 34, 43);
        } else {
            style.visuals.panel_fill = Color32::from_rgb(244, 245, 249);
            style.visuals.window_fill = Color32::WHITE;
            style.visuals.extreme_bg_color = Color32::from_rgb(255, 255, 255);
            style.visuals.faint_bg_color = Color32::from_rgb(236, 238, 245);
        }
    });
}

#[allow(dead_code)]
fn _path_unused(_: &Path, _: &Hover) {}
