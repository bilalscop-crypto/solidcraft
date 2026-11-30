//! Arc flash incident energy and arc flash boundary, a design aid for electrical enclosures
//! (`electrical.arc_flash`).
//!
//! Two methods:
//! - [`Method::Ieee1584`]: the IEEE 1584-2018 empirical model (arcing current, its variation,
//!   enclosure size correction, incident energy and boundary, interpolated between the
//!   600 V, 2700 V and 14300 V models). The model's coefficient tables are copyright IEEE and are
//!   **not** part of SolidCraft: the person supplies them as a [`Coefficients`] file transcribed
//!   from their own copy of the standard (`docs/arc-flash/ieee1584-coefficients.template.json`
//!   shows the layout). Without one this method refuses.
//! - [`Method::Lee`]: the 1982 Ralph Lee theoretical maximum-power method for an arc in open air,
//!   public and very conservative, kept as a fallback and for systems above 15 kV.
//!
//! The arc flash boundary is the distance at which the incident energy falls to 5.0 J/cm²
//! (1.2 cal/cm², the onset of a second-degree burn). The result is only as good as the bolted
//! fault current and the clearing times entered. It supports design checks and labels; it is no
//! substitute for a protection coordination and arc flash study by a competent person.
//!
//! Units: kV, kA, mm, ms; energy in J/cm² (and cal/cm² for reports). `lg` is log base 10.

use serde::{Deserialize, Serialize};

/// Joules in one calorie (thermochemical).
pub const J_PER_CAL: f64 = 4.184;
/// The incident energy that defines the arc flash boundary: 1.2 cal/cm².
pub const BOUNDARY_J_CM2: f64 = 1.2 * J_PER_CAL;
/// The statement every result carries.
pub const DISCLAIMER: &str = "Design aid only. Results depend entirely on the bolted fault current and protective device clearing times entered. \
     This is not a substitute for a protection coordination and arc flash study by a competent person, and does not replace the \
     network's or site's safe work procedures.";

/// The calculation method.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Method {
    /// IEEE 1584-2018, with coefficients from the person's own file.
    Ieee1584,
    /// Ralph Lee (1982), open air, theoretical maximum: very conservative.
    Lee,
}

/// The IEEE 1584-2018 electrode configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, schemars::JsonSchema)]
pub enum Electrode {
    /// Vertical conductors in a cubic box.
    #[serde(rename = "VCB")]
    Vcb,
    /// Vertical conductors terminated in an insulating barrier, in a cubic box.
    #[serde(rename = "VCBB")]
    Vcbb,
    /// Horizontal conductors in a cubic box.
    #[serde(rename = "HCB")]
    Hcb,
    /// Vertical conductors in open air.
    #[serde(rename = "VOA")]
    Voa,
    /// Horizontal conductors in open air.
    #[serde(rename = "HOA")]
    Hoa,
}

impl Electrode {
    /// The configuration's short name, as the standard writes it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Vcb => "VCB",
            Self::Vcbb => "VCBB",
            Self::Hcb => "HCB",
            Self::Voa => "VOA",
            Self::Hoa => "HOA",
        }
    }
    /// Whether the conductors are in an enclosure (the box configurations).
    pub fn enclosed(self) -> bool {
        matches!(self, Self::Vcb | Self::Vcbb | Self::Hcb)
    }
    /// Every configuration.
    pub const ALL: [Self; 5] = [Self::Vcb, Self::Vcbb, Self::Hcb, Self::Voa, Self::Hoa];
}

/// Coefficients at the three reference voltages of the model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AtVoltages<const N: usize> {
    /// The 600 V model.
    #[serde(rename = "600", with = "serde_arrays")]
    #[schemars(with = "Vec<f64>")]
    pub v600: [f64; N],
    /// The 2700 V model.
    #[serde(rename = "2700", with = "serde_arrays")]
    #[schemars(with = "Vec<f64>")]
    pub v2700: [f64; N],
    /// The 14300 V model.
    #[serde(rename = "14300", with = "serde_arrays")]
    #[schemars(with = "Vec<f64>")]
    pub v14300: [f64; N],
}

/// The enclosure size correction factor coefficients b1, b2, b3.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EnclosureCoefficients {
    /// For a typical enclosure: CF = b1·EES² + b2·EES + b3.
    pub typical: [f64; 3],
    /// For a shallow enclosure: CF = 1 / (b1·EES² + b2·EES + b3).
    pub shallow: [f64; 3],
    /// The constants A and B of the equivalent width and height equation.
    pub a: f64,
    /// See `a`.
    pub b: f64,
}

/// One electrode configuration's coefficients.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConfigCoefficients {
    /// Intermediate average arcing current, k1 to k10.
    pub arcing_current: AtVoltages<10>,
    /// Arcing current variation correction factor, k1 to k7.
    pub variation: [f64; 7],
    /// Intermediate incident energy (and boundary), k1 to k13.
    pub incident_energy: AtVoltages<13>,
    /// Enclosure size correction (box configurations only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enclosure: Option<EnclosureCoefficients>,
}

/// One PPE band: incident energies up to `max_cal_cm2` take `label`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PpeBand {
    /// The band's upper limit, cal/cm² (the minimum arc rating of the clothing).
    pub max_cal_cm2: f64,
    /// What the band is called on the label.
    pub label: String,
}

/// The person's coefficient file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Coefficients {
    /// Where the values came from (standard, edition, who transcribed and checked them).
    #[serde(default)]
    pub source: String,
    /// Per configuration ("VCB", "VCBB", "HCB", "VOA", "HOA").
    pub configs: std::collections::BTreeMap<Electrode, ConfigCoefficients>,
    /// The PPE bands, lowest first; absent: [`default_ppe_bands`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ppe_bands: Option<Vec<PpeBand>>,
}

/// Fixed-size arrays in serde (only for the const-generic `AtVoltages`).
mod serde_arrays {
    use serde::de::Error as _;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer, const N: usize>(v: &[f64; N], s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(v.iter())
    }
    pub fn deserialize<'de, D: Deserializer<'de>, const N: usize>(d: D) -> Result<[f64; N], D::Error> {
        let v = Vec::<f64>::deserialize(d)?;
        let len = v.len();
        v.try_into().map_err(|_| D::Error::custom(format!("expected {N} coefficients, found {len}")))
    }
}

/// The default PPE bands: 4, 8, 25 and 40 cal/cm² minimum arc ratings, the categories most
/// Australian network and site procedures (ENA NENS 09 based) and NFPA 70E use. Above 40 cal/cm²
/// no band applies: work is not done live. Override them in the coefficient file to match the
/// procedure that governs the site.
pub fn default_ppe_bands() -> Vec<PpeBand> {
    [
        (4.0, "PPE category 1 (min. arc rating 4 cal/cm²)"),
        (8.0, "PPE category 2 (min. arc rating 8 cal/cm²)"),
        (25.0, "PPE category 3 (min. arc rating 25 cal/cm²)"),
        (40.0, "PPE category 4 (min. arc rating 40 cal/cm²)"),
    ]
    .into_iter()
    .map(|(max_cal_cm2, label)| PpeBand { max_cal_cm2, label: label.to_string() })
    .collect()
}

/// The enclosure's inside dimensions, mm.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Enclosure {
    /// Inside width, mm.
    pub width_mm: f64,
    /// Inside height, mm.
    pub height_mm: f64,
    /// Inside depth, mm.
    pub depth_mm: f64,
}

/// What a calculation needs.
#[derive(Debug, Clone, PartialEq)]
pub struct Inputs {
    /// The method.
    pub method: Method,
    /// Open-circuit (nominal line-to-line) voltage, kV.
    pub voltage_kv: f64,
    /// Three-phase bolted fault current, kA rms symmetrical.
    pub bolted_fault_ka: f64,
    /// Gap between conductors, mm (IEEE 1584 only).
    pub gap_mm: f64,
    /// Working distance, mm.
    pub working_distance_mm: f64,
    /// Protective device clearing time at the full arcing current, ms.
    pub clearing_time_ms: f64,
    /// Clearing time at the reduced arcing current, ms (IEEE 1584 only; absent: the same time).
    pub reduced_clearing_time_ms: Option<f64>,
    /// Electrode configuration (IEEE 1584 only).
    pub electrode: Electrode,
    /// Enclosure inside dimensions (box configurations).
    pub enclosure: Option<Enclosure>,
}

/// One case's results (full or reduced arcing current).
#[derive(Debug, Clone, PartialEq, Serialize, schemars::JsonSchema)]
pub struct Case {
    /// The arcing current, kA (Lee: the bolted fault current).
    pub arcing_current_ka: f64,
    /// The clearing time used, ms.
    pub clearing_time_ms: f64,
    /// Incident energy at the working distance, J/cm².
    pub incident_energy_j_cm2: f64,
    /// The arc flash boundary, mm.
    pub arc_flash_boundary_mm: f64,
}

/// A calculation's results.
#[derive(Debug, Clone, PartialEq, Serialize, schemars::JsonSchema)]
pub struct Results {
    /// The method used.
    pub method: Method,
    /// The full arcing current case.
    pub full: Case,
    /// The reduced arcing current case (IEEE 1584 only).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reduced: Option<Case>,
    /// Which case governs: "full" or "reduced".
    pub governing: String,
    /// The governing incident energy, J/cm².
    pub incident_energy_j_cm2: f64,
    /// The governing incident energy, cal/cm².
    pub incident_energy_cal_cm2: f64,
    /// The governing arc flash boundary, mm.
    pub arc_flash_boundary_mm: f64,
    /// The arcing current variation correction factor (IEEE 1584 only).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variation_factor: Option<f64>,
    /// The enclosure size correction factor (IEEE 1584 box configurations only).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enclosure_correction: Option<f64>,
    /// The equivalent enclosure size, mm (IEEE 1584 box configurations only).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub equivalent_enclosure_size_mm: Option<f64>,
    /// Whether the enclosure counted as shallow.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shallow_enclosure: Option<bool>,
    /// The PPE band the governing energy falls in, or why none does.
    pub ppe: String,
    /// Whether live work is possible at all with a listed band.
    pub ppe_band_found: bool,
    /// Things the person should know about this result.
    pub warnings: Vec<String>,
    /// The coefficient file's `source`, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub coefficient_source: Option<String>,
    /// [`DISCLAIMER`].
    pub disclaimer: String,
}

type Calc<T> = Result<T, String>;

fn finite_positive(name: &str, v: f64) -> Calc<f64> {
    if v.is_finite() && v > 0.0 { Ok(v) } else { Err(format!("{name} must be a finite number above 0, got {v}")) }
}

fn finite(name: &str, v: f64) -> Calc<f64> {
    if v.is_finite() { Ok(v) } else { Err(format!("{name} came out as {v}: check the inputs and the coefficient file")) }
}

/// Check a coefficient file: every number finite, every box configuration with its enclosure
/// coefficients, PPE bands ascending.
pub fn check_coefficients(c: &Coefficients) -> Calc<()> {
    for (e, k) in &c.configs {
        let all = k
            .arcing_current
            .v600
            .iter()
            .chain(&k.arcing_current.v2700)
            .chain(&k.arcing_current.v14300)
            .chain(&k.variation)
            .chain(&k.incident_energy.v600)
            .chain(&k.incident_energy.v2700)
            .chain(&k.incident_energy.v14300);
        if all.clone().any(|v| !v.is_finite()) {
            return Err(format!("{}: every coefficient must be a finite number", e.name()));
        }
        for k12 in [k.incident_energy.v600[11], k.incident_energy.v2700[11], k.incident_energy.v14300[11]] {
            if k12 == 0.0 {
                return Err(format!("{}: incident energy k12 is 0, so no boundary can be found (is the table filled in?)", e.name()));
            }
        }
        match (&k.enclosure, e.enclosed()) {
            (None, true) => return Err(format!("{}: a box configuration needs its enclosure coefficients", e.name())),
            (Some(enc), _) => {
                if enc.typical.iter().chain(&enc.shallow).chain([&enc.a, &enc.b]).any(|v| !v.is_finite()) || enc.b == 0.0 {
                    return Err(format!("{}: enclosure coefficients must be finite and B must not be 0", e.name()));
                }
            }
            (None, false) => {}
        }
    }
    if let Some(bands) = &c.ppe_bands {
        check_bands(bands)?;
    }
    Ok(())
}

fn check_bands(bands: &[PpeBand]) -> Calc<()> {
    if bands.len() > 32 {
        return Err("at most 32 PPE bands".into());
    }
    let mut last = 0.0;
    for b in bands {
        if !(b.max_cal_cm2.is_finite() && b.max_cal_cm2 > last) {
            return Err("PPE bands must have finite, increasing limits above 0".into());
        }
        last = b.max_cal_cm2;
    }
    Ok(())
}

/// The PPE band for an incident energy in cal/cm²: its label and whether one applies.
pub fn ppe_band(cal_cm2: f64, bands: &[PpeBand]) -> (String, bool) {
    if cal_cm2 < 1.2 {
        return ("Below 1.2 cal/cm²: no arc rated PPE required by incident energy (site minimum PPE still applies)".into(), true);
    }
    match bands.iter().find(|b| cal_cm2 <= b.max_cal_cm2) {
        Some(b) => (b.label.clone(), true),
        None => ("Above the highest PPE band: no live work. De-energise, or reduce the incident energy (faster protection, arc flash relay, maintenance mode)".into(), false),
    }
}

fn lg(v: f64) -> f64 {
    v.log10()
}

/// Intermediate average arcing current at one reference voltage, kA.
fn arcing_at(k: &[f64; 10], ibf: f64, g: f64) -> f64 {
    let poly = k[3] * ibf.powi(6) + k[4] * ibf.powi(5) + k[5] * ibf.powi(4) + k[6] * ibf.powi(3) + k[7] * ibf.powi(2) + k[8] * ibf + k[9];
    10f64.powf(k[0] + k[1] * lg(ibf) + k[2] * lg(g)) * poly
}

/// The interpolation the standard uses between the 600 V, 2700 V and 14300 V values, for
/// 0.6 kV < voc ≤ 15 kV.
fn interpolate(voc: f64, x600: f64, x2700: f64, x14300: f64) -> f64 {
    let x1 = (x2700 - x600) / 2.1 * (voc - 2.7) + x2700;
    let x2 = (x14300 - x2700) / 11.6 * (voc - 14.3) + x14300;
    if voc > 2.7 { x2 } else { x1 * (2.7 - voc) / 2.1 + x2 * (voc - 0.6) / 2.1 }
}

/// Final arcing current at or below 600 V from the 600 V value.
fn arcing_low_voltage(voc: f64, iarc600: f64, ibf: f64) -> f64 {
    let inner = (0.6 / voc).powi(2) * (1.0 / iarc600.powi(2) - (0.36 - voc.powi(2)) / (0.36 * ibf.powi(2)));
    1.0 / inner.sqrt()
}

/// The exponent shared by the incident energy and the boundary at one reference voltage,
/// without the k12·lg D term.
fn energy_exponent(k: &[f64; 13], g: f64, ibf: f64, iarc_ref: f64, iarc: f64, cf: f64) -> f64 {
    let poly =
        k[3] * ibf.powi(7) + k[4] * ibf.powi(6) + k[5] * ibf.powi(5) + k[6] * ibf.powi(4) + k[7] * ibf.powi(3) + k[8] * ibf.powi(2) + k[9] * ibf;
    k[0] + k[1] * lg(g) + k[2] * iarc_ref / poly + k[10] * lg(ibf) + k[12] * lg(iarc) + lg(1.0 / cf)
}

fn energy_at(k: &[f64; 13], t: f64, g: f64, ibf: f64, d: f64, iarc_ref: f64, iarc: f64, cf: f64) -> f64 {
    12.552 / 50.0 * t * 10f64.powf(energy_exponent(k, g, ibf, iarc_ref, iarc, cf) + k[11] * lg(d))
}

fn boundary_at(k: &[f64; 13], t: f64, g: f64, ibf: f64, iarc_ref: f64, iarc: f64, cf: f64) -> f64 {
    10f64.powf((energy_exponent(k, g, ibf, iarc_ref, iarc, cf) - lg(20.0 / t)) / -k[11])
}

/// The enclosure size correction: (factor, equivalent size in mm, shallow).
fn enclosure_correction(e: Electrode, enc: &EnclosureCoefficients, size: Enclosure, voc: f64, warnings: &mut Vec<String>) -> (f64, f64, bool) {
    const MM_PER_IN: f64 = 25.4;
    let shallow = voc < 0.6 && size.width_mm < 508.0 && size.height_mm < 508.0 && size.depth_mm <= 203.2;
    // A dimension by the equation, in inches.
    let by_equation = |dim: f64| (660.4 + (dim.min(1244.6) - 660.4) * ((voc + enc.a) / enc.b)) / MM_PER_IN;
    let small = |dim: f64| if voc <= 0.6 && shallow { dim / MM_PER_IN } else { 20.0 };
    let width = if size.width_mm < 508.0 {
        small(size.width_mm)
    } else if size.width_mm <= 660.4 {
        size.width_mm / MM_PER_IN
    } else {
        by_equation(size.width_mm)
    };
    let height = if size.height_mm < 508.0 {
        small(size.height_mm)
    } else if e == Electrode::Vcb {
        size.height_mm.min(1244.6) / MM_PER_IN
    } else if size.height_mm <= 660.4 {
        size.height_mm / MM_PER_IN
    } else {
        by_equation(size.height_mm)
    };
    if size.width_mm > 1244.6 || size.height_mm > 1244.6 {
        warnings.push("An enclosure dimension is above 1244.6 mm, the model's limit: 1244.6 mm was used for it".into());
    }
    let ees = (width + height) / 2.0;
    let [b1, b2, b3] = if shallow { enc.shallow } else { enc.typical };
    let poly = b1 * ees.powi(2) + b2 * ees + b3;
    let cf = if shallow { 1.0 / poly } else { poly };
    (cf, ees * MM_PER_IN, shallow)
}

/// The IEEE 1584-2018 model's range checks: hard limits refuse, soft ones warn.
fn check_ieee_range(i: &Inputs, warnings: &mut Vec<String>) -> Calc<()> {
    let voc = i.voltage_kv;
    if !(0.208..=15.0).contains(&voc) {
        return Err(format!("IEEE 1584-2018 covers 0.208 kV to 15 kV; {voc} kV is outside it (use the Lee method above 15 kV)"));
    }
    let (ibf_range, gap_range) = if voc <= 0.6 { ((0.5, 106.0), (6.35, 76.2)) } else { ((0.2, 65.0), (19.05, 254.0)) };
    if !(ibf_range.0..=ibf_range.1).contains(&i.bolted_fault_ka) {
        return Err(format!("At {voc} kV IEEE 1584-2018 covers bolted fault currents of {} kA to {} kA", ibf_range.0, ibf_range.1));
    }
    if !(gap_range.0..=gap_range.1).contains(&i.gap_mm) {
        return Err(format!("At {voc} kV IEEE 1584-2018 covers conductor gaps of {} mm to {} mm", gap_range.0, gap_range.1));
    }
    if i.working_distance_mm < 305.0 {
        return Err("IEEE 1584-2018 needs a working distance of at least 305 mm".into());
    }
    if let Some(e) = i.enclosure
        && i.electrode.enclosed()
        && e.width_mm < 4.0 * i.gap_mm
    {
        warnings.push("The enclosure is narrower than four times the conductor gap, below the model's tested range".into());
    }
    Ok(())
}

/// Run the calculation.
pub fn calculate(i: &Inputs, coefficients: Option<&Coefficients>) -> Calc<Results> {
    let voc = finite_positive("voltage", i.voltage_kv)?;
    let ibf = finite_positive("bolted fault current", i.bolted_fault_ka)?;
    let d = finite_positive("working distance", i.working_distance_mm)?;
    let t = finite_positive("clearing time", i.clearing_time_ms)?;
    if t > 2000.0 {
        return Err("Clearing time above 2000 ms: IEEE 1584 suggests 2 s as a practical maximum; enter the real time, at most 2000 ms".into());
    }
    let t_reduced = match i.reduced_clearing_time_ms {
        Some(v) => finite_positive("reduced current clearing time", v)?.min(2000.0),
        None => t,
    };
    let bands = coefficients.and_then(|c| c.ppe_bands.clone()).unwrap_or_else(default_ppe_bands);
    check_bands(&bands)?;
    let mut warnings = Vec::new();
    let mut results = match i.method {
        Method::Lee => lee(voc, ibf, d, t, &mut warnings)?,
        Method::Ieee1584 => {
            let c = coefficients
                .ok_or("IEEE 1584-2018 needs a coefficient file: load the tables from your copy of the standard, or use the Lee method")?;
            check_coefficients(c)?;
            let g = finite_positive("conductor gap", i.gap_mm)?;
            check_ieee_range(i, &mut warnings)?;
            ieee1584(i, c, voc, ibf, g, d, t, t_reduced, &mut warnings)?
        }
    };
    let cal = results.incident_energy_j_cm2 / J_PER_CAL;
    let (ppe, found) = ppe_band(cal, &bands);
    results.incident_energy_cal_cm2 = cal;
    results.ppe = ppe;
    results.ppe_band_found = found;
    results.coefficient_source = coefficients.map(|c| c.source.clone()).filter(|s| !s.is_empty());
    results.warnings.extend(warnings);
    Ok(results)
}

fn empty_results(method: Method, full: Case) -> Results {
    Results {
        method,
        incident_energy_j_cm2: full.incident_energy_j_cm2,
        arc_flash_boundary_mm: full.arc_flash_boundary_mm,
        full,
        reduced: None,
        governing: "full".into(),
        incident_energy_cal_cm2: 0.0,
        variation_factor: None,
        enclosure_correction: None,
        equivalent_enclosure_size_mm: None,
        shallow_enclosure: None,
        ppe: String::new(),
        ppe_band_found: false,
        warnings: Vec::new(),
        coefficient_source: None,
        disclaimer: DISCLAIMER.into(),
    }
}

/// Lee (1982): E [cal/cm²] = 2.142·10⁶ · V [kV] · Ibf [kA] · t [s] / D² [mm²].
fn lee(voc: f64, ibf: f64, d: f64, t_ms: f64, warnings: &mut Vec<String>) -> Calc<Results> {
    let k = 2.142e6 * voc * ibf * (t_ms / 1000.0);
    let e_cal = k / d.powi(2);
    let afb = (k / 1.2).sqrt();
    warnings.push("Lee method: theoretical maximum power in open air. It is very conservative below 15 kV and ignores the electrode configuration and enclosure".into());
    let full = Case {
        arcing_current_ka: ibf,
        clearing_time_ms: t_ms,
        incident_energy_j_cm2: finite("incident energy", e_cal * J_PER_CAL)?,
        arc_flash_boundary_mm: finite("arc flash boundary", afb)?,
    };
    Ok(empty_results(Method::Lee, full))
}

#[allow(clippy::too_many_arguments)]
fn ieee1584(i: &Inputs, c: &Coefficients, voc: f64, ibf: f64, g: f64, d: f64, t: f64, t_reduced: f64, warnings: &mut Vec<String>) -> Calc<Results> {
    let k = c.configs.get(&i.electrode).ok_or_else(|| format!("The coefficient file has no {} configuration", i.electrode.name()))?;
    // Arcing currents at the reference voltages.
    let ia = [arcing_at(&k.arcing_current.v600, ibf, g), arcing_at(&k.arcing_current.v2700, ibf, g), arcing_at(&k.arcing_current.v14300, ibf, g)];
    for v in ia {
        finite_positive("an intermediate arcing current (check the coefficient file)", v)?;
    }
    let final_arc = |ia: [f64; 3]| if voc <= 0.6 { arcing_low_voltage(voc, ia[0], ibf) } else { interpolate(voc, ia[0], ia[1], ia[2]) };
    let iarc = finite_positive("arcing current", final_arc(ia))?;
    let kv = &k.variation;
    let varcf = kv[0] * voc.powi(6) + kv[1] * voc.powi(5) + kv[2] * voc.powi(4) + kv[3] * voc.powi(3) + kv[4] * voc.powi(2) + kv[5] * voc + kv[6];
    let reduce = 1.0 - 0.5 * varcf;
    if !(reduce.is_finite() && reduce > 0.0 && reduce <= 1.0) {
        return Err(format!("The arcing current variation factor came out as {varcf}, outside 0 to 2: check the variation coefficients"));
    }
    // Enclosure correction.
    let (cf, ees, shallow) = match (i.electrode.enclosed(), &k.enclosure, i.enclosure) {
        (true, Some(enc), Some(size)) => {
            let size = Enclosure {
                width_mm: finite_positive("enclosure width", size.width_mm)?,
                height_mm: finite_positive("enclosure height", size.height_mm)?,
                depth_mm: finite_positive("enclosure depth", size.depth_mm)?,
            };
            let (cf, ees, shallow) = enclosure_correction(i.electrode, enc, size, voc, warnings);
            (finite_positive("enclosure size correction factor", cf)?, Some(ees), Some(shallow))
        }
        (true, _, None) => return Err(format!("{} is a box configuration: give the enclosure's inside width, height and depth", i.electrode.name())),
        _ => (1.0, None, None),
    };
    let ke = &k.incident_energy;
    let case = |ia: [f64; 3], iarc: f64, t: f64| -> Calc<Case> {
        let (e, afb) = if voc <= 0.6 {
            (energy_at(&ke.v600, t, g, ibf, d, iarc, iarc, cf), boundary_at(&ke.v600, t, g, ibf, iarc, iarc, cf))
        } else {
            let e = [
                energy_at(&ke.v600, t, g, ibf, d, ia[0], ia[0], cf),
                energy_at(&ke.v2700, t, g, ibf, d, ia[0], ia[1], cf),
                energy_at(&ke.v14300, t, g, ibf, d, ia[0], ia[2], cf),
            ];
            let b = [
                boundary_at(&ke.v600, t, g, ibf, ia[0], ia[0], cf),
                boundary_at(&ke.v2700, t, g, ibf, ia[0], ia[1], cf),
                boundary_at(&ke.v14300, t, g, ibf, ia[0], ia[2], cf),
            ];
            (interpolate(voc, e[0], e[1], e[2]), interpolate(voc, b[0], b[1], b[2]))
        };
        Ok(Case {
            arcing_current_ka: iarc,
            clearing_time_ms: t,
            incident_energy_j_cm2: finite("incident energy", e)?.max(0.0),
            arc_flash_boundary_mm: finite("arc flash boundary", afb)?.max(0.0),
        })
    };
    let full = case(ia, iarc, t)?;
    let ia_min = ia.map(|v| v * reduce);
    let iarc_min = finite_positive("reduced arcing current", final_arc(ia_min))?;
    let reduced = case(ia_min, iarc_min, t_reduced)?;
    if i.reduced_clearing_time_ms.is_none() {
        warnings.push(format!(
            "No clearing time was given for the reduced arcing current ({iarc_min:.3} kA): the full current's time was used. Check the protective device curve at the reduced current, which may clear much slower"
        ));
    }
    let reduced_governs = reduced.incident_energy_j_cm2 > full.incident_energy_j_cm2;
    let gov = if reduced_governs { &reduced } else { &full };
    let mut r = empty_results(Method::Ieee1584, full.clone());
    r.incident_energy_j_cm2 = gov.incident_energy_j_cm2;
    r.arc_flash_boundary_mm = gov.arc_flash_boundary_mm.max(full.arc_flash_boundary_mm).max(reduced.arc_flash_boundary_mm);
    r.governing = if reduced_governs { "reduced" } else { "full" }.into();
    r.reduced = Some(reduced);
    r.variation_factor = Some(varcf);
    r.enclosure_correction = ees.map(|_| cf);
    r.equivalent_enclosure_size_mm = ees;
    r.shallow_enclosure = shallow;
    if voc <= 0.24 && ibf < 2.0 {
        warnings.push("240 V or less with a bolted fault below 2 kA: IEEE 1584-2018 notes a sustained arc is possible but less likely. The calculated energy is still reported".into());
    }
    Ok(r)
}

/// A plain text calculation sheet: every input, every result, the PPE band, the warnings, the
/// coefficient file's source and the disclaimer, for a design report or a label request.
pub fn calc_sheet(i: &Inputs, r: &Results) -> String {
    use std::fmt::Write as _;
    let mut s = String::new();
    let method = match r.method {
        Method::Ieee1584 => "IEEE 1584-2018",
        Method::Lee => "Lee (1982), open air",
    };
    let _ = writeln!(s, "ARC FLASH INCIDENT ENERGY AND BOUNDARY (design aid)");
    let _ = writeln!(s, "Method: {method}");
    if let Some(src) = &r.coefficient_source {
        let _ = writeln!(s, "Coefficients: {src}");
    }
    let _ = writeln!(s, "\nINPUTS");
    let _ = writeln!(s, "  System voltage            {:.3} kV", i.voltage_kv);
    let _ = writeln!(s, "  Bolted fault current      {:.2} kA", i.bolted_fault_ka);
    if r.method == Method::Ieee1584 {
        let _ = writeln!(s, "  Electrode configuration   {}", i.electrode.name());
        let _ = writeln!(s, "  Conductor gap             {:.1} mm", i.gap_mm);
    }
    let _ = writeln!(s, "  Working distance          {:.0} mm", i.working_distance_mm);
    let _ = writeln!(s, "  Clearing time (full)      {:.1} ms", i.clearing_time_ms);
    if r.method == Method::Ieee1584 {
        match i.reduced_clearing_time_ms {
            Some(t) => {
                let _ = writeln!(s, "  Clearing time (reduced)   {t:.1} ms");
            }
            None => {
                let _ = writeln!(s, "  Clearing time (reduced)   not given: full time used");
            }
        }
        if let (Some(e), true) = (i.enclosure, i.electrode.enclosed()) {
            let _ = writeln!(s, "  Enclosure (inside) WxHxD  {:.0} x {:.0} x {:.0} mm", e.width_mm, e.height_mm, e.depth_mm);
        }
    }
    let _ = writeln!(s, "\nRESULTS");
    let case = |s: &mut String, name: &str, c: &Case| {
        let _ = writeln!(
            s,
            "  {name:<9} Iarc {:.3} kA, t {:.1} ms, E {:.2} J/cm2 ({:.2} cal/cm2), AFB {:.0} mm",
            c.arcing_current_ka,
            c.clearing_time_ms,
            c.incident_energy_j_cm2,
            c.incident_energy_j_cm2 / J_PER_CAL,
            c.arc_flash_boundary_mm
        );
    };
    case(&mut s, "Full", &r.full);
    if let Some(c) = &r.reduced {
        case(&mut s, "Reduced", c);
    }
    if let Some(v) = r.variation_factor {
        let _ = writeln!(s, "  Variation factor VarCf    {v:.4}");
    }
    if let (Some(cf), Some(ees)) = (r.enclosure_correction, r.equivalent_enclosure_size_mm) {
        let shallow = if r.shallow_enclosure == Some(true) { "shallow" } else { "typical" };
        let _ = writeln!(s, "  Enclosure correction CF   {cf:.4} (EES {ees:.1} mm, {shallow})");
    }
    let _ = writeln!(s, "  Governing case            {}", r.governing);
    let _ = writeln!(
        s,
        "  Incident energy           {:.2} J/cm2 = {:.2} cal/cm2 at {:.0} mm",
        r.incident_energy_j_cm2, r.incident_energy_cal_cm2, i.working_distance_mm
    );
    let _ = writeln!(s, "  Arc flash boundary        {:.0} mm", r.arc_flash_boundary_mm);
    let _ = writeln!(s, "  PPE                       {}", r.ppe);
    if !r.warnings.is_empty() {
        let _ = writeln!(s, "\nWARNINGS");
        for w in &r.warnings {
            let _ = writeln!(s, "  - {w}");
        }
    }
    let _ = writeln!(s, "\n{}", r.disclaimer);
    s
}

#[cfg(test)]
#[path = "arc_flash_tests.rs"]
mod tests;
