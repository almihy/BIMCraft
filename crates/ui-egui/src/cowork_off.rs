//! Co-Work is not in this build. What the window asks of it is here: it does nothing, finds nobody and keeps nothing.
//! The window mounts this file as `cowork`.
// The window matches on a session that never starts and keeps a dialog that never opens.
#![allow(dead_code)]

use std::convert::Infallible;

use bimcraft_core::engine::Session;
use bimcraft_core::geom::P2;
use bimcraft_core::model::{Id, Model};
use bimcraft_core::render::{Drawing, View};
use bimcraft_core::view3d::{P3, Scene};
use egui::{Context, Painter, Pos2, Rect, Ui};
use serde_json::Value;

use crate::BimApp;

/// A session with others. There is never one: neither side holds a value that can be made.
pub enum Live {
    Host(Hosting),
    Guest(Joined),
}

/// The host's side of a session.
pub struct Hosting(Infallible);

impl Hosting {
    pub fn name(&self) -> &str {
        match self.0 {}
    }

    pub fn people(&self) -> Vec<(u32, String)> {
        match self.0 {}
    }
}

/// A guest's side of a session.
pub struct Joined(Infallible);

/// A step of a guest's own, as the host names it.
pub struct Named {
    pub label: String,
    pub made: Vec<(String, usize)>,
    pub removed: Vec<(String, usize)>,
}

impl Joined {
    pub fn exec(&mut self, _session: &mut Session, _command: &str, _params: &Value) -> Result<Value, String> {
        match self.0 {}
    }

    pub fn batch(&mut self, _session: &mut Session, _label: &str, _commands: &[(&str, Value)]) -> Result<Vec<Value>, String> {
        match self.0 {}
    }

    pub fn script(&mut self, _session: &mut Session, _text: &str) -> Result<Vec<Value>, String> {
        match self.0 {}
    }

    pub fn history(&self, _redo: bool) -> &[Named] {
        match self.0 {}
    }
}

/// The settings file's part: there is nothing to keep.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Prefs {}

impl Prefs {
    pub fn to_json(&self) -> Value {
        Value::Null
    }

    pub fn from_json(_v: &Value, base: Prefs) -> Prefs {
        base
    }
}

/// The dialog, which never opens.
pub struct Dialog(Infallible);

/// What the window keeps of the others and of its own presence.
#[derive(Default)]
pub struct Seen {
    /// The pointer on a plan: the plan's key and the model point under it.
    pub(crate) pointer: Option<(Id, P2)>,
}

/// The session's shared chat.
#[derive(Default)]
pub struct Ai {}

/// The others on a plan, a section or a sheet: nobody.
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_plan(
    _p: &Painter,
    _live: &Option<Live>,
    _seen: &Seen,
    _m: &Model,
    _on: (&str, Id),
    _rect: Rect,
    _view: &View,
    _d: (&Drawing, crate::canvas::Place),
) {
}

/// The others in the 3D view: nobody.
pub(crate) fn paint_3d(_p: &Painter, _live: &Option<Live>, _seen: &mut Seen, _m: &Model, _scene: &Scene, _screen: &dyn Fn(P3) -> Pos2) {}

impl BimApp {
    pub(crate) fn open_cowork(&mut self) {}

    pub(crate) fn pump_cowork(&mut self, _ctx: &Context) {}

    pub(crate) fn light_refused(&mut self, _error: &str) {}

    pub(crate) fn cowork_title(&self) -> String {
        String::new()
    }

    pub(crate) fn cowork_kept(&mut self, live: Option<Live>) -> Option<Live> {
        live
    }

    pub(crate) fn cowork_window(&mut self, _ctx: &Context) {}

    pub(crate) fn lend_window(&mut self, _ctx: &Context) {}

    pub(crate) fn quit_window(&mut self, _ctx: &Context) {}

    pub(crate) fn knock_window(&mut self, _ctx: &Context) {}

    pub(crate) fn cowork_indicator(&mut self, _ui: &mut Ui) {}

    pub(crate) fn held_by_others(&self, _ui: &mut Ui) {}

    /// Whether this window has joined another's project.
    pub(crate) fn guest(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use bimcraft_core::engine::Session;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use crate::{BimApp, TABS, settings, shortcuts};

    fn nowhere(h: &Harness<BimApp>, place: &str) {
        for word in ["Co-Work", "Assistant"] {
            assert!(h.query_all_by_label_contains(word).next().is_none(), "{word} in {place}");
        }
    }

    #[test]
    fn nothing_offers_cowork_or_the_assistant() {
        for word in ["Co-Work", "Assistant"] {
            assert!(!shortcuts::ACTIONS.contains(&word), "{word} in Keyboard Shortcuts");
        }
        for app in [BimApp::new(Session::new()), BimApp::hosted_on(Session::new())] {
            let mut h = Harness::builder()
                .with_size([2400.0, 900.0])
                .with_max_steps(32)
                .with_step_dt(0.25)
                .build_ui_state(|ui, app: &mut BimApp| app.show(ui), app);
            h.run();
            assert!(h.state().palettes().iter().all(|p| p.name() != "Assistant"), "Assistant in the palettes");
            if let Some(file) = h.query_by_label("File") {
                file.click();
            }
            h.run();
            nowhere(&h, "the File menu");
            for entry in TABS {
                h.state_mut().tab = entry.0;
                h.run();
                nowhere(&h, entry.1);
            }
            for page in settings::Page::ALL {
                h.state_mut().settings_page = Some(page);
                h.run();
                nowhere(&h, page.name());
            }
        }
    }
}
