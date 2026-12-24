//! `adaptive`'s tests that drive the Session (moved out of `adaptive/tests.rs`).

use crate::adaptive::frame::norm;
use crate::adaptive::{Placement, four_point_panel};
use crate::family::Piece;
use crate::geom::v3::{P3, sub};

fn near(a: P3, b: P3) {
    assert!(norm(sub(a, b)) < 1e-6, "{a:?} != {b:?}");
}

#[test]
fn adaptive_commands_capture_place_replay_modify_undo_and_persist() {
    use crate::engine::Session;
    use crate::model::{Element, Model};
    use serde_json::json;
    let mut s = Session::new();
    s.execute("family", &json!({"name":"Adaptive panel","types":{"A":{}},"adaptive":four_point_panel()})).unwrap();
    let created = s.execute("component", &json!({"family":"Adaptive panel","at":[100,200],"angle":30})).unwrap();
    let id = created["id"].clone();
    let capture=s.execute("adaptive_capture",&json!({"sources":[{"id":id,"host":{"type":"frame","point":"p1"}},{"id":id,"host":{"type":"frame","point":"p2"}},{"id":id,"host":{"type":"frame","point":"p3"}},{"id":id,"host":{"type":"frame","point":"p4"}}]})).unwrap();
    let captured: Placement = serde_json::from_value(capture.clone()).unwrap();
    assert_eq!(captured.frames.len(), 4);
    assert_eq!(captured.bindings.len(), 4);
    near(captured.frames[&1].origin, [100., 200., 0.]);
    assert_eq!(captured.frames[&1].z, captured.frames[&2].z, "points oriented to the instance share its axes");
    let batch = s
        .execute(
            "adaptive_place",
            &json!({"family":"Adaptive panel","placements":[{"at":[0,0],"adaptive":capture},{"at":[3000,0],"adaptive":captured}]}),
        )
        .unwrap();
    assert_eq!(batch["ids"].as_array().unwrap().len(), 2);
    let placed = batch["ids"][0].clone();
    let replay = s.execute("adaptive_evaluate", &json!({"id":placed})).unwrap();
    assert_eq!(replay["placement"], capture);
    let source = s.execute("adaptive_evaluate", &json!({"id":id})).unwrap();
    let mut failed = captured.clone();
    failed.frames.insert(2, failed.frames[&1]);
    s.execute("modify", &json!({"id":placed,"adaptive":failed})).unwrap();
    let failure = s.execute("adaptive_evaluate", &json!({"id":placed})).unwrap();
    assert!(failure["evaluation"]["diagnostics"].as_array().unwrap().iter().any(|d| d["warning"] == false));
    s.execute("undo", &json!({})).unwrap();
    assert_eq!(s.execute("adaptive_evaluate", &json!({"id":placed})).unwrap()["placement"], capture);
    assert_eq!(s.execute("adaptive_evaluate", &json!({"id":id})).unwrap(), source);
    let saved = s.model.to_json().unwrap();
    let (loaded, left_out) = Model::read(&saved).unwrap();
    assert!(left_out.is_empty(), "{left_out:?}");
    loaded.check().unwrap();
    assert!(saved.contains("\"adaptive\""), "the placements are in the file");
    let components =
        loaded.elements.values().filter_map(|e| if let Element::Component(c) = e { Some(c) } else { None }).collect::<Vec<_>>();
    assert_eq!(components.len(), 3);
    let mut cache = crate::component_geometry::Components::new(&loaded);
    for c in components {
        assert_eq!(cache.pieces(c), loaded.component_pieces(c));
    }
    let before = s.model.clone();
    assert!(
        s.execute("adaptive_place", &json!({"family":"Adaptive panel","placements":[{"at":[0,0],"adaptive":capture},{"at":[0,0]}]}))
            .is_err()
    );
    assert_eq!(serde_json::to_string(&*s.model).unwrap(), serde_json::to_string(&*before).unwrap());
}

/// Every corner of `pieces`, rounded to a hundredth of a millimetre and sorted, so two builds compare as sets of points.
fn corners(pieces: &[Piece]) -> Vec<[i64; 3]> {
    let mut out: Vec<[i64; 3]> =
        pieces.iter().flat_map(|p| p.tris.iter().flatten()).map(|q| q.map(|v| (v * 100.).round() as i64)).collect();
    out.sort();
    out.dedup();
    out
}

#[test]
fn placed_captured_frames_keep_their_world_points_wherever_the_instance_stands() {
    use crate::engine::Session;
    use crate::model::Element;
    use serde_json::json;
    let mut s = Session::new();
    s.execute("family", &json!({"name":"Adaptive panel","types":{"A":{}},"adaptive":four_point_panel()})).unwrap();
    let source = s.execute("component", &json!({"family":"Adaptive panel","at":[100,200],"angle":30,"offset":500})).unwrap()["id"].clone();
    let sources: Vec<_> = (1..=4).map(|n| json!({"id":source,"host":{"type":"frame","point":format!("p{n}")}})).collect();
    let capture = s.execute("adaptive_capture", &json!({ "sources": sources })).unwrap();
    let placed = s
        .execute(
            "adaptive_place",
            &json!({"family":"Adaptive panel","placements":[{"at":[3000,-500],"angle":-45,"offset":250,"adaptive":capture},{"adaptive":capture}]}),
        )
        .unwrap();
    let pieces = |id: &serde_json::Value| {
        let id = id.as_u64().unwrap();
        let Some(Element::Component(c)) = s.model.elements.get(id) else { panic!("{id} is a component") };
        corners(&s.model.component_pieces(c))
    };
    let want = pieces(&source);
    assert!(!want.is_empty());
    for id in placed["ids"].as_array().unwrap() {
        assert_eq!(pieces(id), want, "an instance placed on captured frames builds where they were captured");
    }
    // With no point given, an instance stands at its first frame's.
    let second = placed["ids"][1].as_u64().unwrap();
    let Some(Element::Component(c)) = s.model.elements.get(second) else { panic!() };
    let first: Placement = serde_json::from_value(capture).unwrap();
    assert!((c.at.0 - first.frames[&1].origin[0]).abs() < 1e-6 && (c.at.1 - first.frames[&1].origin[1]).abs() < 1e-6, "{:?}", c.at);
}
