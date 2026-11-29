//! System tray icon (Windows): Open, Quick search, Lock, Quit.
//! Elsewhere this is a no-op, and closing the window quits.

use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;

pub const NONE: u8 = 0;
pub const OPEN: u8 = 1;
pub const QUICK: u8 = 2;
pub const LOCK: u8 = 3;
pub const QUIT: u8 = 4;

#[cfg(windows)]
pub struct Tray { _icon: tray_icon::TrayIcon }
#[cfg(not(windows))]
pub struct Tray;

#[cfg(windows)]
pub fn create(ctx: eframe::egui::Context, signal: Arc<AtomicU8>) -> Option<Tray> {
    use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{MouseButton, TrayIconBuilder, TrayIconEvent};
    let png = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon-256.png")).ok()?;
    let icon = tray_icon::Icon::from_rgba(png.rgba, png.width, png.height).ok()?;
    let open = MenuItem::new("Open NXT Vault", true, None);
    let quick = MenuItem::new("Quick search    Ctrl+Shift+Space", true, None);
    let lock = MenuItem::new("Lock", true, None);
    let quit = MenuItem::new("Quit", true, None);
    let menu = Menu::new();
    menu.append_items(&[&open, &quick, &lock, &PredefinedMenuItem::separator(), &quit]).ok()?;
    let ids = [(open.id().clone(), OPEN), (quick.id().clone(), QUICK), (lock.id().clone(), LOCK), (quit.id().clone(), QUIT)];
    let (s1, c1) = (signal.clone(), ctx.clone());
    MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
        if let Some((_, v)) = ids.iter().find(|(id, _)| *id == e.id) {
            s1.store(*v, Ordering::SeqCst);
            if *v == OPEN || *v == QUICK { crate::winstyle::force_show(); }
            c1.request_repaint();
        }
    })));
    TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
        if let TrayIconEvent::DoubleClick { button: MouseButton::Left, .. } = e { signal.store(OPEN, Ordering::SeqCst); crate::winstyle::force_show(); ctx.request_repaint(); }
    }));
    let t = TrayIconBuilder::new().with_menu(Box::new(menu)).with_tooltip("NXT Vault").with_icon(icon).build().ok()?;
    Some(Tray { _icon: t })
}
#[cfg(not(windows))]
pub fn create(_: eframe::egui::Context, _: Arc<AtomicU8>) -> Option<Tray> { None }

pub fn take(signal: &AtomicU8) -> u8 { signal.swap(NONE, Ordering::SeqCst) }
