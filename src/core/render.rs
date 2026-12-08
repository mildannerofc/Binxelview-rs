//! Pixel extraction and grid rendering. A direct, behaviour-preserving port of the
//! original algorithm (bit gathering, strides, tiling, twiddle, grid layout).

use super::palette::{Palette, PALETTE_BITS};
use super::preset::{Preset, MAX_BPP};

/// Grid layout used by the last render (needed for mouse hit-testing).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GridParams {
    pub gx: i32,
    pub gy: i32,
    pub padx: i32,
    pub pady: i32,
    pub twp: i32,
    pub thp: i32,
}

/// A rendered grid of raw pixel values (-1 = outside of the data).
pub struct PixelGrid {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<i64>,
}

pub fn bit_strides(preset: &Preset) -> [i32; MAX_BPP] {
    let mut out = [0i32; MAX_BPP];
    let n = (preset.bpp.max(0) as usize).min(MAX_BPP);
    for i in 0..n {
        out[i] = if preset.chunky {
            i as i32
        } else {
            preset.bit_stride_bit[i].wrapping_add(preset.bit_stride_byte[i].wrapping_mul(8))
        };
    }
    out
}

#[inline]
pub fn build_pixel(
    data: &[u8],
    pos: i64,
    bpp: i32,
    little_endian: bool,
    bit_stride: &[i32; MAX_BPP],
) -> i64 {
    let mut p: u32 = 0;
    for b in 0..(bpp.max(0) as usize).min(MAX_BPP) {
        let bpos = pos.wrapping_add(bit_stride[b] as i64);
        let dpos_byte = bpos >> 3;
        if dpos_byte < 0 || dpos_byte >= data.len() as i64 {
            return -1;
        }
        let mut dpos_bit = (bpos & 7) as i32;
        if !little_endian {
            dpos_bit = 7 - dpos_bit;
        }
        p |= (((data[dpos_byte as usize] >> dpos_bit) & 1) as u32) << b;
    }
    p as i64
}

/// Slow single-pixel query.
pub fn read_pixel(data: &[u8], preset: &Preset, pos: i64) -> i64 {
    let bs = bit_strides(preset);
    build_pixel(data, pos, preset.bpp, preset.little_endian, &bs)
}

/// Index table for Morton (twiddle) ordering. `order`: 1 = Z, 2 = N.
pub fn twiddle_table(order: i32, tw: i32, th: i32) -> Vec<i32> {
    let mut t = vec![0i32; (tw.max(0) as usize) * (th.max(0) as usize)];
    for y in 0..th {
        for x in 0..tw {
            let mut twx = x;
            let mut twy = y;
            let mut bit: u32 = 0;
            let mut twxy: i32 = 0;
            if order == 2 {
                std::mem::swap(&mut twx, &mut twy);
            }
            while twx > 0 || twy > 0 {
                twxy |= (((twx >> bit) & 1).wrapping_shl(bit * 2))
                    | (((twy >> bit) & 1).wrapping_shl(bit * 2 + 1));
                twx &= !(1i32.wrapping_shl(bit));
                twy &= !(1i32.wrapping_shl(bit));
                bit += 1;
            }
            t[(x + y * tw) as usize] = twxy;
        }
    }
    t
}

#[allow(clippy::too_many_arguments)]
fn render_tile(
    data: &[u8],
    pos: i64,
    p: &Preset,
    bs: &[i32; MAX_BPP],
    pixel_stride: i32,
    row_stride: i32,
    render_stride: usize,
    tile_shift_x: i32,
    tile_shift_y: i32,
    twiddle: Option<&[i32]>,
    out: &mut [i64],
    out_off: usize,
) {
    let w = p.width;
    let h = p.height;
    let mut pos_row = pos;
    let mut plane_y = 0;
    for y in 0..h {
        let mut plane_x = 0;
        let mut pos_pixel = pos_row;
        let row_off = out_off + (y as usize) * render_stride;
        for x in 0..w {
            if let Some(tw) = twiddle {
                let twxy = tw[(x + y * w) as usize];
                let twy = twxy / w;
                let twx = twxy % w;
                pos_pixel = pos
                    .wrapping_add(twy.wrapping_mul(row_stride) as i64)
                    .wrapping_add(twx.wrapping_mul(pixel_stride) as i64);
            }
            out[row_off + x as usize] = build_pixel(data, pos_pixel, p.bpp, p.little_endian, bs);
            pos_pixel = pos_pixel.wrapping_add(pixel_stride as i64);
            plane_x += 1;
            if plane_x >= p.tile_size_x {
                plane_x = 0;
                pos_pixel = pos_pixel.wrapping_add(tile_shift_x as i64);
            }
        }
        pos_row = pos_row.wrapping_add(row_stride as i64);
        plane_y += 1;
        if plane_y >= p.tile_size_y {
            plane_y = 0;
            pos_row = pos_row.wrapping_add(tile_shift_y as i64);
        }
    }
}

/// Renders `gx` x `gy` images (tiles) starting at bit position `pos`.
#[allow(clippy::too_many_arguments)]
pub fn render_grid(
    data: &[u8],
    preset: &Preset,
    horizontal: bool,
    pos: i64,
    gx: i32,
    gy: i32,
    padx: i32,
    pady: i32,
    minx: i32,
    miny: i32,
) -> PixelGrid {
    let tw = preset.width;
    let th = preset.height;
    let twp = tw + padx;
    let thp = th + pady;
    let mut pixels_w = gx * twp + padx;
    let mut pixels_h = gy * thp + pady;
    if pixels_w < minx {
        pixels_w = minx;
    }
    if pixels_h < miny {
        pixels_h = miny;
    }
    let (pw, ph) = (pixels_w.max(0) as usize, pixels_h.max(0) as usize);
    let mut pixels = vec![-1i64; pw * ph];

    let bs = bit_strides(preset);
    let pixel_stride = preset.pixel_stride();
    let row_stride = preset.row_stride();
    let next_stride = preset.next_stride();
    let tile_size_x = preset.tile_size_x;
    let tile_size_y = preset.tile_size_y;
    // tile stride is converted to a relative shift that is applied at the end of each tile
    let mut tile_shift_x = preset
        .tile_stride_bit_x
        .wrapping_add(preset.tile_stride_byte_x.wrapping_mul(8))
        .wrapping_sub(tile_size_x.wrapping_mul(pixel_stride));
    let mut tile_shift_y = preset
        .tile_stride_bit_y
        .wrapping_add(preset.tile_stride_byte_y.wrapping_mul(8))
        .wrapping_sub(tile_size_y.wrapping_mul(row_stride));
    if tile_size_x == 0 {
        tile_shift_x = 0;
    }
    if tile_size_y == 0 {
        tile_shift_y = 0;
    }

    let twiddle = if preset.twiddle != 0 {
        Some(twiddle_table(preset.twiddle, tw, th))
    } else {
        None
    };

    let (rgx, rgy) = if horizontal { (gy, gx) } else { (gx, gy) };
    let mut pos = pos;
    for tx in 0..rgx {
        let mut sx = padx + twp * tx;
        for ty in 0..rgy {
            let mut sy = pady + thp * ty;
            if horizontal {
                sx = padx + twp * ty;
                sy = pady + thp * tx;
            }
            render_tile(
                data,
                pos,
                preset,
                &bs,
                pixel_stride,
                row_stride,
                pw,
                tile_shift_x,
                tile_shift_y,
                twiddle.as_deref(),
                &mut pixels,
                (sx as usize) + (sy as usize) * pw,
            );
            pos = pos.wrapping_add(next_stride as i64);
        }
    }
    PixelGrid {
        width: pw,
        height: ph,
        pixels,
    }
}

/// Converts raw pixel values to 0xAARRGGBB colours.
pub fn grid_colors(grid: &PixelGrid, pal: &Palette, bpp: i32, background: u32) -> Vec<u32> {
    grid.pixels
        .iter()
        .map(|&p| pal.get_raw(p, bpp, background))
        .collect()
}

/// Nearest-neighbour zoom of a colour buffer (row width `src_w`) into a `w` x `h` image.
pub fn zoom_colors(colors: &[u32], src_w: usize, w: usize, h: usize, zoom: usize) -> Vec<u32> {
    let zoom = zoom.max(1);
    let mut out = vec![0u32; w * h];
    for y in 0..h {
        let cy = y / zoom;
        for x in 0..w {
            let cx = x / zoom;
            out[y * w + x] = colors[cy * src_w + cx];
        }
    }
    out
}

/// Indexed (<= 8 BPP) image data and its 256-entry RGB palette, as the original exports.
pub fn grid_to_indexed(
    grid: &PixelGrid,
    pal: &Palette,
    bpp: i32,
    background: u32,
) -> (Vec<u8>, Vec<u8>) {
    let idx: Vec<u8> = grid
        .pixels
        .iter()
        .map(|&p| {
            let mut v = p;
            if v < 0 {
                v = 255;
            }
            if v > 255 {
                v = 255;
            }
            v as u8
        })
        .collect();
    // entries 0..254 start as the background, entry 255 keeps the default (white)
    let mut colors = vec![background; 256];
    colors[255] = 0xFFFF_FFFF;
    let pcount = if bpp > 8 { 256 } else { 1usize << bpp };
    for i in 0..pcount {
        colors[i] = pal.get(i as i64, bpp);
    }
    let mut rgb = Vec::with_capacity(768);
    for c in colors {
        rgb.push(((c >> 16) & 0xFF) as u8);
        rgb.push(((c >> 8) & 0xFF) as u8);
        rgb.push((c & 0xFF) as u8);
    }
    (idx, rgb)
}

pub fn supports_palette(bpp: i32) -> bool {
    bpp <= PALETTE_BITS
}
