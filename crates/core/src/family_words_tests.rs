//! The `family` command's words: a family of our files and in our own words read as before, beside the shape a family has today.
//! A file is told by its shape alone, what is typed by the words in it; loading over a family the project has keeps its values or
//! takes the new ones, for the family and for the shared ones it nests.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::engine::Session;
use crate::family::{Expr, Family};
use crate::geom::v3::{cross, dot};
use crate::model::Id;
use crate::quantities;

fn run(s: &mut Session, c: &str, p: Value) -> Value {
    s.execute(c, &p).unwrap_or_else(|e| panic!("{c} {p}: {e}"))
}

fn give(s: &mut Session, name: &str, v: &Value) {
    s.files.give(name, v.to_string().into_bytes());
}

/// Type `t` of `f` built: its volume, and its least and its greatest corner.
fn built(f: &Family, t: &str) -> (f64, [f64; 3], [f64; 3]) {
    let v = f.values(t, &BTreeMap::new()).unwrap();
    let (mut volume, mut lo, mut hi) = (0.0, [f64::MAX; 3], [f64::MIN; 3]);
    for [a, b, c] in f.pieces(&v).unwrap().iter().flat_map(|p| p.tris.iter()) {
        volume += dot(*a, cross(*b, *c)) / 6.0;
        for p in [a, b, c] {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
    }
    (volume, lo, hi)
}

fn same_box(a: ([f64; 3], [f64; 3]), b: ([f64; 3], [f64; 3])) -> bool {
    a.0.iter().chain(&a.1).zip(b.0.iter().chain(&b.1)).all(|(x, y)| (x - y).abs() < 0.01)
}

fn ring(x0: f64, y0: f64, x1: f64, y1: f64) -> Value {
    json!([[x0, y0], [x1, y0], [x1, y1], [x0, y1]])
}

/// The lines of [`ring`], as a sketch holds them.
fn lines(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Value> {
    let at = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
    (0..4).map(|i| json!({"start": at[i], "end": at[(i + 1) % 4]})).collect()
}

#[test]
fn a_door_package_with_a_void_and_no_other_word_of_ours_leaves_the_wall_whole() {
    let mut s = Session::new();
    // A void wider than the door, right through the wall, listed before its leaf. Only its shape says whose file it is.
    let door = json!({"category": "door", "types": {"A": {}},
        "parameters": [{"name": "Width", "value": 900}, {"name": "Height", "value": 2100}],
        "forms": [{"plane": "xy", "void": true, "profile": ring(-700.0, -300.0, 700.0, 300.0), "from": 0, "to": 2400},
                  {"plane": "xy", "profile": ring(-450.0, -20.0, 450.0, 20.0), "from": 0, "to": 2100}],
        "symbols": [{"line": [[-450, 0], [450, 0]]}]});
    give(&mut s, "Door.arqiflow-family.json", &json!({"format": 2, "family": door}));
    run(&mut s, "family", json!({"path": "Door.arqiflow-family.json"}));
    run(&mut s, "type", json!({"category": "wall", "name": "T", "thickness": 200}));
    let wall: Id = run(&mut s, "wall", json!({"points": [[0, 0], [6000, 0]], "type": "T", "height": 3000}))["ids"][0].as_u64().unwrap();
    run(&mut s, "door", json!({"at": [3000, 0], "family": "Door", "type": "A"}));
    let net = quantities::wall(&s.model, wall).unwrap().net_volume;
    let want = (6000.0 * 3000.0 - 900.0 * 2100.0) * 200.0;
    assert!((net - want).abs() < want * 1e-6, "{net} against {want}");
}

#[test]
fn our_words_and_upstreams_make_the_same_family() {
    let mut s = Session::new();
    // A box with a hole through it, drawn across the front: 300 deep from the family's middle toward +y.
    run(
        &mut s,
        "family",
        json!({"name": "Ours", "category": "generic", "types": {"A": {}},
               "forms": [{"plane": "xz", "profile": ring(0.0, 0.0, 400.0, 500.0), "holes": [ring(100.0, 100.0, 200.0, 250.0)],
                          "from": 0, "to": 300}]}),
    );
    let mut sketch = lines(0.0, 0.0, 400.0, 500.0);
    sketch.extend(lines(100.0, 100.0, 200.0, 250.0));
    run(
        &mut s,
        "family",
        json!({"name": "Theirs", "category": "generic", "types": {"A": {}},
               "forms": [{"host": {"plane": crate::family::CENTER_FRONT_BACK}, "sketch": sketch, "from": -300, "to": 0}]}),
    );
    let (a, b) = (built(&s.model.families["Ours"], "A"), built(&s.model.families["Theirs"], "A"));
    let want = (400.0 * 500.0 - 100.0 * 150.0) * 300.0;
    assert!((a.0 - want).abs() < want * 1e-6 && (b.0 - want).abs() < want * 1e-6, "{} and {} against {want}", a.0, b.0);
    assert!(same_box((a.1, a.2), (b.1, b.2)), "{a:?} {b:?}");
}

/// A cabinet of our files whose parts are one shared handle, `length` long in its only type, itself `width` wide.
fn cabinet(width: f64, length: f64) -> Value {
    let handle = json!({"category": "generic", "types": {"Standard": {"Length": length}}, "parameters": [{"name": "Length", "value": 50}],
        "forms": [{"profile": [[0, 0], ["Length", 0], ["Length", 20], [0, 20]], "from": 0, "to": 20}]});
    json!({"format": 2,
        "family": {"category": "furniture", "types": {"Small": {"Width": width}}, "parameters": [{"name": "Width", "value": 500}],
                   "forms": [{"profile": [[0, 0], ["Width", 0], ["Width", 300], [0, 300]], "from": 0, "to": 700}]},
        "definition": {"nested": [{"id": "n1", "family": "Handle", "type": "Standard", "shared": true, "at": [0, 0, 700]}]},
        "nested_families": {"Handle": {"family": handle}}})
}

#[test]
fn a_package_loaded_again_keeps_or_takes_its_values() {
    let sizes = |s: &Session| {
        let of = |f: &str, t: &str, p: &str| s.model.families[f].types[t][p].as_f64().unwrap();
        (of("Cabinet", "Small", "Width"), of("Handle", "Standard", "Length"))
    };
    // What each choice leaves of the project's 800 wide cabinet with a 90 long handle, where the new version says 700 and 120.
    let load = |choice: Value| {
        let mut s = Session::new();
        give(&mut s, "Cabinet.arqiflow-family.json", &cabinet(600.0, 60.0));
        run(&mut s, "family", json!({"path": "Cabinet.arqiflow-family.json"}));
        assert_eq!(sizes(&s), (600.0, 60.0));
        run(&mut s, "family", json!({"name": "Cabinet", "types": {"Small": {"Width": 800}}}));
        run(&mut s, "family", json!({"name": "Handle", "types": {"Standard": {"Length": 90}}}));
        give(&mut s, "New.arqiflow-family.json", &cabinet(700.0, 120.0));
        let mut p = json!({"path": "New.arqiflow-family.json", "name": "Cabinet"});
        for (k, v) in choice.as_object().unwrap() {
            p[k] = v.clone();
        }
        let r = s.execute("family", &p);
        (s, r)
    };
    let (s, r) = load(json!({"keep_values": true, "shared": "overwrite"}));
    assert_eq!(r.unwrap()["kept"], json!({"Small": ["Width"]}));
    assert_eq!(sizes(&s), (800.0, 90.0), "the project's of both");
    let (s, r) = load(json!({"keep_values": false, "shared": "overwrite_values"}));
    assert!(r.unwrap().get("kept").is_none());
    assert_eq!(sizes(&s), (700.0, 120.0), "the new version's of both");
    let (s, r) = load(json!({"keep_values": false, "shared": {"Handle": "existing"}}));
    r.unwrap();
    assert_eq!(sizes(&s), (700.0, 90.0), "the project's handle");
    // Every cabinet holds the project's handle.
    let held = s.model.families["Cabinet"].nested_family("Handle").unwrap();
    assert_eq!(held.family.types["Standard"]["Length"], json!(90));
    // Unsaid, it is refused and named, and nothing changed; the two ways to say what stays aren't said together.
    let (s, r) = load(json!({"keep_values": true}));
    let e = r.unwrap_err();
    assert!(e.contains("`Handle`") && e.contains("overwrite_values"), "{e}");
    assert_eq!(sizes(&s), (800.0, 90.0));
    let (_, r) = load(json!({"keep_values": true, "overwrite": "version"}));
    assert!(r.unwrap_err().contains("not both"));
}

#[test]
fn nested_and_dimensions_are_told_by_what_is_in_them() {
    let mut s = Session::new();
    let knob = || json!({"category": "generic", "types": {"K": {}}, "forms": [{"plane": "xy", "profile": ring(0.0, 0.0, 50.0, 50.0), "from": 0, "to": 50}]});
    let mut project_knob = knob();
    project_knob["name"] = json!("Knob");
    run(&mut s, "family", project_knob);
    let shelf = |name: &str| {
        json!({"name": name, "category": "generic", "types": {"A": {}}, "parameters": [{"name": "Width", "value": 600}],
               "forms": [{"plane": "xy", "profile": ring(0.0, 0.0, 10.0, 10.0), "from": 0, "to": 10}]})
    };
    // Our list says where its parts stand, of the project's families.
    let mut ours = shelf("Ours");
    ours["nested"] = json!([{"family": "Knob", "type": "K", "at": [100, 0, 200]}]);
    run(&mut s, "family", ours);
    // Theirs holds the families, placed by instances.
    let mut theirs = shelf("Theirs");
    theirs["nested"] = json!([{"name": "Own Knob", "family": knob()}]);
    theirs["nested_instances"] = json!([{"family": "Own Knob", "type": "K", "at": [100, 0], "offset": 200}]);
    run(&mut s, "family", theirs);
    for name in ["Ours", "Theirs"] {
        let f = &s.model.families[name];
        assert_eq!((f.nested.len(), f.nested_instances.len()), (1, 1), "{name}");
        let (_, lo, hi) = built(f, "A");
        assert!(same_box((lo, hi), ([0.0; 3], [150.0, 50.0, 250.0])), "{name}: {lo:?} {hi:?}");
    }
    // Dimensions by names are between our references; typed alone, between those the family has.
    let references = json!([{"name": "Left", "axis": "x", "at": 0, "origin": true}, {"name": "Right", "axis": "x", "at": 600}]);
    run(&mut s, "family", json!({"name": "Ours", "references": references, "dimensions": [{"refs": ["Left", "Right"], "label": "Width"}]}));
    let right = |s: &Session| s.model.families["Ours"].planes.iter().find(|q| q.name == "Right").unwrap().guid;
    let (f, was) = (&s.model.families["Ours"], right(&s));
    assert!(f.planes_in_order);
    assert_eq!((f.dimensions.len(), f.dimensions[0].label.as_deref()), (1, Some("Width")));
    assert_eq!(f.dimensions[0].refs[1], crate::family::DimRef::Plane(was));
    run(&mut s, "family", json!({"name": "Ours", "dimensions": [{"refs": ["Left", "Right"], "locked": true, "value": 600}]}));
    let f = &s.model.families["Ours"];
    assert_eq!((f.dimensions[0].locked.len(), f.dimensions[0].refs[1]), (1, crate::family::DimRef::Plane(was)), "the same plane");
    let e = s.execute("family", &json!({"name": "Ours", "dimensions": [{"refs": ["Left", "Top"]}]})).unwrap_err();
    assert!(e.contains("Top"), "{e}");
}

#[test]
fn deleting_a_type_by_the_command_leaves_no_form_naming_it() {
    let mut s = Session::new();
    let form = |types: Value, to: f64| json!({"plane": "xy", "profile": ring(0.0, 0.0, 100.0, 100.0), "from": 0, "to": to, "types": types});
    run(
        &mut s,
        "family",
        json!({"name": "Box", "category": "generic", "types": {"A": {}, "B": {}, "C": {}},
               "forms": [form(json!(["B"]), 10.0), form(json!(["A", "B"]), 20.0), form(json!([]), 5.0)]}),
    );
    run(&mut s, "family", json!({"name": "Box", "types": {"B": null}}));
    let f = &s.model.families["Box"];
    assert_eq!(f.forms.iter().map(|x| x.types.clone()).collect::<Vec<_>>(), vec![vec!["A".to_string()], vec![]]);
    assert!((built(f, "C").2[2] - 5.0).abs() < 0.01, "what was of one type alone is in no other");
}

#[test]
fn a_form_drawn_again_in_our_words_keeps_its_plane_and_its_ends() {
    let mut s = Session::new();
    run(
        &mut s,
        "family",
        json!({"name": "Plate", "category": "generic", "types": {"A": {}},
               "forms": [{"plane": "xz", "profile": ring(0.0, 0.0, 100.0, 100.0), "from": 20, "to": 60}]}),
    );
    let id = s.model.families["Plate"].forms[0].id;
    let form =
        json!({"id": id, "profile": ring(0.0, 0.0, 200.0, 100.0), "holes": [ring(10.0, 10.0, 20.0, 20.0)], "show": {"front": false}});
    run(&mut s, "family", json!({"name": "Plate", "form": form}));
    let f = &s.model.families["Plate"];
    let (volume, lo, hi) = built(f, "A");
    assert!((volume - (200.0 * 100.0 - 100.0) * 40.0).abs() < 1.0, "{volume}");
    assert!(same_box((lo, hi), ([0.0, 20.0, 0.0], [200.0, 60.0, 100.0])), "{lo:?} {hi:?}");
    assert!(!f.forms[0].visibility.unwrap().front_back && f.forms[0].id == id);
    assert_eq!(f.forms[0].to, Expr::Number(-20.0), "across the front its normal runs against y");
}
