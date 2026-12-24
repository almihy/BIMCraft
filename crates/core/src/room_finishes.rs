//! A room's own floor and ceiling.
//!
//! A room whose type names a floor type or a ceiling type has one of its own, which follows the room's boundary at the
//! walls' faces, wherever the project measures rooms. The room is the one source: its boundary is found once and written
//! to both. They keep that outline as any floor and ceiling do, so plans, sections, the 3D view, schedules and IFC read it
//! with no room found; `follow` brings it up to date after each command, on the levels the command changed only.

use std::cell::OnceCell;
use std::collections::BTreeSet;
use std::sync::Arc;

use crate::engine::Session;
use crate::geom::{self, P2, Region};
use crate::ids::Changed;
use crate::model::{Ceiling, Element, Finish, Floor, Guid, Id, Model, Part, Room, RoomArea, RoomType};
use crate::rooms::Rooms;

/// One of the changes `follow` makes, found while the model is borrowed and made after.
enum Edit {
    /// The element at this id as it is now.
    Put(Id, Element),
    /// A floor or a ceiling made for this room.
    Make(Id, Part, Element),
    /// This room's link to its floor or its ceiling.
    Link(Id, Part, Finish),
    /// A floor or a ceiling its room's type no longer asks for.
    Remove(Id),
}

fn finishes(m: &Model) -> bool {
    m.types.room.values().any(RoomType::finishes)
}

/// The floors and ceilings of rooms brought up to date with what the command that made the model of `before` changed: made
/// for a room whose type asks for one, given the room's boundary at the walls' faces where that differs, taken out where
/// the type asks for none any more. A project whose room types name no floor and no ceiling pays nothing.
pub(crate) fn follow(s: &mut Session, before: &Model) -> Result<(), String> {
    if !finishes(&s.model) && !finishes(before) {
        return Ok(());
    }
    let levels = dirty_levels(&s.model, before);
    follow_levels(s, levels.as_ref())
}

/// [`follow`] of every level, whatever changed: what a file read needs, and what the tests hold `follow` to.
#[cfg(test)]
pub(crate) fn follow_all(s: &mut Session) -> Result<(), String> {
    follow_levels(s, None)
}

/// The levels whose rooms' boundaries, or whose rooms' floors and ceilings, the change from `before` to `m` may have
/// touched; none, every level.
fn dirty_levels(m: &Model, before: &Model) -> Option<BTreeSet<Guid>> {
    // What a boundary at the faces is made of, besides the elements: how thick the walls are and how wide the columns;
    // and what a room's finishes are, its type.
    let (t, u) = (&*m.types, &*before.types);
    if !std::ptr::eq(t, u) && (t.wall != u.wall || t.column != u.column || t.structural_column != u.structural_column || t.room != u.room) {
        return None;
    }
    // A join the Wall Joins tool set changes the outlines of the walls that meet there, and none of the elements.
    if m.wall_joins != before.wall_joins {
        return None;
    }
    let Changed::Ids(ids) = m.elements.changed_since(&before.elements) else { return None };
    let levels: Vec<Guid> = m.levels().into_iter().map(|(id, _)| m.guid(id)).collect();
    let mut dirty = BTreeSet::new();
    for id in ids {
        for of in [before, m] {
            let Some(e) = of.elements.get(id) else { continue };
            let plane = |l: &Guid| of.elevation(*l) + of.level(*l).map_or(crate::model::CUT_HEIGHT, |x| x.computation_height);
            match e {
                // A level moved changes which walls bound which rooms.
                Element::Level(_) => return None,
                Element::Wall(w) => dirty.extend(levels.iter().filter(|l| of.bounding(w, **l))),
                Element::Column(c) | Element::StructuralColumn(c) => {
                    let (bottom, top) = of.span(c.level, c.base_offset, c.top_level, c.height);
                    dirty.extend(levels.iter().filter(|l| (bottom..top).contains(&plane(l))));
                }
                Element::RoomSeparator(rs) => {
                    dirty.insert(rs.level);
                }
                Element::Room(r) => {
                    dirty.insert(r.level);
                }
                // A floor or a ceiling: its room's, when it is one's; and a wall attached to a floor or a roof is as tall
                // as that lets it be.
                Element::Floor(_) | Element::Ceiling(_) | Element::Roof(_) => {
                    let Some(g) = of.elements.guid(id) else { continue };
                    for other in of.lookup().referrers(&g) {
                        match of.elements.get(other) {
                            Some(Element::Room(r)) => {
                                dirty.insert(r.level);
                            }
                            Some(Element::Wall(w)) => dirty.extend(levels.iter().filter(|l| of.bounding(w, **l))),
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
        }
    }
    Some(dirty)
}

/// A room's boundary as a floor's or a ceiling's outline and openings: its corners to the micron, each ring from its
/// south-west corner, so that the same boundary is the same points however its lines were arranged; none when a ring
/// isn't a simple outline (walls that meet at a point pinch one), which a floor can't be.
fn outline(g: &Region) -> Option<(Vec<P2>, Vec<Vec<P2>>)> {
    let outer = geom::tidy(&g.outer);
    let holes: Vec<Vec<P2>> = g.holes.iter().map(|h| geom::tidy(&h.iter().rev().copied().collect::<Vec<P2>>())).collect();
    let simple = |ring: &Vec<P2>| {
        ring.len() >= 3 && crate::sketch::solve(&crate::sketch::lines_of(ring, &[])).is_ok_and(|profile| profile.area() > 0.0)
    };
    (simple(&outer) && holes.iter().all(simple)).then_some((outer, holes))
}

fn follow_levels(s: &mut Session, levels: Option<&BTreeSet<Guid>>) -> Result<(), String> {
    let model = Arc::clone(&s.model);
    let m = &*model;
    let levels: Vec<Guid> = match levels {
        Some(l) => l.iter().copied().collect(),
        None => m.levels().into_iter().map(|(id, _)| m.guid(id)).collect(),
    };
    let rooms = Rooms::new(m);
    let mut edits = Vec::new();
    for level in levels {
        for &(id, r) in rooms.placed(level).iter() {
            let rt = m.types.room.get(&r.type_name);
            if rt.is_none_or(|t| !t.finishes()) && r.floor.is_none() && r.ceiling.is_none() {
                continue;
            }
            // Its boundary at the faces, found when a part first asks, once for both.
            let region = OnceCell::new();
            let region = || region.get_or_init(|| rooms.bound(r, RoomArea::Finish).ok().and_then(|g| outline(&g))).as_ref();
            for part in Part::BOTH {
                let want = rt.and_then(|t| t.finish(part));
                let mut link = r.finish(part);
                if let Finish::Connected(g) = link {
                    let is = matches!(
                        (part, m.elements.get(g)),
                        (Part::Floor, Some(Element::Floor(_))) | (Part::Ceiling, Some(Element::Ceiling(_)))
                    );
                    // Deleted, it is let go as Disconnect lets it; a copy of a room names the room's own, and has none yet.
                    let theirs = || {
                        m.lookup()
                            .referrers(&g)
                            .any(|o| o < id && matches!(m.elements.get(o), Some(Element::Room(x)) if x.finish(part) == link))
                    };
                    if !is {
                        link = Finish::Disconnected;
                    } else if theirs() {
                        link = Finish::None;
                    }
                }
                // (A floor or a ceiling made links itself to its room, when it is made.)
                let mut making = false;
                match (link, want) {
                    (Finish::Connected(g), None) => {
                        edits.extend(m.elements.id(g).map(Edit::Remove));
                        link = Finish::None;
                    }
                    (Finish::Disconnected, None) => link = Finish::None,
                    (Finish::None, Some((ty, offset))) => {
                        if let Some((outer, holes)) = region() {
                            edits.push(Edit::Make(id, part, made(r, part, ty, offset, outer.clone(), holes.clone())));
                            making = true;
                        }
                    }
                    (Finish::Connected(g), Some((ty, offset))) => {
                        if let (Some(at), Some(old)) = (m.elements.id(g), m.elements.get(g)) {
                            let new = followed(m, old, r, ty, offset, region());
                            if new != *old {
                                edits.push(Edit::Put(at, new));
                            }
                        }
                    }
                    _ => {}
                }
                if !making && link != r.finish(part) {
                    edits.push(Edit::Link(id, part, link));
                }
            }
        }
    }
    drop(rooms);
    let mut gone = Vec::new();
    for edit in edits {
        let m = s.model_mut();
        match edit {
            Edit::Put(id, e) => {
                m.elements.insert(id, e);
            }
            Edit::Make(room, part, e) => {
                let id = m.insert(e);
                let link = m.elements.guid(id).map_or(Finish::None, Finish::Connected);
                if let Some(Element::Room(r)) = m.elements.get_mut(room) {
                    *r.finish_mut(part) = link;
                }
            }
            Edit::Link(room, part, link) => {
                if let Some(Element::Room(r)) = m.elements.get_mut(room) {
                    *r.finish_mut(part) = link;
                }
            }
            Edit::Remove(id) => gone.push(id),
        }
    }
    if !gone.is_empty() {
        crate::commands::delete_elements(s, &gone)?;
    }
    Ok(())
}

/// A floor or a ceiling for room `r`, of type `ty`, `offset` from its level, in the room's phases and design option.
fn made(r: &Room, part: Part, ty: &str, offset: f64, boundary: Vec<P2>, openings: Vec<Vec<P2>>) -> Element {
    let params = [crate::phasing::CREATED, crate::phasing::DEMOLISHED, crate::phasing::OPTION]
        .into_iter()
        .filter_map(|k| Some((k.to_string(), r.params.get(k)?.clone())))
        .collect();
    match part {
        Part::Floor => Element::Floor(Floor {
            type_name: ty.into(),
            level: r.level,
            boundary,
            openings,
            offset,
            slope: 0.0,
            arrow: None,
            structural: false,
            pattern_origin: P2(0.0, 0.0),
            pattern_angle: 0.0,
            sketch: Vec::new(),
            shape: Default::default(),
            contours: 0.0,
            contours_hidden: false,
            excavated_by: Vec::new(),
            graded_from: None,
            params,
        }),
        Part::Ceiling => {
            Element::Ceiling(Ceiling { type_name: ty.into(), level: r.level, boundary, openings, offset, sketch: Vec::new(), params })
        }
    }
}

/// Room `r`'s floor or ceiling `old` as the room has it now: on its level, of its type's type and offset, and along
/// `region` when the room is bounded (unbounded, its outline stays as it was). A floor's shape keeps what still lies on it.
fn followed(m: &Model, old: &Element, r: &Room, ty: &str, offset: f64, region: Option<&(Vec<P2>, Vec<Vec<P2>>)>) -> Element {
    match old {
        Element::Floor(f) => {
            let mut new = Floor { type_name: ty.into(), level: r.level, offset, ..f.clone() };
            if let Some((outer, holes)) = region.filter(|(outer, holes)| *outer != f.boundary || *holes != f.openings) {
                new.shape = crate::commands::shape_within(m, f, outer, holes).0;
                (new.boundary, new.openings, new.sketch) = (outer.clone(), holes.clone(), Vec::new());
            }
            Element::Floor(new)
        }
        Element::Ceiling(c) => {
            let mut new = Ceiling { type_name: ty.into(), level: r.level, offset, ..c.clone() };
            if let Some((outer, holes)) = region.filter(|(outer, holes)| *outer != c.boundary || *holes != c.openings) {
                (new.boundary, new.openings, new.sketch) = (outer.clone(), holes.clone(), Vec::new());
            }
            Element::Ceiling(new)
        }
        other => other.clone(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use crate::engine::Session;
    use crate::model::{Element, Id, RoomArea};

    fn run(s: &mut Session, c: &str, p: Value) -> Value {
        s.execute(c, &p).unwrap_or_else(|e| panic!("{c} {p}: {e}"))
    }

    /// A 4000 x 3000 box of 200 mm walls on their centre lines, with a room in it of a type that has a floor: its east wall
    /// and the room's floor.
    fn room_with_floor(s: &mut Session) -> (Id, Id) {
        run(s, "type", json!({"category": "room", "name": "Finished", "floor": "Generic - 200mm"}));
        let walls = run(s, "wall", json!({"points": [[0, 0], [4000, 0], [4000, 3000], [0, 3000]], "closed": true}));
        let room = run(s, "room", json!({"point": [2000, 1500], "type": "Finished"}))["id"].as_u64().unwrap();
        let Some(Element::Room(r)) = s.model.elements.get(room) else { panic!("no room {room}") };
        let floor = r.floor.connected().and_then(|g| s.model.elements.id(g)).unwrap();
        (walls["ids"][1].as_u64().unwrap(), floor)
    }

    /// Where floor `id`'s outline ends in the east.
    fn east(s: &Session, id: Id) -> f64 {
        let Some(Element::Floor(f)) = s.model.elements.get(id) else { panic!("no floor {id}") };
        f.boundary.iter().fold(f64::NEG_INFINITY, |x, p| x.max(p.0))
    }

    fn wall_x(s: &Session, id: Id) -> f64 {
        s.model.wall(id).map_or(f64::NAN, |w| w.start.0)
    }

    #[test]
    fn a_rooms_floor_follows_its_wall_in_the_same_undo_step() {
        let mut s = Session::new();
        let (wall, floor) = room_with_floor(&mut s);
        let steps = s.history().len();
        assert_eq!((wall_x(&s, wall), east(&s, floor)), (4000.0, 3900.0));
        run(&mut s, "move", json!({"ids": [wall], "by": [500, 0]}));
        assert_eq!((wall_x(&s, wall), east(&s, floor), s.history().len()), (4500.0, 4400.0, steps + 1));
        run(&mut s, "undo", json!({}));
        assert_eq!((wall_x(&s, wall), east(&s, floor), s.history().len()), (4000.0, 3900.0, steps), "one undo gives both back");
    }

    #[test]
    fn a_rooms_floor_follows_a_wall_that_a_locked_dimension_moves() {
        let mut s = Session::new();
        let (wall, floor) = room_with_floor(&mut s);
        let grid = run(&mut s, "grid", json!({"start": [6000, -2000], "end": [6000, 5000]}))["id"].as_u64().unwrap();
        let d = run(&mut s, "dimension", json!({"refs": [{"id": wall}, {"id": grid}], "at": [5000, -1000]}))["id"].as_u64().unwrap();
        run(&mut s, "dimension_constraint", json!({"id": d, "locked": [0]}));
        run(&mut s, "move", json!({"ids": [grid], "by": [500, 0]}));
        assert_eq!((wall_x(&s, wall), east(&s, floor)), (4500.0, 4400.0));
        run(&mut s, "undo", json!({}));
        assert_eq!((wall_x(&s, wall), east(&s, floor)), (4000.0, 3900.0));
    }

    #[test]
    fn a_rooms_floor_follows_a_wall_join_squared_off() {
        // A room round the outside of a corner of two 200 mm walls at 60 degrees, whose Butt runs to a point in the room.
        let mut s = Session::new();
        run(&mut s, "type", json!({"category": "room", "name": "Finished", "floor": "Generic - 200mm"}));
        let y = 4000.0 * 60f64.to_radians().sin();
        let points = json!([[4000, 0], [0, 0], [2000, y], [2000, 6000], [-3000, 6000], [-3000, -3000], [4000, -3000]]);
        let walls = run(&mut s, "wall", json!({"points": points, "closed": true}));
        let room = run(&mut s, "room", json!({"point": [-1500, 0], "type": "Finished"}))["id"].as_u64().unwrap();
        // The room's area at the walls' faces, and its floor's, mm2.
        let areas = |s: &Session| {
            let Some(Element::Room(r)) = s.model.elements.get(room) else { panic!("no room {room}") };
            let Some(Element::Floor(f)) = r.floor.connected().and_then(|g| s.model.elements.get(g)) else { panic!("no floor") };
            (s.model.room_region_at(r, RoomArea::Finish).unwrap().area(), crate::geom::area(&f.boundary))
        };
        let (in_room, floor) = areas(&s);
        assert!((in_room - floor).abs() < 100.0, "{in_room} {floor}");
        let steps = s.history().len();
        run(&mut s, "wall_join", json!({"walls": [walls["ids"][0], walls["ids"][1]], "kind": "square-off"}));
        let (squared, followed) = areas(&s);
        // The point is 200 mm across, and as long as that over the tangent of 60 degrees.
        assert!((squared - in_room - 20_000.0 / 60f64.to_radians().tan()).abs() < 1.0, "{in_room} {squared}");
        assert!((squared - followed).abs() < 100.0, "{squared} {followed}");
        assert_eq!(s.history().len(), steps + 1);
        run(&mut s, "undo", json!({}));
        assert_eq!((areas(&s), s.model.wall_joins.len()), ((in_room, floor), 0), "one undo gives both back");
    }
}
