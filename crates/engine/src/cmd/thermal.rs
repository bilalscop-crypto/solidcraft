//! `thermal.enclosure`: an enclosure temperature-rise estimate (indoor or outdoor), computed by
//! `solidcraft_thermal`. It reads nothing from the design and changes nothing; the toolbar's
//! Enclosure Thermal button opens the panel that edits its parameters.

use serde_json::Value;

use super::CommandSpec;
use crate::params::bad;
use crate::schema::{TypedContract, output_schema_for};
use crate::{Result, Session};

const CONTRACT: TypedContract<solidcraft_thermal::Inputs> = TypedContract::new();

pub static COMMANDS: &[CommandSpec] = &[CommandSpec::new("thermal.enclosure", "Enclosure Thermal", crate::checked!("thermal.enclosure", enclosure))
    .contract(&CONTRACT)
    .output(output_schema_for::<solidcraft_thermal::Results>)
    .at("SOLID", "INSPECT")
    .icon("render_sun")
    .noundo()
    .doc_only()
    .read_only()
    .any_part()
    .params(
        "height_mm, width_mm, depth_mm (default 2000 × 800 × 600); installation?: free_standing|wall_mounted|end_of_suite|\
         end_of_suite_wall|middle_of_suite|middle_of_suite_wall|middle_of_suite_wall_roof_covered (IEC TR 60890 types 1–7); \
         material?: painted_steel|stainless_steel|aluminium|polyester|double_wall|custom, k_custom?: W/m²K; loads?: [{name, quantity, \
         loss_w, utilisation 0–1, current_dependent}]; environment?: {t_max, t_avg24, t_min, rh_percent, altitude_m, t_internal_limit, \
         heater_setpoint, condensation_margin_k, idle_loss_w}; solar?: {outdoor, latitude_deg, day_of_year, front_bearing_deg, \
         absorptance, shield_transmission, clear_sky_scale, ground_albedo, h_outside}; distribution_c?: 1–2 (default 1.3) → effective \
         area, k·Ae, losses, solar gain at the worst hour, mean/top/bottom internal temperature, pass, excess heat, filter fan m³/h, heat \
         exchanger W/K, cooling unit W, heater W, faces, hourly design day, warnings, notes. A design estimate; changes nothing",
    )];

fn enclosure(_s: &mut Session, p: &Value) -> Result<Value> {
    solidcraft_thermal::calculate_json(p).map_err(|e| bad("thermal.enclosure", e))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::Session;

    #[test]
    fn enclosure_runs_with_defaults_checks_input_and_changes_nothing() {
        let mut s = Session::default();
        let before = s.doc.to_json();
        let r = s.execute("thermal.enclosure", &json!({})).unwrap();
        assert!(r["effective_area_m2"].as_f64().unwrap() > 5.0);
        let r = s
            .execute(
                "thermal.enclosure",
                &json!({"height_mm": 2000, "width_mm": 800, "depth_mm": 600,
                    "loads": [{"name": "x", "quantity": 1, "loss_w": 1000, "utilisation": 1}],
                    "environment": {"t_max": 35, "t_internal_limit": 40}}),
            )
            .unwrap();
        assert!((r["conductance_w_k"].as_f64().unwrap() - 31.42).abs() < 0.01);
        assert!((r["fan_m3_h"].as_f64().unwrap() - 522.6).abs() < 0.5);
        assert!(s.execute("thermal.enclosure", &json!({"height_mm": -5})).is_err());
        assert!(s.execute("thermal.enclosure", &json!({"height_mm": "tall"})).is_err());
        assert_eq!(s.doc.to_json(), before);
        assert!(s.undo.is_empty());
    }
}
