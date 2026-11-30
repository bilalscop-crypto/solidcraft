//! `electrical.arc_flash` through the engine: parameters, the coefficient file and the enclosure
//! taken from a body. The calculation itself is tested in `src/arc_flash_tests.rs`.

use serde_json::{Value, json};

use crate::Session;

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    match s.execute(id, &p) {
        Ok(v) => v,
        Err(e) => panic!("{id} {p}: {e}"),
    }
}

fn lee() -> Value {
    json!({"method": "lee", "voltage_kv": 0.415, "bolted_fault_ka": 25, "working_distance_mm": 455, "clearing_time_ms": 100})
}

#[test]
fn lee_runs_without_a_design_change_or_coefficients() {
    let mut s = Session::default();
    let r = run(&mut s, "electrical.arc_flash", lee());
    let cal = r["incident_energy_cal_cm2"].as_f64().unwrap();
    assert!((cal - 2_222_325.0 / 207_025.0).abs() < 1e-9, "{cal}");
    assert_eq!(r["method"], "lee");
    assert!(r["disclaimer"].as_str().unwrap().contains("not a substitute"));
    assert!(s.undo.is_empty());
}

#[test]
fn ieee1584_without_coefficients_is_refused_with_the_reason() {
    let mut s = Session::default();
    let mut p = lee();
    p["method"] = json!("ieee1584");
    p["gap_mm"] = json!(32);
    let e = s.execute("electrical.arc_flash", &p).unwrap_err().to_string();
    assert!(e.contains("coefficient file"), "{e}");
}

#[test]
fn the_template_file_is_refused_until_filled_in() {
    let mut s = Session::default();
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/arc-flash/ieee1584-coefficients.template.json");
    let mut p = lee();
    p["method"] = json!("ieee1584");
    p["gap_mm"] = json!(32);
    p["coefficients_file"] = json!(path);
    let e = s.execute("electrical.arc_flash", &p).unwrap_err().to_string();
    assert!(e.contains("filled in"), "{e}");
    p["coefficients_file"] = json!("/no/such/file.json");
    assert!(s.execute("electrical.arc_flash", &p).unwrap_err().to_string().contains("can't read"));
}

#[test]
fn a_body_gives_the_enclosure_inside_size() {
    let mut s = Session::default();
    run(&mut s, "solid.box", json!({"length": 800, "width": 400, "height": 1000}));
    let name = run(&mut s, "inspect.measure", json!({}))["bodies"][0]["name"].as_str().unwrap().to_string();
    let enclosure = super::enclosure_from_body(&s, &name, 2.0).unwrap();
    assert!((enclosure.width_mm - 796.0).abs() < 1e-6, "{enclosure:?}");
    assert!((enclosure.depth_mm - 396.0).abs() < 1e-6, "{enclosure:?}");
    assert!((enclosure.height_mm - 996.0).abs() < 1e-6, "{enclosure:?}");
    assert!(super::enclosure_from_body(&s, &name, 500.0).is_err());
    assert!(super::enclosure_from_body(&s, "nope", 0.0).is_err());
    let mut p = lee();
    p["body"] = json!(name);
    p["enclosure"] = json!({"width_mm": 1, "height_mm": 1, "depth_mm": 1});
    assert!(s.execute("electrical.arc_flash", &p).unwrap_err().to_string().contains("not both"));
}
