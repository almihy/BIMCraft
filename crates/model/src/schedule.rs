//! Schedules: one row per element of a category, as a schedule view lists them. Its fields are its
//! columns: its category's own, the project parameters for it and, for components, their families'
//! parameters; or calculated, worked out from the others by a formula, as a family's are. Its
//! filters keep the elements every one of them holds for; its rows sort by its sort fields in turn
//! (a phase by its place in the project's order, not its name) and, grouped, come together into one
//! row for each set of their values. A multi-category schedule (`MULTI`) lists the elements of several
//! categories, with the fields they share.

use bimcraft_i18n::{msg, ui_msg};

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::family::{self, MAX_FORMULA};
use crate::json::{element_json_bare, element_json_light};
use crate::language::Language;
use crate::model::category;
use crate::model::{Element, Id, MAX_COORD, MAX_TEXT, Model, ParameterKind, Schedule};
use crate::phasing;
use crate::rooms::Rooms;
use crate::units::Units;

/// What a field holds, and so how a schedule shows it and a formula reads it: text, a number, a
/// length (mm), an area (m²), a volume (m³), or yes or no (1 or 0 to a formula).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Text,
    #[default]
    Number,
    Length,
    Area,
    Volume,
    YesNo,
}

/// A schedule's column: one of its category's fields, or, with `formula`, a calculated one of its
/// own.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Field {
    pub name: String,
    /// A formula over the row's other fields, as a family's are: lengths in mm, areas in m².
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub formula: Option<String>,
    /// What a calculated field comes to: a number unless it says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<Kind>,
    /// Its column's heading, when it isn't its name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading: Option<String>,
    /// Summed in a totals row under the rows, and over each group.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub total: bool,
}

/// How a filter holds a field's value up to its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Op {
    Equals,
    NotEquals,
    Greater,
    GreaterOrEqual,
    Less,
    LessOrEqual,
    Contains,
    NotContains,
    BeginsWith,
    NotBeginsWith,
    EndsWith,
    NotEndsWith,
    HasValue,
    HasNoValue,
}

/// A schedule keeps the elements whose `field` holds `op` to `value` (text in any case).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Filter {
    pub field: String,
    pub op: Op,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub value: Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sort {
    pub field: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub descending: bool,
}

/// The most fields, filters or sort fields a schedule has.
pub const MAX_FIELDS: usize = 64;

/// A column of a table: its heading, and what its cells hold.
#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    pub heading: String,
    pub kind: Kind,
}

pub struct Table {
    pub columns: Vec<Column>,
    pub rows: Vec<Vec<Value>>,
    /// The elements each row lists: one, or a group's.
    pub ids: Vec<Vec<Id>>,
    /// Its total fields' sums, each under its column, `null` under the rest; none without one.
    pub totals: Option<Vec<Value>>,
}

/// The schedules every project has, as views: each one's category, and its name. Each is the
/// project's own once it's placed on a sheet or changed.
pub const VIEWS: [(&str, &str); 7] = [
    ("room", msg!("Room Schedule")),
    ("door", msg!("Door Schedule")),
    ("window", msg!("Window Schedule")),
    ("wall", msg!("Wall Schedule")),
    ("floor", msg!("Floor Schedule")),
    ("level", msg!("Level Schedule")),
    ("sheet", msg!("Sheet List")),
];

/// One of the schedules every project has, by its name (in any of the languages, in any case) or,
/// with no name, its category: its category, and its English name.
pub fn builtin(name: Option<&str>, cat: Option<&str>) -> Option<(&'static str, &'static str)> {
    match (name, cat) {
        (Some(n), _) => {
            let n = n.trim().to_lowercase();
            VIEWS.iter().find(|(_, en)| Language::ALL.iter().any(|l| l.word(en).to_lowercase() == n)).copied()
        }
        (None, Some(cat)) => VIEWS.iter().find(|(c, _)| *c == cat).copied(),
        (None, None) => None,
    }
}

/// The project's schedule named `name`: one every project has, whatever language or case names it;
/// else the one of that name.
pub fn named(m: &Model, name: &str) -> Option<Id> {
    let twin = builtin(Some(name), None);
    m.lookup().rare("schedule").find(|id| match m.elements.get(*id) {
        Some(Element::Schedule(sc)) if twin.is_some() => builtin(Some(&sc.name), None) == twin,
        Some(Element::Schedule(sc)) => sc.name == name,
        _ => false,
    })
}

/// The schedule of category `cat` every project has: the project's own once it's made it so, else
/// as every project has it, named in its language.
pub fn standard(m: &Model, cat: &str) -> (Option<Id>, Schedule) {
    let name = VIEWS.iter().find(|(c, _)| *c == cat).map_or("", |(_, n)| *n);
    match named(m, name).and_then(|id| Some((id, m.elements.get(id)?))) {
        Some((id, Element::Schedule(sc))) => (Some(id), sc.clone()),
        _ => (None, Schedule { name: m.language.word(name).to_string(), of: cat.to_string(), ..Schedule::default() }),
    }
}

impl Model {
    /// A schedule named as one every project has now (`Sheet List`, in any language) but of another category is `Custom <name>`
    /// (`Custom <name> 2` and on, where a view has that): [`check`] refuses the name, so a file from before that schedule reads as
    /// it was. What points at a schedule does so by its GUID.
    pub(crate) fn renamed_clashing_schedules(&mut self) -> Vec<String> {
        let clashing: Vec<(Id, String)> = self
            .elements
            .iter()
            .filter_map(|(id, e)| match e {
                Element::Schedule(sc) if builtin(Some(&sc.name), None).is_some_and(|(of, _)| of != category(&sc.of)) => {
                    Some((*id, format!("Custom {}", sc.name.trim())))
                }
                _ => None,
            })
            .collect();
        let mut notes = Vec::new();
        for (id, base) in clashing {
            let name = self.free_view_name(&base, false);
            if let Some(Element::Schedule(sc)) = self.elements.get_mut(id) {
                notes.push(format!("schedule `{}` is `{name}` now: its name is the schedule of another category's", sc.name));
                sc.name = name;
            }
        }
        notes
    }
}

/// Where a category's own field comes from: its element's JSON (`element_json`) under a key (a
/// number missing there is 0), its level's name, metres there in mm, a railing's path's length, or
/// 1, to count it.
#[derive(Clone, Copy)]
enum From {
    Key(&'static str),
    /// The id of the element it points at under a key (by GUID in its JSON).
    Ref(&'static str),
    Level,
    Metres(&'static str),
    PathLength,
    Count,
    /// A yes or no in the element's JSON under a key (no where it has none).
    Flag(&'static str),
    /// A number in the element's JSON under a key; none (not 0) where it has none: a type's cost.
    Opt(&'static str),
    /// A value among the element's parameters, under the field's own name (its phases, its design option).
    Param,
    /// How a door or a window opens, in the project's language.
    Operation,
    /// A text under a key of an object in the element's JSON: a door's `to_room`'s `name`.
    Of(&'static str, &'static str),
    /// Its element's category, as elements name theirs: `wall`.
    Category,
    /// What its element is made of: its type's structure layer's material (or its thickest's), a run's type's, or a
    /// family's first material parameter's.
    Material,
    /// Its element's own category's field of the same name, holding the same; for an area, a wall's length by its
    /// height, a door's or a window's width by its height, a roof's plan area.
    Shared,
}

type Own = (&'static str, Kind, From);

const ID: Own = ("Id", Kind::Number, From::Key("id"));
const TYPE: Own = ("Type", Kind::Text, From::Key("type"));
const FAMILY: Own = (msg!("Family"), Kind::Text, From::Key("family"));
const LEVEL: Own = ("Level", Kind::Text, From::Level);
const AREA: Own = (msg!("Area"), Kind::Area, From::Key("area_m2"));
const WIDTH: Own = ("Width", Kind::Length, From::Key("width"));
const HEIGHT: Own = ("Height", Kind::Length, From::Key("height"));
const LENGTH: Own = ("Length", Kind::Length, From::Key("length"));
const THICKNESS: Own = ("Thickness", Kind::Length, From::Key("thickness"));
const DEPTH: Own = ("Depth", Kind::Length, From::Key("depth"));
const SYSTEM: Own = (ui_msg!("System"), Kind::Text, From::Key("system"));
const OFFSET: Own = (msg!("Offset"), Kind::Length, From::Key("offset"));
const MARK: Own = ("Mark", Kind::Text, From::Key("mark"));
const OPERATION: Own = (msg!("Operation"), Kind::Text, From::Operation);
const NAME: Own = ("Name", Kind::Text, From::Key("name"));
const HOST: Own = ("Wall", Kind::Number, From::Ref("host"));
const COUNT: Own = (msg!("Count"), Kind::Number, From::Count);
/// The wall a curtain panel or a mullion is part of, by its id: Revit's Host Id.
const HOST_ID: Own = ("Host", Kind::Number, From::Ref("host"));
/// What a curtain panel or a mullion is made of: its type's material.
const MATERIAL: Own = (msg!("Material"), Kind::Text, From::Material);
const PHASE_CREATED: Own = ("Phase Created", Kind::Text, From::Param);
const PHASE_DEMOLISHED: Own = ("Phase Demolished", Kind::Text, From::Param);
const DESIGN_OPTION: Own = ("Design Option", Kind::Text, From::Param);
// A steel member's take-off: its section's name, its area (cm²), its weight per metre (kg/m) and its weight (kg).
const PROFILE: Own = (msg!("Profile"), Kind::Text, From::Key("profile"));
const SECTION_AREA: Own = (msg!("Section Area"), Kind::Number, From::Key("section_area_cm2"));
const WEIGHT_PER_METRE: Own = (msg!("Weight per Metre"), Kind::Number, From::Key("weight_kg_m"));
const WEIGHT: Own = (msg!("Weight"), Kind::Number, From::Key("weight_kg"));

/// The room a component stands in (`room_number`, `room_name` in its JSON), as Revit's Room: Number and Room: Name.
const ROOM_NUMBER: Own = (msg!("Room Number"), Kind::Text, From::Key("room_number"));
const ROOM_NAME: Own = (msg!("Room Name"), Kind::Text, From::Key("room_name"));
const VOLUME: Own = (msg!("Volume"), Kind::Volume, From::Key("volume_m3"));
/// The rooms a door or window is between (`from_room`, `to_room` in its JSON), as Revit's From Room and To Room fields.
const FROM_ROOM_NUMBER: Own = (msg!("From Room: Number"), Kind::Text, From::Of("from_room", "number"));
const FROM_ROOM_NAME: Own = (msg!("From Room: Name"), Kind::Text, From::Of("from_room", "name"));
const TO_ROOM_NUMBER: Own = (msg!("To Room: Number"), Kind::Text, From::Of("to_room", "number"));
const TO_ROOM_NAME: Own = (msg!("To Room: Name"), Kind::Text, From::Of("to_room", "name"));
/// A roof's area is its surface's: its plan area stretched by its slope, as Revit's.
const AREA_SURFACE: Own = (msg!("Area"), Kind::Area, From::Key("surface_area_m2"));
const PERIMETER: Own = (msg!("Perimeter"), Kind::Length, From::Metres("perimeter_m"));

/// A type's identity data, as Revit's Identity Data group in Type Properties: the fields of every category whose elements
/// are of a type, and of a multi-category schedule. They are not among a schedule's first fields unless it chooses them, and a
/// project parameter or a family's parameter of the same name takes the place of one (they come after those in `fields`).
const IDENTITY: &[Own] = &[
    ("Type Mark", Kind::Text, From::Key("type_mark")),
    ("Description", Kind::Text, From::Key("description")),
    ("Manufacturer", Kind::Text, From::Key("manufacturer")),
    ("Model", Kind::Text, From::Key("model")),
    ("Fire Rating", Kind::Text, From::Key("fire_rating")),
    ("Cost", Kind::Number, From::Opt("cost")),
    ("Keynote", Kind::Text, From::Key("keynote")),
    ("Assembly Code", Kind::Text, From::Key("assembly_code")),
    ("URL", Kind::Text, From::Key("url")),
    ("Type Comments", Kind::Text, From::Key("type_comments")),
];

/// The identity data fields category `cat` has: those of a category whose elements are of a type (a wall's, a door's, a
/// beam's, a family component's), and of a multi-category schedule; none for the others.
fn identity(cat: &str) -> &'static [Own] {
    let typed = cat == MULTI
        || matches!(
            cat,
            "wall"
                | "floor"
                | "roof"
                | "ceiling"
                | "door"
                | "window"
                | "column"
                | "structuralcolumn"
                | "footing"
                | "railing"
                | "component"
                | "curtainpanel"
                | "mullion"
        )
        || crate::model::RUN_CATEGORIES.contains(&cat);
    if typed { IDENTITY } else { &[] }
}

/// Where it stands in the active location's shared coordinates: its point, at its base.
const SHARED_EAST: Own = (msg!("Shared East"), Kind::Length, From::Key("shared_east"));
const SHARED_NORTH: Own = (msg!("Shared North"), Kind::Length, From::Key("shared_north"));
const SHARED_ELEVATION: Own = (msg!("Shared Elevation"), Kind::Length, From::Key("shared_elevation"));

/// A multi-category schedule's category: a row for each element of the categories it lists (`Schedule::categories`),
/// or of every built one (`built`) where it lists none.
pub const MULTI: &str = "multicategory";

/// The fields a multi-category schedule's categories share, and how many it shows unless it chooses.
const SHARED: (&str, usize, &[Own]) = (
    MULTI,
    11,
    &[
        (msg!("Category"), Kind::Text, From::Category),
        FAMILY,
        TYPE,
        LEVEL,
        COUNT,
        ("Width", Kind::Length, From::Shared),
        ("Height", Kind::Length, From::Shared),
        ("Length", Kind::Length, From::Shared),
        ("Thickness", Kind::Length, From::Shared),
        (msg!("Area"), Kind::Area, From::Shared),
        (msg!("Material"), Kind::Text, From::Material),
        ID,
        MARK,
        NAME,
        PHASE_CREATED,
        PHASE_DEMOLISHED,
        DESIGN_OPTION,
    ],
);

/// Each category's own fields, and how many of them, from the first, its schedule shows unless it
/// chooses.
const OWN: &[(&str, usize, &[Own])] = &[
    (
        "room",
        5,
        &[
            (msg!("Number"), Kind::Text, From::Key("number")),
            NAME,
            LEVEL,
            AREA,
            (msg!("Perimeter"), Kind::Length, From::Metres("perimeter_m")),
            (msg!("Occupancy"), Kind::Text, From::Key("occupancy")),
            COUNT,
            (msg!("Unbounded Height"), Kind::Length, From::Key("unbounded_height")),
            VOLUME,
            PHASE_CREATED,
            PHASE_DEMOLISHED,
            DESIGN_OPTION,
        ],
    ),
    (
        "door",
        6,
        &[
            MARK,
            TYPE,
            WIDTH,
            HEIGHT,
            LEVEL,
            HOST,
            FAMILY,
            OPERATION,
            COUNT,
            PHASE_CREATED,
            PHASE_DEMOLISHED,
            DESIGN_OPTION,
            FROM_ROOM_NUMBER,
            FROM_ROOM_NAME,
            TO_ROOM_NUMBER,
            TO_ROOM_NAME,
        ],
    ),
    (
        "window",
        7,
        &[
            MARK,
            TYPE,
            WIDTH,
            HEIGHT,
            (msg!("Sill"), Kind::Length, From::Key("sill")),
            LEVEL,
            HOST,
            FAMILY,
            OPERATION,
            COUNT,
            PHASE_CREATED,
            PHASE_DEMOLISHED,
            DESIGN_OPTION,
            FROM_ROOM_NUMBER,
            FROM_ROOM_NAME,
            TO_ROOM_NUMBER,
            TO_ROOM_NAME,
        ],
    ),
    ("wall", 8, &[ID, TYPE, LEVEL, LENGTH, HEIGHT, THICKNESS, AREA, VOLUME, COUNT, PHASE_CREATED, PHASE_DEMOLISHED, DESIGN_OPTION]),
    (
        "floor",
        6,
        &[
            ID,
            TYPE,
            LEVEL,
            AREA,
            THICKNESS,
            VOLUME,
            PERIMETER,
            OFFSET,
            COUNT,
            (ui_msg!("Structural"), Kind::YesNo, From::Flag("structural")),
            PHASE_CREATED,
            PHASE_DEMOLISHED,
            DESIGN_OPTION,
        ],
    ),
    ("ceiling", 5, &[ID, TYPE, LEVEL, OFFSET, AREA, THICKNESS, PERIMETER, VOLUME, COUNT, PHASE_CREATED, PHASE_DEMOLISHED, DESIGN_OPTION]),
    (
        "roof",
        4,
        &[
            ID,
            TYPE,
            LEVEL,
            (msg!("Slope"), Kind::Number, From::Key("slope")),
            (msg!("Plan Area"), Kind::Area, From::Key("area_m2")),
            OFFSET,
            AREA_SURFACE,
            VOLUME,
            PERIMETER,
            COUNT,
            PHASE_CREATED,
            PHASE_DEMOLISHED,
            DESIGN_OPTION,
        ],
    ),
    (
        "column",
        6,
        &[
            ID,
            TYPE,
            LEVEL,
            WIDTH,
            ("Depth", Kind::Length, From::Key("depth")),
            HEIGHT,
            COUNT,
            PHASE_CREATED,
            PHASE_DEMOLISHED,
            DESIGN_OPTION,
            SHARED_EAST,
            SHARED_NORTH,
            SHARED_ELEVATION,
        ],
    ),
    (
        "structuralcolumn",
        6,
        &[
            ID,
            TYPE,
            LEVEL,
            WIDTH,
            DEPTH,
            HEIGHT,
            COUNT,
            PHASE_CREATED,
            PHASE_DEMOLISHED,
            DESIGN_OPTION,
            PROFILE,
            SECTION_AREA,
            WEIGHT_PER_METRE,
            WEIGHT,
            SHARED_EAST,
            SHARED_NORTH,
            SHARED_ELEVATION,
        ],
    ),
    (
        "footing",
        6,
        &[
            ID,
            TYPE,
            LEVEL,
            WIDTH,
            DEPTH,
            ("Thickness", Kind::Length, From::Key("height")),
            COUNT,
            PHASE_CREATED,
            PHASE_DEMOLISHED,
            DESIGN_OPTION,
            SHARED_EAST,
            SHARED_NORTH,
            SHARED_ELEVATION,
        ],
    ),
    (
        "beam",
        6,
        &[
            ID,
            TYPE,
            LEVEL,
            LENGTH,
            WIDTH,
            DEPTH,
            SYSTEM,
            COUNT,
            PHASE_CREATED,
            PHASE_DEMOLISHED,
            DESIGN_OPTION,
            PROFILE,
            SECTION_AREA,
            WEIGHT_PER_METRE,
            WEIGHT,
        ],
    ),
    (
        "rebar",
        7,
        &[
            ID,
            LEVEL,
            ("Grade", Kind::Text, From::Key("grade")),
            ("Diameter", Kind::Length, From::Key("diameter")),
            LENGTH,
            COUNT,
            (msg!("Weight"), Kind::Number, From::Key("weight_kg")),
            ("Host", Kind::Number, From::Ref("host")),
            ("Layer", Kind::Text, From::Key("layer")),
        ],
    ),
    ("stripfooting", 6, &[ID, TYPE, LEVEL, LENGTH, WIDTH, DEPTH, SYSTEM, COUNT, PHASE_CREATED, PHASE_DEMOLISHED, DESIGN_OPTION]),
    (
        "pipe",
        6,
        &[
            ID,
            TYPE,
            LEVEL,
            SYSTEM,
            LENGTH,
            ("Diameter", Kind::Length, From::Key("width")),
            COUNT,
            PHASE_CREATED,
            PHASE_DEMOLISHED,
            DESIGN_OPTION,
        ],
    ),
    (
        "conduit",
        6,
        &[
            ID,
            TYPE,
            LEVEL,
            SYSTEM,
            LENGTH,
            ("Diameter", Kind::Length, From::Key("width")),
            COUNT,
            PHASE_CREATED,
            PHASE_DEMOLISHED,
            DESIGN_OPTION,
        ],
    ),
    ("cabletray", 7, &[ID, TYPE, LEVEL, SYSTEM, LENGTH, WIDTH, DEPTH, COUNT, PHASE_CREATED, PHASE_DEMOLISHED, DESIGN_OPTION]),
    ("duct", 7, &[ID, TYPE, LEVEL, SYSTEM, LENGTH, WIDTH, DEPTH, COUNT, PHASE_CREATED, PHASE_DEMOLISHED, DESIGN_OPTION]),
    (
        "cable",
        6,
        &[
            ID,
            TYPE,
            LEVEL,
            SYSTEM,
            LENGTH,
            ("Diameter", Kind::Length, From::Key("width")),
            COUNT,
            PHASE_CREATED,
            PHASE_DEMOLISHED,
            DESIGN_OPTION,
        ],
    ),
    ("downconductor", 7, &[ID, TYPE, LEVEL, SYSTEM, LENGTH, WIDTH, DEPTH, COUNT, PHASE_CREATED, PHASE_DEMOLISHED, DESIGN_OPTION]),
    ("groundconductor", 7, &[ID, TYPE, LEVEL, SYSTEM, LENGTH, WIDTH, DEPTH, COUNT, PHASE_CREATED, PHASE_DEMOLISHED, DESIGN_OPTION]),
    (
        "wire",
        6,
        &[
            ID,
            TYPE,
            LEVEL,
            SYSTEM,
            LENGTH,
            ("Diameter", Kind::Length, From::Key("width")),
            COUNT,
            PHASE_CREATED,
            PHASE_DEMOLISHED,
            DESIGN_OPTION,
        ],
    ),
    (
        "circuit",
        6,
        &[
            ("Number", Kind::Number, From::Key("number")),
            NAME,
            ("Panel", Kind::Number, From::Ref("panel")),
            ("Rating", Kind::Number, From::Key("rating_a")),
            ("Poles", Kind::Number, From::Key("poles")),
            ("Load", Kind::Number, From::Key("installed_va")),
            ("Demand Load", Kind::Number, From::Key("demand_va")),
            ("Current", Kind::Number, From::Key("current_a")),
            ("Voltage", Kind::Number, From::Key("voltage_v")),
            ("Classification", Kind::Text, From::Key("classification")),
            COUNT,
        ],
    ),
    (
        "component",
        4,
        &[
            FAMILY,
            TYPE,
            LEVEL,
            COUNT,
            PHASE_CREATED,
            PHASE_DEMOLISHED,
            DESIGN_OPTION,
            ROOM_NUMBER,
            ROOM_NAME,
            // Its height over its level (its Schedule Level, for one on a plane), what it is on, and how far off that.
            ("Elevation from Level", Kind::Length, From::Key("offset")),
            ("Work Plane", Kind::Text, From::Key("work_plane")),
            ("Offset from Host", Kind::Length, From::Key("offset_from_host")),
            ("Host", Kind::Number, From::Ref("host_element")),
            // A distribution board's, by the names of Revit's parameters.
            ("Distribution System", Kind::Text, From::Key("distribution_system")),
            ("Mains", Kind::Number, From::Key("mains")),
            ("Max #1 Pole Breakers", Kind::Number, From::Key("slots")),
            ("Supply From", Kind::Number, From::Ref("supply_from")),
            SHARED_EAST,
            SHARED_NORTH,
            SHARED_ELEVATION,
        ],
    ),
    // Revit's Parking Schedule: the parking spaces (components of the Parking category), by their mark, type and level.
    (
        "parking",
        6,
        &[
            MARK,
            TYPE,
            LEVEL,
            WIDTH,
            DEPTH,
            (msg!("Angle"), Kind::Number, From::Key("stall_angle")),
            COUNT,
            FAMILY,
            PHASE_CREATED,
            PHASE_DEMOLISHED,
            DESIGN_OPTION,
        ],
    ),
    (
        "stair",
        7,
        &[
            ID,
            LEVEL,
            WIDTH,
            HEIGHT,
            (msg!("Risers"), Kind::Number, From::Key("risers")),
            (msg!("Riser Height"), Kind::Length, From::Key("riser_height")),
            (msg!("Tread"), Kind::Length, From::Key("tread")),
            LENGTH,
            COUNT,
            PHASE_CREATED,
            PHASE_DEMOLISHED,
            DESIGN_OPTION,
        ],
    ),
    (
        "ramp",
        6,
        &[
            ID,
            LEVEL,
            WIDTH,
            HEIGHT,
            LENGTH,
            ("Slope", Kind::Number, From::Key("slope")),
            COUNT,
            PHASE_CREATED,
            PHASE_DEMOLISHED,
            DESIGN_OPTION,
        ],
    ),
    (
        "railing",
        5,
        &[ID, TYPE, LEVEL, ("Length", Kind::Length, From::PathLength), HEIGHT, COUNT, PHASE_CREATED, PHASE_DEMOLISHED, DESIGN_OPTION],
    ),
    // A curtain wall's parts, Revit's Curtain Panels and Curtain Wall Mullions: each by its type, on its wall (`Host`, the
    // wall's id), with what it measures (`quantities::panel`, `quantities::mullion`) and what it is made of; made and taken
    // down with its wall unless it says otherwise. A mullion's Thickness is across its wall, its Width along it.
    (
        "curtainpanel",
        7,
        &[
            ID,
            TYPE,
            LEVEL,
            HOST_ID,
            WIDTH,
            HEIGHT,
            AREA,
            THICKNESS,
            MATERIAL,
            VOLUME,
            COUNT,
            PHASE_CREATED,
            PHASE_DEMOLISHED,
            DESIGN_OPTION,
        ],
    ),
    (
        "mullion",
        7,
        &[ID, TYPE, LEVEL, HOST_ID, LENGTH, THICKNESS, WIDTH, MATERIAL, VOLUME, COUNT, PHASE_CREATED, PHASE_DEMOLISHED, DESIGN_OPTION],
    ),
    (
        "mass",
        5,
        &[
            NAME,
            LEVEL,
            HEIGHT,
            AREA,
            VOLUME,
            (msg!("Gross Floor Area"), Kind::Area, From::Key("gross_floor_area_m2")),
            COUNT,
            PHASE_CREATED,
            PHASE_DEMOLISHED,
            DESIGN_OPTION,
        ],
    ),
    // A row for each level a mass crosses (`sources`): its floor area there, and the volume from there up to the next.
    (
        "massfloor",
        5,
        &[("Mass", Kind::Text, From::Key("mass")), LEVEL, AREA, ("Perimeter", Kind::Length, From::Metres("perimeter_m")), VOLUME, COUNT],
    ),
    ("level", 2, &[("Elevation", Kind::Length, From::Key("elevation_shown")), NAME, COUNT]),
    // The masterplan (masterplan.rs): each site element by its kind and use, its area and its phase; a car park's stalls.
    (
        "site",
        6,
        &[
            ID,
            ("Kind", Kind::Text, From::Key("kind")),
            ("Use", Kind::Text, From::Key("use")),
            NAME,
            LEVEL,
            AREA,
            ("Phase", Kind::Text, From::Key("phase")),
            ("Stalls", Kind::Number, From::Key("stalls")),
            ("Source", Kind::Text, From::Key("source")),
            COUNT,
            PHASE_CREATED,
            PHASE_DEMOLISHED,
            DESIGN_OPTION,
        ],
    ),
    ("propertyline", 4, &[ID, NAME, LEVEL, AREA, ("Perimeter", Kind::Length, From::Metres("perimeter_m")), COUNT]),
    (
        "toposolid",
        5,
        &[
            ID,
            TYPE,
            LEVEL,
            AREA,
            THICKNESS,
            VOLUME,
            (msg!("Cut"), Kind::Volume, From::Key("cut_m3")),
            (msg!("Fill"), Kind::Volume, From::Key("fill_m3")),
            (msg!("Net Cut/Fill"), Kind::Volume, From::Key("net_m3")),
            COUNT,
            PHASE_CREATED,
            PHASE_DEMOLISHED,
        ],
    ),
    // Revit's sub-divisions: each by its type, its name and what it is, on its host, its area and its height over the ground.
    (
        "subdivision",
        5,
        &[
            ID,
            TYPE,
            NAME,
            ("Role", Kind::Text, From::Key("role")),
            LEVEL,
            ("Host", Kind::Number, From::Ref("host")),
            AREA,
            ("Height Offset", Kind::Length, From::Key("offset")),
            COUNT,
            PHASE_CREATED,
            PHASE_DEMOLISHED,
        ],
    ),
    ("sheet", 2, &[("Number", Kind::Text, From::Key("number")), NAME]),
];

/// The fields of what schedules aren't of: annotation and views, what Filter on a selection goes by
/// (`selection::common`) and a tag may show. Each one's count is 0: no schedule shows them.
const MORE: &[(&str, usize, &[Own])] = &[
    ("line", 0, &[("Line Style", Kind::Text, From::Key("style")), LENGTH]),
    ("region", 0, &[TYPE, ("Line Style", Kind::Text, From::Key("line_style"))]),
    ("detailgroup", 0, &[TYPE]),
    ("repeatingdetail", 0, &[TYPE, LENGTH]),
    ("text", 0, &[("Text", Kind::Text, From::Key("text"))]),
    ("tag", 0, &[("Text", Kind::Text, From::Key("text"))]),
    ("dimension", 0, &[("Kind", Kind::Text, From::Key("kind"))]),
    ("grid", 0, &[NAME]),
    ("section", 0, &[NAME]),
    ("elevation", 0, &[NAME]),
    ("viewport", 0, &[(ui_msg!("Title"), Kind::Text, From::Key("title"))]),
];

/// The categories schedules are of, as `OWN` lists them.
pub fn categories() -> Vec<&'static str> {
    OWN.iter().map(|(c, _, _)| *c).collect()
}

/// Every category with fields: schedules' own, then what schedules aren't of (`MORE`).
pub fn all_categories() -> Vec<&'static str> {
    categories().into_iter().chain(MORE.iter().map(|(c, _, _)| *c)).collect()
}

/// The categories a multi-category schedule lists where it names none: what's built, not rooms, levels, masses,
/// property lines and sheets.
pub fn built() -> Vec<&'static str> {
    categories().into_iter().filter(|c| !matches!(*c, "room" | "level" | "mass" | "massfloor" | "propertyline" | "sheet")).collect()
}

/// The categories multi-category schedule `sc` lists, as elements name theirs.
pub fn listed(sc: &Schedule) -> Vec<String> {
    if sc.categories.is_empty() {
        built().into_iter().map(String::from).collect()
    } else {
        sc.categories.iter().map(|c| category(c)).collect()
    }
}

fn own(cat: &str) -> (usize, &'static [Own]) {
    OWN.iter().chain(MORE).chain(std::iter::once(&SHARED)).find(|(c, _, _)| *c == cat).map_or((0, &[][..]), |(_, n, f)| (*n, *f))
}

/// The fields of components that a family's parameter of the same name takes the place of, in a project that has such a
/// family: they came after families had parameters of these names, and schedules and view filters of them.
const GIVE_WAY: [&str; 11] = [
    "Elevation from Level",
    "Work Plane",
    "Offset from Host",
    "Host",
    "Distribution System",
    "Mains",
    "Max #1 Pole Breakers",
    "Supply From",
    "Shared East",
    "Shared North",
    "Shared Elevation",
];

/// Whether category `cat`'s own field `name` is a parameter of model `m`'s families instead ([`GIVE_WAY`]): of every component
/// then, and none for one whose family hasn't it, as of any other parameter.
fn gives_way(m: &Model, cat: &str, name: &str) -> bool {
    cat == "component" && GIVE_WAY.contains(&name) && m.families.values().any(|f| f.parameters.iter().any(|p| p.name == name))
}

/// Whether field `name` of category `cat` is found among the rooms of its element's level: a door's or window's From Room and
/// To Room, a component's room, and what isn't the category's own or a project parameter (a formula may read them).
fn reads_rooms(m: &Model, cat: &str, name: &str) -> bool {
    match own(cat).1.iter().find(|(n, _, _)| *n == name) {
        Some((_, _, from)) => matches!(from, From::Of(..) | From::Key("room_number" | "room_name")),
        None => !m.parameters.contains_key(name),
    }
}

/// Whether `name` is one of category `cat`'s own fields.
pub fn own_field(cat: &str, name: &str) -> bool {
    own(cat).1.iter().any(|(n, _, _)| *n == name)
}

/// The names a calculated field of a `cat` schedule may not take: the category's fields but its type's identity data.
pub(crate) fn fixed_fields(m: &Model, cat: &str) -> BTreeSet<String> {
    fields_with(m, cat, false).into_iter().map(|(n, _)| n).collect()
}

/// Category `cat`'s fields, each once, with what it holds: its own, then the project parameters
/// for it and, for components, doors and windows, the parameters of the model's families of it, and then its type's
/// identity data.
pub fn fields(m: &Model, cat: &str) -> Vec<(String, Kind)> {
    fields_with(m, cat, true)
}

/// [`fields`], with the identity data or without it: what a calculated field may not be named is what isn't identity data.
fn fields_with(m: &Model, cat: &str, identity_data: bool) -> Vec<(String, Kind)> {
    let mut out: Vec<(String, Kind)> =
        own(cat).1.iter().filter(|(n, _, _)| !gives_way(m, cat, n)).map(|(n, k, _)| (n.to_string(), *k)).collect();
    let mut seen: BTreeSet<String> = out.iter().map(|(n, _)| n.clone()).collect();
    let mut add = |n: &str, k: Kind| {
        if seen.insert(n.to_string()) {
            out.push((n.to_string(), k));
        }
    };
    for (n, p) in m.parameters.iter().filter(|(_, p)| p.categories.iter().any(|c| c == cat)) {
        add(
            n,
            match p.kind {
                ParameterKind::Text => Kind::Text,
                ParameterKind::Number | ParameterKind::Integer | ParameterKind::Volume | ParameterKind::Angle => Kind::Number,
                ParameterKind::Length => Kind::Length,
                ParameterKind::Area => Kind::Area,
                ParameterKind::YesNo => Kind::YesNo,
            },
        );
    }
    // A door's or a window's schedule has its families' parameters too, as Revit's (a text one, Fire Rating, among them).
    let hosted = match cat {
        "door" => Some(family::Category::Door),
        "window" => Some(family::Category::Window),
        _ => None,
    };
    let hosted = if cat == "parking" { Some(family::Category::Parking) } else { hosted };
    if cat == "component" || hosted.is_some() {
        for p in m.families.values().filter(|f| hosted.is_none_or(|c| f.category == c)).flat_map(|f| &f.parameters) {
            add(
                &p.name,
                match p.kind {
                    family::Kind::Length => Kind::Length,
                    family::Kind::Number | family::Kind::Angle | family::Kind::Integer | family::Kind::Volume => Kind::Number,
                    family::Kind::Area => Kind::Area,
                    family::Kind::YesNo => Kind::YesNo,
                    family::Kind::Material | family::Kind::Text | family::Kind::Url | family::Kind::FamilyType => Kind::Text,
                },
            );
        }
    }
    // The identity data, unless a project parameter or a family's parameter has its name.
    for (n, k, _) in identity(cat).iter().filter(|_| identity_data) {
        add(n, *k);
    }
    out
}

/// Field `name` of element `id` as its category's schedule shows it (a length or an area in the project's units, a yes or no as
/// `Yes` or `No`): what a tag shows. None where the element has no such field, or no value for it.
pub fn field_text(m: &Model, id: impl crate::ids::Key, name: &str) -> Option<String> {
    field_text_with(m, id, name, &Rooms::new(m))
}

/// Field `name` of element `id`, and what it holds, as its category's schedule works it out: a
/// length in mm, an area in m², a yes or no as a boolean. None where the element has no such
/// field, or no value for it.
#[doc(hidden)]
pub fn field_value_with(m: &Model, id: impl crate::ids::Key, name: &str, rooms: &Rooms) -> Option<(Kind, Value)> {
    let id = m.elements.id(id)?;
    let e = m.elements.get(id)?;
    let cat = e.category();
    let kind = fields(m, cat).into_iter().find(|(n, _)| n == name)?.1;
    let formulas = BTreeMap::new();
    // What a tag shows of a door (its mark, its type) wants nothing found among the rooms; its From Room does.
    let json = if reads_rooms(m, cat, name) { element_json_light(m, id, rooms) } else { element_json_bare(m, id) };
    let mut row = Row { m, e, cat, json, formulas: &formulas, done: BTreeMap::new(), measured: Default::default() };
    match row.get(name) {
        Value::Null => None,
        v => Some((kind, v)),
    }
}

/// [`field_value_with`] as its category's schedule shows it (a length or an area in the project's
/// units, a yes or no as `Yes` or `No`): what a tag shows.
pub fn field_text_with(m: &Model, id: impl crate::ids::Key, name: &str, rooms: &Rooms) -> Option<String> {
    let (kind, v) = field_value_with(m, id, name, rooms)?;
    Some(shown(m.units, kind, &v))
}

/// The fields a schedule of category `cat` shows unless it chooses.
pub fn defaults(cat: &str) -> Vec<Field> {
    let (n, own) = own(cat);
    own.iter().take(n).map(|(name, _, _)| Field { name: name.to_string(), ..Field::default() }).collect()
}

/// Its fields: those it chose, or its category's.
fn chosen(sc: &Schedule, cat: &str) -> Vec<Field> {
    if sc.fields.is_empty() { defaults(cat) } else { sc.fields.clone() }
}

/// What `what` holds, said: `text`, `a number`…
#[doc(hidden)]
pub fn holding(k: Kind) -> &'static str {
    match k {
        Kind::Text => "text",
        Kind::Number => "a number",
        Kind::Length => "a length",
        Kind::Area => "an area",
        Kind::Volume => "a volume",
        Kind::YesNo => "yes or no",
    }
}

/// Whether schedule `sc` is sound: of a category there are schedules of; its fields its category's
/// or calculated from them (each once, formulas reading numbers, none coming back to itself), its
/// totals of numbers; filtering and sorting by its fields, filters comparing what the field holds.
pub fn check(m: &Model, sc: &Schedule) -> Result<(), String> {
    let cat = category(&sc.of);
    if own(&cat).1.is_empty() {
        return Err(format!("there's no schedule of `{}`; there are schedules of: {}, {MULTI}", sc.of, categories().join(", ")));
    }
    if cat != MULTI && !sc.categories.is_empty() {
        return Err(format!("a schedule of {cat}s lists no categories; only a multi-category one (`{MULTI}`) does"));
    }
    if sc.categories.len() > MAX_FIELDS {
        return Err(format!("it lists {} categories; a schedule lists up to {MAX_FIELDS}", sc.categories.len()));
    }
    if let Some(c) = sc
        .categories
        .iter()
        .find(|c| !categories().contains(&category(c).as_str()) || matches!(category(c).as_str(), "massfloor" | "sheet"))
    {
        let there: Vec<&str> = categories().into_iter().filter(|c| !matches!(*c, "massfloor" | "sheet")).collect();
        return Err(format!("`{c}` isn't a category a multi-category schedule lists; there are: {}", there.join(", ")));
    }
    if let Some((of, name)) = builtin(Some(&sc.name), None).filter(|(of, _)| *of != cat) {
        return Err(format!("`{}` is the {of}s' {name} every project has; call a schedule of {cat}s something else", sc.name));
    }
    for (what, n) in [("fields", sc.fields.len()), ("filters", sc.filters.len()), ("sort fields", sc.sort.len())] {
        if n > MAX_FIELDS {
            return Err(format!("it has {n} {what}; a schedule has up to {MAX_FIELDS}"));
        }
    }
    let available = fields(m, &cat);
    let fixed: BTreeSet<String> = fields_with(m, &cat, false).into_iter().map(|(n, _)| n).collect();
    let mut kinds: BTreeMap<&str, Kind> = available.iter().map(|(n, k)| (n.as_str(), *k)).collect();
    let unknown = |n: &str| {
        let names: Vec<&str> = available.iter().map(|(n, _)| n.as_str()).collect();
        format!("`{n}` isn't a field of {cat}s; there are: {}", names.join(", "))
    };
    let fields = chosen(sc, &cat);
    let mut names = BTreeSet::new();
    for f in &fields {
        if !names.insert(f.name.as_str()) {
            return Err(format!("field `{}` is in it twice", f.name));
        }
        if f.heading.as_ref().is_some_and(|h| h.chars().count() > MAX_TEXT) {
            return Err(format!("field `{}`: a heading is up to {MAX_TEXT} characters", f.name));
        }
        match &f.formula {
            None if !kinds.contains_key(f.name.as_str()) => return Err(unknown(&f.name)),
            None if f.kind.is_some() => {
                return Err(format!("field `{}`: only a calculated field says what it holds; give it a formula", f.name));
            }
            None => {}
            Some(formula) => {
                if !family::nameable(&f.name) {
                    return Err(format!(
                        "calculated field `{}`: a name starts with a letter and holds letters, digits, `_` and spaces, up to {MAX_TEXT}",
                        f.name
                    ));
                }
                // A calculated field may be named as an identity field, and takes its place.
                if fixed.contains(f.name.as_str()) {
                    return Err(format!("calculated field `{}`: {cat}s have a field of that name; call it something else", f.name));
                }
                if f.kind == Some(Kind::Text) {
                    return Err(format!("calculated field `{}`: a formula comes to a number, a length, an area or yes or no", f.name));
                }
                if formula.chars().count() > MAX_FORMULA {
                    return Err(format!("calculated field `{}`: a formula is up to {MAX_FORMULA} characters", f.name));
                }
            }
        }
    }
    let formulas: BTreeMap<&str, &str> = fields.iter().filter_map(|f| Some((f.name.as_str(), f.formula.as_deref()?))).collect();
    for f in fields.iter().filter(|f| f.formula.is_some()) {
        kinds.insert(&f.name, f.kind.unwrap_or_default());
    }
    let mut depths = BTreeMap::new();
    for name in formulas.keys() {
        follow(name, &formulas, &kinds, &unknown, &mut Vec::new(), &mut depths)?;
    }
    if let Some(f) = fields
        .iter()
        .find(|f| f.total && !matches!(kinds.get(f.name.as_str()), Some(Kind::Number | Kind::Length | Kind::Area | Kind::Volume)))
    {
        let k = kinds.get(f.name.as_str()).copied().unwrap_or_default();
        return Err(format!("field `{}` holds {}; only numbers, lengths, areas and volumes total", f.name, holding(k)));
    }
    for flt in &sc.filters {
        check_filter(flt, &kinds, &unknown)?;
    }
    if let Some(s) = sc.sort.iter().find(|s| !kinds.contains_key(s.field.as_str())) {
        return Err(format!("sorting: {}", unknown(&s.field)));
    }
    Ok(())
}

/// Whether filter `flt` is sound for fields of these `kinds`: a field there is, compared as what it
/// holds can be, with a value of that kind.
fn check_filter(flt: &Filter, kinds: &BTreeMap<&str, Kind>, unknown: &dyn Fn(&str) -> String) -> Result<(), String> {
    let k = *kinds.get(flt.field.as_str()).ok_or_else(|| format!("filter: {}", unknown(&flt.field)))?;
    let who = format!("filter on `{}`", flt.field);
    let text_op = matches!(flt.op, Op::Contains | Op::NotContains | Op::BeginsWith | Op::NotBeginsWith | Op::EndsWith | Op::NotEndsWith);
    if text_op && k != Kind::Text {
        return Err(format!("{who}: it holds {}, and only text contains, begins or ends", holding(k)));
    }
    if k == Kind::YesNo && !matches!(flt.op, Op::Equals | Op::NotEquals | Op::HasValue | Op::HasNoValue) {
        return Err(format!("{who}: yes or no only equals or doesn't"));
    }
    let fits = match (flt.op, k, &flt.value) {
        // Read by none, it's still small.
        (Op::HasValue | Op::HasNoValue, _, v) => match v {
            Value::Null | Value::Bool(_) => true,
            Value::String(s) => s.chars().count() <= MAX_TEXT,
            v => v.as_f64().is_some_and(|x| x.is_finite() && x.abs() <= MAX_COORD),
        },
        (_, Kind::Text, Value::String(s)) => s.chars().count() <= MAX_TEXT,
        (_, Kind::YesNo, Value::Bool(_)) => true,
        (_, Kind::Number | Kind::Length | Kind::Area | Kind::Volume, v) => {
            v.as_f64().is_some_and(|x| x.is_finite() && x.abs() <= MAX_COORD)
        }
        _ => false,
    };
    if !fits {
        let unit = match k {
            Kind::Length => " (mm)",
            Kind::Area => " (m²)",
            Kind::Volume => " (m³)",
            _ => "",
        };
        return Err(format!("{who}: it compares {}{unit}, not {}", holding(k), flt.value));
    }
    Ok(())
}

/// Whether `rules` are sound for the elements of each category in `cats`: filters on fields every
/// one of them has.
pub fn check_rules(m: &Model, cats: &[String], rules: &[Filter]) -> Result<(), String> {
    if rules.len() > MAX_FIELDS {
        return Err(format!("it has {} rules; a filter has up to {MAX_FIELDS}", rules.len()));
    }
    for cat in cats {
        let available = fields(m, cat);
        let kinds: BTreeMap<&str, Kind> = available.iter().map(|(n, k)| (n.as_str(), *k)).collect();
        let unknown = |n: &str| {
            let names: Vec<&str> = available.iter().map(|(n, _)| n.as_str()).collect();
            format!("`{n}` isn't a field of {cat}s; there are: {}", names.join(", "))
        };
        for flt in rules {
            check_filter(flt, &kinds, &unknown)?;
        }
    }
    Ok(())
}

/// The elements of categories `cats` that hold every one of `rules`.
pub fn picks(m: &Model, cats: &[String], rules: &[Filter]) -> BTreeSet<Id> {
    let kinds: BTreeMap<&str, BTreeMap<String, Kind>> = cats.iter().map(|c| (c.as_str(), fields(m, c).into_iter().collect())).collect();
    let formulas = BTreeMap::new();
    let mut out = BTreeSet::new();
    let rooms = Rooms::new(m);
    for (&id, e) in &m.elements {
        let Some(of) = kinds.get(e.category()) else { continue };
        let mut row = Row {
            m,
            e,
            cat: e.category(),
            json: element_json_light(m, id, &rooms),
            formulas: &formulas,
            done: BTreeMap::new(),
            measured: Default::default(),
        };
        if rules.iter().all(|f| keeps(f, &row.get(&f.field), of.get(&f.field).copied(), m.units)) {
            out.insert(id);
        }
    }
    out
}

/// Calculated field `name`'s formula, and those of the calculated fields it reads, each reading
/// fields there are and holding numbers, none coming back to itself, nor in a row of more than
/// `MAX_CHAIN`; `path`, the formulas being followed; `depths`, each one followed's longest row of
/// formulas from it (itself among them), whichever order they come in.
fn follow<'a>(
    name: &str,
    formulas: &BTreeMap<&'a str, &'a str>,
    kinds: &BTreeMap<&str, Kind>,
    unknown: &dyn Fn(&str) -> String,
    path: &mut Vec<&'a str>,
    depths: &mut BTreeMap<&'a str, usize>,
) -> Result<usize, String> {
    let Some((&name, formula)) = formulas.get_key_value(name) else { return Ok(0) };
    let too_deep = || format!("calculated field `{name}` reads formulas reading more than {} others in a row", family::MAX_CHAIN);
    if let Some(&d) = depths.get(name) {
        return if path.len() + d > family::MAX_CHAIN { Err(too_deep()) } else { Ok(d) };
    }
    if path.contains(&name) {
        return Err(format!("calculated field `{name}`'s formula comes back to itself"));
    }
    if path.len() >= family::MAX_CHAIN {
        return Err(too_deep());
    }
    let who = format!("calculated field `{name}`");
    path.push(name);
    let mut below = 0;
    for n in family::names(formula).map_err(|e| format!("{who}: {e}"))? {
        match kinds.get(n.as_str()) {
            None => return Err(format!("{who}: {}", unknown(&n))),
            Some(Kind::Text) => return Err(format!("{who}: `{n}` is text, and a formula reads numbers")),
            Some(_) => below = below.max(follow(&n, formulas, kinds, unknown, path, depths)?),
        }
    }
    path.pop();
    if path.len() + below + 1 > family::MAX_CHAIN {
        return Err(too_deep());
    }
    depths.insert(name, below + 1);
    Ok(below + 1)
}

/// An element's values, as a row of a schedule works them out: its category's fields' from its
/// JSON, and calculated ones' from their formulas.
struct Row<'a> {
    m: &'a Model,
    e: &'a Element,
    /// The category of the schedule it is a row of: `e`'s, but for a mass floor, which is a row of a mass.
    cat: &'a str,
    /// Its element's JSON, less what is measured from its solids (`json::measured`), which is found as a field asks for it.
    json: Value,
    formulas: &'a BTreeMap<&'a str, (&'a str, Kind)>,
    done: BTreeMap<String, Value>,
    /// What is measured from its element's solids, once something asked for it.
    measured: std::cell::OnceCell<serde_json::Map<String, Value>>,
}

impl Row<'_> {
    /// Field `name`'s value; `null` where it has none.
    fn get(&mut self, name: &str) -> Value {
        self.value(name, &mut Vec::new())
    }

    fn value(&mut self, name: &str, path: &mut Vec<String>) -> Value {
        if let Some(v) = self.done.get(name) {
            return v.clone();
        }
        let formulas = self.formulas;
        let v = match formulas.get(name) {
            // Read at check; here, a field with no value leaves it with none.
            Some(_) if path.iter().any(|p| p == name) || path.len() >= family::MAX_CHAIN => Value::Null,
            Some(&(formula, kind)) => {
                path.push(name.to_string());
                let x = family::eval(formula, &mut |n: &str| match self.value(n, path) {
                    Value::Bool(b) => Ok(if b { 1.0 } else { 0.0 }),
                    v => v.as_f64().ok_or_else(|| format!("`{n}` has no number")),
                });
                path.pop();
                match (x, kind) {
                    (Ok(x), Kind::YesNo) => Value::Bool(x != 0.0),
                    (Ok(x), _) => serde_json::json!(fine(x)),
                    (Err(_), _) => Value::Null,
                }
            }
            None => self.field(name),
        };
        self.done.insert(name.to_string(), v.clone());
        v
    }

    /// Key `k` of its element's JSON: what is measured from the element's solids is made now, once, for the row that shows it.
    fn json_get(&self, k: &str) -> Option<&Value> {
        self.json.get(k).or_else(|| {
            let id = self.json.get("id")?.as_u64()?;
            crate::json::is_measured(k).then(|| self.measured.get_or_init(|| crate::json::measured(self.m, id)).get(k)).flatten()
        })
    }

    /// One of its category's fields: its own, a project parameter's, or its family's.
    fn field(&self, name: &str) -> Value {
        self.field_of(self.cat, name)
    }

    /// One of category `cat`'s fields, of its element.
    fn field_of(&self, cat: &str, name: &str) -> Value {
        let (m, j) = (self.m, &self.json);
        if let Some((_, kind, from)) = own(cat).1.iter().find(|(n, _, _)| *n == name && !gives_way(m, cat, name)) {
            let number = |v: Option<&Value>| v.and_then(Value::as_f64).unwrap_or(0.0);
            return match *from {
                From::Key(k) if matches!(kind, Kind::Text) => match j.get(k) {
                    Some(Value::String(s)) if s.is_empty() => Value::Null,
                    Some(v) => v.clone(),
                    None => Value::Null,
                },
                From::Key(k) => serde_json::json!(number(self.json_get(k))),
                From::Ref(k) => {
                    let to = j.get(k).and_then(|g| serde_json::from_value::<crate::model::Guid>(g.clone()).ok());
                    serde_json::json!(to.and_then(|g| m.elements.id(g)).map_or(0.0, |id| id as f64))
                }
                From::Level => j
                    .get("level")
                    .and_then(|l| serde_json::from_value::<crate::model::Guid>(l.clone()).ok())
                    .and_then(|l| m.level(l))
                    .map_or(Value::Null, |l| Value::String(l.name.clone())),
                From::Metres(k) => serde_json::json!(fine(number(j.get(k)) * 1000.0)),
                From::PathLength => {
                    let path: Vec<crate::geom::P2> = j.get("path").and_then(|p| serde_json::from_value(p.clone()).ok()).unwrap_or_default();
                    serde_json::json!(fine(path.windows(2).map(|w| w[0].dist(w[1])).sum::<f64>()))
                }
                From::Count => serde_json::json!(1.0),
                From::Opt(k) => j.get(k).filter(|v| v.is_number()).cloned().unwrap_or(Value::Null),
                From::Flag(k) => Value::Bool(j.get(k).and_then(Value::as_bool).unwrap_or(false)),
                From::Of(k, field) => match j.get(k).and_then(|o| o.get(field)) {
                    Some(Value::String(s)) if !s.is_empty() => Value::String(s.clone()),
                    _ => Value::Null,
                },
                From::Operation => j
                    .get("operation")
                    .and_then(Value::as_str)
                    .and_then(crate::model::Operation::parse)
                    .map_or(Value::Null, |op| Value::String(m.language.word(op.label()).to_string())),
                // Its parameter of that name, or its wall's for a door or window with none; a phase it holds none of
                // is the project's first.
                From::Param => match phasing::value(m, self.e, name).or_else(|| of_host(m, self.e, name)) {
                    Some(v) if !v.is_empty() => Value::String(v.to_string()),
                    _ if name == phasing::CREATED => m.phases.first().map_or(Value::Null, |p| Value::String(p.clone())),
                    _ => Value::Null,
                },
                From::Category => Value::String(self.e.category().to_string()),
                From::Material => self.material(),
                From::Shared => self.shared(name, *kind),
            };
        }
        // A family's own first: where a project parameter has the name too, the family's is tied to it, and is its value here.
        if let Some((family, _)) = self.e.family()
            && let Some(p) = m.families.get(family).and_then(|f| f.parameters.iter().find(|p| p.name == name))
        {
            let v = j.get("values").and_then(|v| v.get(name)).cloned().unwrap_or(Value::Null);
            return match (p.kind, v.as_f64()) {
                (family::Kind::YesNo, Some(x)) => Value::Bool(x != 0.0),
                // A family's areas and volumes are in mm² and mm³; schedules show m² and m³.
                (family::Kind::Area, Some(x)) => serde_json::json!(fine(x / 1e6)),
                (family::Kind::Volume, Some(x)) => serde_json::json!(fine(x / 1e9)),
                (k, _) if k.text() && v.as_str() == Some("") => Value::Null,
                _ => v,
            };
        }
        if let Some(p) = m.parameters.get(name).filter(|p| p.categories.iter().any(|c| c == cat)) {
            return match crate::parameters::value_of(m, self.e, name, p) {
                Some(v) => v.clone(),
                // Unset, a yes or no is no, as the palette shows it.
                None if p.kind == ParameterKind::YesNo => Value::Bool(false),
                None => Value::Null,
            };
        }
        // Its type's identity data, read from the element's JSON.
        if let Some((_, _, from)) = identity(cat).iter().find(|(n, _, _)| *n == name) {
            return match *from {
                From::Opt(k) => j.get(k).filter(|v| v.is_number()).cloned().unwrap_or(Value::Null),
                From::Key(k) => match j.get(k) {
                    Some(Value::String(s)) if !s.is_empty() => Value::String(s.clone()),
                    _ => Value::Null,
                },
                _ => Value::Null,
            };
        }
        Value::Null
    }

    /// Field `name`, holding `kind`, as its element's own category has it; else an area worked out from its sizes.
    fn shared(&self, name: &str, kind: Kind) -> Value {
        let cat = self.e.category();
        if own(cat).1.iter().any(|(n, k, _)| *n == name && *k == kind) {
            return self.field_of(cat, name);
        }
        let by = |a: &str, b: &str| match (self.field_of(cat, a).as_f64(), self.field_of(cat, b).as_f64()) {
            (Some(x), Some(y)) => serde_json::json!(fine(x * y / 1e6)),
            _ => Value::Null,
        };
        match (cat, name) {
            ("door" | "window", "Area") => by("Width", "Height"),
            _ => Value::Null,
        }
    }

    /// What its element is made of: its type's structure layer's material, or its thickest's; a run's type's; or its
    /// family's first material parameter's value. `null` where it says none.
    fn material(&self) -> Value {
        let (m, e) = (self.m, self.e);
        let ty = self.json.get("type").and_then(Value::as_str).unwrap_or_default();
        let layers = match e.category() {
            "wall" => m.types.wall.get(ty).map(|t| &t.layers),
            "floor" => m.types.floor.get(ty).map(|t| &t.layers),
            "roof" => m.types.roof.get(ty).map(|t| &t.layers),
            "ceiling" => m.types.ceiling.get(ty).map(|t| &t.layers),
            _ => None,
        };
        let named = |l: &&crate::model::Layer| !l.material.trim().is_empty();
        // A curtain panel's and a mullion's is its type's own.
        let part = match e {
            Element::CurtainPanel(_) => m.types.curtain_panel.get(ty).map(|t| t.material.clone()),
            Element::Mullion(_) => m.types.mullion.get(ty).map(|t| t.material.clone()),
            _ => None,
        };
        let name = match layers {
            _ if part.is_some() => part,
            Some(ls) => ls
                .iter()
                .filter(named)
                .find(|l| matches!(l.function, crate::model::Function::Structure))
                .or_else(|| ls.iter().filter(named).max_by(|a, b| a.thickness.total_cmp(&b.thickness)))
                .map(|l| l.material.clone()),
            None => match (m.run_type(e), e.family()) {
                (Some(t), _) => Some(t.material.clone()),
                (None, Some((family, _))) => m.families.get(family).and_then(|f| {
                    f.parameters
                        .iter()
                        .filter(|p| p.kind == family::Kind::Material)
                        .find_map(|p| self.json.get("values")?.get(&p.name)?.as_str().map(String::from))
                }),
                _ => None,
            },
        };
        name.filter(|n| !n.trim().is_empty()).map_or(Value::Null, Value::String)
    }
}

/// What curtain panel or mullion `e` holds none of under `key` (a phase, a design option): its wall's, as a door's is.
fn of_host<'a>(m: &'a Model, e: &Element, key: &str) -> Option<&'a str> {
    let host = match e {
        Element::CurtainPanel(p) => p.host,
        Element::Mullion(x) => x.host,
        _ => return None,
    };
    m.wall(host)?.params.get(key)?.as_str()
}

/// `x` to the millionth, so sums and formulas come out as written.
#[doc(hidden)]
pub fn fine(x: f64) -> f64 {
    let r = (x * 1e6).round() / 1e6 + 0.0;
    if r.is_finite() { r } else { x }
}

/// What schedule `sc` of category `cat` has a row for, each with its JSON: an element of the category, or of the categories
/// a multi-category one lists. Of mass floors, a mass at each level it crosses, with its floor area there, its perimeter
/// and the volume up to the next such level or its top.
fn sources<'a>(m: &'a Model, sc: &Schedule, cat: &str) -> Vec<(Id, &'a Element, Value)> {
    if cat == MULTI {
        let cats = listed(sc);
        let rooms = Rooms::new(m);
        return m
            .elements
            .iter()
            .filter(|(_, e)| cats.iter().any(|c| c == e.category()))
            .map(|(id, e)| (*id, e, element_json_light(m, *id, &rooms)))
            .collect();
    }
    if cat != "massfloor" {
        let rooms = Rooms::new(m);
        // A parking space is a component of the Parking category.
        let of = |e: &Element| match e {
            Element::Component(c) if cat == "parking" => crate::carpark::is_bay(m, c),
            _ => e.category() == cat,
        };
        return m.elements.iter().filter(|(_, e)| of(e)).map(|(id, e)| (*id, e, element_json_light(m, *id, &rooms))).collect();
    }
    let mut out = Vec::new();
    for (&id, e) in &m.elements {
        let Element::Mass(ms) = e else { continue };
        for (level, z, up) in m.mass_slices(ms) {
            let outline = m.mass_outline(ms, z);
            let (area, perimeter) = (crate::geom::area(&outline).abs(), crate::geom::perimeter(&outline));
            out.push((
                id,
                e,
                serde_json::json!({
                    "id": id, "mass": ms.name, "level": level, "area_m2": crate::units::m2(area),
                    "perimeter_m": (perimeter / 10.0).round() / 100.0, "volume_m3": (m.mass_volume(ms, z, z + up) / 1e7).round() / 100.0,
                }),
            ));
        }
    }
    out
}

/// Schedule `sc`'s table: a column for each of its fields, a row for each element its filters keep,
/// sorted by its sort fields (by its first column unless it says; a phase field in the project's
/// order of phases) or, grouped, a row for each set of their values; its totals under them.
pub fn table(m: &Model, sc: &Schedule) -> Result<Table, String> {
    let cat = category(&sc.of);
    if own(&cat).1.is_empty() {
        return Err(format!("no schedule of `{}`; there are schedules of: {}, {MULTI}", sc.of, categories().join(", ")));
    }
    let available = fields(m, &cat);
    let fields = chosen(sc, &cat);
    let formulas: BTreeMap<&str, (&str, Kind)> =
        fields.iter().filter_map(|f| Some((f.name.as_str(), (f.formula.as_deref()?, f.kind.unwrap_or_default())))).collect();
    let columns: Vec<Column> = fields
        .iter()
        .map(|f| Column {
            heading: f.heading.clone().unwrap_or_else(|| f.name.clone()),
            kind: match f.formula {
                Some(_) => f.kind.unwrap_or_default(),
                None => available.iter().find(|(n, _)| *n == f.name).map_or(Kind::Text, |(_, k)| *k),
            },
        })
        .collect();
    let kind_of = |n: &str| formulas.get(n).map(|(_, k)| *k).or_else(|| available.iter().find(|(a, _)| a == n).map(|(_, k)| *k));
    let sort: Vec<(&str, bool)> = match (sc.sort.is_empty(), sc.grouped, fields.first()) {
        (true, false, Some(first)) => vec![(first.name.as_str(), false)],
        _ => sc.sort.iter().map(|s| (s.field.as_str(), s.descending)).collect(),
    };
    // Each element its filters keep: its cells, its sort fields' values, and itself.
    let mut rows: Vec<(Vec<Value>, Vec<Value>, Id)> = Vec::new();
    for (id, e, json) in sources(m, sc, &cat) {
        let mut row = Row { m, e, cat: &cat, json, formulas: &formulas, done: BTreeMap::new(), measured: Default::default() };
        if sc.filters.iter().all(|f| keeps(f, &row.get(&f.field), kind_of(&f.field), m.units)) {
            let cells = fields.iter().map(|f| row.get(&f.name)).collect();
            rows.push((cells, sort.iter().map(|(n, _)| sorts_as(m, &cat, n, row.get(n))).collect(), id));
        }
    }
    rows.sort_by(|(_, a, _), (_, b, _)| {
        for ((_, down), (x, y)) in sort.iter().zip(a.iter().zip(b)) {
            let o = natural(x, y);
            if o != Ordering::Equal {
                return if *down { o.reverse() } else { o };
            }
        }
        Ordering::Equal
    });
    let summed = |f: &Field| f.total || (f.formula.is_none() && f.name == "Count");
    let totals = fields.iter().any(|f| f.total).then(|| {
        fields.iter().enumerate().map(|(i, f)| if f.total { sum(rows.iter().map(|(cells, ..)| &cells[i])) } else { Value::Null }).collect()
    });
    let (rows, ids) = if sc.grouped {
        let mut groups: Vec<(Vec<Vec<Value>>, Vec<Id>)> = Vec::new();
        let mut last: Option<&Vec<Value>> = None;
        for (cells, keys, id) in &rows {
            match (groups.last_mut(), last) {
                (Some((g, ids)), Some(k)) if k.iter().zip(keys).all(|(a, b)| natural(a, b) == Ordering::Equal) => {
                    g.push(cells.clone());
                    ids.push(*id);
                }
                _ => groups.push((vec![cells.clone()], vec![*id])),
            }
            last = Some(keys);
        }
        let ids = groups.iter().map(|(_, ids)| ids.clone()).collect();
        let rows = groups
            .into_iter()
            .map(|(g, _)| {
                fields
                    .iter()
                    .enumerate()
                    .map(|(i, f)| {
                        let column = g.iter().filter_map(|cells| cells.get(i));
                        if summed(f) {
                            sum(column)
                        } else {
                            let mut column = column;
                            let first = column.next().cloned().unwrap_or(Value::Null);
                            if column.all(|v| natural(v, &first) == Ordering::Equal) { first } else { Value::Null }
                        }
                    })
                    .collect()
            })
            .collect();
        (rows, ids)
    } else {
        rows.into_iter().map(|(cells, _, id)| (cells, vec![id])).unzip()
    };
    Ok(Table { columns, rows, ids, totals })
}

/// What field `name` of category `cat` sorts and groups by, where a row's value for it is `v`: a phase, its place
/// in the project's order (a phase never taken down comes after every phase), not its name; the rest, itself.
fn sorts_as(m: &Model, cat: &str, name: &str, v: Value) -> Value {
    if !matches!(name, phasing::CREATED | phasing::DEMOLISHED) || !own_field(cat, name) {
        return v;
    }
    serde_json::json!(v.as_str().and_then(|p| phasing::index(m, p)).unwrap_or(m.phases.len()))
}

/// The numbers among `values`, summed.
fn sum<'a>(values: impl Iterator<Item = &'a Value>) -> Value {
    serde_json::json!(fine(values.filter_map(Value::as_f64).sum::<f64>()))
}

/// Whether filter `f` keeps a value `v` of a field holding `kind`: text in any case; numbers as the
/// schedule shows them in `units` (two that show the same are equal); no value only for
/// `has-no-value` and the filters saying "not".
fn keeps(f: &Filter, v: &Value, kind: Option<Kind>, units: Units) -> bool {
    let empty = v.is_null() || v.as_str() == Some("");
    let text = |v: &Value| cell(v).to_lowercase();
    let (a, b) = (text(v), text(&f.value));
    let numbers = (v.as_f64(), f.value.as_f64(), kind.filter(|k| *k != Kind::Text));
    let order = || match numbers {
        (Some(x), Some(y), Some(k)) if shown(units, k, &serde_json::json!(x)) == shown(units, k, &serde_json::json!(y)) => Ordering::Equal,
        (Some(x), Some(y), Some(_)) => x.total_cmp(&y),
        _ => natural(&Value::String(a.clone()), &Value::String(b.clone())),
    };
    let same = || match numbers {
        (Some(_), Some(_), Some(_)) => order() == Ordering::Equal,
        _ => a == b,
    };
    match f.op {
        Op::HasValue => !empty,
        Op::HasNoValue => empty,
        Op::NotEquals => empty || !same(),
        Op::NotContains => empty || !a.contains(&b),
        Op::NotBeginsWith => empty || !a.starts_with(&b),
        Op::NotEndsWith => empty || !a.ends_with(&b),
        _ if empty => false,
        Op::Equals => same(),
        Op::Contains => a.contains(&b),
        Op::BeginsWith => a.starts_with(&b),
        Op::EndsWith => a.ends_with(&b),
        Op::Greater => order() == Ordering::Greater,
        Op::GreaterOrEqual => order() != Ordering::Less,
        Op::Less => order() == Ordering::Less,
        Op::LessOrEqual => order() != Ordering::Greater,
    }
}

/// A column's heading as a schedule shows it in `units`: an area's says m² or ft², a volume's m³ or ft³.
pub fn heading(units: Units, column: &Column) -> String {
    match column.kind {
        Kind::Area => format!(ui_msg!("{} ({})"), column.heading, units.area(0.0).1),
        Kind::Volume => format!(ui_msg!("{} ({})"), column.heading, units.volume(0.0).1),
        _ => column.heading.clone(),
    }
}

/// A cell as a schedule shows it in `units`: lengths as drawings show them; areas to two places,
/// so the column lines up; other numbers to the hundredth; yes or no as `Yes` or `No` (English,
/// for the caller to say in its language); text as it is.
pub fn shown(units: Units, kind: Kind, v: &Value) -> String {
    match (v, kind) {
        (Value::Bool(b), _) => (if *b { msg!("Yes") } else { msg!("No") }).into(),
        (v, Kind::Length) if v.is_number() => units.length(v.as_f64().unwrap_or(0.0)),
        (v, Kind::Area) if v.is_number() => format!("{:.2}", units.area(v.as_f64().unwrap_or(0.0) * 1e6).0),
        (v, Kind::Volume) if v.is_number() => format!("{:.2}", units.volume(v.as_f64().unwrap_or(0.0) * 1e9).0),
        (Value::Number(x), _) => format!("{}", (x.as_f64().unwrap_or(0.0) * 100.0).round() / 100.0 + 0.0),
        (v, _) => cell(v),
    }
}

/// Two texts in the order `natural` puts them.
pub fn natural_text(a: &str, b: &str) -> Ordering {
    natural(&Value::String(a.into()), &Value::String(b.into()))
}

/// Numbers (and numeric text such as marks "2" and "10") by value first, then other text, in any
/// case first.
fn natural(a: &Value, b: &Value) -> Ordering {
    let key = |v: &Value| {
        let s = cell(v);
        (s.trim().parse::<f64>().ok(), s.to_lowercase(), s)
    };
    match (key(a), key(b)) {
        ((Some(x), _, _), (Some(y), _, _)) => x.total_cmp(&y),
        ((Some(_), _, _), (None, _, _)) => Ordering::Less,
        ((None, _, _), (Some(_), _, _)) => Ordering::Greater,
        ((None, x, s), (None, y, t)) => x.cmp(&y).then(s.cmp(&t)),
    }
}

fn cell(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        v => v.to_string(),
    }
}

/// The table as CSV: its headings (in metric), its rows, then its totals. Text a spreadsheet would
/// take for a formula (`=`, `+`, `-`, `@` first) starts with a `'`.
pub fn to_csv(t: &Table) -> String {
    let quote = |s: String| if s.contains([',', '"', '\n', '\r']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s };
    let text = |s: String| if s.starts_with(['=', '+', '-', '@', '\t', '\r']) { format!("'{s}") } else { s };
    let mut out = t.columns.iter().map(|c| quote(text(heading(Units::Millimetres, c)))).collect::<Vec<_>>().join(",");
    out.push('\n');
    for row in t.rows.iter().chain(&t.totals) {
        let cells: Vec<String> = row.iter().map(|v| quote(if v.is_string() { text(cell(v)) } else { cell(v) })).collect();
        out.push_str(&cells.join(","));
        out.push('\n');
    }
    out
}

/// The table as a workbook of one sheet named `name`: its headings (in metric) in bold, its rows, then its totals. Numbers
/// go in as numbers, so the spreadsheet sums them; text as text, never a formula.
pub fn to_xlsx(t: &Table, name: &str) -> Vec<u8> {
    let (headings, rows) = cells(t);
    crate::xlsx::workbook(name, &headings, &rows)
}

/// The table as an OpenDocument spreadsheet (`.ods`) of one sheet named `name`, as [`to_xlsx`] writes it.
pub fn to_ods(t: &Table, name: &str) -> Vec<u8> {
    let (headings, rows) = cells(t);
    crate::ods::spreadsheet(name, &headings, &rows)
}

/// The table's headings, and its rows and totals as a spreadsheet's cells: numbers as numbers, in millimetres.
fn cells(t: &Table) -> (Vec<String>, Vec<Vec<crate::xlsx::Cell>>) {
    use crate::xlsx::Cell;
    let headings: Vec<String> = t.columns.iter().map(|c| heading(Units::Millimetres, c)).collect();
    let rows: Vec<Vec<Cell>> = t
        .rows
        .iter()
        .chain(&t.totals)
        .map(|row| {
            row.iter()
                .map(|v| match v {
                    Value::Number(x) => x.as_f64().map_or(Cell::Empty, Cell::Number),
                    Value::Null => Cell::Empty,
                    v => Cell::Text(cell(v)),
                })
                .collect()
        })
        .collect();
    (headings, rows)
}

#[cfg(test)]
#[path = "schedule_tests.rs"]
mod tests;

#[cfg(test)]
mod saved_tests {
    use std::io::Read;

    use serde_json::json;

    use super::*;

    /// The site's categories: how many columns a schedule of each shows unless it chooses, and every field it had.
    const SITE: [(&str, usize, &[&str]); 4] = [
        (
            "site",
            6,
            &[
                "Id",
                "Kind",
                "Use",
                "Name",
                "Level",
                "Area",
                "Phase",
                "Stalls",
                "Source",
                "Count",
                "Phase Created",
                "Phase Demolished",
                "Design Option",
            ],
        ),
        ("propertyline", 4, &["Id", "Name", "Level", "Area", "Perimeter", "Count"]),
        (
            "toposolid",
            5,
            &[
                "Id",
                "Type",
                "Level",
                "Area",
                "Thickness",
                "Volume",
                "Cut",
                "Fill",
                "Net Cut/Fill",
                "Count",
                "Phase Created",
                "Phase Demolished",
            ],
        ),
        (
            "subdivision",
            5,
            &["Id", "Type", "Name", "Role", "Level", "Host", "Area", "Height Offset", "Count", "Phase Created", "Phase Demolished"],
        ),
    ];

    /// The saved project of ours `name`, as its file has it.
    fn saved(name: &str) -> Value {
        let file = format!("{}/../core/tests/baseline/saved/{name}.bimcraft.gz", env!("CARGO_MANIFEST_DIR"));
        let mut text = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(file).unwrap()).read_to_string(&mut text).unwrap();
        serde_json::from_str(&text).unwrap()
    }

    /// Schedule `sc` put in the file `v`: its id.
    fn put(v: &mut Value, mut sc: Value) -> Id {
        let id = v["next_id"].as_u64().unwrap();
        sc["category"] = json!("schedule");
        sc["guid"] = json!(crate::ids::Guid::new());
        v["elements"][id.to_string()] = sc;
        v["next_id"] = json!(id + 1);
        id
    }

    #[test]
    fn a_saved_schedule_named_as_one_every_project_has_now_is_renamed() {
        let mut v = saved("ours-33-documents");
        let doors = put(&mut v, json!({"name": "Sheet List", "of": "door"}));
        let several = put(&mut v, json!({"name": " sheet list ", "of": "multicategory"}));
        let taken = put(&mut v, json!({"name": "Custom Sheet List", "of": "wall"}));
        let own = put(&mut v, json!({"name": "Window Schedule", "of": "windows"}));
        let m = Model::from_json(&v.to_string()).unwrap();
        m.check().unwrap();
        let names = [doors, several, taken, own].map(|id| m.view_name(id).unwrap_or_default());
        assert_eq!(names, ["Custom Sheet List 2", "Custom sheet list", "Custom Sheet List", "Window Schedule"]);
        assert_eq!(standard(&m, "sheet").0, None, "the sheets' own is as every project has it");
    }

    #[test]
    fn a_saved_family_parameter_named_as_a_newer_field_of_components_stays_the_column() {
        let mut v = saved("ours-33-services");
        let parameters = v["families"]["Rack"]["parameters"].as_array_mut().unwrap();
        parameters.push(json!({"name": "Host", "kind": "text", "value": "Duct"}));
        parameters.push(json!({"name": "Mains", "kind": "number", "value": 200.0}));
        let ducted = json!([{"field": "Host", "op": "contains", "value": "duc"}]);
        v["view_filters"] = json!({"Ducted": {"categories": ["component"], "rules": ducted.clone()}});
        let fields = json!([{"name": "Family"}, {"name": "Host"}, {"name": "Mains", "total": true}]);
        let every = put(&mut v, json!({"name": "Every", "of": "component", "fields": fields.clone()}));
        let some = put(&mut v, json!({"name": "Some", "of": "component", "fields": fields, "filters": ducted}));
        let m = Model::from_json(&v.to_string()).unwrap();
        m.check().unwrap();
        let shown = |id: Id| {
            let Some(Element::Schedule(sc)) = m.elements.get(id) else { panic!("{id} is gone") };
            table(&m, sc).unwrap()
        };
        let t = shown(every);
        assert_eq!(t.columns.iter().map(|c| c.kind).collect::<Vec<_>>(), [Kind::Text, Kind::Text, Kind::Number]);
        assert!(t.rows.len() > 1);
        for row in &t.rows {
            let said = if row[0] == json!("Rack") { [json!("Duct"), json!(200.0)] } else { [Value::Null, Value::Null] };
            assert_eq!(row[1..], said, "{}", row[0]);
        }
        assert_eq!(t.totals.unwrap()[2], json!(200.0));
        let t = shown(some);
        assert_eq!(t.rows, [vec![json!("Rack"), json!("Duct"), json!(200.0)]]);
        assert_eq!(m.view_filters["Ducted"].matching(&m), t.ids.concat().into_iter().collect::<BTreeSet<_>>());
        assert_eq!(field_text(&m, t.ids[0][0], "Host").as_deref(), Some("Duct"), "a tag of it");
        assert!(own_field("component", "Host"), "a project parameter still can't have the name");
    }

    #[test]
    fn a_saved_schedule_of_each_site_category_with_every_field_opens() {
        let mut v = saved("ours-33-site");
        let mut id = v["next_id"].as_u64().unwrap();
        for (of, _, names) in SITE {
            let every: Vec<Value> = names.iter().map(|n| json!({"name": n})).collect();
            let all =
                json!({"category": "schedule", "guid": crate::ids::Guid::new(), "name": format!("Every {of}"), "of": of, "fields": every});
            let plain = json!({"category": "schedule", "guid": crate::ids::Guid::new(), "name": format!("Plain {of}"), "of": of});
            for e in [all, plain] {
                v["elements"][id.to_string()] = e;
                id += 1;
            }
        }
        v["next_id"] = json!(id);
        let m = Model::from_json(&v.to_string()).unwrap();
        m.check().unwrap();
        for (of, shown, names) in SITE {
            for (name, columns) in [(format!("Every {of}"), names), (format!("Plain {of}"), &names[..shown])] {
                let Some(Element::Schedule(sc)) = named(&m, &name).and_then(|id| m.elements.get(id)) else { panic!("{name} is gone") };
                let t = table(&m, sc).unwrap();
                assert_eq!(t.columns.iter().map(|c| c.heading.as_str()).collect::<Vec<_>>(), columns, "{name}");
                assert!(!t.rows.is_empty(), "{name} lists the {of}s there are");
            }
        }
    }

    #[test]
    fn a_schedule_of_every_category_lists_no_sheets_and_no_property_lines() {
        let built = built();
        assert!(!built.contains(&"sheet") && !built.contains(&"propertyline"), "{built:?}");
        assert!(built.contains(&"wall") && built.contains(&"site"), "{built:?}");
        let mut categories = categories();
        let n = categories.len();
        categories.sort_unstable();
        categories.dedup();
        assert_eq!(categories.len(), n, "each category is there once");
    }

    #[test]
    fn a_project_parameter_takes_the_place_of_the_identity_data_of_its_name() {
        let mut m = Model::new("P");
        let p = crate::model::ProjectParameter { categories: vec!["wall".into()], ..Default::default() };
        m.parameters.insert("Description".into(), p);
        let level = m.levels().first().map(|(id, _)| m.guid(*id)).unwrap();
        let ty = m.types.wall.keys().next().cloned().unwrap();
        let wall = json!({
            "category": "wall", "type": ty, "level": level, "start": [0, 0], "end": [4000, 0], "height": 3000,
            "params": {"Description": "Party wall"},
        });
        let id = m.insert(serde_json::from_value(wall).unwrap());
        assert_eq!(field_text(&m, id, "Description").as_deref(), Some("Party wall"));
    }
}
