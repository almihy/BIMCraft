//! The hosting page's comments on the model (`host.rs`): the page gives where they are ([`BimApp::set_comments`]) and the
//! window draws a numbered pin for each, on its level's plan and in the 3D view, over what is drawn and at one size on
//! screen whatever the zoom. A click on a pin opens its comment in the page, and in comment mode
//! ([`BimApp::set_commenting`]) a click on the view says where the next one goes and on what
//! ([`BimApp::take_comment_ask`]). They are the page's: nothing of them is in the model.

use serde::Deserialize;
use serde_json::{Value, json};

use bimcraft_core::geom::P2;
use bimcraft_core::model::{Id, Model};
use bimcraft_core::render::View;
use bimcraft_core::view3d::{Camera, P3};
use egui::{Align2, Color32, CursorIcon, FontId, Pos2, Rect, Response, Shape, Stroke, Ui, WidgetInfo, WidgetType, vec2};

use crate::BimApp;
use crate::style::pal;

/// How many pins the page may give.
const MAX_PINS: usize = 2000;
/// A pin's radius, and how far its middle stands over the point it marks, in points.
const RADIUS: f32 = 11.0;
const RISE: f32 = 17.0;

/// What a 3D view shows at a point of the screen: an element, and the point on it there.
type UnderIn3d<'a> = dyn Fn(&BimApp, Pos2) -> Option<(Id, P3)> + 'a;

/// A comment's pin.
#[derive(Clone, Debug, PartialEq, Deserialize)]
struct Pin {
    /// The page's id of the comment.
    id: String,
    number: u32,
    /// `[r, g, b]`.
    colour: [u8; 3],
    /// The name of the level whose plan it is on; none for one placed in the 3D view, which only 3D views show.
    level: Option<String>,
    /// Where it is, mm.
    at: P3,
}

/// The page's pins, the one it has open, and what the person did that the page is to hear.
#[derive(Clone, Debug, Default)]
pub(crate) struct Comments {
    pins: Vec<Pin>,
    chosen: Option<String>,
    /// Comment mode: a click on a view places a comment.
    pub(crate) placing: bool,
    asks: Vec<Value>,
}

impl BimApp {
    /// The page's comments: `{"pins": [{"id", "number", "colour": [r, g, b], "level": name or null, "at": [x, y, z]}],
    /// "chosen": id or null}`, in millimetres.
    pub fn set_comments(&mut self, json: &str) -> Result<(), String> {
        #[derive(Deserialize)]
        struct Given {
            pins: Vec<Pin>,
            #[serde(default)]
            chosen: Option<String>,
        }
        let Given { pins, chosen } = serde_json::from_str(json).map_err(|e| format!("these are not comments: {e}"))?;
        if pins.len() > MAX_PINS {
            return Err(format!("{} comments are more than the {MAX_PINS} a view shows", pins.len()));
        }
        self.comments.pins = pins.into_iter().filter(|p| p.at.iter().all(|v| v.is_finite())).collect();
        self.comments.chosen = chosen;
        Ok(())
    }

    /// Comment mode, on or off: the next click on a plan or the 3D view says where a comment goes, and picks nothing.
    pub fn set_commenting(&mut self, on: bool) {
        self.comments.placing = on;
    }

    /// What the person did with the comments since the last call, in order: `{"open": id}` a pin clicked; `{"place":
    /// {"at": [x, y, z], "level": name or null, "guid": GUID or null}}` a place clicked in comment mode, on what element;
    /// `{"cancel": true}` Esc in comment mode, which it leaves.
    pub fn take_comment_asks(&mut self) -> Vec<Value> {
        std::mem::take(&mut self.comments.asks)
    }

    /// The pins over a plan of `level`, and a click on it in comment mode; `under` is the element at a point of the screen.
    pub(crate) fn comments_on_plan(
        &mut self,
        ui: &Ui,
        response: &Response,
        m: &Model,
        view: &View,
        level: Id,
        under: &dyn Fn(Pos2) -> Option<Id>,
    ) {
        if !self.has_comments() {
            return;
        }
        let rect = response.rect;
        let name = m.view_name(level).unwrap_or_default().to_string();
        let elevation = m.level(level).map_or(0.0, |l| l.elevation);
        if let Some(at) = self.comment_click(ui, response) {
            let P2(x, y) = view.mm((at.x - rect.min.x, at.y - rect.min.y));
            self.comment_placed(m, [x, y, elevation], Some(&name), under(at));
        }
        self.comment_pins(ui, rect, &|p| {
            let (x, y) = (p.level.as_deref() == Some(name.as_str())).then(|| view.px(P2(p.at[0], p.at[1])))?;
            Some(rect.min + vec2(x, y))
        });
    }

    /// The pins over a 3D view seen through `cam`, and a click on it in comment mode; `under` is the surface at a point of
    /// the screen: its element and the point on it. A click past the model places nothing.
    pub(crate) fn comments_in_3d(&mut self, ui: &Ui, response: &Response, m: &Model, cam: &Camera, ppp: f32, under: &UnderIn3d<'_>) {
        if !self.has_comments() {
            return;
        }
        let rect = response.rect;
        if let Some((id, at)) = self.comment_click(ui, response).and_then(|at| under(self, at)) {
            self.comment_placed(m, at, None, Some(id));
        }
        self.comment_pins(ui, rect, &|p| {
            // Behind the eye it is not a number.
            let (x, y, _) = cam.project(p.at);
            let at = rect.min + vec2(x as f32 / ppp, y as f32 / ppp);
            (at.x.is_finite() && at.y.is_finite()).then_some(at)
        });
    }

    /// Esc in comment mode: it is left, and the page hears it. False when the mode was not on, and Esc is another's.
    pub(crate) fn leave_commenting(&mut self) -> bool {
        let on = std::mem::take(&mut self.comments.placing);
        if on {
            self.comments.asks.push(json!({"cancel": true}));
        }
        on
    }

    fn has_comments(&self) -> bool {
        self.comments.placing || !self.comments.pins.is_empty()
    }

    fn comment_placed(&mut self, m: &Model, at: P3, level: Option<&str>, on: Option<Id>) {
        // An element of a link is the linked file's: the comment stands at the point.
        let guid = on.and_then(|id| m.elements.guid(id)).map(|g| g.to_string());
        self.comments.asks.push(json!({"place": {"at": at, "level": level, "guid": guid}}));
    }

    /// In comment mode, where the view was clicked. The whole view is a control then, so that a press on it picks, boxes and
    /// moves nothing; the wheel and the middle button still move the view.
    fn comment_click(&mut self, ui: &Ui, response: &Response) -> Option<Pos2> {
        if !self.comments.placing || self.passive {
            return None;
        }
        self.control_rect(ui, response.rect);
        if response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
        }
        response.clicked().then(|| response.interact_pointer_pos()).flatten()
    }

    fn comment_pins(&mut self, ui: &Ui, rect: Rect, spot: &dyn Fn(&Pin) -> Option<Pos2>) {
        let painter = ui.painter_at(rect);
        // The one open is drawn last, over the others.
        let mut shown: Vec<(Pin, Pos2, bool)> = Vec::new();
        for pin in &self.comments.pins {
            if let Some(at) = spot(pin).filter(|at| rect.expand(RADIUS * 2.0).contains(*at)) {
                shown.push((pin.clone(), at, self.comments.chosen.as_deref() == Some(pin.id.as_str())));
            }
        }
        shown.sort_by_key(|(.., chosen)| *chosen);
        for (pin, at, chosen) in shown {
            let middle = at - vec2(0.0, RISE);
            let hit = Rect::from_center_size(middle, vec2(RADIUS, RADIUS) * 2.0).intersect(rect);
            let response = self.control(ui, hit, ui.id().with(("comment", &pin.id)));
            response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, format!("Comment {}", pin.number)));
            let big = if chosen || response.hovered() { 1.15 } else { 1.0 };
            let ink = Color32::from_rgb(pin.colour[0], pin.colour[1], pin.colour[2]);
            let r = RADIUS * big;
            // A ring round the whole of it keeps it off what is drawn under it: the accent on the one open.
            let (wide, ring) = if chosen { (2.5, pal().accent) } else { (1.5, Color32::WHITE) };
            let tail = vec![middle + vec2(-r * 0.62, r * 0.7), middle + vec2(r * 0.62, r * 0.7), at];
            painter.circle_filled(middle, r + wide, ring);
            painter.add(Shape::convex_polygon(tail.clone(), ring, Stroke::new(wide * 2.0, ring)));
            painter.circle_filled(middle, r, ink);
            painter.add(Shape::convex_polygon(tail, ink, Stroke::NONE));
            painter.text(
                middle,
                Align2::CENTER_CENTER,
                pin.number,
                FontId::proportional(if pin.number < 100 { 12.0 } else { 10.0 }),
                Color32::WHITE,
            );
            if response.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if response.clicked() {
                self.comments.asks.push(json!({"open": pin.id}));
            }
        }
    }
}
