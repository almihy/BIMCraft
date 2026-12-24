//! `adaptive/edit`'s tests that drive the Session (moved out of `adaptive/edit_tests.rs`).

use crate::adaptive::Definition;
use crate::adaptive::frame;
use crate::engine::Session;
use crate::geom::v3::P3;
use crate::model::Element;
use serde_json::json;

fn near(a: P3, b: P3) {
    assert!(frame::norm(view3d_sub(a, b)) < 1e-6, "{a:?} != {b:?}");
}

fn view3d_sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// Four reference points drawn on the work plane, made adaptive in the order 3, 1, 2, 4 of drawing, a closed profile through
/// them, and a solid form from it.
fn drawn() -> (Definition, [String; 4], String, String) {
    let mut d = Definition::default();
    let p = [[0., 0., 0.], [1000., 0., 0.], [1000., 800., 0.], [0., 800., 0.]].map(|at| d.add_point(at));
    for k in [2, 0, 1, 3] {
        d.make_adaptive(&p[k]).unwrap();
    }
    let profile = d.add_chain(&p, true).unwrap();
    let form = d.create_form(std::slice::from_ref(&profile), 200., false).unwrap();
    d.check().unwrap();
    (d, p, profile, form)
}

#[test]
fn an_instances_adaptive_point_moves_to_where_its_grip_is_dragged_in_one_undo_step() {
    let mut s = Session::new();
    let (d, ..) = drawn();
    s.execute("family", &json!({"name":"Drawn panel","types":{"A":{}},"adaptive":d})).unwrap();
    let id =
        s.execute("component", &json!({"family":"Drawn panel","at":[100,200],"angle":30,"offset":500})).unwrap()["id"].as_u64().unwrap();
    let points = |s: &Session| {
        let Some(Element::Component(c)) = s.model.elements.get(id) else { panic!() };
        s.model.adaptive_points(c)
    };
    let before = points(&s);
    assert_eq!(before.len(), 4);
    s.execute("adaptive_move", &json!({"id": id, "number": 3, "to": [5000, 0, 700]})).unwrap();
    let after = points(&s);
    for ((n, a), (_, b)) in before.iter().zip(&after) {
        if *n == 3 {
            near(b.origin, [5000., 0., 700.]);
            near(b.z, a.z);
        } else {
            near(b.origin, a.origin);
        }
    }
    s.execute("undo", &json!({})).unwrap();
    assert_eq!(points(&s), before);
    assert!(s.execute("adaptive_move", &json!({"id": id, "number": 9, "to": [0, 0, 0]})).is_err());
    assert!(s.execute("adaptive_move", &json!({"id": id, "number": 1, "to": [0, 0]})).is_err());
    assert!(s.execute("adaptive_move", &json!({"id": id, "number": 1, "to": [1e12, 0, 0]})).is_err());
}
