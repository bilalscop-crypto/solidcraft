//! The Arc Flash panel: inputs for `electrical.arc_flash` (system, protection, electrode
//! configuration, enclosure, the IEEE 1584-2018 coefficient file), its results, and a plan view
//! of the enclosure with the working distance and the arc flash boundary drawn to scale around
//! it, the boundary pulsing outwards from the arc. The toolbar's Arc Flash Boundary button
//! (`ui.start` of `electrical.arc_flash`) opens it.
//!
//! The numbers come from `solidcraft_engine::arc_flash`, the same code the command runs, so the
//! panel, the CLI and MCP agree. The IEEE 1584-2018 tables are the person's own file (they are
//! copyright IEEE and not part of SolidCraft); the panel loads it from a path and can keep it as
//! the default in the settings folder, which the command also reads.

use egui::{Pos2, RichText, Sense, Stroke, Vec2};
use solidcraft_engine::arc_flash::{self, Coefficients, Electrode, Enclosure, Inputs, Method, Results};

use crate::SolveApp;

pub(crate) const TITLE_KEY: &str = "cmd.electrical_arc_flash";

pub struct ArcFlashPanel {
    document: String,
    focus_pending: bool,
    pub method: Method,
    pub voltage_kv: f64,
    pub bolted_fault_ka: f64,
    pub gap_mm: f64,
    pub working_distance_mm: f64,
    pub clearing_time_ms: f64,
    pub reduced_given: bool,
    pub reduced_clearing_time_ms: f64,
    pub electrode: Electrode,
    pub enclosure: Enclosure,
    pub wall_mm: f64,
    body: String,
    pub coefficients: Option<Coefficients>,
    pub coefficients_path: String,
    cache: Option<(String, Result<Results, String>)>,
    pub animate: bool,
    message: Option<String>,
}

impl Default for ArcFlashPanel {
    fn default() -> Self {
        Self {
            document: String::new(),
            focus_pending: false,
            method: Method::Ieee1584,
            voltage_kv: 0.415,
            bolted_fault_ka: 25.0,
            gap_mm: 32.0,
            working_distance_mm: 455.0,
            clearing_time_ms: 60.0,
            reduced_given: true,
            reduced_clearing_time_ms: 120.0,
            electrode: Electrode::Vcb,
            enclosure: Enclosure { width_mm: 800.0, height_mm: 1000.0, depth_mm: 500.0 },
            wall_mm: 2.0,
            body: String::new(),
            coefficients: None,
            coefficients_path: String::new(),
            cache: None,
            animate: true,
            message: None,
        }
    }
}

impl ArcFlashPanel {
    /// The calculation's inputs as the panel holds them.
    pub fn inputs(&self) -> Inputs {
        Inputs {
            method: self.method,
            voltage_kv: self.voltage_kv,
            bolted_fault_ka: self.bolted_fault_ka,
            gap_mm: self.gap_mm,
            working_distance_mm: self.working_distance_mm,
            clearing_time_ms: self.clearing_time_ms,
            reduced_clearing_time_ms: self.reduced_given.then_some(self.reduced_clearing_time_ms),
            electrode: self.electrode,
            enclosure: self.electrode.enclosed().then_some(self.enclosure),
        }
    }

    /// The `electrical.arc_flash` parameters for these inputs (without the coefficients), for a record.
    pub fn params(&self) -> serde_json::Value {
        let i = self.inputs();
        let mut p = serde_json::json!({
            "method": i.method, "voltage_kv": i.voltage_kv, "bolted_fault_ka": i.bolted_fault_ka,
            "working_distance_mm": i.working_distance_mm, "clearing_time_ms": i.clearing_time_ms,
        });
        if i.method == Method::Ieee1584 {
            p["gap_mm"] = i.gap_mm.into();
            p["electrode"] = serde_json::json!(i.electrode);
            if let Some(t) = i.reduced_clearing_time_ms {
                p["reduced_clearing_time_ms"] = t.into();
            }
            if let Some(e) = i.enclosure {
                p["enclosure"] = serde_json::json!(e);
            }
            if !self.coefficients_path.is_empty() {
                p["coefficients_file"] = self.coefficients_path.clone().into();
            }
        }
        p
    }

    /// The results for the inputs as they are now (computed again only after a change).
    pub fn results(&mut self) -> Result<Results, String> {
        let key = format!("{}|{}", self.params(), self.coefficients.as_ref().map(|c| c.source.as_str()).unwrap_or("-"));
        if let Some((k, r)) = &self.cache
            && *k == key
        {
            return r.clone();
        }
        let r = arc_flash::calculate(&self.inputs(), self.coefficients.as_ref());
        self.cache = Some((key, r.clone()));
        r
    }

    /// Load a coefficient file.
    pub fn load(&mut self, path: &str) {
        match solidcraft_engine::cmd::arc_flash_coefficients(path) {
            Ok(c) => {
                self.message = Some(format!("Coefficients loaded: {}", if c.source.is_empty() { "(no source recorded)" } else { &c.source }));
                self.coefficients = Some(c);
                self.coefficients_path = path.to_string();
                self.cache = None;
            }
            Err(e) => self.message = Some(e),
        }
    }
}

/// Open the panel for the current document (keeping the inputs already entered). The first
/// opening loads the default coefficient file, when there is one.
pub fn open(app: &mut SolveApp) {
    let document = app.session.document_id.clone();
    match &mut app.arc_flash {
        Some(panel) => {
            panel.document = document;
            panel.focus_pending = true;
        }
        None => {
            let mut panel = ArcFlashPanel { document, focus_pending: true, ..ArcFlashPanel::default() };
            if let Some(path) = solidcraft_engine::cmd::arc_flash_default_path().filter(|p| p.is_file()) {
                panel.load(&path.to_string_lossy());
            }
            app.arc_flash = Some(panel);
        }
    }
}

pub(crate) fn available(app: &SolveApp) -> bool {
    app.arc_flash.as_ref().is_some_and(|d| d.document == app.session.document_id)
}

pub(crate) fn close(app: &mut SolveApp) {
    if let Some(panel) = &mut app.arc_flash {
        // Keep the inputs and the coefficients for the next opening.
        panel.document.clear();
    }
}

pub(crate) fn focus_pending(app: &SolveApp) -> bool {
    app.arc_flash.as_ref().is_some_and(|d| d.document == app.session.document_id && d.focus_pending)
}

pub(crate) fn set_focus_pending(app: &mut SolveApp, pending: bool) {
    if let Some(d) = &mut app.arc_flash
        && d.document == app.session.document_id
    {
        d.focus_pending = pending;
    }
}

pub(crate) fn shared_content(app: &mut SolveApp, ui: &mut egui::Ui) {
    let Some(mut d) = app.arc_flash.take() else { return };
    if d.document == app.session.document_id {
        body(app, ui, &mut d);
    }
    app.arc_flash = Some(d);
}

/// The plan view's scale: millimetres to points, so the larger of the boundary and the working
/// distance (plus the enclosure) fits the width.
fn plan_scale(width_pt: f32, enclosure_w: f64, depth: f64, reach: f64) -> f32 {
    let span = (enclosure_w / 2.0 + reach).max(depth + reach).max(1.0) * 2.0;
    let s = (f64::from(width_pt) * 0.92 / span) as f32;
    if s.is_finite() && s > 0.0 { s } else { 1.0 }
}

/// Plan view (from above): the enclosure, the arc at the middle of its open front, the working
/// distance and the arc flash boundary, to scale.
fn plan_view(ui: &mut egui::Ui, d: &ArcFlashPanel, r: &Results) {
    let width = ui.available_width().max(120.0);
    let height = (width * 0.75).clamp(140.0, 340.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let painter = ui.painter_at(rect);
    let visuals = ui.visuals();
    painter.rect_filled(rect, 4.0, visuals.extreme_bg_color);
    let encl = if d.electrode.enclosed() { d.enclosure } else { Enclosure { width_mm: 600.0, height_mm: 600.0, depth_mm: 300.0 } };
    let afb = r.arc_flash_boundary_mm;
    let wd = d.working_distance_mm;
    let reach = afb.max(wd);
    // The arc sits at the front face, 40 % up the picture so the boundary in front has room.
    let scale = plan_scale(width, encl.width_mm, encl.depth_mm, reach).min((f64::from(height) * 0.9 / (encl.depth_mm + reach).max(1.0)) as f32);
    let arc = Pos2::new(rect.center().x, rect.top() + height * 0.08 + (encl.depth_mm as f32) * scale);
    let enclosure_rect = egui::Rect::from_min_max(
        Pos2::new(arc.x - encl.width_mm as f32 * scale / 2.0, arc.y - encl.depth_mm as f32 * scale),
        Pos2::new(arc.x + encl.width_mm as f32 * scale / 2.0, arc.y),
    );
    let danger = visuals.error_fg_color;
    let caution = visuals.warn_fg_color;
    let text = visuals.text_color();
    // The boundary: a filled half disc in front, pulsing outwards from the arc.
    let afb_pt = afb as f32 * scale;
    painter.circle_filled(arc, afb_pt, danger.gamma_multiply(0.12));
    if d.animate && afb_pt > 2.0 {
        let t = ui.input(|i| i.time) as f32;
        for k in 0..3 {
            let phase = ((t * 0.6) + k as f32 / 3.0).fract();
            painter.circle_stroke(arc, afb_pt * phase, Stroke::new(2.0 * (1.0 - phase), danger.gamma_multiply(1.0 - phase)));
        }
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
    }
    painter.circle_stroke(arc, afb_pt, Stroke::new(2.0, danger));
    painter.circle_stroke(arc, wd as f32 * scale, Stroke::new(1.5, caution));
    // The enclosure over the rings, so its inside is not coloured.
    painter.rect_filled(enclosure_rect, 0.0, visuals.faint_bg_color);
    painter.rect_stroke(enclosure_rect, 0.0, Stroke::new(1.5, text), egui::StrokeKind::Middle);
    painter.circle_filled(arc, 4.0, caution);
    let font = egui::FontId::proportional(11.0);
    painter.text(
        Pos2::new(arc.x, (arc.y + afb_pt).min(rect.bottom() - 14.0)),
        egui::Align2::CENTER_BOTTOM,
        format!("AFB {afb:.0} mm"),
        font.clone(),
        danger,
    );
    painter.text(
        Pos2::new((arc.x + wd as f32 * scale * 0.71).min(rect.right() - 4.0), (arc.y + wd as f32 * scale * 0.71).min(rect.bottom() - 4.0)),
        egui::Align2::RIGHT_BOTTOM,
        format!("working {wd:.0} mm"),
        font.clone(),
        caution,
    );
    // A 500 mm scale bar.
    let bar = 500.0 * scale;
    let y = rect.bottom() - 6.0;
    painter.line_segment([Pos2::new(rect.left() + 8.0, y), Pos2::new(rect.left() + 8.0 + bar, y)], Stroke::new(2.0, text));
    painter.text(Pos2::new(rect.left() + 8.0, y - 3.0), egui::Align2::LEFT_BOTTOM, "500 mm", font, text);
}

fn num(ui: &mut egui::Ui, label: &str, v: &mut f64, range: std::ops::RangeInclusive<f64>, speed: f64, suffix: &str, tip: &str) {
    ui.label(label).on_hover_text(tip);
    ui.add(egui::DragValue::new(v).range(range).speed(speed).suffix(suffix)).on_hover_text(tip);
    ui.end_row();
}

/// The design's bodies and their bounding boxes, from `inspect.measure`.
fn bodies(app: &mut SolveApp) -> Vec<(String, [f64; 3])> {
    let Ok(m) = app.session.execute("inspect.measure", &serde_json::json!({})) else { return Vec::new() };
    m["bodies"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|b| {
            let name = b["name"].as_str()?.to_string();
            let axis = |i: usize| Some(b["bbox"]["max"][i].as_f64()? - b["bbox"]["min"][i].as_f64()?);
            Some((name, [axis(0)?, axis(1)?, axis(2)?]))
        })
        .collect()
}

fn system_inputs(ui: &mut egui::Ui, d: &mut ArcFlashPanel) {
    egui::Grid::new("arc-flash-system").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
        ui.label("Method").on_hover_text("IEEE 1584-2018 needs your coefficient file. Lee (1982) is public and very conservative below 15 kV.");
        ui.horizontal(|ui| {
            ui.selectable_value(&mut d.method, Method::Ieee1584, "IEEE 1584-2018");
            ui.selectable_value(&mut d.method, Method::Lee, "Lee");
        });
        ui.end_row();
        num(ui, "System voltage", &mut d.voltage_kv, 0.1..=50.0, 0.005, " kV", "Nominal line-to-line voltage.");
        num(
            ui,
            "Bolted fault",
            &mut d.bolted_fault_ka,
            0.1..=200.0,
            0.1,
            " kA",
            "Three-phase prospective fault current at the equipment, from the system or network study.",
        );
        num(
            ui,
            "Working distance",
            &mut d.working_distance_mm,
            100.0..=5000.0,
            5.0,
            " mm",
            "From the arc to the worker's face and chest (IEEE 1584: at least 305 mm).",
        );
        num(
            ui,
            "Clearing time",
            &mut d.clearing_time_ms,
            1.0..=2000.0,
            1.0,
            " ms",
            "Upstream protective device's total clearing time at the arcing current, from its time-current curve.",
        );
        if d.method == Method::Ieee1584 {
            ui.checkbox(&mut d.reduced_given, "Time at reduced current")
                .on_hover_text("The device's clearing time at the reduced arcing current. Fuses and inverse-time relays can be much slower there.");
            ui.add_enabled(d.reduced_given, egui::DragValue::new(&mut d.reduced_clearing_time_ms).range(1.0..=2000.0).speed(1.0).suffix(" ms"));
            ui.end_row();
            num(ui, "Conductor gap", &mut d.gap_mm, 1.0..=300.0, 0.5, " mm", "Gap between conductors at the point of the arc.");
            ui.label("Electrode configuration").on_hover_text("VCB: vertical bus in a box (most switchboards and MCCs).");
            egui::ComboBox::from_id_salt("arc-flash-electrode").selected_text(d.electrode.name()).show_ui(ui, |ui| {
                for (e, text) in [
                    (Electrode::Vcb, "VCB  vertical, in a box"),
                    (Electrode::Vcbb, "VCBB  vertical, barrier, in a box"),
                    (Electrode::Hcb, "HCB  horizontal, in a box"),
                    (Electrode::Voa, "VOA  vertical, open air"),
                    (Electrode::Hoa, "HOA  horizontal, open air"),
                ] {
                    ui.selectable_value(&mut d.electrode, e, text);
                }
            });
            ui.end_row();
        }
    });
}

fn enclosure_inputs(app: &mut SolveApp, ui: &mut egui::Ui, d: &mut ArcFlashPanel) {
    egui::Grid::new("arc-flash-enclosure").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
        let e = &mut d.enclosure;
        num(ui, "Width", &mut e.width_mm, 50.0..=5000.0, 5.0, " mm", "Inside width.");
        num(ui, "Height", &mut e.height_mm, 50.0..=5000.0, 5.0, " mm", "Inside height.");
        num(ui, "Depth", &mut e.depth_mm, 20.0..=5000.0, 5.0, " mm", "Inside depth.");
        num(ui, "Wall thickness", &mut d.wall_mm, 0.0..=50.0, 0.1, " mm", "Taken off each side when the size comes from a body.");
    });
    ui.horizontal_wrapped(|ui| {
        let list = bodies(app);
        egui::ComboBox::from_id_salt("arc-flash-body").selected_text(if d.body.is_empty() { "Pick a body…" } else { d.body.as_str() }).show_ui(
            ui,
            |ui| {
                for (name, _) in &list {
                    ui.selectable_value(&mut d.body, name.clone(), name);
                }
            },
        );
        if ui
            .button("Use body size")
            .on_hover_text("Fill width, height and depth from the body's bounding box less two walls (X width, Z height, Y depth).")
            .clicked()
        {
            match list.iter().find(|(n, _)| *n == d.body) {
                Some((_, [x, y, z])) => {
                    let inside = |v: f64| (v - 2.0 * d.wall_mm).max(1.0).round();
                    d.enclosure = Enclosure { width_mm: inside(*x), height_mm: inside(*z), depth_mm: inside(*y) };
                    d.message = Some(format!(
                        "Inside size from {}: {:.0} × {:.0} × {:.0} mm",
                        d.body, d.enclosure.width_mm, d.enclosure.height_mm, d.enclosure.depth_mm
                    ));
                }
                None => d.message = Some("Pick a body first.".into()),
            }
        }
    });
}

fn coefficient_inputs(ui: &mut egui::Ui, d: &mut ArcFlashPanel) {
    ui.label(match &d.coefficients {
        Some(c) if !c.source.is_empty() => format!("Loaded: {}", c.source),
        Some(_) => "Loaded (no source recorded in the file)".into(),
        None => "No coefficient file loaded. The IEEE 1584-2018 tables are copyright IEEE: transcribe them once from your copy into the template \
                 (docs/arc-flash/ieee1584-coefficients.template.json) and load that file here."
            .into(),
    });
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(&mut d.coefficients_path).hint_text("Path to your coefficient .json").desired_width(220.0));
        if ui.button("Load").clicked() {
            let path = d.coefficients_path.trim().to_string();
            d.load(&path);
        }
    });
    if d.coefficients.is_some()
        && let Some(default) = solidcraft_engine::cmd::arc_flash_default_path()
        && ui
            .button("Keep as my default")
            .on_hover_text(format!("Copy the file to {} so the panel and the command use it without being told.", default.display()))
            .clicked()
    {
        let result = std::fs::read(&d.coefficients_path).map_err(|e| e.to_string()).and_then(|bytes| {
            if let Some(dir) = default.parent() {
                std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            }
            solidcraft_engine::io::safe_write::write_atomic(&default, &bytes, false).map_err(|e| e.to_string())
        });
        d.message = Some(match result {
            Ok(()) => format!("Saved as the default: {}", default.display()),
            Err(e) => format!("Couldn't save the default: {e}"),
        });
    }
}

fn results_view(ui: &mut egui::Ui, r: &Results) {
    egui::Grid::new("arc-flash-results").num_columns(3).striped(true).spacing([10.0, 3.0]).show(ui, |ui| {
        ui.strong("");
        ui.strong("Full");
        ui.strong("Reduced");
        ui.end_row();
        let reduced = r.reduced.as_ref();
        let row = |ui: &mut egui::Ui, label: &str, f: &dyn Fn(&arc_flash::Case) -> String| {
            ui.label(label);
            ui.label(f(&r.full));
            ui.label(reduced.map(f).unwrap_or_else(|| "–".into()));
            ui.end_row();
        };
        row(ui, "Arcing current", &|c| format!("{:.3} kA", c.arcing_current_ka));
        row(ui, "Clearing time", &|c| format!("{:.1} ms", c.clearing_time_ms));
        row(ui, "Incident energy", &|c| format!("{:.2} J/cm²", c.incident_energy_j_cm2));
        row(ui, "", &|c| format!("{:.2} cal/cm²", c.incident_energy_j_cm2 / arc_flash::J_PER_CAL));
        row(ui, "Boundary", &|c| format!("{:.0} mm", c.arc_flash_boundary_mm));
    });
    if let Some(v) = r.variation_factor {
        ui.label(format!("Arcing current variation factor VarCf {v:.4}"));
    }
    if let (Some(cf), Some(ees)) = (r.enclosure_correction, r.equivalent_enclosure_size_mm) {
        let kind = if r.shallow_enclosure == Some(true) { "shallow" } else { "typical" };
        ui.label(format!("Enclosure correction CF {cf:.4} (equivalent size {ees:.0} mm, {kind})"));
    }
    ui.label(format!("Governing case: {}", r.governing));
}

fn body(app: &mut SolveApp, ui: &mut egui::Ui, d: &mut ArcFlashPanel) {
    let result = d.results();
    egui::ScrollArea::vertical().id_salt("arc-flash-scroll").auto_shrink([false, false]).show(ui, |ui| {
        let visuals = ui.visuals().clone();
        ui.label(RichText::new("Design aid only: not a substitute for a protection and arc flash study.").small().italics());
        match &result {
            Ok(r) => {
                let colour = if r.ppe_band_found { visuals.warn_fg_color } else { visuals.error_fg_color };
                ui.label(
                    RichText::new(format!(
                        "{:.2} cal/cm² at {:.0} mm   ·   boundary {:.0} mm",
                        r.incident_energy_cal_cm2, d.working_distance_mm, r.arc_flash_boundary_mm
                    ))
                    .strong()
                    .size(15.0),
                );
                ui.label(RichText::new(&r.ppe).strong().color(colour));
                ui.checkbox(&mut d.animate, "Animate boundary");
                plan_view(ui, d, r);
                for w in &r.warnings {
                    ui.label(RichText::new(format!("⚠ {w}")).color(visuals.warn_fg_color));
                }
            }
            Err(e) => {
                ui.label(RichText::new(format!("Check the inputs: {e}")).color(visuals.error_fg_color));
            }
        }
        if let Some(m) = &d.message {
            ui.label(RichText::new(m).italics());
        }
        egui::CollapsingHeader::new("System and protection").id_salt("arc-flash-sec-system").default_open(true).show(ui, |ui| system_inputs(ui, d));
        if d.method == Method::Ieee1584 {
            if d.electrode.enclosed() {
                egui::CollapsingHeader::new("Enclosure")
                    .id_salt("arc-flash-sec-enclosure")
                    .default_open(true)
                    .show(ui, |ui| enclosure_inputs(app, ui, d));
            }
            egui::CollapsingHeader::new("IEEE 1584-2018 coefficients")
                .id_salt("arc-flash-sec-coefficients")
                .default_open(d.coefficients.is_none())
                .show(ui, |ui| coefficient_inputs(ui, d));
        }
        if let Ok(r) = &result {
            egui::CollapsingHeader::new("Results").id_salt("arc-flash-sec-results").default_open(true).show(ui, |ui| results_view(ui, r));
        }
        ui.horizontal_wrapped(|ui| {
            if let Ok(r) = &result
                && ui.button("Copy calc sheet").on_hover_text("Plain-text sheet with every input, result, warning and the disclaimer.").clicked()
            {
                ui.ctx().copy_text(arc_flash::calc_sheet(&d.inputs(), r));
                d.message = Some("Calculation sheet copied to the clipboard.".into());
            }
            if ui.button("Copy command (JSON)").on_hover_text("The electrical.arc_flash parameters, for the CLI, MCP or a record.").clicked() {
                ui.ctx().copy_text(serde_json::to_string_pretty(&d.params()).unwrap_or_default());
                d.message = Some("Command parameters copied as JSON.".into());
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_plan_scale_fits_the_boundary_and_survives_bad_numbers() {
        let s = plan_scale(300.0, 800.0, 500.0, 1000.0);
        assert!(s > 0.0 && (1400.0 * 2.0) as f32 * s <= 300.0);
        assert_eq!(plan_scale(300.0, f64::NAN, 0.0, 0.0), 1.0);
    }

    #[test]
    fn the_default_panel_runs_lee_and_asks_for_coefficients_for_ieee() {
        let mut d = ArcFlashPanel::default();
        assert!(d.results().unwrap_err().contains("coefficient file"));
        d.method = Method::Lee;
        let r = d.results().unwrap();
        assert!(r.arc_flash_boundary_mm > 0.0);
        assert_eq!(d.params()["method"], "lee");
        assert!(d.params().get("gap_mm").is_none());
    }
}
