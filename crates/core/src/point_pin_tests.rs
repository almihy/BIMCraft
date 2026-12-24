//! The survey point and the project base point under the commands that take elements: pinned, moved, listed; the georeference
//! taken away; a property line sketched; and a family's type renamed or deleted by the command.

use serde_json::{Value, json};

use crate::coordinates::Point;
use crate::engine::Session;
use crate::geom::P2;
use crate::model::{Element, Id, Model};

fn run(s: &mut Session, c: &str, p: Value) -> Value {
    s.execute(c, &p).unwrap_or_else(|e| panic!("{c} {p}: {e}"))
}

fn id(s: &Session, point: Point) -> Id {
    point.id(&s.model).unwrap()
}

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6)
}

#[test]
fn a_pinned_base_point_stays_pinned() {
    for (point, which) in [(Point::Base, "project"), (Point::Survey, "survey")] {
        let mut s = Session::new();
        let one = id(&s, point);
        assert_eq!(run(&mut s, "pin", json!({"ids": [one]})), json!({"pinned": [one], "already": []}));
        assert_eq!(run(&mut s, "pin", json!({"ids": [one]}))["already"], json!([one]));
        // From a file.
        let text = s.model.to_json().unwrap();
        let mut s = Session::new();
        *s.model_mut() = Model::read(&text).unwrap().0;
        let one = id(&s, point);
        let before = s.model.coordinates.clone();
        for (c, p) in [
            ("move", json!({"ids": [one], "by": [1000, 0]})),
            ("mirror", json!({"ids": [one], "axis": [[500, 0], [500, 1000]]})),
        ] {
            let e = s.execute(c, &p).unwrap_err();
            assert!(e.contains("Can't move pinned element.") && e.contains(&format!("`ids: [{one}]`")), "{c}: {e}");
        }
        let e = s.execute("rotate", &json!({"ids": [one], "about": [500, 0], "angle": 90})).unwrap_err();
        assert!(e.contains("Can't rotate pinned element."), "{e}");
        assert_eq!(s.model.coordinates, before);
        // `base_point` says where it stands, pinned or not, and it stays pinned.
        run(&mut s, "base_point", json!({"which": which, "east": 7000, "at": [0, 0]}));
        run(&mut s, "base_point", json!({"which": which, "at": [3000, 4000]}));
        assert_eq!(point.at(&s.model.coordinates), [3000.0, 4000.0, 0.0]);
        assert_eq!(run(&mut s, "pin", json!({"ids": [one]}))["already"], json!([one]));
        // Unpinned, it goes.
        assert_eq!(run(&mut s, "unpin", json!({"ids": [one]}))["unpinned"], json!([one]));
        run(&mut s, "base_point", json!({"which": which, "at": [1000, 2000]}));
        assert_eq!(point.at(&s.model.coordinates), [1000.0, 2000.0, 0.0]);
    }
}

#[test]
fn the_two_points_go_with_the_elements_taken_with_them() {
    let mut s = Session::new();
    let wall = run(&mut s, "wall", json!({"points": [[0, 0], [5000, 0]]}))["ids"][0].as_u64().unwrap();
    let base = id(&s, Point::Base);
    assert_eq!(run(&mut s, "move", json!({"ids": [wall, base], "by": [100, 200]})), json!({"moved": [wall, base]}));
    assert_eq!(s.model.coordinates.base, [100.0, 200.0, 0.0]);
    assert_eq!(s.model.wall(wall).unwrap().start, P2(100.0, 200.0));
    run(&mut s, "rotate", json!({"ids": [base], "about": [0, 0], "angle": 90}));
    assert!(near(s.model.coordinates.base, [-200.0, 100.0, 0.0]), "{:?}", s.model.coordinates.base);
    // An end is a wall's, not a point's.
    assert!(s.execute("move", &json!({"ids": [base], "by": [100, 0], "end": "start"})).is_err());
}

#[test]
fn elements_lists_the_two_points() {
    let mut s = Session::new();
    for point in [Point::Base, Point::Survey] {
        let r = run(&mut s, "elements", json!({"category": point.subcategory()}));
        assert_eq!((&r["count"], &r["elements"][0]["id"]), (&json!(1), &json!(id(&s, point))), "{r}");
    }
    assert_eq!(run(&mut s, "elements", json!({"category": "wall"}))["count"], json!(0));
}

#[test]
fn clearing_a_georeference_keeps_the_shared_coordinates() {
    let mut s = Session::new();
    let place = json!({"crs": "EPSG:31983", "eastings": 333_000_000.0, "northings": 7_400_000_000.0, "height": 760_000.0, "rotation": 30, "map_zone": "23S"});
    run(&mut s, "georeference", place);
    let corner = P2(12_000.0, 8_000.0);
    let before = s.model.shared(corner, 3000.0);
    let left = run(&mut s, "georeference", json!({"clear": true}));
    assert_eq!(left["georeference"]["eastings"], json!(333_000_000.0), "{left}");
    let g = s.model.georeference.clone().unwrap();
    assert!(g.crs.is_empty() && g.description.is_none() && g.map_zone.is_none(), "{g:?}");
    assert_eq!(s.model.shared(corner, 3000.0), before);
    // With no numbers there is nothing left to say.
    let mut s = Session::new();
    run(&mut s, "georeference", json!({"crs": "EPSG:31983"}));
    assert_eq!(run(&mut s, "georeference", json!({"clear": true})), json!({"georeference": null}));
}

#[test]
fn a_property_line_is_sketched_and_named() {
    let mut s = Session::new();
    // Out of order, and one side an arc.
    let sketch = json!([[[0, 0], [10000, 0]], [[10000, 8000], [0, 8000]], [[10000, 0], [10000, 8000], [12000, 4000]], [[0, 8000], [0, 0]]]);
    let r = run(&mut s, "property_line", json!({"sketch": sketch}));
    assert_eq!(r["name"], json!("Property Line 1"), "{r}");
    let Some(Element::PropertyLine(pl)) = s.model.elements.get(r["id"].as_u64().unwrap()) else { panic!("no property line") };
    assert_eq!(pl.points.len(), 4);
    assert_eq!(pl.points.iter().filter(|q| q[2] != 0.0).count(), 1, "{:?}", pl.points);
    let e = s.execute("property_line", &json!({"sketch": [[[0, 0], [10000, 0]], [[10000, 0], [10000, 8000]]]})).unwrap_err();
    assert!(e.contains("doesn't close"), "{e}");
    assert!(s.execute("property_line", &json!({"sketch": sketch, "points": [[0, 0], [1, 0], [1, 1]]})).is_err());
}

#[test]
fn graded_region_says_when_no_file_of_that_name_was_given() {
    let mut s = Session::new();
    let e = s.execute("graded_region", &json!({"source": "Ground.bimcraft"})).unwrap_err();
    assert!(e.contains("no file of that name was given"), "{e}");
    // A project's text is read as one, white space before it or not.
    let text = format!("\n {}", s.model.to_json().unwrap());
    let e = s.execute("graded_region", &json!({"source": text})).unwrap_err();
    assert!(e.contains("there is no toposolid there to grade"), "{e}");
}

#[test]
fn a_type_renamed_or_deleted_by_the_command_is_followed_in_forms() {
    let mut s = Session::new();
    let square = json!([[0, 0], [100, 0], [100, 100], [0, 100]]);
    run(
        &mut s,
        "family",
        json!({"name": "Post", "category": "generic", "types": {"Short": {}, "Tall": {}, "Wide": {}},
            "forms": [{"plane": "xy", "profile": square, "from": 0, "to": 1000}, {"plane": "xy", "profile": square, "from": 1000, "to": 2000, "types": ["Short", "Tall"]}]}),
    );
    let types = |s: &Session| s.model.families["Post"].forms.iter().map(|f| f.types.clone()).collect::<Vec<_>>();
    run(&mut s, "rename_type", json!({"family": "Post", "type": "Tall", "name": "High"}));
    assert_eq!(types(&s)[1], ["Short", "High"]);
    run(&mut s, "delete_type", json!({"family": "Post", "type": "High"}));
    assert_eq!(types(&s)[1], ["Short"]);
    assert!(!s.model.families["Post"].types.contains_key("High"));
}
