use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use egui::{Rangef, RichText, Vec2};
use egui_table::{Column, TableState};

use crate::ext_scan::ExtScanner;
use crate::search::{SearchEngine, SearchEvent, SearchOpts};
use crate::theme::{apply_palette, C_DONE, C_ERROR, DARK, LIGHT};

// ── SearchInput ───────────────────────────────────────────────────────────────

struct SearchInput {
    dir_path: String,
    query: String,
    ext_filter: String,
    case_insensitive: bool,
    whole_word: bool,
    use_regex: bool,
}

impl SearchInput {
    fn new() -> Self {
        Self {
            dir_path: String::new(),
            query: String::new(),
            ext_filter: "all".into(),
            case_insensitive: true,
            whole_word: false,
            use_regex: false,
        }
    }

    fn to_opts(&self) -> SearchOpts {
        SearchOpts {
            case_insensitive: self.case_insensitive,
            whole_word: self.whole_word,
            use_regex: self.use_regex,
            file_type: self.ext_filter.clone(),
        }
    }

    fn validate(&self) -> (bool, bool) {
        (
            self.query.trim().is_empty(),
            self.dir_path.trim().is_empty(),
        )
    }
}

// ── FlashTimer ────────────────────────────────────────────────────────────────

struct FlashTimer {
    done_flash_until: Option<Instant>,
    dir_error_until: Option<Instant>,
    query_error_until: Option<Instant>,
    status_green_until: Option<Instant>,
}

impl FlashTimer {
    fn new() -> Self {
        Self {
            done_flash_until: None,
            dir_error_until: None,
            query_error_until: None,
            status_green_until: None,
        }
    }

    fn flash_done(&mut self) {
        self.done_flash_until = Some(Instant::now() + Duration::from_millis(1200));
    }

    fn flash_dir_error(&mut self) {
        self.dir_error_until = Some(Instant::now() + Duration::from_millis(3000));
    }

    fn flash_query_error(&mut self) {
        self.query_error_until = Some(Instant::now() + Duration::from_millis(3000));
    }

    fn flash_status_green(&mut self) {
        self.status_green_until = Some(Instant::now() + Duration::from_millis(1500));
    }

    fn is_done(&self) -> bool {
        self.done_flash_until.map_or(false, |t| Instant::now() < t)
    }
    fn is_status_green(&self) -> bool {
        self.status_green_until
            .map_or(false, |t| Instant::now() < t)
    }
    fn dir_has_error(&self) -> bool {
        self.dir_error_until.map_or(false, |t| Instant::now() < t)
    }
    fn query_has_error(&self) -> bool {
        self.query_error_until.map_or(false, |t| Instant::now() < t)
    }

    fn needs_repaint(&self) -> bool {
        self.is_done() || self.is_status_green() || self.dir_has_error() || self.query_has_error()
    }
}

fn fit_result_table_columns(
    ctx: &egui::Context,
    state_id: egui::Id,
    specs: &[(egui::Id, f32, f32); 3],
    target_width: f32,
) -> ([f32; 3], bool) {
    let min_total: f32 = specs.iter().map(|(_, _, min)| *min).sum();
    let target_width = target_width.max(min_total);
    let mut state = TableState::load(ctx, state_id).unwrap_or_default();
    let mut columns = Vec::with_capacity(specs.len());

    for (id, default_width, min_width) in specs {
        let other_min_total = min_total - min_width;
        let max_width = (target_width - other_min_total).max(*min_width);
        let width = state.col_widths.get(id).copied().unwrap_or(*default_width);

        columns.push(
            Column::new(width)
                .id(*id)
                .range(Rangef::new(*min_width, max_width))
                .resizable(true),
        );
    }

    Column::auto_size(&mut columns, target_width);

    let mut changed = false;
    let mut widths = [0.0; 3];
    for (idx, column) in columns.iter().enumerate() {
        widths[idx] = column.current;
        let id = specs[idx].0;
        let previous = state.col_widths.insert(id, column.current);
        if previous.map_or(true, |prev| (prev - column.current).abs() > 0.5) {
            changed = true;
        }
    }

    state.parent_width = Some(target_width);
    state.store(ctx, state_id);

    (widths, changed)
}

fn store_result_table_columns(
    ctx: &egui::Context,
    state_id: egui::Id,
    ids: [egui::Id; 3],
    widths: [f32; 3],
) {
    let mut state = TableState::load(ctx, state_id).unwrap_or_default();
    for (id, width) in ids.into_iter().zip(widths) {
        state.col_widths.insert(id, width);
    }
    state.parent_width = Some(widths.iter().sum());
    state.store(ctx, state_id);
}

// ── FerretApp ─────────────────────────────────────────────────────────────────

pub struct FerretApp {
    input: SearchInput,
    is_dark: bool,
    scale: f32,
    engine: SearchEngine,
    scanner: ExtScanner,
    flash: FlashTimer,
    status_text: String,
    dialog_rx: Option<mpsc::Receiver<PathBuf>>,
    hovered_row: Option<usize>,
}

impl FerretApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        apply_palette(&cc.egui_ctx, &DARK);
        Self {
            input: SearchInput::new(),
            is_dark: true,
            scale: 1.0,
            engine: SearchEngine::new(),
            scanner: ExtScanner::new(),
            flash: FlashTimer::new(),
            status_text: "ready".into(),
            dialog_rx: None,
            hovered_row: None,
        }
    }

    // ── Actions ───────────────────────────────────────────────────────────────

    fn start_search(&mut self, ctx: &egui::Context) {
        let (q_empty, d_empty) = self.input.validate();
        if q_empty {
            self.flash.flash_query_error();
            self.status_text = "⚠  search pattern is required".into();
        }
        if d_empty {
            self.flash.flash_dir_error();
            if !q_empty {
                self.status_text = "⚠  directory is required".into();
            }
        }
        if q_empty || d_empty {
            ctx.request_repaint();
            return;
        }

        let query = self.input.query.clone();
        let dir = self.input.dir_path.clone();
        let opts = self.input.to_opts();
        let kt = self.scanner.known_types().clone();
        self.engine.start(&query, &dir, opts, kt);
        self.status_text = "searching …".into();
        ctx.request_repaint();
    }

    fn stop_search(&mut self) {
        self.engine.stop();
        self.status_text = "cancelled".into();
    }

    fn open_dir_dialog(&mut self, ctx: &egui::Context) {
        let (tx, rx) = mpsc::channel();
        self.dialog_rx = Some(rx);
        std::thread::spawn(move || {
            if let Some(path) = rfd::FileDialog::new().pick_folder() {
                let _ = tx.send(path);
            }
        });
        ctx.request_repaint();
    }

    fn poll_channels(&mut self, ctx: &egui::Context) {
        if let Some(event) = self.engine.poll(ctx) {
            match event {
                SearchEvent::Done(msg) => {
                    self.status_text = msg;
                    self.flash.flash_done();
                    self.flash.flash_status_green();
                }
                SearchEvent::Error(msg) => {
                    self.status_text = msg;
                }
            }
        }

        let dir_result = self.dialog_rx.as_ref().and_then(|rx| rx.try_recv().ok());
        if let Some(path) = dir_result {
            self.input.dir_path = path.to_string_lossy().to_string();
            self.dialog_rx = None;
            let dir = self.input.dir_path.clone();
            self.scanner.trigger_scan(&dir, ctx);
        }

        self.scanner.poll(&mut self.input.ext_filter, ctx);
    }

    fn palette(&self) -> &'static crate::theme::Palette {
        if self.is_dark {
            &DARK
        } else {
            &LIGHT
        }
    }

    // ── Draw methods ──────────────────────────────────────────────────────────

    fn draw_toolbar(&mut self, outer_ui: &mut egui::Ui) {
        let p = self.palette();
        let label_w = 52.0f32;
        let ctx = outer_ui.ctx().clone();

        egui::Panel::top("toolbar")
            .frame(
                egui::Frame::default()
                    .fill(p.bg)
                    .inner_margin(egui::Margin::symmetric(12, 8)),
            )
            .show_inside(outer_ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                let mut enter_in_query = false;

                // Row 0: [DIR   ] [path textbox ....] [OPEN] [☀]
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [label_w, 20.0],
                        egui::Label::new(RichText::new("DIR").color(p.dim).size(11.0)),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let theme_icon = if self.is_dark { "☀" } else { "🌙" };
                        if ui.button(RichText::new(theme_icon).size(14.0)).clicked() {
                            self.is_dark = !self.is_dark;
                            apply_palette(&ctx, self.palette());
                        }
                        if ui
                            .button(RichText::new("OPEN").color(p.hi).size(12.0))
                            .clicked()
                        {
                            self.open_dir_dialog(&ctx);
                        }
                        let dir_empty = self.input.dir_path.trim().is_empty();
                        let resp = egui::TextEdit::singleline(&mut self.input.dir_path)
                            .font(egui::FontId::monospace(13.0))
                            .text_color(p.text)
                            .background_color(if dir_empty && self.flash.dir_has_error() {
                                C_ERROR
                            } else {
                                p.input
                            })
                            .desired_width(f32::INFINITY)
                            .show(ui);
                        if resp.response.lost_focus() {
                            let dir = self.input.dir_path.clone();
                            self.scanner.trigger_scan(&dir, &ctx);
                        }
                    });
                });

                // Row 1: [SEARCH] [query textbox] [EXT▼] [Match Case] [Whole Word] [Regex]
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [label_w, 20.0],
                        egui::Label::new(RichText::new("SEARCH").color(p.dim).size(11.0)),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.checkbox(
                            &mut self.input.use_regex,
                            RichText::new("Regex").color(p.text).size(12.0),
                        );

                        ui.checkbox(
                            &mut self.input.whole_word,
                            RichText::new("Whole Word").color(p.text).size(12.0),
                        );

                        let mut case_match = !self.input.case_insensitive;
                        if ui
                            .checkbox(
                                &mut case_match,
                                RichText::new("Match Case").color(p.text).size(12.0),
                            )
                            .changed()
                        {
                            self.input.case_insensitive = !case_match;
                        }

                        if self.scanner.is_scanning() {
                            ui.add_sized([110.0, 20.0], egui::Spinner::new().size(16.0));
                        } else {
                            let exts = self.scanner.available_exts().to_vec();
                            egui::ComboBox::from_id_salt("ext_combo")
                                .selected_text(
                                    RichText::new(&self.input.ext_filter)
                                        .color(p.text)
                                        .size(12.0),
                                )
                                .width(110.0)
                                .show_ui(ui, |ui| {
                                    for ext in &exts {
                                        ui.selectable_value(
                                            &mut self.input.ext_filter,
                                            ext.clone(),
                                            RichText::new(ext).color(p.text).size(12.0),
                                        );
                                    }
                                });
                        }

                        let query_empty = self.input.query.trim().is_empty();
                        let query_resp = egui::TextEdit::singleline(&mut self.input.query)
                            .font(egui::FontId::monospace(13.0))
                            .text_color(p.text)
                            .background_color(if query_empty && self.flash.query_has_error() {
                                C_ERROR
                            } else {
                                p.input
                            })
                            .desired_width(f32::INFINITY)
                            .show(ui);

                        if query_resp.response.lost_focus()
                            && ctx.input(|i| i.key_pressed(egui::Key::Enter))
                        {
                            enter_in_query = true;
                        }
                    });
                });

                // Row 2: ⏎ button — full width
                ui.horizontal(|ui| {
                    let btn_color = if self.flash.is_done() {
                        C_DONE
                    } else if self.engine.is_running() {
                        C_ERROR
                    } else {
                        p.accent
                    };
                    let btn_icon = if self.engine.is_running() {
                        "⏹"
                    } else {
                        "⏎"
                    };
                    let btn =
                        egui::Button::new(RichText::new(btn_icon).color(p.hi).size(15.0).strong())
                            .fill(btn_color);
                    let w = ui.available_width();
                    if ui.add_sized([w, 26.0], btn).clicked() || enter_in_query {
                        if self.engine.is_running() {
                            self.stop_search();
                        } else {
                            self.start_search(&ctx);
                        }
                    }
                });
            });
    }

    fn draw_status_bar(&mut self, outer_ui: &mut egui::Ui) {
        let p = self.palette();
        let status_color = if self.flash.is_status_green() {
            C_DONE
        } else {
            p.text
        };
        let elapsed_str = if self.engine.is_running() || self.engine.elapsed_secs() > 0.0 {
            format!("{:.2}s", self.engine.elapsed_secs())
        } else {
            String::new()
        };
        egui::Panel::bottom("status_bar")
            .frame(
                egui::Frame::default()
                    .fill(p.bg)
                    .inner_margin(egui::Margin::symmetric(12, 4)),
            )
            .show_inside(outer_ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(&self.status_text)
                            .color(status_color)
                            .size(11.0),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new(&elapsed_str).color(p.dim).size(11.0));
                    });
                });
            });
    }

    fn draw_results(&mut self, outer_ui: &mut egui::Ui) {
        let p = self.palette();
        let row_count = self.engine.match_count();
        let selected = self.engine.selected_row();
        let prev_hover = self.hovered_row;
        let ctx = outer_ui.ctx().clone();

        egui::CentralPanel::default()
            .frame(
                egui::Frame::default()
                    .fill(p.panel)
                    .inner_margin(egui::Margin::same(4)),
            )
            .show_inside(outer_ui, |ui| {
                let avail_w = ui.available_width();
                let row_h = 24.0;
                let header_h = 24.0;
                let vertical_scroll_needed =
                    row_count as f32 * row_h > (ui.available_height() - header_h).max(0.0);
                let scrollbar_reserve = if vertical_scroll_needed {
                    ui.spacing().scroll.bar_width + 2.0
                } else {
                    0.0
                };
                let fit_w = (avail_w - scrollbar_reserve).max(1.0);

                // IDs for column state lookup
                let path_id = egui::Id::new("ferret_path_col");
                let match_id = egui::Id::new("ferret_match_col");
                let line_id = egui::Id::new("ferret_line_col");
                let table_salt = egui::Id::new("ferret_results_table");

                let state_id = TableState::id(ui, table_salt);
                let col_specs = [
                    (path_id, fit_w * 0.40, 80.0),
                    (match_id, fit_w * 0.50, 80.0),
                    (line_id, fit_w * 0.10, 44.0),
                ];
                let ([mut path_w, mut match_w, mut line_w], _) =
                    fit_result_table_columns(&ctx, state_id, &col_specs, fit_w);

                let table_left = ui.cursor().min.x;
                let header_top = ui.cursor().min.y;
                let table_width = path_w + match_w + line_w;

                let draw_cell = |ui: &mut egui::Ui,
                                 rect: egui::Rect,
                                 text: &str,
                                 color: egui::Color32,
                                 strong: bool,
                                 halign: egui::Align| {
                    let align = if halign == egui::Align::Center {
                        egui::Align2::CENTER_CENTER
                    } else {
                        egui::Align2::LEFT_CENTER
                    };
                    let pos = if halign == egui::Align::Center {
                        rect.center()
                    } else {
                        egui::pos2(rect.left() + 6.0, rect.center().y)
                    };
                    let font_id = if strong {
                        egui::FontId::proportional(13.0)
                    } else {
                        egui::FontId::monospace(13.0)
                    };
                    ui.painter()
                        .with_clip_rect(rect.shrink2(Vec2::new(4.0, 0.0)))
                        .text(pos, align, text, font_id, color);
                };
                let draw_dashed_vline =
                    |ui: &egui::Ui, x: f32, top: f32, bottom: f32, stroke: egui::Stroke| {
                        let dash_len = 6.0;
                        let gap_len = 4.0;
                        let mut y = top;
                        while y < bottom {
                            let y2 = (y + dash_len).min(bottom);
                            ui.painter()
                                .line_segment([egui::pos2(x, y), egui::pos2(x, y2)], stroke);
                            y += dash_len + gap_len;
                        }
                    };

                let header_rect = egui::Rect::from_min_size(
                    egui::pos2(table_left, header_top),
                    Vec2::new(table_width, header_h),
                );
                ui.painter().rect_filled(header_rect, 0.0, p.hdg_bg);

                let x0 = table_left;
                let x1 = x0 + path_w;
                let x2 = x1 + match_w;
                let x3 = x2 + line_w;
                let y0 = header_top;
                let y1 = y0 + header_h;
                draw_cell(
                    ui,
                    egui::Rect::from_min_max(egui::pos2(x0, y0), egui::pos2(x1, y1)),
                    "FILE PATH",
                    p.text,
                    true,
                    egui::Align::Center,
                );
                draw_cell(
                    ui,
                    egui::Rect::from_min_max(egui::pos2(x1, y0), egui::pos2(x2, y1)),
                    "MATCH",
                    p.text,
                    true,
                    egui::Align::Center,
                );
                draw_cell(
                    ui,
                    egui::Rect::from_min_max(egui::pos2(x2, y0), egui::pos2(x3, y1)),
                    "LINE",
                    p.text,
                    true,
                    egui::Align::Center,
                );

                let mut resized = false;
                let separator_stroke = egui::Stroke::new(2.0, p.border);
                for (idx, x) in [x1, x2, x3].into_iter().enumerate() {
                    let handle_rect = egui::Rect::from_min_max(
                        egui::pos2(x - 4.0, y0),
                        egui::pos2(x + 4.0, y0 + ui.available_height()),
                    );
                    let resp = ui.interact(
                        handle_rect,
                        ui.make_persistent_id(("ferret_result_col_resize", idx)),
                        egui::Sense::click_and_drag(),
                    );
                    if resp.hovered() || resp.dragged() {
                        ui.set_cursor_icon(egui::CursorIcon::ResizeColumn);
                    }
                    if resp.dragged() {
                        if let Some(pointer) = ui.pointer_latest_pos() {
                            match idx {
                                0 => {
                                    let new_path =
                                        (pointer.x - x0).clamp(80.0, path_w + match_w - 80.0);
                                    match_w += path_w - new_path;
                                    path_w = new_path;
                                }
                                1 => {
                                    let new_match =
                                        (pointer.x - x1).clamp(80.0, match_w + line_w - 44.0);
                                    line_w += match_w - new_match;
                                    match_w = new_match;
                                }
                                _ => {
                                    let new_line = (line_w + pointer.x - x3)
                                        .clamp(44.0, match_w + line_w - 80.0);
                                    match_w += line_w - new_line;
                                    line_w = new_line;
                                }
                            }
                            resized = true;
                        }
                    }
                    draw_dashed_vline(ui, x, y0, y0 + ui.available_height(), separator_stroke);
                }
                if resized {
                    store_result_table_columns(
                        &ctx,
                        state_id,
                        [path_id, match_id, line_id],
                        [path_w, match_w, line_w],
                    );
                }

                ui.add_space(header_h);

                let mut clicked_idx = None;
                let mut next_hover = None;
                let results = self.engine.results();
                let pointer_pos = ui.ctx().pointer_hover_pos();
                egui::ScrollArea::vertical().auto_shrink(false).show_rows(
                    ui,
                    row_h,
                    row_count,
                    |ui, row_range| {
                        for idx in row_range {
                            let result = &results[idx];
                            let row_top = ui.cursor().min.y;
                            let row_rect = egui::Rect::from_min_size(
                                egui::pos2(table_left, row_top),
                                Vec2::new(table_width, row_h),
                            );
                            let row_hovered = pointer_pos.is_some_and(|pos| row_rect.contains(pos));
                            let row_bg = if selected == Some(idx) {
                                p.sel
                            } else if row_hovered || prev_hover == Some(idx) {
                                p.surface
                            } else {
                                p.bg
                            };
                            ui.painter().rect_filled(row_rect, 0.0, row_bg);

                            let resp = ui.interact(
                                row_rect,
                                ui.make_persistent_id(("ferret_result_row", idx)),
                                egui::Sense::click(),
                            );
                            if row_hovered || resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                next_hover = Some(idx);
                            }
                            if resp.clicked() {
                                clicked_idx = Some(idx);
                            }

                            let x1 = table_left + path_w;
                            let x2 = x1 + match_w;
                            let x3 = x2 + line_w;
                            draw_cell(
                                ui,
                                egui::Rect::from_min_max(
                                    egui::pos2(table_left, row_top),
                                    egui::pos2(x1, row_top + row_h),
                                ),
                                result.path.as_str(),
                                p.text,
                                false,
                                egui::Align::Min,
                            );
                            draw_cell(
                                ui,
                                egui::Rect::from_min_max(
                                    egui::pos2(x1, row_top),
                                    egui::pos2(x2, row_top + row_h),
                                ),
                                result.text.as_str(),
                                p.text,
                                false,
                                egui::Align::Min,
                            );
                            let line = result.line.to_string();
                            draw_cell(
                                ui,
                                egui::Rect::from_min_max(
                                    egui::pos2(x2, row_top),
                                    egui::pos2(x3, row_top + row_h),
                                ),
                                &line,
                                p.dim,
                                false,
                                egui::Align::Min,
                            );
                            for x in [x1, x2, x3] {
                                draw_dashed_vline(
                                    ui,
                                    x,
                                    row_top,
                                    row_top + row_h,
                                    separator_stroke,
                                );
                            }

                            ui.allocate_space(Vec2::new(table_width, row_h));
                        }
                    },
                );

                self.hovered_row = next_hover;

                if let Some(idx) = clicked_idx {
                    let path = self.engine.select_row(idx);
                    ctx.copy_text(path.clone());
                    self.status_text = format!("copied  →  {}", path);
                }
            });
    }
}

// ── eframe::App ───────────────────────────────────────────────────────────────

impl eframe::App for FerretApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        self.poll_channels(&ctx);

        if self.engine.is_running() || self.flash.needs_repaint() || self.scanner.is_scanning() {
            ctx.request_repaint_after(Duration::from_millis(50));
        }

        if self.engine.is_running() {
            self.engine.tick_elapsed();
            self.status_text = format!(
                "searching …  {} matches  ·  {} files scanned",
                self.engine.match_count(),
                self.engine.files_searched()
            );
        }

        let scroll_y = ctx.input(|i| {
            if i.modifiers.ctrl {
                i.smooth_scroll_delta.y
            } else {
                0.0
            }
        });
        if scroll_y != 0.0 {
            self.scale = (self.scale + scroll_y * 0.002).clamp(0.5, 2.5);
            ctx.set_pixels_per_point(self.scale);
        }

        self.draw_toolbar(ui);
        self.draw_status_bar(ui);
        self.draw_results(ui);
    }
}
