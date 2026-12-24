//! The survey point and the project base point of a project of ours from before, which were elements: their places, their pins
//! and their values go to `coordinates`, what they read to the georeference, and their GUIDs to the library entries they go by
//! now. The georeference was the points' copy; it is where their numbers are kept from here on. Heights printed then were the
//! internal ones, and stay so.

use std::collections::BTreeSet;

use serde_json::{Map, Value, json};

use super::{Said, guid_in};
use crate::coordinates::{NONE, Origin, Point};
use crate::ids::{FIRST_ID, Guid, Id};
use crate::library::{Kind, LAST_ID};
use crate::model::{Element, Georeference, Model};

/// The two points of a project's text, and their pins, made its coordinates. It does nothing to a project without them.
pub fn from_ours(v: &mut Value, said: &mut Said) {
    let survey = taken(v, Point::Survey, said);
    let base = taken(v, Point::Base, said);
    if survey.is_some() || base.is_some() {
        let mut co = Map::new();
        georeference(v, survey.as_ref(), base.as_ref());
        for (point, was, place, params, pinned) in [
            (Point::Base, &base, "base", "base_params", "base_pinned"),
            (Point::Survey, &survey, "survey", "survey_params", "survey_pinned"),
        ] {
            let Some(was) = was else { continue };
            co.insert(place.into(), json!(at(was)));
            if let Some(values) = was.get("params").filter(|p| p.as_object().is_some_and(|p| !p.is_empty())) {
                co.insert(params.into(), values.clone());
            }
            let Some(guid) = guid_in(was) else { continue };
            if unpinned(v, guid) {
                co.insert(pinned.into(), json!(true));
            }
            unnamed_in_views(v, guid, point.subcategory());
            entry(v, point, guid);
        }
        if let Some(clipped) = survey.as_ref().and_then(|s| s.get("clipped")) {
            co.insert("clipped".into(), clipped.clone());
        }
        if let Some(o) = v.as_object_mut() {
            o.insert("coordinates".into(), Value::Object(co));
        }
    }
    // A site that is the internal coordinates as they are, and names no map, is none.
    let site = v.get("georeference").and_then(|g| serde_json::from_value::<Georeference>(g.clone()).ok());
    if site.is_some_and(|g| g == NONE)
        && let Some(o) = v.as_object_mut()
    {
        o.remove("georeference");
    }
}

/// `point`'s element taken out of the project's: the first, should there be more.
fn taken(v: &mut Value, point: Point, said: &mut Said) -> Option<Value> {
    let elements = v.get_mut("elements")?.as_object_mut()?;
    let category = Some(point.subcategory());
    let of: Vec<String> =
        elements.iter().filter(|(_, e)| e.get("category").and_then(Value::as_str) == category).map(|(id, _)| id.clone()).collect();
    if of.len() > 1 {
        said.notes.push(format!("the project had {} of the {}; it keeps the first", of.len(), point.name()));
    }
    let mut points = of.iter().filter_map(|id| elements.remove(id));
    let first = points.next();
    points.for_each(drop);
    first
}

fn number(of: &Value, key: &str) -> f64 {
    of.get(key).and_then(Value::as_f64).unwrap_or(0.0)
}

/// Where a point was, internal mm.
fn at(point: &Value) -> [f64; 3] {
    let plan = |i: usize| point.pointer(&format!("/at/{i}")).and_then(Value::as_f64).unwrap_or(0.0);
    [plan(0), plan(1), number(point, "elevation")]
}

/// The georeference's numbers worked out from the points: turned as the base point said, and the survey point reads what it
/// read. Its scale and the map's names stay.
fn georeference(v: &mut Value, survey: Option<&Value>, base: Option<&Value>) {
    let mut site = v.get("georeference").and_then(Value::as_object).cloned().unwrap_or_default();
    let scale = site.get("scale").and_then(Value::as_f64).filter(|k| *k > 0.0).unwrap_or(1.0);
    let angle = base.map_or(0.0, |b| number(b, "angle"));
    let (sin, cos) = angle.to_radians().sin_cos();
    let [x, y, z] = survey.map_or([0.0; 3], at);
    let reads = |key: &str| survey.map_or(0.0, |s| number(s, key));
    for (key, n) in [
        ("eastings", reads("east") - scale * (x * cos - y * sin)),
        ("northings", reads("north") - scale * (x * sin + y * cos)),
        ("height", reads("height") - z),
        ("rotation", angle),
        ("scale", scale),
    ] {
        // `+ 0.0`: no `-0` in files.
        site.insert(key.into(), json!(n + 0.0));
    }
    if let Some(o) = v.as_object_mut() {
        o.insert("georeference".into(), Value::Object(site));
    }
}

/// The pin of `guid` let go, which only an element has: whether there was one.
fn unpinned(v: &mut Value, guid: Guid) -> bool {
    let Some(Value::Array(pinned)) = v.get_mut("pinned") else { return false };
    let before = pinned.len();
    pinned.retain(|p| p.as_str().and_then(Guid::parse) != Some(guid));
    pinned.len() < before
}

/// What each view says of point `guid` alone taken out, as a view overrides elements only. One that shows the points of its
/// kind (`subcategory`) but not this one hides them: there is one of each.
fn unnamed_in_views(v: &mut Value, guid: Guid, subcategory: &str) {
    let Some(Value::Object(elements)) = v.get_mut("elements") else { return };
    for graphics in elements.values_mut().filter_map(|e| e.get_mut("graphics")) {
        let Some(Value::Object(over)) = graphics.get_mut("elements") else { continue };
        let named: Vec<String> = over.keys().filter(|k| Guid::parse(k) == Some(guid)).cloned().collect();
        let mut hidden = false;
        for key in named {
            hidden |= over.remove(&key).is_some_and(|o| o.get("hidden") == Some(&Value::Bool(true)));
        }
        let shown = graphics.get_mut("categories").and_then(|c| c.get_mut(subcategory)).and_then(Value::as_object_mut);
        if hidden && let Some(o) = shown {
            o.insert("hidden".into(), json!(true));
        }
    }
}

/// `point`'s entry in the library, with the GUID the element had. Its id is the library's next, below what it holds.
fn entry(v: &mut Value, point: Point, guid: Guid) {
    let mut held = BTreeSet::new();
    ids(v, &mut held);
    let keys = |of: &str| -> Vec<Id> {
        v.get(of).and_then(Value::as_object).into_iter().flat_map(|o| o.keys()).filter_map(|k| k.parse().ok()).collect()
    };
    let library = keys("library");
    let top = library.iter().min().copied().unwrap_or(LAST_ID + 1).min(LAST_ID + 1);
    held.extend(library);
    held.extend(keys("elements"));
    let Some(id) = (FIRST_ID..top).rev().find(|id| !held.contains(id)) else { return };
    let Some(o) = v.as_object_mut() else { return };
    if let Some(library) = o.entry("library").or_insert_with(|| json!({})).as_object_mut() {
        library.insert(id.to_string(), json!({"kind": Kind::CoordinatePoint.to_string(), "name": point.name(), "guid": guid}));
    }
}

/// Every `id` in `v`: those its parts hold.
fn ids(v: &Value, out: &mut BTreeSet<Id>) {
    match v {
        Value::Object(o) => {
            out.extend(o.get("id").and_then(Value::as_u64));
            o.values().for_each(|x| ids(x, out));
        }
        Value::Array(a) => a.iter().for_each(|x| ids(x, out)),
        _ => {}
    }
}

/// Spot elevations and levels print the height from the Project Base Point unless they say otherwise, and ours printed the
/// internal one: where the two differ, those the project has say so. One made after reads from the base point.
pub fn heights_from_internal(m: &mut Model) {
    if m.coordinates.base[2] == 0.0 {
        return;
    }
    let from_internal = |e: &mut Element| match e {
        Element::Spot(sp) => sp.origin = Origin::Internal,
        Element::Level(l) => l.elevation_base = Origin::Internal,
        _ => {}
    };
    let read: Vec<Id> = m.elements.iter().filter(|(_, e)| matches!(e, Element::Spot(_) | Element::Level(_))).map(|(id, _)| *id).collect();
    for id in read {
        if let Some(e) = m.elements.get_mut(id) {
            from_internal(e);
        }
    }
    m.detail_groups.values_mut().flat_map(|g| g.members.iter_mut()).for_each(|x| from_internal(&mut x.element));
}

#[cfg(test)]
mod tests {
    use super::super::tests::text;
    use super::*;
    use crate::geom::P2;
    use crate::masterplan::{PropertyLine, check_property_line};
    use crate::model::Spot;
    use crate::units::Units;

    fn near(a: [f64; 3], b: [f64; 3]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6)
    }

    /// What the project's text `v` says of its points and its site, in a project.
    fn read(v: &Value) -> Model {
        let mut m = Model::new("Points");
        m.coordinates = serde_json::from_value(v["coordinates"].clone()).unwrap();
        m.georeference = v.get("georeference").map(|g| serde_json::from_value(g.clone()).unwrap());
        m
    }

    #[test]
    fn a_property_line_of_two_numbers_reads() {
        let line = |points: Value| serde_json::from_value::<PropertyLine>(json!({"level": Guid::seeded(1, 1), "points": points}));
        assert_eq!(line(json!([[0, 0], [1, 0, 0.5]])).unwrap().points, [[0.0, 0.0, 0.0], [1.0, 0.0, 0.5]]);
        for bad in [json!([[0]]), json!([[0, 0, 0, 0]])] {
            assert!(line(bad).unwrap_err().to_string().contains("[x, y] or [x, y, bulge]"));
        }
        // One with no name is a property line too.
        let plot = line(json!([[0, 0], [1000, 0], [0, 1000]])).unwrap();
        assert_eq!((plot.name.as_str(), check_property_line("it", &plot)), ("", Ok(())));
    }

    #[test]
    fn old_base_points_become_coordinates_and_read_the_same() {
        let (survey, base) = (Guid::seeded(1, 1), Guid::seeded(1, 2));
        let old = json!({
            "georeference": {"crs": "EPSG:32632", "eastings": 1.0, "northings": 2.0, "height": 3.0, "rotation": 4.0, "scale": 0.9996},
            "elements": {
                "100000": {"category": "surveypoint", "guid": survey, "at": [-5000.0, 7000.0], "elevation": 250.0,
                    "east": 500_000_000.0, "north": 400_000_000.0, "height": 120_000.0, "clipped": false, "params": {"Benchmark": "A"}},
                "100001": {"category": "projectbasepoint", "guid": base, "at": [1000.0, 2000.0], "elevation": 500.0, "angle": 30.0},
            },
            "library": {"999990": {"kind": "material", "name": "Brick", "guid": Guid::seeded(1, 3)}},
            // A part right below the library's entries.
            "types": {"wall": {"Brick": {"layers": [{"id": 999_989}]}}},
        });
        // Where a place was in shared coordinates: from the survey point, turned by the base point's angle.
        let today = |p: P2, z: f64| {
            let (sin, cos) = 30f64.to_radians().sin_cos();
            let d = p - P2(-5000.0, 7000.0);
            [500_000_000.0 + d.0 * cos - d.1 * sin, 400_000_000.0 + d.0 * sin + d.1 * cos, 120_000.0 + (z - 250.0)]
        };
        let places = [(P2(-5000.0, 7000.0), 250.0), (P2(0.0, 0.0), 0.0), (P2(31_000.0, -12_500.0), 6200.0)];

        let mut v = old.clone();
        let mut said = Said::default();
        from_ours(&mut v, &mut said);
        assert_eq!(said, Said::default());
        assert_eq!(v["elements"], json!({}));
        let m = read(&v);
        let co = &m.coordinates;
        assert_eq!((co.base, co.survey, co.clipped), ([1000.0, 2000.0, 500.0], [-5000.0, 7000.0, 250.0], false));
        assert_eq!((co.survey_params.get("Benchmark"), co.base_params.len()), (Some(&json!("A")), 0));
        assert_eq!((co.survey_pinned, co.base_pinned), (false, false));
        let g = m.site();
        assert_eq!((g.crs.as_str(), g.rotation, g.scale), ("EPSG:32632", 30.0, 0.9996));
        for (p, z) in places {
            assert!(near(m.shared(p, z), today(p, z)), "{p:?}: {:?}, {:?} then", m.shared(p, z), today(p, z));
        }
        // On the map, with its scale, the survey point reads the same.
        assert!(near(g.to_shared(co.survey), [500_000_000.0, 400_000_000.0, 120_000.0]));
        // They go by their entries now, each on an id nothing had.
        assert_eq!(v["library"]["999988"], json!({"kind": "coordinate-point", "name": "Project Base Point", "guid": base}));
        assert_eq!(v["library"]["999987"], json!({"kind": "coordinate-point", "name": "Survey Point", "guid": survey}));

        // Without a georeference the scale is 1, and every place reads the same on the map too.
        let mut v = old.clone();
        v.as_object_mut().unwrap().remove("georeference");
        from_ours(&mut v, &mut said);
        let m = read(&v);
        for (p, z) in places {
            assert!(near(m.shared(p, z), today(p, z)));
            assert!(near(m.site().to_shared([p.0, p.1, z]), today(p, z)));
        }

        // Points at the origin that say nothing make no site, and a project without them is left as it is.
        let mut v = json!({"elements": {"100000": {"category": "surveypoint", "guid": survey, "at": [0.0, 0.0]}}});
        from_ours(&mut v, &mut said);
        assert_eq!((v.get("georeference"), read(&v).coordinates.clipped), (None, true));
        let none = json!({"georeference": old["georeference"], "elements": {}});
        let mut v = none.clone();
        from_ours(&mut v, &mut said);
        assert_eq!(v, none);
    }

    #[test]
    fn a_pinned_survey_point_stays_pinned() {
        let mut v: Value = serde_json::from_str(&text("ours-33-site.bimcraft.gz")).unwrap();
        let point = v["elements"].as_object().unwrap().values().find(|e| e["category"] == "surveypoint").unwrap();
        let guid = guid_in(point).unwrap();
        v["pinned"].as_array_mut().unwrap().push(json!(guid));
        let others = v["pinned"].as_array().unwrap().len() - 1;
        let (m, _) = Model::read(&v.to_string()).unwrap();
        assert_eq!((m.coordinates.survey_pinned, m.coordinates.base_pinned), (true, false));
        assert!(!m.pinned.contains(&guid));
        assert_eq!(m.pinned.len(), others);
        assert_eq!(m.library.guid(&Kind::CoordinatePoint, Point::Survey.name()), Some(guid));
    }

    #[test]
    fn a_view_that_hides_the_survey_point_hides_it_still() {
        let guid = Guid::seeded(1, 1);
        let wall = Guid::seeded(1, 2).to_string();
        let hidden = json!({"hidden": true});
        let view = |shown: bool| {
            let categories = if shown { json!({"surveypoint": {"shown": true}}) } else { json!({}) };
            json!({"category": "level", "graphics": {"categories": categories, "elements": {guid.to_string(): hidden, wall.clone(): hidden}}})
        };
        let mut v = json!({"elements": {
            "100000": view(true),
            "100001": view(false),
            "100002": {"category": "surveypoint", "guid": guid, "at": [0.0, 0.0]},
        }});
        from_ours(&mut v, &mut Said::default());
        let graphics = |id: &str| v["elements"][id]["graphics"].clone();
        let left = json!({wall: hidden});
        assert_eq!(graphics("100000"), json!({"categories": {"surveypoint": {"shown": true, "hidden": true}}, "elements": left}));
        assert_eq!(graphics("100001"), json!({"categories": {}, "elements": left}));
    }

    /// A height as a spot elevation prints it, signed.
    fn signed(units: Units, z: f64) -> String {
        let shown = units.length(z);
        match shown.strip_prefix('-') {
            Some(_) => shown,
            None if units.length(0.0) == shown => format!("±{shown}"),
            None => format!("+{shown}"),
        }
    }

    #[test]
    fn spots_and_level_heads_of_a_saved_project_print_what_they_did() {
        let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../core/tests/baseline/figures-extra.json");
        let figures: Value = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
        let heights = figures["heights"].as_object().unwrap();
        let of = |kind: &str| {
            for (name, was) in heights.iter().filter(|(name, _)| name.ends_with(kind)) {
                let mut v: Value = serde_json::from_str(&text(&format!("{name}.bimcraft.gz"))).unwrap();
                // The base point 500 up: the project's own, or one it is given.
                let elements = v["elements"].as_object_mut().unwrap();
                let own = elements.iter().find(|(_, e)| e["category"] == "projectbasepoint").map(|(id, _)| id.clone());
                let given = json!({"category": "projectbasepoint", "guid": Guid::seeded(1, 1), "at": [0.0, 0.0]});
                elements.entry(own.unwrap_or("199999".into())).or_insert(given)["elevation"] = json!(500.0);
                let (mut m, _) = Model::read(&v.to_string()).unwrap();
                assert_eq!(m.coordinates.base[2], 500.0, "{name}");
                let mut spot = None;
                for (guid, text) in was.as_object().unwrap() {
                    let prints = match m.elements.get(Guid::parse(guid).unwrap()) {
                        Some(Element::Level(l)) => m.units.length(m.level_shown(l)),
                        Some(Element::Spot(sp)) if sp.slope => {
                            format!("{}%", (m.spot_slope(sp).unwrap().0 * 100.0).round() / 100.0)
                        }
                        Some(Element::Spot(sp)) => {
                            spot = Some(sp.clone());
                            signed(m.units, m.spot_reads(sp).unwrap())
                        }
                        other => panic!("{name} {guid}: {other:?}"),
                    };
                    assert_eq!(prints, text.as_str().unwrap(), "{name} {guid}");
                }
                assert_eq!(spot.is_some(), kind == "documents", "{name}");
                // One made now reads from the base point.
                if let Some(old) = spot {
                    let new = Spot { host: old.host, ..Spot::new(old.view, old.at) };
                    let new = m.insert(Element::Spot(new));
                    match m.elements.get(new) {
                        Some(Element::Spot(new)) => {
                            assert!((m.spot_reads(&old).unwrap() - m.spot_reads(new).unwrap() - 500.0).abs() < 1e-6, "{name}");
                        }
                        other => panic!("{other:?}"),
                    }
                }
            }
        };
        // A conversion is known by its thread, so each kind has one of its own.
        std::thread::scope(|s| {
            for kind in ["building", "documents", "services", "site"] {
                s.spawn(move || of(kind));
            }
        });
    }
}
