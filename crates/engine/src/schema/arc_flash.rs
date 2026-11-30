//! The contract for `electrical.arc_flash` (`cmd/arc_flash.rs`). The result type is
//! [`crate::arc_flash::Results`].

use schemars::JsonSchema;
use serde::Deserialize;

use crate::arc_flash::{Coefficients, Electrode, Enclosure, Method};

/// Arc flash incident energy and boundary at a working distance, a design aid (IEEE 1584-2018
/// with the person's own coefficient file, or the Lee method). Reads only: changes nothing.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ArcFlashParams {
    /// `ieee1584` (default; needs `coefficients` or `coefficients_file`) or `lee`.
    #[serde(default)]
    pub method: Option<Method>,
    /// Nominal line-to-line system voltage, kV (IEEE 1584: 0.208 to 15).
    pub voltage_kv: f64,
    /// Three-phase bolted fault current at the equipment, kA.
    pub bolted_fault_ka: f64,
    /// Gap between conductors, mm (IEEE 1584).
    #[serde(default)]
    pub gap_mm: Option<f64>,
    /// Working distance from the arc to the person's face and chest, mm.
    pub working_distance_mm: f64,
    /// Protective device clearing time at the full arcing current, ms.
    pub clearing_time_ms: f64,
    /// Clearing time at the reduced arcing current, ms (absent: the same time, with a warning).
    #[serde(default)]
    pub reduced_clearing_time_ms: Option<f64>,
    /// Electrode configuration: VCB (default), VCBB, HCB, VOA or HOA.
    #[serde(default)]
    pub electrode: Option<Electrode>,
    /// The enclosure's inside dimensions (box configurations). Or give `body`.
    #[serde(default)]
    pub enclosure: Option<Enclosure>,
    /// A body whose bounding box is the enclosure (x: width, z: height, y: depth).
    #[serde(default)]
    pub body: Option<String>,
    /// With `body`: wall thickness taken off each side to get inside dimensions, mm.
    #[serde(default)]
    pub wall_thickness_mm: Option<f64>,
    /// The IEEE 1584-2018 coefficients, inline.
    #[serde(default)]
    pub coefficients: Option<Coefficients>,
    /// A JSON file holding the coefficients (the layout of
    /// docs/arc-flash/ieee1584-coefficients.template.json).
    #[serde(default)]
    pub coefficients_file: Option<String>,
}
