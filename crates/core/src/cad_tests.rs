//! CAD imports through the commands every front end drives: a DXF comes in, is placed as an element on a level, goes where the
//! element goes, is saved with the project, and is drawn and snapped to in its plans.

use std::path::PathBuf;

use serde_json::{Value, json};

use crate::engine::Session;
use crate::model::Model;

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    s.execute(id, &p).unwrap_or_else(|e| panic!("{id} {p}: {e}"))
}

fn fails(s: &mut Session, id: &str, p: Value) -> String {
    match s.execute(id, &p) {
        Ok(v) => panic!("{id} {p} was taken: {v}"),
        Err(e) => e,
    }
}

/// A folder of this test's own.
fn dir(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bimcraft-cad-{}-{test}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A file in this test's folder, written.
fn file(test: &str, name: &str, text: &str) -> String {
    let path = dir(test).join(name);
    std::fs::write(&path, text).unwrap();
    path.to_string_lossy().into_owned()
}

/// Pairs as a DXF writes them: a code line, then its value.
fn pairs(list: &[(i32, &str)]) -> String {
    list.iter().map(|(c, v)| format!("{c}\n{v}\n")).collect()
}

/// A DXF of `units` ($INSUNITS) with these layers (name, colour, off) and entities.
fn dxf(units: &str, layers: &[(&str, &str, bool)], entities: &str) -> String {
    dxf_blocks(units, layers, "", entities)
}

/// [`dxf`] with a BLOCKS section holding `blocks`.
fn dxf_blocks(units: &str, layers: &[(&str, &str, bool)], blocks: &str, entities: &str) -> String {
    let header = pairs(&[(9, "$INSUNITS"), (70, units)]);
    let mut table = pairs(&[(0, "TABLE"), (2, "LAYER")]);
    for (name, color, off) in layers {
        let color = if *off { format!("-{color}") } else { color.to_string() };
        table += &pairs(&[(0, "LAYER"), (2, name), (70, "0"), (62, &color), (6, "Continuous")]);
    }
    table += &pairs(&[(0, "ENDTAB")]);
    let blocks = if blocks.is_empty() { String::new() } else { format!("0\nSECTION\n2\nBLOCKS\n{blocks}0\nENDSEC\n") };
    format!(
        "0\nSECTION\n2\nHEADER\n{header}0\nENDSEC\n0\nSECTION\n2\nTABLES\n{table}0\nENDSEC\n{blocks}0\nSECTION\n2\nENTITIES\n{entities}0\nENDSEC\n0\nEOF\n"
    )
}

fn line(layer: &str, a: (f64, f64), b: (f64, f64)) -> String {
    let (ax, ay, bx, by) = (a.0.to_string(), a.1.to_string(), b.0.to_string(), b.1.to_string());
    pairs(&[(0, "LINE"), (8, layer), (10, &ax), (20, &ay), (11, &bx), (21, &by)])
}

/// A plan of a room 10 m by 6 m drawn in metres, its walls on WALLS (red), its furniture on FURN (off), a note on TEXT.
fn plan() -> String {
    let walls: String = [((0.0, 0.0), (10.0, 0.0)), ((10.0, 0.0), (10.0, 6.0)), ((10.0, 6.0), (0.0, 6.0)), ((0.0, 6.0), (0.0, 0.0))]
        .iter()
        .map(|(a, b)| line("WALLS", *a, *b))
        .collect();
    let furn = line("FURN", (1.0, 1.0), (2.0, 1.0));
    let note = pairs(&[(0, "TEXT"), (8, "TEXT"), (10, "1"), (20, "5"), (40, "0.25"), (1, "Kitchen")]);
    dxf("6", &[("WALLS", "1", false), ("FURN", "3", true), ("TEXT", "7", false)], &(walls + &furn + &note))
}

fn one(s: &mut Session) -> Value {
    let all = run(s, "elements", json!({"category": "cadimport"}));
    assert_eq!(all["count"], 1, "{all}");
    all["elements"][0].clone()
}

fn near(v: &Value, want: [[f64; 2]; 2]) -> bool {
    (0..2).all(|i| (0..2).all(|k| v[i][k].as_f64().is_some_and(|x| (x - want[i][k]).abs() < 1e-6)))
}

#[test]
fn a_drawing_comes_in_in_its_files_unit_its_middle_on_the_origin_with_its_layers_off_hidden() {
    let mut s = Session::new();
    let r = run(&mut s, "import_cad", json!({"path": file("in", "ground floor.dxf", &plan())}));
    assert_eq!(
        (r["cad"].as_str(), r["source"].as_str(), r["unit"].as_str()),
        (Some("ground floor"), Some("ground floor.dxf"), Some("m")),
        "{r}"
    );
    assert_eq!(
        (r["scale"].as_f64(), r["entities"].as_u64(), r["layers"].as_u64(), r["far"].as_u64()),
        (Some(1000.0), Some(6), Some(3), Some(0))
    );
    // Metres, so 10 m by 6 m, its middle on the origin.
    assert!(near(&r["extents"], [[-5000.0, -3000.0], [5000.0, 3000.0]]), "{r}");
    let e = one(&mut s);
    assert_eq!(
        (e["id"].as_u64(), e["cad"].as_str(), &e["hidden"], e["layers"].as_u64()),
        (r["id"].as_u64(), Some("ground floor"), &json!(["FURN"]), Some(3)),
        "{e}"
    );
    assert_eq!(e["level"], json!(s.model.guid(s.model.levels()[0].0)));
    assert!(e.get("view").is_none() && e.get("colors").is_none(), "every plan of its level, its colours as they are: {e}");
}

#[test]
fn a_drawing_in_one_view_only_does_not_stretch_the_levels_a_drawing_on_its_level_does() {
    let mut s = Session::new();
    run(&mut s, "wall", json!({"points": [[0, 0], [8000, 0]]}));
    let level = s.model.levels()[0].0;
    let before = s.model.level_extent(level).unwrap();
    // a drawing 200 m away, in the level's plan view only: the levels stay round the building
    let path = file("view-only", "far.dxf", &plan());
    run(&mut s, "import_cad", json!({"path": path, "view": "Level 1", "position": "origin", "at": [200000, 0]}));
    assert_eq!(s.model.level_extent(level), Some(before));
    // the same drawing in every plan of the level: the levels reach it, as they reach a grid
    run(&mut s, "import_cad", json!({"cad": "far", "position": "origin", "at": [200000, 0]}));
    assert!(s.model.level_extent(level).unwrap()[1].0 > 200000.0);
}

#[test]
fn units_scale_position_angle_layers_and_colours_are_the_users_to_say() {
    let mut s = Session::new();
    let path = file("say", "plan.dxf", &plan());
    // In centimetres instead, its origin on (1000, 2000), turned a quarter.
    let r = run(&mut s, "import_cad", json!({"path": path, "units": "cm", "position": "origin", "at": [1000, 2000], "angle": 90}));
    assert!(near(&r["extents"], [[940.0, 2000.0], [1000.0, 2100.0]]), "{r}");
    assert_eq!(r["unit"], "cm (its file says m)", "the unit it was read in");
    // A scale of its own, all its layers, in black.
    let r = run(&mut s, "import_cad", json!({"cad": "plan", "scale": 2, "position": "origin", "layers": "all", "colors": "black"}));
    assert!(near(&r["extents"], [[0.0, 0.0], [20.0, 12.0]]), "{r}");
    assert_eq!(r["unit"], "a scale of its own (its file says m)");
    let e = &run(&mut s, "elements", json!({"category": "cadimport"}))["elements"][1];
    assert_eq!((e.get("hidden"), e["colors"].as_str()), (None, Some("black")), "{e}");
    // A list of the layers to show hides the rest.
    let r = run(&mut s, "import_cad", json!({"cad": "plan", "layers": ["WALLS"]}));
    let e = crate::element_json(&s.model, r["id"].as_u64().unwrap());
    assert_eq!(e["hidden"], json!(["FURN", "TEXT"]));
    for (p, says) in [
        (json!({"cad": "plan", "units": "furlong"}), "units"),
        (json!({"cad": "plan", "units": "mm", "scale": 2}), "not both"),
        (json!({"cad": "plan", "scale": 0}), "scale"),
        (json!({"cad": "plan", "position": "left"}), "position"),
        (json!({"cad": "plan", "colors": "pink"}), "colors"),
        (json!({"cad": "plan", "layers": ["NOPE"]}), "no layer `NOPE`"),
        (json!({"cad": "plan", "layers": 5}), "layers"),
        (json!({"cad": "plan", "link": true}), "link"),
        (json!({"cad": "nope"}), "holds no CAD drawing named `nope`"),
        (json!({"path": path, "cad": "plan"}), "not both"),
        (json!({}), "give `path`"),
        (json!({"path": path}), "already holds a CAD drawing named `plan`"),
    ] {
        let e = fails(&mut s, "import_cad", p.clone());
        assert!(e.contains(says), "{p}: {e}");
    }
}

#[test]
fn a_broken_dwg_and_a_file_that_isnt_a_drawing_say_why() {
    let mut s = Session::new();
    let e = fails(&mut s, "import_cad", json!({"path": file("dwg", "plan.dwg", "AC1032 broken")}));
    assert!(e.contains("plan.dwg"), "{e}");
    let e = fails(&mut s, "import_cad", json!({"path": file("dwg", "plan.pdf", "%PDF")}));
    assert!(e.contains("reads DWG and DXF"), "{e}");
    let e = fails(&mut s, "import_cad", json!({"path": file("dwg", "broken.dxf", "0\nSECTION\n2\nENTITIES\nhello\n")}));
    assert!(e.contains("broken.dxf") && e.contains("group code"), "{e}");
    let e = fails(&mut s, "import_cad", json!({"path": file("dwg", "empty.dxf", &dxf("4", &[], ""))}));
    assert!(e.contains("draws nothing"), "{e}");
    let e = fails(&mut s, "import_cad", json!({"path": dir("dwg").join("nowhere.dxf")}));
    assert!(e.contains("nowhere.dxf"), "{e}");
    assert!(s.model.cads.is_empty());
}

#[test]
fn a_dwg_comes_in_straight_its_blocks_placed_and_is_held_as_the_dwg_it_is() {
    let mut s = Session::new();
    let path = dir("dwg-direct").join("site.dwg");
    std::fs::write(&path, crate::dxf::dwg::sample::plan().unwrap()).unwrap();
    let r = run(&mut s, "import_cad", json!({"path": path, "link": true, "layers": "all", "at": [0, 0], "position": "origin"}));
    assert_eq!((r["cad"].as_str(), r["source"].as_str(), r["unit"].as_str()), (Some("site"), Some("site.dwg"), Some("mm")), "{r}");
    assert_eq!(r["entities"], 11, "{r}");
    let cad = &s.model.cads["site"];
    assert!(cad.is_dwg() && cad.same_bytes(&std::fs::read(&path).unwrap()));
    assert_eq!((cad.dxf().blocks.len(), cad.dxf().inserts.len()), (1, 3));
    let id = r["id"].as_u64().unwrap();
    // Read through its placements: the block once, three times placed, each a `block` item; exploded, its circles where
    // each placement puts them.
    let summary = run(&mut s, "cad_read", json!({"id": id}));
    assert_eq!(summary["blocks"][0]["count"], 3, "{summary}");
    assert_eq!(summary["texts"][0]["text"], "Kitchen", "{summary}");
    let read = run(&mut s, "cad_read", json!({"id": id, "kinds": ["circle"], "explode": true}));
    let centres: Vec<&Value> = read["items"].as_array().unwrap().iter().map(|i| &i["c"]).collect();
    assert_eq!(centres, [&json!([1000.0, 1000.0]), &json!([2000.0, 1000.0]), &json!([3000.0, 2000.0])], "{read}");
    // Queried where the turned chair's line runs north from its middle.
    let q = run(&mut s, "cad_query", json!({"id": id, "at": [2000, 1150], "reach": 20}));
    assert_eq!((q["kind"].as_str(), q["layer"].as_str()), (Some("line"), Some("FURN")), "{q}");
    // Walls from its lines.
    let w = run(&mut s, "wall", json!({"cad": {"id": id, "layers": ["WALLS"]}}));
    assert_eq!(w["ids"].as_array().map(Vec::len), Some(4), "{w}");
    // Reloaded unchanged; a file that isn't a drawing any more says why, and the drawing keeps what it had.
    assert_eq!(run(&mut s, "reload_cad", json!({"cad": "site"}))["changed"], false);
    std::fs::write(&path, "AC1032 not a drawing").unwrap();
    let e = fails(&mut s, "reload_cad", json!({"cad": "site"}));
    assert!(e.contains("site.dwg"), "{e}");
    assert_eq!(s.model.cads["site"].dxf().count(), 11);
    // A project file holds the DWG and reads it again when it opens.
    let saved = dir("dwg-direct").join("p.bim");
    run(&mut s, "save", json!({"path": saved}));
    let mut again = Session::new();
    run(&mut again, "open", json!({"path": saved}));
    assert!(again.model.cads["site"].is_dwg());
    assert_eq!(again.model.cads["site"].dxf().count(), 11);
}

#[test]
fn current_view_only_is_one_plan_of_its_level() {
    let mut s = Session::new();
    let path = file("view", "plan.dxf", &plan());
    let level = s.model.levels()[0].0;
    let r = run(&mut s, "import_cad", json!({"path": path, "view": level}));
    let e = crate::element_json(&s.model, r["id"].as_u64().unwrap());
    assert_eq!(e["view"], json!(s.model.guid(level)));
    // Level 2's plan, while saying level 1, is refused.
    let upper = s.model.levels()[1].0;
    let e = fails(&mut s, "import_cad", json!({"cad": "plan", "level": level, "view": upper}));
    assert!(e.contains("another level"), "{e}");
    // A plan view of a level names its level too.
    let pv = run(&mut s, "duplicate_view", json!({"view": upper}))["id"].as_u64().unwrap();
    let r = run(&mut s, "import_cad", json!({"cad": "plan", "view": pv}));
    let e = crate::element_json(&s.model, r["id"].as_u64().unwrap());
    assert_eq!((e["view"].clone(), e["level"].clone()), (json!(s.model.guid(pv)), json!(s.model.guid(upper))));
}

#[test]
fn an_import_moves_turns_copies_and_refuses_to_mirror() {
    let mut s = Session::new();
    let id = run(&mut s, "import_cad", json!({"path": file("move", "plan.dxf", &plan())}))["id"].as_u64().unwrap();
    run(&mut s, "move", json!({"ids": [id], "by": [100, 200]}));
    run(&mut s, "rotate", json!({"ids": [id], "about": [100, 200], "angle": 90}));
    let e = one(&mut s);
    assert_eq!((&e["at"], e["angle"].as_f64()), (&json!([100.0, 200.0]), Some(90.0)), "{e}");
    assert!(near(&e["extents"], [[-2900.0, -4800.0], [3100.0, 5200.0]]), "{e}");
    let err = fails(&mut s, "mirror", json!({"ids": [id], "axis": [[0, 0], [0, 1000]]}));
    assert!(err.contains("can't be mirrored"), "{err}");
    let copies = run(&mut s, "copy", json!({"ids": [id], "by": [20000, 0]}));
    assert_eq!(run(&mut s, "elements", json!({"category": "cadimport"}))["count"], 2, "{copies}");
    assert_eq!(s.model.cads.len(), 1, "both place the one drawing");
}

#[test]
fn a_drawing_goes_when_nothing_places_it_and_undo_brings_it_back() {
    let mut s = Session::new();
    let id = run(&mut s, "import_cad", json!({"path": file("delete", "plan.dxf", &plan())}))["id"].as_u64().unwrap();
    let again = run(&mut s, "import_cad", json!({"cad": "plan", "at": [20000, 0]}))["id"].as_u64().unwrap();
    run(&mut s, "delete", json!({"ids": [id]}));
    assert_eq!(s.model.cads.len(), 1, "one still places it");
    run(&mut s, "delete", json!({"ids": [again]}));
    assert!(s.model.cads.is_empty());
    run(&mut s, "undo", json!({}));
    assert_eq!(s.model.cads.len(), 1);
    run(&mut s, "undo", json!({"count": 2}));
    run(&mut s, "undo", json!({}));
    assert!(s.model.cads.is_empty(), "before it came in");
}

#[test]
fn a_drawing_is_saved_with_the_project_and_opens_as_it_was_and_insert_brings_it() {
    let mut s = Session::new();
    let path = file("save", "plan.dxf", &plan());
    let id = run(&mut s, "import_cad", json!({"path": path, "angle": 30, "at": [100, 200], "colors": "invert"}))["id"].as_u64().unwrap();
    let before = (one(&mut s), s.model.cads.clone());
    let project = dir("save").join("project.bimcraft");
    run(&mut s, "save", json!({"path": project}));
    let text = crate::bimc::read_to_string(&project).unwrap();
    let saved: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(saved["format"], json!(crate::model::PREVIOUS_FORMAT));
    assert!(saved["cads"]["plan"]["dxf"].is_string() && saved["cads"]["plan"]["source"] == "plan.dxf", "{}", saved["cads"]);
    assert!(saved["library"].to_string().contains("\"cad\""), "the drawing is a library entry: {}", saved["library"]);
    let mut t = Session::new();
    run(&mut t, "open", json!({"path": project}));
    assert_eq!((one(&mut t), t.model.cads.clone()), before);
    // Insert from File brings the drawing with its import.
    let mut u = Session::new();
    run(&mut u, "insert", json!({"path": project, "ids": [id]}));
    assert_eq!((one(&mut u)["cad"].clone(), u.model.cads.get("plan")), (json!("plan"), s.model.cads.get("plan")));
}

#[test]
fn a_file_of_5_opens_and_what_a_file_holds_of_a_drawing_is_checked_as_it_is_read() {
    // A file of 5 or 6 holds no drawing: it opens, and is this build's format once read.
    let mut s = Session::new();
    run(&mut s, "wall", json!({"points": [[0, 0], [4000, 0]]}));
    let mut v: Value = serde_json::from_str(&s.model.to_json().unwrap()).unwrap();
    for older in [5, 6] {
        v["format"] = json!(older);
        let (m, left_out) = Model::read(&v.to_string()).unwrap();
        assert_eq!((m.format, left_out.len()), (crate::model::FORMAT, 0));
    }
    // A drawing whose data isn't base64, isn't zlib, or isn't a DXF is refused, saying whose it is.
    run(&mut s, "import_cad", json!({"path": file("read", "plan.dxf", &plan())}));
    let good: Value = serde_json::from_str(&s.model.to_json().unwrap()).unwrap();
    for (data, says) in [
        (json!("!!!"), "base64"),
        (json!("aGVsbG8="), "zlib"),
        (json!(crate::files::base64(&crate::cloud::deflate(b"0\nEOF\n"))), "ENTITIES"),
    ] {
        let mut bad = good.clone();
        bad["cads"]["plan"]["dxf"] = data;
        let e = Model::read(&bad.to_string()).unwrap_err();
        assert!(e.contains(says), "{e}");
    }
    // More drawings than a project holds is refused before the extra one is unpacked.
    let mut many = good.clone();
    for i in 0..crate::cad::MAX_CADS {
        many["cads"][format!("copy {i}")] = good["cads"]["plan"].clone();
    }
    let e = Model::read(&many.to_string()).unwrap_err();
    assert!(e.contains("CAD drawings") && e.contains(&crate::cad::MAX_CADS.to_string()), "{e}");
    // An import of a drawing the project doesn't hold is refused by the check.
    let mut orphan = good.clone();
    orphan["cads"] = json!({});
    let (m, _) = Model::read(&orphan.to_string()).unwrap();
    let e = m.check().unwrap_err();
    assert!(e.contains("no CAD drawing named `plan`"), "{e}");
}

#[test]
fn layers_are_hidden_and_shown_everywhere_or_in_one_view() {
    let mut s = Session::new();
    let id = run(&mut s, "import_cad", json!({"path": file("layers", "plan.dxf", &plan())}))["id"].as_u64().unwrap();
    let shown = |r: &Value| -> Vec<(String, bool)> {
        r["layers"].as_array().unwrap().iter().map(|l| (l["name"].as_str().unwrap().to_string(), l["shown"].as_bool().unwrap())).collect()
    };
    let r = run(&mut s, "cad_layers", json!({"id": id}));
    assert_eq!(shown(&r), [("WALLS".into(), true), ("FURN".into(), false), ("TEXT".into(), true)]);
    assert_eq!(r["layers"][0]["color"], json!([255, 0, 0]));
    let r = run(&mut s, "cad_layers", json!({"id": id, "hide": ["TEXT"], "show": ["FURN"]}));
    assert_eq!(shown(&r), [("WALLS".into(), true), ("FURN".into(), true), ("TEXT".into(), false)]);
    // In one view: its graphics, by the drawing's name.
    let level = s.model.levels()[0].0;
    let r = run(&mut s, "cad_layers", json!({"id": id, "view": level, "hide": ["WALLS"]}));
    assert_eq!(r["layers"][0]["shown_in_view"], false);
    assert_eq!(r["layers"][1]["shown_in_view"], true);
    let g = crate::graphics::graphics_of(&s.model, level).unwrap();
    assert_eq!(g.layers.get("plan").map(|l| l.iter().cloned().collect::<Vec<_>>()), Some(vec!["WALLS".to_string()]));
    run(&mut s, "undo", json!({}));
    assert!(crate::graphics::graphics_of(&s.model, level).unwrap().layers.is_empty());
    // Visibility/Graphics says the same, and its reply lists them.
    let r = run(&mut s, "graphics", json!({"view": level, "layers": {"plan": ["FURN", "TEXT"]}}));
    assert_eq!(r["layers"], json!({"plan": ["FURN", "TEXT"]}));
    // A file holds the drawing by its GUID, and opens with it named again.
    let text = s.model.to_json().unwrap();
    let guid = s.model.library.guid(&crate::library::Kind::Cad, "plan").unwrap().to_string();
    assert!(text.contains(&format!("\"{guid}\":")), "keyed by GUID");
    let (m, _) = Model::read(&text).unwrap();
    assert_eq!(crate::graphics::graphics_of(&m, level).unwrap().layers.keys().collect::<Vec<_>>(), ["plan"]);
    let r = run(&mut s, "graphics", json!({"view": level, "layers": {"plan": null}}));
    assert_eq!(r["layers"], json!({}));
    for (p, says) in [
        (json!({"view": level, "layers": {"plan": ["NOPE"]}}), "NOPE"),
        (json!({"view": level, "layers": {"other": ["WALLS"]}}), "other"),
        (json!({"view": level, "layers": {"plan": [5]}}), "by name"),
        (json!({"view": level, "layers": 5}), "`layers`"),
    ] {
        let e = fails(&mut s, "graphics", p.clone());
        assert!(e.contains(says), "{p}: {e}");
    }
    for (p, says) in [
        (json!({"id": id, "hide": ["NOPE"]}), "no layer `NOPE`"),
        (json!({"id": id, "hide": ["FURN"], "show": ["FURN"]}), "in `hide` and in `show`"),
        (json!({"id": level}), "isn't a CAD import"),
        (json!({}), "`id`"),
    ] {
        let e = fails(&mut s, "cad_layers", p.clone());
        assert!(e.contains(says), "{p}: {e}");
    }
    // The drawing gone, no view hides its layers.
    run(&mut s, "graphics", json!({"view": level, "layers": {"plan": ["FURN"]}}));
    run(&mut s, "delete", json!({"ids": [id]}));
    assert!(crate::graphics::graphics_of(&s.model, level).unwrap().layers.is_empty());
}

#[test]
fn a_linked_drawing_is_read_again_by_reload_and_by_opening_the_project() {
    let mut s = Session::new();
    let path = file("link", "plan.dxf", &plan());
    run(&mut s, "import_cad", json!({"path": path, "link": true}));
    assert_eq!(one(&mut s)["linked"].as_str(), Some(path.as_str()));
    assert_eq!(run(&mut s, "reload_cad", json!({"cad": "plan"}))["changed"], false);
    // The file changes: one more line.
    let more = plan().replace("0\nENDSEC\n0\nEOF", &(line("WALLS", (0.0, 0.0), (10.0, 6.0)) + "0\nENDSEC\n0\nEOF"));
    std::fs::write(&path, &more).unwrap();
    let r = run(&mut s, "reload_cad", json!({"cad": "plan"}));
    assert_eq!((r["changed"].as_bool(), r["entities"].as_u64()), (Some(true), Some(7)));
    run(&mut s, "undo", json!({}));
    assert_eq!(s.model.cads["plan"].dxf().entities.len(), 6, "undo takes the reload back");
    // Saved, then the file changes again: opening reads it.
    let project = dir("link").join("project.bimcraft");
    run(&mut s, "save", json!({"path": project}));
    let mut t = Session::new();
    run(&mut t, "open", json!({"path": project}));
    assert_eq!(t.model.cads["plan"].dxf().entities.len(), 7);
    // Its file gone, the project keeps what it holds and says so.
    std::fs::remove_file(&path).unwrap();
    let r = run(&mut t, "open", json!({"path": project}));
    assert_eq!(t.model.cads["plan"].dxf().entities.len(), 6, "what the project file holds");
    assert_eq!(r["cads_not_reloaded"][0]["cad"], "plan", "{r}");
    // An imported (not linked) drawing has no file to read again.
    let mut u = Session::new();
    run(&mut u, "import_cad", json!({"path": file("link", "other.dxf", &plan())}));
    let e = fails(&mut u, "reload_cad", json!({"cad": "other"}));
    assert!(e.contains("isn't linked"), "{e}");
}

#[test]
fn query_names_the_entity_nearest_a_point() {
    let mut s = Session::new();
    let id = run(&mut s, "import_cad", json!({"path": file("query", "plan.dxf", &plan()), "position": "origin"}))["id"].as_u64().unwrap();
    let r = run(&mut s, "cad_query", json!({"id": id, "at": [5000, 30]}));
    assert_eq!(
        (r["kind"].as_str(), r["layer"].as_str(), &r["color"], r["distance"].as_f64()),
        (Some("line"), Some("WALLS"), &json!([255, 0, 0]), Some(30.0)),
        "{r}"
    );
    // FURN is hidden: its line isn't found, the wall's is further off.
    assert_eq!(run(&mut s, "cad_query", json!({"id": id, "at": [1500, 1000], "reach": 50}))["found"], false);
    assert_eq!(run(&mut s, "cad_query", json!({"id": id, "at": [1000, 5000]}))["kind"], "text");
}

#[test]
fn stray_entities_far_off_are_counted_and_left_out_of_its_extents() {
    // The bulk: a 10 m by 6 m room of many short lines, and one line a hundred kilometres away.
    let mut entities: String = (0..40).map(|i| line("WALLS", (f64::from(i) * 0.25, 0.0), (f64::from(i) * 0.25 + 0.25, 6.0))).collect();
    entities += &line("JUNK", (100_000.0, 100_000.0), (100_001.0, 100_000.0));
    let mut s = Session::new();
    let r = run(&mut s, "import_cad", json!({"path": file("far", "plan.dxf", &dxf("6", &[], &entities))}));
    assert_eq!(r["far"], 1, "{r}");
    assert!(r["warning"].as_str().is_some_and(|w| w.contains("far from the rest")), "{r}");
    assert!(near(&r["extents"], [[-5000.0, -3000.0], [5000.0, 3000.0]]), "the bulk's, centred: {r}");
    // So placed far away, what's past the model's reach is refused.
    let e = fails(&mut s, "import_cad", json!({"cad": "plan", "at": [1e9, 0]}));
    assert!(e.contains("place it nearer"), "{e}");
}

// ---------- plans ----------

use crate::geom::P2;
use crate::prim::Rgb;
use crate::render;
use crate::snap::{Kind, Reach, Snaps, snap};

/// How many pixels of a drawing's PNG are `colour`'s.
fn drawn(d: &render::Drawing, colour: impl Fn(Rgb) -> bool) -> usize {
    let pm = tiny_skia::Pixmap::decode_png(&render::png(d).unwrap()).unwrap();
    pm.pixels().iter().map(|p| p.demultiply()).filter(|p| colour(Rgb(p.red(), p.green(), p.blue()))).count()
}

/// Red, or a thin red line's pixels on the paper: the finest pen is less than a pixel wide in a plan fitted to the drawing.
fn reddish(c: Rgb) -> bool {
    c.0 > 200 && i32::from(c.0) - i32::from(c.1) > 40 && c.1.abs_diff(c.2) < 20
}

fn greenish(c: Rgb) -> bool {
    c.1 > 200 && i32::from(c.1) - i32::from(c.0) > 40 && c.0.abs_diff(c.2) < 20
}

fn levels(s: &Session) -> (u64, u64) {
    let l = s.model.levels();
    (l[0].0, l[1].0)
}

#[test]
fn a_plan_of_its_level_draws_it_in_its_colours_and_picks_it_as_one() {
    let mut s = Session::new();
    let id = run(&mut s, "import_cad", json!({"path": file("draw", "plan.dxf", &plan()), "position": "origin"}))["id"].as_u64().unwrap();
    let (one, two) = levels(&s);
    let d = render::plan(&s.model, one, 600, 600);
    let reds = drawn(&d, reddish);
    assert!(reds > 300, "the red walls: {reds}");
    assert_eq!(drawn(&d, greenish), 0, "FURN is off in its file");
    // Picked where its lines are, as one element; nothing between them.
    assert_eq!(d.pick(d.view.px(P2(5000.0, 0.0)), 3.0), Some(id));
    assert_eq!(d.pick(d.view.px(P2(5000.0, 3000.0)), 3.0), None);
    // Its note is lettered.
    assert!(d.owners.iter().zip(&d.parts).any(|(o, p)| *o == Some(id) && *p == render::Part::Text), "the note");
    // Level 2's plan doesn't show it.
    assert!(!render::plan(&s.model, two, 600, 600).owners.contains(&Some(id)));
    // All its layers: the furniture too.
    run(&mut s, "cad_layers", json!({"id": id, "show": ["FURN"]}));
    assert!(drawn(&render::plan(&s.model, one, 600, 600), greenish) > 10);
    // In black, no colour at all.
    run(&mut s, "modify", json!({"id": id, "colors": "black"}));
    let d = render::plan(&s.model, one, 600, 600);
    assert_eq!((drawn(&d, reddish), drawn(&d, greenish)), (0, 0));
    // Inverted, red is cyan.
    run(&mut s, "modify", json!({"id": id, "colors": "invert"}));
    let cyan = |c: Rgb| c.2 > 200 && c.1 > 200 && i32::from(c.2) - i32::from(c.0) > 40;
    assert!(drawn(&render::plan(&s.model, one, 600, 600), cyan) > 300);
}

#[test]
fn a_view_hides_its_layers_or_all_of_it_and_current_view_only_is_that_view() {
    let mut s = Session::new();
    let path = file("hide", "plan.dxf", &plan());
    let id = run(&mut s, "import_cad", json!({"path": path, "position": "origin"}))["id"].as_u64().unwrap();
    let (one, _) = levels(&s);
    let other = run(&mut s, "duplicate_view", json!({"view": one}))["id"].as_u64().unwrap();
    // Level 1's plan hides WALLS; the plan view of the same level still shows them.
    run(&mut s, "cad_layers", json!({"id": id, "view": one, "hide": ["WALLS"]}));
    assert_eq!(drawn(&render::plan(&s.model, one, 600, 600), reddish), 0);
    assert!(drawn(&render::plan(&s.model, other, 600, 600), reddish) > 300);
    // The category hidden in a view, as Revit's Imported Categories.
    run(&mut s, "graphics", json!({"view": other, "categories": {"cadimport": {"hidden": true}}}));
    assert!(!render::plan(&s.model, other, 600, 600).owners.contains(&Some(id)));
    // Current view only: in that plan, not in the other plan of its level.
    let mut t = Session::new();
    let (one, _) = levels(&t);
    let other = run(&mut t, "duplicate_view", json!({"view": one}))["id"].as_u64().unwrap();
    let id = run(&mut t, "import_cad", json!({"path": path, "view": other}))["id"].as_u64().unwrap();
    assert!(render::plan(&t.model, other, 600, 600).owners.contains(&Some(id)));
    assert!(!render::plan(&t.model, one, 600, 600).owners.contains(&Some(id)));
    // It goes with its view, and its drawing with it.
    run(&mut t, "delete", json!({"ids": [other]}));
    assert!(t.model.elements.get(id).is_none() && t.model.cads.is_empty());
}

#[test]
fn a_hatch_fills_text_is_aligned_and_a_dashed_layer_draws_dashed() {
    // A solid square, a note centred on a point, and a dashed line, in mm.
    let solid = pairs(&[
        (0, "SOLID"),
        (8, "FILL"),
        (62, "5"),
        (10, "0"),
        (20, "0"),
        (11, "1000"),
        (21, "0"),
        (12, "0"),
        (22, "1000"),
        (13, "1000"),
        (23, "1000"),
    ]);
    let note =
        pairs(&[(0, "TEXT"), (8, "0"), (10, "0"), (20, "0"), (11, "3000"), (21, "500"), (40, "200"), (72, "1"), (73, "2"), (1, "MID")]);
    let dashed = pairs(&[(0, "LINE"), (8, "0"), (6, "DASHED"), (10, "0"), (20, "-2000"), (11, "4000"), (21, "-2000")]);
    let ltype = pairs(&[(0, "TABLE"), (2, "LTYPE"), (0, "LTYPE"), (2, "DASHED"), (49, "200"), (49, "-100"), (0, "ENDTAB")]);
    let text = dxf("4", &[], &(solid + &note + &dashed)).replace("0\nSECTION\n2\nTABLES\n", &format!("0\nSECTION\n2\nTABLES\n{ltype}"));
    let mut s = Session::new();
    let id = run(&mut s, "import_cad", json!({"path": file("hatch", "detail.dxf", &text), "position": "origin"}))["id"].as_u64().unwrap();
    let (one, _) = levels(&s);
    let d = render::plan(&s.model, one, 800, 800);
    let blue = |c: Rgb| c.2 > 200 && c.0 < 60 && c.1 < 60;
    // The square is a metre a side: filled through.
    let side = 1000.0 * d.view.scale;
    assert!(drawn(&d, blue) as f64 > side * side * 0.8, "{} of {}", drawn(&d, blue), side * side);
    // The note's middle is on its point: its strokes lie either side of it.
    let (x, y) = d.view.px(P2(3000.0, 500.0));
    let strokes: Vec<(f32, f32)> = d
        .prims
        .iter()
        .zip(&d.parts)
        .zip(&d.owners)
        .filter(|((_, part), o)| **part == render::Part::Text && **o == Some(id))
        .flat_map(|((p, _), _)| p.points())
        .collect();
    let (lo, hi) = strokes.iter().fold((f32::MAX, f32::MIN), |(lo, hi), p| (lo.min(p.0), hi.max(p.0)));
    assert!(lo < x && hi > x && ((lo + hi) / 2.0 - x).abs() < 3.0, "{lo} {hi} about {x}");
    let (top, bottom) = strokes.iter().fold((f32::MAX, f32::MIN), |(lo, hi), p| (lo.min(p.1), hi.max(p.1)));
    assert!(((top + bottom) / 2.0 - y).abs() < 3.0, "{top} {bottom} about {y}");
    // The dashed line carries its dashes, scaled to the view.
    let dash = d.prims.iter().find_map(|p| match p {
        render::Prim::Line { dash: Some(dash), pts, .. } if pts.len() == 2 => Some(dash.clone()),
        _ => None,
    });
    let k = d.view.scale as f32;
    assert!(
        dash.as_deref().is_some_and(|d| d.len() == 2 && (d[0] - 200.0 * k).abs() < 0.01 && (d[1] - 100.0 * k).abs() < 0.01),
        "{dash:?}"
    );
}

#[test]
fn a_plan_snaps_to_an_imports_ends_middles_crossings_and_centres_so_walls_can_be_traced() {
    let mut s = Session::new();
    let circle = pairs(&[(0, "CIRCLE"), (8, "WALLS"), (10, "20"), (20, "3"), (40, "0.5")]);
    let text = plan().replace("0\nENDSEC\n0\nEOF", &(circle + &line("WALLS", (2.0, -1.0), (2.0, 7.0)) + "0\nENDSEC\n0\nEOF"));
    run(&mut s, "import_cad", json!({"path": file("snap", "plan.dxf", &text), "position": "origin", "at": [1000, 1000]}));
    let (one, two) = levels(&s);
    let reach = Reach { point: 100.0, line: 100.0 };
    let at = |s: &Session, level: u64, p: P2| snap(&s.model, level, p, reach, &[], false, &Snaps::default());
    let f = at(&s, one, P2(1030.0, 1020.0));
    assert_eq!((f.kind, f.at), (Kind::Endpoint, P2(1000.0, 1000.0)), "a corner: {f:?}");
    let f = at(&s, one, P2(6020.0, 990.0));
    assert_eq!((f.kind, f.at), (Kind::Midpoint, P2(6000.0, 1000.0)), "{f:?}");
    let f = at(&s, one, P2(3020.0, 7010.0));
    assert_eq!((f.kind, f.at), (Kind::Intersection, P2(3000.0, 7000.0)), "the cross line and the north wall: {f:?}");
    let f = at(&s, one, P2(21_020.0, 4_030.0));
    assert_eq!((f.kind, f.at), (Kind::Centre, P2(21_000.0, 4_000.0)), "{f:?}");
    assert_eq!(at(&s, two, P2(1030.0, 1020.0)).kind, Kind::Free, "Level 2 has no import");
    // FURN, off in its file, isn't snapped to; a layer hidden isn't either.
    assert_eq!(at(&s, one, P2(2030.0, 2010.0)).kind, Kind::Free, "FURN's end");
    let id = run(&mut s, "elements", json!({"category": "cadimport"}))["elements"][0]["id"].clone();
    run(&mut s, "cad_layers", json!({"id": id, "hide": ["WALLS"]}));
    assert_eq!(at(&s, one, P2(1030.0, 1020.0)).kind, Kind::Free);
    run(&mut s, "cad_layers", json!({"id": id, "show": ["WALLS"]}));
    // A wall traced from corner to corner of the drawing lies on its line.
    let (a, b) = (at(&s, one, P2(1020.0, 1010.0)).at, at(&s, one, P2(10_990.0, 1020.0)).at);
    run(&mut s, "wall", json!({"points": [[a.0, a.1], [b.0, b.1]]}));
    let w = &run(&mut s, "elements", json!({"category": "wall"}))["elements"][0];
    assert_eq!((&w["start"], &w["end"]), (&json!([1000.0, 1000.0]), &json!([11000.0, 1000.0])));
}

#[test]
fn a_plan_fits_to_its_imports_as_to_the_rest_it_shows() {
    let mut s = Session::new();
    let id = run(&mut s, "import_cad", json!({"path": file("fit", "plan.dxf", &plan()), "at": [80_000, -40_000]}))["id"].as_u64().unwrap();
    let (one, two) = levels(&s);
    let d = render::plan(&s.model, one, 600, 600);
    assert!(drawn(&d, reddish) > 300, "the plan is fitted to the drawing, far from the origin");
    assert!(d.pick(d.view.px(P2(80_000.0, -43_000.0)), 3.0) == Some(id), "its south wall is on screen");
    // A plan of another level, or one an import isn't in, isn't fitted to it.
    assert!(render::plan_shows(&s.model, two).is_empty());
    let other = run(&mut s, "duplicate_view", json!({"view": one}))["id"].as_u64().unwrap();
    let mut t = Session::new();
    let (one, _) = levels(&t);
    let other_t = run(&mut t, "duplicate_view", json!({"view": one}))["id"].as_u64().unwrap();
    run(&mut t, "import_cad", json!({"path": file("fit", "plan.dxf", &plan()), "view": other_t, "at": [80_000, 0]}));
    assert!(render::plan_shows(&t.model, one).is_empty());
    assert!(!render::plan_shows(&t.model, other_t).is_empty());
    assert!(!render::plan_shows(&s.model, other).is_empty());
}

/// A site in metres: a building of 4 loose lines on A-WALL, its label (an MTEXT) on A-AREA-IDEN, its solid hatch on
/// A-AREA-PATT, a parking bay (a block of 4 lines on layer 0) placed twice on C-PRKG, once turned a quarter, and a kerb's arc on
/// A-FLOR, which its file has off. Entities 0 to 3 are the walls, 4 the label, 5 the hatch, 6 to 9 and 10 to 13 the bays, 14
/// the arc.
fn site() -> String {
    let walls: String = [((0.0, 0.0), (10.0, 0.0)), ((10.0, 0.0), (10.0, 6.0)), ((10.0, 6.0), (0.0, 6.0)), ((0.0, 6.0), (0.0, 0.0))]
        .iter()
        .map(|(a, b)| line("A-WALL", *a, *b))
        .collect();
    let label = pairs(&[(0, "MTEXT"), (8, "A-AREA-IDEN"), (10, "5"), (20, "3"), (40, "0.5"), (71, "7"), (1, "Residential A")]);
    let mut hatch = pairs(&[(0, "HATCH"), (8, "A-AREA-PATT"), (2, "SOLID"), (70, "1"), (91, "1"), (92, "2"), (72, "0"), (73, "1")]);
    hatch += &pairs(&[(93, "4"), (10, "0"), (20, "0"), (10, "10"), (20, "0"), (10, "10"), (20, "6"), (10, "0"), (20, "6"), (97, "0")]);
    let bay: String = [((0.0, 0.0), (2.5, 0.0)), ((2.5, 0.0), (2.5, 5.0)), ((2.5, 5.0), (0.0, 5.0)), ((0.0, 5.0), (0.0, 0.0))]
        .iter()
        .map(|(a, b)| line("0", *a, *b))
        .collect();
    let blocks = pairs(&[(0, "BLOCK"), (8, "0"), (2, "BAY"), (70, "0"), (10, "0"), (20, "0")]) + &bay + &pairs(&[(0, "ENDBLK")]);
    let bays = pairs(&[(0, "INSERT"), (8, "C-PRKG"), (2, "BAY"), (10, "20"), (20, "0")])
        + &pairs(&[(0, "INSERT"), (8, "C-PRKG"), (2, "BAY"), (10, "30"), (20, "0"), (50, "90")]);
    let kerb = pairs(&[(0, "ARC"), (8, "A-FLOR"), (10, "15"), (20, "10"), (40, "2"), (50, "0"), (51, "90")]);
    let layers = [
        ("0", "7", false),
        ("A-WALL", "1", false),
        ("A-AREA-IDEN", "7", false),
        ("A-AREA-PATT", "8", false),
        ("C-PRKG", "3", false),
        ("A-FLOR", "4", true),
    ];
    dxf_blocks("6", &layers, &blocks, &(walls + &label + &hatch + &bays + &kerb))
}

/// The site brought in in metres, its origin on (1000, 2000), turned a quarter: a point (x, y) of it is at
/// (1000 - 1000 y, 2000 + 1000 x) in the model.
fn read_site(test: &str) -> (Session, u64) {
    let mut s = Session::new();
    let r =
        run(&mut s, "import_cad", json!({"path": file(test, "site.dxf", &site()), "position": "origin", "at": [1000, 2000], "angle": 90}));
    let id = r["id"].as_u64().unwrap();
    (s, id)
}

/// The items of a read, an entity by its `n` and a block by `b` and its number.
fn ns(r: &Value) -> Vec<Value> {
    r["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| if i["kind"] == "block" { json!(format!("b{}", i["b"])) } else { i["n"].clone() })
        .collect()
}

#[test]
fn read_without_a_filter_sums_up_the_drawing_in_the_model() {
    let (mut s, id) = read_site("read-sum");
    let r = run(&mut s, "cad_read", json!({"id": id}));
    assert_eq!(
        (r["id"].as_u64(), r["cad"].as_str(), r["unit"].as_str(), r["entities"].as_u64()),
        (Some(id), Some("site"), Some("m"), Some(15)),
        "{r}"
    );
    // Its extents: the bulk, turned and placed.
    assert_eq!(r["extents"], json!([[-11000.0, 2000.0], [1000.0, 32000.0]]), "{r}");
    // The layers that have entities, most first; a block's placements counted as `block` besides its entities.
    assert_eq!(
        r["layers"],
        json!([
            {"name": "C-PRKG", "shown": true, "kinds": {"line": 8, "block": 2}},
            {"name": "A-WALL", "shown": true, "kinds": {"line": 4}},
            {"name": "A-AREA-IDEN", "shown": true, "kinds": {"text": 1}},
            {"name": "A-AREA-PATT", "shown": true, "kinds": {"hatch": 1}},
            {"name": "A-FLOR", "shown": false, "kinds": {"arc": 1}},
        ]),
        "{r}"
    );
    assert_eq!(r["blocks"], json!([{"name": "BAY", "count": 2, "size": [2500.0, 5000.0]}]));
    assert_eq!(r["texts"], json!([{"n": 4, "text": "Residential A", "layer": "A-AREA-IDEN", "at": [-2000.0, 7000.0], "height": 500.0}]));
    assert_eq!(r["texts_total"], 1);
}

#[test]
fn read_lists_what_matches_in_model_millimetres_a_block_as_one_item_unless_exploded() {
    let (mut s, id) = read_site("read-list");
    // Everything, in file order: each bay one block item.
    let r = run(&mut s, "cad_read", json!({"id": id, "start": 0}));
    assert_eq!((r["total"].as_u64(), r["start"].as_u64(), &r["next"]), (Some(9), Some(0), &Value::Null), "{r}");
    assert_eq!(ns(&r), [json!(0), json!(1), json!(2), json!(3), json!(4), json!(5), json!("b0"), json!("b1"), json!(14)]);
    let items = &r["items"];
    assert_eq!(items[0], json!({"n": 0, "kind": "line", "layer": "A-WALL", "points": [[1000.0, 2000.0], [1000.0, 12000.0]]}));
    assert_eq!(
        items[4],
        json!({"n": 4, "kind": "text", "layer": "A-AREA-IDEN", "text": "Residential A", "at": [-2000.0, 7000.0], "height": 500.0, "angle": 90.0})
    );
    assert_eq!(
        items[5],
        json!({"n": 5, "kind": "hatch", "layer": "A-AREA-PATT", "solid": true,
               "rings": [[[1000.0, 2000.0], [1000.0, 12000.0], [-5000.0, 12000.0], [-5000.0, 2000.0]]]})
    );
    assert_eq!(
        items[6],
        json!({"kind": "block", "b": 0, "name": "BAY", "layer": "C-PRKG", "at": [1000.0, 22000.0], "angle": 90.0, "scale": [1.0, 1.0],
               "corners": [[1000.0, 22000.0], [1000.0, 24500.0], [-4000.0, 24500.0], [-4000.0, 22000.0]], "entities": [6, 10]})
    );
    // The bay turned a quarter in the file, a half in the model: its box in its own frame, from its base.
    assert_eq!(
        items[7],
        json!({"kind": "block", "b": 1, "name": "BAY", "layer": "C-PRKG", "at": [1000.0, 32000.0], "angle": 180.0, "scale": [1.0, 1.0],
               "corners": [[1000.0, 32000.0], [-1500.0, 32000.0], [-1500.0, 27000.0], [1000.0, 27000.0]], "entities": [10, 14]})
    );
    assert_eq!(
        items[8],
        json!({"n": 14, "kind": "arc", "layer": "A-FLOR", "c": [-9000.0, 17000.0], "r": 2000.0, "start": 90.0, "end": 180.0})
    );
    // Exploded, the bays' lines one by one, on their insert's layer.
    let r = run(&mut s, "cad_read", json!({"id": id, "start": 0, "explode": true}));
    assert_eq!(r["total"], 15, "{r}");
    assert_eq!(r["items"][10], json!({"n": 10, "kind": "line", "layer": "C-PRKG", "points": [[1000.0, 32000.0], [-1500.0, 32000.0]]}));
    // `n` is the drawing's: what the project holds names the same entity.
    let held = s.model.cads["site"].dxf();
    assert!(matches!(held.entity(10).unwrap().shape, crate::dxf::Shape::Line(..)) && held.entity(14).unwrap().layer == "A-FLOR");
}

#[test]
fn read_filters_by_layer_kind_and_box_and_pages_with_next() {
    let (mut s, id) = read_site("read-filter");
    let r = run(&mut s, "cad_read", json!({"id": id, "layers": ["a-wall"]}));
    assert_eq!((ns(&r), &r["next"]), (vec![json!(0), json!(1), json!(2), json!(3)], &Value::Null), "case aside: {r}");
    let r = run(&mut s, "cad_read", json!({"id": id, "kinds": ["line"]}));
    assert_eq!(r["total"], 4, "a block's lines come in its block item: {r}");
    let r = run(&mut s, "cad_read", json!({"id": id, "kinds": ["line"], "explode": true}));
    assert_eq!(r["total"], 12, "{r}");
    let r = run(&mut s, "cad_read", json!({"id": id, "kinds": ["block"]}));
    assert_eq!(ns(&r), [json!("b0"), json!("b1")]);
    let r = run(&mut s, "cad_read", json!({"id": id, "kinds": ["block"], "explode": true}));
    assert_eq!(r["total"], 0, "exploded, there are no block items: {r}");
    let r = run(&mut s, "cad_read", json!({"id": id, "layers": ["C-PRKG", "A-FLOR"], "kinds": ["arc", "block"]}));
    assert_eq!(ns(&r), [json!("b0"), json!("b1"), json!(14)]);
    // What touches a box, in model mm (its corners either way round): the arc by its sweep; the south wall, the west one and the
    // hatch; a block by its box.
    let r = run(&mut s, "cad_read", json!({"id": id, "box": [[-8000, 16000], [-9500, 17500]]}));
    assert_eq!(ns(&r), [json!(14)], "{r}");
    let r = run(&mut s, "cad_read", json!({"id": id, "box": [[0, 0], [2000, 3000]]}));
    assert_eq!(ns(&r), [json!(0), json!(3), json!(5)], "{r}");
    let r = run(&mut s, "cad_read", json!({"id": id, "box": [[0, 23000], [100, 23100]]}));
    assert_eq!(ns(&r), [json!("b0")], "{r}");
    // Pages.
    let r = run(&mut s, "cad_read", json!({"id": id, "start": 0, "limit": 4}));
    assert_eq!((ns(&r).len(), r["next"].as_u64(), r["total"].as_u64()), (4, Some(4), Some(9)), "{r}");
    let r = run(&mut s, "cad_read", json!({"id": id, "start": 8, "limit": 4}));
    assert_eq!((ns(&r), &r["next"]), (vec![json!(14)], &Value::Null), "{r}");
    let r = run(&mut s, "cad_read", json!({"id": id, "start": 100}));
    assert_eq!((r["items"].as_array().map(Vec::len), &r["next"], r["total"].as_u64()), (Some(0), &Value::Null, Some(9)));
    // `limit` alone still sums up.
    assert!(run(&mut s, "cad_read", json!({"id": id, "limit": 3})).get("blocks").is_some());
    for (p, says) in [
        (json!({"id": id, "layers": ["NOPE"]}), "no layer `NOPE` (it has: 0, A-WALL"),
        (json!({"id": id, "layers": "A-WALL"}), "`layers`"),
        (json!({"id": id, "layers": [5]}), "`layers`"),
        (json!({"id": id, "kinds": ["spline"]}), "line, polyline, circle, arc, point, text, hatch, block"),
        (json!({"id": id, "kinds": "line"}), "`kinds`"),
        (json!({"id": id, "box": [[0, 0]]}), "`box`"),
        (json!({"id": id, "box": [[0, 0], [1e300, 0]]}), "`box`"),
        (json!({"id": id, "start": -1}), "`start`"),
        (json!({"id": id, "start": 0.5}), "`start`"),
        (json!({"id": id, "limit": 0}), "`limit`"),
        (json!({"id": id, "limit": 5001}), "`limit`"),
        (json!({"id": id, "explode": "yes"}), "`explode`"),
        (json!({"id": id, "layer": ["A-WALL"]}), "`layer` isn't one of its parameters"),
        (json!({}), "`id`"),
        (json!({"id": 100000}), "isn't a CAD import"),
    ] {
        let e = fails(&mut s, "cad_read", p.clone());
        assert!(e.starts_with("cad_read: ") && e.contains(says), "{p}: {e}");
    }
}

#[test]
fn read_takes_hostile_params_without_a_panic_or_a_change() {
    let (mut s, id) = read_site("read-hostile");
    let before = s.model.clone();
    for p in [
        json!(null),
        json!([]),
        json!("x"),
        json!({"id": u64::MAX}),
        json!({"id": id, "start": u64::MAX, "limit": 5000}),
        json!({"id": id, "start": 1e300}),
        json!({"id": id, "limit": f64::MAX}),
        json!({"id": id, "limit": -1}),
        json!({"id": id, "box": [[f64::MAX, 0], [0, 0]]}),
        json!({"id": id, "box": [[1, 1], [1, 1]]}),
        json!({"id": id, "box": "x", "kinds": [null], "layers": [[]]}),
        json!({"id": id, "layers": vec!["A-WALL"; 100_000]}),
        json!({"id": id, "kinds": vec!["line"; 100_000]}),
        json!({"id": id, "layers": ["x".repeat(100_000)]}),
        json!({"id": id, "explode": true, "start": 0, "limit": 1}),
    ] {
        let _ = s.execute("cad_read", &p);
        assert_eq!(s.model.check(), Ok(()));
    }
    assert!(s.model == before, "reading changes nothing");
}

// ---------- Pick Lines: outlines and elements from an import's lines ----------

/// A site drawn in metres, as Revit exports one: a building of four loose lines on A-WALL with a fifth across it (entities 0
/// to 4), its labels inside (an MTEXT of two lines, 5 and 6, and a TEXT, 7), a ground hatch on Toposolid (8), and a road of a
/// line, an arc and a line on A-FLOR going nowhere (9 to 11).
fn site_plan() -> String {
    let walls: String = [((0.0, 0.0), (20.0, 0.0)), ((20.0, 0.0), (20.0, 10.0)), ((20.0, 10.0), (0.0, 10.0)), ((0.0, 10.0), (0.0, 0.0))]
        .iter()
        .map(|(a, b)| line("A-WALL", *a, *b))
        .collect();
    let across = line("A-WALL", (8.0, 0.0), (8.0, 10.0));
    let label = pairs(&[(0, "MTEXT"), (8, "A-TEXT"), (10, "14"), (20, "6"), (40, "0.5"), (71, "1"), (1, "Residential A\\P428.64 m²")]);
    let lobby = pairs(&[(0, "TEXT"), (8, "A-TEXT"), (10, "4"), (20, "5"), (40, "0.25"), (1, "Lobby")]);
    let hatch = pairs(&[
        (0, "HATCH"),
        (8, "Toposolid"),
        (2, "SOLID"),
        (70, "1"),
        (91, "1"),
        (92, "2"),
        (72, "0"),
        (73, "1"),
        (93, "4"),
        (10, "30"),
        (20, "0"),
        (10, "40"),
        (20, "0"),
        (10, "40"),
        (20, "8"),
        (10, "30"),
        (20, "8"),
        (97, "0"),
    ]);
    let road = line("A-FLOR", (0.0, -5.0), (20.0, -5.0))
        + &pairs(&[(0, "ARC"), (8, "A-FLOR"), (10, "20"), (20, "0"), (40, "5"), (50, "270"), (51, "360")])
        + &line("A-FLOR", (25.0, 0.0), (25.0, 3.0));
    let layers = [("A-WALL", "1", false), ("A-TEXT", "7", false), ("Toposolid", "3", false), ("A-FLOR", "8", false)];
    dxf("6", &layers, &(walls + &across + &label + &lobby + &hatch + &road))
}

/// A point of the site plan (metres) in the model (mm): brought in turned 30° about [5000, 2000], its origin there.
fn placed(x: f64, y: f64) -> [f64; 2] {
    let (sin, cos) = 30f64.to_radians().sin_cos();
    let (x, y) = (x * 1000.0, y * 1000.0);
    [5000.0 + x * cos - y * sin, 2000.0 + x * sin + y * cos]
}

fn site_session(test: &str) -> (Session, u64) {
    let mut s = Session::new();
    let path = file(test, "site.dxf", &site_plan());
    let r = run(&mut s, "import_cad", json!({"path": path, "position": "origin", "at": [5000, 2000], "angle": 30}));
    (s, r["id"].as_u64().unwrap())
}

fn has_point(ring: &Value, want: [f64; 2]) -> bool {
    ring.as_array()
        .unwrap()
        .iter()
        .any(|p| (p[0].as_f64().unwrap() - want[0]).abs() < 0.02 && (p[1].as_f64().unwrap() - want[1]).abs() < 0.02)
}

fn by_area(r: &Value) -> Vec<Value> {
    let mut v = r["outlines"].as_array().unwrap().clone();
    v.sort_by(|a, b| b["area"].as_f64().unwrap().total_cmp(&a["area"].as_f64().unwrap()));
    v
}

fn near2(v: &Value, p: [f64; 2]) -> bool {
    (v[0].as_f64().unwrap() - p[0]).abs() < 1e-6 && (v[1].as_f64().unwrap() - p[1]).abs() < 1e-6
}

#[test]
fn an_imports_lines_make_outlines_each_face_and_the_whole_with_the_labels_inside_in_model_coordinates() {
    let (mut s, id) = site_session("outlines");
    let r = run(&mut s, "cad_outlines", json!({"id": id, "layers": ["A-WALL"]}));
    assert_eq!((r["id"].as_u64(), r["cad"].as_str()), (Some(id), Some("site")), "{r}");
    let o = by_area(&r);
    assert_eq!(o.len(), 3, "the whole and its two faces: {r}");
    let areas: Vec<f64> = o.iter().map(|x| x["area"].as_f64().unwrap()).collect();
    assert!(areas.iter().zip([200e6, 120e6, 80e6]).all(|(a, b)| (a - b).abs() < 1.0), "{areas:?}");
    assert_eq!(o[0]["area_m2"], 200.0);
    assert_eq!((o[0]["whole"].as_bool(), o[1]["whole"].as_bool()), (Some(true), None), "{r}");
    for x in &o {
        assert_eq!((x["from"].as_str(), x["layer"].as_str()), (Some("lines"), Some("A-WALL")), "{x}");
    }
    assert_eq!(o[0]["entities"], json!([0, 1, 2, 3, 4]));
    assert_eq!(o[1]["entities"], json!([0, 1, 2, 4]));
    assert_eq!(o[2]["entities"], json!([0, 2, 3, 4]));
    // Placed: turned 30° about [5000, 2000], metres to mm, to the hundredth.
    for corner in [(0.0, 0.0), (20.0, 0.0), (20.0, 10.0), (0.0, 10.0)] {
        assert!(has_point(&o[0]["points"], placed(corner.0, corner.1)), "{corner:?} in {}", o[0]["points"]);
    }
    assert!(has_point(&o[2]["points"], placed(8.0, 10.0)) && !has_point(&o[2]["points"], placed(20.0, 0.0)));
    let x = o[0]["points"][1][0].as_f64().unwrap();
    assert_eq!((x * 100.0).round() / 100.0, x, "rounded to the hundredth");
    // The texts inside each: the whole has all, each face its own; each line of an MTEXT is a label.
    assert_eq!(o[0]["labels"], json!(["Residential A", "428.64 m²", "Lobby"]), "{r}");
    assert_eq!(o[1]["labels"], json!(["Residential A", "428.64 m²"]));
    assert_eq!(o[2]["labels"], json!(["Lobby"]));
    assert_eq!(r["open"], json!([]));
    // `min_area` (mm²) leaves the small face out.
    let r = run(&mut s, "cad_outlines", json!({"id": id, "layers": ["A-WALL"], "min_area": 100e6}));
    assert_eq!(by_area(&r).len(), 2, "{r}");
}

#[test]
fn a_hatch_is_an_outline_and_lines_going_nowhere_are_open_chains_and_picks_narrow_by_entity_and_box() {
    let (mut s, id) = site_session("open");
    // Everything it shows: the building's three, the hatch, and the road open.
    let r = run(&mut s, "cad_outlines", json!({"id": id}));
    let o = by_area(&r);
    assert_eq!(o.len(), 4, "{r}");
    let hatch = o.iter().find(|x| x["from"] == "hatch").unwrap();
    assert_eq!((hatch["area_m2"].as_f64(), hatch["layer"].as_str(), &hatch["entities"]), (Some(80.0), Some("Toposolid"), &json!([8])));
    assert!(hatch["labels"].as_array().unwrap().is_empty());
    let open = r["open"].as_array().unwrap();
    assert_eq!(open.len(), 1, "{r}");
    assert_eq!(open[0]["entities"], json!([9, 10, 11]));
    let pts = open[0]["points"].as_array().unwrap();
    let ends = json!([pts.first().unwrap(), pts.last().unwrap()]);
    assert!(has_point(&ends, placed(0.0, -5.0)) && has_point(&ends, placed(25.0, 3.0)), "{ends}");
    // By entity: the four outer lines alone make one outline.
    let r = run(&mut s, "cad_outlines", json!({"id": id, "entities": [0, 1, 2, 3]}));
    assert_eq!(by_area(&r).len(), 1, "{r}");
    assert!((by_area(&r)[0]["area"].as_f64().unwrap() - 200e6).abs() < 1.0);
    // By a box, model mm: only what lies wholly inside it, here the hatch.
    let corners = [placed(29.0, -1.0), placed(41.0, -1.0), placed(41.0, 9.0), placed(29.0, 9.0)];
    let lo = [corners.iter().map(|c| c[0]).fold(f64::MAX, f64::min), corners.iter().map(|c| c[1]).fold(f64::MAX, f64::min)];
    let hi = [corners.iter().map(|c| c[0]).fold(f64::MIN, f64::max), corners.iter().map(|c| c[1]).fold(f64::MIN, f64::max)];
    let r = run(&mut s, "cad_outlines", json!({"id": id, "box": [lo, hi]}));
    let from: Vec<Value> = r["outlines"].as_array().unwrap().iter().map(|x| x["from"].clone()).collect();
    assert_eq!(from, [json!("hatch")], "{r}");
}

#[test]
fn a_property_line_a_floor_a_toposolid_and_a_sub_division_take_their_boundary_from_the_lines_picked() {
    let (mut s, id) = site_session("boundary");
    let r = run(&mut s, "property_line", json!({"cad": {"id": id, "layers": ["A-WALL"]}}));
    assert_eq!(r["area_m2"], 200.0, "the whole of the building, not its faces: {r}");
    let r = run(&mut s, "floor", json!({"cad": {"id": id, "entities": [0, 1, 2, 3, 4]}, "offset": 100}));
    assert_eq!(r["area_m2"], 200.0, "{r}");
    let f = s.model.elements.get(r["id"].as_u64().unwrap()).unwrap().clone();
    let crate::model::Element::Floor(f) = f else { panic!("{f:?}") };
    let corner = placed(20.0, 10.0);
    assert!(f.boundary.iter().any(|p| (p.0 - corner[0]).abs() < 0.02 && (p.1 - corner[1]).abs() < 0.02), "{:?}", f.boundary);
    assert_eq!(f.level, s.model.guid(s.model.levels()[0].0), "the import's level");
    let r = run(&mut s, "floor", json!({"cad": {"id": id, "entities": [0, 2, 3, 4]}}));
    assert_eq!(r["area_m2"], 80.0, "a face picked by its lines alone, what runs on past it left out: {r}");
    let r = run(&mut s, "toposolid", json!({"cad": {"id": id, "layers": ["Toposolid"]}}));
    assert_eq!(r["area_m2"], 80.0, "{r}");
    let r = run(&mut s, "sub_division", json!({"cad": {"id": id, "layers": ["Toposolid"]}}));
    assert!((r["area_m2"].as_f64().unwrap() - 80.0).abs() < 0.01, "{r}");
}

#[test]
fn a_pick_that_makes_no_outline_or_several_says_so_and_points_to_cad_outlines() {
    let (mut s, id) = site_session("errors");
    let e = fails(&mut s, "floor", json!({"cad": {"id": id, "layers": ["A-FLOR"]}}));
    assert!(e.contains("no closed outline") && e.contains("cad_outlines"), "{e}");
    let e = fails(&mut s, "property_line", json!({"cad": {"id": id, "entities": [0, 1, 2, 3, 8]}}));
    assert!(e.contains("2 closed outlines") && e.contains("cad_outlines"), "{e}");
    let e = fails(&mut s, "floor", json!({"cad": {"id": id, "layers": ["A-WALL"]}, "boundary": [[0, 0], [1, 0], [1, 1]]}));
    assert!(e.contains("not both"), "{e}");
    let e = fails(&mut s, "wall", json!({"cad": {"id": id}, "points": [[0, 0], [1000, 0]]}));
    assert!(e.contains("not both"), "{e}");
    let e = fails(&mut s, "cad_outlines", json!({"id": id, "entities": [99]}));
    assert!(e.contains("no entity 99") && e.contains("it has 12"), "{e}");
    let e = fails(&mut s, "floor", json!({"cad": {"id": id, "colour": 5}}));
    assert!(e.contains("`colour`"), "{e}");
    let e = fails(&mut s, "floor", json!({"cad": {"id": id, "layers": ["NOPE"]}}));
    assert!(e.contains("no layer `NOPE`"), "{e}");
    let level = s.model.levels()[0].0;
    let e = fails(&mut s, "wall", json!({"cad": {"id": level}}));
    assert!(e.contains("isn't a CAD import"), "{e}");
    let e = fails(&mut s, "cad_outlines", json!({"id": id, "box": [[0, 0]]}));
    assert!(e.contains("`box`"), "{e}");
    let e = fails(&mut s, "cad_outlines", json!({"id": id, "min_area": -1}));
    assert!(e.contains("`min_area`"), "{e}");
    let e = fails(&mut s, "wall", json!({"cad": {"id": id, "layers": ["A-TEXT"]}}));
    assert!(e.contains("no line"), "{e}");
}

#[test]
fn walls_are_drawn_along_each_line_and_arc_picked_as_revits_pick_lines() {
    let (mut s, id) = site_session("walls");
    let r = run(&mut s, "wall", json!({"cad": {"id": id, "layers": ["A-WALL"]}, "height": 3000}));
    assert_eq!(r["ids"].as_array().unwrap().len(), 5, "{r}");
    let walls = run(&mut s, "elements", json!({"category": "wall"}));
    let w = &walls["elements"][0];
    assert!(near2(&w["start"], placed(0.0, 0.0)) && near2(&w["end"], placed(20.0, 0.0)), "{w}");
    // The road's arc is a wall that turns as it does, round the drawn arc's centre.
    let r = run(&mut s, "wall", json!({"cad": {"id": id, "entities": [10]}}));
    let wid = r["ids"][0].as_u64().unwrap();
    let arc = s.model.wall(wid).unwrap().clone();
    assert!(near2(&json!([arc.start.0, arc.start.1]), placed(20.0, -5.0)) && near2(&json!([arc.end.0, arc.end.1]), placed(25.0, 0.0)));
    assert!((arc.arc - 90.0).abs() < 1e-9, "{}", arc.arc);
    let (c, radius, ..) = crate::walls::Axis::of(&arc).arc().unwrap();
    assert!(near2(&json!([c.0, c.1]), placed(20.0, 0.0)) && (radius - 5000.0).abs() < 1e-6, "{c:?} {radius}");
    // A text draws no line: it's counted, and walls go along the rest.
    let r = run(&mut s, "wall", json!({"cad": {"id": id, "entities": [7, 9]}}));
    assert_eq!((r["ids"].as_array().unwrap().len(), r["skipped"].as_u64()), (1, Some(1)), "{r}");
}

/// A square's corners round its middle, `h` half its side, counter-clockwise from its lower left.
fn square(x: f64, y: f64, h: f64) -> Vec<(f64, f64)> {
    vec![(x - h, y - h), (x + h, y - h), (x + h, y + h), (x - h, y + h)]
}

/// A solid blue hatch of these polyline paths (mm), drawn as `style` says (group 75).
fn hatch_of(style: &str, rings: &[Vec<(f64, f64)>]) -> String {
    let mut list: Vec<(i32, String)> = vec![(0, "HATCH".into()), (8, "0".into()), (62, "5".into()), (2, "SOLID".into()), (70, "1".into())];
    list.push((91, rings.len().to_string()));
    for (i, ring) in rings.iter().enumerate() {
        list.extend([(92, if i == 0 { "3" } else { "2" }.into()), (72, "0".into()), (73, "1".into()), (93, ring.len().to_string())]);
        for (x, y) in ring {
            list.extend([(10, x.to_string()), (20, y.to_string())]);
        }
        list.push((97, "0".into()));
    }
    list.extend([(75, style.into()), (76, "1".into()), (98, "0".into())]);
    list.iter().map(|(c, v)| format!("{c}\n{v}\n")).collect()
}

/// Whether the plan's PNG is the hatch's blue at each of these model points.
fn blue_at(s: &Session, points: &[(f64, f64)]) -> Vec<bool> {
    let d = render::plan(&s.model, s.model.levels()[0].0, 800, 800);
    let pm = tiny_skia::Pixmap::decode_png(&render::png(&d).unwrap()).unwrap();
    points
        .iter()
        .map(|&(x, y)| {
            let (px, py) = d.view.px(P2(x, y));
            let p = pm.pixel(px.round() as u32, py.round() as u32).unwrap().demultiply();
            p.blue() > 200 && p.red() < 60 && p.green() < 60
        })
        .collect()
}

#[test]
fn a_hatchs_style_fills_its_islands_as_autocad_does() {
    // A square with an island holding an island; probed in the outer band, the island's band and the inner island's middle.
    let (outer, island, inner) = (square(1500.0, 1500.0, 1500.0), square(1500.0, 1500.0, 900.0), square(1500.0, 1500.0, 300.0));
    let nested = [outer.clone(), island.clone(), inner];
    let probes = [(300.0, 1500.0), (900.0, 1500.0), (1500.0, 1500.0)];
    let shown = |style: &str, rings: &[Vec<(f64, f64)>], name: &str| {
        let mut s = Session::new();
        let text = dxf("4", &[], &hatch_of(style, rings));
        run(&mut s, "import_cad", json!({"path": file("styles", &format!("{name}.dxf"), &text), "position": "origin"}));
        blue_at(&s, &probes)
    };
    // Normal (0): odd parity, the islands alternate.
    assert_eq!(shown("0", &nested, "normal"), [true, false, true]);
    // Outermost (1): the outer band only; the inner island isn't filled again.
    assert_eq!(shown("1", &nested, "outermost"), [true, false, false]);
    // Ignore (2): the outer boundary filled through.
    assert_eq!(shown("2", &nested, "ignore"), [true, true, true]);
    // A boundary written twice is one boundary, not two that cancel: the same, or from another corner the other way round.
    assert_eq!(shown("0", &[outer.clone(), outer.clone(), island.clone()], "twice"), [true, false, false]);
    let mut turned = outer.clone();
    turned.rotate_left(2);
    turned.reverse();
    assert_eq!(shown("0", &[outer, turned, island], "turned"), [true, false, false]);
}

#[test]
fn a_see_through_hatch_with_an_island_goes_out_to_svg_and_pdf_even_odd_and_see_through() {
    // A solid hatch half transparent (group 440: 0x02000000 and its opacity, 127), a square with an island.
    let glass = format!("62\n5\n440\n{}\n", 0x0200_0000 | 127);
    let hatch = hatch_of("0", &[square(1500.0, 1500.0, 1500.0), square(1500.0, 1500.0, 900.0)]).replacen("62\n5\n", &glass, 1);
    let mut s = Session::new();
    run(&mut s, "import_cad", json!({"path": file("exports", "glass.dxf", &dxf("4", &[], &hatch)), "position": "origin"}));
    let d = render::plan(&s.model, s.model.levels()[0].0, 800, 800);
    // SVG: one path of both rings, by odd parity, at its opacity.
    let svg = render::svg(&d);
    let path = svg.split("<path").find(|p| p.contains(r#"fill-rule="evenodd""#)).unwrap_or_else(|| panic!("{svg}"));
    assert!(path.contains(r#"fill-opacity="0.498""#), "{path}");
    assert_eq!(path.matches('Z').count() + path.matches('z').count(), 2, "both rings in one path: {path}");
    // PDF: filled by f* inside the graphics state of its opacity, which the page's resources hold.
    let (stream, _) = crate::pdf::contents(&d, P2(420.0, 297.0));
    let fill = stream.lines().find(|l| l.ends_with("f* Q")).unwrap_or_else(|| panic!("{stream}"));
    assert!(fill.starts_with("q /GA127 gs "), "{fill}");
    let file = String::from_utf8_lossy(&crate::pdf::pdf(&[(&d, P2(420.0, 297.0))])).into_owned();
    assert!(file.contains("/ExtGState << /GA127 << /Type /ExtGState /ca 0.4980 /CA 0.4980 >> >>"), "{file}");
}

#[test]
fn a_new_template_forces_this_builds_format_only_when_import_settings_reach_its_views() {
    let mut s = Session::new();
    run(&mut s, "import_cad", json!({"path": file("template-format", "plan.dxf", &plan()), "position": "origin"}));
    let (one, _) = levels(&s);
    let format = |s: &Session| serde_json::from_str::<Value>(&s.model.to_json().unwrap()).unwrap()["format"].clone();
    // A new template controls every group, Imported Categories among them, and holds nothing of any import.
    run(&mut s, "template", json!({"name": "Plan", "from": one}));
    assert!(s.model.view_templates["Plan"].controls.contains(&crate::graphics::Group::Imports));
    assert_eq!(format(&s), json!(crate::model::PREVIOUS_FORMAT), "an older build opens it");
    // That file reads back: the template, in all but the group the older build can't name.
    let (m, left_out) = Model::read(&s.model.to_json().unwrap()).unwrap();
    assert!(left_out.is_empty(), "{left_out:?}");
    assert!(m.view_templates.contains_key("Plan"));
    // The box over Imported Categories' table is a category's, which the older build reads.
    run(&mut s, "template", json!({"name": "Plan", "hide": ["cadimport"]}));
    assert_eq!(format(&s), json!(crate::model::PREVIOUS_FORMAT));
    run(&mut s, "template", json!({"name": "Plan", "show": ["cadimport"]}));
    // How an import draws, in the template: format 21's.
    run(&mut s, "template", json!({"name": "Plan", "imports": {"plan": {"all": {"halftone": true}}}}));
    assert_eq!(format(&s), json!(crate::model::PDF_FORMAT));
    run(&mut s, "template", json!({"name": "Plan", "imports": {"plan": null}}));
    assert_eq!(format(&s), json!(crate::model::PREVIOUS_FORMAT));
    // A drawing's layers it hides reach its views only through the group the older build can't name: format 21's too.
    run(&mut s, "template", json!({"name": "Plan", "layers": {"plan": ["WALLS"]}}));
    assert_eq!(format(&s), json!(crate::model::PDF_FORMAT));
    run(&mut s, "template", json!({"name": "Plan", "layers": {"plan": null}}));
    assert_eq!(format(&s), json!(crate::model::PREVIOUS_FORMAT));
    // As do a following view's own: the template's (none hidden) win over them.
    let id = one_import(&mut s);
    run(&mut s, "cad_layers", json!({"id": id, "view": one, "hide": ["WALLS"]}));
    run(&mut s, "graphics", json!({"view": one, "template": "Plan"}));
    assert_eq!(format(&s), json!(crate::model::PDF_FORMAT));
}

fn one_import(s: &mut Session) -> u64 {
    run(s, "elements", json!({"category": "cadimport"}))["elements"][0]["id"].as_u64().unwrap()
}

#[test]
fn a_dense_drawing_zoomed_out_on_a_screen_draws_its_cells_and_still_picks_and_snaps_to_its_lines() {
    // 12 000 strokes a few millimetres long over 12 m by 8 m, in mm, and a frame: under a pixel each, fitted.
    let mut strokes = String::new();
    let mut seed = 5_u64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    for i in 0..12_000 {
        let (x, y) = (100.0 + next() * 11_800.0, 100.0 + next() * 7_800.0);
        strokes += &line(["WALLS", "TEXT"][i % 2], (x, y), (x + 20.0 + next() * 30.0, y + next() * 20.0));
    }
    let frame = [((0.0, 0.0), (12_000.0, 0.0)), ((12_000.0, 0.0), (12_000.0, 8_000.0)), ((12_000.0, 8_000.0), (0.0, 8_000.0))];
    strokes += &frame.iter().map(|(a, b)| line("WALLS", *a, *b)).collect::<String>();
    let text = dxf("4", &[("WALLS", "1", false), ("TEXT", "7", false)], &strokes);
    let mut s = Session::new();
    let r = run(&mut s, "import_cad", json!({"path": file("dense", "dense.dxf", &text), "position": "origin"}));
    let id = r["id"].as_u64().unwrap();
    let (one, _) = levels(&s);
    // Fitted, 0.04 px a mm: the sheet 480 px across.
    let view = crate::prim::View { scale: 0.04, cx: 6000.0, cy: 4000.0, width: 520, height: 360 };
    let screen = render::draw(&s.model, one, view);
    let paper = render::draw_at(&s.model, one, view, 1.0);
    assert!(paper.prims.len() > 12_000, "paper draws every entity: {}", paper.prims.len());
    assert!(screen.prims.len() * 10 < paper.prims.len(), "a screen draws its cells: {}", screen.prims.len());
    assert!(drawn(&screen, reddish) > 1000, "WALLS still red");
    // A layer hidden in the view is hidden in its cells too.
    run(&mut s, "cad_layers", json!({"id": id, "hide": ["WALLS"]}));
    assert_eq!(drawn(&render::draw(&s.model, one, view), reddish), 0);
    run(&mut s, "cad_layers", json!({"id": id, "show": ["WALLS"]}));
    // Halftone in the view's Imported Categories draws its cells halftone, as its lines: half as dark.
    let ink = |d: &render::Drawing| {
        let pm = tiny_skia::Pixmap::decode_png(&render::png(d).unwrap()).unwrap();
        pm.pixels().iter().map(|p| 255.0 - f64::from(p.demultiply().green())).sum::<f64>()
    };
    let full = ink(&render::draw(&s.model, one, view));
    run(&mut s, "graphics", json!({"view": "Level 1", "categories": {"cadimport": {"halftone": true}}}));
    let half = ink(&render::draw(&s.model, one, view));
    assert!(half < full * 0.6 && half > full * 0.3, "{half} of {full}");
    // Each of its primitives, cells and lines, is marked halftone, for a dark screen to fade toward its ground.
    let all_half = |d: &render::Drawing| {
        let mine: Vec<usize> = (0..d.prims.len()).filter(|i| d.owners[*i] == Some(id)).collect();
        !mine.is_empty() && mine.iter().all(|i| d.half(*i))
    };
    assert!(all_half(&render::draw(&s.model, one, view)));
    run(&mut s, "graphics", json!({"view": "Level 1", "categories": {"cadimport": {"halftone": false}}}));
    let d = render::draw(&s.model, one, view);
    assert!((0..d.prims.len()).all(|i| !d.half(i)));
    // As does Halftone on the drawing's row of Imported Categories; on one layer only, a picture of cells is not halftone.
    run(&mut s, "graphics", json!({"view": "Level 1", "imports": {"dense": {"all": {"halftone": true}}}}));
    assert!(all_half(&render::draw(&s.model, one, view)));
    run(&mut s, "graphics", json!({"view": "Level 1", "imports": {"dense": null}}));
    run(&mut s, "graphics", json!({"view": "Level 1", "imports": {"dense": {"layers": {"WALLS": {"halftone": true}}}}}));
    let d = render::draw(&s.model, one, view);
    assert!((0..d.prims.len()).any(|i| d.parts[i] == render::Part::Cells && !d.half(i)));
    run(&mut s, "graphics", json!({"view": "Level 1", "imports": {"dense": null}}));
    // Picked where its ink is, as one element; its frame, too big for a cell, is drawn as itself and picked along it.
    let screen = render::draw(&s.model, one, view);
    assert_eq!(screen.pick(view.px(P2(6000.0, 0.0)), 2.0), Some(id));
    assert!(screen.prims.iter().zip(&screen.owners).any(|(p, o)| *o == Some(id) && matches!(p, render::Prim::Line { .. })));
    // Snapping goes by the entities themselves: a stroke's end, to the millimetre, zoomed out or not.
    let reach = Reach { point: 300.0, line: 300.0 };
    let f = snap(&s.model, one, P2(12_000.0 - 40.0, 8_000.0 + 30.0), reach, &[], false, &Snaps::default());
    assert_eq!((f.kind, f.at), (Kind::Endpoint, P2(12_000.0, 8_000.0)), "{f:?}");
}

/// A real office DWG where `BIMCRAFT_REAL_DWG` names one (never committed): read straight, blocks placed by reference, and
/// drawn, snapped to, picked, read and built from, with the time each takes. Prints what it measured.
#[test]
fn a_real_dwg_where_one_is_named() {
    let Ok(path) = std::env::var("BIMCRAFT_REAL_DWG") else { return };
    let t = std::time::Instant::now();
    let mut s = Session::new();
    let r = run(&mut s, "import_cad", json!({"path": path, "layers": "all", "at": [0, 0]}));
    let read = t.elapsed();
    let id = r["id"].as_u64().unwrap();
    let name = r["cad"].as_str().unwrap().to_string();
    let cad = s.model.cads[&name].clone();
    let d = cad.dxf();
    let held: usize = d.entities.len() + d.blocks.iter().map(|b| b.entities.len()).sum::<usize>();
    println!(
        "read {read:.2?}: {} entities drawn ({} own, {} blocks holding {held} shapes in all, {} placements), {} layers, unit {}",
        d.count(),
        d.entities.len(),
        d.blocks.len(),
        d.inserts.len(),
        d.layers.len(),
        r["unit"]
    );
    assert!(d.count() > dxf_max(), "past what exploding allowed: {}", d.count());
    let (one, _) = levels(&s);
    let ext = s.model.cad_box(id).unwrap();
    let (lo, hi) = (ext[0], ext[1]);
    let mid = (lo + hi) * 0.5;
    // Drawn fitted on a screen (its level of detail), then zoomed in on a part, and on paper.
    let fit = crate::prim::View { scale: 1500.0 / (hi.0 - lo.0).max(hi.1 - lo.1), cx: mid.0, cy: mid.1, width: 1600, height: 1000 };
    let t = std::time::Instant::now();
    let screen = render::draw(&s.model, one, fit);
    println!("drawn fitted (first, makes its level of detail) {:.2?}: {} primitives", t.elapsed(), screen.prims.len());
    let t = std::time::Instant::now();
    let again = render::draw(&s.model, one, fit);
    println!("drawn fitted again {:.2?}: {} primitives", t.elapsed(), again.prims.len());
    let near = crate::prim::View { scale: 0.05, ..fit };
    let t = std::time::Instant::now();
    let zoomed = render::draw(&s.model, one, near);
    println!("drawn zoomed in (0.05 px a mm) {:.2?}: {} primitives", t.elapsed(), zoomed.prims.len());
    if let Ok(out) = std::env::var("BIMCRAFT_REAL_DWG_PNG") {
        std::fs::write(&out, render::png(&screen).unwrap()).unwrap();
        std::fs::write(out.replace(".png", "-zoomed.png"), render::png(&zoomed).unwrap()).unwrap();
    }
    // Picked where it draws, as one element.
    let picked = (0..400).find_map(|k| {
        let p = P2(lo.0 + (hi.0 - lo.0) * f64::from(k % 20) / 20.0, lo.1 + (hi.1 - lo.1) * f64::from(k / 20) / 20.0);
        zoomed.pick(near.px(p), 3.0).filter(|o| *o == id).map(|_| p)
    });
    println!("picked: {picked:?}");
    // Read: the summary, and a placement's entities exploded where it lands.
    let t = std::time::Instant::now();
    let summary = run(&mut s, "cad_read", json!({"id": id}));
    println!(
        "cad_read summary {:.2?}: {} blocks, first {}",
        t.elapsed(),
        summary["blocks"].as_array().map_or(0, Vec::len),
        summary["blocks"][0]
    );
    let ins = &d.inserts[d.inserts.len() / 2];
    let page = run(&mut s, "cad_read", json!({"id": id, "start": ins.entities.start, "limit": 5, "explode": true}));
    println!("a placement's entities: {}", page["items"].to_string().chars().take(400).collect::<String>());
    // Snapped to: the nearest corner of what is near the middle of a placement.
    let at = crate::cad::placed(
        &ins.place(&d.blocks[ins.block].entities[0]).shape,
        s.model
            .elements
            .get(id)
            .and_then(|e| match e {
                crate::model::Element::CadImport(ci) => Some(ci),
                _ => None,
            })
            .unwrap(),
    );
    let probe = at.bounds()[0] + P2(3.0, 3.0);
    let t = std::time::Instant::now();
    let f = snap(&s.model, one, probe, Reach { point: 300.0, line: 300.0 }, &[], false, &Snaps::default());
    println!("snapped near {probe:?} in {:.2?}: {:?} at {:?}", t.elapsed(), f.kind, f.at);
    // Outlines and walls from the lines of the busiest layer with "WALL" in its name, inside a part of the drawing.
    let wall_layer =
        summary["layers"].as_array().unwrap().iter().filter_map(|l| l["name"].as_str()).find(|n| n.to_uppercase().contains("WALL"));
    if let Some(layer) = wall_layer {
        let t = std::time::Instant::now();
        let o = run(&mut s, "cad_outlines", json!({"id": id, "layers": [layer]}));
        println!("cad_outlines on {layer} {:.2?}: {} outlines", t.elapsed(), o["outlines"].as_array().map_or(0, Vec::len));
        let quarter =
            [[mid.0 - (hi.0 - lo.0) / 8.0, mid.1 - (hi.1 - lo.1) / 8.0], [mid.0 + (hi.0 - lo.0) / 8.0, mid.1 + (hi.1 - lo.1) / 8.0]];
        let t = std::time::Instant::now();
        match s.execute("wall", &json!({"cad": {"id": id, "layers": [layer], "box": quarter}})) {
            Ok(w) => println!(
                "walls from {layer}'s lines in the middle {:.2?}: {}",
                t.elapsed(),
                w.to_string().chars().take(200).collect::<String>()
            ),
            Err(e) => println!("walls from {layer}'s lines: {e}"),
        }
    }
}

fn dxf_max() -> usize {
    crate::dxf::MAX_SHAPES
}
