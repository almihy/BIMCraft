//! The window's keys, pressed: the Ctrl keys, the keys of their own and the two-letter shortcuts, typed without Ctrl, each
//! to the tool or the command it is for.
//!
//! Not pressed here, as this test sees only what the window makes public:
//! - what a view hides, isolates, reveals or overrides: HI, IC, HR, RH, EU, UE, VU, EO; TL (Thin Lines); ZR, ZZ (Zoom Region);
//! - the masses' MF, WB, FB, RB, UF, MH; the drawing tools' MA, PJ, FL, EX, FR; the groups' GP, UG; LK (Link), RF (Reinforce),
//!   UN (Units); CL on the Structure tab, where it is the structural column;
//! - Shift+F, the safe frame of a camera view: `src/tests/cameras.rs` has it.

use std::sync::Arc;

use bimcraft_core::engine::Session;
use bimcraft_core::geom::P2;
use bimcraft_core::model::{Element, Id};
use bimcraft_ui_egui::{BimApp, Sheet, Tool};
use egui::{Event, Key, Modifiers, PointerButton};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

const BOX: &str = r#"wall {"points": [[0,0],[8000,0],[8000,6000],[0,6000]], "closed": true}"#;

/// Shortcuts that pick a tool, with the tool as `{:?}` begins it.
const TOOLS: [(&str, &str); 53] = [
    ("WA", "Wall([])"),
    ("DR", "Door"),
    ("WN", "Window"),
    ("RM", "Room"),
    ("LL", "Level"),
    ("GR", "Grid(None)"),
    ("MM", "Mirror { draw: false"),
    ("DM", "Mirror { draw: true"),
    ("AL", "Align(None)"),
    ("OF", "Offset"),
    ("DW", "Demolish"),
    ("LW", "Linework"),
    ("MV", "Move(None)"),
    ("CO", "Copy(None)"),
    ("RO", "Rotate {"),
    ("AR", "Array {"),
    ("RE", "Scale([])"),
    ("TR", "Trim(None)"),
    ("SL", "Split"),
    ("DI", "Dimension(Aligned, [])"),
    ("TX", "Text"),
    ("DL", "DetailLine([])"),
    ("EL", "Spot"),
    ("TG", "Tag"),
    ("CL", "Column"),
    ("FI", "Stand(\"footing\")"),
    ("MS", "Mass([])"),
    ("CM", "Component"),
    ("CR", "Section(None)"),
    ("ME", "Measure(None)"),
    ("BM", "Run(\"beam\""),
    ("FW", "Run(\"stripfooting\""),
    ("PI", "Run(\"pipe\""),
    ("DU", "Run(\"duct\""),
    ("CN", "Run(\"conduit\""),
    ("CT", "Run(\"cabletray\""),
    ("EW", "Run(\"wire\""),
    ("DC", "Run(\"downconductor\""),
    ("GC", "Run(\"groundconductor\""),
    ("CB", "Run(\"cable\""),
    ("PX", "Fixture(\"plumbing\")"),
    ("PF", "Fixture(\"fitting\")"),
    ("PA", "Fixture(\"accessory\")"),
    ("EE", "Fixture(\"equipment\")"),
    ("DV", "Fixture(\"device\")"),
    ("LF", "Fixture(\"lighting\")"),
    ("AT", "Fixture(\"airterminal\")"),
    ("EG", "Fixture(\"earthing\")"),
    ("IB", "Fixture(\"inspection\")"),
    ("DT", "Fixture(\"dataoutlet\")"),
    ("VO", "Fixture(\"voiceoutlet\")"),
    ("RK", "Fixture(\"rack\")"),
    ("PB", "Fixture(\"patchpanel\")"),
];

fn started(hosted: bool) -> Harness<'static, BimApp> {
    let mut s = Session::new();
    let built = s.script(BOX);
    assert!(built.is_ok(), "{built:?}");
    let app = if hosted { BimApp::hosted_on(s) } else { BimApp::new(s) };
    let mut h = Harness::builder().with_size([1280.0, 800.0]).with_max_steps(32).build_ui_state(|ui, app: &mut BimApp| app.show(ui), app);
    h.run();
    h
}

fn app() -> Harness<'static, BimApp> {
    started(false)
}

/// Letters typed over the view, without Ctrl.
fn typed(h: &mut Harness<BimApp>, letters: &str) {
    h.event(Event::Text(letters.into()));
    h.run();
}

fn key(h: &mut Harness<BimApp>, k: Key) {
    h.key_press(k);
    h.run();
}

fn chord(h: &mut Harness<BimApp>, modifiers: Modifiers, k: Key) {
    h.key_press_modifiers(modifiers, k);
    h.run();
}

/// A letter's key as a keyboard sends it: the press and its text in one frame.
fn press_letter(h: &mut Harness<BimApp>, k: Key, text: &str) {
    let press = Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE };
    h.input_mut().events.extend([press, Event::Text(text.into())]);
    h.run();
    h.key_up(k);
    h.run();
}

fn walls(h: &Harness<BimApp>) -> Vec<(Id, P2, P2)> {
    h.state()
        .session
        .model
        .elements
        .iter()
        .filter_map(|(id, e)| match e {
            Element::Wall(w) => Some((*id, w.start, w.end)),
            _ => None,
        })
        .collect()
}

fn first_wall(h: &Harness<BimApp>) -> Id {
    let found = walls(h);
    assert!(!found.is_empty(), "there is a wall");
    found[0].0
}

/// Back to Modify, with `selection`.
fn reset(h: &mut Harness<BimApp>, selection: Vec<Id>) {
    let app = h.state_mut();
    app.tool = Tool::Modify;
    app.selection = selection;
    app.sketch = None;
    h.run();
}

fn tool(h: &Harness<BimApp>) -> String {
    format!("{:?}", h.state().tool)
}

/// How long a metre of the plan is on screen.
fn metre(h: &Harness<BimApp>) -> f32 {
    (h.state().screen(P2(1000.0, 0.0)) - h.state().screen(P2(0.0, 0.0))).length()
}

fn says(h: &Harness<BimApp>, words: &str) -> bool {
    h.query_all_by_label_contains(words).next().is_some()
}

fn click(h: &mut Harness<BimApp>, p: P2) {
    let pos = h.state().screen(p);
    h.hover_at(pos);
    h.run();
    for pressed in [true, false] {
        h.event(Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
    }
    h.run();
}

#[test]
fn every_key_of_ours_does_what_it_did() {
    shortcuts_pick_their_tools();
    shortcuts_do_their_commands();
    shortcuts_open_their_windows();
    keys_of_their_own();
    ctrl_keys();
    ctrl_keys_in_a_hosted_window();
}

fn shortcuts_pick_their_tools() {
    let mut h = app();
    let wall = first_wall(&h);
    for (letters, expected) in TOOLS {
        reset(&mut h, vec![wall]);
        typed(&mut h, letters);
        assert!(tool(&h).starts_with(expected), "{letters}: {}", tool(&h));
    }
    reset(&mut h, Vec::new());
    typed(&mut h, "WA");
    typed(&mut h, "MD");
    assert_eq!(h.state().tool, Tool::Modify, "MD");
    // Toposolid sketches at once, and Property Line asks first how.
    let mut h = app();
    typed(&mut h, "TS");
    assert!(h.state().sketch.is_some(), "TS: {}", tool(&h));
    let mut h = app();
    typed(&mut h, "PL");
    assert!(tool(&h).starts_with("Site(PropertyLine)"), "PL: {}", tool(&h));
    // Paint opens the 3D view it works in.
    let mut h = app();
    typed(&mut h, "PT");
    assert_eq!((h.state().sheet, tool(&h)), (Sheet::View3D, "Paint".to_string()), "PT");
}

fn shortcuts_do_their_commands() {
    let mut h = app();
    let wall = first_wall(&h);
    // Zoom.
    let fitted = metre(&h);
    for letters in ["ZO", "ZV"] {
        typed(&mut h, letters);
        assert!(metre(&h) < fitted * 0.75, "{letters} zooms out");
        typed(&mut h, "ZF");
        assert!((metre(&h) - fitted).abs() < 1.0, "ZF fits");
    }
    for letters in ["ZE", "ZX", "ZA"] {
        typed(&mut h, "ZO");
        typed(&mut h, letters);
        assert!((metre(&h) - fitted).abs() < 1.0, "{letters} fits");
    }
    for letters in ["ZP", "ZC"] {
        typed(&mut h, "ZO");
        typed(&mut h, letters);
        assert!((metre(&h) - fitted).abs() < 1.0, "{letters} goes back");
    }
    typed(&mut h, "ZS");
    assert!((metre(&h) - fitted).abs() > 1.0, "ZS");
    // Repeat, Create Similar, Select All Instances.
    reset(&mut h, Vec::new());
    typed(&mut h, "WA");
    reset(&mut h, Vec::new());
    typed(&mut h, "RC");
    assert_eq!(tool(&h), "Wall([])", "RC");
    reset(&mut h, vec![wall]);
    typed(&mut h, "CS");
    assert_eq!(tool(&h), "Wall([])", "CS");
    reset(&mut h, vec![wall]);
    typed(&mut h, "SA");
    assert_eq!(h.state().selection.len(), 4, "SA");
    reset(&mut h, Vec::new());
    typed(&mut h, "SB");
    assert!(h.state().sketch.is_some(), "SB sketches a floor");
    // The guides.
    for letters in ["AG", "OG"] {
        reset(&mut h, Vec::new());
        typed(&mut h, letters);
        assert!(h.state().status.text.contains("Alignment guides"), "{letters}");
    }
    // Pin, Unpin, Delete.
    reset(&mut h, vec![wall]);
    typed(&mut h, "PN");
    assert!(h.state().session.model.is_pinned(wall), "PN");
    reset(&mut h, vec![wall]);
    typed(&mut h, "UP");
    assert!(!h.state().session.model.is_pinned(wall), "UP");
    reset(&mut h, vec![wall]);
    typed(&mut h, "DE");
    assert_eq!(walls(&h).len(), 3, "DE");
    // What a view hides.
    for letters in ["EH", "VH"] {
        let mut h = app();
        let wall = first_wall(&h);
        reset(&mut h, vec![wall]);
        let before = Arc::clone(&h.state().session.model);
        typed(&mut h, letters);
        assert!(!Arc::ptr_eq(&before, &h.state().session.model), "{letters}: {}", h.state().status.text);
    }
    for letters in ["HH", "HC"] {
        let mut h = app();
        let wall = first_wall(&h);
        reset(&mut h, vec![wall]);
        typed(&mut h, letters);
        assert!(h.state().selection.is_empty(), "{letters} hides what was selected");
    }
    // Visual styles are the 3D view's. (SD is Sub-divide's alias too: the desktop's own comes first.)
    for letters in ["WF", "HL", "SD"] {
        let mut h = app();
        typed(&mut h, letters);
        assert!(h.state().status.text.contains("visual styles"), "{letters}: {}", h.state().status.text);
    }
    // Views.
    for letters in ["3D", "BX"] {
        let mut h = app();
        typed(&mut h, letters);
        assert_eq!(h.state().sheet, Sheet::View3D, "{letters}");
    }
    let mut h = app();
    let elements = h.state().session.model.elements.len();
    typed(&mut h, "DP");
    assert!(h.state().session.model.elements.len() > elements, "DP");
    // Properties and the Project Browser.
    for letters in ["PP", "VP"] {
        typed(&mut h, letters);
        assert!(h.query_by_label("Type Selector").is_none(), "{letters}");
        typed(&mut h, letters);
        assert!(h.query_by_label("Type Selector").is_some(), "{letters}");
    }
    typed(&mut h, "NP");
    assert!(h.query_by_label("Floor Plans").is_none(), "NP");
    // Snap overrides, for the next point.
    let mut h = app();
    for letters in ["SI", "SE", "SM", "SN", "SW", "SQ", "SC", "SP", "ST", "PC", "SR", "SZ", "SO", "S2"] {
        typed(&mut h, "SS");
        typed(&mut h, "WA");
        typed(&mut h, letters);
        let words = match letters {
            "SO" => "Snaps off",
            "S2" => "Mid between 2 points",
            _ => "(next point)",
        };
        assert!(says(&h, words), "{letters}");
    }
    typed(&mut h, "SS");
    assert!(!says(&h, "(next point)") && !says(&h, "Mid between 2 points"), "SS");
    // The Q of SQ marks no snap reference; a Q of its own, over the same wall, does.
    let mut h = app();
    typed(&mut h, "WA");
    let over = h.state().screen(P2(3000.0, 0.0));
    h.hover_at(over);
    h.run();
    press_letter(&mut h, Key::S, "s");
    press_letter(&mut h, Key::Q, "q");
    assert!(says(&h, "(next point)"), "SQ");
    assert!(!h.state().status.text.contains("Snap reference"), "SQ: {}", h.state().status.text);
    press_letter(&mut h, Key::Q, "q");
    assert!(h.state().status.text.contains("Snap reference"), "Q: {}", h.state().status.text);
}

fn shortcuts_open_their_windows() {
    // Each by words that only its window has.
    for (letters, words) in [
        ("VV", "Visibility/Graphics Overrides for"),
        ("VG", "Visibility/Graphics Overrides for"),
        ("FT", "Filters"),
        ("VT", "View Templates"),
        ("PH", "Phases, in order:"),
        ("DO", "Design Options"),
        ("GD", "Graphic Display Options"),
        ("TB", "Title Blocks"),
        ("PU", "Purge Unused"),
        ("KS", "Keyboard Shortcuts"),
    ] {
        let mut h = app();
        if letters == "GD" {
            // The 3D view's own.
            typed(&mut h, "3D");
        }
        assert!(!says(&h, words), "{letters}: {words} is there before");
        typed(&mut h, letters);
        assert!(says(&h, words), "{letters}: {words}");
    }
}

fn keys_of_their_own() {
    let mut h = app();
    let wall = first_wall(&h);
    // Esc leaves the tool, then the selection.
    typed(&mut h, "WA");
    key(&mut h, Key::Escape);
    assert_eq!(h.state().tool, Tool::Modify, "Esc");
    // Enter repeats the last tool.
    key(&mut h, Key::Enter);
    assert_eq!(tool(&h), "Wall([])", "Enter repeats");
    reset(&mut h, vec![wall]);
    key(&mut h, Key::Escape);
    assert!(h.state().selection.is_empty(), "Esc");
    // Enter starts the tool waiting for its elements.
    typed(&mut h, "MV");
    assert_eq!(h.state().tool, Tool::Modify);
    h.state_mut().selection = vec![wall];
    h.run();
    key(&mut h, Key::Enter);
    assert_eq!(tool(&h), "Move(None)", "Enter starts");
    // Arrows nudge: across its line, as along it the walls it is joined to keep it where it is.
    reset(&mut h, vec![wall]);
    let start = walls(&h)[0].1;
    key(&mut h, Key::ArrowUp);
    assert!(walls(&h)[0].1.1 > start.1, "nudged: {:?}", h.state().status);
    // Space flips, and steps a dimension's lay, and places a rotation's centre.
    reset(&mut h, vec![wall]);
    let (_, start, end) = walls(&h)[0];
    key(&mut h, Key::Space);
    assert_eq!((walls(&h)[0].1, walls(&h)[0].2), (end, start), "Space flips");
    // Held, it flips once; with Shift, not at all.
    h.key_down(Key::Space);
    h.run();
    assert_eq!((walls(&h)[0].1, walls(&h)[0].2), (start, end), "Space flips back");
    h.event(Event::Key { key: Key::Space, physical_key: None, pressed: true, repeat: true, modifiers: Modifiers::NONE });
    h.run();
    h.key_up(Key::Space);
    h.run();
    assert_eq!((walls(&h)[0].1, walls(&h)[0].2), (start, end), "a held Space's repeat");
    chord(&mut h, Modifiers::SHIFT, Key::Space);
    assert_eq!((walls(&h)[0].1, walls(&h)[0].2), (start, end), "Shift+Space");
    reset(&mut h, Vec::new());
    typed(&mut h, "DI");
    key(&mut h, Key::Space);
    assert!(!tool(&h).starts_with("Dimension(Aligned"), "Space: {}", tool(&h));
    reset(&mut h, vec![wall]);
    typed(&mut h, "RO");
    key(&mut h, Key::Space);
    assert!(tool(&h).contains("place: true"), "Space: {}", tool(&h));
    // F8: the guides.
    reset(&mut h, Vec::new());
    key(&mut h, Key::F8);
    assert!(h.state().status.text.contains("Alignment guides"), "F8");
    // A typed length, Backspace in it, and Enter to place it.
    let mut h = app();
    typed(&mut h, "WA");
    click(&mut h, P2(1000.0, 3000.0));
    let to = h.state().screen(P2(5000.0, 3000.0));
    h.hover_at(to);
    h.run();
    typed(&mut h, "30");
    key(&mut h, Key::Backspace);
    typed(&mut h, "000");
    key(&mut h, Key::Enter);
    let made = walls(&h);
    assert_eq!(made.len(), 5, "Enter places the typed length");
    let long = made.iter().map(|(_, a, b)| (b.0 - a.0).hypot(b.1 - a.1)).any(|l| (l - 3000.0).abs() < 1.0);
    assert!(long, "3000 long: {made:?}");
    // Delete.
    let mut h = app();
    let wall = first_wall(&h);
    reset(&mut h, vec![wall]);
    key(&mut h, Key::Delete);
    assert_eq!(walls(&h).len(), 3, "Delete");
    // Shift+W walks in a camera view in perspective, here the default 3D view given a camera; the letters are then the flight's.
    let mut h = app();
    let camera = serde_json::json!({"view": "{3D}", "eye": [-4000, 3000, 1600], "target": [4000, 3000, 1600]});
    let made = h.state_mut().session.execute("camera", &camera);
    assert!(made.is_ok(), "{made:?}");
    typed(&mut h, "3D");
    chord(&mut h, Modifiers::SHIFT, Key::W);
    typed(&mut h, "WA");
    assert_eq!(h.state().tool, Tool::Modify, "walking");
    key(&mut h, Key::Escape);
    typed(&mut h, "WA");
    assert_eq!(tool(&h), "Wall([])", "walking over");
}

fn ctrl_keys() {
    let mut h = app();
    // Ctrl+Z and Ctrl+Y act at once, and Ctrl+Z twice is two undos.
    for y in [9000, 12000] {
        let made = h.state_mut().session.execute("wall", &serde_json::json!({"points": [[0, y], [4000, y]]}));
        assert!(made.is_ok(), "{made:?}");
    }
    h.run();
    chord(&mut h, Modifiers::COMMAND, Key::Z);
    chord(&mut h, Modifiers::COMMAND, Key::Z);
    assert_eq!(walls(&h).len(), 4, "undone twice");
    chord(&mut h, Modifiers::COMMAND, Key::Y);
    assert_eq!(walls(&h).len(), 5, "redone");
    chord(&mut h, Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    assert_eq!(walls(&h).len(), 6, "redone");
    // Copy and Paste.
    let wall = first_wall(&h);
    reset(&mut h, vec![wall]);
    chord(&mut h, Modifiers::COMMAND, Key::C);
    assert!(!h.state().session.clipboard_ids().is_empty(), "Ctrl+C");
    chord(&mut h, Modifiers::COMMAND, Key::V);
    assert_eq!(h.state().tool, Tool::Paste, "Ctrl+V");
    reset(&mut h, Vec::new());
    // Properties.
    chord(&mut h, Modifiers::COMMAND, Key::Num1);
    assert!(h.query_by_label("Type Selector").is_none(), "Ctrl+1");
    chord(&mut h, Modifiers::COMMAND, Key::Num1);
    assert!(h.query_by_label("Type Selector").is_some(), "Ctrl+1");
    // Find and Settings take the keys.
    for k in [Key::K, Key::Comma] {
        let mut h = app();
        chord(&mut h, Modifiers::COMMAND, k);
        typed(&mut h, "WA");
        assert_eq!(h.state().tool, Tool::Modify, "{k:?} opens a window");
    }
    // The start page, and back.
    let mut h = app();
    chord(&mut h, Modifiers::COMMAND, Key::D);
    assert!(h.query_by_label("Default 3D View").is_none(), "Ctrl+D");
    chord(&mut h, Modifiers::COMMAND, Key::D);
    assert!(h.query_by_label("Default 3D View").is_some(), "Ctrl+D");
    // New, with nothing unsaved.
    let mut h = app();
    chord(&mut h, Modifiers::COMMAND, Key::N);
    assert!(walls(&h).is_empty(), "Ctrl+N");
}

fn ctrl_keys_in_a_hosted_window() {
    let mut h = started(true);
    for modifiers in [Modifiers::COMMAND, Modifiers::COMMAND | Modifiers::SHIFT] {
        chord(&mut h, modifiers, Key::S);
        assert!(h.state_mut().take_save_request(), "Ctrl+S asks the page");
    }
    // The project is the page's: nothing opens, starts or prints.
    for k in [Key::O, Key::N, Key::P] {
        chord(&mut h, Modifiers::COMMAND, k);
        assert_eq!(walls(&h).len(), 4, "{k:?}");
    }
    typed(&mut h, "WA");
    assert_eq!(tool(&h), "Wall([])", "and nothing has the keys");
}
