#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
//! NXT Vault: a small offline password manager for Windows.

mod core;
mod hello;
mod store;
mod tray;
mod update;
mod winstyle;
mod ui;

fn main() -> eframe::Result {
    // Already open (maybe in the tray)? That copy comes forward; this one stops here.
    if !winstyle::first_instance() { return Ok(()); }
    update::cleanup(); // the version an update replaced
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon-256.png")).ok();
    let mut vp = eframe::egui::ViewportBuilder::default()
        .with_title("NXT Vault")
        .with_inner_size([430.0, 720.0])
        .with_min_inner_size([360.0, 540.0])
        .with_decorations(false); // the NXT VAULT header is the title bar (ui.rs)
    if let Some(i) = icon { vp = vp.with_icon(std::sync::Arc::new(i)); }
    let opts = eframe::NativeOptions { viewport: vp, centered: true, ..Default::default() };
    eframe::run_native("NXT Vault", opts, Box::new(|cc| Ok(Box::new(ui::App::new(cc)))))
}
