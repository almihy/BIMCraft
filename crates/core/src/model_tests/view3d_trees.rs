//! What picks in a 3D view after an edit (`view3d/gpu/trees.rs`): made from what picked before it, it finds what a view made whole
//! finds, the scene and its picture being the same too.

use std::sync::Arc;

use serde_json::{Value, json};

use crate::engine::Session;
use crate::graphics::Look;
use crate::model::Id;
use crate::oracle_tests::{Dice, edit, edit_more};
use crate::view3d::gpu::Mesh;
use crate::view3d::{AZIMUTH, Camera, ELEVATION, LENS, Scene};

/// A view as it stands: the scene, the mesh and what picks in it.
struct View {
    scene: Scene,
    mesh: Mesh,
}

const SIZE: (u32, u32) = (320, 240);

fn whole(s: &Session) -> View {
    let scene = Scene::new(&s.model);
    let mesh = Mesh::new(&scene, &Look::of_3d(&s.model)).unwrap();
    assert!(mesh.prepare_picking_cancellable(&|| false));
    View { scene, mesh }
}

/// The view after an edit from `before`, made from `was`, and held to the one made whole: the triangles, and from each of `sides`
/// (the third near and in perspective) the picture and what is picked, `apart` pixels from one another.
fn after(was: &View, before: &crate::model::Model, s: &Session, what: &str, sides: std::ops::Range<usize>, apart: usize) -> View {
    let look = Look::of_3d(&s.model);
    let scene = was.scene.update(before, &s.model);
    let mesh = Mesh::new(&scene, &look).unwrap();
    assert!(mesh.prepare_picking_from(Some(&was.mesh), &|| false));
    let fresh = whole(s);
    assert!(scene.tris == fresh.scene.tris && scene.spans == fresh.scene.spans, "{what}: the scene");
    let side = |turn: f64| fresh.scene.fit_in(AZIMUTH + turn, ELEVATION, SIZE.0, SIZE.1, &look);
    let near = fresh.scene.fit_from(Camera { lens: Some(LENS), ..side(0.0) }, &look);
    let all = [side(0.0), side(155.0), near.zoom_about(2.5, fresh.mesh.origin)];
    for cam in all.get(sides).unwrap() {
        assert!(scene.render_in(cam, &[], &look).png() == fresh.scene.render_in(cam, &[], &look).png(), "{what}: the picture");
        for y in (0..SIZE.1).step_by(apart) {
            for x in (0..SIZE.0).step_by(apart) {
                let (x, y) = (f64::from(x) + 0.5, f64::from(y) + 0.5);
                assert_eq!(mesh.pick(cam, &[], x, y), fresh.mesh.pick(cam, &[], x, y), "{what}: at {x}, {y}");
                let at = |m: &Mesh| m.surface(cam, &[], x, y).map(|p| (p.id, p.at, p.normal));
                assert_eq!(at(&mesh), at(&fresh.mesh), "{what}: the surface at {x}, {y}");
            }
        }
    }
    View { scene, mesh }
}

/// Runs `cmd` where it is taken, and holds the view after it.
fn held(s: &mut Session, was: View, cmd: &str, p: &Value, sides: std::ops::Range<usize>, apart: usize) -> View {
    let before = Arc::clone(&s.model);
    if s.execute(cmd, p).is_err() {
        return was;
    }
    after(&was, &before, s, &format!("{cmd} {p}"), sides, apart)
}

fn of(s: &Session, category: &str) -> Vec<Id> {
    s.model.elements.iter().filter(|(_, e)| e.category() == category).map(|(id, _)| *id).collect()
}

/// Edits whose neighbours change though their own records stay: a wall's ends at its corners, those that run into it, a roof's walls,
/// a level's elements, a slab's hole; one taken away and brought back.
#[test]
fn what_picks_after_an_edit_is_what_a_view_made_whole_picks() {
    let mut s = Session::new();
    s.script(crate::sample::SAMPLE).unwrap();
    let mut view = whole(&s);
    let (walls, level, roof) = (of(&s, "wall"), of(&s, "level")[0], of(&s, "roof")[0]);
    let edits = [
        ("move", json!({"ids": [walls[1]], "by": [0, 700]})),
        ("move", json!({"ids": [walls[4]], "by": [400, 0]})),
        ("modify", json!({"id": roof, "slope": 40})),
        ("modify", json!({"id": level, "elevation": 300})),
        ("shaft", json!({"boundary": [[3000, 2000], [4000, 2000], [4000, 3000], [3000, 3000]]})),
        ("delete", json!({"ids": [of(&s, "window")[0]]})),
        ("wall", json!({"points": [[-6000, -4000], [-6000, 9000], [14000, 9000]], "height": 1200})),
        ("graphics", json!({"view": "{3D}", "categories": {"walls": {"transparency": 50}}})),
        ("delete", json!({"ids": [walls[5]]})),
    ];
    let mut done = 0;
    for (cmd, p) in &edits {
        let model = Arc::clone(&s.model);
        view = held(&mut s, view, cmd, p, 0..3, 4);
        done += usize::from(!Arc::ptr_eq(&model, &s.model));
    }
    assert!(done >= 7, "{done} of {} edits were taken", edits.len());
    for step in ["undo", "undo", "redo", "undo"] {
        view = held(&mut s, view, step, &json!({}), 0..3, 4);
    }
}

/// A tower edited at random, an edit in four undone and one in eight brought back after, looked at from one side after another.
#[test]
fn what_picks_after_random_edits_is_what_a_view_made_whole_picks() {
    let model = crate::sample::tower::tower_on(crate::sample::tower::Plate::SMALL, 1).unwrap();
    for seed in [1u64, 2] {
        let mut s = Session::new();
        s.reset(model.clone(), None);
        let mut view = whole(&s);
        let mut dice = Dice(0x7e55_0b5e_c0de_0017 ^ seed);
        for n in 0..16 {
            let (cmd, p) = if n % 2 == 0 { edit(&mut s, &mut dice) } else { edit_more(&mut s, &mut dice) };
            view = held(&mut s, view, &cmd, &p, n % 3..n % 3 + 1, 10);
            if n % 4 == 3 {
                view = held(&mut s, view, "undo", &json!({}), 1..2, 10);
            }
            if n % 8 == 7 {
                view = held(&mut s, view, "redo", &json!({}), 2..3, 10);
            }
        }
    }
}

/// Only what came out otherwise is gone through again: the rest picks by what was made before.
#[test]
fn an_edit_makes_what_picks_again_only_for_what_it_changed() {
    let model = crate::sample::tower::tower_on(crate::sample::tower::Plate::SMALL, 2).unwrap();
    let mut s = Session::new();
    s.reset(model, None);
    let was = whole(&s);
    let before = Arc::clone(&s.model);
    let moved = of(&s, "wall").into_iter().any(|w| s.execute("move", &json!({"ids": [w], "by": [0, 200]})).is_ok());
    assert!(moved);
    let mesh = after(&was, &before, &s, "a wall moved", 0..1, 10).mesh;
    let (kept, all) = mesh.trees_of(&was.mesh);
    assert!(kept < all && (all - kept) * 20 < all, "{} of {all} made again", all - kept);
}
