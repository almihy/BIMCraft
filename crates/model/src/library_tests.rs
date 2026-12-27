//! `library`'s tests that need only the model.

use std::collections::BTreeSet;
use std::io::Read as _;

use serde_json::{Value, json};

use crate::family::Family;
use crate::ids::Guid;
use crate::library::*;
use crate::model::{Element, Model};

/// The text of project `name` of those saved by every engine.
fn saved(name: &str) -> String {
    let folder = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../core/tests/baseline/saved");
    let mut out = String::new();
    let file = std::fs::File::open(folder.join(format!("{name}.bimcraft.gz"))).unwrap();
    flate2::read::GzDecoder::new(file).read_to_string(&mut out).unwrap();
    out
}

fn family(v: Value) -> Family {
    serde_json::from_value(v).unwrap()
}

#[test]
fn parts_are_kept_by_id_and_by_guid_and_a_copy_shares_what_it_didnt_change() {
    let part = |i: usize, guid: Guid| Part { what: "sketch line", of: "floor x".into(), owner: "x".into(), index: i, guid };
    let (a, b, c) = (Guid::new(), Guid::new(), Guid::new());
    let mut parts: Parts = [(999_000, part(0, a)), (999_001, part(1, b)), (5_000, part(2, c))].into_iter().collect();
    assert_eq!(parts.len(), 3);
    assert_eq!(parts.iter().map(|(id, _)| id).collect::<Vec<_>>(), [5_000, 999_000, 999_001]);
    assert_eq!((parts.first_id(), parts.last_id()), (Some(5_000), Some(999_001)));
    assert_eq!((parts.by_guid(a), parts.by_guid(c)), (Some(999_000), Some(5_000)));
    let copy = parts.clone();
    assert_eq!(copy, parts);
    // Two parts of one GUID (out of step): the other keeps it when one goes.
    parts.insert(999_002, part(3, a));
    assert_ne!(copy, parts);
    assert_eq!(parts.remove(999_000).map(|p| p.index), Some(0));
    assert_eq!(parts.by_guid(a), Some(999_002));
    assert_eq!(parts.remove(999_002).map(|p| p.guid), Some(a));
    assert_eq!(parts.by_guid(a), None);
    assert_eq!(parts.remove(999_002), None);
    // A part given again with another GUID.
    parts.insert(5_000, part(2, b));
    assert_eq!((parts.by_guid(c), parts.len()), (None, 2));
    parts.remove(999_001);
    assert_eq!(parts.by_guid(b), Some(5_000));
    // What the copy didn't change, it shares; and it holds what it held.
    assert_eq!(copy.len(), 3);
    assert_eq!(copy.by_guid(a), Some(999_000));
}

#[test]
fn a_template_of_twenty_still_controls_imports() {
    let mut v: Value = serde_json::from_str(&saved("ours-20-building")).unwrap();
    assert_eq!(v["format"], 20);
    let every = ["categories", "filters", "range", "phase", "options", "scale", "detail", "style", "background_grid"];
    let but = |out: &str| every.iter().filter(|g| **g != out).collect::<Vec<_>>();
    v["view_templates"]["Every view"] = json!({"controls": every});
    v["view_templates"]["Plans"] = json!({"kind": "plan", "controls": but("style")});
    v["view_templates"]["Not the scale"] = json!({"kind": "plan", "controls": but("scale")});
    let (m, left_out) = Model::read(&v.to_string()).unwrap();
    assert!(left_out.is_empty(), "{left_out:?}");
    let imports = |name: &str| m.view_templates[name].controls.contains(&crate::graphics::Group::Imports);
    assert_eq!((imports("Every view"), imports("Plans"), imports("Not the scale")), (true, true, false));
    // Taken off since, it stays off.
    let mut m = m;
    m.view_templates.get_mut("Plans").unwrap().controls.remove(&crate::graphics::Group::Imports);
    let again = Model::read(&m.to_json().unwrap()).unwrap().0;
    assert_eq!(again.view_templates["Plans"], m.view_templates["Plans"]);
}

/// Every GUID in `v`, its keys' too.
fn guids(v: &Value, out: &mut BTreeSet<Guid>) {
    let mut one = |s: &str| out.extend(Guid::parse(s).filter(|g| g.pending().is_none()));
    match v {
        Value::String(s) => one(s),
        Value::Array(a) => a.iter().for_each(|x| guids(x, out)),
        Value::Object(o) => {
            o.keys().for_each(|k| one(k));
            o.values().for_each(|x| guids(x, out));
        }
        _ => {}
    }
}

#[test]
fn every_new_element_says_what_it_points_at() {
    let mut m = Model::new("New");
    m.families.insert("Board".into(), family(json!({"category": "equipment", "types": {"Main": {}}})));
    m.sync_library();
    let level = m.elements.with_guids().next().unwrap().1;
    let room = m.types.room.keys().next().unwrap().clone();
    let wire = m.wire_types.keys().next().unwrap().clone();
    let [a, b, c] = [1, 2, 3].map(|n| Guid::seeded(7, n));
    // Each with the names it holds of the library's entries.
    let elements = [
        (
            json!({"category": "circuit", "panel": a, "number": 1, "rating_a": 16.0, "poles": 1, "voltage": "230 V", "devices": [b, c],
                "wires": {"hot": {"wire_type": wire, "section": 2.5}, "neutral": {"wire_type": wire, "section": 2.5}}}),
            vec![(Kind::Voltage, "230 V"), (Kind::WireType, &*wire)],
        ),
        (json!({"category": "panelschedule", "name": "DB-1", "panel": a}), vec![]),
        (
            json!({"category": "room", "type": room, "level": level, "point": [0.0, 0.0], "name": "Hall", "number": "1", "top_level": c,
                "floor": {"connected": a}, "ceiling": {"connected": b}}),
            vec![(Kind::Type("room".into()), &*room)],
        ),
        (
            json!({"category": "component", "family": "Board", "type": "Main", "level": level, "at": [0.0, 0.0],
                "host": {"host": {"face": {"element": a, "face": "interior"}}, "uv": [0.0, 1500.0]},
                "panel": {"distribution": "230/400 V", "supply_from": b}}),
            vec![(Kind::Family, "Board"), (Kind::FamilyType, "Board: Main"), (Kind::DistributionSystem, "230/400 V")],
        ),
        (
            json!({"category": "component", "family": "Board", "type": "Main", "level": level, "at": [0.0, 0.0],
                "host": {"host": {"plane": a}, "uv": [0.0, 0.0]}}),
            vec![(Kind::Family, "Board"), (Kind::FamilyType, "Board: Main")],
        ),
    ];
    for (given, names) in elements {
        let e: Element = serde_json::from_value(given.clone()).unwrap_or_else(|e| panic!("{given}: {e}"));
        let mut filed = m.element_to_file(&e);
        let mut said: BTreeSet<Guid> = filed.refs().into_iter().collect();
        filed.lib_refs_mut(&mut |_, text| said.extend(Guid::parse(text)));
        for (kind, name) in names {
            assert!(said.contains(&m.library.guid(&kind, name).unwrap()), "{given}: {kind} `{name}`");
        }
        let mut held = BTreeSet::new();
        guids(&serde_json::to_value(&filed).unwrap(), &mut held);
        assert_eq!(held, said, "{given}");
        m.element_from_file(&mut filed);
        assert_eq!(filed, e);
    }
}

#[test]
fn a_file_says_all_three_keys() {
    let says = |m: &Model| {
        let v: Value = serde_json::from_str(&m.to_json().unwrap()).unwrap();
        (v["format"].clone(), v["lineage"].clone(), v["upstream"].clone())
    };
    let merged = (json!(100), json!("arqiflow"), json!(21));
    let mut m = Model::new("New");
    assert_eq!(says(&m), merged);
    assert_eq!(says(&Model::read(&saved("ours-18-building")).unwrap().0), merged);
    // Whatever the model says of itself.
    (m.format, m.lineage, m.upstream) = (18, String::new(), 0);
    assert_eq!(says(&m), merged);
}

#[test]
fn the_two_points_values_are_keyed_by_guid_in_a_file() {
    let mut m = Model::new("Points");
    let benchmark = json!({"kind": "text", "categories": ["surveypoint"]});
    m.parameters.insert("Benchmark".into(), serde_json::from_value(benchmark).unwrap());
    m.sync_library();
    let phase = m.phases[0].clone();
    m.coordinates.survey_params =
        [("Benchmark".to_string(), json!("BM 1")), (crate::phasing::CREATED.to_string(), json!(phase))].into_iter().collect();
    let file: Value = serde_json::from_str(&m.to_json().unwrap()).unwrap();
    let of = |kind: Kind, name: &str| m.library.guid(&kind, name).unwrap().to_string();
    let held = &file["coordinates"]["survey_params"];
    assert_eq!(held[of(Kind::Parameter, "Benchmark")], "BM 1");
    assert_eq!(held[crate::phasing::CREATED], of(Kind::Phase, &phase));
    assert_eq!(Model::read(&file.to_string()).unwrap().0.coordinates, m.coordinates);
}

#[test]
fn a_second_try_at_a_guid_is_the_same_every_time() {
    let first = Guid::seeded(1, 2);
    let second = untaken(first, |g| g == first);
    assert!(second != first && second.pending().is_none());
    assert_eq!(untaken(first, |g| g == first), second);
    let third = untaken(first, |g| g == first || g == second);
    assert!(third != first && third != second);
    assert_eq!(untaken(first, |_| false), first);
    assert!(untaken(Guid::default(), |_| false).pending().is_none());
}

#[test]
fn a_form_given_another_guid_is_followed_by_what_it_cuts() {
    let mut m = Model::new("Cuts");
    let [solid, cutter, other, joined] = [1, 2, 3, 4].map(|n| Guid::seeded(9, n));
    let square = json!([[0.0, 0.0], [100.0, 0.0], [100.0, 100.0], [0.0, 100.0]]);
    let form = |guid: Guid, void: bool| json!({"guid": guid, "profile": square, "from": 0.0, "to": 10.0, "void": void});
    let mut first = form(solid, false);
    (first["cut_by"], first["uncut_by"], first["joined_by"]) = (json!([cutter]), json!([other]), json!([joined]));
    let box_ = family(json!({"types": {"A": {}}, "forms": [first, form(cutter, true), form(other, true), form(joined, false)]}));
    m.families.insert("Box".into(), box_.clone());
    m.sync_library();
    m.families.insert("Box 2".into(), box_);
    m.sync_library();
    for (name, kept) in [("Box", true), ("Box 2", false)] {
        let forms = &m.families[name].forms;
        assert_eq!(forms[0].guid == solid, kept, "{name}");
        assert_eq!(forms[0].cut_by, [forms[1].guid], "{name}");
        assert_eq!(forms[0].uncut_by, [forms[2].guid], "{name}");
        assert_eq!(forms[0].joined_by, [forms[3].guid], "{name}");
    }
}

#[test]
fn a_type_renamed_or_gone_is_so_in_the_families_it_is_nested_in() {
    let handle = json!({"shared": true, "types": {"Lever": {}, "Knob": {}}, "identity": {"Lever": {"type_mark": "H1"}}});
    let part = json!({"family": "Handle", "type": "Lever", "type_in": {"Wide": "Lever", "Narrow": "Knob"}});
    // A leaf of its own holds the handle, and the door holds both.
    let leaf = json!({"types": {"Leaf": {}}, "nested": [{"name": "Handle", "family": handle}], "nested_instances": [part]});
    let mut own = handle.clone();
    own["shared"] = json!(false);
    let mut m = Model::new("Doors");
    m.families.insert("Handle".into(), family(handle.clone()));
    m.families.insert(
        "Door".into(),
        family(json!({"types": {"Wide": {}, "Narrow": {}}, "nested_instances": [part],
            "nested": [{"name": "Handle", "family": handle}, {"name": "Leaf", "family": leaf}]})),
    );
    m.families.insert(
        "Gate".into(),
        family(json!({"types": {"Gate": {}}, "nested_instances": [part], "nested": [{"name": "Handle", "family": own}]})),
    );
    let gate = m.families["Gate"].clone();
    assert!(m.move_entry(&Kind::FamilyType, "Handle: Lever", "Handle: Lever 2"));
    let door = &m.families["Door"];
    for holder in [door, &door.nested[1].family] {
        assert_eq!(holder.nested[0].family, m.families["Handle"]);
        let part = &holder.nested_instances[0];
        assert_eq!((&*part.type_name, &*part.type_in["Wide"], &*part.type_in["Narrow"]), ("Lever 2", "Lever 2", "Knob"));
    }
    assert!(m.families["Handle"].identity.contains_key("Lever 2"));
    assert!(m.remove_entry(&Kind::FamilyType, "Handle: Knob"));
    let door = &m.families["Door"];
    for holder in [door, &door.nested[1].family] {
        assert_eq!(holder.nested[0].family.types.keys().collect::<Vec<_>>(), ["Lever 2"]);
        assert_eq!(holder.nested_instances[0].type_in["Narrow"], "Knob", "the name is kept");
    }
    // A nested family of the name that isn't shared is the gate's own.
    assert_eq!(m.families["Gate"], gate);
    assert!(!m.remove_entry(&Kind::FamilyType, "Handle: Knob") && !m.move_entry(&Kind::FamilyType, "Handle: Knob", "Handle: K"));
}
