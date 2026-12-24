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

#[test]
fn a_blend_or_a_revolve_drawn_again_in_our_words_is_one_still() {
    let mut s = Session::new();
    let square = || ring(0.0, 0.0, 100.0, 100.0);
    run(
        &mut s,
        "family",
        json!({"name": "Turned", "category": "generic", "types": {"A": {}},
               "forms": [{"plane": "xy", "profile": ring(100.0, 0.0, 200.0, 100.0), "axis": [[0, 0], [0, 100]], "from": 0, "to": 360},
                         {"plane": "xy", "profile": square(), "top": ring(25.0, 25.0, 75.0, 75.0), "from": 0, "to": 80},
                         {"plane": "xz", "profile": square(), "top": ring(25.0, 25.0, 75.0, 75.0), "from": 10, "to": 80}]}),
    );
    let ids: Vec<Id> = s.model.families["Turned"].forms.iter().map(|x| x.id).collect();
    // The outer edge bulges: half a circle about its middle.
    let arcs = json!([{"edge": 1, "centre": [200, 50]}]);
    let form = json!({"id": ids[0], "profile": ring(100.0, 0.0, 200.0, 100.0), "arcs": arcs});
    run(&mut s, "family", json!({"name": "Turned", "form": form}));
    let f = &s.model.families["Turned"];
    assert_eq!(f.forms[0].axis().unwrap()[1], [Expr::Number(0.0), Expr::Number(100.0)]);
    assert_eq!((f.forms[0].sketch.len(), &f.forms[0].to), (5, &Expr::Number(360.0)));
    let arcs = json!([{"edge": 1, "centre": [100, 50]}]);
    for id in &ids[1..] {
        run(&mut s, "family", json!({"name": "Turned", "form": {"id": id, "profile": square(), "arcs": arcs}}));
    }
    let f = &s.model.families["Turned"];
    let ends = |i: usize| (f.forms[i].top.len(), f.forms[i].from.clone(), f.forms[i].to.clone());
    assert_eq!(ends(1), (4, Expr::Number(0.0), Expr::Number(80.0)));
    assert_eq!(ends(2), (4, Expr::Number(-10.0), Expr::Number(-80.0)), "its base is its base still");
    // A `null` is said: it is a blend no longer.
    run(&mut s, "family", json!({"name": "Turned", "form": {"id": ids[1], "profile": square(), "arcs": arcs, "top": null}}));
    assert!(s.model.families["Turned"].forms[1].top.is_empty());
}

#[test]
fn a_file_of_ours_loaded_again_keeps_its_parts_and_brings_none_twice() {
    let form = |x: f64| json!({"plane": "xy", "profile": ring(x, 0.0, x + 10.0, 10.0), "from": 0, "to": 10});
    let file = json!({"category": "generic", "types": {"A": {}}, "parameters": [{"name": "Width", "value": 600}],
        "references": [{"name": "Left", "axis": "x", "at": 0, "origin": true}, {"name": "Right", "axis": "x", "at": 600}],
        "dimensions": [{"refs": ["Left", "Right"], "label": "Width"}],
        "forms": [form(0.0), form(20.0), form(40.0)], "symbols": [{"line": [[0, 0], [10, 0]]}]});
    for policy in [json!({}), json!({"keep_values": true}), json!({"keep_values": false})] {
        let mut s = Session::new();
        give(&mut s, "Bars.json", &file);
        run(&mut s, "family", json!({"path": "Bars.json"}));
        let first = s.model.families["Bars"].forms[0].id;
        run(&mut s, "family", json!({"name": "Bars", "delete_form": [first]}));
        let was = s.model.families["Bars"].clone();
        let mut p = json!({"path": "Bars.json"});
        for (k, v) in policy.as_object().unwrap() {
            p[k] = v.clone();
        }
        run(&mut s, "family", p);
        let now = &s.model.families["Bars"];
        let forms = |f: &Family| f.forms.iter().map(|x| (x.id, x.guid)).collect::<Vec<_>>();
        assert_eq!(forms(now)[..2], forms(&was)[..], "{policy}");
        // The one more is no other's, though the file's third was worked out the same before.
        assert!(now.forms.len() == 3 && forms(&was).iter().all(|(_, g)| *g != now.forms[2].guid), "{policy}");
        let planes = |f: &Family| f.planes.iter().filter(|q| !q.datum()).map(|q| (q.id, q.guid)).collect::<Vec<_>>();
        assert_eq!(planes(now), planes(&was), "{policy}");
        assert_eq!((now.symbols[0].guid, now.dimensions[0].guid), (was.symbols[0].guid, was.dimensions[0].guid), "{policy}");
    }
}

#[test]
fn a_dry_run_of_a_reload_takes_the_materials_it_brings() {
    let mut s = Session::new();
    give(&mut s, "Cabinet.arqiflow-family.json", &cabinet(600.0, 60.0));
    run(&mut s, "family", json!({"path": "Cabinet.arqiflow-family.json"}));
    let mut new = cabinet(700.0, 60.0);
    new["family"]["parameters"].as_array_mut().unwrap().push(json!({"name": "Finish", "kind": "material", "value": "Smoked oak"}));
    give(&mut s, "New.arqiflow-family.json", &new);
    for how in [json!({"keep_values": true}), json!({"overwrite": "version"}), json!({"overwrite": "version_and_values"})] {
        let mut p = json!({"path": "New.arqiflow-family.json", "name": "Cabinet", "dry_run": true});
        for (k, v) in how.as_object().unwrap() {
            p[k] = v.clone();
        }
        assert_eq!(run(&mut s, "family", p)["materials"], json!(["Smoked oak"]), "{how}");
        assert!(!s.model.materials.contains_key("Smoked oak"));
    }
}

#[test]
fn a_projects_family_first_nested_by_a_file_is_shared_and_followed() {
    let mut s = Session::new();
    let knob = |to: f64| json!([{"plane": "xy", "profile": ring(0.0, 0.0, 50.0, 50.0), "from": 0, "to": to}]);
    run(&mut s, "family", json!({"name": "Knob", "category": "generic", "types": {"K": {}}, "forms": knob(50.0)}));
    let shelf = json!({"category": "generic", "types": {"A": {}}, "nested": [{"family": "Knob", "type": "K", "at": [0, 0, 0]}],
        "forms": [{"plane": "xy", "profile": ring(0.0, 0.0, 10.0, 10.0), "from": 0, "to": 10}]});
    give(&mut s, "Shelf.json", &shelf);
    let r = run(&mut s, "family", json!({"path": "Shelf.json"}));
    assert_eq!(r["shared_conflicts"], json!([]));
    assert!(s.model.families["Knob"].shared);
    let height = |s: &Session| built(&s.model.families["Shelf"], "A").2[2];
    for to in [70.0, 90.0] {
        run(&mut s, "family", json!({"name": "Knob", "forms": knob(to)}));
        assert!((height(&s) - to).abs() < 0.01, "{} against {to}", height(&s));
    }
    // Loaded again from a file of ours, which says nothing of being shared, it is followed still.
    for to in [30.0, 40.0] {
        give(&mut s, "Knob.json", &json!({"category": "generic", "types": {"K": {}}, "forms": knob(to)}));
        run(&mut s, "family", json!({"path": "Knob.json", "keep_values": true}));
        assert!(s.model.families["Knob"].shared && (height(&s) - to).abs() < 0.01, "{} against {to}", height(&s));
    }
}

#[test]
fn a_family_others_nest_loaded_over_from_where_nothing_does_is_followed_still() {
    let knob = |to: f64| {
        json!({"name": "Knob", "category": "generic", "types": {"K": {}},
               "forms": [{"plane": "xy", "profile": ring(0.0, 0.0, 50.0, 50.0), "from": 0, "to": to}]})
    };
    // As `family {save}` writes it from a project where nothing nests it: today's shape, saying no `shared`.
    let saved = |to: f64| {
        let mut other = Session::new();
        run(&mut other, "family", knob(to));
        let mut v = serde_json::to_value(&other.model.families["Knob"]).unwrap();
        v["name"] = json!("Knob");
        assert!(v.get("shared").is_none() && v.get("planes").is_some());
        v
    };
    let height = |s: &Session| built(&s.model.families["Shelf"], "A").2[2];
    for policy in ["version", "version_and_values"] {
        let mut s = Session::new();
        run(&mut s, "family", knob(50.0));
        run(
            &mut s,
            "family",
            json!({"name": "Shelf", "category": "generic", "types": {"A": {}}, "nested": [{"family": "Knob", "type": "K", "at": [0, 0, 0]}],
                   "forms": [{"plane": "xy", "profile": ring(0.0, 0.0, 10.0, 10.0), "from": 0, "to": 10}]}),
        );
        assert!(s.model.families["Knob"].shared);
        give(&mut s, "Knob.json", &saved(120.0));
        run(&mut s, "family", json!({"path": "Knob.json", "overwrite": policy}));
        assert!(s.model.families["Knob"].shared, "{policy}");
        assert!((height(&s) - 120.0).abs() < 0.01, "{policy}: {}", height(&s));
        // And at a later change of it.
        run(&mut s, "family", json!({"name": "Knob", "forms": knob(70.0)["forms"]}));
        assert!((height(&s) - 70.0).abs() < 0.01, "{policy}: {}", height(&s));
        // One that says it isn't shared is not, and the shelf keeps the copy it has.
        let mut own = saved(30.0);
        own["shared"] = json!(false);
        give(&mut s, "Own.json", &own);
        run(&mut s, "family", json!({"path": "Own.json", "name": "Knob", "overwrite": policy}));
        assert!(!s.model.families["Knob"].shared, "{policy}");
        assert!((height(&s) - 70.0).abs() < 0.01, "{policy}: {}", height(&s));
    }
}

#[test]
fn a_file_of_ours_merged_over_a_family_turns_cutting_off_and_leaves_its_references() {
    let mut s = Session::new();
    let mut file = json!({"category": "furniture", "types": {"A": {}}, "cut_in_views": true,
        "references": [{"name": "Left", "axis": "x", "at": 0, "origin": true}, {"name": "Right", "axis": "x", "at": 600}],
        "forms": [{"plane": "xy", "profile": ring(0.0, 0.0, 100.0, 100.0), "from": 0, "to": 50}]});
    give(&mut s, "Table.json", &file);
    run(&mut s, "family", json!({"path": "Table.json"}));
    assert_eq!(s.model.families["Table"].cut_in_views, Some(true));
    let planes = s.model.families["Table"].planes.clone();
    file.as_object_mut().unwrap().retain(|k, _| k != "cut_in_views" && k != "references");
    give(&mut s, "Table.json", &file);
    run(&mut s, "family", json!({"path": "Table.json"}));
    let f = &s.model.families["Table"];
    assert_eq!(f.cut_in_views, None);
    assert_eq!((&f.planes, f.planes_in_order), (&planes, true));
    // Said to be none, they go.
    run(&mut s, "family", json!({"name": "Table", "references": null}));
    assert!(s.model.families["Table"].planes.iter().all(|q| q.datum()));
}

const LEFT: &str = "11111111-1111-4111-8111-000000000001";
const RIGHT: &str = "11111111-1111-4111-8111-000000000002";
const SIDE: &str = "11111111-1111-4111-8111-000000000003";

/// A plane across x, `x` along it, as `ref_planes` takes it.
fn across_x(guid: &str, name: &str, x: f64) -> Value {
    json!({"guid": guid, "name": name, "start": [x, -1000, 0], "end": [x, 1000, 0], "up": [0, 0, 1]})
}

/// `Block`, in today's words, its planes placed in order: `Left` and `Right`, `Width` apart by a dimension from the right one to
/// the left one that says no `sense`; `Side`, 40 past `Left`; a form as high as they are apart.
fn block(s: &mut Session) {
    let mut side = across_x(SIDE, "Side", -410.0);
    side["place"] = json!("ref(Left) + 40");
    run(
        s,
        "family",
        json!({"name": "Block", "category": "generic", "types": {"A": {}}, "parameters": [{"name": "Width", "value": 900}],
               "ref_planes": [across_x(LEFT, "Left", -450.0), across_x(RIGHT, "Right", 450.0), side], "planes_in_order": true,
               "dimensions": [{"refs": [{"plane": RIGHT}, {"plane": LEFT}], "at": [0, -200, 0], "label": "Width"}],
               "forms": [{"plane": "xy", "profile": ring(0.0, 0.0, 10.0, 10.0), "from": 0, "to": "ref(Right) - ref(Left)"}]}),
    );
}

#[test]
fn a_new_dimension_that_says_no_sense_measures_the_way_its_planes_are_drawn() {
    let mut s = Session::new();
    block(&mut s);
    let senses = |s: &Session, name: &str| s.model.families[name].dimensions.iter().map(|d| d.sense.clone()).collect::<Vec<_>>();
    assert_eq!(senses(&s, "Block"), [Some(vec![-1])]);
    assert!((built(&s.model.families["Block"], "A").2[2] - 900.0).abs() < 0.01);
    // One added between planes named by their ids, either way; one that says its sense, or that it has none, is as it says.
    let id = |s: &Session, name: &str| s.model.families["Block"].planes.iter().find(|q| q.name == name).unwrap().id;
    let (left, right) = (id(&s, "Left"), id(&s, "Right"));
    for (refs, said, want) in [
        ([right, left], None, Some(vec![-1])),
        ([left, right], None, None),
        ([left, right], Some(json!([1])), Some(vec![1])),
        ([right, left], Some(Value::Null), None),
    ] {
        let mut d = json!({"refs": [{"plane": refs[0]}, {"plane": refs[1]}], "at": [0, -300, 0]});
        if let Some(said) = said {
            d["sense"] = said;
        }
        run(&mut s, "family", json!({"name": "Block", "dimension": d}));
        assert_eq!(senses(&s, "Block").pop(), Some(want), "{d}");
    }
    // Turned round, it measures the other way.
    let first = s.model.families["Block"].dimensions[0].guid;
    run(&mut s, "family", json!({"name": "Block", "dimension": {"guid": first, "refs": [{"plane": LEFT}, {"plane": RIGHT}]}}));
    assert_eq!(senses(&s, "Block")[0], None);
}

#[test]
fn a_dimension_in_our_words_or_there_already_keeps_that_it_says_no_sense() {
    let mut s = Session::new();
    // From the right one to the left one, said toward +: drawn the other way round.
    run(
        &mut s,
        "family",
        json!({"name": "Old", "category": "generic", "types": {"A": {}}, "parameters": [{"name": "Width", "value": 600}],
               "references": [{"name": "Left", "axis": "x", "at": 0}, {"name": "Right", "axis": "x", "at": 600}],
               "dimensions": [{"refs": ["Right", "Left"], "label": "Width"}],
               "forms": [{"plane": "xy", "profile": ring(0.0, 0.0, 10.0, 10.0), "from": 0, "to": 10}]}),
    );
    let only = |s: &Session| s.model.families["Old"].dimensions[0].clone();
    let d = only(&s);
    assert_eq!((&d.sense, s.model.families["Old"].sense_between(&d.refs)), (&None, Some(vec![-1])));
    // Its line moved, then all of them sent back as they are read.
    run(&mut s, "family", json!({"name": "Old", "dimension": {"guid": d.guid, "at": [0, -500, 0]}}));
    assert_eq!((only(&s).sense, only(&s).at), (None, [0.0, -500.0, 0.0]));
    let list = serde_json::to_value(&s.model.families["Old"].dimensions).unwrap();
    run(&mut s, "family", json!({"name": "Old", "dimensions": list}));
    assert_eq!(only(&s).sense, None);
}

#[test]
fn a_plane_called_otherwise_is_followed_by_the_formulas_that_read_it() {
    let mut s = Session::new();
    block(&mut s);
    let to = |s: &Session| s.model.families["Block"].forms[0].to.clone();
    let place = |s: &Session| s.model.families["Block"].planes.iter().find(|q| q.name == "Side").unwrap().place.clone();
    let formula = |f: &str| Expr::Formula(f.into());
    run(&mut s, "family", json!({"name": "Block", "ref_plane": {"guid": LEFT, "name": "West"}}));
    assert_eq!((to(&s), place(&s)), (formula("ref(Right) - ref(West)"), Some(formula("ref(West) + 40"))));
    // The two change names with each other. What is sent with that says the names they have after it, and stays so; what the
    // family held follows.
    let mut side = across_x(SIDE, "Side", -410.0);
    side["place"] = json!("ref(Right) + 40");
    let planes = json!([across_x(LEFT, "Right", -450.0), across_x(RIGHT, "West", 450.0), side]);
    run(&mut s, "family", json!({"name": "Block", "ref_planes": planes}));
    assert_eq!((to(&s), place(&s)), (formula("ref(West) - ref(Right)"), Some(formula("ref(Right) + 40"))));
    // A formula sent with a plane's name of before, which none has now, follows too.
    let form = s.model.families["Block"].forms[0].guid;
    let sent = json!({"guid": form, "to": "ref(West) - ref(Right) + 0"});
    run(&mut s, "family", json!({"name": "Block", "ref_plane": {"guid": LEFT, "name": "Left"}, "form": sent}));
    assert_eq!((to(&s), place(&s)), (formula("ref(West) - ref(Left) + 0"), Some(formula("ref(Left) + 40"))));
    assert!((built(&s.model.families["Block"], "A").2[2] - 900.0).abs() < 0.01);
}

#[test]
fn a_plane_a_formula_reads_stays_until_the_formula_is_changed() {
    let mut s = Session::new();
    block(&mut s);
    let before = s.model.families["Block"].clone();
    let e = s.execute("family", &json!({"name": "Block", "delete_ref_plane": [LEFT]})).unwrap_err();
    assert!(e.contains("`Left`") && e.contains("form 1") && e.contains("ref(Left)"), "{e}");
    assert_eq!(s.model.families["Block"], before);
    // The form no longer reads it, and the plane it places goes with it, whichever is said first.
    let form = json!({"guid": before.forms[0].guid, "to": 100});
    run(&mut s, "family", json!({"name": "Block", "form": form, "delete_ref_plane": [LEFT, SIDE]}));
    let f = &s.model.families["Block"];
    let own: Vec<&str> = f.planes.iter().filter(|q| !q.datum()).map(|q| q.name.as_str()).collect();
    assert_eq!((own, f.dimensions.len()), (vec!["Right"], 0));
}

/// A plane across x as `ref_planes` takes it, saying neither an id nor a GUID.
fn bare(name: &str, x: f64) -> Value {
    json!({"name": name, "start": [x, -1000, 0], "end": [x, 1000, 0], "up": [0, 0, 1]})
}

/// `Pair`: `Left` at 0 and `Right` at 600, placed in order, and a form as high as they are apart.
fn pair(s: &mut Session) {
    let form = json!({"plane": "xy", "profile": ring(0.0, 0.0, 10.0, 10.0), "from": 0, "to": "ref(Right) - ref(Left)"});
    let planes = json!([across_x(LEFT, "Left", 0.0), across_x(RIGHT, "Right", 600.0)]);
    run(
        s,
        "family",
        json!({"name": "Pair", "category": "generic", "types": {"A": {}}, "ref_planes": planes, "planes_in_order": true, "forms": [form]}),
    );
}

#[test]
fn planes_given_with_no_guid_are_the_ones_of_their_names() {
    let (left, right, new) = (|| bare("Left", 0.0), || bare("Right", 600.0), || bare("New", -100.0));
    let formula = |f: &str| Expr::Formula(f.into());
    // What is sent, what the form's formula says after, and where the planes `Left` and `Right` were are now.
    for (planes, to, at) in [
        (vec![new(), left(), right()], "ref(Right) - ref(Left)", [1, 2]),
        (vec![right(), left()], "ref(Right) - ref(Left)", [1, 0]),
        // The one left of each is called otherwise, wherever it is listed.
        (vec![right(), bare("West", 0.0)], "ref(Right) - ref(West)", [1, 0]),
    ] {
        let mut s = Session::new();
        pair(&mut s);
        run(&mut s, "family", json!({"name": "Pair", "ref_planes": planes}));
        let f = &s.model.families["Pair"];
        assert_eq!(f.forms[0].to, formula(to), "{planes:?}");
        assert!((built(f, "A").2[2] - 600.0).abs() < 0.01, "{planes:?}");
        let own: Vec<String> = f.planes.iter().filter(|q| !q.datum()).map(|q| q.guid.to_string()).collect();
        assert_eq!([&own[at[0]], &own[at[1]]], [LEFT, RIGHT], "{planes:?}");
    }
    // One left out for a new plane of its name is read there.
    let mut s = Session::new();
    pair(&mut s);
    run(&mut s, "family", json!({"name": "Pair", "ref_planes": [across_x(SIDE, "Left", 100.0), across_x(RIGHT, "Right", 600.0)]}));
    assert!((built(&s.model.families["Pair"], "A").2[2] - 500.0).abs() < 0.01);
    // One left out goes, refused while the form reads it; so is one of two that could each be it.
    for planes in [vec![right()], vec![bare("West", 0.0), right(), new()]] {
        let mut s = Session::new();
        pair(&mut s);
        let before = s.model.families["Pair"].clone();
        let e = s.execute("family", &json!({"name": "Pair", "ref_planes": planes})).unwrap_err();
        assert!(e.contains("`Left`") && e.contains("form 1") && e.contains("ref(Left)"), "{e}");
        assert_eq!(s.model.families["Pair"], before);
        // Read no longer, it goes in the same call.
        let form = json!({"guid": before.forms[0].guid, "to": "ref(Right)"});
        run(&mut s, "family", json!({"name": "Pair", "ref_planes": planes, "form": form}));
        assert_eq!(s.model.families["Pair"].forms[0].to, formula("ref(Right)"));
    }
}

#[test]
fn a_plane_may_take_the_name_of_one_that_goes() {
    let mut s = Session::new();
    pair(&mut s);
    // `Right` is called `Left` and the one there was goes: refused while the form reads that one, by the name it has.
    let call = json!({"name": "Pair", "ref_plane": {"guid": RIGHT, "name": "Left"}, "delete_ref_plane": [LEFT]});
    let e = s.execute("family", &call).unwrap_err();
    assert!(e.contains("plane `Left`") && e.contains("- ref(Left)`") && !e.contains("going"), "{e}");
    // Reading only the one that stays, the form follows its name; left out of the whole list, the other goes as well.
    let form = s.model.families["Pair"].forms[0].guid;
    run(&mut s, "family", json!({"name": "Pair", "form": {"guid": form, "to": "ref(Right)"}}));
    let whole = json!({"name": "Pair", "ref_planes": [across_x(RIGHT, "Left", 600.0)]});
    for call in [call, whole] {
        let mut s = {
            let mut c = Session::new();
            c.model = std::sync::Arc::clone(&s.model);
            c
        };
        run(&mut s, "family", call);
        let f = &s.model.families["Pair"];
        assert_eq!(f.forms[0].to, Expr::Formula("ref(Left)".into()));
        let own: Vec<(&str, String)> = f.planes.iter().filter(|q| !q.datum()).map(|q| (q.name.as_str(), q.guid.to_string())).collect();
        assert_eq!(own, [("Left", RIGHT.to_string())]);
        assert!((built(f, "A").2[2] - 600.0).abs() < 0.01);
    }
}

#[test]
fn a_family_sent_as_it_is_read_under_another_name_measures_the_same() {
    let mut s = Session::new();
    // Said toward +, from the right one to the left one: drawn the other way round.
    run(
        &mut s,
        "family",
        json!({"name": "Old", "category": "generic", "types": {"A": {}}, "parameters": [{"name": "Width", "value": 600}],
               "references": [{"name": "Left", "axis": "x", "at": 0}, {"name": "Right", "axis": "x", "at": 600}],
               "dimensions": [{"refs": ["Right", "Left"], "label": "Width"}],
               "forms": [{"plane": "xy", "profile": ring(0.0, 0.0, 10.0, 10.0), "from": 0, "to": 10}]}),
    );
    let mut read = run(&mut s, "family", json!({"name": "Old"}))["family"].clone();
    assert_eq!(read["dimensions"][0].get("sense"), Some(&Value::Null));
    read["name"] = json!("Old 2");
    run(&mut s, "family", read);
    let placed = |name: &str| {
        let f = &s.model.families[name];
        let at = f.placed_planes(&f.values("A", &BTreeMap::new()).unwrap()).unwrap();
        f.planes.iter().filter(|q| !q.datum()).map(|q| at[&q.guid]).collect::<Vec<_>>()
    };
    assert_eq!(s.model.families["Old 2"].dimensions[0].sense, None);
    assert_eq!(placed("Old 2"), placed("Old"));
}

#[test]
fn values_a_nested_part_cannot_be_built_at_are_refused_and_one_held_is_worked_on() {
    let mut s = Session::new();
    let shelf = json!({"category": "furniture", "parameters": [{"name": "W", "value": 500}], "types": {"S": {}},
        "forms": [{"profile": [[0, 0], ["W", 0], ["W", 300], [0, 300]], "to": 20}]});
    run(
        &mut s,
        "family",
        json!({"name": "Cabinet", "category": "furniture", "parameters": [{"name": "Width", "value": 600, "instance": true}],
               "types": {"A": {}}, "forms": [{"profile": [[0, 0], ["Width", 0], ["Width", 300], [0, 300]], "to": 20}],
               "nested": [{"name": "Shelf", "family": shelf}],
               "nested_instances": [{"family": "Shelf", "type": "S", "params": {"W": "Width - 100"}}]}),
    );
    run(&mut s, "component", json!({"family": "Cabinet", "type": "A", "at": [0, 0]}));
    let id = s.model.elements.iter().find(|(_, e)| e.category() == "component").map(|(id, _)| *id).unwrap();
    let e = s.execute("modify", &json!({"id": id, "params": {"Width": 100}})).unwrap_err();
    assert!(e.contains("nested instance 1"), "{e}");
    // A project may hold one: it is moved and copied, and given values it can be built at.
    let Some(crate::model::Element::Component(c)) = s.model_mut().elements.get_mut(id) else { panic!("no component {id}") };
    c.params.insert("Width".into(), json!(100));
    run(&mut s, "move", json!({"ids": [id], "by": [1000, 0]}));
    run(&mut s, "copy", json!({"ids": [id], "by": [2000, 0]}));
    run(&mut s, "modify", json!({"id": id, "params": {"Width": 800}}));
}
