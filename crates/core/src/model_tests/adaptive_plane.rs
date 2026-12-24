//! Adaptive work planes' tests that need the Session or the 3D view's camera (moved out of `adaptive/plane_tests.rs`).

use crate::adaptive::{Definition, Evaluated, Frame, WorkPlane};
use crate::family::{CENTER_FRONT_BACK, CENTER_LEFT_RIGHT, Family, PlaneRef, REF_LEVEL};
use crate::geom::v3::P3;
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn near(a: P3, b: P3) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() < 1e-9)
}

/// The old datums as an adaptive point named them, the plane each is now, and the frame `Datum::frame()` gave it, as it was.
fn old_datums() -> [(&'static str, Guid, Frame); 3] {
    [
        ("level", REF_LEVEL, Frame::default()),
        ("front_back", CENTER_FRONT_BACK, Frame { origin: [0.; 3], x: [1., 0., 0.], y: [0., 0., 1.], z: [0., -1., 0.] }),
        ("left_right", CENTER_LEFT_RIGHT, Frame { origin: [0.; 3], x: [0., 1., 0.], y: [0., 0., 1.], z: [1., 0., 0.] }),
    ]
}

type Guid = crate::ids::Guid;

/// A point's node, as one from before reference planes was held: on the world, its frame given, and the datum it was drawn on (none, no key).
fn old_point(id: &str, frame: Frame, datum: Option<&str>) -> Value {
    let mut host = json!({"type": "world", "frame": frame});
    if let Some(d) = datum {
        host["datum"] = json!(d);
    }
    json!({"id": id, "name": "Reference point", "operation": {"kind": "point", "host": host}})
}

/// The points of an adaptive family from before reference planes: one on each datum, as the old Definition::add_point_on put them, one with no datum, and one
/// hosted on the Front/Back point's XZ plane at an offset.
fn old_nodes() -> Vec<Value> {
    let [(l, _, level), (fb, _, front), (lr, _, side)] = old_datums();
    let mut nodes = vec![
        old_point("on_level", Frame { origin: [100., 200., 0.], ..level }, Some(l)),
        old_point("on_front", Frame { origin: [500., 0., 700.], ..front }, Some(fb)),
        old_point("on_side", Frame { origin: [0., 600., 700.], ..side }, Some(lr)),
        old_point("free", Frame::at([10., 20., 30.]), None),
    ];
    nodes.push(json!({"id": "hosted", "operation": {"kind": "point", "host": {"type": "plane", "point": "on_front", "plane": "xz"},
        "transform": {"offset": [40, 50, 0]}}}));
    nodes
}

#[test]
fn an_adaptive_family_from_before_planes_evaluates_its_points_where_it_did() {
    // A project saved now, made a file of 17 so the one step runs: its family without planes, its points naming datums
    // (read whatever the file's format).
    let mut s = crate::engine::Session::new();
    s.execute("family", &json!({"name": "Old", "types": {"A": {}}, "adaptive": {"nodes": []}})).unwrap();
    let mut file: Value = serde_json::from_str(&s.model.to_json().unwrap()).unwrap();
    file["format"] = json!(17);
    let families = file["families"].as_object_mut().expect("families by name");
    let family = families.values_mut().find(|f| f.get("adaptive").is_some()).expect("the adaptive family");
    family.as_object_mut().unwrap().remove("planes");
    family["adaptive"]["nodes"] = Value::Array(old_nodes());
    let (model, left_out) = crate::model::Model::read(&file.to_string()).expect("a file of 17 opens");
    assert!(left_out.is_empty(), "{left_out:?}");
    model.check().expect("and is sound");
    let f = &model.families["Old"];
    let d = f.adaptive.as_ref().unwrap();
    // Where the old evaluator put them: a point on the world at its frame, the hosted one on its host's XZ plane.
    let before: Definition = serde_json::from_value(json!({"nodes": old_nodes()})).unwrap();
    let (old, new) = (before.evaluate(&BTreeMap::new(), &before.preview), d.evaluate(&BTreeMap::new(), &d.preview));
    let expected: [(&str, P3); 5] = [
        ("on_level", [100., 200., 0.]),
        ("on_front", [500., 0., 700.]),
        ("on_side", [0., 600., 700.]),
        ("free", [10., 20., 30.]),
        ("hosted", [540., -50., 700.]),
    ];
    for (id, at) in expected {
        let (Some(Evaluated::Point { frame: a }), Some(Evaluated::Point { frame: b })) = (old.values.get(id), new.values.get(id)) else {
            panic!("{id} evaluates")
        };
        assert_eq!(a, b, "{id}: the same frame before and after");
        assert!(near(b.origin, at), "{id} at {:?}", b.origin);
    }
    // Each names its plane, and a point drawn on that plane now lands exactly where the old one is.
    let planes = f.plane_set();
    for (id, (_, guid, _)) in ["on_level", "on_front", "on_side"].into_iter().zip(old_datums()) {
        let on = WorkPlane::Plane(PlaneRef::Plane(guid));
        assert_eq!(d.work_plane(id), Some(on.clone()));
        let mut redrawn = d.clone();
        let at = new.origin(id).unwrap();
        let fresh = redrawn.add_point_on(&on, at, &new, planes).expect("drawn");
        assert_eq!(redrawn.nodes.iter().find(|n| n.id == fresh).unwrap().operation, d.nodes.iter().find(|n| n.id == id).unwrap().operation);
    }
    assert_eq!(d.work_plane("free"), None);
    // Saved and opened again, nothing moves.
    let (again, _) = crate::model::Model::read(&model.to_json().unwrap()).unwrap();
    assert_eq!(again.families["Old"].adaptive, f.adaptive);
}

/// A family with a named plane of its own 500 mm in front of Center (Front/Back), an unnamed one, and a reference line on
/// Ref. Level.
fn with_planes() -> Family {
    serde_json::from_value(json!({
        "types": {"A": {}},
        "planes": [
            {"guid": "1b2c3d4e-5f60-4a71-8b92-a3b4c5d6e7f8", "name": "Front", "start": [-1000, -500, 0], "end": [1000, -500, 0], "up": [0, 0, 1]},
            {"guid": "3d4e5f60-7182-4c93-8da4-c5d6e7f8091a", "start": [700, -1000, 0], "end": [700, 1000, 0], "up": [0, 0, 1]}
        ],
        "lines": [{"guid": "2c3d4e5f-6071-4b82-9ca3-b4c5d6e7f809", "start": [0, 0, 0], "end": [1000, 1000, 0]}],
        "adaptive": {"nodes": []}
    }))
    .expect("a family")
}

#[test]
fn pick_finds_a_named_plane_of_the_familys_own() {
    let f = with_planes();
    let d = f.adaptive.clone().unwrap();
    let r = d.evaluate(&BTreeMap::new(), &d.preview);
    // From the front, looking along +y: the plane at y = -500 is nearer the eye than Center (Front/Back).
    let cam = crate::view3d::Camera {
        azimuth: -90.,
        elevation: 10.,
        lens: None,
        target: [0., 0., 0.],
        scale: 0.2,
        width: 800,
        height: 600,
        shift: [0.0; 2],
        clip: None,
    };
    let room = ([-1500., -1500., -300.], [1500., 1500., 1500.]);
    let (x, y, _) = cam.project([200., -500., 600.]);
    let picked = r.pick_plane(f.plane_set(), &|o, n| cam.on((x, y), o, n), &|p| cam.project(p).2, 70., room);
    assert_eq!(picked, Some(WorkPlane::Plane(f.plane_set().listed()[3].0)));
}
