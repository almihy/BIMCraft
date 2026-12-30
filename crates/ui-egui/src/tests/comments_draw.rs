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
        let up = Event::Key { key: k, physical_key: None, pressed: false, repeat: false, modifiers: Modifiers::NONE };
        h.input_mut().events.extend([key, Event::Text(k.name().to_ascii_lowercase()), up]);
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
    assert_eq!(place["on"], json!([{"guid": level, "category": "view", "name": level_name(&h, 0), "how": "in"}]));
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

fn wheel(h: &mut Harness<BimApp>, pos: Pos2) {
    h.hover_at(pos);
    h.run();
    h.event(Event::MouseWheel { unit: MouseWheelUnit::Line, delta: vec2(0.0, 2.0), phase: TouchPhase::Move, modifiers: Modifiers::NONE });
    h.run();
}

/// Comment 1 on `view` with a line drawing through `points`; its pin at the first.
fn with_line(view: Value, points: Value) -> Value {
    let p: Vec<f64> = numbers(&points[0]);
    let mut c = comment(1, view, [p[0], p[1], p.get(2).copied().unwrap_or(0.0)]);
    c["place"]["items"] = json!([{"shape": "line", "points": points}]);
    c
}

/// Where a view stands: where two of its points show.
fn standing(h: &Harness<BimApp>) -> String {
    match h.state().sheet {
        Sheet::View3D => format!("{:?}", h.state().orbit.camera),
        _ => format!("{:?} {:?}", at(h, 0.0, 0.0), at(h, 1000.0, 1000.0)),
    }
}

/// The wheel, the middle button and a click in Modify do the same on `sheet` with a comment's line under the pointer's way
/// as with none; only a click on the line itself is the comment's. `line` is the line's ends in the view's terms.
fn as_ever(sheet: impl Fn(&Harness<BimApp>) -> Sheet, view: impl Fn(&Harness<BimApp>) -> Value, line: Value) {
    let make = |drawn: bool| {
        let mut h = hosted();
        let to = sheet(&h);
        open(&mut h, to);
        if drawn {
            let c = with_line(view(&h), line.clone());
            give(&mut h, vec![c]);
        }
        h.run();
        h
    };
    let (mut bare, mut drawn) = (make(false), make(true));
    let on_screen = |h: &Harness<BimApp>, p: &Value| {
        let p = numbers(p);
        match h.state().sheet {
            Sheet::View3D => h.state().screen3([p[0], p[1], p[2]]),
            _ => at(h, p[0], p[1]),
        }
    };
    let (a, b) = (on_screen(&drawn, &line[0]), on_screen(&drawn, &line[1]));
    let middle = a.lerp(b, 0.5);
    let name = format!("{:?}", drawn.state().sheet);
    for h in [&mut bare, &mut drawn] {
        wheel(h, middle);
    }
    assert_eq!(standing(&bare), standing(&drawn), "{name}: the wheel over a line");
    let middle = on_screen(&drawn, &line[0]).lerp(on_screen(&drawn, &line[1]), 0.5);
    let before = standing(&drawn);
    for h in [&mut bare, &mut drawn] {
        drag_screen(h, middle, middle + vec2(60.0, 30.0), PointerButton::Middle);
    }
    assert_ne!(standing(&drawn), before, "{name}: the middle button moved it");
    assert_eq!(standing(&bare), standing(&drawn), "{name}: the middle button from a line");
    // A click beside the line is the editor's.
    let beside = on_screen(&drawn, &line[0]).lerp(on_screen(&drawn, &line[1]), 0.5) + vec2(0.0, 40.0);
    for h in [&mut bare, &mut drawn] {
        click_at(h, beside);
    }
    assert_eq!(bare.state().selection, drawn.state().selection, "{name}: a click beside");
    assert!(asks(&mut drawn).is_empty(), "{name}");
    drawn.run_steps(15);
    let on_line = on_screen(&drawn, &line[0]).lerp(on_screen(&drawn, &line[1]), 0.5);
    let before = drawn.state().selection.clone();
    click_at(&mut drawn, on_line);
    assert_eq!(asks(&mut drawn), [json!({"open": "mk_1"})], "{name}: a click on the line");
    assert_eq!(drawn.state().selection, before, "{name}: and picks nothing");
}

#[test]
fn a_plan_is_as_ever_with_drawings_shown() {
    as_ever(|h| Sheet::Plan(ids(h, "level")[0]), |h| plan_of(h, "plan"), json!([[2000, 0], [6000, 0]]));
}

#[test]
fn a_ceiling_plan_is_as_ever_with_drawings_shown() {
    as_ever(|h| Sheet::Ceiling(ids(h, "level")[0]), |h| plan_of(h, "ceiling"), json!([[2000, 0], [6000, 0]]));
}

#[test]
fn a_section_is_as_ever_with_drawings_shown() {
    as_ever(|h| Sheet::Section(the(h, "section")), |h| view_of(h, "section", "section"), json!([[2000, 1500], [7000, 1500]]));
}

#[test]
fn an_elevation_is_as_ever_with_drawings_shown() {
    as_ever(|h| Sheet::Section(the(h, "elevation")), |h| view_of(h, "elevation", "elevation"), json!([[2000, 1500], [6000, 1500]]));
}

#[test]
fn a_sheet_is_as_ever_with_drawings_shown() {
    as_ever(|h| Sheet::Paper(the(h, "sheet")), |h| view_of(h, "sheet", "sheet"), json!([[330, 300], [470, 300]]));
}

#[test]
fn a_3d_view_is_as_ever_with_drawings_shown() {
    as_ever(|_| Sheet::View3D, |_| three_d(), json!([[2000, 0, 1500], [6000, 0, 1500]]));
}

/// A plan with a comment's line along the south wall.
fn lined() -> Harness<'static, BimApp> {
    let mut h = hosted();
    let c = with_line(plan_of(&h, "plan"), json!([[1000, 0], [7000, 0]]));
    give(&mut h, vec![c]);
    h.run();
    h
}

#[test]
fn a_wall_s_point_is_placed_on_a_drawing_s_line() {
    let mut h = lined();
    let walls = ids(&h, "wall").len();
    shortcut(&mut h, "WA");
    for p in [at(&h, 4000.0, 0.0), at(&h, 4000.0, 3000.0)] {
        click_at(&mut h, p);
        h.run_steps(15);
    }
    assert!(asks(&mut h).is_empty());
    assert_eq!(ids(&h, "wall").len(), walls + 1);
}

#[test]
fn a_tap_on_a_drawing_s_line_opens_its_comment() {
    let mut h = lined();
    let pos = at(&h, 5000.0, 0.0);
    let touch = |phase| Event::Touch { device_id: egui::TouchDeviceId(0), id: egui::TouchId(1), phase, pos, force: None };
    // A finger comes from nowhere: no pointer was there before it.
    h.input_mut().events.extend([touch(TouchPhase::Start), Event::PointerMoved(pos), button(pos, true, Modifiers::NONE)]);
    h.step();
    h.input_mut().events.extend([touch(TouchPhase::End), button(pos, false, Modifiers::NONE), Event::PointerGone]);
    h.run();
    assert_eq!(asks(&mut h), [json!({"open": "mk_1"})]);
    assert!(h.state().selection.is_empty());
}

#[test]
fn an_element_under_a_drawing_s_line_is_dragged_as_ever() {
    let mut h = lined();
    let from = at(&h, 5000.0, 0.0);
    let before = walls(&h);
    drag_screen(&mut h, from, from + vec2(0.0, 80.0), PointerButton::Primary);
    assert_ne!(walls(&h), before);
    assert!(asks(&mut h).is_empty());
}

#[test]
fn a_pin_lets_the_wheel_and_the_middle_button_through() {
    let mut h = hosted();
    let c = comment(1, plan_of(&h, "plan"), [4000.0, 3000.0, 0.0]);
    give(&mut h, vec![c]);
    h.run();
    let pin = h.get_by_label("Comment 1").rect().center();
    let before = standing(&h);
    wheel(&mut h, pin);
    assert_ne!(standing(&h), before, "the wheel");
    let pin = h.get_by_label("Comment 1").rect().center();
    let before = standing(&h);
    drag_screen(&mut h, pin, pin + vec2(60.0, 30.0), PointerButton::Middle);
    assert_ne!(standing(&h), before, "the middle button");
    assert!(asks(&mut h).is_empty());
    let pin = h.get_by_label("Comment 1").rect().center();
    h.run_steps(15);
    click_at(&mut h, pin);
    assert_eq!(asks(&mut h), [json!({"open": "mk_1"})]);
}

fn touch(h: &mut Harness<BimApp>, finger: u64, phase: TouchPhase, pos: Pos2) {
    h.event(Event::Touch { device_id: egui::TouchDeviceId(0), id: egui::TouchId(finger), phase, pos, force: None });
}

#[test]
fn a_pinch_draws_nothing() {
    let mut h = hosted();
    take(&mut h, "pen");
    let a = at(&h, 2000.0, 1500.0);
    let b = a + vec2(100.0, 0.0);
    touch(&mut h, 1, TouchPhase::Start, a);
    h.event(button(a, true, Modifiers::NONE));
    h.run();
    h.hover_at(a + vec2(20.0, 5.0));
    h.run();
    touch(&mut h, 2, TouchPhase::Start, b);
    h.run();
    h.hover_at(a + vec2(40.0, 25.0));
    h.run();
    assert!(lines(&h, RED).is_empty(), "dropped as the second finger came");
    // The first finger lifts and comes down again, the second still there.
    touch(&mut h, 1, TouchPhase::End, a);
    h.event(button(a + vec2(40.0, 25.0), false, Modifiers::NONE));
    h.run();
    touch(&mut h, 3, TouchPhase::Start, a);
    h.event(button(a, true, Modifiers::NONE));
    h.run();
    h.hover_at(a + vec2(60.0, 40.0));
    h.run();
    h.event(button(a + vec2(60.0, 40.0), false, Modifiers::NONE));
    for finger in [2, 3] {
        touch(&mut h, finger, TouchPhase::End, a);
    }
    h.run();
    assert!(asks(&mut h).is_empty() && lines(&h, RED).is_empty());
    stroke(&mut h, &[a, a + vec2(80.0, 40.0)]);
    assert_eq!(asks(&mut h).len(), 1, "one finger draws again");
}

#[test]
fn in_an_ellipse_and_a_lasso_is_by_the_outline() {
    let mut h = furnished();
    take(&mut h, "ellipse");
    // The door is in the lower left corner of its bounds, outside it.
    let ends = [at(&h, 1400.0, -400.0), at(&h, 7400.0, 5600.0)];
    let ask = drawn(&mut h, &ends);
    let got = on(&ask["placed"]);
    assert!(!got.contains(&("in".into(), "door".into())), "{got:?}");
    // A lasso along the diagonal, the door beside it and within its bounds.
    take(&mut h, "pen");
    let lasso = [(100.0, -300.0), (2000.0, 1500.0), (6000.0, 5500.0), (5600.0, 5900.0), (2000.0, 2300.0), (-100.0, 200.0), (100.0, -200.0)];
    let path: Vec<Pos2> = lasso.iter().map(|&(x, y)| at(&h, x, y)).collect();
    let ask = drawn(&mut h, &path);
    let got = on(&ask["placed"]);
    assert!(!got.iter().any(|(_, c)| c == "door"), "{got:?}");
    // A lasso round the door takes it.
    let round: Vec<Pos2> =
        [(1200.0, -500.0), (2800.0, -500.0), (2800.0, 1400.0), (1200.0, 1400.0), (1200.0, -400.0)].map(|(x, y)| at(&h, x, y)).to_vec();
    let ask = drawn(&mut h, &round);
    assert!(on(&ask["placed"]).contains(&("in".into(), "door".into())), "{ask}");
}

#[test]
fn an_ellipse_on_a_sheet_does_not_touch_a_view_in_the_corner_of_its_bounds() {
    let mut h = hosted();
    let sheet = the(&h, "sheet");
    open(&mut h, Sheet::Paper(sheet));
    let viewport = the(&h, "viewport");
    let m = Arc::clone(&h.state().session.model);
    let (view, (x, y)) = bimcraft_core::sheet::frame(&m, viewport).unwrap();
    let height = bimcraft_core::model::paper("A3").unwrap().1;
    let mm = |px: f32| f64::from(px) / bimcraft_core::prim::DENSITY;
    let (left, top) = (mm(x), height - mm(y));
    let bottom = top - f64::from(view.height) / bimcraft_core::prim::DENSITY;
    take(&mut h, "ellipse");
    // Its bounds reach 5 mm over the view's lower left corner; the ellipse itself stays clear.
    let ends = [at(&h, left - 75.0, bottom - 55.0), at(&h, left + 5.0, bottom + 5.0)];
    let ask = drawn(&mut h, &ends);
    assert_eq!(ask["placed"]["on"], json!([]), "{ask}");
}

#[test]
fn a_3d_stroke_whose_corners_are_off_the_model_lies_where_it_crosses_it() {
    let mut h = in_3d("pen");
    let on_wall = h.state().screen3([4000.0, 0.0, 1500.0]);
    let rect = h.state().view_rect;
    let ends = [pos2(rect.min.x + 60.0, on_wall.y), pos2(rect.max.x - 260.0, on_wall.y)];
    let ask = drawn(&mut h, &ends);
    let p = points(&ask["placed"]);
    let target = h.state().orbit.camera.unwrap().target;
    assert!(off_plane(&h, &p, target) > 100.0, "not the target's plane: {p:?}");
    let (back, ..) = h.state().orbit.camera.unwrap().axes();
    assert!(off_plane(&h, &p, [p[0][0], p[0][1], p[0][2]]) < 1.0, "{back:?}");
}

/// Every point of every line, polygon, circle and rectangle painted this frame is finite.
fn all_finite(h: &Harness<BimApp>) -> bool {
    fn ok(s: &egui::Shape) -> bool {
        match s {
            egui::Shape::Path(p) => p.points.iter().all(|p| p.x.is_finite() && p.y.is_finite()),
            egui::Shape::Vec(v) => v.iter().all(ok),
            egui::Shape::LineSegment { points, .. } => points.iter().all(|p| p.x.is_finite() && p.y.is_finite()),
            egui::Shape::Circle(c) => c.center.x.is_finite() && c.center.y.is_finite(),
            egui::Shape::Text(t) => t.pos.x.is_finite() && t.pos.y.is_finite(),
            _ => true,
        }
    }
    h.output().shapes.iter().all(|c| ok(&c.shape))
}

#[test]
fn a_drawing_with_a_point_out_of_bounds_is_dropped() {
    let mut h = hosted();
    let mut c = comment(1, plan_of(&h, "plan"), [4000.0, 3000.0, 0.0]);
    c["place"]["items"] = json!([
        {"shape": "line", "points": [[1000, 1000], [1e12, 1000]]},
        {"shape": "cloud", "points": [[-1e300, -1e300], [1e300, 1e300]]},
        {"shape": "pen", "points": [[1000, 1000], [1e308, 1e308], [2000, 1000]]},
        {"shape": "line", "points": [[2000, 2000], [3000, 2000]]}
    ]);
    give(&mut h, vec![c]);
    h.run();
    assert!(all_finite(&h));
    assert_eq!(lines(&h, RED).len(), 1, "{:?}", lines(&h, RED));
}

#[test]
fn a_held_letter_asks_once_and_stays_the_comments_until_it_is_let_go() {
    let mut h = hosted();
    take(&mut h, "pen");
    let v = |pressed| Event::Key { key: Key::V, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE };
    let typed = || Event::Text("v".into());
    h.input_mut().events.extend([v(true), typed()]);
    h.run();
    for _ in 0..3 {
        h.input_mut().events.extend([v(true), typed()]);
        h.run();
    }
    assert_eq!(asks(&mut h), [json!({"tool": "select"})]);
    // The page puts the tool down, the key still held: neither the editor nor the page hears it.
    h.state_mut().set_comment_tool("null").unwrap();
    h.run();
    for _ in 0..2 {
        h.input_mut().events.extend([v(true), typed()]);
        h.run();
    }
    assert!(h.state().typed.is_empty(), "{:?}", h.state().typed);
    assert!(asks(&mut h).is_empty());
    h.input_mut().events.push(v(false));
    h.run();
    h.input_mut().events.extend([v(true), typed()]);
    h.run();
    assert!(!h.state().typed.is_empty(), "pressed anew it is the editor's");
}

#[test]
fn a_letter_typed_in_a_field_is_the_field_s() {
    let mut h = hosted();
    let level = ids(&h, "level")[0];
    take(&mut h, "pen");
    h.state_mut().write_note(level, P2(3000.0, 3000.0));
    h.run();
    assert!(h.state().writing().is_some(), "the note is being written");
    h.input_mut().events.push(Event::Text("v".into()));
    h.run();
    assert!(asks(&mut h).is_empty());
}

#[test]
fn a_tool_or_a_view_changed_half_way_drops_the_stroke() {
    let mut h = hosted();
    let (a, b) = (at(&h, 2000.0, 1500.0), at(&h, 5000.0, 1500.0));
    let begin = |h: &mut Harness<BimApp>| {
        h.hover_at(a);
        h.run();
        h.event(button(a, true, Modifiers::NONE));
        h.run();
        h.hover_at(b);
        h.run();
    };
    let end = |h: &mut Harness<BimApp>| {
        h.event(button(b, false, Modifiers::NONE));
        h.run();
    };
    take(&mut h, "line");
    begin(&mut h);
    take(&mut h, "arrow");
    end(&mut h);
    assert!(asks(&mut h).is_empty() && lines(&h, RED).is_empty(), "the tool");
    begin(&mut h);
    let section = the(&h, "section");
    open(&mut h, Sheet::Section(section));
    end(&mut h);
    let level = ids(&h, "level")[0];
    open(&mut h, Sheet::Plan(level));
    assert!(asks(&mut h).is_empty() && lines(&h, RED).is_empty(), "the view");
}

#[test]
fn a_release_that_never_came_ends_the_stroke() {
    let mut h = hosted();
    take(&mut h, "line");
    let (a, b) = (at(&h, 2000.0, 1500.0), at(&h, 5000.0, 1500.0));
    h.hover_at(a);
    h.run();
    h.event(button(a, true, Modifiers::NONE));
    h.run();
    h.hover_at(b);
    h.run();
    // The window lost the release: the button is pressed again with none between.
    let (c, d) = (at(&h, 2000.0, 3000.0), at(&h, 5000.0, 3000.0));
    h.hover_at(c);
    h.run();
    h.event(button(c, true, Modifiers::NONE));
    h.run();
    h.hover_at(d);
    h.run();
    h.event(button(d, false, Modifiers::NONE));
    h.run();
    let got = asks(&mut h);
    assert_eq!(got.len(), 1, "{got:?}");
    let p = points(&got[0]["placed"]);
    assert!((p[0][1] - 3000.0).abs() < 30.0, "the new stroke's start: {p:?}");
    // And one whose window is left is dropped.
    h.event(button(c, true, Modifiers::NONE));
    h.run();
    h.hover_at(d);
    h.run();
    h.event(Event::WindowFocused(false));
    h.run();
    h.event(button(d, false, Modifiers::NONE));
    h.run();
    assert!(asks(&mut h).is_empty());
}

#[test]
fn a_pen_line_is_split_where_it_goes_behind_the_eye() {
    let mut h = hosted();
    let view = h.state_mut().session.execute("camera", &json!({"eye": [-9000, -9000, 6000], "target": [4000, 3000, 1000]}));
    let view = view.unwrap()["id"].as_u64().unwrap();
    h.state_mut().open_3d(Some(view));
    h.run();
    let camera = h.state().orbit.camera.unwrap();
    // As far again behind the eye as the eye is from the target, and more.
    let (back, ..) = camera.axes();
    let far = camera.eye_distance().expect("a perspective view") * 3.0;
    let behind: [f64; 3] = std::array::from_fn(|i| camera.target[i] + back[i] * far);
    assert!(!camera.project(behind).0.is_finite(), "behind the eye");
    let p = |x: f64| [x, 0.0, 1500.0];
    let mut shown = three_d();
    shown["guid"] = json!(h.state().session.model.guid(view).to_string());
    let mut c = comment(1, shown, p(2000.0));
    c["place"]["items"] = json!([{"shape": "pen", "points": [p(2000.0), p(3000.0), behind, p(5000.0), p(6000.0)]}]);
    give(&mut h, vec![c]);
    h.run();
    assert_eq!(lines(&h, RED).len(), 2);
    assert!(all_finite(&h));
}

#[test]
fn a_place_is_on_twenty_things_at_most() {
    let mut h = hosted();
    for i in 0..30 {
        let x = 1000.0 + f64::from(i % 6) * 900.0;
        let y = 1000.0 + f64::from(i / 6) * 800.0;
        h.state_mut().session.execute("column", &json!({"at": [x, y]})).unwrap();
    }
    h.run();
    take(&mut h, "box");
    let ends = [at(&h, 500.0, 500.0), at(&h, 7000.0, 5500.0)];
    let ask = drawn(&mut h, &ends);
    assert_eq!(on(&ask["placed"]).len(), 20);
}

#[test]
fn a_two_point_shape_under_four_points_in_the_end_is_no_drawing() {
    let mut h = hosted();
    let a = at(&h, 2000.0, 1500.0);
    for tool in ["line", "arrow", "box", "ellipse", "cloud"] {
        take(&mut h, tool);
        stroke(&mut h, &[a, a + vec2(40.0, 20.0), a + vec2(2.0, 1.0)]);
        assert!(asks(&mut h).is_empty(), "{tool}");
    }
}

#[test]
fn a_press_a_move_and_a_release_in_one_frame_are_a_stroke() {
    let mut h = hosted();
    take(&mut h, "line");
    let (a, b) = (at(&h, 2000.0, 1500.0), at(&h, 5000.0, 1500.0));
    h.hover_at(a);
    h.run();
    h.input_mut().events.extend([button(a, true, Modifiers::NONE), Event::PointerMoved(b), button(b, false, Modifiers::NONE)]);
    h.run();
    assert_eq!(asks(&mut h).len(), 1);
}

#[test]
fn a_long_pen_line_never_stops_growing() {
    let mut h = hosted();
    take(&mut h, "pen");
    let a = at(&h, 500.0, 1500.0);
    h.hover_at(a);
    h.run();
    h.event(button(a, true, Modifiers::NONE));
    h.run();
    let to = |i: u32| a + vec2(i as f32 * 0.02, if i.is_multiple_of(2) { 0.0 } else { 3.0 });
    h.input_mut().events.extend((1..=12_000).map(|i| Event::PointerMoved(to(i))));
    h.run();
    let end = a + vec2(300.0, 100.0);
    h.hover_at(end);
    h.run();
    h.event(button(end, false, Modifiers::NONE));
    h.run();
    let p = points(&asks(&mut h)[0]["placed"]);
    assert!(p.len() <= 2000, "{}", p.len());
    let last = at(&h, p[p.len() - 1][0], p[p.len() - 1][1]);
    assert!(last.distance(end) < 2.0, "{last:?} {end:?}");
}

#[test]
fn rooms_come_first_in_what_is_in_a_shape() {
    let mut h = furnished();
    take(&mut h, "box");
    let ends = [at(&h, -500.0, -700.0), at(&h, 8500.0, 6500.0)];
    let ask = drawn(&mut h, &ends);
    let got = on(&ask["placed"]);
    assert_eq!(got.iter().find(|(how, _)| how == "in").unwrap().1, "room", "{got:?}");
}

#[test]
fn a_stroke_on_a_sheet_s_guid_is_the_placed_view_s_wherever_its_number_stands() {
    let mut h = hosted();
    let sheet = the(&h, "sheet");
    open(&mut h, Sheet::Paper(sheet));
    take(&mut h, "box");
    // Its upper right is off the view.
    let ends = [at(&h, 330.0, 250.0), at(&h, 700.0, 500.0)];
    let ask = drawn(&mut h, &ends);
    let place = &ask["placed"];
    let level = h.state().session.model.guid(ids(&h, "level")[0]).to_string();
    assert_eq!((&place["guid"], &place["on"][0]["guid"]), (&json!(level), &json!(level)), "{place}");
}

/// Whether what is under the pointer is lit: painted in the hover's colour on a sheet, else the view's hovered element,
/// whose tint a 3D view's picture holds.
fn lit(h: &Harness<BimApp>) -> bool {
    if matches!(h.state().sheet, Sheet::Paper(_)) {
        let hover = format!("{:?}", crate::style::canvas_pal().hover);
        return h.output().shapes.iter().any(|c| format!("{:?}", c.shape).contains(&hover));
    }
    h.state().canvas.hovered.is_some()
}

#[test]
fn nothing_under_the_pointer_is_lit_with_a_tool_in_hand() {
    let mut h = hosted();
    let plan = Sheet::Plan(ids(&h, "level")[0]);
    let views = [plan, Sheet::Section(the(&h, "section")), Sheet::Paper(the(&h, "sheet")), Sheet::View3D];
    for view in views {
        h.state_mut().set_comment_tool("null").unwrap();
        open(&mut h, view);
        let pos = match view {
            Sheet::View3D => h.state().screen3([4000.0, 0.0, 1500.0]),
            Sheet::Section(_) => at(&h, 1000.0, 1500.0),
            Sheet::Paper(_) => at(&h, 400.0, 300.0),
            _ => at(&h, 4000.0, 0.0),
        };
        h.hover_at(pos);
        h.run();
        assert!(lit(&h), "{view:?}: lit with no tool");
        take(&mut h, "line");
        h.hover_at(pos);
        h.run();
        assert!(!lit(&h), "{view:?}");
    }
}

#[test]
fn a_press_on_a_pin_is_the_pin_s_in_every_view() {
    let mut h = hosted();
    // In 3D a click on a pin over a wall opens it and picks nothing.
    give(&mut h, vec![comment(1, three_d(), [4000.0, 0.0, 1500.0])]);
    open(&mut h, Sheet::View3D);
    let pin = h.get_by_label("Comment 1").rect().center();
    click_at(&mut h, pin);
    assert_eq!(asks(&mut h), [json!({"open": "mk_1"})]);
    assert!(h.state().selection.is_empty(), "3D: {:?}", h.state().selection);
    // On a sheet a drag from a pin over a placed view moves nothing.
    let sheet = the(&h, "sheet");
    let on_sheet = comment(1, view_of(&h, "sheet", "sheet"), [400.0, 300.0, 0.0]);
    give(&mut h, vec![on_sheet]);
    open(&mut h, Sheet::Paper(sheet));
    let before = Arc::clone(&h.state().session.model);
    let pin = h.get_by_label("Comment 1").rect().center();
    drag_screen(&mut h, pin, pin + vec2(60.0, 30.0), PointerButton::Primary);
    assert!(Arc::ptr_eq(&before, &h.state().session.model), "the sheet");
    assert!(h.state().selection.is_empty(), "the sheet: {:?}", h.state().selection);
    // In a section it boxes nothing.
    let section = the(&h, "section");
    let on_section = comment(1, view_of(&h, "section", "section"), [5000.0, 1500.0, 0.0]);
    give(&mut h, vec![on_section]);
    open(&mut h, Sheet::Section(section));
    let pin = h.get_by_label("Comment 1").rect().center();
    drag_screen(&mut h, pin, pin + vec2(-500.0, 250.0), PointerButton::Primary);
    assert!(h.state().selection.is_empty(), "the section: {:?}", h.state().selection);
}

#[test]
fn a_letter_typed_in_the_browser_s_search_is_the_search_s() {
    let mut h = hosted();
    take(&mut h, "pen");
    h.get_all_by_role(egui::accesskit::Role::TextInput).last().unwrap().click();
    h.run();
    assert!(h.ctx.egui_wants_keyboard_input(), "a field has the keys");
    h.input_mut().events.push(Event::Text("l".into()));
    h.run();
    assert!(asks(&mut h).is_empty());
    let typed = h.get_all_by_role(egui::accesskit::Role::TextInput).any(|n| n.value().as_deref() == Some("l"));
    assert!(typed, "the field got the letter");
}

/// A press, one move and a release within a fifth of a second: a flick.
fn flick(h: &mut Harness<BimApp>, from: Pos2, to: Pos2) {
    h.run_steps(15);
    h.hover_at(from);
    h.step();
    h.event(button(from, true, Modifiers::NONE));
    h.step();
    h.hover_at(to);
    h.step();
    h.event(button(to, false, Modifiers::NONE));
    h.run();
}

#[test]
fn a_flick_on_a_grip_changes_nothing() {
    let mut h = hosted();
    let south = h.state().session.model.elements.iter().find(|(_, e)| e.category() == "wall").map(|(id, _)| *id).unwrap();
    h.state_mut().selection = vec![south];
    h.run();
    let before = walls(&h);
    let end = at(&h, 8000.0, 0.0);
    flick(&mut h, end, end + vec2(40.0, 30.0));
    assert_eq!(walls(&h), before, "the wall's end");
    let level = ids(&h, "level")[0];
    h.state_mut().selection.clear();
    h.state_mut().session.execute("crop", &json!({"view": level, "region": [[-2000, -1000], [10000, 7000]]})).unwrap();
    let crop = ids(&h, "level")[0];
    h.state_mut().selection = vec![crop];
    h.run();
    let model = Arc::clone(&h.state().session.model);
    let edge = at(&h, 10000.0, 3000.0);
    flick(&mut h, edge, edge + vec2(40.0, 0.0));
    assert!(Arc::ptr_eq(&model, &h.state().session.model), "the crop's edge");
}

#[test]
fn a_click_that_ends_a_tool_is_not_also_a_comment_s() {
    let mut h = lined();
    let south = h.state().session.model.elements.iter().find(|(_, e)| e.category() == "wall").map(|(id, _)| *id).unwrap();
    h.state_mut().selection = vec![south];
    h.run();
    let before = walls(&h);
    shortcut(&mut h, "MV");
    for p in [at(&h, 4000.0, 2000.0), at(&h, 4000.0, 0.0)] {
        h.run_steps(15);
        click_at(&mut h, p);
    }
    assert_ne!(walls(&h), before, "the wall moved");
    assert_eq!(h.state().tool, Tool::Modify);
    assert!(asks(&mut h).is_empty());
}

#[test]
fn after_a_click_on_a_pin_the_middle_button_moves_a_3d_view() {
    let mut h = hosted();
    give(&mut h, vec![comment(1, three_d(), [4000.0, 0.0, 1500.0])]);
    open(&mut h, Sheet::View3D);
    let pin = h.get_by_label("Comment 1").rect().center();
    click_at(&mut h, pin);
    let before = standing(&h);
    let from = h.state().view_rect.center();
    drag_screen(&mut h, from, from + vec2(80.0, 40.0), PointerButton::Middle);
    assert_ne!(standing(&h), before, "panned");
    let before = standing(&h);
    orbit_screen(&mut h, from, from + vec2(80.0, 40.0));
    assert_ne!(standing(&h), before, "orbited");
}

#[test]
fn a_tool_waiting_for_its_elements_has_the_click_on_a_line() {
    let mut h = lined();
    shortcut(&mut h, "MV");
    assert!(h.state().flow.pending.is_some());
    let on_line = at(&h, 5000.0, 0.0);
    click_at(&mut h, on_line);
    assert!(asks(&mut h).is_empty());
    assert_eq!(h.state().selection.len(), 1, "the wall was taken");
}

#[test]
fn a_flick_that_starts_on_a_line_opens_its_comment() {
    let mut h = lined();
    let from = at(&h, 5000.0, 0.0);
    let before = walls(&h);
    flick(&mut h, from, from + vec2(20.0, 30.0));
    assert_eq!(asks(&mut h), [json!({"open": "mk_1"})]);
    assert!(h.state().selection.is_empty(), "{:?}", h.state().selection);
    assert_eq!(walls(&h), before);
}

#[test]
fn a_drag_that_starts_on_a_pin_moves_nothing_under_it() {
    let mut h = hosted();
    let south = h.state().session.model.elements.iter().find(|(_, e)| e.category() == "wall").map(|(id, _)| *id).unwrap();
    h.state_mut().selection = vec![south];
    h.run();
    // Its pin stands over the selected wall's end grip.
    let per_mm = f64::from(at(&h, 1000.0, 0.0).x - at(&h, 0.0, 0.0).x) / 1000.0;
    let over = comment(1, plan_of(&h, "plan"), [8000.0, -17.0 / per_mm, 0.0]);
    give(&mut h, vec![over]);
    h.run();
    let before = walls(&h);
    let end = at(&h, 8000.0, 0.0);
    assert!(h.get_by_label("Comment 1").rect().contains(end));
    drag_screen(&mut h, end, end + vec2(60.0, 40.0), PointerButton::Primary);
    assert_eq!(walls(&h), before);
    assert_eq!(h.state().selection, [south]);
}

#[test]
fn a_double_click_on_a_line_opens_the_comment_only() {
    let mut h = hosted();
    let c = with_line(plan_of(&h, "plan"), json!([[-900, 3000], [-200, 3000]]));
    give(&mut h, vec![c]);
    h.run();
    let sheet = h.state().sheet;
    let on_mark = at(&h, -500.0, 3000.0);
    h.run_steps(15);
    h.hover_at(on_mark);
    h.run();
    for pressed in [true, false, true, false] {
        h.event(button(on_mark, pressed, Modifiers::NONE));
    }
    h.run();
    assert_eq!(h.state().sheet, sheet, "the section was not opened");
    assert!(asks(&mut h).contains(&json!({"open": "mk_1"})));
    // Without the line it is the mark's, as ever.
    give(&mut h, Vec::new());
    h.run_steps(15);
    for pressed in [true, false, true, false] {
        h.event(button(on_mark, pressed, Modifiers::NONE));
    }
    h.run();
    assert_ne!(h.state().sheet, sheet);
}

#[test]
fn a_familys_element_is_named_by_its_family_and_type() {
    let mut h = furnished();
    h.state_mut().session.execute("component", &json!({"family": "Table", "type": "1200 x 800", "at": [4000, 3000]})).unwrap();
    h.run();
    take(&mut h, "arrow");
    // From the table's edge to the wall beside it.
    let (from, to) = (at(&h, 4600.0, 3000.0), at(&h, 8000.0, 3000.0));
    let ask = drawn(&mut h, &[from, to]);
    let on = &ask["placed"]["on"];
    assert_eq!((&on[0]["category"], &on[0]["name"]), (&json!("component"), &json!("Table: 1200 x 800")));
    // A wall is a system family's: its type alone, as is a door of a type with no family.
    let wall = element_json(&h.state().session.model, the(&h, "wall"));
    assert_eq!((&on[1]["category"], &on[1]["name"]), (&json!("wall"), &wall["type"]));
    let (from, to) = (at(&h, 2000.0, 0.0), at(&h, 6000.0, 0.0));
    let ask = drawn(&mut h, &[from, to]);
    let door = element_json(&h.state().session.model, the(&h, "door"));
    assert!(door["family"].is_null());
    assert_eq!(ask["placed"]["on"][0]["name"], door["type"]);
}

#[test]
fn in_3d_a_drawing_with_a_camera_of_its_own_is_laid_out_by_it() {
    let mut h = in_3d("box");
    let (a, b) = (h.state().screen3([2000.0, 0.0, 2500.0]), h.state().screen3([6000.0, 0.0, 500.0]));
    let mut place = drawn(&mut h, &[a, b])["placed"].clone();
    h.state_mut().set_comment_tool("null").unwrap();
    // As after an orbit: the place keeps the first drawing's camera, this one's was another.
    let own = place["camera"].clone();
    place["camera"]["azimuth"] = json!(own["azimuth"].as_f64().unwrap() + 70.0);
    let given = |h: &mut Harness<BimApp>, place: &Value| {
        give(h, vec![json!({"id": "mk_1", "number": 1, "colour": [229, 72, 77], "state": "", "place": place})]);
        h.run();
        let round = lines(h, RED).into_iter().find(|p| p.len() == 4).expect("the box");
        egui::Rect::from_points(&round)
    };
    let drawn_as = egui::Rect::from_two_pos(a, b);
    let as_drawn = |r: egui::Rect| r.min.distance(drawn_as.min) < 2.0 && r.max.distance(drawn_as.max) < 2.0;
    let got = given(&mut h, &place);
    assert!(!as_drawn(got), "laid out by the place's camera: {got:?}");
    place["items"][0]["camera"] = own.clone();
    let got = given(&mut h, &place);
    assert!(as_drawn(got), "{got:?} {drawn_as:?}");
    // Held as the place's is: one that shows no width of the model is none.
    place["items"][0]["camera"]["span"] = json!(0.0);
    let got = given(&mut h, &place);
    assert!(!as_drawn(got), "{got:?}");
}
