//! The hosting page's comments (`comments/`): numbered pins on the views they are on, their states, a click on one, comment
//! mode, where a click says where the next goes and moves or picks nothing, and showing a comment's place.

use super::*;

const VIEWS: &str = r#"wall {"points": [[0,0],[8000,0],[8000,6000],[0,6000]], "closed": true}
section {"start": [-1000,3000], "end": [9000,3000]}
elevation {"at": [4000,-3000], "facing": "north"}
sheet {}
place {"sheet": "A101", "view": "Level 1", "at": [400, 300]}"#;

fn hosted() -> Harness<'static, BimApp> {
    let mut s = Session::new();
    s.script(VIEWS).unwrap();
    let mut h = Harness::builder()
        .with_size([1280.0, 800.0])
        .with_max_steps(32)
        .with_step_dt(0.05)
        .build_ui_state(|ui, app: &mut BimApp| app.show(ui), BimApp::hosted_on(s));
    h.run();
    h
}

fn the(h: &Harness<BimApp>, category: &str) -> Id {
    ids(h, category)[0]
}

fn guid_of(h: &Harness<BimApp>, category: &str) -> String {
    h.state().session.model.guid(the(h, category)).to_string()
}

fn level_name(h: &Harness<BimApp>, i: usize) -> String {
    h.state().session.model.view_name(ids(h, "level")[i]).unwrap().to_string()
}

/// The `view` of a place on a plan of the first level.
fn plan_of(h: &Harness<BimApp>, kind: &str) -> Value {
    json!({"kind": kind, "guid": null, "name": level_name(h, 0), "level": level_name(h, 0)})
}

/// The `view` of a place on the view that is the project's only `category`.
fn view_of(h: &Harness<BimApp>, kind: &str, category: &str) -> Value {
    json!({"kind": kind, "guid": guid_of(h, category), "name": "a view", "level": null})
}

fn three_d() -> Value {
    json!({"kind": "3d", "guid": null, "name": "{3D}", "level": null})
}

fn comment(number: u32, view: Value, at: [f64; 3]) -> Value {
    json!({"id": format!("mk_{number}"), "number": number, "colour": [229, 72, 77], "state": "",
        "place": {"view": view, "at": at}})
}

fn give(h: &mut Harness<BimApp>, comments: Vec<Value>) {
    h.state_mut().set_comments(&json!({"comments": comments, "chosen": null}).to_string()).unwrap();
}

fn open(h: &mut Harness<BimApp>, sheet: Sheet) {
    h.state_mut().open_sheet(sheet);
    h.run();
}

fn commenting(h: &mut Harness<BimApp>) {
    h.state_mut().set_commenting(true);
    h.run();
}

fn asks(h: &mut Harness<BimApp>) -> Vec<Value> {
    h.state_mut().take_comment_asks()
}

/// The pins on screen, by number.
fn shown(h: &Harness<BimApp>) -> Vec<u32> {
    (1..=9).filter(|n| h.query_by_label(&format!("Comment {n}")).is_some()).collect()
}

/// One pin of each kind of view, in the middle of what that view shows.
fn one_of_each(h: &Harness<BimApp>) -> Vec<Value> {
    vec![
        comment(1, plan_of(h, "plan"), [4000.0, 3000.0, 0.0]),
        comment(2, plan_of(h, "ceiling"), [4000.0, 3000.0, 0.0]),
        comment(3, view_of(h, "section", "section"), [5000.0, 1500.0, 0.0]),
        comment(4, view_of(h, "elevation", "elevation"), [0.0, 1500.0, 0.0]),
        comment(5, view_of(h, "sheet", "sheet"), [400.0, 300.0, 0.0]),
        comment(6, three_d(), [4000.0, 0.0, 1500.0]),
    ]
}

#[test]
fn a_pin_shows_only_in_its_view() {
    let mut h = hosted();
    let given = one_of_each(&h);
    give(&mut h, given);
    let level = ids(&h, "level")[0];
    let views = [
        (Sheet::Plan(level), 1),
        (Sheet::Ceiling(level), 2),
        (Sheet::Section(the(&h, "section")), 3),
        (Sheet::Section(the(&h, "elevation")), 4),
        (Sheet::Paper(the(&h, "sheet")), 5),
        (Sheet::View3D, 6),
        (Sheet::Plan(ids(&h, "level")[1]), 0),
    ];
    for (sheet, number) in views {
        open(&mut h, sheet);
        assert_eq!(shown(&h), if number == 0 { vec![] } else { vec![number] }, "{sheet:?}");
    }
}

#[test]
fn a_pin_stands_over_its_point_and_a_click_on_it_opens_its_comment() {
    let mut h = hosted();
    let given = one_of_each(&h);
    give(&mut h, given);
    h.run();
    let at = h.get_by_label("Comment 1").rect();
    let marked = h.state().canvas.screen(P2(4000.0, 3000.0));
    assert!((at.center().x - marked.x).abs() < 1.0 && at.max.y < marked.y, "over the point it marks: {at:?} {marked:?}");
    click_at(&mut h, at.center());
    assert_eq!(asks(&mut h), [json!({"open": "mk_1"})]);
    assert!(asks(&mut h).is_empty(), "once");
    assert!(h.state().selection.is_empty());
}

#[test]
fn every_3d_view_shows_every_3d_comment() {
    let mut h = hosted();
    let camera = h.state_mut().session.execute("camera", &json!({"eye": [-9000, -9000, 6000], "target": [4000, 3000, 1000]}));
    let camera = camera.unwrap()["id"].as_u64().unwrap();
    let guid = h.state().session.model.guid(camera).to_string();
    let mut on_camera = comment(7, three_d(), [4000.0, 3000.0, 1000.0]);
    on_camera["place"]["view"]["guid"] = json!(guid);
    give(&mut h, vec![comment(6, three_d(), [4000.0, 0.0, 1500.0]), on_camera]);
    open(&mut h, Sheet::View3D);
    assert_eq!(shown(&h), [6, 7]);
    h.state_mut().open_3d(Some(camera));
    h.run();
    assert_eq!(shown(&h), [6, 7]);
}

#[test]
fn a_pin_says_its_state() {
    let mut h = hosted();
    let level = ids(&h, "level")[0];
    let given = [(1, "ready"), (2, "question"), (3, "")].map(|(n, state)| {
        let mut c = comment(n, plan_of(&h, "plan"), [f64::from(n) * 2000.0, 3000.0, 0.0]);
        c["state"] = json!(state);
        c
    });
    give(&mut h, given.to_vec());
    open(&mut h, Sheet::Plan(level));
    for label in ["Comment 1, ready to check", "Comment 2, has a question", "Comment 3"] {
        assert!(h.query_by_label(label).is_some(), "{label}");
    }
}

#[test]
fn a_working_pin_asks_for_frames_and_a_ready_one_does_not() {
    let mut h = hosted();
    let frames = |h: &Harness<BimApp>| h.output().viewport_output[&egui::ViewportId::ROOT].repaint_delay;
    let mut c = comment(1, plan_of(&h, "plan"), [4000.0, 3000.0, 0.0]);
    c["state"] = json!("working");
    give(&mut h, vec![c.clone()]);
    h.run_steps(5);
    assert!(h.query_by_label("Comment 1, working").is_some());
    assert!(frames(&h) < std::time::Duration::from_secs(1), "{:?}", frames(&h));
    c["state"] = json!("ready");
    give(&mut h, vec![c]);
    h.run();
    assert!(frames(&h) > std::time::Duration::from_secs(1), "{:?}", frames(&h));
}

/// Whether a filled circle of `colour` was painted at `at`.
fn dot_at(h: &Harness<BimApp>, at: Pos2, colour: egui::Color32) -> bool {
    fn found(s: &egui::Shape, at: Pos2, colour: egui::Color32) -> bool {
        match s {
            egui::Shape::Circle(c) => c.fill == colour && c.center.distance(at) < 1.0,
            egui::Shape::Vec(v) => v.iter().any(|s| found(s, at, colour)),
            _ => false,
        }
    }
    h.output().shapes.iter().any(|c| found(&c.shape, at, colour))
}

#[test]
fn a_draft_is_a_dot_and_no_pin() {
    let mut h = hosted();
    let mut draft = comment(1, plan_of(&h, "plan"), [4000.0, 3000.0, 0.0]);
    draft["number"] = Value::Null;
    give(&mut h, vec![draft]);
    h.run();
    assert!(h.query_by_label_contains("Comment 1").is_none());
    let at = h.state().canvas.screen(P2(4000.0, 3000.0));
    assert!(dot_at(&h, at, egui::Color32::from_rgb(229, 72, 77)));
}

#[test]
fn a_view_beside_the_active_one_shows_its_own_comments_and_takes_no_clicks() {
    let mut h = hosted();
    let level = ids(&h, "level")[0];
    let section = the(&h, "section");
    let given = one_of_each(&h);
    give(&mut h, given);
    open(&mut h, Sheet::Section(section));
    open(&mut h, Sheet::Plan(level));
    h.state_mut().float_view(Sheet::Section(section), pos2(500.0, 300.0));
    open(&mut h, Sheet::Plan(level));
    assert_eq!(shown(&h), [1, 3]);
    let pin = h.get_by_label("Comment 3").rect().center();
    click_at(&mut h, pin);
    assert!(asks(&mut h).is_empty(), "the first click only makes it the active view");
}

#[test]
fn in_comment_mode_a_click_says_where_and_on_what_and_picks_nothing() {
    let mut h = hosted();
    let wall = the(&h, "wall");
    let guid = guid_of(&h, "wall");
    let level = level_name(&h, 0);
    let name = bimcraft_core::inquiry::names(&h.state().session.model, wall).unwrap();
    let before = Arc::clone(&h.state().session.model);
    commenting(&mut h);
    h.ctx.set_zoom_factor(1.25);
    h.run();
    let on_wall = h.state().canvas.screen(P2(4000.0, 0.0));
    click_at(&mut h, on_wall);
    let got = asks(&mut h);
    assert_eq!(got.len(), 1, "{got:?}");
    let place = &got[0]["placed"];
    assert_eq!(place["view"], json!({"kind": "plan", "guid": null, "name": level, "level": level}));
    assert_eq!(place["guid"], json!(guid));
    assert_eq!(place["on"], json!([{"guid": guid, "category": name.category, "name": name.name, "how": "in"}]));
    assert_eq!((&place["items"], &place["camera"]), (&json!([]), &Value::Null));
    let at: Vec<f64> = serde_json::from_value(place["at"].clone()).unwrap();
    assert!((at[0] - 4000.0).abs() < 60.0 && at[1].abs() < 60.0 && at[2] == 0.0, "{at:?}");
    let screen: Vec<f64> = serde_json::from_value(got[0]["screen"].clone()).unwrap();
    let zoom = f64::from(h.ctx.zoom_factor());
    assert!((screen[0] - f64::from(on_wall.x) * zoom).abs() < 1.0, "{screen:?} {on_wall:?}");
    assert!((screen[1] - f64::from(on_wall.y) * zoom).abs() < 1.0, "{screen:?} {on_wall:?}");
    assert_eq!(&screen[2..], [0.0, 0.0]);
    assert!(h.state().selection.is_empty(), "the wall was not picked");
    // On nothing.
    let bare = h.state().canvas.screen(P2(4000.0, 1500.0));
    click_at(&mut h, bare);
    let got = asks(&mut h);
    assert_eq!((&got[0]["placed"]["guid"], &got[0]["placed"]["on"]), (&Value::Null, &json!([])));
    // Esc leaves it, and a click picks again.
    key(&mut h, Key::Escape);
    assert_eq!(asks(&mut h), [json!({"cancel": true})]);
    click_at(&mut h, on_wall);
    assert!(asks(&mut h).is_empty());
    assert_eq!(h.state().selection, [wall]);
    assert!(Arc::ptr_eq(&before, &h.state().session.model), "nothing in the model changed");
}

/// The one place asked for by a click at `pos` in comment mode.
fn placed_at(h: &mut Harness<BimApp>, pos: Pos2) -> Value {
    click_at(h, pos);
    let got = asks(h);
    assert_eq!(got.len(), 1, "{got:?}");
    got[0]["placed"].clone()
}

#[test]
fn a_place_in_a_section_is_along_and_up() {
    let mut h = hosted();
    let section = the(&h, "section");
    open(&mut h, Sheet::Section(section));
    commenting(&mut h);
    let pos = h.state().screen(P2(5000.0, 1500.0));
    let place = placed_at(&mut h, pos);
    assert_eq!((&place["view"]["kind"], &place["view"]["guid"]), (&json!("section"), &json!(guid_of(&h, "section"))));
    let at: Vec<f64> = serde_json::from_value(place["at"].clone()).unwrap();
    assert!((at[0] - 5000.0).abs() < 60.0 && (at[1] - 1500.0).abs() < 60.0 && at[2] == 0.0, "{at:?}");
}

#[test]
fn a_place_on_a_sheet_is_on_the_paper() {
    let mut h = hosted();
    let viewport = the(&h, "viewport");
    let sheet = the(&h, "sheet");
    open(&mut h, Sheet::Paper(sheet));
    commenting(&mut h);
    let pos = h.state().screen(P2(400.0, 300.0));
    let place = placed_at(&mut h, pos);
    assert_eq!((&place["view"]["kind"], &place["view"]["guid"]), (&json!("sheet"), &json!(guid_of(&h, "sheet"))));
    assert_eq!(place["guid"], json!(h.state().session.model.guid(viewport).to_string()));
    let at: Vec<f64> = serde_json::from_value(place["at"].clone()).unwrap();
    assert!((at[0] - 400.0).abs() < 5.0 && (at[1] - 300.0).abs() < 5.0, "{at:?}");
}

#[test]
fn a_place_in_3d_is_on_the_surface_clicked_with_its_camera() {
    let mut h = hosted();
    open(&mut h, Sheet::View3D);
    commenting(&mut h);
    let top = h.state().screen3([4000.0, 0.0, 1500.0]);
    let place = placed_at(&mut h, top);
    assert_eq!(place["view"], json!({"kind": "3d", "guid": null, "name": "{3D}", "level": null}));
    assert!(place["guid"].is_string(), "{place}");
    let cam = h.state().orbit.camera.unwrap();
    let camera = &place["camera"];
    assert_eq!((&camera["azimuth"], &camera["scale"]), (&json!(cam.azimuth), &json!(cam.scale)), "{camera}");
    assert!(camera["target"].is_array() && camera.get("kind").is_none(), "{camera}");
    assert!(h.state().selection.is_empty());
}

/// Comment mode on `sheet`, then a drag from `from` to `to` and a double click at `from`: nothing of the model, of the
/// selection or of which view is open changes.
fn nothing_happens(h: &mut Harness<BimApp>, sheet: Sheet, from: Pos2, to: Pos2) {
    let before = Arc::clone(&h.state().session.model);
    drag_screen(h, from, to, PointerButton::Primary);
    h.run_steps(15);
    h.hover_at(from);
    h.run();
    for pressed in [true, false, true, false] {
        h.event(Event::PointerButton { pos: from, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
    }
    h.run();
    assert!(Arc::ptr_eq(&before, &h.state().session.model), "the model changed");
    assert!(h.state().selection.is_empty(), "{:?}", h.state().selection);
    assert_eq!(h.state().sheet, sheet);
}

#[test]
fn a_drag_and_a_double_click_in_comment_mode_do_nothing_on_a_plan() {
    let mut h = hosted();
    let sheet = h.state().sheet;
    commenting(&mut h);
    let (from, to) = (h.state().screen(P2(4000.0, 0.0)), h.state().screen(P2(4000.0, 1500.0)));
    nothing_happens(&mut h, sheet, from, to);
}

#[test]
fn a_drag_and_a_double_click_in_comment_mode_do_nothing_on_a_section() {
    let mut h = hosted();
    let section = the(&h, "section");
    let region = json!({"view": section, "region": [[0, -500], [10000, 4500]]});
    h.state_mut().session.execute("crop", &region).unwrap();
    let sheet = Sheet::Section(section);
    open(&mut h, sheet);
    commenting(&mut h);
    // From the upper level's line.
    let up = h.state().session.model.levels()[1].1.elevation;
    let (from, to) = (h.state().screen(P2(2000.0, up)), h.state().screen(P2(2000.0, up - 1500.0)));
    nothing_happens(&mut h, sheet, from, to);
    // From the crop region's right edge.
    let [lo, hi] = bimcraft_core::render::crop_region(&h.state().session.model, section).unwrap();
    let from = h.state().screen(P2(hi.0, (lo.1 + hi.1) / 2.0));
    nothing_happens(&mut h, sheet, from, from - vec2(120.0, 0.0));
}

#[test]
fn a_drag_and_a_double_click_in_comment_mode_do_nothing_on_a_sheet() {
    let mut h = hosted();
    let sheet = Sheet::Paper(the(&h, "sheet"));
    open(&mut h, sheet);
    commenting(&mut h);
    let (from, to) = (h.state().screen(P2(400.0, 300.0)), h.state().screen(P2(460.0, 300.0)));
    nothing_happens(&mut h, sheet, from, to);
}

#[test]
fn a_drag_and_a_double_click_in_comment_mode_do_nothing_in_3d() {
    let mut h = hosted();
    open(&mut h, Sheet::View3D);
    commenting(&mut h);
    let camera = h.state().orbit.camera;
    let from = h.state().screen3([4000.0, 0.0, 1000.0]);
    nothing_happens(&mut h, Sheet::View3D, from, from + vec2(90.0, 40.0));
    assert_eq!(h.state().orbit.camera, camera, "the primary button does not turn it");
}

#[test]
fn in_comment_mode_the_middle_button_still_moves_each_view() {
    let mut h = hosted();
    commenting(&mut h);
    for sheet in [None, Some(Sheet::Section(the(&h, "section"))), Some(Sheet::Paper(the(&h, "sheet"))), Some(Sheet::View3D)] {
        if let Some(sheet) = sheet {
            open(&mut h, sheet);
        }
        let seen = |h: &Harness<BimApp>| match h.state().sheet {
            Sheet::View3D => h.state().orbit.camera.map(|c| (c.target[0], c.target[1], c.target[2])),
            _ => Some((h.state().screen(P2(0.0, 0.0)).x.into(), h.state().screen(P2(0.0, 0.0)).y.into(), 0.0)),
        };
        // After a click has placed one, as after none.
        click_at(&mut h, pos2(700.0, 400.0));
        asks(&mut h);
        let before = seen(&h);
        drag_screen(&mut h, pos2(700.0, 400.0), pos2(760.0, 430.0), PointerButton::Middle);
        assert_ne!(seen(&h), before, "{:?}", h.state().sheet);
        assert!(asks(&mut h).is_empty());
    }
    // And once comment mode is left, before the next primary click.
    key(&mut h, Key::Escape);
    let before = h.state().orbit.camera.unwrap().target;
    drag_screen(&mut h, pos2(700.0, 400.0), pos2(640.0, 370.0), PointerButton::Middle);
    assert_ne!(h.state().orbit.camera.unwrap().target, before);
}

#[test]
fn showing_a_comment_opens_its_view_and_its_camera() {
    let mut h = hosted();
    let mut c = comment(6, three_d(), [4000.0, 0.0, 1500.0]);
    c["place"]["camera"] = json!({"azimuth": 30.0, "elevation": 25.0, "target": [4000.0, 3000.0, 500.0], "scale": 0.08, "lens": null});
    let given = vec![c, comment(3, view_of(&h, "section", "section"), [5000.0, 1500.0, 0.0])];
    give(&mut h, given);
    let before = Arc::clone(&h.state().session.model);
    for (id, sheet) in [("mk_6", Sheet::View3D), ("mk_3", Sheet::Section(the(&h, "section")))] {
        assert!(h.state_mut().show_comment(id));
        h.run();
        assert_eq!(h.state().sheet, sheet);
        assert!(h.query_by_label(&format!("Comment {}", &id[3..])).is_some());
    }
    assert!(h.state_mut().show_comment("mk_6"));
    h.run();
    let cam = h.state().orbit.camera.unwrap();
    assert_eq!((cam.azimuth, cam.elevation, cam.target), (30.0, 25.0, [4000.0, 3000.0, 500.0]));
    assert!(h.state().selection.is_empty());
    assert!(Arc::ptr_eq(&before, &h.state().session.model), "showing changes nothing in the model");
}

#[test]
fn showing_a_comment_on_screen_moves_nothing_and_one_off_screen_is_brought_to_it() {
    let mut h = hosted();
    let given = vec![
        comment(1, plan_of(&h, "plan"), [4000.0, 3000.0, 0.0]),
        comment(2, plan_of(&h, "plan"), [90_000.0, 3000.0, 0.0]),
        comment(3, view_of(&h, "section", "section"), [90_000.0, 1500.0, 0.0]),
    ];
    give(&mut h, given);
    h.run();
    let corner = |h: &Harness<BimApp>| h.state().screen(P2(0.0, 0.0));
    let before = corner(&h);
    assert!(h.state_mut().show_comment("mk_1"));
    h.run();
    assert_eq!(corner(&h), before);
    for id in ["mk_2", "mk_3"] {
        assert!(h.state_mut().show_comment(id));
        h.run();
        assert!(h.query_by_label(&format!("Comment {}", &id[3..])).is_some(), "{id}");
    }
}

#[test]
fn showing_one_whose_view_is_gone_says_so() {
    let mut h = hosted();
    let mut gone = comment(1, view_of(&h, "section", "section"), [5000.0, 1500.0, 0.0]);
    let level = comment(2, json!({"kind": "plan", "guid": null, "name": "Attic", "level": "Attic"}), [0.0, 0.0, 0.0]);
    let mut garbled = comment(4, three_d(), [0.0, 0.0, 0.0]);
    garbled["place"]["view"]["guid"] = json!("not a guid");
    let section = the(&h, "section");
    h.state_mut().session.execute("delete", &json!({"ids": [section]})).unwrap();
    gone["id"] = json!("mk_1");
    give(&mut h, vec![gone, level, garbled]);
    h.run();
    let sheet = h.state().sheet;
    for id in ["mk_1", "mk_2", "mk_4", "mk_9"] {
        assert!(!h.state_mut().show_comment(id), "{id}");
    }
    assert_eq!(h.state().sheet, sheet);
}

#[test]
fn what_is_not_comments_is_refused() {
    let mut h = hosted();
    assert!(h.state_mut().set_comments("[]").is_err());
    assert!(h.state_mut().set_comments("{").is_err());
    let mut c = comment(1, three_d(), [0.0, 0.0, 0.0]);
    let on = json!({"guid": null, "category": "wall", "name": "a", "how": "in"});
    c["place"]["on"] = Value::Array(vec![on; 21]);
    assert!(h.state_mut().set_comments(&json!({"comments": [c]}).to_string()).is_err());
}
