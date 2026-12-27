//! Projects and families from before, opened: each holds, measures and draws what it did, by the figures its own engine gave of
//! it (`tests/baseline/`). What no saved project holds is written into the text of one, so it is read as the file it was.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;

use serde_json::{Map, Value, json};

use crate::engine::Session;
use crate::family::forms::FormKind;
use crate::ids::Guid;
use crate::model::{Element, Model, Side};
use crate::{engine, family, geom, gltf, graphics, link, model};

#[path = "../tests/baseline/measure.rs"]
mod measure;
#[path = "../tests/baseline/record.rs"]
mod record;

use measure::{Figures, flat, of, same};
use record::{compare, record};

type Record = Map<String, Value>;

const BASELINE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/baseline");

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    s.execute(id, &p).unwrap_or_else(|e| panic!("{id} {p}: {e}"))
}

/// The text of the saved project `name`.
fn saved(name: &str) -> String {
    let path = format!("{BASELINE}/saved/{name}.bimcraft.gz");
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let mut text = String::new();
    flate2::read::GzDecoder::new(bytes.as_slice()).read_to_string(&mut text).unwrap();
    text
}

fn json_of(path: &str) -> Value {
    let path = format!("{BASELINE}/{path}");
    serde_json::from_str(&std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))).unwrap()
}

/// The saved project `name` as its text holds it, to write into.
fn before(name: &str) -> Value {
    serde_json::from_str(&saved(name)).unwrap()
}

/// Project `v`, one of ours from before, opened with nothing left out of it.
fn opened(v: &Value) -> Model {
    assert_eq!(crate::convert::origin(v).unwrap().line, crate::convert::Line::Ours, "it is not read as one of before");
    let (m, left) = Model::read(&v.to_string()).unwrap();
    assert!(left.is_empty(), "{left:?}");
    m
}

fn session_of(m: Model) -> Session {
    let mut s = Session::new();
    s.model = std::sync::Arc::new(m);
    s
}

// ---- Projects ----

/// What a project opened now has otherwise than when its figures were taken, by design: the survey and the base point are the
/// project's and no elements, and the library has an entry for each point, the site, the spot coordinates' types, room types and stair types.
fn otherwise(key: &str) -> bool {
    [
        // What a title block's fields said is the project's information now.
        "counts/project",
        "counts/surveypoint",
        "counts/projectbasepoint",
        "library/coordinate-point",
        "library/location",
        "library/spot-coordinate-type",
        "library/type:room",
        "library/type:stair",
    ]
    .contains(&key)
}

/// What is wrong with saved project `name` opened, by the figures beside it: what its own engine said of it, and what opening it
/// was known to change.
fn against_its_sidecar(name: &str) -> Vec<String> {
    let text = saved(name);
    let side = json_of(&format!("saved/{name}.json"));
    let (m, left) = match Model::read(&text) {
        Ok(read) => read,
        Err(e) => return vec![format!("{name}: refused: {e}")],
    };
    let mut wrong: Vec<String> = left.iter().map(|p| format!("{name}: it leaves out {p}")).collect();
    let mut was = Figures::new();
    ["counts", "library", "figures", "mesh"].iter().for_each(|k| flat(k, &side[*k], &mut was));
    let opening = &side["on_opening"];
    for (k, now) in opening["changed"].as_object().into_iter().flatten() {
        match now[1].as_f64() {
            Some(x) => was.insert(k.clone(), x),
            None => was.remove(k),
        };
    }
    // One of BIMCraft's own past 17 was refused when the figures were taken, so its walls are its own engine's: they join by our
    // rules now, and a roof's area is measured by ours. Its spot coordinates were counted among the spots.
    let its_own = opening["refused"].is_string();
    let now = of(&m);
    for k in was.keys().chain(now.keys()).collect::<BTreeSet<_>>() {
        if otherwise(k)
            || (its_own
                && (k.starts_with("mesh/") || ["figures/roof/area_m2", "counts/spot", "counts/spotcoordinate"].contains(&k.as_str())))
        {
            continue;
        }
        match (was.get(k), now.get(k)) {
            (Some(a), Some(b)) if same(k, *a, *b) => {}
            // A figure this engine gives and that one didn't.
            (None, Some(_)) if k.starts_with("figures/") => {}
            (a, b) => wrong.push(format!("{name}: {k} was {a:?}, now {b:?}")),
        }
    }
    // Every element is there under its GUID, but the points.
    let v: Value = serde_json::from_str(&text).unwrap();
    for (k, e) in v["elements"].as_object().unwrap() {
        let point = ["surveypoint", "projectbasepoint"].contains(&e["category"].as_str().unwrap_or_default());
        let guid = Guid::parse(e["guid"].as_str().unwrap_or(k));
        if !point && guid.is_some_and(|g| m.elements.id(g).is_none()) {
            wrong.push(format!("{name}: {} {k} is gone", e["category"]));
        }
    }
    wrong
}

#[test]
fn every_saved_project_opens_as_its_sidecar_says() {
    let mut names: Vec<String> = std::fs::read_dir(format!("{BASELINE}/saved"))
        .unwrap()
        .filter_map(|f| f.unwrap().file_name().to_str()?.strip_suffix(".bimcraft.gz").map(String::from))
        .filter(|n| ["ours-", "upstream-17-", "upstream-20-"].iter().any(|p| n.starts_with(p)))
        .collect();
    names.sort();
    assert!(names.iter().filter(|n| n.starts_with("ours-")).count() >= 48, "{names:?}");
    assert!(["17", "20"].iter().all(|v| names.iter().filter(|n| n.starts_with(&format!("upstream-{v}-"))).count() == 5), "{names:?}");
    let next = std::sync::atomic::AtomicUsize::new(0);
    let wrong: Vec<String> = std::thread::scope(|t| {
        let work = || {
            let mut out = Vec::new();
            while let Some(n) = names.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                out.extend(against_its_sidecar(n));
            }
            out
        };
        let running: Vec<_> = (0..4).map(|_| t.spawn(work)).collect();
        running.into_iter().flat_map(|j| j.join().unwrap_or_else(|_| vec!["panicked".into()])).collect()
    });
    assert!(wrong.is_empty(), "{} differences\n{}", wrong.len(), wrong[..wrong.len().min(100)].join("\n"));
}

// ---- The fields no saved project fills ----

/// Whether `now` holds all that `was` does: a number is one however it is written, and `now` may say more.
fn holds(was: &Value, now: &Value) -> bool {
    match (was, now) {
        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
        (Value::Array(a), Value::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| holds(a, b)),
        (Value::Object(a), Value::Object(b)) => a.iter().all(|(k, a)| b.get(k).is_some_and(|b| holds(a, b))),
        _ => was == now,
    }
}

/// The lines round `ring` as a sketch holds them, with no ids yet.
fn round(ring: &Value) -> Vec<Value> {
    let ring = ring.as_array().unwrap();
    (0..ring.len()).map(|i| json!({"start": ring[i], "end": ring[(i + 1) % ring.len()]})).collect()
}

/// The first element of `v` of `category` that holds `key` (any, with none).
fn first<'a>(v: &'a mut Value, category: &str, key: &str) -> &'a mut Map<String, Value> {
    let es = v["elements"].as_object_mut().unwrap().values_mut();
    es.filter_map(Value::as_object_mut)
        .find(|e| e["category"] == category && (key.is_empty() || e.contains_key(key)))
        .unwrap_or_else(|| panic!("no {category} with `{key}`"))
}

/// A project of ours, elements of it (their category, and a key they hold) and the fields written into each; `null` takes one
/// out. `"sketch": "outline"` is the lines round its boundary and its openings.
type Written = (&'static str, Vec<(&'static str, &'static str, Value)>);

/// Of what an element may hold, a CAD import's `stretch` is not here: it is an image's lines', and an import is refused with one.
/// Nor are a window's `panel` and `cell`, which are a door's in a curtain wall.
fn written() -> Vec<Written> {
    let own = json!({"Acoustic": 3.5});
    vec![
        (
            "ours-33-building",
            vec![
                (
                    "level",
                    "",
                    json!({"crop": [[-1000, -1000], [20000, 12000]], "section_box": true, "computation_height": 1000,
                                       "graphics": {"options": {"Entrance": "Straight"}}}),
                ),
                ("ceiling", "", json!({"sketch": "outline", "params": own})),
                ("column", "", json!({"room_bounding": false, "params": own})),
                ("curtainpanel", "", json!({"params": own})),
                ("mullion", "", json!({"params": own})),
                ("railing", "", json!({"params": own})),
                ("ramp", "", json!({"params": own})),
                ("window", "", json!({"params": own})),
                ("shaft", "", json!({"sketch": "outline"})),
                ("wall", "top_level", json!({"top_offset": 100, "join_end": false})),
            ],
        ),
        (
            "ours-33-documents",
            vec![
                (
                    "dimension",
                    "",
                    json!({"view": "6535b18c-b876-49c4-bd3e-14d66e4890ec", "prefix": "ca.", "suffix": "mm", "above": "over",
                                       "below": "under", "replace": "varies"}),
                ),
                (
                    "elevation",
                    "",
                    json!({"crop": [0, 6000], "graphics": {"scale": 50, "filters": [{"filter": "Thick walls", "halftone": true}]}}),
                ),
                ("floor", "", json!({"sketch": "outline", "contours": 500, "contours_hidden": true})),
                ("roof", "", json!({"sketch": "outline"})),
                ("image", "", json!({"mirrored": true, "hidden": ["Fills"]})),
                ("line", "control", json!({"knots": [0, 0, 0, 0, 1, 1, 1, 1]})),
                ("line", "fit", json!({"start_tangent": [1, 0], "end_tangent": [0, 1]})),
                ("line", "start", json!({"insulation": null, "arc": 90})),
                ("repeatingdetail", "", json!({"mirrored": true})),
                ("tag", "", json!({"view": "6535b18c-b876-49c4-bd3e-14d66e4890ec"})),
            ],
        ),
        (
            "ours-33-services",
            vec![
                ("beam", "", json!({"join": false, "params": own})),
                ("duct", "", json!({"join": false, "end_offset": 2700, "params": own})),
                ("pipe", "", json!({"params": own})),
                ("component", "", json!({"moves_with_nearby": true})),
                ("structuralcolumn", "", json!({"room_bounding": false, "params": own})),
                ("footing", "", json!({"top_level": "5f904707-a1a2-4215-8372-dee79befd360", "room_bounding": false, "params": own})),
            ],
        ),
        (
            "ours-33-site",
            vec![
                (
                    "toposolid",
                    "",
                    json!({"shape": null, "slope": 2, "arrow": [[0, 0], [10000, 0]], "offset": 50, "structural": true,
                                       "openings": [[[-9000, -9000], [-7000, -9000], [-7000, -7000], [-9000, -7000]]], "sketch": "outline",
                                       "pattern_origin": [100, 200], "pattern_angle": 15, "contours_hidden": true}),
                ),
                ("subdivision", "", json!({"sketch": "outline"})),
                (
                    "site",
                    "",
                    json!({"phase": "planned", "source": "survey", "ref": "cp-1", "notes": ["made up"],
                                  "parts": [{"role": "marking", "polys": [{"outer": [[2000, 62000], [3000, 62000], [3000, 63000]]}],
                                             "lines": [[[2000, 62000], [9000, 62000]]]}]}),
                ),
            ],
        ),
    ]
}

/// Each field a file of ours may fill and no saved project does (`unfilled.txt` lists them), in a project of 33: read, it is
/// there as it was, the project stands, and it is saved and read again the same. A family's are in the families' records.
#[test]
fn every_field_no_fixture_fills_survives() {
    let mut wrong = Vec::new();
    for (name, edits) in written() {
        let mut v = before(name);
        let mut asked: Vec<(Guid, &str, Map<String, Value>)> = Vec::new();
        for (category, key, fields) in edits {
            let e = first(&mut v, category, key);
            let mut fields = fields.as_object().unwrap().clone();
            for (k, x) in &fields {
                match x {
                    Value::Null => e.remove(k),
                    x if k != "sketch" => e.insert(k.clone(), x.clone()),
                    _ => None,
                };
            }
            if fields.contains_key("sketch") {
                let mut lines = round(&e["boundary"]);
                lines.extend(e.get("openings").and_then(Value::as_array).into_iter().flatten().flat_map(round));
                e.insert("sketch".into(), json!(lines));
                fields.insert("sketch".into(), json!(lines));
            }
            fields.retain(|_, x| !x.is_null());
            asked.push((Guid::parse(e["guid"].as_str().unwrap()).unwrap(), category, fields));
        }
        let categories: BTreeSet<&str> = asked.iter().filter(|(_, _, f)| f.contains_key("params")).map(|(_, c, _)| *c).collect();
        if !categories.is_empty() {
            let mut all = v["parameters"]["Acoustic"]["categories"].as_array().cloned().unwrap_or_default();
            all.extend(categories.iter().filter(|c| !all.contains(&json!(c))).map(|c| json!(c)).collect::<Vec<_>>());
            if !v["parameters"].is_object() {
                v["parameters"] = json!({});
            }
            v["parameters"]["Acoustic"] = json!({"kind": "number", "categories": all});
        }
        let m = opened(&v);
        if let Err(e) = m.check() {
            wrong.push(format!("{name}: {e}"));
        }
        for (g, category, fields) in &asked {
            let now = serde_json::to_value(m.elements.get(*g).unwrap()).unwrap();
            for (k, x) in fields.iter().filter(|(k, x)| !now.get(*k).is_some_and(|n| holds(x, n))) {
                wrong.push(format!("{name}: {category} {k}: {x} is now {}", now[k]));
            }
        }
        let text = m.to_json().unwrap();
        let (again, left) = Model::read(&text).unwrap();
        if !left.is_empty() || again.to_json().unwrap() != text {
            wrong.push(format!("{name}: saved and opened again it is not the same ({left:?})"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The rest of them, which no element holds: a wall type's, its layers', a material's, an image's, a note's size and the points'.
#[test]
fn every_field_no_fixture_fills_of_a_type_and_of_the_project_survives() {
    let mut v = before("ours-33-building");
    let ty = &mut v["types"]["wall"]["Fixture ext"];
    ty["core"] = json!({"exterior": 3, "interior": 1});
    ty["function"] = json!("interior");
    ty["layers"][0]["wraps"] = json!(true);
    ty["layers"][1]["priority"] = json!(2);
    ty["layers"][3]["structural"] = json!(true);
    v["materials"]["Brick"]["cut_pattern"] = json!("Diagonal Up");
    let m = opened(&v);
    m.check().unwrap();
    let now = serde_json::to_value(&m.types.wall["Fixture ext"]).unwrap();
    for (at, x) in [
        ("/core", json!({"exterior": 3, "interior": 1})),
        ("/function", json!("interior")),
        ("/layers/0/wraps", json!(true)),
        ("/layers/1/priority", json!(2)),
        ("/layers/3/structural", json!(true)),
    ] {
        assert_eq!(now.pointer(at), Some(&x), "{at}");
    }
    assert_eq!(m.materials["Brick"].cut_pattern.as_deref(), Some("Diagonal Up"));

    let mut v = before("ours-33-documents");
    v["image_types"]["Fixture photo"]["scale"] = json!(100);
    // A note of a size, from before text types.
    let note = first(&mut v, "text", "");
    note.remove("type");
    note.insert("size".into(), json!(4.2));
    let note = Guid::parse(note["guid"].as_str().unwrap()).unwrap();
    let m = opened(&v);
    m.check().unwrap();
    assert_eq!(m.image_types["Fixture photo"].stated_scale(), Some(100.0));
    let Some(Element::Text(n)) = m.elements.get(note) else { panic!("the note is gone") };
    assert_eq!((n.size, m.text_types[&n.type_name].size), (None, 4.2));

    let mut v = before("ours-33-site");
    let base = first(&mut v, "projectbasepoint", "");
    base.insert("elevation".into(), json!(1500));
    base.insert("params".into(), json!({"Owner": "Nobody"}));
    let survey = first(&mut v, "surveypoint", "");
    survey.insert("elevation".into(), json!(-250));
    survey.insert("params".into(), json!({"Owner": "Somebody"}));
    let m = opened(&v);
    m.check().unwrap();
    let co = &m.coordinates;
    assert_eq!((co.base, co.survey, co.clipped), ([1000.0, 1000.0, 1500.0], [-5000.0, -5000.0, -250.0], false));
    assert_eq!((&co.base_params["Owner"], &co.survey_params["Owner"]), (&json!("Nobody"), &json!("Somebody")));
}

#[test]
fn a_rooms_colour_becomes_its_types() {
    let mut v = before("ours-33-building");
    let colours = [json!([200, 30, 40]), json!([200, 30, 40]), json!([10, 120, 60])];
    let rooms = v["elements"].as_object_mut().unwrap().values_mut().filter(|e| e["category"] == "room");
    let mut asked = Vec::new();
    for (e, colour) in rooms.zip(colours.into_iter().map(Some).chain([None])) {
        if let Some(c) = &colour {
            e["colour"] = c.clone();
        }
        asked.push((Guid::parse(e["guid"].as_str().unwrap()).unwrap(), colour));
    }
    assert_eq!(asked.len(), 4);
    let m = opened(&v);
    let mut types = Vec::new();
    for (g, colour) in &asked {
        let Some(Element::Room(r)) = m.elements.get(*g) else { panic!("room {g} is gone") };
        assert_eq!(json!(m.room_colour(r)), json!(colour), "{}", r.name);
        assert_eq!(r.colour, None, "{}", r.name);
        types.push(r.type_name.clone());
    }
    assert!(types[0] == types[1] && types[0] != types[2] && types[2] != types[3], "{types:?}");
    assert_eq!(m.types.room.len(), 3, "{:?}", m.types.room.keys());
}

#[test]
fn a_door_with_no_to_room_side_gets_its_swings() {
    let mut v = before("ours-33-building");
    // Two doors and a window, each with the side its file says or none, and the side it has.
    let asked = [
        ("cf18860b-bb08-45b3-acc2-78880ecd7eab", true, None, Side::Right),
        ("622880da-612e-4166-ac05-ee6d613bc207", true, Some("left"), Side::Left),
        ("fe6938c2-3d60-4467-b3e0-3a3f97103c6f", false, None, Side::Left),
    ];
    for (g, flipped, says, _) in &asked {
        let mut found = 0;
        for e in v["elements"].as_object_mut().unwrap().values_mut().filter(|e| e["guid"] == *g) {
            found += 1;
            assert_eq!(e["flip_facing"], *flipped, "{g}");
            match says {
                Some(side) => e["to_room_side"] = json!(side),
                None => drop(e.as_object_mut().unwrap().remove("to_room_side")),
            }
        }
        assert_eq!(found, 1, "{g}");
    }
    let m = opened(&v);
    for (g, _, _, side) in asked {
        let Some(Element::Door(o) | Element::Window(o)) = m.elements.get(Guid::parse(g).unwrap()) else { panic!("{g} is gone") };
        assert!(o.to_room_side == side, "{g}");
    }
}

/// What is outside a project's elements is brought up to date as they are: the members of a detail group's type, and the ground
/// a graded region was copied from, which is what its cut and fill is worked out against.
#[test]
fn a_detail_groups_members_and_a_graded_grounds_copy_are_converted_too() {
    let mut v = before("ours-33-documents");
    let members = v["detail_groups"]["Fixture batt"]["members"].as_array_mut().unwrap();
    members.push(json!({"element": {"category": "text", "view": 0, "at": [0, 0], "text": "Made up", "size": 4.2, "angle": 0}}));
    let lines = members.len() - 1;
    let m = opened(&v);
    m.check().unwrap();
    let members = &m.detail_groups["Fixture batt"].members;
    assert_eq!(members.len(), lines + 1);
    let Element::Text(n) = &members[lines].element else { panic!("not a note: {:?}", members[lines].element) };
    assert_eq!((n.size, m.text_types[&n.type_name].size), (None, 4.2));

    let v = before("ours-33-site");
    let was = v["elements"].as_object().unwrap().values().find(|e| e.get("graded_from").is_some()).unwrap().clone();
    let m = opened(&v);
    let Some(Element::Toposolid(f)) = m.elements.get(Guid::parse(was["guid"].as_str().unwrap()).unwrap()) else {
        panic!("the graded region is gone")
    };
    let ground = f.graded_from.as_ref().and_then(|g| g.ground.as_ref()).expect("its existing ground");
    assert!(m.types.floor.contains_key(&ground.type_name), "{}", ground.type_name);
    let (was, now) = (&was["graded_from"]["ground"], serde_json::to_value(ground).unwrap());
    for k in ["level", "boundary", "shape"] {
        assert!(holds(&was[k], &now[k]), "{k}: {} is now {}", was[k], now[k]);
    }
    let (cut, fill) = m.cut_fill(f).expect("its cut and fill");
    assert!(cut.is_finite() && fill.is_finite() && cut + fill > 0.0, "{cut} {fill}");
}

// ---- Families ----

/// A record but for the area of what each solid covers seen from above, which is no measure of the solid: a sweep on a level
/// plane shows its own band there, where it was given the hull round it. The box of it stays.
fn but_the_area_covered(mut all: Record) -> Record {
    for ty in all.values_mut().filter_map(Value::as_object_mut).flat_map(Map::values_mut) {
        for x in ty.get_mut("solids").and_then(Value::as_array_mut).into_iter().flatten().filter_map(Value::as_object_mut) {
            x.remove("outline_area");
        }
    }
    all
}

/// The record `{project}.json` of the baseline.
fn record_of(project: &str) -> Record {
    let Value::Object(was) = json_of(&format!("{project}.json")) else { panic!("{project}.json is no record") };
    but_the_area_covered(was)
}

/// What each type of families `names` of `m` builds and draws.
fn drawn(m: &Model, names: &[&str]) -> Record {
    let names: Vec<String> = names.iter().map(|n| n.to_string()).collect();
    let all = record(m.clone(), Some(&names)).unwrap();
    assert_eq!(all.len(), names.len(), "{names:?}: only {:?} are there", all.keys());
    but_the_area_covered(all)
}

/// The parts of `was` that `names` name.
fn only(was: &Record, names: &[&str]) -> Record {
    was.iter().filter(|(n, _)| names.contains(&n.as_str())).map(|(n, x)| (n.clone(), x.clone())).collect()
}

/// A saved project of the baseline's families, its record, and the project opened.
fn recorded(project: &str) -> (Record, Model) {
    (record_of(project), opened(&before(&format!("today-{project}"))))
}

/// Families `made`, by name and as ours were written, in a project of ours from before, opened.
fn with(made: Vec<(&str, Value)>) -> Model {
    let mut v = before("ours-33-services");
    for (name, f) in made {
        v["families"][name] = f;
    }
    opened(&v)
}

/// The solids of type `ty` of family `name` in record `r`.
fn solids<'a>(r: &'a Record, name: &str, ty: &str) -> &'a [Value] {
    r[name][ty]["solids"].as_array().map_or(&[], Vec::as_slice)
}

fn volume(solid: &Value) -> f64 {
    solid["volume"].as_f64().unwrap()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-3 + 1e-6 * b.abs()
}

/// Fails unless `a` and `b` are one box, to a hundredth of a millimetre.
#[track_caller]
fn same_box(solid: &Value, lo: [f64; 3], hi: [f64; 3]) {
    for (k, want) in [("lo", lo), ("hi", hi)] {
        let got: Vec<f64> = solid[k].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
        assert!(got.iter().zip(want).all(|(a, b)| (a - b).abs() <= 0.01), "{k}: {got:?}, not {want:?}");
    }
}

#[test]
fn every_saved_family_builds_the_same_after_conversion() {
    let mut wrong = Vec::new();
    for project in ["families", "families-odd"] {
        let (was, m) = recorded(project);
        assert!(was.len() > 10, "{project}: {} families", was.len());
        let names: Vec<&str> = was.keys().map(String::as_str).collect();
        wrong.extend(compare(project, &was, &drawn(&m, &names), true));
    }
    assert!(wrong.is_empty(), "{} differences\n{}", wrong.len(), wrong[..wrong.len().min(100)].join("\n"));
}

/// The families of ours that a check of today refuses, and what it says of each.
const FAULTS: [(&str, &str); 7] = [
    ("Odd nested parameters", ""),
    ("Odd nested type", "has no type `Old`"),
    ("Odd nested family", "it places `Never loaded`"),
    ("Odd dimensions that contradict", "type `A`: "),
    ("Odd dimension across two axes", "dimension 2"),
    ("Odd lock with no value", "dimension 1 is locked but says no length"),
    ("Odd embedded name", "nested family 1: "),
];

#[test]
fn a_family_our_check_took_opens_after_conversion() {
    let (was, m) = recorded("families-odd");
    let warned: BTreeMap<&str, Vec<String>> = {
        let all = m.review();
        let of = |name: &str| {
            let starts = format!("family `{name}`: ");
            all.iter().filter(|w| w.rule == "family_fault" && w.message.starts_with(&starts)).map(|w| w.message.clone()).collect()
        };
        FAULTS.iter().map(|(name, _)| (*name, of(name))).collect()
    };
    for (name, says) in FAULTS {
        assert!(warned[name].iter().any(|w| w.contains(says)), "{name}: nothing says `{says}`: {:?}", warned[name]);
    }
    // Its entries open with them too, and warn of the same.
    let kept = std::fs::read(format!("{BASELINE}/saved/today-families-odd-kept.entries.gz")).unwrap();
    let mut text = String::new();
    flate2::read::GzDecoder::new(kept.as_slice()).read_to_string(&mut text).unwrap();
    let (of_entries, said) = crate::sync::open_text(&text).unwrap();
    assert_eq!((said.refused, said.left_out), (Vec::new(), Vec::new()));
    let faults =
        |m: &Model| -> BTreeSet<String> { m.review().into_iter().filter(|w| w.rule == "family_fault").map(|w| w.message).collect() };
    assert_eq!(faults(&of_entries), faults(&m));
    let names = FAULTS.map(|(name, _)| name);
    let wrong = compare("a component", &only(&was, &names), &drawn(&m, &names), true);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));

    let mut s = session_of(m);
    run(&mut s, "wall", json!({"points": [[0, 90000], [5000, 90000]]}));
    // Something else of such a family is changed as any family's is.
    run(&mut s, "family", json!({"name": "Odd nested type", "types": {"More": {}}}));
    assert!(s.model.families["Odd nested type"].types.contains_key("More"));
    // Its fault is not made another one.
    for (name, change) in [("Odd nested type", json!({"type": "Gone"})), ("Odd nested family", json!({"family": "Gone too"}))] {
        let f = &s.model.families[name];
        let mut change = change;
        change["id"] = json!(f.nested_instances.first().unwrap().id);
        let e = s.execute("family", &json!({"name": name, "nested_instance": change})).unwrap_err();
        assert!(e.contains("Gone"), "{name}: {e}");
    }
}

/// A profile, by its distance to the inside of the path's bend and its height, that is no other by any mirror; its area and how
/// far inside its middle is.
const LOPSIDED: [[f64; 2]; 5] = [[-10.0, 0.0], [30.0, 0.0], [30.0, 8.0], [6.0, 20.0], [-10.0, 20.0]];

fn area_and_middle() -> (f64, f64) {
    let (mut twice, mut first) = (0.0, 0.0);
    for i in 0..LOPSIDED.len() {
        let (a, b) = (LOPSIDED[i], LOPSIDED[(i + 1) % LOPSIDED.len()]);
        let part = a[0] * b[1] - b[0] * a[1];
        twice += part;
        first += part * (a[0] + b[0]);
    }
    (twice / 2.0, first / (3.0 * twice))
}

/// What a sweep of the lopsided profile along an L, `along` and then `up` long, holds: mitred, each leg to its own middle.
fn swept(along: f64, up: f64) -> f64 {
    let (area, middle) = area_and_middle();
    area * ((along - middle) + (up - middle))
}

/// A point of a plane, `u` and `v` in it and `w` off it, in the family's axes.
type Placed = fn(Value, Value, f64) -> Value;

const PLANES: [(&str, Placed); 3] =
    [("xy", |u, v, w| json!([u, v, w])), ("xz", |u, v, w| json!([u, w, v])), ("yz", |u, v, w| json!([w, u, v]))];

/// An L swept as ours were written: the profile drawn on its first leg, or half way up its second. `along` may be a formula.
fn ell(on: Placed, along: &Value, up: f64, off: f64, later: bool) -> Value {
    let inside = |by: f64| match along {
        Value::String(f) => json!(format!("{f} - ({by})")),
        n => json!(n.as_f64().unwrap() - by),
    };
    let section: Vec<Value> = LOPSIDED
        .iter()
        .map(|[a, h]| if later { on(inside(*a), json!(up / 2.0), off + h) } else { on(json!(0), json!(a), off + h) })
        .collect();
    json!({"from": 0, "to": 0, "path": [on(json!(0), json!(0), off), on(along.clone(), json!(0), off), on(along.clone(), json!(up), off)],
           "section": section})
}

#[test]
fn a_lopsided_sweep_keeps_its_side() {
    let mut made = Vec::new();
    let mut names = Vec::new();
    for (plane, on) in PLANES {
        for later in [false, true] {
            names.push((format!("{plane} {later}"), plane));
            let form = ell(on, &json!(150), 250.0, 50.0, later);
            made.push(json!({"category": "generic", "parameters": [], "types": {"A": {}}, "forms": [form]}));
        }
    }
    let m = with(names.iter().map(|(n, _)| n.as_str()).zip(made).collect());
    let r = drawn(&m, &names.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>());
    for (name, plane) in &names {
        let f = &m.families[name.as_str()];
        assert_eq!(f.forms[0].kind(), FormKind::Sweep, "{name}: its path is on a plane, so it is sketched");
        let [solid] = solids(&r, name, "A") else { panic!("{name}: {} solids", solids(&r, name, "A").len()) };
        assert!(near(volume(solid), swept(150.0, 250.0)), "{name}: {solid}");
        // The profile stands 10 mm out of the bend, and off the plane to the side it was drawn on.
        let at = |u: f64, v: f64, w: f64| match *plane {
            "xy" => [u, v, w],
            "xz" => [u, w, v],
            _ => [w, u, v],
        };
        same_box(solid, at(0.0, -10.0, 50.0), at(160.0, 250.0, 70.0));
    }
}

/// A sweep whose path is as long as its family is wide, by its type's width and by each component's own: at its type's, and at a
/// width no type has.
#[test]
fn a_sweep_follows_its_width_after_conversion() {
    let family = |own: bool| {
        json!({"category": "generic", "types": {"A": {}},
               "parameters": [{"name": "Width", "kind": "length", "value": 3000, "instance": own}],
               "forms": [ell(PLANES[0].1, &json!("Width"), 800.0, 50.0, false)]})
    };
    let names = ["By its type", "By its own"];
    let m = with(names.into_iter().zip([false, true].map(family)).collect());
    let r = drawn(&m, &names);
    for name in names {
        let types = r[name].as_object().unwrap();
        assert_eq!(types.len(), 2, "{name}: {:?}", types.keys());
        for ty in types.keys() {
            let width = ty.strip_prefix("A, Width ").map_or(3000.0, |w| w.parse::<f64>().unwrap());
            let [solid] = solids(&r, name, ty) else { panic!("{name}, {ty}: not one solid") };
            assert!(near(volume(solid), swept(width, 800.0)), "{name}, {ty}: {solid}");
            same_box(solid, [0.0, -10.0, 50.0], [width + 10.0, 800.0, 70.0]);
        }
    }
}

/// A type Revit's own result stood in for is drawn from the family's rules once a person changes it, and the others stay.
#[test]
fn a_type_changed_stops_drawing_revits_result() {
    const NAME: &str = "Revits result kept";
    let (was, m) = recorded("families");
    let mut s = session_of(m);
    assert!(s.model.families[NAME].draws_snapshot("Failed"));
    let [solid] = solids(&was, NAME, "Failed") else { panic!("not one solid") };
    assert!(near(volume(solid), 690.0 * 250.0 * 48.0), "{solid}");
    run(&mut s, "family", json!({"name": NAME, "types": {"Failed": {"Width": 720}}}));
    assert!(!s.model.families[NAME].draws_snapshot("Failed"));
    let now = drawn(&s.model, &[NAME]);
    let [solid] = solids(&now, NAME, "Failed") else { panic!("not one solid") };
    // 200 deep on one side and 300 on the other, 50 high.
    assert!(near(volume(solid), 720.0 * 250.0 * 50.0), "{solid}");
    same_box(solid, [0.0, 0.0, 0.0], [720.0, 300.0, 50.0]);
    for ty in ["Matched", "Never checked", "Edited"] {
        assert_eq!(solids(&now, NAME, ty).len(), solids(&was, NAME, ty).len(), "{ty}");
        for (a, b) in solids(&was, NAME, ty).iter().zip(solids(&now, NAME, ty)) {
            assert!(record::alike("", a, b), "{ty}: {a} is now {b}");
        }
    }
}

/// Each form there was, on each of the three planes and off them, as a solid and as a void: read from its family's file, as Load
/// Family reads one.
#[test]
fn each_form_on_each_plane_keeps_its_solid() {
    let was = record_of("families");
    let mut s = Session::new();
    let mut names = Vec::new();
    for of in ["Forms", "Voids"] {
        for form in ["extrusion", "extrusion with holes", "blend", "revolve", "arcs", "sweep", "swept blend"] {
            names.push(format!("{of} {form}"));
        }
    }
    names.push("Forms mesh".into());
    for name in &names {
        let file = format!("families/{name}.json");
        s.files.give(&file, std::fs::read(format!("{BASELINE}/{file}")).unwrap());
        run(&mut s, "family", json!({"path": file, "name": name}));
    }
    let now = drawn(&s.model, &names.iter().map(String::as_str).collect::<Vec<_>>());
    let mut wrong = Vec::new();
    for name in &names {
        let (a, b) = (solids(&was, name, "A"), solids(&now, name, "A"));
        assert!(a.len() >= if name == "Forms mesh" { 1 } else { 3 }, "{name}: a record of {} solids", a.len());
        if a.len() != b.len() {
            wrong.push(format!("{name}: {} solids are now {}", a.len(), b.len()));
        }
        for (i, (a, b)) in a.iter().zip(b).enumerate() {
            for k in ["volume", "centre", "lo", "hi", "moments"].iter().filter(|k| !record::alike(k, &a[**k], &b[**k])) {
                wrong.push(format!("{name}: solid {}: {k} {} is now {}", i + 1, a[k], b[k]));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A door whose void cuts its own leaf, though it reaches into the wall: the wall keeps the opening its family says.
#[test]
fn a_converted_doors_voids_leave_the_wall_its_opening() {
    const NAME: &str = "Lopsided door";
    let (_, m) = recorded("families");
    let f = &m.families[NAME];
    assert!(f.forms.iter().any(|x| x.void), "it has a void");
    let values = f.values_in("900", &BTreeMap::new(), 200.0).unwrap();
    assert!(f.host_voids(&values).unwrap().is_empty(), "and none that cuts the wall");
    let mut s = session_of(m);
    let wall =
        run(&mut s, "wall", json!({"points": [[0, 90000], [6000, 90000]], "type": "Generic - 200mm", "height": 3000}))["ids"][0].clone();
    let holds = |s: &mut Session| {
        let walls = run(s, "elements", json!({"category": "wall", "limit": 100_000}));
        walls["elements"].as_array().unwrap().iter().find(|e| e["id"] == wall).unwrap()["volume_m3"].as_f64().unwrap()
    };
    let whole = holds(&mut s);
    run(&mut s, "door", json!({"wall": wall, "offset": 3000, "family": NAME, "type": "900"}));
    // 900 by 2100 and a frame of 45 round it, through 200 mm.
    let cut = whole - holds(&mut s);
    assert!((cut - 0.990 * 2.145 * 0.2).abs() < 2e-3, "it takes {cut} m³ out of the wall");
}

/// What the conversion makes of each family's file, whole, by a seed that is always this one: a change to it is a change to every
/// project that will be opened. Written once, by `BIMCRAFT_BLESS=1` where there is none, and read by a person; a record that is
/// there is never written again.
#[test]
fn the_converters_output_is_the_recorded_one() {
    // Two that hold as many parts as a family may, or a line as long: limits, which nobody would read.
    const LONG: [&str; 2] = ["Odd many of everything", "Odd long symbol"];
    let mut now = BTreeMap::new();
    for f in std::fs::read_dir(format!("{BASELINE}/families")).unwrap() {
        let file = f.unwrap().file_name().into_string().unwrap();
        let name = file.strip_suffix(".json").unwrap().to_string();
        if LONG.contains(&name.as_str()) {
            continue;
        }
        let mut v = json_of(&format!("families/{file}"));
        v.as_object_mut().unwrap().remove("name");
        let said = crate::convert::family::from_ours(&mut v, 0x5EED);
        now.insert(name, json!({"family": v, "said": said}));
    }
    assert!(now.len() > 40, "{:?}", now.keys());
    let path = format!("{BASELINE}/converted-families.json");
    if !std::path::Path::new(&path).exists() {
        assert!(std::env::var_os("BIMCRAFT_BLESS").is_some(), "{path} is not there: run this test once with BIMCRAFT_BLESS=1");
        std::fs::write(&path, serde_json::to_string_pretty(&now).unwrap() + "\n").unwrap();
    }
    let was = json_of("converted-families.json");
    let was = was.as_object().unwrap();
    assert_eq!(was.keys().collect::<BTreeSet<_>>(), now.keys().collect::<BTreeSet<_>>());
    let changed: Vec<&String> = now.iter().filter(|(n, x)| was[*n] != **x).map(|(n, _)| n).collect();
    assert!(changed.is_empty(), "converted otherwise than recorded: {changed:?}");
}

/// Family packages of format 1, a family alone, and of 2, with Revit's definition and its nested families beside it.
#[test]
fn old_packages_load() {
    let was = record_of("families");
    let mut s = Session::new();
    let load = |s: &mut Session, name: &str, package: Value| {
        let file = format!("{name}.arqiflow-family.json");
        s.files.give(&file, package.to_string().into_bytes());
        run(s, "family", json!({"path": file}))
    };
    // The part first: the others place it.
    let names = ["Bracket", "Parametric", "Carrier of brackets", "Holder of its own"];
    for name in names {
        let mut f = json_of(&format!("families/{name}.json"));
        f.as_object_mut().unwrap().remove("name");
        let place = f["types"].as_object().unwrap().keys().next().unwrap().clone();
        let r = load(&mut s, name, json!({"format": 1, "family": f, "place": place}));
        assert_eq!((&r["name"], &r["place"]), (&json!(name), &json!(place)));
    }
    let wrong = compare("a package", &only(&was, &names), &drawn(&s.model, &names), true);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));

    // A shelf Revit made 800 by 300 by 20, 700 up, with a foot nested in it.
    let quads = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
    let corner =
        |i: usize| [if i & 1 == 0 { 0 } else { 800 }, if i & 2 == 0 { 0 } else { 300 }, if i & 4 == 0 { 700 } else { 720 }].map(f64::from);
    let mesh: Vec<Value> = (quads.iter())
        .flat_map(|[a, b, c, d]| [json!([corner(*a), corner(*b), corner(*c)]), json!([corner(*a), corner(*c), corner(*d)])])
        .collect();
    let side = |a: [i32; 3], b: [i32; 3]| json!({"line": [a, b]});
    let (a, b, c, d) = ([0, 0, 0], [800, 0, 0], [800, 300, 0], [0, 300, 0]);
    let definition = |nested: Value| {
        json!({"forms": [{"kind": "extrusion", "normal": [0, 0, 1], "start": 700, "end": 720,
                          "loops": [[side(a, b), side(b, c), side(c, d), side(d, a)]]}], "nested": nested})
    };
    let shelf = json!({"category": "furniture", "types": {"A": {}}, "parameters": [], "forms": [{"mesh": mesh, "snapshot": true}]});
    let r = load(&mut s, "Shelf", json!({"format": 2, "family": shelf, "definition": definition(json!([]))}));
    assert_eq!(r["check"]["A"]["matched"], true, "{}", r["check"]);
    let shown = drawn(&s.model, &["Shelf"]);
    let [solid] = solids(&shown, "Shelf", "A") else { panic!("not one solid") };
    assert!(near(volume(solid), 800.0 * 300.0 * 20.0), "{solid}");
    let foot = json!({"category": "generic", "parameters": [], "types": {"Standard": {}},
                      "forms": [{"profile": [[0, 0], [40, 0], [40, 30], [0, 30]], "from": 0, "to": 700}]});
    let nested = json!([{"id": "n1", "family": "Foot", "type": "Standard", "shared": false, "at": [0, 0, 0]}]);
    load(
        &mut s,
        "Shelf on a foot",
        json!({"format": 2, "family": shelf, "definition": definition(nested), "nested_families": {"Foot": {"family": foot}}}),
    );
    let f = &s.model.families["Shelf on a foot"];
    assert_eq!((f.nested.len(), f.nested_instances.len()), (1, 1), "it holds the foot, and places it once");
    assert!(!s.model.families.contains_key("Foot"), "which is not shared");
}
