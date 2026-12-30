//! Drawing comments (`comments/draw.rs`, `comments/under.rs`): the tools, the strokes, what is under them, every comment's
//! drawings on its views, and the letters that are the comments' while a tool is in hand.

use super::comments::{asks, comment, give, guid_of, hosted, level_name, open, plan_of, the, three_d, view_of};
use super::*;

const RED: egui::Color32 = egui::Color32::from_rgb(229, 72, 77);

/// Takes `tool` and draws in red with it.
fn take(h: &mut Harness<BimApp>, tool: &str) {
    h.state_mut().set_comment_tool(&json!({"tool": tool, "colour": [229, 72, 77]}).to_string()).unwrap();
    h.run();
}

fn button(pos: Pos2, pressed: bool, modifiers: Modifiers) -> Event {
    Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers }
}

/// A press at the first point, moves through the others and a release at the last, with `modifiers` held.
fn stroke_with(h: &mut Harness<BimApp>, path: &[Pos2], modifiers: Modifiers) {
    h.hover_at(path[0]);
    h.run();
    h.event(Event::ModifiersChanged(modifiers));
    h.event(button(path[0], true, modifiers));
    h.run();
    for at in &path[1..] {
        h.hover_at(*at);
        h.run();
    }
    h.event(button(path[path.len() - 1], false, modifiers));
    h.run();
    h.event(Event::ModifiersChanged(Modifiers::NONE));
}

fn stroke(h: &mut Harness<BimApp>, path: &[Pos2]) {
    stroke_with(h, path, Modifiers::NONE);
}

/// What the one stroke from `from` to `to` asked for.
fn drawn(h: &mut Harness<BimApp>, path: &[Pos2]) -> Value {
    stroke(h, path);
    let got = asks(h);
    assert_eq!(got.len(), 1, "{got:?}");
    got[0].clone()
}

fn at(h: &Harness<BimApp>, x: f64, y: f64) -> Pos2 {
    h.state().screen(P2(x, y))
}

fn numbers(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(|n| n.as_f64().unwrap_or_else(|| panic!("not a number in {v}"))).collect()
}

/// The points of a place's first item.
fn points(place: &Value) -> Vec<Vec<f64>> {
    place["items"][0]["points"].as_array().unwrap().iter().map(numbers).collect()
}

/// `how` and category of each of what a place's drawings are on.
fn on(place: &Value) -> Vec<(String, String)> {
    let text = |o: &Value, key: &str| o[key].as_str().unwrap().to_string();
    place["on"].as_array().unwrap().iter().map(|o| (text(o, "how"), text(o, "category"))).collect()
}

fn pairs(of: &[(&str, &str)]) -> Vec<(String, String)> {
    of.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

/// The hosted project with a door in the south wall and a room named Hall in the box.
fn furnished() -> Harness<'static, BimApp> {
    let mut h = hosted();
    for (command, params) in [("door", json!({"at": [2000, 0]})), ("room", json!({"point": [4000, 3000], "name": "Hall"}))] {
        h.state_mut().session.execute(command, &params).unwrap();
    }
    h.run();
    h
}

/// Every text painted this frame.
fn words(h: &Harness<BimApp>) -> Vec<String> {
    fn found(s: &egui::Shape, out: &mut Vec<String>) {
        match s {
            egui::Shape::Text(t) => out.push(t.galley.text().to_string()),
            egui::Shape::Vec(v) => v.iter().for_each(|s| found(s, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    h.output().shapes.iter().for_each(|c| found(&c.shape, &mut out));
    out
}

/// The points of every line painted in `colour` this frame, the drawings' 2.5 points wide.
fn lines(h: &Harness<BimApp>, colour: egui::Color32) -> Vec<Vec<Pos2>> {
    fn found(s: &egui::Shape, colour: egui::Color32, out: &mut Vec<Vec<Pos2>>) {
        match s {
            egui::Shape::Path(p) if p.stroke.width == 2.5 && p.stroke.color == egui::epaint::ColorMode::Solid(colour) => {
                out.push(p.points.clone())
            }
            egui::Shape::Vec(v) => v.iter().for_each(|s| found(s, colour, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    h.output().shapes.iter().for_each(|c| found(&c.shape, colour, &mut out));
    out
}

#[test]
fn an_arrow_says_from_what_to_what() {
    let mut h = furnished();
    take(&mut h, "arrow");
    let (from, to) = (at(&h, 4000.0, 0.0), at(&h, 4000.0, 1500.0));
    let ask = drawn(&mut h, &[from, to]);
    let place = &ask["placed"];
    assert_eq!(on(place), pairs(&[("from", "wall"), ("to", "room")]));
    assert_eq!(place["on"][1]["name"], json!("Hall"));
    assert_eq!(place["guid"], place["on"][0]["guid"]);
    assert_eq!(place["items"][0]["shape"], json!("arrow"));
    let p = points(place);
    assert_eq!(p.len(), 2);
    assert!((p[0][0] - 4000.0).abs() < 20.0 && (p[1][1] - 1500.0).abs() < 20.0, "{p:?}");
    assert_eq!(numbers(&place["at"]), [p[0][0], p[0][1], 0.0]);
    // An end within 10 points of a wall counts as on it.
    let near = from - vec2(0.0, 9.0) - vec2(0.0, (at(&h, 0.0, 0.0).y - at(&h, 0.0, 100.0).y).abs());
    let ask = drawn(&mut h, &[near, to]);
    assert_eq!(on(&ask["placed"])[0], ("from".into(), "wall".into()), "{ask}");
}

#[test]
fn a_box_says_what_is_in_it() {
    let mut h = furnished();
    take(&mut h, "box");
    // Round the door, up into the room, its sides crossing the south wall.
    let (from, to) = (at(&h, 900.0, -700.0), at(&h, 3100.0, 2000.0));
    let ask = drawn(&mut h, &[from, to]);
    let place = &ask["placed"];
    let got = on(place);
    assert!(got.contains(&("in".into(), "door".into())), "{got:?}");
    assert!(got.contains(&("touches".into(), "wall".into())), "{got:?}");
    assert!(!got.iter().any(|(_, c)| c == "level" || c == "grid" || c == "dimension" || c == "tag"), "{got:?}");
    // The room it lies in holds its middle only when the box is mostly in it.
    let (from, to) = (at(&h, 900.0, -200.0), at(&h, 3100.0, 2500.0));
    let ask = drawn(&mut h, &[from, to]);
    let got = on(&ask["placed"]);
    assert_eq!(got.iter().filter(|(_, c)| c == "room").collect::<Vec<_>>(), [&("in".into(), "room".into())]);
    let order: Vec<&str> = got.iter().map(|(how, _)| how.as_str()).collect();
    assert!(order.windows(2).all(|w| !(w[0] == "touches" && w[1] == "in")), "in before touches: {got:?}");
    // Its number stands at its upper right.
    let p = points(&ask["placed"]);
    assert_eq!(numbers(&ask["placed"]["at"]), [p[0][0].max(p[1][0]), p[0][1].max(p[1][1]), 0.0]);
}

#[test]
fn shift_holds_a_line_straight_and_a_box_square() {
    let mut h = hosted();
    let (from, to) = (at(&h, 2000.0, 1500.0), at(&h, 5000.0, 2000.0));
    take(&mut h, "line");
    stroke_with(&mut h, &[from, to], Modifiers::SHIFT);
    let p = points(&asks(&mut h)[0]["placed"]);
    assert_eq!(p[0][1], p[1][1], "{p:?}");
    take(&mut h, "box");
    stroke_with(&mut h, &[from, to], Modifiers::SHIFT);
    let p = points(&asks(&mut h)[0]["placed"]);
    assert!(((p[1][0] - p[0][0]).abs() - (p[1][1] - p[0][1]).abs()).abs() < 1.0, "{p:?}");
}

#[test]
fn a_click_is_no_drawing() {
    let mut h = hosted();
    let from = at(&h, 2000.0, 1500.0);
    for tool in ["pen", "line", "arrow", "box", "ellipse", "cloud"] {
        take(&mut h, tool);
        stroke(&mut h, &[from, from + vec2(2.0, 2.0)]);
        assert!(asks(&mut h).is_empty(), "{tool}");
        assert!(lines(&h, RED).is_empty(), "{tool}");
    }
    assert!(h.state().selection.is_empty());
}

#[test]
fn text_is_placed_by_a_click() {
    let mut h = hosted();
    take(&mut h, "text");
    let pos = at(&h, 2000.0, 1500.0);
    click_at(&mut h, pos);
    let got = asks(&mut h);
    assert_eq!(got.len(), 1, "{got:?}");
    let place = &got[0]["placed"];
    assert_eq!((&place["items"][0]["shape"], &place["items"][0]["text"]), (&json!("text"), &json!("")));
    let p = points(place);
    assert_eq!(numbers(&place["at"]), [p[0][0], p[0][1], 0.0]);
}

#[test]
fn a_stroke_that_leaves_the_view_ends_at_its_edge() {
    let mut h = hosted();
    take(&mut h, "line");
    let from = at(&h, 2000.0, 1500.0);
    let rect = h.state().view_rect;
    let ask = drawn(&mut h, &[from, pos2(from.x, rect.max.y + 200.0)]);
    let p = points(&ask["placed"]);
    let end = at(&h, p[1][0], p[1][1]);
    assert!((end.y - rect.max.y).abs() < 1.0, "{end:?} {rect:?}");
}

#[test]
fn esc_drops_the_stroke_then_leaves() {
    let mut h = hosted();
    take(&mut h, "line");
    let (from, to) = (at(&h, 2000.0, 1500.0), at(&h, 5000.0, 1500.0));
    h.hover_at(from);
    h.run();
    h.event(button(from, true, Modifiers::NONE));
    h.run();
    h.hover_at(to);
    h.run();
    assert_eq!(lines(&h, RED).len(), 1, "drawn as it goes");
    key(&mut h, Key::Escape);
    assert!(lines(&h, RED).is_empty() && asks(&mut h).is_empty());
    h.event(button(to, false, Modifiers::NONE));
    h.run();
    assert!(asks(&mut h).is_empty(), "the release of a dropped stroke asks nothing");
    key(&mut h, Key::Escape);
    assert_eq!(asks(&mut h), [json!({"cancel": true})]);
}

#[test]
fn a_second_button_and_the_wheel_do_not_break_a_stroke() {
    let mut h = hosted();
    take(&mut h, "line");
    let (from, to) = (at(&h, 2000.0, 1500.0), at(&h, 5000.0, 1500.0));
    h.hover_at(from);
    h.run();
    h.event(button(from, true, Modifiers::NONE));
    h.run();
    h.event(Event::MouseWheel { unit: MouseWheelUnit::Line, delta: vec2(0.0, 2.0), phase: TouchPhase::Move, modifiers: Modifiers::NONE });
    h.run();
    for pressed in [true, false] {
        h.event(Event::PointerButton { pos: from, button: PointerButton::Secondary, pressed, modifiers: Modifiers::NONE });
    }
    h.run();
    // The view has zoomed: the stroke's start stays on its point of the model.
    let to_now = at(&h, 5000.0, 1500.0);
    assert_ne!(to_now, to);
    h.hover_at(to_now);
    h.run();
    h.event(button(to_now, false, Modifiers::NONE));
    h.run();
    let p = points(&asks(&mut h)[0]["placed"]);
    assert!((p[0][0] - 2000.0).abs() < 20.0 && (p[1][0] - 5000.0).abs() < 20.0, "{p:?}");
}

#[test]
fn the_tools_letters_are_the_comments_while_one_is_in_hand() {
    let mut h = hosted();
    take(&mut h, "pen");
    let tool = std::mem::discriminant(&h.state().tool);
    let tools = [
        (Key::V, "select"),
        (Key::P, "pin"),
        (Key::D, "pen"),
        (Key::L, "line"),
        (Key::A, "arrow"),
        (Key::B, "box"),
        (Key::E, "ellipse"),
        (Key::C, "cloud"),
        (Key::T, "text"),
    ];
    for (k, name) in tools {
        // A key pressed, as the harness has it, the letter alone, and both, as a browser sends them: asked once.
        h.key_press(k);
        h.run();
        assert_eq!(asks(&mut h), [json!({"tool": name})], "{k:?}");
        shortcut(&mut h, k.name());
        assert_eq!(asks(&mut h), [json!({"tool": name})], "{k:?}");
        let key = Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE };
        h.input_mut().events.extend([key, Event::Text(k.name().to_ascii_lowercase())]);
        h.run();
        assert_eq!(asks(&mut h), [json!({"tool": name})], "{k:?}");
    }
    // Two letters that are a shortcut of the editor's: it hears neither.
    shortcut(&mut h, "AL");
    assert_eq!(asks(&mut h), [json!({"tool": "arrow"}), json!({"tool": "line"})]);
    assert_eq!(std::mem::discriminant(&h.state().tool), tool);
    // Never with Ctrl, Alt or Shift.
    for modifiers in [Modifiers::COMMAND, Modifiers::ALT, Modifiers::SHIFT] {
        h.key_press_modifiers(modifiers, Key::L);
        h.run();
        assert!(asks(&mut h).is_empty(), "{modifiers:?}");
    }
    // With no tool the editor's shortcuts are as ever: WA is the wall tool.
    h.state_mut().set_comment_tool("null").unwrap();
    h.run();
    shortcut(&mut h, "WA");
    assert!(matches!(h.state().tool, Tool::Wall(_)));
    assert!(asks(&mut h).is_empty());
}

#[test]
fn ctrl_z_takes_back_the_draft_s_last_drawing_and_else_the_model_s_step() {
    let mut h = hosted();
    take(&mut h, "line");
    h.state_mut().session.execute("level", &json!({"elevation": 9000})).unwrap();
    let levels = ids(&h, "level").len();
    let mut draft = comment(1, plan_of(&h, "plan"), [4000.0, 3000.0, 0.0]);
    draft["number"] = Value::Null;
    give(&mut h, vec![draft]);
    h.run();
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run();
    assert_eq!(asks(&mut h), [json!({"undo": true})]);
    assert_eq!(ids(&h, "level").len(), levels);
    give(&mut h, Vec::new());
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run();
    assert!(asks(&mut h).is_empty());
    assert_eq!(ids(&h, "level").len(), levels - 1);
}

#[test]
fn a_finished_stroke_stays_until_the_comments_come_again() {
    let mut h = hosted();
    take(&mut h, "line");
    let (from, to) = (at(&h, 2000.0, 1500.0), at(&h, 5000.0, 1500.0));
    drawn(&mut h, &[from, to]);
    assert_eq!(lines(&h, RED).len(), 1);
    // Kept, it counts as a draft.
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run();
    assert_eq!(asks(&mut h), [json!({"undo": true})]);
    give(&mut h, Vec::new());
    h.run();
    assert!(lines(&h, RED).is_empty());
    // Else for half a second at most.
    drawn(&mut h, &[from, to]);
    h.run_steps(5);
    assert_eq!(lines(&h, RED).len(), 1);
    h.run_steps(12);
    assert!(lines(&h, RED).is_empty());
}

#[test]
fn a_length_is_said_in_the_project_s_units_while_drawn_and_in_the_draft() {
    let mut h = hosted();
    take(&mut h, "arrow");
    let (from, to) = (at(&h, 2000.0, 1500.0), at(&h, 5000.0, 1500.0));
    let ask = drawn(&mut h, &[from, to]);
    let p = points(&ask["placed"]);
    let length = h.state().session.model.units.with_unit(P2(p[0][0], p[0][1]).dist(P2(p[1][0], p[1][1])));
    assert!(words(&h).contains(&length), "{length} {:?}", words(&h));
    let mut draft = comment(1, plan_of(&h, "plan"), [2000.0, 1500.0, 0.0]);
    draft["number"] = Value::Null;
    draft["place"] = ask["placed"].clone();
    give(&mut h, vec![draft.clone()]);
    h.run();
    assert!(words(&h).contains(&length));
    // A comment added says none.
    draft["number"] = json!(1);
    give(&mut h, vec![draft]);
    h.run();
    assert!(!words(&h).contains(&length));
}

#[test]
fn drawings_fade_when_ready_and_when_another_is_chosen() {
    let mut h = hosted();
    let mut one = comment(1, plan_of(&h, "plan"), [2000.0, 1500.0, 0.0]);
    one["place"]["items"] = json!([{"shape": "line", "points": [[2000, 1500], [5000, 1500]]}]);
    let mut two = comment(2, plan_of(&h, "plan"), [2000.0, 4500.0, 0.0]);
    two["place"]["items"] = json!([{"shape": "line", "points": [[2000, 4500], [5000, 4500]]}]);
    two["colour"] = json!([0, 120, 255]);
    two["state"] = json!("ready");
    let blue = egui::Color32::from_rgb(0, 120, 255);
    let given = vec![one.clone(), two.clone()];
    give(&mut h, given.clone());
    h.run();
    assert_eq!(lines(&h, RED).len(), 1);
    assert_eq!(lines(&h, blue.gamma_multiply(0.2)).len(), 1);
    let choose = |h: &mut Harness<BimApp>, id: &str| {
        h.state_mut().set_comments(&json!({"comments": given, "chosen": id}).to_string()).unwrap();
        h.run();
    };
    choose(&mut h, "mk_2");
    assert_eq!(lines(&h, blue).len(), 1, "the one chosen is not faded");
    assert_eq!(lines(&h, RED.gamma_multiply(0.35)).len(), 1);
    // The draft is never faded, and is drawn over the others.
    let mut draft = comment(3, plan_of(&h, "plan"), [2000.0, 3000.0, 0.0]);
    draft["number"] = Value::Null;
    draft["place"]["items"] = json!([{"shape": "line", "points": [[2000, 3000], [5000, 3000]]}]);
    give(&mut h, vec![draft, one, two]);
    choose_none_but(&mut h);
}

fn choose_none_but(h: &mut Harness<BimApp>) {
    h.run();
    let red = lines(h, RED);
    assert_eq!(red.len(), 2);
    let y = at(h, 0.0, 3000.0).y;
    assert!((red[1][0].y - y).abs() < 1.0, "the draft last: {red:?}");
}

#[test]
fn a_drawing_s_line_opens_its_comment_but_with_a_drawing_tool_starts_a_stroke() {
    let mut h = hosted();
    let mut c = comment(1, plan_of(&h, "plan"), [1000.0, 1000.0, 0.0]);
    // Along the south wall.
    c["place"]["items"] = json!([{"shape": "line", "points": [[1000, 0], [7000, 0]]}]);
    give(&mut h, vec![c]);
    h.run();
    let on_line = at(&h, 5000.0, 0.0);
    click_at(&mut h, on_line);
    assert_eq!(asks(&mut h), [json!({"open": "mk_1"})]);
    assert!(h.state().selection.is_empty(), "the wall under it was not picked");
    take(&mut h, "pin");
    click_at(&mut h, on_line);
    assert_eq!(asks(&mut h), [json!({"open": "mk_1"})]);
    take(&mut h, "line");
    let ask = drawn(&mut h, &[on_line, on_line + vec2(0.0, -80.0)]);
    assert!(ask["placed"].is_object(), "{ask}");
    // Off the line, with no tool, a click is the editor's.
    h.state_mut().set_comment_tool("null").unwrap();
    h.run();
    let wall = at(&h, 500.0, 0.0);
    click_at(&mut h, wall);
    assert_eq!(h.state().selection, [the(&h, "wall")]);
    // A pin is still opened with a drawing tool in hand.
    take(&mut h, "box");
    let pin = h.get_by_label("Comment 1").rect().center();
    click_at(&mut h, pin);
    assert_eq!(asks(&mut h), [json!({"open": "mk_1"})]);
}

#[test]
fn where_it_was_drawn_is_in_css_pixels() {
    let mut h = hosted();
    h.input_mut().viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(1.4);
    h.ctx.set_zoom_factor(1.25);
    take(&mut h, "box");
    assert_eq!(h.ctx.pixels_per_point(), 1.75);
    let (from, to) = (at(&h, 2000.0, 1500.0), at(&h, 5000.0, 3000.0));
    let ask = drawn(&mut h, &[from, to]);
    let got = numbers(&ask["screen"]);
    let zoom = f64::from(h.ctx.zoom_factor());
    let want = [from.x, to.y, to.x - from.x, from.y - to.y].map(|v| f64::from(v) * zoom);
    assert!(got.iter().zip(want).all(|(a, b)| (a - b).abs() < 1.0), "{got:?} {want:?}");
}

#[test]
fn a_drawing_projects_back_to_where_it_was_drawn() {
    let mut h = hosted();
    take(&mut h, "pen");
    let start = at(&h, 2000.0, 1500.0);
    let path: Vec<Pos2> = (0..=20).map(|i| start + vec2(i as f32 * 12.0, (i as f32 * 0.6).sin() * 40.0)).collect();
    let ask = drawn(&mut h, &path);
    let kept = points(&ask["placed"]);
    assert!(kept.len() > 5 && kept.len() <= path.len(), "{}", kept.len());
    let back: Vec<Pos2> = kept.iter().map(|p| at(&h, p[0], p[1])).collect();
    for p in &path {
        let near = back.windows(2).map(|w| distance(*p, w[0], w[1])).fold(f32::MAX, f32::min);
        assert!(near < 1.0, "{p:?} is {near} from the line");
    }
}

fn distance(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let along = b - a;
    let t = ((p - a).dot(along) / along.length_sq().max(1e-6)).clamp(0.0, 1.0);
    p.distance(a + along * t)
}

/// The 3D view of the hosted project, a tool in hand.
fn in_3d(tool: &str) -> Harness<'static, BimApp> {
    let mut h = hosted();
    open(&mut h, Sheet::View3D);
    take(&mut h, tool);
    h
}

/// How far each point is from the plane through `origin` facing the camera.
fn off_plane(h: &Harness<BimApp>, points: &[Vec<f64>], origin: [f64; 3]) -> f64 {
    let (back, ..) = h.state().orbit.camera.unwrap().axes();
    points.iter().map(|p| (0..3).map(|i| (p[i] - origin[i]) * back[i]).sum::<f64>().abs()).fold(0.0, f64::max)
}

#[test]
fn in_3d_a_drawing_lies_on_one_plane_facing_the_camera() {
    let mut h = in_3d("pen");
    let on_wall = h.state().screen3([4000.0, 0.0, 1500.0]);
    let path = [on_wall, on_wall + vec2(60.0, -40.0), on_wall + vec2(150.0, -200.0), on_wall + vec2(300.0, -260.0)];
    let ask = drawn(&mut h, &path);
    let place = &ask["placed"];
    let p = points(place);
    assert!(p.len() >= 3 && p.iter().all(|p| p.len() == 3), "{p:?}");
    let first = [p[0][0], p[0][1], p[0][2]];
    assert!(off_plane(&h, &p, first) < 1.0, "{}", off_plane(&h, &p, first));
    // The first is on the wall it began on.
    assert!(first[1].abs() < 200.0 && first[2] > 0.0 && first[2] < 3100.0, "{first:?}");
    assert_eq!(on(place)[0], ("touches".into(), "wall".into()));
    assert!(place["camera"].is_object());
    for (kept, drawn) in p.iter().zip(path) {
        let back = h.state().screen3([kept[0], kept[1], kept[2]]);
        assert!(back.distance(drawn) < 1.0, "{back:?} {drawn:?}");
    }
}

#[test]
fn in_3d_a_stroke_that_never_meets_the_model_uses_the_plane_through_the_target() {
    let mut h = in_3d("box");
    let corner = h.state().view_rect.min + vec2(80.0, 120.0);
    let ask = drawn(&mut h, &[corner, corner + vec2(60.0, 40.0)]);
    let p = points(&ask["placed"]);
    let target = h.state().orbit.camera.unwrap().target;
    assert!(off_plane(&h, &p, target) < 1.0, "{p:?}");
    assert_eq!(ask["placed"]["on"], json!([]));
    assert_eq!(ask["placed"]["guid"], Value::Null);
}

#[test]
fn a_box_round_the_model_in_3d_says_what_is_in_it() {
    let mut h = in_3d("box");
    let (a, b) = (h.state().screen3([2000.0, 0.0, 2500.0]), h.state().screen3([6000.0, 0.0, 500.0]));
    let ask = drawn(&mut h, &[a, b]);
    assert!(on(&ask["placed"]).contains(&("in".into(), "wall".into())), "{ask}");
}

#[test]
fn a_stroke_on_a_section_and_an_elevation_is_along_and_up() {
    let mut h = hosted();
    for (category, kind) in [("section", "section"), ("elevation", "elevation")] {
        h.state_mut().set_comment_tool("null").unwrap();
        let view = the(&h, category);
        open(&mut h, Sheet::Section(view));
        take(&mut h, "line");
        let (from, to) = (at(&h, 2000.0, 1500.0), at(&h, 4000.0, 1500.0));
        let ask = drawn(&mut h, &[from, to]);
        let place = &ask["placed"];
        assert_eq!((&place["view"]["kind"], &place["view"]["guid"]), (&json!(kind), &json!(guid_of(&h, category))));
        let p = points(place);
        assert!((p[0][0] - 2000.0).abs() < 30.0 && (p[1][0] - 4000.0).abs() < 30.0 && p[0].len() == 2, "{p:?}");
        assert_eq!(numbers(&place["at"])[2], 0.0);
    }
}

#[test]
fn a_box_on_a_section_says_what_is_in_it() {
    let mut h = hosted();
    let section = the(&h, "section");
    open(&mut h, Sheet::Section(section));
    take(&mut h, "box");
    let (from, to) = (at(&h, -900.0, 4500.0), at(&h, 9900.0, -900.0));
    let ask = drawn(&mut h, &[from, to]);
    let got = on(&ask["placed"]);
    assert!(got.contains(&("in".into(), "wall".into())), "{got:?}");
}

#[test]
fn a_stroke_on_a_ceiling_plan_is_on_its_level() {
    let mut h = hosted();
    let level = ids(&h, "level")[0];
    open(&mut h, Sheet::Ceiling(level));
    take(&mut h, "ellipse");
    let (from, to) = (at(&h, 2000.0, 1500.0), at(&h, 5000.0, 3000.0));
    let ask = drawn(&mut h, &[from, to]);
    let place = &ask["placed"];
    assert_eq!((&place["view"]["kind"], &place["view"]["level"]), (&json!("ceiling"), &json!(level_name(&h, 0))));
    assert_eq!(points(place).len(), 2);
}

#[test]
fn a_stroke_on_a_sheet_is_on_the_view_placed_there() {
    let mut h = hosted();
    let sheet = the(&h, "sheet");
    open(&mut h, Sheet::Paper(sheet));
    take(&mut h, "cloud");
    let (from, to) = (at(&h, 380.0, 280.0), at(&h, 430.0, 320.0));
    let ask = drawn(&mut h, &[from, to]);
    let place = &ask["placed"];
    let level = h.state().session.model.guid(ids(&h, "level")[0]).to_string();
    assert_eq!(place["view"]["guid"], json!(guid_of(&h, "sheet")));
    assert_eq!(place["on"], json!([{"guid": level, "category": "level", "name": level_name(&h, 0), "how": "in"}]));
    let p = points(place);
    assert!((p[0][0] - 380.0).abs() < 3.0 && (p[1][1] - 320.0).abs() < 3.0, "{p:?}");
    // No length on paper.
    take(&mut h, "line");
    drawn(&mut h, &[from, to]);
    assert!(!words(&h).iter().any(|w| w.ends_with(" mm") || w.ends_with(" m")), "{:?}", words(&h));
}

#[test]
fn nothing_in_the_model_changes() {
    let mut h = furnished();
    let before = Arc::clone(&h.state().session.model);
    let (from, to) = (at(&h, 4000.0, 0.0), at(&h, 4000.0, 1500.0));
    for tool in ["pen", "line", "arrow", "box", "ellipse", "cloud", "text"] {
        take(&mut h, tool);
        stroke(&mut h, &[from, to]);
    }
    open(&mut h, Sheet::View3D);
    take(&mut h, "arrow");
    let a = h.state().screen3([4000.0, 0.0, 1500.0]);
    stroke(&mut h, &[a, a + vec2(50.0, -50.0)]);
    assert!(Arc::ptr_eq(&before, &h.state().session.model));
    assert!(h.state().selection.is_empty());
}

#[test]
fn what_is_not_a_tool_is_refused_and_what_cannot_be_drawn_is_skipped() {
    let mut h = hosted();
    for bad in ["", "{}", r#"{"tool": "brush"}"#, r#"{"tool": "pen", "colour": [1, 2]}"#] {
        assert!(h.state_mut().set_comment_tool(bad).is_err(), "{bad}");
    }
    let mut c = comment(1, plan_of(&h, "plan"), [4000.0, 3000.0, 0.0]);
    c["place"]["items"] = json!([
        {"shape": "box", "points": [[1000, 1000]]},
        {"shape": "star", "points": [[1000, 1000], [2000, 2000]]},
        {"shape": "arrow", "points": []},
        {"shape": "cloud", "points": [[-1e300, -1e300], [1e300, 1e300]]},
        {"shape": "line", "points": [[1e308, 0], [1e308, 1e308]]},
        {"shape": "text", "points": [[1000, 1000]]}
    ]);
    give(&mut h, vec![c]);
    h.run();
    assert_eq!(shown(&h), 1);
}

fn shown(h: &Harness<BimApp>) -> usize {
    h.query_all_by_label("Comment 1").count()
}

/// A picture of each shape on a plan and of a box and an arrow in 3D, to look at: `BIMCRAFT_SHOTS=<folder>`.
#[test]
fn pictures_of_each_shape() {
    let Ok(folder) = std::env::var("BIMCRAFT_SHOTS") else { return };
    let save = |h: &mut Harness<BimApp>, name: &str| {
        h.run_steps(3);
        h.render().unwrap().save(std::path::Path::new(&folder).join(format!("{name}.png"))).unwrap();
    };
    let mut h = furnished();
    let pen: Vec<Vec<f64>> = (0..=24)
        .map(|i| {
            let t = f64::from(i) / 24.0 * 6.6;
            vec![2000.0 + 800.0 * t.cos(), 4200.0 + 600.0 * t.sin()]
        })
        .collect();
    let items = [
        ("pen", json!(pen), [229, 72, 77]),
        ("line", json!([[3600, 5200], [6800, 5200]]), [229, 72, 77]),
        ("arrow", json!([[4000, 0], [4600, 1600]]), [37, 99, 235]),
        ("box", json!([[900, -600], [3100, 2000]]), [34, 139, 87]),
        ("ellipse", json!([[5200, 2600], [7600, 4400]]), [217, 119, 6]),
        ("cloud", json!([[3400, 2400], [5000, 4200]]), [147, 51, 234]),
        ("text", json!([[5200, 1000]]), [229, 72, 77]),
    ];
    let comments: Vec<Value> = items
        .iter()
        .enumerate()
        .map(|(i, (shape, points, colour))| {
            let mut c = comment(i as u32 + 1, plan_of(&h, "plan"), [f64::from(i as u32) * 1000.0 + 500.0, 6800.0, 0.0]);
            c["colour"] = json!(colour);
            c["place"]["items"] = json!([{"shape": shape, "points": points, "text": "Wider door here"}]);
            c
        })
        .collect();
    give(&mut h, comments);
    save(&mut h, "plan-shapes");
    // One being drawn, with its length.
    give(&mut h, Vec::new());
    take(&mut h, "arrow");
    let (from, to) = (at(&h, 4000.0, 0.0), at(&h, 6500.0, 2200.0));
    h.hover_at(from);
    h.run();
    h.event(button(from, true, Modifiers::NONE));
    h.run();
    h.hover_at(to);
    save(&mut h, "plan-drawing-an-arrow");
    h.event(button(to, false, Modifiers::NONE));
    h.run();
    asks(&mut h);
    give(&mut h, Vec::new());
    open(&mut h, Sheet::View3D);
    for (tool, a, b) in [("box", [1500.0, 0.0, 2600.0], [3500.0, 0.0, 600.0]), ("cloud", [5000.0, 0.0, 2600.0], [7000.0, 0.0, 600.0])] {
        take(&mut h, tool);
        let (a, b) = (h.state().screen3(a), h.state().screen3(b));
        let ask = drawn(&mut h, &[a, b]);
        let mut c = comment(1, three_d(), [0.0, 0.0, 0.0]);
        c["place"] = ask["placed"].clone();
        give(&mut h, vec![c]);
        save(&mut h, &format!("3d-{tool}"));
    }
    let sheet = the(&h, "sheet");
    open(&mut h, Sheet::Paper(sheet));
    let mut c = comment(1, view_of(&h, "sheet", "sheet"), [430.0, 320.0, 0.0]);
    c["place"]["items"] = json!([{"shape": "cloud", "points": [[380, 280], [430, 320]]}]);
    give(&mut h, vec![c]);
    save(&mut h, "sheet-cloud");
}
