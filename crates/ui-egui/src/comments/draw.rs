//! The drawings of comments: the stroke in the person's hand, the place a finished one asks for, and every comment's
//! drawings on its views, clickable along their lines.

use std::sync::Arc;

use serde_json::json;

use bimcraft_core::geom::{MAX_COORD, P2};
use bimcraft_core::model::Id;
use bimcraft_core::view3d::{Camera, P3};
use egui::{Align2, Color32, Event, FontId, PointerButton, Pos2, Rect, Response, Shape, Stroke, TouchPhase, Ui, vec2};

use super::pins::{Scene, shows};
use super::under::{Room, Under, rooms_of, samples};
use super::{CameraAt, Comment, Hand, Item, Kind, Place, PlaceView, State, ViewKey};
use crate::{BimApp, Sheet, Tool};

/// A drawing's width in points, whatever the zoom.
const WIDTH: f32 = 2.5;
/// How much of its colour washes a closed shape.
const WASH: f32 = 0.08;
/// A press that moves less than this, in points, draws nothing.
const TRAVEL: f32 = 4.0;
/// How near a drawing's line a click opens its comment, in points.
const REACH: f32 = 5.0;
/// An arrow's head, and a cloud's arcs across, in points.
const HEAD: f32 = 14.0;
const ARC: f32 = 24.0;
/// A pen line is kept this near what was drawn, in points, and to this many points.
const THIN: f32 = 0.5;
const PEN_POINTS: usize = 2000;
/// How long a finished stroke is still drawn while the page has not given it back, in seconds.
const KEPT: f64 = 0.5;
/// The most points a stroke's plane is looked for at.
const PLANE_PICKS: usize = 30;

/// Where the comments' lines lay on the view when it was last drawn, for the next click to be asked about.
#[derive(Clone, Debug, Default)]
pub(super) struct Lines {
    pass: u64,
    rect: Option<Rect>,
    of: Vec<(String, Line)>,
}

/// A drawing as the pointer meets it: its lines, or its words' box.
#[derive(Clone, Debug)]
enum Line {
    Along(Vec<Pos2>, bool),
    Words(Rect),
}

impl Lines {
    /// The comment whose line `at` is on, the one drawn on top first; `pass` is the one now running.
    fn at(&self, at: Pos2, pass: u64) -> Option<&str> {
        if pass > self.pass + 1 || !self.rect.is_some_and(|r| r.contains(at)) {
            return None;
        }
        let near = |line: &Line| match line {
            Line::Words(words) => words.distance_to_pos(at) <= REACH,
            Line::Along(path, closed) => {
                let last = path.last().zip(path.first()).filter(|_| *closed).map(|(a, b)| (*a, *b));
                path.windows(2).map(|w| (w[0], w[1])).chain(last).any(|(a, b)| distance(at, a, b) <= REACH)
            }
        };
        self.of.iter().rev().find(|(_, line)| near(line)).map(|(id, _)| id.as_str())
    }
}

/// A stroke being drawn: its points in the view's own terms (in 3D, on the plane through the camera's target), so that the
/// view may zoom or move under it.
#[derive(Clone, Debug)]
pub(super) struct Pencil {
    view: ViewKey,
    hand: Hand,
    points: Vec<P3>,
    /// Where the button went down on screen, and the farthest the hand has been from there.
    pressed: Pos2,
    travel: f32,
}

impl Pencil {
    fn begin(view: &ViewKey, hand: Hand, scene: &dyn Scene, at: Pos2) -> Pencil {
        let start = scene.draw_at(at);
        Pencil { view: view.clone(), hand, points: vec![start], pressed: at, travel: 0.0 }
    }

    /// The hand moved to `at`.
    fn to(&mut self, scene: &dyn Scene, at: Pos2) {
        self.travel = self.travel.max(at.distance(self.pressed));
        let point = scene.draw_at(at);
        if self.hand != Hand::Pen {
            self.points.truncate(1);
            self.points.push(point);
        } else if self.points.last().and_then(|p| scene.to_screen(*p)).is_none_or(|p| p.distance(at) >= THIN) {
            self.points.push(point);
            if self.points.len() >= 2 * PEN_POINTS {
                self.thin(scene);
            }
        }
    }

    /// A long pen line thinned as it is drawn, so that it never has to stop growing.
    fn thin(&mut self, scene: &dyn Scene) {
        let (points, screen): (Vec<P3>, Vec<Pos2>) =
            self.points.iter().filter_map(|p| scene.to_screen(*p).filter(|s| s.is_finite()).map(|s| (*p, s))).unzip();
        let mut tolerance = THIN;
        let mut kept = keeps(&screen, tolerance);
        while kept.iter().filter(|k| **k).count() > PEN_POINTS {
            tolerance *= 2.0;
            kept = keeps(&screen, tolerance);
        }
        self.points = points.into_iter().zip(kept).filter(|(_, kept)| *kept).map(|(p, _)| p).collect();
    }

    /// Its points on screen as they are held: Shift keeps a line and an arrow level or upright, and a box, an ellipse and a
    /// cloud square, within `rect`.
    fn on_screen(&self, scene: &dyn Scene, shift: bool, rect: Rect) -> Vec<Pos2> {
        let mut points: Vec<Pos2> = self.points.iter().filter_map(|p| scene.to_screen(*p)).collect();
        if let (true, [a, b]) = (shift, points.as_mut_slice()) {
            let d = *b - *a;
            match self.hand {
                Hand::Line | Hand::Arrow if d.x.abs() > d.y.abs() => b.y = a.y,
                Hand::Line | Hand::Arrow => b.x = a.x,
                Hand::Box | Hand::Ellipse | Hand::Cloud => {
                    let room = |from: f32, lo: f32, hi: f32, way: f32| if way < 0.0 { from - lo } else { hi - from };
                    let side =
                        d.x.abs().max(d.y.abs()).min(room(a.x, rect.min.x, rect.max.x, d.x)).min(room(a.y, rect.min.y, rect.max.y, d.y));
                    *b = *a + vec2(side.copysign(d.x), side.copysign(d.y));
                }
                _ => {}
            }
        }
        points
    }
}

impl Hand {
    /// The tool that makes drawings of `shape`; none for a shape this version does not draw.
    fn of(shape: &str) -> Option<Hand> {
        [Hand::Pen, Hand::Line, Hand::Arrow, Hand::Box, Hand::Ellipse, Hand::Cloud, Hand::Text].into_iter().find(|h| h.name() == shape)
    }
}

/// The camera a place keeps, from the 3D view's.
pub(super) fn camera_at(c: Camera) -> CameraAt {
    CameraAt {
        azimuth: c.azimuth,
        elevation: c.elevation,
        target: c.target.map(f64::round),
        span: f64::from(c.width) / c.scale,
        lens: c.lens,
    }
}

/// Right and up on screen, in the view's own terms: a 3D drawing's by the camera it was made through, a flat view's as it
/// lies.
fn axes(scene: &dyn Scene, camera: Option<CameraAt>, rect: Rect) -> (P3, P3) {
    if let Some(c) = camera {
        let (_, right, up) = Camera {
            azimuth: c.azimuth,
            elevation: c.elevation,
            scale: 1.0,
            target: c.target,
            width: 1,
            height: 1,
            lens: None,
            shift: [0.0; 2],
            clip: None,
        }
        .axes();
        return (right, up);
    }
    let from = scene.draw_at(rect.center());
    let along = |by: egui::Vec2| {
        let to = scene.draw_at(rect.center() + by);
        let d: P3 = std::array::from_fn(|i| to[i] - from[i]);
        let long = d.iter().map(|v| v * v).sum::<f64>().sqrt().max(1e-12);
        d.map(|v| v / long)
    };
    (along(vec2(100.0, 0.0)), along(vec2(0.0, -100.0)))
}

/// A drawing's outline in the view's own terms: a pen line's points, a line's ends, a box's and a cloud's four corners, an
/// ellipse's round, text's point. None for one with too few points.
fn outline(hand: Hand, points: &[P3], (right, up): (P3, P3)) -> Vec<P3> {
    let (a, c) = match (hand, points) {
        (Hand::Pen, _) => return points.to_vec(),
        (Hand::Text, [p, ..]) => return vec![*p],
        (Hand::Line | Hand::Arrow, [a, b, ..]) => return vec![*a, *b],
        (Hand::Box | Hand::Ellipse | Hand::Cloud, [a, c, ..]) => (*a, *c),
        _ => return Vec::new(),
    };
    let across = |axis: P3| (0..3).map(|i| (c[i] - a[i]) * axis[i]).sum::<f64>();
    let (w, h) = (across(right), across(up));
    let at = |x: f64, y: f64| -> P3 { std::array::from_fn(|i| a[i] + right[i] * x + up[i] * y) };
    if hand == Hand::Ellipse {
        return (0..64)
            .map(|k| {
                let (sin, cos) = (f64::from(k) / 64.0 * std::f64::consts::TAU).sin_cos();
                at(w / 2.0 * (1.0 + cos), h / 2.0 * (1.0 + sin))
            })
            .collect();
    }
    vec![a, at(w, 0.0), c, at(0.0, h)]
}

/// An item's points in the view's own terms; `z` is what a flat view's have none of.
fn item_points(item: &Item, three_d: bool, z: f64) -> Vec<P3> {
    let point = |p: &Vec<f64>| match p.as_slice() {
        [x, y, z] => Some([*x, *y, *z]),
        [x, y] if !three_d => Some([*x, *y, z]),
        _ => None,
    };
    item.points.iter().filter_map(point).collect()
}

/// The line through `points` with its corners rounded, each by no more than 6 points: smooth where they are close, and
/// true to them where they are far apart.
fn smooth(points: &[Pos2]) -> Vec<Pos2> {
    let mut out: Vec<Pos2> = points.first().copied().into_iter().collect();
    for w in points.windows(3) {
        let (a, corner, b) = (w[0], w[1], w[2]);
        // A corner between points this close is smooth as it is.
        if a.distance_sq(corner) < 4.0 && corner.distance_sq(b) < 4.0 {
            out.push(corner);
            continue;
        }
        let toward = |p: Pos2| corner + (p - corner) * (6.0 / corner.distance(p).max(1e-6)).min(0.5);
        let (from, to) = (toward(a), toward(b));
        out.extend((0..=4).map(|k| {
            let t = k as f32 / 4.0;
            from.lerp(corner, t).lerp(corner.lerp(to, t), t)
        }));
    }
    out.extend(points.last().copied().filter(|_| points.len() > 1));
    out
}

/// `points` without those within `tolerance` of the line through their neighbours that stay.
fn simplify(points: &[Pos2], tolerance: f32) -> Vec<Pos2> {
    points.iter().zip(keeps(points, tolerance)).filter(|(_, keep)| *keep).map(|(p, _)| *p).collect()
}

/// Which of `points` [`simplify`] keeps.
fn keeps(points: &[Pos2], tolerance: f32) -> Vec<bool> {
    let mut keep = vec![false; points.len()];
    let mut spans = vec![(0, points.len().saturating_sub(1))];
    while let Some((from, to)) = spans.pop() {
        let (Some(&a), Some(&b)) = (points.get(from), points.get(to)) else { continue };
        (keep[from], keep[to]) = (true, true);
        let farthest = (from + 1..to).map(|i| (i, distance(points[i], a, b))).max_by(|x, y| x.1.total_cmp(&y.1));
        if let Some((i, far)) = farthest
            && far > tolerance
        {
            spans.extend([(from, i), (i, to)]);
        }
    }
    keep
}

/// The line through `points` of a view as it shows, in as many pieces as what of it has no place on screen (behind a 3D
/// view's eye) splits it into.
fn pieces(scene: &dyn Scene, points: &[P3]) -> Vec<Vec<Pos2>> {
    let shown: Vec<Option<Pos2>> = points.iter().map(|p| scene.to_screen(*p).filter(|s| s.is_finite())).collect();
    shown.split(Option::is_none).map(|run| run.iter().flatten().copied().collect()).filter(|run: &Vec<Pos2>| !run.is_empty()).collect()
}

/// How far `p` is from the segment from `a` to `b`.
fn distance(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let along = b - a;
    let t = ((p - a).dot(along) / along.length_sq().max(1e-6)).clamp(0.0, 1.0);
    p.distance(a + along * t)
}

/// The part of the segment from `a` to `b` that lies in `rect`, as fractions of it.
fn within(a: Pos2, b: Pos2, rect: Rect) -> Option<(f32, f32)> {
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for (from, d, min, max) in [(a.x, b.x - a.x, rect.min.x, rect.max.x), (a.y, b.y - a.y, rect.min.y, rect.max.y)] {
        if d.abs() < 1e-6 {
            if from < min || from > max {
                return None;
            }
            continue;
        }
        let (t0, t1) = ((min - from) / d, (max - from) / d);
        (lo, hi) = (lo.max(t0.min(t1)), hi.min(t0.max(t1)));
    }
    (lo <= hi).then_some((lo, hi))
}

/// A cloud round the four `corners`: arcs of a steady size bulging outward, only where `rect` shows them. Each arc with the
/// chord it stands on is also given, for the wash.
fn cloud(corners: &[Pos2], rect: Rect) -> (Vec<Pos2>, Vec<Vec<Pos2>>) {
    let middle = corners.iter().fold(vec2(0.0, 0.0), |sum, p| sum + p.to_vec2() / corners.len() as f32).to_pos2();
    let (mut round, mut arcs) = (Vec::new(), Vec::new());
    for (i, &a) in corners.iter().enumerate() {
        let b = corners[(i + 1) % corners.len()];
        round.push(a);
        let long = a.distance(b);
        let Some((lo, hi)) = within(a, b, rect.expand(ARC * 2.0)) else { continue };
        let count = (long / ARC).round().max(2.0);
        if !count.is_finite() || long < 1e-3 {
            continue;
        }
        let chord = long / count;
        let along = (b - a) / long;
        let mut out = vec2(along.y, -along.x);
        if out.dot(a.lerp(b, 0.5) - middle) < 0.0 {
            out = -out;
        }
        // A radius of 0.56 of the chord: the arc turns 63 degrees each way from its middle.
        let radius = chord * 0.56;
        let half = (chord / 2.0 / radius).asin();
        let (first, last) = ((lo * count).floor() as usize, (hi * count).ceil() as usize);
        for k in first..last.min(first.saturating_add(1000)) {
            let start = a + along * (chord * k as f32);
            let centre = start + along * (chord / 2.0) - out * (radius * half.cos());
            let arc: Vec<Pos2> = (0..=8)
                .map(|s| {
                    let angle = half * (s as f32 / 4.0 - 1.0);
                    centre + out * (radius * angle.cos()) + along * (radius * angle.sin())
                })
                .collect();
            round.extend(arc.iter().copied());
            arcs.push(arc);
        }
    }
    (round, arcs)
}

/// Paints the drawing `hand` made, its outline on screen `path`, in `ink`.
fn paint(painter: &egui::Painter, hand: Hand, path: &[Pos2], text: Option<&str>, ink: Color32) {
    let stroke = Stroke::new(WIDTH, ink);
    let wash = ink.gamma_multiply(WASH);
    match (hand, path) {
        (Hand::Pen, [_, _, ..]) => {
            painter.add(Shape::line(smooth(path), stroke));
        }
        (Hand::Line, [_, _]) => {
            painter.add(Shape::line(path.to_vec(), stroke));
        }
        (Hand::Arrow, &[a, b]) => {
            painter.add(Shape::line(vec![a, b], stroke));
            let back = (a - b).normalized();
            let barb = |turn: f32| b + egui::emath::Rot2::from_angle(turn) * back * HEAD;
            painter.add(Shape::line(vec![barb(0.5), b, barb(-0.5)], stroke));
        }
        (Hand::Box | Hand::Ellipse, [_, _, _, ..]) => {
            painter.add(Shape::convex_polygon(path.to_vec(), wash, Stroke::NONE));
            painter.add(Shape::closed_line(path.to_vec(), stroke));
        }
        (Hand::Cloud, [_, _, _, _]) => {
            let (round, arcs) = cloud(path, painter.clip_rect());
            painter.add(Shape::convex_polygon(path.to_vec(), wash, Stroke::NONE));
            painter.extend(arcs.into_iter().map(|arc| Shape::convex_polygon(arc, wash, Stroke::NONE)));
            painter.add(Shape::closed_line(round, stroke));
        }
        (Hand::Text, &[at]) => {
            let Some(text) = text.filter(|t| !t.is_empty()) else { return };
            let font = FontId::proportional(17.0);
            let white = painter.layout_no_wrap(text.to_string(), font.clone(), Color32::WHITE.gamma_multiply(f32::from(ink.a()) / 255.0));
            let corner = Align2::LEFT_BOTTOM.anchor_size(at, white.size()).min;
            // A white edge keeps it off what is drawn under it.
            for i in 0..8 {
                let by = egui::Vec2::angled(i as f32 * std::f32::consts::FRAC_PI_4) * 1.5;
                painter.galley(corner + by, white.clone(), Color32::WHITE);
            }
            painter.galley(corner, painter.layout_no_wrap(text.to_string(), font, ink), ink);
        }
        _ => {}
    }
}

/// A drawing as the pointer meets it.
fn line_of(painter: &egui::Painter, hand: Hand, path: &[Pos2], text: Option<&str>) -> Line {
    if let (Hand::Text, &[at]) = (hand, path) {
        let galley = painter.layout_no_wrap(text.unwrap_or_default().to_string(), FontId::proportional(17.0), Color32::WHITE);
        return Line::Words(Align2::LEFT_BOTTOM.anchor_size(at, galley.size()));
    }
    Line::Along(path.to_vec(), matches!(hand, Hand::Box | Hand::Ellipse | Hand::Cloud))
}

impl BimApp {
    /// The hand on a view with a drawing tool: a press begins a stroke, which follows the pointer and ends at its release;
    /// with the text tool a click places one. It is read from the events, so that nothing of a fast one is lost.
    pub(super) fn comment_strokes(&mut self, ui: &Ui, response: &Response, view: &ViewKey, scene: &dyn Scene) {
        // Two fingers move the view: nothing is drawn from the second one down until every one is up.
        let (several, any) = ui.input(|i| (i.multi_touch().is_some(), i.any_touches()));
        let second =
            ui.input(|i| i.events.iter().any(|e| matches!(e, Event::Touch { phase: TouchPhase::Start, .. }) && self.comments.touching));
        self.comments.pinched = several || second || (self.comments.pinched && any);
        self.comments.touching = any;
        let Some(hand) = self.comments.tool.filter(|h| *h != Hand::Pin) else { return };
        let rect = response.rect;
        let inside = |p: Pos2| p.clamp(rect.min, rect.max);
        if self.comments.pinched {
            self.comments.pencil = None;
            return;
        }
        if hand == Hand::Text {
            if let Some(at) = response.clicked().then(|| response.interact_pointer_pos()).flatten() {
                let pencil = Pencil::begin(view, hand, scene, at);
                self.comment_drawn(ui, rect, scene, &pencil, false);
            }
            return;
        }
        let mut pencil = self.comments.pencil.take().filter(|p| p.view == *view);
        let (events, mut shift, down) = ui.input(|i| (i.events.clone(), i.modifiers.shift, i.pointer.primary_down()));
        // The press is the view's: not a pin's, a button's or a window's over it. A press and its release in one frame are never
        // held on the view, yet are its own where the pointer is on it.
        let at_once = |pressed: bool| {
            events.iter().any(|e| matches!(e, Event::PointerButton { button: PointerButton::Primary, pressed: p, .. } if *p == pressed))
        };
        let mine = response.is_pointer_button_down_on()
            || response.clicked()
            || response.drag_stopped_by(PointerButton::Primary)
            || (at_once(true) && at_once(false) && response.contains_pointer());
        let mut done = Vec::new();
        for event in &events {
            match *event {
                // A press with a stroke still in hand means its release was lost: the new one is the stroke.
                Event::PointerButton { pos, button: PointerButton::Primary, pressed: true, .. }
                    if mine && rect.contains(pos) && !self.canvas.controls.over(pos) =>
                {
                    pencil = Some(Pencil::begin(view, hand, scene, pos));
                }
                Event::PointerMoved(pos) => {
                    if let Some(p) = &mut pencil {
                        p.to(scene, inside(pos));
                    }
                }
                Event::PointerButton { pos, button: PointerButton::Primary, pressed: false, modifiers } => {
                    if let Some(mut p) = pencil.take() {
                        p.to(scene, inside(pos));
                        shift = modifiers.shift;
                        done.push(p);
                    }
                }
                Event::Touch { phase: TouchPhase::Cancel, .. } | Event::WindowFocused(false) => pencil = None,
                _ => {}
            }
        }
        // A release that never came.
        if !down {
            done.extend(pencil.take());
        }
        self.comments.pencil = pencil;
        for p in done {
            self.comment_drawn(ui, rect, scene, &p, shift);
        }
    }

    /// A finished stroke: the place it asks the page for, kept on show until the page gives it back.
    fn comment_drawn(&mut self, ui: &Ui, rect: Rect, scene: &dyn Scene, pencil: &Pencil, shift: bool) {
        let (hand, view) = (pencil.hand, &pencil.view);
        if hand != Hand::Text && pencil.travel < TRAVEL {
            return;
        }
        let mut drawn = pencil.on_screen(scene, shift, rect);
        if hand == Hand::Pen {
            let mut tolerance = THIN;
            drawn = simplify(&drawn, tolerance);
            while drawn.len() > PEN_POINTS {
                tolerance *= 2.0;
                drawn = simplify(&drawn, tolerance);
            }
        }
        if hand != Hand::Pen && matches!(drawn.as_slice(), &[a, b] if a.distance(b) < TRAVEL) {
            return;
        }
        // In 3D the drawing lies on one plane: through the first point of the model it meets, facing the camera.
        let closed = matches!(hand, Hand::Box | Hand::Ellipse | Hand::Cloud);
        let three_d = view.kind == Kind::ThreeD;
        // Looked for along what was drawn, in the order it was, not only at the points it keeps.
        let origin = three_d.then(|| {
            let path = match drawn.as_slice() {
                &[a, b] if closed => vec![a, egui::pos2(b.x, a.y), b, egui::pos2(a.x, b.y), a, b],
                _ => pencil.on_screen(scene, shift, rect),
            };
            samples(&path, PLANE_PICKS).into_iter().chain(path.last().copied()).find_map(|p| scene.to_view(p))
        });
        let origin = origin.flatten();
        let lay = |at: Pos2| {
            let p = match origin {
                Some(origin) => scene.on_plane(at, origin),
                None => Some(scene.draw_at(at)),
            };
            p.map(|p| p.map(|v| (v * 10.0).round() / 10.0))
        };
        let points: Vec<P3> = drawn.iter().filter_map(|p| lay(*p)).collect();
        let at = match drawn.as_slice() {
            &[a, b] if closed => lay(egui::pos2(a.x.max(b.x), a.y.min(b.y))),
            _ => points.first().copied(),
        };
        let sound = |p: &P3| p.iter().all(|v| v.is_finite() && v.abs() <= MAX_COORD);
        let Some(mut at) = at.filter(|at| sound(at) && points.iter().all(sound)) else { return };
        if !three_d {
            at[2] = self.plan_level().and_then(|l| self.session.model.level(l)).map_or(0.0, |l| l.elevation);
        }
        let camera = self.orbit.camera.filter(|_| three_d).map(camera_at);
        let path: Vec<Pos2> = outline(hand, &points, axes(scene, camera, rect)).iter().filter_map(|p| scene.to_screen(*p)).collect();
        if path.is_empty() {
            return;
        }
        let model = Arc::clone(&self.session.model);
        let rooms = self.comment_rooms();
        let under = Under { model: &model, view, scene, rooms: &rooms };
        let on = under.on(hand, &path);
        let guid = match hand {
            Hand::Line | Hand::Arrow => on.iter().find(|o| o.how == "from").and_then(|o| o.guid.clone()),
            // On a sheet, the view placed there, wherever on the paper the number stands.
            _ if view.kind == Kind::Sheet => on.first().and_then(|o| o.guid.clone()),
            _ => scene.to_screen(at).and_then(|p| under.thing(p)).and_then(|id| self.placed_guid(id)),
        };
        let item = Item {
            shape: hand.name().into(),
            points: points.iter().map(|p| p[..if three_d { 3 } else { 2 }].to_vec()).collect(),
            text: (hand == Hand::Text).then(String::new),
            camera: None,
        };
        let place = Place { view: PlaceView::of(view), at, guid, on, camera, items: vec![item] };
        let zoom = ui.ctx().zoom_factor();
        let bounds = Rect::from_points(&path);
        let screen = [bounds.min.x, bounds.min.y, bounds.width(), bounds.height()].map(|v| v * zoom);
        self.comments.asks.push(json!({"placed": place, "screen": screen}));
        let kept = Comment { id: String::new(), number: None, colour: self.comments.colour, state: State::Open, place };
        self.comments.kept = Some((kept, ui.input(|i| i.time) + KEPT));
    }

    /// The GUID a place keeps of element `id`: on a sheet, of the view placed there.
    fn placed_guid(&self, id: Id) -> Option<String> {
        let m = &self.session.model;
        let id = match m.elements.get(id) {
            Some(bimcraft_core::model::Element::Viewport(v)) => m.elements.id(v.view)?,
            _ => id,
        };
        m.elements.guid(id).map(|g| g.to_string())
    }

    /// The rooms of the plan on screen, found once for a model however many strokes are drawn on it.
    fn comment_rooms(&mut self) -> Arc<Vec<Room>> {
        let Some((level, plan)) = self.comment_level() else { return Arc::default() };
        let model = Arc::as_ptr(&self.session.model);
        if let Some((of, key, rooms)) = &self.comments.rooms
            && of.as_ptr() == model
            && *key == plan
        {
            return Arc::clone(rooms);
        }
        let rooms = Arc::new(rooms_of(&self.session.model, level, plan));
        self.comments.rooms = Some((Arc::downgrade(&self.session.model), plan, Arc::clone(&rooms)));
        rooms
    }

    /// The level and the key of the plan on screen.
    fn comment_level(&self) -> Option<(Id, Id)> {
        let key = match self.sheet {
            Sheet::Plan(key) | Sheet::Ceiling(key) => key,
            _ => return None,
        };
        Some((self.plan_level()?, key))
    }

    /// The comment a click at `at` opens by its drawing's line: with the pin in hand, or with none and the editor's Modify.
    /// A line is no widget, so the wheel, a pinch, a drag and every other tool's click pass as ever.
    pub(crate) fn comment_on_line(&self, at: Pos2, pass: u64) -> Option<&str> {
        let takes = match self.comments.tool {
            Some(hand) => hand == Hand::Pin,
            // Modify, and none of the modes that take clicks while the tool reads so.
            None => self.tool == Tool::Modify && !self.click_spoken_for(),
        };
        if !takes || self.passive || self.canvas.controls.pressed() {
            return None;
        }
        self.comments.lines.at(at, pass)
    }

    /// Whether something other than picking waits for the next click: a tool for its elements, Edit Dimension References,
    /// a sketch, a pick a dialog asked for (a work plane, coordinates, a pattern's lines, an export's region), or a note
    /// being written, which a click outside finishes.
    fn click_spoken_for(&self) -> bool {
        self.flow.pending.is_some()
            || self.dimension_refs_edit.is_some()
            || self.sketch.is_some()
            || self.note_edit.is_some()
            || self.work_plane_picking().is_some()
            || self.coordinates_dialog.as_ref().is_some_and(|d| d.picking())
            || self.fill_patterns_dialog.as_ref().is_some_and(|d| d.picking.is_some())
            || self.export_dialog.as_ref().is_some_and(|d| d.picking)
    }

    /// Every comment's drawings on a view, the draft's and the stroke in hand over them.
    pub(super) fn comment_drawings(&mut self, ui: &Ui, response: &Response, view: &ViewKey, scene: &dyn Scene) {
        let rect = response.rect;
        let painter = ui.painter_at(rect);
        let now = ui.input(|i| i.time);
        if self.comments.kept.as_ref().is_some_and(|(_, until)| now >= *until) {
            self.comments.kept = None;
        }
        if let Some((_, until)) = &self.comments.kept {
            ui.ctx().request_repaint_after(web_time::Duration::from_secs_f64((until - now).max(0.0)));
        }
        // Being photographed, its comment is drawn alone, at full strength.
        let pictured = self.pictured();
        let chosen = self.comments.chosen.as_deref();
        let is_chosen = |c: &Comment| chosen == Some(c.id.as_str());
        let mut shown: Vec<&Comment> =
            self.comments.list.iter().chain(self.comments.kept.iter().map(|(c, _)| c)).filter(|c| shows(view, c)).collect();
        shown.retain(|c| pictured.is_none_or(|id| c.id == id));
        // The chosen one over the others, the draft over all.
        shown.sort_by_key(|c| (c.number.is_none(), is_chosen(c)));
        let units = self.session.model.units;
        let length = |points: &[P3]| {
            let flat = !matches!(view.kind, Kind::ThreeD | Kind::Sheet);
            match points {
                [a, b] if flat => Some(units.with_unit(P2(a[0], a[1]).dist(P2(b[0], b[1])))),
                _ => None,
            }
        };
        let say = |path: &[Pos2], words: Option<String>| {
            if let (&[a, b], Some(words)) = (path, words) {
                crate::canvas::tag(&painter, a.lerp(b, 0.5) - vec2(0.0, 8.0), Align2::CENTER_BOTTOM, words);
            }
        };
        let mut hit = Vec::new();
        let mut drawn: Option<Rect> = None;
        for comment in shown {
            let ink = Color32::from_rgb(comment.colour[0], comment.colour[1], comment.colour[2]);
            let ink = match () {
                _ if pictured.is_some() || comment.number.is_none() || is_chosen(comment) => ink,
                _ if comment.state == State::Ready => ink.gamma_multiply(0.2),
                _ if chosen.is_some() => ink.gamma_multiply(0.35),
                _ => ink,
            };
            let place = &comment.place;
            for item in &place.items {
                let Some(hand) = Hand::of(&item.shape) else { continue };
                let points = item_points(item, view.kind == Kind::ThreeD, place.at[2]);
                // A 3D drawing is laid out by the camera it was made through.
                let outline = outline(hand, &points, axes(scene, item.camera.or(place.camera), rect));
                let runs = pieces(scene, &outline);
                // A line keeps both its ends and a box its corners, or is not drawn; a pen line is drawn where it can be.
                if hand != Hand::Pen && runs.iter().map(Vec::len).sum::<usize>() != outline.len() {
                    continue;
                }
                let text = item.text.as_deref();
                for path in &runs {
                    if hand != Hand::Text && !Rect::from_points(path).expand(ARC).intersects(rect) {
                        continue;
                    }
                    paint(&painter, hand, path, text, ink);
                    if pictured.is_some() {
                        let took = match line_of(&painter, hand, path, text) {
                            Line::Words(words) => words,
                            Line::Along(points, _) => Rect::from_points(&points),
                        };
                        drawn = Some(drawn.map_or(took, |d| d.union(took)));
                    }
                    if comment.number.is_none() {
                        if matches!(hand, Hand::Line | Hand::Arrow) {
                            say(path, length(&points));
                        }
                    } else {
                        hit.push((comment.id.clone(), line_of(&painter, hand, path, text)));
                    }
                }
            }
        }
        let pencil = self.comments.pencil.as_ref().filter(|_| pictured.is_none());
        if let Some(pencil) = pencil.filter(|p| p.view == *view && !self.passive && p.travel >= TRAVEL) {
            let shift = ui.input(|i| i.modifiers.shift);
            let drawn = pencil.on_screen(scene, shift, rect);
            let points: Vec<P3> = drawn.iter().map(|p| scene.draw_at(*p)).collect();
            let camera = self.orbit.camera.filter(|_| view.kind == Kind::ThreeD).map(camera_at);
            let runs = pieces(scene, &outline(pencil.hand, &points, axes(scene, camera, rect)));
            let [r, g, b] = self.comments.colour;
            for path in &runs {
                paint(&painter, pencil.hand, path, None, Color32::from_rgb(r, g, b));
                if matches!(pencil.hand, Hand::Line | Hand::Arrow) {
                    say(path, length(&points));
                }
            }
        }
        if !self.passive {
            self.comments.lines = Lines { pass: ui.ctx().cumulative_pass_nr(), rect: Some(rect), of: hit };
        }
        if let Some(drawn) = drawn {
            self.frame_picture(ui.ctx(), rect, drawn);
        }
    }
}
