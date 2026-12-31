//! The hosting page's comments (`comments/`): numbered pins on the views they are on, their states, a click on one, comment
//! mode, where a click says where the next goes and moves or picks nothing, and showing a comment's place.

use super::*;
use crate::dock::Palette;

const VIEWS: &str = r#"wall {"points": [[0,0],[8000,0],[8000,6000],[0,6000]], "closed": true}
section {"start": [-1000,3000], "end": [9000,3000]}
elevation {"at": [4000,-3000], "facing": "north"}
sheet {}
place {"sheet": "A101", "view": "Level 1", "at": [400, 300]}"#;

pub(super) fn hosted() -> Harness<'static, BimApp> {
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

pub(super) fn the(h: &Harness<BimApp>, category: &str) -> Id {
    ids(h, category)[0]
}

pub(super) fn guid_of(h: &Harness<BimApp>, category: &str) -> String {
    h.state().session.model.guid(the(h, category)).to_string()
}

pub(super) fn level_name(h: &Harness<BimApp>, i: usize) -> String {
    h.state().session.model.view_name(ids(h, "level")[i]).unwrap().to_string()
}

/// The `view` of a place on a plan of the first level.
pub(super) fn plan_of(h: &Harness<BimApp>, kind: &str) -> Value {
    json!({"kind": kind, "guid": null, "name": level_name(h, 0), "level": level_name(h, 0)})
}

/// The `view` of a place on the view that is the project's only `category`.
pub(super) fn view_of(h: &Harness<BimApp>, kind: &str, category: &str) -> Value {
    json!({"kind": kind, "guid": guid_of(h, category), "name": "a view", "level": null})
}

pub(super) fn three_d() -> Value {
    json!({"kind": "3d", "guid": null, "name": "{3D}", "level": null})
}

pub(super) fn comment(number: u32, view: Value, at: [f64; 3]) -> Value {
    json!({"id": format!("mk_{number}"), "number": number, "colour": [229, 72, 77], "state": "",
        "place": {"view": view, "at": at}})
}

pub(super) fn give(h: &mut Harness<BimApp>, comments: Vec<Value>) {
    h.state_mut().set_comments(&json!({"comments": comments, "chosen": null}).to_string()).unwrap();
}

pub(super) fn open(h: &mut Harness<BimApp>, sheet: Sheet) {
    h.state_mut().open_sheet(sheet);
    h.run();
}

fn commenting(h: &mut Harness<BimApp>) {
    h.state_mut().set_comment_tool(r#"{"tool": "pin", "colour": [229, 72, 77]}"#).unwrap();
    h.run();
}

pub(super) fn asks(h: &mut Harness<BimApp>) -> Vec<Value> {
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
        (Sheet::Plan(ids(&h, "level")[1]), 0),
    ];
    for (sheet, number) in views {
        open(&mut h, sheet);
        assert_eq!(shown(&h), if number == 0 { vec![] } else { vec![number] }, "{sheet:?}");
    }
    // In 3D, the 3D comment and the plans' bare pins, which are points of the model.
    open(&mut h, Sheet::View3D);
    assert_eq!(shown(&h), [1, 2, 6]);
}

/// A drawing of a comment on a plan.
fn line() -> Value {
    json!([{"shape": "line", "points": [[0.0, 0.0], [1000.0, 0.0]]}])
}

#[test]
fn a_plan_s_drawings_and_its_draft_s_dot_do_not_show_in_3d() {
    let mut h = hosted();
    let mut drawn = comment(1, plan_of(&h, "plan"), [4000.0, 3000.0, 0.0]);
    drawn["place"]["items"] = line();
    let mut draft = comment(2, plan_of(&h, "plan"), [4000.0, 3000.0, 0.0]);
    draft["number"] = Value::Null;
    give(&mut h, vec![drawn, draft]);
    open(&mut h, Sheet::View3D);
    assert!(shown(&h).is_empty());
    let at = h.state().screen3([4000.0, 3000.0, 0.0]);
    assert!(!dot_at(&h, at, egui::Color32::from_rgb(229, 72, 77)));
}

#[test]
fn showing_a_comment_the_view_already_shows_stays_in_it() {
    let mut h = hosted();
    let level = ids(&h, "level")[0];
    let camera = h.state_mut().session.execute("camera", &json!({"eye": [-9000, -9000, 6000], "target": [4000, 3000, 1000]}));
    let camera = camera.unwrap()["id"].as_u64().unwrap();
    let guid = h.state().session.model.guid(camera).to_string();
    let mut on_camera = comment(7, three_d(), [4000.0, 3000.0, 1000.0]);
    on_camera["place"]["view"]["guid"] = json!(guid);
    let given =
        vec![comment(1, plan_of(&h, "plan"), [4000.0, 3000.0, 0.0]), comment(2, plan_of(&h, "plan"), [200_000.0, 3000.0, 0.0]), on_camera];
    give(&mut h, given);
    open(&mut h, Sheet::View3D);
    for id in ["mk_1", "mk_2", "mk_7"] {
        assert!(h.state_mut().show_comment(id));
        h.run();
        assert_eq!((h.state().sheet, h.state().active_3d() == Some(camera)), (Sheet::View3D, false), "{id}");
        assert!(h.query_by_label(&format!("Comment {}", &id[3..])).is_some(), "{id} is on screen");
    }
    open(&mut h, Sheet::Plan(level));
    assert!(h.state_mut().show_comment("mk_1"));
    h.run();
    assert_eq!(h.state().sheet, Sheet::Plan(level));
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
    // The next frame in a tenth of a second, less the step egui takes off it.
    let wait = frames(&h);
    assert!(wait > std::time::Duration::from_millis(40) && wait < std::time::Duration::from_millis(101), "{wait:?}");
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
    h.input_mut().viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(2.0);
    h.ctx.set_zoom_factor(1.25);
    h.run();
    assert_eq!(h.ctx.pixels_per_point(), 2.5);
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
    let sheet = the(&h, "sheet");
    open(&mut h, Sheet::Paper(sheet));
    commenting(&mut h);
    let pos = h.state().screen(P2(400.0, 300.0));
    let place = placed_at(&mut h, pos);
    assert_eq!((&place["view"]["kind"], &place["view"]["guid"]), (&json!("sheet"), &json!(guid_of(&h, "sheet"))));
    // Of the view placed there, as a stroke's.
    let placed = guid_of(&h, "level");
    assert_eq!((&place["guid"], &place["on"][0]["guid"]), (&json!(placed), &json!(placed)), "{place}");
    assert_eq!(place["on"][0]["name"], json!(level_name(&h, 0)));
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
    let span = f64::from(cam.width) / cam.scale;
    assert_eq!((&camera["azimuth"], &camera["span"]), (&json!(cam.azimuth), &json!(span)), "{camera}");
    assert!(camera["target"].is_array() && camera.get("kind").is_none(), "{camera}");
    assert!(h.state().selection.is_empty());
}

/// Comment mode on `sheet`, then a drag from `from` to `to` and a double click at `from`: nothing of the model, of the
/// selection or of which view is open changes.
fn nothing_happens(h: &mut Harness<BimApp>, sheet: Sheet, from: Pos2, to: Pos2) {
    let before = Arc::clone(&h.state().session.model);
    let selected = h.state().selection.clone();
    drag_screen(h, from, to, PointerButton::Primary);
    h.run_steps(15);
    h.hover_at(from);
    h.run();
    for pressed in [true, false, true, false] {
        h.event(Event::PointerButton { pos: from, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
    }
    h.run();
    assert!(Arc::ptr_eq(&before, &h.state().session.model), "the model changed");
    assert_eq!(h.state().selection, selected);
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

/// The south wall selected, then comment mode.
fn commenting_with_a_wall_selected(h: &mut Harness<BimApp>) -> Id {
    let wall = the(h, "wall");
    h.state_mut().selection = vec![wall];
    h.run();
    commenting(h);
    wall
}

#[test]
fn a_control_and_a_grip_do_nothing_in_comment_mode_on_a_plan() {
    let mut h = hosted();
    let wall = commenting_with_a_wall_selected(&mut h);
    let before = Arc::clone(&h.state().session.model);
    for label in ["Flip exterior side", "Make this temporary dimension permanent"] {
        let at = h.get_all_by_label(label).next().unwrap().rect().center();
        click_at(&mut h, at);
        assert!(Arc::ptr_eq(&before, &h.state().session.model), "{label}");
    }
    // The wall's end grip.
    let end = h.state().screen(P2(8000.0, 0.0));
    drag_screen(&mut h, end, end + vec2(60.0, 40.0), PointerButton::Primary);
    assert!(Arc::ptr_eq(&before, &h.state().session.model), "the end grip");
    assert_eq!(h.state().selection, [wall]);
}

#[test]
fn a_drag_and_a_double_click_in_comment_mode_do_nothing_in_3d() {
    let mut h = hosted();
    open(&mut h, Sheet::View3D);
    // With a wall selected, so that its handles are there to drag.
    let wall = commenting_with_a_wall_selected(&mut h);
    let camera = h.state().orbit.camera;
    for (_, at) in bimcraft_core::handles::of(&h.state().session.model, wall) {
        let from = h.state().screen3(at);
        nothing_happens(&mut h, Sheet::View3D, from, from + vec2(40.0, -60.0));
    }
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
    c["place"]["camera"] = json!({"azimuth": 30.0, "elevation": 25.0, "target": [4000.0, 3000.0, 500.0], "span": 14_000.0, "lens": null});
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
}

#[test]
fn one_bad_comment_is_left_out_and_the_rest_kept() {
    let mut h = hosted();
    let mut too_much = comment(1, plan_of(&h, "plan"), [2000.0, 3000.0, 0.0]);
    let on = json!({"guid": null, "category": "wall", "name": "a", "how": "in"});
    too_much["place"]["on"] = Value::Array(vec![on; 21]);
    let mut no_state = comment(2, plan_of(&h, "plan"), [4000.0, 3000.0, 0.0]);
    no_state["state"] = json!("dreaming");
    let good = comment(3, plan_of(&h, "plan"), [6000.0, 3000.0, 0.0]);
    give(&mut h, vec![too_much, no_state, good]);
    h.run();
    assert_eq!(shown(&h), [3]);
}

#[test]
fn past_the_most_a_view_shows_the_first_are_kept() {
    let mut h = hosted();
    let given: Vec<Value> = (1..=2001).map(|n| comment(n, plan_of(&h, "plan"), [4000.0, 3000.0, 0.0])).collect();
    give(&mut h, given);
    assert!(h.state_mut().show_comment("mk_2000"));
    assert!(!h.state_mut().show_comment("mk_2001"));
}

/// A window of `size`, at `ppp` pixels a point, with `VIEWS` hosted.
fn window(size: [f32; 2], ppp: f32) -> Harness<'static, BimApp> {
    let mut h = hosted();
    h.set_size(size.into());
    h.input_mut().viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(ppp);
    h.run();
    h
}

/// The model points at the left and the right edge of the 3D view, level with its target.
fn edges(h: &Harness<BimApp>) -> [[f64; 3]; 2] {
    let cam = h.state().orbit.camera.unwrap();
    let (e, a) = (cam.elevation.to_radians(), cam.azimuth.to_radians());
    let back = [e.cos() * a.cos(), e.cos() * a.sin(), e.sin()];
    let row = f64::from(cam.height) / 2.0;
    [0.0, f64::from(cam.width)].map(|x| cam.on((x, row), cam.target, back).unwrap())
}

#[test]
fn a_3d_comment_shows_the_same_width_of_the_model_in_another_window() {
    for perspective in [false, true] {
        let shot = |h: &mut Harness<BimApp>| {
            if perspective {
                let camera = h.state_mut().session.execute("camera", &json!({"eye": [-9000, -9000, 6000], "target": [4000, 3000, 1000]}));
                let camera = camera.unwrap()["id"].as_u64().unwrap();
                h.state_mut().open_3d(Some(camera));
                h.run();
                Some(h.state().session.model.guid(camera).to_string())
            } else {
                open(h, Sheet::View3D);
                None
            }
        };
        let mut made = window([1280.0, 800.0], 1.0);
        shot(&mut made);
        commenting(&mut made);
        let top = made.state().screen3([4000.0, 0.0, 1500.0]);
        let place = placed_at(&mut made, top);
        let seen = edges(&made);
        let mut h = window([1000.0, 900.0], 2.0);
        let guid = shot(&mut h);
        let mut c = comment(1, three_d(), [0.0, 0.0, 0.0]);
        c["place"] = place;
        // The other window's model is its own, so its camera has another GUID.
        c["place"]["view"]["guid"] = json!(guid);
        give(&mut h, vec![c]);
        assert!(h.state_mut().show_comment("mk_1"));
        h.run();
        let cam = h.state().orbit.camera.unwrap();
        assert_eq!(cam.lens.is_some(), perspective);
        for (point, x) in seen.into_iter().zip([0.0, f64::from(cam.width)]) {
            let (at, ..) = cam.project(point);
            assert!((at - x).abs() < 1.0, "perspective {perspective}: {point:?} at {at}, not {x}");
        }
    }
}

#[test]
fn a_camera_past_what_the_view_allows_is_held_to_it() {
    let mut h = hosted();
    let camera = |azimuth: f64, elevation: f64, span: f64| json!({"azimuth": azimuth, "elevation": elevation, "target": [4000.0, 3000.0, 500.0], "span": span, "lens": 1.0});
    let mut wild = comment(1, three_d(), [4000.0, 3000.0, 500.0]);
    wild["place"]["camera"] = camera(750.0, 120.0, 14_000.0);
    let mut no_width = comment(2, three_d(), [4000.0, 3000.0, 500.0]);
    no_width["place"]["camera"] = camera(10.0, 10.0, 0.0);
    give(&mut h, vec![wild, no_width]);
    open(&mut h, Sheet::View3D);
    assert!(h.state_mut().show_comment("mk_1"));
    h.run();
    let cam = h.state().orbit.camera.unwrap();
    assert_eq!((cam.azimuth, cam.elevation), (30.0, 89.0));
    // A camera that shows no width of the model is none.
    assert!(h.state_mut().show_comment("mk_2"));
    h.run();
    assert_eq!(h.state().orbit.camera.unwrap().azimuth, 30.0);
}

#[test]
fn what_the_page_sends_is_held_to_its_size() {
    let mut h = hosted();
    let long = "x".repeat(201);
    let refused = |h: &mut Harness<BimApp>, change: &dyn Fn(&mut Value)| {
        let mut c = comment(1, plan_of(h, "plan"), [0.0, 0.0, 0.0]);
        change(&mut c);
        let id = c["id"].as_str().unwrap_or_default().to_string();
        give(h, vec![c]);
        !h.state_mut().show_comment(&id)
    };
    assert!(refused(&mut h, &|c| c["id"] = json!(long)));
    for points in [json!([[1.0]]), json!([[1.0, 2.0, 3.0, 4.0]])] {
        assert!(refused(&mut h, &|c| c["place"]["items"] = json!([{"shape": "line", "points": points}])), "{points}");
    }
    assert!(refused(&mut h, &|c| c["place"]["items"] = json!([{"shape": long, "points": []}])));
    // A long name is cut: the comment is still given.
    let mut named = comment(1, plan_of(&h, "plan"), [4000.0, 3000.0, 0.0]);
    named["place"]["on"] = json!([{"guid": null, "category": long, "name": long, "how": long}]);
    // A second with the same id is left out.
    let mut twin = comment(2, plan_of(&h, "plan"), [6000.0, 3000.0, 0.0]);
    twin["id"] = named["id"].clone();
    give(&mut h, vec![named, twin]);
    h.run();
    assert_eq!(shown(&h), [1]);
}

#[test]
fn a_working_pin_just_off_the_view_asks_for_no_frames() {
    let mut h = hosted();
    let (left, right) = (h.state().screen(P2(0.0, 3000.0)), h.state().screen(P2(1000.0, 3000.0)));
    // Past the view's right edge by more than its head is wide.
    let x = f64::from((h.state().view_rect.right() + 16.0 - left.x) / (right.x - left.x)) * 1000.0;
    let mut c = comment(1, plan_of(&h, "plan"), [x, 3000.0, 0.0]);
    c["state"] = json!("working");
    give(&mut h, vec![c]);
    h.run();
    assert!(h.output().viewport_output[&egui::ViewportId::ROOT].repaint_delay > std::time::Duration::from_secs(1));
}

#[test]
fn a_working_comment_on_another_view_asks_for_no_frames() {
    let mut h = hosted();
    let mut c = comment(1, plan_of(&h, "plan"), [4000.0, 3000.0, 0.0]);
    c["state"] = json!("working");
    give(&mut h, vec![c]);
    let section = the(&h, "section");
    h.state_mut().open_sheet(Sheet::Section(section));
    h.run();
    assert!(h.output().viewport_output[&egui::ViewportId::ROOT].repaint_delay > std::time::Duration::from_secs(1));
}

#[test]
fn in_comment_mode_the_wheel_still_moves_each_view() {
    let mut h = hosted();
    commenting(&mut h);
    for sheet in [None, Some(Sheet::Section(the(&h, "section"))), Some(Sheet::Paper(the(&h, "sheet"))), Some(Sheet::View3D)] {
        if let Some(sheet) = sheet {
            open(&mut h, sheet);
        }
        let seen = |h: &Harness<BimApp>| match h.state().sheet {
            Sheet::View3D => h.state().orbit.camera.map(|c| c.scale),
            _ => Some(f64::from(h.state().screen(P2(1000.0, 0.0)).x - h.state().screen(P2(0.0, 0.0)).x)),
        };
        let before = seen(&h);
        h.hover_at(pos2(700.0, 400.0));
        h.event(Event::MouseWheel {
            unit: MouseWheelUnit::Line,
            delta: vec2(0.0, 2.0),
            phase: TouchPhase::Move,
            modifiers: Modifiers::NONE,
        });
        h.run();
        assert_ne!(seen(&h), before, "{:?}", h.state().sheet);
    }
}

#[test]
fn pins_are_under_the_navigation_bar() {
    let mut h = hosted();
    let (section, sheet) = (the(&h, "section"), the(&h, "sheet"));
    for (to, kind, category) in [(Sheet::Section(section), "section", "section"), (Sheet::Paper(sheet), "sheet", "sheet")] {
        open(&mut h, to);
        // A pin whose head stands on the bar's first button.
        let button = h.state().nav_corner(h.state().view_rect) + vec2(16.0, 20.0);
        let (o, unit) = (h.state().screen(P2(0.0, 0.0)), h.state().screen(P2(1000.0, 1000.0)));
        let k = f64::from(unit.x - o.x) / 1000.0;
        let point = button + vec2(0.0, 17.0);
        let at = [f64::from(point.x - o.x) / k, f64::from(o.y - point.y) / k, 0.0];
        let c = comment(1, view_of(&h, kind, category), at);
        give(&mut h, vec![c]);
        h.run();
        let pin = h.get_by_label("Comment 1").rect();
        assert!(pin.contains(button), "{pin:?} {button:?}");
        click_at(&mut h, button);
        assert!(asks(&mut h).is_empty(), "{kind}: the bar's button took the pin's click");
    }
}

/// Two doors, the second of another width, so that the door schedule's rows are told apart by their type; four walls.
const DOORS: &str = r#"door {"at": [2000, 0]}
door {"at": [6000, 0], "type": "Single 800 x 2100"}"#;
const NARROW: &str = "Single 800 x 2100";
const WIDE: &str = "Single 900 x 2100";

fn scheduled() -> Harness<'static, BimApp> {
    let mut h = hosted();
    h.state_mut().session.script(DOORS).unwrap();
    open(&mut h, Sheet::Schedule("door"));
    h
}

/// The `view` of a place on a schedule every project has, not yet the project's.
fn standard(name: &str) -> Value {
    json!({"kind": "schedule", "guid": null, "name": name, "level": null})
}

fn on_door(h: &Harness<BimApp>, number: u32, door: usize) -> Value {
    let mut c = comment(number, standard("Door Schedule"), [0.0, 0.0, 0.0]);
    c["place"]["guid"] = json!(h.state().session.model.guid(ids(h, "door")[door]).to_string());
    c
}

fn cell(h: &Harness<BimApp>, text: &str) -> egui::Rect {
    h.get_by_label(text).rect()
}

/// A point of the row `text` is in that no words are under.
fn beside(h: &Harness<BimApp>, text: &str) -> Pos2 {
    let r = cell(h, text);
    pos2(r.right() + 14.0, r.center().y)
}

#[test]
fn in_comment_mode_a_row_takes_a_comment_on_its_element() {
    let mut h = scheduled();
    let door = ids(&h, "door")[1];
    let guid = h.state().session.model.guid(door).to_string();
    let name = bimcraft_core::inquiry::names(&h.state().session.model, door).unwrap();
    h.input_mut().viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(2.0);
    h.ctx.set_zoom_factor(1.25);
    for tool in ["pin", "box", "text"] {
        h.state_mut().set_comment_tool(&json!({"tool": tool}).to_string()).unwrap();
        h.run();
        for pos in [cell(&h, NARROW).center(), beside(&h, NARROW)] {
            click_at(&mut h, pos);
            let got = asks(&mut h);
            assert_eq!(got.len(), 1, "{tool}: {got:?}");
            let place = &got[0]["placed"];
            assert_eq!(place["view"], standard("Door Schedule"));
            assert_eq!((&place["at"], &place["guid"]), (&json!([0.0, 0.0, 0.0]), &json!(guid)));
            assert_eq!(place["on"], json!([{"guid": guid, "category": name.category, "name": name.name, "how": "in"}]));
            assert_eq!((&place["items"], &place["camera"]), (&json!([]), &Value::Null));
            let screen: Vec<f64> = serde_json::from_value(got[0]["screen"].clone()).unwrap();
            let zoom = f64::from(h.ctx.zoom_factor());
            let [left, top, width, height] = screen[..] else { panic!("{screen:?}") };
            let words = cell(&h, NARROW);
            assert!(left <= f64::from(words.left()) * zoom && left + width >= f64::from(words.right()) * zoom, "{screen:?}");
            assert!(top <= f64::from(words.top()) * zoom && top + height >= f64::from(words.bottom()) * zoom, "{screen:?}");
            assert!(height < f64::from(words.height() + 10.0) * zoom, "one row: {screen:?} {words:?}");
        }
        assert!(h.state().selection.is_empty(), "nothing is picked");
    }
    // A right click opens no menu.
    let pos = cell(&h, NARROW).center();
    for pressed in [true, false] {
        h.event(Event::PointerButton { pos, button: PointerButton::Secondary, pressed, modifiers: Modifiers::NONE });
    }
    h.run();
    assert!(!egui::Popup::is_any_open(&h.ctx) && asks(&mut h).is_empty());
    // The row under the pointer is lit, and no other.
    h.hover_at(beside(&h, NARROW));
    h.run();
    let lit = lights(&h);
    assert_eq!(lit.len(), 1, "{lit:?}");
    assert!(lit[0].y_range().contains(cell(&h, NARROW).center().y) && !lit[0].y_range().contains(cell(&h, WIDE).center().y));
}

/// The rows lit, by the fill they are lit with.
fn lights(h: &Harness<BimApp>) -> Vec<egui::Rect> {
    let fill = crate::style::pal().accent.gamma_multiply(crate::comments::ROW_LIGHT);
    h.output()
        .shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Rect(r) if r.fill == fill => Some(r.rect),
            _ => None,
        })
        .collect()
}

#[test]
fn a_row_shows_its_pins() {
    let mut h = scheduled();
    let before = cell(&h, NARROW);
    // A comment of another view, on the same door, is not the schedule's, and moves nothing in it.
    let mut elsewhere = on_door(&h, 3, 1);
    elsewhere["place"]["view"] = plan_of(&h, "plan");
    give(&mut h, vec![elsewhere.clone()]);
    h.run();
    assert!(shown(&h).is_empty());
    assert_eq!(cell(&h, NARROW), before);
    let mut ready = on_door(&h, 1, 1);
    ready["state"] = json!("ready");
    let mut draft = on_door(&h, 4, 0);
    draft["number"] = Value::Null;
    let second = on_door(&h, 2, 1);
    give(&mut h, vec![ready, second, elsewhere, draft]);
    h.run();
    let row = cell(&h, NARROW);
    let pins = ["Comment 1, ready to check", "Comment 2"].map(|label| h.get_by_label(label).rect());
    assert!(h.query_by_label("Comment 3").is_none() && h.query_by_label("Comment 4").is_none());
    for pin in pins {
        assert!((pin.center().y - row.center().y).abs() < 1.0, "on its row: {pin:?} {row:?}");
    }
    assert!(pins[0].right() <= pins[1].left(), "side by side: {pins:?}");
    // The column is as wide as they need, so they are over no words.
    let moved = row.left() - before.left();
    assert!(moved >= pins[1].right() - pins[0].left(), "{moved} {pins:?}");
    assert_eq!(row.width(), before.width());
    let heading = cell(&h, "Mark");
    assert!(pins[1].right() < heading.left(), "before the table's own first column: {pins:?} {heading:?}");
    // The draft is its dot on its row, in the first pin's place.
    let dot = circles(&h, egui::Color32::from_rgb(229, 72, 77), 4.5);
    let words = cell(&h, WIDE).center();
    assert!(dot.len() == 1 && (dot[0].x - pins[0].center().x).abs() < 1.0 && (dot[0].y - words.y).abs() < 2.0, "{dot:?} {words:?}");
    click_at(&mut h, pins[0].center());
    assert_eq!(asks(&mut h), [json!({"open": "mk_1"})]);
    assert!(h.state().selection.is_empty());
    // With a tool in hand a pin still opens its comment, and places none.
    commenting(&mut h);
    let pin = h.get_by_label("Comment 2").rect().center();
    click_at(&mut h, pin);
    assert_eq!(asks(&mut h), [json!({"open": "mk_2"})]);
}

#[test]
fn a_total_or_a_group_of_many_takes_none() {
    let mut h = hosted();
    let made = h.state_mut().session.execute(
        "schedule",
        &json!({"name": "Walls by Type", "category": "walls", "fields": ["Type", {"name": "Length", "total": true}], "sort": ["Type"],
            "grouped": true}),
    );
    let walls = made.unwrap();
    assert_eq!(walls["rows"].as_array().unwrap().len(), 1, "{walls}");
    open(&mut h, Sheet::Table(walls["id"].as_u64().unwrap()));
    commenting(&mut h);
    let said = |h: &Harness<BimApp>| h.state().status.text.clone();
    let heading = cell(&h, "Type");
    let total = cell(&h, "Total");
    let row = pos2(total.center().x, (heading.center().y + total.center().y) / 2.0);
    for pos in [heading.center(), row, total.center()] {
        h.state_mut().status = Default::default();
        click_at(&mut h, pos);
        assert!(asks(&mut h).is_empty(), "{pos:?}");
        assert_eq!(said(&h), "Choose a row of one element", "{pos:?}");
        assert!(h.state().selection.is_empty(), "{pos:?}");
    }
    h.hover_at(row);
    h.run();
    assert!(lights(&h).is_empty(), "a row that takes none is not lit");
}

#[test]
fn esc_and_the_letters_work_on_a_schedule() {
    let mut h = scheduled();
    commenting(&mut h);
    key(&mut h, Key::B);
    assert_eq!(asks(&mut h), [json!({"tool": "box"})]);
    key(&mut h, Key::Escape);
    assert_eq!(asks(&mut h), [json!({"cancel": true})]);
    // A click then picks the row's door again.
    let pos = cell(&h, NARROW).center();
    click_at(&mut h, pos);
    assert!(asks(&mut h).is_empty());
    assert_eq!(h.state().selection, [ids(&h, "door")[1]]);
}

#[test]
fn showing_a_comment_opens_its_schedule_at_its_row() {
    let mut h = hosted();
    for n in 0..60 {
        h.state_mut().session.execute("level", &json!({"elevation": 10_000 + n * 3000})).unwrap();
    }
    let rows = h.state_mut().session.execute("schedule", &json!({"category": "levels"})).unwrap();
    let last = rows["elements"].as_array().unwrap().last().unwrap()[0].as_u64().unwrap();
    let mut c = comment(1, standard("Level Schedule"), [0.0, 0.0, 0.0]);
    c["place"]["guid"] = json!(h.state().session.model.guid(last).to_string());
    let mut gone = comment(2, standard("Level Schedule"), [0.0, 0.0, 0.0]);
    gone["place"]["guid"] = json!("not there");
    give(&mut h, vec![c, gone]);
    h.run();
    assert!(h.state_mut().show_comment("mk_1"));
    h.run_steps(20);
    assert_eq!(h.state().sheet, Sheet::Schedule("level"));
    let (pin, view) = (h.get_by_label("Comment 1").rect(), h.state().view_rect);
    assert!(view.contains_rect(pin), "scrolled to: {pin:?} {view:?}");
    let lit = lights(&h);
    assert!(lit.len() == 1 && lit[0].y_range().contains(pin.center().y), "{lit:?} {pin:?}");
    // For a moment only.
    h.run_steps(40);
    assert!(lights(&h).is_empty());
    // Its row gone, the schedule is still where it was.
    let level = ids(&h, "level")[0];
    open(&mut h, Sheet::Plan(level));
    assert!(h.state_mut().show_comment("mk_2"));
    h.run();
    assert_eq!(h.state().sheet, Sheet::Schedule("level"));
    assert!(lights(&h).is_empty());
}

/// A picture of a schedule with two pins, to look at: `BIMCRAFT_SHOTS=<folder>`.
#[test]
fn pictures_of_a_schedules_pins() {
    let Ok(folder) = std::env::var("BIMCRAFT_SHOTS") else { return };
    let mut h = scheduled();
    let mut ready = on_door(&h, 1, 1);
    ready["state"] = json!("ready");
    let mut asked = on_door(&h, 2, 1);
    asked["state"] = json!("question");
    asked["colour"] = json!([37, 99, 235]);
    let third = on_door(&h, 3, 0);
    h.state_mut().set_comments(&json!({"comments": [ready, asked, third], "chosen": "mk_3"}).to_string()).unwrap();
    commenting(&mut h);
    h.hover_at(beside(&h, WIDE));
    h.run_steps(3);
    h.render().unwrap().save(std::path::Path::new(&folder).join("schedule-pins.png")).unwrap();
}

/// Where the filled circles of `colour` and `radius` were painted.
fn circles(h: &Harness<BimApp>, colour: egui::Color32, radius: f32) -> Vec<Pos2> {
    fn found(s: &egui::Shape, colour: egui::Color32, radius: f32, out: &mut Vec<Pos2>) {
        match s {
            egui::Shape::Circle(c) if c.fill == colour && c.radius == radius => out.push(c.center),
            egui::Shape::Vec(v) => v.iter().for_each(|s| found(s, colour, radius, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    h.output().shapes.iter().for_each(|c| found(&c.shape, colour, radius, &mut out));
    out
}

/// Comment 1 on the narrow door's row of the door schedule, placed by a click there.
fn placed_on_the_door(h: &mut Harness<BimApp>) -> Value {
    commenting(h);
    let pos = cell(h, NARROW).center();
    let place = placed_at(h, pos);
    key(h, Key::Escape);
    asks(h);
    let mut c = comment(1, three_d(), [0.0, 0.0, 0.0]);
    c["place"] = place;
    c
}

/// Shows comment 1 from a plan, and says its pin is there.
fn shows_its_pin(h: &mut Harness<BimApp>) {
    let level = ids(h, "level")[0];
    open(h, Sheet::Plan(level));
    assert!(h.state_mut().show_comment("mk_1"));
    h.run();
    assert!(h.query_by_label("Comment 1").is_some(), "{:?}", h.state().sheet);
}

fn sorted_doors(h: &mut Harness<BimApp>) {
    h.state_mut().session.execute("schedule", &json!({"category": "doors", "sort": ["Mark"], "grouped": false})).unwrap();
    h.run();
}

#[test]
fn a_comment_on_a_standard_schedule_stays_when_the_project_changes_it() {
    let mut h = scheduled();
    let before = placed_on_the_door(&mut h);
    assert_eq!(before["place"]["view"]["guid"], Value::Null);
    give(&mut h, vec![before.clone()]);
    sorted_doors(&mut h);
    assert!(h.query_by_label("Comment 1").is_some(), "on the project's copy, which is up");
    shows_its_pin(&mut h);
    // One placed on the copy has its GUID, and stays when the project goes back to the standard schedule.
    give(&mut h, Vec::new());
    let on_copy = placed_on_the_door(&mut h);
    assert!(on_copy["place"]["view"]["guid"].is_string(), "{on_copy}");
    give(&mut h, vec![on_copy]);
    h.state_mut().session.execute("undo", &json!({})).unwrap();
    assert!(ids(&h, "schedule").is_empty());
    shows_its_pin(&mut h);
}

#[test]
fn a_standard_schedule_is_the_same_in_another_language() {
    let mut h = scheduled();
    let english = placed_on_the_door(&mut h);
    let mut german = english.clone();
    german["place"]["view"]["name"] = json!("Türtabelle");
    h.state_mut().lang = crate::lang::Lang::German;
    give(&mut h, vec![english]);
    shows_its_pin(&mut h);
    sorted_doors(&mut h);
    shows_its_pin(&mut h);
    h.state_mut().lang = crate::lang::Lang::English;
    give(&mut h, vec![german]);
    shows_its_pin(&mut h);
}

#[test]
fn many_pins_on_a_row_overlap_and_each_can_still_be_clicked() {
    let mut h = scheduled();
    let four: Vec<Value> = (1..=4).map(|n| on_door(&h, n, 1)).collect();
    give(&mut h, four);
    h.run();
    let four = cell(&h, NARROW).left();
    let given: Vec<Value> = (1..=9).map(|n| on_door(&h, n, 1)).collect();
    for chosen in [None, Some(5)] {
        let id = chosen.map(|n| format!("mk_{n}"));
        h.state_mut().set_comments(&json!({"comments": given, "chosen": id}).to_string()).unwrap();
        h.run();
        assert_eq!(cell(&h, NARROW).left(), four, "the column is no wider than four need");
        let pins: Vec<egui::Rect> = (1..=9).map(|n| h.get_by_label(&format!("Comment {n}")).rect()).collect();
        for (n, pin) in (1..).zip(&pins) {
            // The part its neighbours leave of it: its left edge before the one on top, its right after.
            let right = chosen.is_some_and(|c| n > c);
            let x = if right { pin.right() - 1.0 } else { pin.left() + 1.0 };
            click_at(&mut h, pos2(x, pin.center().y));
            assert_eq!(asks(&mut h), [json!({"open": format!("mk_{n}")})], "chosen {chosen:?}");
        }
        if let Some(c) = chosen {
            let pin = pins[c as usize - 1];
            for x in [pin.left() + 1.0, pin.center().x, pin.right() - 1.0] {
                click_at(&mut h, pos2(x, pin.center().y));
                assert_eq!(asks(&mut h), [json!({"open": format!("mk_{c}")})], "the chosen one is on top");
            }
        }
    }
}

#[test]
fn a_schedule_s_first_pass_keeps_the_comment_to_be_shown() {
    let mut h = scheduled();
    let c = on_door(&h, 1, 1);
    let ctx = h.ctx.clone();
    let screen = egui::Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 800.0));
    let input = || egui::RawInput { screen_rect: Some(screen), ..Default::default() };
    let frame = |h: &mut Harness<BimApp>| {
        let mut discarded = Vec::new();
        let mut out = ctx.run_ui(input(), |ui| {
            h.state_mut().show(ui);
            if ui.ctx().will_discard() {
                discarded.push(h.state().pending_show());
            }
        });
        // Nothing here draws them.
        out.textures_delta.clear();
        discarded
    };
    // The schedule as it is with no comments; its column for them is then new, and the pass that lays it first is drawn again.
    for _ in 0..3 {
        frame(&mut h);
    }
    give(&mut h, vec![c]);
    assert!(h.state_mut().show_comment("mk_1"));
    let discarded = frame(&mut h);
    assert!(!discarded.is_empty() && discarded.iter().all(|pending| *pending), "{discarded:?}");
    assert!(!h.state().pending_show());
}

#[test]
fn a_right_click_beside_the_table_opens_no_menu_with_a_tool_in_hand() {
    let mut h = scheduled();
    let pos = cell(&h, WIDE).center() + vec2(0.0, 200.0);
    let right = |h: &mut Harness<BimApp>| {
        for pressed in [true, false] {
            h.hover_at(pos);
            h.event(Event::PointerButton { pos, button: PointerButton::Secondary, pressed, modifiers: Modifiers::NONE });
            h.run();
        }
        egui::Popup::is_any_open(&h.ctx)
    };
    commenting(&mut h);
    assert!(!right(&mut h));
    key(&mut h, Key::Escape);
    assert!(right(&mut h), "the menu is there with no tool");
}

/// Where the last `{"view"}` ask of `asks` put the view; there is exactly one.
fn told(asks: &[Value]) -> [f64; 4] {
    assert_eq!(asks.len(), 1, "{asks:?}");
    std::array::from_fn(|i| asks[0]["view"][i].as_f64().unwrap())
}

#[test]
fn the_page_is_told_the_kind_of_the_view_and_again_when_only_that_changes() {
    let mut h = hosted();
    h.state_mut().tell_comment_view();
    h.run();
    let first = asks(&mut h);
    assert_eq!(first[0]["kind"], "plan", "{first:?}");
    let level = ids(&h, "level")[0];
    open(&mut h, Sheet::Ceiling(level));
    let ceiling = asks(&mut h);
    assert_eq!(ceiling.len(), 1, "{ceiling:?}");
    assert_eq!((&ceiling[0]["kind"], &ceiling[0]["view"]), (&json!("ceiling"), &first[0]["view"]));
    let views = [
        (Sheet::Section(the(&h, "section")), "section"),
        (Sheet::Section(the(&h, "elevation")), "elevation"),
        (Sheet::Paper(the(&h, "sheet")), "sheet"),
        (Sheet::View3D, "3d"),
        (Sheet::Schedule(crate::SCHEDULES[0].0), "schedule"),
        (Sheet::Plan(level), "plan"),
    ];
    for (sheet, kind) in views {
        open(&mut h, sheet);
        let got = asks(&mut h);
        assert_eq!(got.last().map(|a| &a["kind"]), Some(&json!(kind)), "{sheet:?} {got:?}");
    }
}

#[test]
fn the_page_is_told_where_the_view_is_and_when_it_changes() {
    let mut h = hosted();
    h.run();
    assert!(asks(&mut h).is_empty(), "only when the page asks");
    h.state_mut().tell_comment_view();
    h.run();
    let [left, top, width, height] = told(&asks(&mut h));
    let view = h.state().view_rect;
    assert!((left - f64::from(view.left())).abs() <= 1.0 && (width - f64::from(view.width())).abs() <= 1.0, "{left} {width} {view:?}");
    // Under the view's tabs, which float over its top.
    assert!(top > f64::from(view.top()) + 10.0 && (top + height - f64::from(view.bottom())).abs() <= 1.0, "{top} {height} {view:?}");
    // Not again while nothing changes.
    h.run();
    assert!(asks(&mut h).is_empty());
    // Clear of the palettes docked beside it, and wider once they are closed.
    let palettes = h.query_all_by_label("Properties").chain(h.query_all_by_label("Project Browser"));
    assert!(palettes.map(|n| f64::from(n.rect().right())).all(|right| right <= left), "{left}");
    for palette in [Palette::Properties, Palette::Browser] {
        h.state_mut().show_palette(palette, false);
    }
    h.run();
    let [closed, _, opened, _] = told(&asks(&mut h));
    assert!(closed < left - 200.0 && opened > width + 200.0, "{closed} {opened}");
    // A wider window widens the view.
    h.set_size(egui::vec2(1500.0, 800.0));
    h.run();
    let [_, _, wider, _] = told(&asks(&mut h));
    assert!(wider > width + 50.0, "{wider} {width}");
    // Asked again, it is said again.
    h.state_mut().tell_comment_view();
    h.run();
    assert_eq!(told(&asks(&mut h))[2], wider);
}
