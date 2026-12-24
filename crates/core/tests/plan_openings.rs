//! A plan's openings in its walls, and what its rooms' colours lie over, through the same commands used by the CLI and MCP.
#[cfg(test)]
mod tests {
    use bimcraft_core::engine::Session;
    use bimcraft_core::render::{Drawing, Prim, View, draw};
    use serde_json::{Value, json};

    fn run(s: &mut Session, command: &str, params: Value) -> Value {
        s.execute(command, &params).unwrap_or_else(|e| panic!("{command} {params}: {e}"))
    }

    /// The stretches of the two faces of a wall 200 thick from (0, 0) to (4000, 0), with a door 900 wide of a family in its
    /// middle, as its plan draws them: the face's side (1 the exterior's, -1 the interior's), from and to along the wall. The
    /// family is a leaf well inside the wall, `cut` where it says one, and `void` before the leaf where it has one.
    fn faces(cut: Option<Value>, void: Option<Value>) -> Vec<(f64, f64, f64)> {
        let mut s = Session::new();
        let leaf =
            json!({"profile": [["-Width / 2", -20], ["Width / 2", -20], ["Width / 2", 20], ["-Width / 2", 20]], "from": 0, "to": "Height"});
        let mut family = json!({
            "name": "Plain door",
            "category": "door",
            "operation": "swing",
            "parameters": [{"name": "Width", "value": 900}, {"name": "Height", "value": 2100}],
            "types": {"900": {}},
            "forms": void.into_iter().chain([leaf]).collect::<Vec<_>>()
        });
        if let Some(cut) = cut {
            family["cut"] = cut;
        }
        run(&mut s, "family", family);
        run(&mut s, "wall", json!({"points": [[0, 0], [4000, 0]]}));
        run(&mut s, "door", json!({"at": [2000, 0], "family": "Plain door", "type": "900"}));
        let level = s.model.levels()[0].0;
        let view = View { angle: 0.0, scale: 0.1, cx: 2000.0, cy: 0.0, width: 600, height: 300 };
        along_faces(&draw(&s.model, level, view), None)
    }

    /// The lines a drawing has along the two faces of a wall 200 thick on y = 0, as [`faces`] gives them: all of them, or
    /// `owner`'s alone. Long enough to be no end of a leaf.
    fn along_faces(d: &Drawing, owner: Option<u64>) -> Vec<(f64, f64, f64)> {
        let view = d.view;
        let mut faces = Vec::new();
        for (p, by) in d.prims.iter().zip(&d.owners) {
            let Prim::Line { pts, closed, .. } = p else { continue };
            if owner.is_some() && *by != owner {
                continue;
            }
            let back = pts.last().zip(pts.first()).filter(|_| *closed).map(|(a, b)| (*a, *b));
            for (a, b) in pts.windows(2).map(|w| (w[0], w[1])).chain(back) {
                let (a, b) = (view.mm(a), view.mm(b));
                if (a.1.abs() - 100.0).abs() < 1.0 && (a.1 - b.1).abs() < 1.0 && (a.0 - b.0).abs() > 200.0 {
                    faces.push((a.1.signum(), a.0.min(b.0), a.0.max(b.0)));
                }
            }
        }
        faces
    }

    /// A void 100 wider than the door's Width, as tall as the door, between `from` and `to` across the wall.
    fn void(from: &str, to: &str) -> Value {
        json!({"void": true, "plane": "xz", "from": from, "to": to, "profile": [
            ["-Width / 2 - 50", 0], ["Width / 2 + 50", 0], ["Width / 2 + 50", "Height"], ["-Width / 2 - 50", "Height"]
        ]})
    }

    /// Whether the face on `side` stops at the jambs 1500 and 2500, not the width's 1550 and 2450.
    fn stops(faces: &[(f64, f64, f64)], side: f64) -> bool {
        let on: Vec<_> = faces.iter().filter(|f| f.0 == side).collect();
        on.iter().all(|f| f.2 < 1501.0 || f.1 > 2499.0)
            && on.iter().any(|f| (f.2 - 1500.0).abs() < 1.0)
            && on.iter().any(|f| (f.1 - 2500.0).abs() < 1.0)
    }

    /// Whether the face on `side` runs on past the door.
    fn runs_on(faces: &[(f64, f64, f64)], side: f64) -> bool {
        faces.iter().any(|f| f.0 == side && f.1 < 1499.0 && f.2 > 2501.0)
    }

    #[test]
    fn a_plan_shows_an_opening_as_wide_as_its_cut() {
        let f = faces(Some(json!({"width": "Width + 100", "height": "Height"})), None);
        assert!(stops(&f, 1.0) && stops(&f, -1.0), "{f:?}");
    }

    #[test]
    fn a_plan_shows_an_opening_as_wide_as_its_void() {
        let f = faces(None, Some(void("-Wall Thickness / 2", "Wall Thickness / 2")));
        assert!(stops(&f, 1.0) && stops(&f, -1.0), "as deep as the wall: {f:?}");
        let f = faces(None, Some(void("-Wall Thickness", "Wall Thickness")));
        assert!(stops(&f, 1.0) && stops(&f, -1.0), "deeper than it: {f:?}");
    }

    #[test]
    fn a_walls_face_runs_on_where_a_void_does_not_come_out_of_it() {
        let f = faces(None, Some(void("-50", "50")));
        assert!(runs_on(&f, 1.0) && runs_on(&f, -1.0), "a niche inside the wall: {f:?}");
        let f = faces(None, Some(void("0", "Wall Thickness / 2")));
        assert!(stops(&f, 1.0) && runs_on(&f, -1.0), "a recess in its exterior: {f:?}");
    }

    #[test]
    fn a_walls_faces_stop_at_a_void_of_a_component_on_its_side() {
        let mut s = Session::new();
        // A round void 300 across from its face 400 into the wall, right through it, and a plate on the face.
        run(
            &mut s,
            "family",
            json!({"name": "Drain", "category": "generic", "types": {"A": {}},
            "options": {"work_plane_based": true, "always_vertical": false},
            "forms": [
                {"void": true, "circle": {"centre": [0, 0], "radius": 150}, "from": -400, "to": 10},
                {"profile": [[-200, -200], [200, -200], [200, 200], [-200, 200]], "to": 20}
            ]}),
        );
        let wall = run(&mut s, "wall", json!({"points": [[0, 0], [4000, 0]], "height": 3000}))["ids"][0].as_u64().unwrap();
        let on = json!({"face": {"element": wall, "face": "exterior"}});
        run(&mut s, "component", json!({"family": "Drain", "at": [2000, 100, 1150], "host": on}));
        let level = s.model.levels()[0].0;
        let view = View { angle: 0.0, scale: 0.1, cx: 2000.0, cy: 0.0, width: 600, height: 300 };
        // Cut 50 over its middle, the hole is 283 wide.
        let f = along_faces(&draw(&s.model, level, view), Some(wall));
        for side in [1.0, -1.0] {
            let on: Vec<_> = f.iter().filter(|f| f.0 == side).collect();
            assert!(on.iter().all(|f| f.2 < 1870.0 || f.1 > 2130.0), "no line across the hole: {f:?}");
            assert!(on.iter().any(|f| (f.2 - 1858.6).abs() < 5.0) && on.iter().any(|f| (f.1 - 2141.4).abs() < 5.0), "up to it: {f:?}");
        }
    }

    #[test]
    fn a_rooms_colour_lies_over_the_ground_and_the_paving_under_it() {
        let mut s = Session::new();
        run(&mut s, "toposolid", json!({"boundary": [[-5000, -5000], [13000, -5000], [13000, 11000], [-5000, 11000]]}));
        let paving = run(&mut s, "sub_division", json!({"boundary": [[-2000, -2000], [10000, -2000], [10000, 8000], [-2000, 8000]]}));
        let paving = paving["id"].as_u64().unwrap();
        run(&mut s, "wall", json!({"points": [[0, 0], [8000, 0], [8000, 6000], [0, 6000]], "closed": true}));
        run(&mut s, "room", json!({"point": [4000, 3000]}));
        run(&mut s, "type", json!({"category": "room", "name": "Standard", "colour": [255, 0, 255]}));
        let level = s.model.levels()[0].0;
        let view = View { angle: 0.0, scale: 0.05, cx: 4000.0, cy: 3000.0, width: 1000, height: 900 };
        let d = draw(&s.model, level, view);
        let fills = || d.prims.iter().zip(&d.owners).enumerate().filter(|(_, (p, _))| matches!(p, Prim::Fill { .. }));
        let ground = fills().filter(|(_, (_, o))| **o == Some(paving)).map(|(i, _)| i).max();
        let room = fills()
            .find(|(_, (p, _))| matches!(p, Prim::Fill { color, .. } if (color.0, color.1, color.2) == (255, 0, 255)))
            .map(|(i, _)| i);
        assert!(ground.is_some() && room > ground, "the paving's fill {ground:?}, the room's {room:?}");
    }
}
