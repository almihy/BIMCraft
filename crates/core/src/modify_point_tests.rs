//! `modify` of the Survey Point and the Project Base Point, which are no elements, by the ids their rows show: what it set of
//! them when they were elements it sets still. And of a room's type and of a pinned element's place; and what `type` takes.

use serde_json::{Value, json};

use crate::coordinates::Point;
use crate::engine::Session;
use crate::model::Id;

fn run(s: &mut Session, c: &str, p: Value) -> Value {
    s.execute(c, &p).unwrap_or_else(|e| panic!("{c} {p}: {e}"))
}

fn id(s: &Session, point: Point) -> Id {
    point.id(&s.model).unwrap()
}

/// What the Survey Point reads in shared coordinates.
fn reads(s: &Session) -> [f64; 3] {
    s.model.site().to_shared(s.model.coordinates.survey)
}

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6)
}

#[test]
fn modify_writes_a_base_points_parameters() {
    let mut s = Session::new();
    run(&mut s, "parameter", json!({"name": "Benchmark", "kind": "text", "categories": ["projectbasepoint"]}));
    let base = id(&s, Point::Base);
    let row = run(&mut s, "modify", json!({"id": base, "params": {"Benchmark": "A"}}));
    assert_eq!(s.model.coordinates.base_params.get("Benchmark"), Some(&json!("A")));
    assert_eq!((&row["id"], &row["params"]["Benchmark"]), (&json!(base), &json!("A")), "{row}");
    assert!(s.model.coordinates.survey_params.is_empty());
    // As the window's palette sends it; null takes the value away.
    let r = run(&mut s, "modify", json!({"ids": [base], "params": {"Benchmark": null}}));
    assert_eq!(r, json!({"modified": [base]}));
    assert!(s.model.coordinates.base_params.is_empty());
}

#[test]
fn modify_places_the_two_points_as_when_they_were_elements() {
    let mut s = Session::new();
    let (survey, base) = (id(&s, Point::Survey), id(&s, Point::Base));
    run(&mut s, "modify", json!({"id": survey, "east": 500_000.0, "north": 200_000.0, "height": 1000.0, "angle": 5}));
    assert!(near(reads(&s), [500_000.0, 200_000.0, 1000.0]), "{:?}", reads(&s));
    // Moved, clipped or not, it reads what it read: the shared system goes with it.
    run(&mut s, "modify", json!({"id": survey, "clipped": false, "at": [1000, 0]}));
    assert_eq!((s.model.coordinates.survey, s.model.coordinates.clipped), ([1000.0, 0.0, 0.0], false));
    assert!(near(reads(&s), [500_000.0, 200_000.0, 1000.0]), "{:?}", reads(&s));
    // The base point's angle turns the project about the Survey Point; its place says nothing of the site.
    run(&mut s, "modify", json!({"id": base, "angle": 30, "at": [0, 2000], "clipped": true, "east": 7.0}));
    assert_eq!((s.model.coordinates.base, s.model.site().rotation), ([0.0, 2000.0, 0.0], 30.0));
    assert!(near(reads(&s), [500_000.0, 200_000.0, 1000.0]), "{:?}", reads(&s));
    let e = s.execute("modify", &json!({"id": base, "nonsense": 1})).unwrap_err();
    assert!(e.contains("nonsense"), "{e}");
    // Pinned, it stays in plan, and takes what is no move.
    s.model_mut().coordinates.base_pinned = true;
    let e = s.execute("modify", &json!({"id": base, "at": [0, 0]})).unwrap_err();
    assert!(e.contains("Can't move pinned element.") && e.contains("`unpin`"), "{e}");
    run(&mut s, "modify", json!({"id": base, "elevation": 100}));
    assert_eq!(s.model.coordinates.base, [0.0, 2000.0, 100.0]);
}

#[test]
fn modify_gives_a_room_another_of_its_types() {
    let mut s = Session::new();
    run(&mut s, "type", json!({"category": "room", "name": "Wet Room"}));
    let room = run(&mut s, "room", json!({"point": [1000, 1000]}))["id"].as_u64().unwrap();
    let row = run(&mut s, "modify", json!({"id": room, "type": "Wet Room"}));
    assert_eq!(row["type"], json!("Wet Room"), "{row}");
}

#[test]
fn modify_refuses_what_places_a_pinned_stair_and_not_its_width() {
    let mut s = Session::new();
    let stair = run(&mut s, "stair", json!({"start": [0, 0], "angle": 0, "height": 3000}))["id"].as_u64().unwrap();
    run(&mut s, "pin", json!({"ids": [stair]}));
    let riser = |x: i32| json!({"riser": [[x, -500], [x, 500]]});
    for (key, to) in [
        ("path", json!([{"to": [9000, 0]}])),
        ("sketch", json!([riser(0), riser(280), riser(560)])),
        ("line", json!("left")),
        ("offset", json!(500)),
    ] {
        let mut p = json!({"id": stair});
        p[key] = to;
        let e = s.execute("modify", &p).unwrap_err();
        assert!(e.contains("Can't move pinned element."), "{key}: {e}");
    }
    let row = run(&mut s, "modify", json!({"id": stair, "width": 1300}));
    assert_eq!(row["width"].as_f64(), Some(1300.0), "{row}");
}

#[test]
fn a_wall_turned_with_a_pinned_door_says_it_cannot_be_rotated() {
    let mut s = Session::new();
    let wall = run(&mut s, "wall", json!({"points": [[0, 0], [5000, 0]]}))["ids"][0].as_u64().unwrap();
    let door = run(&mut s, "door", json!({"at": [2000, 0]}))["id"].as_u64().unwrap();
    run(&mut s, "pin", json!({"ids": [door]}));
    let e = s.execute("rotate", &json!({"ids": [wall], "about": [0, 0], "angle": 5})).unwrap_err();
    assert!(e.contains("Can't rotate pinned element."), "{e}");
}

#[test]
fn a_round_mullion_type_is_made_by_its_radius() {
    let mut s = Session::new();
    run(&mut s, "type", json!({"category": "mullion", "name": "50mm Radius", "round": true, "radius": 25}));
    let t = &s.model.types.mullion["50mm Radius"];
    assert!(t.round);
    assert_eq!(t.thickness, 50.0);
    // On any other type but a steel one it is a section's still.
    let e = s.execute("type", &json!({"category": "wall", "name": "Round", "thickness": 100, "radius": 25})).unwrap_err();
    assert!(e.contains("a steel section"), "{e}");
}

#[test]
fn a_room_or_stair_type_refuses_identity_data_it_has_no_place_for() {
    let mut s = Session::new();
    for category in ["room", "stair"] {
        // (`waist` is what a stair type needs; a room's has none and passes over it.)
        let e = s.execute("type", &json!({"category": category, "name": "New", "waist": 150, "type_mark": "R1"})).unwrap_err();
        assert!(e.contains("no identity data"), "{e}");
        // Empty, as a copy's dialog sends it, it is nothing.
        run(&mut s, "type", json!({"category": category, "name": "New", "waist": 150, "type_mark": null}));
    }
}
