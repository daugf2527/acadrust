//! A three-point angle measures the sector its arc point lies in, the
//! reflex one included: its rays run from the vertex through its two points
//! and, unlike a two-line angle's lines, do not extend back through the
//! vertex. The stored measurement and the block's text follow the sector the
//! block draws its arc in (#1657), not the smaller angle or its supplement.

use acadrust::entities::*;
use acadrust::tables::DimStyle;
use acadrust::types::Vector3;
use acadrust::CadDocument;
use std::f64::consts::TAU;

fn at(degrees: f64, radius: f64) -> Vector3 {
    let r = degrees.to_radians();
    Vector3::new(radius * r.cos(), radius * r.sin(), 0.0)
}

fn angle(first: f64, second: f64, arc: f64) -> DimensionAngular3Pt {
    let mut d = DimensionAngular3Pt::new(Vector3::ZERO, at(first, 10.0), at(second, 10.0));
    d.definition_point = at(arc, 40.0);
    d
}

fn style() -> DimStyle {
    let mut style = DimStyle::new("T");
    style.dimscale = 1.0;
    style.dimtxt = 2.0;
    style.dimgap = 0.5;
    style.dimasz = 1.0;
    style.dimadec = 0;
    style.dimtad = 0;
    style
}

fn said(mut d: DimensionAngular3Pt) -> String {
    let mut doc = CadDocument::new();
    doc.dim_styles.add(style()).unwrap();
    d.base.style_name = "T".to_owned();
    let text = doc
        .explode_entity(&EntityType::Dimension(Box::new(Dimension::Angular3Pt(d))))
        .into_iter()
        .find_map(|part| match part {
            EntityType::MText(m) => Some(m.value.clone()),
            _ => None,
        })
        .expect("dimension text");
    text.strip_prefix("\\A1;").unwrap_or(&text).to_owned()
}

// (first ray, second ray, arc point, measured), every angle in degrees.
const CASES: [(f64, f64, f64, f64); 8] = [
    (90.0, 0.0, 45.0, 90.0),
    (90.0, 0.0, 225.0, 270.0),
    (0.0, 90.0, 225.0, 270.0),
    // The vertically opposite and the adjacent regions of the smaller
    // sector are both outside it: a two-line angle would read 90 and 90.
    (0.0, 90.0, 135.0, 270.0),
    (350.0, 20.0, 5.0, 30.0),
    // A two-line angle would read 150, the supplement.
    (350.0, 20.0, 180.0, 330.0),
    (20.0, 350.0, 180.0, 330.0),
    (0.0, 1.0, 180.0, 359.0),
];

#[test]
fn the_arc_point_picks_the_measured_sector_reflex_included() {
    for (first, second, arc, measured) in CASES {
        let d = angle(first, second, arc);
        let got = d.measurement_radians();
        assert!((got - measured.to_radians()).abs() < 1e-9, "{first}/{second} at {arc}: {}", got.to_degrees());
        assert!((d.measurement_degrees() - measured).abs() < 1e-9);
        let dim = Dimension::Angular3Pt(d);
        assert!((dim.stored_measurement() - measured.to_radians()).abs() < 1e-9);
        assert!((dim.measurement() - measured).abs() < 1e-9);
    }
}

#[test]
fn the_block_text_says_the_sector_the_arc_is_drawn_in() {
    for (first, second, arc, measured) in CASES {
        assert_eq!(said(angle(first, second, arc)), format!("{measured}\\U+00B0"), "{first}/{second} at {arc}");
    }
}

#[test]
fn a_plane_seen_from_below_measures_the_same_sector() {
    for (first, second, arc, measured) in CASES {
        let mut d = angle(first, second, arc);
        d.base.normal = Vector3::new(0.0, 0.0, -1.0);
        assert!((d.measurement_degrees() - measured).abs() < 1e-9, "{first}/{second} at {arc}");
    }
}

#[test]
fn the_sector_follows_the_vertex_off_the_origin() {
    let shift = Vector3::new(-300.0, 125.0, 0.0);
    let mut d = angle(0.0, 90.0, 225.0);
    d.angle_vertex = d.angle_vertex + shift;
    d.first_point = d.first_point + shift;
    d.second_point = d.second_point + shift;
    d.definition_point = d.definition_point + shift;
    assert!((d.measurement_degrees() - 270.0).abs() < 1e-9);
}

#[test]
fn without_a_sector_to_pick_the_smaller_angle_is_kept() {
    // The arc point on the vertex picks nothing.
    let mut d = angle(0.0, 90.0, 225.0);
    d.definition_point = d.angle_vertex;
    assert!((d.measurement_degrees() - 90.0).abs() < 1e-9);
    // Both points on one ray: no angle at all.
    let mut d = DimensionAngular3Pt::new(Vector3::ZERO, Vector3::new(10.0, 0.0, 0.0), Vector3::new(25.0, 0.0, 0.0));
    d.definition_point = at(200.0, 40.0);
    assert_eq!(d.measurement_radians(), 0.0);
    // A straight angle is half a turn on either side.
    let d = angle(0.0, 180.0, 270.0);
    assert!((d.measurement_radians() - TAU / 2.0).abs() < 1e-9);
}

#[test]
fn oblique_collinear_rays_do_not_wrap_to_a_full_turn() {
    for deg in [37.0, 123.4, 217.3, 311.7] {
        for delta in [0.0, -1e-13, 1e-13] {
            let mut d = DimensionAngular3Pt::new(
                Vector3::ZERO,
                at(deg, 10.0),
                at(deg + delta, 25.0),
            );
            d.definition_point = at(deg + 180.0, 40.0);
            let got = d.measurement_radians();
            assert!(
                got < 1e-6,
                "collinear at {deg}+{delta}: expected ~0, got {} deg",
                got.to_degrees()
            );
        }
    }
}

#[test]
fn arc_point_on_first_ray_does_not_flip_to_reflex() {
    for (first, second) in [(37.0, 38.0), (37.0, 127.0), (217.3, 247.3)] {
        let expected = second - first;
        for delta in [0.0, -1e-13, 1e-13] {
            let d = angle(first, second, first + delta);
            assert!(
                (d.measurement_degrees() - expected).abs() < 1e-9,
                "{first}/{second} arc at {first}+{delta}: got {} deg, expected {expected}",
                d.measurement_degrees()
            );
        }
    }
}
