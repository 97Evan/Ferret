#![windows_subsystem = "windows"]

mod app;
mod ext_scan;
mod search;
mod theme;

use app::FerretApp;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Ferret")
            .with_inner_size([1100.0, 720.0])
            .with_min_inner_size([700.0, 480.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Ferret",
        options,
        Box::new(|cc| {
            // load JetBrains Mono
            let mut fonts = egui::FontDefinitions::default();
            fonts.font_data.insert(
                "JetBrains Mono".to_owned(),
                egui::FontData::from_static(include_bytes!("../assets/JetBrainsMono-Regular.ttf"))
                    .into(),
            );
            fonts.font_data.insert(
                "JetBrains Mono Bold".to_owned(),
                egui::FontData::from_static(include_bytes!("../assets/JetBrainsMono-Bold.ttf"))
                    .into(),
            );
            fonts
                .families
                .entry(egui::FontFamily::Monospace)
                .or_default()
                .insert(0, "JetBrains Mono".to_owned());
            fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default()
                .insert(0, "JetBrains Mono".to_owned());

            // Load system CJK font as fallback so Traditional Chinese labels render correctly.
            // JetBrains Mono has no CJK glyphs; without a fallback they show as □.
            let cjk_candidates = [
                r"C:\Windows\Fonts\msjh.ttc", // Microsoft JhengHei (Traditional Chinese)
                r"C:\Windows\Fonts\msyh.ttc", // Microsoft YaHei (fallback)
            ];
            for path in &cjk_candidates {
                if let Ok(data) = std::fs::read(path) {
                    fonts
                        .font_data
                        .insert("CJK".to_owned(), egui::FontData::from_owned(data).into());
                    fonts
                        .families
                        .entry(egui::FontFamily::Proportional)
                        .or_default()
                        .push("CJK".to_owned());
                    fonts
                        .families
                        .entry(egui::FontFamily::Monospace)
                        .or_default()
                        .push("CJK".to_owned());
                    break;
                }
            }

            cc.egui_ctx.set_fonts(fonts);

            Ok(Box::new(FerretApp::new(cc)))
        }),
    )
}
