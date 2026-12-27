//! A project from before brought to today's shape, whole and once: whose it is (`lineage.rs`), then three stages.
//! [`raw`] changes the old shapes in the text, where the reader would otherwise leave out what it doesn't know (families:
//! `family.rs`, with the shape and the builder they had in `before/`; the survey and base points: `ground.rs`); [`steps`] runs
//! our own steps on the model read of it; [`settle`] does what needs the names and the elements in place. None touches a project
//! that says its lineage. What they make has GUIDs worked out from what it is made of, so two copies converted apart agree.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::ids::{Guid, Id};
use crate::library::{Kind, stable_guid};
use crate::massing;
use crate::model::{Element, LEAF_FORMAT, Model, PARKING_FORMAT};

pub(crate) mod before;
pub mod family;
pub mod ground;
pub mod lineage;

pub use lineage::{LINEAGE, Line, MERGED_FORMAT, MERGED_FROM, Origin, holds, origin, origin_of_entries, refuse};

/// What a conversion says of itself, and what its raw stage leaves for the later ones.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Said {
    pub notes: Vec<String>,
    pub parked: Parked,
}

/// What reading a project says of it, beside the model.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Read {
    /// What this version doesn't know of it, left out: where it was, as a JSON pointer into the file, and its JSON.
    pub left_out: Vec<(String, String)>,
    /// What bringing it up to date did that a person may want to know, in words.
    pub notes: Vec<String>,
}

impl Read {
    /// Where each thing left out was.
    pub fn pointers(self) -> Vec<String> {
        self.left_out.into_iter().map(|(at, _)| at).collect()
    }
}

/// What only the text shows, for [`steps`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Parked {
    /// The doors and windows that don't say which side their To Room is on.
    pub sides: Vec<Guid>,
    /// The car parks whose laid-out blob (`layout`) was taken out: they are laid out again as elements.
    pub car_parks: Vec<Guid>,
    /// The floors that were building pads, by their keys in the file: they excavate the ground they lie in.
    pub pads: Vec<String>,
}

/// The old shapes in a project's text changed to today's, before anything is left out of it or read.
pub fn raw(v: &mut Value, o: &Origin) -> Result<Said, String> {
    let mut said = Said::default();
    if o.line == Line::Merged {
        return Ok(said);
    }
    said.parked.sides = with_no_side(v);
    if o.format < 4 {
        crate::model::pens_from_pixels(v);
    }
    if o.line == Line::Upstream {
        names(v);
        return Ok(said);
    }
    said.parked.pads = crate::ground::pads_to_floors(v);
    said.parked.car_parks = layouts_taken_out(v);
    families(v, &mut said);
    ground::from_ours(v, &mut said);
    Ok(said)
}

/// Our own steps, on the model read of a file, each by what it finds or by the number the file is ours from. They come after
/// [`Model::migrate`], which holds the steps up to 17 that both sides share.
pub fn steps(m: &mut Model, o: &Origin, said: &Said) {
    if o.line == Line::Merged {
        return;
    }
    // A door's or window's From Room and To Room are kept on it (`to_room_side`). One that doesn't say had them from the side it
    // swings to or faces, as they are given it here, once. A file from before GUIDs can't name its doors, and none of them says.
    let sides: BTreeSet<Guid> = said.parked.sides.iter().copied().collect();
    let openings: Vec<Id> = m
        .elements
        .with_guids()
        .filter(|(_, g, e)| matches!(e, Element::Door(_) | Element::Window(_)) && (o.ours_from < 1 || sides.contains(g)))
        .map(|(id, _, _)| id)
        .collect();
    for id in openings {
        if let Some(Element::Door(d) | Element::Window(d)) = m.elements.get_mut(id) {
            d.to_room_side = d.swing_side();
        }
    }
    // BIMCraft's own families have been through its Family Editor, which says for itself what a plan draws of a leaf.
    if o.line != Line::Upstream {
        // Up to 21: a swinging door family's leaf shut in its opening is drawn in no plan, and its open leaf is a panel as
        // thick as the leaf, with its swing, at every detail level, as Revit's door families draw them.
        if o.ours_from < LEAF_FORMAT {
            for f in m.families.values_mut() {
                f.leaves_drawn_open();
            }
        }
        // Of any format: the parts fixed to a swinging door's leaf (kick plates, levers, roses) that say nothing of their views
        // go with the leaf hidden in plan, as in Revit ([`crate::family::Family::parts_hidden_with_leaves`]). It says so only
        // where nothing was said, so a form a person set is kept.
        for f in m.families.values_mut() {
            f.parts_hidden_with_leaves();
        }
    }
    // The masterplan's areas are sub-divisions of the toposolid under them, its trees and furniture families' components on the
    // ground; its ramps are Ramps, and its parking stalls and bands' bays Parking Spaces.
    crate::ground::convert(m);
    let families = m.families.clone();
    crate::carpark::convert(m);
    // Up to 26 every car park is laid out again as elements of its own. Of a later number only one that still held its blob is:
    // the others' bays are elements already, and a person may have moved them.
    if o.ours_from < PARKING_FORMAT {
        crate::carpark::run_all(m);
    } else {
        for park in &said.parked.car_parks {
            if let Some(id) = m.elements.id(*park) {
                crate::carpark::run_now(m, id);
            }
        }
    }
    if m.families != families {
        m.sync_library_stable();
    }
    crate::ground::excavate_with_pads(m, &said.parked.pads);
}

/// What needs the names in place and every element made. Gives what the conversion has to say, all of it.
pub fn settle(m: &mut Model, o: &Origin, said: Said) -> Vec<String> {
    match o.line {
        Line::Merged => {}
        Line::Upstream => crate::walls::keep_upstream_order(m),
        Line::Shared | Line::Ours => {
            own_scales(m);
            eaves_on_tops(m);
            ground::heights_from_internal(m);
        }
    }
    said.notes
}

/// Each viewport at another scale than its view's keeps it (`follow_scale`): a viewport of ours never took its view's scale as
/// that changed, so the drawings on a sheet stay the size they were issued at.
fn own_scales(m: &mut Model) {
    let own: Vec<Id> = m
        .elements
        .iter()
        .filter(|(_, e)| matches!(e, Element::Viewport(vp) if vp.scale != crate::graphics::scale_of(m, vp.view)))
        .map(|(id, _)| *id)
        .collect();
    for id in own {
        if let Some(Element::Viewport(vp)) = m.elements.get_mut(id) {
            vp.follow_scale = false;
        }
    }
}

/// Each roof made on a mass by face with an overhang says that the mass's top is its eaves: ours, as both before the two parted,
/// laid its outline on the top itself, where one made now lies its overhang past it. So Update by Face leaves it where it is.
fn eaves_on_tops(m: &mut Model) {
    let of: Vec<Id> = m
        .elements
        .iter()
        .filter(|(_, e)| matches!(e, Element::Roof(r) if r.overhang != 0.0 && r.params.contains_key(massing::FACE)))
        .map(|(id, _)| *id)
        .collect();
    for id in of {
        if let Some(Element::Roof(r)) = m.elements.get_mut(id)
            && let Some(mark) = r.params.get_mut(massing::FACE).and_then(Value::as_object_mut)
        {
            mark.insert(massing::EAVES.into(), Value::Bool(true));
        }
    }
}

/// The GUID an element's text gives it.
fn guid_in(e: &Value) -> Option<Guid> {
    Guid::parse(e.get("guid")?.as_str()?).filter(|g| g.pending().is_none())
}

/// What seeds the GUIDs of what is made of the thing whose GUID is `g`: its two halves, one over the other.
pub(crate) fn seed_of(g: Guid) -> u64 {
    let n = g.as_u128();
    (n >> 64) as u64 ^ n as u64
}

/// The doors and windows with no `to_room_side`.
fn with_no_side(v: &Value) -> Vec<Guid> {
    let elements = v.get("elements").and_then(Value::as_object).into_iter().flat_map(|es| es.values());
    elements
        .filter(|e| matches!(e.get("category").and_then(Value::as_str), Some("door" | "window")) && e.get("to_room_side").is_none())
        .filter_map(guid_in)
        .collect()
}

/// The laid-out blob of each car park taken out: which they were.
fn layouts_taken_out(v: &mut Value) -> Vec<Guid> {
    let mut out = Vec::new();
    let Some(Value::Object(es)) = v.get_mut("elements") else { return out };
    for e in es.values_mut() {
        if e.get("category").and_then(Value::as_str) == Some("site")
            && e.as_object_mut().and_then(|o| o.remove("layout")).is_some()
            && let Some(g) = guid_in(e)
        {
            out.push(g);
        }
    }
    out
}

/// Each of a project's families in today's shape, its new parts' GUIDs seeded by its own, or by the one the project will make
/// of its name where the file gives it none.
fn families(v: &mut Value, said: &mut Said) {
    let uid = v.get("uid").and_then(Value::as_u64).unwrap_or(0);
    let entries = v.get("library").and_then(Value::as_object).into_iter().flat_map(|l| l.values());
    let guids: BTreeMap<String, Guid> = entries
        .filter(|e| e.get("kind").and_then(Value::as_str) == Some("family"))
        .filter_map(|e| Some((e.get("name")?.as_str()?.to_string(), guid_in(e)?)))
        .collect();
    let Some(Value::Object(fs)) = v.get_mut("families") else { return };
    for (name, f) in fs.iter_mut() {
        let guid = guids.get(name).copied().unwrap_or_else(|| stable_guid(uid, Some(&Kind::Family), name));
        let notes = family::from_ours(f, seed_of(guid));
        said.notes.extend(notes.into_iter().map(|n| format!("family `{name}`: {n}")));
    }
}

/// BIMCraft's name for the families of site furniture, which is the masterplan's elements' in ours.
const SITE: &str = "site";
/// And ours for those families.
const SITE_COMPONENT: &str = "sitecomponent";

/// BIMCraft's category `site` by our name for it, wherever a project names a category: its families', its views' and its
/// templates' graphics, its object styles, its view filters and its parameters.
fn names(v: &mut Value) {
    if let Some(Value::Object(fs)) = v.get_mut("families") {
        fs.values_mut().for_each(family_category);
    }
    for of in ["elements", "view_templates"] {
        let Some(Value::Object(all)) = v.get_mut(of) else { continue };
        for e in all.values_mut() {
            if let Some(categories) = e.pointer_mut("/graphics/categories") {
                key_renamed(categories);
            }
        }
    }
    if let Some(styles) = v.get_mut("object_styles") {
        key_renamed(styles);
    }
    for of in ["view_filters", "parameters"] {
        let Some(Value::Object(all)) = v.get_mut(of) else { continue };
        for x in all.values_mut() {
            let Some(Value::Array(categories)) = x.get_mut("categories") else { continue };
            for c in categories.iter_mut().filter(|c| c.as_str() == Some(SITE)) {
                *c = SITE_COMPONENT.into();
            }
        }
    }
}

/// A family's category, and that of each family nested in it.
fn family_category(f: &mut Value) {
    let Some(f) = f.as_object_mut() else { return };
    if let Some(c) = f.get_mut("category").filter(|c| c.as_str() == Some(SITE)) {
        *c = SITE_COMPONENT.into();
    }
    if let Some(Value::Array(nested)) = f.get_mut("nested") {
        nested.iter_mut().filter_map(|n| n.get_mut("family")).for_each(family_category);
    }
}

fn key_renamed(of: &mut Value) {
    if let Some(o) = of.as_object_mut()
        && let Some(x) = o.remove(SITE)
    {
        o.insert(SITE_COMPONENT.into(), x);
    }
}

thread_local! {
    /// How many conversions hold [`Converting`] on this thread.
    static CONVERTING: Cell<u32> = const { Cell::new(0) };
}

/// Held while a conversion runs: what it makes takes a GUID worked out from what it is made of, never a new one.
pub(crate) struct Converting(());

impl Converting {
    pub(crate) fn new() -> Converting {
        CONVERTING.set(CONVERTING.get() + 1);
        Converting(())
    }
}

impl Drop for Converting {
    fn drop(&mut self) {
        CONVERTING.set(CONVERTING.get().saturating_sub(1));
    }
}

/// Whether a conversion runs on this thread.
pub(crate) fn converting() -> bool {
    CONVERTING.get() > 0
}

#[cfg(test)]
mod tests {
    use std::io::Read;
    use std::path::PathBuf;

    use flate2::read::GzDecoder;
    use serde_json::json;

    use super::*;
    use crate::geom::P2;
    use crate::model::{Roof, Viewport};

    fn saved() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../core/tests/baseline/saved")
    }

    /// The text of saved project `file`.
    pub(super) fn text(file: &str) -> String {
        let mut out = String::new();
        GzDecoder::new(std::fs::File::open(saved().join(file)).unwrap()).read_to_string(&mut out).unwrap();
        out
    }

    fn told(v: &Value) -> (Line, u32, u32) {
        let o = lineage::told(v).unwrap();
        (o.line, o.ours_from, o.up_from)
    }

    #[test]
    fn each_fixture_is_told_apart() {
        let mut files: Vec<String> = std::fs::read_dir(saved())
            .unwrap()
            .map(|f| f.unwrap().file_name().into_string().unwrap())
            .filter(|n| n.ends_with(".gz"))
            .collect();
        files.sort();
        assert_eq!(files.len(), 84);
        for file in files {
            let v: Value = serde_json::from_str(&text(&file)).unwrap();
            let name = file.split('.').next().unwrap();
            if name.ends_with("-kept") {
                // Entries say their number in `project`, each value the text of its JSON.
                assert!(v["project"].get("lineage").is_none(), "{file}");
                let format: Value = serde_json::from_str(v["project"]["format"].as_str().unwrap()).unwrap();
                assert_eq!(told(&json!({"format": format})), (Line::Ours, 33, 17), "{file}");
                continue;
            }
            // An engine of ours wrote the lowest number a project needed, so its name says the highest it may be.
            let format = u32::try_from(v["format"].as_u64().unwrap()).unwrap();
            let mut parts = name.split('-');
            match (parts.next().unwrap(), parts.next().unwrap().parse::<u32>()) {
                ("ours", Ok(engine)) => {
                    assert_eq!(told(&v), (Line::Ours, format, 17), "{file}");
                    assert!((18..=engine).contains(&format), "{file}: {format}");
                }
                ("upstream", Ok(17)) => assert_eq!(told(&v), (Line::Shared, 17, 17), "{file}"),
                ("upstream", Ok(release)) => assert_eq!(told(&v), (Line::Upstream, 18, release), "{file}"),
                _ => {
                    let want = match name {
                        "today-building" => 33,
                        "today-documents" => 29,
                        "today-families" => 26,
                        "today-families-odd" => 24,
                        "today-services" => 25,
                        "today-site" => 27,
                        _ => panic!("{file} is new here"),
                    };
                    assert_eq!(told(&v), (Line::Ours, want, 17), "{file}");
                }
            }
            // Only a release this build hasn't taken in is not opened.
            assert_eq!(origin(&v).is_err(), name.starts_with("upstream-22"), "{file}");
        }
    }

    #[test]
    fn a_merged_file_says_its_lineage_whatever_else_it_holds() {
        let v = json!({"lineage": LINEAGE, "format": MERGED_FORMAT, "upstream": 21, "coordinates": {}, "types": {"room": {}}});
        let merged = Origin { line: Line::Merged, format: MERGED_FORMAT, ours_from: MERGED_FORMAT, up_from: 21 };
        assert_eq!(origin(&v), Ok(merged));
        let mut same = v.clone();
        assert_eq!(raw(&mut same, &merged), Ok(Said::default()));
        assert_eq!(same, v, "nothing of it is converted");
        // One with none is from before.
        assert_eq!(origin(&json!({})).unwrap().line, Line::Shared);
        assert!(origin(&json!({"format": "18"})).unwrap_err().contains("whole number"));
    }

    #[test]
    fn upstreams_unreleased_numbers_are_refused() {
        let newer = |v: Value| {
            let e = origin(&v).unwrap_err();
            assert!(e.starts_with("it was saved by a newer BIMCraft"), "{v}: {e}");
        };
        for format in [23, 32] {
            newer(json!({"format": format, "families": {"Desk": {"planes": []}}}));
        }
        newer(json!({"format": 34}));
        newer(json!({"format": 90}));
        newer(json!({"format": 92, "lineage": LINEAGE}));
        newer(json!({"format": 91, "lineage": "other"}));
        newer(json!({"format": u64::MAX}));
        let e = origin(&json!({"format": 90, "lineage": LINEAGE})).unwrap_err();
        assert!(e.contains("a trial build of the merge wrote it"), "{e}");
    }

    #[test]
    fn an_upstream_file_past_this_slice_is_refused_and_says_what_it_holds() {
        for of in ["building", "documents", "own", "services", "site"] {
            let e = Model::read(&text(&format!("upstream-21-{of}.bimcraft.gz"))).unwrap_err();
            assert!(e.starts_with("it was saved by a newer version of BIMCraft than this build has taken in; it holds: "), "{of}: {e}");
            assert!(e.contains("curtain wall type"), "{of}: {e}");
            let e = Model::read(&text(&format!("upstream-22-{of}.bimcraft.gz"))).unwrap_err();
            assert!(e.starts_with("it was saved by a newer BIMCraft (file format 22;"), "{of}: {e}");
        }
        let own: Value = serde_json::from_str(&text("upstream-21-own.bimcraft.gz")).unwrap();
        let held = holds(&own, &origin(&own).unwrap());
        let marks =
            ["1 curtain wall changed by hand", "1 wall in a curtain wall's panel", "1 toposolid", "2 images", "1 ramp along a path"];
        for one in marks {
            assert!(held.iter().any(|h| h == one), "{one}: {held:?}");
        }

        // Each mark alone, on an element of the project's and on one in a group's type.
        let file = |v: Value| {
            let mut file = json!({"format": 21, "types": {"room": {}}});
            file.as_object_mut().unwrap().extend(v.as_object().unwrap().clone());
            holds(&file, &origin(&file).unwrap())
        };
        let marks = [
            (json!({"category": "wall", "curtain": {"grids": []}}), "1 curtain wall changed by hand"),
            (json!({"category": "wall", "panel_of": {"column": 0, "row": 1}}), "1 wall in a curtain wall's panel"),
            (json!({"category": "door", "cell": {"column": 0, "row": 1}}), "1 door in a curtain wall's panel"),
            (json!({"category": "window", "cell": {"column": 0, "row": 1}}), "1 window in a curtain wall's panel"),
            (json!({"category": "toposolid"}), "1 toposolid"),
            (json!({"category": "image", "picture": "Plan"}), "1 image"),
            (json!({"category": "ramp", "path": [{"to": [0, 0], "slope": 8}]}), "1 ramp along a path"),
            (json!({"category": "scopebox"}), "1 `scopebox` element"),
        ];
        for (e, says) in marks {
            assert_eq!(file(json!({"elements": {"100000": e}})), [says]);
            for groups in ["detail_groups", "model_groups"] {
                assert_eq!(file(json!({groups: {"G": {"members": [{"element": e}]}}})), [says], "{groups}");
            }
        }
        assert_eq!(file(json!({"types": {"room": {}, "wall": {"Front": {"curtain": {"columns": {}}}}}})), ["1 curtain wall type"]);
        let library = json!({"library": {"999999": {"kind": "grid-type"}, "999998": {"kind": "grid-type"}, "999997": {"kind": "family"}}});
        assert_eq!(file(library), ["2 library entries of the kind `grid-type`"]);

        // What both know alike is no mark, nor is anything in a file of ours.
        let plain = json!({"elements": {
            "100000": {"category": "wall", "curtain": null, "panel_of": null},
            "100001": {"category": "door"},
            "100002": {"category": "ramp", "slope": 8},
        }});
        assert_eq!(file(plain), Vec::<String>::new());
        let ours = json!({"format": 30, "elements": {"100000": {"category": "toposolid"}}});
        assert_eq!(holds(&ours, &origin(&ours).unwrap()), Vec::<String>::new());

        assert_eq!(refuse(&[]), Ok(()));
        let many: Vec<String> = (1..=12).map(|n| format!("{n} things")).collect();
        let e = refuse(&many).unwrap_err();
        assert!(e.ends_with("9 things, 10 things and 2 more"), "{e}");
    }

    #[test]
    fn the_raw_stage_notes_what_only_the_text_shows() {
        let [door, window, old, new] = [1, 2, 3, 4].map(|n| Guid::seeded(7, n));
        let mut v = json!({"format": 26, "elements": {
            "100000": {"category": "door", "guid": door},
            "100001": {"category": "window", "guid": window, "to_room_side": "left"},
            "100002": {"category": "site", "kind": "car_park", "guid": old, "layout": {"bays": []}},
            "100003": {"category": "site", "kind": "car_park", "guid": new},
            "100004": {"category": "buildingpad", "guid": Guid::seeded(7, 5)},
        }});
        let o = origin(&v).unwrap();
        let said = raw(&mut v, &o).unwrap();
        assert_eq!(said.parked, Parked { sides: vec![door], car_parks: vec![old], pads: vec!["100004".into()] });
        assert_eq!(v["elements"]["100002"].get("layout"), None);
        assert_eq!(v["elements"]["100004"]["category"], "floor");
    }

    #[test]
    fn bimcrafts_site_families_go_by_our_name() {
        let hidden = json!({"visible": false});
        let mut v = json!({
            "format": 20,
            "coordinates": {},
            "families": {"Bench": {"category": "site", "nested": [{"name": "Leg", "family": {"category": "site"}}]}, "Desk": {"category": "furniture"}},
            "elements": {"100000": {"category": "level", "graphics": {"categories": {"site": hidden, "wall": hidden}}}},
            "view_templates": {"Plan": {"controls": [], "graphics": {"categories": {"site": hidden}}}},
            "object_styles": {"site": {"projection": 1, "cut": 1}},
            "view_filters": {"Outside": {"categories": ["site", "wall"]}},
            "parameters": {"Maker": {"categories": ["door", "site"]}},
        });
        let o = origin(&v).unwrap();
        assert_eq!(raw(&mut v, &o), Ok(Said::default()));
        assert_eq!(v["families"]["Bench"]["category"], "sitecomponent");
        assert_eq!(v["families"]["Bench"]["nested"][0]["family"]["category"], "sitecomponent");
        assert_eq!(v["families"]["Desk"]["category"], "furniture");
        assert_eq!(v["elements"]["100000"]["graphics"]["categories"], json!({"sitecomponent": hidden, "wall": hidden}));
        assert_eq!(v["view_templates"]["Plan"]["graphics"]["categories"], json!({"sitecomponent": hidden}));
        assert_eq!(v["object_styles"], json!({"sitecomponent": {"projection": 1, "cut": 1}}));
        assert_eq!(v["view_filters"]["Outside"]["categories"], json!(["sitecomponent", "wall"]));
        assert_eq!(v["parameters"]["Maker"]["categories"], json!(["door", "sitecomponent"]));
    }

    #[test]
    fn a_viewport_of_its_own_scale_keeps_it_when_its_view_changes() {
        let mut m = Model::new("Sheets");
        let view = m.guid(100000);
        match m.elements.get_mut(view) {
            Some(Element::Level(l)) => l.graphics.scale = Some(100.0),
            other => panic!("{other:?}"),
        }
        let mut placed = |scale: f64| {
            m.insert(Element::Viewport(Viewport { sheet: Guid::default(), view, at: P2(0.0, 0.0), scale, follow_scale: true }))
        };
        let (own, same) = (placed(50.0), placed(100.0));
        let follows = |m: &Model, id: Id| match m.elements.get(id) {
            Some(Element::Viewport(vp)) => vp.follow_scale,
            other => panic!("{other:?}"),
        };
        // `scale` gives a view's new scale to the viewports that follow it, and to no other.
        for line in [Line::Ours, Line::Shared] {
            let mut m = m.clone();
            settle(&mut m, &Origin { line, format: 17, ours_from: 17, up_from: 17 }, Said::default());
            assert_eq!((follows(&m, own), follows(&m, same)), (false, true), "{line:?}");
        }
        // BIMCraft's own said so itself.
        settle(&mut m, &Origin { line: Line::Upstream, format: 20, ours_from: 18, up_from: 20 }, Said::default());
        assert!(follows(&m, own));
    }

    /// The roof made on a mass by face in `m`: its id and it.
    fn by_face(m: &Model) -> (Id, Roof) {
        let mut found = m.elements.iter().filter_map(|(id, e)| match e {
            Element::Roof(r) if r.params.contains_key(massing::FACE) => Some((*id, r.clone())),
            _ => None,
        });
        let one = found.next().unwrap();
        assert!(found.next().is_none());
        one
    }

    /// Roof `id` as Update by Face makes it.
    fn updated(m: &Model, id: Id) -> Roof {
        let mut e = m.elements.get(id).unwrap().clone();
        let (mass, face) = massing::face_of(&e).unwrap();
        let Some(Element::Mass(ms)) = m.elements.get(mass) else { panic!("no mass {mass}") };
        massing::follow(&mut e, ms, m.elements.id(mass).unwrap(), face).unwrap();
        match e {
            Element::Roof(r) => r,
            other => panic!("{other:?}"),
        }
    }

    /// The mass roof `id` was made on given the outline `to`, and 1000 mm more height.
    fn grow(m: &mut Model, id: Id, to: &[P2]) {
        let (mass, _) = massing::face_of(m.elements.get(id).unwrap()).unwrap();
        match m.elements.get_mut(mass) {
            Some(Element::Mass(ms)) => (ms.boundary, ms.height) = (to.to_vec(), ms.height + 1000.0),
            other => panic!("{other:?}"),
        }
    }

    const GROWN: [P2; 4] = [P2(62_000.0, 0.0), P2(71_000.0, 0.0), P2(71_000.0, 8000.0), P2(62_000.0, 8000.0)];

    #[test]
    fn update_by_face_leaves_the_eaves_of_a_saved_roof_of_ours() {
        for file in ["upstream-17-building", "ours-18-building", "ours-33-building"] {
            let text = text(&format!("{file}.bimcraft.gz"));
            let v: Value = serde_json::from_str(&text).unwrap();
            let is = |e: &&Value| e["category"] == "roof" && e["params"].get(massing::FACE).is_some();
            let was = v["elements"].as_object().unwrap().values().find(is).unwrap();

            let (mut m, _) = Model::read(&text).unwrap();
            let (id, roof) = by_face(&m);
            assert_eq!(
                json!([roof.boundary, roof.overhang, roof.offset]),
                json!([was["boundary"], was["overhang"], was["offset"]]),
                "{file}"
            );
            assert_eq!(roof.overhang, 200.0, "{file}");
            assert_eq!(roof.params[massing::FACE], json!({"mass": was["params"][massing::FACE]["mass"], "face": "top", "eaves": true}));
            assert_eq!(updated(&m, id), roof, "{file}: the mass as it stood");

            // Saved and read again it says so still, once.
            let (again, left) = Model::read(&m.to_json().unwrap()).unwrap();
            assert_eq!((by_face(&again), left), ((id, roof.clone()), Vec::new()), "{file}");

            grow(&mut m, id, &GROWN);
            let now = updated(&m, id);
            assert_eq!((now.boundary.as_slice(), now.offset), (GROWN.as_slice(), roof.offset + 1000.0), "{file}: the mass grown");
            assert_eq!((now.overhang, &now.params), (roof.overhang, &roof.params), "{file}");
        }
    }

    #[test]
    fn a_roof_by_face_of_bimcrafts_own_or_of_today_keeps_its_overhang_past_the_mass() {
        let mut m = Model::new("Masses");
        let level = m.guid(100000);
        let top = [P2(62_000.0, 0.0), P2(68_000.0, 0.0), P2(68_000.0, 6000.0), P2(62_000.0, 6000.0)];
        let past = |ring: &[P2]| massing::roof_eaves(ring, 200.0).unwrap();
        let kind = m.types.roof.keys().next().unwrap().clone();
        let of = |v: Value| serde_json::from_value::<Element>(v).unwrap();
        let mass = m.insert(of(json!({"category": "mass", "level": level, "boundary": top, "height": 5000.0})));
        let mark = json!({"mass": m.guid(mass), "face": "top"});
        let id = m.insert(of(json!({"category": "roof", "type": kind, "level": level, "boundary": past(&top), "slope": 10.0,
            "overhang": 200.0, "offset": 5000.0, "params": {massing::FACE: mark}})));

        let today: Value = serde_json::from_str(&m.to_json().unwrap()).unwrap();
        let mut theirs = today.clone();
        let o = theirs.as_object_mut().unwrap();
        o.remove("lineage");
        o.remove("upstream");
        o.insert("format".into(), json!(20));
        o.entry("coordinates").or_insert_with(|| json!({}));
        for (v, line) in [(today, Line::Merged), (theirs, Line::Upstream)] {
            assert_eq!(origin(&v).unwrap().line, line);
            let (mut m, _) = Model::read(&v.to_string()).unwrap();
            let (same, roof) = by_face(&m);
            assert_eq!((same, &roof.params[massing::FACE]), (id, &mark), "{line:?}");
            assert_eq!(updated(&m, id), roof, "{line:?}");
            grow(&mut m, id, &GROWN);
            assert_eq!(updated(&m, id).boundary, past(&GROWN), "{line:?}");
        }
    }

    #[test]
    fn two_copies_converted_apart_agree() {
        let mut files: Vec<String> = std::fs::read_dir(saved())
            .unwrap()
            .map(|f| f.unwrap().file_name().into_string().unwrap())
            .filter(|n| n.starts_with("ours-") && n.ends_with(".bimcraft.gz"))
            .collect();
        files.sort();
        for of in ["ours-18-site", "ours-18-documents", "ours-18-building"] {
            assert!(files.contains(&format!("{of}.bimcraft.gz")), "{of}");
        }
        // A conversion is known by its thread, so each kind of project has one of its own.
        std::thread::scope(|s| {
            for kind in ["building", "documents", "services", "site"] {
                let of: Vec<&String> = files.iter().filter(|f| f.contains(kind)).collect();
                assert!(!of.is_empty(), "{kind}");
                s.spawn(move || {
                    for file in of {
                        let text = text(file);
                        // Both held at once: a drawing's file is packed once for all who hold it, whichever project packed it.
                        let copy = || Model::read(&text).unwrap().0;
                        let (one, other) = (copy(), copy());
                        let (one, other) = (one.to_json().unwrap(), other.to_json().unwrap());
                        let at = one.bytes().zip(other.bytes()).position(|(a, b)| a != b).unwrap_or(one.len().min(other.len()));
                        let near = |s: &str| {
                            let part = &s.as_bytes()[at.saturating_sub(200)..(at + 100).min(s.len())];
                            String::from_utf8_lossy(part).into_owned()
                        };
                        assert!(one == other, "{file}: {} in one, {} in the other", near(&one), near(&other));
                    }
                });
            }
        });
    }

    #[test]
    fn a_conversion_is_known_while_it_is_held() {
        assert!(!converting());
        let outer = Converting::new();
        drop(Converting::new());
        assert!(converting(), "one within another ends alone");
        drop(outer);
        assert!(!converting());
    }
}
