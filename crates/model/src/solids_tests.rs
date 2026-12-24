//! `solids`' tests that need only the model.
use crate::geom::v3::{P3, cross, dot, unit};
use crate::geom::{area, centroid};
use crate::graphics::{Graphics, Look, Override, StairPart};
use crate::model::{Construction, Element, FloorType, Function, Guid, Id, Layer, Model, StairType, WallType};
use crate::prim::Rgb;
use crate::solids::*;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

/// A triangle's colour: any will do.
const EDGE: Rgb = Rgb(48, 48, 48);

#[test]
fn coplanar_triangles_share_a_plane_and_degenerate_ones_each_their_own() {
    let tri = |p: [P3; 3]| Tri { p, owner: 1, color: EDGE, tex: 0, curve: None, vis: 0, part: 0 };
    // A face's triangles a micron off its plane, as a file rounds them, are one plane;
    // triangles with no area are each their own, and many of them stay quick.
    let mut tris: Vec<Tri> = (0..200)
        .map(|k| {
            let (x, e) = (f64::from(k) * 100.0, f64::from(k % 7) * 1e-4);
            tri([[x, 0.0, 1000.0 + e], [x + 100.0, 0.0, 1000.0], [x, 100.0, 1000.0 - e]])
        })
        .collect();
    tris.extend((0..20_000).map(|k| tri([[f64::from(k), 0.0, 0.0]; 3])));
    let started = std::time::Instant::now();
    let ids = planes(&tris);
    assert!(started.elapsed().as_secs_f64() < 10.0, "{:?}: a hang, not a slow machine", started.elapsed());
    assert!(ids.iter().take(200).all(|id| *id == ids[0]), "one plane");
    let degenerate: std::collections::BTreeSet<usize> = ids.iter().skip(200).copied().collect();
    assert_eq!(degenerate.len(), 20_000);
}

/// A cylinder of `n` sides standing on the origin, turned out: its `n` top triangles, its `n`
/// bottom ones, then its `2n` sides. The last corner of a ring is a hair off the first, as a
/// file's rounding leaves it. Four sides make a box.
fn cylinder(n: usize, r: f64, h: f64) -> Vec<[P3; 3]> {
    let ring = |z: f64, k: usize| {
        let (s, c) = (k as f64 * std::f64::consts::TAU / n as f64).sin_cos();
        [r * c, r * s, z]
    };
    let (mut top, mut bottom, mut sides) = (Vec::new(), Vec::new(), Vec::new());
    for k in 0..n {
        let (a, b, c, d) = (ring(0.0, k), ring(0.0, k + 1), ring(h, k), ring(h, k + 1));
        top.push([[0.0, 0.0, h], c, d]);
        bottom.push([[0.0, 0.0, 0.0], b, a]);
        sides.extend([[a, b, d], [a, d, c]]);
    }
    [top, bottom, sides].concat()
}

#[test]
fn a_meshs_facets_that_turn_little_read_as_one_surface_and_its_creases_keep_their_edges() {
    let mesh =
        |owner, tris: Vec<[P3; 3]>| Solid::Mesh { owner, color: EDGE, tex: 0, caps: tris.len(), round: false, cut: false, tris, vis: 0 };
    // Each cylinder's planes: its sides one surface where they turn 20° or less at their edges,
    // else a plane to each side; and a plane to each cap, however many triangles make it.
    for (n, planes_of) in [(4, 6), (8, 10), (16, 18), (20, 3), (24, 3), (64, 3)] {
        let mut out = Vec::new();
        mesh(1, cylinder(n, 200.0, 450.0)).tris(&mut out);
        let ids = planes(&out);
        let (top, bottom, sides) = (&ids[..n], &ids[n..2 * n], &ids[2 * n..]);
        assert!(top.iter().all(|id| *id == top[0]) && bottom.iter().all(|id| *id == bottom[0]), "{n} sides: a cap is one plane");
        assert_eq!(ids.iter().collect::<BTreeSet<_>>().len(), planes_of, "{n} sides: {ids:?}");
        assert!(top[0] != bottom[0] && !sides.contains(&top[0]) && !sides.contains(&bottom[0]), "{n} sides: the caps keep their edges");
    }
    // Two forms of one element, one on the other, each its own surface where their facets touch.
    let n = 24;
    let mut out = Vec::new();
    for _ in 0..2 {
        mesh(1, cylinder(n, 200.0, 450.0)).tris(&mut out);
    }
    let ids = planes(&out);
    assert_ne!(ids[2 * n], ids[6 * n], "{ids:?}");
    // A mesh as big as a file may bring stays quick.
    let started = std::time::Instant::now();
    let mut out = Vec::new();
    mesh(1, cylinder(25_000, 200.0, 450.0)).tris(&mut out);
    let (ids, normals) = (planes(&out), corner_normals(&out));
    assert!(started.elapsed().as_secs_f64() < 10.0, "{:?}: a hang, not a slow machine", started.elapsed());
    assert_eq!(ids.iter().collect::<BTreeSet<_>>().len(), 3);
    assert_eq!(normals.iter().flatten().count(), 50_000, "its sides, and not its caps");
    // Corners that aren't numbers, and triangles with no area, join nothing, and don't crash it.
    let odd = [[[f64::NAN; 3]; 3], [[f64::INFINITY; 3]; 3], [[1e300, 0.0, 0.0], [-1e300, 1e300, 0.0], [0.0; 3]], [[0.0; 3]; 3]];
    assert_eq!(facets(&odd), vec![None; 4]);
}

#[test]
fn a_curves_corners_take_the_normals_of_the_surface_they_are_on() {
    let n = 24;
    let mut out = Vec::new();
    Solid::Mesh { owner: 1, color: EDGE, tex: 0, caps: 0, round: false, cut: false, tris: cylinder(n, 200.0, 450.0), vis: 0 }
        .tris(&mut out);
    let normals = corner_normals(&out);
    // Its caps are flat faces: none. Each corner of its sides points straight out from the axis, the top
    // ones as the bottom ones (two triangles meet at some corners, one at others).
    assert!(normals[..2 * n].iter().all(Option::is_none));
    for (t, ns) in out[2 * n..].iter().zip(&normals[2 * n..]) {
        for (p, v) in t.p.iter().zip(ns.as_deref().unwrap()) {
            assert!(dot(*v, unit([p[0], p[1], 0.0])) > 1.0 - 1e-9, "{p:?} {v:?}");
        }
    }
    // A cone on it, a surface of its own: the ring they share keeps a step, the sides' corners
    // level and the cone's tilted up, its apex straight up.
    let ring = |k: usize| {
        let (s, c) = (k as f64 * std::f64::consts::TAU / n as f64).sin_cos();
        [200.0 * c, 200.0 * s, 450.0]
    };
    let mut roofed = cylinder(n, 200.0, 450.0);
    roofed.extend((0..n).map(|k| [ring(k), ring(k + 1), [0.0, 0.0, 850.0]]));
    let mut out = Vec::new();
    Solid::Mesh { owner: 1, color: EDGE, tex: 0, caps: 0, round: false, cut: false, tris: roofed, vis: 0 }.tris(&mut out);
    let normals = corner_normals(&out);
    let normal = |i: usize| normals[i].as_deref().unwrap();
    assert!((2 * n..4 * n).all(|i| normal(i).iter().all(|v| v[2].abs() < 1e-9)));
    assert!((4 * n..5 * n).all(|i| normal(i)[0][2] > 0.4 && normal(i)[1][2] > 0.4 && normal(i)[2][2] > 1.0 - 1e-9));
    // Triangles with corners that aren't numbers, or no area, have none, and don't crash it.
    let odd = |p: [P3; 3]| Tri { p, owner: 1, color: EDGE, tex: 0, curve: Some((1, 0)), vis: 0, part: 0 };
    let odd = [
        odd([[f64::NAN; 3]; 3]),
        odd([[f64::INFINITY; 3]; 3]),
        odd([[0.0; 3]; 3]),
        odd([[1e300, 0.0, 0.0], [-1e300, 1e300, 0.0], [0.0; 3]]),
    ];
    assert!(corner_normals(&odd).iter().all(Option::is_none));
}

#[test]
fn a_part_hidden_by_its_subcategory_is_not_drawn() {
    let m = Model::new("t");
    let hidden = Override { hidden: true, ..Override::default() };
    let g = Graphics { categories: BTreeMap::from([("stairlanding".to_string(), hidden)]), ..Graphics::default() };
    let look = Look::with(&m, &g);
    let tri = |part| Tri { p: [[0.0; 3]; 3], owner: 100_000, color: EDGE, tex: 0, curve: None, vis: 0, part };
    assert_eq!(StairPart::Landings.tag(), 3);
    assert!(!look.draws(&tri(3)), "a landing, which the view hides");
    assert!(look.draws(&tri(0)) && look.draws(&tri(1)), "the whole of an element, and a run");
}

#[test]
fn a_reaching_void_cuts_only_the_walls_it_meets() {
    let (level, cut, other, door): (Id, Id, Id, Id) = (100_000, 200_001, 200_002, 200_003);
    let guid = |id: Id| Guid::from_u128(0x1000_0000_0000_4000_8000_0000_0000_0000 + u128::from(id));
    let mut m = Model::new("t");
    let layer = |function, thickness| Layer { function, thickness, ..Layer::default() };
    let layers = vec![layer(Function::Finish, 20.0), layer(Function::Structure, 160.0), layer(Function::Finish, 20.0)];
    m.types.wall.insert("H".into(), WallType { thickness: 200.0, layers, ..WallType::default() });
    for (id, y) in [(cut, 0.0), (other, 5000.0)] {
        let wall = json!({"type": "H", "level": m.guid(level), "start": [0, y], "end": [4000, y], "height": 3000});
        m.elements.insert_as(id, guid(id), Element::Wall(serde_json::from_value(wall).unwrap())).unwrap();
    }
    let of = |m: &Model, id: Id| -> Vec<Solid> { solids(m).into_iter().filter(|s| s.owner() == id).collect() };
    let volume =
        |solids: &[Solid]| -> f64 { solids.iter().flat_map(Solid::triangles).map(|[a, b, c]| dot(a, cross(b, c))).sum::<f64>() / 6.0 };
    let (was, beside) = (of(&m, cut), of(&m, other));
    // A door whose void is a pointed opening right through the first wall, in place of its rectangle.
    let pointed = json!({
        "category": "door", "types": {"A": {}},
        "parameters": [{"name": "Width", "value": 900}, {"name": "Height", "value": 2100}],
        "forms": [{"void": true, "plane": "xz", "profile": [[-450, 0], [450, 0], [450, 1800], [0, 2100], [-450, 1800]], "from": -400, "to": 400}]
    });
    m.families.insert("Pointed".into(), serde_json::from_value(pointed).unwrap());
    let opening = json!({"type": "A", "family": "Pointed", "host": m.guid(cut), "offset": 2000, "sill": 0});
    m.elements.insert_as(door, guid(door), Element::Door(serde_json::from_value(opening).unwrap())).unwrap();
    let now = of(&m, cut);
    assert!(now.iter().any(|s| matches!(s, Solid::Mesh { cut: true, .. })), "a mesh, which a section cuts");
    let whole = 4000.0 * 3000.0 * 200.0;
    let left = whole - (900.0 * 1800.0 + 900.0 * 300.0 / 2.0) * 200.0;
    assert!((volume(&was) - whole).abs() < 1e-6 * whole);
    assert!((volume(&now) - left).abs() < 1e-6 * whole, "{} is not {left}", volume(&now));
    assert!(of(&m, other) == beside, "the wall it does not meet, as it was to the bit");
    // The same by the element's own solids, each layer a closed one: what a section cuts and a quantity counts.
    let made = element_solids(&m, cut);
    assert!(made.is_whole() && made.layers.len() == 3, "{made:?}");
    assert!((made.volume() - left).abs() < 1e-6 * whole, "{} is not {left}", made.volume());
}

/// A project with `e` in it as element 200_001, on its first level.
fn with(e: impl Fn(&Model) -> Element) -> (Model, Id) {
    let mut m = Model::new("t");
    let (id, e) = (200_001, e(&m));
    m.elements.insert_as(id, Guid::from_u128(0x1000_0000_0000_4000_8000_0000_0003_0d41), e).unwrap();
    (m, id)
}

#[test]
fn a_stairs_headroom_is_no_part_of_its_volume_or_its_top() {
    let (mut m, id) = with(|m| {
        let stair = json!({"type": "S", "level": m.guid(100_000), "height": 3000, "start": [0, 0], "angle": 0, "width": 1000,
            "riser": 170, "tread": 280});
        Element::Stair(serde_json::from_value(stair).unwrap())
    });
    m.types.stair.insert("S".into(), StairType { waist: 150.0, construction: Some(Construction::Monolithic), ..StairType::default() });
    let Some(Element::Stair(st)) = m.elements.get(id) else { panic!("no stair") };
    let treads = crate::stairs::treads(&m, st);
    let room: f64 = crate::stairs::clearance(&m, st).iter().map(|(ring, b, t)| area(ring).abs() * (t.z - b.z)).sum();
    assert!(room > 0.0 && solids(&m).iter().any(|s| s.part() == StairPart::Headroom.tag()), "it has its headroom, a solid");
    let (ring, z) = treads.iter().max_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
    let top = tops_at(&m, centroid(ring))[&id];
    assert!((top - z).abs() < 1e-6, "{top} is not its top tread's {z}");
    let made = element_solids(&m, id);
    assert!(made.is_whole() && made.volume() > 0.0 && made.volume() < room / 2.0, "{} of {room}", made.volume());
    assert!(made.layers.iter().all(|(_, s)| s.bounds().is_some_and(|b| b.max[2] < z + 1.0)), "no layer reaches over its top tread");
    assert!(made.shown.iter().any(|s| s.part == StairPart::Headroom.tag()), "kept apart, for a view that shows it");
}

#[test]
fn each_run_of_a_plain_stair_is_as_wide_and_its_treads_as_deep_as_it_was_drawn() {
    let (m, _) = with(|m| {
        let stair = json!({"level": m.guid(100_000), "height": 1200, "start": [0, 0], "angle": 0, "width": 1000, "riser": 170, "tread": 280,
            "flights": [{"start": [0, 0], "end": [840, 0], "width": 1000, "risers": 4},
                {"start": [2000, 0], "end": [2900, 0], "width": 1200, "risers": 4}]});
        Element::Stair(serde_json::from_value(stair).unwrap())
    });
    let steps: Vec<(f64, f64)> = solids(&m)
        .iter()
        .filter_map(|s| match s {
            Solid::Box { a, c, .. } => Some(((a.1 - a.0).round(), (c.1 - c.0).round())),
            _ => None,
        })
        .collect();
    assert_eq!(steps, [[(280.0, 1000.0); 3], [(300.0, 1200.0); 3]].concat());
}

#[test]
fn a_section_box_cuts_the_families_a_section_cuts() {
    for (category, cut) in [("generic", true), ("casework", true), ("furniture", false), ("equipment", false), ("rack", false)] {
        let (mut m, id) = with(|m| {
            let c = json!({"family": "Box", "type": "A", "level": m.guid(100_000), "at": [0, 0]});
            Element::Component(serde_json::from_value(c).unwrap())
        });
        let family = json!({"category": category, "types": {"A": {}},
            "forms": [{"profile": [[0, 0], [1000, 0], [1000, 1000], [0, 1000]], "to": 500}]});
        m.families.insert("Box".into(), serde_json::from_value(family).unwrap());
        let made: Vec<bool> = solids(&m).iter().filter_map(|s| if let Solid::Mesh { cut, .. } = s { Some(*cut) } else { None }).collect();
        assert_eq!(made, [cut], "{category}");
        assert_eq!(crate::graphics::cuttable(&m, m.elements.get(id).unwrap()), cut, "{category}, in a section");
    }
}

#[test]
fn a_void_on_a_floors_face_cuts_each_of_its_layers() {
    let (mut m, floor) = with(|m| {
        let floor = json!({"type": "F", "level": m.guid(100_000), "boundary": [[0, 0], [4000, 0], [4000, 3000], [0, 3000]]});
        Element::Floor(serde_json::from_value(floor).unwrap())
    });
    let layer = |function, thickness| Layer { function, thickness, ..Layer::default() };
    let layers = vec![layer(Function::Finish, 50.0), layer(Function::Structure, 150.0)];
    m.types.floor.insert("F".into(), FloorType { thickness: 200.0, layers, ..FloorType::default() });
    let shaft = json!({"category": "generic", "types": {"A": {}}, "work_plane_based": true,
        "forms": [{"void": true, "profile": [[-250, -250], [250, -250], [250, 250], [-250, 250]], "from": -300, "to": 50}]});
    m.families.insert("Hole".into(), serde_json::from_value(shaft).unwrap());
    let hole = json!({"family": "Hole", "type": "A", "level": m.guid(100_000), "at": [2000, 1500],
        "host": {"host": {"face": {"element": m.guid(floor), "face": "top"}}, "uv": [2000, 1500]}});
    let hole = Element::Component(serde_json::from_value(hole).unwrap());
    m.elements.insert_as(200_002, Guid::from_u128(0x1000_0000_0000_4000_8000_0000_0003_0d42), hole).unwrap();
    let made = element_solids(&m, floor);
    assert!(made.is_whole(), "{made:?}");
    let volumes: Vec<f64> = made.layers.iter().map(|(_, s)| s.volume()).collect();
    let plan = 4000.0 * 3000.0 - 500.0 * 500.0;
    assert_eq!(volumes.len(), 2, "{made:?}");
    assert!((volumes[0] - plan * 50.0).abs() < 1.0 && (volumes[1] - plan * 150.0).abs() < 1.0, "{volumes:?}");
}

#[test]
fn a_level_slice_is_cut_wherever_the_mesh_stands() {
    // Four sides, 200 from the middle to each corner: 80,000 mm² across.
    let far: Vec<[P3; 3]> = cylinder(4, 200.0, 450.0).into_iter().map(|t| t.map(|p| [p[0] + 1.2e6, p[1] - 3.0e6, p[2]])).collect();
    let rings = level_slice(&far, 200.0);
    let [ring] = rings.as_slice() else { panic!("{rings:?}") };
    assert!((area(ring) - 80_000.0).abs() < 1.0, "{}", area(ring));
    assert!(ring.iter().all(|q| (q.0 - 1.2e6).abs() < 201.0 && (q.1 + 3.0e6).abs() < 201.0), "{ring:?}");
    assert!(level_slice(&[], 0.0).is_empty() && level_slice(&[[[f64::NAN; 3]; 3]], 0.0).is_empty());
}
