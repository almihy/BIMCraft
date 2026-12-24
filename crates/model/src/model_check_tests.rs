//! `Model::check` over what our engines saved: held, warned of, never refused.

use std::path::PathBuf;

use flate2::read::GzDecoder;
use serde_json::{Value, json};

use crate::model::Model;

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
    m.review().iter().filter(|w| w.rule == rule).count()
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
            "a title block that defines an automatic field",
            "documents",
            |v| {
                let fields = v["title_blocks"]["Fixture title"]["fields"].as_array_mut().unwrap();
                fields.push(json!({"key": "SHEET_NUMBER", "scope": "project"}));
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
        if let Some(rule) = rule {
            let before = opens(kind, whole, rule);
            assert!(said > before, "{what}: no warning of `{rule}` ({said}, {before} before)");
        }
    }
}

#[test]
fn the_two_points_hold_the_projects_parameters_alone() {
    let mut m = Model::new("Points");
    m.coordinates.survey_params.insert("Benchmark".into(), json!("BM 1"));
    let e = m.check().unwrap_err();
    assert!(e.contains("Survey Point") && e.contains("`Benchmark`"), "{e}");
    m.coordinates.survey_params.clear();
    // A phase is a value of its own, as an element's is.
    m.coordinates.base_params.insert(crate::phasing::CREATED.into(), json!(m.phases[0]));
    assert_eq!(m.check(), Ok(()));
}

#[test]
fn a_parameter_renamed_on_opening_takes_the_points_values_with_it() {
    let mut m = Model::new("Points");
    let area = json!({"kind": "text", "categories": ["wall", "surveypoint"]});
    m.parameters.insert("Area".into(), serde_json::from_value(area).unwrap());
    m.coordinates.survey_params.insert("Area".into(), json!("North"));
    m.renamed_clashing_parameters();
    assert_eq!(m.coordinates.survey_params.get("Custom Area"), Some(&json!("North")));
    assert_eq!(m.coordinates.survey_params.len(), 1);
}
