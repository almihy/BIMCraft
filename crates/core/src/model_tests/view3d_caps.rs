//! The section box's caps' tests (`render`'s `view3d/caps.rs`), which drive the Session.

use crate::engine::Session;
use crate::geom::P2;
use crate::geom::v3::P3;
use crate::graphics::{Detail, Look};
use crate::model::{Element, Id};
use crate::render::Rgb;
use crate::view3d::{AZIMUTH, CapSource, CapTri, Caps, EDGE, ELEVATION, Scene};
use serde_json::json;
use std::sync::Arc;

/// One face's cuts, as `CapSource` holds them.
type Cuts = Arc<Vec<(usize, Vec<P2>)>>;

/// The sample house with a section box from its least corner to `f` of the way across what it holds.
fn boxed(f: [f64; 3]) -> Session {
    let mut s = Session::new();
    s.script(crate::sample::SAMPLE).unwrap();
    s.execute("section_box", &json!({"on": true})).unwrap();
    let (lo, hi) = Look::of_3d(&s.model).section_box().unwrap();
    let to: [f64; 3] = std::array::from_fn(|k| lo[k] + (hi[k] - lo[k]) * f[k]);
    s.execute("section_box", &json!({"min": lo, "max": to})).unwrap();
    s
}

fn caps_of(s: &Session) -> Caps {
    CapSource::new(&s.model).caps(&s.model, &Look::of_3d(&s.model), (100.0, Detail::Fine))
}

fn category(s: &Session, id: Id) -> &'static str {
    s.model.elements.get(id).map_or("", Element::category)
}

#[test]
fn a_section_box_caps_what_it_cuts_each_layer_in_its_material_with_its_cut_pattern() {
    let s = boxed([0.6, 0.7, 0.45]);
    let (lo, hi) = Look::of_3d(&s.model).section_box().unwrap();
    let caps = caps_of(&s);
    assert!(!caps.is_empty(), "the box cuts the house");
    // Every cap lies on a face of the box, inside it.
    for t in &caps.tris {
        let on = (0..3).any(|k| t.p.iter().all(|p| (p[k] - lo[k]).abs() < 1e-6) || t.p.iter().all(|p| (p[k] - hi[k]).abs() < 1e-6));
        assert!(on, "{:?} is off the box's faces", t.p);
        for p in t.p {
            assert!((0..3).all(|k| p[k] >= lo[k] - 1e-6 && p[k] <= hi[k] + 1e-6), "{p:?} is outside the box");
        }
    }
    // A wall cut, in more than one colour: its layers'.
    let walls: Vec<&CapTri> = caps.tris.iter().filter(|t| category(&s, t.owner) == "wall").collect();
    assert!(!walls.is_empty(), "the box cuts walls");
    let wall = walls[0].owner;
    let colours: std::collections::BTreeSet<(u8, u8, u8)> =
        walls.iter().filter(|t| t.owner == wall).map(|t| (t.color.0, t.color.1, t.color.2)).collect();
    assert!(colours.len() >= 2, "a compound wall's layers each in their material: {colours:?}");
    // Over them, the layers' cut patterns in ink, besides the outlines in the edges' colour.
    assert!(caps.lines.iter().any(|(_, c, _)| *c == Rgb(25, 25, 25)), "no cut pattern drawn");
    assert!(caps.lines.iter().any(|(_, c, _)| *c == EDGE), "no outline drawn");
    // The floor is cut too, and nothing without a box.
    assert!(caps.tris.iter().any(|t| category(&s, t.owner) == "floor"));
    let mut off = s;
    off.execute("section_box", &json!({"on": false})).unwrap();
    assert!(caps_of(&off).is_empty());
}

#[test]
fn a_view_s_cut_pattern_override_fills_the_caps_of_what_it_names() {
    let mut s = boxed([0.6, 0.7, 0.45]);
    let style = json!({"foreground": {"pattern": "Horizontal", "color": [220, 0, 0]}, "background": {"pattern": "Solid fill", "color": [30, 180, 50]}});
    s.execute("graphics", &json!({"view": "{3D}", "categories": {"wall": {"cut": style}}})).unwrap();
    let caps = caps_of(&s);
    let walls: Vec<&CapTri> = caps.tris.iter().filter(|t| category(&s, t.owner) == "wall").collect();
    assert!(!walls.is_empty() && walls.iter().all(|t| t.color == Rgb(30, 180, 50)), "the background fills them");
    assert!(caps.lines.iter().any(|(_, c, o)| *c == Rgb(220, 0, 0) && category(&s, *o) == "wall"), "the foreground's lines");
    assert!(caps.tris.iter().filter(|t| category(&s, t.owner) == "floor").all(|t| t.color != Rgb(30, 180, 50)), "floors as they were");
    // Hidden in the view, not capped.
    s.execute("graphics", &json!({"view": "{3D}", "categories": {"wall": {"hidden": true}}})).unwrap();
    assert!(caps_of(&s).tris.iter().all(|t| category(&s, t.owner) != "wall"));
}

#[test]
fn moving_one_face_of_the_box_cuts_again_only_along_that_face() {
    let s = boxed([0.6, 0.7, 0.45]);
    let source = CapSource::new(&s.model);
    let look = Look::of_3d(&s.model);
    let (lo, hi) = look.section_box().unwrap();
    let first = source.caps(&s.model, &look, (100.0, Detail::Fine));
    let held: Vec<Cuts> = (0..3).flat_map(|k| [source.face(k, lo[k]), source.face(k, hi[k])]).collect();
    let higher = [hi[0], hi[1], hi[2] + 300.0];
    let moved = source.caps(&s.model, &Look::of_3d(&s.model).with_section_box(Some((lo, higher))), (100.0, Detail::Fine));
    assert_ne!(first, moved, "the caps follow the face");
    for (i, k) in (0..3).flat_map(|k| [(2 * k, lo[k]), (2 * k + 1, hi[k])].map(|(i, at)| (i, (k, at)))) {
        let now = source.face(k.0, k.1);
        assert!(Arc::ptr_eq(&held[i], &now), "face {i} was cut again");
    }
    // And as a box made afresh caps it.
    let mut again = s;
    again.execute("section_box", &json!({"min": lo, "max": higher})).unwrap();
    assert_eq!(caps_of(&again), moved);
}

#[test]
fn the_picture_shows_the_caps_solid_and_picks_what_they_cut() {
    let s = boxed([0.6, 0.7, 0.45]);
    let look = Look::of_3d(&s.model);
    let scene = Scene::new(&s.model);
    let cam = scene.fit_in(AZIMUTH, ELEVATION, 480, 360, &look);
    let hollow = scene.render_in(&cam, &[], &look);
    let mut solid = hollow.clone();
    let caps = caps_of(&s);
    solid.capped(&cam, &caps, &[], &look);
    let changed: Vec<(f64, f64)> = (0..360)
        .flat_map(|y| (0..480).map(move |x| (f64::from(x) + 0.5, f64::from(y) + 0.5)))
        .filter(|&(x, y)| hollow.color(x, y) != solid.color(x, y))
        .collect();
    assert!(changed.len() > 200, "only {} pixels capped", changed.len());
    let capped: std::collections::BTreeSet<Id> = caps.tris.iter().map(|t| t.owner).collect();
    let picked = changed.iter().filter(|(x, y)| solid.pick(*x, *y).is_some_and(|id| capped.contains(&id))).count();
    assert!(picked * 2 > changed.len(), "a cap picks what it cuts: {picked} of {}", changed.len());
}

/// How long a tower's solids take to find, and a moved face to cut: `cargo test --release -p bimcraft-core caps_on_a_tower -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement"]
fn caps_on_a_tower() {
    let m = crate::sample::highrise(30).unwrap();
    let (lo, hi) = m.model_box().unwrap();
    let mid: P3 = std::array::from_fn(|k| (lo[k] + hi[k]) / 2.0);
    let at = std::time::Instant::now();
    let source = CapSource::new(&m);
    println!("{} pieces found in {:?}", source.pieces.len(), at.elapsed());
    let look = Look::default().with_section_box(Some((lo, mid)));
    let at = std::time::Instant::now();
    let caps = source.caps(&m, &look, (100.0, Detail::Fine));
    println!("six faces cut: {} triangles, {} lines in {:?}", caps.tris.len(), caps.lines.len(), at.elapsed());
    for step in 1..=3 {
        let top = [mid[0], mid[1], mid[2] - 500.0 * f64::from(step)];
        let at = std::time::Instant::now();
        let caps = source.caps(&m, &Look::default().with_section_box(Some((lo, top))), (100.0, Detail::Fine));
        println!("top moved: {} triangles, {} lines in {:?}", caps.tris.len(), caps.lines.len(), at.elapsed());
    }
}
