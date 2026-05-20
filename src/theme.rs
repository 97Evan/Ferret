use egui::Color32;

pub struct Palette {
    pub bg: Color32,
    pub panel: Color32,
    pub input: Color32,
    pub surface: Color32,
    pub hdg_bg: Color32,
    pub border: Color32,
    pub accent: Color32,
    pub accent_h: Color32,
    pub text: Color32,
    pub dim: Color32,
    pub hi: Color32,
    pub sel: Color32,
}

pub static DARK: Palette = Palette {
    bg: Color32::from_rgb(0x1e, 0x1f, 0x22),
    panel: Color32::from_rgb(0x2b, 0x2d, 0x30),
    input: Color32::from_rgb(0x18, 0x19, 0x1c),
    surface: Color32::from_rgb(0x37, 0x39, 0x3f),
    hdg_bg: Color32::from_rgb(0x31, 0x34, 0x38),
    border: Color32::from_rgb(0x4a, 0x4d, 0x52),
    accent: Color32::from_rgb(0x3d, 0x7e, 0xbf),
    accent_h: Color32::from_rgb(0x4a, 0x9f, 0xd4),
    text: Color32::from_rgb(0xbc, 0xbe, 0xc4),
    dim: Color32::from_rgb(0x6f, 0x73, 0x7a),
    hi: Color32::from_rgb(0xdf, 0xe1, 0xe5),
    sel: Color32::from_rgb(0x2e, 0x43, 0x74),
};

pub static LIGHT: Palette = Palette {
    bg: Color32::from_rgb(0xf4, 0xf4, 0xf5),
    panel: Color32::from_rgb(0xe8, 0xe8, 0xeb),
    input: Color32::from_rgb(0xff, 0xff, 0xff),
    surface: Color32::from_rgb(0xd8, 0xd8, 0xdc),
    hdg_bg: Color32::from_rgb(0xe0, 0xe0, 0xe3),
    border: Color32::from_rgb(0xc2, 0xc2, 0xc8),
    accent: Color32::from_rgb(0x00, 0x66, 0xcc),
    accent_h: Color32::from_rgb(0x00, 0x80, 0xff),
    text: Color32::from_rgb(0x1a, 0x1a, 0x2e),
    dim: Color32::from_rgb(0x71, 0x71, 0x7a),
    hi: Color32::from_rgb(0x09, 0x09, 0x0b),
    sel: Color32::from_rgb(0xbf, 0xdb, 0xfe),
};

pub const C_ERROR: Color32 = Color32::from_rgb(0xe0, 0x52, 0x52);
pub const C_DONE: Color32 = Color32::from_rgb(0x4c, 0xaf, 0x50);

pub fn apply_palette(ctx: &egui::Context, p: &Palette) {
    let mut v = ctx.global_style().visuals.clone();

    v.window_fill = p.bg;
    v.panel_fill = p.bg;
    v.faint_bg_color = p.panel;
    v.extreme_bg_color = p.input;
    v.code_bg_color = p.input;

    v.widgets.noninteractive.bg_fill = p.panel;
    v.widgets.noninteractive.weak_bg_fill = p.panel;
    v.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0, p.text);
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, p.border);

    v.widgets.inactive.bg_fill = p.surface;
    v.widgets.inactive.weak_bg_fill = p.input;
    v.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, p.text);
    v.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, p.border);

    v.widgets.hovered.bg_fill = p.accent_h;
    v.widgets.hovered.weak_bg_fill = p.surface;
    v.widgets.hovered.fg_stroke = egui::Stroke::new(1.0, p.hi);
    v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, p.accent_h);

    v.widgets.active.bg_fill = p.accent;
    v.widgets.active.weak_bg_fill = p.accent;
    v.widgets.active.fg_stroke = egui::Stroke::new(1.0, p.hi);
    v.widgets.active.bg_stroke = egui::Stroke::new(1.0, p.accent);

    v.widgets.open.bg_fill = p.accent;
    v.widgets.open.fg_stroke = egui::Stroke::new(1.0, p.hi);

    v.selection.bg_fill = p.sel;
    v.selection.stroke = egui::Stroke::new(1.0, p.accent_h);

    v.override_text_color = Some(p.text);

    ctx.set_visuals(v);
}
