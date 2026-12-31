//! BIMCraft's own interface (crates/ui-egui) running in a browser page, on a canvas: Arqiflow's editor. The page keeps the
//! project on its server, so the window is hosted (`bimcraft_ui_egui::host`): no files of its own, and Save asks the page.
//!
//! ```js
//! const app = new WebApp();
//! app.set_theme('{"dark": false, "panel": "#ffffff", "accent": "#2b50d8"}');  // before or after the start
//! app.set_fonts(sansTtfBytes, monoTtfBytes);  // the page's lettering, before or after the start
//! await app.start(canvas, projectJsonOrNull, onSave, onChange);
//! app.project();          // the model's JSON, to save
//! app.saved();            // what project() last gave is saved
//! app.rev();              // a counter that goes up when the model changes
//! app.load(projectJson);  // put a newer model in place (the agent changed it on the server)
//! app.execute("wall", '{"points": [[0, 0], [6000, 0]]}');  // a command on the open model, an undo step
//! app.link_site(siteProjectJson);  // the site around the model, linked: halftone, never edited (again: the newer site)
//!
//! // Editing together (bimcraft_core::sync): changes keyed by GUID, to and from the others' copies.
//! app.take_changes();       // what changed here since last taken: '{"elements": {guid: json | null}, "project": {...}}'
//! app.apply_changes(json);  // the others' changes taken in, checked: '{"taken": n, "refused": [...]}'
//! WebApp.sync_format();     // (static) the number a room and a page compare: they edit together only where it is the same
//! app.history();            // this person's undo history, to keep across a reload (by GUID)
//! app.restore_history(text);  // put back on the project opened again: '{"undo": n, "redo": n}'
//! ```
//!
//! What the person sees, for the page's agent (`bimcraft_ui_egui::hostview`), and a way for the agent to show what it means:
//!
//! ```js
//! app.on_context(onContext);  // called a quarter second after the last change of the selection, the active view or where it
//!                             // looks (and once at the start); then ask `context`
//! app.context();              // '{"selection": [{id, guid, category, name}], "count": n, "view": {id, name, kind, level?, number?},
//!                             //   "camera": {kind: "plan", scale, centre, visible: {min, max}} | {kind: "3d", azimuth, elevation,
//!                             //   target, scale, lens} | null}'
//! app.select("100123 100124", false, true);  // select by id, GUID or IFC GlobalId (add: to the selection; show: open the plan, zoomed to them)
//! app.open_view("Level 2", false);           // open a view by name, number or id (a level's name: its plan; true: its ceiling plan)
//! ```
//!
//! While its canvas has the keyboard, the keys the editor takes (Tab, Space, Backspace, Delete, the arrows, Ctrl+A, Ctrl+D, Ctrl+Z,
//! Ctrl+Y, Ctrl+S, F-keys) are kept from the browser (`bimcraft_ui_egui::host::editor_takes_key`); Ctrl+C, V and X reach the
//! window as the browser's copy, paste and cut events; a text field of the page's own is not the canvas and keeps its keys.
//!
//! Its files are the page's (`bimcraft_ui_egui::host`). Open, Link, Import CAD, Point Cloud and Export ask the page:
//!
//! ```js
//! app.on_files(onAsk, onWritten, onWanted);
//! // onAsk({id, save, multiple, what, extensions, name, title}): the person wants a file (or, `save`, where to save one).
//! app.give_file("files/doc_1/Plan.dxf", bytes);   // the bytes of a file picked, under a name of the page's
//! app.answer_files(id, ["files/doc_1/Plan.dxf"]); // the names, or null when cancelled; for `save`, the name to save as
//! // onWritten(): what Export wrote is ready
//! app.take_written();     // [{name, bytes}]
//! // onWanted(["files/doc_2/House.ifc"]): the files the model's links read, which the page gives and then
//! app.reload_links();
//! ```
//!
//! A PDF is never read in the editor's own WebAssembly instance, where a panic aborts: a hostile file would end the editor.
//! Import PDF asks the page to read it apart, in a Web Worker of its own that loads this same module and calls `pdf_job`;
//! if the worker dies, only it is lost, and the page answers with an error the editor shows:
//!
//! ```js
//! app.on_pdf(onRead);  // onRead({id, path, job}, bytes): run it in the worker, then
//! // in the worker: import init, { pdf_job } from "./bimcraft_webapp.js"; await init(...); pdf_job(JSON.stringify(job), bytes)
//! app.answer_pdf(id, answerBytes, null);         // what pdf_job gave
//! app.answer_pdf(id, null, "the reader stopped"); // it threw, the worker died or took too long
//! ```
//!
//! A DWG is never decoded in the editor's own instance either until it has been read safely apart, as the desktop reads each
//! one first in a child process: the editor asks the page to read it in a Web Worker of its own that calls `dwg_check`, and
//! reads it itself only once the worker read it unharmed (the decoding is deterministic). One the worker could not read, or
//! that killed it, comes in as a drawing that isn't read, saying why ("This drawing could not be read: …"); a project holding
//! it still opens. Each file is asked for once, by its key, as soon as the editor is given it (Import CAD, a project opened, a
//! change from another copy):
//!
//! ```js
//! app.on_dwg(onRead);  // onRead({key}, bytes): run dwg_check(bytes) in the worker, then
//! app.answer_dwg(key, null);                    // read unharmed
//! app.answer_dwg(key, "the reader stopped");    // it threw, the worker died or took too long
//! ```
//!
//! The model's checks against the firm's rules and the client's brief are the page's (its server runs them after a save);
//! the Checks palette lists them, flagged first, and asks the page to show a rule:
//!
//! ```js
//! app.set_checks(checksJson);  // GET /api/proposals/{id}/checks's answer; null while they are being made again
//! app.on_rule(ruleId => openRule(ruleId));  // Open Rule: the page shows the rule where the project's rules are kept
//! app.on_waive(ask => waive(JSON.parse(ask)));  // {rule, reason}: accept a flag as it is; {rule, reason: null}: undo
//! app.waive_refused(ruleId, why);  // the server would not: its reason, under the check (else set_checks again)
//! ```
//!
//! The page renders (Arqiflow's Render dialog, through Arqina): the Project Browser's Render… on a 3D view or camera, and the
//! View tab's Render, ask it to render that view:
//!
//! ```js
//! app.on_render(ask => openRender(JSON.parse(ask)));  // {view: name ("{3D}" for the default), id, guid (null for a {3D} not
//!                                                     //  made yet), camera: whether it is a camera's}
//! ```
//!
//! A page with a renderer of light offers Realistic among the 3D view's visual styles, and makes its pictures while it is on:
//!
//! ```js
//! app.on_realistic(on => on ? start() : stop());      // null: the style is offered no more
//! const feed = app.light_feed(true);                  // what to draw; with false, what changed since
//! const eye = JSON.parse(app.realistic_eye());        // {n, view, size, eye, ahead, up, focal, flat, shift}, each refresh
//! app.realistic_picture(eye.n, bitmap);               // the picture made by it, copied before this returns
//! ```
//!
//! The page's comments on the model are drawings and pins over the views they are on; the page keeps them, shows their
//! threads and asks for a picture of one as it is added:
//!
//! ```js
//! app.set_comments(json);        // {comments: [{id, number or null, colour: [r, g, b], state, place}], chosen}
//! app.set_comment_tool(json);    // {tool: "pin"|"pen"|"line"|"arrow"|"box"|"ellipse"|"cloud"|"text", colour: [r, g, b]} or null
//! app.on_comment(ask => heard(JSON.parse(ask)));  // {open: id}, {placed: place, screen: [left, top, width, height]},
//!                                                 // {tool: name}, {undo: true}, {cancel: true} (Esc), or
//!                                                 // {view: [left, top, width, height], kind: "plan"|"ceiling"|"section"|
//!                                                 // "elevation"|"sheet"|"schedule"|"3d"|null}: where the view is, in the
//!                                                 // canvas's CSS pixels, and its kind, at once and whenever either changes
//! app.show_comment(id);                           // true: its place is brought on screen, its view opened
//! app.comment_picture(id, png => keep(png));      // the view as drawn with that comment alone, cropped round it (a
//!                                                 // Uint8Array), or undefined; give the comment to set_comments first
//! ```
#![cfg(target_arch = "wasm32")]
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::Rc;
use std::sync::Arc;

use bimcraft_core::engine::Session;
use bimcraft_core::ids::Guid;
use bimcraft_core::model::Model;
use bimcraft_core::sync::{self, Changes};
use bimcraft_ui_egui::BimApp;
use bimcraft_ui_egui::host::{Controls, HostLook, Skin, Waive, editor_takes_key};
use bimcraft_ui_egui::hostview::ContextKey;
/// The engine on its own, with no window (crates/web): what a page's model worker and the server run, from this same file.
pub use bimcraft_web::{Engine, add_font, has_font, project_text};
use eframe::wgpu;
use serde_json::Value;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;

/// The interface and what the page hears from it: a change to the model, Save, and its files.
struct Host {
    app: BimApp,
    /// The model as last seen after a frame, and how many times it has changed since the start.
    seen: Arc<Model>,
    changes: Rc<Cell<u64>>,
    on_save: Option<js_sys::Function>,
    on_change: Option<js_sys::Function>,
    files: Rc<RefCell<FileHooks>>,
    /// What the page hears of what the person sees, what that was last, and since when it has held still (egui's clock).
    on_context: Rc<RefCell<Option<js_sys::Function>>>,
    context_seen: ContextKey,
    context_since: Option<f64>,
    /// Called with a rule's id when the person asks to see it (the Checks palette's Open Rule).
    on_rule: Rc<RefCell<Option<js_sys::Function>>>,
    /// Called with `{rule, reason}` when the person waives a check, `reason` null to take a waiver back.
    on_waive: Rc<RefCell<Option<js_sys::Function>>>,
    /// Called with `{view, id, guid, camera}` when the person asks to render a 3D view.
    on_render: Rc<RefCell<Option<js_sys::Function>>>,
    /// Called with whether the 3D view is to be Realistic, as the person turns it on and off.
    on_realistic: Rc<RefCell<Option<js_sys::Function>>>,
    /// Called with what the person did with the page's comments.
    on_comment: Rc<RefCell<Option<js_sys::Function>>>,
    /// The pictures of comments asked for and not yet answered.
    pictures: Pictures,
    /// Called with `({id, path, job}, bytes)` to read a PDF apart, in the page's worker.
    on_pdf: Rc<RefCell<Option<js_sys::Function>>>,
    /// Called with `({key}, bytes)` to read a DWG apart, in the page's worker.
    on_dwg: Rc<RefCell<Option<js_sys::Function>>>,
}

/// How long what the person sees must hold still before the page is told it changed, seconds: a pan or a zoom is one change.
const CONTEXT_AFTER: f64 = 0.25;

/// What the page hears of files, and what it was last told.
#[derive(Default)]
struct FileHooks {
    on_ask: Option<js_sys::Function>,
    on_written: Option<js_sys::Function>,
    on_wanted: Option<js_sys::Function>,
    /// The ask last told, so each is told once.
    asked: u64,
    /// The files the links want, as last told.
    wanted: Vec<String>,
}

impl Host {
    /// After a frame: tells the page, once what the person sees has held still for a moment, that it changed.
    fn tell_context(&mut self, ui: &egui::Ui) {
        let key = self.app.host_context_key();
        let now = ui.input(|i| i.time);
        if key != self.context_seen {
            self.context_seen = key;
            self.context_since = Some(now);
        }
        let Some(since) = self.context_since else { return };
        let wait = CONTEXT_AFTER - (now - since);
        if wait > 0.0 {
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(wait + 0.01));
        } else {
            self.context_since = None;
            later(self.on_context.borrow().clone(), None);
        }
    }

    /// After a frame: tells the page of a new ask for a file, of files written for it, and of files its links want.
    fn tell_files(&mut self) {
        let mut hooks = self.files.borrow_mut();
        if let Some(r) = self.app.file_request()
            && r.id != hooks.asked
        {
            hooks.asked = r.id;
            let ask = serde_json::json!({
                "id": r.id, "save": r.save, "multiple": r.multiple, "what": r.what, "extensions": r.extensions,
                "name": r.name, "title": r.title,
            });
            later_with(hooks.on_ask.clone(), JsValue::from_str(&ask.to_string()));
        }
        if self.app.has_written() {
            later_with(hooks.on_written.clone(), JsValue::UNDEFINED);
        }
        let wanted = self.app.files_wanted();
        if wanted != hooks.wanted {
            hooks.wanted = wanted;
            if !hooks.wanted.is_empty() {
                later_with(hooks.on_wanted.clone(), JsValue::from_str(&Value::from(hooks.wanted.clone()).to_string()));
            }
        }
    }
}

impl Host {
    /// After a frame: hands the page each ask to read a PDF apart. With no one to read it, the ask is answered with an
    /// error at once: the editor never reads one itself.
    fn tell_pdf(&mut self) {
        for r in self.app.take_pdf_requests() {
            let Some(f) = self.on_pdf.borrow().clone() else {
                self.app.answer_pdf_request(r.id, Err("this page reads no PDF files".into()));
                continue;
            };
            let job: Value = serde_json::from_str(&r.job).unwrap_or(Value::Null);
            let ask = serde_json::json!({"id": r.id, "path": r.path, "job": job}).to_string();
            let bytes = js_sys::Uint8Array::from(r.bytes.as_slice());
            wasm_bindgen_futures::spawn_local(async move {
                let ask = js_sys::JSON::parse(&ask).unwrap_or(JsValue::NULL);
                let _ = f.call2(&JsValue::NULL, &ask, &bytes);
            });
        }
    }
}

impl Host {
    /// After a frame: hands the page each DWG to read apart first. With no one to read it, it is answered at once as one that
    /// can't be read: the editor never decodes a DWG not read apart.
    fn tell_dwg(&mut self) {
        for (key, bytes) in self.app.take_dwg_requests() {
            let Some(f) = self.on_dwg.borrow().clone() else {
                self.app.answer_dwg_request(&key, Err("this page reads no DWG files".into()));
                continue;
            };
            let ask = serde_json::json!({"key": key}).to_string();
            let bytes = js_sys::Uint8Array::from(bytes.as_slice());
            wasm_bindgen_futures::spawn_local(async move {
                let ask = js_sys::JSON::parse(&ask).unwrap_or(JsValue::NULL);
                let _ = f.call2(&JsValue::NULL, &ask, &bytes);
            });
        }
    }
}

impl Host {
    /// After a frame: hands the page the pictures of comments that are answered.
    fn tell_pictures(&mut self) {
        for (ticket, png) in self.app.take_comment_pictures() {
            answer(&self.pictures, ticket, png);
        }
    }
}

/// The pictures asked for, each by the window's ticket with what the page hears it by.
type Pictures = Rc<RefCell<Vec<(u64, js_sys::Function)>>>;

/// How long a picture is waited for, in milliseconds.
const PICTURE_WAIT: i32 = 2000;

/// Calls what waits for picture `ticket`, if anything still does, with its PNG or undefined.
fn answer(pictures: &Pictures, ticket: u64, png: Option<Vec<u8>>) {
    let asked = {
        let mut waiting = pictures.borrow_mut();
        waiting.iter().position(|(t, _)| *t == ticket).map(|at| waiting.remove(at))
    };
    let png = png.map_or(JsValue::UNDEFINED, |b| js_sys::Uint8Array::from(b.as_slice()).into());
    later_with(asked.map(|(_, f)| f), png);
}

/// Where the browser keeps the window's settings.
const SETTINGS_KEY: &str = "bimcraft.settings";

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

/// The settings this browser kept, if it keeps any (a private window may not).
fn kept_settings() -> Option<String> {
    storage()?.get_item(SETTINGS_KEY).ok().flatten()
}

fn keep_settings(json: &str) {
    if let Some(s) = storage() {
        let _ = s.set_item(SETTINGS_KEY, json);
    }
}

impl eframe::App for Host {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.app.ui(ui, frame);
        if !Arc::ptr_eq(&self.seen, &self.app.session.model) {
            self.seen = Arc::clone(&self.app.session.model);
            self.changes.set(self.changes.get() + 1);
            later(self.on_change.clone(), Some(self.changes.get()));
        }
        if self.app.take_save_request() {
            later(self.on_save.clone(), None);
        }
        self.tell_files();
        self.tell_pdf();
        self.tell_dwg();
        self.tell_context(ui);
        if let Some(settings) = self.app.take_settings_to_keep() {
            keep_settings(&settings);
        }
        if let Some(rule) = self.app.take_rule_request() {
            later_with(self.on_rule.borrow().clone(), JsValue::from_str(&rule));
        }
        if let Some(w) = self.app.take_waive_request() {
            let ask = match w {
                Waive::Add { rule, reason } => serde_json::json!({"rule": rule, "reason": reason}),
                Waive::Remove { rule } => serde_json::json!({"rule": rule, "reason": null}),
            };
            later_with(self.on_waive.borrow().clone(), JsValue::from_str(&ask.to_string()));
        }
        if let Some(r) = self.app.take_render_request() {
            let ask = serde_json::json!({"view": r.view, "id": r.id, "guid": r.guid, "camera": r.camera});
            later_with(self.on_render.borrow().clone(), JsValue::from_str(&ask.to_string()));
        }
        if let Some(on) = self.app.take_realistic_turned() {
            later_with(self.on_realistic.borrow().clone(), JsValue::from_bool(on));
        }
        for ask in self.app.take_comment_asks() {
            later_with(self.on_comment.borrow().clone(), JsValue::from_str(&ask.to_string()));
        }
        self.tell_pictures();
    }

    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        self.app.raw_input_hook(ctx, raw);
    }

    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

/// Calls `f` once the frame is over: the page's callback may well ask the interface for its model, which it can't give while
/// it draws.
fn later(f: Option<js_sys::Function>, arg: Option<u64>) {
    let Some(f) = f else { return };
    wasm_bindgen_futures::spawn_local(async move {
        let _ = match arg {
            Some(n) => f.call1(&JsValue::NULL, &JsValue::from_f64(n as f64)),
            None => f.call0(&JsValue::NULL),
        };
    });
}

/// Calls `f` with `arg` once the frame is over, as [`later`] does.
fn later_with(f: Option<js_sys::Function>, arg: JsValue) {
    let Some(f) = f else { return };
    wasm_bindgen_futures::spawn_local(async move {
        let _ = f.call1(&JsValue::NULL, &arg);
    });
}

fn err(e: impl std::fmt::Display) -> JsValue {
    JsValue::from_str(&e.to_string())
}

/// Does a PDF job (`{"job": "outline"}`, `{"job": "thumbnail", "page", "side"}` or `{"job": "page", "page", "dpi"}`) on a
/// file's `bytes`, its answer as bytes for `WebApp.answer_pdf`: what the page's worker calls, in an instance of this module
/// of its own (a panic there aborts only the worker).
#[wasm_bindgen]
pub fn pdf_job(job: &str, bytes: Vec<u8>) -> Result<Vec<u8>, JsValue> {
    let job: bimcraft_core::raster::PdfJob = serde_json::from_str(job).map_err(err)?;
    bimcraft_core::raster::run_pdf_job(&job, bytes).map_err(err)
}

/// Decodes a DWG file's `bytes` as the editor will (`dxf::dwg::probe`, the third-party decoder, where a hostile file can
/// panic): what the page's worker calls, in an instance of this module of its own, before the editor reads the file itself
/// (a panic there aborts only the worker). Its notes (what the decoder left out) as JSON, or why it can't be read.
#[wasm_bindgen]
pub fn dwg_check(bytes: Vec<u8>) -> Result<String, JsValue> {
    let notes = bimcraft_core::dxf::dwg::probe(&bytes).map_err(err)?;
    Ok(Value::from(notes).to_string())
}

/// BIMCraft's sample house as a project file, to start on.
#[wasm_bindgen]
pub fn sample_project() -> Result<String, JsValue> {
    let mut session = Session::new();
    session.script(bimcraft_core::sample::SAMPLE).map_err(err)?;
    session.model.to_json().map_err(err)
}

/// The page's fonts: the bytes of its sans and of its monospace.
type PageFonts = (Option<Vec<u8>>, Option<Vec<u8>>);

/// The canvas the editor's keys are held on, and the listener that holds them.
type KeyHold = (web_sys::HtmlCanvasElement, Closure<dyn FnMut(web_sys::KeyboardEvent)>);

#[wasm_bindgen]
pub struct WebApp {
    runner: eframe::WebRunner,
    ctx: Rc<RefCell<Option<egui::Context>>>,
    changes: Rc<Cell<u64>>,
    /// The model `project` last gave, which `saved` marks as saved.
    given: RefCell<Option<Arc<Model>>>,
    /// The look asked for, kept for the start when asked before it or while it is under way.
    look: Rc<RefCell<Option<HostLook>>>,
    /// The page's fonts, kept for the start when given before it or while it is under way: its sans and its monospace.
    fonts: Rc<RefCell<PageFonts>>,
    /// What the page hears of files, set before the start or after it.
    files: Rc<RefCell<FileHooks>>,
    /// What the page hears of what the person sees, set before the start or after it.
    on_context: Rc<RefCell<Option<js_sys::Function>>>,
    /// The canvas the editor's keys are held on, and the listener that holds them (taken off when the interface is stopped).
    keys: RefCell<Option<KeyHold>>,
    /// The model as `take_changes` last gave it, with the others' changes since: what changed here since is this person's,
    /// not sent yet.
    sent: RefCell<Option<Arc<Model>>>,
    /// The checks the page gave, kept for the start when given before it or while it is under way.
    checks: Rc<RefCell<Option<String>>>,
    /// What the page hears when the person asks to see a rule.
    on_rule: Rc<RefCell<Option<js_sys::Function>>>,
    /// What the page hears when the person waives a check, or takes a waiver back.
    on_waive: Rc<RefCell<Option<js_sys::Function>>>,
    /// What the page hears when the person asks to render a 3D view.
    on_render: Rc<RefCell<Option<js_sys::Function>>>,
    on_realistic: Rc<RefCell<Option<js_sys::Function>>>,
    /// What the page hears of its comments: a pin clicked, a place for a new one.
    on_comment: Rc<RefCell<Option<js_sys::Function>>>,
    /// The pictures of comments the page waits for.
    pictures: Pictures,
    /// What the page is asked to read a PDF apart with.
    on_pdf: Rc<RefCell<Option<js_sys::Function>>>,
    /// What the page is asked to read a DWG apart with.
    on_dwg: Rc<RefCell<Option<js_sys::Function>>>,
}

#[wasm_bindgen]
impl WebApp {
    #[wasm_bindgen(constructor)]
    pub fn new() -> WebApp {
        // The editor never decodes a DWG the page has not read apart first.
        bimcraft_core::dxf::dwg::read_elsewhere(true);
        WebApp {
            runner: eframe::WebRunner::new(),
            ctx: Rc::new(RefCell::new(None)),
            changes: Rc::new(Cell::new(0)),
            given: RefCell::new(None),
            look: Rc::new(RefCell::new(None)),
            fonts: Rc::new(RefCell::new((None, None))),
            files: Rc::new(RefCell::new(FileHooks::default())),
            on_context: Rc::new(RefCell::new(None)),
            keys: RefCell::new(None),
            sent: RefCell::new(None),
            checks: Rc::new(RefCell::new(None)),
            on_rule: Rc::new(RefCell::new(None)),
            on_waive: Rc::new(RefCell::new(None)),
            on_render: Rc::new(RefCell::new(None)),
            on_realistic: Rc::new(RefCell::new(None)),
            on_comment: Rc::new(RefCell::new(None)),
            pictures: Pictures::default(),
            on_pdf: Rc::new(RefCell::new(None)),
            on_dwg: Rc::new(RefCell::new(None)),
        }
    }

    /// Starts the interface on `canvas`, on `project` (the .bimcraft JSON), or a new project when none, straight onto its first
    /// floor plan. `on_save` is called on Save (Ctrl+S, the app's Save); `on_change` with the new `rev` when the model changes.
    /// Gives, once it runs, what reading the project said, as `load` does.
    pub async fn start(
        &self,
        canvas: web_sys::HtmlCanvasElement,
        project: Option<String>,
        on_save: Option<js_sys::Function>,
        on_change: Option<js_sys::Function>,
    ) -> Result<String, JsValue> {
        let mut session = Session::new();
        let mut read = bimcraft_core::convert::Read::default();
        if let Some(text) = project.filter(|t| !t.trim().is_empty()) {
            let (model, said) = Model::read_said(&text, &bimcraft_core::memory::Budget::none()).map_err(err)?;
            session.reset(model, None);
            read = said;
        }
        let mut app = BimApp::hosted_on(session);
        // The window's settings (the palettes' layout, the ribbon, the look the person chose) are kept in this browser, as
        // the desktop keeps them in a file: the next project opens as they left the last.
        app.use_page_settings(kept_settings().as_deref());
        *self.sent.borrow_mut() = Some(Arc::clone(&app.session.model));
        let mut host = Host {
            seen: Arc::clone(&app.session.model),
            app,
            changes: Rc::clone(&self.changes),
            on_save,
            on_change,
            files: Rc::clone(&self.files),
            on_context: Rc::clone(&self.on_context),
            context_seen: ContextKey::default(),
            context_since: None,
            on_rule: Rc::clone(&self.on_rule),
            on_waive: Rc::clone(&self.on_waive),
            on_render: Rc::clone(&self.on_render),
            on_realistic: Rc::clone(&self.on_realistic),
            on_comment: Rc::clone(&self.on_comment),
            pictures: Rc::clone(&self.pictures),
            on_pdf: Rc::clone(&self.on_pdf),
            on_dwg: Rc::clone(&self.on_dwg),
        };
        self.hold_editor_keys(&canvas)?;
        let ctx = Rc::clone(&self.ctx);
        let (look, fonts, checks) = (Rc::clone(&self.look), Rc::clone(&self.fonts), Rc::clone(&self.checks));
        self.runner
            .start(
                canvas,
                web_options(),
                Box::new(move |cc| {
                    *ctx.borrow_mut() = Some(cc.egui_ctx.clone());
                    // The look and the fonts the page asked for, before the start or while the runner was setting up (until
                    // this runs, the page's set_theme and set_fonts have no window to go to).
                    if let Some(look) = *look.borrow() {
                        host.app.set_host_look(look);
                    }
                    let (sans, mono) = fonts.borrow().clone();
                    host.app.set_host_fonts(sans, mono);
                    if let Some(json) = checks.borrow().as_deref() {
                        let _ = host.app.set_checks(json);
                    }
                    // The 3D view, and the plans' kept triangles, drawn on the card the page draws on (WebGPU; WebGL2 where
                    // there is none, which the 3D view can't use, so it is drawn on the processor there), as the desktop
                    // app does.
                    if let Some(state) = cc.wgpu_render_state.as_ref() {
                        host.app.use_graphics_card(state);
                    }
                    Ok(Box::new(host))
                }),
            )
            .await?;
        Ok(bimcraft_web::read_reply(read))
    }

    /// Keeps the browser from acting on the keys the editor takes while the canvas has the keyboard (`editor_takes_key`): Tab,
    /// Space, Backspace, Delete, the arrows, Ctrl+A, Ctrl+D (a bookmark), Ctrl+Z, Ctrl+Y, Ctrl+S, the function keys. The listener
    /// is on the canvas, so it sees only what the canvas has: the page's own text fields (the agent's box) keep their keys, and
    /// what is typed in a field of the window's own goes through the window's text input, not here.
    fn hold_editor_keys(&self, canvas: &web_sys::HtmlCanvasElement) -> Result<(), JsValue> {
        self.release_editor_keys();
        let hold = Closure::wrap(Box::new(move |e: web_sys::KeyboardEvent| {
            if !e.is_composing() && editor_takes_key(&e.key(), e.ctrl_key() || e.meta_key()) {
                e.prevent_default();
            }
        }) as Box<dyn FnMut(web_sys::KeyboardEvent)>);
        canvas.add_event_listener_with_callback("keydown", hold.as_ref().unchecked_ref())?;
        *self.keys.borrow_mut() = Some((canvas.clone(), hold));
        Ok(())
    }

    fn release_editor_keys(&self) {
        if let Some((canvas, hold)) = self.keys.borrow_mut().take() {
            let _ = canvas.remove_event_listener_with_callback("keydown", hold.as_ref().unchecked_ref());
        }
    }

    /// The interface, between frames; an error once it has crashed, or before it started.
    fn host(&self) -> Result<std::cell::RefMut<'_, Host>, JsValue> {
        self.runner.app_mut::<Host>().ok_or_else(|| err("the interface is not running"))
    }

    fn repaint(&self) {
        if let Some(ctx) = self.ctx.borrow().as_ref() {
            ctx.request_repaint();
        }
    }

    /// The model as the project file (.bimcraft JSON), to save.
    pub fn project(&self) -> Result<String, JsValue> {
        let model = Arc::clone(&self.host()?.app.session.model);
        let text = model.to_json().map_err(err)?;
        *self.given.borrow_mut() = Some(model);
        Ok(text)
    }

    /// What `project` last gave was saved.
    pub fn saved(&self) -> Result<(), JsValue> {
        let given = self.given.borrow_mut().take();
        if let Some(model) = given {
            self.host()?.app.mark_saved(&model);
        }
        Ok(())
    }

    /// How many times the model has changed since the start: commands, undo and redo, the agent's `execute`; not `load`.
    pub fn rev(&self) -> f64 {
        self.changes.get() as f64
    }

    /// Puts `project` (.bimcraft JSON) in place of the model, keeping the views open that it still has; the undo history goes.
    /// Replies `{"left_out": [pointer], "notes": [text]}`: what of it this engine doesn't know, and what bringing it up to date did.
    pub fn load(&self, project: &str) -> Result<String, JsValue> {
        let (model, said) = Model::read_said(project, &bimcraft_core::memory::Budget::none()).map_err(err)?;
        self.put(model)?;
        Ok(bimcraft_web::read_reply(said))
    }

    /// Puts a whole stored model in place of the model, as `load` does a project's text, one from before the conversion brought to
    /// today's shapes: what `Engine.open_entries` takes, and replies. Nothing of it is there to send (`take_changes`).
    pub fn open_entries(&self, entries: &str) -> Result<String, JsValue> {
        let (model, said) = sync::open_text(entries).map_err(err)?;
        self.put(model)?;
        Ok(said.to_json().to_string())
    }

    /// `model` in place of the one shown.
    fn put(&self, model: Model) -> Result<(), JsValue> {
        {
            let mut host = self.host()?;
            host.app.replace_model(model);
            host.seen = Arc::clone(&host.app.session.model);
            *self.sent.borrow_mut() = Some(Arc::clone(&host.app.session.model));
        }
        self.repaint();
        Ok(())
    }

    /// Runs command `name` with `params` (JSON) on the open model, as one undo step: its reply as JSON, or its refusal thrown.
    pub fn execute(&self, name: &str, params: &str) -> Result<String, JsValue> {
        let params: Value =
            if params.trim().is_empty() { Value::Object(Default::default()) } else { serde_json::from_str(params).map_err(err)? };
        let reply = self.host()?.app.execute_for_agent(name, &params);
        self.repaint();
        reply.map(|v| v.to_string()).map_err(err)
    }

    /// Shows the site (`project`, an engine project of it, .bimcraft JSON) around the model, as Revit shows a linked site:
    /// halftone in the plans, sections and 3D, snapped to and never edited. It is the link named "Site", made from text;
    /// given again, the newer site takes its place. Its reply as JSON, or its refusal thrown.
    pub fn link_site(&self, project: &str) -> Result<String, JsValue> {
        self.execute("link", &serde_json::json!({"text": project, "name": SITE}).to_string())
    }

    /// Ids from `start` to `end` (past it) are this copy's to give what this person makes, from now on: they edit together
    /// with others, and an element has the same id in every copy (`bimcraft_core::ids::IdBlocks`). A command that runs out of
    /// them is refused with "needs more element numbers": give more and run it again.
    pub fn give_ids(&self, start: f64, end: f64) -> Result<(), JsValue> {
        self.host()?.app.session.give_ids(start as u64, end as u64).map_err(err)
    }

    /// How many ids are left of those given: ask for more before they run out.
    pub fn ids_left(&self) -> Result<f64, JsValue> {
        Ok(self.host()?.app.session.ids_left() as f64)
    }

    /// What changed in the model since this was last called (or since the start, or `load`), to send to the others editing
    /// it: `{"elements": {guid: json | null}, "project": {key: json | null}, "ids": {guid: id}}`, by GUID, each element as the
    /// file holds it, with its id.
    pub fn take_changes(&self) -> Result<String, JsValue> {
        let now = Arc::clone(&self.host()?.app.session.model);
        let sent = self.sent.borrow_mut().replace(Arc::clone(&now));
        let Some(sent) = sent else { return Ok(Changes::default().to_json()) };
        match sync::changes(&sent, &now) {
            Ok(c) => Ok(c.to_json()),
            Err(e) => {
                *self.sent.borrow_mut() = Some(sent);
                Err(err(e))
            }
        }
    }

    /// Takes in what the others changed (`{"elements": {guid: json | null}, "project": {key: json | null}, "complete"?}`;
    /// `complete`: everything the shared model holds, what it doesn't name being removed). The model is checked: what would
    /// break it is left out and named. This person's changes not taken yet stay as they are, to be sent; their undo stays
    /// theirs. Replies `{"taken": n, "refused": [{what, error}], "fixes": {key: json text}}`: the `fixes` are what this copy tells the room that it did not hear (an entry it had to rename, one it kept because it is in use, a body to take out: none says to take the key out).
    pub fn apply_changes(&self, changes: &str) -> Result<String, JsValue> {
        let c = Changes::read(changes).map_err(err)?;
        let merged = {
            let mut host = self.host()?;
            let now = Arc::clone(&host.app.session.model);
            let sent = self.sent.borrow().clone().unwrap_or_else(|| Arc::clone(&now));
            let mine: BTreeSet<Guid> = sync::changes(&sent, &now).map_err(err)?.elements.into_keys().collect();
            let merged = host.app.merge_remote(&c, &mine).map_err(err)?;
            // What was sent takes the same changes, so that what changed here since is still this person's alone.
            let after = sent.with_changes(&merged.taken, &merged.ids).map(Arc::new).unwrap_or_else(|_| Arc::clone(&host.app.session.model));
            *self.sent.borrow_mut() = Some(after);
            merged
        };
        self.repaint();
        Ok(merged.to_json().to_string())
    }

    /// How this engine tells the others the settings of a project (`bimcraft_core::sync::FORMAT`): a room and a page whose
    /// numbers differ do not edit together.
    pub fn sync_format() -> u32 {
        sync::FORMAT
    }

    /// This person's undo history, to keep outside the page so a reload keeps it (`bimcraft_core::sync::History`, JSON):
    /// their own commands' steps, by GUID.
    pub fn history(&self) -> Result<String, JsValue> {
        Ok(self.host()?.app.session.kept_history().map_err(err)?.to_json())
    }

    /// Puts back a history `history` gave, on the same project opened again, once it says what the room says: what the
    /// others changed since is brought to every step, so undo takes back this person's own work alone. The model stays as
    /// it is. Replies `{"undo": n, "redo": n}`, or throws (another project's history).
    pub fn restore_history(&self, history: &str) -> Result<String, JsValue> {
        let h = bimcraft_core::sync::History::read(history).map_err(err)?;
        let (undo, redo) = self.host()?.app.session.restore_history(&h).map_err(err)?;
        self.repaint();
        Ok(serde_json::json!({"undo": undo, "redo": redo}).to_string())
    }

    /// Dresses the interface in the page's look: `{"dark": bool, "compact": bool}` and colours as `"#rrggbb"`: `panel`, `text`,
    /// `accent`, `canvas`, `app_bar`, `app_bar_text`, `border`, `muted`, `bar`, `surface`, `input` (a control's outline), `hover`
    /// (the wash of what is hovered), `context` (the contextual tabs, Revit's green); `"outlined": true` draws the controls as
    /// the page's (outlined, hover a wash), their corners `"radius"` px (6 if not said). Any left out keeps BIMCraft's own.
    pub fn set_theme(&self, theme: &str) -> Result<(), JsValue> {
        let v: Value = serde_json::from_str(theme).map_err(err)?;
        let colour = |key: &str| v.get(key).and_then(Value::as_str).and_then(hex);
        let look = HostLook {
            dark: v.get("dark").and_then(Value::as_bool).unwrap_or(false),
            panel: colour("panel"),
            text: colour("text"),
            accent: colour("accent"),
            canvas: colour("canvas"),
            skin: Skin {
                app_bar: colour("app_bar"),
                app_bar_text: colour("app_bar_text"),
                border: colour("border"),
                muted: colour("muted"),
                bar: colour("bar"),
                surface: colour("surface"),
                input: colour("input"),
                hover: colour("hover"),
                context: colour("context"),
                // Outlined controls and their corners, as the page draws its own: `"outlined": true`, `"radius": 6`.
                controls: v
                    .get("outlined")
                    .and_then(Value::as_bool)
                    .filter(|o| *o)
                    .map(|outlined| Controls { outlined, radius: v.get("radius").and_then(Value::as_u64).map_or(6, |r| r.min(12) as u8) }),
            },
            compact: v.get("compact").and_then(Value::as_bool),
        };
        *self.look.borrow_mut() = Some(look);
        if let Some(mut host) = self.runner.app_mut::<Host>() {
            host.app.set_host_look(look);
        }
        self.repaint();
        Ok(())
    }

    /// The fonts the model's drawings name that could read their text and are not here (a JSON list, as the styles spell
    /// them): old Arabic SHX fonts draw an Arabic letter for each Latin key, and a text in one reads in Arabic once the
    /// page gives the font ([`WebApp::give_font`]), as Arqiflow's drawing viewer is given it. Empty before the start.
    pub fn fonts_missing(&self) -> String {
        let missing = self.runner.app_mut::<Host>().map(|host| host.app.fonts_missing()).unwrap_or_default();
        serde_json::to_string(&missing).unwrap_or_else(|_| "[]".into())
    }

    /// A font file the page gives (the firm's, the computer's, or a stand-in), by its file name: "shx" or "outline";
    /// throws why it was refused. The drawings are drawn again by it. Before or after the start.
    pub fn give_font(&self, name: &str, bytes: &[u8]) -> Result<String, JsValue> {
        let kind = match self.runner.app_mut::<Host>() {
            Some(mut host) => host.app.give_font(name, bytes),
            None => bimcraft_core::dxf::fonts::add(name, bytes),
        }
        .map_err(err)?;
        self.repaint();
        Ok(kind.to_string())
    }

    /// Letters the interface in the page's own fonts: `sans` (variable in weight or not) and `mono`, each the bytes of a
    /// TrueType or OpenType file (not WOFF); none keeps BIMCraft's IBM Plex. Before or after the start.
    pub fn set_fonts(&self, sans: Option<Vec<u8>>, mono: Option<Vec<u8>>) {
        *self.fonts.borrow_mut() = (sans.clone(), mono.clone());
        if let Some(mut host) = self.runner.app_mut::<Host>() {
            host.app.set_host_fonts(sans, mono);
        }
        self.repaint();
    }

    /// Gives the Checks palette the model's checks: the answer of Arqiflow's `GET /api/proposals/{id}/checks`
    /// (`{results, integrity}`, and `error` when the page could not check), or null while they are being made again. Before
    /// or after the start; after it, throws what is not checks.
    pub fn set_checks(&self, checks: Option<String>) -> Result<(), JsValue> {
        let json = checks.unwrap_or_default();
        if let Some(mut host) = self.runner.app_mut::<Host>() {
            host.app.set_checks(&json).map_err(err)?;
        }
        *self.checks.borrow_mut() = Some(json);
        self.repaint();
        Ok(())
    }

    /// What the page hears when the person asks to see a rule (the Checks palette's Open Rule): `on_rule(ruleId)`, once the
    /// frame is over.
    pub fn on_rule(&self, on_rule: Option<js_sys::Function>) {
        *self.on_rule.borrow_mut() = on_rule;
    }

    /// What the page hears when the person waives a flagged check (a reason given) or takes a waiver back: `on_waive(askJson)`,
    /// `{"rule": id, "reason": text}` or `{"rule": id, "reason": null}`, once the frame is over. The page asks its server, then
    /// gives the checks again (`set_checks`), or says why it could not (`waive_refused`).
    pub fn on_waive(&self, on_waive: Option<js_sys::Function>) {
        *self.on_waive.borrow_mut() = on_waive;
    }

    /// What the page hears when the person asks to render a 3D view or camera (the Project Browser's Render…, the View tab's
    /// Render): `on_render(askJson)`, `{"view": name, "id": id, "guid": guid, "camera": bool}` (`id` and `guid` null for a
    /// default `{3D}` not made yet), once the frame is over. The page opens its Render dialog for that view.
    pub fn on_render(&self, on_render: Option<js_sys::Function>) {
        *self.on_render.borrow_mut() = on_render;
    }

    /// The page has a renderer of light: Realistic is among the 3D view's visual styles, and `on_realistic(on)` is called as the
    /// person turns it on and off, once the frame is over. With none, the page has no renderer: the style goes, and is off.
    pub fn on_realistic(&self, on_realistic: Option<js_sys::Function>) -> Result<(), JsValue> {
        let offered = on_realistic.is_some();
        *self.on_realistic.borrow_mut() = on_realistic;
        self.host()?.app.offer_realistic(offered);
        self.repaint();
        Ok(())
    }

    /// The page's comments, drawn as numbered pins on the views they are on: `{"comments": [{"id", "number" (null for the
    /// draft), "colour": [r, g, b], "state": ""|"working"|"ready"|"question", "place"}], "chosen": id or null}`, in place of
    /// those given before. After the start.
    pub fn set_comments(&self, comments: &str) -> Result<(), JsValue> {
        self.host()?.app.set_comments(comments).map_err(err)?;
        self.repaint();
        Ok(())
    }

    /// The page has Visualise, where a shot is framed: with `true` a camera view shows none of its own ways of doing that (its bar's
    /// buttons, Shift+W, Shift+F, flying by the right button, the lens, the exposure, the perspective's correction).
    pub fn visualise_here(&self, here: bool) -> Result<(), JsValue> {
        self.host()?.app.visualise_here(here);
        self.repaint();
        Ok(())
    }

    /// The comment tool in hand: `{"tool": "pin"|"pen"|"line"|"arrow"|"box"|"ellipse"|"cloud"|"text", "colour": [r, g, b]}`,
    /// or undefined for none. With one, a view picks and moves nothing: the hand places and draws comments (`on_comment`).
    pub fn set_comment_tool(&self, tool: Option<String>) -> Result<(), JsValue> {
        self.host()?.app.set_comment_tool(tool.as_deref().unwrap_or("null")).map_err(err)?;
        self.repaint();
        Ok(())
    }

    /// The eye the 3D view wants a picture by (JSON: `BimApp::realistic_eye`), while it shows and is Realistic; else undefined.
    pub fn realistic_eye(&self) -> Result<Option<String>, JsValue> {
        Ok(self.host()?.app.realistic_eye().map(|e| e.to_string()))
    }

    /// The picture made by eye `n`, shown in place of the view's own from the next frame. It is on the window's card before this
    /// returns, and the page's to close. False where the window has no use for it.
    pub fn realistic_picture(&self, n: u32, picture: web_sys::ImageBitmap) -> Result<bool, JsValue> {
        let (width, height) = (picture.width(), picture.height());
        let shown = self.host()?.app.realistic_picture(n, (width, height), |queue, texture| {
            queue.copy_external_image_to_texture(
                &wgpu::CopyExternalImageSourceInfo {
                    source: wgpu::ExternalImageSource::ImageBitmap(picture),
                    origin: wgpu::Origin2d::ZERO,
                    flip_y: false,
                },
                wgpu::CopyExternalImageDestInfo {
                    texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                    color_space: wgpu::PredefinedColorSpace::Srgb,
                    premultiplied_alpha: false,
                },
                wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            );
        });
        if shown {
            self.repaint();
        }
        Ok(shown)
    }

    /// What the page hears of its comments, once the frame is over: `on_comment(askJson)`, `{"open": id}` for a pin or a
    /// drawing clicked, `{"placed": place, "screen": [left, top, width, height]}` for a place clicked or a stroke drawn
    /// (`screen` in the canvas's CSS pixels), `{"tool": name}` for a tool's letter ("select" among them), `{"undo": true}`
    /// for Ctrl+Z with a draft, `{"cancel": true}` when Esc put the tool down, and `{"view": [left, top, width, height], "kind": kind}`
    /// for the part of the canvas the views are in, under their tabs and clear of the palettes: once, and as it changes.
    pub fn on_comment(&self, on_comment: Option<js_sys::Function>) {
        let listens = on_comment.is_some();
        *self.on_comment.borrow_mut() = on_comment;
        if listens && let Ok(mut host) = self.host() {
            host.app.tell_comment_view();
            self.repaint();
        }
    }

    /// Shows where comment `id` is, opening its view if need be. False when there is no such comment or its view is gone.
    pub fn show_comment(&self, id: &str) -> Result<bool, JsValue> {
        let shown = self.host()?.app.show_comment(id);
        self.repaint();
        Ok(shown)
    }

    /// A picture of comment `id` on the view shown: `on_png(png)`, once, with a PNG (a Uint8Array) of the view as drawn with
    /// that comment and no other, cropped round it; or undefined when there is none such or it is not on the view, when
    /// another is asked for before it is taken, and when no frame is drawn within two seconds (a hidden tab).
    pub fn comment_picture(&self, id: &str, on_png: js_sys::Function) -> Result<(), JsValue> {
        let ticket = {
            let mut host = self.host()?;
            let ticket = host.app.comment_picture(id);
            self.pictures.borrow_mut().push((ticket, on_png));
            host.tell_pictures();
            ticket
        };
        // A hidden tab draws no frame to give it up in, so a timer of the page's does.
        let (runner, pictures) = (self.runner.clone(), Rc::clone(&self.pictures));
        let give_up = Closure::once_into_js(move || {
            if let Some(mut host) = runner.app_mut::<Host>() {
                host.app.give_up_comment_picture(ticket);
                host.tell_pictures();
            }
            // Still waiting: the interface stopped or crashed since.
            answer(&pictures, ticket, None);
        });
        let window = web_sys::window().ok_or_else(|| err("there is no window"))?;
        window.set_timeout_with_callback_and_timeout_and_arguments_0(give_up.unchecked_ref(), PICTURE_WAIT)?;
        self.repaint();
        Ok(())
    }

    /// The page could not make or take back the waiver of `rule`: `why` (its server's reason), shown under the check.
    pub fn waive_refused(&self, rule: &str, why: &str) -> Result<(), JsValue> {
        self.host()?.app.waive_refused(rule, why);
        self.repaint();
        Ok(())
    }

    /// What the page hears of files: `on_ask(askJson)` when the person wants a file, or where to save one; `on_written()` when
    /// Export wrote something for it to take; `on_wanted(namesJson)` with the files the model's links read and have not, after
    /// the start and each `load`. Each is called once the frame is over.
    pub fn on_files(&self, on_ask: Option<js_sys::Function>, on_written: Option<js_sys::Function>, on_wanted: Option<js_sys::Function>) {
        let mut hooks = self.files.borrow_mut();
        (hooks.on_ask, hooks.on_written, hooks.on_wanted) = (on_ask, on_written, on_wanted);
        hooks.wanted.clear();
        drop(hooks);
        self.repaint();
    }

    /// How the page reads a PDF apart from the editor: `on_read({id, path, job}, bytes)` runs `pdf_job(JSON.stringify(job),
    /// bytes)` in a Web Worker of its own and answers with `answer_pdf`. Until it is set, Import PDF says the file can't be
    /// read.
    pub fn on_pdf(&self, on_read: Option<js_sys::Function>) {
        *self.on_pdf.borrow_mut() = on_read;
        self.repaint();
    }

    /// Answers the ask to read a PDF `id`: what `pdf_job` gave (`bytes`), or why there is nothing (`error`: it threw, or its
    /// worker died or took too long).
    pub fn answer_pdf(&self, id: f64, bytes: Option<Vec<u8>>, error: Option<String>) -> Result<(), JsValue> {
        let answer = match bytes {
            Some(b) if error.is_none() => Ok(b),
            _ => Err(error.unwrap_or_else(|| "the reader gave nothing".into())),
        };
        self.host()?.app.answer_pdf_request(id as u64, answer);
        self.repaint();
        Ok(())
    }

    /// How the page reads a DWG apart before the editor reads it: `on_read({key}, bytes)` runs `dwg_check(bytes)` in a Web
    /// Worker of its own and answers with `answer_dwg`. Until it is set, every DWG comes in as one that can't be read. Set it
    /// before `start`, so a project holding a DWG has it read.
    pub fn on_dwg(&self, on_read: Option<js_sys::Function>) {
        *self.on_dwg.borrow_mut() = on_read;
        self.repaint();
    }

    /// Answers the ask to read DWG `key` apart: read unharmed (`error` null), or why not (`dwg_check` threw, or its worker
    /// died or took too long). The drawings waiting on it are read and drawn, or say they couldn't be.
    pub fn answer_dwg(&self, key: &str, error: Option<String>) -> Result<(), JsValue> {
        let answer = match error {
            None => Ok(()),
            Some(e) => Err(e),
        };
        {
            let mut host = self.host()?;
            host.app.answer_dwg_request(key, answer);
            host.seen = Arc::clone(&host.app.session.model);
        }
        self.repaint();
        Ok(())
    }

    /// The ask for a file open now, as `on_ask` gave it; null when there is none.
    pub fn file_request(&self) -> Result<Option<String>, JsValue> {
        Ok(self.host()?.app.file_request().map(|r| {
            serde_json::json!({
                "id": r.id, "save": r.save, "multiple": r.multiple, "what": r.what, "extensions": r.extensions,
                "name": r.name, "title": r.title,
            })
            .to_string()
        }))
    }

    /// Gives the interface the file `name` (a name of the page's, ending in its kind: "files/doc_1/Plan.dxf"), its `bytes`,
    /// read as the file at that path would be.
    pub fn give_file(&self, name: &str, bytes: Vec<u8>) -> Result<(), JsValue> {
        self.host()?.app.give_file(name, bytes);
        Ok(())
    }

    /// Answers ask `id`: `names` (JSON, a list of the names given), or null when the person cancelled. For a `save`, the one
    /// name to save as; what is written comes to `on_written`.
    pub fn answer_files(&self, id: f64, names: Option<String>) -> Result<(), JsValue> {
        let names: Option<Vec<String>> = match names.filter(|n| !n.trim().is_empty() && n.trim() != "null") {
            Some(text) => Some(serde_json::from_str(&text).map_err(err)?),
            None => None,
        };
        self.host()?.app.answer_file_request(id as u64, names);
        self.repaint();
        Ok(())
    }

    /// What was written for the page since the last call: `[{name, bytes}]`, `bytes` a Uint8Array.
    pub fn take_written(&self) -> Result<js_sys::Array, JsValue> {
        let out = js_sys::Array::new();
        for (name, bytes) in self.host()?.app.take_written() {
            let o = js_sys::Object::new();
            js_sys::Reflect::set(&o, &"name".into(), &JsValue::from_str(&name))?;
            js_sys::Reflect::set(&o, &"bytes".into(), &js_sys::Uint8Array::from(bytes.as_slice()))?;
            out.push(&o);
        }
        Ok(out)
    }

    /// The files the model's links read and have not (JSON, a list of names): the page gives them, then `reload_links`.
    pub fn files_wanted(&self) -> Result<String, JsValue> {
        Ok(Value::from(self.host()?.app.files_wanted()).to_string())
    }

    /// Reads the links' files again, from those given: `{reloaded, failed}` as JSON. No change of the person's.
    pub fn reload_links(&self) -> Result<String, JsValue> {
        let reply = {
            let mut host = self.host()?;
            let reply = host.app.reload_links();
            host.seen = Arc::clone(&host.app.session.model);
            reply
        };
        self.repaint();
        reply.map(|v| v.to_string()).map_err(err)
    }

    /// What the page hears of what the person sees: `on_context()` once it has held still for a quarter of a second after a
    /// change of the selection, the active view or where it looks (and once at the start), after the frame; the page then
    /// asks `context`. None stops it. Before or after the start.
    pub fn on_context(&self, on_context: Option<js_sys::Function>) {
        *self.on_context.borrow_mut() = on_context;
        self.repaint();
    }

    /// What the person sees now, as JSON: `{"selection": [{id, guid, category, name}], "count", "view": {id, name, kind, level?,
    /// number?}, "camera": ...}`: the elements selected (the first 500; `count` says how many), the active view, and the part of
    /// it on screen (`visible`, in the view's own millimetres, and its `scale` in pixels a millimetre) or, in 3D, where it looks.
    pub fn context(&self) -> Result<String, JsValue> {
        Ok(self.host()?.app.host_context().to_string())
    }

    /// Selects what `ids` names (ids, GUIDs or IFC GlobalIds, apart by spaces or commas) in the window, as the person would pick
    /// them: in place of what was selected, or added to it with `add`; empty, none. With `show` the plan that shows them opens,
    /// zoomed to them. No command runs and the model does not change. Replies `{"selected", "ids", "missing"}`.
    pub fn select(&self, ids: &str, add: bool, show: bool) -> Result<String, JsValue> {
        let reply = self.host()?.app.host_select(ids, add, show);
        self.repaint();
        Ok(reply.to_string())
    }

    /// Opens a view in the window, as the person opens it from the Project Browser: by a level's name (its floor plan; with
    /// `ceiling`, its ceiling plan), a plan view's, section's, elevation's or schedule's name, a sheet's number, `3D`, or an id.
    /// Replies with the context that follows, or throws, naming the views there are.
    pub fn open_view(&self, view: &str, ceiling: bool) -> Result<String, JsValue> {
        let reply = self.host()?.app.host_open_view(view, ceiling).map_err(err);
        self.repaint();
        reply.map(|v| v.to_string())
    }

    /// What the 3D view shows, as a renderer of light takes it (`bimcraft_core::feed`): everything with `whole` or the first
    /// time, else what changed since this was last called. Undefined while the 3D view has no scene of the model as it is, and
    /// where nothing changed.
    pub fn light_feed(&self, whole: bool) -> Result<Option<Vec<u8>>, JsValue> {
        self.host()?.app.light_feed(whole).map_err(err)
    }

    /// Whether the interface crashed: the page then starts it again from the last saved model.
    pub fn has_panicked(&self) -> bool {
        self.runner.has_panicked()
    }

    /// Stops the interface and lets go of its canvas.
    pub fn destroy(&self) {
        self.release_editor_keys();
        self.runner.destroy();
    }
}

impl Default for WebApp {
    fn default() -> WebApp {
        WebApp::new()
    }
}

/// eframe's web runner on wgpu, asking the card for buffers as big as it has (the desktop app's `limits_for`): the 3D view
/// draws models of any size.
fn web_options() -> eframe::WebOptions {
    let mut options = eframe::WebOptions::default();
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup {
        let asked = Arc::clone(&setup.device_descriptor);
        setup.device_descriptor = Arc::new(move |adapter| {
            let mut descriptor = asked(adapter);
            descriptor.required_limits = bimcraft_ui_egui::limits_for(adapter, descriptor.required_limits);
            descriptor
        });
    }
    options
}

/// The name of the link `WebApp::link_site` makes.
const SITE: &str = "Site";

/// `#rrggbb` as `[r, g, b]`.
fn hex(s: &str) -> Option<[u8; 3]> {
    let s = s.trim().strip_prefix('#')?;
    if s.len() != 6 || !s.is_ascii() {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(s.get(i..i + 2)?, 16).ok();
    Some([byte(0)?, byte(2)?, byte(4)?])
}
