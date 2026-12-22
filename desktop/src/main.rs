// No console window.
#![cfg_attr(not(test), windows_subsystem = "windows")]

mod actions;
mod ai;
mod app;
mod cal;
mod desk;
mod deskapp;
mod clip;
mod model;
mod google;
mod pair;
mod settings;
mod startmenu;
mod sync;
mod time;
mod tradition;
mod update;
mod wall;

use eframe::egui::{self, Color32, FontData, FontDefinitions, FontFamily, FontId, TextStyle, Theme, Visuals};
use std::sync::Arc;

/// Fonts come from Windows itself: nothing embedded, native look.
fn fonts() -> FontDefinitions {
    let dir = std::path::Path::new(&std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into())).join("Fonts");
    let mut f = FontDefinitions::empty();
    let mut load = |name: &str, file: &str| {
        let ok = std::fs::read(dir.join(file)).map(|b| f.font_data.insert(name.into(), Arc::new(FontData::from_owned(b)))).is_ok();
        ok.then(|| name.to_string())
    };
    let ui = load("ui", "segoeui.ttf");
    let bold = load("bold", "seguisb.ttf");
    let sym = load("sym", "seguisym.ttf");
    let icons = load("icons", "segmdl2.ttf");
    let mono = load("mono", "consola.ttf");
    let chain = |first: &[&Option<String>]| first.iter().filter_map(|x| (*x).clone()).collect::<Vec<_>>();
    f.families.insert(FontFamily::Proportional, chain(&[&ui, &sym, &icons]));
    f.families.insert(FontFamily::Monospace, chain(&[&mono, &ui, &sym]));
    f.families.insert(FontFamily::Name("bold".into()), chain(&[&bold, &ui, &sym]));
    f.families.insert(FontFamily::Name("icons".into()), chain(&[&icons, &sym, &ui]));
    f
}

/// The app's look; `contrast` = stronger greys and lines (Settings → Appearance → High contrast).
/// `accent`: the chosen button colour (selected chips, highlights, the main buttons); None = ink.
pub fn style(ctx: &egui::Context, contrast: bool, accent: Option<Color32>) {
    for theme in [Theme::Light, Theme::Dark] {
        let dark = theme == Theme::Dark;
        let (bg, fg, mute, line, soft) = if dark {
            (Color32::from_rgb(14, 14, 14), Color32::from_rgb(236, 236, 236), Color32::from_rgb(119, 119, 119), Color32::from_rgb(34, 34, 34), Color32::from_rgb(28, 28, 28))
        } else {
            (Color32::from_rgb(250, 250, 250), Color32::from_rgb(17, 17, 17), Color32::from_rgb(138, 138, 138), Color32::from_rgb(233, 233, 233), Color32::from_rgb(240, 240, 240))
        };
        let (fg, mute, line) = if !contrast {
            (fg, mute, line)
        } else if dark {
            (Color32::WHITE, Color32::from_rgb(189, 189, 189), Color32::from_rgb(106, 106, 106))
        } else {
            (Color32::BLACK, Color32::from_rgb(74, 74, 74), Color32::from_rgb(154, 154, 154))
        };
        let mut v = if dark { Visuals::dark() } else { Visuals::light() };
        v.panel_fill = bg;
        v.window_fill = bg;
        v.extreme_bg_color = bg;
        v.faint_bg_color = soft;
        v.override_text_color = Some(fg);
        v.weak_text_color = Some(mute);
        v.hyperlink_color = fg;
        v.window_stroke = egui::Stroke::new(1.0, line);
        v.window_shadow = egui::Shadow::NONE;
        v.popup_shadow = egui::Shadow::NONE;
        v.selection.bg_fill = if dark { Color32::from_rgb(70, 70, 70) } else { Color32::from_rgb(210, 210, 210) };
        v.selection.stroke = egui::Stroke::new(1.0, fg);
        if let Some(a) = accent {
            // text on it: white on dark colours, near-black on light ones
            let lum = 0.2126 * a.r() as f32 + 0.7152 * a.g() as f32 + 0.0722 * a.b() as f32;
            v.selection.bg_fill = a;
            v.selection.stroke = egui::Stroke::new(1.0, if lum > 150.0 { Color32::from_rgb(17, 17, 17) } else { Color32::WHITE });
        }
        v.text_cursor.stroke = egui::Stroke::new(1.5, fg);
        let w = &mut v.widgets;
        w.noninteractive.bg_stroke = egui::Stroke::new(1.0, line);
        w.noninteractive.fg_stroke = egui::Stroke::new(1.0, fg);
        for s in [&mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
            s.corner_radius = 8.into();
            s.expansion = 0.0;
            s.fg_stroke = egui::Stroke::new(1.0, fg);
        }
        w.inactive.weak_bg_fill = Color32::TRANSPARENT;
        w.inactive.bg_fill = soft;
        w.inactive.bg_stroke = egui::Stroke::new(1.0, line);
        w.hovered.weak_bg_fill = soft;
        w.hovered.bg_fill = soft;
        w.hovered.bg_stroke = egui::Stroke::new(1.0, mute);
        w.active.weak_bg_fill = line;
        w.active.bg_fill = line;
        w.active.bg_stroke = egui::Stroke::new(1.0, fg);
        w.open.weak_bg_fill = soft;
        ctx.set_visuals_of(theme, v);
        ctx.style_mut_of(theme, |s| {
            // Softer, slower fades and folds (egui eases these in and out).
            s.animation_time = 0.2;
            s.spacing.item_spacing = egui::vec2(8.0, 6.0);
            s.spacing.button_padding = egui::vec2(10.0, 5.0);
            s.spacing.interact_size.y = 28.0;
            s.text_styles = [
                (TextStyle::Body, FontId::proportional(15.0)),
                (TextStyle::Button, FontId::proportional(14.5)),
                (TextStyle::Small, FontId::proportional(12.0)),
                (TextStyle::Monospace, FontId::monospace(13.0)),
                (TextStyle::Heading, FontId::new(22.0, FontFamily::Name("bold".into()))),
            ]
            .into();
        });
    }
}

/// The app icon (rounded black square with three lines), drawn in code.
fn icon() -> egui::IconData {
    let n = 64usize;
    let mut rgba = vec![0u8; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let r = 14.0;
            let cx = fx.clamp(r, n as f32 - r);
            let cy = fy.clamp(r, n as f32 - r);
            let inside = (fx - cx).powi(2) + (fy - cy).powi(2) <= r * r;
            let line = |y0: f32, x1: f32| (fy - y0).abs() <= 2.3 && fx >= 20.0 && fx <= x1;
            let px = &mut rgba[(y * n + x) * 4..][..4];
            if inside {
                px.copy_from_slice(if line(22.0, 44.0) || line(32.0, 44.0) || line(42.0, 35.0) { &[250, 250, 250, 255] } else { &[17, 17, 17, 255] });
            }
        }
    }
    egui::IconData { rgba, width: n as u32, height: n as u32 }
}

fn main() -> eframe::Result {
    // `memory.exe --background`: no window, just keeps the calendar wallpaper current.
    // Developer check (not Windows): the live calendar with sample data, no wallpaper changes.
    #[cfg(all(not(windows), debug_assertions))]
    if std::env::args().any(|a| a == "--desk-demo") {
        let shared = std::sync::Arc::new(std::sync::Mutex::new(deskapp::Shared { notes: model::Store::load().notes, cal: cal::CalStore::load(), settings: settings::Settings::load(), rev: 0 }));
        return deskapp::run(shared, Default::default()).map_err(|e| eframe::Error::AppCreation(e.into()));
    }
    update::catch_panics(); // a crash leaves a note that's shown on the next start
    if std::env::args().any(|a| a == "--background") {
        wall::run_background();
        return Ok(());
    }
    // A newer Memory-X.Y.Z.exe opened next to Memory.exe becomes Memory.exe.
    if update::promote() {
        return Ok(());
    }
    // A new version that keeps failing to start is swapped back for the previous one.
    if update::on_start() {
        return Ok(());
    }
    startmenu::add(icon());
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Memory")
            .with_app_id("Memory")
            .with_inner_size([1040.0, 720.0])
            .with_min_inner_size([420.0, 480.0])
            .with_icon(icon()),
        // Ctrl+V/C/X are handled in clip.rs (more reliable paste on Windows).
        clipboard_shortcuts: false,
        ..Default::default()
    };
    eframe::run_native(
        "Memory",
        options,
        Box::new(|cc| {
            cc.egui_ctx.set_fonts(fonts());
            style(&cc.egui_ctx, false, None);
            let mut app = app::MemoryApp::new(&cc.egui_ctx);
            app.open_from_args(&std::env::args().collect::<Vec<_>>());
            Ok(Box::new(app))
        }),
    )
}
