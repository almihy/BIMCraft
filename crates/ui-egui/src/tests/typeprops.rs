//! Type Properties, one look for every kind of type: Family and Type with Duplicate and Rename, the parameters in a table
//! under the bars of their groups, OK, Cancel and Apply; the same size for a wall's type, a family's, a text type and a filled
//! region type.

use super::*;

const CHAIR: &str = r#"family {"name": "Chair", "category": "furniture", "parameters": [{"name": "Seat", "kind": "length", "value": 450}], "types": {"Small": {}, "Large": {}}, "forms": [{"plane": "xy", "profile": [[-200, -200], [200, -200], [200, 200], [-200, 200]], "to": 450}]}
component {"family": "Chair", "type": "Small", "at": [2000, 2000]}
text {"text": "Note", "at": [5000, 3000]}
filled_region {"sketch": [[[1000,4000],[2000,4000]],[[2000,4000],[2000,5000]],[[2000,5000],[1000,4000]]]}"#;

/// The dialog `id` is open, where on the screen.
fn area(h: &Harness<BimApp>, id: &str) -> egui::Rect {
    h.ctx.memory(|m| m.area_rect(egui::Id::new(id))).unwrap_or_else(|| panic!("{id} is not open"))
}

#[test]
fn every_kind_of_type_opens_in_one_dialog_of_one_size_with_family_type_duplicate_and_rename() {
    // A curtain wall too, whose type, panels and mullions each have Type Properties of their own.
    let curtain = r#"wall {"points": [[0,9000],[6000,9000]], "type": "Storefront"}"#;
    let mut h = app(&format!("{BOX}\n{CHAIR}\n{curtain}"));
    let m = h.state().session.model.clone();
    let opened = [
        ("type-properties", "wall", 0),
        ("type-properties", "wall", 4),
        ("type-properties", "curtainpanel", 0),
        ("type-properties", "mullion", 0),
        ("family-type-properties", "component", 0),
        ("text-type-properties", "text", 0),
        ("fill-patterns", "region", 0),
    ];
    let mut widths = Vec::new();
    for (id, category, nth) in opened {
        let of = ids(&h, category)[nth];
        h.state_mut().select_and_edit_type(of);
        h.run();
        for label in ["Type Properties", "Family:", "Type Parameters", "OK", "Cancel"] {
            assert!(h.query_by_label(label).is_some(), "{id}: no `{label}`");
        }
        for label in ["Duplicate…", "Rename…"] {
            assert!(h.query_by_role_and_label(Role::Button, label).is_some(), "{id}: no `{label}`");
        }
        widths.push(area(&h, id).width());
        h.key_press(Key::Escape);
        h.run();
        let s = h.state_mut();
        (s.type_dialog, s.family_dialog, s.text_type_dialog, s.fill_patterns_dialog) = (None, None, None, None);
        h.run();
    }
    assert!(widths.iter().all(|w| (w - widths[0]).abs() < 1.0), "one width: {widths:?}");
    assert_eq!(h.state().session.model.to_json().unwrap(), m.to_json().unwrap(), "looking changes nothing");
}

#[test]
fn rename_in_type_properties_renames_a_wall_type_and_a_family_type_and_what_is_of_them_follows() {
    let mut h = app(&format!("{BOX}\n{CHAIR}"));
    let wall = ids(&h, "wall")[0];
    h.state_mut().select_and_edit_type(wall);
    h.run();
    // The groups are bars that fold.
    assert!(h.query_by_role_and_label(Role::ComboBox, "Wrapping at Inserts").is_some());
    h.get_by_label("Construction").click();
    h.run();
    assert!(h.query_by_role_and_label(Role::ComboBox, "Wrapping at Inserts").is_none(), "folded");
    h.get_by_label("Construction").click();
    h.run();
    press(&mut h, "Rename…");
    type_into(&mut h, "New name", "Party Wall");
    key(&mut h, Key::Enter);
    press(&mut h, "OK");
    assert!(h.state().type_dialog.is_none(), "{}", h.state().status.text);
    assert_eq!(field(&h, wall, "type"), json!("Party Wall"));
    // A family's type: the component follows.
    let chair = ids(&h, "component")[0];
    h.state_mut().select_and_edit_type(chair);
    h.run();
    assert!(h.query_by_label("Dimensions").is_some(), "a length is a dimension");
    press(&mut h, "Rename…");
    type_into(&mut h, "New name", "Child");
    press(&mut h, "Rename");
    press(&mut h, "OK");
    assert_eq!(field(&h, chair, "type"), json!("Child"));
    // A name another type has is said in the dialog, which stays open.
    h.state_mut().select_and_edit_type(chair);
    h.run();
    press(&mut h, "Rename…");
    type_into(&mut h, "New name", "Large");
    press(&mut h, "Rename");
    assert!(h.query_all_by_label_contains("already").next().is_some());
    assert!(h.state().family_dialog.is_some());
}

#[test]
fn duplicate_in_type_properties_gives_the_copy_its_types_forms_and_lists_a_familys_groups() {
    let family = r#"family {"name": "Shelf", "category": "furniture", "parameters": [{"name": "Depth", "kind": "length", "value": 300, "group": "Construction"}, {"name": "Load", "kind": "number", "value": 40, "unit": "kg", "group": "Structural"}, {"name": "Finish Code", "kind": "text", "value": "F1", "group": "Identity Data"}], "types": {"Short": {}, "Tall": {}}, "forms": [{"profile": [[0, 0], [600, 0], [600, 300], [0, 300]], "to": 900, "types": ["Short"]}, {"profile": [[0, 0], [600, 0], [600, 300], [0, 300]], "to": 1800, "types": ["Tall"]}]}
component {"family": "Shelf", "type": "Short", "at": [2000, 2000]}"#;
    let mut h = app(&format!(
        "{BOX}
{family}"
    ));
    let shelf = ids(&h, "component")[0];
    h.state_mut().select_and_edit_type(shelf);
    h.run();
    for group in ["Construction", "Structural", "Identity Data"] {
        assert!(h.query_all_by_label(group).next().is_some(), "the family's group `{group}`");
    }
    press(&mut h, "Duplicate…");
    type_into(&mut h, "New type", "Short Oak");
    press(&mut h, "Create");
    let f = &h.state().session.model.families["Shelf"];
    assert_eq!(f.forms[0].types, ["Short", "Short Oak"], "the copy has the form of the type it was made from");
    assert_eq!(f.forms[1].types, ["Tall"]);
}

/// A length shown rounded (12.5 mm is 0.01 in a project in metres) is not what a copy gets, nor what OK leaves a type with.
#[test]
fn a_type_copied_or_closed_with_ok_keeps_its_exact_lengths_whatever_the_projects_units_show() {
    let shelf = r#"family {"name": "Shelf", "category": "furniture", "parameters": [{"name": "Depth", "kind": "length", "value": 312.5}, {"name": "Face", "kind": "area", "value": 0.123456789012}], "types": {"Short": {}}, "forms": [{"profile": [[0, 0], [600, 0], [600, 300], [0, 300]], "to": 900}]}
component {"family": "Shelf", "type": "Short", "at": [2000, 2000]}
wall {"points": [[0,9000],[6000,9000]], "type": "Storefront"}
type {"category": "wall", "name": "Lined", "layers": [{"function": "structure", "material": "", "thickness": 112.5}, {"function": "finish", "material": "", "thickness": 12.7}]}
type {"category": "floor", "name": "Screeded", "layers": [{"function": "finish", "material": "", "thickness": 12.7}, {"function": "structure", "material": "", "thickness": 187.5}]}
type {"category": "door", "name": "Odd", "width": 762.5, "height": 2032.5, "thickness": 44.45}
type {"category": "beam", "name": "Odd", "width": 76.2, "depth": 203.2}
type {"category": "curtainpanel", "name": "Thin", "thickness": 24.6, "offset": 12.7}
type {"category": "mullion", "name": "Slim", "thickness": 127.3, "side1": 25.4, "side2": 12.7, "offset": 6.35}
type {"category": "mullion", "name": "Rod", "round": true, "radius": 12.7}
type {"category": "wall", "name": "Storefront", "curtain": {"vertical": {"spacing": 1525.4}, "horizontal": {"spacing": 1016.3}}}"#;
    let types = |h: &Harness<BimApp>, category: &str, name: &str| {
        let types = serde_json::to_value(&h.state().session.model.types).unwrap();
        let key = match category {
            "curtainpanel" => "curtain_panel",
            c => c,
        };
        let of = if category == "beam" { &types["runs"]["beam"] } else { &types[key] };
        assert!(!of[name].is_null(), "no {category} type `{name}`: {}", h.state().status.text);
        // A layer of the copy is a layer of its own, by number and GUID.
        let mut found = of[name].clone();
        for layer in found["layers"].as_array_mut().into_iter().flatten().filter_map(Value::as_object_mut) {
            layer.retain(|key, _| key != "id" && key != "guid");
        }
        found
    };
    for units in ["m", "ft-in"] {
        let mut h = app(&format!("{BOX}\n{shelf}\nunits {{\"length\": \"{units}\"}}"));
        for (category, name) in [
            ("wall", "Lined"),
            ("wall", "Storefront"),
            ("floor", "Screeded"),
            ("door", "Odd"),
            ("beam", "Odd"),
            ("curtainpanel", "Thin"),
            ("mullion", "Slim"),
            ("mullion", "Rod"),
        ] {
            let was = types(&h, category, name);
            let m = h.state().session.model.clone();
            h.state_mut().type_dialog = Some(crate::properties::TypeDialog::new(&m, category, name.into(), Vec::new()));
            h.run();
            press(&mut h, "Duplicate…");
            let copy = format!("{name} Copy");
            type_into(&mut h, "New type", &copy);
            press(&mut h, "Create");
            assert_eq!(types(&h, category, &copy), was, "{units}: {category} `{name}` copied");
            press(&mut h, "OK");
            assert_eq!(types(&h, category, &copy), was, "{units}: {category} `{name}` closed with OK");
        }
        let component = ids(&h, "component")[0];
        h.state_mut().select_and_edit_type(component);
        h.run();
        press(&mut h, "Duplicate…");
        type_into(&mut h, "New type", "Short Oak");
        press(&mut h, "Create");
        let values = h.state().session.model.families["Shelf"].values("Short Oak", &Default::default()).unwrap();
        assert_eq!(values["Depth"], bimcraft_core::family::Val::Number(312.5), "{units}: a family's type copied");
        assert_eq!(values["Face"], bimcraft_core::family::Val::Number(0.123456789012), "{units}: its area");
        // What is typed over goes as typed.
        type_into(&mut h, "Depth", if units == "m" { "0.3" } else { "1'" });
        press(&mut h, "OK");
        let values = h.state().session.model.families["Shelf"].values("Short Oak", &Default::default()).unwrap();
        let typed = if units == "m" { 300.0 } else { 304.8 };
        assert_eq!(values["Depth"], bimcraft_core::family::Val::Number(typed), "{units}");
    }
}

impl BimApp {
    fn select_and_edit_type(&mut self, id: Id) {
        self.selection = vec![id];
        self.edit_type();
    }
}

#[test]
fn a_stair_type_shows_its_model_then_its_graphics_and_only_the_sizes_its_construction_uses() {
    let mut h = app(r#"stair {"start": [0, 0], "angle": 0, "type": "Monolithic 150mm"}"#);
    let of = ids(&h, "stair")[0];
    h.state_mut().select_and_edit_type(of);
    h.run();
    for label in ["Model", "Graphics", "Slab Thickness", "Walk Line Arrow", "Cut Mark", "Finish Edge Profile"] {
        assert!(h.query_by_label(label).is_some(), "no `{label}`");
    }
    // A monolithic stair has no stringers to size.
    assert!(h.query_by_label("Stringer Width").is_none());
    h.state_mut().type_dialog.as_mut().unwrap().set_construction("stringers");
    h.run();
    assert!(h.query_by_label("Stringer Width").is_some() && h.query_by_label("Slab Thickness").is_none());
    press(&mut h, "OK");
    let m = &h.state().session.model;
    assert_eq!(m.types.stair["Monolithic 150mm"].built(), bimcraft_core::model::Construction::Stringers);
}
