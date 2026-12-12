//! The interface. Drawn with egui in the nxt-ui palette and Rajdhani.
//! Repaints only on input, plus a slow timer while unlocked (auto-lock) and a 1 s
//! tick while a 2FA code is on screen, so an idle window costs next to nothing.

use crate::core::{self as c, FieldKind, GenOpts, Item, Key, Vault};
use crate::store;
use crate::{hello, tray, update};
use global_hotkey::{hotkey::{Code, HotKey, Modifiers}, GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU8};
use eframe::egui::{
    self, pos2, text::LayoutJob, vec2, Align, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId,
    Frame, Key as K, Layout, ViewportCommand, Margin, Pos2, Rect, Response, RichText, ScrollArea, Sense, Shape, Stroke, StrokeKind, TextEdit,
    TextFormat, Ui, Vec2,
};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

/* ----------------------------------------------------------------- palette */
const BG: Color32 = Color32::from_rgb(0x11, 0x14, 0x1e);
const HEAD: Color32 = Color32::from_rgb(0x17, 0x1d, 0x2c);
const RAISED: Color32 = Color32::from_rgb(0x18, 0x1e, 0x2d);
const FIELD: Color32 = Color32::from_rgb(0x0c, 0x0f, 0x18);
const LINE: Color32 = Color32::from_rgb(0x26, 0x2e, 0x40);
const LINE2: Color32 = Color32::from_rgb(0x1c, 0x22, 0x31);
const INK: Color32 = Color32::WHITE;
const INK2: Color32 = Color32::from_rgb(0xdf, 0xe6, 0xf0);
const INK3: Color32 = Color32::from_rgb(0x8a, 0x93, 0xa6);
const INK4: Color32 = Color32::from_rgb(0x6f, 0x7a, 0x8f);
const LBL: Color32 = Color32::from_rgb(0x9a, 0xa6, 0xba);
const CYAN: Color32 = Color32::from_rgb(0x34, 0xc9, 0xe8);
const CYAN_T: Color32 = Color32::from_rgb(0x8f, 0xe3, 0xf5);
const SEL_BG: Color32 = Color32::from_rgb(0x15, 0x2b, 0x38);
const SEL_SOFT: Color32 = Color32::from_rgb(0x14, 0x22, 0x2e);
const SEL_LINE: Color32 = Color32::from_rgb(0x2a, 0x86, 0x9c);
const GO_BG: Color32 = Color32::from_rgb(0x22, 0x33, 0x17);
const GO_LINE: Color32 = Color32::from_rgb(0x6a, 0x9c, 0x1d);
const GO_INK: Color32 = Color32::from_rgb(0xee, 0xf8, 0xdf);
const BAD: Color32 = Color32::from_rgb(0xf5, 0x55, 0x6d);
const BAD_BG: Color32 = Color32::from_rgb(0x2e, 0x17, 0x1f);
const BAD_LINE: Color32 = Color32::from_rgb(0x9e, 0x37, 0x4b);
const BAD_INK: Color32 = Color32::from_rgb(0xff, 0xd5, 0xdc);
const AMBER: Color32 = Color32::from_rgb(0xf5, 0xa5, 0x24);
const AMBER_T: Color32 = Color32::from_rgb(0xff, 0xc4, 0x6b);
const MINT: Color32 = Color32::from_rgb(0x34, 0xc9, 0x8a);
const GOOD: Color32 = Color32::from_rgb(0x84, 0xcc, 0x16);
const GOLD: Color32 = Color32::from_rgb(0xea, 0xb3, 0x08);
const TRACK: Color32 = Color32::from_rgb(0x22, 0x27, 0x33);
const R: u8 = 4;

fn score_col(s: usize) -> Color32 { match s { 0 | 1 => BAD, 2 => AMBER, 3 => MINT, _ => GOOD } }
fn bold() -> FontFamily { FontFamily::Name("bold".into()) }
fn semi() -> FontFamily { FontFamily::Name("semi".into()) }

/* ------------------------------------------------------------------- icons */
#[derive(Clone, Copy, PartialEq)]
enum Ic { Lock, Plus, Copy, Eye, EyeOff, Back, Chev, Star, StarFill, Edit, Trash, Dice, Search, Key, Grid, Heart, Sliders, Shield, Alert, Card, Wifi, Note, Ext, Check, Folder, Down, Up, Timer, ChevDown }

fn paint_icon(p: &egui::Painter, r: Rect, ic: Ic, col: Color32) {
    let s = r.width() / 24.0;
    let o = r.min;
    let pt = |x: f32, y: f32| o + vec2(x * s, y * s);
    let st = Stroke::new((1.9 * s).max(1.1), col);
    let line = |pts: &[(f32, f32)]| { p.add(Shape::line(pts.iter().map(|&(x, y)| pt(x, y)).collect(), st)); };
    let arc = |cx: f32, cy: f32, rad: f32, a0: f32, a1: f32| -> Vec<Pos2> {
        (0..=28).map(|i| { let a = a0 + (a1 - a0) * i as f32 / 28.0; pt(cx + rad * a.cos(), cy + rad * a.sin()) }).collect()
    };
    let rr = |x: f32, y: f32, w: f32, h: f32, rad: f32| {
        p.rect_stroke(Rect::from_min_size(pt(x, y), vec2(w * s, h * s)), CornerRadius::same((rad * s) as u8), st, StrokeKind::Middle);
    };
    let circ = |x: f32, y: f32, rad: f32| { p.circle_stroke(pt(x, y), rad * s, st); };
    let quad = |a: (f32, f32), ctl: (f32, f32), b: (f32, f32)| -> Vec<Pos2> {
        (0..=20).map(|i| { let t = i as f32 / 20.0; let u = 1.0 - t;
            pt(u * u * a.0 + 2.0 * u * t * ctl.0 + t * t * b.0, u * u * a.1 + 2.0 * u * t * ctl.1 + t * t * b.1) }).collect()
    };
    use std::f32::consts::PI;
    match ic {
        Ic::Lock => {
            rr(5.0, 11.0, 14.0, 10.0, 2.0);
            let mut v = vec![pt(8.0, 11.0), pt(8.0, 8.0)];
            v.extend(arc(12.0, 8.0, 4.0, PI, 2.0 * PI));
            v.push(pt(16.0, 11.0));
            p.add(Shape::line(v, st));
        }
        Ic::Plus => { line(&[(12.0, 5.0), (12.0, 19.0)]); line(&[(5.0, 12.0), (19.0, 12.0)]); }
        Ic::Copy => { rr(9.0, 9.0, 12.0, 12.0, 2.0); line(&[(6.0, 15.0), (4.5, 15.0), (3.0, 13.5), (3.0, 4.5), (4.5, 3.0), (13.5, 3.0), (15.0, 4.5), (15.0, 6.0)]); }
        Ic::Eye | Ic::EyeOff => {
            let mut v = quad((2.0, 12.0), (12.0, 2.5), (22.0, 12.0));
            v.extend(quad((22.0, 12.0), (12.0, 21.5), (2.0, 12.0)));
            p.add(Shape::closed_line(v, st));
            circ(12.0, 12.0, 3.0);
            if ic == Ic::EyeOff { line(&[(3.5, 3.5), (20.5, 20.5)]); }
        }
        Ic::Back => line(&[(15.0, 5.0), (8.0, 12.0), (15.0, 19.0)]),
        Ic::Chev => line(&[(9.0, 5.0), (16.0, 12.0), (9.0, 19.0)]),
        Ic::ChevDown => line(&[(5.0, 9.0), (12.0, 16.0), (19.0, 9.0)]),
        Ic::Star | Ic::StarFill => {
            let pts: Vec<Pos2> = (0..10).map(|i| { let a = -PI / 2.0 + i as f32 * PI / 5.0; let rad = if i % 2 == 0 { 9.5 } else { 4.2 }; pt(12.0 + rad * a.cos(), 12.6 + rad * a.sin()) }).collect();
            if ic == Ic::StarFill {
                let cpt = pt(12.0, 12.6);
                for i in 0..10 { p.add(Shape::convex_polygon(vec![cpt, pts[i], pts[(i + 1) % 10]], col, Stroke::NONE)); }
            }
            p.add(Shape::closed_line(pts, st));
        }
        Ic::Edit => { line(&[(4.0, 20.0), (5.0, 15.5), (16.5, 4.0), (20.0, 7.5), (8.5, 19.0), (4.0, 20.0)]); line(&[(13.5, 20.0), (20.0, 20.0)]); }
        Ic::Trash => { line(&[(4.0, 6.5), (20.0, 6.5)]); line(&[(9.0, 6.5), (9.0, 4.0), (15.0, 4.0), (15.0, 6.5)]); line(&[(6.0, 6.5), (7.0, 20.5), (17.0, 20.5), (18.0, 6.5)]); }
        Ic::Dice => { p.add(Shape::line(arc(12.0, 12.0, 8.0, -0.22 * PI, 1.62 * PI), st)); line(&[(19.8, 3.6), (19.8, 8.3), (15.1, 8.3)]); }
        Ic::Search => { circ(10.5, 10.5, 6.5); line(&[(15.3, 15.3), (20.5, 20.5)]); }
        Ic::Key => { circ(7.5, 15.5, 4.5); line(&[(10.7, 12.3), (20.5, 2.5)]); line(&[(16.5, 6.5), (19.5, 9.5)]); line(&[(14.0, 9.0), (16.0, 11.0)]); }
        Ic::Grid => { rr(3.5, 3.5, 7.0, 7.0, 1.0); rr(13.5, 3.5, 7.0, 7.0, 1.0); rr(3.5, 13.5, 7.0, 7.0, 1.0); rr(13.5, 13.5, 7.0, 7.0, 1.0); }
        Ic::Heart => {
            let mut v = vec![pt(12.0, 20.5)];
            v.extend(arc(8.0, 9.2, 4.6, 0.80 * PI, 1.93 * PI));
            v.push(pt(12.0, 8.6));
            v.extend(arc(16.0, 9.2, 4.6, 1.07 * PI, 2.20 * PI));
            p.add(Shape::closed_line(v, st));
        }
        Ic::Sliders => {
            line(&[(5.0, 4.0), (5.0, 20.0)]); line(&[(12.0, 4.0), (12.0, 20.0)]); line(&[(19.0, 4.0), (19.0, 20.0)]);
            line(&[(2.5, 14.0), (7.5, 14.0)]); line(&[(9.5, 8.0), (14.5, 8.0)]); line(&[(16.5, 16.0), (21.5, 16.0)]);
        }
        Ic::Shield => { line(&[(12.0, 2.5), (19.5, 5.4), (19.5, 11.7), (17.2, 16.8), (12.0, 21.5), (6.8, 16.8), (4.5, 11.7), (4.5, 5.4), (12.0, 2.5)]); line(&[(8.8, 12.0), (11.2, 14.3), (15.4, 9.9)]); }
        Ic::Alert => { line(&[(12.0, 3.5), (21.5, 20.0), (2.5, 20.0), (12.0, 3.5)]); line(&[(12.0, 9.5), (12.0, 14.0)]); p.circle_filled(pt(12.0, 17.2), 1.2 * s, col); }
        Ic::Card => { rr(2.5, 5.0, 19.0, 14.0, 2.0); line(&[(2.5, 10.0), (21.5, 10.0)]); line(&[(6.0, 15.0), (10.5, 15.0)]); }
        Ic::Wifi => {
            for rad in [5.0, 10.0, 15.0] { p.add(Shape::line(arc(12.0, 20.5, rad, -0.76 * PI, -0.24 * PI), st)); }
            p.circle_filled(pt(12.0, 20.0), 1.3 * s, col);
        }
        Ic::Note => { rr(4.5, 2.5, 15.0, 19.0, 2.0); line(&[(8.5, 8.5), (15.5, 8.5)]); line(&[(8.5, 12.5), (15.5, 12.5)]); line(&[(8.5, 16.5), (13.0, 16.5)]); }
        Ic::Ext => { line(&[(14.5, 3.5), (20.5, 3.5), (20.5, 9.5)]); line(&[(10.0, 14.0), (20.5, 3.5)]); line(&[(18.5, 13.5), (18.5, 20.5), (3.5, 20.5), (3.5, 5.5), (10.5, 5.5)]); }
        Ic::Check => line(&[(20.0, 6.5), (9.0, 17.5), (4.0, 12.5)]),
        Ic::Folder => line(&[(3.0, 19.0), (3.0, 5.0), (9.0, 5.0), (11.0, 7.5), (21.0, 7.5), (21.0, 19.0), (3.0, 19.0)]),
        Ic::Down => { line(&[(12.0, 3.5), (12.0, 15.0)]); line(&[(7.0, 10.0), (12.0, 15.0), (17.0, 10.0)]); line(&[(4.0, 20.5), (20.0, 20.5)]); }
        Ic::Up => { line(&[(12.0, 15.0), (12.0, 3.5)]); line(&[(7.0, 8.5), (12.0, 3.5), (17.0, 8.5)]); line(&[(4.0, 20.5), (20.0, 20.5)]); }
        Ic::Timer => { circ(12.0, 13.5, 7.5); line(&[(12.0, 9.5), (12.0, 13.5), (14.5, 16.0)]); line(&[(9.5, 2.5), (14.5, 2.5)]); }
    }
}
fn type_icon(kind: &str) -> Ic { match kind { "card" => Ic::Card, "wifi" => Ic::Wifi, "note" => Ic::Note, _ => Ic::Key } }

/* -------------------------------------------------------------- text bits */
fn caps(text: &str, size: f32, col: Color32) -> LayoutJob {
    let mut j = LayoutJob::default();
    j.append(&text.to_uppercase(), 0.0, TextFormat { font_id: FontId::new(size, bold()), color: col, extra_letter_spacing: size * 0.12, ..Default::default() });
    j
}
fn lbl(ui: &mut Ui, text: &str) { ui.label(caps(text, 11.5, LBL)); }
fn colored_pw(text: &str, size: f32) -> LayoutJob {
    let mut j = LayoutJob::default();
    for ch in text.chars() {
        let col = if ch.is_ascii_digit() { CYAN_T } else if ch.is_ascii_alphanumeric() || ch == ' ' { INK } else { AMBER_T };
        j.append(&ch.to_string(), 0.0, TextFormat { font_id: FontId::monospace(size), color: col, ..Default::default() });
    }
    j
}
fn phrase_job(text: &str, size: f32) -> LayoutJob {
    let mut j = LayoutJob::default();
    for ch in text.chars() {
        let col = if ch.is_ascii_digit() { CYAN_T } else if ch.is_alphabetic() { INK } else { AMBER_T };
        j.append(&ch.to_string(), 0.0, TextFormat { font_id: FontId::new(size, semi()), color: col, ..Default::default() });
    }
    j
}

/* ------------------------------------------------------------------ widgets */
#[derive(Clone, Copy, PartialEq)]
enum Bk { Plain, Go, Bad, Ghost, On }

fn button(ui: &mut Ui, text: &str, icon: Option<Ic>, kind: Bk, h: f32, full: bool) -> Response {
    let size = if h >= 40.0 { 15.0 } else if h >= 32.0 { 13.5 } else { 12.0 };
    let galley = ui.painter().layout_job(caps(text, size, Color32::PLACEHOLDER));
    let isz = if icon.is_some() { size + 3.0 } else { 0.0 };
    let gap = if icon.is_some() && !text.is_empty() { 7.0 } else { 0.0 };
    let w_content = galley.size().x + isz + gap;
    let w = if full { ui.available_width() } else { w_content + if text.is_empty() { 0.0 } else { h * 0.75 } }.max(h);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    let hov = resp.hovered();
    let (fill, line, ink) = match kind {
        Bk::Go => (GO_BG, GO_LINE, GO_INK),
        Bk::Bad => (BAD_BG, BAD_LINE, BAD_INK),
        Bk::Ghost => (Color32::TRANSPARENT, if hov { LINE } else { Color32::TRANSPARENT }, if hov { INK } else { INK3 }),
        Bk::On => (SEL_BG, SEL_LINE, CYAN_T),
        Bk::Plain => (RAISED, if hov { SEL_LINE } else { LINE }, if hov { INK } else { INK2 }),
    };
    let p = ui.painter();
    let fill = if hov && matches!(kind, Bk::Go | Bk::Bad) { fill.gamma_multiply(1.35) } else { fill };
    p.rect_filled(rect, CornerRadius::same(R), fill);
    p.rect_stroke(rect, CornerRadius::same(R), Stroke::new(1.0, line), StrokeKind::Inside);
    let mut x = rect.center().x - w_content / 2.0;
    if let Some(i) = icon {
        paint_icon(p, Rect::from_min_size(pos2(x, rect.center().y - isz / 2.0), vec2(isz, isz)), i, ink);
        x += isz + gap;
    }
    p.galley(pos2(x, rect.center().y - galley.size().y / 2.0), galley, ink);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}
fn ibtn(ui: &mut Ui, icon: Ic, tip: &str, col: Option<Color32>) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
    let hov = resp.hovered();
    if hov {
        ui.painter().rect_filled(rect, CornerRadius::same(R), RAISED);
        ui.painter().rect_stroke(rect, CornerRadius::same(R), Stroke::new(1.0, LINE), StrokeKind::Inside);
    }
    let c = col.unwrap_or(if hov { INK } else { INK3 });
    paint_icon(ui.painter(), Rect::from_center_size(rect.center(), vec2(18.0, 18.0)), icon, c);
    resp.on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand)
}
/// Puts text on the clipboard. On Windows it is marked so clipboard history (Win+V), cloud
/// clipboard sync and clipboard managers don't keep it: only the paste target ever sees it.
fn put_clip(text: &str) -> bool {
    let Ok(mut cb) = arboard::Clipboard::new() else { return false };
    #[cfg(windows)]
    { use arboard::SetExtWindows; cb.set().exclude_from_monitoring().text(text.to_string()).is_ok() }
    #[cfg(not(windows))]
    { cb.set_text(text.to_string()).is_ok() }
}

#[derive(Clone, Copy, PartialEq)]
enum Wb { Min, Max, Restore, Close }
/// Minimise / maximise / close, drawn in the app's style (the window has no Windows frame).
fn wbtn(ui: &mut Ui, kind: Wb) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::click());
    let hov = resp.hovered();
    let close = kind == Wb::Close;
    if hov {
        ui.painter().rect_filled(rect, CornerRadius::same(R), if close { BAD_BG } else { RAISED });
        ui.painter().rect_stroke(rect, CornerRadius::same(R), Stroke::new(1.0, if close { BAD_LINE } else { LINE }), StrokeKind::Inside);
    }
    let col = if hov { if close { BAD_INK } else { INK } } else { LBL };
    let st = Stroke::new(1.5, col);
    let c = rect.center();
    let p = ui.painter();
    match kind {
        Wb::Min => { p.line_segment([pos2(c.x - 5.5, c.y), pos2(c.x + 5.5, c.y)], st); }
        Wb::Max => { p.rect_stroke(Rect::from_center_size(c, vec2(10.0, 10.0)), CornerRadius::same(2), st, StrokeKind::Middle); }
        Wb::Restore => {
            p.rect_stroke(Rect::from_center_size(c + vec2(-1.5, 1.5), vec2(8.0, 8.0)), CornerRadius::same(2), st, StrokeKind::Middle);
            p.line_segment([pos2(c.x - 2.5, c.y - 5.0), pos2(c.x + 5.0, c.y - 5.0)], st);
            p.line_segment([pos2(c.x + 5.0, c.y - 5.0), pos2(c.x + 5.0, c.y + 2.5)], st);
        }
        Wb::Close => {
            p.line_segment([c + vec2(-5.0, -5.0), c + vec2(5.0, 5.0)], st);
            p.line_segment([c + vec2(5.0, -5.0), c + vec2(-5.0, 5.0)], st);
        }
    }
    let tip = match kind { Wb::Min => "Minimise", Wb::Max => "Maximise", Wb::Restore => "Restore", Wb::Close => "Close" };
    resp.on_hover_text(tip)
}
/// The lock dot: cyan when unlocked, grey when locked.
fn lock_dot(ui: &mut Ui, on: bool) {
    let (r, _) = ui.allocate_exact_size(vec2(6.0, 12.0), Sense::hover());
    ui.painter().circle_filled(r.center(), 3.0, if on { CYAN } else { INK4 });
}
/// Width taken by `window_buttons` (3 x 30 + spacing, + the hairline when asked).
const WB_W: f32 = 3.0 * 30.0 + 2.0 * 2.0;

fn chip(ui: &mut Ui, text: &str, on: bool) -> Response {
    let g = ui.painter().layout_job(caps(text, 11.5, Color32::PLACEHOLDER));
    let (rect, resp) = ui.allocate_exact_size(vec2(g.size().x + 20.0, 28.0), Sense::click());
    let hov = resp.hovered();
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(R), if on { SEL_BG } else { RAISED });
    p.rect_stroke(rect, CornerRadius::same(R), Stroke::new(1.0, if on { SEL_LINE } else { LINE }), StrokeKind::Inside);
    p.galley(rect.center() - g.size() / 2.0, g, if on { CYAN_T } else if hov { INK } else { INK3 });
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}
/// Joined toggle buttons. Returns the clicked index.
fn seg(ui: &mut Ui, opts: &[&str], sel: Option<usize>, full: bool) -> Option<usize> {
    let gs: Vec<_> = opts.iter().map(|o| ui.painter().layout_job(caps(o, 11.5, Color32::PLACEHOLDER))).collect();
    let h = 30.0;
    let widths: Vec<f32> = if full { vec![ui.available_width() / opts.len() as f32; opts.len()] } else { gs.iter().map(|g| g.size().x + 20.0).collect() };
    let total: f32 = widths.iter().sum();
    let (rect, _) = ui.allocate_exact_size(vec2(total, h), Sense::hover());
    let p = ui.painter().clone();
    p.rect_filled(rect, CornerRadius::same(R), RAISED);
    let mut out = None;
    let mut x = rect.min.x;
    for (i, g) in gs.into_iter().enumerate() {
        let r = Rect::from_min_size(pos2(x, rect.min.y), vec2(widths[i], h));
        let resp = ui.interact(r, ui.id().with(("seg", opts[i], i)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        let on = sel == Some(i);
        if on {
            let cr = CornerRadius { nw: if i == 0 { R } else { 0 }, sw: if i == 0 { R } else { 0 }, ne: if i == opts.len() - 1 { R } else { 0 }, se: if i == opts.len() - 1 { R } else { 0 } };
            p.rect_filled(r, cr, SEL_BG);
        }
        if i > 0 { p.line_segment([pos2(x, r.min.y), pos2(x, r.max.y)], Stroke::new(1.0, LINE)); }
        p.galley(r.center() - g.size() / 2.0, g, if on { CYAN_T } else if resp.hovered() { INK } else { INK3 });
        if resp.clicked() { out = Some(i); }
        x += widths[i];
    }
    p.rect_stroke(rect, CornerRadius::same(R), Stroke::new(1.0, LINE), StrokeKind::Inside);
    out
}
fn strength_bar(ui: &mut Ui, score: usize, extra: Option<String>) {
    ui.horizontal(|ui| {
        let lab = ui.painter().layout_job(caps(c::SLBL[score], 11.0, score_col(score)));
        let ex = extra.map(|e| ui.painter().layout_job(caps(&e, 10.5, INK4)));
        let reserve = lab.size().x + ex.as_ref().map(|e| e.size().x + 10.0).unwrap_or(0.0) + 12.0;
        let w = (ui.available_width() - reserve).max(40.0);
        let (rect, _) = ui.allocate_exact_size(vec2(w, 12.0), Sense::hover());
        let sw = (w - 4.0 * 3.0) / 5.0;
        for i in 0..5 {
            let r = Rect::from_min_size(pos2(rect.min.x + i as f32 * (sw + 3.0), rect.center().y - 2.0), vec2(sw, 4.0));
            ui.painter().rect_filled(r, CornerRadius::ZERO, if i <= score { score_col(score) } else { TRACK });
        }
        ui.label(lab);
        if let Some(e) = ex { ui.label(e); }
    });
}
fn input(ui: &mut Ui, text: &mut String, hint: &str, password: bool, mono: bool, id: &str) -> Response {
    let font = if mono { FontId::monospace(15.0) } else { FontId::new(17.0, semi()) };
    let te = TextEdit::singleline(text)
        .id(egui::Id::new(id))
        .hint_text(RichText::new(hint).color(INK4).font(FontId::new(16.0, semi())))
        .password(password)
        .font(font)
        .text_color(INK)
        .desired_width(ui.available_width())
        .margin(Margin::symmetric(10, 8))
        .background_color(FIELD);
    ui.add(te)
}
fn card_frame() -> Frame { Frame::new().fill(FIELD).stroke(Stroke::new(1.0, LINE2)).corner_radius(CornerRadius::same(R)).inner_margin(Margin { left: 12, right: 6, top: 8, bottom: 8 }) }
fn group_frame() -> Frame { Frame::new().fill(Color32::from_rgb(0x14, 0x18, 0x24)).stroke(Stroke::new(1.0, LINE2)).corner_radius(CornerRadius::same(R)).inner_margin(Margin::same(0)) }

/* -------------------------------------------------------------------- state */
#[derive(Clone, Copy, PartialEq)]
enum Tab { Vault, Gen, Health, Settings }

struct Session { key: Key, salt: Vec<u8>, iter: u32, vault: Vault, loaded_saved: Option<String> }

#[derive(Clone)]
struct Draft { id: Option<String>, item: Item, show: HashSet<String> }

enum Dlg {
    Confirm { title: String, text: String, ok: String, bad: bool, act: Act },
    SetPin { master: String, pin: String, pin2: String, err: String },
    Master { cur: String, new: String, new2: String, err: String },
    Wipe { typed: String, err: String },
    TextImport { text: String, skip: HashSet<String> },
    SavePreset { name: String },
}
#[derive(Clone)]
enum Act { Delete(String), ExportCsv, Restore(PathBuf), Wipe, TurnOffPin }

enum Job {
    Unlocked(Session),
    Wrong(String),
    PinGone(String),
    PinSet(Result<(), String>),
    MasterChanged(Result<(Key, Vec<u8>), String>),
    HelloOn(Result<(), String>),
    Breach(Result<BTreeMap<String, u64>, String>),
}

pub struct App {
    cfg: store::Config,
    words: Vec<&'static str>,
    sess: Option<Session>,
    // lock screen
    pw: String, pw2: String, pin: String, show_pw: bool, use_pw: bool, note: String, note_err: bool,
    job: Option<(String, Receiver<Job>)>,
    // main
    tab: Tab, cat: String, q: String, sel: Option<String>, detail: bool, edit: Option<Draft>, reveal: HashSet<String>,
    gopts: GenOpts, gen_out: String, gen_hist: Vec<String>, gen_count: usize, gen_batch: Vec<String>,
    dlg: Option<Dlg>,
    toast: Option<(String, bool, Instant)>,
    last_input: Instant,
    clip_token: Arc<AtomicU64>,
    focus_search: bool,
    blocked: Option<String>,
    hotkey: Option<GlobalHotKeyManager>,
    hk_flag: Arc<AtomicBool>,
    tray: Option<tray::Tray>,
    tray_sig: Arc<AtomicU8>,
    quick: bool,
    allow_close: bool,
    ctx: egui::Context,
    breach: Option<BTreeMap<String, u64>>,
    hist_open: bool,
    hist_reveal: HashSet<usize>,
    styled: bool,
    /// (vault file, its salt) for the lock screen, so it reads the file once, not every frame
    salt_cache: Option<(PathBuf, String)>,
    /// (checked at, days since the last backup; None = never), refreshed every minute
    backup_cache: Option<(Instant, Option<u64>)>,
    /// Put the cursor in the PIN box on the next frame (once: asking every frame keeps the
    /// app redrawing nonstop while the window doesn't have focus, e.g. hidden in the tray).
    pin_focus: bool,
    /// A newer version, once a check found one.
    update: Option<update::Release>,
    /// Result of the last check or install attempt, for Settings.
    upd_note: Option<(String, bool)>,
    upd_rx: Option<std::sync::mpsc::Receiver<Upd>>,
    upd_installing: bool,
    upd_auto_at: Instant,
}

enum Upd { Checked(Result<Option<update::Release>, String>, bool), Installed(Result<PathBuf, String>) }

fn unix_now() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) }

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        setup_style(&cc.egui_ctx);
        let mut a = App {
            cfg: store::load_config(), words: c::words(), sess: None,
            pw: String::new(), pw2: String::new(), pin: String::new(), show_pw: false, use_pw: false, note: String::new(), note_err: false, job: None,
            tab: Tab::Vault, cat: "all".into(), q: String::new(), sel: None, detail: false, edit: None, reveal: HashSet::new(),
            gopts: GenOpts::default(), gen_out: String::new(), gen_hist: vec![], gen_count: 1, gen_batch: vec![], dlg: None, toast: None,
            last_input: Instant::now(), clip_token: Arc::new(AtomicU64::new(0)), focus_search: false, blocked: None,
            hotkey: None, hk_flag: Arc::new(AtomicBool::new(false)), tray: None, tray_sig: Arc::new(AtomicU8::new(0)), quick: false, allow_close: false,
            ctx: cc.egui_ctx.clone(), breach: None, hist_open: false, hist_reveal: HashSet::new(), styled: false, salt_cache: None, backup_cache: None, pin_focus: true, update: None, upd_note: None, upd_rx: None, upd_installing: false, upd_auto_at: Instant::now() - Duration::from_secs(7200),
        };
        a.gen_out = c::generate(&a.gopts, &a.words);
        crate::winstyle::set_ctx(&a.ctx);
        a.setup_background();
        a
    }
    fn path(&self) -> PathBuf { self.cfg.path() }
    fn vault_exists(&self) -> bool { self.path().exists() }
    fn flash(&mut self, t: &str, bad: bool) { self.toast = Some((t.to_uppercase(), bad, Instant::now())); }

    /* ------------------------------------------------- hotkey, tray, window */
    fn setup_background(&mut self) {
        if !self.cfg.quick {
            if let Some(m) = self.hotkey.take() { let _ = m.unregister(HotKey::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::Space)); }
            self.tray = None;
            return;
        }
        if self.hotkey.is_none() {
            if let Ok(m) = GlobalHotKeyManager::new() {
                if m.register(HotKey::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::Space)).is_ok() {
                    let (flag, ctx) = (self.hk_flag.clone(), self.ctx.clone());
                    GlobalHotKeyEvent::set_event_handler(Some(move |e: GlobalHotKeyEvent| {
                        if e.state == HotKeyState::Pressed { flag.store(true, Ordering::SeqCst); crate::winstyle::force_show(); ctx.request_repaint(); }
                    }));
                    self.hotkey = Some(m);
                }
            }
        }
        if self.tray.is_none() { self.tray = tray::create(self.ctx.clone(), self.tray_sig.clone()); }
    }
    /// Closing the window hides it to the tray (only when there is a tray to come back from).
    fn in_tray(&self) -> bool { self.cfg.quick && self.tray.is_some() }
    fn show_window(&mut self) {
        self.ctx.send_viewport_cmd(ViewportCommand::Visible(true));
        self.ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
        self.ctx.send_viewport_cmd(ViewportCommand::Focus);
    }
    fn show_quick(&mut self) {
        self.show_window();
        if self.edit.is_some() || self.dlg.is_some() { return; }
        self.quick = true; self.tab = Tab::Vault; self.detail = false; self.q.clear(); self.cat = "all".into(); self.sel = None; self.focus_search = true;
    }
    fn hide_window(&mut self) {
        self.quick = false;
        if self.in_tray() { self.ctx.send_viewport_cmd(ViewportCommand::Visible(false)); } else { self.ctx.send_viewport_cmd(ViewportCommand::Minimized(true)); }
    }
    fn quick_copy(&mut self) {
        let l = self.filtered();
        let Some(it) = self.sel.as_ref().and_then(|id| l.iter().find(|x| &x.id == id)).or(l.first()).cloned() else { return };
        let Some(k) = c::pw_field(&it.kind) else { return self.flash("THAT ITEM HAS NO PASSWORD", true) };
        let Some(v) = it.f.get(k).cloned() else { return self.flash("THAT ITEM HAS NO PASSWORD", true) };
        self.copy(&if k == "number" { c::digits(&v) } else { v }, &format!("{} · {}", if k == "number" { "CARD NUMBER" } else { "PASSWORD" }, it.name));
        self.hide_window();
    }
    /* ------------------------------------------------- borderless window */
    /// Makes `rect` move the window: drag to move, double-click to maximise or restore.
    /// Call before the widgets on top of it, so they still get their clicks.
    fn title_drag(&self, ui: &mut Ui, rect: Rect) {
        let r = ui.interact(rect, egui::Id::new("title-drag"), Sense::click_and_drag());
        if r.drag_started_by(egui::PointerButton::Primary) { self.ctx.send_viewport_cmd(ViewportCommand::StartDrag); }
        if r.double_clicked() { let m = self.ctx.input(|i| i.viewport().maximized.unwrap_or(false)); self.ctx.send_viewport_cmd(ViewportCommand::Maximized(!m)); }
    }
    /// Minimise, maximise / restore and close, for a right-to-left layout.
    fn window_buttons(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.x = 2.0;
        let maxed = self.ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        if wbtn(ui, Wb::Close).clicked() { self.ctx.send_viewport_cmd(ViewportCommand::Close); }
        if wbtn(ui, if maxed { Wb::Restore } else { Wb::Max }).clicked() { self.ctx.send_viewport_cmd(ViewportCommand::Maximized(!maxed)); }
        if wbtn(ui, Wb::Min).clicked() { self.ctx.send_viewport_cmd(ViewportCommand::Minimized(true)); }
    }
    /// Without a Windows frame the edges don't resize on their own: do it here.
    fn edge_resize(&self, ctx: &egui::Context) {
        use egui::viewport::ResizeDirection as D;
        if ctx.input(|i| i.viewport().maximized.unwrap_or(false) || i.viewport().fullscreen.unwrap_or(false)) { return; }
        let Some(p) = ctx.input(|i| i.pointer.latest_pos()) else { return };
        let r = ctx.content_rect();
        let (e, k) = (5.0, 12.0); // edge grip, corner grip
        let (l, rt, t, b) = (p.x - r.left() < e, r.right() - p.x < e, p.y - r.top() < e, r.bottom() - p.y < e);
        let (lc, rc, tc, bc) = (p.x - r.left() < k, r.right() - p.x < k, p.y - r.top() < k, r.bottom() - p.y < k);
        let dir = if (t && lc) || (l && tc) { Some(D::NorthWest) } else if (t && rc) || (rt && tc) { Some(D::NorthEast) }
            else if (b && lc) || (l && bc) { Some(D::SouthWest) } else if (b && rc) || (rt && bc) { Some(D::SouthEast) }
            else if t { Some(D::North) } else if b { Some(D::South) } else if l { Some(D::West) } else if rt { Some(D::East) } else { None };
        let Some(dir) = dir else { return };
        ctx.set_cursor_icon(match dir {
            D::North | D::South => egui::CursorIcon::ResizeVertical, D::East | D::West => egui::CursorIcon::ResizeHorizontal,
            D::NorthWest | D::SouthEast => egui::CursorIcon::ResizeNwSe, D::NorthEast | D::SouthWest => egui::CursorIcon::ResizeNeSw,
        });
        if ctx.input(|i| i.pointer.primary_pressed()) { ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir)); }
    }

    /* ----------------------------------------- PIN / Hello belong to one vault */
    /// Salt of the vault in use: the open session's, or the file's while locked.
    fn cur_salt(&mut self) -> Option<String> {
        if let Some(s) = &self.sess { return Some(c::b64(&s.salt)); }
        let p = self.path();
        if self.salt_cache.as_ref().map(|(cp, _)| cp != &p).unwrap_or(true) {
            self.salt_cache = store::read_blob(&p).ok().flatten().map(|b| (p, b.kdf.salt));
        }
        self.salt_cache.as_ref().map(|(_, s)| s.clone())
    }
    /// This PC's PIN, if it was set up for the vault in use. Opening another vault file leaves it
    /// alone, so switching back brings the PIN back.
    fn pin_here(&mut self) -> Option<c::PinWrap> { let s = self.cur_salt()?; store::read_pin().filter(|w| w.vsalt == s) }
    fn hello_here(&mut self) -> bool { let Some(s) = self.cur_salt() else { return false }; store::read_hello().map(|w| w.vsalt == s).unwrap_or(false) }

    /* ---------------------------------------------------------------- updates */
    /// Looks for a new version in the background. `auto` = the daily check: quiet on failure.
    fn check_update(&mut self, auto: bool) {
        if self.upd_rx.is_some() { return; }
        let (tx, rx) = channel();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || { let _ = tx.send(Upd::Checked(update::check(), auto)); ctx.request_repaint(); });
        self.upd_rx = Some(rx);
        if !auto { self.upd_note = Some(("Checking…".into(), false)); }
    }
    fn install_update(&mut self) {
        let Some(r) = self.update.clone() else { return };
        if self.upd_rx.is_some() { return; }
        let (tx, rx) = channel();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || { let _ = tx.send(Upd::Installed(update::install(&r))); ctx.request_repaint(); });
        self.upd_rx = Some(rx); self.upd_installing = true;
        self.upd_note = Some((format!("Downloading {}…", self.update.as_ref().map(|u| u.version.as_str()).unwrap_or("")), false));
    }
    fn poll_update(&mut self, ctx: &egui::Context) {
        // the daily check: due once a day, looked at hourly so a PC that stays on still gets it
        if self.cfg.auto_update && self.upd_rx.is_none() && self.update.is_none() && self.upd_auto_at.elapsed() > Duration::from_secs(3600) {
            self.upd_auto_at = Instant::now();
            if self.cfg.update_checked.map(|t| unix_now().saturating_sub(t) > 86_400).unwrap_or(true) { self.check_update(true); }
        }
        let Some(rx) = &self.upd_rx else { return };
        let Ok(m) = rx.try_recv() else { return };
        self.upd_rx = None;
        match m {
            Upd::Checked(r, auto) => match r {
                Ok(found) => {
                    self.cfg.update_checked = Some(unix_now()); store::save_config(&self.cfg);
                    self.upd_note = if found.is_none() { Some(("Up to date".into(), false)) } else { None };
                    self.update = found;
                }
                Err(e) => if !auto { self.upd_note = Some((e, true)); },
            },
            Upd::Installed(r) => { self.upd_installing = false; match r {
                Ok(exe) => match std::process::Command::new(&exe).arg("--updated").spawn() {
                    Ok(_) => { self.lock(""); self.allow_close = true; ctx.send_viewport_cmd(ViewportCommand::Close); }
                    Err(e) => self.upd_note = Some((format!("UPDATED · RESTART NXT VAULT TO FINISH ({e})"), true)),
                },
                Err(e) => self.upd_note = Some((e, true)),
            } }
        }
    }

    /* ------------------------------------------------------- backup reminder */
    /// Days since the vault was last backed up, automatically or by hand. None = never.
    fn backup_days(&mut self) -> Option<u64> {
        if let Some((at, d)) = self.backup_cache { if at.elapsed() < Duration::from_secs(60) { return d; } }
        let now = std::time::SystemTime::now();
        let auto = self.cfg.backup_dir.as_ref().and_then(|d| store::newest_auto_backup(d, &self.path()))
            .and_then(|t| now.duration_since(t).ok()).map(|d| d.as_secs());
        let manual = self.cfg.last_manual_backup.and_then(|t| now.duration_since(std::time::UNIX_EPOCH).ok().map(|n| n.as_secs().saturating_sub(t)));
        let secs = match (auto, manual) { (Some(a), Some(m)) => Some(a.min(m)), (a, m) => a.or(m) };
        let days = secs.map(|s| s / 86_400);
        self.backup_cache = Some((Instant::now(), days));
        days
    }
    /// True when there are items and no backup in the last 30 days.
    fn backup_overdue(&mut self) -> bool { !self.items().is_empty() && self.backup_days().map(|d| d >= 30).unwrap_or(true) }
    fn choose_backup_folder(&mut self) {
        let Some(d) = rfd::FileDialog::new().pick_folder() else { return };
        self.cfg.backup_dir = Some(d); store::save_config(&self.cfg); self.backup_cache = None;
        if let Ok(Some(b)) = store::read_blob(&self.path()) { self.auto_backup(&b); }
        self.flash("AUTOMATIC BACKUPS ON", false);
    }

    /// Weak / reused / old from the health check, plus breached from the last breach check.
    fn all_flags(&self) -> BTreeMap<String, Vec<&'static str>> {
        let mut f = c::health(self.items()).flags;
        if let Some(b) = &self.breach { for (id, n) in b { if *n > 0 { f.entry(id.clone()).or_default().insert(0, "breached"); } } }
        f
    }

    fn lock(&mut self, note: &str) {
        self.sess = None; self.edit = None; self.dlg = None; self.detail = false; self.sel = None; self.reveal.clear();
        self.gen_hist.clear(); self.gen_batch.clear(); self.pw.clear(); self.pw2.clear(); self.pin.clear(); self.use_pw = false; self.blocked = None; self.pin_focus = true;
        self.note = note.into(); self.note_err = false; self.tab = Tab::Vault; self.q.clear();
        self.breach = None; self.hist_open = false; self.hist_reveal.clear(); self.salt_cache = None;
    }

    /* ---------------------------------------------------------- persistence */
    fn persist(&mut self) {
        let path = self.path();
        let Some(s) = self.sess.as_mut() else { return };
        // Another PC (or the web app) may have saved since we loaded: merge instead of overwriting.
        if let Ok(Some(disk)) = store::read_blob(&path) {
            if disk.saved != s.loaded_saved {
                if c::unb64(&disk.kdf.salt).as_deref() == Some(&s.salt[..]) {
                    if let Some(other) = c::open_with_key(&s.key, &disk) {
                        s.vault.merge(&other);
                        self.toast = Some(("MERGED CHANGES FROM ANOTHER COPY".into(), false, Instant::now()));
                    }
                } else {
                    self.blocked = Some("THE VAULT FILE WAS CHANGED WITH A DIFFERENT MASTER PASSWORD. LOCK AND UNLOCK TO LOAD IT. YOUR LAST CHANGE WAS NOT SAVED.".into());
                    return;
                }
            }
        }
        let blob = c::seal(&s.key, &s.salt, s.iter, &s.vault);
        match store::write_blob(&path, &blob) {
            Ok(()) => { s.loaded_saved = blob.saved.clone(); self.auto_backup(&blob); }
            Err(e) => self.toast = Some((e, true, Instant::now())),
        }
    }
    fn auto_backup(&mut self, blob: &c::Blob) {
        if let Some(dir) = self.cfg.backup_dir.clone() {
            match store::auto_backup(&dir, &self.path(), blob, 10) {
                Ok(true) => self.backup_cache = None,
                Ok(false) => {}
                Err(e) => self.toast = Some((e, true, Instant::now())),
            }
        }
    }

    /* ------------------------------------------------------------ clipboard */
    fn copy(&mut self, text: &str, what: &str) {
        let ok = put_clip(text);
        if !ok { return self.flash("COPY FAILED", true); }
        let secs = self.sess.as_ref().map(|s| s.vault.settings.clip).unwrap_or(30);
        self.flash(&if secs > 0 { format!("COPIED {what} · CLEARS IN {secs}S") } else { format!("COPIED {what}") }, false);
        if secs > 0 {
            let tok = self.clip_token.fetch_add(1, Ordering::SeqCst) + 1;
            let token = self.clip_token.clone();
            let copied = text.to_string();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(secs as u64));
                if token.load(Ordering::SeqCst) != tok { return; }
                if let Ok(mut cb) = arboard::Clipboard::new() {
                    if cb.get_text().map(|t| t == copied).unwrap_or(false) { drop(cb); put_clip(""); }
                }
            });
        }
    }

    /* ----------------------------------------------------------- background */
    fn start_job(&mut self, label: &str, f: impl FnOnce() -> Job + Send + 'static) {
        let (tx, rx) = channel();
        std::thread::spawn(move || { let _ = tx.send(f()); });
        self.job = Some((label.into(), rx));
    }
    fn poll_job(&mut self, ctx: &egui::Context) {
        let Some((_, rx)) = &self.job else { return };
        match rx.try_recv() {
            Ok(j) => {
                self.job = None;
                match j {
                    Job::Unlocked(s) => {
                        if let Some(mut w) = store::read_pin() { if w.tries > 0 { w.tries = 0; store::write_pin(&w); } }
                        self.sess = Some(s); self.pw.clear(); self.pw2.clear(); self.pin.clear(); self.note.clear();
                        self.use_pw = false; self.last_input = Instant::now(); self.tab = Tab::Vault; self.cat = "all".into();
                        if self.quick { self.focus_search = true; }
                        if let Ok(Some(b)) = store::read_blob(&self.path()) { self.auto_backup(&b); }
                    }
                    Job::Wrong(m) => { self.note = m; self.note_err = true; self.pin.clear(); self.pw.clear(); self.pin_focus = true; }
                    Job::PinGone(m) => { self.note = m; self.note_err = true; self.pin.clear(); self.use_pw = true; }
                    Job::PinSet(r) => match r {
                        Ok(()) => { self.dlg = None; self.flash("PIN SET · WORKS ON THIS PC ONLY", false); }
                        Err(e) => if let Some(Dlg::SetPin { err, .. }) = &mut self.dlg { *err = e },
                    },
                    Job::HelloOn(r) => match r {
                        Ok(()) => self.flash("WINDOWS HELLO IS ON FOR THIS PC", false),
                        Err(e) => self.flash(&e, true),
                    },
                    Job::Breach(r) => match r {
                        Ok(m) => { let n = m.values().filter(|c| **c > 0).count(); self.breach = Some(m); self.flash(&if n == 0 { "NO PASSWORDS FOUND IN KNOWN BREACHES".to_string() } else { format!("{n} FOUND IN KNOWN BREACHES · CHANGE THEM") }, n > 0); }
                        Err(e) => self.flash(&e, true),
                    },
                    Job::MasterChanged(r) => match r {
                        Ok((key, salt)) => {
                            if let Some(s) = self.sess.as_mut() { s.key = key; s.salt = salt; s.iter = c::ITER; }
                            let had = store::read_pin().is_some();
                            store::clear_pin(); store::clear_hello();
                            self.persist(); self.dlg = None;
                            self.flash(if had { "MASTER PASSWORD CHANGED · SET YOUR PIN AGAIN" } else { "MASTER PASSWORD CHANGED · SAVE A NEW BACKUP" }, false);
                        }
                        Err(e) => if let Some(Dlg::Master { err, .. }) = &mut self.dlg { *err = e },
                    },
                }
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(80)),
            Err(_) => self.job = None,
        }
    }
    fn busy(&self) -> bool { self.job.is_some() }

    fn submit_master(&mut self) {
        if self.busy() { return; }
        let path = self.path();
        let blob = match store::read_blob(&path) { Ok(b) => b, Err(e) => { self.note = e; self.note_err = true; return; } };
        let pw = self.pw.clone();
        match blob {
            Some(b) => {
                if pw.is_empty() { self.note = "ENTER YOUR MASTER PASSWORD".into(); self.note_err = true; return; }
                if !b.valid() { self.note = "THAT FILE IS NOT AN NXT VAULT".into(); self.note_err = true; return; }
                self.start_job("UNLOCKING", move || match c::open_with_password(&pw, &b) {
                    Some((key, salt, mut vault)) => { if vault.v == 0 { vault.v = 1; } Job::Unlocked(Session { key, salt, iter: b.kdf.iter, vault, loaded_saved: b.saved.clone() }) }
                    None => Job::Wrong("WRONG PASSWORD".into()),
                });
            }
            None => {
                if pw.chars().count() < 10 { self.note = "USE AT LEAST 10 CHARACTERS".into(); self.note_err = true; return; }
                if c::strength(&pw) < 2 { self.note = "TOO EASY TO GUESS · ADD MORE WORDS".into(); self.note_err = true; return; }
                if pw != self.pw2 { self.note = "THE TWO PASSWORDS DO NOT MATCH".into(); self.note_err = true; return; }
                self.start_job("CREATING", move || {
                    let salt = c::rand_bytes::<16>().to_vec();
                    let key = c::derive(pw.as_bytes(), &salt, c::ITER);
                    let vault = Vault::new();
                    let blob = c::seal(&key, &salt, c::ITER, &vault);
                    match store::write_blob(&path, &blob) {
                        Ok(()) => Job::Unlocked(Session { key, salt, iter: c::ITER, vault, loaded_saved: blob.saved }),
                        Err(e) => Job::Wrong(e),
                    }
                });
            }
        }
    }
    fn submit_pin(&mut self) {
        if self.busy() { return; }
        let pin = self.pin.clone();
        if !(4..=8).contains(&pin.len()) { self.note = "ENTER YOUR PIN".into(); self.note_err = true; return; }
        let path = self.path();
        self.start_job("UNLOCKING", move || {
            let Some(mut w) = store::read_pin() else { return Job::PinGone("USE YOUR MASTER PASSWORD".into()) };
            let blob = match store::read_blob(&path) { Ok(Some(b)) => b, _ => return Job::PinGone("VAULT FILE NOT FOUND".into()) };
            if blob.kdf.salt != w.vsalt { store::clear_pin(); return Job::PinGone("VAULT CHANGED · USE YOUR MASTER PASSWORD".into()); }
            match c::unwrap_pin(&w, &pin).and_then(|k| c::open_with_key(&k, &blob).map(|v| (k, v))) {
                Some((key, vault)) => Job::Unlocked(Session { key, salt: c::unb64(&blob.kdf.salt).unwrap_or_default(), iter: blob.kdf.iter, vault, loaded_saved: blob.saved.clone() }),
                None => {
                    w.tries += 1;
                    if w.tries >= c::PIN_TRIES { store::clear_pin(); return Job::PinGone("TOO MANY TRIES · PIN REMOVED, USE YOUR MASTER PASSWORD".into()); }
                    store::write_pin(&w);
                    let left = c::PIN_TRIES - w.tries;
                    Job::Wrong(format!("WRONG PIN · {left} {} LEFT", if left == 1 { "TRY" } else { "TRIES" }))
                }
            }
        });
    }

    fn submit_hello(&mut self) {
        if self.busy() { return; }
        let path = self.path();
        self.start_job("WAITING FOR WINDOWS HELLO", move || {
            let Some(w) = store::read_hello() else { return Job::PinGone("USE YOUR MASTER PASSWORD".into()) };
            let blob = match store::read_blob(&path) { Ok(Some(b)) => b, _ => return Job::Wrong("VAULT FILE NOT FOUND".into()) };
            if blob.kdf.salt != w.vsalt { store::clear_hello(); return Job::PinGone("VAULT CHANGED · USE YOUR MASTER PASSWORD".into()); }
            let Some(ch) = c::unb64(&w.challenge) else { return Job::Wrong("WINDOWS HELLO DATA IS DAMAGED".into()) };
            match hello::sign(&ch) {
                Ok(sig) => match c::hello_unwrap(&w, &sig).and_then(|k| c::open_with_key(&k, &blob).map(|v| (k, v))) {
                    Some((key, vault)) => Job::Unlocked(Session { key, salt: c::unb64(&blob.kdf.salt).unwrap_or_default(), iter: blob.kdf.iter, vault, loaded_saved: blob.saved.clone() }),
                    None => { store::clear_hello(); Job::PinGone("WINDOWS HELLO KEY CHANGED · USE YOUR MASTER PASSWORD, THEN TURN IT ON AGAIN".into()) }
                },
                Err(e) => Job::Wrong(e),
            }
        });
    }
    fn enable_hello(&mut self) {
        let Some(s) = self.sess.as_ref() else { return };
        let (key, salt) = (s.key.clone(), s.salt.clone());
        self.start_job("WAITING FOR WINDOWS HELLO", move || {
            let challenge = c::rand_bytes::<32>();
            match hello::create_and_sign(&challenge) {
                Ok(sig) => { store::write_hello(&c::hello_wrap(&key, &salt, &challenge, &sig)); Job::HelloOn(Ok(())) }
                Err(e) => Job::HelloOn(Err(e)),
            }
        });
    }
    fn check_breaches(&mut self) {
        let list: Vec<(String, String)> = self.items().iter().filter_map(|it| it.f.get("password").filter(|p| !p.is_empty()).map(|p| (it.id.clone(), p.clone()))).collect();
        self.start_job("CHECKING", move || {
            let base = std::env::var("NXT_HIBP_URL").unwrap_or_else(|_| "https://api.pwnedpasswords.com".into());
            let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(20))).build().into();
            let mut cache: BTreeMap<String, String> = BTreeMap::new();
            let mut out = BTreeMap::new();
            for (id, pw) in list {
                let (pre, suf) = c::pwned_parts(&pw);
                if !cache.contains_key(&pre) {
                    let body = agent.get(&format!("{base}/range/{pre}")).header("Add-Padding", "true").header("User-Agent", "NXT-Vault")
                        .call().map_err(|_| "COULDN'T REACH THE BREACH SERVICE · CHECK YOUR INTERNET".to_string())
                        .and_then(|mut r| r.body_mut().read_to_string().map_err(|_| "BREACH SERVICE GAVE A BAD ANSWER".to_string()));
                    match body { Ok(b) => { cache.insert(pre.clone(), b); } Err(e) => return Job::Breach(Err(e)) }
                }
                out.insert(id, c::pwned_count(&cache[&pre], &suf));
            }
            Job::Breach(Ok(out))
        });
    }

    fn items(&self) -> &[Item] { self.sess.as_ref().map(|s| &s.vault.items[..]).unwrap_or(&[]) }
    fn item(&self, id: &str) -> Option<&Item> { self.items().iter().find(|i| i.id == id) }
    fn filtered(&self) -> Vec<Item> {
        let q = self.q.trim().to_lowercase();
        let mut v: Vec<Item> = self.items().iter().filter(|it| match self.cat.as_str() { "all" => true, "fav" => it.fav, k => it.kind == k })
            .filter(|it| q.is_empty() || [&it.name, &it.notes].iter().any(|s| s.to_lowercase().contains(&q))
                || ["username", "url", "ssid", "holder"].iter().any(|k| it.f.get(*k).map(|s| s.to_lowercase().contains(&q)).unwrap_or(false)))
            .cloned().collect();
        v.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        v
    }
}

fn setup_style(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert("r500".into(), Arc::new(FontData::from_static(include_bytes!("../assets/rajdhani-500.ttf"))));
    fonts.font_data.insert("r600".into(), Arc::new(FontData::from_static(include_bytes!("../assets/rajdhani-600.ttf"))));
    fonts.font_data.insert("r700".into(), Arc::new(FontData::from_static(include_bytes!("../assets/rajdhani-700.ttf"))));
    let fallback = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let fam = |first: &str| { let mut v = vec![first.to_string()]; v.extend(fallback.iter().cloned()); v };
    fonts.families.insert(FontFamily::Proportional, fam("r500"));
    fonts.families.insert(semi(), fam("r600"));
    fonts.families.insert(bold(), fam("r700"));
    ctx.set_fonts(fonts);
    ctx.set_theme(egui::Theme::Dark);
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG; v.window_fill = BG; v.extreme_bg_color = FIELD; v.faint_bg_color = RAISED;
    v.override_text_color = Some(INK2);
    v.selection.bg_fill = Color32::from_rgba_unmultiplied(52, 201, 232, 60);
    v.selection.stroke = Stroke::new(1.0, CYAN);
    v.text_cursor.stroke = Stroke::new(2.0, CYAN);
    v.window_stroke = Stroke::new(1.0, LINE);
    v.window_corner_radius = CornerRadius::same(6);
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open, &mut v.widgets.noninteractive] {
        w.corner_radius = CornerRadius::same(R);
    }
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, LINE);
    v.widgets.inactive.bg_fill = TRACK;
    v.widgets.inactive.weak_bg_fill = RAISED;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, SEL_LINE);
    v.widgets.hovered.bg_fill = CYAN_T;
    v.widgets.active.bg_stroke = Stroke::new(1.0, CYAN);
    v.widgets.active.bg_fill = CYAN;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE2);
    v.slider_trailing_fill = true;
    ctx.set_visuals_of(egui::Theme::Dark, v);
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = vec2(8.0, 8.0);
        s.spacing.slider_rail_height = 4.0;
        s.spacing.scroll = egui::style::ScrollStyle::solid();
        s.spacing.scroll.bar_width = 6.0;
        s.spacing.scroll.bar_inner_margin = 6.0;
        s.interaction.selectable_labels = false;
        s.text_styles.insert(egui::TextStyle::Body, FontId::new(16.0, FontFamily::Proportional));
        s.text_styles.insert(egui::TextStyle::Button, FontId::new(15.0, FontFamily::Proportional));
        s.text_styles.insert(egui::TextStyle::Small, FontId::new(13.0, FontFamily::Proportional));
        s.text_styles.insert(egui::TextStyle::Monospace, FontId::monospace(14.0));
    });
}

/* ===================================================================== app */
impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if !self.styled { crate::winstyle::apply(frame); self.styled = true; }
        self.poll_job(ctx);
        self.poll_update(ctx);
        if self.hk_flag.swap(false, Ordering::SeqCst) { self.show_quick(); }
        if crate::winstyle::SHOW.swap(false, Ordering::SeqCst) { self.show_window(); }
        match tray::take(&self.tray_sig) {
            tray::OPEN => self.show_window(),
            tray::QUICK => self.show_quick(),
            tray::LOCK => self.lock(""),
            tray::QUIT => { self.allow_close = true; ctx.send_viewport_cmd(ViewportCommand::Close); }
            _ => {}
        }
        if self.sess.is_some() {
            let (al, hide) = { let s = &self.sess.as_ref().unwrap().vault.settings; (s.autolock, s.lock_hidden) };
            if al > 0 && self.last_input.elapsed() > Duration::from_secs(al as u64 * 60) { self.lock("LOCKED AFTER INACTIVITY"); }
            else if hide && ctx.input(|i| i.viewport().minimized == Some(true)) { self.lock("LOCKED WHEN MINIMISED"); }
            else { ctx.request_repaint_after(Duration::from_secs(5)); }
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if ctx.input(|i| !i.events.is_empty() || i.pointer.delta() != Vec2::ZERO) { self.last_input = Instant::now(); }
        if ctx.input(|i| i.viewport().close_requested()) && self.in_tray() && !self.allow_close {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.hide_window();
        }
        if self.sess.is_none() { self.lock_screen(ui); } else { self.main_screen(ui); }
        self.edge_resize(&ctx);
        self.dialogs(&ctx);
        self.draw_toast(&ctx);
    }
}

/* ============================================================= lock screen */
impl App {
    fn lock_screen(&mut self, ui: &mut Ui) {
        let exists = self.vault_exists();
        let pin_here = if exists { self.pin_here() } else { None };
        let pin_mode = pin_here.is_some() && !self.use_pw;
        let pin_len = pin_here.as_ref().map(|w| w.len).unwrap_or(6);
        let hello_ok = exists && self.hello_here();
        let mut submit = false;
        let typed_before = (self.pw.len(), self.pw2.len(), self.pin.len());
        egui::Panel::top("lockbar").show_separator_line(false).frame(Frame::new().fill(BG).inner_margin(Margin { left: 14, right: 6, top: 6, bottom: 0 })).show(ui, |ui| {
            let full = ui.max_rect().expand2(vec2(14.0, 6.0));
            self.title_drag(ui, full);
            ui.horizontal(|ui| {
                ui.set_height(30.0);
                ui.spacing_mut().item_spacing.x = 7.0;
                lock_dot(ui, false);
                ui.label(caps(if exists { "Locked" } else { "New vault" }, 10.5, INK4));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| self.window_buttons(ui));
            });
        });
        egui::CentralPanel::no_frame().frame(Frame::new().fill(BG).inner_margin(Margin::symmetric(28, 24))).show(ui, |ui| {
            let h = ui.available_height();
            ui.add_space((h * 0.5 - 230.0).max(10.0));
            // logo
            let (r, _) = ui.allocate_exact_size(vec2(58.0, 58.0), Sense::hover());
            ui.painter().rect_filled(r, CornerRadius::same(6), SEL_BG);
            ui.painter().rect_stroke(r, CornerRadius::same(6), Stroke::new(1.0, SEL_LINE), StrokeKind::Inside);
            paint_icon(ui.painter(), Rect::from_center_size(r.center(), vec2(30.0, 30.0)), Ic::Lock, CYAN_T);
            ui.add_space(6.0);
            ui.label(caps("NXT Vault", 32.0, INK));
            ui.label(caps(if exists { "Locked · AES-256" } else { "Set up your vault · AES-256" }, 11.5, LBL));
            ui.add_space(14.0);
            let busy = self.busy();
            if hello_ok && !self.use_pw {
                if ui.add_enabled_ui(!busy, |ui| button(ui, "Unlock with Windows Hello", Some(Ic::Shield), Bk::On, 46.0, true)).inner.clicked() { self.submit_hello(); }
                ui.add_space(4.0);
                ui.label(caps(if pin_mode { "or use your PIN" } else { "or use your master password" }, 10.5, INK4));
            }
            if pin_mode {
                let before = self.pin.len();
                let r = ui.add(TextEdit::singleline(&mut self.pin).id(egui::Id::new("pin")).password(true).char_limit(8)
                    .font(FontId::new(30.0, bold())).horizontal_align(Align::Center).text_color(INK)
                    .hint_text(RichText::new("PIN").color(INK4).font(FontId::new(18.0, bold())))
                    .desired_width(ui.available_width()).margin(Margin::symmetric(10, 10)).background_color(FIELD).interactive(!busy));
                self.pin.retain(|ch| ch.is_ascii_digit());
                if self.pin_focus && !busy && self.dlg.is_none() && !hello_ok { r.request_focus(); self.pin_focus = false; }
                if self.pin.len() == pin_len && before != pin_len { submit = true; }
            } else {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let w = ui.available_width() - 44.0;
                    let r = ui.add(TextEdit::singleline(&mut self.pw).id(egui::Id::new("mp")).password(!self.show_pw)
                        .font(FontId::new(17.0, semi())).text_color(INK)
                        .hint_text(RichText::new(if exists { "Master password" } else { "Choose a master password" }).color(INK4).font(FontId::new(16.0, semi())))
                        .desired_width(w).margin(Margin::symmetric(10, 10)).background_color(FIELD).interactive(!busy));
                    if !busy && self.dlg.is_none() && !ui.memory(|m| m.focused().is_some()) && !(hello_ok && !self.use_pw) { r.request_focus(); }
                    if button(ui, "", Some(if self.show_pw { Ic::EyeOff } else { Ic::Eye }), Bk::Plain, 40.0, false).on_hover_text("Show").clicked() { self.show_pw = !self.show_pw; }
                });
                if !exists {
                    strength_bar(ui, c::strength(&self.pw), None);
                    let r = ui.add(TextEdit::singleline(&mut self.pw2).id(egui::Id::new("mp2")).password(!self.show_pw)
                        .font(FontId::new(17.0, semi())).text_color(INK)
                        .hint_text(RichText::new("Repeat it").color(INK4).font(FontId::new(16.0, semi())))
                        .desired_width(ui.available_width()).margin(Margin::symmetric(10, 10)).background_color(FIELD));
                    let _ = r;
                }
            }
            if self.dlg.is_none() && !busy && ui.input(|i| i.key_pressed(K::Enter)) { submit = true; }
            ui.add_space(2.0);
            ui.label(caps(&self.note, 11.5, if self.note_err { BAD } else { CYAN_T }));
            ui.add_space(2.0);
            let label = if let Some((l, _)) = &self.job { l.clone() } else if exists { "Unlock".into() } else { "Create vault".into() };
            let go = ui.add_enabled_ui(!busy, |ui| button(ui, &label, Some(if exists { Ic::Lock } else { Ic::Check }), Bk::Go, 46.0, true)).inner;
            if go.clicked() { submit = true; }
            if !exists {
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                    paint_icon(ui.painter(), r, Ic::Alert, AMBER);
                    ui.label(RichText::new("There's no reset. Forget this password and nobody can open the vault, including you. A few random words are easiest to remember.").color(INK3).size(14.0));
                });
            }
            ui.add_space(8.0);
            ui.vertical_centered(|ui| {
                if pin_mode {
                    if button(ui, "Use master password", Some(Ic::Key), Bk::Ghost, 30.0, false).clicked() { self.use_pw = true; self.note.clear(); }
                } else if pin_here.is_some() {
                    if button(ui, "Use PIN", Some(Ic::Lock), Bk::Ghost, 30.0, false).clicked() { self.use_pw = false; self.note.clear(); self.pin_focus = true; }
                }
                if button(ui, "Open a vault file…", Some(Ic::Folder), Bk::Ghost, 30.0, false).clicked() {
                    if let Some(p) = rfd::FileDialog::new().add_filter("NXT Vault", &["nxtvault", "json"]).pick_file() {
                        match store::read_blob(&p) {
                            Ok(Some(b)) if b.valid() => { self.cfg.vault_path = Some(p); store::save_config(&self.cfg); self.salt_cache = None; self.use_pw = true; self.note = "VAULT FILE OPENED · UNLOCK WITH ITS PASSWORD".into(); self.note_err = false; }
                            _ => { self.note = "THAT FILE IS NOT AN NXT VAULT".into(); self.note_err = true; }
                        }
                    }
                }
                ui.add_space(6.0);
                ui.label(RichText::new(self.path().display().to_string()).color(INK4).size(12.5));
            });
        });
        if self.note_err && typed_before != (self.pw.len(), self.pw2.len(), self.pin.len()) && !submit { self.note.clear(); self.note_err = false; }
        if submit { if pin_mode { self.submit_pin() } else { self.submit_master() } }
    }
}

/* ============================================================= main screen */
impl App {
    fn main_screen(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        // keyboard
        let typing = ctx.memory(|m| m.focused().is_some());
        let (esc, cmd_f, cmd_l, cmd_n, cmd_s, slash, up, down, enter) = ctx.input(|i| (
            i.key_pressed(K::Escape), i.modifiers.command && i.key_pressed(K::F), i.modifiers.command && i.key_pressed(K::L),
            i.modifiers.command && i.key_pressed(K::N), i.modifiers.command && i.key_pressed(K::S), i.key_pressed(K::Slash),
            i.key_pressed(K::ArrowUp), i.key_pressed(K::ArrowDown), i.key_pressed(K::Enter)));
        if cmd_l { self.lock(""); return; }
        if self.dlg.is_none() {
            if cmd_s && self.edit.is_some() { self.save_edit(); }
            if cmd_n && self.edit.is_none() { self.new_item(); }
            if cmd_f || (slash && !typing) { self.tab = Tab::Vault; self.detail = false; self.focus_search = true; }
            if self.quick && self.tab == Tab::Vault && self.edit.is_none() && !self.detail && enter {
                self.quick_copy();
                return;
            }
            if esc && self.quick && self.edit.is_none() && !self.detail { self.hide_window(); return; }
            if esc {
                if self.edit.is_some() { self.cancel_edit(); }
                else if typing { ctx.memory_mut(|m| m.stop_text_input()); }
                else if self.detail { self.detail = false; }
            }
            if self.tab == Tab::Vault && self.edit.is_none() && !self.detail && (up || down) && (!typing || ctx.memory(|m| m.has_focus(egui::Id::new("search")))) {
                let l = self.filtered();
                if !l.is_empty() {
                    let i = l.iter().position(|x| Some(&x.id) == self.sel.as_ref()).map(|i| if down { (i + 1).min(l.len() - 1) } else { i.saturating_sub(1) }).unwrap_or(0);
                    self.sel = Some(l[i].id.clone());
                }
            }
            if self.tab == Tab::Vault && self.edit.is_none() && enter && self.sel.is_some() && !self.detail && (!typing || ctx.memory(|m| m.has_focus(egui::Id::new("search")))) {
                self.detail = true; self.reveal.clear();
            }
        }

        egui::Panel::top("bar").frame(Frame::new().fill(HEAD).inner_margin(Margin { left: 14, right: 6, top: 10, bottom: 10 }).stroke(Stroke::new(1.0, LINE2))).show(ui, |ui| {
            let full = ui.max_rect().expand2(vec2(10.0, 10.0));
            self.title_drag(ui, full);
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::hover());
                ui.painter().rect_filled(r, CornerRadius::same(R), SEL_BG);
                ui.painter().rect_stroke(r, CornerRadius::same(R), Stroke::new(1.0, SEL_LINE), StrokeKind::Inside);
                paint_icon(ui.painter(), Rect::from_center_size(r.center(), vec2(18.0, 18.0)), Ic::Shield, CYAN_T);
                // title + status; leaves room for + / lock / hairline / window buttons
                let text_w = (ui.available_width() - (2.0 * 32.0 + 3.0 * 4.0 + 13.0 + WB_W)).max(60.0);
                ui.allocate_ui_with_layout(vec2(text_w, 38.0), Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.add(egui::Label::new(caps("NXT Vault", 19.0, INK)).truncate());
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        lock_dot(ui, true);
                        ui.label(caps("Unlocked", 10.5, CYAN_T));
                    });
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    self.window_buttons(ui);
                    ui.add_space(4.0);
                    let (r, _) = ui.allocate_exact_size(vec2(1.0, 20.0), Sense::hover());
                    ui.painter().rect_filled(r, 0.0, LINE);
                    ui.add_space(4.0);
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if ibtn(ui, Ic::Lock, "Lock (Ctrl+L)", None).clicked() { self.lock(""); }
                    if ibtn(ui, Ic::Plus, "New item (Ctrl+N)", None).clicked() { self.new_item(); }
                });
            });
        });
        if self.sess.is_none() { return; }
        egui::Panel::bottom("tabs").frame(Frame::new().fill(HEAD).stroke(Stroke::new(1.0, LINE))).exact_size(58.0).show(ui, |ui| {
            let issues = self.all_flags().len() + self.backup_overdue() as usize;
            let w = ui.available_width() / 4.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                for (t, name, ic) in [(Tab::Vault, "Vault", Ic::Grid), (Tab::Gen, "Generate", Ic::Dice), (Tab::Health, "Health", Ic::Heart), (Tab::Settings, "Settings", Ic::Sliders)] {
                    let (r, resp) = ui.allocate_exact_size(vec2(w, 58.0), Sense::click());
                    let on = self.tab == t;
                    let col = if on { CYAN_T } else if resp.hovered() { INK2 } else { INK4 };
                    if on { ui.painter().rect_filled(r, CornerRadius::ZERO, Color32::from_rgba_unmultiplied(52, 201, 232, 18)); }
                    paint_icon(ui.painter(), Rect::from_center_size(r.center() - vec2(0.0, 8.0), vec2(20.0, 20.0)), ic, col);
                    let g = ui.painter().layout_job(caps(name, 10.5, col));
                    ui.painter().galley(pos2(r.center().x - g.size().x / 2.0, r.center().y + 6.0), g, col);
                    if t == Tab::Health && issues > 0 { ui.painter().circle_filled(r.center() + vec2(11.0, -15.0), 3.5, BAD); }
                    if t == Tab::Settings && self.update.is_some() { ui.painter().circle_filled(r.center() + vec2(11.0, -15.0), 3.5, CYAN); }
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { if self.edit.is_none() || t == Tab::Vault { self.tab = t; } }
                }
            });
        });
        egui::CentralPanel::no_frame().frame(Frame::new().fill(BG).inner_margin(Margin::same(12))).show(ui, |ui| {
            if let Some(b) = self.blocked.clone() {
                Frame::new().fill(BAD_BG).stroke(Stroke::new(1.0, BAD_LINE)).corner_radius(CornerRadius::same(R)).inner_margin(Margin::same(10)).show(ui, |ui| {
                    ui.label(RichText::new(b).color(BAD_INK).size(14.0));
                });
                ui.add_space(6.0);
            }
            match self.tab {
                Tab::Vault => if self.edit.is_some() { self.edit_view(ui) } else if self.detail { self.detail_view(ui) } else { self.list_view(ui) },
                Tab::Gen => self.gen_view(ui),
                Tab::Health => self.health_view(ui),
                Tab::Settings => self.settings_view(ui),
            }
        });
    }

    /* ----------------------------------------------------------------- list */
    fn list_view(&mut self, ui: &mut Ui) {
        // search
        Frame::new().fill(FIELD).stroke(Stroke::new(1.0, LINE)).corner_radius(CornerRadius::same(R)).inner_margin(Margin { left: 10, right: 8, top: 2, bottom: 2 }).show(ui, |ui| {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(17.0, 17.0), Sense::hover());
                paint_icon(ui.painter(), r, Ic::Search, INK4);
                let resp = ui.add(TextEdit::singleline(&mut self.q).id(egui::Id::new("search")).frame(Frame::NONE)
                    .hint_text(RichText::new("SEARCH VAULT").color(INK4).font(FontId::new(15.0, bold())))
                    .font(FontId::new(17.0, semi())).text_color(INK).desired_width(ui.available_width() - 30.0).margin(Margin::symmetric(2, 9)));
                if self.focus_search { resp.request_focus(); self.focus_search = false; }
                ui.label(RichText::new("/").color(INK4).font(FontId::new(13.0, bold())));
            });
        });
        if self.quick {
            ui.horizontal(|ui| {
                ui.label(caps("Enter copies the password", 10.5, CYAN_T));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(caps("Esc hides", 10.5, INK4)));
            });
        }
        ui.add_space(2.0);
        // chips
        let counts = |k: &str, items: &[Item]| match k { "all" => items.len(), "fav" => items.iter().filter(|i| i.fav).count(), k => items.iter().filter(|i| i.kind == k).count() };
        let cats: Vec<(String, String)> = [("all".to_string(), "All".to_string()), ("fav".into(), "Favorites".into())].into_iter()
            .chain(c::TYPES.iter().map(|t| (t.key.to_string(), t.plural.to_string()))).collect();
        ScrollArea::horizontal().id_salt("chips").scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                for (k, n) in &cats {
                    let label = format!("{n} {}", counts(k, self.items()));
                    if chip(ui, &label, &self.cat == k).clicked() { self.cat = k.clone(); }
                }
            });
        });
        ui.add_space(2.0);
        let list = self.filtered();
        if self.quick && !list.is_empty() && !self.sel.as_ref().map(|id| list.iter().any(|x| &x.id == id)).unwrap_or(false) { self.sel = Some(list[0].id.clone()); }
        let flags = self.all_flags();
        if list.is_empty() {
            ui.add_space(40.0);
            ui.vertical_centered(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(46.0, 46.0), Sense::hover());
                paint_icon(ui.painter(), r, if self.items().is_empty() { Ic::Key } else { Ic::Search }, INK4);
                if self.items().is_empty() {
                    ui.label(caps("Your vault is empty", 16.0, INK2));
                    ui.label(RichText::new("Add a login, card, Wi-Fi network or note.").color(INK3));
                    ui.add_space(8.0);
                    if button(ui, "Add item", Some(Ic::Plus), Bk::Go, 34.0, false).clicked() { self.new_item(); }
                    if button(ui, "Import text list", Some(Ic::Note), Bk::Plain, 34.0, false).clicked() { self.dlg = Some(Dlg::TextImport { text: String::new(), skip: HashSet::new() }); }
                    if button(ui, "Import CSV", Some(Ic::Up), Bk::Plain, 34.0, false).clicked() { self.import_csv(); }
                } else {
                    ui.label(caps("Nothing matches", 16.0, INK2));
                }
            });
            return;
        }
        let mut open: Option<String> = None;
        let mut qcopy: Option<String> = None;
        ScrollArea::vertical().id_salt("rows").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for it in &list {
                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::click());
                let sel = self.sel.as_ref() == Some(&it.id);
                let p = ui.painter();
                if sel { p.rect_filled(rect, CornerRadius::same(R), SEL_SOFT); } else if resp.hovered() { p.rect_filled(rect, CornerRadius::same(R), RAISED); }
                let tile = Rect::from_min_size(pos2(rect.min.x + 6.0, rect.center().y - 17.0), vec2(34.0, 34.0));
                p.rect_filled(tile, CornerRadius::same(R), FIELD);
                p.rect_stroke(tile, CornerRadius::same(R), Stroke::new(1.0, if sel { SEL_LINE } else { LINE }), StrokeKind::Inside);
                if it.kind == "login" {
                    let ch = it.name.trim().chars().next().unwrap_or('?').to_uppercase().to_string();
                    p.text(tile.center(), Align2::CENTER_CENTER, ch, FontId::new(18.0, bold()), CYAN_T);
                } else { paint_icon(p, Rect::from_center_size(tile.center(), vec2(17.0, 17.0)), type_icon(&it.kind), CYAN_T); }
                let has_pw = c::pw_field(&it.kind).and_then(|k| it.f.get(k)).map(|v| !v.is_empty()).unwrap_or(false);
                let warn = flags.get(&it.id).map(|f| f.contains(&"weak") || f.contains(&"breached")).unwrap_or(false);
                let right_w = 6.0 + if has_pw { 34.0 } else { 0.0 } + if it.fav { 20.0 } else { 0.0 } + if warn { 20.0 } else { 0.0 };
                let tx = tile.max.x + 12.0;
                let maxw = rect.max.x - right_w - tx;
                let name = p.layout_job({ let mut j = caps(&it.name, 15.5, INK); j.wrap = egui::text::TextWrapping::truncate_at_width(maxw); j });
                let mut sj = LayoutJob::single_section(c::sub_of(it), TextFormat { font_id: FontId::new(14.0, FontFamily::Proportional), color: if sel { CYAN_T } else { INK3 }, ..Default::default() });
                sj.wrap = egui::text::TextWrapping::truncate_at_width(maxw);
                let sub = p.layout_job(sj);
                p.galley(pos2(tx, rect.center().y - 17.0), name, INK);
                p.galley(pos2(tx, rect.center().y + 2.0), sub, INK3);
                let mut x = rect.max.x - 6.0;
                if has_pw {
                    let r = Rect::from_min_size(pos2(x - 32.0, rect.center().y - 16.0), vec2(32.0, 32.0));
                    let cr = ui.interact(r, ui.id().with(("qc", &it.id)), Sense::click()).on_hover_text("Copy password");
                    if cr.hovered() || sel || resp.hovered() {
                        if cr.hovered() { ui.painter().rect_filled(r, CornerRadius::same(R), BG); ui.painter().rect_stroke(r, CornerRadius::same(R), Stroke::new(1.0, LINE), StrokeKind::Inside); }
                        paint_icon(ui.painter(), Rect::from_center_size(r.center(), vec2(17.0, 17.0)), Ic::Copy, if cr.hovered() { INK } else { INK3 });
                    }
                    if cr.clicked() { qcopy = Some(it.id.clone()); }
                    x -= 34.0;
                }
                if it.fav { paint_icon(ui.painter(), Rect::from_center_size(pos2(x - 9.0, rect.center().y), vec2(15.0, 15.0)), Ic::StarFill, GOLD); x -= 20.0; }
                if warn { paint_icon(ui.painter(), Rect::from_center_size(pos2(x - 9.0, rect.center().y), vec2(15.0, 15.0)), Ic::Alert, BAD); }
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { open = Some(it.id.clone()); }
                if sel && (ui.input(|i| i.key_pressed(K::ArrowDown) || i.key_pressed(K::ArrowUp))) { ui.scroll_to_rect(rect, None); }
            }
        });
        if let Some(id) = qcopy {
            if let Some(it) = self.item(&id).cloned() {
                let k = c::pw_field(&it.kind).unwrap();
                let v = it.f[k].clone();
                self.copy(&if k == "number" { c::digits(&v) } else { v }, if k == "number" { "CARD NUMBER" } else { "PASSWORD" });
            }
        } else if let Some(id) = open { self.sel = Some(id); self.detail = true; self.reveal.clear(); self.hist_open = false; self.hist_reveal.clear(); }
    }

    /* --------------------------------------------------------------- detail */
    fn detail_view(&mut self, ui: &mut Ui) {
        let Some(it) = self.sel.as_ref().and_then(|id| self.item(id)).cloned() else { self.detail = false; return };
        let mut act_copy: Option<(String, String)> = None;
        ui.horizontal(|ui| {
            if ibtn(ui, Ic::Back, "Back (Esc)", None).clicked() { self.detail = false; }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                let mut j = caps(&it.name, 20.0, INK);
                j.wrap = egui::text::TextWrapping::truncate_at_width(ui.available_width() - 80.0);
                ui.label(j);
                let mut sub = c::type_name(&it.kind).to_string();
                if it.kind == "card" { let b = c::card_brand(it.f.get("number").map(|s| s.as_str()).unwrap_or("")); if !b.is_empty() { sub += &format!(" · {b}"); } }
                if it.kind == "login" { if let Some(u) = it.f.get("url") { sub += &format!(" · {}", c::host_of(u)); } }
                ui.label(caps(&sub, 10.5, LBL));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ibtn(ui, Ic::Edit, "Edit (Enter)", None).clicked() { self.start_edit(&it); }
                if ibtn(ui, if it.fav { Ic::StarFill } else { Ic::Star }, if it.fav { "Unfavorite" } else { "Favorite" }, if it.fav { Some(GOLD) } else { None }).clicked() {
                    if let Some(s) = self.sess.as_mut() { if let Some(x) = s.vault.items.iter_mut().find(|x| x.id == it.id) { x.fav = !x.fav; } }
                    self.persist();
                }
            });
        });
        if ui.input(|i| i.key_pressed(K::Enter)) && !ui.memory(|m| m.focused().is_some()) && self.dlg.is_none() { self.start_edit(&it); return; }
        ui.add_space(4.0);
        let flags = self.all_flags().get(&it.id).cloned().unwrap_or_default();
        ScrollArea::vertical().id_salt("detail").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 7.0;
            if !flags.is_empty() {
                ui.horizontal(|ui| {
                    for f in &flags {
                        let t_breach = format!("In {} breaches", self.breach.as_ref().and_then(|b| b.get(&it.id)).copied().unwrap_or(0));
                        let (t, fill, line, ink) = match *f { "breached" => (t_breach.as_str(), BAD_BG, BAD_LINE, BAD_INK), "weak" => ("Weak password", BAD_BG, BAD_LINE, BAD_INK), "reused" => ("Reused password", Color32::from_rgb(0x2a, 0x20, 0x12), Color32::from_rgb(0x8c, 0x63, 0x1c), AMBER_T), _ => ("Not changed in a year", RAISED, LINE, INK3) };
                        Frame::new().fill(fill).stroke(Stroke::new(1.0, line)).corner_radius(CornerRadius::same(R)).inner_margin(Margin::symmetric(8, 3)).show(ui, |ui| { ui.label(caps(t, 10.5, ink)); });
                    }
                });
            }
            for &(k, label, kind) in c::fields(&it.kind) {
                let Some(v) = it.f.get(k).filter(|v| !v.is_empty()) else { continue };
                card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    if kind == FieldKind::Totp {
                        lbl(ui, "One-time code");
                        match c::totp_spec(v) {
                            Some(t) => {
                                let (code, left) = t.now();
                                ui.horizontal(|ui| {
                                    let h = code.len() / 2;
                                    ui.label(RichText::new(format!("{} {}", &code[..h], &code[h..])).font(FontId::new(30.0, bold())).color(INK).extra_letter_spacing(3.0));
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| { if ibtn(ui, Ic::Copy, "Copy code", None).clicked() { act_copy = Some((code.clone(), "2FA CODE".into())); } });
                                });
                                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width() - 6.0, 3.0), Sense::hover());
                                ui.painter().rect_filled(r, CornerRadius::ZERO, TRACK);
                                let mut fr = r; fr.set_width(r.width() * left as f32 / t.period as f32);
                                ui.painter().rect_filled(fr, CornerRadius::ZERO, if left <= 5 { AMBER } else { CYAN });
                                ui.ctx().request_repaint_after(Duration::from_millis(1000 - (c::now_ms() as u64 % 1000)));
                            }
                            None => { ui.label(caps("Invalid secret", 13.0, INK4)); }
                        }
                        return;
                    }
                    lbl(ui, label);
                    ui.horizontal(|ui| {
                        let shown = self.reveal.contains(k);
                        let btns = if kind == FieldKind::Secret || kind == FieldKind::Url { 2.0 } else { 1.0 };
                        let w = ui.available_width() - btns * 36.0;
                        ui.allocate_ui_with_layout(vec2(w, 30.0), Layout::left_to_right(Align::Center), |ui| {
                            match kind {
                                FieldKind::Secret if !shown => { ui.label(RichText::new(if k == "number" { format!("•••• {}", &c::digits(v)[c::digits(v).len().saturating_sub(4)..]) } else { "••••••••••".into() }).color(INK3).size(18.0).extra_letter_spacing(3.0)); }
                                FieldKind::Secret => {
                                    let txt = if k == "number" { c::digits(v).chars().collect::<Vec<_>>().chunks(4).map(|c| c.iter().collect::<String>()).collect::<Vec<_>>().join(" ") } else { v.clone() };
                                    let mut j = colored_pw(&txt, 15.0); j.wrap.max_width = w;
                                    ui.add(egui::Label::new(j).wrap());
                                }
                                FieldKind::Url => { ui.hyperlink_to(RichText::new(v).color(CYAN_T).font(FontId::new(17.0, semi())), if v.contains("://") { v.clone() } else { format!("https://{v}") }); }
                                FieldKind::Mono => { ui.label(RichText::new(v).font(FontId::monospace(15.0)).color(INK)); }
                                _ => { ui.add(egui::Label::new(RichText::new(v).font(FontId::new(17.0, semi())).color(INK)).wrap()); }
                            }
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            if ibtn(ui, Ic::Copy, "Copy", None).clicked() { act_copy = Some((if k == "number" { c::digits(v) } else { v.clone() }, label.to_uppercase())); }
                            if kind == FieldKind::Secret && ibtn(ui, if shown { Ic::EyeOff } else { Ic::Eye }, if shown { "Hide" } else { "Show" }, None).clicked() {
                                if shown { self.reveal.remove(k); } else { self.reveal.insert(k.to_string()); }
                            }
                            if kind == FieldKind::Url && ibtn(ui, Ic::Ext, "Open", None).clicked() {
                                let url = if v.contains("://") { v.clone() } else { format!("https://{v}") };
                                ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                            }
                        });
                    });
                    if k == "password" { ui.add_space(2.0); strength_bar(ui, c::strength(v), None); }
                });
            }
            if !it.history.is_empty() {
                card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width() - 6.0, 22.0), Sense::click());
                    paint_icon(ui.painter(), Rect::from_center_size(pos2(r.min.x + 7.0, r.center().y), vec2(13.0, 13.0)), if self.hist_open { Ic::ChevDown } else { Ic::Chev }, LBL);
                    let g = ui.painter().layout_job(caps(&format!("Previous passwords · {}", it.history.len()), 11.5, LBL));
                    ui.painter().galley(pos2(r.min.x + 20.0, r.center().y - g.size().y / 2.0), g, LBL);
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { self.hist_open = !self.hist_open; }
                    if self.hist_open {
                        for (i, h) in it.history.iter().enumerate() {
                            ui.horizontal(|ui| {
                                let shown = self.hist_reveal.contains(&i);
                                let w = ui.available_width() - 110.0;
                                ui.allocate_ui_with_layout(vec2(w, 26.0), Layout::left_to_right(Align::Center), |ui| {
                                    if shown { let mut j = colored_pw(&h.v, 13.5); j.wrap = egui::text::TextWrapping::truncate_at_width(w); ui.label(j); }
                                    else { ui.label(RichText::new("••••••••").color(INK3).size(16.0).extra_letter_spacing(2.0)); }
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.spacing_mut().item_spacing.x = 2.0;
                                    if ibtn(ui, Ic::Copy, "Copy", None).clicked() { act_copy = Some((h.v.clone(), "OLD PASSWORD".into())); }
                                    if ibtn(ui, if shown { Ic::EyeOff } else { Ic::Eye }, if shown { "Hide" } else { "Show" }, None).clicked() { if shown { self.hist_reveal.remove(&i); } else { self.hist_reveal.insert(i); } }
                                    ui.label(caps(&c::ago(h.t), 10.0, INK4));
                                });
                            });
                        }
                    }
                });
            }
            if !it.notes.is_empty() {
                card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    lbl(ui, "Notes");
                    ui.horizontal_top(|ui| {
                        let w = ui.available_width() - 32.0 - ui.spacing().item_spacing.x;
                        ui.allocate_ui_with_layout(vec2(w, 20.0), Layout::top_down(Align::Min), |ui| { ui.set_width(w); ui.add(egui::Label::new(RichText::new(&it.notes).color(INK2).size(16.0)).wrap()); });
                        if ibtn(ui, Ic::Copy, "Copy", None).clicked() { act_copy = Some((it.notes.clone(), "NOTES".into())); }
                    });
                });
            }
            ui.columns(3, |cols| {
                let pw = c::pw_field(&it.kind).filter(|_| it.kind != "card").and_then(|k| it.f.get(k)).is_some();
                for (i, (l, v)) in [("Created", c::ago(it.created)), ("Updated", c::ago(it.updated)), (if pw { "Password set" } else { "Type" }, if pw { c::ago(it.pw_at) } else { c::type_name(&it.kind).to_string() })].into_iter().enumerate() {
                    Frame::new().stroke(Stroke::new(1.0, LINE2)).corner_radius(CornerRadius::same(R)).inner_margin(Margin::symmetric(8, 6)).show(&mut cols[i], |ui| {
                        ui.set_width(ui.available_width());
                        lbl(ui, l);
                        ui.label(caps(&v, 12.5, INK2));
                    });
                }
            });
        });
        if let Some((v, w)) = act_copy { self.copy(&v, &w); }
    }

    /* ----------------------------------------------------------------- edit */
    fn new_item(&mut self) {
        let kind = if ["login", "card", "wifi", "note"].contains(&self.cat.as_str()) { self.cat.clone() } else { "login".into() };
        let mut item = Item { kind: kind.clone(), ..Default::default() };
        if kind == "wifi" { item.f.insert("security".into(), "WPA2".into()); }
        self.tab = Tab::Vault;
        self.edit = Some(Draft { id: None, item, show: HashSet::new() });
    }
    fn start_edit(&mut self, it: &Item) { self.edit = Some(Draft { id: Some(it.id.clone()), item: it.clone(), show: HashSet::new() }); }
    fn cancel_edit(&mut self) { let was_new = self.edit.as_ref().map(|d| d.id.is_none()).unwrap_or(false); self.edit = None; if was_new { self.detail = false; } }
    fn save_edit(&mut self) {
        let Some(mut d) = self.edit.clone() else { return };
        let it = &mut d.item;
        if it.name.trim().is_empty() {
            it.name = match it.kind.as_str() { "login" => { let h = c::host_of(it.f.get("url").map(|s| s.as_str()).unwrap_or("")); if h.is_empty() { it.f.get("username").cloned().unwrap_or_default() } else { h } } "wifi" => it.f.get("ssid").cloned().unwrap_or_default(), _ => String::new() };
            if it.name.trim().is_empty() { return self.flash("GIVE IT A NAME", true); }
        }
        if let Some(t) = it.f.get("totp") { if !t.trim().is_empty() && c::totp_spec(t).is_none() { return self.flash("THE 2FA SECRET IS NOT VALID", true); } }
        it.name = it.name.trim().to_string();
        for (k, v) in it.f.iter_mut() { if !["password", "pin", "cvv"].contains(&k.as_str()) { *v = v.trim().to_string(); } }
        it.f.retain(|_, v| !v.is_empty());
        let now = c::now_ms();
        let pk = c::pw_field(&it.kind);
        let Some(s) = self.sess.as_mut() else { return };
        match &d.id {
            Some(id) => if let Some(x) = s.vault.items.iter_mut().find(|x| &x.id == id) {
                let changed = pk.map(|k| x.f.get(k) != it.f.get(k)).unwrap_or(false);
                let mut n = it.clone(); n.updated = now;
                if changed {
                    n.pw_at = now;
                    if let Some(old) = x.f.get("password").filter(|o| !o.is_empty() && it.f.get("password") != Some(*o)) {
                        n.history.insert(0, c::PwOld { v: old.clone(), t: now });
                        n.history.truncate(10);
                    }
                }
                *x = n;
            },
            None => {
                let mut n = it.clone(); n.id = c::new_id(); n.created = now; n.updated = now; n.pw_at = now; n.fav = self.cat == "fav";
                self.sel = Some(n.id.clone());
                if self.cat != "all" && self.cat != "fav" && self.cat != n.kind { self.cat = "all".into(); }
                s.vault.items.push(n);
            }
        }
        self.edit = None; self.detail = true;
        self.persist();
        self.flash("SAVED", false);
    }
    fn edit_view(&mut self, ui: &mut Ui) {
        let words = self.words.clone();
        let gopts = self.gopts.clone();
        let mut save = false; let mut cancel = false; let mut del: Option<String> = None;
        let Some(d) = self.edit.as_mut() else { return };
        let is_new = d.id.is_none();
        ui.horizontal(|ui| {
            if ibtn(ui, Ic::Back, "Cancel (Esc)", None).clicked() { cancel = true; }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.label(caps(&if is_new { format!("New {}", c::type_name(&d.item.kind)) } else { "Edit item".into() }, 20.0, INK));
                ui.label(caps(if is_new { "Pick a type, then fill it in" } else { &d.item.name }, 10.5, LBL));
            });
        });
        ui.add_space(4.0);
        let h = ui.available_height() - 52.0;
        ScrollArea::vertical().id_salt("edit").max_height(h).auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            if is_new {
                let names: Vec<&str> = c::TYPES.iter().map(|t| if t.key == "note" { "Note" } else { t.name }).collect();
                let cur = c::TYPES.iter().position(|t| t.key == d.item.kind);
                if let Some(i) = seg(ui, &names, cur, true) {
                    let k = c::TYPES[i].key.to_string();
                    if k != d.item.kind { d.item.kind = k.clone(); d.item.f.clear(); if k == "wifi" { d.item.f.insert("security".into(), "WPA2".into()); } }
                }
                ui.add_space(2.0);
            }
            lbl(ui, "Name");
            let ph = match d.item.kind.as_str() { "login" => "e.g. Amazon", "wifi" => "e.g. Home Wi-Fi", "card" => "e.g. Visa Debit", _ => "e.g. Door codes" };
            let nr = input(ui, &mut d.item.name, ph, false, false, "ed-name");
            if is_new && d.item.name.is_empty() && !ui.memory(|m| m.focused().is_some()) { nr.request_focus(); }
            for &(k, label, kind) in c::fields(&d.item.kind) {
                lbl(ui, label);
                let mut val = d.item.f.get(k).cloned().unwrap_or_default();
                match kind {
                    FieldKind::Choice => {
                        let opts = ["WPA3", "WPA2", "WPA", "WEP", "Open"];
                        let cur = opts.iter().position(|o| *o == val.as_str()).or(Some(1));
                        if let Some(i) = seg(ui, &opts, cur, true) { val = opts[i].to_string(); }
                    }
                    FieldKind::Secret => {
                        let shown = d.show.contains(k);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            let extra = if k == "password" { 2.0 } else { 1.0 };
                            let w = ui.available_width() - extra * 43.0;
                            ui.allocate_ui(vec2(w, 40.0), |ui| { input(ui, &mut val, "", !shown, true, &format!("ed-{k}")); });
                            if button(ui, "", Some(if shown { Ic::EyeOff } else { Ic::Eye }), Bk::Plain, 38.0, false).on_hover_text("Show").clicked() {
                                if shown { d.show.remove(k); } else { d.show.insert(k.to_string()); }
                            }
                            if k == "password" && button(ui, "", Some(Ic::Dice), Bk::Plain, 38.0, false).on_hover_text("Generate").clicked() {
                                val = c::generate(&gopts, &words); d.show.insert(k.to_string());
                            }
                        });
                        if k == "password" { strength_bar(ui, c::strength(&val), None); }
                    }
                    FieldKind::Totp => { input(ui, &mut val, "Base32 secret or otpauth:// link", false, true, &format!("ed-{k}")); }
                    FieldKind::Mono => { input(ui, &mut val, "MM/YY", false, true, &format!("ed-{k}")); }
                    FieldKind::Url => { input(ui, &mut val, "example.com", false, false, &format!("ed-{k}")); }
                    FieldKind::Plain => { input(ui, &mut val, "", false, false, &format!("ed-{k}")); }
                }
                if val.is_empty() { d.item.f.remove(k); } else { d.item.f.insert(k.to_string(), val); }
            }
            lbl(ui, "Notes");
            ui.add(TextEdit::multiline(&mut d.item.notes).id(egui::Id::new("ed-notes")).desired_rows(4).desired_width(ui.available_width())
                .font(FontId::new(16.0, FontFamily::Proportional)).text_color(INK).margin(Margin::symmetric(10, 8)).background_color(FIELD));
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if button(ui, "Save", Some(Ic::Check), Bk::Go, 38.0, false).clicked() { save = true; }
            if button(ui, "Cancel", None, Bk::Plain, 38.0, false).clicked() { cancel = true; }
            if let Some(id) = &d.id {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| { if button(ui, "", Some(Ic::Trash), Bk::Bad, 38.0, false).on_hover_text("Delete").clicked() { del = Some(id.clone()); } });
            }
        });
        if save { self.save_edit(); }
        if cancel { self.cancel_edit(); }
        if let Some(id) = del {
            let name = self.item(&id).map(|i| i.name.clone()).unwrap_or_default();
            self.dlg = Some(Dlg::Confirm { title: "Delete item?".into(), text: format!("{name} is removed from the vault for good."), ok: "Delete".into(), bad: true, act: Act::Delete(id) });
        }
    }

    /* ------------------------------------------------------------ generator */
    fn gen_view(&mut self, ui: &mut Ui) {
        let mut regen = false;
        ScrollArea::vertical().id_salt("gopts").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            let presets = self.sess.as_ref().map(|s| s.vault.settings.presets.clone()).unwrap_or_default();
            let mut apply: Option<c::GenOpts> = None; let mut remove: Option<String> = None;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
                for p in &presets {
                    let r = chip(ui, &p.name, p.opts == self.gopts).on_hover_text("Right-click to delete");
                    if r.clicked() { apply = Some(p.opts.clone()); }
                    r.context_menu(|ui| { if ui.button("Delete preset").clicked() { remove = Some(p.name.clone()); ui.close(); } });
                }
                if chip(ui, "+ Save preset", false).on_hover_text("Save these settings, e.g. Bank: 16, no symbols").clicked() { self.dlg = Some(Dlg::SavePreset { name: String::new() }); }
            });
            if let Some(o) = apply { self.gopts = o; regen = true; }
            if let Some(n) = remove { if let Some(s) = self.sess.as_mut() { s.vault.settings.presets.retain(|p| p.name != n); } self.persist(); }
            if let Some(i) = seg(ui, &["Password", "Passphrase"], Some(self.gopts.phrase as usize), true) { if (i == 1) != self.gopts.phrase { self.gopts.phrase = i == 1; regen = true; } }
            ui.horizontal(|ui| {
                lbl(ui, "How many");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let opts = [1usize, 5, 10, 25, 50];
                    let labels: Vec<String> = opts.iter().map(|n| n.to_string()).collect();
                    let lr: Vec<&str> = labels.iter().map(|s| s.as_str()).collect();
                    let cur = opts.iter().position(|n| *n == self.gen_count);
                    if let Some(i) = seg(ui, &lr, cur, false) { self.gen_count = opts[i]; regen = true; }
                });
            });
            let bits = c::gen_bits(&self.gopts, self.words.len());
            if self.gen_count <= 1 {
                let job = { let mut j = if self.gopts.phrase { phrase_job(&self.gen_out, 21.0) } else { colored_pw(&self.gen_out, 18.0) }; j.wrap.max_width = ui.available_width() - 28.0; j };
                let r = Frame::new().fill(FIELD).stroke(Stroke::new(1.0, LINE)).corner_radius(CornerRadius::same(R)).inner_margin(Margin::symmetric(14, 16)).show(ui, |ui| {
                    ui.set_width(ui.available_width()); ui.set_min_height(54.0);
                    ui.add(egui::Label::new(job).wrap());
                }).response.interact(Sense::click()).on_hover_text("Click to copy").on_hover_cursor(egui::CursorIcon::PointingHand);
                if r.clicked() { let o = self.gen_out.clone(); self.copy(&o, "PASSWORD"); }
            } else {
                if self.gen_batch.len() != self.gen_count { self.gen_batch = (0..self.gen_count).map(|_| c::generate(&self.gopts, &self.words)).collect(); }
                let mut copy_i = None;
                Frame::new().fill(FIELD).stroke(Stroke::new(1.0, LINE)).corner_radius(CornerRadius::same(R)).inner_margin(Margin::symmetric(4, 4)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ScrollArea::vertical().id_salt("batch").max_height(250.0).show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        for (i, pw) in self.gen_batch.iter().enumerate() {
                            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
                            if resp.hovered() { ui.painter().rect_filled(r, CornerRadius::same(3), RAISED); }
                            ui.painter().text(pos2(r.min.x + 10.0, r.center().y), Align2::LEFT_CENTER, format!("{:>2}", i + 1), FontId::monospace(11.5), INK4);
                            let mut j = if self.gopts.phrase { phrase_job(pw, 16.0) } else { colored_pw(pw, 14.0) };
                            j.wrap = egui::text::TextWrapping::truncate_at_width(r.width() - 70.0);
                            let g = ui.painter().layout_job(j);
                            ui.painter().galley(pos2(r.min.x + 34.0, r.center().y - g.size().y / 2.0), g, INK);
                            paint_icon(ui.painter(), Rect::from_center_size(pos2(r.max.x - 16.0, r.center().y), vec2(15.0, 15.0)), Ic::Copy, if resp.hovered() { INK } else { INK4 });
                            if resp.on_hover_text("Copy").on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { copy_i = Some(i); }
                        }
                    });
                });
                if let Some(i) = copy_i { let p = self.gen_batch[i].clone(); self.copy(&p, "PASSWORD"); }
            }
            strength_bar(ui, c::bits_score(bits), Some(format!("{bits} bits · {}", c::crack_time(bits))));
            ui.columns(2, |cols| {
                if self.gen_count <= 1 {
                    if button(&mut cols[0], "Copy", Some(Ic::Copy), Bk::Go, 40.0, true).clicked() { let o = self.gen_out.clone(); self.copy(&o, "PASSWORD"); }
                } else if button(&mut cols[0], &format!("Copy all {}", self.gen_count), Some(Ic::Copy), Bk::Go, 40.0, true).on_hover_text("One per line").clicked() {
                    let all = self.gen_batch.join("\r\n"); self.copy(&all, &format!("{} PASSWORDS", self.gen_count));
                }
                if button(&mut cols[1], if self.gen_count <= 1 { "New one" } else { "New set" }, Some(Ic::Dice), Bk::Plain, 40.0, true).clicked() { regen = true; }
            });
            group_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                Frame::new().inner_margin(Margin::symmetric(12, 10)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.allocate_ui(vec2(70.0, 20.0), |ui| lbl(ui, if self.gopts.phrase { "Words" } else { "Length" }));
                        ui.spacing_mut().slider_width = ui.available_width() - 50.0;
                        let changed = if self.gopts.phrase { ui.add(egui::Slider::new(&mut self.gopts.words, 3..=10).show_value(false)).changed() } else { ui.add(egui::Slider::new(&mut self.gopts.len, 8..=64).show_value(false)).changed() };
                        ui.label(RichText::new(if self.gopts.phrase { self.gopts.words } else { self.gopts.len }.to_string()).font(FontId::new(20.0, bold())).color(INK));
                        if changed { self.gen_out = c::generate(&self.gopts, &self.words); self.gen_batch.clear(); }
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
                        if self.gopts.phrase {
                            for (sep, l) in [('-', "-"), ('.', "."), ('_', "_"), (' ', "Space")] { if chip(ui, l, self.gopts.sep == sep).clicked() { self.gopts.sep = sep; regen = true; } }
                            if chip(ui, "Capitals", self.gopts.cap).clicked() { self.gopts.cap = !self.gopts.cap; regen = true; }
                            if chip(ui, "Number", self.gopts.num).clicked() { self.gopts.num = !self.gopts.num; regen = true; }
                        } else {
                            let g = &mut self.gopts;
                            for (flag, l) in [(&mut g.up, "Upper"), (&mut g.lo, "Lower"), (&mut g.dg, "0-9"), (&mut g.sy, "!@#$")] { if chip(ui, l, *flag).clicked() { *flag = !*flag; regen = true; } }
                            if chip(ui, "No look-alikes", g.amb).clicked() { g.amb = !g.amb; regen = true; }
                            if !(g.up || g.lo || g.dg || g.sy) { g.lo = true; }
                        }
                    });
                });
            });
            if !self.gen_hist.is_empty() {
                group_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    Frame::new().inner_margin(Margin { left: 12, right: 12, top: 10, bottom: 4 }).show(ui, |ui| lbl(ui, "Recent · cleared on lock"));
                    let mut copy_i = None;
                    for (i, h) in self.gen_hist.iter().enumerate() {
                        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
                        if resp.hovered() { ui.painter().rect_filled(r, CornerRadius::ZERO, RAISED); }
                        ui.painter().line_segment([r.left_top(), r.right_top()], Stroke::new(1.0, LINE2));
                        paint_icon(ui.painter(), Rect::from_center_size(pos2(r.min.x + 20.0, r.center().y), vec2(14.0, 14.0)), Ic::Copy, INK4);
                        let mut j = LayoutJob::single_section(h.clone(), TextFormat { font_id: FontId::monospace(13.0), color: if resp.hovered() { INK } else { INK3 }, ..Default::default() });
                        j.wrap = egui::text::TextWrapping::truncate_at_width(r.width() - 46.0);
                        let g = ui.painter().layout_job(j);
                        ui.painter().galley(pos2(r.min.x + 36.0, r.center().y - g.size().y / 2.0), g, INK3);
                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { copy_i = Some(i); }
                    }
                    if let Some(i) = copy_i { let h = self.gen_hist[i].clone(); self.copy(&h, "PASSWORD"); }
                });
            }
        });
        let typing = ui.memory(|m| m.focused().is_some());
        if !typing && self.dlg.is_none() {
            if ui.input(|i| i.key_pressed(K::Space)) { regen = true; }
            if ui.input(|i| i.key_pressed(K::C) && !i.modifiers.command) {
                if self.gen_count <= 1 { let o = self.gen_out.clone(); self.copy(&o, "PASSWORD"); } else { let all = self.gen_batch.join("\r\n"); self.copy(&all, &format!("{} PASSWORDS", self.gen_count)); }
            }
        }
        if regen {
            if !self.gen_out.is_empty() && self.gen_count <= 1 { self.gen_hist.insert(0, self.gen_out.clone()); self.gen_hist.truncate(8); }
            self.gen_out = c::generate(&self.gopts, &self.words);
            self.gen_batch.clear();
        }
    }

    /* --------------------------------------------------------------- health */
    fn health_view(&mut self, ui: &mut Ui) {
        let h = c::health(self.items());
        let flags = self.all_flags();
        let breached = self.breach.as_ref().map(|b| b.values().filter(|n| **n > 0).count());
        let mut do_check = false;
        let overdue = self.backup_overdue();
        let bdays = self.backup_days();
        let has_dir = self.cfg.backup_dir.clone();
        let (mut pick_dir, mut show_dir) = (false, false);
        let col = if h.score >= 90 { GOOD } else if h.score >= 60 { AMBER } else { BAD };
        let mut goto = None;
        ScrollArea::vertical().id_salt("health").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            if overdue {
                Frame::new().fill(BAD_BG).stroke(Stroke::new(1.0, BAD_LINE)).corner_radius(CornerRadius::same(R)).inner_margin(Margin::symmetric(12, 10)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.label(caps(&match bdays { None => "No backup yet".to_string(), Some(d) => format!("No backup in {d} days") }, 14.0, BAD_INK));
                    let msg = match &has_dir {
                        Some(d) => format!("Automatic backups to {} haven't worked lately. Is that folder or PC still there?", d.display()),
                        None => "If this PC's drive fails, every password goes with it. Turn on automatic backups to a folder you choose, ideally on another drive or your other PC.".into(),
                    };
                    ui.add(egui::Label::new(RichText::new(msg).color(INK2).size(13.5)).wrap());
                    ui.horizontal(|ui| {
                        if button(ui, if has_dir.is_some() { "Choose another folder" } else { "Turn on automatic backups" }, Some(Ic::Folder), Bk::Plain, 32.0, false).clicked() { pick_dir = true; }
                        if has_dir.is_some() && button(ui, "", Some(Ic::Folder), Bk::Plain, 32.0, false).on_hover_text("Show in Explorer").clicked() { show_dir = true; }
                    });
                });
            }
            group_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                Frame::new().inner_margin(Margin::symmetric(12, 10)).show(ui, |ui| {
                    lbl(ui, "Password health · checked on this PC");
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{}%", h.score)).font(FontId::new(42.0, bold())).color(col));
                        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width() - 4.0, 8.0), Sense::hover());
                        ui.painter().rect_filled(r, CornerRadius::ZERO, TRACK);
                        let mut f = r; f.set_width(r.width() * h.score as f32 / 100.0);
                        ui.painter().rect_filled(f, CornerRadius::ZERO, col);
                    });
                });
            });
            group_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                Frame::new().inner_margin(Margin::symmetric(12, 10)).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    lbl(ui, "Breach check · optional, uses the internet");
                    ui.add(egui::Label::new(RichText::new(match breached { None => "Looks for your passwords in known data breaches. Only the first 5 characters of each password's SHA-1 fingerprint are sent, never the password.".to_string(), Some(0) => "None of your passwords appear in known breaches.".into(), Some(n) => format!("{n} of your passwords appear in known breaches. Change those first.") }).color(if breached.unwrap_or(0) > 0 { BAD_INK } else { INK3 }).size(13.5)).wrap());
                    let busy = self.busy();
                    let label = if busy { "Checking…" } else if breached.is_some() { "Check again" } else { "Check now" };
                    if ui.add_enabled_ui(!busy, |ui| button(ui, label, Some(Ic::Shield), Bk::Plain, 32.0, false)).inner.clicked() { do_check = true; }
                });
            });
            ui.columns(3, |cols| {
                for (i, (l, n, cc)) in [("Weak", h.weak, BAD), ("Reused", h.reused, AMBER), ("Over 1 year", h.old, INK)].into_iter().enumerate() {
                    group_frame().inner_margin(Margin::symmetric(10, 8)).show(&mut cols[i], |ui| {
                        ui.set_width(ui.available_width());
                        lbl(ui, l);
                        ui.label(RichText::new(n.to_string()).font(FontId::new(28.0, bold())).color(if n > 0 { cc } else { INK }));
                    });
                }
            });
            group_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                Frame::new().inner_margin(Margin { left: 12, right: 12, top: 10, bottom: 6 }).show(ui, |ui| lbl(ui, &if flags.is_empty() { "To fix".to_string() } else { format!("To fix · {}", flags.len()) }));
                if flags.is_empty() {
                    Frame::new().inner_margin(Margin::symmetric(12, 14)).show(ui, |ui| { ui.label(RichText::new(if h.total > 0 { "No weak, reused or old passwords." } else { "No passwords saved yet." }).color(INK3)); });
                }
                for it in self.items().iter().filter(|i| flags.contains_key(&i.id)) {
                    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::click());
                    if resp.hovered() { ui.painter().rect_filled(r, CornerRadius::ZERO, RAISED); }
                    ui.painter().line_segment([r.left_top(), r.right_top()], Stroke::new(1.0, LINE2));
                    let mut j = caps(&it.name, 15.0, INK); j.wrap = egui::text::TextWrapping::truncate_at_width(r.width() * 0.5);
                    let g = ui.painter().layout_job(j);
                    ui.painter().galley(pos2(r.min.x + 12.0, r.center().y - g.size().y / 2.0), g, INK);
                    let mut x = r.max.x - 10.0;
                    for f in flags[&it.id].iter().rev() {
                        let (t, fill, line, ink) = match *f { "breached" => ("Breached", BAD_BG, BAD_LINE, BAD_INK), "weak" => ("Weak", BAD_BG, BAD_LINE, BAD_INK), "reused" => ("Reused", Color32::from_rgb(0x2a, 0x20, 0x12), Color32::from_rgb(0x8c, 0x63, 0x1c), AMBER_T), _ => ("Old", RAISED, LINE, INK3) };
                        let g = ui.painter().layout_job(caps(t, 10.0, ink));
                        let tr = Rect::from_min_size(pos2(x - g.size().x - 14.0, r.center().y - 10.0), vec2(g.size().x + 14.0, 20.0));
                        ui.painter().rect_filled(tr, CornerRadius::same(3), fill);
                        ui.painter().rect_stroke(tr, CornerRadius::same(3), Stroke::new(1.0, line), StrokeKind::Inside);
                        ui.painter().galley(tr.center() - g.size() / 2.0, g, ink);
                        x = tr.min.x - 5.0;
                    }
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { goto = Some(it.id.clone()); }
                }
            });
        });
        if let Some(id) = goto { self.cat = "all".into(); self.q.clear(); self.sel = Some(id); self.detail = true; self.tab = Tab::Vault; }
        if do_check { self.check_breaches(); }
        if pick_dir { self.choose_backup_folder(); }
        if show_dir { if let Some(d) = has_dir { store::open_folder(&d); } }
    }

    /* ------------------------------------------------------------- settings */
    fn settings_view(&mut self, ui: &mut Ui) {
        let pin = self.pin_here();
        let hello_on = self.hello_here();
        let path = self.path();
        ScrollArea::vertical().id_salt("settings").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            let row = |ui: &mut Ui, title: &str, sub: &str, ctl: &mut dyn FnMut(&mut Ui)| {
                ui.painter().line_segment([ui.cursor().left_top(), pos2(ui.max_rect().right(), ui.cursor().top())], Stroke::new(1.0, LINE2));
                Frame::new().inner_margin(Margin::symmetric(12, 9)).show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            ui.label(caps(title, 14.0, INK));
                            if !sub.is_empty() { ui.label(RichText::new(sub).color(INK3).size(13.5)); }
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| { ui.spacing_mut().item_spacing.x = 5.0; ctl(ui); });
                    });
                });
            };
            let head = |ui: &mut Ui, t: &str| { Frame::new().inner_margin(Margin { left: 12, right: 12, top: 10, bottom: 2 }).show(ui, |ui| lbl(ui, t)); };

            group_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                head(ui, "Security");
                let (al, clip, hide) = { let s = &self.sess.as_ref().unwrap().vault.settings; (s.autolock, s.clip, s.lock_hidden) };
                let mut set: Option<(u8, u32)> = None;
                row(ui, "Auto-lock", "After this long idle", &mut |ui| {
                    let opts = [(1, "1m"), (5, "5m"), (15, "15m"), (60, "1h"), (0, "Never")];
                    let labels: Vec<&str> = opts.iter().map(|o| o.1).collect();
                    if let Some(i) = seg(ui, &labels, opts.iter().position(|o| o.0 == al), false) { set = Some((0, opts[i].0)); }
                });
                row(ui, "Lock when minimised", "", &mut |ui| { if let Some(i) = seg(ui, &["On", "Off"], Some(if hide { 0 } else { 1 }), false) { set = Some((1, (i == 0) as u32)); } });
                row(ui, "Clear clipboard", "After copying a secret", &mut |ui| {
                    let opts = [(15, "15s"), (30, "30s"), (60, "60s"), (0, "Off")];
                    let labels: Vec<&str> = opts.iter().map(|o| o.1).collect();
                    if let Some(i) = seg(ui, &labels, opts.iter().position(|o| o.0 == clip), false) { set = Some((2, opts[i].0)); }
                });
                row(ui, "Unlock with PIN", &match &pin { Some(w) => format!("On for this PC · {} digits", w.len), None => "Instead of the master password, this PC only".into() }, &mut |ui| {
                    if pin.is_some() {
                        if button(ui, "Turn off", None, Bk::Bad, 30.0, false).clicked() { self.dlg = Some(Dlg::Confirm { title: "Turn off PIN?".into(), text: "You'll unlock with your master password again.".into(), ok: "Turn off".into(), bad: true, act: Act::TurnOffPin }); }
                        if button(ui, "Change", None, Bk::Plain, 30.0, false).clicked() { self.dlg = Some(Dlg::SetPin { master: String::new(), pin: String::new(), pin2: String::new(), err: String::new() }); }
                    } else if button(ui, "Set up", Some(Ic::Lock), Bk::Plain, 30.0, false).clicked() { self.dlg = Some(Dlg::SetPin { master: String::new(), pin: String::new(), pin2: String::new(), err: String::new() }); }
                });
                if cfg!(windows) {
                    let on = hello_on;
                    row(ui, "Windows Hello", if on { "On · face, fingerprint or Windows PIN" } else { "Unlock with your face, fingerprint or Windows PIN" }, &mut |ui| {
                        if on {
                            if button(ui, "Turn off", None, Bk::Bad, 30.0, false).clicked() { store::clear_hello(); hello::delete(); self.flash("WINDOWS HELLO TURNED OFF", false); }
                        } else if ui.add_enabled_ui(!self.busy(), |ui| button(ui, "Turn on", Some(Ic::Shield), Bk::Plain, 30.0, false)).inner.clicked() { self.enable_hello(); }
                    });
                }
                row(ui, "Master password", "Re-encrypts with a new key", &mut |ui| {
                    if button(ui, "Change", Some(Ic::Key), Bk::Plain, 30.0, false).clicked() { self.dlg = Some(Dlg::Master { cur: String::new(), new: String::new(), new2: String::new(), err: String::new() }); }
                });
                if let Some((k, v)) = set {
                    if let Some(s) = self.sess.as_mut() { match k { 0 => s.vault.settings.autolock = v, 1 => s.vault.settings.lock_hidden = v == 1, _ => s.vault.settings.clip = v } }
                    self.persist();
                }
            });

            group_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                head(ui, "Quick search");
                let mut toggle = None;
                row(ui, "Ctrl+Shift+Space", if cfg!(windows) { "Search from anywhere · closing keeps it in the tray" } else { "Search from anywhere · Enter copies" }, &mut |ui| {
                    if let Some(i) = seg(ui, &["On", "Off"], Some(if self.cfg.quick { 0 } else { 1 }), false) { toggle = Some(i == 0); }
                });
                if let Some(v) = toggle { self.cfg.quick = v; store::save_config(&self.cfg); self.setup_background(); if v && self.hotkey.is_none() { self.flash("ANOTHER APP IS USING CTRL+SHIFT+SPACE", true); } }
            });

            group_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                head(ui, "Vault file");
                row(ui, "Location", &path.display().to_string(), &mut |ui| {
                    if button(ui, "Move", None, Bk::Plain, 30.0, false).on_hover_text("Save the vault somewhere else, e.g. a shared folder on your other PC").clicked() { self.move_vault(); }
                    if button(ui, "", Some(Ic::Folder), Bk::Plain, 30.0, false).on_hover_text("Show in Explorer").clicked() { store::open_folder(&path); }
                });
                row(ui, "Backup", "Encrypted copy, opens with your master password", &mut |ui| {
                    if button(ui, "Save", Some(Ic::Down), Bk::Go, 30.0, false).clicked() { self.export_backup(); }
                });
                let bdir = self.cfg.backup_dir.clone();
                let mut bchange: Option<Option<PathBuf>> = None;
                row(ui, "Automatic backups", &match &bdir { Some(d) => format!("Last 10 kept · {}", d.display()), None => "Off · hourly copies to a folder you pick".into() }, &mut |ui| {
                    if bdir.is_some() {
                        if button(ui, "Off", None, Bk::Plain, 30.0, false).clicked() { bchange = Some(None); }
                        if button(ui, "", Some(Ic::Folder), Bk::Plain, 30.0, false).on_hover_text("Show in Explorer").clicked() { store::open_folder(bdir.as_ref().unwrap()); }
                    } else if button(ui, "Choose folder", Some(Ic::Folder), Bk::Plain, 30.0, false).clicked() {
                        if let Some(d) = rfd::FileDialog::new().pick_folder() { bchange = Some(Some(d)); }
                    }
                });
                if let Some(v) = bchange {
                    self.cfg.backup_dir = v; store::save_config(&self.cfg); self.backup_cache = None;
                    if self.cfg.backup_dir.is_some() { if let Ok(Some(b)) = store::read_blob(&path) { self.auto_backup(&b); } self.flash("AUTOMATIC BACKUPS ON", false); } else { self.flash("AUTOMATIC BACKUPS OFF", false); }
                }
                row(ui, "Restore", "Replace this vault with a backup", &mut |ui| {
                    if button(ui, "Restore", Some(Ic::Up), Bk::Plain, 30.0, false).clicked() {
                        if let Some(p) = rfd::FileDialog::new().add_filter("NXT Vault backup", &["json", "nxtvault"]).pick_file() {
                            match store::read_blob(&p) {
                                Ok(Some(b)) if b.valid() => self.dlg = Some(Dlg::Confirm { title: "Replace this vault?".into(), text: format!("Everything here is replaced by the backup{}. You'll unlock it with the backup's master password.", b.saved.as_ref().map(|s| format!(" from {}", &s[..10.min(s.len())])).unwrap_or_default()), ok: "Replace".into(), bad: true, act: Act::Restore(p) }),
                                _ => self.flash("THAT FILE IS NOT AN NXT VAULT BACKUP", true),
                            }
                        }
                    }
                });
                row(ui, "Import text list", "A list from Notepad, pasted or opened", &mut |ui| {
                    if button(ui, "Import", Some(Ic::Note), Bk::Plain, 30.0, false).clicked() { self.dlg = Some(Dlg::TextImport { text: String::new(), skip: HashSet::new() }); }
                });
                row(ui, "Import CSV", "Chrome, Edge, Firefox, Bitwarden, 1Password", &mut |ui| {
                    if button(ui, "Import", Some(Ic::Up), Bk::Plain, 30.0, false).clicked() { self.import_csv(); }
                });
                row(ui, "Export CSV", "Plain text, not encrypted", &mut |ui| {
                    if button(ui, "Export", Some(Ic::Alert), Bk::Plain, 30.0, false).clicked() { self.dlg = Some(Dlg::Confirm { title: "Export as plain text?".into(), text: "The CSV file is not encrypted: anyone who opens it can read every password. Use it to move to another manager, then delete it.".into(), ok: "Export CSV".into(), bad: true, act: Act::ExportCsv }); }
                });
            });

            group_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                head(ui, "Updates");
                let (avail, note, busy, inst) = (self.update.clone(), self.upd_note.clone(), self.upd_rx.is_some(), self.upd_installing);
                let checked = self.cfg.update_checked.map(|t| c::ago(t as f64 * 1000.0).to_lowercase());
                // errors go on their own line below the row, so they never crowd the buttons
                let sub = match (&avail, &note) {
                    (_, Some((n, false))) => n.clone(),
                    (Some(r), _) => format!("{} is out", r.version),
                    (None, _) => match &checked { Some(a) => format!("Up to date · checked {a}"), None => "Not checked yet".into() },
                };
                let (mut go, mut chk) = (false, false);
                row(ui, &format!("Version {}", update::current()), &sub, &mut |ui| {
                    if let Some(r) = &avail {
                        if update::can_install() {
                            if ui.add_enabled_ui(!busy, |ui| button(ui, if inst { "Updating…" } else { "Update now" }, Some(Ic::Down), Bk::Go, 30.0, false)).inner.clicked() { go = true; }
                        }
                        if !r.page.is_empty() { ui.hyperlink_to(RichText::new("WHAT'S NEW").color(CYAN_T).size(12.0), &r.page); }
                    } else if ui.add_enabled_ui(!busy, |ui| button(ui, if busy { "Checking…" } else { "Check now" }, None, Bk::Plain, 30.0, false)).inner.clicked() { chk = true; }
                });
                if let Some((n, true)) = &note {
                    Frame::new().inner_margin(Margin { left: 12, right: 12, top: 0, bottom: 8 }).show(ui, |ui| ui.add(egui::Label::new(RichText::new(n).color(BAD_INK).size(13.0)).wrap()));
                }
                let mut auto = None;
                row(ui, "Check automatically", "Once a day, from GitHub", &mut |ui| {
                    if let Some(i) = seg(ui, &["On", "Off"], Some(if self.cfg.auto_update { 0 } else { 1 }), false) { auto = Some(i == 0); }
                });
                if let Some(v) = auto { self.cfg.auto_update = v; store::save_config(&self.cfg); }
                if go { self.install_update(); }
                if chk { self.check_update(false); }
            });

            group_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                head(ui, "Danger zone");
                row(ui, "Delete vault", "Erases the vault file and this PC's PIN", &mut |ui| {
                    if button(ui, "Delete", Some(Ic::Trash), Bk::Bad, 30.0, false).clicked() { self.dlg = Some(Dlg::Wipe { typed: String::new(), err: String::new() }); }
                });
            });
            ui.vertical_centered(|ui| { ui.label(RichText::new(format!("NXT Vault {} · no account", env!("CARGO_PKG_VERSION"))).color(INK4).size(12.5)); });
        });
    }

    fn move_vault(&mut self) {
        let Some(p) = rfd::FileDialog::new().set_file_name("vault.nxtvault").add_filter("NXT Vault", &["nxtvault"]).save_file() else { return };
        let old = self.path();
        if p == old { return; }
        if p.exists() { return self.flash("A FILE IS ALREADY THERE · USE OPEN A VAULT FILE ON THE LOCK SCREEN", true); }
        self.cfg.vault_path = Some(p.clone());
        if let Some(s) = self.sess.as_mut() { s.loaded_saved = None; }
        // write at the new place first; keep the old file as a backup copy
        let Some(s) = self.sess.as_mut() else { return };
        let blob = c::seal(&s.key, &s.salt, s.iter, &s.vault);
        match store::write_blob(&p, &blob) {
            Ok(()) => { s.loaded_saved = blob.saved.clone(); store::save_config(&self.cfg); let _ = std::fs::rename(&old, old.with_extension("nxtvault.moved")); self.flash("VAULT MOVED", false); }
            Err(e) => { self.cfg.vault_path = Some(old); self.flash(&e, true); }
        }
    }
    fn export_backup(&mut self) {
        let name = format!("nxt-vault-backup-{}.json", &c::iso_now()[..10]);
        let Some(p) = rfd::FileDialog::new().set_file_name(&name).add_filter("Backup", &["json"]).save_file() else { return };
        let Some(s) = self.sess.as_ref() else { return };
        let blob = c::seal(&s.key, &s.salt, s.iter, &s.vault);
        match std::fs::write(&p, serde_json::to_vec(&blob).unwrap_or_default()) {
            Ok(()) => {
                self.cfg.last_manual_backup = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok().map(|d| d.as_secs());
                store::save_config(&self.cfg); self.backup_cache = None;
                self.flash("BACKUP SAVED", false)
            }
            Err(e) => self.flash(&format!("BACKUP FAILED: {e}"), true),
        }
    }
    fn import_csv(&mut self) {
        let Some(p) = rfd::FileDialog::new().add_filter("CSV", &["csv"]).pick_file() else { return };
        let text = match std::fs::read_to_string(&p) { Ok(t) => t, Err(_) => return self.flash("CAN'T READ THAT FILE", true) };
        match c::import_csv(&text) {
            Ok(items) => {
                let n = items.len();
                if let Some(s) = self.sess.as_mut() { s.vault.items.extend(items); }
                self.persist(); self.tab = Tab::Vault; self.detail = false;
                self.flash(&format!("IMPORTED {n} {}", if n == 1 { "ITEM" } else { "ITEMS" }), false);
            }
            Err(e) => self.flash(e, true),
        }
    }

    /* -------------------------------------------------------------- dialogs */
    fn dialogs(&mut self, ctx: &egui::Context) {
        if self.dlg.is_none() { return; }
        let busy = self.busy();
        let mut close = false; let mut run: Option<Act> = None; let mut submit = false;
        let modal = egui::Modal::new(egui::Id::new("dlg")).backdrop_color(Color32::from_black_alpha(150))
            .frame(Frame::new().fill(BG).stroke(Stroke::new(1.0, LINE)).corner_radius(CornerRadius::same(6)).inner_margin(Margin::same(16)));
        let resp = modal.show(ctx, |ui| {
            ui.set_width(if matches!(self.dlg, Some(Dlg::TextImport { .. })) { 380.0 } else { 330.0 });
            ui.spacing_mut().item_spacing.y = 7.0;
            let enter = ui.input(|i| i.key_pressed(K::Enter));
            let (title, ok_label, bad) = match self.dlg.as_mut().unwrap() {
                Dlg::Confirm { title, text, ok, bad, act } => {
                    ui.label(caps(title, 19.0, INK));
                    ui.label(RichText::new(text.as_str()).color(INK3).size(15.0));
                    if enter { run = Some(act.clone()); }
                    (String::new(), ok.clone(), *bad)
                }
                Dlg::SetPin { master, pin, pin2, err } => {
                    ui.label(caps("Unlock with a PIN", 19.0, INK));
                    ui.label(RichText::new("4 to 8 digits. It works only on this PC. After 5 wrong tries it's removed and you need your master password.").color(INK3).size(14.5));
                    lbl(ui, "Master password"); input(ui, master, "", true, false, "p0");
                    ui.columns(2, |cols| { lbl(&mut cols[0], "New PIN"); input(&mut cols[0], pin, "", true, false, "p1"); lbl(&mut cols[1], "Repeat PIN"); input(&mut cols[1], pin2, "", true, false, "p2"); });
                    pin.retain(|c| c.is_ascii_digit()); pin.truncate(8); pin2.retain(|c| c.is_ascii_digit()); pin2.truncate(8);
                    ui.label(caps(err, 11.5, BAD));
                    if enter { submit = true; }
                    (String::new(), "Save PIN".into(), false)
                }
                Dlg::Master { cur, new, new2, err } => {
                    ui.label(caps("Change master password", 19.0, INK));
                    lbl(ui, "Current password"); input(ui, cur, "", true, false, "m0");
                    lbl(ui, "New password"); input(ui, new, "", true, false, "m1");
                    strength_bar(ui, c::strength(new), None);
                    lbl(ui, "Repeat new password"); input(ui, new2, "", true, false, "m2");
                    ui.label(caps(err, 11.5, BAD));
                    if enter { submit = true; }
                    (String::new(), "Change".into(), false)
                }
                Dlg::TextImport { text, skip } => {
                    ui.label(caps("Import a text list", 19.0, INK));
                    ui.label(RichText::new("Paste your list or open the .txt file. One entry per line, like  Amazon - me@email.com - password, or blocks with user: and pass: lines. You'll see what was found before anything is added.").color(INK3).size(14.0));
                    if button(ui, "Open .txt file…", Some(Ic::Folder), Bk::Plain, 30.0, false).clicked() {
                        if let Some(p) = rfd::FileDialog::new().add_filter("Text", &["txt", "text", "md", "csv"]).pick_file() {
                            if let Ok(t) = std::fs::read_to_string(&p) { *text = t; }
                        }
                    }
                    ScrollArea::vertical().id_salt("ti-text").max_height(120.0).show(ui, |ui| {
                        ui.add(TextEdit::multiline(text).id(egui::Id::new("ti")).desired_rows(5).desired_width(ui.available_width())
                            .hint_text(RichText::new("Paste here (Ctrl+V)").color(INK4)).font(FontId::monospace(12.5)).text_color(INK2).margin(Margin::symmetric(8, 6)).background_color(FIELD));
                    });
                    let (found, skipped) = c::parse_text_list(text);
                    if !text.trim().is_empty() {
                        ui.label(caps(&format!("Found {} {}{}", found.len(), if found.len() == 1 { "entry" } else { "entries" }, if skipped.is_empty() { String::new() } else { format!(" · {} lines skipped", skipped.len()) }), 11.5, if found.is_empty() { BAD } else { CYAN_T }));
                        ScrollArea::vertical().id_salt("ti-prev").max_height(170.0).show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            for p in &found {
                                let key = format!("{}\u{1}{}", p.name, p.pass);
                                let off = skip.contains(&key);
                                Frame::new().fill(if off { BG } else { FIELD }).stroke(Stroke::new(1.0, LINE2)).corner_radius(CornerRadius::same(R)).inner_margin(Margin::symmetric(8, 5)).show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        let mut j = caps(&p.name, 13.0, if off { INK4 } else { INK }); j.wrap = egui::text::TextWrapping::truncate_at_width(130.0);
                                        ui.label(j);
                                        let detail = [p.user.as_str(), p.url.as_str()].iter().filter(|x| !x.is_empty()).cloned().collect::<Vec<_>>().join(" · ");
                                        let mut d = LayoutJob::single_section(detail, TextFormat { font_id: FontId::new(13.5, FontFamily::Proportional), color: INK3, ..Default::default() });
                                        d.wrap = egui::text::TextWrapping::truncate_at_width(ui.available_width() - 70.0);
                                        ui.label(d);
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            if off { if ibtn(ui, Ic::Plus, "Include", None).clicked() { skip.remove(&key); } ui.label(caps("Skipped", 10.5, INK4)); }
                                            else { if ibtn(ui, Ic::Trash, "Leave this one out", None).clicked() { skip.insert(key.clone()); } ui.label(RichText::new(format!("{} chars", p.pass.chars().count())).color(INK4).size(12.5)); }
                                        });
                                    });
                                });
                            }
                            for l in skipped.iter().take(6) {
                                let mut j = LayoutJob::single_section(format!("skipped: {l}"), TextFormat { font_id: FontId::monospace(11.5), color: INK4, ..Default::default() });
                                j.wrap = egui::text::TextWrapping::truncate_at_width(ui.available_width());
                                ui.label(j);
                            }
                        });
                    }
                    let n = found.iter().filter(|p| !skip.contains(&format!("{}\u{1}{}", p.name, p.pass))).count();
                    (String::new(), if n > 0 { format!("Import {n}") } else { "Import".into() }, false)
                }
                Dlg::SavePreset { name } => {
                    ui.label(caps("Save generator preset", 19.0, INK));
                    ui.label(RichText::new("Saves the current length, character choices and mode under a name, e.g. Bank, Steam or Wi-Fi.").color(INK3).size(14.5));
                    lbl(ui, "Name"); let r = input(ui, name, "e.g. Bank", false, false, "preset");
                    if name.is_empty() && !ui.memory(|m| m.focused().is_some()) { r.request_focus(); }
                    if enter { submit = true; }
                    (String::new(), "Save".into(), false)
                }
                Dlg::Wipe { typed, err } => {
                    ui.label(caps("Delete the vault?", 19.0, INK));
                    ui.label(RichText::new("The vault file and this PC's PIN are erased. Backups you saved are not touched.").color(INK3).size(15.0));
                    lbl(ui, "Type DELETE to confirm"); input(ui, typed, "", false, false, "wipe");
                    ui.label(caps(err, 11.5, BAD));
                    if enter { submit = true; }
                    (String::new(), "Delete vault".into(), true)
                }
            };
            let _ = title;
            ui.add_space(4.0);
            ui.columns(2, |cols| {
                if button(&mut cols[0], "Cancel", None, Bk::Plain, 38.0, true).clicked() { close = true; }
                let label = if busy { "Working…".to_string() } else { ok_label };
                if cols[1].add_enabled_ui(!busy, |ui| button(ui, &label, None, if bad { Bk::Bad } else { Bk::Go }, 38.0, true)).inner.clicked() {
                    match self.dlg.as_ref().unwrap() { Dlg::Confirm { act, .. } => run = Some(act.clone()), _ => submit = true }
                }
            });
        });
        if resp.should_close() && !busy { close = true; }
        if close { self.dlg = None; return; }
        if let Some(a) = run { self.dlg = None; self.run_act(a); return; }
        if submit && !busy { self.submit_dialog(); }
    }
    fn submit_dialog(&mut self) {
        let path = self.path();
        match self.dlg.as_mut() {
            Some(Dlg::SetPin { master, pin, pin2, err }) => {
                if master.is_empty() { *err = "ENTER YOUR MASTER PASSWORD".into(); return; }
                if !(4..=8).contains(&pin.len()) { *err = "THE PIN MUST BE 4 TO 8 DIGITS".into(); return; }
                if c::weak_pin(pin) { *err = "PICK A LESS OBVIOUS PIN".into(); return; }
                if pin != pin2 { *err = "THE TWO PINS DO NOT MATCH".into(); return; }
                let (m, p) = (master.clone(), pin.clone());
                self.start_job("WORKING", move || {
                    let Ok(Some(blob)) = store::read_blob(&path) else { return Job::PinSet(Err("VAULT FILE NOT FOUND".into())) };
                    match c::open_with_password(&m, &blob) {
                        Some((key, salt, _)) => { store::write_pin(&c::wrap_pin(&key, &salt, &p)); Job::PinSet(Ok(())) }
                        None => Job::PinSet(Err("MASTER PASSWORD IS WRONG".into())),
                    }
                });
            }
            Some(Dlg::Master { cur, new, new2, err }) => {
                if cur.is_empty() || new.is_empty() { *err = "FILL IN BOTH PASSWORDS".into(); return; }
                if new.chars().count() < 10 { *err = "USE AT LEAST 10 CHARACTERS".into(); return; }
                if c::strength(new) < 2 { *err = "TOO EASY TO GUESS".into(); return; }
                if new != new2 { *err = "THE NEW PASSWORDS DO NOT MATCH".into(); return; }
                let (a, b) = (cur.clone(), new.clone());
                self.start_job("WORKING", move || {
                    let Ok(Some(blob)) = store::read_blob(&path) else { return Job::MasterChanged(Err("VAULT FILE NOT FOUND".into())) };
                    if c::open_with_password(&a, &blob).is_none() { return Job::MasterChanged(Err("CURRENT PASSWORD IS WRONG".into())); }
                    let salt = c::rand_bytes::<16>().to_vec();
                    Job::MasterChanged(Ok((c::derive(b.as_bytes(), &salt, c::ITER), salt)))
                });
            }
            Some(Dlg::TextImport { text, skip }) => {
                let (mut found, _) = c::parse_text_list(text);
                found.retain(|p| !skip.contains(&format!("{}\u{1}{}", p.name, p.pass)));
                if found.is_empty() { return; }
                let n = found.len();
                let items: Vec<Item> = found.iter().map(c::parsed_to_item).collect();
                zeroize::Zeroize::zeroize(text);
                self.dlg = None;
                if let Some(s) = self.sess.as_mut() { s.vault.items.extend(items); }
                self.persist(); self.tab = Tab::Vault; self.detail = false; self.cat = "all".into();
                self.flash(&format!("IMPORTED {n} · NOW DELETE THE NOTEPAD FILE"), false);
            }
            Some(Dlg::SavePreset { name }) => {
                let n: String = name.trim().chars().take(24).collect();
                if n.is_empty() { return; }
                let opts = self.gopts.clone();
                self.dlg = None;
                if let Some(s) = self.sess.as_mut() { s.vault.settings.presets.retain(|p| p.name != n); s.vault.settings.presets.push(c::Preset { name: n, opts }); }
                self.persist(); self.flash("PRESET SAVED", false);
            }
            Some(Dlg::Wipe { typed, err }) => {
                if typed.trim().to_uppercase() != "DELETE" { *err = "TYPE DELETE TO CONFIRM".into(); return; }
                self.dlg = None;
                self.run_act(Act::Wipe);
            }
            _ => {}
        }
    }
    fn run_act(&mut self, a: Act) {
        match a {
            Act::Delete(id) => {
                if let Some(s) = self.sess.as_mut() { s.vault.items.retain(|x| x.id != id); s.vault.deleted.insert(id, c::now_ms()); }
                self.edit = None; self.detail = false; self.sel = None;
                self.persist(); self.flash("ITEM DELETED", false);
            }
            Act::ExportCsv => {
                let name = format!("nxt-vault-{}.csv", &c::iso_now()[..10]);
                if let Some(p) = rfd::FileDialog::new().set_file_name(&name).add_filter("CSV", &["csv"]).save_file() {
                    match std::fs::write(&p, c::export_csv(self.items())) { Ok(()) => self.flash("CSV SAVED · DELETE IT WHEN DONE", false), Err(e) => self.flash(&format!("EXPORT FAILED: {e}"), true) }
                }
            }
            Act::Restore(p) => {
                match store::read_blob(&p) {
                    Ok(Some(b)) if b.valid() => match store::write_blob(&self.path(), &b) {
                        Ok(()) => { store::clear_pin(); store::clear_hello(); self.lock("BACKUP RESTORED · UNLOCK WITH ITS PASSWORD"); }
                        Err(e) => self.flash(&e, true),
                    },
                    _ => self.flash("THAT FILE IS NOT AN NXT VAULT BACKUP", true),
                }
            }
            Act::Wipe => {
                let p = self.path();
                let _ = std::fs::remove_file(&p);
                store::clear_pin(); store::clear_hello(); hello::delete();
                self.lock("VAULT DELETED");
            }
            Act::TurnOffPin => { store::clear_pin(); self.flash("PIN TURNED OFF", false); }
        }
    }

    fn draw_toast(&mut self, ctx: &egui::Context) {
        let Some((t, bad, at)) = &self.toast else { return };
        let age = at.elapsed().as_secs_f32();
        if age > 2.8 { self.toast = None; return; }
        let alpha = if age > 2.4 { 1.0 - (age - 2.4) / 0.4 } else { 1.0 };
        ctx.request_repaint_after(Duration::from_millis(if age > 2.3 { 30 } else { 200 }));
        let bottom = if self.sess.is_some() { -72.0 } else { -24.0 };
        egui::Area::new(egui::Id::new("toast")).order(egui::Order::Tooltip).anchor(Align2::CENTER_BOTTOM, vec2(0.0, bottom)).interactable(false).show(ctx, |ui| {
            Frame::new().fill(Color32::from_rgb(0x12, 0x13, 0x1b).gamma_multiply(alpha)).stroke(Stroke::new(1.0, LINE.gamma_multiply(alpha))).corner_radius(CornerRadius::same(R)).inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                    ui.painter().circle_filled(r.center(), 4.0, (if *bad { BAD } else { GOOD }).gamma_multiply(alpha));
                    ui.label(caps(t, 12.0, INK.gamma_multiply(alpha)));
                });
            });
        });
    }
}

#[allow(dead_code)]
fn _unused(_: Vec2) {}
