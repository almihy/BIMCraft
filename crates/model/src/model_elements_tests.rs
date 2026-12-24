//! `Element`: every kind of element through JSON, as a file holds it, and what each points at.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use crate::ids::Guid;
use crate::model::Element;

/// One element of each kind but the runs, and every field that says what the kind is.
fn elements() -> Vec<Value> {
    let square = json!([[0.0, 0.0], [4000.0, 0.0], [4000.0, 3000.0], [0.0, 3000.0]]);
    vec![
        json!({"category": "level", "name": "Level 1", "elevation": 150.0}),
        json!({"category": "grid", "name": "A", "start": [0.0, 0.0], "end": [0.0, 5000.0]}),
        json!({"category": "refplane", "name": "Shelf", "start": [0.0, 0.0, 900.0], "end": [1000.0, 0.0, 900.0], "up": [0.0, 1.0, 0.0]}),
        json!({"category": "wall", "type": "Generic - 200mm", "level": 100000, "start": [0.0, 0.0], "end": [5000.0, 0.0], "attach_top": 7}),
        json!({"category": "floor", "type": "Generic - 200mm", "level": 100000, "boundary": square}),
        json!({"category": "ceiling", "type": "Generic - 20mm", "level": 100000, "boundary": square, "offset": 2600.0}),
        json!({"category": "shaft", "level": 100000, "boundary": square}),
        json!({"category": "mass", "level": 100000, "boundary": square}),
        json!({"category": "door", "type": "Single 900 x 2100", "host": 100002, "offset": 1000.0, "to_room_side": "right"}),
        json!({"category": "window", "type": "Fixed 1200 x 1500", "host": 100002, "offset": 3000.0}),
        json!({"category": "room", "type": "Bedroom", "level": 100000, "point": [500.0, 500.0], "name": "Bedroom 1", "number": "1",
            "occupancy": "Bedroom", "floor": {"connected": 8}, "ceiling": {"connected": 9}}),
        json!({"category": "roomseparator", "level": 100000, "start": [0.0, 0.0], "end": [3000.0, 0.0]}),
        json!({"category": "propertyline", "name": "Plot 1", "level": 100000,
            "points": [[0.0, 0.0, 0.0], [20000.0, 0.0, 0.5], [20000.0, 30000.0, 0.0]],
            "edges": [{"setback": 3000.0, "kind": "street"}, {"setback": 2000.0, "kind": "side"}, {"kind": "rear"}],
            "params": {"Source": "survey"}}),
        json!({"category": "dimension", "level": 100000, "refs": [{"id": 1, "face": "corecentre"}, {"id": 2, "face": {"edge": 3}}], "at": [0.0, 900.0]}),
        json!({"category": "dimension3d", "view": 5, "refs": [{"at": [0.0, 0.0, 0.0]}, {"at": [1000.0, 0.0, 0.0]}], "at": [500.0, 300.0, 0.0]}),
        json!({"category": "tag", "host": 100002, "offset": [0.0, 500.0]}),
        json!({"category": "section", "name": "Section 1", "start": [0.0, 0.0], "end": [5000.0, 0.0]}),
        json!({"category": "elevation", "name": "South", "start": [0.0, -2000.0], "end": [5000.0, -2000.0]}),
        json!({"category": "sheet", "number": "A101", "name": "Plans", "size": "A1"}),
        json!({"category": "viewport", "sheet": 5, "view": 100000, "at": [400.0, 300.0], "scale": 100.0}),
        json!({"category": "column", "type": "450 x 450", "level": 100000, "at": [0.0, 0.0]}),
        json!({"category": "structuralcolumn", "type": "300 x 300", "level": 100000, "at": [0.0, 0.0]}),
        json!({"category": "footing", "type": "1500 x 1500", "level": 100000, "at": [0.0, 0.0]}),
        json!({"category": "rebar", "level": 100000, "host": 6, "path": [[0.0, 0.0, 50.0], [4000.0, 0.0, 50.0]], "diameter": 12.0}),
        json!({"category": "component", "family": "Desk", "type": "1500 x 750", "level": 100000, "at": [500.0, 500.0]}),
        json!({"category": "stair", "type": "Monolithic", "level": 100000, "start": [0.0, 0.0], "angle": 90.0, "width": 1000.0,
            "riser": 180.0, "tread": 280.0, "line": "left",
            "flights": [{"start": [0.0, 0.0], "end": [0.0, 2240.0], "width": 1000.0, "risers": 9},
                {"start": [1200.0, 2240.0], "end": [1200.0, 0.0], "width": 1100.0, "risers": 9}],
            "sketched": [[[-500.0, 2240.0], [1750.0, 2240.0], [1750.0, 3340.0], [-500.0, 3340.0]]]}),
        json!({"category": "ramp", "level": 100000, "start": [0.0, 0.0], "angle": 0.0, "width": 1200.0, "slope": 8.0}),
        json!({"category": "railing", "type": "Railing - 1000mm", "level": 100000, "path": [[0.0, 0.0], [3000.0, 0.0]]}),
        json!({"category": "roof", "type": "Generic - 300mm", "level": 100000, "boundary": square}),
        json!({"category": "text", "view": 100000, "at": [0.0, 0.0], "text": "See detail"}),
        json!({"category": "line", "view": 100000, "style": "Thin Lines", "start": [0.0, 0.0], "end": [1000.0, 0.0]}),
        json!({"category": "region", "view": 100000, "type": "Solid Black", "sketch": [{"points": square, "closed": true}]}),
        json!({"category": "detailgroup", "view": 100000, "type": "Bolt", "at": [0.0, 0.0]}),
        json!({"category": "repeatingdetail", "view": 100000, "type": "Brick", "start": [0.0, 0.0], "end": [0.0, 1000.0], "spacing": 75.0}),
        json!({"category": "spot", "view": 100000, "at": [0.0, 0.0]}),
        json!({"category": "schedule", "name": "Sheet List", "of": "sheet"}),
        json!({"category": "view3d", "name": "3D", "azimuth": 45.0, "elevation": 30.0}),
        json!({"category": "planview", "level": 100000, "name": "Level 1 - Furniture"}),
        json!({"category": "link", "name": "Podium", "path": "podium.bimcraft", "at": [0.0, 0.0]}),
        json!({"category": "pointcloud", "cloud": "Scan", "level": 100000, "at": [0.0, 0.0]}),
        json!({"category": "cadimport", "cad": "Survey", "level": 100000, "at": [0.0, 0.0], "scale": 1000.0}),
        json!({"category": "image", "type": "Logo", "view": 5, "at": [100.0, 100.0], "width": 50.0, "height": 20.0}),
        json!({"category": "site", "kind": "tree", "level": 100000}),
        json!({"category": "toposolid", "type": "Earth", "level": 100000, "boundary": square, "excavated_by": [10, 11]}),
        json!({"category": "subdivision", "type": "Grass", "host": 12, "boundary": square}),
        json!({"category": "curtainpanel", "type": "Glazed", "host": 13, "key": "0,0", "span": [0.0, 1500.0, 0.0, 3000.0]}),
        json!({"category": "mullion", "type": "50 x 150", "host": 13, "key": "v0,0", "vertical": true, "at": 1500.0, "from": 0.0, "to": 3000.0}),
        json!({"category": "curtaingrid", "host": 13, "vertical": true, "at": 1500.0}),
        json!({"category": "wallopening", "host": 100002, "offset": 1000.0, "width": 900.0, "height": 2100.0}),
        json!({"category": "circuit", "panel": 14, "number": 3, "rating_a": 16.0, "poles": 1, "devices": [15, 16]}),
        json!({"category": "panelschedule", "name": "DB-1", "panel": 14}),
        json!({"category": "project", "number": "001", "client": "Client"}),
    ]
}

/// The words `Element` reads as a category, from the error that lists them.
fn kinds() -> BTreeSet<String> {
    let e = serde_json::from_value::<Element>(json!({"category": "nothing"})).unwrap_err().to_string();
    let (_, known) = e.split_once("expected one of").expect("the error lists the categories");
    known.split('`').skip(1).step_by(2).map(str::to_string).collect()
}

#[test]
fn an_element_of_every_kind_reads_back() {
    let mut all = elements();
    for run in crate::model::RUN_CATEGORIES {
        all.push(json!({"category": run, "type": "100", "level": 100000, "start": [0.0, 0.0], "end": [3000.0, 0.0], "offset": 2500.0}));
    }
    let mut seen = BTreeSet::new();
    for given in all {
        let e: Element = serde_json::from_value(given.clone()).unwrap_or_else(|e| panic!("{given}: {e}"));
        assert_eq!(given["category"], e.category());
        let text = serde_json::to_string(&e).unwrap();
        let written: Value = serde_json::from_str(&text).unwrap();
        for (key, v) in given.as_object().unwrap() {
            if key != "sketch" {
                assert_eq!(&written[key], v, "{}'s `{key}`", e.category());
            }
        }
        assert_eq!(serde_json::from_str::<Element>(&text).unwrap(), e);
        assert!(seen.insert(e.category().to_string()), "two of {}", e.category());
    }
    assert_eq!(seen, kinds(), "one of every kind");
}

#[test]
fn what_an_element_points_at_is_given_whatever_its_kind() {
    let refs = |category: &str| {
        let given = elements().into_iter().find(|v| v["category"] == category).unwrap();
        let mut e: Element = serde_json::from_value(given).unwrap();
        let refs = e.refs();
        let mut same = Vec::new();
        e.refs_mut(&mut |g| same.push(*g));
        assert_eq!(refs, same, "{category}");
        assert!(refs.iter().all(|g| e.refers_to(&BTreeSet::from([*g]))), "{category}");
        refs
    };
    let ids = |of: &[u64]| of.iter().map(|id| Guid::of_id(*id)).collect::<Vec<_>>();
    assert_eq!(refs("room"), ids(&[100_000, 8, 9]));
    assert_eq!(refs("toposolid"), ids(&[100_000, 10, 11]));
    assert_eq!(refs("circuit"), ids(&[14, 15, 16]));
    assert_eq!(refs("panelschedule"), ids(&[14]));
    assert_eq!(refs("propertyline"), ids(&[100_000]));
    assert_eq!(refs("subdivision"), ids(&[12]));
    assert_eq!(refs("wallopening"), ids(&[100_002]));
    assert!(refs("project").is_empty());
}
