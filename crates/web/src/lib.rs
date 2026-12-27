//! BIMCraft's engine in the browser: a session the page sends commands to, as the CLI and MCP do.
use std::sync::Arc;

use bimcraft_core::engine::Session;
use bimcraft_core::sample::SAMPLE;
use bimcraft_core::{gltf, ifc, link, render};
use serde_json::Value;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct Engine {
    s: Session,
}

fn err(e: impl std::fmt::Display) -> JsError {
    JsError::new(&e.to_string())
}

/// A font file a host gives (the firm's, the computer's, or a stand-in), by its file name, for every engine of this
/// module: "shx" or "outline", or why it was refused. A drawing's text in an old Arabic SHX font laid out on the keyboard
/// reads in Arabic by it (`bimcraft_core::dxf::fonts`). The fonts a model's drawings lack are [`Engine::fonts_missing`].
#[wasm_bindgen]
pub fn add_font(name: &str, bytes: &[u8]) -> Result<String, JsError> {
    bimcraft_core::dxf::fonts::add(name, bytes).map(str::to_string).map_err(err)
}

/// Whether font `name`, as a text style names it, is here, or is no font a text is read by.
#[wasm_bindgen]
pub fn has_font(name: &str) -> bool {
    bimcraft_core::dxf::fonts::has(name)
}

impl Default for Engine {
    fn default() -> Engine {
        Engine::new()
    }
}

#[wasm_bindgen]
impl Engine {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Engine {
        Engine { s: Session::new() }
    }

    /// Runs one command (`name`, its params as JSON); its reply as JSON.
    pub fn execute(&mut self, name: &str, params: &str) -> Result<String, JsError> {
        let p: Value =
            if params.trim().is_empty() { Value::Object(Default::default()) } else { serde_json::from_str(params).map_err(err)? };
        self.s.execute(name, &p).map(|v| v.to_string()).map_err(err)
    }

    /// The fonts the model's drawings name that could read their text and are not here (a JSON list, as the styles
    /// spell them): what a host finds and gives with [`add_font`].
    pub fn fonts_missing(&self) -> String {
        let missing = bimcraft_core::dxf::fonts::missing(self.s.model.cads.values().map(|c| c.dxf()));
        serde_json::to_string(&missing).unwrap_or_else(|_| "[]".into())
    }

    /// Runs a script: one `ID {json}` per line.
    pub fn script(&mut self, text: &str) -> Result<String, JsError> {
        self.s.script(text).map(|v| Value::Array(v).to_string()).map_err(err)
    }

    /// Links the project `project` (its .bimcraft JSON) under `name`, a reference drawn halftone in the plans, sections and
    /// 3D and never edited: the `link {text, name}` command, an undo step. Linked again under the same name, the newer text
    /// takes its place. Its reply as JSON (`id`, `name`, `elements`, `replaced`).
    pub fn link_text(&mut self, name: &str, project: &str) -> Result<String, JsError> {
        let p = serde_json::json!({"text": project, "name": name});
        self.s.execute("link", &p).map(|v| v.to_string()).map_err(err)
    }

    /// Gives the engine the file `name` (a path as the server names its files: "files/doc_1/Plan.dxf"), its `bytes`: a command
    /// that reads a file (`open`, `link`, `insert`, `import_cad`, `point_cloud`, a material's picture) reads it from there.
    pub fn give_file(&mut self, name: &str, bytes: Vec<u8>) {
        self.s.files.give(name, bytes);
    }

    /// Lets go of the file given as `name`, or of all of them when it is empty.
    pub fn forget_files(&mut self, name: &str) {
        self.s.files.forget(Some(name).filter(|n| !n.is_empty()));
    }

    /// What the commands wrote since the last call (`save` as IFC, glTF, PDF, PNG or SVG; `render` to a path), in place of
    /// files on disk: `[{name, bytes}]`, `bytes` a Uint8Array.
    pub fn take_written(&mut self) -> js_sys::Array {
        let out = js_sys::Array::new();
        for (name, bytes) in self.s.files.take_written() {
            let o = js_sys::Object::new();
            let _ = js_sys::Reflect::set(&o, &"name".into(), &JsValue::from_str(&name));
            let _ = js_sys::Reflect::set(&o, &"bytes".into(), &js_sys::Uint8Array::from(bytes.as_slice()));
            out.push(&o);
        }
        out
    }

    /// Builds the sample house.
    pub fn sample(&mut self) -> Result<(), JsError> {
        self.s.script(SAMPLE).map(|_| ()).map_err(err)
    }

    /// Every command and its parameters, as JSON.
    pub fn commands(&self) -> String {
        self.s.catalog().to_string()
    }

    /// The plan of a level (by name; the lowest when empty) as SVG.
    pub fn plan_svg(&self, level: &str, width: u32, height: u32) -> Result<String, JsError> {
        let m = link::seen(&self.s.model);
        let levels = m.levels();
        let id = if level.is_empty() {
            levels.first().map(|(id, _)| *id)
        } else {
            levels.iter().find(|(_, l)| l.name == level).map(|(id, _)| *id)
        };
        let id = id.ok_or_else(|| err("no such level"))?;
        Ok(render::svg(&render::plan(&m, id, width, height)))
    }

    /// The model's views a sheet places, in element order, its plan views, then its sections, then its elevations:
    /// `[{"guid", "name", "kind", "level", "scale", "crop"}]`, `kind` "plan", "section" or "elevation", `level` a plan
    /// view's level's name (null for the others), `scale` the n of its 1 : n and `crop` its crop region (a plan's
    /// `[[x, y], [x, y]]`, mm; a section's `[bottom, top]` heights) or null. A level's own plan is not one of them:
    /// `levels` names those.
    pub fn views(&self) -> String {
        let m = &self.s.model;
        let levels = m.levels();
        let scale = |id| bimcraft_core::graphics::scale_of(m, id);
        let plans = m.rare("planview").into_iter().filter_map(|id| {
            let v = m.plan_view(id)?;
            let level = levels.iter().find(|(l, _)| m.guid(*l) == v.level).map(|(_, l)| l.name.clone());
            Some(serde_json::json!({
                "guid": m.guid(id), "name": v.name, "kind": "plan", "level": level, "scale": scale(id), "crop": m.crop_of(id),
            }))
        });
        let cuts = ["section", "elevation"].into_iter().flat_map(|kind| {
            m.rare(kind).into_iter().filter_map(move |id| {
                let v = m.section(id)?;
                Some(serde_json::json!({
                    "guid": m.guid(id), "name": v.name, "kind": kind, "level": null, "scale": scale(id), "crop": v.crop,
                }))
            })
        });
        Value::Array(plans.chain(cuts).collect()).to_string()
    }

    /// View `view` as a sheet's viewport shows it, as SVG `width` px across: a plan view, a section or an elevation by its
    /// guid, or a level's own plan by the level's name (or a view by its name), the lowest level's plan when empty; fitted
    /// to its crop at its scale (`render::viewport`), a section's or elevation's picture inside the SVG. `height` 0 makes
    /// the picture the view's own shape. Replies `{"svg", "view": {"scale", "cx", "cy", "width", "height", "angle"}}`: the view it
    /// is drawn through, `scale` pixels to the model's millimetre, (`cx`, `cy`) the model point at its centre (a plan's
    /// mm east and north; a section's along its line from its start, and up) and `angle` how far the plan is turned about it,
    /// degrees counter-clockwise (one oriented to true north; 0 for any other and for a section), which places anything drawn
    /// over it.
    pub fn view_svg(&self, view: &str, width: u32, height: u32) -> Result<String, JsError> {
        let m = link::seen(&self.s.model);
        let id = plan_of(&m, view)?;
        let (d, v) = render::viewport(&m, id, width.max(1), height);
        Ok(serde_json::json!({
            "svg": render::svg(&d),
            "view": {"scale": v.scale, "cx": v.cx, "cy": v.cy, "width": v.width, "height": v.height, "angle": v.angle},
        })
        .to_string())
    }

    /// The plan of a level (by name; the lowest when empty) as PNG.
    pub fn plan_png(&self, level: &str, width: u32, height: u32) -> Result<Vec<u8>, JsError> {
        let m = link::seen(&self.s.model);
        let levels = m.levels();
        let id = if level.is_empty() {
            levels.first().map(|(id, _)| *id)
        } else {
            levels.iter().find(|(_, l)| l.name == level).map(|(id, _)| *id)
        };
        let id = id.ok_or_else(|| err("no such level"))?;
        render::png(&render::plan(&m, id, width, height)).map_err(err)
    }

    /// The levels, lowest first: `[{"name", "elevation"}]` (mm).
    pub fn levels(&self) -> String {
        let levels: Vec<Value> =
            self.s.model.levels().iter().map(|(_, l)| serde_json::json!({"name": l.name, "elevation": l.elevation})).collect();
        Value::Array(levels).to_string()
    }

    /// The 3D scene as glTF binary.
    pub fn glb(&self) -> Result<Vec<u8>, JsError> {
        gltf::export(&link::seen(&self.s.model)).map(|o| o.bytes).map_err(err)
    }

    /// The model as IFC4.
    pub fn ifc(&self) -> String {
        ifc::export(&self.s.model)
    }

    /// The project file (.bimcraft, JSON).
    pub fn project(&self) -> Result<String, JsError> {
        self.s.model.to_json().map_err(err)
    }

    /// Everything the model holds, as changes that make another copy of it say the same (`bimcraft_core::sync`):
    /// `{"elements": {guid: json}, "project": {key: json}, "complete": true, "ids": {guid: id}}`. A link from a project's text
    /// is left out.
    pub fn entries(&self) -> Result<String, JsError> {
        bimcraft_core::sync::entries(&self.s.model).map(|c| c.to_json()).map_err(err)
    }

    /// Ids from `start` to `end` (past it) are this copy's to give what it makes, from now on: it edits together with others,
    /// and an element has the same id in every copy (`bimcraft_core::ids::IdBlocks`). A command that runs out of them is
    /// refused with "needs more element numbers": give more and run it again.
    pub fn give_ids(&mut self, start: f64, end: f64) -> Result<(), JsError> {
        self.s.give_ids(start as u64, end as u64).map_err(err)
    }

    /// How many ids are left of those given: ask for more before they run out.
    pub fn ids_left(&self) -> f64 {
        self.s.ids_left() as f64
    }

    /// Takes in another copy's changes (`{"elements": {guid: json | null}, "project": {key: json | null}, "complete"?, "ids"?:
    /// {guid: id}}`; an element is given the id it is told where that is free): the model checked, and what would break it left out. Replies `{"taken": n, "refused": [{what, error}], "fixes": {key: json text | null}, "kept": [{entry, kind, name, uses}]}`: the `fixes` are what this copy tells the room that it did not hear, and `kept` the entries it kept though they were taken out, because something names them (see `Merged`).
    pub fn apply_changes(&mut self, changes: &str) -> Result<String, JsError> {
        let c = bimcraft_core::sync::Changes::read(changes).map_err(err)?;
        let merged = self.s.merge(&c, &Default::default()).map_err(err)?;
        Ok(merged.to_json().to_string())
    }

    /// How this engine tells another copy of a project its settings (`bimcraft_core::sync::FORMAT`): a room and a page whose
    /// numbers differ do not edit together.
    pub fn sync_format() -> u32 {
        bimcraft_core::sync::FORMAT
    }

    /// What changed from the project `before` (its .bimcraft JSON) to `after`, as another copy is told it: the engine's
    /// `sync::changes`, `{"elements": {guid: json | null}, "project": {key: json | null}}`. A change made outside the room (the
    /// agent's, a save over the API) travels exactly as a page's own does.
    pub fn changes(before: &str, after: &str) -> Result<String, JsError> {
        let (before, _) = bimcraft_core::model::Model::read(before).map_err(err)?;
        let (after, _) = bimcraft_core::model::Model::read(after).map_err(err)?;
        bimcraft_core::sync::changes(&before, &after).map(|c| c.to_json()).map_err(err)
    }

    /// Opens a project from its JSON text. Replies what [`read_reply`] says.
    pub fn open_project(&mut self, text: &str) -> Result<String, JsError> {
        let (m, said) = bimcraft_core::model::Model::read_said(text, &bimcraft_core::memory::Budget::none()).map_err(err)?;
        self.hold(m);
        Ok(read_reply(said))
    }

    /// Opens a whole stored model (`{"elements": {guid: json}, "project": {key: json}, "ids": {guid: id}}`, all of it, as a
    /// host keeps what [`Engine::entries`] gave), one from before the conversion brought to today's shapes
    /// (`bimcraft_core::sync::open`). It takes the place of the project the engine held, with no undo history. Replies
    /// `{"converted", "notes": [text], "left_out": [{what, at, text}], "refused": [{what, error, text}]}`: `what` is the GUID or the
    /// key it was told by, and what is `refused` is not in the model. Thrown only for a text that is no stored model, or one of a
    /// format this engine doesn't read: the engine then holds what it held.
    pub fn open_entries(&mut self, entries: &str) -> Result<String, JsError> {
        let (m, said) = bimcraft_core::sync::open_text(entries).map_err(err)?;
        self.hold(m);
        Ok(said.to_json().to_string())
    }
}

impl Engine {
    /// `m` in place of the project held, nothing to undo. The files given stay: they are given to the engine, not to a project.
    fn hold(&mut self, m: bimcraft_core::model::Model) {
        let files = std::mem::take(&mut self.s.files);
        self.s = Session::new();
        self.s.files = files;
        self.s.model = Arc::new(m);
    }
}

/// What a host is told of a project read: `{"left_out": [pointer], "notes": [text]}`, the fields this engine doesn't know, by their
/// JSON pointers into the text, and what bringing the project up to date did.
pub fn read_reply(said: bimcraft_core::convert::Read) -> String {
    let notes = said.notes.clone();
    serde_json::json!({"left_out": said.pointers(), "notes": notes}).to_string()
}

/// A project file's bytes as its JSON text: a .bimc's or a .bimt's (a zip) unpacked, a .bimcraft's as it is. For what takes a
/// project as text (`open_project`, `link_text`).
#[wasm_bindgen]
pub fn project_text(bytes: Vec<u8>) -> Result<String, JsError> {
    text_of(bytes).map_err(err)
}

fn text_of(bytes: Vec<u8>) -> Result<String, String> {
    bimcraft_core::bimc::unpack(bytes, MAX_PROJECT).map_err(|e| format!("it is not a BIMCraft project: {e}"))
}

/// The most bytes of JSON a zipped project is unpacked to, as the `open` command's here.
const MAX_PROJECT: u64 = if cfg!(target_arch = "wasm32") { 256 << 20 } else { 1 << 30 };

/// The view `view` names: a plan view, section or elevation by its guid, else a level by its name, else a view by its name;
/// the lowest level's plan when it is empty.
fn plan_of(m: &bimcraft_core::model::Model, view: &str) -> Result<bimcraft_core::model::Id, JsError> {
    use bimcraft_core::model::Element;
    let view = view.trim();
    let levels = m.levels();
    let found = if view.is_empty() {
        levels.first().map(|(id, _)| *id)
    } else if let Some(g) = bimcraft_core::ids::Guid::parse(view) {
        m.elements.id(g).filter(|&id| m.plan_level(id).is_some() || m.section(id).is_some())
    } else {
        let named = |(id, e): (&bimcraft_core::model::Id, &Element)| match e {
            Element::PlanView(v) if v.name == view => Some(*id),
            Element::Section(v) | Element::Elevation(v) if v.name == view => Some(*id),
            _ => None,
        };
        levels.iter().find(|(_, l)| l.name == view).map(|(id, _)| *id).or_else(|| m.elements.iter().find_map(named))
    };
    found.ok_or_else(|| err(format!("no view or level `{view}`")))
}

/// The Manifold trial (docs/manifold-trial.md): a 100 mm box minus a cylinder, cut by Manifold running in this module:
/// `{"volume", "triangles"}` as JSON.
#[wasm_bindgen]
pub fn manifold_trial() -> String {
    let t = bimcraft_geom::solid::solid_trial();
    serde_json::json!({ "volume": t.volume, "triangles": t.triangles }).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A saved project given by its text, as a page gives it: it opens with every element its sidecar counts, but the survey
    /// point and the project base point, which are the project's coordinates and no elements.
    #[test]
    fn a_project_given_by_its_text_opens() {
        let packed: &[u8] = include_bytes!("../../core/tests/baseline/saved/ours-33-building.bimcraft.gz");
        let mut text = String::new();
        std::io::Read::read_to_string(&mut flate2::read::GzDecoder::new(packed), &mut text).unwrap();
        let side: Value = serde_json::from_str(include_str!("../../core/tests/baseline/saved/ours-33-building.json")).unwrap();
        let counted: u64 = (side["counts"].as_object().unwrap().iter())
            .filter(|(kind, _)| !["surveypoint", "projectbasepoint"].contains(&kind.as_str()))
            .filter_map(|(_, n)| n.as_u64())
            .sum();
        let mut e = Engine::new();
        e.open_project(&text).unwrap();
        assert_eq!(e.s.model.elements.len() as u64, counted);
    }

    /// The text of a file of the baseline, unpacked.
    fn unpacked(packed: &[u8]) -> String {
        let mut text = String::new();
        std::io::Read::read_to_string(&mut flate2::read::GzDecoder::new(packed), &mut text).unwrap();
        text
    }

    /// A stored model opens whole, as the project's own text does, in place of what the engine held, with the files it was given.
    #[test]
    fn a_stored_model_opens_as_its_project_and_says_what_it_did() {
        let kept = unpacked(include_bytes!("../../core/tests/baseline/saved/today-building-kept.entries.gz"));
        let text = unpacked(include_bytes!("../../core/tests/baseline/saved/today-building.bimcraft.gz"));
        let mut e = Engine::new();
        e.sample().unwrap();
        e.give_file("files/a.txt", b"a".to_vec());
        let said: Value = serde_json::from_str(&e.open_entries(&kept).unwrap()).unwrap();
        assert_eq!(said, serde_json::json!({"converted": true, "left_out": [], "notes": [], "refused": []}));
        assert!(e.s.files.given.has(std::path::Path::new("files/a.txt")));
        assert!(e.s.history().is_empty());
        let mut file = Engine::new();
        let read: Value = serde_json::from_str(&file.open_project(&text).unwrap()).unwrap();
        assert_eq!(read, serde_json::json!({"left_out": [], "notes": []}));
        assert_eq!(e.s.model.elements, file.s.model.elements);
        // What it holds now is opened again as it is.
        let again: Value = serde_json::from_str(&e.open_entries(&e.entries().unwrap()).unwrap()).unwrap();
        assert_eq!(again["converted"], false);
        assert_eq!(e.s.model.elements, file.s.model.elements);
    }

    #[test]
    fn a_projects_file_is_its_text_zipped_or_not() {
        let mut e = Engine::new();
        e.sample().unwrap();
        e.s.files.keep_writes = true;
        e.execute("save", r#"{"path": "out/house.bimc", "compress": true}"#).unwrap();
        let (_, zipped) = e.s.files.take_written().remove(0);
        assert!(zipped.starts_with(b"PK"));
        let text = text_of(zipped).unwrap();
        assert_eq!(text_of(text.clone().into_bytes()).unwrap(), text);
        let mut f = Engine::new();
        f.open_project(&text).unwrap();
        assert_eq!(f.s.model.elements, e.s.model.elements);
        assert!(text_of(b"PK\x03\x04 and no more".to_vec()).is_err());
    }

    /// A slide's plan block names a plan view by its guid, or a level by its name: the views listed, and either drawn with
    /// the view it is drawn through.
    #[test]
    fn a_plan_view_is_listed_and_drawn_with_its_view() {
        let mut e = Engine::new();
        e.sample().unwrap();
        e.execute("duplicate_view", r#"{"name": "Presentation plan"}"#).unwrap();
        let views: Value = serde_json::from_str(&e.views()).unwrap();
        let v = views.as_array().unwrap().iter().find(|v| v["name"] == "Presentation plan").expect("listed");
        assert!(v["level"].is_string() && v["scale"].as_f64().is_some_and(|n| n > 0.0), "{v}");
        let guid = v["guid"].as_str().unwrap();
        for named in [guid, v["level"].as_str().unwrap(), ""] {
            let got: Value = serde_json::from_str(&e.view_svg(named, 1000, 0).unwrap()).unwrap();
            assert!(got["svg"].as_str().unwrap().starts_with("<svg"), "{named}");
            let view = &got["view"];
            assert_eq!(view["width"], 1000);
            assert!(view["height"].as_u64().unwrap() > 0 && view["scale"].as_f64().unwrap() > 0.0, "{view}");
            assert!(view["cx"].is_number() && view["cy"].is_number());
        }
        // A section is listed with its kind and drawn as a sheet draws it: its picture inside the SVG.
        e.execute("section", r#"{"start": [-2000, 3000], "end": [14000, 3000], "name": "Section A"}"#).unwrap();
        let views: Value = serde_json::from_str(&e.views()).unwrap();
        let cut = views.as_array().unwrap().iter().find(|v| v["name"] == "Section A").expect("listed");
        assert_eq!(cut["kind"], "section");
        let got: Value = serde_json::from_str(&e.view_svg(cut["guid"].as_str().unwrap(), 1000, 0).unwrap()).unwrap();
        assert!(got["svg"].as_str().unwrap().contains("<image"), "its picture");
        assert_eq!(got["view"]["width"], 1000);
        assert_eq!(got["view"]["angle"], 0.0);
    }

    /// A plan oriented to true north says how far it is turned: what is placed over it by its view lands where it is drawn.
    #[test]
    fn a_plan_turned_to_true_north_says_its_angle() {
        let mut e = Engine::new();
        e.execute("wall", r#"{"points": [[0, 0], [8000, 0]]}"#).unwrap();
        e.execute("location", r#"{"name": "Internal", "angle": 30}"#).unwrap();
        let view =
            |e: &Engine| -> Value { serde_json::from_str::<Value>(&e.view_svg("Level 1", 1000, 0).unwrap()).unwrap()["view"].clone() };
        let flat = view(&e);
        assert_eq!(flat["angle"], 0.0);
        e.execute("graphics", r#"{"view": "Level 1", "orientation": "true_north"}"#).unwrap();
        let turned = view(&e);
        assert_eq!(turned["angle"], 30.0);
        // The wall rises 30° on screen, so the picture is a taller one.
        assert!(turned["height"].as_u64() > flat["height"].as_u64(), "{flat} {turned}");
    }
}
