//! An element as agents read it: its fields (what it points at by GUID), its `id` and `guid`, and the values worked out
//! from it (lengths, areas, volumes, its room, a stair's runs). The commands answer with it, and a schedule's fields and a
//! tag's text read from it.

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use crate::coordinates::Point;
use crate::geom::{self, P2, micron};
use crate::library::Kind as LibKind;
use crate::model::{Column, Component, Element, Floor, Id, Mass, Model, Unbound, Wall, paper};
use crate::rebar;
use crate::sketch;
use crate::stairs;
use crate::units::m2;
use crate::walls::Axis;

/// An element as agents read it: its fields (what it points at by GUID) plus its `id`, its `guid` and derived values. The
/// Survey Point and the Project Base Point, which are no elements, have a row too, by the ids of their library entries
/// ([`Point::id`]).
pub fn element_json(m: &Model, id: Id) -> Value {
    element_json_with(m, id, &crate::rooms::Rooms::new(m))
}

/// [`element_json`], a room's boundary found among `rooms`: what one look at many elements shares.
pub fn element_json_with(m: &Model, id: Id, rooms: &crate::rooms::Rooms) -> Value {
    json_of(m, id, Some(rooms), true)
}

/// [`element_json_with`] less what is measured from the element's solids ([`measured`]: a wall's area and volume, a floor's, a roof's
/// and a ceiling's volume), which is what costs: a schedule or a tag reads those only where it shows them, and asks [`measured`] for
/// them then.
pub fn element_json_light(m: &Model, id: Id, rooms: &crate::rooms::Rooms) -> Value {
    json_of(m, id, Some(rooms), false)
}

/// [`element_json`] less what is found among the rooms of its level: a component's room, a door's or window's From Room,
/// To Room and the room it swings into. What wants an element's name, type or mark, often (the status bar, a tag that
/// shows no room, IDs of Selection), and not its rooms nor what is measured from its solids ([`measured`]); a room's own boundary
/// and a tag's text are still found.
pub fn element_json_bare(m: &Model, id: Id) -> Value {
    json_of(m, id, None, false)
}

/// Whether `key` of an element's JSON is one [`measured`] gives.
pub fn is_measured(key: &str) -> bool {
    matches!(key, "area_m2" | "volume_m3")
}

/// What element `id`'s JSON says that is measured from its solids (as the model keeps them, [`Model::solids`]): a wall's `area_m2`
/// and `volume_m3`, a floor's, roof's and ceiling's `volume_m3`. [`element_json_with`] has them, [`element_json_light`] and
/// [`element_json_bare`] leave them out.
pub fn measured(m: &Model, id: Id) -> Map<String, Value> {
    let mut out = Map::new();
    match m.elements.get(id) {
        // One side's area and the volume, less the doors and windows in it, as Revit's wall Area and Volume.
        Some(Element::Wall(_)) => {
            if let Some(q) = crate::quantities::wall(m, id) {
                out.insert("area_m2".into(), json!(m2(q.net_side)));
                out.insert("volume_m3".into(), json!(m3(q.net_volume)));
            }
        }
        // What a floor holds, less its openings and the shafts through it: under a variable layer, less where its top falls.
        Some(Element::Floor(f) | Element::Toposolid(f)) => {
            out.insert("volume_m3".into(), json!(m3(crate::quantities::floor_at(m, id, f).net_volume)));
        }
        // What a roof holds through its thickness.
        Some(Element::Roof(r)) => {
            out.insert("volume_m3".into(), json!(m3(crate::quantities::roof_at(m, id, r).volume)));
        }
        Some(Element::Ceiling(c)) => {
            out.insert("volume_m3".into(), json!(m3(crate::quantities::ceiling_at(m, id, c).volume)));
        }
        _ => {}
    }
    out
}

fn json_of(m: &Model, id: Id, rooms: Option<&crate::rooms::Rooms>, measures: bool) -> Value {
    let Some(e) = m.elements.get(id) else { return point_json(m, id) };
    let mut extra = Map::new();
    extra.insert("id".into(), json!(id));
    extra.insert("guid".into(), json!(m.guid(id)));
    if m.is_pinned(id) {
        extra.insert("pinned".into(), json!(true));
    }
    // Room Bounding, which a file leaves out while it is on.
    if let Element::Wall(Wall { room_bounding, .. })
    | Element::Column(Column { room_bounding, .. })
    | Element::StructuralColumn(Column { room_bounding, .. }) = e
    {
        extra.insert("room_bounding".into(), json!(room_bounding));
    }
    // Its family's OmniClass number and title, where it has one.
    if let Some(o) = e.family().and_then(|(f, _)| m.families.get(f)).and_then(|f| f.omniclass.as_ref()) {
        extra.insert("omniclass".into(), json!(o));
    }
    // Its type's and its family's GUIDs, beside their names.
    e.clone().lib_refs_mut(&mut |kind, name| {
        let key = match kind {
            LibKind::Type(_) => "type_guid",
            LibKind::Family => "family_guid",
            _ => return,
        };
        if let Some(g) = m.library.guid(kind, name) {
            extra.insert(key.into(), json!(g));
        }
    });
    // Its type's identity data (Type Mark, Manufacturer…): what a schedule's and a tag's fields of that name read.
    if let Some(identity) = m.type_identity(e) {
        extra.extend(identity.set().map(|(k, v)| (k.to_string(), v)));
    }
    // The room a component is in, as Revit's Room parameter (`Rooms::component`: its family's room calculation point, else its
    // insertion point, in a room's volume): by GUID, with its number and name for schedules and tags; left out outside every room.
    if let (Element::Component(c), Some(rooms)) = (e, rooms)
        && let Some(id) = rooms.component(c)
        && let Some(Element::Room(r)) = m.elements.get(id)
    {
        extra.insert("room".into(), json!(m.guid(id)));
        extra.insert("room_number".into(), json!(r.number));
        extra.insert("room_name".into(), json!(r.name));
    }
    // What a board's circuits load: worked out from them, never saved.
    if let Some(t) = crate::electrical::board_totals(m, id) {
        extra.insert("installed_va".into(), json!(t.installed_va));
        extra.insert("demand_va".into(), json!(t.demand_va));
        if let Some(a) = t.current_a {
            extra.insert("current_a".into(), json!(a));
        }
    }
    // A distribution board's data, by the names of Revit's parameters, which schedules and agents read it by.
    if let Element::Component(Component { panel: Some(p), .. }) = e {
        if let Some(d) = &p.distribution {
            extra.insert("distribution_system".into(), json!(d));
        }
        if let Some(a) = p.mains {
            extra.insert("mains".into(), json!(a));
        }
        if let Some(n) = p.slots {
            extra.insert("slots".into(), json!(n));
        }
        if let Some(g) = p.supply_from {
            extra.insert("supply_from".into(), json!(g));
        }
    }
    match e {
        Element::CadImport(ci) => {
            if let Some(cad) = m.cads.get(&ci.cad) {
                extra.insert("source".into(), json!(cad.source()));
                extra.insert("entities".into(), json!(cad.dxf().count()));
                extra.insert("layers".into(), json!(cad.dxf().layers.len()));
                extra.insert("unit".into(), json!(cad.dxf().unit));
                if let Some(path) = cad.path() {
                    extra.insert("linked".into(), json!(path));
                }
                // A drawing not read (yet): why, in place of what it draws.
                if let Some(why) = cad.unread() {
                    extra.insert("unread".into(), json!(why));
                }
            }
            if let Some(b) = m.cad_box(id) {
                extra.insert("extents".into(), json!(b));
            }
        }
        Element::RoomSeparator(rs) => {
            extra.insert("length".into(), json!(hundredth(rs.start.dist(rs.end))));
        }
        Element::Image(im) => {
            if let Some(t) = m.image_types.get(&im.type_name) {
                let [sx, sy] = im.scales(t);
                extra.insert("source".into(), json!(t.source()));
                extra.insert("horizontal_scale".into(), json!((sx * 1e6).round() / 1e6));
                extra.insert("vertical_scale".into(), json!((sy * 1e6).round() / 1e6));
                extra.insert("lines".into(), json!(t.lines().map_or(0, |c| c.dxf().count())));
            }
            extra.insert("corners".into(), json!(im.corners().map(read_point)));
        }
        Element::Rebar(rb) => {
            let length = rebar::length(&rb.path);
            extra.insert("length".into(), json!(hundredth(length)));
            extra.insert("weight_kg".into(), json!((rebar::weight_kg(rb.diameter, length) * 1000.0).round() / 1000.0));
        }
        Element::PointCloud(pc) => {
            if let Some(cloud) = m.clouds.get(&pc.cloud) {
                extra.insert("points".into(), json!(cloud.len()));
                extra.insert("source".into(), json!(cloud.source()));
                if !cloud.stations().is_empty() {
                    extra.insert("stations".into(), json!(cloud.stations()));
                }
            }
        }
        Element::Wall(w) => {
            let axis = Axis::of(w);
            extra.insert("length".into(), json!(hundredth(axis.length() * 1e4) / 1e4));
            extra.insert("height".into(), json!(hundredth(m.top_z(w) - m.base_z(w))));
            extra.insert("thickness".into(), json!(m.thickness(w)));
            if let Some(r) = axis.radius() {
                extra.insert("radius".into(), json!(hundredth(r)));
            }
            // The walls each end is joined to (by id), as Revit's Elements At Join: those ending there with it and one it
            // ends on. A curtain wall joins none.
            if !crate::curtain::is_curtain(m, w) {
                extra.insert("joined_at_start".into(), json!(crate::walls::joined_at(m, id, false)));
                extra.insert("joined_at_end".into(), json!(crate::walls::joined_at(m, id, true)));
            }
            // A curtain wall says so, with how many panels and mullions it has and where its grid lines are (mm along it
            // from its start, and mm over its base, the borders first and last): a facade read without listing its parts.
            if let Some(g) = crate::curtain::grid(m, id) {
                let count = |want: fn(&Element) -> bool| {
                    m.hosted_by(m.guid(id)).into_iter().filter(|c| m.elements.get(*c).is_some_and(want)).count()
                };
                extra.insert("curtain_wall".into(), json!(true));
                extra.insert("panels".into(), json!(count(|e| matches!(e, Element::CurtainPanel(_)))));
                extra.insert("mullions".into(), json!(count(|e| matches!(e, Element::Mullion(_)))));
                // The doors that fill cells of it (`curtain_door`), where it has any.
                let doors = crate::curtain::doors_of(m, m.guid(id));
                if !doors.is_empty() {
                    extra.insert("doors".into(), json!(doors.len()));
                    extra.insert("door_ids".into(), json!(doors));
                }
                // The basic walls it is embedded in (Automatically Embed), by id.
                if let Some(Element::Wall(cw)) = m.elements.get(id)
                    && crate::curtain::curtain_of(m, cw).is_some_and(|c| c.embed)
                {
                    let mut hosts: Vec<Id> = Vec::new();
                    if let Some(b) = crate::walls::reach(m, cw) {
                        for other in m.lookup().walls_near_at(&[(b, m.base_z(cw), m.top_z(cw))], 1.0) {
                            if other != id && m.wall(other).is_some_and(|host| crate::curtain::embeds(m, cw, host).is_some()) {
                                hosts.push(other);
                            }
                        }
                    }
                    hosts.sort_unstable();
                    extra.insert("embedded_in".into(), json!(hosts));
                }
                extra.insert("vertical_grid".into(), json!(g.u.iter().map(|l| hundredth(l.at)).collect::<Vec<_>>()));
                extra.insert("horizontal_grid".into(), json!(g.v.iter().map(|l| hundredth(l.at)).collect::<Vec<_>>()));
            }
        }
        Element::Door(o) | Element::Window(o) => {
            if let (Some(t), Some(w)) = (m.opening_type(e), m.wall(o.host)) {
                extra.insert("width".into(), json!(t.width));
                extra.insert("height".into(), json!(t.height));
                if let Some(op) = t.operation {
                    extra.insert("operation".into(), json!(op.name()));
                }
                extra.insert("level".into(), json!(w.level));
                extra.insert("at".into(), json!(m.anchor(id)));
                // A curtain wall's door says so: it fills a cell of its wall's grid, and its width and height are the cell's.
                if o.cell_size().is_some() {
                    extra.insert("curtain_door".into(), json!(true));
                }
                // The rooms either side, as Revit's From Room and To Room (set as it was placed: a door's To Room, the one it
                // swung into), the room a door swings into now, and its hinge and the side of its wall it swings to: what its
                // flips mean, said back.
                let room = |id: Option<Id>| match id.and_then(|id| m.elements.get(id).map(|r| (id, r))) {
                    Some((id, Element::Room(r))) => json!({"id": id, "guid": m.guid(id), "number": r.number, "name": r.name}),
                    _ => Value::Null,
                };
                if let Some(rooms) = rooms {
                    if let Some((from, to)) = rooms.from_to(e) {
                        extra.insert("from_room".into(), room(from));
                        extra.insert("to_room".into(), room(to));
                    }
                    if let Some(into) = rooms.swings_into(e) {
                        extra.insert("swings_into".into(), room(into));
                    }
                }
                if let Element::Door(_) = e {
                    if let Some(h) = m.door_hinge(e) {
                        extra.insert("hinge".into(), json!([hundredth(h.0), hundredth(h.1)]));
                    }
                    if let Some(way) = m.opening_way(e) {
                        extra.insert("swing".into(), json!(if way.to > 0.0 { "left" } else { "right" }));
                    }
                    if o.family.is_none() {
                        extra.insert("thickness".into(), json!(t.leaf()));
                    }
                }
                // Of a family: every parameter's value, worked out.
                if let Some(v) = o
                    .family
                    .as_ref()
                    .and_then(|n| m.families.get(n))
                    .and_then(|f| f.values_in(&o.type_name, &o.params, m.thickness(w)).ok())
                {
                    extra.insert("values".into(), values_json(v));
                }
            }
        }
        Element::Dimension(d) => {
            extra.insert("values".into(), json!(m.dimension_values(d).into_iter().map(hundredth).collect::<Vec<_>>()));
            extra.insert("labels".into(), json!(m.dimension_labels(d)));
        }
        // Every parameter's value, worked out, and how high it reaches over its base.
        Element::Component(cp) => {
            if let Some(v) = m.families.get(&cp.family).and_then(|f| f.values(&cp.type_name, &cp.params).ok()) {
                extra.insert("values".into(), values_json(v));
            }
            // What it draws and where it joins a system, as its family's connectors say for its type, placed where it
            // stands: none for a family with none.
            let cs = m.component_connectors(cp);
            if !cs.is_empty() {
                extra.insert("connectors".into(), Value::Array(cs.iter().map(connector_json).collect()));
            }
            let base = m.elevation(cp.level) + cp.offset;
            let top = m.component_pieces(cp).iter().map(|p| p.top).fold(base, f64::max);
            extra.insert("height".into(), json!(hundredth(top - base)));
            // Its work plane, as Properties shows it, and its Offset from Host: on a level, its height over it.
            extra.insert("work_plane".into(), json!(m.work_plane_name(cp)));
            extra.insert("offset_from_host".into(), json!(cp.host.map_or(cp.offset, |h| h.offset)));
            // What it is hosted on, a face's element or a reference plane (Revit's Host); none on a level.
            if let Some(h) = cp.host {
                extra.insert("host_element".into(), json!(h.host.guid()));
            }
            shared_at(m, &mut extra, cp.at, base);
            // A parking space: its number, its size and its sides' angle (its type's), and what it stands on.
            if crate::carpark::is_bay(m, cp) {
                let mark = cp.params.get(m.language.word(crate::family::site::MARK)).cloned().unwrap_or(json!(""));
                extra.insert("mark".into(), mark);
                if let Some((w, d, a)) = crate::carpark::bay_size(m, cp) {
                    extra.insert("width".into(), json!(w));
                    extra.insert("depth".into(), json!(d));
                    extra.insert("stall_angle".into(), json!(a));
                }
                let (host, _) = crate::carpark::surface_at(m, cp.level, cp.at);
                extra.insert("host".into(), json!(host.and_then(|g| m.elements.id(g))));
            }
        }
        Element::Column(col) | Element::StructuralColumn(col) | Element::Footing(col) => {
            let (bottom, top) = m.column_span(e);
            extra.insert("height".into(), json!(top - bottom));
            shared_at(m, &mut extra, col.at, bottom);
            if let Some(t) = m.column_type(e) {
                extra.insert("width".into(), json!(t.width));
                extra.insert("depth".into(), json!(t.depth));
                extra.insert("round".into(), json!(t.round));
                if let Some(pr) = &t.profile {
                    steel_take_off(&mut extra, pr, (t.width, t.depth), top - bottom, true);
                }
            }
        }
        // Its section, how long it runs along its axis, and the heights of its centre line's ends.
        crate::model::run_arm!(_) => {
            if let (Some(t), Some(g)) = (m.run_type(e), m.run_geom(e)) {
                extra.insert("width".into(), json!(t.width));
                extra.insert("depth".into(), json!(t.depth));
                extra.insert("round".into(), json!(t.round));
                extra.insert("length".into(), json!(hundredth(g.length())));
                extra.insert("axis".into(), json!([g.a, g.b].map(|p| p.map(hundredth))));
                if let Some(pr) = &t.profile {
                    // shortcut: a beam of no material is weighed as steel too, until materials carry a density.
                    let steel = t.material.is_empty() || t.material == m.language.word("Metal");
                    steel_take_off(&mut extra, pr, (t.width, t.depth), g.length(), steel);
                }
            }
        }
        Element::Stair(st) => {
            let (n, each, length) = m.flight(st);
            let (bottom, top) = m.stair_span(st);
            extra.insert("height".into(), json!(top - bottom));
            extra.insert("risers".into(), json!(n));
            extra.insert("riser_height".into(), json!(hundredth(each)));
            extra.insert("length".into(), json!(length));
            // Whether it stands on each level on its way (always said, so a front end can switch it); and its storeys.
            extra.insert("multistorey".into(), json!(st.multistorey));
            // Its location line and how far it stands from it, said when they are the usual ones too.
            extra.insert("line".into(), json!(st.line));
            extra.insert("offset".into(), json!(st.offset));
            extra.insert("base_offset".into(), json!(st.base_offset));
            extra.insert("top_offset".into(), json!(st.top_offset));
            extra.insert("lock_going".into(), json!(st.lock_going));
            if st.multistorey {
                let storeys: Vec<Value> = (m.storeys(st).into_iter())
                    .map(|(level, base, rise)| {
                        let (n, each, _) = m.flight_of(st, rise);
                        json!({"level": level, "elevation": base, "risers": n, "riser_height": hundredth(each)})
                    })
                    .collect();
                extra.insert("storeys".into(), json!(storeys));
            }
            // Where it is outside the project's building code: in short, and each finding of its own, which a front end lists.
            let outside = crate::codes::stair_findings(m, st);
            let said = match outside.len() {
                0 => "Inside the rules".to_string(),
                1 => "Outside 1 rule".to_string(),
                n => format!("Outside {n} rules"),
            };
            extra.insert("code_check".into(), json!(said));
            if !outside.is_empty() {
                extra.insert("code_findings".into(), json!(outside));
            }
            runs(&mut extra, &stairs::stair(m, st));
        }
        Element::Ramp(r) => {
            let (bottom, top) = m.span(r.level, 0.0, r.top_level, r.height);
            let l = stairs::ramp(m, r);
            extra.insert("height".into(), json!(top - bottom));
            extra.insert("length".into(), json!(hundredth(l.runs.iter().map(|r| r.length).sum())));
            // Each run's slope as it climbs, percent: a sketched ramp's are worked out from its path and its rise.
            let grades: Vec<f64> = l
                .runs
                .iter()
                .map(|run| if run.length > 1e-9 { hundredth((run.z.1 - run.z.0) / run.length * 100.0) } else { 0.0 })
                .collect();
            extra.insert("run_slopes".into(), json!(grades));
            runs(&mut extra, &l);
        }
        Element::Railing(rl) => {
            let path: Vec<P2> = stairs::railing(m, rl).into_iter().map(|(p, _)| micron(p)).collect();
            extra.insert("path".into(), json!(path));
            extra.insert("level".into(), json!(m.level_of(e)));
            extra.insert("height".into(), json!(m.types.railing.get(&rl.type_name).map(|t| t.height)));
        }
        Element::Roof(r) => {
            let faces = m.roof_faces(r).unwrap_or_default();
            let ridge = faces
                .iter()
                .flat_map(|(loops, p)| loops.iter().flatten().map(|q| p.at(*q)))
                .fold(m.elevation(r.level) + r.offset, f64::max);
            let outline = m.roof_outline(r);
            let q = crate::quantities::roof_areas_at(m, r);
            extra.insert("ridge".into(), json!(hundredth(ridge)));
            extra.insert("area_m2".into(), json!(m2(q.plan_area)));
            // Its surface, as Revit's roof Area.
            extra.insert("surface_area_m2".into(), json!(m2(q.surface_area)));
            extra.insert("perimeter_m".into(), json!(m_of(q.perimeter)));
            extra.insert("outline".into(), json!(outline.into_iter().map(micron).collect::<Vec<_>>()));
        }
        Element::Sheet(sh) => {
            // Which title block it's drawn with, the built-in one ("") too, which the file leaves out.
            extra.insert("title_block".into(), json!(sh.title_block));
            extra.insert("paper".into(), json!(paper(&sh.size)));
            // What its title block's fields say, filled in; and which of them are its own to give.
            extra.insert("title_values".into(), json!(crate::titleblock::sheet_values(m, id)));
            if let Some(tb) = m.title_blocks.get(&sh.title_block) {
                let own: Vec<&str> =
                    tb.fields.iter().filter(|f| f.scope == crate::titleblock::Scope::Sheet).map(|f| f.key.as_str()).collect();
                extra.insert("sheet_fields".into(), json!(own));
            }
            let on: Vec<Id> =
                m.elements.iter().filter(|(_, e)| matches!(e, Element::Viewport(v) if m.same(v.sheet, id))).map(|(id, _)| *id).collect();
            extra.insert("viewports".into(), json!(on));
        }
        Element::Viewport(v) => {
            extra.insert("title".into(), json!(m.view_name(v.view)));
            // Its size on the sheet is found by drawing it: `bimcraft-core`'s `element_json` adds it.
            extra.insert("follow_scale".into(), json!(v.follow_scale));
        }
        Element::Section(v) | Element::Elevation(v) => {
            let l = v.looking();
            extra.insert("length".into(), json!(v.start.dist(v.end)));
            // `+ 0.0`: no `-0`.
            extra.insert("looking".into(), json!([l.0 + 0.0, l.1 + 0.0]));
        }
        Element::Tag(t) => {
            let text = rooms.map_or_else(|| m.tag_text(t), |rooms| m.tag_text_with(t, rooms));
            extra.insert("text".into(), json!(text));
            extra.insert("level".into(), json!(m.level_of(e)));
            extra.insert("at".into(), json!(m.anchor(t.host).map(|a| a + t.offset)));
        }
        Element::Site(st) => {
            // Its area: its outline's, less its holes.
            let a: f64 =
                st.outline.iter().map(|p| geom::area(&p.outer).abs() - p.holes.iter().map(|h| geom::area(h).abs()).sum::<f64>()).sum();
            extra.insert("area_m2".into(), json!(m2(a)));
            if let Some(n) = st.props.get("result").and_then(|r| r.get("stalls")) {
                extra.insert("stalls".into(), n.clone());
            }
        }
        Element::PropertyLine(pl) => {
            extra.insert("area_m2".into(), json!(m2(pl.area())));
            let ring = pl.ring();
            let perimeter: f64 = ring.iter().zip(ring.iter().cycle().skip(1)).map(|(a, b)| a.dist(*b)).sum();
            extra.insert("perimeter_m".into(), json!((perimeter / 10.0).round() / 100.0));
            // The buildable line its setbacks draw, and its area.
            let buildable = pl.buildable();
            let area: f64 = buildable.iter().map(|r| geom::area(r)).sum::<f64>().max(0.0);
            extra.insert("buildable".into(), json!(buildable));
            extra.insert("buildable_area_m2".into(), json!(m2(area)));
            // Its sides from corner to corner, an arc by its chord as in Revit's Edit Table; from north on the map, where the
            // project lies on one turned.
            let corners: Vec<P2> = pl.points.iter().map(|q| P2(q[0], q[1])).collect();
            let rotation = m.georeference.as_ref().map_or(0.0, |g| g.rotation);
            let segments: Vec<Value> = geom::ring_edges(&corners)
                .map(|(a, b)| {
                    let (bearing, azimuth) = crate::site::bearing(a, b, rotation);
                    json!({"from": a, "to": b, "length": hundredth(a.dist(b)), "bearing": bearing, "azimuth": azimuth})
                })
                .collect();
            extra.insert("segments".into(), json!(segments));
        }
        Element::SubDivision(sd) => {
            extra.insert("area_m2".into(), json!(m2(m.subdivision_area(sd))));
            if let Some(level) = m.subdivision_level(sd) {
                extra.insert("level".into(), json!(level));
            }
            extra.insert("offset".into(), json!(sd.offset));
            extra.insert("region".into(), json!(m.subdivision_region(sd)));
        }
        // A panel and a mullion: their wall's level, what they measure and what they are made of (`quantities.rs`).
        Element::CurtainPanel(p) => {
            let q = crate::quantities::panel(m, p);
            extra.insert("width".into(), json!(q.width));
            extra.insert("height".into(), json!(q.height));
            extra.insert("area_m2".into(), json!(m2(q.area)));
            extra.insert("volume_m3".into(), json!(fine_m3(q.volume)));
            extra.insert("pinned".into(), json!(!p.free));
            if let Some(w) = m.wall(p.host) {
                extra.insert("level".into(), json!(w.level));
            }
            if let Some(t) = m.types.curtain_panel.get(&p.type_name) {
                extra.insert("thickness".into(), json!(t.thickness));
                extra.insert("material".into(), json!(t.material));
            }
        }
        Element::Mullion(x) => {
            extra.insert("length".into(), json!(x.length()));
            extra.insert("pinned".into(), json!(!x.free));
            if let Some(w) = m.wall(x.host) {
                extra.insert("level".into(), json!(w.level));
            }
            if let (Some(q), Some(t)) = (crate::quantities::mullion(m, x), m.types.mullion.get(&x.type_name)) {
                extra.insert("thickness".into(), json!(q.thickness));
                extra.insert("width".into(), json!(q.width));
                extra.insert("volume_m3".into(), json!(fine_m3(q.volume)));
                extra.insert("material".into(), json!(t.material));
            }
        }
        Element::CurtainGrid(_) => {}
        Element::WallOpening(o) => {
            if let Some(w) = m.wall(o.host) {
                extra.insert("level".into(), json!(w.level));
                let ((s0, s1), (z0, z1)) = o.cut(m, w);
                let axis = crate::walls::Axis::of(w);
                let round = |v: f64| (v * 1000.0).round() / 1000.0;
                extra.insert("at".into(), json!(axis.at(o.offset, 0.0)));
                extra.insert("from".into(), json!(round(s0)));
                extra.insert("to".into(), json!(round(s1)));
                extra.insert("bottom".into(), json!(round(z0)));
                extra.insert("top".into(), json!(round(z1)));
                extra.insert("area_m2".into(), json!(round((s1 - s0) * (z1 - z0) / 1e6)));
            }
        }
        // Areas less the openings and shafts through them.
        Element::Floor(f) | Element::Toposolid(f) => {
            let q = crate::quantities::floor_areas_at(m, f);
            extra.insert("area_m2".into(), json!(m2(q.net_area)));
            extra.insert("thickness".into(), json!(m.types.floor.get(&f.type_name).map_or(0.0, |t| t.thickness)));
            extra.insert("perimeter_m".into(), json!(m_of(q.perimeter)));
            // How high its top is, at its lowest and its highest, its shape's points too.
            extra.insert("top".into(), top_range(m, f));
            // Where its top's model pattern starts and how far it's turned: shown at their defaults too, to be set by modify.
            extra.insert("pattern_origin".into(), json!(f.pattern_origin));
            extra.insert("pattern_angle".into(), json!(f.pattern_angle));
            // The room it follows, when it is a room's own.
            if let Some((room, _)) = m.finish_of(id) {
                extra.insert("room".into(), json!(room));
            }
            // A graded region's cut and fill against the existing ground (Revit's Cut, Fill and Net Cut/Fill), m³.
            if let Element::Toposolid(_) = e
                && let Some((cut, fill)) = m.cut_fill(f)
            {
                let r = |v: f64| (v * 1000.0).round() / 1000.0;
                extra.insert("cut_m3".into(), json!(r(cut)));
                extra.insert("fill_m3".into(), json!(r(fill)));
                extra.insert("net_m3".into(), json!(r(cut - fill)));
            }
        }
        Element::Ceiling(cl) => {
            let q = crate::quantities::ceiling_areas_at(m, cl);
            extra.insert("area_m2".into(), json!(m2(q.net_area)));
            extra.insert("perimeter_m".into(), json!(m_of(q.perimeter)));
            if let Some(t) = m.types.ceiling.get(&cl.type_name) {
                extra.insert("thickness".into(), json!(t.thickness));
                extra.insert("grid".into(), json!(t.grid));
            }
            if let Some((room, _)) = m.finish_of(id) {
                extra.insert("room".into(), json!(room));
            }
        }
        Element::Shaft(sh) => {
            let (bottom, top) = m.span(sh.level, sh.base_offset, sh.top_level, sh.height);
            extra.insert("height".into(), json!(top - bottom));
            extra.insert("area_m2".into(), json!(m2(geom::area(&sh.boundary).abs())));
        }
        Element::Mass(ms) => {
            let (area, height, volume) = mass_size(m, ms);
            extra.insert("area_m2".into(), json!(area));
            extra.insert("height".into(), json!(height));
            extra.insert("volume_m3".into(), json!(volume));
            let gross: f64 = m.mass_slices(ms).iter().map(|(_, z, _)| geom::area(&m.mass_outline(ms, *z)).abs()).sum();
            extra.insert("gross_floor_area_m2".into(), json!(m2(gross)));
            extra.insert("levels".into(), json!(m.mass_slices(ms).iter().map(|(l, _, _)| *l).collect::<Vec<Id>>()));
        }
        Element::Room(r) => {
            let bound = match rooms {
                Some(rooms) => rooms.bound(r, m.room_area),
                None => crate::rooms::Rooms::new(m).bound(r, m.room_area),
            };
            if let Err(Unbound::Shared(other)) = bound {
                extra.insert("shares_space_with".into(), json!(other));
            }
            let region = bound.ok();
            extra.insert("enclosed".into(), json!(region.is_some()));
            extra.insert("area_m2".into(), json!(region.as_ref().map_or(0.0, |g| m2(g.area()))));
            extra.insert("perimeter_m".into(), json!(region.as_ref().map_or(0.0, |g| (g.perimeter() / 10.0).round() / 100.0)));
            let height = m.room_height(r);
            extra.insert("unbounded_height".into(), json!(height));
            extra.insert("volume_m3".into(), json!(region.as_ref().map_or(0.0, |g| (g.area() * height / 1e7).round() / 100.0)));
        }
        Element::Text(n) => {
            extra.insert("level".into(), json!(m.level_of(e)));
            extra.insert("size".into(), json!(m.text_types.get(&n.type_name).map(|t| t.size)));
        }
        Element::DetailGroup(g) => {
            extra.insert("members".into(), json!(m.detail_groups.get(&g.type_name).map_or(0, |t| t.members.len())));
            extra.insert("level".into(), json!(m.level_of(e)));
        }
        Element::RepeatingDetail(r) => {
            extra.insert("count".into(), json!(r.places().map_or(0, |v| v.len())));
            extra.insert("level".into(), json!(m.level_of(e)));
        }
        Element::FilledRegion(r) => {
            let area = sketch::solve(&r.sketch).map_or(0.0, |p| p.area());
            extra.insert("area_m2".into(), json!(m2(area)));
            extra.insert("level".into(), json!(m.level_of(e)));
            extra.insert("pattern_origin".into(), json!(r.pattern_origin));
            extra.insert("pattern_angle".into(), json!(r.pattern_angle));
        }
        Element::DetailLine(l) => {
            let length = l.curve.length();
            extra.insert("shape".into(), json!(l.curve.kind()));
            extra.insert("length".into(), json!(hundredth(length)));
            extra.insert("level".into(), json!(m.level_of(e)));
        }
        Element::Spot(sp) if sp.slope => {
            let read = m.spot_slope(sp);
            extra.insert("slope".into(), json!(read.map(|(f, _)| hundredth(f))));
            extra.insert("toward".into(), json!(read.and_then(|(_, d)| d).map(|d| [hundredth(d.0), hundredth(d.1)])));
            extra.insert("level".into(), json!(m.level_of(e)));
        }
        Element::Spot(sp) if sp.coordinate => {
            let read = m.spot_coordinate_reads(sp);
            extra.insert("east".into(), json!(read.map(|r| hundredth(r.east))));
            extra.insert("north".into(), json!(read.map(|r| hundredth(r.north))));
            extra.insert("elevation".into(), json!(read.and_then(|r| r.elevation).map(hundredth)));
            extra.insert("text".into(), json!(m.spot_coordinate_text(sp)));
            extra.insert(
                "type".into(),
                json!(sp.type_name.clone().or_else(|| crate::spots::default_type(&m.spot_coordinate_types, sp.origin).cloned())),
            );
            extra.insert("leader".into(), json!(sp.leader));
            extra.insert("shoulder".into(), json!(sp.shoulder));
            extra.insert("level".into(), json!(m.level_of(e)));
        }
        Element::Spot(sp) => {
            extra.insert("elevation".into(), json!(m.spot_reads(sp).map(hundredth)));
            extra.insert("level".into(), json!(m.level_of(e)));
        }
        Element::Link(l) => {
            extra.insert("loaded".into(), json!(m.loaded.contains_key(&l.path)));
            extra.insert("elements".into(), json!(m.loaded.get(&l.path).map(|o| o.elements.len())));
        }
        // Its Computation Height, which its JSON leaves out at the usual 1200 mm.
        Element::Level(l) => {
            extra.insert("computation_height".into(), json!(l.computation_height));
            extra.insert("elevation_shown".into(), json!(hundredth(m.level_shown(l))));
        }
        Element::Dimension3D(d) => {
            extra.insert("length".into(), json!(hundredth(d.length())));
        }
        Element::Circuit(c) => {
            extra.insert("panel_id".into(), json!(m.elements.id(c.panel)));
            extra.insert("device_ids".into(), json!(c.devices.iter().filter_map(|g| m.elements.id(*g)).collect::<Vec<Id>>()));
            extra.insert("level".into(), json!(m.level_of(e)));
            extra.insert("demand_factor".into(), json!(c.demand_factor));
            if let Ok((name, v)) = crate::electrical::circuit_voltage(m, c) {
                extra.insert("voltage_name".into(), json!(name));
                extra.insert("voltage_v".into(), json!(v.nominal));
            }
            if let Some(t) = crate::electrical::circuit_totals(m, c) {
                extra.insert("installed_va".into(), json!(t.installed_va));
                extra.insert("demand_va".into(), json!(t.demand_va));
                extra.insert("current_a".into(), json!(t.current_a));
                extra.insert("pole_va".into(), json!(t.pole_va));
            }
        }
        Element::PanelSchedule(ps) => {
            if let Some(b) = m.elements.id(ps.panel) {
                extra.insert("panel_id".into(), json!(b));
                extra.insert("slots".into(), json!(crate::electrical::slot_count(m, b)));
            }
        }
        Element::Grid(_)
        | Element::RefPlane(_)
        | Element::Schedule(_)
        | Element::View3D(_)
        | Element::PlanView(_)
        | Element::ProjectInfo(_) => {}
    }
    if measures {
        extra.extend(measured(m, id));
    }
    let mut v = serde_json::to_value(e).unwrap_or_default();
    if let Some(o) = v.as_object_mut() {
        o.extend(extra);
    }
    v
}

/// The Survey Point's row or the Project Base Point's, by the id of its library entry; null for any other id. A number that
/// is 0 is left out, as an element's is.
fn point_json(m: &Model, id: Id) -> Value {
    let co = &m.coordinates;
    let (point, params, pinned) = match Point::of(m, id) {
        Some(p @ Point::Survey) => (p, &co.survey_params, co.survey_pinned),
        Some(p @ Point::Base) => (p, &co.base_params, co.base_pinned),
        Some(Point::Internal) | None => return Value::Null,
    };
    let [x, y, z] = point.at(co);
    let [east, north, height] = m.shared(P2(x, y), z);
    let angle = m.angle_to_true_north();
    let round = |v: f64| (v * 1000.0).round() / 1000.0;
    let mut o = Map::new();
    o.insert("category".into(), json!(point.subcategory()));
    o.insert("id".into(), json!(id));
    o.insert("guid".into(), json!(m.library.get(id).map(|e| e.guid)));
    o.insert("at".into(), json!(P2(x, y)));
    if pinned {
        o.insert("pinned".into(), json!(true));
    }
    if !params.is_empty() {
        o.insert("params".into(), json!(params));
    }
    // Worked out from the site, what is 0 may come a hair off it.
    let mut number = |key: &str, v: f64| {
        if v.abs() > 1e-6 {
            o.insert(key.into(), json!(v));
        }
    };
    number("elevation", z);
    // The survey point says its shared coordinates to the last digit, the base point the angle.
    if point == Point::Survey {
        number("east", east);
        number("north", north);
        number("height", height);
        o.insert("clipped".into(), json!(co.clipped));
    } else {
        number("angle", angle);
    }
    o.insert("shared".into(), json!({"east": round(east), "north": round(north), "height": round(height)}));
    o.insert("angle_to_true_north".into(), json!(angle));
    Value::Object(o)
}

/// Where point `at`, at height `z`, stands in the active location's shared coordinates, as `shared_east`, `shared_north` and
/// `shared_elevation`.
fn shared_at(m: &Model, extra: &mut Map<String, Value>, at: P2, z: f64) {
    let q = m.frames().to_shared([at.0, at.1, z]);
    for (k, v) in ["shared_east", "shared_north", "shared_elevation"].into_iter().zip(q) {
        extra.insert(k.into(), json!(hundredth(v)));
    }
}

/// A profiled member's take-off for its JSON (and so its schedule): its section's name, its area (cm²) and, when it is
/// `steel`, its weight per metre (kg/m) and its weight (kg) over `length` mm.
fn steel_take_off(extra: &mut Map<String, Value>, p: &crate::model::Profile, (width, depth): (f64, f64), length: f64, steel: bool) {
    let name = if p.name.is_empty() {
        let size = |x: f64| format!("{}", hundredth(x));
        format!("{} {} x {}", p.shape.word(), size(depth), size(width))
    } else {
        p.name.clone()
    };
    let area = p.area(width, depth);
    let per_metre = area * 1e-6 * crate::profiles::STEEL_DENSITY;
    extra.insert("profile".into(), json!(name));
    extra.insert("section_area_cm2".into(), json!(hundredth(area / 100.0)));
    if steel {
        extra.insert("weight_kg_m".into(), json!(hundredth(per_metre)));
        extra.insert("weight_kg".into(), json!(hundredth(per_metre * length / 1000.0)));
    }
}

/// A connector, worked out, as JSON: an electrical one's load in VA in all and in each phase; a pipe one's domain, flow and
/// size; and, placed, where it is and the way it faces in the model.
pub fn connector_json((c, at, direction): &crate::family::PlacedConnector) -> Value {
    let mut o = json!({"id": c.id, "guid": c.guid, "kind": c.kind});
    if !c.name.is_empty() {
        o["name"] = json!(c.name);
    }
    if c.kind.electrical() {
        for (k, v) in [
            ("system", json!(c.system)),
            ("poles", json!(c.poles)),
            ("voltage", json!(c.voltage)),
            ("load_va", json!(c.load_va)),
            ("load_va_by_phase", json!(c.load_va_by_phase)),
            ("power_factor", json!(c.power_factor)),
            ("classification", json!(c.classification)),
        ] {
            o[k] = v;
        }
    }
    if let Some(d) = c.domain {
        o["domain"] = json!(d);
    }
    if c.kind == crate::family::ConnectorKind::Pipe || c.flow != crate::family::Flow::Both {
        o["flow"] = json!(c.flow);
    }
    if let Some(x) = c.size {
        o["size"] = json!(x);
    }
    if let Some(p) = at {
        o["at"] = json!(p);
    }
    if let Some(d) = direction {
        o["direction"] = json!(d);
    }
    o
}

pub fn hundredth(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

/// mm³ as m³, to the litre.
pub fn m3(mm3: f64) -> f64 {
    (mm3 / 1e6).round() / 1e3
}

/// mm³ as m³, to the cubic centimetre: a panel's and a mullion's, which a litre would round by a tenth.
pub fn fine_m3(mm3: f64) -> f64 {
    (mm3 / 1e3).round() / 1e6
}

/// mm as m, to the centimetre.
pub fn m_of(mm: f64) -> f64 {
    (mm / 10.0).round() / 100.0
}

/// A mass's footprint area (m²), height (mm) and volume (m³).
pub fn mass_size(m: &Model, ms: &Mass) -> (f64, f64, f64) {
    let (bottom, top) = m.span(ms.level, ms.base_offset, ms.top_level, ms.height);
    (m2(geom::area(&ms.boundary).abs()), top - bottom, (m.mass_volume(ms, bottom, top) / 1e7).round() / 100.0)
}

/// A stair's or a ramp's runs, each from its foot to its top, and where its last one ends.
pub fn runs(extra: &mut Map<String, Value>, l: &stairs::Layout) {
    let runs: Vec<[P2; 2]> = l.runs.iter().map(|r| [micron(r.start), micron(r.end())]).collect();
    extra.insert("end".into(), json!(runs.last().map(|r| r[1])));
    extra.insert("runs".into(), json!(runs));
}

/// A floor's top at its lowest and its highest, mm above the project's zero, to the hundredth.
pub fn top_range(m: &Model, f: &Floor) -> Value {
    let (lo, hi) = m
        .floor_faces(f)
        .iter()
        .flat_map(|(ring, plane)| ring.iter().map(move |q| plane.at(*q)))
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), z| (lo.min(z), hi.max(z)));
    json!([hundredth(lo), hundredth(hi)])
}

/// A family's parameters' values, worked out, as JSON.
pub fn values_json(v: BTreeMap<String, crate::family::Val>) -> Value {
    // The type's name and the planes' places are among them for the formulas; no parameter is called so.
    let own = |k: &str| k != crate::family::TYPE_KEY && !k.starts_with("ref(");
    Value::Object(
        v.into_iter()
            .filter(|(k, _)| own(k))
            .map(|(k, v)| match v {
                crate::family::Val::Number(x) => (k, json!(x)),
                crate::family::Val::Text(t) => (k, json!(t)),
            })
            .collect::<Map<String, Value>>(),
    )
}

pub fn read_point(p: P2) -> Value {
    json!([read_mm(p.0), read_mm(p.1)])
}

/// A length or a coordinate as `cad_read` gives it: mm to the hundredth, never -0.
pub fn read_mm(x: f64) -> f64 {
    hundredth(x) + 0.0
}

#[cfg(test)]
mod tests {
    use std::io::Read;
    use std::path::PathBuf;

    use flate2::read::GzDecoder;

    use super::*;
    use crate::ids::Guid;

    fn baseline() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../core/tests/baseline")
    }

    /// Saved project `name`, opened.
    fn opened(name: &str) -> Model {
        let mut text = String::new();
        let file = std::fs::File::open(baseline().join(format!("saved/{name}.bimcraft.gz"))).unwrap();
        GzDecoder::new(file).read_to_string(&mut text).unwrap();
        Model::read(&text).unwrap().0
    }

    /// The rows `figures-extra.json` keeps of `name`, by GUID.
    fn kept(name: &str) -> Map<String, Value> {
        let text = std::fs::read_to_string(baseline().join("figures-extra.json")).unwrap();
        let all: Value = serde_json::from_str(&text).unwrap();
        all["rows"][name].as_object().unwrap().clone()
    }

    /// The same, a number to the last digit a map's coordinate holds.
    fn same(a: &Value, b: &Value) -> bool {
        match (a, b) {
            (Value::Number(a), Value::Number(b)) => (a.as_f64().unwrap() - b.as_f64().unwrap()).abs() <= 2e-6,
            (Value::Array(a), Value::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b)),
            (Value::Object(a), Value::Object(b)) => a.len() == b.len() && a.iter().all(|(k, v)| b.get(k).is_some_and(|w| same(v, w))),
            _ => a == b,
        }
    }

    #[test]
    fn the_two_points_are_rows_as_before() {
        for name in ["ours-27-site", "ours-33-site"] {
            let m = opened(name);
            let mut points = 0;
            for (guid, was) in kept(name) {
                let point = match was["category"].as_str().unwrap() {
                    "surveypoint" => Some(Point::Survey),
                    "projectbasepoint" => Some(Point::Base),
                    _ => None,
                };
                let id = point.map_or_else(|| m.elements.id(Guid::parse(&guid).unwrap()), |p| p.id(&m)).unwrap();
                let mut now = element_json(&m, id);
                let o = now.as_object_mut().unwrap();
                let mut was = was.as_object().unwrap().clone();
                if point.is_some() {
                    points += 1;
                    // Its id is its library entry's.
                    assert_eq!(o.remove("id"), Some(json!(id)));
                    was.remove("id");
                } else {
                    let corners = was["points"].as_array().unwrap();
                    let segments = o.remove("segments").unwrap();
                    let segments = segments.as_array().unwrap();
                    assert_eq!(segments.len(), corners.len(), "{name} {guid}");
                    for (s, p) in segments.iter().zip(corners) {
                        assert_eq!((&s["from"][0], &s["from"][1]), (&p[0], &p[1]), "{name} {guid}");
                    }
                    // Along the project's x axis, the project turned 15 degrees.
                    if let Some(s) = segments.iter().find(|s| s["from"] == json!([0.0, 0.0]) && s["to"] == json!([60000.0, 0.0])) {
                        assert_eq!((&s["length"], &s["azimuth"]), (&json!(60000.0), &json!(75.0)));
                        assert_eq!(s["bearing"], "N 75°00'00\" E");
                    }
                }
                let o = &*o;
                let keys = |o: &Map<String, Value>| o.keys().cloned().collect::<std::collections::BTreeSet<_>>();
                assert_eq!(keys(o), keys(&was), "{name} {guid}");
                for (k, v) in &was {
                    assert!(same(v, &o[k]), "{name} {guid} {k}: {v} then, {} now", o[k]);
                }
            }
            assert_eq!(points, 2, "{name}");
            // The internal origin is no row, as what is nothing of the project's.
            assert_eq!(element_json(&m, Point::Internal.id(&m).unwrap()), Value::Null);
            assert_eq!(element_json(&m, 1), Value::Null);
        }
    }

    #[test]
    fn a_storefronts_row_says_what_the_revit_build_reads() {
        // What a curtain wall's row and its children's are read by, each by its category.
        let read: [(&str, &[&str]); 5] = [
            (
                "wall",
                &[
                    "curtain_wall",
                    "curtain",
                    "panels",
                    "mullions",
                    "vertical_grid",
                    "horizontal_grid",
                    "guid",
                    "id",
                    "type",
                    "level",
                    "length",
                ],
            ),
            ("curtainpanel", &["category", "host", "type", "key", "span", "free"]),
            ("mullion", &["category", "host", "type", "key", "free", "vertical", "at", "from", "to", "border"]),
            ("curtaingrid", &["category", "host", "vertical", "at"]),
            ("door", &["category", "host", "type", "panel", "cell"]),
        ];
        let of = |category: &str| read.iter().find(|(c, _)| *c == category).unwrap().1;
        let mut m = opened("ours-33-building");
        let was = kept("ours-33-building");
        for (guid, was) in &was {
            let now = element_json(&m, m.elements.id(Guid::parse(guid).unwrap()).unwrap());
            for k in of(was["category"].as_str().unwrap()) {
                assert!(same(&was[*k], &now[*k]), "{guid} {k}: {} then, {} now", was[*k], now[*k]);
            }
        }
        // What this one hasn't: a grid of its own, a panel and a mullion unpinned, a border's mullion, a line drawn by hand.
        let first = |category: &str| {
            let (guid, _) = was.iter().find(|(_, r)| r["category"] == category).unwrap();
            m.elements.id(Guid::parse(guid).unwrap()).unwrap()
        };
        let (wall, panel, mullion, door) = (first("wall"), first("curtainpanel"), first("mullion"), first("door"));
        let host = m.guid(wall);
        if let Some(Element::Wall(w)) = m.elements.get_mut(wall) {
            w.curtain.vertical.number = 6;
        }
        if let Some(Element::CurtainPanel(p)) = m.elements.get_mut(panel) {
            p.free = true;
        }
        if let Some(Element::Mullion(x)) = m.elements.get_mut(mullion) {
            (x.vertical, x.border, x.free) = (true, 1, true);
        }
        let line = m.insert(Element::CurtainGrid(crate::curtain::GridLine { host, vertical: true, at: 750.0 }));
        for (id, category) in [(wall, "wall"), (panel, "curtainpanel"), (mullion, "mullion"), (line, "curtaingrid"), (door, "door")] {
            let row = element_json(&m, id);
            for k in of(category) {
                assert!(!row[*k].is_null(), "{category} has no {k}: {row}");
            }
        }
        assert_eq!(element_json(&m, wall)["curtain"], json!({"vertical": {"number": 6}}));
        assert_eq!(element_json(&m, line)["at"], json!(750.0));
    }
}
