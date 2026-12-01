//! Enclosure temperature-rise estimate for switchboards, control panels and MCC sections,
//! indoor or outdoor.
//!
//! Method (steady state, one air volume):
//!
//! * Effective cooling surface `A_e = Σ b_i · A_i`, with the surface factors `b` of the
//!   IEC TR 60890 / DIN VDE 0660-500 pattern: an exposed side, front or back 0.9, a covered
//!   one 0.5, an exposed roof 1.4, a covered roof 0.7, the floor 0. The seven installation
//!   types give the familiar formulas (free-standing `1.8·H·(W+D) + 1.4·W·D` and so on).
//! * Heat balance `P + Q_s = k · A_e · ΔT`, with `k` the heat transfer coefficient of the shell
//!   (5.5 W/m²K painted sheet steel, …).
//! * Outdoor solar gain by the sol-air method: each face absorbs `α · G_i`, and the share that
//!   reaches the inside is `k / h_o`, so `Q_s = Σ k · A_e,i · α · G_i / h_o`. `G_i` comes from a
//!   clear-sky model (Meinel) and the sun's position over the design day at the site's latitude,
//!   with the front face's compass bearing, so a west-facing door shows up in the afternoon.
//! * Vertical distribution: the mean rise is taken at mid-height (`ΔT_0.5`), the top is
//!   `c · ΔT_0.5` and the bottom `(2 − c) · ΔT_0.5`, with `c` the temperature distribution factor
//!   the designer takes from IEC TR 60890 (default 1.3).
//! * Filter fan `V = f · Q / ΔT` m³/h, `f = 3.1 m³K/Wh` at sea level, corrected for altitude.
//!   Air-to-air heat exchanger `q = Q / ΔT` W/K. Cooling unit `Q = P + Q_s − k·A_e·(T_lim − T_a)`.
//!   Heater `max(k·A_e·(T_set − T_min), k·A_e·(T_dew − T_min)) − P_idle`, plus 15 %.
//!
//! This is a design estimate. Formal temperature-rise verification by calculation is limited to
//! the scope of AS/NZS IEC 61439.1 cl. 10.10.4 and needs the IEC TR 60890 factors and the
//! manufacturers' power-loss data. Nothing here panics: bad input is an `Err`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Sea-level filter-fan factor, m³·K/(W·h): the volume flow that carries 1 W away per kelvin.
pub const AIR_FACTOR_SEA_LEVEL: f64 = 3.1;
/// Heater sizing margin.
pub const HEATER_MARGIN: f64 = 1.15;
/// Solar constant used by the clear-sky model, W/m².
const SOLAR_CONSTANT: f64 = 1353.0;
/// Inside surface film coefficient, W/m²K (natural convection), used for face temperatures only.
const H_INSIDE: f64 = 8.0;
/// Largest dimension accepted, mm.
const MAX_DIMENSION_MM: f64 = 20_000.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Face {
    Front,
    Back,
    Left,
    Right,
    Top,
    Bottom,
}

impl Face {
    pub const ALL: [Face; 6] = [Face::Front, Face::Back, Face::Left, Face::Right, Face::Top, Face::Bottom];

    pub fn label(self) -> &'static str {
        match self {
            Face::Front => "Front",
            Face::Back => "Back",
            Face::Left => "Left side",
            Face::Right => "Right side",
            Face::Top => "Roof",
            Face::Bottom => "Floor",
        }
    }

    /// Outward normal in east-north-up axes, for a front face whose outward normal points at
    /// compass bearing `bearing_deg` (0 north, 90 east). Left and right are as seen standing in
    /// front of the door, facing it.
    pub fn normal(self, bearing_deg: f64) -> [f64; 3] {
        let b = bearing_deg.to_radians();
        let front = [b.sin(), b.cos(), 0.0];
        let right = [-b.cos(), b.sin(), 0.0];
        match self {
            Face::Front => front,
            Face::Back => [-front[0], -front[1], 0.0],
            Face::Right => right,
            Face::Left => [-right[0], -right[1], 0.0],
            Face::Top => [0.0, 0.0, 1.0],
            Face::Bottom => [0.0, 0.0, -1.0],
        }
    }
}

/// The seven installation types of IEC TR 60890 / DIN VDE 0660-500.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Installation {
    /// Single enclosure, free-standing, all sides exposed.
    #[default]
    FreeStanding,
    /// Single enclosure against a wall (back covered).
    WallMounted,
    /// First or last of a suite, free-standing (one side covered).
    EndOfSuite,
    /// First or last of a suite against a wall (one side and back covered).
    EndOfSuiteWall,
    /// Middle of a suite, free-standing (both sides covered).
    MiddleOfSuite,
    /// Middle of a suite against a wall (both sides and back covered).
    MiddleOfSuiteWall,
    /// Middle of a suite against a wall with the roof covered.
    MiddleOfSuiteWallRoofCovered,
}

impl Installation {
    pub const ALL: [Installation; 7] = [
        Installation::FreeStanding,
        Installation::WallMounted,
        Installation::EndOfSuite,
        Installation::EndOfSuiteWall,
        Installation::MiddleOfSuite,
        Installation::MiddleOfSuiteWall,
        Installation::MiddleOfSuiteWallRoofCovered,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Installation::FreeStanding => "1 Single, free-standing",
            Installation::WallMounted => "2 Single, wall-mounted",
            Installation::EndOfSuite => "3 End of suite, free-standing",
            Installation::EndOfSuiteWall => "4 End of suite, wall-mounted",
            Installation::MiddleOfSuite => "5 Middle of suite, free-standing",
            Installation::MiddleOfSuiteWall => "6 Middle of suite, wall-mounted",
            Installation::MiddleOfSuiteWallRoofCovered => "7 Middle of suite, wall-mounted, roof covered",
        }
    }

    /// Which faces are covered (back, left, right, roof). An end-of-suite enclosure has its
    /// neighbour on the left.
    fn covered(self) -> [bool; 4] {
        match self {
            Installation::FreeStanding => [false, false, false, false],
            Installation::WallMounted => [true, false, false, false],
            Installation::EndOfSuite => [false, true, false, false],
            Installation::EndOfSuiteWall => [true, true, false, false],
            Installation::MiddleOfSuite => [false, true, true, false],
            Installation::MiddleOfSuiteWall => [true, true, true, false],
            Installation::MiddleOfSuiteWallRoofCovered => [true, true, true, true],
        }
    }

    /// The surface factor `b` of a face.
    pub fn factor(self, face: Face) -> f64 {
        let [back, left, right, roof] = self.covered();
        let wall = |covered: bool| if covered { 0.5 } else { 0.9 };
        match face {
            Face::Front => 0.9,
            Face::Back => wall(back),
            Face::Left => wall(left),
            Face::Right => wall(right),
            Face::Top => {
                if roof {
                    0.7
                } else {
                    1.4
                }
            }
            Face::Bottom => 0.0,
        }
    }

    /// Whether a face is against a wall, a neighbour or a cover (no sun on it).
    pub fn covered_face(self, face: Face) -> bool {
        let [back, left, right, roof] = self.covered();
        match face {
            Face::Front => false,
            Face::Back => back,
            Face::Left => left,
            Face::Right => right,
            Face::Top => roof,
            Face::Bottom => true,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Material {
    #[default]
    PaintedSteel,
    StainlessSteel,
    Aluminium,
    Polyester,
    DoubleWall,
    Custom,
}

impl Material {
    pub const ALL: [Material; 6] =
        [Material::PaintedSteel, Material::StainlessSteel, Material::Aluminium, Material::Polyester, Material::DoubleWall, Material::Custom];

    /// Heat transfer coefficient k, W/m²K (published industry values; check the enclosure maker's).
    pub fn k(self) -> Option<f64> {
        match self {
            Material::PaintedSteel => Some(5.5),
            Material::StainlessSteel => Some(3.7),
            Material::Aluminium => Some(12.0),
            Material::Polyester => Some(3.5),
            Material::DoubleWall => Some(4.5),
            Material::Custom => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Material::PaintedSteel => "Painted sheet steel (k 5.5)",
            Material::StainlessSteel => "Stainless steel (k 3.7)",
            Material::Aluminium => "Aluminium (k 12)",
            Material::Polyester => "Polyester / GRP (k 3.5)",
            Material::DoubleWall => "Double-wall / insulated (k 4.5)",
            Material::Custom => "Custom k",
        }
    }
}

/// One line of the heat-loss list.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Load {
    pub name: String,
    pub quantity: f64,
    /// Power loss of one item at rated current (manufacturer's data), W.
    pub loss_w: f64,
    /// Operating current over rated current (or duty), 0 to 1.
    pub utilisation: f64,
    /// Loss scales with current squared (breakers, contactors, busbar, cable); otherwise it
    /// scales linearly (VSDs, PSUs, PLCs at a duty).
    pub current_dependent: bool,
}

impl Default for Load {
    fn default() -> Self {
        Self { name: String::new(), quantity: 1.0, loss_w: 0.0, utilisation: 1.0, current_dependent: false }
    }
}

impl Load {
    pub fn power(&self) -> f64 {
        let u = self.utilisation.clamp(0.0, 1.0);
        let scale = if self.current_dependent { u * u } else { u };
        self.quantity.max(0.0) * self.loss_w.max(0.0) * scale
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Environment {
    /// Design maximum ambient, °C.
    pub t_max: f64,
    /// 24 h average ambient, °C (AS/NZS IEC 61439.1 normal service: ≤ 35 °C).
    pub t_avg24: f64,
    /// Design minimum ambient, °C.
    pub t_min: f64,
    /// Relative humidity at the night minimum, for the dew point, %.
    pub rh_percent: f64,
    pub altitude_m: f64,
    /// Maximum allowed internal air temperature (the most sensitive device's rating), °C.
    pub t_internal_limit: f64,
    /// Minimum internal temperature the heater holds (frost case), °C.
    pub heater_setpoint: f64,
    /// Anti-condensation case: how far the heater keeps the inside above the night minimum, K.
    pub condensation_margin_k: f64,
    /// Losses still present when the plant is idle (PSUs, PLC, comms), W.
    pub idle_loss_w: f64,
}

impl Default for Environment {
    fn default() -> Self {
        Self {
            t_max: 40.0,
            t_avg24: 35.0,
            t_min: 0.0,
            rh_percent: 90.0,
            altitude_m: 0.0,
            t_internal_limit: 50.0,
            heater_setpoint: 5.0,
            condensation_margin_k: 5.0,
            idle_loss_w: 0.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Solar {
    /// Outdoor: include solar gain.
    pub outdoor: bool,
    /// Site latitude, degrees (south negative). SEQ ≈ −27.5.
    pub latitude_deg: f64,
    /// Design day, 1 to 365 (355 ≈ 21 December, the southern summer solstice).
    pub day_of_year: u32,
    /// Compass bearing the front (door) faces, degrees: 0 north, 90 east, 270 west.
    pub front_bearing_deg: f64,
    /// Solar absorptance of the finish: white 0.25, RAL 7035 light grey 0.5, stainless 0.45,
    /// mid grey 0.7, dark green or black 0.9.
    pub absorptance: f64,
    /// Share of the sun a sunshield or canopy lets through, 0 to 1 (1: no shield).
    pub shield_transmission: f64,
    /// Multiplier on the clear-sky irradiance (1: Meinel clear sky, about 1000 W/m² overhead).
    pub clear_sky_scale: f64,
    /// Ground reflectance (grass 0.2, concrete 0.3).
    pub ground_albedo: f64,
    /// Outside surface film coefficient, W/m²K.
    pub h_outside: f64,
}

impl Default for Solar {
    fn default() -> Self {
        Self {
            outdoor: false,
            latitude_deg: -27.5,
            day_of_year: 355,
            front_bearing_deg: 0.0,
            absorptance: 0.5,
            shield_transmission: 1.0,
            clear_sky_scale: 1.0,
            ground_albedo: 0.2,
            h_outside: 17.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Inputs {
    pub height_mm: f64,
    pub width_mm: f64,
    pub depth_mm: f64,
    pub installation: Installation,
    pub material: Material,
    /// k for `material: custom`, W/m²K.
    pub k_custom: f64,
    pub loads: Vec<Load>,
    pub environment: Environment,
    pub solar: Solar,
    /// IEC TR 60890 temperature distribution factor c (top over mid-height rise), 1 to 2.
    pub distribution_c: f64,
    /// A filter fan, on or off, and where the air leaves.
    pub ventilation: Ventilation,
}

/// The fan and filter arrangement. The air comes in low (the fan blowing in through its filter)
/// and leaves high through an exhaust filter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Outlet {
    /// Both side panels: a fan in the low cut-out blowing in, an exhaust filter in the high
    /// cut-out. Two fans in parallel share the airflow.
    #[default]
    BothSides,
    /// One fan low on the front (door), exhaust grille high on the front.
    FrontTop,
    /// Roof vent or roof fan.
    Roof,
    /// High on the back.
    BackTop,
    /// High on the right side.
    SideTop,
}

impl Outlet {
    pub const ALL: [Outlet; 5] = [Outlet::BothSides, Outlet::FrontTop, Outlet::Roof, Outlet::BackTop, Outlet::SideTop];
    pub fn label(self) -> &'static str {
        match self {
            Outlet::BothSides => "Both sides: fan low, filter high",
            Outlet::FrontTop => "Front, high (exhaust grille)",
            Outlet::Roof => "Roof",
            Outlet::BackTop => "Back, high",
            Outlet::SideTop => "Right side, high",
        }
    }
    /// Number of fans sharing the airflow.
    pub fn fans(self) -> u32 {
        if self == Outlet::BothSides { 2 } else { 1 }
    }
    /// The faces the fans and filters are cut into (they must not be against a wall).
    pub fn faces(self) -> &'static [Face] {
        match self {
            Outlet::BothSides => &[Face::Left, Face::Right],
            Outlet::FrontTop => &[Face::Front],
            Outlet::Roof => &[Face::Front, Face::Top],
            Outlet::BackTop => &[Face::Front, Face::Back],
            Outlet::SideTop => &[Face::Front, Face::Right],
        }
    }
    pub fn face(self) -> Face {
        match self {
            Outlet::BothSides => Face::Right,
            Outlet::FrontTop => Face::Front,
            Outlet::Roof => Face::Top,
            Outlet::BackTop => Face::Back,
            Outlet::SideTop => Face::Right,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Ventilation {
    /// Run the fan case.
    pub fan_on: bool,
    /// Fan volume flow with the filters fitted, m³/h; 0 uses the required airflow.
    pub airflow_m3_h: f64,
    pub outlet: Outlet,
    /// Side of each fan's square cut-out, mm (for the inlet air velocity).
    pub fan_opening_mm: f64,
}

impl Default for Ventilation {
    fn default() -> Self {
        Self { fan_on: false, airflow_m3_h: 0.0, outlet: Outlet::BothSides, fan_opening_mm: 177.0 }
    }
}

/// Air velocity through one fan's square cut-out, m/s, for a total airflow `v` m³/h.
pub fn inlet_velocity(vent: &Ventilation, v: f64) -> f64 {
    let side = (vent.fan_opening_mm / 1000.0).max(0.01);
    v / f64::from(vent.outlet.fans()) / 3600.0 / (side * side)
}

/// Inside air rise above ambient at the bottom, mid-height and top, K, for total heat `p` W,
/// shell conductance `ka` W/K and distribution factor `c`; with a fan of `airflow` m³/h
/// (`f` m³K/Wh), forced flow from a low inlet to a high outlet.
///
/// Natural: mid `P/kA`, top `c·P/kA`, bottom `(2−c)·P/kA` (IEC TR 60890 pattern).
/// Fan: the mixed rise is `P / (V/f + kA)` (the assumption of the basic filter-fan formula).
/// The share of the heat the air carries, `w = (V/f) / (V/f + kA)`, sets how much of the
/// natural stratification is left: top `ΔT·(1 + (c−1)(1−w))`, bottom `ΔT·(w/4 + (2−c)(1−w))`
/// (fresh air low, outlet high). With no airflow this is the natural profile; it only falls as
/// the airflow rises.
pub fn profile(p: f64, ka: f64, c: f64, airflow: Option<(f64, f64)>) -> [f64; 3] {
    if !(ka > 0.0) {
        return [0.0; 3];
    }
    let air = airflow.filter(|(v, f)| *v > 0.0 && *f > 0.0).map_or(0.0, |(v, f)| v / f);
    let mixed = p / (air + ka);
    let w = air / (air + ka);
    let top = mixed * (1.0 + (c - 1.0) * (1.0 - w));
    let bottom = mixed * (0.25 * w + (2.0 - c) * (1.0 - w));
    [bottom, (bottom + top) / 2.0, top]
}

/// The airflow that brings the top down to `allow` K above ambient with [`profile`], m³/h
/// (`None` when the limit is at or below ambient).
pub fn airflow_for_top(p: f64, ka: f64, c: f64, f: f64, allow: f64) -> Option<f64> {
    if !(allow > 0.5) || !(ka > 0.0) || !(f > 0.0) {
        return None;
    }
    if profile(p, ka, c, None)[2] <= allow {
        return Some(0.0);
    }
    let (mut lo, mut hi) = (0.0_f64, 1.0_f64);
    while profile(p, ka, c, Some((hi, f)))[2] > allow {
        hi *= 2.0;
        if hi > 1.0e7 {
            return None;
        }
    }
    for _ in 0..60 {
        let mid = (lo + hi) / 2.0;
        if profile(p, ka, c, Some((mid, f)))[2] > allow { lo = mid } else { hi = mid }
    }
    Some(hi)
}

/// The fan case at the worst hour.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FanCase {
    /// Airflow used, m³/h (all fans together).
    pub airflow_m3_h: f64,
    /// Number of fans sharing it.
    pub fans: u32,
    /// Air velocity through each fan's cut-out, m/s.
    pub inlet_velocity_m_s: f64,
    /// Mean upward air velocity across the enclosure's plan area, m/s.
    pub bulk_velocity_m_s: f64,
    /// Airflow of each fan, m³/h, with the filters fitted.
    pub airflow_per_fan_m3_h: f64,
    /// Whether the airflow is the required one (none was entered): the airflow that brings the
    /// top to the limit with the stratification the fan leaves.
    pub sized: bool,
    /// Heat the air carries per kelvin, W/K (`V/f`).
    pub air_w_k: f64,
    pub t_bottom_c: f64,
    pub t_mean_c: f64,
    pub t_top_c: f64,
    /// Outlet air temperature, °C (the top).
    pub t_outlet_c: f64,
    /// How much the fan lowers the top, K.
    pub top_reduction_k: f64,
    pub passes: bool,
    /// Air changes per hour of the enclosure's volume.
    pub air_changes_per_hour: f64,
}

impl Default for Inputs {
    fn default() -> Self {
        Self {
            height_mm: 2000.0,
            width_mm: 800.0,
            depth_mm: 600.0,
            installation: Installation::FreeStanding,
            material: Material::PaintedSteel,
            k_custom: 5.5,
            loads: vec![
                Load { name: "VSD 30 kW (3 % loss)".into(), quantity: 1.0, loss_w: 900.0, utilisation: 0.8, current_dependent: false },
                Load { name: "MCCBs and contactors".into(), quantity: 1.0, loss_w: 120.0, utilisation: 0.8, current_dependent: true },
                Load { name: "PLC, PSU, comms".into(), quantity: 1.0, loss_w: 60.0, utilisation: 1.0, current_dependent: false },
            ],
            environment: Environment::default(),
            solar: Solar::default(),
            distribution_c: 1.3,
            ventilation: Ventilation::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FaceResult {
    pub face: Face,
    pub area_m2: f64,
    pub factor: f64,
    pub effective_m2: f64,
    /// Irradiance on the face at the worst hour, W/m².
    pub irradiance_w_m2: f64,
    /// Solar heat this face lets in at the worst hour, W.
    pub solar_w: f64,
    /// Outside surface temperature at mid-height at the worst hour, °C.
    pub surface_c: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct HourResult {
    /// Local solar time, hours.
    pub hour: f64,
    pub sun_altitude_deg: f64,
    pub sun_bearing_deg: f64,
    /// Irradiance on each face (Face::ALL order), W/m².
    pub irradiance_w_m2: [f64; 6],
    pub solar_gain_w: f64,
    pub t_mean_c: f64,
    pub t_top_c: f64,
    /// Top with the fan running, °C (`None` without the fan case).
    pub t_top_fan_c: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Results {
    pub faces: Vec<FaceResult>,
    pub effective_area_m2: f64,
    pub k: f64,
    /// k · A_e, W/K.
    pub conductance_w_k: f64,
    pub internal_loss_w: f64,
    /// Solar gain at the worst hour, W (0 indoors).
    pub solar_gain_w: f64,
    pub total_heat_w: f64,
    /// Solar time of the worst hour (12 indoors).
    pub worst_hour: f64,
    pub dt_mean_k: f64,
    pub t_mean_c: f64,
    pub t_top_c: f64,
    pub t_bottom_c: f64,
    pub t_limit_c: f64,
    /// Natural cooling alone keeps the top under the limit.
    pub passive_ok: bool,
    /// Heat the shell can't shed at the limit, W (0 when passive is enough).
    pub excess_heat_w: f64,
    /// Filter fan volume flow, m³/h (`None` when the limit is at or below ambient).
    pub fan_m3_h: Option<f64>,
    pub fan_factor: f64,
    /// Air-to-air heat exchanger specific output, W/K (`None` when the limit is at or below ambient).
    pub heat_exchanger_w_k: Option<f64>,
    /// Cooling unit useful capacity, W.
    pub cooling_unit_w: f64,
    pub dew_point_c: f64,
    /// Anti-condensation / frost heater, W (margin included).
    pub heater_w: f64,
    pub recommendation: String,
    /// With the fan running (`ventilation.fan_on`), at the worst hour.
    pub fan_case: Option<FanCase>,
    pub hours: Vec<HourResult>,
    pub warnings: Vec<String>,
    pub notes: Vec<String>,
}

fn finite_in(name: &str, v: f64, lo: f64, hi: f64) -> Result<(), String> {
    if !(v >= lo && v <= hi) {
        return Err(format!("{name} must be between {lo} and {hi} (got {v})"));
    }
    Ok(())
}

impl Inputs {
    pub fn validate(&self) -> Result<(), String> {
        finite_in("height_mm", self.height_mm, 1.0, MAX_DIMENSION_MM)?;
        finite_in("width_mm", self.width_mm, 1.0, MAX_DIMENSION_MM)?;
        finite_in("depth_mm", self.depth_mm, 1.0, MAX_DIMENSION_MM)?;
        if self.material == Material::Custom {
            finite_in("k_custom", self.k_custom, 0.1, 100.0)?;
        }
        if self.loads.len() > 500 {
            return Err("at most 500 loads".into());
        }
        for load in &self.loads {
            finite_in("load quantity", load.quantity, 0.0, 10_000.0)?;
            finite_in("load loss_w", load.loss_w, 0.0, 1.0e6)?;
            finite_in("load utilisation", load.utilisation, 0.0, 1.0)?;
        }
        let e = &self.environment;
        finite_in("t_max", e.t_max, -60.0, 80.0)?;
        finite_in("t_avg24", e.t_avg24, -60.0, 80.0)?;
        finite_in("t_min", e.t_min, -60.0, 80.0)?;
        finite_in("rh_percent", e.rh_percent, 1.0, 100.0)?;
        finite_in("altitude_m", e.altitude_m, -500.0, 6000.0)?;
        finite_in("t_internal_limit", e.t_internal_limit, -40.0, 120.0)?;
        finite_in("heater_setpoint", e.heater_setpoint, -40.0, 60.0)?;
        finite_in("condensation_margin_k", e.condensation_margin_k, 0.0, 30.0)?;
        finite_in("idle_loss_w", e.idle_loss_w, 0.0, 1.0e6)?;
        let s = &self.solar;
        finite_in("latitude_deg", s.latitude_deg, -66.0, 66.0)?;
        finite_in("day_of_year", f64::from(s.day_of_year), 1.0, 366.0)?;
        finite_in("front_bearing_deg", s.front_bearing_deg, -360.0, 360.0)?;
        finite_in("absorptance", s.absorptance, 0.0, 1.0)?;
        finite_in("shield_transmission", s.shield_transmission, 0.0, 1.0)?;
        finite_in("clear_sky_scale", s.clear_sky_scale, 0.0, 1.5)?;
        finite_in("ground_albedo", s.ground_albedo, 0.0, 1.0)?;
        finite_in("h_outside", s.h_outside, 5.0, 100.0)?;
        finite_in("distribution_c", self.distribution_c, 1.0, 2.0)?;
        finite_in("airflow_m3_h", self.ventilation.airflow_m3_h, 0.0, 100_000.0)?;
        finite_in("fan_opening_mm", self.ventilation.fan_opening_mm, 20.0, 2000.0)?;
        Ok(())
    }

    pub fn k(&self) -> f64 {
        self.material.k().unwrap_or(self.k_custom)
    }

    /// Geometric area of a face, m².
    pub fn face_area(&self, face: Face) -> f64 {
        let (h, w, d) = (self.height_mm / 1000.0, self.width_mm / 1000.0, self.depth_mm / 1000.0);
        match face {
            Face::Front | Face::Back => h * w,
            Face::Left | Face::Right => h * d,
            Face::Top | Face::Bottom => w * d,
        }
    }

    pub fn internal_loss(&self) -> f64 {
        self.loads.iter().map(Load::power).sum()
    }
}

/// The sun at local solar time `hour`: (unit vector east-north-up, altitude degrees).
pub fn sun(latitude_deg: f64, day_of_year: u32, hour: f64) -> ([f64; 3], f64) {
    let decl = (23.45_f64).to_radians() * ((360.0 / 365.0) * (284.0 + f64::from(day_of_year))).to_radians().sin();
    let lat = latitude_deg.to_radians();
    let omega = (15.0 * (hour - 12.0)).to_radians();
    let e = -decl.cos() * omega.sin();
    let n = decl.sin() * lat.cos() - decl.cos() * lat.sin() * omega.cos();
    let u = lat.sin() * decl.sin() + lat.cos() * decl.cos() * omega.cos();
    (([e, n, u]), u.clamp(-1.0, 1.0).asin().to_degrees())
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Irradiance on each face (Face::ALL order) at local solar time `hour`, W/m², after the shield.
pub fn face_irradiance(inputs: &Inputs, hour: f64) -> ([f64; 6], f64, f64) {
    let s = &inputs.solar;
    let (sun_v, alt) = sun(s.latitude_deg, s.day_of_year, hour);
    let bearing = sun_v[0].atan2(sun_v[1]).to_degrees().rem_euclid(360.0);
    let mut out = [0.0; 6];
    if !s.outdoor || alt <= 0.5 {
        return (out, alt, bearing);
    }
    let air_mass = 1.0 / alt.to_radians().sin();
    let dni = SOLAR_CONSTANT * 0.7_f64.powf(air_mass.powf(0.678)) * s.clear_sky_scale;
    let diffuse_h = 0.1 * dni;
    let ghi = dni * sun_v[2] + diffuse_h;
    for (i, face) in Face::ALL.iter().enumerate() {
        if inputs.installation.covered_face(*face) {
            continue;
        }
        let n = face.normal(s.front_bearing_deg);
        let direct = dni * dot(n, sun_v).max(0.0);
        let (sky, ground) = match face {
            Face::Top => (1.0, 0.0),
            Face::Bottom => (0.0, 1.0),
            _ => (0.5, 0.5),
        };
        out[i] = (direct + diffuse_h * sky + s.ground_albedo * ghi * ground) * s.shield_transmission;
    }
    (out, alt, bearing)
}

/// Dew point (Magnus, valid about −45 to +60 °C), °C.
pub fn dew_point(t_c: f64, rh_percent: f64) -> f64 {
    let a = (rh_percent.clamp(1.0, 100.0) / 100.0).ln() + 17.62 * t_c / (243.12 + t_c);
    243.12 * a / (17.62 - a)
}

/// Filter-fan factor at an altitude, m³·K/(W·h) (air density falls about 12 % per 1000 m).
pub fn fan_factor(altitude_m: f64) -> f64 {
    AIR_FACTOR_SEA_LEVEL * (altitude_m.max(0.0) / 8434.0).exp()
}

fn round(v: f64, places: i32) -> f64 {
    let m = 10_f64.powi(places);
    (v * m).round() / m
}

/// Run the estimate.
pub fn calculate(inputs: &Inputs) -> Result<Results, String> {
    inputs.validate()?;
    let k = inputs.k();
    let env = &inputs.environment;
    let c = inputs.distribution_c;
    let mut faces: Vec<FaceResult> = Face::ALL
        .iter()
        .map(|&face| {
            let area = inputs.face_area(face);
            let factor = inputs.installation.factor(face);
            FaceResult { face, area_m2: area, factor, effective_m2: area * factor, irradiance_w_m2: 0.0, solar_w: 0.0, surface_c: env.t_max }
        })
        .collect();
    let effective: f64 = faces.iter().map(|f| f.effective_m2).sum();
    let conductance = k * effective;
    if !(conductance > 1e-9) {
        return Err("the enclosure has no effective cooling surface".into());
    }
    let internal = inputs.internal_loss();
    let h_o = inputs.solar.h_outside;
    let alpha = inputs.solar.absorptance;
    let solar_of = |irr: &[f64; 6]| -> f64 { faces.iter().zip(irr).map(|(f, g)| k * f.effective_m2 * alpha * g / h_o).sum() };

    // The design day, quarter-hourly; indoors one steady state.
    let mut hours: Vec<HourResult> = Vec::new();
    let steps: Vec<f64> = if inputs.solar.outdoor { (16..=80).map(|q| f64::from(q) * 0.25).collect() } else { vec![12.0] };
    for hour in steps {
        let (irr, alt, bearing) = face_irradiance(inputs, hour);
        let gain = solar_of(&irr);
        let dt = (internal + gain) / conductance;
        hours.push(HourResult {
            hour,
            sun_altitude_deg: round(alt, 1),
            sun_bearing_deg: round(bearing, 1),
            irradiance_w_m2: irr.map(|g| round(g, 0)),
            solar_gain_w: round(gain, 1),
            t_mean_c: round(env.t_max + dt, 2),
            t_top_c: round(env.t_max + c * dt, 2),
            t_top_fan_c: None,
        });
    }
    let worst = hours.iter().cloned().max_by(|a, b| a.solar_gain_w.total_cmp(&b.solar_gain_w)).ok_or("no design hours")?;
    let (irr, _, _) = face_irradiance(inputs, worst.hour);
    let solar = solar_of(&irr);
    let total = internal + solar;
    let dt = total / conductance;
    let t_mean = env.t_max + dt;
    let t_top = env.t_max + c * dt;
    let t_bottom = env.t_max + (2.0 - c) * dt;
    for (f, g) in faces.iter_mut().zip(irr) {
        f.irradiance_w_m2 = round(g, 0);
        f.solar_w = round(k * f.effective_m2 * alpha * g / h_o, 1);
        let sol_air = env.t_max + alpha * g / h_o;
        f.surface_c = round((H_INSIDE * t_mean + h_o * sol_air) / (H_INSIDE + h_o), 1);
    }
    let limit = env.t_internal_limit;
    let allow = limit - env.t_max;
    let passive_ok = t_top <= limit;
    // Active cooling mixes the air, so it is sized on the mean.
    let excess = (total - conductance * allow).max(0.0);
    let factor = fan_factor(env.altitude_m);
    let (fan, hx) = if allow > 0.5 { (Some(factor * excess / allow), Some(excess / allow)) } else { (None, None) };
    let cooling = (total - conductance * allow).max(0.0);
    let dew = dew_point(env.t_min, env.rh_percent);
    let frost = conductance * (env.heater_setpoint - env.t_min);
    let condensation = conductance * env.condensation_margin_k;
    let heater = ((frost.max(condensation)) - env.idle_loss_w).max(0.0) * HEATER_MARGIN;

    // The fan case: the airflow entered, or the required one.
    let vent = &inputs.ventilation;
    let fan_airflow = if !vent.fan_on {
        None
    } else if vent.airflow_m3_h > 0.0 {
        Some((vent.airflow_m3_h, false))
    } else {
        airflow_for_top(total, conductance, c, factor, allow).filter(|v| *v > 0.0).map(|v| (v, true))
    };
    let fan_case = fan_airflow.map(|(v, sized)| {
        let [b, m, t] = profile(total, conductance, c, Some((v, factor)));
        let volume = inputs.height_mm * inputs.width_mm * inputs.depth_mm / 1.0e9;
        FanCase {
            airflow_m3_h: round(v, 1),
            fans: inputs.ventilation.outlet.fans(),
            inlet_velocity_m_s: round(inlet_velocity(&inputs.ventilation, v), 2),
            bulk_velocity_m_s: round(v / 3600.0 / (inputs.width_mm * inputs.depth_mm / 1.0e6).max(1e-6), 3),
            airflow_per_fan_m3_h: round(v / f64::from(inputs.ventilation.outlet.fans()), 1),
            sized,
            air_w_k: round(v / factor, 2),
            t_bottom_c: round(env.t_max + b, 2),
            t_mean_c: round(env.t_max + m, 2),
            t_top_c: round(env.t_max + t, 2),
            t_outlet_c: round(env.t_max + t, 2),
            top_reduction_k: round(t_top - (env.t_max + t), 2),
            passes: env.t_max + t <= limit + 1e-6,
            air_changes_per_hour: round(if volume > 0.0 { v / volume } else { 0.0 }, 0),
        }
    });
    if let Some((v, _)) = fan_airflow {
        for h in &mut hours {
            let p = internal + h.solar_gain_w;
            h.t_top_fan_c = Some(round(env.t_max + profile(p, conductance, c, Some((v, factor)))[2], 2));
        }
    }

    let mut warnings = Vec::new();
    let mut notes = Vec::new();
    let recommendation = if passive_ok {
        "Natural convection is enough: the top of the enclosure stays under the limit.".to_string()
    } else if excess <= 0.0 {
        "The mean is under the limit but the top is not: move heat-sensitive devices low, add vents top and bottom, or use a small stirring fan."
            .to_string()
    } else if let Some(v) = fan {
        if inputs.solar.outdoor {
            format!(
                "Active cooling needed: {:.0} W excess. A filter fan of {v:.0} m³/h (free-blowing, before filter losses) works, but lowers the IP rating; outdoors prefer an air-to-air heat exchanger of {:.1} W/K, or a cooling unit of {cooling:.0} W.",
                excess,
                hx.unwrap_or(0.0)
            )
        } else {
            format!(
                "Active cooling needed: {excess:.0} W excess. Filter fan {v:.0} m³/h (free-blowing; allow for the filter's back pressure), or a cooling unit of {cooling:.0} W."
            )
        }
    } else {
        format!("The internal limit is at or below the ambient: a filter fan or heat exchanger can't work. Cooling unit of at least {cooling:.0} W.")
    };
    if env.t_avg24 > 35.0 || env.t_max > 40.0 {
        warnings.push(format!(
            "Ambient {:.0} °C max / {:.0} °C 24 h average is outside the normal service conditions of AS/NZS IEC 61439.1 (40 °C / 35 °C): special service conditions, agree them with the assembly manufacturer and derate the devices.",
            env.t_max, env.t_avg24
        ));
    }
    if env.altitude_m > 1000.0 {
        warnings.push("Above 1000 m: derate devices for altitude and check clearances.".into());
    }
    if !passive_ok {
        warnings.push(format!("Top of enclosure {t_top:.1} °C exceeds the internal limit {limit:.1} °C."));
    }
    if inputs.loads.is_empty() || internal <= 0.0 {
        warnings.push("No heat losses entered.".into());
    }
    if inputs.solar.outdoor && inputs.solar.shield_transmission > 0.6 && solar > 0.2 * internal.max(1.0) {
        warnings.push(format!("Solar gain {solar:.0} W is significant: consider a ventilated sunshield, a white or light finish, or turning the door away from the west."));
    }
    if let Some(fc) = &fan_case
        && !fc.passes
    {
        warnings.push(format!(
            "With the fan at {:.0} m³/h the top is still {:.1} °C, above the {limit:.0} °C limit: a bigger fan, a heat exchanger or a cooling unit.",
            fc.airflow_m3_h, fc.t_top_c
        ));
    }
    if fan_case.is_some() {
        let outlet = inputs.ventilation.outlet;
        let blocked: Vec<&str> = outlet.faces().iter().filter(|f| inputs.installation.covered_face(**f)).map(|f| f.label()).collect();
        if !blocked.is_empty() {
            warnings.push(format!(
                "The fan arrangement \"{}\" needs openings in the {} panel, but this installation type puts it against a wall or a neighbour: \
                 keep the fan maker's clearance in front of every fan and filter, or choose another arrangement.",
                outlet.label(),
                blocked.join(" and ").to_lowercase()
            ));
        }
    }
    if fan_case.is_some() && inputs.solar.outdoor {
        notes.push("Filter fans bring outside air and dust in and lower the IP rating; check the rating the fan and filters leave against the specification.".into());
    }
    if heater > 0.0 {
        notes.push(format!(
            "Anti-condensation heater {heater:.0} W with thermostat/hygrostat: holds the inside {:.0} K above the night minimum {:.0} °C (dew point {dew:.1} °C at {:.0} % RH) and at least {:.0} °C.",
            env.condensation_margin_k, env.t_min, env.rh_percent, env.heater_setpoint
        ));
    }
    notes.push("Design estimate (IEC TR 60890 surface-factor method with sol-air solar gain). Formal verification by calculation is limited to the scope of AS/NZS IEC 61439.1 cl. 10.10.4 and needs the TR 60890 factors and the manufacturers' power-loss data at the operating currents.".into());
    notes.push(format!("Ambient taken as the design maximum {:.0} °C at every hour (no daily swing, no thermal mass): conservative.", env.t_max));
    if (c - 1.3).abs() < 1e-9 {
        notes.push("Temperature distribution factor c = 1.3 is a default: take it from IEC TR 60890 for this enclosure.".into());
    }
    Ok(Results {
        faces,
        effective_area_m2: round(effective, 3),
        k,
        conductance_w_k: round(conductance, 2),
        internal_loss_w: round(internal, 1),
        solar_gain_w: round(solar, 1),
        total_heat_w: round(total, 1),
        worst_hour: worst.hour,
        dt_mean_k: round(dt, 2),
        t_mean_c: round(t_mean, 2),
        t_top_c: round(t_top, 2),
        t_bottom_c: round(t_bottom, 2),
        t_limit_c: limit,
        passive_ok,
        excess_heat_w: round(excess, 1),
        fan_m3_h: fan.map(|v| round(v, 1)),
        fan_factor: round(factor, 3),
        heat_exchanger_w_k: hx.map(|v| round(v, 2)),
        cooling_unit_w: round(cooling, 1),
        dew_point_c: round(dew, 1),
        heater_w: round(heater, 1),
        recommendation,
        fan_case,
        hours,
        warnings,
        notes,
    })
}

/// Run the estimate from JSON parameters (any field may be left out), as the `thermal.enclosure`
/// command does.
pub fn calculate_json(params: &serde_json::Value) -> Result<serde_json::Value, String> {
    let params = if params.is_null() { serde_json::json!({}) } else { params.clone() };
    let inputs: Inputs = serde_json::from_value(params).map_err(|e| e.to_string())?;
    let results = calculate(&inputs)?;
    serde_json::to_value(&results).map_err(|e| e.to_string())
}

/// A plain-text calculation sheet.
pub fn report(inputs: &Inputs, r: &Results) -> String {
    use std::fmt::Write as _;
    let mut s = String::new();
    let e = &inputs.environment;
    let _ = writeln!(s, "ENCLOSURE TEMPERATURE-RISE CALCULATION (design estimate)");
    let _ = writeln!(s, "Method: IEC TR 60890 effective surface, heat balance, sol-air solar gain; AS/NZS IEC 61439.1 service conditions");
    let _ = writeln!(s);
    let _ =
        writeln!(s, "Enclosure  H {:.0} x W {:.0} x D {:.0} mm, {}", inputs.height_mm, inputs.width_mm, inputs.depth_mm, inputs.installation.label());
    let _ = writeln!(s, "Material   {} -> k = {:.2} W/m2K", inputs.material.label(), r.k);
    let _ = writeln!(
        s,
        "Ambient    max {:.1} C, 24 h avg {:.1} C, min {:.1} C, RH {:.0} %, altitude {:.0} m",
        e.t_max, e.t_avg24, e.t_min, e.rh_percent, e.altitude_m
    );
    let _ = writeln!(s, "Limit      internal air {:.1} C, c = {:.2}", e.t_internal_limit, inputs.distribution_c);
    if inputs.solar.outdoor {
        let so = &inputs.solar;
        let _ = writeln!(
            s,
            "Outdoor    lat {:.1}, day {}, front faces {:.0} deg, absorptance {:.2}, shield {:.2}, h_o {:.0} W/m2K",
            so.latitude_deg, so.day_of_year, so.front_bearing_deg, so.absorptance, so.shield_transmission, so.h_outside
        );
    } else {
        let _ = writeln!(s, "Indoor     no solar gain");
    }
    let _ = writeln!(s);
    let _ = writeln!(s, "Heat losses");
    for l in &inputs.loads {
        let _ = writeln!(
            s,
            "  {:<32} {:>5} x {:>8.1} W  util {:.2}{}  = {:>8.1} W",
            l.name,
            l.quantity,
            l.loss_w,
            l.utilisation,
            if l.current_dependent { " (I2)" } else { "     " },
            l.power()
        );
    }
    let _ = writeln!(s, "  Total internal loss P = {:.1} W", r.internal_loss_w);
    let _ = writeln!(s);
    let _ = writeln!(s, "Faces       area m2   b     Ae m2   G W/m2  Qs W   surface C");
    for f in &r.faces {
        let _ = writeln!(
            s,
            "  {:<10} {:>6.3} {:>5.2} {:>7.3} {:>7.0} {:>6.1} {:>8.1}",
            f.face.label(),
            f.area_m2,
            f.factor,
            f.effective_m2,
            f.irradiance_w_m2,
            f.solar_w,
            f.surface_c
        );
    }
    let _ = writeln!(s, "  Effective area Ae = {:.3} m2, k.Ae = {:.2} W/K", r.effective_area_m2, r.conductance_w_k);
    let _ = writeln!(s);
    let _ = writeln!(s, "Results (worst hour {:.2} solar time)", r.worst_hour);
    let _ = writeln!(s, "  Solar gain Qs            {:>8.1} W", r.solar_gain_w);
    let _ = writeln!(s, "  Total heat P + Qs        {:>8.1} W", r.total_heat_w);
    let _ = writeln!(s, "  Mean rise dT0.5          {:>8.2} K", r.dt_mean_k);
    let _ = writeln!(s, "  Internal air mid-height  {:>8.2} C", r.t_mean_c);
    let _ = writeln!(s, "  Internal air top         {:>8.2} C  ({})", r.t_top_c, if r.passive_ok { "PASS" } else { "FAIL" });
    let _ = writeln!(s, "  Internal air bottom      {:>8.2} C", r.t_bottom_c);
    let _ = writeln!(s, "  Excess heat at limit     {:>8.1} W", r.excess_heat_w);
    match r.fan_m3_h {
        Some(v) => {
            let _ = writeln!(s, "  Filter fan               {:>8.1} m3/h (f = {:.2})", v, r.fan_factor);
        }
        None => {
            let _ = writeln!(s, "  Filter fan               not possible (limit <= ambient)");
        }
    }
    if let Some(q) = r.heat_exchanger_w_k {
        let _ = writeln!(s, "  Air/air heat exchanger   {:>8.2} W/K", q);
    }
    let _ = writeln!(s, "  Cooling unit             {:>8.1} W", r.cooling_unit_w);
    let _ = writeln!(s, "  Dew point                {:>8.1} C", r.dew_point_c);
    let _ = writeln!(s, "  Heater (incl. 15 %)      {:>8.1} W", r.heater_w);
    let _ = writeln!(s);
    let _ = writeln!(s, "Recommendation: {}", r.recommendation);
    for w in &r.warnings {
        let _ = writeln!(s, "WARNING: {w}");
    }
    for n in &r.notes {
        let _ = writeln!(s, "Note: {n}");
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn indoor(h: f64, w: f64, d: f64, inst: Installation, loss: f64) -> Inputs {
        Inputs {
            height_mm: h,
            width_mm: w,
            depth_mm: d,
            installation: inst,
            loads: vec![Load { name: "x".into(), quantity: 1.0, loss_w: loss, utilisation: 1.0, current_dependent: false }],
            ..Inputs::default()
        }
    }

    /// The seven installation types reproduce the published effective-area formulas.
    #[test]
    fn effective_area_matches_the_seven_formulas() {
        let (h, w, d) = (2.0, 0.8, 0.6);
        let expect = [
            1.8 * h * (w + d) + 1.4 * w * d,
            1.4 * w * (h + d) + 1.8 * d * h,
            1.4 * d * (h + w) + 1.8 * w * h,
            1.4 * h * (w + d) + 1.4 * w * d,
            1.8 * w * h + 1.4 * w * d + d * h,
            1.4 * w * (h + d) + d * h,
            1.4 * w * h + 0.7 * w * d + d * h,
        ];
        for (inst, want) in Installation::ALL.iter().zip(expect) {
            let r = calculate(&indoor(2000.0, 800.0, 600.0, *inst, 500.0)).unwrap();
            assert!((r.effective_area_m2 - want).abs() < 1e-3, "{inst:?}: {} vs {want}", r.effective_area_m2);
        }
    }

    #[test]
    fn indoor_heat_balance_fan_and_cooling() {
        // 2000x800x600 free-standing painted steel: Ae = 5.712 m2, kA = 31.416 W/K.
        let mut i = indoor(2000.0, 800.0, 600.0, Installation::FreeStanding, 1000.0);
        i.environment.t_max = 35.0;
        i.environment.t_internal_limit = 40.0;
        let r = calculate(&i).unwrap();
        assert!((r.heater_w - (31.416 * 5.0 * 1.15)).abs() < 0.5, "condensation case: 5 K over the night minimum");
        assert!((r.conductance_w_k - 31.416).abs() < 0.01);
        assert!((r.dt_mean_k - 1000.0 / 31.416).abs() < 0.01);
        assert_eq!(r.solar_gain_w, 0.0);
        assert!(!r.passive_ok);
        let excess = 1000.0 - 31.416 * 5.0;
        assert!((r.excess_heat_w - excess).abs() < 0.1);
        assert!((r.fan_m3_h.unwrap() - 3.1 * excess / 5.0).abs() < 0.2);
        assert!((r.cooling_unit_w - excess).abs() < 0.1);
    }

    #[test]
    fn limit_below_ambient_needs_a_cooling_unit() {
        let mut i = indoor(1000.0, 600.0, 300.0, Installation::WallMounted, 200.0);
        i.environment.t_max = 45.0;
        i.environment.t_internal_limit = 35.0;
        let r = calculate(&i).unwrap();
        assert!(r.fan_m3_h.is_none());
        assert!((r.cooling_unit_w - (200.0 + r.conductance_w_k * 10.0)).abs() < 0.2);
        assert!(r.warnings.iter().any(|w| w.contains("61439")));
    }

    #[test]
    fn small_load_passes_passively() {
        let r = calculate(&indoor(2000.0, 800.0, 600.0, Installation::FreeStanding, 50.0)).unwrap();
        assert!(r.passive_ok, "{r:?}");
        assert_eq!(r.excess_heat_w, 0.0);
    }

    #[test]
    fn current_dependent_loss_scales_with_square() {
        let l = Load { name: "mccb".into(), quantity: 2.0, loss_w: 50.0, utilisation: 0.5, current_dependent: true };
        assert!((l.power() - 25.0).abs() < 1e-9);
    }

    #[test]
    fn sun_is_overhead_at_the_tropic_on_the_solstice() {
        let (_, alt) = sun(-23.45, 355, 12.0);
        assert!(alt > 89.0, "{alt}");
        let (v, _) = sun(-27.5, 355, 8.0);
        assert!(v[0] > 0.0, "morning sun in the east");
    }

    #[test]
    fn west_door_is_worst_in_the_afternoon_and_shield_helps() {
        let mut i = indoor(1800.0, 1200.0, 500.0, Installation::FreeStanding, 400.0);
        i.solar.outdoor = true;
        i.solar.front_bearing_deg = 270.0;
        i.solar.absorptance = 0.9;
        let r = calculate(&i).unwrap();
        assert!(r.solar_gain_w > 50.0, "{}", r.solar_gain_w);
        assert!(r.worst_hour > 12.0, "west face peaks after noon: {}", r.worst_hour);
        let front = r.faces.iter().find(|f| f.face == Face::Front).unwrap();
        let back = r.faces.iter().find(|f| f.face == Face::Back).unwrap();
        assert!(front.irradiance_w_m2 > back.irradiance_w_m2);
        // Peak horizontal clear-sky irradiance near 1000 W/m2.
        let noon = r.hours.iter().find(|h| (h.hour - 12.0).abs() < 1e-9).unwrap();
        assert!(noon.irradiance_w_m2[4] > 900.0 && noon.irradiance_w_m2[4] < 1150.0, "{}", noon.irradiance_w_m2[4]);
        i.solar.shield_transmission = 0.2;
        let shaded = calculate(&i).unwrap();
        assert!(shaded.solar_gain_w < 0.25 * r.solar_gain_w);
        assert!(shaded.t_top_c < r.t_top_c);
    }

    #[test]
    fn required_fan_puts_the_top_at_the_limit() {
        let mut i = indoor(2000.0, 800.0, 600.0, Installation::FreeStanding, 1000.0);
        i.environment.t_max = 35.0;
        i.environment.t_internal_limit = 40.0;
        i.ventilation.fan_on = true;
        let r = calculate(&i).unwrap();
        let fc = r.fan_case.clone().unwrap();
        assert!(fc.sized);
        assert!((fc.t_top_c - 40.0).abs() < 0.05, "{fc:?}");
        // A little more than the basic formula, for the stratification the fan leaves.
        let basic = r.fan_m3_h.unwrap();
        assert!(fc.airflow_m3_h > basic && fc.airflow_m3_h < 1.2 * basic, "{} vs {basic}", fc.airflow_m3_h);
        assert!(fc.passes);
        assert!(fc.t_bottom_c < fc.t_mean_c && fc.t_mean_c < fc.t_top_c);
        assert!((fc.top_reduction_k - (r.t_top_c - 40.0)).abs() < 0.05);
        // Half the airflow: hotter, fails.
        i.ventilation.airflow_m3_h = fc.airflow_m3_h / 2.0;
        let half = calculate(&i).unwrap().fan_case.unwrap();
        assert!(!half.passes && half.t_top_c > 40.0, "{half:?}");
    }

    #[test]
    fn two_side_fans_share_the_airflow_and_need_free_sides() {
        let mut i = indoor(2000.0, 800.0, 600.0, Installation::FreeStanding, 1000.0);
        i.environment.t_max = 35.0;
        i.environment.t_internal_limit = 40.0;
        i.ventilation.fan_on = true;
        assert_eq!(i.ventilation.outlet, Outlet::BothSides);
        let r = calculate(&i).unwrap();
        let fc = r.fan_case.clone().unwrap();
        assert_eq!(fc.fans, 2);
        assert!((fc.airflow_per_fan_m3_h * 2.0 - fc.airflow_m3_h).abs() < 0.2, "{fc:?}");
        assert!(!r.warnings.iter().any(|w| w.contains("arrangement")));
        // In a row, the side panels are against the neighbours.
        i.installation = Installation::MiddleOfSuite;
        let r = calculate(&i).unwrap();
        assert!(r.warnings.iter().any(|w| w.contains("arrangement") && w.contains("left side and right side panel")), "{:?}", r.warnings);
        // One fan on the front carries it all.
        i.ventilation.outlet = Outlet::FrontTop;
        let fc = calculate(&i).unwrap().fan_case.unwrap();
        assert_eq!(fc.fans, 1);
        assert_eq!(fc.airflow_per_fan_m3_h, fc.airflow_m3_h);
    }

    #[test]
    fn a_tiny_fan_never_makes_it_worse() {
        let n = profile(500.0, 30.0, 1.3, None);
        assert!((n[1] - 500.0 / 30.0).abs() < 1e-9 && (n[2] - 1.3 * 500.0 / 30.0).abs() < 1e-9);
        let mut last = n[2];
        for v in [0.1, 1.0, 10.0, 100.0, 1000.0, 10_000.0] {
            let top = profile(500.0, 30.0, 1.3, Some((v, 3.1)))[2];
            assert!(top <= last + 1e-12, "falls with airflow");
            last = top;
        }
        assert!((profile(500.0, 30.0, 1.3, Some((0.001, 3.1)))[2] - n[2]).abs() < 0.01);
    }

    #[test]
    fn heater_and_dew_point() {
        assert!((dew_point(20.0, 50.0) - 9.26).abs() < 0.1);
        let mut i = indoor(1000.0, 600.0, 300.0, Installation::WallMounted, 0.0);
        i.environment.t_min = -5.0;
        let r = calculate(&i).unwrap();
        assert!(r.heater_w > 0.0);
    }

    #[test]
    fn altitude_raises_the_fan_factor() {
        assert!((fan_factor(0.0) - 3.1).abs() < 1e-9);
        assert!((fan_factor(1000.0) - 3.49).abs() < 0.02);
    }

    #[test]
    fn hostile_input_is_an_error_not_a_panic() {
        for v in [f64::NAN, f64::INFINITY, -1.0, 0.0, 1e12] {
            let i = Inputs { height_mm: v, ..Inputs::default() };
            assert!(calculate(&i).is_err());
        }
        assert!(calculate_json(&serde_json::json!({"height_mm": "tall"})).is_err());
        assert!(calculate_json(&serde_json::json!({"distribution_c": 5})).is_err());
        assert!(calculate_json(&serde_json::Value::Null).is_ok());
        let r = calculate_json(&serde_json::json!({"solar": {"outdoor": true}})).unwrap();
        assert!(r["solar_gain_w"].as_f64().unwrap() > 0.0);
    }

    #[test]
    fn report_mentions_the_result() {
        let i = Inputs::default();
        let r = calculate(&i).unwrap();
        let t = report(&i, &r);
        assert!(t.contains("Effective area") && t.contains("Recommendation"));
    }
}
