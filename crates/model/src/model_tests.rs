//! `model`'s tests that need only the model.

use crate::geom::{self, P2};
use crate::ids::{Guid, Id};
use crate::model::*;
use crate::walls;

fn wall(level: Guid, a: P2, b: P2) -> Element {
    Element::Wall(Wall {
        params: Default::default(),
        type_name: "Generic - 200mm".into(),
        level,
        start: a,
        end: b,
        top_level: None,
        height: 3000.0,
        base_offset: 0.0,
        top_offset: 0.0,
        arc: 0.0,
        location: Location::Centre,
        drawn_on: None,
        attach_top: None,
        attach_base: None,
        room_bounding: true,
        join: true,
        join_start: true,
        join_end: true,
        curtain: Default::default(),
    })
}

/// A 6 x 4 m box of walls on Level 1 (id 100000), returning the bottom wall's id.
fn boxed(m: &mut Model) -> Id {
    let (a, b, c, d) = (P2(0.0, 0.0), P2(6000.0, 0.0), P2(6000.0, 4000.0), P2(0.0, 4000.0));
    let bottom = m.insert(wall(m.guid(100000), a, b));
    for (s, e) in [(b, c), (c, d), (d, a)] {
        m.insert(wall(m.guid(100000), s, e));
    }
    bottom
}

fn door(host: Guid, offset: f64) -> Element {
    Element::Door(Opening {
        panel: None,
        cell: None,
        params: Default::default(),
        family: None,
        type_name: "Single 900 x 2100".into(),
        host,
        offset,
        sill: 0.0,
        mark: String::new(),
        flip_facing: false,
        flip_hand: false,
        to_room_side: Side::Left,
    })
}

#[test]
fn a_new_model_has_two_levels_and_checks_clean() {
    let m = Model::new("House");
    let names: Vec<&str> = m.levels().iter().map(|(_, l)| l.name.as_str()).collect();
    assert_eq!(names, ["Level 1", "Level 2"]);
    assert_eq!(m.check(), Ok(()));
}

#[test]
fn walls_constrained_to_a_level_take_its_height() {
    let mut m = Model::new("t");
    let id = m.insert(wall(m.guid(100000), P2(0.0, 0.0), P2(5000.0, 0.0)));
    let two = m.guid(100001);
    if let Some(Element::Wall(w)) = m.elements.get_mut(id) {
        w.top_level = Some(two);
        w.base_offset = 100.0;
    }
    let w = m.wall(id).unwrap();
    assert_eq!((m.base_z(w), m.top_z(w)), (100.0, 3000.0));
}

#[test]
fn plans_cut_the_walls_that_span_their_cut_plane() {
    let mut m = Model::new("t");
    let one = m.insert(wall(m.guid(100000), P2(0.0, 0.0), P2(5000.0, 0.0)));
    let tall = m.insert(wall(m.guid(100000), P2(0.0, 1000.0), P2(5000.0, 1000.0)));
    if let Some(Element::Wall(w)) = m.elements.get_mut(tall) {
        w.height = 6000.0;
    }
    let (one, tall) = (m.wall(one).unwrap(), m.wall(tall).unwrap());
    assert!(m.cut_by(one, 100000) && !m.cut_by(one, 100001));
    assert!(m.cut_by(tall, 100000) && m.cut_by(tall, 100001));
}

#[test]
fn walls_join_where_they_meet_but_not_across_levels() {
    let mut m = Model::new("t");
    let bottom = boxed(&mut m);
    // Butted at the corners, the wall made first running through: to the outer corner, where the outer faces cross.
    assert!(walls::cap(&m, bottom, false).contains(&P2(-100.0, -100.0)));
    // A partition ending mid-span on the bottom wall stops at its face.
    let t = m.insert(wall(m.guid(100000), P2(3000.0, 0.0), P2(3000.0, 4000.0)));
    assert_eq!(walls::cap(&m, t, false), [P2(3100.0, 100.0), P2(2900.0, 100.0)]);
    // A wall upstairs meeting the same corner doesn't join walls downstairs.
    let up = m.insert(wall(m.guid(100001), P2(0.0, 0.0), P2(0.0, -3000.0)));
    assert_eq!(walls::cap(&m, up, false), [P2(-100.0, 0.0), P2(100.0, 0.0)]);
}

#[test]
fn rooms_are_bounded_by_the_walls_their_level_cuts() {
    let mut m = Model::new("t");
    boxed(&mut m);
    let room = Room {
        params: Default::default(),
        level: m.guid(100000),
        point: P2(3000.0, 2000.0),
        name: "Hall".into(),
        number: "1".into(),
        ..Room::new(m.guid(100000), P2(0.0, 0.0), "", "")
    };
    assert_eq!(m.room_region(&room).map(|r| r.area()), Some(24e6));
    let upstairs = Room { level: m.guid(100001), ..room };
    assert_eq!(m.room_region(&upstairs), None, "Level 2 has no walls");
}

/// A room of walls drawn on their exterior faces, and outside it a partition that starts at one of its corners, within the
/// corner wall's body: that wall's centre line ends on the partition, but the wall joins at its corner and nowhere else.
#[test]
fn a_partition_starting_at_a_corner_of_walls_drawn_on_their_faces_opens_no_room() {
    for start in [140.0, 80.0, 10.0] {
        let mut m = Model::new("t");
        m.types.wall.insert("Exterior - 300mm".into(), WallType { thickness: 300.0, ..WallType::default() });
        let level = m.guid(100000);
        let corners = [P2(-6000.0, 0.0), P2(0.0, 0.0), P2(0.0, 4000.0), P2(-6000.0, 4000.0)];
        let mut ids = Vec::new();
        for i in 0..4 {
            let mut e = wall(level, corners[i], corners[(i + 1) % 4]);
            if let Element::Wall(w) = &mut e {
                w.type_name = "Exterior - 300mm".into();
                w.location = Location::ExteriorFinish;
            }
            ids.push(m.insert(e));
        }
        let (south, east) = (ids[0], ids[1]);
        let partition = m.insert(wall(level, P2(start, 0.0), P2(5000.0, 0.0)));
        assert_eq!(walls::ends_on(&m, east, false), None, "from {start}: no T on the partition");
        assert_eq!(walls::joined_at(&m, east, false), [south], "from {start}: its corner alone");
        assert_eq!(walls::ending_on(&m, partition), [], "from {start}");
        let room = Room::new(level, P2(-3000.0, 2000.0), "Hall", "1");
        // To the centre lines, 150 mm outside the faces the walls were drawn on.
        assert_eq!(m.room_region(&room).map(|r| r.area().round()), Some(6300.0 * 4300.0), "from {start}");
    }
}

/// Two rooms at a corner of walls drawn on their faces: the one the corner's walls enclose, and the one a partition closes
/// against the corner's other wall outside it.
struct AtACorner {
    /// The angle the second wall leaves the corner at, in degrees from the way the first one arrives.
    turn: f64,
    /// Which of its faces each wall was drawn on.
    drawn: [Location; 2],
    thick: [f64; 2],
    partition: f64,
    /// Where the partition starts, along the first wall's line from the corner and across it (less than nothing: outward).
    start: P2,
    /// The whole of it mirrored.
    mirrored: bool,
    /// Every wall drawn the other way.
    reversed: bool,
}

impl AtACorner {
    /// Both rooms' areas and the lengths of their boundaries: found, and as the walls' centre lines make them.
    fn rooms(&self) -> [(Option<[f64; 2]>, [f64; 2]); 2] {
        let mut m = Model::new("t");
        for (name, thickness) in [("First", self.thick[0]), ("Second", self.thick[1]), ("Partition", self.partition)] {
            m.types.wall.insert(name.into(), WallType { thickness, ..WallType::default() });
        }
        let level = m.guid(100000);
        let (sin, cos) = self.turn.to_radians().sin_cos();
        let at = |y: f64| y * cos / sin;
        let place = |p: P2| if self.mirrored { P2(p.0, -p.1) } else { p };
        let mut put = |a: P2, b: P2, name: &str, location: Location| {
            let (a, b) = if self.reversed { (b, a) } else { (a, b) };
            let mut e = wall(level, place(a), place(b));
            if let Element::Wall(w) = &mut e {
                w.type_name = name.into();
                // Mirrored or drawn the other way, a wall's other face is on the line.
                w.location = match location {
                    Location::ExteriorFinish if self.mirrored != self.reversed => Location::InteriorFinish,
                    Location::InteriorFinish if self.mirrored != self.reversed => Location::ExteriorFinish,
                    l => l,
                };
            }
            m.insert(e);
        };
        let (corner, top) = (P2(0.0, 0.0), 4000.0);
        put(P2(-6000.0, 0.0), corner, "First", self.drawn[0]);
        put(corner, P2(at(top), top), "Second", self.drawn[1]);
        put(P2(at(top), top), P2(-6000.0, top), "First", Location::Centre);
        put(P2(-6000.0, top), P2(-6000.0, 0.0), "First", Location::Centre);
        let (far, high, low) = (6000.0, 2500.0, self.start.1);
        put(self.start, P2(far, low), "Partition", Location::Centre);
        put(P2(far, low), P2(far, high), "Partition", Location::Centre);
        put(P2(far, high), P2(at(high), high), "Partition", Location::Centre);
        // How far each wall's centre line lies to the left of the line it was drawn on.
        let off = |k: usize| self.thick[k] / 2.0 * if self.drawn[k] == Location::ExteriorFinish { -1.0 } else { 1.0 };
        // Where the second wall's centre line is at a height.
        let line = |y: f64| P2((y * cos - off(1)) / sin, y);
        let measured = |ring: &[P2]| [geom::area(ring).abs(), geom::ring_edges(ring).map(|(a, b)| a.dist(b)).sum()];
        let found = |x: f64, y: f64| m.room_region(&Room::new(level, place(P2(x, y)), "Hall", "1")).map(|r| measured(&r.outer));
        [
            (found(-3000.0, 2000.0), measured(&[P2(-6000.0, off(0)), line(off(0)), line(top), P2(-6000.0, top)])),
            (found(5000.0, 1500.0), measured(&[line(low), P2(far, low), P2(far, high), line(high)])),
        ]
    }

    /// Whether the partition meets the corner's second wall, so that the room outside is closed: its line begins before that
    /// wall's centre line, and its thickness holds that line's end or lies along it.
    fn closes(&self) -> bool {
        let (sin, cos) = self.turn.to_radians().sin_cos();
        let off = self.thick[1] / 2.0 * if self.drawn[1] == Location::ExteriorFinish { -1.0 } else { 1.0 };
        let P2(x, y) = self.start;
        // The two drawn from one point are joined there, wherever their centre lines are.
        let node = P2(x, y).dist(P2(0.0, 0.0)) <= TOL;
        node || (x <= (y * cos - off) / sin + TOL && off * cos - y <= self.partition / 2.0)
    }
}

/// A partition that starts at a corner of walls drawn on their faces, or beside it, opens neither the room inside the corner
/// nor the one it closes outside it: each centre line runs on to every other it meets there.
#[test]
fn a_partition_at_a_corner_of_walls_drawn_on_their_faces_opens_no_room_on_either_side() {
    use Location::{ExteriorFinish, InteriorFinish};
    let starts = [151.0, 150.0, 149.0, 140.0, 80.0, 10.0, 1.0, 0.0, -1.0, -10.0, -100.0, -149.0];
    let (mut wrong, mut tried) = (Vec::new(), 0);
    for (turn, thick, partition) in [
        (90.0, [300.0, 300.0], 200.0),
        (90.0, [300.0, 300.0], 75.0),
        (90.0, [200.0, 400.0], 100.0),
        (90.0, [400.0, 200.0], 200.0),
        (60.0, [300.0, 300.0], 200.0),
        (120.0, [300.0, 300.0], 200.0),
        (70.0, [200.0, 350.0], 100.0),
    ] {
        for drawn in [[ExteriorFinish; 2], [InteriorFinish; 2], [InteriorFinish, ExteriorFinish], [ExteriorFinish, InteriorFinish]] {
            for (mirrored, reversed) in [(false, false), (true, false), (false, true), (true, true)] {
                for start in starts.into_iter().flat_map(|x| [P2(x, 0.0), P2(x, -50.0)]) {
                    let here = AtACorner { turn, drawn, thick, partition, start, mirrored, reversed };
                    // Where the partition's own end is inside the room its line sticks out into, that much is on its boundary.
                    let sticks_out = drawn[0] == ExteriorFinish;
                    for (room, (found, was)) in ["inside", "outside"].into_iter().zip(here.rooms()) {
                        if room == "outside" && !here.closes() {
                            continue;
                        }
                        tried += 1;
                        let same = |f: [f64; 2]| (f[0] - was[0]).abs() <= 1.0 && (sticks_out || (f[1] - was[1]).abs() <= 0.1);
                        if !found.is_some_and(same) {
                            wrong.push(format!(
                                "{room} {turn} {thick:?} {partition} {drawn:?} {start:?} m={mirrored} r={reversed}: {found:?}, not {was:?}"
                            ));
                        }
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} of {tried} rooms:\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn a_wall_carried_on_in_line_near_a_corner_or_a_partition_keeps_its_room_closed() {
    // A wall that meets only one in line with it, close to a corner's wall or to a partition that ends on it: its line keeps
    // its own end, where the wall in line goes on from.
    let round = [P2(6000.0, 0.0), P2(6000.0, 4000.0), P2(0.0, 4000.0), P2(0.0, 0.0)];
    let mut plans = Vec::new();
    for thick in [200.0, 300.0] {
        for split in [150.0, 300.0, 500.0, 590.0, 1000.0] {
            // A short length after a corner, and then on in line.
            plans.push((format!("{thick} short {split}"), thick, P2(split, 0.0), None, P2(3000.0, 2000.0), 24.0));
            // A wall split just past a partition, or just before it.
            for at in [3000.0 + split, 3000.0 - split] {
                let past = (P2(3000.0, 0.0), P2(3000.0, 4000.0));
                plans.push((format!("{thick} split {at} past"), thick, P2(at, 0.0), Some(past), P2(4500.0, 2000.0), 12.0));
                plans.push((format!("{thick} split {at} before"), thick, P2(at, 0.0), Some(past), P2(1500.0, 2000.0), 12.0));
            }
        }
    }
    for (plan, thick, split, partition, point, area) in plans {
        let mut m = Model::new("t");
        let at = m.guid(100000);
        for (name, thickness) in [("Round", thick), ("Partition", 100.0)] {
            m.types.wall.insert(name.into(), WallType { thickness, ..Default::default() });
        }
        let mut put = |a: P2, b: P2, name: &str| {
            let mut e = wall(at, a, b);
            if let Element::Wall(w) = &mut e {
                w.type_name = name.into();
            }
            m.insert(e)
        };
        let mut from = split;
        let first = put(P2(0.0, 0.0), split, "Round");
        for to in round {
            put(from, to, "Round");
            from = to;
        }
        if let Some((a, b)) = partition {
            put(a, b, "Partition");
        }
        let long: f64 = crate::walls::centre_line(&m, first).windows(2).map(|p| p[0].dist(p[1])).sum();
        assert!(long >= split.dist(P2(0.0, 0.0)) - 1.0, "{plan}: its line is {long} long");
        let found = m.room_region(&Room::new(at, point, "Hall", "1")).map(|r| r.area() / 1e6);
        assert!(found.is_some_and(|a| (a - area).abs() < 0.01), "{plan}: {found:?}, not {area}");
    }
}

#[test]
fn a_partition_past_a_gap_is_not_reached() {
    // A partition nearly in line with a corner's wall, past an opening: its thickness would hold the corner, but it
    // ends before it.
    let mut m = Model::new("t");
    let at = m.guid(100000);
    m.types.wall.insert("Round".into(), WallType { thickness: 300.0, ..Default::default() });
    let mut put = |a: P2, b: P2| {
        let mut e = wall(at, a, b);
        if let Element::Wall(w) = &mut e {
            w.type_name = "Round".into();
        }
        m.insert(e)
    };
    put(P2(0.0, 0.0), P2(0.0, 4000.0));
    let corner = put(P2(-3000.0, 0.0), P2(0.0, 0.0));
    put(P2(300.0, -3.0), P2(5000.0, -3.0 + 4700.0 * 0.7f64.to_radians().tan()));
    let line = crate::walls::centre_line(&m, corner);
    assert!(line.last().is_some_and(|p| p.dist(P2(0.0, 0.0)) <= 1.0), "{line:?}");
}

#[test]
fn check_names_unknown_types_and_lists_the_known_ones() {
    let mut m = Model::new("t");
    let id = m.insert(wall(m.guid(100000), P2(0.0, 0.0), P2(5000.0, 0.0)));
    if let Some(Element::Wall(w)) = m.elements.get_mut(id) {
        w.type_name = "Brick".into();
    }
    let e = m.check().unwrap_err();
    assert!(e.contains(&format!("wall {id}")) && e.contains("Brick") && e.contains("Generic - 200mm"), "{e}");
}

#[test]
fn check_allows_a_door_that_does_not_fit_its_wall_and_warns() {
    let mut m = Model::new("t");
    let host = m.insert(wall(m.guid(100000), P2(0.0, 0.0), P2(5000.0, 0.0)));
    let door = m.insert(door(m.guid(host), 300.0));
    assert_eq!(m.check(), Ok(()), "a design judgment is a warning, not a refusal");
    let w = m.review();
    assert_eq!(w.len(), 1, "{w:?}");
    assert_eq!((w[0].rule, w[0].elements.clone()), ("opening_past_wall", vec![m.guid(door)]));
    assert!(w[0].message.contains("past the start"), "{}", w[0].message);
}

#[test]
fn check_allows_overlapping_openings_and_warns() {
    let mut m = Model::new("t");
    let host = m.insert(wall(m.guid(100000), P2(0.0, 0.0), P2(5000.0, 0.0)));
    m.insert(door(m.guid(host), 1000.0));
    m.insert(door(m.guid(host), 2000.0));
    assert_eq!((m.check(), m.review()), (Ok(()), Vec::new()));
    m.insert(door(m.guid(host), 2600.0));
    assert_eq!(m.check(), Ok(()));
    let w = m.review();
    assert_eq!(w.len(), 1, "{w:?}");
    assert!(w[0].rule == "openings_overlap" && w[0].message.contains("overlap"), "{w:?}");
}

#[test]
fn openings_stacked_in_one_wall_do_not_overlap_and_ones_side_by_side_do() {
    // A wall six metres tall with a door and, over it, another: the Snowdon sample's storefront walls hold a window per
    // storey at the same place along the wall.
    let mut m = Model::new("t");
    let host = m.insert(wall(m.guid(100000), P2(0.0, 0.0), P2(5000.0, 0.0)));
    if let Some(Element::Wall(w)) = m.elements.get_mut(host) {
        w.height = 6000.0;
    }
    m.insert(door(m.guid(host), 1000.0));
    let mut above = door(m.guid(host), 1000.0);
    if let Element::Door(o) = &mut above {
        o.sill = 2500.0;
    }
    m.insert(above);
    assert_eq!((m.check(), m.review()), (Ok(()), Vec::new()), "openings that share their place but not their height do not overlap");
    m.insert(door(m.guid(host), 1000.0));
    assert_eq!(m.check(), Ok(()));
    assert!(m.review().iter().any(|w| w.rule == "openings_overlap"));
}

#[test]
fn check_refuses_dangling_references_and_bad_numbers() {
    let mut m = Model::new("t");
    m.insert(wall(Guid::of_id(99), P2(0.0, 0.0), P2(5000.0, 0.0)));
    assert!(m.check().unwrap_err().contains("level 99 doesn't exist"));
    let mut m = Model::new("t");
    let nowhere = Guid::new();
    m.insert(wall(nowhere, P2(0.0, 0.0), P2(5000.0, 0.0)));
    assert!(m.check().unwrap_err().contains(&format!("level {nowhere} doesn't exist")));
    // An element pointing at another by its id, not its GUID, is one a command forgot to resolve.
    let mut m = Model::new("t");
    m.insert(wall(Guid::of_id(100_000), P2(0.0, 0.0), P2(5000.0, 0.0)));
    assert!(m.check().unwrap_err().contains("points at element 100000 by its id, not its GUID"));
    m.resolve();
    assert_eq!(m.check(), Ok(()));
    let mut m = Model::new("t");
    m.insert(wall(m.guid(100000), P2(0.0, 0.0), P2(f64::NAN, 0.0)));
    assert!(m.check().is_err());
    let mut m = Model::new("t");
    m.insert(wall(m.guid(100000), P2(0.0, 0.0), P2(0.5, 0.0)));
    assert!(m.check().unwrap_err().contains("short"));
}

#[test]
fn element_json_rejects_unknown_fields() {
    let ok = r#"{"category":"level","name":"Roof","elevation":6000}"#;
    assert!(serde_json::from_str::<Element>(ok).is_ok());
    let typo = r#"{"category":"level","name":"Roof","elevaton":6000}"#;
    let e = serde_json::from_str::<Element>(typo).unwrap_err().to_string();
    assert!(e.contains("elevaton"), "{e}");
}

#[test]
fn new_elements_default_to_the_types_a_new_model_starts_with() {
    let mut m = Model::new("t");
    let defaults = ["wall", "floor", "door", "window"].map(|c| m.default_type(c));
    assert_eq!(defaults, [Some("Generic - 200mm"), Some("Generic - 200mm"), Some("Single 900 x 2100"), Some("Fixed 1200 x 1500")]);
    assert_eq!(m.type_names("doors"), ["Single 800 x 2100", "Single 900 x 2100"], "any case, singular or plural");
    m.types.wall.remove("Generic - 200mm");
    assert_eq!(m.default_type("wall"), Some("Exterior - 300mm"), "else the first by name");
    assert_eq!(m.default_type("room"), Some("Standard"), "the one room type, with no floor or ceiling");
    assert_eq!(m.default_type("level"), None, "levels have no types");
}

#[test]
fn insert_never_reuses_an_id_from_a_stale_counter() {
    let mut m = Model::new("t");
    m.next_id = 1;
    let id = m.insert(wall(m.guid(100000), P2(0.0, 0.0), P2(5000.0, 0.0)));
    assert_eq!(id, 100_002, "past the levels, and never under six digits");
}

#[test]
fn a_stair_by_its_runs_is_held_to_the_rules_by_its_narrowest_run_and_its_shallowest_going() {
    let mut m = Model::new("t");
    let generic = crate::codes::generic().stairs.clone();
    m.stair_rules = Some(crate::codes::StairRules { width_min: 800.0, going_min: 260.0, going_max: 400.0, ..generic });
    let st: Stair = serde_json::from_value(serde_json::json!({
        "level": m.guid(100000), "height": 1400, "start": [0, 0], "angle": 0, "width": 1000, "riser": 175, "tread": 280,
        "flights": [{"start": [0, 0], "end": [840, 0], "width": 1000, "risers": 4},
            {"start": [1840, 0], "end": [2590, 0], "width": 700, "risers": 4}],
    }))
    .unwrap();
    let findings = crate::codes::stair_findings(&m, &st);
    let of = |rule: &str| findings.iter().find(|f| f.rule == rule).map(|f| f.value);
    assert_eq!((of("width_min"), of("going_min")), (Some(700.0), Some(250.0)), "{findings:?}");
    assert!(crate::codes::solve(&m, &st, Default::default()).is_empty(), "it is as it was drawn");
}

#[test]
fn the_two_points_follow_a_phase_and_an_option_renamed_or_gone() {
    use crate::phasing::{self, CREATED, OPTION, OptionSet};
    let mut m = Model::new("t");
    m.phases.push("Fit-out".into());
    m.coordinates.base_params.insert(CREATED.into(), "Fit-out".into());
    assert!(phasing::holds_phase(&m, None, "Fit-out"));
    m.phases.pop();
    m.phases.push("Handover".into());
    phasing::move_phase(&mut m, "Fit-out", Some("Handover"));
    assert_eq!(m.coordinates.base_params[CREATED], "Handover");
    assert!(!phasing::holds_phase(&m, None, "Fit-out"));

    m.option_sets.insert("Roof".into(), OptionSet { options: vec!["A".into(), "B".into()], primary: "A".into() });
    m.coordinates.survey_params.insert(OPTION.into(), "Roof: B".into());
    phasing::rename_option(&mut m, "Roof", "B", "C");
    assert_eq!(m.coordinates.survey_params[OPTION], "Roof: C");
    phasing::rename_set(&mut m, "Roof", "Top");
    assert_eq!(m.coordinates.survey_params[OPTION], "Top: C");
    phasing::forget_option(&mut m, "Top", "A");
    assert_eq!(m.coordinates.survey_params[OPTION], "Top: C", "another option's");
    phasing::forget_set(&mut m, "Top");
    assert!(m.coordinates.survey_params.is_empty());
}
