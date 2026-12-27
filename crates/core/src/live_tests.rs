//! Editing together, what a project gained last (`docs/areas/sync.md`): every map of it is told entry by entry, by GUID, or is
//! listed here with why not; a room type, a dictionary, a print set and a circuit made in one copy are one of each in the other,
//! through a rename; the project's information two people set at once is one element; and the file's own numbers stay each copy's.
use std::collections::{BTreeMap, BTreeSet};

use serde_json::json;

use crate::circuit_tests::{board, lamps, make, run};
use crate::engine::Session;
use crate::ids::Guid;
use crate::library::{Kind, stable_guid};
use crate::model::{Element, Model, RUN_CATEGORIES, Types};
use crate::sync::{self, Changes};
use crate::sync_settings::{CATEGORIES, FIXED, MAPS, named_kinds};

/// Two copies of one project, as two people's windows open it: read from the same file.
fn two() -> (Session, Session) {
    let mut s = Session::new();
    run(&mut s, "new", json!({}));
    let text = s.model.to_json().unwrap();
    (open(&text), open(&text))
}

fn open(text: &str) -> Session {
    let mut s = Session::new();
    s.reset(Model::read(text).unwrap().0, None);
    s
}

/// What changed from `before` to `after`, as a page sends it: JSON, read back strictly.
fn sent(before: &Model, after: &Model) -> Changes {
    Changes::read(&sync::changes(before, after).unwrap().to_json()).unwrap()
}

/// `c` told to `to`, all of it taken.
fn told(c: &Changes, to: &mut Session) {
    let got = to.merge(c, &BTreeSet::new()).unwrap();
    assert!(got.refused.is_empty() && got.waiting.is_empty() && got.waiting_project.is_empty(), "{got:?}");
}

/// The keys a file may have for a `T`, as serde lists them when it meets one it doesn't know: a map that is empty, which a file
/// leaves out, among them.
fn keys<T: serde::de::DeserializeOwned + std::fmt::Debug>() -> BTreeSet<String> {
    let e = serde_json::from_value::<T>(json!({"nothing": 0})).unwrap_err().to_string();
    assert!(e.starts_with("unknown field `nothing`, expected one of "), "{e}");
    e.split('`').skip(3).step_by(2).map(String::from).collect()
}

/// The settings told whole, the last to write one winning, each with why it has no entries to tell apart.
const WHOLE: [(&str, &str); 19] = [
    ("format", "the file's own number: each copy keeps its own"),
    ("lineage", "whose number that is, the same"),
    ("upstream", "the shapes it has, the same"),
    ("name", "one word"),
    ("uid", "one number"),
    ("units", "one choice"),
    ("language", "one choice"),
    ("room_area", "one choice"),
    ("line_weights", "one table"),
    ("standard", "one choice"),
    ("building_code", "one choice"),
    ("stair_rules", "one set of numbers"),
    ("electrical_methods", "one set of methods"),
    ("building_codes", "a list by name, which nothing points at by GUID"),
    ("georeference", "one place"),
    ("pinned", "a set of elements' GUIDs"),
    ("wall_joins", "a list by elements' GUIDs"),
    ("temporary_dimensions", "one set of choices"),
    ("coordinates", "two points and the sites, with the entries of the library that are theirs"),
];

/// How the entries of a kind of the library travel.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Travels {
    /// By GUID, in a map of the settings (`named_kinds`).
    ByGuid,
    /// By GUID, among `types`.
    Types,
    /// With the entry that owns it, which tells its GUID.
    Owned,
    /// With the coordinates, which are told whole.
    WithCoordinates,
}

/// Every kind of the library with how it travels. Its match names each and has no arm for the rest, so a kind added is a compile
/// error here until it is said how it travels.
macro_rules! kinds {
    ($($kind:ident => $how:ident),* $(,)?) => {{
        fn _each(k: &Kind) {
            match k {
                Kind::Type(_) => {}
                $(Kind::$kind => {})*
            }
        }
        vec![(Kind::Type("wall".into()), Travels::Types), $((Kind::$kind, Travels::$how)),*]
    }};
}

#[test]
fn every_map_of_the_model_travels_by_guid() {
    // Each key of a project's file is told one way.
    let whole: BTreeMap<&str, &str> = WHOLE.into_iter().collect();
    let named: BTreeMap<&str, Kind> = named_kinds().into_iter().collect();
    let all = keys::<Model>();
    assert!(all.len() > 50, "{all:?}");
    for key in &all {
        let k = key.as_str();
        let ways = [
            sync::NOT_SETTINGS.contains(&k),
            k == "types",
            // The phases are a list, told by GUID all the same.
            k == "phases" || MAPS.contains(&k) && !FIXED.contains(&k),
            FIXED.contains(&k),
            whole.contains_key(k),
        ];
        assert_eq!(ways.iter().filter(|w| **w).count(), 1, "`{k}` is told by GUID, by a fixed key or whole, one of them: {ways:?}");
        assert_eq!(named.contains_key(k), ways[2], "`{k}` has a kind of the library where it is told by GUID");
    }
    // And the lists name nothing the project hasn't.
    for k in MAPS.iter().chain(&FIXED).chain(whole.keys()).chain(named.keys()) {
        assert!(all.contains(*k), "a project has no `{k}`");
    }
    assert!(FIXED.iter().all(|k| MAPS.contains(k)), "a map of fixed keys is a map");
    // Each category of types.
    let categories: BTreeSet<String> = CATEGORIES.iter().map(|(k, _)| k.to_string()).chain(["runs".to_string()]).collect();
    assert_eq!(keys::<Types>(), categories);
    assert!(CATEGORIES.iter().all(|(_, c)| !RUN_CATEGORIES.contains(c)), "a run's types are under `runs`");
    // Each kind of the library.
    let kinds = kinds! {
        Material => ByGuid, Picture => ByGuid, Cloud => ByGuid, Cad => ByGuid, Image => ByGuid, Family => ByGuid, Parameter => ByGuid,
        ViewFilter => ByGuid, ViewTemplate => ByGuid, Phase => ByGuid, PhaseFilter => ByGuid, OptionSet => ByGuid,
        DesignOption => Owned, FamilyType => Owned, FamilyParameter => Owned, LinePattern => ByGuid, LineStyle => ByGuid,
        FillPattern => ByGuid, FilledRegionType => ByGuid, DetailGroup => ByGuid, TextType => ByGuid, ReinforcementPreset => ByGuid,
        DimensionType => ByGuid, SpotCoordinateType => ByGuid, Voltage => ByGuid, DistributionSystem => ByGuid, WireType => ByGuid,
        TitleBlock => ByGuid, Dictionary => ByGuid, Location => WithCoordinates, CoordinatePoint => WithCoordinates, PrintSet => ByGuid, PublishSet => ByGuid,
    };
    for (kind, how) in &kinds {
        let at = named.values().filter(|k| *k == kind).count();
        assert_eq!(at, usize::from(*how == Travels::ByGuid), "{} travels {how:?}", kind.label());
    }
}

/// The GUID of the one entry `name` of `kind` in `m`.
fn entry(m: &Model, kind: &Kind, name: &str) -> Guid {
    m.library.guid(kind, name).unwrap_or_else(|| panic!("no {} `{name}`", kind.label()))
}

#[test]
fn two_people_edit_what_slice_one_brought() {
    let (mut a, mut b) = two();
    let room = Kind::Type("room".into());
    let before = a.model.clone();
    run(&mut a, "type", json!({"category": "room", "name": "Wet room", "colour": [10, 120, 200]}));
    let level = a.model.guid(a.model.levels()[0].0);
    run(&mut a, "print_set", json!({"name": "Issue", "views": [level]}));
    let from = crate::parameters::DictionaryRef { path: "office.bimparams".into(), version: "2".into(), revision: 7 };
    let m = a.model_mut();
    m.dictionaries.insert("Office".into(), from.clone());
    m.sync_library();
    let (panel, devices) = (board(&mut a), lamps(&mut a, 2));
    let circuit = make(&mut a, json!({"devices": devices, "panel": panel, "name": "Lights"}));
    let named = [(room.clone(), "Wet room"), (Kind::PrintSet, "Issue"), (Kind::Dictionary, "Office")];
    let guids: Vec<Guid> = named.iter().map(|(k, n)| entry(&a.model, k, n)).collect();
    let circuit_guid = a.model.guid(circuit);

    told(&sent(&before, &a.model), &mut b);
    for ((k, n), g) in named.iter().zip(&guids) {
        assert_eq!(entry(&b.model, k, n), *g, "the {} is the same one", k.label());
    }
    assert_eq!(b.model.types.room, a.model.types.room);
    assert_eq!(b.model.print_sets, a.model.print_sets);
    assert_eq!(b.model.dictionaries.get("Office"), Some(&from));
    assert_eq!(b.model.elements.get(circuit_guid), a.model.elements.get(circuit_guid));

    // Renamed in the first copy: the names alone are told, and the circuit's element.
    let before = a.model.clone();
    run(&mut a, "rename_type", json!({"category": "room", "type": "Wet room", "name": "Bathroom"}));
    run(&mut a, "print_set", json!({"name": "Issue", "rename": "Issue A"}));
    let m = a.model_mut();
    let held = m.dictionaries.remove("Office").unwrap();
    m.dictionaries.insert("Office standards".into(), held);
    m.library.renamed(&Kind::Dictionary, "Office", "Office standards");
    run(&mut a, "circuit", json!({"id": circuit, "name": "Lighting"}));
    let c = sent(&before, &a.model);
    let want: BTreeSet<String> =
        [format!("types/room/{}/name", guids[0]), format!("print_sets/{}/name", guids[1]), format!("dictionaries/{}/name", guids[2])]
            .into();
    assert_eq!(c.project.keys().cloned().collect::<BTreeSet<_>>(), want);
    assert_eq!(c.elements.keys().copied().collect::<Vec<_>>(), [circuit_guid]);

    told(&c, &mut b);
    let renamed = [(room, "Bathroom"), (Kind::PrintSet, "Issue A"), (Kind::Dictionary, "Office standards")];
    for m in [&a.model, &b.model] {
        for (((k, new), (_, old)), g) in renamed.iter().zip(&named).zip(&guids) {
            assert_eq!(entry(m, k, new), *g, "the {} keeps its GUID", k.label());
            assert_eq!(m.library.guid(k, old), None, "one of it, under its new name");
        }
        assert!(m.types.room.contains_key("Bathroom") && !m.types.room.contains_key("Wet room"));
        assert_eq!(m.print_sets.keys().collect::<Vec<_>>(), ["Issue A"]);
        assert_eq!(m.dictionaries.keys().collect::<Vec<_>>(), ["Office standards"]);
        let circuits: Vec<(Guid, &str)> = m
            .elements
            .iter()
            .filter_map(|(id, e)| match e {
                Element::Circuit(x) => Some((m.guid(*id), x.name.as_str())),
                _ => None,
            })
            .collect();
        assert_eq!(circuits, [(circuit_guid, "Lighting")]);
        assert_eq!(m.check(), Ok(()));
    }
    // The two say the same of the same things (the ids of a type's parts are each copy's).
    let (of_a, of_b) = (sync::entries(&a.model).unwrap(), sync::entries(&b.model).unwrap());
    assert_eq!(of_a.project.keys().collect::<Vec<_>>(), of_b.project.keys().collect::<Vec<_>>());
    assert_eq!(of_a.elements, of_b.elements);
}

#[test]
fn two_people_set_the_projects_information() {
    let (mut a, mut b) = two();
    let (a0, b0) = (a.model.clone(), b.model.clone());
    run(&mut a, "project_info", json!({"client": "First", "number": "1"}));
    run(&mut b, "project_info", json!({"client": "Second", "status": "Permit"}));
    let (from_a, from_b) = (sent(&a0, &a.model), sent(&b0, &b.model));
    let guid = stable_guid(a.model.uid, None, "projectinfo");
    for c in [&from_a, &from_b] {
        assert_eq!(c.elements.keys().copied().collect::<Vec<_>>(), [guid], "both made the same one");
    }
    // The room hears the first, then the second, whose element stands there. The second hears of the first's while its own is on
    // the way, and keeps its own.
    let got = b.merge(&from_a, &BTreeSet::from([guid])).unwrap();
    assert!(got.refused.is_empty(), "{:?}", got.refused);
    told(&from_b, &mut a);
    // One who opens the project later hears both, in the room's order.
    let mut late = open(&a0.to_json().unwrap());
    told(&from_a, &mut late);
    told(&from_b, &mut late);
    for s in [&a, &b, &late] {
        let all: Vec<_> = s.model.elements.values().filter(|e| matches!(e, Element::ProjectInfo(_))).collect();
        assert_eq!(all.len(), 1);
        let (id, info) = s.model.project_info().unwrap();
        assert_eq!(s.model.guid(id), guid);
        assert_eq!((info.client.as_str(), info.status.as_str(), info.number.as_str()), ("Second", "Permit", ""), "the last value");
        assert_eq!(s.model.check(), Ok(()));
    }
}

#[test]
fn a_word_matched_to_no_category_is_told_and_not_taken_out() {
    let (mut a, mut b) = two();
    let before = a.model.clone();
    let m = a.model_mut();
    m.parameter_map.insert("Mass/Zones".into(), None);
    m.parameter_map.insert("Doors".into(), Some("door".into()));
    m.demand_factors.insert("lighting".into(), 0.5);
    let c = sent(&before, &a.model);
    assert_eq!(c.project.get("parameter_map/Mass%2FZones"), Some(&Some("null".into())), "{:?}", c.project);
    told(&c, &mut b);
    assert_eq!(b.model.parameter_map, a.model.parameter_map);
    assert_eq!(b.model.demand_factors, a.model.demand_factors);
    // Taken out, it is gone from the other too.
    let before = a.model.clone();
    a.model_mut().parameter_map.remove("Mass/Zones");
    told(&sent(&before, &a.model), &mut b);
    assert_eq!(b.model.parameter_map, a.model.parameter_map);
}

#[test]
fn a_copy_keeps_the_numbers_of_its_own_file() {
    let (mut a, _) = two();
    let own = (a.model.format, a.model.lineage.clone(), a.model.upstream);
    let told_of = json!({"project": {"format": "33", "lineage": "\"another\"", "upstream": "5", "name": "\"Tower\""}});
    told(&Changes::read(&told_of.to_string()).unwrap(), &mut a);
    assert_eq!(a.model.name, "Tower");
    assert_eq!((a.model.format, a.model.lineage.clone(), a.model.upstream), own);
    // Nor does a whole room that leaves them out take them away.
    let mut all = sync::entries(&a.model).unwrap();
    for k in ["format", "lineage", "upstream"] {
        assert!(all.project.remove(k).flatten().is_some(), "a room is told `{k}`");
    }
    told(&all, &mut a);
    assert_eq!((a.model.format, a.model.lineage.clone(), a.model.upstream), own);
}

#[test]
fn the_sites_and_the_points_are_the_same_ones_in_every_copy() {
    let (mut a, mut b) = two();
    let known = |m: &Model| -> BTreeMap<String, Guid> {
        let theirs = |k: &Kind| matches!(k, Kind::Location | Kind::CoordinatePoint);
        m.library.entries().filter(|(_, e)| theirs(&e.kind)).map(|(_, e)| (e.name.clone(), e.guid)).collect()
    };
    // A site added and made the active one, then renamed.
    for (p, name) in [
        (json!({"name": "Lot B", "east": 5_000.0, "north": 7_000.0, "activate": true}), "Lot B"),
        (json!({"name": "Lot B", "rename": "Plot 2"}), "Plot 2"),
    ] {
        let before = a.model.clone();
        run(&mut a, "location", p);
        assert_eq!(a.model.coordinates.active, name);
        told(&sent(&before, &a.model), &mut b);
        assert_eq!(b.model.coordinates, a.model.coordinates);
        assert_eq!(b.model.georeference, a.model.georeference);
        assert_eq!(known(&b.model), known(&a.model));
        assert_eq!(known(&a.model).len(), 5, "three points, the site there was and the new one");
    }
    // A whole room, into a copy that has none of its GUIDs and into the one that told it.
    let all = sync::entries(&a.model).unwrap();
    let want = a.model.coordinates.clone();
    let mut late = Session::new();
    told(&all, &mut late);
    told(&all, &mut a);
    let (opened, _) = sync::open(&all).unwrap();
    assert_eq!((&opened.coordinates, known(&opened)), (&want, known(&a.model)));
    for s in [&a, &late] {
        assert_eq!(s.model.coordinates, want);
        assert_eq!(known(&s.model), known(&a.model));
        assert_eq!(sync::entries(&s.model).unwrap().project.get("coordinates"), all.project.get("coordinates"), "told again the same");
    }
}

#[test]
fn a_whole_project_inserted_leaves_its_information_behind_where_there_is_one() {
    let (mut a, mut b) = two();
    // Another project: its information has another GUID.
    b.model_mut().uid ^= 1;
    run(&mut b, "project_info", json!({"client": "Theirs"}));
    let theirs = b.model.clone();
    // Into a project with none, it comes, under the GUID this project's has.
    let mut bare = a.model.clone();
    crate::insert::insert(std::sync::Arc::make_mut(&mut bare), &theirs, &[]).unwrap();
    let (id, info) = bare.project_info().unwrap();
    assert_eq!((bare.guid(id), info.client.as_str()), (stable_guid(bare.uid, None, "projectinfo"), "Theirs"));
    // Into one with its own, it stays behind, and is named.
    run(&mut a, "project_info", json!({"client": "Ours"}));
    let made = crate::insert::insert(a.model_mut(), &theirs, &[]).unwrap();
    assert!(made.left_out.iter().any(|w| w.contains("information")), "{:?}", made.left_out);
    assert_eq!(a.model.project_info().map(|(_, i)| i.client.as_str()), Some("Ours"));
    assert_eq!(a.model.elements.values().filter(|e| matches!(e, Element::ProjectInfo(_))).count(), 1);
}
