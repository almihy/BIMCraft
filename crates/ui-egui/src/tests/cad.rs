//! CAD drawings in the window, driven as a user drives them: Insert > Import CAD and Link CAD bring a DXF in through their
//! box, the Properties palette shows one and changes its colours, and Visibility/Graphics' Imported Categories hides the
//! category or a drawing's layers in a view.

use std::path::PathBuf;

use bimcraft_core::cad::Colors;
use bimcraft_core::render::Rgb;

use super::*;

/// Pairs as a DXF writes them: a code line, then its value.
fn pairs(list: &[(i32, &str)]) -> String {
    list.iter().map(|(c, v)| format!("{c}\n{v}\n")).collect()
}

/// A plan of a room 10 m by 6 m in metres: its walls on WALLS (red), a table on FURN (off in its file).
fn drawing(test: &str, name: &str) -> PathBuf {
    let line = |layer: &str, a: (f64, f64), b: (f64, f64)| {
        let (ax, ay, bx, by) = (a.0.to_string(), a.1.to_string(), b.0.to_string(), b.1.to_string());
        pairs(&[(0, "LINE"), (8, layer), (10, &ax), (20, &ay), (11, &bx), (21, &by)])
    };
    let walls: String = [((0.0, 0.0), (10.0, 0.0)), ((10.0, 0.0), (10.0, 6.0)), ((10.0, 6.0), (0.0, 6.0)), ((0.0, 6.0), (0.0, 0.0))]
        .iter()
        .map(|(a, b)| line("WALLS", *a, *b))
        .collect();
    let entities = walls + &line("FURN", (1.0, 1.0), (2.0, 1.0));
    let header = pairs(&[(9, "$INSUNITS"), (70, "6")]);
    let mut table = pairs(&[(0, "TABLE"), (2, "LAYER")]);
    for (layer, color) in [("WALLS", "1"), ("FURN", "-3")] {
        table += &pairs(&[(0, "LAYER"), (2, layer), (70, "0"), (62, color), (6, "Continuous")]);
    }
    table += &pairs(&[(0, "ENDTAB")]);
    let text = format!(
        "0\nSECTION\n2\nHEADER\n{header}0\nENDSEC\n0\nSECTION\n2\nTABLES\n{table}0\nENDSEC\n0\nSECTION\n2\nENTITIES\n{entities}0\nENDSEC\n0\nEOF\n"
    );
    let dir = std::env::temp_dir().join(format!("bimcraft-ui-cad-{}-{test}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, text).unwrap();
    path
}

fn imports(h: &Harness<BimApp>) -> Vec<Id> {
    let m = &h.state().session.model;
    m.elements.iter().filter(|(_, e)| matches!(e, Element::CadImport(_))).map(|(id, _)| *id).collect()
}

fn import(h: &Harness<BimApp>, id: Id) -> bimcraft_core::model::CadImport {
    let Some(Element::CadImport(ci)) = h.state().session.model.elements.get(id) else { panic!("{id} isn't an import") };
    ci.clone()
}

#[test]
fn import_cad_brings_the_file_picked_in_through_its_box_and_selects_it() {
    let mut h = app(BOX);
    press(&mut h, "Insert");
    assert!(h.query_by_label("Link CAD").is_some(), "Link CAD, beside Link Model");
    // The system's dialog gives the file; a test hands it over as it would.
    h.state_mut().import_cad_path(drawing("import", "ground.dxf"), false);
    h.run();
    assert!(h.query_by_label("ground.dxf").is_some());
    assert_eq!(combo_value(&h, "Import units"), "Auto-Detect");
    type_into(&mut h, "Name", "ground floor");
    choose(&mut h, "Colors", "Black and White");
    choose(&mut h, "Layers", "All");
    pick(&mut h, Role::RadioButton, "Auto - Origin to Origin");
    pick(&mut h, Role::CheckBox, "Current view only");
    press(&mut h, "OK");
    let placed = imports(&h);
    assert_eq!(placed.len(), 1);
    let ci = import(&h, placed[0]);
    assert_eq!((ci.cad.as_str(), ci.colors, ci.hidden.is_empty()), ("ground floor", Colors::Black, true), "all its layers");
    assert!(ci.view.is_some(), "in this plan only");
    let m = &h.state().session.model;
    assert!(!m.cads["ground floor"].path().is_some(), "imported, not linked");
    // Origin to Origin: its corner on the project's origin, its metres read as such.
    let [lo, hi] = m.cad_box(placed[0]).unwrap();
    assert!(lo.0.abs() < 1.0 && lo.1.abs() < 1.0 && (hi.0 - 10_000.0).abs() < 1.0, "{lo:?} {hi:?}");
    assert_eq!(h.state().selection, placed, "what was brought in is selected, as Revit does");
    assert!(h.query_by_label("Import units").is_none(), "the box closed");
}

#[test]
fn link_cad_remembers_the_file_and_center_to_center_puts_its_middle_on_the_origin() {
    let mut h = app(BOX);
    h.state_mut().import_cad_path(drawing("link", "site.dxf"), true);
    h.run();
    assert!(h.query_by_label("Link CAD").is_some(), "the box says what it does");
    press(&mut h, "OK");
    let placed = imports(&h);
    let m = &h.state().session.model;
    assert!(m.cads["site"].path().is_some());
    let ci = import(&h, placed[0]);
    assert!(ci.view.is_none() && ci.hidden.contains("FURN"), "every plan of its level; the layers its file has off are hidden");
    let [lo, hi] = m.cad_box(placed[0]).unwrap();
    assert!((lo.0 + hi.0).abs() < 1.0 && (lo.1 + hi.1).abs() < 1.0, "{lo:?} {hi:?}");
}

#[test]
fn a_drawing_that_cant_come_in_says_why_in_its_box() {
    let mut h = app(BOX);
    let dir = drawing("dwg", "plan.dxf");
    let dwg = dir.with_file_name("plan.dwg");
    std::fs::write(&dwg, "AC1032 not a drawing at all").unwrap();
    h.state_mut().import_cad_path(dwg, false);
    h.run();
    press(&mut h, "OK");
    assert!(imports(&h).is_empty());
    // The reader's reason, naming the file.
    assert!(h.query_by_label_contains("plan.dwg:").is_some(), "the reason shows in the box, which stays open");
    press(&mut h, "Cancel");
    assert!(h.query_by_label("plan.dwg").is_none());
}

#[test]
fn properties_show_an_import_and_change_its_colours() {
    let path = drawing("properties", "plan.dxf");
    let mut h = app(&format!("import_cad {}", json!({"path": path})));
    let id = imports(&h)[0];
    h.state_mut().selection = vec![id];
    h.run();
    for label in ["Drawing", "Entities", "Position", "Linked File"] {
        assert!(h.query_by_label(label).is_some(), "{label}");
    }
    assert_eq!(combo_value(&h, "Colors"), "Preserve");
    choose(&mut h, "Colors", "Invert");
    assert_eq!(import(&h, id).colors, Colors::Invert);
}

#[test]
fn imported_categories_hides_a_drawings_layers_or_the_category_in_the_view() {
    let path = drawing("vg", "plan.dxf");
    let mut h = app(&format!("{BOX}\nimport_cad {}", json!({"path": path, "layers": "all"})));
    key(&mut h, Key::Escape);
    shortcut(&mut h, "VV");
    press(&mut h, "Imported Categories");
    assert!(h.query_by_label("Model Categories").is_some(), "the tabs stay");
    // Its layers, under the drawing's row, unfolded as Revit's: WALLS cleared hides it in this view.
    press(&mut h, "plan: Unfold");
    pick(&mut h, Role::CheckBox, "WALLS");
    press(&mut h, "OK");
    let g = plan_graphics(&h, 100000);
    assert_eq!(g.layers.get("plan").map(|l| l.iter().cloned().collect::<Vec<_>>()), Some(vec!["WALLS".to_string()]));
    // Shown again, and the category hidden as a whole.
    shortcut(&mut h, "VV");
    press(&mut h, "Imported Categories");
    press(&mut h, "plan: Unfold");
    pick(&mut h, Role::CheckBox, "WALLS");
    pick(&mut h, Role::CheckBox, "Show imported categories in this view");
    press(&mut h, "OK");
    let g = plan_graphics(&h, 100000);
    assert!(g.layers.is_empty(), "{:?}", g.layers);
    assert!(g.categories.get("cadimport").is_some_and(|o| o.hidden), "{g:?}");
    let look = bimcraft_core::graphics::Look::of(&h.state().session.model, 100000);
    assert!(imports(&h).iter().all(|id| !look.shows(*id)), "every import is hidden");
}

/// Whether the check box named `label` is ticked.
fn ticked(h: &Harness<BimApp>, label: &str) -> bool {
    use egui_kittest::kittest::NodeT as _;
    h.get_by_role_and_label(Role::CheckBox, label).accesskit_node().toggled() == Some(egui::accesskit::Toggled::True)
}

#[test]
fn imported_categories_is_one_table_of_the_imports_and_imports_in_families_as_revits() {
    let path = drawing("vg-table", "plan.dxf");
    let mut h = app(&format!("{BOX}\nimport_cad {}", json!({"path": path, "layers": "all"})));
    key(&mut h, Key::Escape);
    shortcut(&mut h, "VV");
    press(&mut h, "Imported Categories");
    // The box over the table, ticked; the import and Imports in Families as rows; no CAD Imports row any more.
    assert!(ticked(&h, "Show imported categories in this view"));
    assert!(ticked(&h, "plan") && ticked(&h, "Imports in Families"));
    assert!(h.query_by_label("CAD Imports").is_none(), "the old row is gone");
    // Lines and Halftone on the import's row and on Imports in Families; Patterns can't be overridden, as Revit greys it out.
    for label in ["plan: Projection Lines", "plan: Halftone", "Imports in Families: Projection Lines", "Imports in Families: Halftone"] {
        assert!(h.query_by_label(label).is_some(), "{label}");
    }
    for label in ["plan: Projection Patterns", "Imports in Families: Projection Patterns"] {
        assert!(h.query_by_label(label).is_none(), "{label} is shown hatched");
    }
    // Expand All unfolds the import: its layers have Lines and no Halftone, which is the whole file's.
    press(&mut h, "Expand All");
    assert!(h.query_by_label("plan: Fold").is_some(), "unfolded");
    assert!(h.query_by_label("WALLS: Projection Lines").is_some() && h.query_by_label("WALLS: Projection Patterns").is_none());
    assert!(h.query_by_label("WALLS: Halftone").is_none(), "a layer has no halftone of its own");
    // A note and Object Styles… under the buttons.
    assert!(h.query_by_label("Object Styles…").is_some());
}

#[test]
fn all_none_and_invert_pick_every_import_its_layers_folded_or_not_and_imports_in_families_and_change_nothing_alone() {
    let path = drawing("vg-all", "plan.dxf");
    let mut h = app(&format!("{BOX}\nimport_cad {}", json!({"path": path, "layers": "all"})));
    key(&mut h, Key::Escape);
    shortcut(&mut h, "VV");
    press(&mut h, "Imported Categories");
    // Folded: All picks the import, both its layers and Imports in Families, and hides nothing; a box cleared on one of them
    // hides them all.
    press(&mut h, "All");
    assert!(ticked(&h, "plan") && ticked(&h, "Imports in Families"), "All hides nothing");
    pick(&mut h, Role::CheckBox, "plan");
    press(&mut h, "OK");
    let g = plan_graphics(&h, 100000);
    let hidden: Vec<String> = g.layers.get("plan").map(|l| l.iter().cloned().collect()).unwrap_or_default();
    assert_eq!(hidden, ["FURN", "WALLS"], "{g:?}");
    assert!(g.imports.get("plan").is_some_and(|l| l.all.hidden), "{g:?}");
    assert!(g.categories.get("familyimport").is_some_and(|o| o.hidden), "{g:?}");
    assert!(!g.categories.get("cadimport").is_some_and(|o| o.hidden), "the box over the table isn't a row");
    // Unfolded: None, then Invert picks every row; a box ticked shows them all. Nothing changes before it.
    shortcut(&mut h, "VV");
    press(&mut h, "Imported Categories");
    press(&mut h, "plan: Unfold");
    press(&mut h, "None");
    press(&mut h, "Invert");
    assert!(!ticked(&h, "WALLS") && !ticked(&h, "FURN") && !ticked(&h, "plan"), "picking changes nothing");
    pick(&mut h, Role::CheckBox, "FURN");
    assert!(ticked(&h, "WALLS") && ticked(&h, "FURN") && ticked(&h, "plan") && ticked(&h, "Imports in Families"));
    // A row, then Shift on another: the rows from the first to it; a box cleared hides those, and no more.
    row(&mut h, "FURN", egui::Modifiers::NONE);
    row(&mut h, "WALLS", egui::Modifiers::SHIFT);
    pick(&mut h, Role::CheckBox, "WALLS");
    assert!(!ticked(&h, "WALLS") && !ticked(&h, "FURN") && ticked(&h, "plan") && ticked(&h, "Imports in Families"));
    // Override… on a picked layer gives both layers its lines; a click on a row picks it alone again.
    pick(&mut h, Role::Button, "FURN: Projection Lines");
    pick(&mut h, Role::CheckBox, "Projection: Line color");
    press(&mut h, "OK");
    row(&mut h, "plan", egui::Modifiers::NONE);
    pick(&mut h, Role::CheckBox, "plan");
    press(&mut h, "OK");
    let g = plan_graphics(&h, 100000);
    let hidden: Vec<String> = g.layers.get("plan").map(|l| l.iter().cloned().collect()).unwrap_or_default();
    assert_eq!(hidden, ["FURN", "WALLS"], "{g:?}");
    let look = &g.imports["plan"];
    assert!(look.all.hidden && !g.categories.contains_key("familyimport"), "{g:?}");
    let colour = |l: &str| look.layers.get(l).and_then(|o| o.projection.color);
    assert!(colour("FURN").is_some() && colour("FURN") == colour("WALLS") && look.all.projection.color.is_none(), "{g:?}");
}

#[test]
fn a_right_click_reloads_a_linked_drawing_from_its_file() {
    let path = drawing("reload", "site.dxf");
    let mut h = app(&format!("import_cad {}", json!({"path": path, "link": true, "layers": "all"})));
    let id = imports(&h)[0];
    let count = |h: &Harness<BimApp>| h.state().session.model.cads["site"].dxf().entities.len();
    assert_eq!(count(&h), 5);
    // The file changes: a line more.
    let text = std::fs::read_to_string(&path).unwrap();
    let more = pairs(&[(0, "LINE"), (8, "WALLS"), (10, "5"), (20, "0"), (11, "5"), (21, "6")]);
    std::fs::write(&path, text.replacen("0\nENDSEC\n0\nEOF", &format!("{more}0\nENDSEC\n0\nEOF"), 1)).unwrap();
    // Not offered for what isn't a linked drawing; offered for one.
    let at = h.state().screen(P2(0.0, 0.0));
    assert!(offered(&mut h, at, &["Reload CAD"]).is_empty());
    key(&mut h, Key::Escape);
    h.state_mut().selection = vec![id];
    h.run();
    assert_eq!(offered(&mut h, at, &["Reload CAD"]), ["Reload CAD"]);
    choose_item(&mut h, "Reload CAD");
    assert_eq!(count(&h), 6, "read again");
}

#[test]
fn a_dwg_comes_in_through_the_box_read_straight() {
    let mut h = app(BOX);
    let dwg = drawing("dwg-direct", "plan.dxf").with_file_name("site.dwg");
    std::fs::write(&dwg, bimcraft_core::dxf::dwg::sample::plan().unwrap()).unwrap();
    h.state_mut().import_cad_path(dwg, false);
    h.run();
    press(&mut h, "OK");
    let placed = imports(&h);
    assert_eq!(placed.len(), 1);
    let cad = &h.state().session.model.cads["site"];
    assert_eq!((cad.source(), cad.is_dwg(), cad.dxf().count()), ("site.dwg", true, 11));
    assert!(!h.state().status.error, "{:?}", h.state().status);
}

#[test]
fn a_dense_drawings_cells_are_lightened_on_a_dark_canvas_as_its_lines_are() {
    // A pixel of the view's ink and a red one, as a dense drawing zoomed out draws them in its picture of cells.
    let ink = bimcraft_core::render::INK;
    let rgba = [ink.0, ink.1, ink.2, 200, 200, 30, 30, 255];
    let line = |c: Rgb| {
        let c = crate::canvas::color(c);
        [c.r(), c.g(), c.b()]
    };
    crate::style::set_canvas(true, None);
    let seen = crate::canvas::cells_seen(&rgba, bimcraft_core::render::Part::Cells, false).into_owned();
    // Each pixel as a line of its colour shows on the dark canvas, as opaque as it was.
    assert_eq!(seen[..3], line(ink));
    assert_eq!(seen[4..7], line(Rgb(200, 30, 30)));
    assert_eq!((seen[3], seen[7]), (200, 255));
    assert!(seen[0] > 150, "the ink reads light on the dark canvas: {seen:?}");
    // Another picture (a scan, a page's raster) is left as it is; and on a light canvas, the cells too.
    assert_eq!(*crate::canvas::cells_seen(&rgba, bimcraft_core::render::Part::Picture, false), rgba);
    crate::style::set_canvas(false, None);
    assert_eq!(*crate::canvas::cells_seen(&rgba, bimcraft_core::render::Part::Cells, false), rgba);
}

#[test]
fn a_dark_canvas_turns_over_black_white_and_greys_and_keeps_a_colour_as_revits_does() {
    let seen = |c: Rgb| {
        let c = crate::canvas::color(c);
        [c.r(), c.g(), c.b()]
    };
    crate::style::set_canvas(true, None);
    let (black, white, grey, warm_white) = (seen(Rgb(0, 0, 0)), seen(Rgb(255, 255, 255)), seen(Rgb(90, 90, 90)), seen(Rgb(245, 240, 235)));
    let (red, green, pale_blue) = (seen(Rgb(220, 30, 30)), seen(Rgb(0, 153, 0)), seen(Rgb(170, 200, 255)));
    crate::style::set_canvas(false, None);
    assert!(black.iter().all(|v| *v > 220) && white.iter().all(|v| *v < 40), "{black:?} {white:?}");
    assert!(grey.iter().all(|v| *v > 150) && warm_white.iter().all(|v| *v < 60), "{grey:?} {warm_white:?}");
    assert_eq!((red, green, pale_blue), ([220, 30, 30], [0, 153, 0], [170, 200, 255]), "a colour is kept");
}

/// sRGB's relative luminance, and the contrast of two colours, as WCAG has them.
fn contrast(a: [u8; 3], b: [u8; 3]) -> f64 {
    let lum = |c: [u8; 3]| {
        let lin = |v: u8| {
            let v = f64::from(v) / 255.0;
            if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
    };
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

#[test]
fn halftone_on_a_dark_canvas_fades_toward_its_ground_a_colour_too_as_revits_does() {
    let rgb = |c: egui::Color32| [c.r(), c.g(), c.b()];
    // Halftone as the drawing bakes it: halfway to white paper.
    let half = |c: Rgb| Rgb(c.0 + (255 - c.0) / 2, c.1 + (255 - c.1) / 2, c.2 + (255 - c.2) / 2);
    let (red, green, black) = (Rgb(220, 30, 30), Rgb(0, 128, 0), Rgb(0, 0, 0));
    crate::style::set_canvas(true, None);
    let ground = rgb(crate::canvas::color(bimcraft_core::render::PAPER));
    let (red_full, red_half) = (rgb(crate::canvas::color(red)), rgb(crate::canvas::color_half(half(red))));
    let (green_full, green_half) = (rgb(crate::canvas::color(green)), rgb(crate::canvas::color_half(half(green))));
    let (black_full, black_half) = (rgb(crate::canvas::color(black)), rgb(crate::canvas::color_half(half(black))));
    crate::style::set_canvas(false, None);
    // Each halfway between the colour the canvas draws and its ground: dimmer than the colour, never a pastel brighter.
    for (full, halved) in [(red_full, red_half), (green_full, green_half), (black_full, black_half)] {
        for k in 0..3 {
            let want = (u16::from(full[k]) + u16::from(ground[k])) / 2;
            assert!(u16::from(halved[k]).abs_diff(want) <= 1, "{halved:?} is halfway from {full:?} to {ground:?}");
        }
        assert!(contrast(halved, ground) < contrast(full, ground), "{halved:?} fainter than {full:?} on {ground:?}");
    }
    assert_eq!(red_half, [122, 27, 27]);
    assert_eq!(black_half, [129, 129, 129], "black ink halftone, as before");
    // On a light canvas halftone is as the drawing baked it.
    assert_eq!(rgb(crate::canvas::color_half(half(red))), [237, 142, 142]);
}

#[test]
fn a_dark_canvas_turns_over_a_cream_as_white_and_draws_bimcrafts_own_blues_light_enough_to_read() {
    let rgb = |c: egui::Color32| [c.r(), c.g(), c.b()];
    crate::style::set_canvas(true, None);
    let ground = rgb(crate::canvas::color(bimcraft_core::render::PAPER));
    let cream = rgb(crate::canvas::color(Rgb(255, 245, 219)));
    let grey_blue = rgb(crate::canvas::color(Rgb(200, 210, 230)));
    let pink = rgb(crate::canvas::color(Rgb(255, 200, 200)));
    let own: Vec<[u8; 3]> = bimcraft_core::render::ON_DARK.iter().map(|(light, _)| rgb(crate::canvas::color(*light))).collect();
    crate::style::set_canvas(false, None);
    // A cream or a grey-blue reads as white does, dark, not a muddy mid-tone; a pale pink is a colour, kept.
    assert!(cream.iter().all(|v| *v < 80) && grey_blue.iter().all(|v| *v < 80), "{cream:?} {grey_blue:?}");
    assert_eq!(pink, [255, 200, 200]);
    // A grid's blue and a mass's: their dark-ground variants, 4.5 : 1 or more against the ground.
    for (c, (light, _)) in own.iter().zip(bimcraft_core::render::ON_DARK) {
        assert!(contrast(*c, ground) >= 4.5, "{c:?} on {ground:?}: {}", contrast(*c, ground));
        assert!(contrast([light.0, light.1, light.2], [255; 3]) >= 4.5, "{light:?} reads on white");
    }
}

#[test]
fn by_shared_coordinates_puts_the_drawing_where_the_active_location_puts_it_or_acquires_from_it() {
    let mut h = app(BOX);
    // The site's survey says the project's origin is at E 1000 m, N 2000 m: a drawing in those numbers lands 1 km off.
    h.state_mut().run("location", json!({"name": "Internal", "east": 1_000_000.0, "north": 2_000_000.0}));
    h.state_mut().import_cad_path(drawing("shared", "survey.dxf"), false);
    h.run();
    let acquire = h.get_by_role_and_label(Role::CheckBox, "Acquire coordinates from it");
    assert!(egui_kittest::kittest::NodeT::accesskit_node(&acquire).is_disabled(), "for shared coordinates only");
    pick(&mut h, Role::RadioButton, "Auto - By Shared Coordinates");
    pick(&mut h, Role::CheckBox, "Acquire coordinates from it");
    press(&mut h, "OK");
    let placed = imports(&h);
    assert_eq!(placed.len(), 1, "{}", h.state().status.text);
    // Acquired: its middle (E 5 m, N 3 m) is now the project's origin.
    let l = h.state().session.model.frames().location();
    assert!((l.east - 5_000.0).abs() < 1.0 && (l.north - 3_000.0).abs() < 1.0, "{l:?}");
}
