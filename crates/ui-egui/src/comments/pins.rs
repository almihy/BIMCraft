//! What every view draws of the comments: their pins, each with its state, the draft's dot, and with the pin in hand the
//! click that says where the next one goes. Their drawings are `draw.rs`'s.

use std::collections::HashMap;
use std::sync::Arc;

use serde_json::json;

use bimcraft_core::geom::P2;
use bimcraft_core::model::Id;
use bimcraft_core::prim::Prim;
use bimcraft_core::render::{Drawing, View};
use bimcraft_core::view3d::P3;
use egui::{Align2, Color32, CursorIcon, FontId, Pos2, Rect, Response, Sense, Shape, Stroke, Ui, WidgetInfo, WidgetType, vec2};

use super::draw::camera_at;
use super::under;
use super::{Comment, Hand, Kind, On, Place, PlaceView, State, ViewKey};
use crate::style::pal;
use crate::{BimApp, Sheet};

/// A pin's radius, and how far its middle stands over the point it marks, in points.
pub(super) const RADIUS: f32 = 11.0;
const RISE: f32 = 17.0;
/// The radius of the mark of its state, at its upper right.
const BADGE: f32 = 5.5;
const READY: Color32 = Color32::from_rgb(34, 139, 87);
const QUESTION: Color32 = Color32::from_rgb(217, 119, 6);

/// What a view shows, as comments need it. Screen points are egui's.
pub(crate) trait Scene {
    /// Where a place's point shows; none when it does not.
    fn to_screen(&self, at: P3) -> Option<Pos2>;
    /// The point of the view's own terms at a point of the screen; none where there is nothing to place on.
    fn to_view(&self, at: Pos2) -> Option<P3>;
    /// The elements at a point of the screen, the one picked first.
    fn under_all(&self, at: Pos2) -> Vec<Id>;
    /// The element at a point of the screen.
    fn under(&self, at: Pos2) -> Option<Id> {
        self.under_all(at).first().copied()
    }
    /// The point of the view's own terms a drawing takes at a point of the screen, wherever it is: in 3D, on the plane
    /// through the camera's target.
    fn draw_at(&self, at: Pos2) -> P3;
    /// The point at a point of the screen on the plane through `origin` facing the camera; a flat view has one plane.
    fn on_plane(&self, at: Pos2, origin: P3) -> Option<P3> {
        let _ = origin;
        Some(self.draw_at(at))
    }
    /// What the view's drawing holds in the box from `a` to `b` on screen: wholly inside, or with `crossing` any of it. None
    /// for a view with no drawing to box.
    fn in_box(&self, a: Pos2, b: Pos2, crossing: bool) -> Option<Vec<Id>> {
        let _ = (a, b, crossing);
        None
    }
    /// How many primitives the view's drawing holds, which is what a look under it costs.
    fn size(&self) -> usize {
        0
    }
    /// Those of `of` that the view's drawing has lines or fills of.
    fn runs(&self, of: &[Id]) -> Runs {
        let _ = of;
        Runs::new()
    }
}

/// The lines and fills of elements as a drawing has them on screen: each a run of points, and whether it closes.
pub(crate) type Runs = HashMap<Id, Vec<(Vec<Pos2>, bool)>>;

/// The runs of `of` in drawing `d`, placed on screen with its own pixel (0, 0) at `origin` and each `k` points.
pub(crate) fn runs_of(d: &Drawing, of: &[Id], origin: Pos2, k: f32) -> Runs {
    let mut runs: Runs = of.iter().map(|id| (*id, Vec::new())).collect();
    let on_screen = |pts: &[(f32, f32)]| pts.iter().map(|&(x, y)| origin + vec2(x, y) * k).collect::<Vec<_>>();
    for (prim, owner) in d.prims.iter().zip(&d.owners) {
        let Some(found) = owner.and_then(|id| runs.get_mut(&id)) else { continue };
        match prim {
            Prim::Fill { rings, .. } => found.extend(rings.iter().map(|r| (on_screen(r), true))),
            Prim::Line { pts, closed, .. } => found.push((on_screen(pts), *closed)),
            Prim::Image { at, width, height, .. } => found.push((on_screen(&Prim::corners(*at, *width, *height)), true)),
        }
    }
    runs.retain(|_, found| !found.is_empty());
    runs
}

/// What a flat view's drawing holds in a box of the screen.
pub(crate) type Boxed<'a> = Box<dyn Fn(Pos2, Pos2, bool) -> Vec<Id> + 'a>;

/// A flat view: a plan, a section, an elevation or a sheet, with its upper left at `origin`.
pub(crate) struct Flat<'a, F: Fn(Pos2) -> Vec<Id>> {
    pub view: View,
    pub origin: Pos2,
    /// A plan's level's height; else 0.
    pub z: f64,
    pub under: F,
    pub boxed: Option<Boxed<'a>>,
    /// The drawing, and where it lies on screen.
    pub drawn: Option<(Arc<Drawing>, Pos2, f32)>,
}

/// What a section's or a sheet's drawing leaves its view to do: the comments over it, then whether to draw the navigation bar.
pub(crate) type Seen<F> = (Flat<'static, F>, bool);

impl<F: Fn(Pos2) -> Vec<Id>> Scene for Flat<'_, F> {
    fn to_screen(&self, at: P3) -> Option<Pos2> {
        let (x, y) = self.view.px(P2(at[0], at[1]));
        Some(self.origin + vec2(x, y))
    }

    fn to_view(&self, at: Pos2) -> Option<P3> {
        Some(self.draw_at(at))
    }

    fn under_all(&self, at: Pos2) -> Vec<Id> {
        (self.under)(at)
    }

    fn draw_at(&self, at: Pos2) -> P3 {
        let P2(x, y) = self.view.mm((at.x - self.origin.x, at.y - self.origin.y));
        [x, y, self.z]
    }

    fn in_box(&self, a: Pos2, b: Pos2, crossing: bool) -> Option<Vec<Id>> {
        self.boxed.as_ref().map(|boxed| boxed(a, b, crossing))
    }

    fn size(&self) -> usize {
        self.drawn.as_ref().map_or(0, |(d, ..)| d.prims.len())
    }

    fn runs(&self, of: &[Id]) -> Runs {
        self.drawn.as_ref().map(|(d, origin, k)| runs_of(d, of, *origin, *k)).unwrap_or_default()
    }
}

/// Whether the view `key` names shows the comment: every 3D view shows a 3D one, and a plan's bare pin, which is a point of
/// the model.
pub(super) fn shows(key: &ViewKey, comment: &Comment) -> bool {
    let place = &comment.place;
    if key.kind != Kind::ThreeD {
        return place.view.is(key);
    }
    match place.view.kind {
        Kind::ThreeD => true,
        Kind::Plan | Kind::Ceiling => comment.number.is_some() && place.items.is_empty(),
        _ => false,
    }
}

impl BimApp {
    /// The comments over a view, which every view calls once, after it has drawn: the drawings and pins of those on it, and
    /// with a tool in hand what the hand does there. `response` is the view's own.
    pub(crate) fn comments_over(&mut self, ui: &Ui, response: &Response, view: &ViewKey, scene: &dyn Scene) {
        let rect = response.rect;
        if !self.passive {
            self.bring_on_screen(ui, rect, view, scene);
        }
        // Decided before the view acted ([`BimApp::view_hand`]), for the view that has the hand.
        let pass = ui.ctx().cumulative_pass_nr();
        let clicked = response.clicked().then(|| response.interact_pointer_pos()).flatten();
        let opened = if self.passive { None } else { self.comments.click.take() };
        let on_line = response.hovered() && ui.ctx().pointer_hover_pos().is_some_and(|at| self.comment_on_line(at, pass).is_some());
        if let Some(hand) = self.comments.tool.filter(|_| !self.passive) {
            if response.hovered() {
                ui.ctx().set_cursor_icon(if hand == Hand::Text { CursorIcon::Text } else { CursorIcon::Crosshair });
            }
            self.comment_strokes(ui, response, view, scene);
            if hand == Hand::Pin
                && opened.is_none()
                && let Some(pos) = clicked
                && let Some(at) = scene.to_view(pos)
            {
                self.comment_placed(ui, view, pos, at, scene);
            }
        }
        self.comments.asks.extend(opened.map(|id| json!({"open": id})));
        if on_line {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        self.comment_drawings(ui, response, view, scene);
        self.comment_pins(ui, rect, view, scene);
    }

    /// The comment being shown, where its view's camera did not put it: a view that does not have it on screen moves to it.
    fn bring_on_screen(&mut self, ui: &Ui, rect: Rect, view: &ViewKey, scene: &dyn Scene) {
        let Some(comment) = self.comments.show.take() else { return };
        let at = comment.place.at;
        if !shows(view, &comment) || scene.to_screen(at).is_some_and(|p| rect.contains(p)) {
            return;
        }
        let [x, y, _] = at;
        if view.kind == Kind::ThreeD {
            if let Some(camera) = &mut self.orbit.camera {
                camera.target = at;
            }
        } else if let Sheet::Plan(id) | Sheet::Ceiling(id) | Sheet::Section(id) | Sheet::Paper(id) = self.sheet
            && let Some(v) = self.canvas.view(id)
        {
            self.canvas.set_view(id, x, y, v.scale);
        }
        ui.ctx().request_repaint();
    }

    /// A click at `pos` in comment mode, on the point `at` of the view and the element `on` there.
    fn comment_placed(&mut self, ui: &Ui, view: &ViewKey, pos: Pos2, at: P3, scene: &dyn Scene) {
        // Named as a drawing names it: on a sheet, the view placed there. An element of a link is the linked file's, and the
        // comment then stands at the point.
        let model = &self.session.model;
        let on: Vec<On> = scene.under(pos).and_then(|id| under::one(model, view.kind, id)).into_iter().collect();
        let camera = self.orbit.camera.filter(|_| view.kind == Kind::ThreeD).map(camera_at);
        let place = Place { view: PlaceView::of(view), at, guid: on.first().and_then(|o| o.guid.clone()), on, camera, items: Vec::new() };
        let zoom = ui.ctx().zoom_factor();
        self.comments.asks.push(json!({"placed": place, "screen": [pos.x * zoom, pos.y * zoom, 0.0, 0.0]}));
    }

    fn comment_pins(&mut self, ui: &Ui, rect: Rect, view: &ViewKey, scene: &dyn Scene) {
        let painter = ui.painter_at(rect);
        // Being photographed, its pin alone, as none is open.
        let pictured = self.pictured();
        let chosen_id = self.comments.chosen.as_deref().filter(|_| pictured.is_none());
        let mut shown: Vec<(&Comment, Pos2, bool)> = self
            .comments
            .list
            .iter()
            .filter(|c| shows(view, c) && pictured.is_none_or(|id| c.id == id))
            .filter_map(|c| {
                let at = scene.to_screen(c.place.at).filter(|at| rect.expand(RADIUS * 2.0).contains(*at))?;
                Some((c, at, chosen_id == Some(c.id.as_str())))
            })
            .collect();
        // The one open is drawn last, over the others.
        shown.sort_by_key(|(.., chosen)| *chosen);
        // What its pin marks, with the head where it has one.
        let mark = pictured.and(shown.first()).map(|(comment, at, _)| {
            let point = Rect::from_min_size(*at, vec2(0.0, 0.0));
            let head = Rect::from_center_size(*at - vec2(0.0, RISE), vec2(RADIUS, RADIUS) * 2.0);
            if comment.number.is_some() { point.union(head) } else { point }
        });
        let mut opened = Vec::new();
        for (comment, at, chosen) in shown {
            let Some(number) = comment.number else {
                if comment.place.items.is_empty() {
                    dot(&painter, at, comment);
                }
                continue;
            };
            let middle = at - vec2(0.0, RISE);
            let hit = Rect::from_center_size(middle, vec2(RADIUS, RADIUS) * 2.0).intersect(rect);
            // A pin is clicked in comment mode too, so it is not a control that goes by `hand_sense`.
            self.canvas.controls.add_pin(ui.ctx().cumulative_pass_nr(), hit);
            if pin(ui, &painter, comment, number, middle, Some(at), hit, chosen) {
                opened.push(json!({"open": comment.id}));
            }
        }
        self.comments.asks.append(&mut opened);
        if let Some(mark) = mark {
            self.frame_picture(ui.ctx(), rect, mark);
        }
    }
}

fn ink(comment: &Comment) -> Color32 {
    Color32::from_rgb(comment.colour[0], comment.colour[1], comment.colour[2])
}

/// The draft's dot, where its pin will mark.
pub(super) fn dot(painter: &egui::Painter, at: Pos2, comment: &Comment) {
    painter.circle_filled(at, 6.0, Color32::WHITE);
    painter.circle_filled(at, 4.5, ink(comment));
}

/// A comment's pin with its head at `middle`, and its tail down to `tail` where it marks a point. It takes the clicks
/// within `hit`; true when it was clicked.
#[allow(clippy::too_many_arguments)]
pub(super) fn pin(
    ui: &Ui,
    painter: &egui::Painter,
    comment: &Comment,
    number: u32,
    middle: Pos2,
    tail: Option<Pos2>,
    hit: Rect,
    chosen: bool,
) -> bool {
    // It takes the click alone, so the wheel, the middle button and a drag go on to the view.
    let response = ui.interact(hit, ui.id().with(("comment", &comment.id)), Sense::click());
    let state = match comment.state {
        State::Open => "",
        State::Working => ", working",
        State::Ready => ", ready to check",
        State::Question => ", has a question",
    };
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, format!("Comment {number}{state}")));
    let big = if chosen || response.hovered() { 1.15 } else { 1.0 };
    let r = RADIUS * big;
    // A ring round the whole of it keeps it off what is drawn under it: the accent on the one open.
    let (wide, ring) = if chosen { (2.5, pal().accent) } else { (1.5, Color32::WHITE) };
    let tail = tail.map(|at| vec![middle + vec2(-r * 0.62, r * 0.7), middle + vec2(r * 0.62, r * 0.7), at]);
    painter.circle_filled(middle, r + wide, ring);
    if let Some(tail) = &tail {
        painter.add(Shape::convex_polygon(tail.clone(), ring, Stroke::new(wide * 2.0, ring)));
    }
    painter.circle_filled(middle, r, ink(comment));
    if let Some(tail) = tail {
        painter.add(Shape::convex_polygon(tail, ink(comment), Stroke::NONE));
    }
    let size = if number < 100 { 12.0 } else { 10.0 };
    painter.text(middle, Align2::CENTER_CENTER, number, FontId::proportional(size), Color32::WHITE);
    state_mark(ui, painter, comment.state, middle, r + wide);
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response.clicked()
}

/// The mark of a comment's state round its pin's middle, `out` from it to the pin's edge: ready a green tick, a question an
/// amber "?", working a turning ring.
fn state_mark(ui: &Ui, painter: &egui::Painter, state: State, middle: Pos2, out: f32) {
    let corner = middle + vec2(out, -out) * 0.8;
    let badge = |colour| {
        painter.circle_filled(corner, BADGE + 1.0, Color32::WHITE);
        painter.circle_filled(corner, BADGE, colour);
    };
    match state {
        State::Open => {}
        State::Ready => {
            badge(READY);
            let tick = [vec2(-2.8, 0.1), vec2(-0.8, 2.1), vec2(2.9, -1.9)].map(|v| corner + v);
            painter.add(Shape::line(tick.to_vec(), Stroke::new(1.5, Color32::WHITE)));
        }
        State::Question => {
            badge(QUESTION);
            painter.text(corner, Align2::CENTER_CENTER, "?", FontId::proportional(9.5), Color32::WHITE);
        }
        // Out of sight it turns for nobody, and asks for no frames.
        State::Working if painter.clip_rect().intersects(Rect::from_center_size(middle, vec2(out, out) * 2.0)) => {
            // Once round in a second and a half, three quarters of a ring.
            let turn = ui.input(|i| (i.time / 1.5).fract()) as f32 * std::f32::consts::TAU;
            let arc = (0..=24)
                .map(|i| middle + egui::Vec2::angled(turn + i as f32 / 24.0 * 0.75 * std::f32::consts::TAU) * (out + 2.5))
                .collect();
            painter.add(Shape::line(arc, Stroke::new(2.0, pal().accent)));
            ui.ctx().request_repaint_after(web_time::Duration::from_millis(100));
        }
        State::Working => {}
    }
}
