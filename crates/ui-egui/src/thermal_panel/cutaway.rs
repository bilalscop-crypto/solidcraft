//! The cut-away view: the enclosure opened on the viewer's side, with smooth temperature contours
//! on the inside walls, the floor and the mounting plate, the heat sources as blocks with their
//! own hot spots, and the air coloured by velocity. Two numbered legends: temperature and air
//! velocity.
//!
//! It is an estimate drawn from the same heat balance as the results (IEC TR 60890
//! stratification, the fan mixing model), with a local field added around each heat source and
//! fan: it is not a CFD solution, and the picture says so. The heat sources are the load lines,
//! placed on the mounting plate in list order (top to bottom, two across), sized by their loss:
//! their positions are indicative.

use egui::{Color32, Pos2, Shape, Stroke, Vec2};
use solidcraft_thermal::Inputs;

use super::{AirPath, Face, Frame, Paint, View3, air_paths, face_geometry, hash, ramp, with_alpha};

/// The words on every cut-away picture.
pub(super) const NOT_CFD: &str = "Estimate from the IEC TR 60890 heat balance, not CFD. Heat source positions are indicative.";

/// A load line drawn as a block on the mounting plate.
pub(super) struct Source {
    pub name: String,
    pub power: f64,
    /// Centre of its front face, local metres.
    pub centre: [f32; 3],
    /// Half width (x) and half height (z), metres.
    pub half: [f32; 2],
    /// Its surface rise over the air around it at the centre, K.
    pub rise: f64,
}

/// The estimated temperature and velocity field in the enclosure.
pub(super) struct Field<'a> {
    pub f: &'a Frame,
    pub size: [f32; 3],
    pub sources: Vec<Source>,
    pub paths: Vec<AirPath>,
    /// Plate plane, local y.
    pub plate_y: f32,
    /// Mean upward velocity with the fan, m/s.
    pub v_bulk: f64,
    /// Velocity through each fan's cut-out, m/s.
    pub v_inlet: f64,
    /// Natural convection velocity scale, m/s.
    pub v_natural: f64,
    /// Fan opening side, metres.
    pub opening: f32,
}

fn dist2(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)
}

impl<'a> Field<'a> {
    pub fn new(f: &'a Frame, inputs: &Inputs, size: [f32; 3]) -> Self {
        let [w, d, h] = size;
        let paths = air_paths(f, size);
        let fans = paths.len().max(1) as f64;
        let opening = ((inputs.ventilation.fan_opening_mm / 1000.0) as f32).clamp(0.02, w.min(d).min(h).max(0.03));
        let q = f.airflow / 3600.0;
        let v_bulk = q / f64::from((w * d).max(1e-4));
        let v_inlet = q / fans / f64::from(opening * opening);
        // Buoyant velocity scale, 0.1·√(g·H·ΔT/T), with ΔT the natural top rise.
        let dt = f.natural[2].max(0.0);
        let v_natural = 0.1 * (9.81 * f64::from(h) * dt / (273.15 + f.t_ambient)).sqrt();
        let plate_y = d / 2.0 - 0.1 * d;
        // Heat sources: the load lines with a loss, in list order, top to bottom, two across.
        let loads: Vec<(String, f64)> = inputs.loads.iter().filter(|l| l.power() > 0.5).take(12).map(|l| (l.name.clone(), l.power())).collect();
        let max_p = loads.iter().map(|l| l.1).fold(1.0, f64::max);
        let rows = loads.len().div_ceil(2).max(1);
        let (plate_w, plate_h) = (0.78 * w, 0.78 * h);
        let cell_h = plate_h / rows as f32;
        let cols = if loads.len() == 1 { 1 } else { 2 };
        let cell_w = plate_w / cols as f32;
        // Heat transfer from a device face: natural ~8, more in the fan's air stream.
        let h_c = 8.0 + 12.0 * (v_bulk * f.blend).min(3.0);
        let sources = loads
            .into_iter()
            .enumerate()
            .map(|(i, (name, power))| {
                let (row, col) = (i / cols, i % cols);
                let k = ((power / max_p).sqrt() as f32).clamp(0.35, 0.85);
                let half = [cell_w * k / 2.0, cell_h * k / 2.0];
                let x = -plate_w / 2.0 + cell_w * (col as f32 + 0.5);
                let z = plate_h / 2.0 - cell_h * (row as f32 + 0.5);
                let depth = (0.25 * d).min(0.5 * half[0].max(half[1]));
                let depth = depth.max(0.02);
                // Front plus sides carry the heat; a heatsink is not modelled, so cap the rise.
                let area = f64::from(4.0 * half[0] * half[1] + 2.0 * depth * 2.0 * (half[0] + half[1]));
                let rise = (power / (h_c * area.max(1e-4))).min(45.0);
                Source { name, power, centre: [x, plate_y - depth, z], half, rise }
            })
            .collect();
        Self { f, size, sources, paths, plate_y, v_bulk, v_inlet, v_natural, opening }
    }

    fn z_frac(&self, p: [f32; 3]) -> f64 {
        f64::from((p[2] + self.size[2] / 2.0) / self.size[2].max(1e-6))
    }

    /// Air temperature at a point, °C.
    pub fn temp(&self, p: [f32; 3]) -> f64 {
        let f = self.f;
        let mut t = f.air(self.z_frac(p));
        // Warm air around each source, rising above it.
        for s in &self.sources {
            let sig = s.half[0].max(s.half[1]) * 1.6 + 0.05;
            let mut q = s.centre;
            q[2] += sig * 0.5;
            let g = (-dist2(p, q) / (sig * sig)).exp();
            t += s.rise * 0.3 * f64::from(g);
        }
        // Fresh air jets from the fans: the air near an inlet is close to the ambient.
        if f.blend > 0.0 && f.airflow > 0.0 {
            let reach = (self.opening * 1.6 + 0.04).min(0.45 * self.size[0].min(self.size[2]));
            for path in &self.paths {
                let g = f64::from((-dist2(p, path.inlet) / (reach * reach)).exp());
                t -= (t - f.t_ambient) * 0.85 * g * f.blend;
            }
        }
        t
    }

    /// Air speed at a point, m/s.
    pub fn speed(&self, p: [f32; 3]) -> f64 {
        let f = self.f;
        let mut v = self.v_natural * (1.0 - f.blend);
        if f.blend > 0.0 && f.airflow > 0.0 {
            let reach = self.opening * 2.0 + 0.05;
            let mut jet: f64 = 0.0;
            for path in &self.paths {
                let gi = f64::from((-dist2(p, path.inlet) / (reach * reach)).exp());
                let go = f64::from((-dist2(p, path.outlet) / (reach * reach)).exp());
                jet = jet.max(gi).max(0.8 * go);
            }
            v += f.blend * (self.v_bulk + (self.v_inlet - self.v_bulk).max(0.0) * jet);
        }
        v
    }

    /// Surface temperature of a source at (u, v) across its front, both −1..1.
    pub fn source_temp(&self, s: &Source, u: f32, v: f32) -> f64 {
        let r2 = f64::from((u * u + v * v).min(2.0) / 2.0);
        self.temp(s.centre) + s.rise * (1.0 - 0.6 * r2)
    }

    /// The hottest point the picture shows, °C, and the source it is on.
    pub fn peak(&self) -> (f64, Option<&Source>) {
        let mut best = (self.f.air(1.0), None);
        for s in &self.sources {
            let t = self.source_temp(s, 0.0, 0.0);
            if t > best.0 {
                best = (t, Some(s));
            }
        }
        best
    }

    /// Velocity legend top, m/s: a round number above the fastest air the picture can show.
    pub fn v_max(&self) -> f64 {
        let fan = if self.f.airflow > 0.0 { self.v_inlet } else { 0.0 };
        nice_ceil(fan.max(self.v_natural).max(0.2))
    }
}

/// A round number at or above `x` (1, 2, 2.5, 5 × 10ⁿ).
pub(super) fn nice_ceil(x: f64) -> f64 {
    if !(x.is_finite() && x > 0.0) {
        return 1.0;
    }
    let e = 10f64.powf(x.log10().floor());
    for m in [1.0, 2.0, 2.5, 5.0, 10.0] {
        if m * e >= x - 1e-12 {
            return m * e;
        }
    }
    10.0 * e
}

/// A smooth contour patch: a grid of `nu` × `nv` cells over `at(u, v)`, coloured per vertex.
fn patch(painter: &egui::Painter, v: &View3<'_>, nu: usize, nv: usize, at: &dyn Fn(f32, f32) -> [f32; 3], colour: &dyn Fn([f32; 3]) -> Color32) {
    let mut mesh = egui::Mesh::default();
    let mut index = vec![None; (nu + 1) * (nv + 1)];
    for j in 0..=nv {
        for i in 0..=nu {
            let p = at(i as f32 / nu as f32, j as f32 / nv as f32);
            if let Some(pos) = (v.project)(p) {
                index[j * (nu + 1) + i] = Some(mesh.vertices.len() as u32);
                mesh.colored_vertex(pos, colour(p));
            }
        }
    }
    for j in 0..nv {
        for i in 0..nu {
            let k = |a: usize, b: usize| index[b * (nu + 1) + a];
            if let (Some(a), Some(b), Some(c), Some(d)) = (k(i, j), k(i + 1, j), k(i + 1, j + 1), k(i, j + 1)) {
                mesh.add_triangle(a, b, c);
                mesh.add_triangle(a, c, d);
            }
        }
    }
    if !mesh.indices.is_empty() {
        painter.add(Shape::mesh(mesh));
    }
}

fn outline(painter: &egui::Painter, v: &View3<'_>, pts: &[[f32; 3]], stroke: Stroke) {
    let p: Vec<Pos2> = pts.iter().filter_map(|q| (v.project)(*q)).collect();
    if p.len() == pts.len() {
        painter.add(Shape::closed_line(p, stroke));
    }
}

/// Draw the cut-away. Returns the screen point and text of the hottest spot over the limit.
pub(super) fn paint(painter: &egui::Painter, v: &View3<'_>, field: &Field<'_>, p: &Paint) -> Option<(Pos2, String)> {
    let [w, d, h] = v.size;
    let f = field.f;
    let tcol = |t: f64| with_alpha(ramp((t - p.lo) / (p.hi - p.lo).max(1e-6)), p.alpha);
    let vmax = field.v_max();
    let inset = 0.004 * w.min(d).min(h);

    // The far walls and the floor from the inside (the faces turned away from the viewer); the
    // near walls and the roof are cut away.
    let mut near = Vec::new();
    for face in Face::ALL {
        let (n, at) = face_geometry(face, w, d, h);
        if (v.visible)(n, at(0.5, 0.5)) {
            near.push(face);
            continue;
        }
        let inner = |u: f32, vv: f32| {
            let q = at(u, vv);
            [q[0] - n[0] * inset, q[1] - n[1] * inset, q[2] - n[2] * inset]
        };
        let (nu, nv) = match face {
            Face::Top | Face::Bottom => (16, 12),
            _ => (14, 26),
        };
        patch(painter, v, nu, nv, &inner, &|q| tcol(field.temp(q)));
        outline(painter, v, &[at(0.0, 0.0), at(1.0, 0.0), at(1.0, 1.0), at(0.0, 1.0)], Stroke::new(1.0, Color32::from_black_alpha(140)));
    }

    // The mounting plate.
    let (pw, ph) = (0.86 * w, 0.86 * h);
    let plate = |u: f32, vv: f32| [-pw / 2.0 + u * pw, field.plate_y, -ph / 2.0 + vv * ph];
    patch(painter, v, 14, 26, &plate, &|q| tcol(field.temp(q)));
    outline(painter, v, &[plate(0.0, 0.0), plate(1.0, 0.0), plate(1.0, 1.0), plate(0.0, 1.0)], Stroke::new(1.0, Color32::from_black_alpha(150)));

    // The heat sources: blocks on the plate, each with its own hot spot.
    let mut hot: Option<(f64, Pos2, String)> = None;
    for s in &field.sources {
        let [hx, hz] = s.half;
        let c = s.centre;
        let y0 = c[1];
        let y1 = field.plate_y;
        // Sides first (top, bottom, left, right where visible), then the front.
        let sides: [([f32; 3], Box<dyn Fn(f32, f32) -> [f32; 3]>); 4] = [
            ([0.0, 0.0, 1.0], Box::new(move |u, t| [c[0] - hx + u * 2.0 * hx, y0 + t * (y1 - y0), c[2] + hz])),
            ([0.0, 0.0, -1.0], Box::new(move |u, t| [c[0] - hx + u * 2.0 * hx, y0 + t * (y1 - y0), c[2] - hz])),
            ([-1.0, 0.0, 0.0], Box::new(move |u, t| [c[0] - hx, y0 + t * (y1 - y0), c[2] - hz + u * 2.0 * hz])),
            ([1.0, 0.0, 0.0], Box::new(move |u, t| [c[0] + hx, y0 + t * (y1 - y0), c[2] - hz + u * 2.0 * hz])),
        ];
        for (n, at) in &sides {
            if (v.visible)(*n, at(0.5, 0.5)) {
                patch(painter, v, 4, 2, at.as_ref(), &|q| {
                    let (u, w2) = ((q[0] - c[0]) / hx.max(1e-6), (q[2] - c[2]) / hz.max(1e-6));
                    tcol(field.source_temp(s, u.clamp(-1.0, 1.0), w2.clamp(-1.0, 1.0)) - 0.3 * s.rise)
                });
            }
        }
        let front = move |u: f32, t: f32| [c[0] - hx + u * 2.0 * hx, y0, c[2] - hz + t * 2.0 * hz];
        if (v.visible)([0.0, -1.0, 0.0], c) {
            patch(painter, v, 10, 10, &front, &|q| tcol(field.source_temp(s, (q[0] - c[0]) / hx.max(1e-6), (q[2] - c[2]) / hz.max(1e-6))));
        }
        outline(painter, v, &[front(0.0, 0.0), front(1.0, 0.0), front(1.0, 1.0), front(0.0, 1.0)], Stroke::new(1.0, Color32::from_black_alpha(170)));
        let t = field.source_temp(s, 0.0, 0.0);
        if p.labels
            && let Some(at) = (v.project)(c)
        {
            painter.text(
                at,
                egui::Align2::CENTER_CENTER,
                format!("{}\n{:.0} W  {:.0} °C", s.name, s.power, t),
                egui::FontId::proportional(9.5),
                Color32::from_black_alpha(230),
            );
        }
        if t > f.limit
            && hot.as_ref().is_none_or(|(ht, _, _)| t > *ht)
            && let Some(at) = (v.project)(c)
        {
            hot = Some((t, at, format!("{}: about {:.0} °C, over the {:.0} °C limit", s.name, t, f.limit)));
        }
    }
    // The top of the air, when no source is hotter.
    if hot.is_none() && f.air(1.0) > f.limit {
        let top = [0.0, field.plate_y - 0.25 * d, h / 2.0 - 0.06 * h];
        if let Some(at) = (v.project)(top) {
            hot = Some((f.air(1.0), at, format!("Top air about {:.0} °C, over the {:.0} °C limit", f.air(1.0), f.limit)));
        }
    }

    // The fans (blue rings, blades turning) and the exhaust filters (louvred squares).
    let blend = f.blend as f32;
    if blend > 0.02 && f.airflow > 0.0 {
        let r = field.opening / 2.0;
        let spin = p.time * (4.0 + (field.v_inlet as f32 * 2.0).min(20.0));
        for path in &field.paths {
            for (c, face, fan) in [(path.inlet, path.in_face, true), (path.outlet, path.out_face, false)] {
                let (n, _) = face_geometry(face, w, d, h);
                let (e1, e2) = if n[2].abs() > 0.5 {
                    ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0])
                } else if n[0].abs() > 0.5 {
                    ([0.0, 1.0, 0.0], [0.0, 0.0, 1.0])
                } else {
                    ([1.0, 0.0, 0.0], [0.0, 0.0, 1.0])
                };
                let at = |a: f32, b: f32| [c[0] + a * e1[0] + b * e2[0], c[1] + a * e1[1] + b * e2[1], c[2] + a * e1[2] + b * e2[2]];
                let alpha = (255.0 * blend) as u8;
                if fan {
                    let pts: Vec<Pos2> = (0..24)
                        .filter_map(|k| {
                            let a = k as f32 / 24.0 * std::f32::consts::TAU;
                            (v.project)(at(r * a.cos(), r * a.sin()))
                        })
                        .collect();
                    if pts.len() == 24 {
                        painter.add(Shape::closed_line(pts, Stroke::new(2.0, with_alpha(Color32::from_rgb(40, 120, 255), alpha))));
                    }
                    for b in 0..3 {
                        let a = spin + b as f32 * std::f32::consts::TAU / 3.0;
                        if let (Some(p0), Some(p1)) = ((v.project)(c), (v.project)(at(0.85 * r * a.cos(), 0.85 * r * a.sin()))) {
                            painter.line_segment([p0, p1], Stroke::new(2.5, with_alpha(Color32::from_gray(235), alpha)));
                        }
                    }
                } else {
                    let corners = [at(-r, -r), at(r, -r), at(r, r), at(-r, r)];
                    outline(painter, v, &corners, Stroke::new(2.0, with_alpha(Color32::from_rgb(255, 80, 40), alpha)));
                    for k in 1..4 {
                        let b = -r + 2.0 * r * k as f32 / 4.0;
                        if let (Some(p0), Some(p1)) = ((v.project)(at(-r, b)), (v.project)(at(r, b))) {
                            painter.line_segment([p0, p1], Stroke::new(1.0, with_alpha(Color32::from_rgb(255, 80, 40), alpha)));
                        }
                    }
                }
            }
        }
    }

    // The air, coloured by speed on the velocity scale.
    if p.airflow {
        let vcol = |s: f64, a: f32| with_alpha(ramp(s / vmax), (a.clamp(0.0, 1.0) * 255.0) as u8);
        let natural = 1.0 - blend;
        if natural > 0.03 {
            for i in 0..70u32 {
                let x = (hash(i, 1) - 0.5) * 0.8 * w;
                let y = field.plate_y - (0.1 + 0.6 * hash(i, 4)) * d * 0.8;
                let s = (hash(i, 2) + p.time * (0.08 + 0.1 * hash(i, 3)) * (0.5 + field.v_natural as f32 * 3.0)).fract();
                let z = -h / 2.0 + s * h;
                let pt = [x + 0.03 * w * (p.time * 1.7 + i as f32).sin(), y, z];
                let tail = [pt[0], pt[1], pt[2] - 0.04 * h];
                if let (Some(a), Some(b)) = ((v.project)(tail), (v.project)(pt)) {
                    let colour = vcol(field.speed(pt), natural * (1.0 - (2.0 * s - 1.0).abs()).max(0.2));
                    painter.line_segment([a, b], Stroke::new(1.8, colour));
                }
            }
        }
        if blend > 0.03 && f.airflow > 0.0 && !field.paths.is_empty() {
            let speed = ((field.v_bulk as f32) * 0.8).clamp(0.12, 1.2);
            for i in 0..120u32 {
                let AirPath { inlet, outlet, .. } = field.paths[i as usize % field.paths.len()];
                let s = (hash(i, 7) + p.time * speed * (0.8 + 0.4 * hash(i, 8))).fract();
                // In at the fan, across past the equipment towards the middle, up and out.
                let ctrl = [(hash(i, 9) - 0.5) * 0.7 * w, field.plate_y - (0.2 + 0.5 * hash(i, 10)) * d, (hash(i, 11) - 0.6) * 0.5 * h];
                let q = |t: f32| {
                    let b = |a: f32, m: f32, c: f32| (1.0 - t) * (1.0 - t) * a + 2.0 * (1.0 - t) * t * m + t * t * c;
                    [b(inlet[0], ctrl[0], outlet[0]), b(inlet[1], ctrl[1], outlet[1]), b(inlet[2], ctrl[2], outlet[2])]
                };
                let (pt, tail) = (q(s), q((s - 0.035).max(0.0)));
                if let (Some(a), Some(b)) = ((v.project)(tail), (v.project)(pt)) {
                    let colour = vcol(field.speed(pt), blend * (1.0 - (2.0 * s - 1.0).abs()).max(0.35));
                    painter.line_segment([a, b], Stroke::new(2.2, colour));
                    painter.circle_filled(b, 1.8, colour);
                }
            }
        }
    }

    // The cut edges of the near walls and the roof.
    for face in near {
        let (_, at) = face_geometry(face, w, d, h);
        outline(painter, v, &[at(0.0, 0.0), at(1.0, 0.0), at(1.0, 1.0), at(0.0, 1.0)], Stroke::new(1.0, Color32::from_white_alpha(110)));
    }
    hot.map(|(_, at, text)| (at, text))
}

/// A stepped, numbered legend like a CFD post-processor's: `steps` bands with a value at each
/// boundary, the title above.
#[allow(clippy::too_many_arguments)]
pub(super) fn legend(
    painter: &egui::Painter,
    at: Pos2,
    height: f32,
    lo: f64,
    hi: f64,
    steps: usize,
    decimals: usize,
    title: &str,
    text: Color32,
    mark: Option<(f64, Color32)>,
) -> f32 {
    let font = egui::FontId::proportional(10.0);
    painter.text(at, egui::Align2::LEFT_TOP, title, egui::FontId::proportional(11.0), text);
    let top = at.y + 16.0;
    let band = height / steps as f32;
    for k in 0..steps {
        let f = (steps - 1 - k) as f64 / (steps - 1).max(1) as f64;
        let r = egui::Rect::from_min_size(Pos2::new(at.x, top + band * k as f32), Vec2::new(14.0, band));
        painter.rect_filled(r, 0.0, ramp(f));
    }
    for k in 0..=steps {
        let value = hi - (hi - lo) * k as f64 / steps as f64;
        let y = top + band * k as f32;
        painter.line_segment([Pos2::new(at.x + 14.0, y), Pos2::new(at.x + 17.0, y)], Stroke::new(1.0, text));
        painter.text(Pos2::new(at.x + 19.0, y), egui::Align2::LEFT_CENTER, format!("{value:.decimals$}"), font.clone(), text);
    }
    if let Some((value, colour)) = mark
        && value > lo
        && value < hi
    {
        let y = top + height * ((hi - value) / (hi - lo)) as f32;
        painter.line_segment([Pos2::new(at.x - 3.0, y), Pos2::new(at.x + 17.0, y)], Stroke::new(2.0, colour));
        painter.text(Pos2::new(at.x - 5.0, y), egui::Align2::RIGHT_CENTER, "limit", font, colour);
    }
    top + height + 6.0
}

/// The two legends, stacked at `at`; returns the bottom.
pub(super) fn legends(painter: &egui::Painter, at: Pos2, field: &Field<'_>, lo: f64, hi: f64, text: Color32, warn: Color32) -> f32 {
    let y = legend(painter, at, 150.0, lo, hi, 12, 1, "Temperature °C", text, Some((field.f.limit, warn)));
    legend(painter, Pos2::new(at.x, y + 6.0), 90.0, 0.0, field.v_max(), 8, 2, "Air velocity m/s", text, None)
}

/// The colour range for the cut-away: the ambient to the hottest point with the fan off, so the
/// fan visibly cools the picture.
pub(super) fn range(f: &Frame, inputs: &Inputs, size: [f32; 3]) -> (f64, f64) {
    let off = Frame { blend: 0.0, ..f.clone() };
    let field = Field::new(&off, inputs, size);
    let lo = (f.t_ambient - 1.0).floor();
    let hi = field.peak().0.max(f.limit + 2.0).max(lo + 6.0).ceil();
    (lo, hi)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nice_numbers() {
        assert_eq!(nice_ceil(0.17), 0.2);
        assert_eq!(nice_ceil(2.3), 2.5);
        assert_eq!(nice_ceil(4.1), 5.0);
        assert_eq!(nice_ceil(7.0), 10.0);
        assert_eq!(nice_ceil(f64::NAN), 1.0);
    }
}
