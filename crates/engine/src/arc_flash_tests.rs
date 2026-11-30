//! Tests for the arc flash calculation. The IEEE 1584-2018 tables are not in SolidCraft, so these
//! use a synthetic coefficient set chosen so that every result has a closed form:
//! - arcing current: k2 = 1, k10 = 0.8 / 0.9 / 0.95, the rest 0, so Iarc_V = k10·Ibf;
//! - variation: k7 = 0.2, so the reduced currents are 0.9 times the full ones;
//! - incident energy: k1 = 5, k10 = 1, k12 = −2, k13 = 1, the rest 0, so
//!   E = 12.552/50 · T · 10⁵ · Iarc / (D² · CF) and AFB = √(10⁵ · Iarc · T / (20 · CF)).
//!
//! Checking the real model against the standard's own worked examples is the job of the test
//! procedure in `docs/arc-flash/test-procedure.md`, with the person's coefficient file.

use super::*;
use std::collections::BTreeMap;

fn synthetic() -> Coefficients {
    let arc = |k10: f64| {
        let mut k = [0.0; 10];
        k[1] = 1.0;
        k[9] = k10;
        k
    };
    let mut ke = [0.0; 13];
    ke[0] = 5.0;
    ke[9] = 1.0;
    ke[11] = -2.0;
    ke[12] = 1.0;
    let mut variation = [0.0; 7];
    variation[6] = 0.2;
    let config = |enclosed: bool| ConfigCoefficients {
        arcing_current: AtVoltages { v600: arc(0.8), v2700: arc(0.9), v14300: arc(0.95) },
        variation,
        incident_energy: AtVoltages { v600: ke, v2700: ke, v14300: ke },
        enclosure: enclosed.then_some(EnclosureCoefficients { typical: [0.0, 0.05, 0.0], shallow: [0.0, 0.05, 0.0], a: 4.0, b: 20.0 }),
    };
    let configs: BTreeMap<_, _> = Electrode::ALL.into_iter().map(|e| (e, config(e.enclosed()))).collect();
    Coefficients { source: "synthetic test set".into(), configs, ppe_bands: None }
}

fn inputs(voltage_kv: f64, electrode: Electrode) -> Inputs {
    Inputs {
        method: Method::Ieee1584,
        voltage_kv,
        bolted_fault_ka: 20.0,
        gap_mm: if voltage_kv <= 0.6 { 32.0 } else { 104.0 },
        working_distance_mm: 600.0,
        clearing_time_ms: 100.0,
        reduced_clearing_time_ms: Some(100.0),
        electrode,
        enclosure: None,
    }
}

fn close(a: f64, b: f64, rel: f64) -> bool {
    (a - b).abs() <= rel * b.abs().max(1e-12)
}

#[test]
fn low_voltage_arcing_current_follows_the_below_600_v_equation() {
    let r = calculate(&inputs(0.415, Electrode::Voa), Some(&synthetic())).unwrap();
    let (v, ibf, ia600) = (0.415_f64, 20.0_f64, 16.0_f64);
    let expected = 1.0 / ((0.6 / v).powi(2) * (1.0 / ia600.powi(2) - (0.36 - v * v) / (0.36 * ibf * ibf))).sqrt();
    assert!(close(r.full.arcing_current_ka, expected, 1e-12), "{} vs {expected}", r.full.arcing_current_ka);
    // Lower than the 600 V value, as a lower voltage sustains a weaker arc.
    assert!(r.full.arcing_current_ka < ia600);
    // At exactly 600 V the equation gives the 600 V value back.
    let r600 = calculate(&inputs(0.6, Electrode::Voa), Some(&synthetic())).unwrap();
    assert!(close(r600.full.arcing_current_ka, ia600, 1e-12));
}

#[test]
fn incident_energy_and_boundary_match_the_closed_form() {
    let r = calculate(&inputs(0.415, Electrode::Voa), Some(&synthetic())).unwrap();
    let iarc = r.full.arcing_current_ka;
    let e = 12.552 / 50.0 * 100.0 * 1e5 * iarc / 600.0_f64.powi(2);
    let afb = (1e5 * iarc * 100.0 / 20.0).sqrt();
    assert!(close(r.full.incident_energy_j_cm2, e, 1e-12));
    assert!(close(r.full.arc_flash_boundary_mm, afb, 1e-12));
    assert!(close(r.incident_energy_cal_cm2, r.incident_energy_j_cm2 / 4.184, 1e-12));
}

#[test]
fn the_boundary_is_where_the_energy_is_1_2_cal_per_cm2() {
    for (v, e) in [(0.415, Electrode::Voa), (0.69, Electrode::Hoa), (3.3, Electrode::Voa), (11.0, Electrode::Hoa)] {
        let r = calculate(&inputs(v, e), Some(&synthetic())).unwrap();
        let mut at = inputs(v, e);
        at.working_distance_mm = r.full.arc_flash_boundary_mm;
        let there = calculate(&at, Some(&synthetic())).unwrap();
        // The standard's 20/T term puts the boundary at 5.02 J/cm², within 0.5 % of 1.2 cal/cm².
        assert!(close(there.full.incident_energy_j_cm2, BOUNDARY_J_CM2, 0.005), "{v} kV: {}", there.full.incident_energy_j_cm2);
    }
}

#[test]
fn medium_voltage_interpolates_between_the_reference_models() {
    let c = synthetic();
    let at = |v: f64| calculate(&inputs(v, Electrode::Voa), Some(&c)).unwrap().full.arcing_current_ka;
    // Iarc = 0.8, 0.9 and 0.95 times 20 kA at the reference voltages.
    assert!(close(at(2.7), 18.0, 1e-12));
    assert!(close(at(14.3), 19.0, 1e-12));
    // Between 0.6 and 2.7 kV the two straight lines are blended, and the result meets 600 V's.
    assert!(close(at(0.6 + 1e-9), 16.0, 1e-6));
    let below = at(2.7 - 1e-9);
    assert!(close(below, 18.0, 1e-6), "{below}");
    let mid = at(6.6);
    assert!(close(mid, (19.0 - 18.0) / 11.6 * (6.6 - 14.3) + 19.0, 1e-12));
}

#[test]
fn the_reduced_current_governs_when_the_protection_is_slower_there() {
    let mut i = inputs(0.415, Electrode::Voa);
    i.reduced_clearing_time_ms = Some(400.0);
    let r = calculate(&i, Some(&synthetic())).unwrap();
    let reduced = r.reduced.clone().unwrap();
    assert_eq!(r.variation_factor, Some(0.2));
    assert!(reduced.arcing_current_ka < r.full.arcing_current_ka);
    assert_eq!(r.governing, "reduced");
    assert_eq!(r.incident_energy_j_cm2, reduced.incident_energy_j_cm2);
    // Same time at both currents: the full current gives more energy and governs.
    let same = calculate(&inputs(0.415, Electrode::Voa), Some(&synthetic())).unwrap();
    assert_eq!(same.governing, "full");
}

#[test]
fn a_missing_reduced_time_uses_the_full_time_and_warns() {
    let mut i = inputs(0.415, Electrode::Voa);
    i.reduced_clearing_time_ms = None;
    let r = calculate(&i, Some(&synthetic())).unwrap();
    assert_eq!(r.reduced.unwrap().clearing_time_ms, 100.0);
    assert!(r.warnings.iter().any(|w| w.contains("reduced arcing current")));
}

#[test]
fn enclosure_size_correction_uses_the_equivalent_size() {
    let c = synthetic();
    // A 508 mm cube counts as 20 in by 20 in: EES 20 in, CF = 0.05·20 = 1.
    let mut i = inputs(0.415, Electrode::Vcb);
    i.enclosure = Some(Enclosure { width_mm: 508.0, height_mm: 508.0, depth_mm: 508.0 });
    let r = calculate(&i, Some(&c)).unwrap();
    assert!(close(r.equivalent_enclosure_size_mm.unwrap(), 508.0, 1e-12));
    assert!(close(r.enclosure_correction.unwrap(), 1.0, 1e-12));
    assert_eq!(r.shallow_enclosure, Some(false));
    // A smaller deep box still counts as 20 in.
    i.enclosure = Some(Enclosure { width_mm: 400.0, height_mm: 400.0, depth_mm: 300.0 });
    assert!(close(calculate(&i, Some(&c)).unwrap().equivalent_enclosure_size_mm.unwrap(), 508.0, 1e-12));
    // A wide VCB box: the width by the equation, the height as it is.
    i.enclosure = Some(Enclosure { width_mm: 900.0, height_mm: 900.0, depth_mm: 500.0 });
    let r = calculate(&i, Some(&c)).unwrap();
    let width_in = (660.4 + (900.0 - 660.4) * ((0.415 + 4.0) / 20.0)) / 25.4;
    let ees_in = (width_in + 900.0 / 25.4) / 2.0;
    assert!(close(r.equivalent_enclosure_size_mm.unwrap(), ees_in * 25.4, 1e-12));
    assert!(close(r.enclosure_correction.unwrap(), 0.05 * ees_in, 1e-12));
    // HCB adjusts the height by the equation too.
    i.electrode = Electrode::Hcb;
    let r = calculate(&i, Some(&c)).unwrap();
    assert!(close(r.equivalent_enclosure_size_mm.unwrap(), width_in * 25.4, 1e-12));
    // A larger enclosure (CF > 1) lowers the energy.
    let small = {
        let mut s = i.clone();
        s.enclosure = Some(Enclosure { width_mm: 508.0, height_mm: 508.0, depth_mm: 508.0 });
        calculate(&s, Some(&c)).unwrap()
    };
    assert!(r.incident_energy_j_cm2 < small.incident_energy_j_cm2);
}

#[test]
fn a_shallow_low_voltage_box_uses_its_real_size_and_the_inverse_factor() {
    let mut i = inputs(0.415, Electrode::Vcb);
    i.enclosure = Some(Enclosure { width_mm: 300.0, height_mm: 400.0, depth_mm: 150.0 });
    let r = calculate(&i, Some(&synthetic())).unwrap();
    let ees_in = (300.0 / 25.4 + 400.0 / 25.4) / 2.0;
    assert_eq!(r.shallow_enclosure, Some(true));
    assert!(close(r.equivalent_enclosure_size_mm.unwrap(), 350.0, 1e-12));
    assert!(close(r.enclosure_correction.unwrap(), 1.0 / (0.05 * ees_in), 1e-12));
}

#[test]
fn lee_matches_the_hand_calculation() {
    // 415 V, 25 kA, 100 ms, 455 mm: E = 2.142e6 · 0.415 · 25 · 0.1 / 455² = 10.734 cal/cm²,
    // AFB = √(2.142e6 · 0.415 · 25 · 0.1 / 1.2) = 1360.9 mm.
    let i = Inputs { method: Method::Lee, bolted_fault_ka: 25.0, working_distance_mm: 455.0, ..inputs(0.415, Electrode::Voa) };
    let r = calculate(&i, None).unwrap();
    assert!(close(r.incident_energy_cal_cm2, 2_222_325.0 / 207_025.0, 1e-12));
    assert!(close(r.arc_flash_boundary_mm, (2_222_325.0_f64 / 1.2).sqrt(), 1e-12));
    assert!(r.reduced.is_none());
    assert!(r.ppe.contains("category 3"), "{}", r.ppe);
    assert!(r.warnings.iter().any(|w| w.contains("conservative")));
}

#[test]
fn ppe_bands_pick_the_first_band_that_covers_the_energy() {
    let bands = default_ppe_bands();
    assert!(ppe_band(1.0, &bands).0.starts_with("Below 1.2"));
    assert!(ppe_band(4.0, &bands).0.contains("category 1"));
    assert!(ppe_band(4.01, &bands).0.contains("category 2"));
    assert!(ppe_band(40.0, &bands).0.contains("category 4"));
    let (label, found) = ppe_band(40.5, &bands);
    assert!(!found && label.contains("no live work"));
    // A file's own bands replace the defaults.
    let mut c = synthetic();
    c.ppe_bands = Some(vec![PpeBand { max_cal_cm2: 1000.0, label: "Site band A".into() }]);
    let r = calculate(&inputs(0.415, Electrode::Voa), Some(&c)).unwrap();
    assert_eq!(r.ppe, "Site band A");
    c.ppe_bands = Some(vec![PpeBand { max_cal_cm2: 8.0, label: "x".into() }, PpeBand { max_cal_cm2: 4.0, label: "y".into() }]);
    assert!(calculate(&inputs(0.415, Electrode::Voa), Some(&c)).is_err());
}

#[test]
fn refusals_say_what_is_wrong() {
    let c = synthetic();
    let err = |i: &Inputs, c: Option<&Coefficients>| calculate(i, c).unwrap_err();
    assert!(err(&inputs(0.415, Electrode::Voa), None).contains("coefficient file"));
    assert!(err(&inputs(33.0, Electrode::Voa), Some(&c)).contains("Lee"));
    assert!(err(&inputs(0.415, Electrode::Vcb), Some(&c)).contains("inside width"));
    let mut i = inputs(0.415, Electrode::Voa);
    i.working_distance_mm = 200.0;
    assert!(err(&i, Some(&c)).contains("305 mm"));
    i = inputs(0.415, Electrode::Voa);
    i.bolted_fault_ka = f64::NAN;
    assert!(err(&i, Some(&c)).contains("finite"));
    i = inputs(0.415, Electrode::Voa);
    i.clearing_time_ms = 5000.0;
    assert!(err(&i, Some(&c)).contains("2000 ms"));
    i = inputs(0.415, Electrode::Voa);
    i.gap_mm = 200.0;
    assert!(err(&i, Some(&c)).contains("gap"));
    let mut missing = c.clone();
    missing.configs.remove(&Electrode::Hoa);
    assert!(err(&inputs(0.415, Electrode::Hoa), Some(&missing)).contains("no HOA"));
}

#[test]
fn coefficient_files_are_read_strictly() {
    let json = serde_json::to_value(synthetic()).unwrap();
    let back: Coefficients = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(back, synthetic());
    let mut short = json;
    short["configs"]["VCB"]["arcing_current"]["600"] = serde_json::json!([1.0, 2.0]);
    let e = serde_json::from_value::<Coefficients>(short).unwrap_err().to_string();
    assert!(e.contains("expected 10 coefficients"), "{e}");
}

#[test]
fn the_shipped_template_parses_and_is_refused_until_filled_in() {
    let text = include_str!("../../../docs/arc-flash/ieee1584-coefficients.template.json");
    let c: Coefficients = serde_json::from_str(text).unwrap();
    assert_eq!(c.configs.len(), 5);
    assert!(check_coefficients(&c).unwrap_err().contains("filled in"));
}

#[test]
fn the_calc_sheet_lists_inputs_results_and_the_disclaimer() {
    let mut i = inputs(0.415, Electrode::Vcb);
    i.enclosure = Some(Enclosure { width_mm: 800.0, height_mm: 900.0, depth_mm: 500.0 });
    let r = calculate(&i, Some(&synthetic())).unwrap();
    let sheet = calc_sheet(&i, &r);
    for want in
        ["IEEE 1584-2018", "synthetic test set", "0.415 kV", "VCB", "800 x 900 x 500", "Reduced", "Enclosure correction", &r.ppe, "not a substitute"]
    {
        assert!(sheet.contains(want), "missing {want}:\n{sheet}");
    }
    let lee_inputs = Inputs { method: Method::Lee, ..inputs(11.0, Electrode::Voa) };
    let lee = calculate(&lee_inputs, None).unwrap();
    let sheet = calc_sheet(&lee_inputs, &lee);
    assert!(sheet.contains("Lee") && !sheet.contains("Reduced") && sheet.contains("WARNINGS"));
}
