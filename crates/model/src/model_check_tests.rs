//! `Model::check` over what our engines saved: held, warned of, never refused.

use std::path::PathBuf;

use flate2::read::GzDecoder;
use serde_json::{Value, json};

use crate::geom;
use crate::ids::Changed;
use crate::model::{Element, Id, Model, Wall};
use crate::phasing::{self, CREATED, DEMOLISHED, OPTION, OptionSet};
use crate::walls;

/// The rules that warn of what no rule warned of before.
const FAMILY: &str = "family_fault";
const PROPERTY_LINE: &str = "property_line_crosses";
const STAIR: &str = "stair_top_under_foot";

/// The project of `kind` our last format saved, as its JSON.
fn saved(kind: &str) -> Value {
    let file = format!("../core/tests/baseline/saved/ours-33-{kind}.bimcraft.gz");
    let file = std::fs::File::open(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(file)).unwrap();
    serde_json::from_reader(GzDecoder::new(file)).unwrap()
}

/// How many warnings of `rule` project `v` opens with, once it has opened with nothing left out and passed the check.
fn opens(what: &str, v: &Value, rule: &str) -> usize {
    let (m, left_out) = Model::read(&v.to_string()).unwrap_or_else(|e| panic!("{what}: {e}"));
    assert!(left_out.is_empty(), "{what}: {left_out:?}");
    assert_eq!(m.check(), Ok(()), "{what}");
    let warned = |m: &Model| m.review().iter().filter(|w| w.rule == rule).count();
    // The same of the entries our last engine kept of it.
    let (kept, said) = crate::merge::open_text(&crate::sync_settings::stored(v).to_string()).unwrap_or_else(|e| panic!("{what}: {e}"));
    assert!(said.refused.is_empty() && said.left_out.is_empty(), "{what}, as entries: {said:?}");
    assert_eq!((kept.check(), warned(&kept)), (Ok(()), warned(&m)), "{what}, as entries");
    warned(&m)
}

/// Element `id` of project `v`.
fn element<'a>(v: &'a mut Value, id: &str) -> &'a mut Value {
    v["elements"].get_mut(id).unwrap_or_else(|| panic!("no element {id}"))
}

/// What a project is changed by.
type Edit = fn(&mut Value);

#[test]
fn what_ours_saved_is_never_refused_on_opening() {
    let kinds = ["building", "documents", "site"].map(|kind| (kind, saved(kind)));
    // What is wrong, the project it is put in, how, and the rule that warns of it; none, where nothing is amiss.
    let rows: [(&str, &str, Edit, Option<&str>); 12] = [
        (
            "two doors overlap in a wall",
            "building",
            |v| {
                let mut twin = element(v, "100024").clone();
                twin["guid"] = json!("0a1b2c3d-0000-4000-8000-000000000001");
                twin["offset"] = json!(2700.0);
                v["elements"]["100900"] = twin;
            },
            Some("openings_overlap"),
        ),
        ("a door past its wall's end", "building", |v| element(v, "100024")["offset"] = json!(100.0), Some("opening_past_wall")),
        ("a sill under the wall's base", "building", |v| element(v, "100027")["sill"] = json!(-200.0), Some("opening_outside_height")),
        ("a sill over the wall's top", "building", |v| element(v, "100027")["sill"] = json!(9000.0), Some("opening_outside_height")),
        (
            "a pin of an element that is gone",
            "building",
            |v| v["pinned"].as_array_mut().unwrap().push(json!("0a1b2c3d-0000-4000-8000-000000000002")),
            None,
        ),
        ("a property line with no name", "site", |v| element(v, "100003")["name"] = json!(""), None),
        (
            "a property line that crosses itself",
            "site",
            |v| {
                element(v, "100003")["points"] = json!([[0.0, 0.0, 0.0], [60000.0, 0.0, 0.0], [0.0, 40000.0, 0.0], [50000.0, 40000.0, 0.0]])
            },
            Some(PROPERTY_LINE),
        ),
        (
            "a nested part of a family the project lacks",
            "building",
            |v| v["families"]["Bed"]["nested"] = json!([{"family": "Gone", "type": "A"}]),
            Some(FAMILY),
        ),
        // Its runs have 18 risers of their own, where its height and its riser would ask for 1,034 (more than a stair takes).
        ("a stair whose runs say their own risers", "building", |v| element(v, "100051")["riser"] = json!(3.0), None),
        (
            "a stair by its runs whose top is no higher than its foot",
            "building",
            |v| {
                let stair = element(v, "100051");
                stair["top_level"] = stair["level"].clone();
            },
            Some(STAIR),
        ),
        (
            "a title block that defines a field of the project's information, automatic since",
            "documents",
            |v| {
                let fields = v["title_blocks"]["Fixture title"]["fields"].as_array_mut().unwrap();
                fields.push(json!({"key": "AUTHOR", "scope": "project"}));
            },
            None,
        ),
        ("nothing wrong", "building", |_| {}, None),
    ];
    for (what, kind, edit, rule) in rows {
        let (_, whole) = kinds.iter().find(|(k, _)| *k == kind).unwrap();
        let mut v = whole.clone();
        edit(&mut v);
        let said = opens(what, &v, rule.unwrap_or_default());
        // And told live to a copy that has the project without it.
        let [had, has] = [whole, &v].map(|v| Model::read(&v.to_string()).unwrap().0);
        let c = crate::merge::changes(&had, &has).unwrap();
        let (m, told) = had.merged(&c, &Default::default(), &c.ids).unwrap();
        assert!(told.refused.is_empty() && told.waiting.is_empty() && told.waiting_project.is_empty(), "{what}, live: {told:?}");
        assert_eq!(m.check(), Ok(()), "{what}, live");
        if let Some(rule) = rule {
            let before = opens(kind, whole, rule);
            assert!(said > before, "{what}: no warning of `{rule}` ({said}, {before} before)");
        }
    }
}

/// A stair changed alone, no level with it: the review brought up to date says what a whole one does.
#[test]
fn a_stairs_warning_comes_and_goes_with_its_own_change() {
    const BY_ITS_RUNS: Id = 100_051;
    let (mut m, _) = Model::read(&saved("building").to_string()).unwrap();
    let Some(Element::Stair(st)) = m.elements.get(BY_ITS_RUNS) else { panic!("no stair {BY_ITS_RUNS}") };
    let (bottom, top) = m.stair_span(st);
    let was = st.top_offset;
    let mut warnings = m.review();
    // Its top comes down to its foot, then goes back.
    for (top_offset, warned) in [(was + top - bottom, true), (was, false)] {
        let mut next = m.clone();
        let Some(Element::Stair(st)) = next.elements.get_mut(BY_ITS_RUNS) else { panic!("no stair {BY_ITS_RUNS}") };
        st.top_offset = top_offset;
        assert!(matches!(next.changed_since(&m), Changed::Ids(ids) if ids.contains(&BY_ITS_RUNS)));
        warnings = next.review_since(&m, &warnings);
        assert_eq!(warnings, next.review());
        let of_it = |w: &crate::warnings::Warning| w.rule == STAIR && w.elements.contains(&next.guid(BY_ITS_RUNS));
        assert_eq!(warnings.iter().any(of_it), warned, "top offset {top_offset}");
        m = next;
    }
}

/// A cabinet `Width` wide, each one its own, that nests a shelf 100 narrower: at 100 or less the shelf has no area.
fn cabinet() -> Value {
    let ring = |w: Value| json!([[0, 0], [w, 0], [w, 300], [0, 300]]);
    json!({"category": "furniture", "parameters": [{"name": "Width", "value": 600, "instance": true}], "types": {"A": {}},
        "forms": [{"profile": ring(json!("Width")), "to": 20}],
        "nested": [{"name": "Shelf", "family": {
            "category": "furniture", "parameters": [{"name": "W", "value": 500}], "types": {"S": {}},
            "forms": [{"profile": ring(json!("W")), "to": 20}]}}],
        "nested_instances": [{"family": "Shelf", "type": "S", "params": {"W": "if(Width < 101, 0, Width - 100)"}}]})
}

#[test]
fn values_a_nested_part_cannot_be_built_at_are_refused_to_a_command_and_held_in_a_project() {
    let mut m = Model::new("Cabinets");
    m.families.insert("Cabinet".into(), serde_json::from_value(cabinet()).unwrap());
    let level = m.elements.keys().next().map(|id| m.guid(*id)).unwrap();
    let component = |width: f64| -> Element {
        let c = json!({"family": "Cabinet", "type": "A", "level": level, "at": [0.0, 0.0], "params": {"Width": width}});
        Element::Component(serde_json::from_value(c).unwrap())
    };
    let id = m.insert(component(600.0));
    m.sync_library();
    assert_eq!(m.check(), Ok(()));
    let with = |m: &Model, width: f64| {
        let mut m = m.clone();
        let Some(Element::Component(c)) = m.elements.get_mut(id) else { panic!("no component {id}") };
        c.params.insert("Width".into(), json!(width));
        m
    };
    let modify = json!({"id": id});
    assert_eq!(with(&m, 700.0).check_edits(&m, "modify", &modify), Ok(()));
    let held = with(&m, 100.0);
    let e = held.check_edits(&m, "modify", &modify).unwrap_err();
    assert!(e.contains(&format!("component {id}")) && e.contains("nested instance 1"), "{e}");
    // One made so is refused as well.
    let mut made = m.clone();
    made.insert(component(100.0));
    assert!(made.check_edits(&m, "component", &json!({})).is_err());

    // A project that holds it opens, and what is done to it or beside it goes on.
    assert_eq!(held.check(), Ok(()));
    assert_eq!(with(&held, 90.0).check_edits(&held, "modify", &modify), Ok(()));
    let mut copied = held.clone();
    copied.insert(component(100.0));
    assert_eq!(copied.check_edits(&held, "copy", &json!({"ids": [id]})), Ok(()));
    // Copied along with a wall or pasted, no `ids` name it.
    assert_eq!(copied.check_edits(&held, "paste", &json!({})), Ok(()));

    // Its family changed so that the shelf no longer fits this one: refused, but where it didn't before.
    let mut narrower = cabinet();
    narrower["nested_instances"][0]["params"]["W"] = json!("if(Width < 551, 0, Width - 100)");
    let changed = |m: &Model| {
        let mut m = m.clone();
        m.families.insert("Cabinet".into(), serde_json::from_value(narrower.clone()).unwrap());
        m
    };
    let small = with(&m, 550.0);
    assert_eq!(changed(&m).check_edits(&m, "family", &json!({})), Ok(()));
    assert!(changed(&small).check_edits(&small, "family", &json!({})).is_err());
    assert_eq!(changed(&held).check_edits(&held, "family", &json!({})), Ok(()));
}

#[test]
fn the_two_points_hold_the_projects_parameters_alone() {
    let mut m = Model::new("Points");
    m.coordinates.survey_params.insert("Benchmark".into(), json!("BM 1"));
    let e = m.check().unwrap_err();
    assert!(e.contains("Survey Point") && e.contains("`Benchmark`"), "{e}");
    m.coordinates.survey_params.clear();
    // A phase is a value of its own, as an element's is.
    m.coordinates.base_params.insert(CREATED.into(), json!(m.phases[0]));
    assert_eq!(m.check(), Ok(()));
}

#[test]
fn the_two_points_follow_a_phase_and_an_option_renamed_or_gone() {
    let mut m = Model::new("Points");
    let [first, second] = [m.phases[0].clone(), m.phases[1].clone()];
    m.coordinates.base_params.insert(CREATED.into(), json!(first));
    m.coordinates.survey_params.insert(DEMOLISHED.into(), json!(second));
    // A phase only a point names is in use.
    assert!(phasing::holds_phase(&m, None, &second));
    for (i, was, now) in [(0, &first, "Before"), (1, &second, "After")] {
        m.phases[i] = now.into();
        phasing::move_phase(&mut m, was, Some(now));
    }
    m.sync_library();
    assert_eq!(m.check(), Ok(()));
    assert_eq!(m.coordinates.base_params.get(CREATED), Some(&json!("Before")));
    assert_eq!(m.coordinates.survey_params.get(DEMOLISHED), Some(&json!("After")));

    m.option_sets.insert("Entrance".into(), OptionSet { options: vec!["A".into(), "B".into()], primary: "A".into() });
    m.coordinates.base_params.insert(OPTION.into(), json!("Entrance: A"));
    m.coordinates.survey_params.insert(OPTION.into(), json!("Entrance: B"));
    phasing::rename_option(&mut m, "Entrance", "A", "Canopy");
    phasing::rename_set(&mut m, "Entrance", "Porch");
    m.sync_library();
    assert_eq!(m.check(), Ok(()));
    assert_eq!(m.coordinates.base_params.get(OPTION), Some(&json!("Porch: Canopy")));
    assert_eq!(m.coordinates.survey_params.get(OPTION), Some(&json!("Porch: B")));

    // A set that goes leaves the points in no option.
    m.option_sets.remove("Porch");
    phasing::forget_set(&mut m, "Porch");
    m.sync_library();
    assert_eq!(m.check(), Ok(()));
    assert!([&m.coordinates.base_params, &m.coordinates.survey_params].iter().all(|p| !p.contains_key(OPTION)));
}

#[test]
fn a_parameter_renamed_on_opening_takes_the_points_values_with_it() {
    let mut m = Model::new("Points");
    let area = json!({"kind": "text", "categories": ["wall", "surveypoint", "projectbasepoint"]});
    m.parameters.insert("Area".into(), serde_json::from_value(area).unwrap());
    m.coordinates.survey_params.insert("Area".into(), json!("North"));
    m.coordinates.base_params.insert("Area".into(), json!("South"));
    m.renamed_clashing_parameters();
    for (params, value) in [(&m.coordinates.survey_params, "North"), (&m.coordinates.base_params, "South")] {
        assert_eq!(params.get("Custom Area"), Some(&json!(value)));
        assert_eq!(params.len(), 1);
    }
}

/// Joined only to one another, the walls that bound rooms would close loops that are open in what we saved.
#[test]
fn a_wall_that_bounds_no_room_still_shapes_the_walls_it_meets() {
    const BOUNDING: Id = 100_008;
    let mut v = saved("building");
    // Two walls that meet at a corner, each drawn on its inner face: joined, they end past the point they are drawn to.
    for id in ["100008", "100009"] {
        element(&mut v, id)["location"] = json!("interior-finish");
    }
    element(&mut v, "100009")["room_bounding"] = json!(false);
    let (m, _) = Model::read(&v.to_string()).unwrap();
    let level = m.wall(BOUNDING).unwrap().level;
    let index = walls::Index::new(&m);
    let alone = |w: &Wall| m.room_bounding(w, level);
    assert_ne!(walls::centre_line_filtered(&m, BOUNDING, None, &alone), walls::centre_line(&m, BOUNDING));
    assert_ne!(walls::outline_filtered(&m, BOUNDING, None, &alone), walls::outline(&m, BOUNDING));

    for rooms in [false, true] {
        let ids: Vec<Id> = m.bounding_walls(&level, rooms).collect();
        assert!(ids.contains(&BOUNDING) && ids.contains(&100_009) != rooms, "{ids:?}");
        let faces: Vec<_> =
            ids.iter().flat_map(|id| geom::ring_edges(&walls::outline_in(&m, *id, Some(&index))).collect::<Vec<_>>()).collect();
        assert_eq!(m.face_lines_in(level, Some(&index), rooms), faces);
        let centres: Vec<_> = ids
            .iter()
            .flat_map(|id| walls::centre_line_in(&m, *id, Some(&index)).windows(2).map(|s| (s[0], s[1])).collect::<Vec<_>>())
            .collect();
        // The rooms' lines go on with the separation lines.
        let lines = if rooms { m.bounding_lines(level) } else { m.wall_lines(level) };
        assert_eq!(lines.get(..centres.len()), Some(centres.as_slice()));
    }
}
