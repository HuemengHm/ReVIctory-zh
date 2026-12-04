//! egui's bundled faces do not include Chinese. Keep them first for the HUD's
//! Latin text and use a Chinese face for missing glyphs in either UI language.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

pub(super) fn install(ctx: &egui::Context) {
    static FALLBACK: OnceLock<Option<Arc<egui::FontData>>> = OnceLock::new();
    let Some(face) = FALLBACK.get_or_init(load_face) else {
        return;
    };
    let mut fonts = egui::FontDefinitions::default();
    let name = "Chinese fallback";
    fonts.font_data.insert(name.to_owned(), Arc::clone(face));
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        fonts
            .families
            .entry(family)
            .or_default()
            .push(name.to_owned());
    }
    ctx.set_fonts(fonts);
}

fn load_face() -> Option<Arc<egui::FontData>> {
    // YaHei and SimSun ship with the base Windows 10/11 installation, including
    // English editions. Additional faces cover systems with a different setup.
    let system = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
        .join("Fonts");
    let faces = [
        "msyh.ttc",
        "simsun.ttc",
        "msjh.ttc",
        "simhei.ttf",
        "Deng.ttf",
    ];
    faces
        .iter()
        .find_map(|name| std::fs::read(system.join(name)).ok())
        .map(|bytes| Arc::new(egui::FontData::from_owned(bytes)))
}
