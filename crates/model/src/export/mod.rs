//! What an export is asked, as a saved publishing set keeps it ([`crate::publish`]): what kind of thing it is of ([`Kind`]),
//! the content a format takes ([`Takes`]) and its [`Options`], with the page setup ([`page`]), the file names ([`naming`]) and a
//! PDF's settings ([`pdf`]). The engine that makes the files is the core's (`export`). Area:
//! [export](../../../../docs/areas/export.md).

pub mod naming;
pub mod page;
pub mod pdf;

use serde::{Deserialize, Serialize};

use crate::ids::Guid;
use crate::model::{Element, Id, Model};

/// The kinds of content a format may take, in the order it prefers them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Takes {
    /// A drawing laid on pages (a sheet, a plan, a section, a 3D view's picture, a schedule's table drawn).
    Drawing,
    /// A table's rows (a schedule).
    Table,
    /// The model, or what a 3D view shows of it.
    Model,
}

/// What kind of thing an export is of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Plan,
    Section,
    Elevation,
    View3D,
    Sheet,
    Schedule,
    /// The whole project.
    Project,
}

impl Kind {
    /// What a project calls it, in English: `{ViewType}` in a file name.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Plan => "Floor Plan",
            Kind::Section => "Section",
            Kind::Elevation => "Elevation",
            Kind::View3D => "3D View",
            Kind::Sheet => "Sheet",
            Kind::Schedule => "Schedule",
            Kind::Project => "Project",
        }
    }

    /// What content it can be made into.
    pub fn gives(self) -> &'static [Takes] {
        match self {
            Kind::Plan | Kind::Section | Kind::Elevation | Kind::Sheet => &[Takes::Drawing],
            Kind::View3D => &[Takes::Drawing, Takes::Model],
            Kind::Schedule => &[Takes::Table, Takes::Drawing],
            Kind::Project => &[Takes::Model],
        }
    }
}

/// What kind of export element `id` would be, if it is something that exports.
pub fn kind_of(m: &Model, id: Option<Id>) -> Option<Kind> {
    let Some(id) = id else { return Some(Kind::Project) };
    Some(match m.elements.get(id)? {
        Element::Level(_) | Element::PlanView(_) => Kind::Plan,
        Element::Section(_) => Kind::Section,
        Element::Elevation(_) => Kind::Elevation,
        Element::View3D(_) => Kind::View3D,
        Element::Sheet(_) => Kind::Sheet,
        Element::Schedule(_) => Kind::Schedule,
        _ => return None,
    })
}

/// What the writers are asked to do besides the page.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Options {
    pub page: page::PageSetup,
    /// A JPEG's quality, 1 to 100; none, 90.
    pub quality: Option<u8>,
    /// Where an IFC file's coordinates have their origin: internal (the default), base, survey or shared.
    pub ifc_origin: Origin,
    /// The elements selected, by GUID: what a BCF topic is about.
    pub selected: Vec<Guid>,
    /// A PDF's own: an archive standard, its version, pages as pictures, cut marks, and the document's title and author.
    pub pdf: pdf::Settings,
}

/// Where an IFC file's coordinates have their origin: the internal origin (geometry as the model holds it), the Project Base
/// Point, the Survey Point, or the shared coordinates themselves (map coordinates in the file, turned to true north).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Origin {
    #[default]
    Internal,
    Base,
    Survey,
    Shared,
}

impl Origin {
    pub const NAMES: &str = "internal, base, survey or shared";

    pub fn parse(s: &str) -> Option<Origin> {
        Some(match s {
            "internal" => Origin::Internal,
            "base" => Origin::Base,
            "survey" => Origin::Survey,
            "shared" => Origin::Shared,
            _ => return None,
        })
    }
}
