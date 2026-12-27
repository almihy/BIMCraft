//! A whole stored model opened: what a file of the same project gives, from entries the last engine before the conversion kept;
//! and what can't be taken in named, with the rest open.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read as _;

use flate2::read::GzDecoder;
use serde_json::{Map, Value, json};

use super::{Changes, FORMAT, Opened, changes, entries, open, open_text};
use crate::convert::{LINEAGE, MERGED_FORMAT, MERGED_FROM};
use crate::ids::{BLOCKS, Guid, Id};
use crate::library::{Kind, stable_guid};
use crate::model::{Element, Model};
use crate::sync_settings::stored;

/// The text of `saved/{file}.gz` of the baseline.
fn saved(file: &str) -> String {
    let path = format!("{}/../core/tests/baseline/saved/{file}.gz", env!("CARGO_MANIFEST_DIR"));
    let mut out = String::new();
    GzDecoder::new(std::fs::File::open(&path).unwrap_or_else(|e| panic!("{path}: {e}"))).read_to_string(&mut out).unwrap();
    out
}

fn file(name: &str) -> Value {
    serde_json::from_str(&saved(&format!("{name}.bimcraft"))).unwrap()
}

const KEPT: [&str; 6] = ["today-building", "today-documents", "today-families", "today-families-odd", "today-services", "today-site"];

/// Stored model `v` opened.
#[track_caller]
fn opened(v: &Value) -> (Model, Opened) {
    let (m, said) = open_text(&v.to_string()).unwrap();
    assert_eq!(m.check(), Ok(()));
    (m, said)
}

/// [`opened`], with nothing left out of it or refused.
#[track_caller]
fn whole(v: &Value) -> Model {
    let (m, said) = opened(v);
    assert_eq!((&said.refused, &said.left_out), (&Vec::new(), &Vec::new()));
    m
}

/// Everything `m` says that every copy of it says alike: its entries, with each part's number (a sketch's line, a layer), which is
/// each copy's own, told by the part's GUID.
fn says(m: &Model) -> BTreeMap<String, Value> {
    fn parts(v: &Value, out: &mut BTreeMap<u64, Value>) {
        match v {
            Value::Object(o) => {
                if let (Some(id), Some(g)) = (o.get("id").and_then(Value::as_u64), o.get("guid")) {
                    out.insert(id, g.clone());
                }
                o.values().for_each(|x| parts(x, out));
            }
            Value::Array(a) => a.iter().for_each(|x| parts(x, out)),
            _ => {}
        }
    }
    fn put(v: &mut Value, of: &BTreeMap<u64, Value>) {
        match v {
            Value::Object(o) => o.values_mut().for_each(|x| put(x, of)),
            Value::Array(a) => a.iter_mut().for_each(|x| put(x, of)),
            _ => {
                if let Some(g) = v.as_u64().and_then(|n| of.get(&n)) {
                    *v = g.clone();
                }
            }
        }
    }
    let c = entries(m).unwrap();
    let elements = c.elements.into_iter().map(|(g, t)| (g.to_string(), t));
    let mut out: BTreeMap<String, Value> = elements
        .chain(c.project)
        .map(|(k, t)| {
            let mut v: Value = serde_json::from_str(&t.unwrap()).unwrap();
            let mut of = BTreeMap::new();
            parts(&v, &mut of);
            put(&mut v, &of);
            (k, v)
        })
        .collect();
    out.extend(c.ids.into_iter().map(|(g, id)| (format!("id of {g}"), json!(id))));
    out
}

#[track_caller]
fn same(what: &str, a: &Model, b: &Model) {
    let (a, b) = (says(a), says(b));
    let differ: Vec<String> = (a.keys().chain(b.keys()).collect::<BTreeSet<_>>().into_iter())
        .filter(|k| a.get(*k) != b.get(*k))
        .map(|k| {
            let show = |v: Option<&Value>| v.map_or("nothing".into(), |v| v.to_string().chars().take(300).collect::<String>());
            format!("{k}\n    {}\n    {}", show(a.get(k)), show(b.get(k)))
        })
        .collect();
    assert!(differ.is_empty(), "{what}: {} differ:\n{}", differ.len(), differ[..differ.len().min(12)].join("\n"));
}

/// `work` done on each of `names`, each on a thread of its own (a conversion is known by its thread).
fn each(names: &[&str], work: impl Fn(&str) + Sync) {
    std::thread::scope(|s| {
        for n in names {
            s.spawn(|| work(n));
        }
    });
}

#[test]
fn what_the_tests_store_of_a_file_is_what_the_last_engine_before_kept() {
    each(&KEPT, |name| {
        let kept: Value = serde_json::from_str(&saved(&format!("{name}-kept.entries"))).unwrap();
        let made = stored(&file(name));
        assert_eq!(made["ids"], kept["ids"], "{name}");
        let read = |v: &Value| -> BTreeMap<String, Value> {
            v.as_object().unwrap().iter().map(|(k, t)| (k.clone(), serde_json::from_str(t.as_str().unwrap()).unwrap())).collect()
        };
        assert_eq!(read(&made["elements"]), read(&kept["elements"]), "{name}");
        let (made, kept) = (read(&made["project"]), read(&kept["project"]));
        // The number a file said was the lowest its project needed. What a file leaves out, being the default, entries say.
        for (k, v) in made.iter().filter(|(k, _)| *k != "format") {
            assert_eq!(kept.get(k), Some(v), "{name}: {k}");
        }
    });
}

#[test]
fn entries_open_as_their_file_does() {
    each(&KEPT, |name| {
        let kept: Value = serde_json::from_str(&saved(&format!("{name}-kept.entries"))).unwrap();
        let (m, said) = opened(&kept);
        assert_eq!((&said.refused, &said.left_out, said.converted), (&Vec::new(), &Vec::new(), true), "{name}");
        same(name, &Model::read(&saved(&format!("{name}.bimcraft"))).unwrap().0, &m);
    });
    // And of every project our engines saved, whatever number it says: as entries, none is known by its number.
    let since: Vec<String> = [18, 19, 20, 22, 24, 25, 27, 28, 29, 30, 31, 32, 33]
        .into_iter()
        .flat_map(|v| ["building", "documents", "services", "site"].map(|of| format!("ours-{v}-{of}")))
        .collect();
    for some in since.chunks(4) {
        each(&some.iter().map(String::as_str).collect::<Vec<_>>(), |name| {
            let mut v = file(name);
            v["format"] = json!(33);
            same(name, &Model::read(&v.to_string()).unwrap().0, &whole(&stored(&v)));
        });
    }
}

#[test]
fn a_model_opened_is_kept_and_opened_again_as_it_is() {
    each(&KEPT, |name| {
        let kept = saved(&format!("{name}-kept.entries"));
        let (m, _) = open_text(&kept).unwrap();
        let (twin, _) = open_text(&kept).unwrap();
        assert_eq!(m.to_json().unwrap(), twin.to_json().unwrap(), "{name}: two copies converted apart");
        let told = entries(&m).unwrap();
        assert_eq!(told, entries(&twin).unwrap(), "{name}: two copies converted apart tell the same, letter by letter");
        assert_eq!(told.project["lineage"].as_deref(), Some("\"arqiflow\""));
        let (again, said) = open(&told).unwrap();
        assert_eq!(said, Opened::default(), "{name}");
        same(name, &m, &again);
        assert_eq!(entries(&again).unwrap(), told, "{name}: what is kept of it is kept as it was, letter by letter");
        let c = changes(&m, &again).unwrap();
        assert!(c.elements.is_empty() && c.project.is_empty(), "{name}: {c:?}");
    });
}

#[test]
fn a_new_project_is_kept_and_opened_as_one_of_today() {
    let mut m = Model::new("New");
    m.sync_library();
    let (again, said) = open(&entries(&m).unwrap()).unwrap();
    assert_eq!(said, Opened::default());
    assert_eq!((again.format, again.lineage.as_str(), again.name.as_str(), again.uid), (MERGED_FORMAT, LINEAGE, "New", m.uid));
    same("new", &m, &again);
}

#[test]
fn the_two_points_keep_their_guids_through_a_reload() {
    let mut m = Model::new("Points");
    m.coordinates.sites.insert("Lot B".into(), Default::default());
    // By a command: each entry has a GUID of chance.
    m.sync_library();
    let of = |m: &Model| -> BTreeMap<String, Guid> {
        let coordinate = |k: &Kind| matches!(k, Kind::Location | Kind::CoordinatePoint);
        m.library.entries().filter(|(_, e)| coordinate(&e.kind)).map(|(_, e)| (e.name.clone(), e.guid)).collect()
    };
    let want = of(&m);
    assert!(want.contains_key("Survey Point") && want.contains_key("Project Base Point") && want.contains_key("Lot B"), "{want:?}");
    let (again, _) = open(&entries(&m).unwrap()).unwrap();
    assert_eq!(of(&again), want);
    // Told live, a copy that knew them otherwise has them so, and a site made in one is the same in the other.
    let mut other = Model::new("Points");
    other.uid = m.uid;
    other.sync_library();
    assert_ne!(of(&other)["Survey Point"], want["Survey Point"]);
    let (heard, said) =
        other.merged(&Changes { elements: BTreeMap::new(), ..entries(&m).unwrap() }, &BTreeSet::new(), &BTreeMap::new()).unwrap();
    assert!(said.refused.is_empty(), "{:?}", said.refused);
    assert_eq!((of(&heard), &heard.coordinates), (want, &m.coordinates));
    // One change of them alone.
    let mut moved = m.clone();
    moved.coordinates.sites.insert("Lot C".into(), Default::default());
    moved.sync_library();
    let c = changes(&m, &moved).unwrap();
    assert_eq!(c.project.keys().collect::<Vec<_>>(), ["coordinates"]);
    let (heard, _) = heard.merged(&c, &BTreeSet::new(), &BTreeMap::new()).unwrap();
    assert_eq!((of(&heard), &heard.coordinates), (of(&moved), &moved.coordinates));
    // One that names an entry of another kind is refused.
    let wrong = json!({"entry": {}, "subs": [{"kind": "material", "name": "Brick", "guid": Guid::seeded(1, 1)}]}).to_string();
    let c = Changes { project: BTreeMap::from([("coordinates".into(), Some(wrong))]), ..Changes::default() };
    let (_, said) = heard.merged(&c, &BTreeSet::new(), &BTreeMap::new()).unwrap();
    assert_eq!(said.refused.len(), 1, "{:?}", said.refused);
}

// ---- What entries may hold from before ----

/// Element `id` of stored model `v`, read, changed by `edit`, and put back.
fn edit(v: &mut Value, guid: &str, edit: impl FnOnce(&mut Value)) {
    let mut e: Value = serde_json::from_str(v["elements"][guid].as_str().unwrap_or_else(|| panic!("no {guid}"))).unwrap();
    edit(&mut e);
    v["elements"][guid] = json!(e.to_string());
}

/// The GUIDs of the elements of `category` in file `v`.
fn of_category(v: &Value, category: &str) -> Vec<String> {
    let es = v["elements"].as_object().unwrap().values();
    es.filter(|e| e["category"] == category).map(|e| e["guid"].as_str().unwrap().to_string()).collect()
}

#[test]
fn entries_that_say_an_old_number_keep_their_car_parks() {
    let v = file("ours-33-site");
    let bay = v["elements"]["100045"]["guid"].as_str().unwrap().to_string();
    let mut kept = stored(&v);
    kept["project"]["format"] = json!("25");
    edit(&mut kept, &bay, |e| e["at"] = json!([31_000.0, 74_000.0]));
    let m = whole(&kept);
    let Some(Element::Component(c)) = m.elements.get(Guid::parse(&bay).unwrap()) else { panic!("the bay is gone") };
    assert_eq!((c.at.0, c.at.1), (31_000.0, 74_000.0));
    assert_eq!(m.elements.values().filter(|e| matches!(e, Element::Component(_))).count(), of_category(&v, "component").len());
}

/// Pages take the ids of what they make from blocks ([`BLOCKS`] up) that a server counts: what a conversion makes, and an element
/// told no id, is numbered under them, or it would meet the block a page is given next.
#[test]
fn what_opening_makes_takes_no_id_of_a_block() {
    let v = file("ours-33-site");
    let mut kept = stored(&v);
    // A car park that still holds its layout, and has no bays, is laid out again, as elements.
    for bay in of_category(&v, "component") {
        kept["elements"].as_object_mut().unwrap().remove(&bay);
        kept["ids"].as_object_mut().unwrap().remove(&bay);
    }
    let of = v["elements"].as_object().unwrap().values().find(|e| e["kind"] == "car_park").unwrap();
    edit(&mut kept, of["guid"].as_str().unwrap(), |e| e["layout"] = json!({"bays": []}));
    let ids = kept["ids"].as_object_mut().unwrap();
    let mut all: Vec<String> = ids.keys().cloned().collect();
    all.sort();
    let (by_a_page, none) = (all[0].clone(), all[1].clone());
    ids.insert(by_a_page.clone(), json!(BLOCKS + 998));
    ids.remove(&none);
    let mut m = whole(&kept);
    assert_eq!(m.elements.id(Guid::parse(&by_a_page).unwrap()), Some(BLOCKS + 998));
    let made = m.elements.keys().filter(|id| !v["elements"].as_object().unwrap().contains_key(&id.to_string())).count();
    assert!(made > 2, "the car park's bays: {made}");
    let of_blocks: Vec<Id> = m.elements.keys().copied().filter(|id| *id >= BLOCKS).collect();
    assert_eq!(of_blocks, [BLOCKS + 998]);
    // Nor does one opened again count on from it.
    assert!(m.fresh_id() < BLOCKS);
    let (mut again, _) = open(&entries(&m).unwrap()).unwrap();
    assert!(again.fresh_id() < BLOCKS);
}

#[test]
fn a_building_pad_in_entries_becomes_a_floor_that_excavates() {
    let v = file("ours-33-site");
    let ground = v["elements"].as_object().unwrap().values().find(|e| e["category"] == "toposolid" && e.get("graded_from").is_none());
    let ground = ground.unwrap();
    let kind = v["library"].as_object().unwrap().values().find(|e| e["kind"] == "type:floor").unwrap()["guid"].clone();
    let at = |i: usize| ground["boundary"].as_array().unwrap().iter().map(|p| p[i].as_f64().unwrap()).fold(f64::MAX, f64::min) + 1000.0;
    let (x, y) = (at(0), at(1));
    let pad = Guid::seeded(5, 5);
    let mut kept = stored(&v);
    let of = json!({"category": "buildingpad", "type": kind, "level": ground["level"], "offset": -300.0,
        "boundary": [[x, y], [x + 3000.0, y], [x + 3000.0, y + 3000.0], [x, y + 3000.0]]});
    kept["elements"][pad.to_string()] = json!(of.to_string());
    let m = whole(&kept);
    let Some(Element::Floor(f)) = m.elements.get(pad) else { panic!("no floor: {:?}", m.elements.get(pad)) };
    assert_eq!(f.offset, -300.0);
    let Some(Element::Toposolid(t)) = m.elements.get(Guid::parse(ground["guid"].as_str().unwrap()).unwrap()) else { panic!("no ground") };
    assert!(t.excavated_by.contains(&pad), "{:?}", t.excavated_by);
}

#[test]
fn a_rooms_colour_in_entries_becomes_its_types() {
    let v = file("ours-33-building");
    let rooms = of_category(&v, "room");
    let mut kept = stored(&v);
    edit(&mut kept, &rooms[0], |e| e["colour"] = json!([200, 30, 40]));
    let m = whole(&kept);
    let Some(Element::Room(r)) = m.elements.get(Guid::parse(&rooms[0]).unwrap()) else { panic!("the room is gone") };
    assert_eq!((r.colour, m.room_colour(r)), (None, Some([200, 30, 40])));
}

#[test]
fn a_pinned_survey_point_in_entries_stays_pinned() {
    let mut v = file("ours-33-site");
    let point = of_category(&v, "surveypoint").remove(0);
    v["pinned"].as_array_mut().unwrap().push(json!(point));
    let m = whole(&stored(&v));
    assert_eq!((m.coordinates.survey_pinned, m.coordinates.base_pinned), (true, false));
    let guid = Guid::parse(&point).unwrap();
    assert!(!m.pinned.contains(&guid));
    assert_eq!(m.library.guid(&Kind::CoordinatePoint, crate::coordinates::SURVEY_POINT), Some(guid));
}

#[test]
fn a_parameter_named_as_a_new_field_keeps_its_values_and_is_said() {
    let v = file("ours-33-site");
    let [parameter, schedule, tag] = [1, 2, 3].map(|n| Guid::seeded(6, n).to_string());
    let on = of_category(&v, "component").remove(0);
    let mut kept = stored(&v);
    kept["project"][format!("parameters/{parameter}")] = json!(json!({"entry": {"kind": "text", "categories": ["component"]}}).to_string());
    kept["project"][format!("parameters/{parameter}/name")] = json!("\"Host\"");
    edit(&mut kept, &on, |e| {
        e["params"][&parameter] = json!("The slab");
    });
    let of = json!({"category": "schedule", "name": "What hosts what", "of": "component", "fields": [{"name": "Host"}]});
    kept["elements"][&schedule] = json!(of.to_string());
    let of = json!({"category": "tag", "host": on, "offset": [0.0, 500.0], "leader": false, "label": "Host"});
    kept["elements"][&tag] = json!(of.to_string());
    let (m, said) = opened(&kept);
    assert_eq!((said.refused, said.left_out), (Vec::new(), Vec::new()));
    let get = |g: &str| m.elements.get(Guid::parse(g).unwrap()).unwrap_or_else(|| panic!("{g} is gone"));
    let Element::Component(c) = get(&on) else { panic!("no component") };
    assert_eq!(c.params.get("Custom Host"), Some(&json!("The slab")), "{:?}", c.params);
    let Element::Schedule(sc) = get(&schedule) else { panic!("no schedule") };
    assert_eq!(sc.fields[0].name, "Custom Host");
    let Element::Tag(t) = get(&tag) else { panic!("no tag") };
    assert_eq!(t.label.as_deref(), Some("Custom Host"));
    assert_eq!(m.library.guid(&Kind::Parameter, "Custom Host"), Guid::parse(&parameter));
    assert!(said.notes.iter().any(|n| n.contains("`Host`") && n.contains("`Custom Host`")), "{:?}", said.notes);
}

#[test]
fn an_old_shape_in_a_live_change_is_refused() {
    let (m, _) = Model::read(&saved("ours-33-site.bimcraft")).unwrap();
    let v = file("ours-33-site");
    let tell = |e: &Value| {
        let g = Guid::seeded(8, 8);
        let c = Changes { elements: BTreeMap::from([(g, Some(e.to_string()))]), ..Changes::default() };
        let (_, said) = m.merged(&c, &BTreeSet::new(), &BTreeMap::new()).unwrap();
        said.refused
    };
    let bare = |category: &str| {
        let mut e = v["elements"].as_object().unwrap().values().find(|e| e["category"] == category).unwrap().clone();
        e.as_object_mut().unwrap().remove("guid");
        e
    };
    let mut pad = bare("floor");
    pad["category"] = json!("buildingpad");
    for e in [bare("surveypoint"), bare("projectbasepoint"), pad] {
        let refused = tell(&e);
        assert_eq!(refused.len(), 1, "{e}");
        assert!(refused[0].1.contains("from before the conversion"), "{refused:?}");
    }
    // What is of today's shape still, though it goes later.
    let mut ground = bare("toposolid");
    ground.as_object_mut().unwrap().remove("interval");
    for e in [bare("subdivision"), ground] {
        assert_eq!(tell(&e), Vec::new(), "{e}");
    }
    assert_eq!(FORMAT, 5);
}

// ---- What can't be taken in ----

/// What was refused, each `what` with a word of its reason.
fn refused(said: &Opened) -> BTreeMap<&str, &str> {
    said.refused.iter().map(|r| (r.what.as_str(), r.error.as_str())).collect()
}

fn key_of(kept: &Value, map: &str, name: &str) -> String {
    let named = json!(name).to_string();
    let k = kept["project"].as_object().unwrap().iter().find(|(k, t)| k.starts_with(map) && t.as_str() == Some(&named));
    k.unwrap_or_else(|| panic!("no `{name}` in {map}")).0.strip_suffix("/name").unwrap().to_string()
}

#[test]
fn one_bad_family_is_named_and_the_other_settings_open() {
    let v = file("ours-33-site");
    let good = whole(&stored(&v));
    let mut kept = stored(&v);
    // One a component of the project is of, whose body no reader takes.
    let used = v["elements"].as_object().unwrap().values().find(|e| e["category"] == "component").unwrap()["family"].clone();
    let key = format!("families/{}", used.as_str().unwrap());
    let mut body: Value = serde_json::from_str(kept["project"][&key].as_str().unwrap()).unwrap();
    body["entry"]["forms"] = json!("none");
    let text = body.to_string();
    kept["project"][&key] = json!(text);
    let (m, said) = opened(&kept);
    let name = good.library.by_guid(Guid::parse(used.as_str().unwrap()).unwrap()).unwrap().1.name.clone();
    let left: BTreeSet<&String> = m.families.keys().collect();
    assert_eq!(left, good.families.keys().filter(|n| **n != name).collect());
    // It is refused with its text, and what is of it with it; nothing else is.
    let (families, others): (Vec<_>, Vec<_>) = said.refused.iter().partition(|r| r.what.contains('/'));
    assert_eq!(families.iter().map(|r| (&r.what, &r.text)).collect::<Vec<_>>(), [(&key, &text)]);
    let of_it: BTreeSet<String> = (good.elements.with_guids())
        .filter(|(_, _, e)| e.family().is_some_and(|(f, _)| f == name))
        .map(|(_, g, _)| g.to_string())
        .collect();
    let gone: BTreeSet<String> = others.iter().map(|r| r.what.clone()).collect();
    assert!(!of_it.is_empty() && of_it.is_subset(&gone), "{gone:?}");
    let points_at = |g: &str| {
        let e = good.elements.get(Guid::parse(g).unwrap()).unwrap();
        e.refs().iter().any(|r| gone.contains(&r.to_string()))
    };
    assert!(gone.iter().all(|g| of_it.contains(g) || points_at(g)), "{:?}", refused(&said));
    assert_eq!(m.materials, good.materials);
    assert_eq!(m.types, good.types);
    assert_eq!(m.elements.len() + gone.len(), good.elements.len());
}

#[test]
fn a_setting_whose_material_is_gone_is_named_with_what_is_of_it() {
    let v = file("ours-33-building");
    let mut kept = stored(&v);
    // A wall type of a material the room doesn't hold, and a wall of it.
    let [kind, wall] = [1, 2].map(|n| Guid::seeded(9, n).to_string());
    let gone = Guid::seeded(9, 3);
    let entry = json!({"thickness": 100.0, "layers": [{"function": "structure", "material": gone, "thickness": 100.0}]});
    kept["project"][format!("types/wall/{kind}")] = json!(json!({"entry": entry}).to_string());
    kept["project"][format!("types/wall/{kind}/name")] = json!("\"Of nothing\"");
    let mut e = v["elements"].as_object().unwrap().values().find(|e| e["category"] == "wall").unwrap().clone();
    e["type"] = json!(kind);
    e["base_offset"] = json!(50_000.0);
    e.as_object_mut().unwrap().remove("guid");
    kept["elements"][&wall] = json!(e.to_string());
    let (m, said) = opened(&kept);
    assert_eq!(refused(&said).keys().copied().collect::<BTreeSet<_>>(), BTreeSet::from([format!("types/wall/{kind}").as_str(), &wall]));
    same("without them", &whole(&stored(&v)), &m);
}

#[test]
fn elements_that_cant_be_are_named_and_the_rest_open() {
    let v = file("ours-33-building");
    let good = whole(&stored(&v));
    let mut kept = stored(&v);
    let door = of_category(&v, "door").remove(0);
    let wall = {
        let e: Value = serde_json::from_str(kept["elements"][&door].as_str().unwrap()).unwrap();
        e["host"].as_str().unwrap().to_string()
    };
    let room = of_category(&v, "room").remove(0);
    // A wall of no size, and so the doors in it; no JSON; no element of ours; under no GUID.
    edit(&mut kept, &wall, |e| e["end"] = e["start"].clone());
    kept["elements"][&room] = json!("{\"category\": \"room\", ");
    let odd = Guid::seeded(3, 3).to_string();
    kept["elements"][&odd] = json!("{\"category\":\"spaceship\"}");
    // One of a shape from before, which is converted, and is wrong all the same.
    let pad = Guid::seeded(3, 5).to_string();
    kept["elements"][&pad] = json!("{\"category\":\"buildingpad\",\"boundary\":7}");
    kept["elements"]["not a guid"] = json!("{}");
    // And one of no text is one there is not.
    kept["elements"][Guid::seeded(3, 4).to_string()] = Value::Null;
    let (m, said) = opened(&kept);
    let of = refused(&said);
    for what in [&wall, &door, &room, &odd, &pad, "not a guid"] {
        assert!(of.contains_key(what), "{what}: {of:?}");
    }
    assert!(of[odd.as_str()].contains("spaceship"), "{of:?}");
    let row = said.refused.iter().find(|r| r.what == room).unwrap();
    assert_eq!(row.text, "{\"category\": \"room\", ");
    // Only what stood on the wall went with it.
    let gone: BTreeSet<Guid> = of.keys().filter_map(|g| Guid::parse(g)).collect();
    for g in gone.iter().filter(|g| ![&wall, &room, &odd, &pad].contains(&&g.to_string())) {
        let e = good.elements.get(*g).unwrap();
        assert!(e.refs().iter().any(|r| gone.contains(r)), "{} {g}: {}", e.category(), of[g.to_string().as_str()]);
    }
    assert_eq!(m.elements.len(), good.elements.len() + 2 - gone.len());
}

/// Wrong only beside others: a view named as a level is. It is the view that goes, and no more.
#[test]
fn one_wrong_beside_others_alone_is_named() {
    let v = file("ours-33-building");
    let mut kept = stored(&v);
    let level = of_category(&v, "level").remove(0);
    let named = v["elements"].as_object().unwrap().values().find(|e| e["guid"] == *level).unwrap()["name"].clone();
    let view = Guid::seeded(4, 4).to_string();
    kept["elements"][&view] = json!(json!({"category": "planview", "level": level, "name": named}).to_string());
    let (m, said) = opened(&kept);
    assert_eq!(refused(&said).keys().collect::<Vec<_>>(), [&view.as_str()], "{:?}", refused(&said));
    same("without it", &whole(&stored(&v)), &m);
}

#[test]
fn a_field_this_version_doesnt_know_is_left_out_and_said() {
    let v = file("ours-33-building");
    let mut kept = stored(&v);
    let wall = of_category(&v, "wall").remove(0);
    edit(&mut kept, &wall, |e| e["sparkle"] = json!({"of": 3}));
    let material = v["materials"].as_object().unwrap().keys().next().unwrap();
    let key = key_of(&kept, "materials/", material);
    let mut body: Value = serde_json::from_str(kept["project"][&key].as_str().unwrap()).unwrap();
    body["entry"]["shine"] = json!(7);
    kept["project"][&key] = json!(body.to_string());
    kept["project"]["weather"] = json!("\"dry\"");
    let (m, said) = opened(&kept);
    assert_eq!(said.refused, Vec::new());
    let left: BTreeSet<(&str, &str, &str)> = said.left_out.iter().map(|l| (l.what.as_str(), l.at.as_str(), l.text.as_str())).collect();
    assert_eq!(left, BTreeSet::from([(wall.as_str(), "/sparkle", "{\"of\":3}"), (&key, "/shine", "7"), ("weather", "", "\"dry\"")]));
    same("without them", &whole(&stored(&v)), &m);
    // Of the coordinates, whose sites and points are entries of the library: where it is in what was told.
    let mut now = entries(&m).unwrap();
    let mut told: Value = serde_json::from_str(now.project["coordinates"].as_deref().unwrap()).unwrap();
    told["entry"]["tide"] = json!(2);
    now.project.insert("coordinates".into(), Some(told.to_string()));
    let (_, said) = open(&now).unwrap();
    let left: Vec<(&str, String)> = said.left_out.iter().map(|l| (l.what.as_str(), l.at.clone())).collect();
    assert_eq!((said.refused.len(), left), (0, vec![("coordinates", "/tide".to_string())]));
}

#[test]
fn two_entries_of_one_name_are_said() {
    let v = file("ours-33-building");
    let mut kept = stored(&v);
    let material = v["materials"].as_object().unwrap().keys().next().unwrap().clone();
    let first = key_of(&kept, "materials/", &material);
    let second = format!("materials/{}", Guid::from_u128(u128::MAX - 5));
    kept["project"][&second] = kept["project"][&first].clone();
    kept["project"][format!("{second}/name")] = json!(json!(material).to_string());
    // And a body left with no name.
    let nameless = format!("materials/{}", Guid::seeded(2, 2));
    kept["project"][&nameless] = kept["project"][&first].clone();
    let (m, said) = opened(&kept);
    assert_eq!((said.refused, said.left_out), (Vec::new(), Vec::new()));
    let renamed = format!("{material} (2)");
    assert_eq!(m.materials[&renamed], m.materials[&material]);
    assert!(said.notes.iter().any(|n| n.contains(&format!("`{material}`")) && n.contains(&renamed)), "{:?}", said.notes);
    assert!(said.notes.iter().any(|n| n.contains(&nameless)), "{:?}", said.notes);
}

#[test]
fn a_whole_map_gets_the_projects_own_guids() {
    let v = file("ours-33-building");
    let mut kept = stored(&v);
    let project = kept["project"].as_object_mut().unwrap();
    project.retain(|k, _| !k.starts_with("text_types/"));
    project.insert("text_types".into(), json!(v["text_types"].to_string()));
    let m = open_text(&kept.to_string()).unwrap().0;
    let uid = v["uid"].as_u64().unwrap();
    let names: Vec<&String> = v["text_types"].as_object().unwrap().keys().collect();
    assert!(!names.is_empty());
    for n in names {
        assert_eq!(m.library.guid(&Kind::TextType, n), Some(stable_guid(uid, Some(&Kind::TextType), n)), "{n}");
    }
}

#[test]
fn an_element_of_no_id_or_of_anothers_gets_the_next() {
    let v = file("ours-33-building");
    let mut kept = stored(&v);
    let ids = kept["ids"].as_object_mut().unwrap();
    let last = ids.values().filter_map(Value::as_u64).max().unwrap();
    let mut all: Vec<String> = ids.keys().cloned().collect();
    all.sort();
    // One is told none, one another's (the later by GUID), and one that is no id.
    let (none, twin, odd) = (all[3].clone(), all[7].clone(), all[5].clone());
    ids.remove(&none);
    ids.insert(twin.clone(), ids[&all[1]].clone());
    ids.insert(odd.clone(), json!(4));
    ids.insert(Guid::seeded(1, 9).to_string(), json!(last));
    let of = |m: &Model, g: &str| m.elements.id(Guid::parse(g).unwrap());
    let m = whole(&kept);
    let next: Vec<Option<Id>> = [&none, &odd, &twin].map(|g| of(&m, g)).into();
    assert_eq!(next, [Some(last + 1), Some(last + 2), Some(last + 3)]);
    assert_eq!(of(&m, &all[1]), kept["ids"][&all[1]].as_u64());
    assert!(m.next_id > last + 3);
}

#[test]
fn what_is_no_stored_model_is_an_error() {
    for text in ["", "[]", "{\"elements\": 3}", "{}", "{\"elements\": {}, \"project\": {}}", "{\"project\": {\"name\": null}}"] {
        assert!(open_text(text).unwrap_err().contains("no stored model"), "{text}");
    }
    let mut kept = stored(&file("ours-33-building"));
    let mut says = |lineage: &str, format: u32| {
        kept["project"]["lineage"] = json!(json!(lineage).to_string());
        kept["project"]["format"] = json!(format.to_string());
        open_text(&kept.to_string()).map(|_| ()).unwrap_err()
    };
    assert!(says(LINEAGE, MERGED_FORMAT + 1).contains("saved by a newer BIMCraft"));
    assert!(says("another", MERGED_FORMAT).contains("saved by a newer BIMCraft"));
    for trial in 91..MERGED_FROM {
        assert!(says(LINEAGE, trial).contains("trial build"), "{trial}");
    }
    assert!(says(LINEAGE, u32::MAX).contains("saved by a newer BIMCraft"));
    // Settings that say nothing but a name are a model all the same, and so are bad ones.
    let bare = json!({"project": {"name": "\"Tower\"", "uid": "\"seven\"", "units": "[", "elements": "{}"}});
    let (m, said) = opened(&bare);
    assert_eq!((m.name.as_str(), m.elements.len()), ("Tower", 0));
    assert_eq!(refused(&said).keys().copied().collect::<Vec<_>>(), ["elements", "uid", "units"]);
}

#[test]
fn a_link_made_from_text_is_left_behind_and_said() {
    let v = file("ours-33-building");
    let mut kept = stored(&v);
    let link = Guid::seeded(7, 7).to_string();
    let text = json!({"category": "link", "name": "Site", "path": format!("{}Site", crate::link::FROM_TEXT), "at": [0, 0]}).to_string();
    kept["elements"][&link] = json!(text);
    let (m, said) = opened(&kept);
    assert_eq!(said.left_out.iter().map(|l| (&l.what, &l.text)).collect::<Vec<_>>(), [(&link, &text)]);
    same("without it", &whole(&stored(&v)), &m);
}

/// The answer a front end reads.
#[test]
fn what_opening_says_has_its_four_keys() {
    let said = open_text(&stored(&file("ours-33-documents")).to_string()).unwrap().1.to_json();
    let keys: Map<String, Value> = said.as_object().unwrap().clone();
    assert_eq!(keys.keys().map(String::as_str).collect::<BTreeSet<_>>(), BTreeSet::from(["converted", "left_out", "notes", "refused"]));
    assert_eq!((&said["converted"], &said["refused"]), (&json!(true), &json!([])));
}
