//! The hosting page's comments (`host.rs`): the page gives them ([`BimApp::set_comments`]) and the window draws each one's
//! drawings (`draw.rs`) and numbered pin (`pins.rs`; on a schedule's row, `rows.rs`) on the views it is on, says which was
//! clicked and, with a comment tool in hand ([`BimApp::set_comment_tool`]), where the next one goes and on what (`under.rs`)
//! ([`BimApp::take_comment_asks`]), shows a comment's place ([`BimApp::show_comment`]) and takes its picture (`picture.rs`,
//! [`BimApp::comment_picture`]). They are the page's: nothing of them is in the model.

mod draw;
pub(crate) mod picture;
mod pins;
mod rows;
mod under;

use std::collections::HashSet;
use std::sync::{Arc, Weak};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use bimcraft_core::geom::MAX_COORD;
use bimcraft_core::ids::Guid;
use bimcraft_core::model::{Element, Id, Model};
use bimcraft_core::schedule;
use bimcraft_core::view3d::{Camera, MAX_LENS, MIN_LENS, P3};
use egui::{Context, Event, Key, Rect, Response, Sense, Ui};

use crate::lang::{self, Lang};
use crate::{BimApp, SCHEDULES, Sheet};

pub(crate) use pins::{Boxed, Flat, Scene, Seen};

/// How strongly the accent lights a schedule's row under the pointer, or one being shown.
pub(crate) const ROW_LIGHT: f32 = 0.1;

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

/// The tool in the person's hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Hand {
    Pin,
    Pen,
    Line,
    Arrow,
    Box,
    Ellipse,
    Cloud,
    Text,
}

impl Hand {
    /// Its name, as the page says a tool and a drawing's shape.
    fn name(self) -> &'static str {
        match self {
            Hand::Pin => "pin",
            Hand::Pen => "pen",
            Hand::Line => "line",
            Hand::Arrow => "arrow",
            Hand::Box => "box",
            Hand::Ellipse => "ellipse",
            Hand::Cloud => "cloud",
            Hand::Text => "text",
        }
    }
}

/// The letters that take a tool while one is in hand; V is Select, which is none.
const LETTERS: [(Key, &str); 9] = [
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
                // A schedule every project has gains a GUID when the project changes it, and loses it going back.
                Kind::Schedule if self.guid.is_none() || key.guid.is_none() => standard_category(&key.name)
                    .is_some_and(|cat| self.name == cut(&key.name) || standard_category(&self.name) == Some(cat)),
                _ => {
                    self.guid == key.guid.map(|g| g.to_string())
                        && (self.guid.is_some() || self.kind == Kind::ThreeD || self.name == cut(&key.name))
                }
            }
    }
}

/// The category of the schedule every project has that `name` is: in a project's language, as the project's own copy is
/// named, or in one of the interface's, as an unchanged one shows.
fn standard_category(name: &str) -> Option<&'static str> {
    schedule::builtin(Some(name), None).map(|(cat, _)| cat).or_else(|| {
        let shown = |english| Lang::ALL.iter().any(|l| lang::translated_in(*l, english) == Some(name));
        SCHEDULES.iter().find(|(_, english)| shown(english)).map(|(cat, _)| *cat)
    })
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
    /// Where a 3D view looked from when this one was drawn, when that is not where the place's camera looks from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    camera: Option<CameraAt>,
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

    /// Its names cut to length, its drawings held to a view's coordinates and its camera held to what a view allows.
    fn hold(&mut self) {
        // A drawing with a point that is no point of a view is left out.
        self.items.retain(|i| i.points.iter().flatten().all(|v| v.is_finite() && v.abs() <= MAX_COORD));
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
        for item in &mut self.items {
            item.camera = item.camera.and_then(CameraAt::held);
        }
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

/// Where the view is on the canvas, in the page's pixels, and what kind it is.
type Told = ([f32; 4], Option<Kind>);

/// The page's comments, the one it has open, and what the person did that the page is to hear.
#[derive(Clone, Debug, Default)]
pub(crate) struct Comments {
    list: Vec<Comment>,
    chosen: Option<String>,
    /// The tool in hand, which is comment mode: a view's own hand is then still.
    tool: Option<Hand>,
    /// What the tool draws in.
    colour: [u8; 3],
    /// The stroke being drawn.
    pencil: Option<draw::Pencil>,
    /// A plan's rooms, of the model and the plan they were found for.
    rooms: Option<(Weak<Model>, Id, Arc<Vec<under::Room>>)>,
    /// The comment the click of this frame opens by its line, decided before the view acts.
    pub(crate) click: Option<String>,
    /// Where the lines lay when last drawn.
    lines: draw::Lines,
    /// Whether a finger was down last frame, and whether a second one has been since none was.
    touching: bool,
    pinched: bool,
    /// The tools' letters taken and still held down.
    held: Vec<Key>,
    /// The stroke last finished, drawn until the page gives its comments again or until the time given.
    kept: Option<(Comment, f64)>,
    asks: Vec<Value>,
    /// The comment whose place is to be shown, until its view is drawn.
    show: Option<Comment>,
    /// The comment whose row of a schedule is lit, and until when.
    lit: Option<(String, f64)>,
    /// The pictures of comments the page asks for.
    pictures: picture::Pictures,
    /// Where the page was last told the view is and what kind of view, once it asked to be
    /// ([`BimApp::tell_comment_view`]).
    view_told: Option<Option<Told>>,
}

impl BimApp {
    /// The page's comments: `{"comments": [{"id", "number" or null, "colour": [r, g, b], "state": ""|"working"|"ready"|
    /// "question", "place": Place}], "chosen": id or null}`. One that is not a comment, or holds more than one may, is left
    /// out, and past [`MAX_COMMENTS`] the first are kept.
    pub fn set_comments(&mut self, json: &str) -> Result<(), String> {
        #[derive(Deserialize)]
        struct Given {
            comments: Vec<Value>,
            #[serde(default)]
            chosen: Option<String>,
        }
        let Given { comments, chosen } = serde_json::from_str(json).map_err(|e| format!("these are not comments: {e}"))?;
        let mut seen = HashSet::new();
        self.comments.list = comments
            .into_iter()
            .filter_map(|c| serde_json::from_value::<Comment>(c).ok())
            .filter(|c| c.id.chars().count() <= MAX_NAME && !c.place.too_much())
            .filter(|c| c.place.at.iter().all(|v| v.is_finite() && v.abs() <= MAX_COORD) && seen.insert(c.id.clone()))
            .take(MAX_COMMENTS)
            .map(|mut c| {
                c.place.hold();
                c
            })
            .collect();
        self.comments.chosen = chosen;
        self.comments.kept = None;
        Ok(())
    }

    /// The tool in hand: `{"tool": "pin"|"pen"|"line"|"arrow"|"box"|"ellipse"|"cloud"|"text", "colour": [r, g, b]}`, or
    /// `null` for none. With one, a view's own hand is still: the pin's click says where a comment goes and the others draw.
    pub fn set_comment_tool(&mut self, json: &str) -> Result<(), String> {
        #[derive(Deserialize)]
        struct Given {
            tool: Hand,
            #[serde(default)]
            colour: [u8; 3],
        }
        let given: Option<Given> = serde_json::from_str(json).map_err(|e| format!("this is not a comment tool: {e}"))?;
        let tool = given.as_ref().map(|g| g.tool);
        if tool != self.comments.tool {
            self.comments.pencil = None;
        }
        self.comments.tool = tool;
        self.comments.colour = given.map_or_else(Default::default, |g| g.colour);
        // A letter typed before a tool was taken begins no shortcut after it.
        self.typed.clear();
        Ok(())
    }

    /// From now on the page is told where the view is and its kind (`{"view", "kind"}`, [`BimApp::take_comment_asks`]):
    /// at the next frame, and whenever either changes.
    pub fn tell_comment_view(&mut self) {
        self.comments.view_told = Some(None);
    }

    /// The part of the window the views are in, under their tabs and clear of the docked palettes and bars, for a page that
    /// lays its own controls over it.
    pub(crate) fn note_comment_view(&mut self, ctx: &Context) {
        let Some(told) = self.comments.view_told else { return };
        let zoom = ctx.zoom_factor();
        let r = self.work;
        let at = [r.left(), r.top(), r.width(), r.height()].map(|v| (v * zoom).round());
        let kind = self.view_key().map(|key| key.kind);
        if told != Some((at, kind)) && r.is_positive() {
            self.comments.view_told = Some(Some((at, kind)));
            self.comments.asks.push(json!({"view": at, "kind": kind}));
        }
    }

    /// Whether a comment is still to be shown.
    #[cfg(test)]
    pub(crate) fn pending_show(&self) -> bool {
        self.comments.show.is_some()
    }

    /// Whether a comment tool is in hand.
    pub(crate) fn commenting(&self) -> bool {
        self.comments.tool.is_some()
    }

    /// What the person did with the comments since the last call, in order: `{"open": id}` a pin or a drawing clicked;
    /// `{"placed": Place, "screen": [left, top, width, height]}` a place clicked with the pin or a stroke finished, and where
    /// on the canvas, in the page's pixels; `{"tool": name}` a tool's letter; `{"undo": true}` Ctrl+Z with a draft;
    /// `{"cancel": true}` Esc with a tool in hand, which is put down; `{"view": [left, top, width, height], "kind": kind}`
    /// where the view is, as `screen`, and its kind as a place's view says it.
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
                // The project's copy of a schedule every project has may be gone, and the schedule there still.
                None if view.kind == Kind::Schedule => None,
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
                // With a GUID that is gone, only when the project has gone back to the standard one.
                None => standard_category(&view.name)
                    .filter(|cat| view.guid.is_none() || schedule::standard(m, cat).0.is_none())
                    .map(Sheet::Schedule),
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
        (c.show.is_some() || c.tool.is_some() || c.kept.is_some() || !c.list.is_empty()).then(|| self.view_key()).flatten()
    }

    /// What a view's own hand goes by, asked once before the view acts: `response`, or one that senses nothing, so that no
    /// drag or double click on the view picks, boxes, moves or opens anything. That is in comment mode, when the press is a
    /// pin's, and when the click is a comment's by its line, which is decided here: the click may end the editor's tool,
    /// and would read as Modify's after. The wheel and the middle button, which go by `response` itself, still move the view.
    pub(crate) fn view_hand(&mut self, ui: &Ui, response: &Response) -> Response {
        if self.passive {
            return response.clone();
        }
        let pass = ui.ctx().cumulative_pass_nr();
        let clicked = response.clicked().then(|| response.interact_pointer_pos()).flatten();
        // A flick is a click to the editor, so it is one here; its drag stays the view's, to end as a flick's does.
        let at = clicked.or_else(|| self.canvas.flicked(ui));
        self.comments.click = at.and_then(|at| self.comment_on_line(at, pass)).map(String::from);
        let controls = &self.canvas.controls;
        let on_pin = controls.on_pin() || ui.input(|i| i.pointer.press_origin()).is_some_and(|at| controls.over_pin(at));
        if !self.commenting() && !on_pin && (clicked.is_none() || self.comments.click.is_none()) {
            return response.clone();
        }
        ui.interact(Rect::NOTHING, response.id.with("commenting"), Sense::hover())
    }

    /// What a control over a view senses: in comment mode it is only hovered, so that nothing is dragged or opened by it.
    pub(crate) fn hand_sense(&self, sense: Sense) -> Sense {
        if self.commenting() { Sense::hover() } else { sense }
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

    /// With a tool in hand, the tools' letters and, while there is a draft, Ctrl+Z are the comments': the page hears them and
    /// no shortcut of the editor's does.
    pub(crate) fn comment_keys(&mut self, ctx: &Context) {
        let commanding = self.commenting();
        let held = &mut self.comments.held;
        if !commanding && held.is_empty() {
            return;
        }
        let draft = self.comments.kept.is_some() || self.comments.list.iter().any(|c| c.number.is_none());
        // A browser sends a letter as a key and as text: the key is heard, and the text alone where there is none.
        let (mut keys, mut text, mut undo) = (Vec::new(), Vec::new(), false);
        ctx.input_mut(|i| {
            let plain = !(i.modifiers.command || i.modifiers.ctrl || i.modifiers.alt || i.modifiers.shift);
            i.events.retain_mut(|e| match e {
                Event::Key { key: Key::Z, pressed, modifiers, .. }
                    if commanding && draft && modifiers.command && !modifiers.shift && !modifiers.alt =>
                {
                    undo |= *pressed;
                    false
                }
                // A letter taken stays the comments' until it is let go, whatever tool is in hand by then.
                Event::Key { key, pressed: false, .. } if held.contains(key) => {
                    held.retain(|k| k != key);
                    false
                }
                Event::Key { key, pressed, repeat, modifiers, .. } if modifiers.is_none() => {
                    let Some((_, name)) = LETTERS.iter().find(|(k, _)| k == key) else { return true };
                    if *repeat {
                        return !(commanding || held.contains(key));
                    }
                    held.retain(|k| k != key);
                    if commanding && *pressed {
                        keys.push(*name);
                        held.push(*key);
                    }
                    !commanding
                }
                Event::Text(typed) if plain => {
                    typed.retain(|ch| {
                        let letter = LETTERS.iter().find(|(k, _)| k.name().eq_ignore_ascii_case(ch.encode_utf8(&mut [0; 4])));
                        let Some((key, name)) = letter else { return true };
                        if held.contains(key) {
                            return false;
                        }
                        if commanding {
                            text.push(*name);
                        }
                        !commanding
                    });
                    !typed.is_empty()
                }
                Event::WindowFocused(false) => {
                    held.clear();
                    true
                }
                _ => true,
            });
        });
        let heard = if keys.is_empty() { text } else { keys };
        self.comments.asks.extend(heard.into_iter().map(|name| json!({"tool": name})));
        if undo {
            self.comments.asks.push(json!({"undo": true}));
        }
    }

    /// Esc with a tool in hand: the stroke being drawn is dropped, else the tool is put down and the page hears it. False when
    /// there was neither, and Esc is another's.
    pub(crate) fn leave_commenting(&mut self) -> bool {
        if self.comments.pencil.take().is_some() {
            return true;
        }
        let on = self.comments.tool.take().is_some();
        if on {
            self.comments.asks.push(json!({"cancel": true}));
        }
        on
    }
}
