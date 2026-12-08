use binxelview::core::model::{Model, Theme};
use binxelview::core::palette::{self, Palette, PaletteMode};
use binxelview::core::preset::Preset;
use binxelview::core::render;
use std::fs;
use std::path::{Path, PathBuf};

fn presets_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("presets")
}

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("binxelview-tests-{}", std::process::id()));
    fs::create_dir_all(&d).unwrap();
    d.join(name)
}

#[test]
fn all_bundled_presets_load_and_round_trip() {
    let mut n = 0;
    for e in fs::read_dir(presets_dir()).unwrap() {
        let p = e.unwrap().path();
        if p.extension().map(|x| x == "bxp").unwrap_or(false) {
            let a = Preset::load_file(&p).unwrap_or_else(|e| panic!("{}: {}", p.display(), e));
            let b = Preset::from_text(&a.name, &a.to_text()).unwrap();
            assert_eq!(a, b, "round trip of {}", p.display());
            n += 1;
        }
    }
    assert_eq!(n, 31, "the original ships 31 presets");
}

#[test]
fn preset_names_come_from_file_names() {
    let p = Preset::load_file(&presets_dir().join("SNES 4bpp.bxp")).unwrap();
    assert_eq!(p.name, "SNES 4bpp");
    assert_eq!(p.bpp, 4);
    assert!(!p.chunky);
}

#[test]
fn preset_v1_tile_stride_is_converted_to_absolute() {
    // version 1: tile stride was relative to the pixel stride
    let text = "1\n1 1\n1 16 1\n0 2 32\n1 0 0\n0 0 0\n8 1 0\n0 0 0\n";
    let p = Preset::from_text("x", text).unwrap();
    // pixel stride = 1 bit, tile size 8, shift 1 byte (8 bits) => absolute 8 + 1*8 = 16 bits
    assert_eq!(p.tile_size_x, 8);
    assert_eq!(p.tile_stride_byte_x, 2);
    assert_eq!(p.tile_stride_bit_x, 0);
    assert_eq!(p.tile_size_y, 0);
}

#[test]
fn preset_rejects_newer_versions_and_garbage() {
    assert!(Preset::from_text("x", "4\n")
        .unwrap_err()
        .contains("Unknown preset version"));
    assert!(Preset::from_text("x", "not a number").is_err());
    assert!(Preset::from_text("x", "3\n1 1 0\n").is_err());
}

#[test]
fn preset_clamps_impossible_values() {
    let text = "3\n1 1 9\n-5 0 0\n1 1 1\n0 0 0\n1 1 1\n0 0 0\n0 0 0\n";
    let p = Preset::from_text("x", text).unwrap();
    assert_eq!(p.twiddle, 0);
    assert_eq!(p.bpp, 1);
    assert_eq!(p.width, 1);
    assert_eq!(p.height, 1);
}

#[test]
fn build_pixel_reads_bits_in_both_orders() {
    let data = [0b0000_0001u8, 0xFF];
    let mut p = Preset::default();
    p.bpp = 1;
    let bs = render::bit_strides(&p);
    assert_eq!(render::build_pixel(&data, 0, 1, true, &bs), 1);
    assert_eq!(render::build_pixel(&data, 7, 1, true, &bs), 0);
    // reversed bit order
    assert_eq!(render::build_pixel(&data, 7, 1, false, &bs), 1);
    // outside of the data
    assert_eq!(render::build_pixel(&data, 16, 1, true, &bs), -1);
    assert_eq!(render::build_pixel(&data, -1, 1, true, &bs), -1);
}

#[test]
fn twiddle_z_order_matches_morton() {
    let t = render::twiddle_table(1, 4, 4);
    assert_eq!(t[0], 0);
    assert_eq!(t[1], 1); // x=1,y=0
    assert_eq!(t[4], 2); // x=0,y=1
    assert_eq!(t[5], 3); // x=1,y=1
    assert_eq!(t[2], 4); // x=2,y=0
    let n = render::twiddle_table(2, 4, 4);
    assert_eq!(n[1], 2); // N order swaps the axes
}

#[test]
fn auto_rgb_palette_splits_bits_like_the_original() {
    let mut pal = Palette::default();
    pal.mode = PaletteMode::Rgb;
    pal.auto_palette(8); // 3 red, 3 green, 2 blue bits
    assert_eq!(pal.get(0, 8), palette::rgb(0, 0, 0));
    assert_eq!(pal.get(255, 8), palette::rgb(255, 255, 255));
    assert_eq!(pal.get(1, 8), palette::rgb(36, 0, 0)); // 1*255/7
    pal.mode = PaletteMode::Grey;
    pal.auto_palette(4);
    assert_eq!(pal.get(15, 4), palette::rgb(255, 255, 255));
    assert_eq!(pal.get(8, 4), palette::rgb(136, 136, 136));
}

#[test]
fn vga_and_rgb24_palette_files() {
    let mut pal = Palette::default();
    let vga = tmp("test.vga");
    fs::write(&vga, [63u8, 0, 32, 0, 63, 0]).unwrap();
    pal.load(&vga, 2).unwrap();
    assert_eq!(pal.mode, PaletteMode::Custom);
    assert_eq!(pal.get(0, 8), palette::rgb(255, 0, 129)); // 32*255/63
    assert_eq!(pal.get(1, 8), palette::rgb(0, 255, 0));
    let rgb = tmp("test.pal");
    fs::write(&rgb, [1u8, 2, 3]).unwrap();
    pal.load(&rgb, 0).unwrap();
    assert_eq!(pal.get(0, 8), palette::rgb(1, 2, 3));
    // unused entries keep the grey stripes
    assert_eq!(pal.get(1, 8), palette::rgb(0x84, 0x84, 0x84));
}

#[test]
fn riff_palette_file() {
    let mut f = Vec::new();
    f.extend_from_slice(b"RIFF");
    f.extend_from_slice(&(4u32 + 8 + 4 + 8).to_le_bytes());
    f.extend_from_slice(b"PAL ");
    f.extend_from_slice(b"data");
    f.extend_from_slice(&12u32.to_le_bytes());
    f.extend_from_slice(&[0, 3, 2, 0]); // version, count
    f.extend_from_slice(&[10, 20, 30, 0, 40, 50, 60, 0]);
    let p = tmp("test.riff");
    fs::write(&p, f).unwrap();
    let mut pal = Palette::default();
    pal.load(&p, 3).unwrap();
    assert_eq!(pal.get(0, 8), palette::rgb(10, 20, 30));
    assert_eq!(pal.get(1, 8), palette::rgb(40, 50, 60));
    fs::write(&p, b"not a riff file").unwrap();
    assert!(pal.load(&p, 3).is_err());
}

#[test]
fn png_palette_is_read_for_image_palettes() {
    let path = tmp("pal.png");
    {
        let f = fs::File::create(&path).unwrap();
        let mut enc = png::Encoder::new(f, 2, 1);
        enc.set_color(png::ColorType::Indexed);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_palette(vec![1, 2, 3, 4, 5, 6]);
        let mut w = enc.write_header().unwrap();
        w.write_image_data(&[0, 1]).unwrap();
    }
    let mut pal = Palette::default();
    pal.load(&path, 1).unwrap();
    assert_eq!(pal.get(0, 8), palette::rgb(1, 2, 3));
    assert_eq!(pal.get(1, 8), palette::rgb(4, 5, 6));
}

fn model_with(data: Vec<u8>) -> Model {
    let mut m = Model::new();
    m.opts.preset_dir = presets_dir().to_string_lossy().to_string();
    m.reload_presets();
    m.data = data;
    m
}

#[test]
fn preset_library_is_sorted_and_selectable() {
    let mut m = model_with(vec![0; 64]);
    assert_eq!(m.presets.len(), 31);
    let i = m
        .presets
        .iter()
        .position(|p| p.name == "NES CHR 8px")
        .unwrap();
    m.select_preset(i);
    assert_eq!(m.preset.name, "NES CHR 8px");
    assert_eq!(m.preset.bpp, 2);
    assert_eq!((m.preset.width, m.preset.height), (8, 8));
    // auto strides were applied (non-chunky preset, but pixel/row/next are still computed)
    assert!(m.preset.next_stride() > 0);
}

#[test]
fn hover_reports_pixel_value_and_position() {
    // 1BPP, 8 wide, 8 high: row = 1 byte. Byte 0 = 0b0000_0001 -> first pixel set.
    let mut m = model_with(vec![0x01, 0x00, 0x80, 0, 0, 0, 0, 0, 0, 0]);
    m.opts.zoom = 1;
    m.preset = Preset::default();
    m.preset.bpp = 1;
    m.preset.width = 8;
    m.preset.height = 8;
    m.preset_changed(true);
    let view = m.render_view(40, 40);
    assert_eq!(view.width, 40);
    let h = m.hover(1, 1).expect("pixel 0,0 (after 1px padding)");
    assert_eq!(h.value, 1);
    assert_eq!(h.pos, 0);
    let h = m.hover(2, 1).unwrap();
    assert_eq!(h.value, 0);
    assert_eq!(h.pos, 1);
    // on the grid padding there is nothing
    assert!(m.hover(0, 0).is_none());
}

#[test]
fn snap_scroll_keeps_alignment_with_the_next_stride() {
    let mut m = model_with(vec![0; 4096]);
    m.preset = Preset::default(); // 8bpp 8x1: next stride 8 bytes, but height 1 => x16 increments
    m.preset_changed(true);
    m.opts.snap_scroll = true;
    m.pos_byte = 3; // misaligned offset of 3 bytes inside a stride of 8
    m.scroll_to(100);
    assert_eq!(m.pos_byte % 8, 3);
    m.opts.snap_scroll = false;
    m.scroll_to(100);
    assert_eq!(m.pos_byte, 100);
}

#[test]
fn advance_normalises_bits_and_can_retreat() {
    let mut m = model_with(vec![0; 16]);
    m.advance(0, 9, false);
    assert_eq!((m.pos_byte, m.pos_bit), (1, 1));
    m.advance(0, 1, true);
    assert_eq!((m.pos_byte, m.pos_bit), (1, 0));
}

#[test]
fn ini_options_round_trip() {
    let mut m = model_with(vec![0; 16]);
    m.opts.zoom = 5;
    m.opts.hidegrid = true;
    m.opts.horizontal_layout = true;
    m.opts.decimal_position = true;
    m.opts.snap_scroll = false;
    m.opts.background = Some(0xFF11_2233);
    m.opts.theme = Theme::Dark;
    m.pal.mode = PaletteMode::Cubehelix;
    let ini = tmp("opts.ini");
    assert_eq!(m.save_ini(&ini), "");

    let mut n = model_with(vec![0; 16]);
    assert_eq!(n.load_ini(&ini.to_string_lossy()), "");
    assert_eq!(n.opts.zoom, 5);
    assert!(
        n.opts.hidegrid
            && n.opts.horizontal_layout
            && n.opts.decimal_position
            && !n.opts.snap_scroll
    );
    assert_eq!(n.opts.background, Some(0xFF11_2233));
    assert_eq!(n.opts.theme, Theme::Dark);
    assert_eq!(n.pal.mode, PaletteMode::Cubehelix);
}

#[test]
fn command_line_option_errors_match_the_original_messages() {
    let mut m = model_with(vec![]);
    assert_eq!(
        m.parse_option("zoom=0", ".", false),
        "Zoom must be 1 or greater: 0"
    );
    assert_eq!(
        m.parse_option("grid=2", ".", false),
        "Grid value must be 0 or 1: 2"
    );
    assert_eq!(
        m.parse_option("bogus=1", ".", false),
        "Invalid option: bogus=1"
    );
    assert_eq!(
        m.parse_option("noequals", ".", false),
        "No = in option: noequals"
    );
    assert_eq!(
        m.parse_option("preset=Nope", ".", false),
        "Preset not found in loaded presets: Nope"
    );
    assert_eq!(m.parse_option("preset=1bpp", ".", false), "");
    assert_eq!(m.preset.name, "1bpp");
    assert_eq!(m.parse_option("autopal=greyscale", ".", false), "");
    assert_eq!(m.pal.mode, PaletteMode::Grey);
    assert_eq!(m.parse_option("background=FF0088", ".", false), "");
    assert_eq!(m.opts.background, Some(0xFFFF_0088));
}

#[test]
fn exports_png_indexed_and_truecolour() {
    let mut m = model_with((0..=255u8).cycle().take(4096).collect());
    m.opts.zoom = 1;
    m.preset = Preset::default(); // 8bpp
    m.preset.width = 16;
    m.preset.height = 16;
    m.preset_changed(true);
    m.render_view(100, 100);
    let out = tmp("out8.png");
    m.export_all_visible(&out).unwrap();
    let dec = png::Decoder::new(std::io::BufReader::new(fs::File::open(&out).unwrap()));
    let r = dec.read_info().unwrap();
    assert_eq!(r.info().color_type, png::ColorType::Indexed);
    assert_eq!(r.info().palette.as_ref().unwrap().len(), 768);

    m.preset.bpp = 24;
    m.preset_changed(true);
    m.render_view(100, 100);
    let out = tmp("out24.png");
    m.export_all_visible(&out).unwrap();
    let dec = png::Decoder::new(std::io::BufReader::new(fs::File::open(&out).unwrap()));
    assert_eq!(
        dec.read_info().unwrap().info().color_type,
        png::ColorType::Rgba
    );
}

#[test]
fn binary_chunk_export_clamps_to_the_file() {
    let m = model_with((0..10u8).collect());
    let out = tmp("chunk.bin");
    m.export_chunk(&out, 7, 100).unwrap();
    assert_eq!(fs::read(&out).unwrap(), vec![7, 8, 9]);
    m.export_chunk(&out, -5, 2).unwrap();
    assert_eq!(fs::read(&out).unwrap(), vec![0, 1]);
}
