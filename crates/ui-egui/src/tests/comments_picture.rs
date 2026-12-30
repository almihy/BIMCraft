//! A comment's picture (`comments/picture.rs`): the view as drawn with that comment and no other, cropped round it and
//! handed to the page as a PNG.

use std::sync::{Arc, Mutex};

use egui::{Color32, ColorImage, Event, Pos2, Rect, Shape, UserData, Vec2, ViewportCommand, ViewportId};

use super::comments::{comment, give, open, plan_of, three_d, view_of};
use super::*;
use crate::comments::picture::picture;

const RED: Color32 = Color32::from_rgb(229, 72, 77);
const BLUE: Color32 = Color32::from_rgb(0, 90, 255);

/// A canvas of `screen` points at `k` pixels each, grey with a red block over `stroke`.
fn canvas(screen: Vec2, k: usize, stroke: Rect) -> ColorImage {
    let (w, h) = (screen.x as usize * k, screen.y as usize * k);
    let mut image = ColorImage::filled([w, h], Color32::from_gray(200));
    for y in stroke.top() as usize * k..stroke.bottom() as usize * k {
        for x in stroke.left() as usize * k..stroke.right() as usize * k {
            image.pixels[y * w + x] = RED;
        }
    }
    image
}

fn read(png: &[u8]) -> image::RgbImage {
    image::load_from_memory_with_format(png, image::ImageFormat::Png).unwrap().into_rgb8()
}

fn rect(left: f32, top: f32, right: f32, bottom: f32) -> Rect {
    Rect::from_min_max(egui::pos2(left, top), egui::pos2(right, bottom))
}

#[test]
fn a_comments_picture_is_cropped_round_it() {
    let (screen, view) = (vec2(1000.0, 700.0), rect(100.0, 100.0, 900.0, 600.0));
    let stroke = rect(300.0, 300.0, 360.0, 304.0);
    // A small one: 480 by 320 points of the canvas round it, held inside the view.
    let png = read(&picture(&canvas(screen, 2, stroke), screen, view, stroke).unwrap());
    assert_eq!(png.dimensions(), (960, 640));
    // From (100, 142) in points: the stroke's corner is 200 and 158 in.
    assert_eq!(png.get_pixel(401, 317).0, [229, 72, 77]);
    assert_eq!(png.get_pixel(398, 317).0, [200, 200, 200]);

    // A larger one has a third of its larger side round it, and never goes beyond the view.
    let around = rect(200.0, 200.0, 440.0, 260.0);
    assert_eq!(read(&picture(&canvas(screen, 1, stroke), screen, view, around).unwrap()).dimensions(), (480, 320));
    let around = rect(200.0, 200.0, 500.0, 260.0);
    assert_eq!(read(&picture(&canvas(screen, 1, stroke), screen, view, around).unwrap()).dimensions(), (500, 320));
    let around = rect(100.0, 200.0, 700.0, 300.0);
    assert_eq!(read(&picture(&canvas(screen, 1, stroke), screen, view, around).unwrap()).dimensions(), (800, 500));

    // At most 1600 pixels on its long side.
    let whole = rect(0.0, 0.0, 1000.0, 700.0);
    let png = read(&picture(&canvas(screen, 2, stroke), screen, whole, whole).unwrap());
    assert_eq!(png.dimensions(), (1600, 1120));
    assert_eq!(png.get_pixel(520, 482).0, [229, 72, 77]);

    // Nothing of it in the view, or no view to crop: no picture.
    let image = canvas(screen, 1, stroke);
    assert!(picture(&image, screen, view, rect(20.0, 20.0, 40.0, 40.0)).is_none());
    assert!(picture(&image, screen, rect(100.0, 100.0, 100.0, 600.0), stroke).is_none());
    assert!(picture(&image, screen, rect(2000.0, 100.0, 2500.0, 600.0), stroke).is_none());
    assert!(picture(&ColorImage::filled([0, 0], RED), screen, view, stroke).is_none());
}

#[test]
fn a_comments_picture_stays_under_three_megabytes() {
    let screen = vec2(1600.0, 1600.0);
    let mut image = ColorImage::filled([1600, 1600], RED);
    let mut seed = 1u32;
    for pixel in &mut image.pixels {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let [r, g, b, _] = seed.to_be_bytes();
        *pixel = Color32::from_rgb(r, g, b);
    }
    let whole = Rect::from_min_size(Pos2::ZERO, screen);
    let png = picture(&image, screen, whole, whole).unwrap();
    assert!(png.len() <= 3_000_000, "{}", png.len());
    assert!(read(&png).width() >= 600);
}

/// What the harness was asked to photograph: the shapes of each frame a screenshot was taken of, answered with a plain
/// picture of the window. With `deaf`, it answers none, as a tab that draws no frames.
#[derive(Clone, Default)]
struct Shots {
    frames: Arc<Mutex<Vec<Vec<Shape>>>>,
    deaf: bool,
}

impl egui_kittest::TestRenderer for Shots {
    fn handle_delta(&mut self, delta: &mut egui::TexturesDelta) {
        delta.clear();
    }

    fn render(&mut self, ctx: &egui::Context, output: &egui::FullOutput) -> Result<image::RgbaImage, String> {
        if self.deaf {
            return Err("no picture".into());
        }
        self.frames.lock().unwrap().push(output.shapes.iter().map(|c| c.shape.clone()).collect());
        let size = ctx.content_rect().size() * ctx.pixels_per_point();
        let mut image = image::RgbaImage::from_pixel(size.x as u32, size.y as u32, image::Rgba([200, 200, 200, 255]));
        mark_lines(&mut image, &output.shapes.iter().map(|c| c.shape.clone()).collect::<Vec<_>>());
        Ok(image)
    }
}

/// Marks on `image` where the drawings' lines of `shapes` run, in their colours, at a pixel a point.
fn mark_lines(image: &mut image::RgbaImage, shapes: &[Shape]) {
    for shape in shapes {
        match shape {
            Shape::Vec(v) => mark_lines(image, v),
            Shape::Path(p) if p.stroke.width == 2.5 => {
                let egui::epaint::ColorMode::Solid(colour) = p.stroke.color else { continue };
                for (a, b) in p.points.iter().zip(p.points.iter().skip(1)) {
                    for i in 0..=200 {
                        let at = a.lerp(*b, i as f32 / 200.0);
                        for (dx, dy) in (0..9).map(|n| (n % 3, n / 3)) {
                            let (x, y) = (at.x as u32 + dx - 1, at.y as u32 + dy - 1);
                            if let Some(pixel) = image.get_pixel_mut_checked(x, y) {
                                *pixel = image::Rgba(colour.to_array());
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

/// Where the middle of [`lined`]'s line at `y` is in its picture: 480 by 320 points round its line and its pin's head.
fn middle_in_picture(h: &Harness<BimApp>, y: f64) -> (u32, u32) {
    let (from, to) = (h.state().screen(P2(2000.0, y)), h.state().screen(P2(3000.0, y)));
    let around = rect(from.x - 11.0, from.y - 28.0, to.x, from.y);
    let at = from.lerp(to, 0.5) - (around.center() - vec2(240.0, 160.0));
    (at.x.round() as u32, at.y.round() as u32)
}

fn red_at(png: &[u8], (x, y): (u32, u32)) -> bool {
    read(png).get_pixel(x, y).0 == [229, 72, 77]
}

/// The screenshot the frame just drawn asked the window for.
fn asked_of_window(h: &Harness<BimApp>) -> Option<UserData> {
    h.output().viewport_output.get(&ViewportId::ROOT)?.commands.iter().find_map(|c| match c {
        ViewportCommand::Screenshot(user_data) => Some(user_data.clone()),
        _ => None,
    })
}

/// The window's answer to `asked`, a plain photograph of its canvas with the lines marked as the last frame has them.
fn photograph(h: &mut Harness<BimApp>, asked: UserData, lines: &[Shape]) {
    let size = h.ctx.viewport_rect().size();
    let mut image = image::RgbaImage::from_pixel(size.x as u32, size.y as u32, image::Rgba([200, 200, 200, 255]));
    mark_lines(&mut image, lines);
    let size = [image.width() as usize, image.height() as usize];
    let image = Arc::new(ColorImage::from_rgba_unmultiplied(size, image.as_raw()));
    h.event(Event::Screenshot { viewport_id: ViewportId::ROOT, user_data: asked, image });
}

fn filming(shots: &Shots, script: &str) -> Harness<'static, BimApp> {
    let mut s = Session::new();
    s.script(script).unwrap();
    let mut h = Harness::builder()
        .with_size([1280.0, 800.0])
        .with_max_steps(32)
        .with_step_dt(0.05)
        .renderer(shots.clone())
        .build_ui_state(|ui, app: &mut BimApp| app.show(ui), BimApp::hosted_on(s));
    h.run();
    h
}

const BOX: &str = r#"wall {"points": [[0,0],[8000,0],[8000,6000],[0,6000]], "closed": true}
section {"start": [-1000,3000], "end": [9000,3000]}"#;

/// Whether a drawing's line, 2.5 points wide, is painted in `colour`.
fn lined_in(shapes: &[Shape], colour: Color32) -> bool {
    shapes.iter().any(|s| match s {
        Shape::Path(p) => p.stroke.width == 2.5 && p.stroke.color == egui::epaint::ColorMode::Solid(colour),
        Shape::Vec(v) => lined_in(v, colour),
        _ => false,
    })
}

/// Whether anything painted in `colour`: a line, or a filled circle of a pin.
fn painted(shapes: &[Shape], colour: Color32) -> bool {
    shapes.iter().any(|s| match s {
        Shape::Path(p) => p.fill == colour || p.stroke.color == egui::epaint::ColorMode::Solid(colour),
        Shape::Circle(c) => c.fill == colour,
        Shape::Vec(v) => painted(v, colour),
        _ => false,
    })
}

/// How many times `text` is written.
fn written(shapes: &[Shape], text: &str) -> usize {
    shapes
        .iter()
        .map(|s| match s {
            Shape::Text(t) => usize::from(t.galley.text() == text),
            Shape::Vec(v) => written(v, text),
            _ => 0,
        })
        .sum()
}

fn output(h: &Harness<BimApp>) -> Vec<Shape> {
    h.output().shapes.iter().map(|c| c.shape.clone()).collect()
}

/// A numbered comment in `colour` with a line drawn on the plan, `y` millimetres up.
fn lined(h: &Harness<BimApp>, number: u32, colour: Color32, y: f64) -> Value {
    let mut c = comment(number, plan_of(h, "plan"), [2000.0, y, 0.0]);
    c["colour"] = json!([colour.r(), colour.g(), colour.b()]);
    c["place"]["items"] = json!([{"shape": "line", "points": [[2000.0, y], [3000.0, y]]}]);
    c
}

/// The answers, after frames enough for them.
fn answers(h: &mut Harness<BimApp>, frames: usize) -> Vec<(u64, Option<Vec<u8>>)> {
    let mut got = Vec::new();
    for _ in 0..frames {
        h.step();
        got.extend(h.state_mut().take_comment_pictures());
    }
    got
}

#[test]
fn a_picture_is_taken_with_that_comment_alone_and_the_view_is_as_before_after() {
    let shots = Shots::default();
    let mut h = filming(&shots, BOX);
    let mut mine = lined(&h, 1, RED, 2000.0);
    mine["state"] = json!("ready");
    let other = lined(&h, 2, BLUE, 4000.0);
    h.state_mut().set_comments(&json!({"comments": [mine, other], "chosen": "mk_2"}).to_string()).unwrap();
    h.run();
    assert!(lined_in(&output(&h), BLUE) && !lined_in(&output(&h), RED), "the ready one fades beside the open one");

    let ticket = h.state_mut().comment_picture("mk_1");
    let got = answers(&mut h, 4);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].0, ticket);
    let png = read(got[0].1.as_ref().expect("a picture"));
    assert_eq!(png.dimensions(), (480, 320));
    assert!(red_at(got[0].1.as_ref().unwrap(), middle_in_picture(&h, 2000.0)), "its line is where it is in the view");

    let frames = shots.frames.lock().unwrap();
    assert_eq!(frames.len(), 1);
    assert!(lined_in(&frames[0], RED) && painted(&frames[0], RED), "its drawing and pin, at full strength");
    assert!(!painted(&frames[0], BLUE), "no other comment");
    // Nor the view's own bar and tabs, which float over it.
    assert!(written(&output(&h), "<None>") == 1 && written(&frames[0], "<None>") == 0, "the view control bar");
    // The level's name is in the Project Browser too.
    assert_eq!(written(&frames[0], "Level 1") + 1, written(&output(&h), "Level 1"), "the view's tab");
    assert!(painted(&output(&h), BLUE), "the view draws them all again");
}

#[test]
fn a_new_ask_answers_the_old_and_one_with_no_frame_to_show_it_gives_up() {
    let shots = Shots { deaf: true, ..Shots::default() };
    let mut h = filming(&shots, BOX);
    let both = vec![lined(&h, 1, RED, 2000.0), lined(&h, 2, BLUE, 4000.0)];
    give(&mut h, both);
    h.run();

    let first = h.state_mut().comment_picture("mk_1");
    let second = h.state_mut().comment_picture("mk_2");
    assert_eq!(h.state_mut().take_comment_pictures(), vec![(first, None)]);
    // Still waited for after a second.
    assert_eq!(answers(&mut h, 20), Vec::new());
    assert!(!painted(&output(&h), RED), "left out of what is to be photographed");
    assert_eq!(answers(&mut h, 30), vec![(second, None)]);
    assert!(painted(&output(&h), RED) && painted(&output(&h), BLUE), "nothing stays left out");

    // The page gives up on one, as for a tab that drew no frame.
    let third = h.state_mut().comment_picture("mk_1");
    h.state_mut().give_up_comment_picture(second);
    assert_eq!(h.state_mut().take_comment_pictures(), Vec::new(), "an old one's giving up is not this one's");
    h.state_mut().give_up_comment_picture(third);
    assert_eq!(h.state_mut().take_comment_pictures(), vec![(third, None)]);
}

#[test]
fn no_picture_of_a_comment_that_is_not_on_the_view_shown() {
    let shots = Shots::default();
    let mut h = filming(&shots, BOX);
    let here = lined(&h, 1, RED, 2000.0);
    let elsewhere = comment(2, view_of(&h, "section", "section"), [0.0, 1000.0, 0.0]);
    let off = comment(3, plan_of(&h, "plan"), [900_000.0, 900_000.0, 0.0]);
    give(&mut h, vec![here, elsewhere, off]);
    h.run();
    for id in ["mk_9", "mk_2"] {
        let ticket = h.state_mut().comment_picture(id);
        assert_eq!(h.state_mut().take_comment_pictures(), vec![(ticket, None)], "{id}");
    }
    // Panned off the view.
    let ticket = h.state_mut().comment_picture("mk_3");
    assert_eq!(answers(&mut h, 4), vec![(ticket, None)]);

    let section = ids(&h, "section")[0];
    open(&mut h, Sheet::Section(section));
    let ticket = h.state_mut().comment_picture("mk_2");
    let got = answers(&mut h, 4);
    assert_eq!(got[0].0, ticket);
    assert!(got[0].1.is_some(), "on the view it is on");

    // The 3D view shows a plan's bare pin too, which is not the view it is on.
    open(&mut h, Sheet::View3D);
    let pin = comment(4, plan_of(&h, "plan"), [0.0; 3]);
    let there = comment(5, three_d(), [0.0; 3]);
    give(&mut h, vec![pin, there]);
    h.run();
    let ticket = h.state_mut().comment_picture("mk_4");
    assert_eq!(h.state_mut().take_comment_pictures(), vec![(ticket, None)], "a plan's pin in 3D");
    let ticket = h.state_mut().comment_picture("mk_5");
    let got = answers(&mut h, 4);
    assert_eq!(got[0].0, ticket);
    assert!(got[0].1.is_some(), "a 3D comment in 3D");
}

#[test]
fn a_schedule_rows_picture_is_the_row_and_those_about_it() {
    let shots = Shots::default();
    let mut h = filming(&shots, &format!("{BOX}\nwall {{\"points\": [[0,9000],[2000,9000]]}}"));
    open(&mut h, Sheet::Schedule("wall"));
    let wall = h.state().session.model.guid(ids(&h, "wall")[1]).to_string();
    let name = h.state().view_name(h.state().sheet);
    let row = |number: u32, guid: &str| {
        let mut c = comment(number, json!({"kind": "schedule", "guid": null, "name": name, "level": null}), [0.0; 3]);
        c["place"]["guid"] = json!(guid);
        c
    };
    let gone = row(2, "9b7b9b0e-0000-4000-8000-000000000000");
    let both = vec![row(1, &wall), gone];
    give(&mut h, both);
    h.run();
    let ticket = h.state_mut().comment_picture("mk_1");
    let got = answers(&mut h, 4);
    assert_eq!(got[0].0, ticket);
    let png = read(got[0].1.as_ref().expect("a picture"));
    assert!(png.width() > 480 && png.height() > 320, "the whole row and about it: {:?}", png.dimensions());
    let ticket = h.state_mut().comment_picture("mk_2");
    assert_eq!(answers(&mut h, 4), vec![(ticket, None)], "no row lists its element");
}

#[test]
fn a_window_resized_before_the_photograph_came_is_photographed_again() {
    let shots = Shots::default();
    let mut h = filming(&shots, BOX);
    let mine = lined(&h, 1, RED, 2000.0);
    give(&mut h, vec![mine]);
    h.run();
    let ticket = h.state_mut().comment_picture("mk_1");
    h.step();
    h.set_size(vec2(1100.0, 700.0));
    let got = answers(&mut h, 6);
    assert_eq!(shots.frames.lock().unwrap().len(), 2, "asked for again");
    assert_eq!((got.len(), got[0].0), (1, ticket));
    assert!(red_at(got[0].1.as_ref().expect("a picture"), middle_in_picture(&h, 2000.0)), "cropped by the second");
}

#[test]
fn a_view_panned_before_the_photograph_came_is_photographed_again() {
    // The test answers for the window, so as to answer a frame late, as a browser does.
    let shots = Shots { deaf: true, ..Shots::default() };
    let mut h = filming(&shots, BOX);
    let mine = lined(&h, 1, RED, 2000.0);
    give(&mut h, vec![mine]);
    h.run();
    let ticket = h.state_mut().comment_picture("mk_1");
    h.step();
    let first = asked_of_window(&h).expect("a screenshot asked for");
    let level = ids(&h, "level")[0];
    let scale = h.state().canvas.view(level).unwrap().scale;
    // The pixel 60 right of and 40 below the middle one comes to the middle.
    let view = h.state().canvas.view(level).unwrap();
    let size = h.state().view_rect.size();
    let centre = view.mm((size.x / 2.0 + 60.0, size.y / 2.0 + 40.0));
    h.state_mut().canvas.set_view(level, centre.0, centre.1, scale);
    h.step();
    let lines = output(&h);
    photograph(&mut h, first, &lines);
    h.step();
    assert_eq!(h.state_mut().take_comment_pictures(), Vec::new(), "the view moved");
    let again = asked_of_window(&h).expect("asked for again");
    h.step();
    let lines = output(&h);
    photograph(&mut h, again, &lines);
    h.step();
    let got = h.state_mut().take_comment_pictures();
    assert_eq!((got.len(), got[0].0), (1, ticket));
    assert!(red_at(got[0].1.as_ref().expect("a picture"), middle_in_picture(&h, 2000.0)), "cropped where it now is");
}

#[test]
fn a_view_that_never_holds_still_gives_no_picture() {
    let shots = Shots::default();
    let mut h = filming(&shots, BOX);
    let mine = lined(&h, 1, RED, 2000.0);
    give(&mut h, vec![mine]);
    h.run();
    let ticket = h.state_mut().comment_picture("mk_1");
    let mut got = Vec::new();
    for i in 0..60 {
        h.set_size(vec2(1100.0 + (i % 2) as f32 * 50.0, 700.0));
        got.extend(answers(&mut h, 1));
    }
    assert_eq!(got, vec![(ticket, None)]);
}

#[test]
fn a_pin_just_outside_the_view_whose_head_shows_is_photographed() {
    let shots = Shots::default();
    let mut h = filming(&shots, BOX);
    let (zero, up) = (h.state().screen(P2(0.0, 0.0)), h.state().screen(P2(0.0, 1000.0)));
    // Its point 8 below the view's foot.
    let y = f64::from((zero.y - (h.state().view_rect.bottom() + 8.0)) / (zero.y - up.y)) * 1000.0;
    let pin = comment(1, plan_of(&h, "plan"), [4000.0, y, 0.0]);
    give(&mut h, vec![pin]);
    h.run();
    let ticket = h.state_mut().comment_picture("mk_1");
    let got = answers(&mut h, 4);
    assert_eq!(got[0].0, ticket);
    assert!(got[0].1.is_some());
}

#[test]
fn the_3d_views_triad_is_not_in_the_picture() {
    let shots = Shots::default();
    let mut h = filming(&shots, BOX);
    open(&mut h, Sheet::View3D);
    h.run();
    let mine = comment(1, three_d(), [0.0; 3]);
    give(&mut h, vec![mine]);
    h.run();
    assert!(written(&output(&h), "Z") > 0, "the triad's letters");
    h.state_mut().comment_picture("mk_1");
    answers(&mut h, 4);
    assert_eq!(written(&shots.frames.lock().unwrap()[0], "Z"), 0);
}
