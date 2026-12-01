//! The Enclosure Thermal panel: inputs for `thermal.enclosure` (enclosure size, installation
//! type, material, heat losses, ambient, outdoor sun, filter fan), its results, and an animated
//! heat and airflow simulation drawn twice: in the panel, and on the enclosure model itself in
//! the 3D view. The faces are coloured by surface temperature (or the inside air by height), the
//! zones over the limit pulse, the air moves (natural convection rising, or the fan's stream from
//! the low inlet to the high outlet), and switching the fan on cools the picture down to the fan
//! case over a second or so. Outdoors the sun moves over the design day.
//! The toolbar's Enclosure Thermal button (`ui.start` of `thermal.enclosure`) opens it.
//!
//! The numbers come from `solidcraft_thermal`, the same code the command runs, so the panel, the
//! CLI and MCP agree. The inputs stay with the window for the session; Copy inputs saves them as
//! JSON for a record, Load inputs reads them back.

use egui::{Color32, Pos2, RichText, Sense, Shape, Stroke, Vec2};
use solidcraft_thermal::{self as thermal, Face, Inputs, Installation, Load, Material, Outlet, Results};

use crate::SolveApp;

mod cutaway;

pub(crate) const TITLE_KEY: &str = "cmd.thermal_enclosure";

/// How the heat map shows the enclosure.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum View {
    /// Opened on the viewer's side: smooth temperature contours on the inside walls, the
    /// mounting plate and the heat sources, the air coloured by velocity (CFD-style picture).
    #[default]
    CutAway,
    /// Outside surface temperature of each face.
    Surface,
    /// Inside air by height (door removed), with the airflow.
    InsideAir,
}

/// The enclosure in the design, world millimetres: (design revision, min, max, from bodies).
type ModelBox = (u64, [f64; 3], [f64; 3], bool);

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
    /// Draw the simulation on the model in the 3D view.
    pub show_on_model: bool,
    /// Draw the moving air.
    pub show_airflow: bool,
    model_box: Option<ModelBox>,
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
            view: View::CutAway,
            show_on_model: true,
            show_airflow: true,
            model_box: None,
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

    fn cached(&self) -> Option<&Results> {
        self.cache.as_ref().and_then(|(_, r)| r.as_ref().ok())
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
// The simulation picture, shared by the panel and the 3D view
// ------------------------------------------------------------------------------------------

/// Rainbow ramp as CFD post-processors draw it: blue, cyan, green, yellow, red.
fn ramp(t: f64) -> Color32 {
    let t = if t.is_finite() { t.clamp(0.0, 1.0) } else { 0.0 } as f32;
    const STOPS: [(f32, [u8; 3]); 5] =
        [(0.0, [0, 40, 255]), (0.25, [0, 210, 255]), (0.5, [40, 215, 60]), (0.75, [255, 225, 0]), (1.0, [235, 20, 20])];
    for w in STOPS.windows(2) {
        let (a, ca) = w[0];
        let (b, cb) = w[1];
        if t <= b {
            let f = if b > a { (t - a) / (b - a) } else { 0.0 };
            let mix = |i: usize| (f32::from(ca[i]) + (f32::from(cb[i]) - f32::from(ca[i])) * f).round() as u8;
            return Color32::from_rgb(mix(0), mix(1), mix(2));
        }
    }
    Color32::from_rgb(235, 20, 20)
}

fn with_alpha(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

/// The fan blend shown now: eases from 0 (fan off) to 1 (fan on) over about a second, so
/// switching the fan on shows the enclosure cooling down.
fn fan_blend(ctx: &egui::Context, r: &Results) -> f32 {
    ctx.animate_value_with_time(egui::Id::unique("thermal-fan-blend"), if r.fan_case.is_some() { 1.0 } else { 0.0 }, 1.4)
}

/// The temperatures the picture shows at one solar time, with the fan blended in.
#[derive(Clone)]
struct Frame {
    t_ambient: f64,
    natural: [f64; 3],
    fan: [f64; 3],
    blend: f64,
    irradiance: [f64; 6],
    solar_w: f64,
    sun_local: Option<[f64; 3]>,
    sun_alt: f64,
    limit: f64,
    /// Airflow of the fan case, m³/h (0 without).
    airflow: f64,
    outlet: Outlet,
}

impl Frame {
    fn at(inputs: &Inputs, r: &Results, hour: f64, blend: f32) -> Self {
        let (irr, alt, _) = thermal::face_irradiance(inputs, hour);
        let k = r.k;
        let h_o = inputs.solar.h_outside;
        let solar: f64 = r.faces.iter().zip(irr).map(|(f, g)| k * f.effective_m2 * inputs.solar.absorptance * g / h_o).sum();
        let p = r.internal_loss_w + solar;
        let c = inputs.distribution_c;
        let airflow = r.fan_case.as_ref().map_or(0.0, |f| f.airflow_m3_h);
        let natural = thermal::profile(p, r.conductance_w_k, c, None);
        let fan = if airflow > 0.0 { thermal::profile(p, r.conductance_w_k, c, Some((airflow, r.fan_factor))) } else { natural };
        let sun_local = (inputs.solar.outdoor && alt > 0.5).then(|| {
            let (s, _) = thermal::sun(inputs.solar.latitude_deg, inputs.solar.day_of_year, hour);
            let front = Face::Front.normal(inputs.solar.front_bearing_deg);
            let right = Face::Right.normal(inputs.solar.front_bearing_deg);
            let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
            // Local axes: x to the right of the door, y into the enclosure (front at −y), z up.
            [dot(s, right), -dot(s, front), s[2]]
        });
        Self {
            t_ambient: inputs.environment.t_max,
            natural,
            fan,
            blend: f64::from(blend.clamp(0.0, 1.0)),
            irradiance: irr,
            solar_w: solar,
            sun_local,
            sun_alt: alt,
            limit: r.t_limit_c,
            airflow,
            outlet: inputs.ventilation.outlet,
        }
    }
    /// Inside air at height fraction `z` (0 floor, 1 roof): through bottom, mid and top.
    fn air(&self, z: f64) -> f64 {
        let z = z.clamp(0.0, 1.0);
        let along = |p: &[f64; 3]| if z < 0.5 { p[0] + (p[1] - p[0]) * z * 2.0 } else { p[1] + (p[2] - p[1]) * (z - 0.5) * 2.0 };
        self.t_ambient + along(&self.natural) * (1.0 - self.blend) + along(&self.fan) * self.blend
    }
    /// Outside surface of a face at height fraction `z`.
    fn surface(&self, face: usize, z: f64, inputs: &Inputs) -> f64 {
        let h_o = inputs.solar.h_outside;
        let h_i = 8.0;
        let sol_air = self.t_ambient + inputs.solar.absorptance * self.irradiance[face] / h_o;
        let inside = if face == 4 { self.air(1.0) } else { self.air(z) };
        (h_i * inside + h_o * sol_air) / (h_i + h_o)
    }
    fn hottest(&self, inputs: &Inputs) -> f64 {
        (0..6).map(|i| self.surface(i, 1.0, inputs)).fold(self.air(1.0), f64::max)
    }
}

/// A face: its local outward normal, and its point at (u, v) = (0..1 across, 0..1 up), in local
/// metres centred on the enclosure (x right of the door, y in, z up).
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

/// How a picture maps the enclosure to the screen.
struct View3<'a> {
    project: &'a dyn Fn([f32; 3]) -> Option<Pos2>,
    /// Whether a face with this outward normal and centre faces the viewer.
    visible: &'a dyn Fn([f32; 3], [f32; 3]) -> bool,
    /// Enclosure size, local metres (w, d, h).
    size: [f32; 3],
}

struct Paint {
    inside: bool,
    airflow: bool,
    /// Alpha of the face colours (255 opaque in the panel, translucent on the model).
    alpha: u8,
    time: f32,
    lo: f64,
    hi: f64,
    labels: bool,
}

impl Paint {
    fn colour(&self, t: f64) -> Color32 {
        with_alpha(ramp((t - self.lo) / (self.hi - self.lo).max(1e-6)), self.alpha)
    }
}

/// One air path: a fan blowing in low, an exhaust filter high (local metres, enclosure centre at
/// the origin, x right of the door, y in, z up), and the faces they are cut into.
struct AirPath {
    inlet: [f32; 3],
    in_face: Face,
    outlet: [f32; 3],
    out_face: Face,
}

/// The fan and filter positions for the chosen arrangement.
fn air_paths(f: &Frame, size: [f32; 3]) -> Vec<AirPath> {
    let [w, d, h] = size;
    let (low, high) = (-h / 2.0 + 0.15 * h, h / 2.0 - 0.15 * h);
    let front_in = [0.0, -d / 2.0, -h / 2.0 + 0.12 * h];
    let one = |outlet: [f32; 3], out_face: Face| vec![AirPath { inlet: front_in, in_face: Face::Front, outlet, out_face }];
    match f.outlet {
        Outlet::BothSides => vec![
            AirPath { inlet: [-w / 2.0, 0.0, low], in_face: Face::Left, outlet: [-w / 2.0, 0.0, high], out_face: Face::Left },
            AirPath { inlet: [w / 2.0, 0.0, low], in_face: Face::Right, outlet: [w / 2.0, 0.0, high], out_face: Face::Right },
        ],
        Outlet::FrontTop => one([0.0, -d / 2.0, h / 2.0 - 0.12 * h], Face::Front),
        Outlet::Roof => one([0.0, 0.0, h / 2.0], Face::Top),
        Outlet::BackTop => one([0.0, d / 2.0, h / 2.0 - 0.12 * h], Face::Back),
        Outlet::SideTop => one([w / 2.0, 0.0, h / 2.0 - 0.12 * h], Face::Right),
    }
}

/// Draw the enclosure's faces coloured by temperature, the zones over the limit, the fan's inlet
/// and outlet, and the moving air. Returns the screen point of the hottest zone.
fn paint_enclosure(painter: &egui::Painter, v: &View3<'_>, f: &Frame, inputs: &Inputs, p: &Paint) -> Option<Pos2> {
    let [w, dpt, h] = v.size;
    let (nu, nv) = (6, 14);
    let pulse = 0.5 + 0.5 * (p.time * 4.0).sin();
    let mut hot: Option<(f64, Pos2)> = None;
    let mut labels = Vec::new();
    for (i, face) in Face::ALL.iter().enumerate() {
        let (normal, at) = face_geometry(*face, w, dpt, h);
        if !(v.visible)(normal, at(0.5, 0.5)) {
            continue;
        }
        let inside_view = p.inside && *face == Face::Front;
        for iu in 0..nu {
            for iv in 0..nv {
                let (u0, u1) = (iu as f32 / nu as f32, (iu + 1) as f32 / nu as f32);
                let (v0, v1) = (iv as f32 / nv as f32, (iv + 1) as f32 / nv as f32);
                let z = match face {
                    Face::Top => 1.0,
                    Face::Bottom => 0.0,
                    _ => f64::from((v0 + v1) / 2.0),
                };
                let t = if inside_view { f.air(z) } else { f.surface(i, z, inputs) };
                let corners = [at(u0, v0), at(u1, v0), at(u1, v1), at(u0, v1)];
                let Some(quad) = corners.iter().map(|c| (v.project)(*c)).collect::<Option<Vec<Pos2>>>() else { continue };
                if t > f.limit {
                    let centre = (v.project)(at((u0 + u1) / 2.0, (v0 + v1) / 2.0));
                    if let Some(c) = centre
                        && hot.is_none_or(|(ht, _)| t > ht)
                    {
                        hot = Some((t, c));
                    }
                }
                let over = t > f.limit;
                painter.add(Shape::convex_polygon(quad.clone(), p.colour(t), Stroke::NONE));
                if over {
                    // Over the limit: a pulsing red edge on each cell.
                    let a = (60.0 + 150.0 * pulse) as u8;
                    painter.add(Shape::closed_line(quad, Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 30, 30, a))));
                }
            }
        }
        let outline: Vec<Pos2> = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)].iter().filter_map(|(u, vv)| (v.project)(at(*u, *vv))).collect();
        if outline.len() == 4 {
            painter.add(Shape::closed_line(outline, Stroke::new(1.2, Color32::from_black_alpha(160))));
        }
        if p.labels
            && let Some(centre) = (v.project)(at(0.5, 0.5))
        {
            let t_mid = if inside_view { f.air(0.5) } else { f.surface(i, 0.5, inputs) };
            labels.push((centre, format!("{}\n{:.0} °C", if inside_view { "Inside air" } else { face.label() }, t_mid)));
        }
    }

    // The fans (low, blowing in, blades turning) and the exhaust filters (high).
    let blend = f.blend as f32;
    let paths = air_paths(f, v.size);
    if blend > 0.02 && f.airflow > 0.0 {
        let r = (0.11 * w.min(dpt).min(h)).max(0.04);
        let disc = |c: [f32; 3], n: [f32; 3], radius: f32, a: f32| -> [f32; 3] {
            // A point on a circle in the face's plane.
            let (e1, e2) = if n[2].abs() > 0.5 {
                ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0])
            } else if n[0].abs() > 0.5 {
                ([0.0, 1.0, 0.0], [0.0, 0.0, 1.0])
            } else {
                ([1.0, 0.0, 0.0], [0.0, 0.0, 1.0])
            };
            let (s, co) = a.sin_cos();
            [c[0] + radius * (co * e1[0] + s * e2[0]), c[1] + radius * (co * e1[1] + s * e2[1]), c[2] + radius * (co * e1[2] + s * e2[2])]
        };
        let ring = |c: [f32; 3], n: [f32; 3], colour: Color32| {
            if !(v.visible)(n, c) {
                return;
            }
            let pts: Vec<Pos2> = (0..24).filter_map(|k| (v.project)(disc(c, n, r, k as f32 / 24.0 * std::f32::consts::TAU))).collect();
            if pts.len() == 24 {
                painter.add(Shape::convex_polygon(
                    pts,
                    with_alpha(Color32::from_gray(30), (200.0 * blend) as u8),
                    Stroke::new(2.0, with_alpha(colour, (255.0 * blend) as u8)),
                ));
            }
        };
        // An exhaust filter: a square grille with louvres.
        let filter = |c: [f32; 3], n: [f32; 3]| {
            if !(v.visible)(n, c) {
                return;
            }
            let corner = |k: f32| disc(c, n, r * std::f32::consts::SQRT_2, k * std::f32::consts::FRAC_PI_2 + std::f32::consts::FRAC_PI_4);
            let pts: Vec<Pos2> = (0..4).filter_map(|k| (v.project)(corner(k as f32))).collect();
            if pts.len() == 4 {
                let edge = with_alpha(Color32::from_rgb(255, 90, 60), (255.0 * blend) as u8);
                painter.add(Shape::convex_polygon(pts.clone(), with_alpha(Color32::from_gray(40), (190.0 * blend) as u8), Stroke::new(2.0, edge)));
                for k in 1..4 {
                    let t = k as f32 / 4.0;
                    let a = pts[1] + (pts[2] - pts[1]) * t;
                    let b = pts[0] + (pts[3] - pts[0]) * t;
                    painter.line_segment([a, b], Stroke::new(1.0, edge));
                }
            }
        };
        let spin = p.time * (4.0 + (f.airflow as f32 / paths.len().max(1) as f32 / 100.0).min(20.0));
        for path in &paths {
            let (in_n, _) = face_geometry(path.in_face, w, dpt, h);
            let (out_n, _) = face_geometry(path.out_face, w, dpt, h);
            ring(path.inlet, in_n, Color32::from_rgb(60, 150, 255));
            filter(path.outlet, out_n);
            // Fan blades turning at the inlet, faster with more air.
            if (v.visible)(in_n, path.inlet) {
                for b in 0..3 {
                    let a = spin + b as f32 * std::f32::consts::TAU / 3.0;
                    if let (Some(c), Some(tip)) = ((v.project)(path.inlet), (v.project)(disc(path.inlet, in_n, r * 0.85, a))) {
                        painter.line_segment([c, tip], Stroke::new(3.0, with_alpha(Color32::from_gray(220), (255.0 * blend) as u8)));
                    }
                }
            }
        }
    }

    // The air: natural convection plumes, and the fan's stream from the inlet to the outlet.
    if p.airflow {
        let natural_alpha = 1.0 - blend;
        let speed_n = ((f.natural[1] as f32) / 25.0).clamp(0.08, 1.2);
        for i in 0..60u32 {
            if natural_alpha < 0.03 {
                break;
            }
            // Rise in the middle of the enclosure, fall back along the walls.
            let x = (hash(i, 1) - 0.5) * 0.7 * w;
            let y = (hash(i, 4) - 0.5) * 0.7 * dpt;
            let s = (hash(i, 2) + p.time * speed_n * (0.12 + 0.08 * hash(i, 3))).fract();
            let z = -h / 2.0 + s * h;
            let wob = 0.03 * w * (p.time * 1.7 + i as f32).sin();
            let Some(pos) = (v.project)([x + wob, y, z]) else { continue };
            let t = f.air(f64::from(s));
            let alpha = (natural_alpha * 220.0 * (1.0 - (2.0 * s - 1.0).abs()).max(0.15)) as u8;
            painter.circle_filled(pos, 1.6 + 1.6 * s, with_alpha(ramp((t - p.lo) / (p.hi - p.lo).max(1e-6)), alpha));
        }
        if blend > 0.03 && f.airflow > 0.0 && !paths.is_empty() {
            let volume = (w * dpt * h).max(1e-3);
            let ach = (f.airflow as f32 / volume).max(1.0);
            let speed = (ach / 250.0).clamp(0.15, 1.4);
            for i in 0..90u32 {
                // A curved path: in at a fan, across into the enclosure past the equipment, up
                // and out of that side's filter.
                let AirPath { inlet, outlet, .. } = paths[i as usize % paths.len()];
                let s = (hash(i, 7) + p.time * speed * (0.8 + 0.4 * hash(i, 8))).fract();
                let mid = [(inlet[0] + outlet[0]) / 2.0, (inlet[1] + outlet[1]) / 2.0];
                let ctrl = [mid[0] * 0.2 + (hash(i, 9) - 0.5) * 0.8 * w, mid[1] * 0.2 + (hash(i, 10) - 0.5) * 0.6 * dpt, 0.0];
                let q = |a: f32, b: f32, c: f32| (1.0 - s) * (1.0 - s) * a + 2.0 * (1.0 - s) * s * b + s * s * c;
                let pt = [q(inlet[0], ctrl[0], outlet[0]), q(inlet[1], ctrl[1], outlet[1]), q(inlet[2], ctrl[2], outlet[2])];
                let Some(pos) = (v.project)(pt) else { continue };
                let zf = f64::from((pt[2] + h / 2.0) / h.max(1e-6));
                let t = f.air(zf);
                let alpha = (blend * 235.0 * (1.0 - (2.0 * s - 1.0).abs()).max(0.25)) as u8;
                // A short streak along the path shows the direction.
                let s2 = (s - 0.03).max(0.0);
                let q2 = |a: f32, b: f32, c: f32| (1.0 - s2) * (1.0 - s2) * a + 2.0 * (1.0 - s2) * s2 * b + s2 * s2 * c;
                let tail = [q2(inlet[0], ctrl[0], outlet[0]), q2(inlet[1], ctrl[1], outlet[1]), q2(inlet[2], ctrl[2], outlet[2])];
                let colour = with_alpha(ramp((t - p.lo) / (p.hi - p.lo).max(1e-6)), alpha);
                if let Some(tp) = (v.project)(tail) {
                    painter.line_segment([tp, pos], Stroke::new(2.2, colour));
                }
                painter.circle_filled(pos, 2.0, colour);
            }
        }
    }

    for (pos, text) in labels {
        let galley = painter.layout(text, egui::FontId::proportional(11.0), Color32::WHITE, 120.0);
        let r = egui::Rect::from_center_size(pos, galley.size() + Vec2::splat(4.0));
        painter.rect_filled(r, 3.0, Color32::from_black_alpha(140));
        painter.galley(r.min + Vec2::splat(2.0), galley, Color32::WHITE);
    }
    hot.map(|(_, at)| at)
}

/// The colour scale and its legend.
fn scale(f: &Frame, inputs: &Inputs) -> (f64, f64) {
    let lo = f.t_ambient - 2.0;
    // Fixed to the fan-off picture, so the fan visibly cools it.
    let off = Frame { blend: 0.0, ..f.clone() };
    let hi = off.hottest(inputs).max(f.limit).max(lo + 5.0) + 1.0;
    (lo, hi)
}

fn legend(painter: &egui::Painter, x: f32, y0: f32, y1: f32, lo: f64, hi: f64, limit: f64, text: Color32, warn: Color32) {
    let steps = 24;
    let norm = |t: f64| ((t - lo) / (hi - lo).max(1e-6)) as f32;
    for k in 0..steps {
        let f0 = k as f32 / steps as f32;
        let f1 = (k + 1) as f32 / steps as f32;
        let r = egui::Rect::from_min_max(Pos2::new(x, y1 - (y1 - y0) * f1), Pos2::new(x + 12.0, y1 - (y1 - y0) * f0));
        painter.rect_filled(r, 0.0, ramp(f64::from((f0 + f1) / 2.0)));
    }
    for (t, strong) in [(lo, false), ((lo + hi) / 2.0, false), (hi, false), (limit, true)] {
        let y = y1 - (y1 - y0) * norm(t).clamp(0.0, 1.0);
        let colour = if strong { warn } else { text };
        painter.line_segment([Pos2::new(x - 3.0, y), Pos2::new(x + 15.0, y)], Stroke::new(if strong { 2.0 } else { 1.0 }, colour));
        painter.text(Pos2::new(x + 17.0, y), egui::Align2::LEFT_CENTER, format!("{t:.0}"), egui::FontId::proportional(10.0), colour);
    }
    painter.text(Pos2::new(x - 4.0, y0 - 12.0), egui::Align2::LEFT_CENTER, "°C", egui::FontId::proportional(11.0), text);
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

fn caption(d: &ThermalPanel, f: &Frame, r: &Results) -> String {
    let fan = if f.blend > 0.5 { format!("  fan {:.0} m³/h", f.airflow) } else { String::new() };
    if d.inputs.solar.outdoor {
        let hh = d.hour.floor();
        let mm = ((d.hour - hh) * 60.0).round();
        format!("Solar time {:02.0}:{:02.0}  sun {:.0}°  Qs {:.0} W  top {:.1} °C{fan}", hh, mm.min(59.0), f.sun_alt.max(0.0), f.solar_w, f.air(1.0))
    } else {
        format!("P {:.0} W  mid {:.1} °C  top {:.1} °C{fan}", r.internal_loss_w, f.air(0.5), f.air(1.0))
    }
}

fn heat_map(ui: &mut egui::Ui, d: &mut ThermalPanel, r: &Results) {
    let inputs = d.inputs.clone();
    let blend = fan_blend(ui.ctx(), r);
    let frame = Frame::at(&inputs, r, d.hour, blend);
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
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
    let visuals = ui.visuals().clone();
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, visuals.extreme_bg_color);

    let (w, dpt, h) = ((inputs.width_mm / 1000.0) as f32, (inputs.depth_mm / 1000.0) as f32, (inputs.height_mm / 1000.0) as f32);
    let cut = d.view == View::CutAway;
    let legend_w = if cut { 92.0 } else { 54.0 };
    let span = (w * w + dpt * dpt).sqrt().max(h).max(0.01);
    let cam = Camera {
        yaw: d.yaw,
        elevation: 0.45,
        scale: ((rect.width() - legend_w - 30.0).min(rect.height() - 50.0) / (span * 1.35)).max(1.0),
        centre: Pos2::new(rect.left() + (rect.width() - legend_w) / 2.0, rect.center().y + 12.0),
    };
    let (lo, hi) = if cut { cutaway::range(&frame, &inputs, [w, dpt, h]) } else { scale(&frame, &inputs) };

    // Ground shadow.
    let ground: Vec<Pos2> = [[-w / 2.0, -dpt / 2.0], [w / 2.0, -dpt / 2.0], [w / 2.0, dpt / 2.0], [-w / 2.0, dpt / 2.0]]
        .iter()
        .map(|p| cam.project([p[0] * 1.25, p[1] * 1.25, -h / 2.0]))
        .collect();
    painter.add(Shape::convex_polygon(ground, visuals.faint_bg_color, Stroke::NONE));

    let project = |p: [f32; 3]| Some(cam.project(p));
    let visible = |n: [f32; 3], _c: [f32; 3]| cam.faces_viewer(n);
    let view = View3 { project: &project, visible: &visible, size: [w, dpt, h] };
    let paint = Paint { inside: d.view == View::InsideAir, airflow: d.show_airflow, alpha: 255, time, lo, hi, labels: true };
    let field = cutaway::Field::new(&frame, &inputs, [w, dpt, h]);
    if cut {
        if let Some((at, text)) = cutaway::paint(&painter, &view, &field, &paint) {
            hot_marker(&painter, at, &text, time, 12.0);
        }
    } else {
        paint_enclosure(&painter, &view, &frame, &inputs, &paint);
    }

    // The sun and its rays.
    if let Some(s) = frame.sun_local {
        let reach = span * 0.95;
        let sun = cam.project([s[0] as f32 * reach, s[1] as f32 * reach, s[2] as f32 * reach]);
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

    if cut {
        cutaway::legends(
            &painter,
            Pos2::new(rect.right() - legend_w + 22.0, rect.top() + 8.0),
            &field,
            lo,
            hi,
            visuals.text_color(),
            visuals.error_fg_color,
        );
        painter.text(
            rect.left_bottom() + Vec2::new(8.0, -6.0),
            egui::Align2::LEFT_BOTTOM,
            cutaway::NOT_CFD,
            egui::FontId::proportional(10.0),
            visuals.weak_text_color(),
        );
    } else {
        legend(
            &painter,
            rect.right() - legend_w + 8.0,
            rect.top() + 24.0,
            rect.bottom() - 16.0,
            lo,
            hi,
            r.t_limit_c,
            visuals.text_color(),
            visuals.error_fg_color,
        );
    }
    painter.text(
        rect.left_top() + Vec2::new(8.0, 8.0),
        egui::Align2::LEFT_TOP,
        caption(d, &frame, r),
        egui::FontId::proportional(12.0),
        visuals.text_color(),
    );
}

/// A pulsing red ring at a hot spot, with its label.
fn hot_marker(painter: &egui::Painter, at: Pos2, text: &str, time: f32, font: f32) {
    let pulse = 1.0 + 0.15 * (time * 4.0).sin();
    painter.circle_stroke(at, 14.0 * pulse, Stroke::new(2.5, Color32::from_rgb(255, 40, 40)));
    let galley = painter.layout_no_wrap(text.to_string(), egui::FontId::proportional(font), Color32::WHITE);
    let r2 = egui::Rect::from_min_size(at + Vec2::new(18.0, -10.0), galley.size() + Vec2::splat(6.0));
    painter.rect_filled(r2, 3.0, Color32::from_rgba_unmultiplied(160, 20, 20, 220));
    painter.galley(r2.min + Vec2::splat(3.0), galley, Color32::WHITE);
}

/// Draw the simulation on the enclosure model in the 3D view, while the panel is open and
/// "Show on the model" is on: the enclosure's box in the design (its bodies' bounding box; the
/// entered size at the origin when there are none), translucent heat colours on the faces that
/// face the camera, the zones over the limit pulsing, the air moving inside, a hot-spot marker
/// and a legend. Display only: the design is not changed.
pub fn viewport_overlay(app: &SolveApp, painter: &egui::Painter, proj: &crate::viewport::Proj) {
    if !available(app) {
        return;
    }
    let Some(d) = app.thermal.as_ref().filter(|d| d.show_on_model) else { return };
    let Some(r) = d.cached() else { return };
    let ctx = painter.ctx();
    let time = ctx.input(|i| i.time) as f32;
    let blend = fan_blend(ctx, r);
    let frame = Frame::at(&d.inputs, r, d.hour, blend);
    let (min, max) = match d.model_box {
        Some((_, min, max, true)) => (min, max),
        _ => {
            let (w, dp, h) = (d.inputs.width_mm, d.inputs.depth_mm, d.inputs.height_mm);
            ([-w / 2.0, -dp / 2.0, 0.0], [w / 2.0, dp / 2.0, h])
        }
    };
    let centre = [(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0, (min[2] + max[2]) / 2.0];
    let size = [((max[0] - min[0]) / 1000.0) as f32, ((max[1] - min[1]) / 1000.0) as f32, ((max[2] - min[2]) / 1000.0) as f32];
    if !size.iter().all(|s| s.is_finite() && *s > 0.0) {
        return;
    }
    // Local metres to world millimetres; 0.5 % proud of the faces so the colours sit on them.
    let world = |p: [f32; 3]| {
        solidcore_record::Vec3::new(centre[0] + f64::from(p[0]) * 1005.0, centre[1] + f64::from(p[1]) * 1005.0, centre[2] + f64::from(p[2]) * 1005.0)
    };
    let project = |p: [f32; 3]| proj.to_screen(world(p));
    let eye = proj.cam.eye();
    let back = proj.cam.basis().2;
    let ortho = !(proj.cam.fov > 0.0);
    let visible = |n: [f32; 3], c: [f32; 3]| {
        let cw = world(c);
        let (dx, dy, dz) = if ortho { (-back.x, -back.y, -back.z) } else { (cw.x - eye.x, cw.y - eye.y, cw.z - eye.z) };
        f64::from(n[0]) * dx + f64::from(n[1]) * dy + f64::from(n[2]) * dz < 0.0
    };
    let view = View3 { project: &project, visible: &visible, size };
    let tk = solidcraft_theme::Tokens::view();
    let cut = d.view == View::CutAway;
    let field = cutaway::Field::new(&frame, &d.inputs, size);
    let (lo, hi) = if cut { cutaway::range(&frame, &d.inputs, size) } else { scale(&frame, &d.inputs) };
    let paint = Paint { inside: false, airflow: d.show_airflow, alpha: if cut { 240 } else { 165 }, time, lo, hi, labels: false };
    let hot = if cut {
        cutaway::paint(painter, &view, &field, &paint)
    } else {
        paint_enclosure(painter, &view, &frame, &d.inputs, &paint)
            .map(|at| (at, format!("Hot spot {:.0} °C > {:.0} °C", frame.hottest(&d.inputs), frame.limit)))
    };
    if let Some((at, text)) = hot {
        hot_marker(painter, at, &text, time, tk.font_small);
    }
    // Legends and caption in the view's top-right corner.
    if cut {
        let x = proj.rect.right() - 86.0;
        let y0 = proj.rect.top() + 70.0;
        let bg = egui::Rect::from_min_max(Pos2::new(x - 34.0, y0 - 6.0), Pos2::new(x + 74.0, y0 + 300.0));
        painter.rect_filled(bg, 4.0, Color32::from_black_alpha(140));
        cutaway::legends(painter, Pos2::new(x, y0), &field, lo, hi, Color32::WHITE, Color32::from_rgb(255, 80, 80));
    } else {
        let x = proj.rect.right() - 70.0;
        let (y0, y1) = (proj.rect.top() + 70.0, proj.rect.top() + 250.0);
        let bg = egui::Rect::from_min_max(Pos2::new(x - 12.0, y0 - 26.0), Pos2::new(x + 52.0, y1 + 10.0));
        painter.rect_filled(bg, 4.0, Color32::from_black_alpha(120));
        legend(painter, x, y0, y1, lo, hi, frame.limit, Color32::WHITE, Color32::from_rgb(255, 80, 80));
    }
    let mut lines = vec![caption(d, &frame, r)];
    if let Some(fc) = &r.fan_case {
        lines.push(format!("{}: top {:.1} °C (−{:.1} K)", fan_text(fc), fc.t_top_c, fc.top_reduction_k));
    }
    if cut {
        lines.push(cutaway::NOT_CFD.into());
    }
    let text = lines.join("\n");
    let galley = painter.layout(text, egui::FontId::proportional(tk.font_small), Color32::WHITE, 360.0);
    let r3 =
        egui::Rect::from_min_size(Pos2::new(proj.rect.right() - galley.size().x - 90.0, proj.rect.top() + 44.0), galley.size() + Vec2::splat(8.0));
    painter.rect_filled(r3, 4.0, Color32::from_black_alpha(140));
    painter.galley(r3.min + Vec2::splat(4.0), galley, Color32::WHITE);
    ctx.request_repaint_after(std::time::Duration::from_millis(33));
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
    let lowest = r.hours.iter().map(|h| h.t_top_fan_c.unwrap_or(h.t_mean_c).min(h.t_mean_c)).fold(f64::INFINITY, f64::min);
    let tmin = lowest.min(r.t_limit_c) - 2.0;
    let tmax = r.hours.iter().map(|h| h.t_top_c).fold(f64::NEG_INFINITY, f64::max).max(r.t_limit_c) + 2.0;
    let inner = rect.shrink2(Vec2::new(30.0, 10.0));
    let x = |hour: f64| inner.left() + inner.width() * ((hour - h0) / (h1 - h0).max(0.1)) as f32;
    let y = |t: f64| inner.bottom() - inner.height() * ((t - tmin) / (tmax - tmin).max(0.1)) as f32;
    if let Some(pos) = response.interact_pointer_pos() {
        d.hour = (h0 + f64::from((pos.x - inner.left()) / inner.width().max(1.0)) * (h1 - h0)).clamp(h0, h1);
        d.playing = false;
    }
    painter
        .line_segment([Pos2::new(inner.left(), y(r.t_limit_c)), Pos2::new(inner.right(), y(r.t_limit_c))], Stroke::new(1.5, visuals.error_fg_color));
    let top: Vec<Pos2> = r.hours.iter().map(|h| Pos2::new(x(h.hour), y(h.t_top_c))).collect();
    let mean: Vec<Pos2> = r.hours.iter().map(|h| Pos2::new(x(h.hour), y(h.t_mean_c))).collect();
    painter.add(Shape::line(mean, Stroke::new(1.5, Color32::from_rgb(240, 170, 40))));
    painter.add(Shape::line(top, Stroke::new(2.0, Color32::from_rgb(220, 50, 40))));
    let fan: Vec<Pos2> = r.hours.iter().filter_map(|h| h.t_top_fan_c.map(|t| Pos2::new(x(h.hour), y(t)))).collect();
    let small = egui::FontId::proportional(10.0);
    let text = visuals.text_color();
    let mut key = "top — mean — limit".to_string();
    if fan.len() > 1 {
        painter.add(Shape::line(fan, Stroke::new(2.0, Color32::from_rgb(60, 150, 255))));
        key = "top — mean — top with fan — limit".into();
    }
    painter.line_segment([Pos2::new(x(d.hour), inner.top()), Pos2::new(x(d.hour), inner.bottom())], Stroke::new(1.0, visuals.strong_text_color()));
    for hour in [6.0, 9.0, 12.0, 15.0, 18.0] {
        painter.text(Pos2::new(x(hour), rect.bottom() - 1.0), egui::Align2::CENTER_BOTTOM, format!("{hour:.0}h"), small.clone(), text);
    }
    painter.text(Pos2::new(rect.left() + 2.0, y(tmax - 2.0)), egui::Align2::LEFT_CENTER, format!("{:.0}", tmax - 2.0), small.clone(), text);
    painter.text(
        Pos2::new(rect.left() + 2.0, y(r.t_limit_c)),
        egui::Align2::LEFT_CENTER,
        format!("{:.0}", r.t_limit_c),
        small.clone(),
        visuals.error_fg_color,
    );
    painter.text(rect.right_top() + Vec2::new(-4.0, 2.0), egui::Align2::RIGHT_TOP, key, small, text);
}

// ------------------------------------------------------------------------------------------
// Inputs
// ------------------------------------------------------------------------------------------

fn num(ui: &mut egui::Ui, label: &str, v: &mut f64, range: std::ops::RangeInclusive<f64>, speed: f64, suffix: &str, tip: &str) {
    ui.label(label).on_hover_text(tip);
    ui.add(egui::DragValue::new(v).range(range).speed(speed).suffix(suffix)).on_hover_text(tip);
    ui.end_row();
}

/// The bounding box of the design's bodies, world millimetres: (min, max).
fn model_bounds(app: &mut SolveApp) -> Result<([f64; 3], [f64; 3]), String> {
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
    if size.iter().all(|s| s.is_finite() && *s > 1.0) { Ok((lo, hi)) } else { Err("No solid bodies to measure in this design.".into()) }
}

fn model_size(app: &mut SolveApp) -> Result<[f64; 3], String> {
    model_bounds(app).map(|(lo, hi)| [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]])
}

/// Keeps the overlay's box on the design's bodies; re-measured when the design changes.
fn refresh_model_box(app: &mut SolveApp, d: &mut ThermalPanel) {
    let revision = app.session.revision;
    if d.model_box.is_some_and(|b| b.0 == revision) {
        return;
    }
    d.model_box = Some(match model_bounds(app) {
        Ok((lo, hi)) => (revision, lo, hi, true),
        Err(_) => (revision, [0.0; 3], [0.0; 3], false),
    });
}

/// "2 fans × 276 m³/h = 551 m³/h", or "551 m³/h" for one fan.
fn fan_text(fc: &thermal::FanCase) -> String {
    if fc.fans > 1 {
        format!("{} fans × {:.0} m³/h = {:.0} m³/h", fc.fans, fc.airflow_per_fan_m3_h, fc.airflow_m3_h)
    } else {
        format!("{:.0} m³/h", fc.airflow_m3_h)
    }
}

fn ventilation_inputs(ui: &mut egui::Ui, d: &mut ThermalPanel) {
    let v = &mut d.inputs.ventilation;
    ui.checkbox(&mut v.fan_on, "Filter fan on").on_hover_text(
        "Forced ventilation: the fans blow outside air in low and it leaves high through the exhaust filters. The picture and the results show the fan case.",
    );
    egui::Grid::new("thermal-fan").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
        num(
            ui,
            "Airflow (total)",
            &mut v.airflow_m3_h,
            0.0..=100_000.0,
            5.0,
            " m³/h",
            "Total airflow of all the fans, with the filters fitted (maker's data). 0 sizes it: the airflow that puts the top at the limit. With two fans each takes half.",
        );
        num(
            ui,
            "Fan cut-out",
            &mut v.fan_opening_mm,
            20.0..=2000.0,
            1.0,
            " mm",
            "Side of each fan's square cut-out (maker's data), for the air velocity through it.",
        );
        ui.label("Arrangement").on_hover_text(
            "Where the fans and the exhaust filters sit. Fans low blowing in, filters high, so the air sweeps up past the equipment and out of the hot zone.",
        );
        egui::ComboBox::from_id_salt("thermal-outlet").selected_text(v.outlet.label()).width(220.0).show_ui(ui, |ui| {
            for o in Outlet::ALL {
                ui.selectable_value(&mut v.outlet, o, o.label());
            }
        });
        ui.end_row();
    });
    ui.label(
        RichText::new(
            "Airflow 0 sizes the fan with the stratification (top at the limit), a little above the basic V = f·Q/ΔT in the results. \
             Use the maker's derated airflow with the filters fitted.",
        )
        .small()
        .weak(),
    );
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
        if ui.button("Use model size").on_hover_text("Fill H, W, D from the bounding box of the design's bodies (Z up, X across, Y deep).").clicked()
        {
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
        num(
            ui,
            "Ambient max",
            &mut e.t_max,
            -40.0..=70.0,
            0.5,
            " °C",
            "Design maximum ambient (shade air temperature). Take it from the project specification.",
        );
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
        num(
            ui,
            "Condensation margin",
            &mut e.condensation_margin_k,
            0.0..=20.0,
            0.5,
            " K",
            "Anti-condensation: inside held this far above the night minimum.",
        );
        num(
            ui,
            "Idle losses",
            &mut e.idle_loss_w,
            0.0..=10_000.0,
            1.0,
            " W",
            "Losses still on at night with the plant stopped (PSU, PLC, comms): they help the heater.",
        );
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
        ui.label("Sunshield")
            .on_hover_text("Share of the sun reaching the shell: 1 none; a ventilated double-skin sunshield about 0.2 (check the maker's data).");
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
        num(
            ui,
            "Clear-sky scale",
            &mut s.clear_sky_scale,
            0.0..=1.5,
            0.01,
            "",
            "Multiplier on the clear-sky irradiance (1: about 1000 W/m² with the sun overhead).",
        );
        num(ui, "Ground albedo", &mut s.ground_albedo, 0.0..=1.0, 0.01, "", "Ground reflectance: grass 0.2, concrete 0.3, light gravel 0.35.");
        num(
            ui,
            "Outside film h_o",
            &mut s.h_outside,
            5.0..=60.0,
            0.5,
            " W/m²K",
            "Outside convection + radiation coefficient; 17 still air, higher with wind.",
        );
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
        if let Some(fc) = &r.fan_case {
            row("Fan case airflow", format!("{} ({})", fan_text(fc), if fc.sized { "sized" } else { "entered" }));
            row("With fan: top / mid / bottom", format!("{:.1} / {:.1} / {:.1} °C", fc.t_top_c, fc.t_mean_c, fc.t_bottom_c));
            row("With fan: outlet air", format!("{:.1} °C", fc.t_outlet_c));
            row("Top reduced by the fan", format!("{:.1} K", fc.top_reduction_k));
            row("Air changes", format!("{:.0} per hour", fc.air_changes_per_hour));
            row("Air velocity: fan cut-out / mean", format!("{:.2} / {:.2} m/s", fc.inlet_velocity_m_s, fc.bulk_velocity_m_s));
            row("Fan case", if fc.passes { "PASS".into() } else { "FAIL: top still over the limit".into() });
        }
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
            && ui
                .button("Copy calculation sheet")
                .on_hover_text("Plain-text sheet with inputs, faces, results and notes, for a design report.")
                .clicked()
        {
            ui.ctx().copy_text(thermal::report(&d.inputs, r));
            d.message = Some("Calculation sheet copied to the clipboard.".into());
        }
        if ui
            .button("Copy inputs (JSON)")
            .on_hover_text("Save these inputs as a record; also the parameters of the thermal.enclosure command.")
            .clicked()
        {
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
    if d.show_on_model {
        refresh_model_box(app, d);
    }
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
                if let Some(fc) = &r.fan_case {
                    let (text, colour) = if fc.passes {
                        (
                            format!("WITH FAN  {}, top {:.1} °C (−{:.1} K)", fan_text(fc), fc.t_top_c, fc.top_reduction_k),
                            Color32::from_rgb(40, 160, 70),
                        )
                    } else {
                        (format!("WITH FAN  {}, top still {:.1} °C", fan_text(fc), fc.t_top_c), visuals.error_fg_color)
                    };
                    ui.label(RichText::new(text).strong().color(colour));
                }
                ui.horizontal_wrapped(|ui| {
                    let fan = &mut d.inputs.ventilation.fan_on;
                    if ui.selectable_label(!*fan, "Fan off").on_hover_text("Natural cooling only.").clicked() {
                        *fan = false;
                    }
                    if ui.selectable_label(*fan, "Fan on").on_hover_text("Filter fan: watch the air stream and the hot zone cool down.").clicked() {
                        *fan = true;
                    }
                    ui.separator();
                    ui.toggle_value(&mut d.show_on_model, "Show on model")
                        .on_hover_text("Draw the heat and the airflow on the enclosure in the 3D view (display only, the design is not changed).");
                    ui.toggle_value(&mut d.show_airflow, "Airflow").on_hover_text("Show the moving air: natural convection, or the fan stream.");
                });
                ui.horizontal_wrapped(|ui| {
                    ui.selectable_value(&mut d.view, View::CutAway, "Cut-away").on_hover_text(
                        "Opened on your side: temperature contours on the inside walls, the mounting plate and the heat sources, and the air coloured by velocity. An estimate, not CFD.",
                    );
                    ui.selectable_value(&mut d.view, View::Surface, "Surface").on_hover_text("Outside surface temperature of each face.");
                    ui.selectable_value(&mut d.view, View::InsideAir, "Inside air")
                        .on_hover_text("The air inside by height, door removed, with convection.");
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
        egui::CollapsingHeader::new("Ventilation (filter fan)")
            .id_salt("thermal-sec-fan")
            .default_open(true)
            .show(ui, |ui| ventilation_inputs(ui, d));
        if let Ok(r) = &result {
            egui::CollapsingHeader::new("Results").id_salt("thermal-sec-results").default_open(true).show(ui, |ui| results_view(ui, &d.inputs, r));
        }
        egui::CollapsingHeader::new("Report")
            .id_salt("thermal-sec-report")
            .default_open(true)
            .show(ui, |ui| report_tools(ui, d, result.as_ref().ok()));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ramp_runs_cold_to_hot_and_survives_nan() {
        assert_eq!(ramp(0.0), Color32::from_rgb(0, 40, 255));
        assert_eq!(ramp(1.0), Color32::from_rgb(235, 20, 20));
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
        let f = Frame::at(&inputs, &r, 12.0, 0.0);
        assert!(f.air(1.0) > f.air(0.5) && f.air(0.5) > f.air(0.0));
        assert!((f.air(0.5) - r.t_mean_c).abs() < 0.05);
    }

    #[test]
    fn the_fan_cools_the_top_of_the_picture() {
        let mut inputs = Inputs::default();
        inputs.ventilation.fan_on = true;
        let r = thermal::calculate(&inputs).unwrap();
        let off = Frame::at(&inputs, &r, 12.0, 0.0);
        let on = Frame::at(&inputs, &r, 12.0, 1.0);
        assert!(on.air(1.0) < off.air(1.0) - 1.0);
        assert!(on.air(1.0) <= r.t_limit_c + 0.1, "sized fan puts the top at the limit");
        assert_eq!(air_paths(&on, [0.8, 0.6, 2.0]).len(), 2, "both sides by default");
        // The cut-away field: the sources are hotter than the air, the fan cools them, the air
        // is fastest at the fans.
        let size = [0.8, 0.6, 2.0];
        let (f_off, f_on) = (cutaway::Field::new(&off, &inputs, size), cutaway::Field::new(&on, &inputs, size));
        assert_eq!(f_off.sources.len(), inputs.loads.iter().filter(|l| l.power() > 0.5).count());
        assert!(f_off.peak().0 > off.air(1.0) && f_on.peak().0 < f_off.peak().0);
        let inlet = f_on.paths[0].inlet;
        assert!(f_on.speed(inlet) > 3.0 * f_on.speed([0.0, 0.0, 0.0]));
        assert!(f_on.temp(inlet) < f_on.temp([0.0, 0.0, 0.9]));
        let (lo, hi) = cutaway::range(&on, &inputs, size);
        assert!(lo < inputs.environment.t_max && hi >= f_off.peak().0 - 1e-9);
        let half = Frame::at(&inputs, &r, 12.0, 0.5);
        assert!(half.air(1.0) < off.air(1.0) && half.air(1.0) > on.air(1.0));
    }
}
