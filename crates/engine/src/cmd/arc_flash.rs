//! `electrical.arc_flash`: arc flash incident energy, boundary and PPE band for an enclosure, a
//! design aid. The calculation is `crate::arc_flash`'s; this reads the parameters, the person's
//! coefficient file and, when asked, an enclosure's size from a body's bounding box.

use serde_json::Value;

use super::CommandSpec;
use crate::arc_flash::{self, Coefficients, Electrode, Enclosure, Inputs, Method, Results};
use crate::params::bad;
use crate::schema::arc_flash::ArcFlashParams;
use crate::schema::{TypedContract, output_schema_for};
use crate::{Result, Session};

const CMD: &str = "electrical.arc_flash";
/// The largest coefficient file read.
const MAX_FILE_BYTES: u64 = 1 << 20;

pub static COMMANDS: &[CommandSpec] = &[CommandSpec::new(CMD, "Arc Flash Boundary", crate::checked!("electrical.arc_flash", run))
    .at("SOLID", "INSPECT")
    .icon("inspect")
    .noundo()
    .read_only()
    .any_part()
    .contract(&TypedContract::<ArcFlashParams>::new())
    .output(output_schema_for::<Results>)
    .params(
        "voltage_kv, bolted_fault_ka, working_distance_mm, clearing_time_ms; reduced_clearing_time_ms?; method?: ieee1584 (default)|lee; \
         gap_mm? (IEEE 1584); electrode?: VCB (default)|VCBB|HCB|VOA|HOA; enclosure?: {width_mm, height_mm, depth_mm} (inside) or body?: a body \
         whose bounding box is the enclosure (x width, z height, y depth) with wall_thickness_mm?; coefficients?: the IEEE 1584-2018 tables \
         inline, or coefficients_file?: a JSON file of them (layout: docs/arc-flash/ieee1584-coefficients.template.json; the tables are \
         copyright IEEE and not part of SolidCraft; with neither, the file saved as the default in the settings folder, \
         arc-flash/ieee1584-2018.json, is used when there is one) → method, full and reduced cases {arcing_current_ka, clearing_time_ms, \
         incident_energy_j_cm2, arc_flash_boundary_mm}, governing, incident_energy_j_cm2, incident_energy_cal_cm2, arc_flash_boundary_mm, \
         variation_factor?, enclosure_correction?, equivalent_enclosure_size_mm?, shallow_enclosure?, ppe, ppe_band_found, warnings, \
         coefficient_source?, disclaimer. A design aid: not a substitute for an arc flash study. Changes nothing",
    )];

/// Where the person's own coefficient file is kept as their default: the settings folder's
/// `arc-flash/ieee1584-2018.json`. None in the browser.
pub fn default_coefficients_path() -> Option<std::path::PathBuf> {
    crate::plugin::user_storage::settings_dir().map(|d| d.join("arc-flash").join("ieee1584-2018.json"))
}

/// Read a coefficient file.
pub fn read_coefficients(path: &str) -> std::result::Result<Coefficients, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("can't read the coefficient file `{path}`: {e}"))?;
    if meta.len() > MAX_FILE_BYTES {
        return Err(format!("the coefficient file `{path}` is larger than 1 MiB"));
    }
    let text = std::fs::read_to_string(path).map_err(|e| format!("can't read the coefficient file `{path}`: {e}"))?;
    let c: Coefficients = serde_json::from_str(&text).map_err(|e| format!("the coefficient file `{path}` is not valid: {e}"))?;
    arc_flash::check_coefficients(&c)?;
    Ok(c)
}

fn enclosure_from_body(s: &Session, name: &str, wall: f64) -> Result<Enclosure> {
    if !(wall.is_finite() && wall >= 0.0) {
        return Err(bad(CMD, "wall_thickness_mm must be 0 or more"));
    }
    let st = s.world_state()?;
    let b = st.body(name).ok_or_else(|| bad(CMD, format!("no body `{name}`")))?;
    let bb = b.body.exact_bounds().map_err(|e| bad(CMD, format!("can't measure body `{name}`: {e}")))?;
    let inside = |lo: f64, hi: f64, what: &str| {
        let v = hi - lo - 2.0 * wall;
        if v.is_finite() && v > 0.0 { Ok(v) } else { Err(bad(CMD, format!("body `{name}` has no inside {what} after taking off the walls"))) }
    };
    Ok(Enclosure {
        width_mm: inside(bb.min.x, bb.max.x, "width")?,
        height_mm: inside(bb.min.z, bb.max.z, "height")?,
        depth_mm: inside(bb.min.y, bb.max.y, "depth")?,
    })
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    let p: ArcFlashParams = serde_json::from_value(p.clone()).map_err(|e| bad(CMD, e.to_string()))?;
    let method = p.method.unwrap_or(Method::Ieee1584);
    let coefficients = match (p.coefficients, p.coefficients_file.as_deref()) {
        (Some(_), Some(_)) => return Err(bad(CMD, "give coefficients or coefficients_file, not both")),
        (Some(c), None) => Some(c),
        (None, Some(path)) => Some(read_coefficients(path).map_err(|e| bad(CMD, e))?),
        (None, None) if method == Method::Ieee1584 => match default_coefficients_path().filter(|p| p.is_file()) {
            Some(path) => Some(read_coefficients(&path.to_string_lossy()).map_err(|e| bad(CMD, e))?),
            None => None,
        },
        (None, None) => None,
    };
    let enclosure = match (p.enclosure, p.body.as_deref()) {
        (Some(_), Some(_)) => return Err(bad(CMD, "give enclosure or body, not both")),
        (Some(e), None) => Some(e),
        (None, Some(name)) => Some(enclosure_from_body(s, name, p.wall_thickness_mm.unwrap_or(0.0))?),
        (None, None) => None,
    };
    let inputs = Inputs {
        method,
        voltage_kv: p.voltage_kv,
        bolted_fault_ka: p.bolted_fault_ka,
        gap_mm: p.gap_mm.unwrap_or(f64::NAN),
        working_distance_mm: p.working_distance_mm,
        clearing_time_ms: p.clearing_time_ms,
        reduced_clearing_time_ms: p.reduced_clearing_time_ms,
        electrode: p.electrode.unwrap_or(Electrode::Vcb),
        enclosure,
    };
    let results = arc_flash::calculate(&inputs, coefficients.as_ref()).map_err(|e| bad(CMD, e))?;
    serde_json::to_value(results).map_err(|e| bad(CMD, e.to_string()))
}

#[cfg(test)]
#[path = "arc_flash_tests.rs"]
mod tests;
