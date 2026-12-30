//! The hosting page's comments (`host.rs`): the page gives them ([`BimApp::set_comments`]) and the window draws a numbered
//! pin for each on the views it is on (`pins.rs`), says which was clicked and, in comment mode
//! ([`BimApp::set_commenting`]), where the next one goes ([`BimApp::take_comment_asks`]), and shows a comment's place
//! ([`BimApp::show_comment`]). They are the page's: nothing of them is in the model.

mod pins;

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use bimcraft_core::geom::MAX_COORD;
use bimcraft_core::ids::Guid;
use bimcraft_core::model::{Element, Id};
use bimcraft_core::view3d::{Camera, MAX_LENS, MIN_LENS, P3};
use egui::{Rect, Response, Sense, Ui};

use crate::{BimApp, SCHEDULES, Sheet};

pub(crate) use pins::{Flat, Scene, Seen};

/// How many comments the page may give, and what one may hold.
const MAX_COMMENTS: usize = 2000;
const MAX_ON: usize = 20;
const MAX_ITEMS: usize = 500;
const MAX_POINTS: usize = 10_000;
const MAX_TEXT: usize = 4096;
/// The longest an id, a shape or a name may be, in characters.
const MAX_NAME: usize = 200;

/// `text` up to [`MAX_NAME`] characters.
fn cut(text: &str) -> &str {
    text.char_indices().nth(MAX_NAME).map_or(text, |(end, _)| &text[..end])
}

fn shorten(text: &mut String) {
    text.truncate(cut(text).len());
}

/// The kind of view a comment is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Kind {
    Plan,
    Ceiling,
    Section,
    Elevation,
    Sheet,
    Schedule,
    #[serde(rename = "3d")]
    ThreeD,
}

/// A view as comments know it: what the active one is ([`BimApp::view_key`]).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ViewKey {
    pub kind: Kind,
    /// None for a level's floor or ceiling plan, for `{3D}` and for a standard schedule the project has not changed.
    pub guid: Option<Guid>,
    pub name: String,
    /// The name of the level a plan is of.
    pub level: Option<String>,
}

/// The view of a [`Place`], as the page holds it.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct PlaceView {
    kind: Kind,
    #[serde(default)]
    guid: Option<String>,
    #[serde(default)]
    name: String,
    #[serde(default)]
    level: Option<String>,
}

impl PlaceView {
    fn of(key: &ViewKey) -> PlaceView {
        PlaceView { kind: key.kind, guid: key.guid.map(|g| g.to_string()), name: key.name.clone(), level: key.level.clone() }
    }

    /// Whether this is the view `key` names. A level's plans are named by their level, so a plan view of it is the same.
    fn is(&self, key: &ViewKey) -> bool {
        self.kind == key.kind
            && match self.kind {
                Kind::Plan | Kind::Ceiling => self.level.as_deref() == key.level.as_deref().map(cut),
                _ => {
                    self.guid == key.guid.map(|g| g.to_string())
                        && (self.guid.is_some() || self.kind == Kind::ThreeD || self.name == cut(&key.name))
                }
            }
    }
}

/// An element a comment's drawings are on.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct On {
    guid: Option<String>,
    category: String,
    name: String,
    how: String,
}

/// Where a 3D view looked from, in the terms of `host_camera` (`hostview.rs`), but for how near it was.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
struct CameraAt {
    azimuth: f64,
    elevation: f64,
    target: P3,
    /// The millimetres the view's width shows at its target, which another window or display shows too.
    span: f64,
    #[serde(default)]
    lens: Option<f64>,
}

impl CameraAt {
    /// Held to what a 3D view allows; none when it shows no width of the model or looks nowhere.
    fn held(self) -> Option<CameraAt> {
        if !(self.span.is_finite() && self.span > 0.0 && self.target.iter().all(|v| v.is_finite() && v.abs() <= MAX_COORD)) {
            return None;
        }
        let around = self.azimuth.rem_euclid(360.0);
        Some(CameraAt {
            azimuth: if around > 180.0 { around - 360.0 } else { around },
            elevation: self.elevation.clamp(-89.0, 89.0),
            lens: self.lens.map(|l| l.clamp(MIN_LENS, MAX_LENS)),
            ..self
        })
    }
}

/// A drawing of a comment: its points are in its view's own terms.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Item {
    shape: String,
    points: Vec<Vec<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    text: Option<String>,
}

/// Where a comment is, in millimetres: the format the editor, the page and the server speak.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Place {
    view: PlaceView,
    /// Where its number stands.
    at: P3,
    /// The element under `at`.
    #[serde(default)]
    guid: Option<String>,
    #[serde(default)]
    on: Vec<On>,
    #[serde(default)]
    camera: Option<CameraAt>,
    #[serde(default)]
    items: Vec<Item>,
}

impl Place {
    fn too_much(&self) -> bool {
        self.on.len() > MAX_ON
            || self.items.len() > MAX_ITEMS
            || self.items.iter().any(|i| {
                i.shape.chars().count() > MAX_NAME
                    || i.points.len() > MAX_POINTS
                    || i.points.iter().any(|p| !(2..=3).contains(&p.len()))
                    || i.text.as_ref().is_some_and(|t| t.len() > MAX_TEXT)
            })
    }

    /// Its names cut to length and its camera held to what a view allows.
    fn hold(&mut self) {
        let PlaceView { guid, name, level, .. } = &mut self.view;
        for text in [guid, level, &mut self.guid].into_iter().flatten() {
            shorten(text);
        }
        shorten(name);
        for on in &mut self.on {
            for text in [&mut on.category, &mut on.name, &mut on.how].into_iter().chain(&mut on.guid) {
                shorten(text);
            }
        }
        self.camera = self.camera.and_then(CameraAt::held);
    }
}

/// What the agent is doing about a comment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum State {
    #[default]
    #[serde(rename = "")]
    Open,
    Working,
    Ready,
    Question,
}

/// A comment as the page gives it.
#[derive(Clone, Debug, Deserialize)]
struct Comment {
    /// The page's id of it.
    id: String,
    /// None for the draft, which has no pin yet.
    number: Option<u32>,
    /// `[r, g, b]`.
    colour: [u8; 3],
    #[serde(default)]
    state: State,
    place: Place,
}

/// The page's comments, the one it has open, and what the person did that the page is to hear.
#[derive(Clone, Debug, Default)]
pub(crate) struct Comments {
    list: Vec<Comment>,
    chosen: Option<String>,
    /// Comment mode: a click on a view places a comment.
    pub(crate) placing: bool,
    asks: Vec<Value>,
    /// The comment whose place is to be shown, until its view is drawn.
    show: Option<Comment>,
}

impl BimApp {
    /// The page's comments: `{"comments": [{"id", "number" or null, "colour": [r, g, b], "state": ""|"working"|"ready"|
    /// "question", "place": Place}], "chosen": id or null}`.
    pub fn set_comments(&mut self, json: &str) -> Result<(), String> {
        #[derive(Deserialize)]
        struct Given {
            comments: Vec<Comment>,
            #[serde(default)]
            chosen: Option<String>,
        }
        let Given { comments, chosen } = serde_json::from_str(json).map_err(|e| format!("these are not comments: {e}"))?;
        if comments.len() > MAX_COMMENTS {
            return Err(format!("{} comments are more than the {MAX_COMMENTS} a view shows", comments.len()));
        }
        if let Some(c) = comments.iter().find(|c| c.id.chars().count() > MAX_NAME || c.place.too_much()) {
            return Err(format!("comment {} holds more than a comment may", cut(&c.id)));
        }
        let mut seen = HashSet::new();
        self.comments.list = comments
            .into_iter()
            .filter(|c| c.place.at.iter().all(|v| v.is_finite() && v.abs() <= MAX_COORD) && seen.insert(c.id.clone()))
            .map(|mut c| {
                c.place.hold();
                c
            })
            .collect();
        self.comments.chosen = chosen;
        Ok(())
    }

    /// Comment mode, on or off: the next click on a view says where a comment goes, and picks nothing.
    pub fn set_commenting(&mut self, on: bool) {
        self.comments.placing = on;
    }

    /// What the person did with the comments since the last call, in order: `{"open": id}` a pin clicked; `{"placed": Place,
    /// "screen": [x, y, 0, 0]}` a place clicked in comment mode, and where on the canvas, in the page's pixels;
    /// `{"cancel": true}` Esc in comment mode, which it leaves.
    pub fn take_comment_asks(&mut self) -> Vec<Value> {
        std::mem::take(&mut self.comments.asks)
    }

    /// Shows where comment `id` is: opens its view unless the one up shows its pin, puts a 3D view's camera back where it
    /// looked from, and otherwise moves the view only as far as brings the comment on screen. Selects nothing. False when there is no such
    /// comment or its view is gone.
    pub fn show_comment(&mut self, id: &str) -> bool {
        let Some(comment) = self.comments.list.iter().find(|c| c.id == id).cloned() else { return false };
        // A camera of another view than the one up is that view's to be seen through.
        let here = self
            .view_key()
            .is_some_and(|key| comment.place.view.is(&key) || (comment.place.camera.is_none() && pins::shows(&key, &comment)));
        if !here && !self.open_view_of(&comment.place.view) {
            return false;
        }
        self.comments.show = Some(comment);
        true
    }

    /// Opens the view `view` names; false when the model has none such.
    fn open_view_of(&mut self, view: &PlaceView) -> bool {
        let m = &self.session.model;
        let id: Option<Id> = match &view.guid {
            Some(guid) => match Guid::parse(guid).and_then(|g| m.elements.id(g)) {
                Some(id) => Some(id),
                None => return false,
            },
            None => None,
        };
        let element = id.and_then(|id| m.elements.get(id));
        let sheet = match view.kind {
            Kind::ThreeD => {
                if id.is_some() && !matches!(element, Some(Element::View3D(_))) {
                    return false;
                }
                self.open_3d(id);
                return true;
            }
            Kind::Plan | Kind::Ceiling => {
                let plan = id.filter(|_| matches!(element, Some(Element::Level(_) | Element::PlanView(_)))).or_else(|| {
                    let level = view.level.as_deref().filter(|_| id.is_none())?;
                    m.levels().into_iter().map(|(id, _)| id).find(|id| m.view_name(*id).map(cut) == Some(level))
                });
                plan.map(if view.kind == Kind::Plan { Sheet::Plan } else { Sheet::Ceiling })
            }
            Kind::Section | Kind::Elevation => {
                id.filter(|_| matches!(element, Some(Element::Section(_) | Element::Elevation(_)))).map(Sheet::Section)
            }
            Kind::Sheet => id.filter(|_| matches!(element, Some(Element::Sheet(_)))).map(Sheet::Paper),
            Kind::Schedule => match id {
                Some(id) => matches!(element, Some(Element::Schedule(_) | Element::PanelSchedule(_))).then_some(Sheet::Table(id)),
                None => SCHEDULES.iter().map(|(cat, _)| Sheet::Schedule(cat)).find(|s| cut(&self.view_name(*s)) == view.name),
            },
        };
        match sheet {
            Some(sheet) => {
                self.open_sheet(sheet);
                true
            }
            None => false,
        }
    }

    /// The active view as comments know it; none for a family's, which has no comments.
    pub(crate) fn view_key(&self) -> Option<ViewKey> {
        let m = &self.session.model;
        let (kind, id) = match self.sheet {
            Sheet::Plan(_) => (Kind::Plan, None),
            Sheet::Ceiling(_) => (Kind::Ceiling, None),
            Sheet::Section(k) if matches!(m.elements.get(k), Some(Element::Elevation(_))) => (Kind::Elevation, Some(k)),
            Sheet::Section(k) => (Kind::Section, Some(k)),
            Sheet::Paper(k) => (Kind::Sheet, Some(k)),
            Sheet::View3D => (Kind::ThreeD, self.active_3d().filter(|id| Some(*id) != m.default_3d())),
            Sheet::Schedule(cat) => (Kind::Schedule, bimcraft_core::schedule::standard(m, cat).0),
            Sheet::Table(k) => (Kind::Schedule, Some(k)),
            Sheet::Family(..) => return None,
        };
        let level = self.plan_level().and_then(|l| m.view_name(l)).map(String::from);
        Some(ViewKey { kind, guid: id.and_then(|id| m.elements.guid(id)), name: self.view_name(self.sheet), level })
    }

    /// The active view, when there are comments to draw on it, one to show or one to place: what each view asks before it
    /// acts, as what it does may open another.
    pub(crate) fn comment_view(&self) -> Option<ViewKey> {
        let c = &self.comments;
        (c.show.is_some() || c.placing || !c.list.is_empty()).then(|| self.view_key()).flatten()
    }

    /// What a view's own hand goes by: `response`, or in comment mode one that senses nothing, so that no drag or double
    /// click on the view picks, boxes, moves or opens anything. The wheel and the middle button, which go by `response`
    /// itself, still move the view.
    pub(crate) fn view_hand(&self, ui: &Ui, response: &Response) -> Response {
        if !self.comments.placing || self.passive {
            return response.clone();
        }
        ui.interact(Rect::NOTHING, response.id.with("commenting"), Sense::hover())
    }

    /// What a control over a view senses: in comment mode it is only hovered, so that nothing is dragged or opened by it.
    pub(crate) fn hand_sense(&self, sense: Sense) -> Sense {
        if self.comments.placing { Sense::hover() } else { sense }
    }

    /// The camera of the comment being shown on the 3D view `key` names, for the picture as `now` has it; none when there
    /// is none to show.
    pub(crate) fn shown_camera(&self, key: &ViewKey, now: Camera) -> Option<Camera> {
        let at = self.comments.show.as_ref().filter(|c| !self.passive && c.place.view.is(key))?.place.camera?;
        Some(Camera {
            azimuth: at.azimuth,
            elevation: at.elevation,
            target: at.target,
            scale: (f64::from(now.width) / at.span).clamp(1e-6, 50.0),
            ..now
        })
    }

    /// Esc in comment mode: it is left, and the page hears it. False when the mode was not on, and Esc is another's.
    pub(crate) fn leave_commenting(&mut self) -> bool {
        let on = std::mem::take(&mut self.comments.placing);
        if on {
            self.comments.asks.push(json!({"cancel": true}));
        }
        on
    }
}
