//! The Enclosure Thermal panel: inputs for `thermal.enclosure` (enclosure size, installation
//! type, material, heat losses, ambient, outdoor sun), its results, and an animated heat map of
//! the enclosure: the faces coloured by surface temperature (or the inside air by height, with
//! rising convection), the sun moving over the design day and lighting the faces it reaches.
//! The toolbar's Enclosure Thermal button (`ui.start` of `thermal.enclosure`) opens it.
//!
//! The numbers come from `solidcraft_thermal`, the same code the command runs, so the panel, the
//! CLI and MCP agree. The inputs stay with the window for the session; Copy inputs saves them as
//! JSON for a record, Load inputs reads them back.

use egui::{Color32, Pos2, RichText, Sense, Shape, Stroke, Vec2};
use solidcraft_thermal::{self as thermal, Face, Inputs, Installation, Load, Material, Results};

use crate::SolveApp;

pub(crate) const TITLE_KEY: &str = "cmd.thermal_enclosure";

/// How the heat map shows the enclosure.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum View {
    /// Outside surface temperature of each face.
    #[default]
    Surface,
    /// Inside air by height (door removed), with convection.
    InsideAir,
}

pub struct ThermalPanel {
    document: String,
    focus_pending: bool,
    pub inputs: Inputs,
    cache: Option<(String, Result<Results, String>)>,
    /// Solar time shown on the heat map, hours.
    pub hour: f64,
    pub playing: bool,
    pub spin: bool,
    /// View yaw, radians (0: looking at the front).
    yaw: f32,
    pub view: View,
    import_text: String,
    message: Option<String>,
}

impl Default for ThermalPanel {
    fn default() -> Self {
        Self {
            document: String::new(),
            focus_pending: false,
            inputs: Inputs::default(),
            cache: None,
            hour: 12.0,
            playing: false,
            spin: true,
            yaw: -0.6,
            view: View::Surface,
            import_text: String::new(),
            message: None,
        }
    }
}

impl ThermalPanel {
    /// The results for the inputs as they are now (computed again only after a change).
    pub fn results(&mut self) -> Result<Results, String> {
        let key = serde_json::to_string(&self.inputs).unwrap_or_default();
        if let Some((k, r)) = &self.cache
            && *k == key
        {
            return r.clone();
        }
        let r = thermal::calculate(&self.inputs);
        self.cache = Some((key, r.clone()));
        r
    }
}

/// Open the panel for the current document (keeping the inputs already entered).
pub fn open(app: &mut SolveApp) {
    let document = app.session.document_id.clone();
    match &mut app.thermal {
        Some(panel) => {
            panel.document = document;
            panel.focus_pending = true;
        }
        None => app.thermal = Some(ThermalPanel { document, focus_pending: true, ..ThermalPanel::default() }),
    }
}

pub(crate) fn available(app: &SolveApp) -> bool {
    app.thermal.as_ref().is_some_and(|d| d.document == app.session.document_id)
}

pub(crate) fn close(app: &mut SolveApp) {
    if let Some(panel) = &mut app.thermal {
        // Keep the inputs for the next opening; only the document binding goes.
        panel.document.clear();
        panel.playing = false;
    }
}

pub(crate) fn focus_pending(app: &SolveApp) -> bool {
    app.thermal.as_ref().is_some_and(|d| d.document == app.session.document_id && d.focus_pending)
}

pub(crate) fn set_focus_pending(app: &mut SolveApp, pending: bool) {
    if let Some(d) = &mut app.thermal
        && d.document == app.session.document_id
    {
        d.focus_pending = pending;
    }
}

pub(crate) fn shared_content(app: &mut SolveApp, ui: &mut egui::Ui) {
    let Some(mut d) = app.thermal.take() else { return };
    if d.document == app.session.document_id {
        body(app, ui, &mut d);
    }
    app.thermal = Some(d);
}

// ------------------------------------------------------------------------------------------
// Colours and geometry of the heat map
// ------------------------------------------------------------------------------------------

/// Heat ramp: blue, cyan, green, yellow, red.
fn ramp(t: f64) -> Color32 {
    let t = if t.is_finite() { t.clamp(0.0, 1.0) } else { 0.0 } as f32;
    const STOPS: [(f32, [u8; 3]); 5] =
        [(0.0, [40, 70, 200]), (0.25, [30, 170, 220]), (0.5, [60, 190, 90]), (0.75, [240, 200, 40]), (1.0, [220, 40, 30])];
    for w in STOPS.windows(2) {
        let (a, ca) = w[0];
        let (b, cb) = w[1];
        if t <= b {
            let f = if b > a { (t - a) / (b - a) } else { 0.0 };
            let mix = |i: usize| (f32::from(ca[i]) + (f32::from(cb[i]) - f32::from(ca[i])) * f).round() as u8;
            return Color32::from_rgb(mix(0), mix(1), mix(2));
        }
    }
    Color32::from_rgb(220, 40, 30)
}

/// The temperatures the map shows at one solar time.
struct Frame {
    t_ambient: f64,
    /// Mean internal rise at this hour, K.
    dt: f64,
    c: f64,
    irradiance: [f64; 6],
    solar_w: f64,
    sun_local: Option<[f64; 3]>,
    sun_alt: f64,
}

impl Frame {
    fn at(inputs: &Inputs, r: &Results, hour: f64) -> Self {
        let (irr, alt, _) = thermal::face_irradiance(inputs, hour);
        let k = r.k;
        let h_o = inputs.solar.h_outside;
        let solar: f64 = r.faces.iter().zip(irr).map(|(f, g)| k * f.effective_m2 * inputs.solar.absorptance * g / h_o).sum();
        let dt = if r.conductance_w_k > 0.0 { (r.internal_loss_w + solar) / r.conductance_w_k } else { 0.0 };
        let sun_local = (inputs.solar.outdoor && alt > 0.5).then(|| {
            let (s, _) = thermal::sun(inputs.solar.latitude_deg, inputs.solar.day_of_year, hour);
            let front = Face::Front.normal(inputs.solar.front_bearing_deg);
            let right = Face::Right.normal(inputs.solar.front_bearing_deg);
            let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
            // Local axes: x to the right of the door, y into the enclosure (front at −y), z up.
            [dot(s, right), -dot(s, front), s[2]]
        });
        Self { t_ambient: inputs.environment.t_max, dt, c: inputs.distribution_c, irradiance: irr, solar_w: solar, sun_local, sun_alt: alt }
    }
    /// Inside air at height fraction `z` (0 floor, 1 roof).
    fn air(&self, z: f64) -> f64 {
        self.t_ambient + self.dt * ((2.0 - self.c) + 2.0 * (self.c - 1.0) * z.clamp(0.0, 1.0))
    }
    /// Outside surface of a face at height fraction `z`.
    fn surface(&self, face: usize, z: f64, inputs: &Inputs) -> f64 {
        let h_o = inputs.solar.h_outside;
        let h_i = 8.0;
        let sol_air = self.t_ambient + inputs.solar.absorptance * self.irradiance[face] / h_o;
        let inside = if face == 4 { self.air(1.0) } else { self.air(z) };
        (h_i * inside + h_o * sol_air) / (h_i + h_o)
    }
}

struct Camera {
    yaw: f32,
    elevation: f32,
    scale: f32,
    centre: Pos2,
}

impl Camera {
    /// Local metres (x right, y in, z up; centred) to the screen.
    fn project(&self, p: [f32; 3]) -> Pos2 {
        let (s, c) = self.yaw.sin_cos();
        let x1 = p[0] * c - p[1] * s;
        let y1 = p[0] * s + p[1] * c;
        let (se, ce) = self.elevation.sin_cos();
        Pos2::new(self.centre.x + x1 * self.scale, self.centre.y - (p[2] * ce + y1 * se) * self.scale)
    }
    fn faces_viewer(&self, n: [f32; 3]) -> bool {
        let (s, c) = self.yaw.sin_cos();
        let ny = n[0] * s + n[1] * c;
        let (se, ce) = self.elevation.sin_cos();
        // The viewer is at −y (rotated), above.
        -ny * ce + n[2] * se > 1e-4
    }
}

/// A face: its local outward normal, and its corner at (u, v) = (0..1 across, 0..1 up).
fn face_geometry(face: Face, w: f32, d: f32, h: f32) -> ([f32; 3], Box<dyn Fn(f32, f32) -> [f32; 3]>) {
    let (hw, hd, hh) = (w / 2.0, d / 2.0, h / 2.0);
    match face {
        Face::Front => ([0.0, -1.0, 0.0], Box::new(move |u, v| [-hw + u * w, -hd, -hh + v * h])),
        Face::Back => ([0.0, 1.0, 0.0], Box::new(move |u, v| [hw - u * w, hd, -hh + v * h])),
        Face::Right => ([1.0, 0.0, 0.0], Box::new(move |u, v| [hw, -hd + u * d, -hh + v * h])),
        Face::Left => ([-1.0, 0.0, 0.0], Box::new(move |u, v| [-hw, hd - u * d, -hh + v * h])),
        // Top and bottom: v runs front to back.
        Face::Top => ([0.0, 0.0, 1.0], Box::new(move |u, v| [-hw + u * w, -hd + v * d, hh])),
        Face::Bottom => ([0.0, 0.0, -1.0], Box::new(move |u, v| [-hw + u * w, hd - v * d, -hh])),
    }
}

/// A cheap repeatable pseudo-random number in 0..1.
fn hash(i: u32, salt: u32) -> f32 {
    let mut x = i.wrapping_mul(0x9E37_79B9) ^ salt.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    (x & 0xFFFF) as f32 / 65535.0
}

fn heat_map(ui: &mut egui::Ui, d: &mut ThermalPanel, r: &Results) {
    let inputs = d.inputs.clone();
    let frame = Frame::at(&inputs, r, d.hour);
    let width = ui.available_width().max(200.0);
    let height = (width * 0.8).clamp(220.0, 420.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::drag());
    if response.dragged() {
        d.yaw -= response.drag_delta().x * 0.01;
        d.spin = false;
    }
    let dt_s = ui.input(|i| i.stable_dt).min(0.1);
    let time = ui.input(|i| i.time) as f32;
    if d.spin {
        d.yaw += dt_s * 0.35;
    }
    if d.playing && inputs.solar.outdoor {
        d.hour += f64::from(dt_s) * 1.2;
        if d.hour > 19.5 {
            d.hour = 4.5;
        }
    }
    if d.spin || (d.playing && inputs.solar.outdoor) || d.view == View::InsideAir {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
    }
    let visuals = ui.visuals().clone();
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, visuals.extreme_bg_color);

    let (w, dpt, h) = ((inputs.width_mm / 1000.0) as f32, (inputs.depth_mm / 1000.0) as f32, (inputs.height_mm / 1000.0) as f32);
    let legend_w = 54.0;
    let span = (w * w + dpt * dpt).sqrt().max(h).max(0.01);
    let cam = Camera {
        yaw: d.yaw,
        elevation: 0.45,
        scale: ((rect.width() - legend_w - 30.0).min(rect.height() - 50.0) / (span * 1.35)).max(1.0),
        centre: Pos2::new(rect.left() + (rect.width() - legend_w) / 2.0, rect.center().y + 12.0),
    };

    // Colour scale: ambient to the hotter of the limit and the hottest point, so a fail shows red.
    let mut hottest = frame.air(1.0);
    for i in 0..6 {
        hottest = hottest.max(frame.surface(i, 1.0, &inputs));
    }
    let lo = frame.t_ambient - 2.0;
    let hi = hottest.max(r.t_limit_c).max(lo + 5.0) + 1.0;
    let norm = |t: f64| (t - lo) / (hi - lo);

    // Ground shadow.
    let ground: Vec<Pos2> = [[-w / 2.0, -dpt / 2.0], [w / 2.0, -dpt / 2.0], [w / 2.0, dpt / 2.0], [-w / 2.0, dpt / 2.0]]
        .iter()
        .map(|p| cam.project([p[0] * 1.25, p[1] * 1.25, -h / 2.0]))
        .collect();
    painter.add(Shape::convex_polygon(ground, visuals.faint_bg_color, Stroke::NONE));

    // Faces, coloured cell by cell.
    let (nu, nv) = (6, 12);
    let ink = visuals.strong_text_color();
    let mut labels = Vec::new();
    for (i, face) in Face::ALL.iter().enumerate() {
        let (normal, at) = face_geometry(*face, w, dpt, h);
        if !cam.faces_viewer(normal) {
            continue;
        }
        let inside_view = d.view == View::InsideAir && *face == Face::Front;
        for iu in 0..nu {
            for iv in 0..nv {
                let (u0, u1) = (iu as f32 / nu as f32, (iu + 1) as f32 / nu as f32);
                let (v0, v1) = (iv as f32 / nv as f32, (iv + 1) as f32 / nv as f32);
                let z = match face {
                    Face::Top => 1.0,
                    Face::Bottom => 0.0,
                    _ => f64::from((v0 + v1) / 2.0),
                };
                let t = if inside_view { frame.air(z) } else { frame.surface(i, z, &inputs) };
                let quad = vec![cam.project(at(u0, v0)), cam.project(at(u1, v0)), cam.project(at(u1, v1)), cam.project(at(u0, v1))];
                painter.add(Shape::convex_polygon(quad, ramp(norm(t)), Stroke::NONE));
            }
        }
        let outline: Vec<Pos2> = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)].iter().map(|(u, v)| cam.project(at(*u, *v))).collect();
        painter.add(Shape::closed_line(outline, Stroke::new(1.2, ink)));
        if inside_view {
            // The door is off: equipment outlines and convection rising from the hot devices.
            let tray = Stroke::new(1.0, Color32::from_black_alpha(90));
            for k in 1..4 {
                let v = k as f32 / 4.0;
                painter.line_segment([cam.project(at(0.08, v - 0.02)), cam.project(at(0.92, v - 0.02))], tray);
            }
            let speed = (frame.dt as f32 / 25.0).clamp(0.05, 1.5);
            for p in 0..40u32 {
                let u = 0.1 + 0.8 * hash(p, 1);
                let v = (hash(p, 2) + time * speed * (0.15 + 0.1 * hash(p, 3))).fract();
                let wobble = 0.02 * (time * 2.0 + p as f32).sin();
                let pos = cam.project(at((u + wobble).clamp(0.02, 0.98), v));
                let alpha = (255.0 * (1.0 - (2.0 * v - 1.0).abs())).clamp(0.0, 255.0) as u8;
                painter.circle_filled(pos, 1.8 + 1.5 * v, Color32::from_white_alpha(alpha / 2 + 20));
            }
        }
        let centre = cam.project(at(0.5, 0.5));
        let t_mid = if inside_view { frame.air(0.5) } else { frame.surface(i, 0.5, &inputs) };
        labels.push((centre, format!("{}\n{:.0} °C", if inside_view { "Inside air" } else { face.label() }, t_mid)));
    }
    for (pos, text) in labels {
        let galley = painter.layout(text, egui::FontId::proportional(11.0), Color32::WHITE, 120.0);
        let r = egui::Rect::from_center_size(pos, galley.size() + Vec2::splat(4.0));
        painter.rect_filled(r, 3.0, Color32::from_black_alpha(140));
        painter.galley(r.min + Vec2::splat(2.0), galley, Color32::WHITE);
    }

    // The sun and its rays.
    if let Some(s) = frame.sun_local {
        let reach = span * 0.95;
        let sun3 = [s[0] as f32 * reach, s[1] as f32 * reach, s[2] as f32 * reach];
        let sun = cam.project(sun3);
        let sun = Pos2::new(sun.x.clamp(rect.left() + 14.0, rect.right() - legend_w - 14.0), sun.y.clamp(rect.top() + 14.0, rect.bottom() - 14.0));
        let gold = Color32::from_rgb(255, 196, 40);
        for (i, face) in Face::ALL.iter().enumerate() {
            if frame.irradiance[i] < 150.0 {
                continue;
            }
            let (_, at) = face_geometry(*face, w, dpt, h);
            for k in 0..3 {
                let target = cam.project(at(0.25 + 0.25 * k as f32, 0.7));
                let phase = (time * 1.5 + k as f32 * 0.33).fract();
                let a = sun + (target - sun) * phase;
                let b = sun + (target - sun) * (phase + 0.12).min(1.0);
                painter.line_segment([a, b], Stroke::new(2.0, gold));
            }
        }
        let pulse = 1.0 + 0.08 * (time * 3.0).sin();
        painter.circle_filled(sun, 9.0 * pulse, gold);
        painter.circle_stroke(sun, 13.0 * pulse, Stroke::new(1.0, gold.gamma_multiply(0.6)));
    }

    // Legend.
    let lx = rect.right() - legend_w + 8.0;
    let (ly0, ly1) = (rect.top() + 24.0, rect.bottom() - 16.0);
    let steps = 24;
    for k in 0..steps {
        let f0 = k as f32 / steps as f32;
        let f1 = (k + 1) as f32 / steps as f32;
        let r = egui::Rect::from_min_max(Pos2::new(lx, ly1 - (ly1 - ly0) * f1), Pos2::new(lx + 12.0, ly1 - (ly1 - ly0) * f0));
        painter.rect_filled(r, 0.0, ramp(f64::from((f0 + f1) / 2.0)));
    }
    let text = visuals.text_color();
    for (t, strong) in [(lo, false), ((lo + hi) / 2.0, false), (hi, false), (r.t_limit_c, true)] {
        let y = ly1 - (ly1 - ly0) * norm(t) as f32;
        let colour = if strong { visuals.error_fg_color } else { text };
        painter.line_segment([Pos2::new(lx - 3.0, y), Pos2::new(lx + 15.0, y)], Stroke::new(if strong { 2.0 } else { 1.0 }, colour));
        painter.text(Pos2::new(lx + 17.0, y), egui::Align2::LEFT_CENTER, format!("{t:.0}"), egui::FontId::proportional(10.0), colour);
    }
    painter.text(Pos2::new(lx - 4.0, rect.top() + 10.0), egui::Align2::LEFT_CENTER, "°C", egui::FontId::proportional(11.0), text);

    // Caption.
    let caption = if inputs.solar.outdoor {
        let hh = d.hour.floor();
        let mm = ((d.hour - hh) * 60.0).round();
        format!(
            "Solar time {:02.0}:{:02.0}  sun {:.0}°  Qs {:.0} W  top {:.1} °C",
            hh,
            mm.min(59.0),
            frame.sun_alt.max(0.0),
            frame.solar_w,
            frame.air(1.0)
        )
    } else {
        format!("Indoor  P {:.0} W  mid {:.1} °C  top {:.1} °C", r.internal_loss_w, frame.air(0.5), frame.air(1.0))
    };
    painter.text(rect.left_top() + Vec2::new(8.0, 8.0), egui::Align2::LEFT_TOP, caption, egui::FontId::proportional(12.0), text);
}

/// Top-of-enclosure temperature over the design day, with the limit and the shown hour.
fn day_chart(ui: &mut egui::Ui, d: &mut ThermalPanel, r: &Results) {
    if r.hours.len() < 2 {
        return;
    }
    let width = ui.available_width().max(200.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 90.0), Sense::click_and_drag());
    let visuals = ui.visuals().clone();
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 3.0, visuals.extreme_bg_color);
    let (h0, h1) = (r.hours.first().map_or(4.0, |h| h.hour), r.hours.last().map_or(20.0, |h| h.hour));
    let tmin = r.hours.iter().map(|h| h.t_mean_c).fold(f64::INFINITY, f64::min).min(r.t_limit_c) - 2.0;
    let tmax = r.hours.iter().map(|h| h.t_top_c).fold(f64::NEG_INFINITY, f64::max).max(r.t_limit_c) + 2.0;
    let inner = rect.shrink2(Vec2::new(30.0, 10.0));
    let x = |hour: f64| inner.left() + inner.width() * ((hour - h0) / (h1 - h0).max(0.1)) as f32;
    let y = |t: f64| inner.bottom() - inner.height() * ((t - tmin) / (tmax - tmin).max(0.1)) as f32;
    if let Some(pos) = response.interact_pointer_pos() {
        d.hour = (h0 + f64::from((pos.x - inner.left()) / inner.width().max(1.0)) * (h1 - h0)).clamp(h0, h1);
        d.playing = false;
    }
    painter.line_segment([Pos2::new(inner.left(), y(r.t_limit_c)), Pos2::new(inner.right(), y(r.t_limit_c))], Stroke::new(1.5, visuals.error_fg_color));
    let top: Vec<Pos2> = r.hours.iter().map(|h| Pos2::new(x(h.hour), y(h.t_top_c))).collect();
    let mean: Vec<Pos2> = r.hours.iter().map(|h| Pos2::new(x(h.hour), y(h.t_mean_c))).collect();
    painter.add(Shape::line(mean, Stroke::new(1.5, Color32::from_rgb(240, 170, 40))));
    painter.add(Shape::line(top, Stroke::new(2.0, Color32::from_rgb(220, 50, 40))));
    painter.line_segment([Pos2::new(x(d.hour), inner.top()), Pos2::new(x(d.hour), inner.bottom())], Stroke::new(1.0, visuals.strong_text_color()));
    let small = egui::FontId::proportional(10.0);
    let text = visuals.text_color();
    for hour in [6.0, 9.0, 12.0, 15.0, 18.0] {
        painter.text(Pos2::new(x(hour), rect.bottom() - 1.0), egui::Align2::CENTER_BOTTOM, format!("{hour:.0}h"), small.clone(), text);
    }
    painter.text(Pos2::new(rect.left() + 2.0, y(tmax - 2.0)), egui::Align2::LEFT_CENTER, format!("{:.0}", tmax - 2.0), small.clone(), text);
    painter.text(Pos2::new(rect.left() + 2.0, y(r.t_limit_c)), egui::Align2::LEFT_CENTER, format!("{:.0}", r.t_limit_c), small.clone(), visuals.error_fg_color);
    painter.text(rect.right_top() + Vec2::new(-4.0, 2.0), egui::Align2::RIGHT_TOP, "top — mean — limit", small, text);
}

// ------------------------------------------------------------------------------------------
// Inputs
// ------------------------------------------------------------------------------------------

fn num(ui: &mut egui::Ui, label: &str, v: &mut f64, range: std::ops::RangeInclusive<f64>, speed: f64, suffix: &str, tip: &str) {
    ui.label(label).on_hover_text(tip);
    ui.add(egui::DragValue::new(v).range(range).speed(speed).suffix(suffix)).on_hover_text(tip);
    ui.end_row();
}

fn model_size(app: &mut SolveApp) -> Result<[f64; 3], String> {
    let m = app.session.execute("inspect.measure", &serde_json::json!({})).map_err(|e| e.to_string())?;
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for body in m["bodies"].as_array().into_iter().flatten() {
        for i in 0..3 {
            if let (Some(a), Some(b)) = (body["bbox"]["min"][i].as_f64(), body["bbox"]["max"][i].as_f64()) {
                lo[i] = lo[i].min(a);
                hi[i] = hi[i].max(b);
            }
        }
    }
    let size = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
    if size.iter().all(|s| s.is_finite() && *s > 1.0) { Ok(size) } else { Err("No solid bodies to measure in this design.".into()) }
}

fn enclosure_inputs(app: &mut SolveApp, ui: &mut egui::Ui, d: &mut ThermalPanel) {
    egui::Grid::new("thermal-enclosure").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
        let i = &mut d.inputs;
        num(ui, "Height H", &mut i.height_mm, 50.0..=10_000.0, 5.0, " mm", "Outside height of the enclosure.");
        num(ui, "Width W", &mut i.width_mm, 50.0..=10_000.0, 5.0, " mm", "Outside width (the door side).");
        num(ui, "Depth D", &mut i.depth_mm, 50.0..=10_000.0, 5.0, " mm", "Outside depth, front to back.");
        ui.label("Installation").on_hover_text("IEC TR 60890 installation type: which faces are against a wall, a neighbour or a cover.");
        egui::ComboBox::from_id_salt("thermal-installation").selected_text(i.installation.label()).width(220.0).show_ui(ui, |ui| {
            for inst in Installation::ALL {
                ui.selectable_value(&mut i.installation, inst, inst.label());
            }
        });
        ui.end_row();
        ui.label("Material").on_hover_text("Sets the heat transfer coefficient k. Use the enclosure maker's value where given.");
        egui::ComboBox::from_id_salt("thermal-material").selected_text(i.material.label()).width(220.0).show_ui(ui, |ui| {
            for m in Material::ALL {
                ui.selectable_value(&mut i.material, m, m.label());
            }
        });
        ui.end_row();
        if i.material == Material::Custom {
            num(ui, "k", &mut i.k_custom, 0.5..=50.0, 0.05, " W/m²K", "Heat transfer coefficient of the shell.");
        }
        num(
            ui,
            "Distribution c",
            &mut i.distribution_c,
            1.0..=2.0,
            0.01,
            "",
            "IEC TR 60890 temperature distribution factor: top rise over mid-height rise. Take it from the TR for this enclosure size and vents; 1.3 is a default.",
        );
    });
    ui.horizontal(|ui| {
        if ui.button("Use model size").on_hover_text("Fill H, W, D from the bounding box of the design's bodies (Z up, X across, Y deep).").clicked() {
            match model_size(app) {
                Ok([x, y, z]) => {
                    d.inputs.width_mm = x.round();
                    d.inputs.depth_mm = y.round();
                    d.inputs.height_mm = z.round();
                    d.message = Some(format!("Size from the model: H {z:.0} × W {x:.0} × D {y:.0} mm"));
                }
                Err(e) => d.message = Some(e),
            }
        }
    });
}

fn loads_inputs(ui: &mut egui::Ui, d: &mut ThermalPanel) {
    let mut remove = None;
    egui::Grid::new("thermal-loads").num_columns(6).spacing([4.0, 3.0]).striped(true).show(ui, |ui| {
        ui.label("Item");
        ui.label("Qty");
        ui.label("Loss W").on_hover_text("Power loss of one item at rated current, from the maker's data.");
        ui.label("Load").on_hover_text("Operating current / rated current (or duty), 0 to 1.");
        ui.label("I²").on_hover_text("Loss rises with current squared: breakers, contactors, busbars, cables. Off: linear (VSDs, PSUs).");
        ui.label("");
        ui.end_row();
        for (n, load) in d.inputs.loads.iter_mut().enumerate() {
            ui.add(egui::TextEdit::singleline(&mut load.name).desired_width(110.0));
            ui.add(egui::DragValue::new(&mut load.quantity).range(0.0..=1000.0).speed(1.0));
            ui.add(egui::DragValue::new(&mut load.loss_w).range(0.0..=100_000.0).speed(1.0));
            ui.add(egui::DragValue::new(&mut load.utilisation).range(0.0..=1.0).speed(0.01));
            ui.checkbox(&mut load.current_dependent, "");
            if ui.small_button("✕").on_hover_text("Remove this line").clicked() {
                remove = Some(n);
            }
            ui.end_row();
        }
    });
    if let Some(n) = remove
        && n < d.inputs.loads.len()
    {
        d.inputs.loads.remove(n);
    }
    ui.horizontal(|ui| {
        if ui.button("Add line").clicked() && d.inputs.loads.len() < 500 {
            d.inputs.loads.push(Load { name: format!("Item {}", d.inputs.loads.len() + 1), ..Load::default() });
        }
        ui.label(RichText::new(format!("Total P = {:.0} W", d.inputs.internal_loss())).strong());
    });
}

fn environment_inputs(ui: &mut egui::Ui, d: &mut ThermalPanel) {
    egui::Grid::new("thermal-env").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
        let e = &mut d.inputs.environment;
        num(ui, "Ambient max", &mut e.t_max, -40.0..=70.0, 0.5, " °C", "Design maximum ambient (shade air temperature). Take it from the project specification.");
        num(ui, "Ambient 24 h avg", &mut e.t_avg24, -40.0..=70.0, 0.5, " °C", "AS/NZS IEC 61439.1 normal service: 24 h average ≤ 35 °C.");
        num(ui, "Ambient min", &mut e.t_min, -40.0..=50.0, 0.5, " °C", "Night minimum, for the heater.");
        num(ui, "RH at night", &mut e.rh_percent, 1.0..=100.0, 1.0, " %", "Relative humidity at the night minimum, for the dew point.");
        num(ui, "Altitude", &mut e.altitude_m, 0.0..=5000.0, 10.0, " m", "Raises the fan volume flow (thinner air).");
        num(
            ui,
            "Internal limit",
            &mut e.t_internal_limit,
            0.0..=100.0,
            0.5,
            " °C",
            "Maximum internal air temperature: the rating of the most sensitive device (VSD, PLC, UPS batteries) without derating.",
        );
        num(ui, "Heater setpoint", &mut e.heater_setpoint, -20.0..=40.0, 0.5, " °C", "Frost case: the heater holds at least this inside.");
        num(ui, "Condensation margin", &mut e.condensation_margin_k, 0.0..=20.0, 0.5, " K", "Anti-condensation: inside held this far above the night minimum.");
        num(ui, "Idle losses", &mut e.idle_loss_w, 0.0..=10_000.0, 1.0, " W", "Losses still on at night with the plant stopped (PSU, PLC, comms): they help the heater.");
    });
    if ui.button("AS/NZS IEC 61439.1 normal service (40 / 35 °C)").clicked() {
        d.inputs.environment.t_max = 40.0;
        d.inputs.environment.t_avg24 = 35.0;
    }
}

fn solar_inputs(ui: &mut egui::Ui, d: &mut ThermalPanel) {
    let s = &mut d.inputs.solar;
    ui.checkbox(&mut s.outdoor, "Outdoor: include the sun").on_hover_text("Clear-sky solar gain over the design day on the faces the sun reaches.");
    if !s.outdoor {
        return;
    }
    egui::Grid::new("thermal-sun").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
        num(ui, "Latitude", &mut s.latitude_deg, -66.0..=66.0, 0.1, "°", "South negative. Brisbane / SEQ about −27.5.");
        ui.label("Design day").on_hover_text("Day of the year. 355 is 21 December (southern summer solstice); 15 is mid-January.");
        ui.add(egui::DragValue::new(&mut s.day_of_year).range(1..=365));
        ui.end_row();
        ui.label("Door faces").on_hover_text("Compass bearing the front (door) faces. A west-facing door takes the afternoon sun.");
        ui.horizontal(|ui| {
            ui.add(egui::DragValue::new(&mut s.front_bearing_deg).range(0.0..=359.0).speed(1.0).suffix("°"));
            for (name, b) in [("N", 0.0), ("E", 90.0), ("S", 180.0), ("W", 270.0)] {
                if ui.selectable_label((s.front_bearing_deg - b).abs() < 0.5, name).clicked() {
                    s.front_bearing_deg = b;
                }
            }
        });
        ui.end_row();
        ui.label("Finish").on_hover_text("Solar absorptance of the paint or metal.");
        ui.horizontal(|ui| {
            ui.add(egui::DragValue::new(&mut s.absorptance).range(0.0..=1.0).speed(0.01));
            egui::ComboBox::from_id_salt("thermal-finish").selected_text("presets").width(90.0).show_ui(ui, |ui| {
                for (name, a) in [
                    ("White (0.25)", 0.25),
                    ("RAL 7035 light grey (0.5)", 0.5),
                    ("Stainless (0.45)", 0.45),
                    ("Mid grey (0.7)", 0.7),
                    ("Dark green / black (0.9)", 0.9),
                ] {
                    if ui.selectable_label((s.absorptance - a).abs() < 1e-6, name).clicked() {
                        s.absorptance = a;
                    }
                }
            });
        });
        ui.end_row();
        ui.label("Sunshield").on_hover_text("Share of the sun reaching the shell: 1 none; a ventilated double-skin sunshield about 0.2 (check the maker's data).");
        ui.horizontal(|ui| {
            ui.add(egui::DragValue::new(&mut s.shield_transmission).range(0.0..=1.0).speed(0.01));
            if ui.small_button("none").clicked() {
                s.shield_transmission = 1.0;
            }
            if ui.small_button("sunshield 0.2").clicked() {
                s.shield_transmission = 0.2;
            }
        });
        ui.end_row();
        num(ui, "Clear-sky scale", &mut s.clear_sky_scale, 0.0..=1.5, 0.01, "", "Multiplier on the clear-sky irradiance (1: about 1000 W/m² with the sun overhead).");
        num(ui, "Ground albedo", &mut s.ground_albedo, 0.0..=1.0, 0.01, "", "Ground reflectance: grass 0.2, concrete 0.3, light gravel 0.35.");
        num(ui, "Outside film h_o", &mut s.h_outside, 5.0..=60.0, 0.5, " W/m²K", "Outside convection + radiation coefficient; 17 still air, higher with wind.");
    });
}

// ------------------------------------------------------------------------------------------
// Results
// ------------------------------------------------------------------------------------------

fn results_view(ui: &mut egui::Ui, inputs: &Inputs, r: &Results) {
    let visuals = ui.visuals().clone();
    egui::Grid::new("thermal-results").num_columns(2).spacing([12.0, 3.0]).striped(true).show(ui, |ui| {
        let mut row = |k: &str, v: String| {
            ui.label(k);
            ui.label(RichText::new(v).strong());
            ui.end_row();
        };
        row("Effective area Ae", format!("{:.3} m²", r.effective_area_m2));
        row("k · Ae", format!("{:.2} W/K", r.conductance_w_k));
        row("Internal losses P", format!("{:.0} W", r.internal_loss_w));
        if inputs.solar.outdoor {
            let hh = r.worst_hour.floor();
            row("Solar gain Qs (worst)", format!("{:.0} W at {:02.0}:{:02.0}", r.solar_gain_w, hh, ((r.worst_hour - hh) * 60.0).round()));
        }
        row("Total heat", format!("{:.0} W", r.total_heat_w));
        row("Mean rise ΔT", format!("{:.1} K", r.dt_mean_k));
        row("Inside, mid-height", format!("{:.1} °C", r.t_mean_c));
        row("Inside, top", format!("{:.1} °C (limit {:.0})", r.t_top_c, r.t_limit_c));
        row("Inside, bottom", format!("{:.1} °C", r.t_bottom_c));
        row("Excess heat at limit", format!("{:.0} W", r.excess_heat_w));
        row("Filter fan", r.fan_m3_h.map_or("not possible (limit ≤ ambient)".into(), |v| format!("{v:.0} m³/h (f {:.2})", r.fan_factor)));
        row("Air/air heat exchanger", r.heat_exchanger_w_k.map_or("not possible".into(), |v| format!("{v:.1} W/K")));
        row("Cooling unit", format!("{:.0} W", r.cooling_unit_w));
        row("Heater (incl. 15 %)", format!("{:.0} W", r.heater_w));
        row("Dew point (night)", format!("{:.1} °C", r.dew_point_c));
    });
    ui.add_space(4.0);
    ui.label(RichText::new(&r.recommendation).strong());
    for w in &r.warnings {
        ui.label(RichText::new(format!("⚠ {w}")).color(visuals.warn_fg_color));
    }
    for n in &r.notes {
        ui.label(RichText::new(n).small().weak());
    }
    egui::CollapsingHeader::new("Faces").id_salt("thermal-faces").show(ui, |ui| {
        egui::Grid::new("thermal-face-table").num_columns(6).striped(true).show(ui, |ui| {
            for h in ["Face", "A m²", "b", "Ae m²", "G W/m²", "Surface °C"] {
                ui.label(RichText::new(h).small().strong());
            }
            ui.end_row();
            for f in &r.faces {
                ui.label(f.face.label());
                ui.label(format!("{:.3}", f.area_m2));
                ui.label(format!("{:.1}", f.factor));
                ui.label(format!("{:.3}", f.effective_m2));
                ui.label(format!("{:.0}", f.irradiance_w_m2));
                ui.label(format!("{:.1}", f.surface_c));
                ui.end_row();
            }
        });
    });
}

fn report_tools(ui: &mut egui::Ui, d: &mut ThermalPanel, r: Option<&Results>) {
    ui.horizontal_wrapped(|ui| {
        if let Some(r) = r
            && ui.button("Copy calculation sheet").on_hover_text("Plain-text sheet with inputs, faces, results and notes, for a design report.").clicked()
        {
            ui.ctx().copy_text(thermal::report(&d.inputs, r));
            d.message = Some("Calculation sheet copied to the clipboard.".into());
        }
        if ui.button("Copy inputs (JSON)").on_hover_text("Save these inputs as a record; also the parameters of the thermal.enclosure command.").clicked() {
            ui.ctx().copy_text(serde_json::to_string_pretty(&d.inputs).unwrap_or_default());
            d.message = Some("Inputs copied as JSON.".into());
        }
        if ui.button("Reset to example").clicked() {
            d.inputs = Inputs::default();
        }
    });
    egui::CollapsingHeader::new("Load inputs (JSON)").id_salt("thermal-import").show(ui, |ui| {
        ui.add(egui::TextEdit::multiline(&mut d.import_text).desired_rows(4).desired_width(f32::INFINITY).hint_text("Paste inputs copied earlier"));
        if ui.button("Load").clicked() {
            match serde_json::from_str::<Inputs>(&d.import_text) {
                Ok(i) => match i.validate() {
                    Ok(()) => {
                        d.inputs = i;
                        d.message = Some("Inputs loaded.".into());
                    }
                    Err(e) => d.message = Some(e),
                },
                Err(e) => d.message = Some(format!("Not valid inputs: {e}")),
            }
        }
    });
}

fn body(app: &mut SolveApp, ui: &mut egui::Ui, d: &mut ThermalPanel) {
    let result = d.results();
    egui::ScrollArea::vertical().id_salt("thermal-scroll").auto_shrink([false, false]).show(ui, |ui| {
        let visuals = ui.visuals().clone();
        match &result {
            Ok(r) => {
                let (text, colour) = if r.passive_ok {
                    (format!("PASS  natural cooling, top {:.1} °C ≤ {:.0} °C", r.t_top_c, r.t_limit_c), Color32::from_rgb(40, 160, 70))
                } else {
                    (format!("COOLING NEEDED  top {:.1} °C > {:.0} °C", r.t_top_c, r.t_limit_c), visuals.error_fg_color)
                };
                ui.label(RichText::new(text).strong().color(colour));
                ui.horizontal_wrapped(|ui| {
                    ui.selectable_value(&mut d.view, View::Surface, "Surface").on_hover_text("Outside surface temperature of each face.");
                    ui.selectable_value(&mut d.view, View::InsideAir, "Inside air").on_hover_text("The air inside by height, door removed, with convection.");
                    ui.separator();
                    ui.toggle_value(&mut d.spin, "⟳ Spin").on_hover_text("Turn the enclosure; drag the picture to turn it by hand.");
                    if d.inputs.solar.outdoor {
                        let label = if d.playing { "⏸ Pause day" } else { "▶ Play day" };
                        if ui.button(label).on_hover_text("Run the sun across the design day.").clicked() {
                            d.playing = !d.playing;
                        }
                        if ui.button("Worst hour").clicked() {
                            d.hour = r.worst_hour;
                            d.playing = false;
                        }
                    }
                });
                heat_map(ui, d, r);
                if d.inputs.solar.outdoor {
                    let mut hour = d.hour;
                    if ui.add(egui::Slider::new(&mut hour, 4.0..=20.0).text("solar time h").step_by(0.25)).changed() {
                        d.hour = hour;
                        d.playing = false;
                    }
                    day_chart(ui, d, r);
                }
            }
            Err(e) => {
                ui.label(RichText::new(format!("Check the inputs: {e}")).color(visuals.error_fg_color));
            }
        }
        if let Some(m) = &d.message {
            ui.label(RichText::new(m).italics());
        }
        egui::CollapsingHeader::new("Enclosure").id_salt("thermal-sec-enclosure").default_open(true).show(ui, |ui| enclosure_inputs(app, ui, d));
        egui::CollapsingHeader::new("Heat losses").id_salt("thermal-sec-loads").default_open(true).show(ui, |ui| loads_inputs(ui, d));
        egui::CollapsingHeader::new("Ambient and limits").id_salt("thermal-sec-env").default_open(true).show(ui, |ui| environment_inputs(ui, d));
        egui::CollapsingHeader::new("Outdoor sun").id_salt("thermal-sec-sun").default_open(true).show(ui, |ui| solar_inputs(ui, d));
        if let Ok(r) = &result {
            egui::CollapsingHeader::new("Results").id_salt("thermal-sec-results").default_open(true).show(ui, |ui| results_view(ui, &d.inputs, r));
        }
        egui::CollapsingHeader::new("Report").id_salt("thermal-sec-report").default_open(true).show(ui, |ui| report_tools(ui, d, result.as_ref().ok()));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ramp_runs_cold_to_hot_and_survives_nan() {
        assert_eq!(ramp(0.0), Color32::from_rgb(40, 70, 200));
        assert_eq!(ramp(1.0), Color32::from_rgb(220, 40, 30));
        assert_eq!(ramp(f64::NAN), ramp(0.0));
        assert_eq!(ramp(5.0), ramp(1.0));
    }

    #[test]
    fn camera_sees_front_and_top_from_the_default_view() {
        let cam = Camera { yaw: 0.0, elevation: 0.45, scale: 100.0, centre: Pos2::ZERO };
        assert!(cam.faces_viewer([0.0, -1.0, 0.0]), "front");
        assert!(cam.faces_viewer([0.0, 0.0, 1.0]), "top");
        assert!(!cam.faces_viewer([0.0, 1.0, 0.0]), "back");
        assert!(!cam.faces_viewer([0.0, 0.0, -1.0]), "floor");
        // Up on the model is up on the screen.
        assert!(cam.project([0.0, 0.0, 1.0]).y < cam.project([0.0, 0.0, 0.0]).y);
    }

    #[test]
    fn inside_air_is_hotter_at_the_top() {
        let inputs = Inputs::default();
        let r = thermal::calculate(&inputs).unwrap();
        let f = Frame::at(&inputs, &r, 12.0);
        assert!(f.air(1.0) > f.air(0.5) && f.air(0.5) > f.air(0.0));
        assert!((f.air(0.5) - r.t_mean_c).abs() < 0.05);
    }
}
