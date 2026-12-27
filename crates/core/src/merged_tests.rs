//! Walls, their joins and curtain walls where the parts of the engine meet: what a dimension made permanent measures to, how a
//! view shows its joins, a curtain wall's stored entries, and a curtain wall under the tools of every wall.
//!
//! A void of a component on a wall's side is in `face_void_tests.rs`, one through a compound wall's layers in
//! `host_void_tests.rs`.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;

use serde_json::{Value, json};

use crate::curtain_tests::{mullions, panels, run, wall};
use crate::engine::Session;
use crate::geom::P2;
use crate::handles::{self, Handle};
use crate::ids::Guid;
use crate::model::{Element, Id, JoinDisplay, Model};
use crate::sync::{Changes, Merged, changes, entries};
use crate::walls::joined_perpendicular;

/// The text of `saved/{file}.gz` of the baseline.
fn saved(file: &str) -> String {
    let path = format!("{}/tests/baseline/saved/{file}.gz", env!("CARGO_MANIFEST_DIR"));
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let mut text = String::new();
    flate2::read::GzDecoder::new(bytes.as_slice()).read_to_string(&mut text).unwrap();
    text
}

/// Fails unless a merge took all it was given.
#[track_caller]
fn all_taken(m: &Merged) {
    assert!(m.refused.is_empty(), "{:?}", m.refused);
    assert!(m.waiting.is_empty() && m.waiting_project.is_empty(), "{:?} {:?}", m.waiting, m.waiting_project.keys());
}

/// A new copy given everything `c` says.
#[track_caller]
fn copy_of(c: &Changes) -> Session {
    let mut s = Session::new();
    assert!(c.complete);
    all_taken(&s.merge(c, &BTreeSet::new()).unwrap());
    s
}

// ---- Joins ----

/// The dimension the canvas makes of a wall's own length when it is made permanent: to the wall square to it at each end where
/// one is joined, else to its own end. The walls it was measured to, and its value.
fn permanent(s: &mut Session, id: Id) -> ([Option<Id>; 2], f64) {
    let joined = [false, true].map(|end| joined_perpendicular(&s.model, id, end));
    let own = |end: &str| json!({"id": id, "point": end});
    let refs = [joined[0].map_or(own("start"), |a| json!({"id": a})), joined[1].map_or(own("end"), |b| json!({"id": b}))];
    let made = run(s, "dimension", json!({"refs": refs, "at": [3000, -1500]}));
    let values = made["values"].as_array().unwrap();
    assert_eq!(values.len(), 1, "{made}");
    (joined, values[0].as_f64().unwrap())
}

/// A wall 6 m long along x, one square to it at its start and, of `type`, one at its end.
fn three(ty: &str) -> (Session, [Id; 3]) {
    let mut s = Session::new();
    let made = [
        json!({"points": [[0, 0], [6000, 0]], "type": "Generic - 200mm", "height": 3000}),
        json!({"points": [[0, 0], [0, 4000]], "type": "Generic - 200mm", "height": 3000}),
        json!({"points": [[6000, 0], [6000, 4000]], "type": ty, "height": 3000}),
    ]
    .map(|p| wall(&mut s, p));
    (s, made)
}

#[test]
fn a_dimension_made_permanent_follows_our_joins() {
    // Joined at both ends: it measures the two walls, and what is typed into it moves the whole of the one at the end.
    let (mut s, [id, start, end]) = three("Generic - 200mm");
    assert_eq!(permanent(&mut s, id), ([Some(start), Some(end)], 6000.0));
    let made = s.model.elements.iter().find(|(_, e)| matches!(e, Element::Dimension(_))).map(|(id, _)| *id).unwrap();
    run(&mut s, "dimension_value", json!({"id": made, "value": 7000, "hold": "start"}));
    let ends = |id: Id| s.model.wall(id).map(|w| (w.start, w.end)).unwrap();
    let (a, b) = ends(end);
    assert!(a.dist(P2(7000.0, 0.0)) < 1e-6 && b.dist(P2(7000.0, 4000.0)) < 1e-6, "{a:?} {b:?}");
    let (a, b) = ends(start);
    assert!(a.dist(P2(0.0, 0.0)) < 1e-6 && b.dist(P2(0.0, 4000.0)) < 1e-6, "{a:?} {b:?}");

    // An end that isn't let join: the wall's own end there.
    let (mut s, [id, start, end]) = three("Generic - 200mm");
    run(&mut s, "modify", json!({"id": end, "join_start": false}));
    assert_eq!(permanent(&mut s, id), ([Some(start), None], 6000.0));
    let (mut s, [id, start, end]) = three("Generic - 200mm");
    run(&mut s, "modify", json!({"id": id, "join_start": false}));
    assert_eq!(permanent(&mut s, id), ([None, Some(end)], 6000.0), "{start} is not joined");

    // One put on another of its lines stays where it is, joined as it was.
    let (mut s, [id, start, end]) = three("Generic - 200mm");
    run(&mut s, "modify", json!({"id": end, "location": "exterior-finish"}));
    assert!(s.model.wall(end).unwrap().drawn_on.is_some(), "its ends are on another line now");
    assert_eq!(permanent(&mut s, id), ([Some(start), Some(end)], 6000.0));

    // A curtain wall joins nothing.
    let (mut s, [id, start, _]) = three("Storefront");
    assert_eq!(permanent(&mut s, id), ([Some(start), None], 6000.0));
}

/// Whether view `Level 1` and template `Joins` of `m` clean only joins of one type, and how the project's one join is shown.
#[track_caller]
fn shows_joins(m: &Model) {
    let level = m.elements.values().find_map(|e| match e {
        Element::Level(l) if l.name == "Level 1" => Some(l),
        _ => None,
    });
    assert!(level.expect("the level").graphics.same_type_joins, "the view");
    assert!(m.view_templates["Joins"].graphics.same_type_joins, "the template");
    let shown: Vec<JoinDisplay> = m.wall_joins.iter().map(|j| j.display).collect();
    assert!(shown == [JoinDisplay::DontClean], "the join: {} kept", shown.len());
}

#[test]
fn wall_join_display_is_kept() {
    let mut s = Session::new();
    let level = s.model.elements.iter().find(|(_, e)| matches!(e, Element::Level(l) if l.name == "Level 1")).map(|(id, _)| *id).unwrap();
    let a = wall(&mut s, json!({"points": [[0, 0], [6000, 0]], "type": "Generic - 200mm"}));
    let b = wall(&mut s, json!({"points": [[6000, 0], [6000, 4000]], "type": "Interior - 100mm"}));
    let before = s.model.clone();
    run(&mut s, "detail", json!({"view": level, "detail": "coarse", "wall_joins": "same-type"}));
    run(&mut s, "template", json!({"name": "Joins", "from": level}));
    run(&mut s, "wall_join", json!({"walls": [a, b], "display": "dont-clean"}));
    shows_joins(&s.model);

    // Saved and opened.
    let (m, left) = Model::read(&s.model.to_json().unwrap()).unwrap();
    assert!(left.is_empty(), "{left:?}");
    shows_joins(&m);

    // Told to a copy that has the project as it was: the level as an element, the template and the join as settings.
    let c = changes(&before, &s.model).unwrap();
    assert!(!c.elements.is_empty() && c.project.keys().any(|k| k.starts_with("view_templates/")), "{:?}", c.project.keys());
    let (m, merged) = before.merged(&c, &BTreeSet::new(), &c.ids).unwrap();
    all_taken(&merged);
    shows_joins(&m);

    // And to one that has nothing yet.
    let all = entries(&s.model).unwrap();
    let other = copy_of(&all);
    shows_joins(&other.model);
    shows_joins(&crate::sync::open(&all).unwrap().0);
    let said = entries(&other.model).unwrap();
    for (k, v) in all.project.iter().filter(|(k, _)| k.starts_with("view_templates/") || k.starts_with("wall_joins")) {
        assert_eq!(said.project.get(k), Some(v), "{k}");
    }
}

// ---- Curtain walls ----

/// Whether element `e` of a project's file is a curtain wall, a part of one or a door in one.
fn of_curtain(e: &Value) -> bool {
    ["curtainpanel", "mullion", "curtaingrid"].iter().any(|k| e["category"] == *k) || e.get("curtain").is_some() || e.get("cell").is_some()
}

/// Whether setting `key`, which says `v`, is a curtain wall's type, a panel's or a mullion's, or the name of one.
fn type_of_curtain(key: &str, v: &str) -> bool {
    ["types/curtain_panel/", "types/mullion/"].iter().any(|k| key.starts_with(k))
        || (key.starts_with("types/wall/") && v.contains("\"curtain\""))
}

fn json_in(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

/// A project's curtain walls as they were stored by the versions that wrote 30 to 33: a panel made of two, a mullion taken out,
/// one freed and a panel freed, a line drawn by hand, a door in a cell. Each is taken in with its id and its GUID and says the
/// same again, and so do the types.
#[test]
fn stored_entries_of_30_to_33_read_with_the_same_ids_guids_and_text() {
    for version in 30..=33 {
        let file = saved(&format!("ours-{version}-building.bimcraft"));
        let (m, left) = Model::read(&file).unwrap();
        assert!(left.is_empty(), "{version}: {left:?}");
        // An element is stored as its file has it, but for its GUID, which it is stored by.
        let file = json_in(&file);
        let mut c = entries(&m).unwrap();
        let mut stored = BTreeMap::new();
        for (id, e) in file["elements"].as_object().unwrap().iter().filter(|(_, e)| of_curtain(e)) {
            let mut e = e.clone();
            let guid = e.as_object_mut().unwrap().remove("guid").unwrap();
            let (guid, id) = (Guid::parse(guid.as_str().unwrap()).unwrap(), id.parse::<Id>().unwrap());
            assert_eq!(c.ids.get(&guid), Some(&id), "{version}: {guid}");
            c.elements.insert(guid, Some(e.to_string()));
            stored.insert(guid, (id, e));
        }
        let of = |kind: &str| stored.values().filter(|(_, e)| e["category"] == kind).count();
        assert!(of("curtainpanel") > 30 && of("mullion") > 70 && of("curtaingrid") == 2 && of("door") == 2, "{version}");
        // So is a type, under its GUID in the library.
        let library = file["library"].as_object().unwrap();
        let mut types = BTreeMap::new();
        for (map, kind) in [("curtain_panel", "type:curtainpanel"), ("mullion", "type:mullion"), ("wall", "type:wall")] {
            for (name, t) in file["types"][map].as_object().unwrap().iter().filter(|(_, t)| map != "wall" || t.get("curtain").is_some()) {
                let entry = library.values().find(|x| x["kind"] == kind && x["name"] == *name);
                let entry = entry.unwrap_or_else(|| panic!("{version}: no {kind} `{name}` in the library"));
                let key = format!("types/{map}/{}", entry["guid"].as_str().unwrap());
                assert!(c.project.contains_key(&key), "{version}: {key}");
                c.project.insert(key.clone(), Some(json!({"entry": t}).to_string()));
                types.insert(key, t);
            }
        }
        assert!(types.len() > 10, "{version}: {:?}", types.keys());
        let copy = copy_of(&c);
        copy.model.check().unwrap();
        // The whole room opened, too, by the numbers it says and as one from before.
        let room = crate::sync::open(&c).unwrap();
        let mut old = c.clone();
        old.project.retain(|k, _| !["lineage", "upstream", "coordinates"].contains(&k.as_str()));
        let before = crate::sync::open(&old).unwrap();
        assert_eq!((&room.1.refused, room.1.converted), (&Vec::new(), false), "{version}");
        assert_eq!((&before.1.refused, before.1.converted), (&Vec::new(), true), "{version}");
        for said in [&m, &copy.model, &room.0, &before.0].map(|m| entries(m).unwrap()) {
            for (guid, (id, e)) in &stored {
                assert_eq!(said.ids.get(guid), Some(id), "{version}: {guid}");
                assert_eq!(json_in(said.elements[guid].as_deref().unwrap()), *e, "{version}: {guid}");
            }
            for (key, t) in &types {
                assert_eq!(json_in(said.project[key].as_deref().unwrap())["entry"], **t, "{version}: {key}");
            }
        }
    }
}

/// The same of a project stored as entries by the last version that wrote 33: the text itself, letter for letter.
#[test]
fn a_stored_curtain_wall_says_the_same_text() {
    let kept = json_in(&saved("today-building-kept.entries"));
    let (m, left) = Model::read(&saved("today-building.bimcraft")).unwrap();
    assert!(left.is_empty(), "{left:?}");
    let mut c = entries(&m).unwrap();
    let mut elements: BTreeMap<Guid, (Id, String)> = BTreeMap::new();
    for (g, text) in kept["elements"].as_object().unwrap() {
        let text = text.as_str().unwrap();
        if of_curtain(&json_in(text)) {
            elements.insert(Guid::parse(g).unwrap(), (kept["ids"][g].as_u64().unwrap(), text.to_string()));
        }
    }
    let project = kept["project"].as_object().unwrap().iter().filter_map(|(k, v)| Some((k, v.as_str()?)));
    let project: BTreeMap<String, String> =
        project.filter(|(k, v)| type_of_curtain(k, v)).map(|(k, v)| (k.clone(), v.to_string())).collect();
    assert!(elements.len() > 100 && project.len() > 20, "{} and {}", elements.len(), project.len());
    c.elements.extend(elements.iter().map(|(g, (_, text))| (*g, Some(text.clone()))));
    c.ids.extend(elements.iter().map(|(g, (id, _))| (*g, *id)));
    c.project.extend(project.iter().map(|(k, v)| (k.clone(), Some(v.clone()))));
    let copy = copy_of(&c);
    let (room, opened) = crate::sync::open_text(&kept.to_string()).unwrap();
    assert_eq!(opened.refused, Vec::new());
    for said in [&m, &copy.model, &room].map(|m| entries(m).unwrap()) {
        for (g, (id, text)) in &elements {
            assert_eq!((said.ids.get(g), said.elements[g].as_ref()), (Some(id), Some(text)), "{g}");
        }
        for (k, v) in &project {
            assert_eq!(said.project[k].as_ref(), Some(v), "{k}");
        }
    }
}

/// Fails unless wall `id` is a curtain wall `long` by `high` whose panels fill it, each once, with a mullion round each.
#[track_caller]
fn whole(s: &Session, id: Id, long: f64, high: f64) {
    let w = s.model.wall(id).expect("the wall");
    assert!(crate::curtain::is_curtain(&s.model, w));
    assert!((w.start.dist(w.end) - long).abs() < 1e-6, "it is {long} long");
    assert!((s.model.top_z(w) - s.model.base_z(w) - high).abs() < 1e-6, "it is {high} high");
    let parts = panels(s, id);
    let area: f64 = parts.iter().map(|(_, p)| (p.span[1] - p.span[0]) * (p.span[3] - p.span[2])).sum();
    assert!((area - long * high).abs() < 1.0, "{} panels fill {area} mm² of {}", parts.len(), long * high);
    let inside = |p: &[f64; 4]| p[0] > -1e-6 && p[1] < long + 1e-6 && p[2] > -1e-6 && p[3] < high + 1e-6;
    assert!(parts.iter().all(|(_, p)| inside(&p.span)));
    // Two rows of as many panels: each has one mullion between it and the next, and the wall one all round.
    let across = parts.len() / 2;
    assert_eq!((parts.len(), mullions(s, id).len()), (2 * across, 3 * across + 2 * (across + 1)), "its parts");
    s.model.check().unwrap();
}

/// The parts of curtain wall `id`, each by its id and whole.
fn parts(s: &Session, id: Id) -> Vec<String> {
    let of = |k: &Id| serde_json::to_string(&s.model.elements[k]).unwrap();
    let mut out: Vec<String> = panels(s, id).iter().map(|(k, _)| format!("{k}: {}", of(k))).collect();
    out.extend(mullions(s, id).iter().map(|(k, _)| format!("{k}: {}", of(k))));
    out.sort();
    out
}

/// What is asked of any wall is asked of a storefront: it is laid out anew over its new length or height, and what is put on it
/// or beside it takes nothing out of it.
#[test]
fn new_wall_tools_leave_a_curtain_wall_whole() {
    let storefront = || {
        let mut s = Session::new();
        let id = wall(&mut s, json!({"points": [[0, 0], [6000, 0]], "type": "Storefront", "height": 3000}));
        whole(&s, id, 6000.0, 3000.0);
        (s, id)
    };

    // A length typed.
    let (mut s, id) = storefront();
    run(&mut s, "wall_length", json!({"id": id, "value": 9000}));
    whole(&s, id, 9000.0, 3000.0);
    run(&mut s, "wall_length", json!({"id": id, "value": 6000}));
    whole(&s, id, 6000.0, 3000.0);

    // Its ends and its height dragged in a 3D view.
    let (mut s, id) = storefront();
    for (handle, to, z, long, high) in [
        (Handle::End, P2(7500.0, 0.0), 0.0, 7500.0, 3000.0),
        (Handle::Start, P2(1500.0, 0.0), 0.0, 6000.0, 3000.0),
        (Handle::Top, P2(0.0, 0.0), 3600.0, 6000.0, 3600.0),
        (Handle::Base, P2(0.0, 0.0), 600.0, 6000.0, 3000.0),
    ] {
        assert!(handles::of(&s.model, id).iter().any(|(h, _)| *h == handle), "{handle:?}");
        let (command, p) = handles::command(&s.model, id, handle, to, z).unwrap();
        run(&mut s, command, p);
        whole(&s, id, long, high);
    }

    // A wall that ends on it and one at its corner: neither joins it, whatever is asked, and no part of it is another.
    let (mut s, id) = storefront();
    let was = parts(&s, id);
    let corner = wall(&mut s, json!({"points": [[6000, 0], [6000, 4000]], "type": "Generic - 200mm", "height": 3000}));
    wall(&mut s, json!({"points": [[3000, 0], [3000, 4000]], "type": "Generic - 200mm", "height": 3000}));
    for ask in [json!({"kind": "mitre"}), json!({"through": corner}), json!({"display": "dont-clean"})] {
        let mut p = ask;
        p["walls"] = json!([id, corner]);
        // Refused or kept for when it is a wall that joins: either leaves the wall as it is.
        let _ = s.execute("wall_join", &p);
        whole(&s, id, 6000.0, 3000.0);
        assert_eq!(parts(&s, id), was, "{p}");
    }
    run(&mut s, "modify", json!({"id": id, "join_end": false}));
    assert_eq!(parts(&s, id), was, "an end that isn't let join");

    // A component on its face, whether or not it takes one.
    let light = json!({"name": "Niche", "category": "generic", "types": {"A": {}}, "options": {"work_plane_based": true},
                       "forms": [{"profile": [[-200, -200], [200, -200], [200, 200], [-200, 200]], "from": 0, "to": 100}]});
    run(&mut s, "family", light);
    let on = json!({"family": "Niche", "at": [3000, 0, 1200], "host": {"face": {"element": id, "face": "exterior"}}});
    let _ = s.execute("component", &on);
    whole(&s, id, 6000.0, 3000.0);
    assert_eq!(parts(&s, id), was, "a component on its face");

    // And opened again it is what it was.
    let (m, left) = Model::read(&s.model.to_json().unwrap()).unwrap();
    assert!(left.is_empty(), "{left:?}");
    s.model = std::sync::Arc::new(m);
    whole(&s, id, 6000.0, 3000.0);
    assert_eq!(parts(&s, id), was, "saved and opened");
}
