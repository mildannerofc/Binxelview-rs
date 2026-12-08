// Differential-test helper: prints a checksum of the rendered pixel grid.
use binxelview::core::{preset::Preset, render};
use std::path::Path;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let data = std::fs::read(&a[1]).unwrap();
    let mut p = Preset::load_file(Path::new(&a[2])).unwrap();
    let horizontal = a[3] == "1";
    p.twiddle = a[4].parse().unwrap();
    let pos: i64 = a[5].parse().unwrap();
    let (gx, gy): (i32, i32) = (a[6].parse().unwrap(), a[7].parse().unwrap());
    p.apply_auto_strides();
    let g = render::render_grid(&data, &p, horizontal, pos, gx, gy, 1, 1, 0, 0);
    let mut h: u64 = 1469598103934665603;
    for v in &g.pixels {
        h ^= *v as u64;
        h = h.wrapping_mul(1099511628211);
    }
    println!("{} {} {:016x}", g.width, g.height, h);
}
