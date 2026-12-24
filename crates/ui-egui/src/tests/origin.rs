//! The view's name in a plan's corner: a working aid drawn on the screen, never in a drawing that is printed or exported, hidden
//! by a box in File > Settings that `settings.json` keeps. The old origin marker is gone: where the project's 0, 0 is is the
//! Internal Origin's mark, Site's in Visibility/Graphics, hidden until a view shows it.

use super::*;
use crate::settings::{Page, Settings};
use crate::style::canvas_pal;
use egui::{Color32, Shape};
use egui_kittest::kittest::NodeT;

/// Where the arms of a marker drawn from `o` end: its x arm in the canvas's red, its y arm in its green. Nothing else on the
/// screen is a line in those colours that starts at the origin.
fn arms(h: &Harness<BimApp>, o: Pos2) -> (Option<Pos2>, Option<Pos2>) {
    fn find(s: &Shape, o: Pos2, colour: Color32, out: &mut Option<Pos2>) {
        match s {
            Shape::LineSegment { points, stroke } if stroke.color == colour && points[0].distance(o) < 0.2 => *out = Some(points[1]),
            Shape::Vec(v) => v.iter().for_each(|s| find(s, o, colour, out)),
            _ => {}
        }
    }
    let (mut x, mut y) = (None, None);
    for c in &h.output().shapes {
        find(&c.shape, o, canvas_pal().error, &mut x);
        find(&c.shape, o, canvas_pal().context, &mut y);
    }
    (x, y)
}

/// The lettering of the marker's arms, X and Y, in the arms' colours.
fn letters(h: &Harness<BimApp>) -> Vec<String> {
    fn walk(s: &Shape, out: &mut Vec<String>) {
        match s {
            Shape::Text(t) if [canvas_pal().error, canvas_pal().context].contains(&t.fallback_color) => {
                out.push(t.galley.text().to_string())
            }
            Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    h.output().shapes.iter().for_each(|c| walk(&c.shape, &mut out));
    out.sort();
    out
}

/// Whether `name` is lettered in the plan canvas's bottom left corner, as the view's name is (the view control bar, whose scale and
/// detail level are in that corner too, is not it).
fn in_corner(h: &Harness<BimApp>, name: &str) -> bool {
    fn walk(s: &Shape, near: &dyn Fn(Pos2) -> bool, out: &mut Vec<String>) {
        match s {
            Shape::Text(t) if near(t.pos) => out.push(t.galley.text().to_string()),
            Shape::Vec(v) => v.iter().for_each(|s| walk(s, near, out)),
            _ => {}
        }
    }
    let view = h.state().view_rect;
    let near = |at: Pos2| at.x >= view.left() && at.x < view.left() + 80.0 && at.y > view.bottom() - 120.0 && at.y < view.bottom();
    let mut out = Vec::new();
    h.output().shapes.iter().for_each(|c| walk(&c.shape, &near, &mut out));
    out.iter().any(|t| t == name)
}

#[test]
<<<<<<< HEAD
fn a_plan_shows_a_marker_at_the_origin_and_its_name_in_the_corner_until_the_settings_say_not() {
    let mut h = app(BOX);
    assert!(h.state().show_origin && h.state().show_view_name, "both on by default");
    let o = h.state().screen(P2(0.0, 0.0));
    let (x, y) = arms(&h, o);
    assert_eq!(x, Some(o + vec2(ORIGIN_ARM, 0.0)), "the x arm runs east along the screen");
    assert_eq!(y, Some(o - vec2(0.0, ORIGIN_ARM)), "the y arm runs north, up the screen");
    assert_eq!(letters(&h), ["X", "Y"], "and each is lettered");
    assert!(in_corner(&h, "Level 1"));

    h.state_mut().show_origin = false;
    h.run();
    let o = h.state().screen(P2(0.0, 0.0));
    assert_eq!(arms(&h, o), (None, None), "off, no marker");
    assert!(letters(&h).is_empty());
    assert!(in_corner(&h, "Level 1"), "the name is the other box's");

    h.state_mut().show_view_name = false;
    h.run();
    assert!(!in_corner(&h, "Level 1"), "off, no name in the corner");

    h.state_mut().show_origin = true;
    h.run();
    let o = h.state().screen(P2(0.0, 0.0));
    assert!(arms(&h, o).0.is_some() && !in_corner(&h, "Level 1"), "each box is its own");
||||||| 445c3dcfb
fn a_plan_shows_a_marker_at_the_origin_and_its_name_in_the_corner_until_the_settings_say_not() {
    for (profile, build) in both_profiles() {
        let mut h = build(BOX);
        assert!(h.state().show_origin && h.state().show_view_name, "{profile}: both on by default");
        let o = h.state().screen(P2(0.0, 0.0));
        let (x, y) = arms(&h, o);
        assert_eq!(x, Some(o + vec2(ORIGIN_ARM, 0.0)), "{profile}: the x arm runs east along the screen");
        assert_eq!(y, Some(o - vec2(0.0, ORIGIN_ARM)), "{profile}: the y arm runs north, up the screen");
        assert_eq!(letters(&h), ["X", "Y"], "{profile}: and each is lettered");
        assert!(in_corner(&h, "Level 1"), "{profile}");

        h.state_mut().show_origin = false;
        h.run();
        let o = h.state().screen(P2(0.0, 0.0));
        assert_eq!(arms(&h, o), (None, None), "{profile}: off, no marker");
        assert!(letters(&h).is_empty(), "{profile}");
        assert!(in_corner(&h, "Level 1"), "{profile}: the name is the other box's");

        h.state_mut().show_view_name = false;
        h.run();
        assert!(!in_corner(&h, "Level 1"), "{profile}: off, no name in the corner");

        h.state_mut().show_origin = true;
        h.run();
        let o = h.state().screen(P2(0.0, 0.0));
        assert!(arms(&h, o).0.is_some() && !in_corner(&h, "Level 1"), "{profile}: each box is its own");
    }
=======
fn a_plan_shows_its_name_in_the_corner_until_the_settings_say_not_and_no_marker_of_its_own_at_the_origin() {
    for (profile, build) in both_profiles() {
        let mut h = build(BOX);
        assert!(h.state().show_view_name, "{profile}: on by default");
        assert!(in_corner(&h, "Level 1"), "{profile}");
        // The Internal Origin is Site's, hidden in Visibility/Graphics until a view shows it: the screen draws nothing there.
        let o = h.state().screen(P2(0.0, 0.0));
        assert_eq!(arms(&h, o), (None, None), "{profile}: no screen-only marker");
        assert!(letters(&h).is_empty(), "{profile}");
        h.state_mut().show_view_name = false;
        h.run();
        assert!(!in_corner(&h, "Level 1"), "{profile}: off, no name in the corner");
    }
>>>>>>> bim-par-upstream-moved-s1b
}

#[test]
<<<<<<< HEAD
fn a_ceiling_plan_has_them_too_and_the_other_views_do_not() {
    let mut h = app(BOX);
    h.state_mut().open_sheet(Sheet::Ceiling(100000));
    h.run();
    assert_eq!(h.state().sheet, Sheet::Ceiling(100000));
    let o = h.state().screen(P2(0.0, 0.0));
    assert_eq!(arms(&h, o).0, Some(o + vec2(ORIGIN_ARM, 0.0)), "the ceiling plan's marker");
    assert!(in_corner(&h, "Level 1 (Ceiling Plan)"), "and its name says what it is");

    // A marker is a plan's aid: the 3D view draws neither.
    shortcut(&mut h, "3D");
    assert_eq!(h.state().sheet, Sheet::View3D);
    let o = h.state().screen(P2(0.0, 0.0));
    assert_eq!(arms(&h, o), (None, None), "none in the 3D view");
    assert!(letters(&h).is_empty() && !in_corner(&h, "Level 1"));
||||||| 445c3dcfb
fn a_ceiling_plan_has_them_too_and_the_other_views_do_not() {
    for (profile, build) in both_profiles() {
        let mut h = build(BOX);
        h.state_mut().open_sheet(Sheet::Ceiling(100000));
        h.run();
        assert_eq!(h.state().sheet, Sheet::Ceiling(100000), "{profile}");
        let o = h.state().screen(P2(0.0, 0.0));
        assert_eq!(arms(&h, o).0, Some(o + vec2(ORIGIN_ARM, 0.0)), "{profile}: the ceiling plan's marker");
        assert!(in_corner(&h, "Level 1 (Ceiling Plan)"), "{profile}: and its name says what it is");

        // A marker is a plan's aid: the 3D view draws neither.
        shortcut(&mut h, "3D");
        assert_eq!(h.state().sheet, Sheet::View3D, "{profile}");
        let o = h.state().screen(P2(0.0, 0.0));
        assert_eq!(arms(&h, o), (None, None), "{profile}: none in the 3D view");
        assert!(letters(&h).is_empty() && !in_corner(&h, "Level 1"), "{profile}");
    }
=======
fn a_ceiling_plan_has_its_name_too_and_the_3d_view_does_not() {
    for (profile, build) in both_profiles() {
        let mut h = build(BOX);
        h.state_mut().open_sheet(Sheet::Ceiling(100000));
        h.run();
        assert_eq!(h.state().sheet, Sheet::Ceiling(100000), "{profile}");
        assert!(in_corner(&h, "Level 1 (Ceiling Plan)"), "{profile}: its name says what it is");
        shortcut(&mut h, "3D");
        assert_eq!(h.state().sheet, Sheet::View3D, "{profile}");
        assert!(!in_corner(&h, "Level 1"), "{profile}");
    }
>>>>>>> bim-par-upstream-moved-s1b
}

#[test]
fn the_name_is_the_corner_s_wherever_the_plan_is() {
    let mut h = app("wall {\"points\": [[50000,50000],[58000,50000]]}");
    h.run();
    assert!(in_corner(&h, "Level 1"));
}

#[test]
fn the_box_in_settings_turns_the_name_off_and_the_file_keeps_it() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("settings.json");
    let _ = std::fs::remove_file(&file);
    let mut h = app(BOX);
    h.state_mut().use_settings(file.clone());
    h.state_mut().settings_page = Some(Page::Interface);
    h.run();
    for label in ["Show the origin marker in plans", "Show the view's name in the corner of plans"] {
        let box_ = h.get_by_role_and_label(Role::CheckBox, label);
        assert_eq!(box_.accesskit_node().toggled(), Some(egui::accesskit::Toggled::True), "{label} is on to begin with");
        box_.scroll_to_me();
        h.run();
<<<<<<< HEAD
        pick(&mut h, Role::CheckBox, label);
||||||| 445c3dcfb
        for label in ["Show the origin marker in plans", "Show the view's name in the corner of plans"] {
            let box_ = h.get_by_role_and_label(Role::CheckBox, label);
            assert_eq!(box_.accesskit_node().toggled(), Some(egui::accesskit::Toggled::True), "{profile}: {label} is on to begin with");
            box_.scroll_to_me();
            h.run();
            pick(&mut h, Role::CheckBox, label);
        }
        assert!(!h.state().show_origin && !h.state().show_view_name, "{profile}");
        press(&mut h, "Close");
        let o = h.state().screen(P2(0.0, 0.0));
        assert_eq!(arms(&h, o), (None, None), "{profile}: the box took the marker off the plan");
        assert!(!in_corner(&h, "Level 1"), "{profile}: and the name");
        let kept: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!((kept["origin_marker"].as_bool(), kept["view_name"].as_bool()), (Some(false), Some(false)), "{profile}");

        // The next window starts without them, and a box ticked again is kept too.
        let mut again = build(BOX);
        again.state_mut().use_settings(file.clone());
        again.run();
        assert!(!again.state().show_origin && !again.state().show_view_name, "{profile}");
        let o = again.state().screen(P2(0.0, 0.0));
        assert_eq!(arms(&again, o), (None, None), "{profile}");
        assert!(!in_corner(&again, "Level 1"), "{profile}");
        again.state_mut().show_origin = true;
        again.run();
        let kept: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!((kept["origin_marker"].as_bool(), kept["view_name"].as_bool()), (Some(true), Some(false)), "{profile}");
=======
        assert!(h.query_by_label("Show the origin marker in plans").is_none(), "{profile}: Visibility/Graphics has it now");
        let label = "Show the view's name in the corner of plans";
        let box_ = h.get_by_role_and_label(Role::CheckBox, label);
        assert_eq!(box_.accesskit_node().toggled(), Some(egui::accesskit::Toggled::True), "{profile}: on to begin with");
        box_.scroll_to_me();
        h.run();
        pick(&mut h, Role::CheckBox, label);
        assert!(!h.state().show_view_name, "{profile}");
        press(&mut h, "Close");
        assert!(!in_corner(&h, "Level 1"), "{profile}: the box took the name off the plan");
        let kept: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!(kept["view_name"].as_bool(), Some(false), "{profile}");
        let mut again = build(BOX);
        again.state_mut().use_settings(file.clone());
        again.run();
        assert!(!again.state().show_view_name && !in_corner(&again, "Level 1"), "{profile}");
>>>>>>> bim-par-upstream-moved-s1b
    }
    assert!(!h.state().show_origin && !h.state().show_view_name);
    press(&mut h, "Close");
    let o = h.state().screen(P2(0.0, 0.0));
    assert_eq!(arms(&h, o), (None, None), "the box took the marker off the plan");
    assert!(!in_corner(&h, "Level 1"), "and the name");
    let kept: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!((kept["origin_marker"].as_bool(), kept["view_name"].as_bool()), (Some(false), Some(false)));

    // The next window starts without them, and a box ticked again is kept too.
    let mut again = app(BOX);
    again.state_mut().use_settings(file.clone());
    again.run();
    assert!(!again.state().show_origin && !again.state().show_view_name);
    let o = again.state().screen(P2(0.0, 0.0));
    assert_eq!(arms(&again, o), (None, None));
    assert!(!in_corner(&again, "Level 1"));
    again.state_mut().show_origin = true;
    again.run();
    let kept: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!((kept["origin_marker"].as_bool(), kept["view_name"].as_bool()), (Some(true), Some(false)));
}

#[test]
fn file_new_and_open_keep_the_boxes() {
    let dir = tempfile::tempdir().unwrap();
    let mut h = app(BOX);
    h.state_mut().use_settings(dir.path().join("settings.json"));
    (h.state_mut().show_origin, h.state_mut().show_view_name) = (false, false);
    h.run();
    h.state_mut().reopened();
    h.run();
    assert!(!h.state().show_origin && !h.state().show_view_name, "a new project is drawn as the last was");
}

#[test]
fn a_settings_file_that_does_not_say_or_says_nonsense_leaves_both_on() {
    let mut h = app("");
    h.state_mut().use_settings(tempfile::tempdir().unwrap().path().join("settings.json"));
    let base = h.state().settings_kept.clone().unwrap();
    assert!(base.origin_marker && base.view_name, "on to begin with");
    for text in [json!({}), json!({"origin_marker": "no", "view_name": 0}), json!({"origin_marker": null, "view_name": [false]})] {
        let read = Settings::from_json(&text, base.clone());
        assert!(read.origin_marker && read.view_name, "{text}");
    }
    let read = Settings::from_json(&json!({"origin_marker": false}), base.clone());
    assert!(!read.origin_marker && read.view_name, "each is read on its own");
}
