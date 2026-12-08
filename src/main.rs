#![cfg_attr(all(not(debug_assertions), windows), windows_subsystem = "windows")]

mod app;

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();

    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/binxelview.png")).ok();
    let mut viewport = eframe::egui::ViewportBuilder::default()
        .with_title("Binxelview")
        .with_inner_size([1180.0, 760.0])
        .with_min_inner_size([760.0, 480.0])
        .with_drag_and_drop(true);
    if let Some(icon) = icon {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "Binxelview",
        options,
        Box::new(move |cc| Ok(Box::new(app::BinxelviewApp::new(cc, args)))),
    )
}
