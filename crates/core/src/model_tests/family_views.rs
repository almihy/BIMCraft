//! A family's own views' tests (`render`'s `family_views`), which stage a component through the Session.

use crate::engine::Session;
use crate::family::Family;
use crate::family::views::{
    Part, Shown, Side, Staged, Which, flat_views, form_at, form_near, new_plane, outline, part_at_3d, plan_cut, stage,
};
use crate::geom::P2;
use crate::geom::v3::P3;
use crate::ids::{Guid, Id};
use crate::render::{self, Drawing};
use crate::view3d;
use serde_json::json;
use std::collections::BTreeMap;

/// A box 500 wide, 300 deep, `[z0, z1]` high, off to the east (+x) and the back (+y), and a plane of the family's own.
fn boxed(z0: f64, z1: f64) -> Family {
    let mut f: Family = serde_json::from_value(json!({
        "category": "generic",
        "types": {"T": {}},
        "forms": [{"profile": [[500, 300], [1000, 300], [1000, 600], [500, 600]], "from": z0, "to": z1}],
    }))
    .unwrap();
    f.planes.push(crate::family::RefPlane {
        id: 0,
        guid: Guid::new(),
        name: "Edge".into(),
        start: [-400.0, -2000.0, 0.0],
        end: [-400.0, 2000.0, 0.0],
        up: [0.0, 0.0, 1.0],
        reference: Default::default(),
        defines_origin: false,
        subcategory: None,
        level: false,
        pivot: None,
        place: None,
        fixed: false,
        is_reference: None,
        turned: None,
    });
    f
}

fn staged(f: &Family) -> Staged {
    let mut s = Session::new();
    s.model_mut().families.insert("Box".into(), f.clone());
    s.execute("component", &json!({"family": "Box", "type": "T", "at": [0, 0]})).unwrap();
    let values = f.values("T", &BTreeMap::new()).unwrap();
    stage(std::sync::Arc::unwrap_or_clone(s.model.clone()), f, &values, &|_| true)
}

fn pixel(s: &Shown, at: (f32, f32)) -> [u8; 4] {
    let (x, y) = (at.0.round() as usize, at.1.round() as usize);
    let i = (y * s.view.width as usize + x) * 4;
    [s.rgba[i], s.rgba[i + 1], s.rgba[i + 2], s.rgba[i + 3]]
}

fn green(c: [u8; 4]) -> bool {
    i16::from(c[1]) - i16::from(c[0]) > 12 && i16::from(c[1]) - i16::from(c[2]) > 8
}

/// Whether a pixel near `at` (within 2) is green.
fn green_near(s: &Shown, at: (f32, f32)) -> bool {
    (-2..=2).any(|dx| (-2..=2).any(|dy| green(pixel(s, (at.0 + dx as f32, at.1 + dy as f32)))))
}

/// F10: a window's frame, one extrusion across the wall with its light a hole, is cut in plan as its two jambs, as the
/// plane cuts it, not outlined whole: in the family's plan and the project's.
#[test]
fn a_window_familys_plan_cuts_its_frame_as_its_jambs() {
    let f: Family = serde_json::from_value(json!({
        "category": "window",
        "parameters": [{"name": "Width", "value": 1200}, {"name": "Height", "value": 1500}],
        "types": {"T": {}},
        "forms": [{"host": {"plane": crate::family::CENTER_FRONT_BACK}, "from": -40, "to": 40, "sketch": [
            {"start": [-600, 0], "end": [600, 0]}, {"start": [600, 0], "end": [600, 1500]},
            {"start": [600, 1500], "end": [-600, 1500]}, {"start": [-600, 1500], "end": [-600, 0]},
            {"start": [-550, 50], "end": [-550, 1450]}, {"start": [-550, 1450], "end": [550, 1450]},
            {"start": [550, 1450], "end": [550, 50]}, {"start": [550, 50], "end": [-550, 50]}]}],
    }))
    .unwrap();
    let mut s = Session::new();
    s.model_mut().families.insert("W".into(), f.clone());
    s.execute("wall", &json!({"points": [[-2500, 0], [2500, 0]]})).unwrap();
    let window = s.execute("window", &json!({"at": [0, 0], "family": "W", "type": "T", "sill": 0})).unwrap()["id"].as_u64().unwrap();
    let values = f.values("T", &BTreeMap::new()).unwrap();
    let mut st = stage(std::sync::Arc::unwrap_or_clone(s.model.clone()), &f, &values, &|_| true);
    let d = st.draw(Which::Plan, 600, 400, 1.0, P2(0.0, 0.0)).unwrap().drawing;
    let cut = d
        .prims
        .iter()
        .zip(&d.parts)
        .zip(&d.owners)
        .filter(|((p, part), owner)| {
            **part == render::Part::Cut && owner.is_some_and(|o| o == window) && matches!(p, render::Prim::Line { closed: true, .. })
        })
        .count();
    assert_eq!(cut, 2, "each jamb cut");
    // Each a 50 by 80 ring, at either end of the opening.
    let rings: Vec<Vec<P2>> = d
        .prims
        .iter()
        .zip(&d.parts)
        .zip(&d.owners)
        .filter(|((_, part), owner)| **part == render::Part::Cut && owner.is_some_and(|o| o == window))
        .filter_map(|((p, _), _)| match p {
            render::Prim::Line { pts, closed: true, .. } => Some(pts.iter().map(|q| d.view.mm(*q)).collect()),
            _ => None,
        })
        .collect();
    for ring in &rings {
        let (x0, x1) = ring.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), q| (a.min(q.0), b.max(q.0)));
        assert!((x1 - x0 - 50.0).abs() < 2.0 && (x0.abs() - 575.0).abs() < 30.0, "a jamb: {x0} to {x1}");
    }
}

/// The lines drawn in projection of what `window` owns in `d`, in mm: each straight piece.
fn seen_lines(d: &render::Drawing, window: crate::model::Id) -> Vec<(P2, P2)> {
    d.prims
        .iter()
        .zip(&d.parts)
        .zip(&d.owners)
        .filter(|((_, part), owner)| **part == render::Part::Projection && **owner == Some(window))
        .flat_map(|((p, _), _)| match p {
            render::Prim::Line { pts, .. } => pts.windows(2).map(|w| (d.view.mm(w[0]), d.view.mm(w[1]))).collect(),
            _ => Vec::new(),
        })
        .collect()
}

/// F10b: a window's forms below the plan's cut plane are seen from it, in projection, as walls below the cut are: the
/// frame's lower rail between its cut jambs, and a sill board outside the wall; its head and a hood over the cut are not
/// drawn. In the family's plan and the project's.
#[test]
fn a_window_familys_plan_sees_its_forms_below_the_cut_and_not_above() {
    let f: Family = serde_json::from_value(json!({
        "category": "window",
        "parameters": [{"name": "Width", "value": 1200}, {"name": "Height", "value": 1500}],
        "types": {"T": {}},
        "forms": [
            {"host": {"plane": crate::family::CENTER_FRONT_BACK}, "from": -40, "to": 40, "sketch": [
                {"start": [-600, 0], "end": [600, 0]}, {"start": [600, 0], "end": [600, 1500]},
                {"start": [600, 1500], "end": [-600, 1500]}, {"start": [-600, 1500], "end": [-600, 0]},
                {"start": [-550, 50], "end": [-550, 1450]}, {"start": [-550, 1450], "end": [550, 1450]},
                {"start": [550, 1450], "end": [550, 50]}, {"start": [550, 50], "end": [-550, 50]}]},
            {"profile": [[-650, -150], [650, -150], [650, -40], [-650, -40]], "from": 0, "to": 30},
            {"profile": [[-650, 40], [650, 40], [650, 160], [-650, 160]], "from": 1400, "to": 1450}
        ],
    }))
    .unwrap();
    let mut s = Session::new();
    s.model_mut().families.insert("W".into(), f.clone());
    s.execute("wall", &json!({"points": [[-2500, 0], [2500, 0]]})).unwrap();
    let window = s.execute("window", &json!({"at": [0, 0], "family": "W", "type": "T", "sill": 0})).unwrap()["id"].as_u64().unwrap();
    let values = f.values("T", &BTreeMap::new()).unwrap();
    let mut st = stage(std::sync::Arc::unwrap_or_clone(s.model.clone()), &f, &values, &|_| true);
    let family = st.draw(Which::Plan, 600, 400, 1.0, P2(0.0, 0.0)).unwrap().drawing;
    let staged_window = st.model.elements.iter().find(|(_, e)| matches!(e, crate::model::Element::Window(_))).map(|(id, _)| *id).unwrap();
    let view = render::View { angle: 0.0, scale: 0.2, cx: 0.0, cy: 0.0, width: 600, height: 400 };
    let project = render::draw(&s.model, 100000, view);
    for (d, owner, which) in [(&family, staged_window, "family"), (&project, window, "project")] {
        let lines = seen_lines(d, owner);
        let along = |y: f64, x0: f64, x1: f64| {
            lines.iter().any(|(a, b)| (a.1 - y).abs() < 2.0 && (b.1 - y).abs() < 2.0 && a.0.min(b.0) <= x0 && a.0.max(b.0) >= x1)
        };
        let at = |y: f64| lines.iter().any(|(a, b)| (a.1 - y).abs() < 2.0 && (b.1 - y).abs() < 2.0 && a.dist(*b) > 50.0);
        // The lower rail's faces between the jambs, which the cut covers.
        let rail = [-40.0, 40.0].iter().filter(|y| along(**y, -500.0, 500.0)).count();
        assert_eq!(rail, 2, "{which}: the lower rail between the jambs: {lines:?}");
        assert!(
            !lines.iter().any(|(a, b)| (a.1.abs() - 40.0).abs() < 2.0 && a.0.abs().min(b.0.abs()) > 560.0),
            "{which}: not over the cut jambs: {lines:?}"
        );
        // The sill board's outer edge on one side, all along it; nothing of the hood over the cut on the other.
        let (board, hood) = (at(150.0) || at(-150.0), at(160.0) || at(-160.0));
        assert!(board, "{which}: the sill board below the cut: {lines:?}");
        assert!(!hood, "{which}: nothing above the cut: {lines:?}");
        // Lighter than the cut: the projection pen.
        let width = |part: render::Part| {
            d.prims.iter().zip(&d.parts).zip(&d.owners).filter(|((_, p), o)| **p == part && **o == Some(owner)).find_map(|((p, _), _)| {
                match p {
                    render::Prim::Line { width, .. } => Some(*width),
                    _ => None,
                }
            })
        };
        assert!(width(render::Part::Projection).unwrap() < width(render::Part::Cut).unwrap(), "{which}: lighter than the cut");
    }
}

#[test]
fn the_plan_cuts_a_form_crossing_its_cut_plane_and_sees_the_others() {
    for (z0, z1, crossing) in [(0.0, 2000.0, true), (0.0, 800.0, false), (1500.0, 2500.0, false)] {
        let f = boxed(z0, z1);
        assert_eq!(plan_cut(&f.pieces(&f.values("T", &BTreeMap::new()).unwrap()).unwrap()[0].tris, 1200.0).len(), usize::from(crossing));
        let mut st = staged(&f);
        let shown = st.draw(Which::Plan, 600, 400, 1.0, P2(0.0, 0.0)).unwrap();
        let d = &shown.drawing;
        let cut = d
            .prims
            .iter()
            .zip(&d.parts)
            .filter(|(p, part)| **part == render::Part::Cut && matches!(p, render::Prim::Line { closed: true, .. }))
            .count();
        assert_eq!(cut > 0, crossing, "from {z0} to {z1}: cut only where it crosses 1200");
        // Seen whatever its height: ink along its south edge.
        let at = shown.view.px(P2(750.0, 300.0));
        let dark = (-2..=2).any(|dy| pixel(&shown, (at.0, at.1 + dy as f32))[0] < 200);
        assert!(dark, "from {z0} to {z1}: its outline is drawn");
    }
    // The cut is wider than what is seen: the cut pen.
    let mut st = staged(&boxed(0.0, 2000.0));
    let d = st.draw(Which::Plan, 600, 400, 1.0, P2(0.0, 0.0)).unwrap().drawing;
    let width = |part: render::Part| {
        d.prims
            .iter()
            .zip(&d.parts)
            .filter(|(_, p)| **p == part)
            .filter_map(|(p, _)| match p {
                render::Prim::Line { width, .. } => Some(*width),
                _ => None,
            })
            .fold(0.0f32, f32::max)
    };
    assert!(width(render::Part::Cut) > width(render::Part::Projection), "cut heavier than seen");
}

#[test]
fn the_plan_draws_the_center_planes_and_the_familys_own_dashed_green_named() {
    let mut st = staged(&boxed(0.0, 2000.0));
    assert_eq!(st.planes.len(), 3, "the two Center datums and Edge; Ref. Level is the level");
    let shown = st.draw(Which::Plan, 600, 400, 1.0, P2(0.0, 0.0)).unwrap();
    for (x, y) in [(0.0, 1000.0), (1000.0, 0.0), (-400.0, 1000.0)] {
        let at = shown.view.px(P2(x, y));
        // Dashed: somewhere within a dash's length along it.
        let along_x = x == 1000.0;
        let some = (0..20).any(|k| {
            let d = k as f32;
            green_near(&shown, if along_x { (at.0 + d, at.1) } else { (at.0, at.1 + d) })
        });
        assert!(some, "a green trace at ({x}, {y})");
    }
    assert!(st.model.levels().len() == 1 && st.model.levels()[0].1.name == "Ref. Level");
}

/// F10: Ref. Level, drawn as a level in an elevation, is picked there as the family's datum, as a plane's trace is.
#[test]
fn ref_level_drawn_as_a_level_in_an_elevation_is_picked_as_the_datum() {
    let mut st = staged(&boxed(0.0, 1500.0));
    let shown = st.draw(Which::Elevation(Side::Front), 600, 400, 1.0, P2(0.0, 0.0)).unwrap();
    let at = shown.view.px(st.to_view(Which::Elevation(Side::Front), [-1300.0, 0.0, 0.0]));
    let picked: Vec<Guid> = shown.drawing.pick_all(at, 6.0).into_iter().filter_map(|id| st.plane_of(id)).collect();
    assert_eq!(picked.first(), Some(&crate::family::REF_LEVEL), "{picked:?}");
}

/// Each elevation sees the box (east of the origin, behind it) on its own side of the Center plane across it: Front
/// (looking north) on the right, Back on the left, Left (looking east) on the left, Right on the right, as Revit's.
#[test]
fn each_elevation_looks_from_its_own_side() {
    let mut st = staged(&boxed(0.0, 1500.0));
    for (side, right) in [(Side::Front, true), (Side::Back, false), (Side::Left, false), (Side::Right, true)] {
        let shown = st.draw(Which::Elevation(side), 600, 400, 1.0, P2(0.0, 0.0)).unwrap();
        let centre = shown.view.px(st.to_view(Which::Elevation(side), [0.0, 0.0, 0.0])).0;
        let row = shown.view.px(P2(0.0, 1000.0)).1;
        // The box's edges, dark, at half its height.
        let dark: Vec<f32> = (0..shown.view.width)
            .map(|x| x as f32)
            .filter(|x| {
                let c = pixel(&shown, (*x, row));
                c[0] < 100 && c[1] < 100 && c[2] < 100
            })
            .collect();
        assert!(!dark.is_empty(), "{side:?}: the box is seen");
        assert!(
            dark.iter().all(|x| (*x > centre) == right),
            "{side:?}: the box on the {} of {centre}: {dark:?}",
            if right { "right" } else { "left" }
        );
        // Ref. Level, at height 0, as a level: its name.
        assert!(shown.drawing.prims.len() > 4);
        // The Center plane across it, dashed green.
        let at = shown.view.px(st.to_view(Which::Elevation(side), [0.0, 0.0, 1000.0]));
        assert!((0..20).any(|k| green_near(&shown, (at.0, at.1 + k as f32))), "{side:?}: the Center plane across it");
    }
}

#[test]
fn a_plane_drawn_in_plan_stands_upright_and_in_an_elevation_faces_across_it() {
    let st = staged(&boxed(0.0, 500.0));
    let (s, e, up) = new_plane(&st, Which::Plan, P2(0.0, -500.0), P2(0.0, 500.0)).unwrap();
    assert_eq!((s, e, up), ([0.0, -500.0, 0.0], [0.0, 500.0, 0.0], [0.0, 0.0, 1.0]));
    for side in Side::ALL {
        let w = Which::Elevation(side);
        let (a, b) = (st.to_view(w, [0.0, 0.0, 100.0]), st.to_view(w, [0.0, 0.0, 900.0]));
        let (s, e, up) = new_plane(&st, w, a, b).unwrap();
        assert!(view3d::dot(view3d::sub(s, [0.0, 0.0, 100.0]), view3d::sub(s, [0.0, 0.0, 100.0])) < 1e-6, "{side:?}: {s:?}");
        assert!((e[2] - 900.0).abs() < 1e-6);
        let normal = view3d::cross(view3d::sub(e, s), up);
        let l = side.looking();
        assert!((normal[0] * l.0 + normal[1] * l.1).abs() < 1e-6, "{side:?}: its normal lies in the elevation's plane");
    }
    assert!(new_plane(&st, Which::Plan, P2(1.0, 1.0), P2(1.0, 1.0)).is_none());
}

/// Go To View's list: the views that show a plane flat, either side of it; none for an askew one.
#[test]
fn the_views_that_show_a_plane_flat_are_the_plans_for_a_level_one_and_two_elevations_for_an_upright_one() {
    assert_eq!(flat_views([0.0, 0.0, -1.0]), [Which::Plan, Which::Ceiling]);
    assert_eq!(flat_views([0.0, -1.0, 0.0]), [Which::Elevation(Side::Back), Which::Elevation(Side::Front)]);
    assert_eq!(flat_views([1.0, 0.0, 0.0]), [Which::Elevation(Side::Left), Which::Elevation(Side::Right)]);
    assert!(flat_views([1.0, 1.0, 0.0]).is_empty(), "askew to every elevation");
    assert!(Which::Plan.faces([0.0, 0.0, 2.0]) && !Which::Plan.faces([0.0, 1.0, 0.0]));
    assert!(!Which::Plan.faces([0.0, 0.0, 0.0]));
}

/// Pick a line: the reference line drawn nearest the click, within reach; one seen end on is a point.
#[test]
fn a_reference_line_is_found_where_a_view_draws_it() {
    let mut f = boxed(0.0, 500.0);
    let line = |start: P3, end: P3, host: Guid| crate::family::RefLine {
        guid: Guid::new(),
        start,
        end,
        host: crate::family::PlaneRef::Plane(host),
        ..Default::default()
    };
    f.lines.push(line([-1200.0, -1000.0, 0.0], [-600.0, -1000.0, 0.0], crate::family::REF_LEVEL));
    f.lines.push(line([-1500.0, 0.0, 0.0], [-1500.0, 0.0, 1200.0], crate::family::CENTER_FRONT_BACK));
    let st = staged(&f);
    assert_eq!(st.line_at(Which::Plan, P2(-900.0, -1010.0), 20.0), Some(0));
    assert_eq!(st.line_at(Which::Plan, P2(-900.0, -1100.0), 20.0), None, "out of reach");
    assert_eq!(st.line_at(Which::Plan, P2(-1505.0, 0.0), 20.0), Some(1), "end on, a point");
    let front = Which::Elevation(Side::Front);
    let at = st.to_view(front, [-1500.0, 0.0, 600.0]);
    assert_eq!(st.line_at(front, at, 5.0), Some(1));
}

/// The family's reference lines in its plan and its Front elevation: solid green, thinner than the planes' dashed traces,
/// each as the view sees it; one seen end on (upright, in plan) draws nothing there.
#[test]
fn reference_lines_are_drawn_solid_green_and_thin_in_plan_and_in_an_elevation() {
    let mut f = boxed(0.0, 500.0);
    let line = |start: P3, end: P3, host: Guid| crate::family::RefLine {
        guid: Guid::new(),
        start,
        end,
        host: crate::family::PlaneRef::Plane(host),
        ..Default::default()
    };
    // One on Ref. Level, in front; one upright on Center (Front/Back).
    f.lines.push(line([-1200.0, -1000.0, 0.0], [-600.0, -1000.0, 0.0], crate::family::REF_LEVEL));
    f.lines.push(line([-1500.0, 0.0, 0.0], [-1500.0, 0.0, 1200.0], crate::family::CENTER_FRONT_BACK));
    let mut st = staged(&f);
    let solid = |d: &Drawing| -> Vec<f32> {
        d.prims
            .iter()
            .zip(&d.owners)
            .filter_map(|(p, o)| match p {
                render::Prim::Line { dash: None, color, width, .. } if o.is_none() && *color == render::REFERENCE_PLANE => Some(*width),
                _ => None,
            })
            .collect()
    };
    let dashed = |d: &Drawing| -> f32 {
        d.prims
            .iter()
            .filter_map(|p| match p {
                render::Prim::Line { dash: Some(_), color, width, .. } if *color == render::REFERENCE_PLANE => Some(*width),
                _ => None,
            })
            .fold(f32::MAX, f32::min)
    };
    let plan = st.draw(Which::Plan, 600, 400, 1.0, P2(0.0, 0.0)).unwrap();
    assert_eq!(solid(&plan.drawing).len(), 1, "in plan the level line; the upright one is seen end on");
    assert!(solid(&plan.drawing).iter().all(|w| *w < dashed(&plan.drawing)), "thinner than a plane");
    // Green all along it, unbroken.
    for x in [-1150.0, -1000.0, -900.0, -800.0, -650.0] {
        assert!(green_near(&plan, plan.view.px(P2(x, -1000.0))), "in plan at {x}");
    }
    assert!(!green_near(&plan, plan.view.px(P2(-1000.0, -1300.0))), "nothing beside it");
    let front = Which::Elevation(Side::Front);
    let shown = st.draw(front, 600, 400, 1.0, P2(0.0, 0.0)).unwrap();
    assert_eq!(solid(&shown.drawing).len(), 2, "in Front both");
    for x in [-1150.0, -900.0, -650.0] {
        assert!(green_near(&shown, shown.view.px(st.to_view(front, [x, -1000.0, 0.0]))), "across Front at {x}");
    }
    for z in [100.0, 600.0, 1100.0] {
        assert!(green_near(&shown, shown.view.px(st.to_view(front, [-1500.0, 0.0, z]))), "upright in Front at {z}");
    }
}

/// A plane drawn into a picture of the box through its middle (level at 1000): where the box stands in front of it (above
/// it, seen from above) the box keeps its colours; where the box is behind it, and where nothing is, the plane tints.
#[test]
fn a_plane_drawn_into_a_picture_is_hidden_by_forms_in_front_of_it() {
    let f = boxed(0.0, 2000.0);
    let st = staged(&f);
    let scene = view3d::Scene::new(&st.model);
    let cam = scene.fit(view3d::AZIMUTH, view3d::ELEVATION, 400, 300);
    let before = scene.render(&cam, &[]);
    let mut after = before.clone();
    let (across, up) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    let tint = [30, 70, 140, 60];
    after.draw_plane(&cam, [0.0, 0.0, 1000.0], (across, up), ((-3000.0, -3000.0), (3000.0, 3000.0)), 100.0, tint, tint, tint);
    let (mut front, mut behind, mut empty) = (0, 0, 0);
    for y in 0..300 {
        for x in 0..400 {
            let (fx, fy) = (f64::from(x) + 0.5, f64::from(y) + 0.5);
            let k = 4 * (y * 400 + x) as usize;
            let changed = before.rgba[k..k + 3] != after.rgba[k..k + 3];
            match before.point(&cam, fx, fy) {
                Some(p) if p[2] > 1050.0 => {
                    assert!(!changed, "({x}, {y}) on the box above the plane keeps its colour");
                    front += 1;
                }
                Some(p) if p[2] < 950.0 && cam.on((fx, fy), [0.0, 0.0, 1000.0], [0.0, 0.0, 1.0]).is_some() => {
                    assert!(changed, "({x}, {y}) on the box below the plane is tinted");
                    behind += 1;
                }
                None if cam
                    .on((fx, fy), [0.0, 0.0, 1000.0], [0.0, 0.0, 1.0])
                    .is_some_and(|q| q[0].abs() < 2900.0 && q[1].abs() < 2900.0) =>
                {
                    assert!(changed, "({x}, {y}) on nothing is tinted");
                    empty += 1;
                }
                _ => {}
            }
        }
    }
    assert!(front > 50 && behind > 50 && empty > 50, "{front} {behind} {empty}");
}

/// A mark on the box's top, where it lies, shows there (no face it lies on hides it); a line through the box is hidden
/// where the box stands in front of it; and {3D}'s picking finds the box where it is seen and nothing beside it.
#[test]
fn a_mark_shows_on_a_face_it_lies_on_a_line_is_hidden_inside_a_form_and_3d_finds_the_form_seen() {
    let f = boxed(0.0, 2000.0);
    let st = staged(&f);
    let scene = view3d::Scene::new(&st.model);
    let cam = scene.fit(view3d::AZIMUTH, view3d::ELEVATION, 400, 300);
    let before = scene.render(&cam, &[]);
    let red = [200, 0, 0, 255];
    let level = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    let mark = view3d::PlaneMark {
        origin: [0.0, 0.0, 2000.0],
        axes: level,
        lo: (-3000.0, -3000.0),
        hi: (3000.0, 3000.0),
        step: 0.0,
        fill: red,
        grid: red,
        edge: red,
        edge_width: 1.0,
    };
    let mut after = before.clone();
    after.draw_marks(&cam, &[mark]);
    for (x, y) in [(600.0, 350.0), (750.0, 450.0), (950.0, 550.0)] {
        let (px, py, _) = cam.project([x, y, 2000.0]);
        assert_eq!(after.color(px, py), crate::render::Rgb(200, 0, 0), "the box's top at ({x}, {y}) shows the mark");
    }
    // A line west to east through the box at 1000: hidden where the box is in front of it, drawn where nothing is.
    let mut lined = before.clone();
    lined.draw_line(&cam, [[-1000.0, 450.0, 1000.0], [2500.0, 450.0, 1000.0]], 3.0, red);
    let at = |x: f64| cam.project([x, 450.0, 1000.0]);
    let (inside, outside) = (at(750.0), at(-500.0));
    assert_eq!(lined.color(inside.0, inside.1), before.color(inside.0, inside.1), "hidden inside the box");
    assert_eq!(lined.color(outside.0, outside.1), crate::render::Rgb(200, 0, 0), "drawn where nothing hides it");
    let values = f.values("T", &BTreeMap::new()).unwrap();
    let top = cam.project([750.0, 450.0, 2000.0]);
    assert_eq!(part_at_3d(&f, &values, &cam, (top.0, top.1)), Some(Part::Form(0)));
    assert_eq!(part_at_3d(&f, &values, &cam, (2.5, 2.5)), None);
}

#[test]
fn a_form_is_found_where_it_is_drawn() {
    let f = boxed(0.0, 500.0);
    let st = staged(&f);
    let values = f.values("T", &BTreeMap::new()).unwrap();
    assert_eq!(form_at(&f, &values, &st, Which::Plan, P2(750.0, 450.0)), Some(0));
    assert_eq!(form_at(&f, &values, &st, Which::Plan, P2(-750.0, 450.0)), None);
    let front = Which::Elevation(Side::Front);
    assert_eq!(form_at(&f, &values, &st, front, st.to_view(front, [750.0, 0.0, 250.0])), Some(0));
    assert_eq!(form_at(&f, &values, &st, front, st.to_view(front, [750.0, 0.0, 900.0])), None);
    // Its edge clicked 3 mm off is the edge, no further than the reach asked for.
    let off = st.to_view(front, [750.0, 0.0, 503.0]);
    assert_eq!((form_at(&f, &values, &st, front, off), form_near(&f, &values, &st, front, off, 6.0)), (None, Some(0)));
    assert_eq!(form_near(&f, &values, &st, front, off, 1.0), None);
    assert!(!outline(&f, &values, &st, front, 0).is_empty());
}

/// A box family's planes, the datums with Left, Right, Front, Back and Top of its own, drawn in every view: no plane's
/// name lies on any plane's trace, its own or another's.
#[test]
fn no_plane_name_lies_on_a_trace_in_any_view() {
    use crate::render::{Part, Prim};
    let mut f = boxed(0.0, 900.0);
    f.planes.retain(|p| p.datum());
    let plane = |name: &str, start: [f64; 3], end: [f64; 3], up: [f64; 3]| crate::family::RefPlane {
        id: 0,
        guid: Guid::new(),
        name: name.into(),
        start,
        end,
        up,
        reference: Default::default(),
        defines_origin: false,
        subcategory: None,
        level: false,
        pivot: None,
        place: None,
        fixed: false,
        is_reference: None,
        turned: None,
    };
    let up = [0.0, 0.0, 1.0];
    f.planes.extend([
        plane("Left", [-500.0, -2000.0, 0.0], [-500.0, 2000.0, 0.0], up),
        plane("Right", [500.0, -2000.0, 0.0], [500.0, 2000.0, 0.0], up),
        plane("Front", [-2000.0, -300.0, 0.0], [2000.0, -300.0, 0.0], up),
        plane("Back", [-2000.0, 300.0, 0.0], [2000.0, 300.0, 0.0], up),
        plane("Top", [-2000.0, 0.0, 900.0], [2000.0, 0.0, 900.0], [0.0, 1.0, 0.0]),
    ]);
    let mut st = staged(&f);
    let views = [Which::Plan, Which::Ceiling].into_iter().chain(Side::ALL.iter().map(|s| Which::Elevation(*s)));
    for which in views {
        for (w, h) in [(1200, 800), (900, 900)] {
            let shown = st.draw(which, w, h, 1.0, P2(0.0, 0.0)).unwrap();
            if let Ok(dir) = std::env::var("TMP_DUMP") {
                let (x0, y0, cw, ch) = (shown.view.width / 2 - 200, 0u32, 400u32, 120u32);
                let mut px = Vec::new();
                for y in y0..y0 + ch {
                    for x in x0..x0 + cw {
                        let i = ((y * shown.view.width + x) * 4) as usize;
                        px.extend_from_slice(&shown.rgba[i..i + 4]);
                    }
                }
                let pm = tiny_skia::Pixmap::from_vec(px, tiny_skia::IntSize::from_wh(cw, ch).unwrap()).unwrap();
                std::fs::write(format!("{dir}/{which:?}-{w}.png"), pm.encode_png().unwrap()).unwrap();
            }
            let d = &shown.drawing;
            let green = crate::render::REFERENCE_PLANE;
            let traces: Vec<((f32, f32), (f32, f32))> = d
                .prims
                .iter()
                .filter_map(|p| match p {
                    Prim::Line { pts, dash: Some(_), color, .. } if *color == green && pts.len() == 2 => Some((pts[0], pts[1])),
                    _ => None,
                })
                .collect();
            assert!(!traces.is_empty(), "{which:?}: its traces");
            let mut names: BTreeMap<Id, [f32; 4]> = BTreeMap::new();
            for ((prim, o), part) in d.prims.iter().zip(&d.owners).zip(&d.parts) {
                if let (Prim::Line { pts, color, .. }, Some(id), Part::Text) = (prim, o, part)
                    && *color == green
                {
                    let b = names.entry(*id).or_insert([f32::MAX, f32::MAX, f32::MIN, f32::MIN]);
                    for &(x, y) in pts {
                        *b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
                    }
                }
            }
            assert!(names.len() >= 3, "{which:?}: its planes' names: {}", names.len());
            for (id, r) in &names {
                for (a, b) in &traces {
                    // Sampled along the trace: a point of it inside the name's box is a name on a trace.
                    let on = (0..=2000).any(|i| {
                        let t = i as f32 / 2000.0;
                        let (x, y) = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
                        x > r[0] && x < r[2] && y > r[1] && y < r[3]
                    });
                    assert!(!on, "{which:?} {w}x{h}: the name of {id} at {r:?} lies on the trace {a:?}-{b:?}");
                }
            }
        }
    }
}
