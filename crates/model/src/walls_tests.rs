//! `walls`'s tests that need only the model.

use crate::geom::{self, P2};
use crate::model::{Element, Function, Guid, Id, JoinDisplay, JoinKind, Layer, Material, Model, Opening, Wall, WallJoin, WallType};
use crate::prim::Rgb;
use crate::solids::{self, Solid};
use crate::walls::*;
use serde_json::json;
use std::f64::consts::PI;

fn near(a: P2, b: P2) -> bool {
    a.dist(b) < 1e-6
}

#[test]
fn an_arc_through_three_points_turns_toward_the_middle_one() {
    assert!((sweep_through(P2(0.0, 0.0), P2(2000.0, -2000.0), P2(4000.0, 0.0)) - 180.0).abs() < 1e-9);
    assert!((sweep_through(P2(0.0, 0.0), P2(2000.0, 2000.0), P2(4000.0, 0.0)) + 180.0).abs() < 1e-9);
    let a = Axis::new(P2(100.0, 50.0), P2(2100.0, -900.0), -75.0);
    assert!((sweep_through(a.start, a.at(700.0, 0.0), a.end) + 75.0).abs() < 1e-9);
    assert_eq!(sweep_through(P2(0.0, 0.0), P2(1000.0, 0.0), P2(4000.0, 0.0)), 0.0);
}

#[test]
fn arcs_turn_left_for_a_positive_sweep_and_measure_along_themselves() {
    // From west to east turning left a half circle: it bulges south.
    let a = Axis::new(P2(0.0, 0.0), P2(4000.0, 0.0), 180.0);
    assert!(near(a.centre().unwrap(), P2(2000.0, 0.0)) && (a.radius().unwrap() - 2000.0).abs() < 1e-9);
    assert!(near(a.at(a.length() / 2.0, 0.0), P2(2000.0, -2000.0)));
    assert!(near(a.tangent(0.0), P2(0.0, -1.0)), "it sets off south");
    // Its left is toward the centre; a point projects to how far along it lies and how far left.
    assert!(near(a.at(a.length() / 2.0, 100.0), P2(2000.0, -1900.0)));
    let (s, left) = a.project(P2(2000.0, -2100.0));
    assert!((s - a.length() / 2.0).abs() < 1e-6 && (left + 100.0).abs() < 1e-9);
    assert_eq!(a.project(P2(-500.0, 300.0)).0, 0.0, "past its start, its start");
    // Past half a circle its centre is to the right of the chord.
    let big = Axis::new(P2(0.0, 0.0), P2(2000.0, 0.0), 270.0);
    assert!(big.centre().unwrap().1 < 0.0);
    assert!((big.length() - 1.5 * PI * big.radius().unwrap()).abs() < 1e-6);
    let points = a.points(0.0, a.length(), 0.0);
    assert!(points.len() > 30 && points.iter().all(|p| (p.dist(P2(2000.0, 0.0)) - 2000.0).abs() < 1e-6));
}

const LEVEL: Id = 100000;

fn from_json<T: serde::de::DeserializeOwned>(v: serde_json::Value) -> T {
    serde_json::from_value(v).unwrap()
}

/// Puts a wall of type `ty` in `m` from `a` to `b`, 3000 tall, with the id and the GUID given.
fn put(m: &mut Model, (id, guid): (Id, u128), ty: &str, a: [f64; 2], b: [f64; 2]) {
    let w: Wall = from_json(json!({"type": ty, "level": m.guid(LEVEL), "start": a, "end": b, "height": 3000}));
    m.elements.insert_as(id, Guid::from_u128(guid), Element::Wall(w)).unwrap();
}

/// A door or a window of the project's own type `ty` in wall `host`, its middle `offset` along it.
fn opening(m: &Model, host: Id, ty: &str, offset: f64, sill: f64) -> Opening {
    from_json(json!({"type": ty, "host": m.guid(host), "offset": offset, "sill": sill}))
}

const LOW: u128 = 0x1000_0000_0000_4000_8000_0000_0000_0001;
const HIGH: u128 = 0xf000_0000_0000_4000_8000_0000_0000_0002;

/// A corner of two walls of three layers each, square at the origin: `h` comes to it from the west, `v` leaves it south, each
/// with the id and the GUID given. H is 20, 160 and 20 thick, V 40, 120 and 40, the exterior outside the corner.
fn corner(h: (Id, u128), v: (Id, u128)) -> Model {
    let mut m = Model::new("t");
    let materials = [("Render", [250, 10, 10]), ("Masonry", [10, 250, 10]), ("Concrete", [10, 10, 250]), ("Plaster", [250, 250, 10])];
    for (name, color) in materials {
        m.materials.insert(name.into(), Material { color, ..Material::default() });
    }
    for (name, finish, core, thick) in [("H", 20.0, "Masonry", 160.0), ("V", 40.0, "Concrete", 120.0)] {
        let layer = |function, material: &str, thickness| Layer { function, material: material.into(), thickness, ..Layer::default() };
        let layers = vec![
            layer(Function::Finish, "Render", finish),
            layer(Function::Structure, core, thick),
            layer(Function::Finish, "Plaster", finish),
        ];
        m.types.wall.insert(name.into(), WallType { thickness: 200.0, layers, ..WallType::default() });
    }
    put(&mut m, h, "H", [-4000.0, 0.0], [0.0, 0.0]);
    put(&mut m, v, "V", [0.0, 0.0], [0.0, -4000.0]);
    m
}

#[test]
fn an_upstream_corner_keeps_the_wall_that_ran_through() {
    // V has the lower GUID and the higher id.
    let (h, v) = (200_001, 200_002);
    let mut m = corner((h, HIGH), (v, LOW));
    let by_id = (outline(&m, h), outline(&m, v));
    // The same corner with V made first: V runs through it.
    let upstream = corner((200_004, HIGH), (200_003, LOW));
    let was = (outline(&upstream, 200_004), outline(&upstream, 200_003));
    assert_ne!(by_id, was);
    keep_upstream_order(&mut m);
    let join = WallJoin {
        ends: [(Guid::from_u128(LOW), false), (Guid::from_u128(HIGH), true)],
        kind: JoinKind::Butt,
        first: Some(Guid::from_u128(LOW)),
        display: JoinDisplay::ViewSetting,
    };
    assert_eq!(m.wall_joins, std::slice::from_ref(&join));
    assert_eq!((outline(&m, h), outline(&m, v)), was);
    // Again: the one join, as it was.
    keep_upstream_order(&mut m);
    assert_eq!(m.wall_joins, [join]);
    // The orders agree: nothing to say.
    let mut same = corner((h, LOW), (v, HIGH));
    keep_upstream_order(&mut same);
    assert!(same.wall_joins.is_empty());
    // One wall carried on as another in line is no corner.
    let mut line = Model::new("t");
    put(&mut line, (h, HIGH), "Generic - 200mm", [-4000.0, 0.0], [0.0, 0.0]);
    put(&mut line, (v, LOW), "Generic - 200mm", [0.0, 0.0], [4000.0, 0.0]);
    keep_upstream_order(&mut line);
    assert!(line.wall_joins.is_empty());
}

#[test]
fn a_door_voids_wall_keeps_its_corner_layers_in_3d() {
    let (h, v) = (200_001, 200_002);
    let plain = corner((h, LOW), (v, HIGH));
    let mut cut = plain.clone();
    // A door whose void cuts its wall in its own shape, right through it.
    let door: crate::family::Family = from_json(json!({
        "category": "door", "types": {"A": {}},
        "parameters": [{"name": "Width", "value": 900}, {"name": "Height", "value": 2100}],
        "forms": [{"void": true, "plane": "xz", "profile": [[-450, 0], [450, 0], [450, 1800], [0, 2100], [-450, 1800]], "from": -400, "to": 400}]
    }));
    cut.families.insert("Pointed".into(), door);
    let mut o = opening(&cut, h, "A", 2000.0, 0.0);
    o.family = Some("Pointed".into());
    cut.elements.insert_as(200_003, Guid::from_u128(LOW + 9), Element::Door(o)).unwrap();
    // How far each layer of H reaches to the corner, in the middle of its depth, and whether any of H is a mesh.
    let layers = [("Render", 90.0), ("Masonry", 3.7), ("Plaster", -90.0)];
    let reach = |m: &Model| {
        let mut far = [f64::NEG_INFINITY; 3];
        let mut mesh = false;
        for part in solids::solids(m).into_iter().filter(|s| s.owner() == h).flat_map(|s| solids::layered(m, s)) {
            mesh |= matches!(part, Solid::Mesh { .. });
            let mut tris = Vec::new();
            part.tris(&mut tris);
            for t in &tris {
                let k = layers.iter().position(|(name, _)| {
                    let [r, g, b] = m.materials.get(*name).unwrap().color;
                    t.color == Rgb(r, g, b)
                });
                let k = k.unwrap_or_else(|| panic!("a part in no layer, {:?}", t.color));
                let y = layers[k].1;
                for (a, b) in [(t.p[0], t.p[1]), (t.p[1], t.p[2]), (t.p[2], t.p[0])] {
                    if (a[1] - y) * (b[1] - y) < 0.0 {
                        far[k] = far[k].max(a[0] + (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]));
                    }
                }
            }
        }
        (far, mesh)
    };
    let ((whole, was_mesh), (holed, is_mesh)) = (reach(&plain), reach(&cut));
    assert!(!was_mesh && is_mesh, "the door's void cuts the wall");
    // H runs through: its render to the corner's outer face, its core to V's far side of the core, its plaster to V's near one.
    for ((a, b), want) in whole.iter().zip(holed).zip([100.0, 60.0, -60.0]) {
        assert!((a - want).abs() < 0.01 && (a - b).abs() < 0.01, "{whole:?} without the door, {holed:?} with it");
    }
}

#[test]
fn a_layers_strip_holds_all_of_the_layer() {
    let (h, v) = (200_001, 200_002);
    let mut m = corner((h, LOW), (v, HIGH));
    // A curved wall of the same layers, clear of them, turning either way.
    for (id, arc) in [(200_003, 90.0), (200_004, -200.0)] {
        let y = 10_000.0 * (id - 200_000) as f64;
        put(&mut m, (id, LOW + u128::from(id)), "H", [0.0, y], [4000.0, y]);
        if let Some(Element::Wall(w)) = m.elements.get_mut(id) {
            w.arc = arc;
        }
    }
    for id in [h, v, 200_003, 200_004] {
        let (strips, layers) = (layer_strips(&m, id, None), layer_geometry(&m, id, None));
        assert_eq!(strips.len(), 3);
        for (k, strip) in strips.iter().enumerate() {
            let on = |q: P2| geom::contains(strip, q) || geom::ring_edges(strip).any(|(a, b)| geom::dist_to_segment(q, a, b) < 1e-6);
            assert!(!layers.bands(k).is_empty());
            assert!(layers.bands(k).iter().flatten().all(|q| on(*q)), "wall {id}, layer {k}");
        }
    }
}

#[test]
fn the_strips_hold_all_of_a_tightly_curved_wall() {
    // 600 thick round a radius of 1000, with a membrane on either face, running through a corner with a wall as thick: its
    // structure goes on 300 past its end along the concave face, and the solid's edge from there back into the wall is one
    // chord, well out of that face.
    let mut m = Model::new("t");
    let layer = |function, thickness| Layer { function, thickness, ..Layer::default() };
    let layers = vec![
        layer(Function::Membrane, 0.0),
        layer(Function::Structure, 400.0),
        layer(Function::Finish, 200.0),
        layer(Function::Membrane, 0.0),
    ];
    m.types.wall.insert("Lined".into(), WallType { thickness: 600.0, layers, ..WallType::default() });
    m.types.wall.insert("Plain".into(), WallType { thickness: 600.0, ..WallType::default() });
    let (bay, straight) = (200_001, 200_002);
    put(&mut m, (bay, LOW), "Lined", [0.0, 0.0], [1000.0 * 2f64.sqrt(), 0.0]);
    if let Some(Element::Wall(w)) = m.elements.get_mut(bay) {
        w.arc = 90.0;
    }
    put(&mut m, (straight, HIGH), "Plain", [0.0, 0.0], [-3000.0, -3000.0]);
    // Those of the two layers that have thickness.
    let strips = layer_strips(&m, bay, None);
    assert_eq!(strips.len(), 4);
    let on = |q: P2| {
        strips[1..3].iter().any(|s| geom::contains(s, q) || geom::ring_edges(s).any(|(a, b)| geom::dist_to_segment(q, a, b) < 1e-6))
    };
    let solid = prisms(&m, bay, false);
    let centre = Axis::of(m.wall(bay).unwrap()).centre().unwrap();
    let middles = solid.iter().flat_map(|p| geom::ring_edges(&p.ring)).map(|(a, b)| (a + b) * 0.5);
    assert!(middles.map(|q| q.dist(centre)).fold(f64::INFINITY, f64::min) < 685.0, "a chord 15 mm or more out of the face");
    for (a, b) in solid.iter().flat_map(|p| geom::ring_edges(&p.ring)) {
        assert!(on(a) && on((a + b) * 0.5), "{a:?} to {b:?}");
    }
}

#[test]
fn the_wall_square_to_an_end_is_one_that_ends_there() {
    let mut m = Model::new("t");
    let ty = "Generic - 200mm";
    put(&mut m, (200_001, 1 << 100), ty, [0.0, 0.0], [4000.0, 0.0]);
    put(&mut m, (200_002, 2 << 100), ty, [4000.0, 0.0], [4000.0, 3000.0]);
    // It ends on the first one's side.
    put(&mut m, (200_003, 3 << 100), ty, [2000.0, 0.0], [2000.0, 3000.0]);
    assert_eq!(joined_perpendicular(&m, 200_001, true), Some(200_002));
    assert_eq!(joined_perpendicular(&m, 200_002, false), Some(200_001));
    assert_eq!(joined_perpendicular(&m, 200_001, false), None);
    assert_eq!(joined_perpendicular(&m, 200_003, false), None);
    let index = Index::new(&m);
    for at in [None, Some(&index)] {
        assert_eq!(
            [(200_001, false), (200_001, true), (200_003, false), (200_003, true)].map(|(id, end)| is_joined(&m, id, end, at)),
            [false, true, true, false]
        );
    }
    // An end that refuses to join meets nothing, nor does what it met.
    if let Some(Element::Wall(w)) = m.elements.get_mut(200_002) {
        w.join_start = false;
    }
    assert_eq!((joined_perpendicular(&m, 200_001, true), joined_perpendicular(&m, 200_002, false)), (None, None));
    assert!(!is_joined(&m, 200_001, true, None));
    // A half circle that leaves the first one's start square to it is joined there, but its lines are arcs.
    put(&mut m, (200_004, 4 << 100), ty, [0.0, 0.0], [-4000.0, 0.0]);
    if let Some(Element::Wall(w)) = m.elements.get_mut(200_004) {
        w.arc = 180.0;
    }
    assert!(is_joined(&m, 200_001, false, None));
    assert_eq!(joined_perpendicular(&m, 200_001, false), None);
}

#[test]
fn an_openings_hole_is_its_type_in_its_hosts_frame() {
    // A wall 6000 long whose base is 500 above its level, a 900 x 2100 door, and a 1200 x 1500
    // window with its sill 900 up.
    let mut m = Model::new("t");
    put(&mut m, (200_002, LOW), "Generic - 200mm", [0.0, 0.0], [6000.0, 0.0]);
    if let Some(Element::Wall(w)) = m.elements.get_mut(200_002) {
        w.base_offset = 500.0;
    }
    let door = Element::Door(opening(&m, 200_002, "Single 900 x 2100", 2000.0, 0.0));
    let window = Element::Window(opening(&m, 200_002, "Fixed 1200 x 1500", 4500.0, 900.0));
    let w = m.wall(200_002).unwrap();
    let at = |e: &Element| {
        let (Element::Door(o) | Element::Window(o)) = e else { panic!("not an opening") };
        hole(&m, w, e, o).unwrap()
    };
    assert_eq!(at(&door), Hole { s0: 1550.0, s1: 2450.0, bottom: 500.0, top: 2600.0 });
    assert_eq!(at(&window), Hole { s0: 3900.0, s1: 5100.0, bottom: 1400.0, top: 2900.0 });
}

#[test]
fn upright_joins_are_byte_for_byte() {
    // The outline of every wall of the saved projects and the lines of its layers, as they were recorded: the texts of their
    // numbers compared, to the last bit.
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/tests/baseline");
    let record: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir.join("figures-extra.json")).unwrap()).unwrap();
    let points = |l: &[P2]| l.iter().map(|p| format!("{:?},{:?}", p.0, p.1)).collect::<Vec<_>>().join(" ");
    let (mut walls, mut wrong) = (0, Vec::new());
    for (name, was) in record["outlines"].as_object().unwrap() {
        let file = std::fs::File::open(dir.join(format!("saved/{name}.bimcraft.gz"))).unwrap();
        let mut text = String::new();
        std::io::Read::read_to_string(&mut flate2::read::GzDecoder::new(file), &mut text).unwrap();
        let (m, _) = Model::read(&text).unwrap();
        for (guid, was) in was.as_object().unwrap() {
            walls += 1;
            let Some(id) = m.elements.id(Guid::parse(guid).unwrap()) else {
                wrong.push(format!("{name}: wall {guid} is gone"));
                continue;
            };
            let layers: Vec<String> = layer_lines(&m, id).iter().map(|l| points(l)).collect();
            let now = json!({"outline": points(&outline(&m, id)), "layers": layers});
            if now != *was {
                wrong.push(format!("{name}, wall {guid}: {was} then, {now} now"));
            }
        }
    }
    assert!(walls > 0);
    assert!(wrong.is_empty(), "{} of {walls} differ\n{}", wrong.len(), wrong.iter().take(20).cloned().collect::<Vec<_>>().join("\n"));
}
