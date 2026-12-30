//! The hosting page's comments (`comments.rs`): numbered pins on their level's plan and in 3D, a click on one, and comment
//! mode, where a click says where the next goes and moves or picks nothing.

use super::*;

fn hosted() -> Harness<'static, BimApp> {
    let mut s = Session::new();
    s.script(BOX).unwrap();
    let mut h = Harness::builder()
        .with_size([1280.0, 800.0])
        .with_max_steps(32)
        .with_step_dt(0.25)
        .build_ui_state(|ui, app: &mut BimApp| app.show(ui), BimApp::hosted_on(s));
    h.run();
    h
}

fn pins(h: &mut Harness<BimApp>, chosen: Option<&str>) {
    let level = h.state().session.model.view_name(ids(h, "level")[0]).unwrap().to_string();
    let given = json!({"pins": [
        {"id": "mk_1", "number": 1, "colour": [229, 72, 77], "level": level, "at": [4000.0, 3000.0, 0.0]},
        {"id": "mk_2", "number": 2, "colour": [229, 72, 77], "level": "Level 2", "at": [2000.0, 2000.0, 3000.0]},
        {"id": "mk_3", "number": 3, "colour": [229, 72, 77], "level": null, "at": [0.0, 0.0, 1000.0]},
    ], "chosen": chosen});
    h.state_mut().set_comments(&given.to_string()).unwrap();
    h.run();
}

#[test]
fn a_pin_stands_on_its_level_s_plan_and_a_click_on_it_opens_its_comment() {
    let mut h = hosted();
    pins(&mut h, None);
    assert!(h.query_by_label("Comment 2").is_none(), "another level's");
    assert!(h.query_by_label("Comment 3").is_none(), "placed in 3D");
    let at = h.get_by_label("Comment 1").rect();
    let marked = h.state().canvas.screen(P2(4000.0, 3000.0));
    assert!((at.center().x - marked.x).abs() < 1.0 && at.max.y < marked.y, "over the point it marks: {at:?} {marked:?}");
    click_at(&mut h, at.center());
    assert_eq!(h.state_mut().take_comment_asks(), [json!({"open": "mk_1"})]);
    assert!(h.state_mut().take_comment_asks().is_empty(), "once");
    assert!(h.state().selection.is_empty());
}

#[test]
fn the_3d_view_shows_every_pin() {
    let mut h = hosted();
    pins(&mut h, Some("mk_2"));
    h.state_mut().open_sheet(Sheet::View3D);
    h.run();
    for n in 1..=3 {
        let at = h.get_by_label(&format!("Comment {n}")).rect().center();
        click_at(&mut h, at);
        assert_eq!(h.state_mut().take_comment_asks(), [json!({"open": format!("mk_{n}")})]);
    }
}

#[test]
fn in_comment_mode_a_click_says_where_and_on_what_and_picks_nothing() {
    let mut h = hosted();
    let wall = ids(&h, "wall")[0];
    let guid = h.state().session.model.guid(wall).to_string();
    let level = h.state().session.model.view_name(ids(&h, "level")[0]).unwrap().to_string();
    let before = Arc::clone(&h.state().session.model);
    h.state_mut().set_commenting(true);
    h.run();
    let on_wall = h.state().canvas.screen(P2(4000.0, 0.0));
    click_at(&mut h, on_wall);
    let asks = h.state_mut().take_comment_asks();
    let place = &asks[0]["place"];
    assert_eq!((asks.len(), &place["guid"], &place["level"]), (1, &json!(guid), &json!(level)));
    let at: Vec<f64> = serde_json::from_value(place["at"].clone()).unwrap();
    assert!((at[0] - 4000.0).abs() < 60.0 && at[1].abs() < 60.0, "{at:?}");
    assert!(h.state().selection.is_empty(), "the wall was not picked");
    // On nothing.
    let bare = h.state().canvas.screen(P2(4000.0, 3000.0));
    click_at(&mut h, bare);
    assert_eq!(h.state_mut().take_comment_asks()[0]["place"]["guid"], Value::Null);
    // Esc leaves it, and a click picks again.
    h.key_press(Key::Escape);
    h.run();
    assert_eq!(h.state_mut().take_comment_asks(), [json!({"cancel": true})]);
    click_at(&mut h, on_wall);
    assert!(h.state_mut().take_comment_asks().is_empty());
    assert_eq!(h.state().selection, [wall]);
    assert!(Arc::ptr_eq(&before, &h.state().session.model), "nothing in the model changed");
}

#[test]
fn a_place_in_3d_is_on_the_surface_clicked() {
    let mut h = hosted();
    h.state_mut().open_sheet(Sheet::View3D);
    h.run();
    h.state_mut().set_commenting(true);
    h.run();
    let top = h.state().screen3([4000.0, 0.0, 1500.0]);
    click_at(&mut h, top);
    let asks = h.state_mut().take_comment_asks();
    assert_eq!(asks.len(), 1, "{asks:?}");
    assert!(asks[0]["place"]["guid"].is_string() && asks[0]["place"]["level"].is_null(), "{asks:?}");
    assert!(h.state().selection.is_empty());
}

#[test]
fn what_is_not_comments_is_refused() {
    let mut h = hosted();
    assert!(h.state_mut().set_comments("[]").is_err());
    assert!(h.state_mut().set_comments("{").is_err());
}
