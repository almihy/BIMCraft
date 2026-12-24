//! The assistant is not in this build: the person's own agent does its work. What the window asks of it is here, and does
//! nothing. The window mounts this file as `assistant`.
// The window holds the state and asks little of it.
#![allow(dead_code)]

use std::path::PathBuf;

use egui::{Context, Ui};

use crate::BimApp;

/// What the window keeps of the assistant: nothing.
#[derive(Default)]
pub struct State {}

impl State {
    pub(crate) fn project_replaced(&mut self) {}
}

/// The name of an undo step the assistant made: it makes none.
pub(crate) fn step_label(_label: &str) -> Option<String> {
    None
}

impl BimApp {
    pub(crate) fn toggle_assistant(&mut self) {}

    pub(crate) fn poll_assistant(&mut self, _ctx: &Context) {}

    pub(crate) fn assistant_palette(&mut self, _ui: &mut Ui) {}

    /// A file dropped on the window is never for a message: all of them are left to be opened.
    pub(crate) fn drop_on_assistant(&mut self, _ctx: &Context, _dropped: &mut Vec<PathBuf>) {}
}
