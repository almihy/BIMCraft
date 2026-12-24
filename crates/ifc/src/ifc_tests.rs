//! `ifc`'s tests that need only the model.

use crate::geom::P2;
use crate::ifc::*;
use crate::masterplan::PropertyLine;
use crate::model::{Element, Georeference, Model, ProjectParameter};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

#[test]
fn step_strings_escape_quotes_backslashes_and_other_scripts() {
    assert_eq!(s("it's"), "'it''s'");
    assert_eq!(s(r"a\b"), r"'a\\b'");
    assert_eq!(s("Área"), r"'\X2\00C1\X0\rea'");
    // Past the Basic Multilingual Plane, UCS-4: as IFC readers expect, not UTF-16's surrogates.
    assert_eq!(s("Tile 😀"), r"'Tile \X4\0001F600\X0\'");
    assert_eq!(s("x');#9=IFCWALL("), "'x'');#9=IFCWALL('", "a name can't end the string early");
}

#[test]
fn reals_always_carry_a_decimal_point() {
    assert_eq!([real(1500.0), real(0.00001), real(-0.0), real(-200.5), real(f64::NAN)], ["1500.", "0.00001", "0.", "-200.5", "0."]);
}

#[test]
fn global_ids_are_22_base64_characters_and_stable() {
    let a = guid(7, 5, 12);
    assert_eq!(a.len(), 22);
    assert!(matches!(a.as_bytes()[0], b'0'..=b'3'), "{a}");
    assert!(a.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'$'), "{a}");
    assert_eq!(a, guid(7, 5, 12));
    let all: BTreeSet<String> = (0..2000).flat_map(|id| [guid(7, 5, id), guid(7, 6, id), guid(8, 5, id)]).collect();
    assert_eq!(all.len(), 6000);
}

#[test]
fn timestamps_are_utc_iso_dates() {
    assert_eq!(utc(0), "1970-01-01T00:00:00");
    assert_eq!(utc(951_868_800), "2000-03-01T00:00:00");
    assert_eq!(utc(1_000_000_000), "2001-09-09T01:46:40");
}

/// Where the one wall of `m` starts, in its site's shared coordinates.
fn wall_start(m: &Model) -> [f64; 3] {
    let start = m.elements.values().find_map(|e| if let Element::Wall(w) = e { Some((w.start, m.base_z(w))) } else { None });
    let (P2(x, y), z) = start.unwrap();
    m.site().to_shared([x, y, z])
}

#[test]
fn ifc_with_no_named_map_comes_back_where_it_stood() {
    let mut m = Model::new("Survey");
    // On no map anyone named: a survey's own numbers, the building turned in them.
    m.georeference =
        Some(Georeference { eastings: 512_345_678.0, northings: 5_400_000_250.0, height: 12_000.0, rotation: 30.0, ..Default::default() });
    m.coordinates.base = [5000.0, -2000.0, 100.0];
    m.coordinates.survey = [-7000.0, 3000.0, 0.0];
    let level = m.guid(m.levels()[0].0);
    let of = m.types.wall.keys().next().unwrap().clone();
    let wall = json!({"category": "wall", "type": of, "level": level, "start": [1000, 2000], "end": [9000, 2000], "height": 3000});
    m.insert(serde_json::from_value(wall).unwrap());
    let stood = wall_start(&m);
    for schema in [Schema::Ifc4, Schema::Ifc4x3] {
        for at in [Origin::Internal, Origin::Base, Origin::Survey, Origin::Shared] {
            let f = export_as(&m, at, schema);
            assert_eq!(f.matches("=IFCPROJECTEDCRS('Shared Coordinates','Survey Point',$,$,$,$,").count(), 1, "{at:?}");
            let back = crate::import::ifc(f.as_bytes(), "back").unwrap().model;
            let g = back.site();
            assert_eq!((g.crs.as_str(), &g.description), ("", &None), "{at:?}: no map it was never said to be on");
            let now = wall_start(&back);
            assert!(stood.iter().zip(now).all(|(a, b)| (a - b).abs() < 1.0), "{schema:?}, {at:?}: {now:?}, not {stood:?}");
        }
    }
    // Neither a map nor a survey: no conversion.
    m.georeference = None;
    let f = export(&m);
    assert!(!f.contains("IFCMAPCONVERSION") && !f.contains("IFCPROJECTEDCRS"));
}

#[test]
fn ifc_writes_a_property_line_once() {
    let mut m = Model::new("Plots");
    let level = m.guid(m.levels()[0].0);
    let owner = ProjectParameter { categories: vec!["propertyline".into()], ..Default::default() };
    m.parameters.insert("Owner".into(), owner);
    let phase = m.phases.last().unwrap().clone();
    let params = BTreeMap::from([("Owner".to_string(), json!("The city's")), (crate::phasing::CREATED.to_string(), json!(phase))]);
    let square = [[0.0, 0.0, 0.0], [40_000.0, 0.0, 0.0], [40_000.0, 30_000.0, 0.0], [0.0, 30_000.0, 0.0]];
    // The second's north side is an arc.
    let round = [[50_000.0, 0.0, 0.0], [90_000.0, 0.0, 0.0], [90_000.0, 30_000.0, 0.2], [50_000.0, 30_000.0, 0.0]];
    let lines = [
        PropertyLine { name: "Plot 1".into(), level, points: square.to_vec(), edges: Vec::new(), params },
        PropertyLine { name: "Plot 2".into(), level, points: round.to_vec(), edges: Vec::new(), params: BTreeMap::new() },
    ];
    let plots: Vec<_> = lines.into_iter().map(|pl| (m.insert(Element::PropertyLine(pl.clone())), pl)).collect();
    let f = export(&m);
    let n = |what: &str| f.matches(what).count();
    assert_eq!(n("=IFCVIRTUALELEMENT("), 0, "the site's footprint is all there is of them");
    assert_eq!(n("=IFCPOLYLINE("), 2, "a curve each");
    assert_eq!([n("'FootPrint','Curve2D',"), n("IFCPROPERTYLISTVALUE('Params',")], [1, 1]);
    let guids: Vec<_> = plots.iter().map(|(id, _)| m.guid(*id)).collect();
    assert!(guids.iter().all(|g| n(&g.to_string()) == 1));
    // They come back as they were, but that an arc is its chords.
    let back = crate::import::ifc(f.as_bytes(), "back").unwrap().model;
    assert_eq!(back.elements.values().filter(|e| matches!(e, Element::PropertyLine(_))).count(), 2);
    for ((_, was), guid) in plots.iter().zip(guids) {
        let Some(Element::PropertyLine(now)) = back.elements.get(guid) else { panic!("{} is gone", was.name) };
        let (a, b) = (was.ring(), now.ring());
        assert!(a.len() == b.len() && a.iter().zip(&b).all(|(a, b)| a.dist(*b) < 0.01), "{}: {b:?}, not {a:?}", was.name);
        assert_eq!((&now.name, &now.params), (&was.name, &was.params));
    }
}
