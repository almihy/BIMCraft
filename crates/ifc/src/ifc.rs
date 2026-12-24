//! IFC4 export (ISO 16739 as an ISO 10303-21 STEP file), the open BIM exchange format every BIM
//! tool reads. Levels become building storeys; walls (their plan outline, mitred where they join,
//! curved or straight), slabs, ceilings (coverings), spaces and columns get swept-solid bodies,
//! roofs, sloped slabs and walls attached to them closed shells of flat faces; each door and window
//! fills an opening element that voids its wall, so readers cut the hole, and a shaft voids each
//! slab, ceiling and roof it passes through with one; compound walls carry their layers as a
//! material layer set. A stair or a ramp is the sum of its parts: its flights, its landings and
//! the railings along it; a railing carries its rail's top line as its axis. What an element holds
//! of the project's parameters, and of its phase and design option, goes in property sets of its own;
//! the project's phases and design option sets in one on the project.

use bimcraft_i18n::ui_msg;

<<<<<<< HEAD
pub use crate::ifc_classes as classes;
||||||| 445c3dcfb
pub mod classes;
=======
pub mod classes;
mod v2x3;
>>>>>>> bim-par-upstream-moved-s1b

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use crate::family::ConnectorKind;
use crate::geom::{self, P2};
use serde_json::Value;

use crate::geom::v3::P3;
use crate::ids::compress;
use crate::model::{Element, Function, Guid, Id, Layer, Model, Operation, ParameterKind, Railing, RoomArea, heading, mix};
use crate::phasing;
use crate::stairs;
use crate::walls::{self, Axis};

// What a GlobalId is for, so each one stays the same from export to export.
const PROJECT: u64 = 1;
const SITE: u64 = 2;
const BUILDING: u64 = 3;
const STOREY: u64 = 4;
const ELEMENT: u64 = 5;
const OPENING: u64 = 6;
const VOIDS: u64 = 7;
const FILLS: u64 = 8;
const AGGREGATES: u64 = 9;
const CONTAINS: u64 = 10;
const SPACES: u64 = 11;
const MATERIALS: u64 = 12;
const SHAFT: u64 = 13;
const SHAFT_VOIDS: u64 = 14;
const FLIGHT: u64 = 15;
const LANDING: u64 = 16;
const PARTS: u64 = 17;
const SLAB_MATERIALS: u64 = 18;
const COMPONENT_MATERIALS: u64 = 19;
const PROPERTIES: u64 = 20;
const DEFINES: u64 = 21;
const PHASED: u64 = 22;
const PHASED_DEFINES: u64 = 23;
const RUN_MATERIALS: u64 = 40;
const RUN_PROPERTIES: u64 = 41;
const RUN_DEFINES: u64 = 42;
const COMMON: u64 = 43;
const COMMON_DEFINES: u64 = 44;
const SYSTEMS: u64 = 45;
const SYSTEM_MEMBERS: u64 = 46;
const LOFTED: u64 = 47;
const LOFTED_DEFINES: u64 = 48;
const QUANTITIES: u64 = 49;
const QUANTITY_DEFINES: u64 = 50;
#[doc(hidden)]
pub const TYPES: u64 = 51;
const TYPE_DEFINES: u64 = 52;
const DEVICE: u64 = 53;
const DEVICE_DEFINES: u64 = 54;
const CONNECTOR: u64 = 55;
const CONNECTOR_DEFINES: u64 = 56;
const TYPE_MATERIALS: u64 = 57;
const USAGE_MATERIALS: u64 = 58;
<<<<<<< HEAD
const MAKER: u64 = 59;
const MAKER_DEFINES: u64 = 60;
const TYPE_DATA: u64 = 61;
const TYPE_DATA_DEFINES: u64 = 62;
const CURTAIN_SET: u64 = 63;
const CURTAIN_DEFINES: u64 = 64;
const CURTAIN_PART_SET: u64 = 65;
const CURTAIN_PART_DEFINES: u64 = 66;
||||||| 445c3dcfb
=======
const CLASSIFIES: u64 = 59;
const REFERENCED: u64 = 60;
const WALLED: u64 = 61;
const WALLED_DEFINES: u64 = 62;
const FACE_OPENING: u64 = 63;
const FACE_VOIDS: u64 = 64;
const CIRCUIT_PARTS: u64 = 65;
const CIRCUIT_PROPERTIES: u64 = 66;
const CIRCUIT_DEFINES: u64 = 67;
const BREAKER: u64 = 68;
const BREAKER_PROPERTIES: u64 = 69;
const BREAKER_DEFINES: u64 = 70;
const DISTRIBUTION: u64 = 71;
const DISTRIBUTION_MEMBERS: u64 = 72;
const GRID: u64 = 73;
const GRID_CONTAINS: u64 = 74;
const PLOT_PROPERTIES: u64 = 75;
const PLOT_DEFINES: u64 = 76;
const PLOT_NAMES: u64 = 77;
const PLOT_NAMES_DEFINES: u64 = 78;
const PANEL_PROPERTIES: u64 = 79;
const PANEL_DEFINES: u64 = 80;
const DISTRIBUTION_SERVES: u64 = 81;
const CIRCUIT_MEMBERS: u64 = 82;
const CLASSIFIED: u64 = 83;
const INFO: u64 = 84;
const INFO_DEFINES: u64 = 85;
const MAP: u64 = 86;
const MAP_DEFINES: u64 = 87;
const CRS: u64 = 88;
const CRS_DEFINES: u64 = 89;
const STAIR_COVERS: u64 = 90;
const STAIR_MEMBERS: u64 = 91;
const FLIGHT_PSET: u64 = 94;
const FLIGHT_PSET_DEFINES: u64 = 95;
const STAIR_OWN: u64 = 96;
const STAIR_OWN_DEFINES: u64 = 97;
const STAIR_MATERIALS: u64 = 98;
>>>>>>> bim-par-upstream-moved-s1b

/// Site footprint metadata in curve order: Names, Guids and Levels (native GUIDs).
pub const PROPERTY_LINES: &str = "BIMCraft_PropertyLines";

/// The property set an element's values of the project's parameters go in, less those whose parameter names another set for
/// its category.
pub const PARAMETERS: &str = "Project Parameters";

/// The set an element's `Pset_ElectricalDeviceCommon`'s values go in, of a device's power connector.
const DEVICE_SET: &str = "Pset_ElectricalDeviceCommon";

/// Whether a project parameter's values may go in IFC in property set `name`: not one BIMCraft reads into fields of its own, nor
/// its project parameters' own set, which is where a parameter naming no set goes.
pub fn foreign_set(name: &str) -> bool {
    name != PARAMETERS && name != SEPARATION && !name.starts_with("BIMCraft_")
}

/// Whether the export writes property `name` of set `set` itself, from what an element is: its `LoadBearing` and `Status` in
/// its `Pset_*Common`, a device's poles, power factor and voltage. A value of a parameter of that name there is the export's.
pub fn own_property(set: &str, name: &str) -> bool {
    let common = set.starts_with("Pset_") && set.ends_with("Common");
    (common && matches!(name, "LoadBearing" | "Status"))
        || (set == DEVICE_SET && matches!(name, "NumberOfPoles" | "PowerFactor" | "RatedVoltage"))
        || stair_property(set, name)
}

/// Whether property `name` of set `set` is one the export works out of a stair itself, in its common set and its flights':
/// what the stair is (its risers, its going, its headroom), never a parameter of it, so an import leaves it out.
pub fn stair_property(set: &str, name: &str) -> bool {
    matches!(set, "Pset_StairCommon" | "Pset_StairFlightCommon")
        && matches!(
            name,
            "NumberOfRiser"
                | "NumberOfTreads"
                | "RiserHeight"
                | "TreadLength"
                | "NosingLength"
                | "WalkingLineOffset"
                | "RequiredHeadroom"
                | "Headroom"
                | "WaistThickness"
                | "IsExternal"
        )
}

/// A number for `text`, the same each time: what keys a GlobalId made for a name.
fn key_of(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

/// The property set a run's justification and category go in (its system is an IfcSystem it is assigned to).
pub const RUN: &str = "BIMCraft_Run";
/// BIMCraft's own property set on a stair: the stair as BIMCraft holds it (its path, spiral, sketch, winders, landings),
/// and its type, so an import makes it a stair again rather than measuring its solids.
pub const STAIR: &str = "BIMCraft_Stair";

/// The property set a distribution board's data goes in: `Mains` (amperes), `Slots`, `DistributionSystem` (its name) and `SupplyFrom`
/// (the GlobalId of the board that supplies it). The system is also an IfcDistributionSystem the board is assigned to, which is
/// what another tool reads it from.
pub const PANEL: &str = "BIMCraft_Panel";

/// The property set a circuit's own data goes in, on its `IfcDistributionCircuit`: `Number`, `Rating` (the breaker, amperes), `Poles`,
/// `Voltage` (the name, when it names one), `Classification`, `DemandFactor`, `Panel` (the GlobalId of its board, which is the
/// board's GUID) and `Wires` (JSON). Its devices are what is assigned to it, with its breaker, an `IfcProtectiveDevice`.
pub const CIRCUIT_SET: &str = "BIMCraft_Circuit";

/// The property set a lofted mass records how its footprint and its top outline pair up in, corner for corner (the body is
/// a closed face set that doesn't say): `Loft`, JSON `{bottom, top}`.
pub const LOFT: &str = "BIMCraft_Mass";

/// A wall's authored location line (`Location`), and the GlobalIds of the roof or floor its top and base follow
/// (`AttachTop`, `AttachBase`). Its Axis representation lies on that location line.
pub const WALL: &str = "BIMCraft_Wall";

/// The object type a room separation line's virtual element carries, which the import reads it back by.
pub const SEPARATION: &str = "RoomSeparation";

<<<<<<< HEAD
/// The object type a property line's virtual element carries.
pub const PROPERTY_LINE: &str = "PropertyLine";

||||||| 445c3dcfb
=======
/// A lone grid axis cannot form an IfcGrid's two nonempty, disjoint axis sets. Its curve annotation carries this object
/// type so import can restore it as a native grid rather than inventing another axis.
pub const GRID_AXIS: &str = "BIMCraft_GridAxis";

>>>>>>> bim-par-upstream-moved-s1b
/// The property set what a placed device's connector says that IFC's `Pset_ElectricalDeviceCommon` has no property for goes
/// in: its load in VA (in all, and `LoadVAPhase1`… for each phase), its system and its classification.
pub const CONNECTOR_SET: &str = "BIMCraft_Connector";

<<<<<<< HEAD
/// The property set of a type's identity data (`type_data`) that has no property in IFC's `Pset_*Common` or
/// `Pset_ManufacturerTypeInformation`: its Description, Keynote, Assembly Code, URL, Cost and Type Comments, and its Type Mark
/// and Fire Rating where the element's own common set has no property for them.
pub const TYPE_DATA_SET: &str = "BIMCraft_TypeData";

/// The property set IFC4 has for who made a product and which of theirs it is: `Manufacturer` and `ModelLabel`.
pub const MAKER_SET: &str = "Pset_ManufacturerTypeInformation";

||||||| 445c3dcfb
=======
/// The property set on the project its information goes in, each field under the name Revit gives it
/// (`project_info::FIELDS`): what IFC's own attributes (the project's phase, the building's name and address) don't hold, and
/// those too, as typed, so they come back as they were.
pub const PROJECT_INFO: &str = "BIMCraft_ProjectInformation";

>>>>>>> bim-par-upstream-moved-s1b
/// The property set an element's phase and design option go in; on the project, its phases and design option sets.
pub const PHASING: &str = "BIMCraft_Phasing";
/// The property set on a curtain wall (an `IfcCurtainWall`) holding what IFC has no place for, as the JSON a project file
/// holds it in, so BIMCraft reads its own curtain wall back as it was: `Wall` (the wall: its line, its heights and its own grid
/// settings, removed segments and deleted mullions), `Types` (its type, and the panel and mullion types its type and its
/// parts name), `Lines` (the grid lines drawn by hand, each with its GUID) and `Freed` (the panels and mullions unpinned,
/// each by its key with its type).
pub const CURTAIN: &str = "BIMCraft_CurtainWall";
/// The property set on a curtain wall's part (an `IfcPlate`, an `IfcMember`): `Key`, which cell or segment of its wall's
/// grid it is.
pub const CURTAIN_PART: &str = "BIMCraft_CurtainPart";
/// The most text one property of [`CURTAIN`] holds, which a reader refuses past.
pub const MAX_CURTAIN_JSON: usize = 4 << 20;

/// What a `Phase Created` says of itself when the element holds none: it was made in the first phase.
pub const IMPLIED: &str = "Implied: no phase is set for it, so it was made in the first phase";

/// What a stair's or a ramp's IFC type is, by its landings: `kind` is STAIR or RAMP.
/// A stair's predefined type, as IFC4 names the shapes: from its landings, its path's turns, or its spiral.
fn stair_shape(st: &crate::model::Stair) -> String {
    if st.spiral.is_some() {
        return ".SPIRAL_STAIR.".into();
    }
    if !st.path.is_empty() {
        if st.path.iter().any(|p| p.arc != 0.0) {
            return ".CURVED_RUN_STAIR.".into();
        }
        // The turns between its flights: those at both ends of a landing are one turn.
        let mut turns: Vec<f64> = Vec::new();
        let mut from = st.start;
        let mut way: Option<f64> = None;
        let mut pending = 0.0;
        for p in &st.path {
            let d = p.to - from;
            if d.length() < 1e-6 {
                continue;
            }
            let a = d.1.atan2(d.0).to_degrees();
            if let Some(w) = way {
                pending += (a - w + 540.0).rem_euclid(360.0) - 180.0;
            }
            if !p.landing {
                if pending.abs() > 1.0 {
                    turns.push(pending);
                }
                pending = 0.0;
            }
            way = Some(a);
            from = p.to;
        }
        if st.path.iter().any(|p| p.winders > 0) {
            return match turns.len() {
                1 => ".QUARTER_WINDING_STAIR.".into(),
                2 if turns.windows(2).all(|p| p.first().map(|t| t.signum()) == p.get(1).map(|t| t.signum())) => {
                    ".HALF_WINDING_STAIR.".into()
                }
                _ => ".NOTDEFINED.".into(),
            };
        }
        let turned: Vec<crate::model::Landing> =
            turns.iter().map(|t| crate::model::Landing { turn: (t / 90.0).round() * 90.0, ..Default::default() }).collect();
        let landings = st.path.iter().filter(|p| p.landing).count();
        if turned.is_empty() && landings > 0 {
            return ".TWO_STRAIGHT_RUN_STAIR.".into();
        }
        return shape_of(&turned, "STAIR");
    }
    if st.landings.iter().any(|l| l.winders > 0) {
        return match st.landings.len() {
            1 => ".QUARTER_WINDING_STAIR.".into(),
            2 => ".HALF_WINDING_STAIR.".into(),
            _ => ".NOTDEFINED.".into(),
        };
    }
    shape_of(&st.landings, "STAIR")
}

fn shape_of(landings: &[crate::model::Landing], kind: &str) -> String {
    let turns: Vec<f64> = landings.iter().map(|l| l.turn).collect();
    let shape = match turns.as_slice() {
        [] => "STRAIGHT_RUN",
        [0.0] => "TWO_STRAIGHT_RUN",
        [t] if t.abs() == 90.0 => "QUARTER_TURN",
        [t] if t.abs() == 180.0 => "HALF_TURN",
        [a, b] if a.abs() == 90.0 && a == b => "TWO_QUARTER_TURN",
        _ => return ".NOTDEFINED.".into(),
    };
    format!(".{shape}_{kind}.")
}

/// A STEP string literal: `'` doubled, `\` doubled, anything outside printable ASCII as `\X2\…\X0\`
/// (UCS-2), or past it as `\X4\…\X0\` (UCS-4).
#[doc(hidden)]
pub fn s(text: &str) -> String {
    let mut out = String::from("'");
    for c in text.chars() {
        match c {
            '\'' => out.push_str("''"),
            '\\' => out.push_str(r"\\"),
            ' '..='~' => out.push(c),
            _ if u32::from(c) > 0xFFFF => {
                let _ = write!(out, r"\X4\{:08X}\X0\", u32::from(c));
            }
            _ => {
                let _ = write!(out, r"\X2\{:04X}\X0\", u32::from(c));
            }
        }
    }
    out.push('\'');
    out
}

/// A STEP real: always with a decimal point.
#[doc(hidden)]
pub fn real(x: f64) -> String {
    let x = if x.is_finite() && x != 0.0 { x } else { 0.0 };
    format!("{x:.6}").trim_end_matches('0').to_string()
}

/// A direction's ratio: as a real, to twelve places, so a turn reads back to the millionth of a degree.
pub(crate) fn ratio(x: f64) -> String {
    let x = if x.is_finite() && x != 0.0 { x } else { 0.0 };
    format!("{x:.12}").trim_end_matches('0').to_string()
}

/// A 22-character IFC GlobalId, the same for the same model, role and element on every export.
#[doc(hidden)]
pub fn guid(uid: u64, role: u64, id: u64) -> String {
    let hi = mix(uid ^ mix(role.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ id));
    let lo = mix(hi ^ id.rotate_left(17) ^ role);
    compress((u128::from(hi) << 64) | u128::from(lo))
}

/// A GUID's 128 bits folded to 64, to seed what an element writes beside itself.
fn fold(g: Guid) -> u64 {
    let v = g.as_u128();
    (v >> 64) as u64 ^ v as u64
}

/// UTC date and time of a Unix time, ISO 8601.
pub(crate) fn utc(secs: u64) -> String {
    // Days to civil date: Howard Hinnant's algorithm.
    let z = (secs / 86_400) as i64 + 719_468;
    let (era, doe) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let y = yoe + era * 400 + i64::from(m <= 2);
    let t = secs % 86_400;
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}", t / 3600, t % 3600 / 60, t % 60)
}

fn refs(ids: &[u64]) -> String {
    ids.iter().map(|i| format!("#{i}")).collect::<Vec<_>>().join(",")
}

struct Step {
    out: String,
    next: u64,
    uid: u64,
    /// Each element's GUID, by its id.
    own: BTreeMap<Id, Guid>,
    /// Shared: the origin placement, +Z, the model's context and its body subcontext.
    world: u64,
    z: u64,
    context: u64,
    body: u64,
    /// Each material written: it, and the surface style its colour shades with.
    materials: BTreeMap<String, (u64, Option<u64>)>,
    /// What goes in each element's `Pset_*Common`: its entity, the set's name and its properties, written once at the end.
    common: BTreeMap<Id, (u64, &'static str, Vec<u64>)>,
    /// The values of the project's parameters that go in a set of another name than its own, by entity and set: written in that
    /// set where the export writes one of the name for the entity, else in a set of their own at the end.
    sets: BTreeMap<(u64, String), (Id, Vec<u64>)>,
    /// The occurrences of each type object, by its key (see `TypeKey`). Written once at the end.
    typed: BTreeMap<TypeKey, TypeBuild>,
    /// The category of the element being written, which its type object's key holds: two kinds of element that name a type alike
    /// (a floor type and a building pad type, both `Generic`, both slab types) are two type objects.
    kind: &'static str,
    /// The profile definition of each section written, shared by the material profile set of the type that has it and the bodies of
    /// its occurrences.
    sections: BTreeMap<Section, u64>,
    /// What each OmniClass number and title classifies: type objects, else occurrences with none. Written once at the end.
    classified: BTreeMap<(String, String), Vec<u64>>,
    /// The `IfcClassification` of each system by its name, written the first time a family or a parameter asks for it.
    systems: BTreeMap<String, u64>,
    /// The schema written.
    schema: Schema,
    /// IFC2x3's owner history, which every rooted entity there has; 0 in the others, which do without.
    owner: u64,
    /// IFC2x3's map conversion and its CRS, said before there's a project to hold them: each set's name, GlobalId roles and
    /// properties.
    mapped: Vec<(&'static str, (u64, u64), Vec<u64>)>,
}

/// The IFC schema a file is written in: IFC4 (ISO 16739-1:2018); IFC4.3 (ISO 16739-1:2024, `IFC4X3_ADD2`), which IFC4's
/// entities are written in as they are, but for the attributes 4.3 added (a point list's tags, a virtual element's type); or
/// IFC2x3 (ISO/PAS 16739:2005, TC1), for the programs that read nothing newer, which each entity is turned into as it is
/// written (`v2x3`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Schema {
    #[default]
    #[serde(rename = "ifc4")]
    Ifc4,
    #[serde(rename = "ifc4x3")]
    Ifc4x3,
    #[serde(rename = "ifc2x3")]
    Ifc2x3,
}

impl Schema {
    /// Its name in a file's `FILE_SCHEMA`.
    pub fn name(self) -> &'static str {
        match self {
            Schema::Ifc4 => "IFC4",
            Schema::Ifc4x3 => "IFC4X3_ADD2",
            Schema::Ifc2x3 => "IFC2X3",
        }
    }

    /// The view its file says it is of: IFC4's design transfer view, IFC2x3's coordination view.
    fn view(self) -> &'static str {
        match self {
            Schema::Ifc2x3 => "CoordinationView_V2.0",
            Schema::Ifc4 | Schema::Ifc4x3 => "DesignTransferView",
        }
    }
}

/// A member's section as its type gives it: `width` and `depth` in mm (a round section is `width` across, so its depth is
/// its width), kept as bits so a section can key a map.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
#[doc(hidden)]
pub struct Section {
    width: u64,
    depth: u64,
    round: bool,
    profile: Option<(crate::profiles::GeometryKey, String)>,
}

impl std::fmt::Debug for Section {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut out = f.debug_struct("Section");
        out.field("width", &self.width).field("depth", &self.depth).field("round", &self.round);
        if let Some(profile) = &self.profile {
            out.field("profile", profile);
        }
        out.finish()
    }
}

impl Section {
    fn new(width: f64, depth: f64, round: bool) -> Section {
        Section { width: width.to_bits(), depth: if round { width } else { depth }.to_bits(), round, profile: None }
    }

    fn with_profile(mut self, profile: Option<&crate::model::Profile>) -> Self {
        self.profile = profile.map(|p| (p.geometry_key(), p.name.clone()));
        self
    }

    fn width(&self) -> f64 {
        f64::from_bits(self.width)
    }

    fn depth(&self) -> f64 {
        f64::from_bits(self.depth)
    }
}

/// What a type object's material profile set holds: its section, and the name of its material (empty for none: a column's type
/// has no material).
type Member = (Section, String);

/// A type object's key: its IFC class, what comes ahead of and after its predefined type (each with its comma), its name and, for
/// a beam's, column's or footing's, its member (two types of one name and two sections are two type objects), and the category of
/// the elements that have it (two kinds of element with types of one class and name are two type objects, each with the identity
/// data of its own type).
/// The kinds of element, first the one that keeps the plain GlobalId of a type object when two kinds name theirs alike (a floor
/// before a building pad for `IFCSLABTYPE`, a column before a structural column for `IFCCOLUMNTYPE`); a kind not here comes after
/// these, by name. A fixed order, so it does not change with what else a project holds.
const KIND_PRIORITY: &[&str] = &[
    "wall",
    "floor",
    "ceiling",
    "roof",
    "column",
    "structuralcolumn",
    "footing",
    "beam",
    "door",
    "window",
    "stair",
    "ramp",
    "railing",
    "component",
    "pipe",
    "duct",
    "conduit",
    "cabletray",
    "subdivision",
];

type TypeKey = (String, String, String, String, Option<Member>, &'static str);

/// A type object as the export builds it: the predefined type its occurrences share, their ids, and which of them use its
/// material profile set by each cardinal point.
struct TypeBuild {
    predefined: String,
    occurrences: Vec<u64>,
    usages: BTreeMap<u8, Vec<u64>>,
<<<<<<< HEAD
    /// The property sets (entities) the type object holds as its `HasPropertySets`: its identity data.
    sets: Vec<u64>,
}

/// What a type object's GlobalIds are made from: its class, its name and its member, so the same on every export.
#[doc(hidden)]
pub fn type_hash(class: &str, name: &str, member: &Option<Member>) -> u64 {
    let member_text = member.as_ref().map(|x| format!("{x:?}")).unwrap_or_default();
    name.bytes()
        .chain(class.bytes())
        .chain(member_text.bytes())
        .fold(0xCBF2_9CE4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01B3))
||||||| 445c3dcfb
=======
    /// The OmniClass number and title its family has, which the type object is classified by.
    omniclass: Option<(String, String)>,
>>>>>>> bim-par-upstream-moved-s1b
}

/// The cardinal point (IFC4's `IfcCardinalPointReference`) a beam is placed by: its `justify` line, the top (8), the middle (5)
/// or the bottom (2) of its section, which an upright one, with no top or bottom, has in the middle.
fn cardinal_point(justify: crate::model::Justify, upright: bool) -> u8 {
    use crate::model::Justify;
    match justify {
        _ if upright => 5,
        Justify::Top => 8,
        Justify::Centre => 5,
        Justify::Bottom => 2,
    }
}

impl Step {
    /// Writes `#n=ENTITY;` and returns n. `entity` is IFC4's; in IFC2x3 it is written as that has it (`v2x3::downgrade`),
    /// a styled item's styles in the assignment they go in there.
    fn add(&mut self, entity: impl AsRef<str>) -> u64 {
        let entity = entity.as_ref();
        if self.schema != Schema::Ifc2x3 {
            return self.write(entity);
        }
        if let Some(("IFCSTYLEDITEM", [item, styles, name])) = v2x3::split(entity).as_ref().map(|(n, a)| (*n, a.as_slice())) {
            let assignment = self.write(&format!("IFCPRESENTATIONSTYLEASSIGNMENT({styles})"));
            return self.write(&format!("IFCSTYLEDITEM({item},(#{assignment}),{name})"));
        }
        let entity = v2x3::downgrade(entity, self.owner);
        self.write(&entity)
    }

    /// Writes `#n=ENTITY;` as it is and returns n.
    fn write(&mut self, entity: &str) -> u64 {
        self.next += 1;
        let _ = writeln!(self.out, "#{}={};", self.next, entity);
        self.next
    }

    /// Where the file's coordinates lie on a map: the projected CRS (its name, description, geodetic datum, vertical datum,
    /// projection and zone, in `unit`) and the conversion of the context `ctx` to it (eastings, northings, height, the x
    /// axis's abscissa and ordinate, scale). IFC2x3 has neither entity, so there they are the project's `ePSet_ProjectedCRS`
    /// and `ePSet_MapConversion`, as buildingSMART's guide to georeferencing has them, with the same values; `project` is
    /// none while it isn't written yet.
    /// The map conversion: `conversion` its eastings, northings, height and x axis, `(unit, grid)` its scale, the file's unit to
    /// the map's and the ground-to-grid factor.
    fn map_conversion(&mut self, ctx: u64, project: Option<u64>, crs: [String; 6], unit: u64, at: [String; 5], (k, grid): (f64, f64)) {
        // IFC4.3's Scale is the unit's alone and its factors the grid's, in plan only, so heights stay true (FactorZ 1); IFC4 has
        // one Scale for all three, which carries both.
        if self.schema == Schema::Ifc4x3 {
            let target = self.add(format!("IFCPROJECTEDCRS({},#{unit})", crs.join(",")));
            let g = ratio(grid);
            self.add(format!("IFCMAPCONVERSIONSCALED(#{ctx},#{target},{},{},{g},{g},1.)", at.join(","), ratio(k)));
            return;
        }
        let [e, n, h, xa, xo] = at;
        let conversion = [e, n, h, xa, xo, ratio(k * grid)];
        if self.schema != Schema::Ifc2x3 {
            let target = self.add(format!("IFCPROJECTEDCRS({},#{unit})", crs.join(",")));
            self.add(format!("IFCMAPCONVERSION(#{ctx},#{target},{})", conversion.join(",")));
            return;
        }
        let named = |w: &mut Step, names: [(&str, &str); 6], values: [String; 6]| -> Vec<u64> {
            names
                .iter()
                .zip(values)
                .filter(|(_, v)| v != "$")
                .map(|((name, kind), v)| w.add(format!("IFCPROPERTYSINGLEVALUE('{name}',$,{kind}({v}),$)")))
                .collect()
        };
        let crs_names = [
            ("Name", "IFCLABEL"),
            ("Description", "IFCTEXT"),
            ("GeodeticDatum", "IFCIDENTIFIER"),
            ("VerticalDatum", "IFCIDENTIFIER"),
            ("MapProjection", "IFCIDENTIFIER"),
            ("MapZone", "IFCIDENTIFIER"),
        ];
        let conversion_names = [
            ("Eastings", "IFCLENGTHMEASURE"),
            ("Northings", "IFCLENGTHMEASURE"),
            ("OrthogonalHeight", "IFCLENGTHMEASURE"),
            ("XAxisAbscissa", "IFCREAL"),
            ("XAxisOrdinate", "IFCREAL"),
            ("Scale", "IFCREAL"),
        ];
        let crs = named(self, crs_names, crs);
        let conversion = named(self, conversion_names, conversion);
        self.mapped.push(("ePSet_ProjectedCRS", (CRS, CRS_DEFINES), crs));
        self.mapped.push(("ePSet_MapConversion", (MAP, MAP_DEFINES), conversion));
        if let Some(project) = project {
            self.map_sets(project);
        }
    }

    /// The sets `map_conversion` is holding for `project`, written on it.
    fn map_sets(&mut self, project: u64) {
        for (name, roles, props) in std::mem::take(&mut self.mapped) {
            self.define(project, name, &props, roles, 0);
        }
    }

    /// The GlobalId of what plays `role` for `id`: an element's or a storey's own is its GUID; what else an element writes
    /// (its openings, its parts, its relations) is made from its GUID too, so a new id changes none of them.
    fn guid(&self, role: u64, id: u64) -> String {
        match self.own.get(&id) {
            Some(g) if role == ELEMENT || role == STOREY => s(&compress(g.as_u128())),
            Some(g) => s(&guid(self.uid, role, fold(*g))),
            None => s(&guid(self.uid, role, id)),
        }
    }

    /// Part `i` of element `id`, for its GlobalId.
    fn part(&self, id: Id, i: usize) -> u64 {
        mix(self.own.get(&id).map_or(id, |g| fold(*g))).wrapping_add(i as u64)
    }

    /// A property of `kind` (an IFC measure or value type) whose value is `value` as STEP writes it.
    fn typed_property(&mut self, name: &str, kind: &str, value: &str) -> u64 {
        self.add(format!("IFCPROPERTYSINGLEVALUE({},$,{kind}({value}),$)", s(name)))
    }

    /// A text property, `note` describing it.
    fn text_property(&mut self, name: &str, note: Option<&str>, value: &str) -> u64 {
        let note = note.map_or_else(|| "$".to_string(), s);
        self.add(format!("IFCPROPERTYSINGLEVALUE({},{note},IFCTEXT({}),$)", s(name), s(value)))
    }

<<<<<<< HEAD
    /// A property of `kind` (`IFCLABEL`, `IFCIDENTIFIER`, `IFCTEXT`) holding text.
    fn typed_text_property(&mut self, name: &str, kind: &str, value: &str) -> u64 {
        self.add(format!("IFCPROPERTYSINGLEVALUE({},$,{kind}({}),$)", s(name), s(value)))
    }

    /// A property set `name` of `props` for `ent`; its GlobalIds from `(set, relation)` and `key`.
||||||| 445c3dcfb
    /// A property set `name` of `props` for `ent`; its GlobalIds from `(set, relation)` and `key`.
=======
    /// A property set `name` of `props` for `ent`, and the project parameters' values that go in it; its GlobalIds from
    /// `(set, relation)` and `key`.
>>>>>>> bim-par-upstream-moved-s1b
    fn define(&mut self, ent: u64, name: &str, props: &[u64], (set, relation): (u64, u64), key: u64) {
<<<<<<< HEAD
        let set = self.property_set(name, props, set, key);
||||||| 445c3dcfb
        let set = self.add(format!("IFCPROPERTYSET({},$,{},$,({}))", self.guid(set, key), s(name), refs(props)));
=======
        let props = match self.sets.remove(&(ent, name.to_string())) {
            Some((_, more)) => [props, &more].concat(),
            None => props.to_vec(),
        };
        let set = self.add(format!("IFCPROPERTYSET({},$,{},$,({}))", self.guid(set, key), s(name), refs(&props)));
>>>>>>> bim-par-upstream-moved-s1b
        self.add(format!("IFCRELDEFINESBYPROPERTIES({},$,$,$,(#{ent}),#{set})", self.guid(relation, key)));
    }

    /// A property set `name` of `props`, its GlobalId from `set` and `key`: what a type object lists in its `HasPropertySets`.
    fn property_set(&mut self, name: &str, props: &[u64], set: u64, key: u64) -> u64 {
        self.add(format!("IFCPROPERTYSET({},$,{},$,({}))", self.guid(set, key), s(name), refs(props)))
    }

    /// Says `ent` is an occurrence of the type object `class` (with its `predefined` type) named `name`.
    fn typed(&mut self, class: &str, predefined: &str, name: &str, ent: u64) {
        self.typed_with(class, "", predefined, "", name, ent);
    }

    /// As `typed`, for a type with attributes beside its PredefinedType: `before` it and `after` it, each with its comma (a
    /// furniture type's assembly place comes before; a door's operation after). Occurrences whose predefined types differ make
    /// their type's NOTDEFINED: a roof type is flat only when every roof of it is. An empty `predefined` is a class that has none.
    fn typed_with(&mut self, class: &str, before: &str, predefined: &str, after: &str, name: &str, ent: u64) {
        let key = (class.to_string(), before.to_string(), after.to_string(), name.to_string(), None, self.kind);
        self.build(key, predefined).occurrences.push(ent);
    }

    /// As `typed`, for a beam, a column or a footing: its type holds `member` (its section and material) as a material profile
    /// set, and `ent` uses that set, placed by `cardinal` (an `IfcCardinalPointReference`).
    fn typed_member(&mut self, class: &str, predefined: &str, name: &str, member: Member, cardinal: u8, ent: u64) {
        let key = (class.to_string(), String::new(), String::new(), name.to_string(), Some(member), self.kind);
        let build = self.build(key, predefined);
        build.occurrences.push(ent);
        build.usages.entry(cardinal).or_default().push(ent);
    }

    /// The type object `key`'s build, new with `predefined`; occurrences whose predefined types differ make it NOTDEFINED.
    fn build(&mut self, key: TypeKey, predefined: &str) -> &mut TypeBuild {
        let build = self.typed.entry(key).or_insert_with(|| TypeBuild {
            predefined: predefined.to_string(),
            occurrences: Vec::new(),
            usages: BTreeMap::new(),
<<<<<<< HEAD
            sets: Vec::new(),
||||||| 445c3dcfb
=======
            omniclass: None,
>>>>>>> bim-par-upstream-moved-s1b
        });
        if build.predefined != predefined {
            build.predefined = ".NOTDEFINED.".into();
        }
        build
    }

    /// What each type object's GlobalIds are made from ([`type_hash`]). Of type objects that would share it (the same class and
    /// name, of two kinds of element) the one whose kind comes first in [`KIND_PRIORITY`] keeps it and each of the others takes
    /// its kind in too, so no two share a GlobalId. Which keeps it does not depend on what else is in the project, so adding a
    /// building pad of floor type `Generic` leaves the floor type's GlobalId as it was, and every export of a project without
    /// such a pair is as it was.
    fn type_ids(&self) -> BTreeMap<TypeKey, u64> {
        let rank = |kind: &str| KIND_PRIORITY.iter().position(|k| *k == kind).unwrap_or(KIND_PRIORITY.len());
        let mut keys: Vec<&TypeKey> = self.typed.keys().collect();
        keys.sort_by(|a, b| rank(a.5).cmp(&rank(b.5)).then_with(|| a.5.cmp(b.5)).then_with(|| a.cmp(b)));
        let mut used: BTreeSet<u64> = BTreeSet::new();
        let mut out = BTreeMap::new();
        for k in keys {
            let mut key = type_hash(&k.0, &k.3, &k.4);
            if !used.insert(key) {
                key = k.5.bytes().fold(key, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01B3));
                used.insert(key);
            }
            out.insert(k.clone(), key);
        }
        out
    }

    /// Writes each type object once, with its `IfcRelDefinesByType` to its occurrences and, for a beam's, column's or footing's,
    /// its material profile set (one `IfcMaterialProfile`: its material and its section) with the `IfcMaterialProfileSetUsage`
    /// its occurrences use, one for each cardinal point. All the GlobalIds come from the class, the name and the member, so they
    /// are the same on every export.
    fn write_types(&mut self, m: &Model) {
<<<<<<< HEAD
        let keys = self.type_ids();
        for (tkey, TypeBuild { predefined, occurrences, usages, sets }) in std::mem::take(&mut self.typed) {
            let key = keys.get(&tkey).copied().unwrap_or_default();
            let (class, before, after, name, member, _) = tkey;
            // Six attributes after the name (description to element type): its description and applicable occurrence, then its
            // property sets, representation maps, tag and element type; then `before`, the predefined type and `after`.
            let has = if sets.is_empty() { "$".to_string() } else { format!("({})", refs(&sets)) };
||||||| 445c3dcfb
        for ((class, before, after, name, member), TypeBuild { predefined, occurrences, usages }) in std::mem::take(&mut self.typed) {
            let member_text = member.as_ref().map(|x| format!("{x:?}")).unwrap_or_default();
            let key = name
                .bytes()
                .chain(class.bytes())
                .chain(member_text.bytes())
                .fold(0xCBF2_9CE4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01B3));
            // Six attributes after the name (description to element type), then `before`, the predefined type and `after`.
=======
        for ((class, before, after, name, member), TypeBuild { predefined, occurrences, usages, omniclass }) in
            std::mem::take(&mut self.typed)
        {
            let member_text = member.as_ref().map(|x| format!("{x:?}")).unwrap_or_default();
            let key = name
                .bytes()
                .chain(class.bytes())
                .chain(member_text.bytes())
                .fold(0xCBF2_9CE4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01B3));
            // Six attributes after the name (description to element type), then `before`, the predefined type and `after`.
>>>>>>> bim-par-upstream-moved-s1b
            let predefined = if predefined.is_empty() { predefined } else { format!(",{predefined}") };
<<<<<<< HEAD
            let kind = self.add(format!("{class}({},$,{},$,$,{has},$,$,${before}{predefined}{after})", self.guid(TYPES, key), s(&name)));
||||||| 445c3dcfb
            let kind = self.add(format!("{class}({},$,{},$,$,$,$,$,${before}{predefined}{after})", self.guid(TYPES, key), s(&name)));
=======
            // IFC2x3 has no profile sets, and no type object for some classes (a roof's, a footing's): a member's material is
            // its occurrences' own there, and its section is in their bodies alone.
            if self.schema == Schema::Ifc2x3 {
                if v2x3::has_type(&class) {
                    let kind =
                        self.add(format!("{class}({},$,{},$,$,$,$,$,${before}{predefined}{after})", self.guid(TYPES, key), s(&name)));
                    self.add(format!("IFCRELDEFINESBYTYPE({},$,$,$,({}),#{kind})", self.guid(TYPE_DEFINES, key), refs(&occurrences)));
                }
                if let Some((_, material)) = member.filter(|(_, material)| !material.is_empty()) {
                    let material = self.material(m, &material);
                    self.add(format!(
                        "IFCRELASSOCIATESMATERIAL({},$,$,$,({}),#{material})",
                        self.guid(USAGE_MATERIALS, key),
                        refs(&occurrences)
                    ));
                }
                continue;
            }
            let kind = self.add(format!("{class}({},$,{},$,$,$,$,$,${before}{predefined}{after})", self.guid(TYPES, key), s(&name)));
>>>>>>> bim-par-upstream-moved-s1b
            self.add(format!("IFCRELDEFINESBYTYPE({},$,$,$,({}),#{kind})", self.guid(TYPE_DEFINES, key), refs(&occurrences)));
            if let Some(o) = omniclass {
                self.classified.entry(o).or_default().push(kind);
            }
            let Some((section, material)) = member else { continue };
            let profile = self.section_profile(section);
            let material = if material.is_empty() { "$".to_string() } else { format!("#{}", self.material(m, &material)) };
            let entry = self.add(format!("IFCMATERIALPROFILE({},$,{material},#{profile},$,$)", s(&name)));
            let set = self.add(format!("IFCMATERIALPROFILESET({},$,(#{entry}),$)", s(&name)));
            self.add(format!("IFCRELASSOCIATESMATERIAL({},$,$,$,(#{kind}),#{set})", self.guid(TYPE_MATERIALS, key)));
            for (cardinal, users) in usages {
                let usage = self.add(format!("IFCMATERIALPROFILESETUSAGE(#{set},{cardinal},$)"));
                let relation = self.guid(USAGE_MATERIALS, key.wrapping_add(u64::from(cardinal)));
                self.add(format!("IFCRELASSOCIATESMATERIAL({relation},$,$,$,({}),#{usage})", refs(&users)));
            }
        }
    }

    /// OmniClass, once, as the `IfcClassification` its references are of, and each number and title as an
    /// `IfcClassificationReference` associated with what it classifies. The GlobalIds follow the number and the title.
    fn write_classifications(&mut self) {
        let classified = std::mem::take(&mut self.classified);
        if classified.is_empty() {
            return;
        }
        let system = self.classification("OmniClass", None);
        for ((number, title), objects) in classified {
            let key = number
                .bytes()
                .chain([0])
                .chain(title.bytes())
                .fold(0xCBF2_9CE4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01B3));
            let name = if title.is_empty() { "$".to_string() } else { s(&title) };
            let reference = self.add(format!("IFCCLASSIFICATIONREFERENCE($,{},{name},#{system},$,$)", s(&number)));
            self.add(format!("IFCRELASSOCIATESCLASSIFICATION({},$,$,$,({}),#{reference})", self.guid(CLASSIFIES, key), refs(&objects)));
        }
    }

    /// The `IfcClassification` named `system`, one for each name whichever writer asks first; `edition` is the first asker's.
    fn classification(&mut self, system: &str, edition: Option<&str>) -> u64 {
        if let Some(&written) = self.systems.get(system) {
            return written;
        }
        let edition = edition.map_or_else(|| "$".to_string(), s);
        let written = self.add(format!("IFCCLASSIFICATION($,{edition},$,{},$,$,$)", s(system)));
        self.systems.insert(system.to_string(), written);
        written
    }

    /// Quantity set `name` of `(name, kind, value)` for `ent`: kind `LENGTH` in mm, `AREA` in m², `VOLUME` in m³.
    fn quantities(&mut self, ent: u64, name: &str, values: &[(&str, &str, f64)], key: u64) {
        let qs: Vec<u64> = values.iter().map(|(n, kind, v)| self.add(format!("IFCQUANTITY{kind}({},$,$,{},$)", s(n), real(*v)))).collect();
        let set = self.add(format!("IFCELEMENTQUANTITY({},$,{},$,$,({}))", self.guid(QUANTITIES, key), s(name), refs(&qs)));
        self.add(format!("IFCRELDEFINESBYPROPERTIES({},$,$,$,(#{ent}),#{set})", self.guid(QUANTITY_DEFINES, key)));
    }

    /// A material by name, written once; one the library has, with its colour, for viewers to
    /// shade it in.
    fn material(&mut self, m: &Model, name: &str) -> u64 {
        self.material_style(m, name).0
    }

    /// A material by name, written once, and the surface style its colour shades with.
    fn material_style(&mut self, m: &Model, name: &str) -> (u64, Option<u64>) {
        if let Some(&written) = self.materials.get(name) {
            return written;
        }
        let id = self.add(format!("IFCMATERIAL({},$,$)", s(name)));
        let style = m.materials.get(name).map(|x| {
            // How see-through the material is, 0 for opaque to 1 for clear; none for an opaque one.
            let clear = if x.transparency == 0 { "$".to_string() } else { real(f64::from(x.transparency.min(100)) / 100.0) };
            let style = self.surface_style(&s(name), x.color, &clear);
            let item = self.add(format!("IFCSTYLEDITEM($,(#{style}),$)"));
            let rep = self.add(format!("IFCSTYLEDREPRESENTATION(#{},'Style','Material',(#{item}))", self.context));
            self.add(format!("IFCMATERIALDEFINITIONREPRESENTATION($,$,(#{rep}),#{id})"));
            style
        });
        self.materials.insert(name.to_string(), (id, style));
        (id, style)
    }

    /// A surface style named `name` (a STEP string, or `$` for none) that shades in `rgb`, `clear` how see-through (`$`
    /// for opaque).
    fn surface_style(&mut self, name: &str, rgb: [u8; 3], clear: &str) -> u64 {
        let [r, g, b] = rgb.map(|c| real(f64::from(c) / 255.0));
        let colour = self.add(format!("IFCCOLOURRGB($,{r},{g},{b})"));
        let shading = self.add(format!("IFCSURFACESTYLESHADING(#{colour},{clear})"));
        self.add(format!("IFCSURFACESTYLE({name},.BOTH.,(#{shading}))"))
    }

    /// A closed surface of triangles, each corner written once.
    fn faceset(&mut self, tris: &[[P3; 3]]) -> u64 {
        let mut index: BTreeMap<[i64; 3], usize> = BTreeMap::new();
        let mut pts: Vec<P3> = Vec::new();
        let mut faces = Vec::new();
        for t in tris {
            let corners: Vec<usize> = t
                .iter()
                .map(|p| {
                    *index.entry(p.map(|x| (x * 1e3).round() as i64)).or_insert_with(|| {
                        pts.push(*p);
                        pts.len()
                    })
                })
                .collect();
            if let [a, b, c] = corners[..]
                && a != b
                && b != c
                && a != c
            {
                faces.push([a, b, c]);
            }
        }
        // IFC2x3 has no face sets: the triangles are the faces of a closed shell, each corner a point written once.
        if self.schema == Schema::Ifc2x3 {
            let points: Vec<u64> =
                pts.iter().map(|p| self.add(format!("IFCCARTESIANPOINT(({},{},{}))", real(p[0]), real(p[1]), real(p[2])))).collect();
            let faces: Vec<u64> = faces
                .iter()
                .map(|face| {
                    let corners: Vec<u64> = face.iter().filter_map(|i| points.get(i - 1).copied()).collect();
                    let lp = self.add(format!("IFCPOLYLOOP(({}))", refs(&corners)));
                    let bound = self.add(format!("IFCFACEOUTERBOUND(#{lp},.T.)"));
                    self.add(format!("IFCFACE((#{bound}))"))
                })
                .collect();
            let shell = self.add(format!("IFCCLOSEDSHELL(({}))", refs(&faces)));
            return self.add(format!("IFCFACETEDBREP(#{shell})"));
        }
        let faces: Vec<String> = faces.iter().map(|[a, b, c]| format!("({a},{b},{c})")).collect();
        let coords: Vec<String> = pts.iter().map(|p| format!("({},{},{})", real(p[0]), real(p[1]), real(p[2]))).collect();
        // IFC4.3's has its points' tags after them, none here.
        let tags = if self.schema == Schema::Ifc4x3 { ",$" } else { "" };
        let list = self.add(format!("IFCCARTESIANPOINTLIST3D(({}){tags})", coords.join(",")));
        self.add(format!("IFCTRIANGULATEDFACESET(#{list},$,.T.,({}),$)", faces.join(",")))
    }

    /// What a representation of `faceset`s is: a tessellation, or IFC2x3's B-reps.
    fn meshed(&self) -> &'static str {
        if self.schema == Schema::Ifc2x3 { "'Brep'" } else { "'Tessellation'" }
    }

    /// The material a product is made of, where it is of several (`name` the set's, a STEP string): IFC4's constituent set,
    /// IFC2x3's list.
    fn made_of(&mut self, name: &str, materials: &[u64]) -> u64 {
        if self.schema == Schema::Ifc2x3 {
            return self.add(format!("IFCMATERIALLIST(({}))", refs(materials)));
        }
        let parts: Vec<u64> = materials.iter().map(|x| self.add(format!("IFCMATERIALCONSTITUENT($,$,#{x},$,$)"))).collect();
        self.add(format!("IFCMATERIALCONSTITUENTSET({name},$,({}))", refs(&parts)))
    }

    /// A body of tessellated `items`, the closed face sets.
    fn tessellated(&mut self, items: &[u64]) -> u64 {
        let rep = self.add(format!("IFCSHAPEREPRESENTATION(#{},'Body',{},({}))", self.body, self.meshed(), refs(items)));
        self.add(format!("IFCPRODUCTDEFINITIONSHAPE($,$,(#{rep}))"))
    }

    fn point(&mut self, p: P2) -> u64 {
        self.add(format!("IFCCARTESIANPOINT(({},{}))", real(p.0), real(p.1)))
    }

    /// Axes at `(x, y, z)` with the x axis along `dir`.
    fn axes(&mut self, (x, y, z): (f64, f64, f64), dir: Option<P2>) -> u64 {
        let o = self.add(format!("IFCCARTESIANPOINT(({},{},{}))", real(x), real(y), real(z)));
        match dir {
            Some(d) => {
                let d = self.add(format!("IFCDIRECTION(({},{},0.))", ratio(d.0), ratio(d.1)));
                self.add(format!("IFCAXIS2PLACEMENT3D(#{o},#{},#{d})", self.z))
            }
            None => self.add(format!("IFCAXIS2PLACEMENT3D(#{o},$,$)")),
        }
    }

    /// A placement at `xyz` with its z axis along `z` and its x axis along `x`, relative to `to`: a component tilted with its
    /// work plane.
    fn place_tilted(&mut self, to: u64, (x0, y0, z0): (f64, f64, f64), z: [f64; 3], x: [f64; 3]) -> u64 {
        let o = self.add(format!("IFCCARTESIANPOINT(({},{},{}))", real(x0), real(y0), real(z0)));
        let axis = self.add(format!("IFCDIRECTION(({},{},{}))", ratio(z[0]), ratio(z[1]), ratio(z[2])));
        let along = self.add(format!("IFCDIRECTION(({},{},{}))", ratio(x[0]), ratio(x[1]), ratio(x[2])));
        let a = self.add(format!("IFCAXIS2PLACEMENT3D(#{o},#{axis},#{along})"));
        self.add(format!("IFCLOCALPLACEMENT(#{to},#{a})"))
    }

    /// A placement at `xyz` with its x axis along `dir`, relative to `to` (none = the world).
    fn place(&mut self, to: Option<u64>, xyz: (f64, f64, f64), dir: Option<P2>) -> u64 {
        let a = self.axes(xyz, dir);
        let to = to.map_or_else(|| "$".to_string(), |t| format!("#{t}"));
        self.add(format!("IFCLOCALPLACEMENT({to},#{a})"))
    }

    /// A closed polyline through `ring`.
    fn polyline(&mut self, ring: &[P2]) -> u64 {
        let mut pts: Vec<u64> = ring.iter().map(|p| self.point(*p)).collect();
        pts.extend(pts.first().copied());
        self.add(format!("IFCPOLYLINE(({}))", refs(&pts)))
    }

    /// A rectangle `size` big centred on `centre`, as a profile.
    fn rectangle(&mut self, centre: P2, size: P2) -> u64 {
        let c = self.point(centre);
        let at = self.add(format!("IFCAXIS2PLACEMENT2D(#{c},$)"));
        self.add(format!("IFCRECTANGLEPROFILEDEF(.AREA.,$,#{at},{},{})", real(size.0), real(size.1)))
    }

    /// The profile definition of `section` (a circle of half its width, or a rectangle, centred on the origin), written once: the
    /// material profile set of a type and the bodies of its occurrences share it.
    fn section_profile(&mut self, section: Section) -> u64 {
        if let Some(&written) = self.sections.get(&section) {
            return written;
        }
        let profile = if let Some((key, name)) = &section.profile {
            self.section(&key.profile(), name, (section.width(), section.depth()))
        } else if section.round {
            let c = self.point(P2(0.0, 0.0));
            let centre = self.add(format!("IFCAXIS2PLACEMENT2D(#{c},$)"));
            self.add(format!("IFCCIRCLEPROFILEDEF(.AREA.,$,#{centre},{})", real(section.width() / 2.0)))
        } else {
            self.rectangle(P2(0.0, 0.0), P2(section.width(), section.depth()))
        };
        self.sections.insert(section, profile);
        profile
    }

    /// A steel section `width` by `depth` as IFC's parameterized profile of its shape, named `name`, centred on the box round
    /// it, as BIMCraft's are; a turned one's axes turned half round.
    fn section(&mut self, p: &crate::model::Profile, name: &str, (width, depth): (f64, f64)) -> u64 {
        use crate::profiles::Shape;
        let c = self.point(P2(0.0, 0.0));
        let x = if p.turned { format!("#{}", self.add("IFCDIRECTION((-1.,0.))")) } else { "$".into() };
        let at = self.add(format!("IFCAXIS2PLACEMENT2D(#{c},{x})"));
        let name = if name.is_empty() { "$".to_string() } else { s(name) };
        let radius = if p.radius > 0.0 { real(p.radius) } else { "$".into() };
        let (w, d) = (real(width), real(depth));
        self.add(match p.shape {
            Shape::I => {
                format!("IFCISHAPEPROFILEDEF(.AREA.,{name},#{at},{w},{d},{},{},{radius},$,$)", real(p.web), real(p.flange))
            }
            Shape::U => {
                format!("IFCUSHAPEPROFILEDEF(.AREA.,{name},#{at},{d},{w},{},{},{radius},$,$)", real(p.web), real(p.flange))
            }
            Shape::L => format!("IFCLSHAPEPROFILEDEF(.AREA.,{name},#{at},{d},{w},{},{radius},$,$)", real(p.thickness)),
            Shape::T => {
                format!("IFCTSHAPEPROFILEDEF(.AREA.,{name},#{at},{d},{w},{},{},{radius},$,$,$,$)", real(p.web), real(p.flange))
            }
            Shape::Rhs => format!("IFCRECTANGLEHOLLOWPROFILEDEF(.AREA.,{name},#{at},{w},{d},{},$,$)", real(p.thickness)),
            Shape::Chs => format!("IFCCIRCLEHOLLOWPROFILEDEF(.AREA.,{name},#{at},{},{})", real(width / 2.0), real(p.thickness)),
        })
    }

    /// A profile around `outer`, less `holes`.
    fn profile(&mut self, outer: &[P2], holes: &[Vec<P2>]) -> u64 {
        let o = self.polyline(outer);
        if holes.is_empty() {
            return self.add(format!("IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,#{o})"));
        }
        let inner: Vec<u64> = holes.iter().map(|h| self.polyline(h)).collect();
        self.add(format!("IFCARBITRARYPROFILEDEFWITHVOIDS(.AREA.,$,#{o},({}))", refs(&inner)))
    }

    /// A body: `profile` swept `depth` along the z axis of placement `at`, which aims it anywhere.
    fn body_along(&mut self, profile: u64, at: u64, depth: f64) -> u64 {
        let solid = self.add(format!("IFCEXTRUDEDAREASOLID(#{profile},#{at},#{},{})", self.z, real(depth)));
        let rep = self.add(format!("IFCSHAPEREPRESENTATION(#{},'Body','SweptSolid',(#{solid}))", self.body));
        self.add(format!("IFCPRODUCTDEFINITIONSHAPE($,$,(#{rep}))"))
    }

    /// Axes at the origin with the z axis along `z` and the x axis along `x`, which is square to it.
    fn aim(&mut self, z: P3, x: P3) -> u64 {
        let o = self.add("IFCCARTESIANPOINT((0.,0.,0.))");
        let dir = |w: &mut Step, d: P3| w.add(format!("IFCDIRECTION(({},{},{}))", ratio(d[0]), ratio(d[1]), ratio(d[2])));
        let (z, x) = (dir(self, z), dir(self, x));
        self.add(format!("IFCAXIS2PLACEMENT3D(#{o},#{z},#{x})"))
    }

    /// `Pset_*Common` of something structural: it carries load.
    fn load_bearing(&mut self, ent: u64, pset: &'static str, id: Id) {
        let load = self.add("IFCPROPERTYSINGLEVALUE('LoadBearing',$,IFCBOOLEAN(.T.),$)");
        self.common.entry(id).or_insert((ent, pset, Vec::new())).2.push(load);
    }

    /// A body: `profile` swept `depth` up from `bottom`, plus any extra representations.
    fn body(&mut self, profile: u64, bottom: f64, depth: f64, extra: &[u64]) -> u64 {
        self.bodies(&[(profile, bottom, depth)], extra, None)
    }

    /// A body of solids, each a profile swept `depth` up from `bottom` and styled in `style` when there's one, plus any
    /// extra representations.
    fn bodies(&mut self, solids: &[(u64, f64, f64)], extra: &[u64], style: Option<u64>) -> u64 {
        let items: Vec<u64> = solids
            .iter()
            .map(|&(profile, bottom, depth)| {
                let at = if bottom == 0.0 { self.world } else { self.axes((0.0, 0.0, bottom), None) };
                let solid = self.add(format!("IFCEXTRUDEDAREASOLID(#{profile},#{at},#{},{})", self.z, real(depth)));
                if let Some(style) = style {
                    self.add(format!("IFCSTYLEDITEM(#{solid},(#{style}),$)"));
                }
                solid
            })
            .collect();
        let rep = self.add(format!("IFCSHAPEREPRESENTATION(#{},'Body','SweptSolid',({}))", self.body, refs(&items)));
        // Body first: readers that take the first representation get the solid.
        let reps: Vec<u64> = std::iter::once(rep).chain(extra.iter().copied()).collect();
        self.add(format!("IFCPRODUCTDEFINITIONSHAPE($,$,({}))", refs(&reps)))
    }

    /// A body of closed shells: around each of the flat counter-clockwise `faces` and its copy
    /// `rise` above; heights from `base`.
    fn breps(&mut self, faces: &[Vec<P3>], base: f64, rise: f64) -> u64 {
        let breps: Vec<u64> = faces.iter().map(|face| self.brep(face, base, rise)).collect();
        self.solid(&breps, &[])
    }

    /// A body of closed shells, plus any extra representations.
    fn solid(&mut self, breps: &[u64], extra: &[u64]) -> u64 {
        let rep = self.add(format!("IFCSHAPEREPRESENTATION(#{},'Body','Brep',({}))", self.body, refs(breps)));
        let reps: Vec<u64> = std::iter::once(rep).chain(extra.iter().copied()).collect();
        self.add(format!("IFCPRODUCTDEFINITIONSHAPE($,$,({}))", refs(&reps)))
    }

    /// A closed shell around a ring in plan, counter-clockwise, from one plane up to another;
    /// heights from `base`.
    fn prism(&mut self, ring: &[P2], bottom: &walls::Plane, top: &walls::Plane, base: f64) -> u64 {
        let at = |q: &P2, p: &walls::Plane| [q.0, q.1, p.at(*q) - base];
        let (b, t): (Vec<P3>, Vec<P3>) = ring.iter().map(|q| (at(q, bottom), at(q, top))).unzip();
        self.shell(&b, &t)
    }

    /// Landings: each a slab from `base` up to its top, placed in `at`; and the treads that are no run's (a curved
    /// flight's, winders, a spiral's, one level with a floor), each a flight of one tread, of the kind `treads` says.
    fn landings(&mut self, l: &stairs::Layout, at: u64, base: f64, id: Id, treads: &str) -> Vec<u64> {
        l.pads
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let pat = self.place(Some(at), (0.0, 0.0, 0.0), None);
                let profile = self.profile(&p.ring, &[]);
                let shape = self.body(profile, 0.0, p.z - base, &[]);
                if p.tread {
                    let guid = self.guid(FLIGHT, self.part(id, 10_000 + i));
                    return self.add(format!("IFCSTAIRFLIGHT({guid},$,'Tread',$,$,#{pat},#{shape},$,1,1,$,$,.{treads}.)"));
                }
                self.add(format!("IFCSLAB({},$,'Landing',$,$,#{pat},#{shape},$,.LANDING.)", self.guid(LANDING, self.part(id, i))))
            })
            .collect()
    }

    /// A railing, placed in `at`: its rail and balusters as closed shells, its rail's top line
    /// as its axis (in the `axis` context); heights from `base`.
    fn railing(&mut self, m: &Model, id: Id, rl: &Railing, at: u64, base: f64, axis: u64) -> u64 {
        let height = m.types.railing.get(&rl.type_name).map_or(0.0, |t| t.height);
        let parts = stairs::railing_parts(m, rl);
        let breps: Vec<u64> = parts.iter().map(|(ring, bottom, top)| self.prism(ring, bottom, top, base)).collect();
        let pts: Vec<u64> = stairs::railing(m, rl)
            .iter()
            .map(|(p, z)| self.add(format!("IFCCARTESIANPOINT(({},{},{}))", real(p.0), real(p.1), real(z + height - base))))
            .collect();
        let line = self.add(format!("IFCPOLYLINE(({}))", refs(&pts)));
        let axis_rep = self.add(format!("IFCSHAPEREPRESENTATION(#{axis},'Axis','Curve3D',(#{line}))"));
        let shape = self.solid(&breps, &[axis_rep]);
        let rat = self.place(Some(at), (0.0, 0.0, 0.0), None);
        let name = s(&rl.type_name);
        self.add(format!("IFCRAILING({},$,{name},$,{name},#{rat},#{shape},'{id}',.GUARDRAIL.)", self.guid(ELEMENT, id)))
    }

    /// A closed shell around the flat counter-clockwise `face` and its copy `rise` above, its
    /// faces turned out; heights from `base`.
    fn brep(&mut self, face: &[[f64; 3]], base: f64, rise: f64) -> u64 {
        let ring = |up: f64| -> Vec<[f64; 3]> { face.iter().map(|p| [p[0], p[1], p[2] - base + up]).collect() };
        self.shell(&ring(0.0), &ring(rise))
    }

    /// A closed solid's shell (`model::Polyhedron`): each corner written once, so its faces share their edges; heights
    /// from `base`.
    fn polyhedron(&mut self, (corners, faces): &crate::model::Polyhedron, base: f64) -> u64 {
        let pts: Vec<u64> =
            corners.iter().map(|p| self.add(format!("IFCCARTESIANPOINT(({},{},{}))", real(p[0]), real(p[1]), real(p[2] - base)))).collect();
        let faces: Vec<u64> = faces
            .iter()
            .map(|loops| {
                let bounds: Vec<u64> = loops
                    .iter()
                    .enumerate()
                    .map(|(k, l)| {
                        let refs_: Vec<u64> = l.iter().filter_map(|&i| pts.get(i).copied()).collect();
                        let lp = self.add(format!("IFCPOLYLOOP(({}))", refs(&refs_)));
                        let kind = if k == 0 { "IFCFACEOUTERBOUND" } else { "IFCFACEBOUND" };
                        self.add(format!("{kind}(#{lp},.T.)"))
                    })
                    .collect();
                self.add(format!("IFCFACE(({}))", refs(&bounds)))
            })
            .collect();
        let shell = self.add(format!("IFCCLOSEDSHELL(({}))", refs(&faces)));
        self.add(format!("IFCFACETEDBREP(#{shell})"))
    }

    /// A closed shell from the counter-clockwise `bottom` ring up to `top`, the same points above
    /// it: its faces turned out.
    fn shell(&mut self, bottom: &[[f64; 3]], top: &[[f64; 3]]) -> u64 {
        let mut ring = |pts: &[[f64; 3]]| -> Vec<u64> {
            pts.iter().map(|p| self.add(format!("IFCCARTESIANPOINT(({},{},{}))", real(p[0]), real(p[1]), real(p[2])))).collect()
        };
        let (bottom, top) = (ring(bottom), ring(top));
        let mut loops = vec![bottom.iter().rev().copied().collect(), top.clone()];
        let pairs = || bottom.iter().zip(&top);
        loops.extend(pairs().zip(pairs().cycle().skip(1)).map(|((b0, t0), (b1, t1))| vec![*b0, *b1, *t1, *t0]));
        let faces: Vec<u64> = loops
            .iter()
            .map(|l| {
                let lp = self.add(format!("IFCPOLYLOOP(({}))", refs(l)));
                let bound = self.add(format!("IFCFACEOUTERBOUND(#{lp},.T.)"));
                self.add(format!("IFCFACE((#{bound}))"))
            })
            .collect();
        let shell = self.add(format!("IFCCLOSEDSHELL(({}))", refs(&faces)));
        self.add(format!("IFCFACETEDBREP(#{shell})"))
    }
}

/// The `Pset_*Common` an element's IFC entity carries; none for what has none BIMCraft writes.
fn common_pset(m: &Model, e: &Element) -> Option<&'static str> {
    Some(match e {
        Element::Wall(w) if crate::curtain::is_curtain(m, w) => "Pset_CurtainWallCommon",
        Element::CurtainPanel(_) => "Pset_PlateCommon",
        Element::Mullion(_) => "Pset_MemberCommon",
        Element::Wall(_) => "Pset_WallCommon",
        Element::Floor(_) => "Pset_SlabCommon",
        Element::Roof(_) => "Pset_RoofCommon",
        Element::Ceiling(_) => "Pset_CoveringCommon",
        Element::Door(_) => "Pset_DoorCommon",
        Element::Window(_) => "Pset_WindowCommon",
        Element::Column(_) | Element::StructuralColumn(_) => "Pset_ColumnCommon",
        Element::Beam(_) => "Pset_BeamCommon",
        Element::Footing(_) | Element::StripFooting(_) => "Pset_FootingCommon",
        Element::Stair(_) => "Pset_StairCommon",
        Element::Ramp(_) => "Pset_RampCommon",
        Element::Railing(_) => "Pset_RailingCommon",
        _ => return None,
    })
}

/// Whether IFC's `Pset_*Common` named `pset` has a `FireRating`.
fn has_fire_rating(pset: &str) -> bool {
    matches!(
        pset,
        "Pset_WallCommon"
            | "Pset_SlabCommon"
            | "Pset_RoofCommon"
            | "Pset_CoveringCommon"
            | "Pset_DoorCommon"
            | "Pset_WindowCommon"
            | "Pset_ColumnCommon"
            | "Pset_BeamCommon"
            | "Pset_StairCommon"
            | "Pset_RampCommon"
            | "Pset_CurtainWallCommon"
            | "Pset_PlateCommon"
            | "Pset_MemberCommon"
    )
}

/// What the work does to an element, in IFC's words for `Pset_*Common.Status`.
fn ifc_status(m: &Model, e: &Element) -> Option<&'static str> {
    e.params()?;
    let at = |key| phasing::value(m, e, key).and_then(|n| phasing::index(m, n));
    let created = at(phasing::CREATED).unwrap_or(0);
    Some(match at(phasing::DEMOLISHED) {
        Some(d) if d == created => "TEMPORARY",
        Some(_) => "DEMOLISH",
        None if created == 0 => "EXISTING",
        None => "NEW",
    })
}

/// What a beam or a column measures, for its `Qto_BeamBaseQuantities` or `Qto_ColumnBaseQuantities`: its length (a column's
/// height), the area of its section (m²), its outer surface (m²) and its volume (m³). The outer surface is the sides only,
/// perimeter by length, without the two ends, as IFC 4.3 defines it for these sets. IFC gives the gross surface (with the
/// ends) only when the outer surface and the section can't be given apart, so it isn't written: a reader adds two sections.
/// Nothing is subtracted from it, so it has no net values: nothing is taken off where a beam meets a column or a slab yet.
fn member_quantities(
    width: f64,
    depth: f64,
    round: bool,
    length: f64,
    profile: Option<&crate::model::Profile>,
) -> Vec<(&'static str, &'static str, f64)> {
    let (area, perimeter) = if let Some(p) = profile {
        (p.area(width, depth), p.perimeter(width, depth))
    } else if round {
        (std::f64::consts::PI * width * width / 4.0, std::f64::consts::PI * width)
    } else {
        (width * depth, 2.0 * (width + depth))
    };
    vec![
        ("Length", "LENGTH", length),
        ("CrossSectionArea", "AREA", area / 1e6),
        ("OuterSurfaceArea", "AREA", perimeter * length / 1e6),
        ("GrossVolume", "VOLUME", area * length / 1e9),
    ]
}

<<<<<<< HEAD
/// What a wall measures, for its `Qto_WallBaseQuantities` (`quantities::wall`, which schedules read too): its length along its
/// location line, its thickness and height, the area of one side (the middle of its thickness) and that less the doors and
/// windows in it, and both through its thickness (m³), from the wall's own solid: its corners counted once, its openings where they
/// are. A wall attached to a roof or a floor has no single height, so no `Height`; its sides and volumes are those of its pieces.
#[doc(hidden)]
pub fn wall_quantities(m: &Model, id: Id) -> Vec<(&'static str, &'static str, f64)> {
    let Some(q) = crate::quantities::wall(m, id) else { return Vec::new() };
    let mut values = vec![("Length", "LENGTH", q.length), ("Width", "LENGTH", q.width)];
    if let Some(height) = q.height {
        values.push(("Height", "LENGTH", height));
||||||| 445c3dcfb
/// What a wall measures, for its `Qto_WallBaseQuantities`: its length along its axis, its thickness and height, its side
/// (length by height, m²) and that less the doors and windows in it (`holes`, as (width, height, sill), each cut to the
/// wall's height), and both through its thickness (m³), its joins aside. A wall attached to a roof or a floor has no single
/// height, so only its length and thickness.
fn wall_quantities(m: &Model, wl: &crate::model::Wall, holes: &[(f64, f64, f64)]) -> Vec<(&'static str, &'static str, f64)> {
    let (length, width) = (Axis::of(wl).length(), m.thickness(wl));
    let mut values = vec![("Length", "LENGTH", length), ("Width", "LENGTH", width)];
    if wl.attach_top.is_none() && wl.attach_base.is_none() {
        let height = m.top_z(wl) - m.base_z(wl);
        let gross = length * height;
        let cut: f64 = holes.iter().map(|&(wd, h, sill)| wd.min(length) * h.min(height - sill).max(0.0)).sum();
        let net = (gross - cut).max(0.0);
        values.extend([
            ("Height", "LENGTH", height),
            ("GrossSideArea", "AREA", gross / 1e6),
            ("NetSideArea", "AREA", net / 1e6),
            ("GrossVolume", "VOLUME", gross * width / 1e9),
            ("NetVolume", "VOLUME", net * width / 1e9),
        ]);
=======
/// What a wall measures, for its `Qto_WallBaseQuantities`: its length along its axis, its thickness and height, its side
/// (length by height, m²) and that less the doors and windows in it (`holes`, as (width, height, sill), each cut to the
/// wall's height), and both through its thickness (m³), its joins aside. An attached wall has no single height; its
/// volumes follow its clipped prisms, its side areas those volumes over its thickness.
fn wall_quantities(m: &Model, id: Id, wl: &crate::model::Wall, holes: &[(f64, f64, f64)]) -> Vec<(&'static str, &'static str, f64)> {
    let (length, width) = (Axis::of(wl).length(), m.thickness(wl));
    let mut values = vec![("Length", "LENGTH", length), ("Width", "LENGTH", width)];
    if wl.attach_top.is_none() && wl.attach_base.is_none() {
        let height = m.top_z(wl) - m.base_z(wl);
        let gross = length * height;
        let cut: f64 = holes.iter().map(|&(wd, h, sill)| wd.min(length) * h.min(height - sill).max(0.0)).sum();
        let net = (gross - cut).max(0.0);
        values.extend([
            ("Height", "LENGTH", height),
            ("GrossSideArea", "AREA", gross / 1e6),
            ("NetSideArea", "AREA", net / 1e6),
            ("GrossVolume", "VOLUME", gross * width / 1e9),
            ("NetVolume", "VOLUME", net * width / 1e9),
        ]);
    } else {
        let volume = |openings| walls::prisms(m, id, openings).iter().map(|p| prism_volume(&p.ring, &p.bottom, &p.top)).sum::<f64>();
        let (gross, net) = (volume(false), volume(true));
        // Of a type the project doesn't have, it is 0 thick: no side is known from its volume.
        if width > 0.0 {
            values.extend([("GrossSideArea", "AREA", gross / width / 1e6), ("NetSideArea", "AREA", net / width / 1e6)]);
        }
        values.extend([("GrossVolume", "VOLUME", gross / 1e9), ("NetVolume", "VOLUME", net / 1e9)]);
>>>>>>> bim-par-upstream-moved-s1b
    }
    values.extend([
        ("GrossSideArea", "AREA", q.gross_side / 1e6),
        ("NetSideArea", "AREA", q.net_side / 1e6),
        ("GrossVolume", "VOLUME", q.gross_volume / 1e9),
        ("NetVolume", "VOLUME", q.net_volume / 1e9),
    ]);
    values
}

<<<<<<< HEAD
/// What a curtain wall's `BIMCraft_CurtainWall` holds ([`CURTAIN`]), on its entity `ent`.
fn curtain_set(w: &mut Step, m: &Model, id: Id, wl: &crate::model::Wall, ent: u64) {
    let host = m.guid(id);
    let (mut lines, mut freed) = (Vec::new(), Vec::new());
    let (mut panels, mut mullions) = (BTreeMap::new(), BTreeMap::new());
    if let Some(c) = crate::curtain::curtain_of(m, wl) {
        panels.extend(m.types.curtain_panel.get_key_value(&c.panel));
        for ms in [&c.vertical_mullions, &c.horizontal_mullions] {
            mullions.extend(ms.named().into_iter().filter_map(|(_, n)| m.types.mullion.get_key_value(n)));
        }
    }
    for c in m.hosted_by(host) {
        match m.elements.get(c) {
            Some(Element::CurtainGrid(l)) => lines.push(serde_json::json!({"guid": m.guid(c), "vertical": l.vertical, "at": l.at})),
            Some(Element::CurtainPanel(p)) => {
                panels.extend(m.types.curtain_panel.get_key_value(&p.type_name));
                if p.free {
                    freed.push(serde_json::json!({"key": p.key, "type": p.type_name}));
                }
            }
            Some(Element::Mullion(x)) => {
                mullions.extend(m.types.mullion.get_key_value(&x.type_name));
                if x.free {
                    freed.push(serde_json::json!({"key": x.key, "type": x.type_name, "mullion": true}));
                }
            }
            _ => {}
        }
    }
    let types = serde_json::json!({"wall": m.types.wall.get(&wl.type_name), "panels": panels, "mullions": mullions});
    let texts = [
        ("Wall", serde_json::to_string(wl)),
        ("Types", serde_json::to_string(&types)),
        ("Lines", serde_json::to_string(&lines)),
        ("Freed", serde_json::to_string(&freed)),
    ];
    let props: Vec<u64> = texts.into_iter().filter_map(|(name, text)| Some(w.text_property(name, None, &text.ok()?))).collect();
    w.define(ent, CURTAIN, &props, (CURTAIN_SET, CURTAIN_DEFINES), id);
}

/// A door or a window itself, placed at `at` (its jamb toward its wall's start, at its sill, x along the wall): a panel
/// centred in the wall, a door's as thick as its leaf, a window's 50 mm; of a family, its forms as a component's are. With
/// its type object, its quantities and what it is made of. `cw` is how wide the opening it stands in the middle of is.
#[allow(clippy::too_many_arguments)]
fn opening_product(
    w: &mut Step,
    m: &Model,
    id: Id,
    e: &Element,
    o: &crate::model::Opening,
    t: &crate::model::OpeningType,
    at: u64,
    cw: f64,
) -> u64 {
    // The door or window itself: a panel centred in the wall, a door's as thick as its leaf, a window's 50 mm; of a family, its forms as a component's are,
    // closed face sets in their materials' colours, standing at the middle of the opening.
    let mut made_of: Vec<u64> = Vec::new();
    let (fill_at, shape) = match m.opening_local(e).filter(|_| o.family.is_some()) {
        Some((pieces, _)) => {
            let mut items = Vec::new();
            for piece in pieces.iter().filter(|p| p.at(crate::graphics::Detail::Fine)) {
                let set = w.faceset(&piece.tris);
                if !piece.material.trim().is_empty() {
                    let (material, style) = w.material_style(m, piece.material.trim());
                    if let Some(style) = style {
                        w.add(format!("IFCSTYLEDITEM(#{set},(#{style}),$)"));
                    }
                    if !made_of.contains(&material) {
                        made_of.push(material);
                    }
                }
                items.push(set);
            }
            let rep = w.add(format!("IFCSHAPEREPRESENTATION(#{},'Body','Tessellation',({}))", w.body, refs(&items)));
            (w.place(Some(at), (cw / 2.0, 0.0, 0.0), None), w.add(format!("IFCPRODUCTDEFINITIONSHAPE($,$,(#{rep}))")))
        }
        None => {
            let thick = if matches!(e, Element::Door(_)) { t.leaf() } else { 50.0 };
            let profile = w.rectangle(P2(t.width / 2.0, 0.0), P2(t.width, thick));
            (w.place(Some(at), (0.0, 0.0, 0.0), None), w.body(profile, 0.0, t.height, &[]))
        }
    };
    let (h, wd) = (real(t.height), real(t.width));
    // Named `Family:Type` as Revit names them; a project's own type, by its name.
    let label = o.family.as_ref().map_or_else(|| o.type_name.clone(), |f| format!("{f}:{}", o.type_name));
    let name = s(&label);
    // How it opens, as its family or its type says; a door that says nothing swings.
    let ent = if matches!(e, Element::Door(_)) {
        let operation = Operation::ifc_door(t.operation, o.flip_hand);
        w.add(format!(
            "IFCDOOR({},$,{name},$,{name},#{fill_at},#{shape},{},{h},{wd},.DOOR.,{operation},$)",
            w.guid(ELEMENT, id),
            s(&o.mark)
        ))
    } else {
        let partitioning = Operation::ifc_window_partitioning(t.operation);
        w.add(format!(
            "IFCWINDOW({},$,{name},$,{name},#{fill_at},#{shape},{},{h},{wd},.WINDOW.,{partitioning},$)",
            w.guid(ELEMENT, id),
            s(&o.mark)
        ))
    };
    // Its type object: after its PredefinedType, the operation (a door's) or partitioning (a window's) its type has, that
    // the occurrence's own sizes take precedence over the type's, and no user-defined operation.
    let (class, predefined, how) = if matches!(e, Element::Door(_)) {
        ("IFCDOORTYPE", ".DOOR.", Operation::ifc_door(t.operation, false))
    } else {
        ("IFCWINDOWTYPE", ".WINDOW.", Operation::ifc_window_partitioning(t.operation))
    };
    w.typed_with(class, "", predefined, &format!(",{how},.T.,$"), &label, ent);
    let qto = if matches!(e, Element::Door(_)) { "Qto_DoorBaseQuantities" } else { "Qto_WindowBaseQuantities" };
    let values = [
        ("Width", "LENGTH", t.width),
        ("Height", "LENGTH", t.height),
        ("Perimeter", "LENGTH", 2.0 * (t.width + t.height)),
        ("Area", "AREA", t.width * t.height / 1e6),
    ];
    w.quantities(ent, qto, &values, id);
    // What a family's door or window is made of: its material, or the set of them.
    let relating = match made_of.as_slice() {
        [] => None,
        [one] => Some(*one),
        many => {
            let parts: Vec<u64> = many.iter().map(|x| w.add(format!("IFCMATERIALCONSTITUENT($,$,#{x},$,$)"))).collect();
            Some(w.add(format!("IFCMATERIALCONSTITUENTSET({},$,({}))", s(&o.type_name), refs(&parts))))
        }
    };
    if let Some(r) = relating {
        w.add(format!("IFCRELASSOCIATESMATERIAL({},$,$,$,(#{ent}),#{r})", w.guid(COMPONENT_MATERIALS, id)));
    }
    ent
}

/// Each curtain wall's panels as `IfcPlate`s (`CURTAIN_PANEL`) and its mullions as `IfcMember`s (`MULLION`), placed in their
/// wall's frame and aggregated under it (so not in the storey too, which holds the wall): a panel a rectangle of its type's
/// thickness swept up its height, a mullion its type's section swept along its length, each in its type's material and with
/// what it measures (`quantities::panel`, `quantities::mullion`). An empty panel is an open cell: nothing is written for it.
/// A door that fills a cell (`curtain_door`) is aggregated with them, an `IfcDoor`.
fn curtain_parts(w: &mut Step, m: &Model, curtains: &BTreeMap<Id, (u64, u64)>, products: &mut BTreeMap<Id, u64>) {
    let mut parts: BTreeMap<Id, Vec<u64>> = BTreeMap::new();
    for (&id, e) in &m.elements {
        let of = crate::curtain::host_of(e).or_else(|| crate::curtain::door_host(e));
        let Some((host, wl, axis)) = of.and_then(|h| crate::curtain::host(m, h)) else { continue };
        let Some(&(_, wall_at)) = curtains.get(&host) else { continue };
        w.kind = e.category();
        // A door that fills a cell: an `IfcDoor` as any other, but a part of its curtain wall, which has no body for it to
        // void: no opening element, and nothing it fills.
        if let Element::Door(o) = e {
            let Some(t) = m.opening_type(e) else { continue };
            let (u, way) = (axis.tangent(0.0), axis.tangent(o.offset));
            let jamb = axis.at(o.offset, walls::centre(m, wl)) - way * (t.width / 2.0) - wl.start;
            let at = w.place(Some(wall_at), (jamb.dot(u), jamb.dot(u.perp()), o.sill), Some(P2(way.dot(u), way.dot(u.perp()))));
            let ent = opening_product(w, m, id, e, o, &t, at, t.width);
            products.insert(id, ent);
            parts.entry(host).or_default().push(ent);
            continue;
        }
        // The wall's frame: at its start and its base, x the way it sets off.
        let (u, base) = (axis.tangent(0.0), m.own_base(wl));
        let local = |p: [f64; 3]| {
            let d = P2(p[0], p[1]) - wl.start;
            (d.dot(u), d.dot(u.perp()), p[2] - base)
        };
        let turned = |d: P2| P2(d.dot(u), d.dot(u.perp()));
        let (ent, key, material) = match e {
            Element::CurtainPanel(p) => {
                let Some(([a, b, _, _], _, thickness)) = crate::curtain::panel_face(m, p) else { continue };
                let q = crate::quantities::panel(m, p);
                let along = P2(b[0] - a[0], b[1] - a[1]);
                let width = along.length();
                if !(width > crate::model::TOL && q.height > crate::model::TOL && thickness > 0.0) {
                    continue;
                }
                let material = m.types.curtain_panel.get(&p.type_name).map_or("", |t| t.material.trim());
                let at = w.place(Some(wall_at), local(a), Some(turned(along.unit())));
                let profile = w.rectangle(P2(width / 2.0, 0.0), P2(width, thickness));
                let style = if material.is_empty() { None } else { w.material_style(m, material).1 };
                let shape = w.bodies(&[(profile, 0.0, q.height)], &[], style);
                let ent = w.add(format!(
                    "IFCPLATE({},$,{},$,{},#{at},#{shape},'{id}',.CURTAIN_PANEL.)",
                    w.guid(ELEMENT, id),
                    s(&p.type_name),
                    s(&p.type_name)
                ));
                w.typed("IFCPLATETYPE", ".CURTAIN_PANEL.", &p.type_name, ent);
                let values = [
                    ("Width", "LENGTH", thickness),
                    ("Perimeter", "LENGTH", 2.0 * (width + q.height)),
                    ("GrossArea", "AREA", width * q.height / 1e6),
                    ("NetArea", "AREA", width * q.height / 1e6),
                    ("GrossVolume", "VOLUME", width * q.height * thickness / 1e9),
                    ("NetVolume", "VOLUME", width * q.height * thickness / 1e9),
                ];
                w.quantities(ent, "Qto_PlateBaseQuantities", &values, id);
                (ent, &p.key, material)
            }
            Element::Mullion(x) => {
                let (Some((a, b, across, out, t)), Some(q)) = (crate::curtain::mullion_line(m, x), crate::quantities::mullion(m, x)) else {
                    continue;
                };
                let run = crate::geom::v3::sub(b, a);
                let length = crate::geom::v3::dot(run, run).sqrt();
                if !(length > crate::model::TOL && q.section > 0.0) {
                    continue;
                }
                let at = w.place(Some(wall_at), local(a), None);
                // Its section's x is its width (along the wall for one that stands, up it for one that lies), its y its depth.
                let (sweep, wide) = match across {
                    Some(along) => {
                        let d = turned(along);
                        ([0.0, 0.0, 1.0], [d.0, d.1, 0.0])
                    }
                    None => {
                        let d = turned(out.perp() * -1.0);
                        ([d.0, d.1, 0.0], [0.0, 0.0, 1.0])
                    }
                };
                let section =
                    if t.round { Section::new(t.thickness, t.thickness, true) } else { Section::new(q.width, t.thickness, false) };
                let profile = w.section_profile(section);
                let aim = w.aim(sweep, wide);
                let material = t.material.trim();
                let solid = w.add(format!("IFCEXTRUDEDAREASOLID(#{profile},#{aim},#{},{})", w.z, real(length)));
                if let Some(style) = if material.is_empty() { None } else { w.material_style(m, material).1 } {
                    w.add(format!("IFCSTYLEDITEM(#{solid},(#{style}),$)"));
                }
                let rep = w.add(format!("IFCSHAPEREPRESENTATION(#{},'Body','SweptSolid',(#{solid}))", w.body));
                let shape = w.add(format!("IFCPRODUCTDEFINITIONSHAPE($,$,(#{rep}))"));
                let ent = w.add(format!(
                    "IFCMEMBER({},$,{},$,{},#{at},#{shape},'{id}',.MULLION.)",
                    w.guid(ELEMENT, id),
                    s(&x.type_name),
                    s(&x.type_name)
                ));
                w.typed("IFCMEMBERTYPE", ".MULLION.", &x.type_name, ent);
                let values = member_quantities(section.width(), section.depth(), t.round, length);
                w.quantities(ent, "Qto_MemberBaseQuantities", &values, id);
                (ent, &x.key, material)
            }
            _ => continue,
        };
        if !material.is_empty() {
            let material = w.material(m, material);
            w.add(format!("IFCRELASSOCIATESMATERIAL({},$,$,$,(#{ent}),#{material})", w.guid(COMPONENT_MATERIALS, id)));
        }
        let key = w.text_property("Key", None, key);
        w.define(ent, CURTAIN_PART, &[key], (CURTAIN_PART_SET, CURTAIN_PART_DEFINES), id);
        products.insert(id, ent);
        parts.entry(host).or_default().push(ent);
    }
    for (host, parts) in parts {
        if let Some((ent, _)) = curtains.get(&host) {
            w.add(format!("IFCRELAGGREGATES({},$,$,$,#{ent},({}))", w.guid(PARTS, host), refs(&parts)));
        }
    }
}

||||||| 445c3dcfb
=======
/// Grids span storeys, so their placement and containment belong to the building. Each real axis is written once.
fn grids(w: &mut Step, m: &Model, building: u64, building_at: u64, context: u64) {
    let grids: Vec<_> = m.elements.iter().filter_map(|(id, e)| if let Element::Grid(g) = e { Some((*id, g)) } else { None }).collect();
    let Some((first_id, first)) = grids.first() else { return };
    let along = (first.end - first.start).unit();
    let (mut u, mut v, mut lines) = (Vec::new(), Vec::new(), Vec::new());
    for (_, g) in &grids {
        let (a, b) = (w.point(g.start), w.point(g.end));
        let line = w.add(format!("IFCPOLYLINE((#{a},#{b}))"));
        lines.push(line);
        if grids.len() > 1 {
            let axis = w.add(format!("IFCGRIDAXIS({},#{line},.T.)", s(&g.name)));
            if along.cross((g.end - g.start).unit()).abs() < 1e-9 {
                u.push(axis);
            } else {
                v.push(axis);
            }
        }
    }
    let at = w.place(Some(building_at), (0.0, 0.0, 0.0), None);
    let rep = w.add(format!("IFCSHAPEREPRESENTATION(#{context},'Axis','Curve2D',({}))", refs(&lines)));
    let shape = w.add(format!("IFCPRODUCTDEFINITIONSHAPE($,$,(#{rep}))"));
    let ent = if grids.len() == 1 {
        w.add(format!("IFCANNOTATION({},$,{},$,'{GRID_AXIS}',#{at},#{shape})", w.guid(ELEMENT, *first_id), s(&first.name)))
    } else {
        // IFC requires U and V to be nonempty. For parallel axes, put the last real axis in V; IRREGULAR promises no
        // rectangular layout. A lone axis instead uses the annotation above: sharing it across U/V violates WR2.
        if v.is_empty()
            && let Some(last) = u.pop()
        {
            v.push(last);
        }
        w.add(format!("IFCGRID({},$,'Grid',$,$,#{at},#{shape},({}),({}),$,.IRREGULAR.)", w.guid(GRID, 0), refs(&u), refs(&v)))
    };
    w.add(format!("IFCRELCONTAINEDINSPATIALSTRUCTURE({},$,$,$,(#{ent}),#{building})", w.guid(GRID_CONTAINS, 0)));
}

/// A prism's volume, mm³: signed triangles of its plan ring times their mean height between the planes.
fn prism_volume(ring: &[P2], bottom: &walls::Plane, top: &walls::Plane) -> f64 {
    let Some(&o) = ring.first() else { return 0.0 };
    let rise = |p| top.at(p) - bottom.at(p);
    ring.windows(2).skip(1).map(|w| (w[0] - o).cross(w[1] - o) / 2.0 * (rise(o) + rise(w[0]) + rise(w[1])) / 3.0).sum::<f64>().abs()
}

/// Where an IFC file's coordinates have their origin: the internal origin (geometry as the model holds it), the Project Base
/// Point, the Survey Point, or the shared coordinates themselves (map coordinates in the file, turned to true north).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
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

/// The model as IFC4, its coordinates the internal ones.
>>>>>>> bim-par-upstream-moved-s1b
pub fn export(m: &Model) -> String {
    export_with(m, true, Origin::Internal, Schema::Ifc4)
}

/// A plane angle as IFC's compound measure: degrees, minutes, seconds and millionths of a second, all of its sign.
fn compound(deg: f64) -> String {
    let micro = (deg.abs() * 3_600_000_000.0).round() as i64;
    let sign = if deg < 0.0 { -1 } else { 1 };
    let (d, rest) = (micro / 3_600_000_000, micro % 3_600_000_000);
    let (min, rest) = (rest / 60_000_000, rest % 60_000_000);
    let (sec, millionths) = (rest / 1_000_000, rest % 1_000_000);
    format!("({},{},{},{})", sign * d, sign * min, sign * sec, sign * millionths)
}

/// The model as IFC4, its coordinates' origin at `at`, with the active site's true north and, where it names a coordinate
/// reference system, its map conversion from that origin (`IfcMapConversion`, `IfcProjectedCRS`).
pub fn export_at(m: &Model, at: Origin) -> String {
    export_as(m, at, Schema::Ifc4)
}

/// [`export_at`], in `schema`.
pub fn export_as(m: &Model, at: Origin, schema: Schema) -> String {
    export_with(m, true, at, schema)
}

/// [`export_as`], with or without the components referenced in the rooms they stand in.
pub(crate) fn export_with(m: &Model, reference_rooms: bool, at: Origin, schema: Schema) -> String {
    let rooms = crate::rooms::Rooms::new(m);
    let own = m.elements.with_guids().map(|(id, g, _)| (id, g)).collect();
    let mut w = Step {
        out: String::new(),
        next: 0,
        uid: m.uid,
        own,
        world: 0,
        z: 0,
        context: 0,
        body: 0,
        materials: BTreeMap::new(),
        common: BTreeMap::new(),
        sets: BTreeMap::new(),
        typed: BTreeMap::new(),
        kind: "",
        sections: BTreeMap::new(),
        classified: BTreeMap::new(),
        systems: BTreeMap::new(),
        schema,
        owner: 0,
        mapped: Vec::new(),
    };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    // IFC2x3 requires an owner history of every rooted entity: one for the file, by the project's author with BIMCraft.
    if schema == Schema::Ifc2x3 {
        let info = m.project_info().map(|(_, i)| i);
        let author = info.map(|i| i.author.trim()).filter(|a| !a.is_empty()).unwrap_or("Unknown");
        let organization = info.map(|i| i.organization.trim()).filter(|o| !o.is_empty()).unwrap_or("Unknown");
        let person = w.add(format!("IFCPERSON($,{},$,$,$,$,$,$)", s(author)));
        let organization = w.add(format!("IFCORGANIZATION($,{},$,$,$)", s(organization)));
        let by = w.add(format!("IFCPERSONANDORGANIZATION(#{person},#{organization},$)"));
        let maker = w.add("IFCORGANIZATION($,'BIMCraft',$,$,$)");
        let app = w.add(format!("IFCAPPLICATION(#{maker},'{}','BIMCraft','BIMCraft')", env!("CARGO_PKG_VERSION")));
        w.owner = w.add(format!("IFCOWNERHISTORY(#{by},#{app},$,.NOCHANGE.,$,$,$,{now})"));
    }
    let origin = w.add("IFCCARTESIANPOINT((0.,0.,0.))");
    w.z = w.add("IFCDIRECTION((0.,0.,1.))");
    w.world = w.add(format!("IFCAXIS2PLACEMENT3D(#{origin},$,$)"));
    let co = &m.coordinates;
    // The active site: one map conversion, from the file's origin.
    let g = m.site();
    let map = g.map();
    let (turn_c, turn_s) = (g.rotation.to_radians().cos(), g.rotation.to_radians().sin());
    // The file's origin, as an internal point (none: the shared coordinates' own).
    let from = match at {
        Origin::Internal => Some([0.0; 3]),
        Origin::Base => Some(co.base),
        Origin::Survey => Some(co.survey),
        Origin::Shared => None,
    };
    // True north in the file's axes, where the project has a site: turned from project north in the model's, straight up in
    // the map's.
    let north = match (&m.georeference, from) {
        (None, _) => "$".to_string(),
        (Some(_), Some(_)) => format!("#{}", w.add(format!("IFCDIRECTION(({},{}))", ratio(turn_s), ratio(turn_c)))),
        (Some(_), None) => format!("#{}", w.add("IFCDIRECTION((0.,1.))")),
    };
    let ctx = w.add(format!("IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-05,#{},{north})", w.world));
    w.context = ctx;
    w.body = w.add(format!("IFCGEOMETRICREPRESENTATIONSUBCONTEXT('Body','Model',*,*,*,*,#{ctx},$,.MODEL_VIEW.,$)"));
    let axis = w.add(format!("IFCGEOMETRICREPRESENTATIONSUBCONTEXT('Axis','Model',*,*,*,*,#{ctx},$,.GRAPH_VIEW.,$)"));
<<<<<<< HEAD
    // Where it lies on a map: a projected CRS in metres, and the model context's map conversion to it, its scale taking the
    // project's millimetres to them. Its numbers are the survey point's and the project base point's (Revit's shared
    // coordinates) where the project has them, with or without a georeference naming the map; else the georeference's.
    let numbers = m.georeference_numbers().or_else(|| m.georeference.as_ref().map(|g| (g.eastings, g.northings, g.height, g.rotation)));
    if let Some((east, north, height, rotation)) = numbers {
||||||| 445c3dcfb
    // Where it lies on a map: a projected CRS in metres, and the model context's map conversion to it, its scale taking the
    // project's millimetres to them.
    if let Some(g) = &m.georeference {
=======
    // Where it lies on a map, where a coordinate reference system is named: a projected CRS in metres, and the model context's
    // map conversion to it from the file's origin. IFC4's scale takes the file's unit (mm) to the map's, so it carries the
    // unit with the ground-to-grid scale: 0.9996 in metres is 0.0009996. At the shared origin the file's coordinates are the
    // map's, so the conversion only changes the unit.
    if !g.crs.is_empty() {
        // In its map system's unit, where it names one this version knows: a foot is a unit converted from the metre.
        let to_meter = map.as_ref().map_or(1.0, |i| i.to_meter);
>>>>>>> bim-par-upstream-moved-s1b
        let metre = w.add("IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.)");
        let unit = if (to_meter - 1.0).abs() < 1e-12 {
            metre
        } else {
            let dims = w.add("IFCDIMENSIONALEXPONENTS(1,0,0,0,0,0,0)");
            let measure = w.add(format!("IFCMEASUREWITHUNIT(IFCLENGTHMEASURE({}),#{metre})", ratio(to_meter)));
            let name = if map.as_ref().is_some_and(|i| i.unit == "US survey foot") { "US SURVEY FOOT" } else { "FOOT" };
            w.add(format!("IFCCONVERSIONBASEDUNIT(#{dims},.LENGTHUNIT.,'{name}',#{measure})"))
        };
        let or_none = |t: &Option<String>| t.as_deref().map_or_else(|| "$".to_string(), s);
<<<<<<< HEAD
        let crs = match &m.georeference {
            Some(g) => w.add(format!(
                "IFCPROJECTEDCRS({},{},{},{},{},{},#{metre})",
                s(&g.crs),
                or_none(&g.description),
                or_none(&g.geodetic_datum),
                or_none(&g.vertical_datum),
                or_none(&g.map_projection),
                or_none(&g.map_zone)
            )),
            // No map named: the survey's own coordinates, as Revit exports shared coordinates with no coordinate system.
            None => w.add(format!("IFCPROJECTEDCRS({},{},$,$,$,$,#{metre})", s("Shared Coordinates"), s("Survey Point"))),
        };
        let scale = m.georeference.as_ref().map_or(1.0, |g| g.scale);
        let (sin, cos) = rotation.to_radians().sin_cos();
        w.add(format!(
            "IFCMAPCONVERSION(#{ctx},#{crs},{},{},{},{},{},{})",
            real(east / 1000.0),
            real(north / 1000.0),
            real(height / 1000.0),
            ratio(cos),
            ratio(sin),
            ratio(scale / 1000.0)
        ));
||||||| 445c3dcfb
        let crs = w.add(format!(
            "IFCPROJECTEDCRS({},{},{},{},{},{},#{metre})",
            s(&g.crs),
            or_none(&g.description),
            or_none(&g.geodetic_datum),
            or_none(&g.vertical_datum),
            or_none(&g.map_projection),
            or_none(&g.map_zone)
        ));
        let (sin, cos) = g.rotation.to_radians().sin_cos();
        w.add(format!(
            "IFCMAPCONVERSION(#{ctx},#{crs},{},{},{},{},{},{})",
            real(g.eastings / 1000.0),
            real(g.northings / 1000.0),
            real(g.height / 1000.0),
            ratio(cos),
            ratio(sin),
            ratio(g.scale / 1000.0)
        ));
=======
        let crs = [
            s(&g.crs),
            or_none(&g.description),
            or_none(&g.geodetic_datum),
            or_none(&g.vertical_datum),
            or_none(&g.map_projection),
            or_none(&g.map_zone),
        ];
        let mm = to_meter * 1000.0;
        let (q, axis, grid) = match from {
            Some(o) => (g.to_shared(o), (turn_c, turn_s), g.scale),
            None => ([0.0; 3], (1.0, 0.0), 1.0),
        };
        let at = [real(q[0] / mm), real(q[1] / mm), real(q[2] / mm), ratio(axis.0), ratio(axis.1)];
        w.map_conversion(ctx, None, crs, unit, at, (1.0 / mm, grid));
>>>>>>> bim-par-upstream-moved-s1b
    }
    let units = [
        "IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.)",
        "IFCSIUNIT(*,.AREAUNIT.,$,.SQUARE_METRE.)",
        "IFCSIUNIT(*,.VOLUMEUNIT.,$,.CUBIC_METRE.)",
        "IFCSIUNIT(*,.PLANEANGLEUNIT.,$,.RADIAN.)",
    ]
    .map(|u| w.add(u));
    let units = w.add(format!("IFCUNITASSIGNMENT(({}))", refs(&units)));
    // The project's information: its status is the project's phase, and its building's name and address the building's.
    let info = m.project_info();
    let said = |t: &str| if t.is_empty() { "$".to_string() } else { s(t) };
    let phase = said(info.map_or("", |(_, i)| i.status.as_str()));
    let project = w.add(format!("IFCPROJECT({},$,{},$,$,$,{phase},(#{ctx}),#{units})", w.guid(PROJECT, 0), s(&m.name)));
    w.map_sets(project);
    let site_at = match from {
        Some(o) => w.place(None, (-o[0], -o[1], -o[2]), None),
        None => {
            let q = g.to_shared([0.0; 3]);
            w.place(None, (q[0], q[1], q[2]), Some(P2(turn_c, turn_s)))
        }
    };
    // Plot boundaries are curves, not solids. Their coordinates are site-local XY; their plan level is metadata.
    let plots: Vec<(Id, &crate::model::PropertyLine)> = m
        .elements
        .iter()
        .filter_map(|(id, e)| match e {
            Element::PropertyLine(pl) => Some((*id, pl)),
            _ => None,
        })
        .collect();
    let footprint = if plots.is_empty() {
        "$".to_string()
    } else {
        let plan = w.add(format!("IFCGEOMETRICREPRESENTATIONSUBCONTEXT('FootPrint','Model',*,*,*,*,#{ctx},$,.PLAN_VIEW.,$)"));
        let curves: Vec<u64> = plots
            .iter()
            .map(|(_, pl)| {
                let points: Vec<u64> = pl.points.iter().chain(pl.points.first()).map(|p| w.point(*p)).collect();
                w.add(format!("IFCPOLYLINE(({}))", refs(&points)))
            })
            .collect();
        let rep = w.add(format!("IFCSHAPEREPRESENTATION(#{plan},'FootPrint','Curve2D',({}))", refs(&curves)));
        format!("#{}", w.add(format!("IFCPRODUCTDEFINITIONSHAPE($,$,(#{rep}))")))
    };
    // The site's latitude, longitude and elevation, where its map system is known: of the file's origin, or of the internal one
    // in map coordinates.
    let frames = m.frames();
    let geo = map
        .as_ref()
        .and_then(|_| frames.convert(from.unwrap_or([0.0; 3]), crate::coordinates::Frame::Internal, crate::coordinates::Frame::Wgs84).ok());
    let (lat, lon, elevation) = match (geo, from) {
        (Some(w), Some(o)) => (compound(w[1]), compound(w[0]), real(g.to_shared(o)[2])),
        (Some(w), None) => (compound(w[1]), compound(w[0]), real(0.0)),
        (None, _) => ("$".into(), "$".into(), "$".into()),
    };
    let site = w.add(format!("IFCSITE({},$,'Site',$,$,#{site_at},{footprint},$,.ELEMENT.,{lat},{lon},{elevation},$,$)", w.guid(SITE, 0)));
    if !plots.is_empty() {
        let total = plots.iter().map(|(_, pl)| geom::area(&pl.points).abs()).sum::<f64>() / 1e6;
        let area = w.add(format!("IFCPROPERTYSINGLEVALUE('TotalArea',$,IFCAREAMEASURE({}),$)", real(total)));
        w.define(site, "Pset_SiteCommon", &[area], (PLOT_PROPERTIES, PLOT_DEFINES), 0);
        let mut metadata = Vec::new();
        for key in ["Names", "Guids", "Levels"] {
            let values: Vec<String> = plots
                .iter()
                .map(|(id, pl)| {
                    let value = match key {
                        "Names" => pl.name.clone(),
                        "Guids" => m.guid(*id).to_string(),
                        _ => pl.level.to_string(),
                    };
                    let kind = if key == "Names" { "IFCTEXT" } else { "IFCLABEL" };
                    format!("{kind}({})", s(&value))
                })
                .collect();
            metadata.push(w.add(format!("IFCPROPERTYLISTVALUE({},$,({}),$)", s(key), values.join(","))));
        }
        w.define(site, PROPERTY_LINES, &metadata, (PLOT_NAMES, PLOT_NAMES_DEFINES), 0);
    }
    let building_at = w.place(Some(site_at), (0.0, 0.0, 0.0), None);
    let building_name = info.map(|(_, i)| i.building.as_str()).filter(|b| !b.is_empty()).unwrap_or(&m.name);
    let address = match info.map(|(_, i)| i.address.as_str()).filter(|a| !a.trim().is_empty()) {
        Some(a) => {
            let lines: Vec<String> = a.lines().map(str::trim).filter(|l| !l.is_empty()).map(s).collect();
            format!("#{}", w.add(format!("IFCPOSTALADDRESS($,$,$,$,({}),$,$,$,$,$)", lines.join(","))))
        }
        None => "$".to_string(),
    };
    let building =
        w.add(format!("IFCBUILDING({},$,{},$,$,#{building_at},$,$,.ELEMENT.,$,$,{address})", w.guid(BUILDING, 0), s(building_name)));
    if let Some((_, i)) = info {
        let props: Vec<u64> = crate::project_info::FIELDS
            .iter()
            .filter_map(|(key, label)| Some((*label, i.get(key).filter(|v| !v.is_empty())?)))
            .map(|(label, v)| w.text_property(label, None, v))
            .collect();
        if !props.is_empty() {
            w.define(project, PROJECT_INFO, &props, (INFO, INFO_DEFINES), 0);
        }
    }
    w.add(format!("IFCRELAGGREGATES({},$,$,$,#{project},(#{site}))", w.guid(AGGREGATES, PROJECT)));
    w.add(format!("IFCRELAGGREGATES({},$,$,$,#{site},(#{building}))", w.guid(AGGREGATES, SITE)));

    // Storeys: (entity, placement) by level.
    let mut storeys: BTreeMap<Guid, (u64, u64)> = BTreeMap::new();
    for (id, l) in m.levels() {
        let at = w.place(Some(building_at), (0.0, 0.0, l.elevation), None);
        let st = w.add(format!("IFCBUILDINGSTOREY({},$,{},$,$,#{at},$,$,.ELEMENT.,{})", w.guid(STOREY, id), s(&l.name), real(l.elevation)));
        storeys.insert(m.guid(id), (st, at));
    }
    let all: Vec<u64> = storeys.values().map(|(st, _)| *st).collect();
    if !all.is_empty() {
        w.add(format!("IFCRELAGGREGATES({},$,$,$,#{building},({}))", w.guid(AGGREGATES, BUILDING), refs(&all)));
    }
    grids(&mut w, m, building, building_at, axis);

    let mut contained: BTreeMap<Guid, Vec<u64>> = BTreeMap::new();
    // The components in each room, by the room's id: contained in their storey, and referenced in its space too.
    let mut in_rooms: BTreeMap<Id, Vec<u64>> = BTreeMap::new();
    let mut spaces: BTreeMap<Guid, Vec<u64>> = BTreeMap::new();
    // Each element's own entity, for what it holds of the project's parameters.
    let mut products: BTreeMap<Id, u64> = BTreeMap::new();
    // The project's information is the project, for its values of the project's parameters.
    if let Some((id, _)) = info {
        products.insert(id, project);
    }
    // Walls as (entity, placement), for the openings in them.
    let mut placed: BTreeMap<Id, (u64, u64)> = BTreeMap::new();
    // Curtain walls as (entity, placement), for their panels and mullions.
    let mut curtains: BTreeMap<Id, (u64, u64)> = BTreeMap::new();
    // Floors, ceilings and roofs as (entity, placement, its height), for the shafts through them.
    let mut hosts: BTreeMap<Id, (u64, u64, f64)> = BTreeMap::new();
    // Stairs and ramps as (entity, placement, its height, its parts), for the railings along them.
    let mut wholes: BTreeMap<Id, (u64, u64, f64, Vec<u64>)> = BTreeMap::new();
    // Reinforcing bars as (level, host, entity): aggregated to their host, else in their level.
    let mut bars: Vec<(Guid, Option<Id>, u64)> = Vec::new();
    // The runs in each system, by its name, for the IfcSystem they are assigned to.
    let mut systems: BTreeMap<&str, Vec<u64>> = BTreeMap::new();
<<<<<<< HEAD
||||||| 445c3dcfb
    // The doors and windows in each wall as (width, height, sill), for what its sides measure less them.
    let mut holes: BTreeMap<Id, Vec<(f64, f64, f64)>> = BTreeMap::new();
    for e in m.elements.values() {
        if let Element::Door(o) | Element::Window(o) = e
            && let (Some(t), Some(host)) = (m.opening_type(e), m.elements.id(o.host))
        {
            holes.entry(host).or_default().push((t.width, t.height, o.sill));
        }
    }
=======
    // The boards on each distribution system, by its name, for the IfcDistributionSystem they are assigned to.
    let mut distribution: BTreeMap<&str, Vec<u64>> = BTreeMap::new();
    // The doors and windows in each wall as (width, height, sill), for what its sides measure less them.
    let mut holes: BTreeMap<Id, Vec<(f64, f64, f64)>> = BTreeMap::new();
    for e in m.elements.values() {
        if let Element::Door(o) | Element::Window(o) = e
            && let (Some(t), Some(host)) = (m.opening_type(e), m.elements.id(o.host))
        {
            holes.entry(host).or_default().push((t.width, t.height, o.sill));
        }
    }
>>>>>>> bim-par-upstream-moved-s1b
    for (&id, e) in &m.elements {
        w.kind = e.category();
        match e {
            Element::Wall(wl) => {
                let Some(&(_, storey)) = storeys.get(&wl.level) else { continue };
                let (path, base) = (Axis::of(wl), m.own_base(wl));
                // Placed at its start, along the way it sets off: its axis, outline and openings in that frame.
                let u = path.tangent(0.0);
                let local = |p: P2| P2((p - wl.start).dot(u), (p - wl.start).dot(u.perp()));
                let at = w.place(Some(storey), (wl.start.0, wl.start.1, wl.base_offset), Some(u));
                let pts: Vec<u64> = path.points(0.0, path.length(), 0.0).into_iter().map(|p| w.point(local(p))).collect();
                let line = w.add(format!("IFCPOLYLINE(({}))", refs(&pts)));
                let axis_rep = w.add(format!("IFCSHAPEREPRESENTATION(#{axis},'Axis','Curve2D',(#{line}))"));
                // A curtain wall: an `IfcCurtainWall` with its line and no body of its own, the whole its panels and
                // mullions are parts of (written below, once every wall is).
                if crate::curtain::is_curtain(m, wl) {
                    let shape = w.add(format!("IFCPRODUCTDEFINITIONSHAPE($,$,(#{axis_rep}))"));
                    let ent = w.add(format!(
                        "IFCCURTAINWALL({},$,{},$,{},#{at},#{shape},'{id}',.NOTDEFINED.)",
                        w.guid(ELEMENT, id),
                        s(&wl.type_name),
                        s(&wl.type_name)
                    ));
                    contained.entry(wl.level).or_default().push(ent);
                    products.insert(id, ent);
                    curtains.insert(id, (ent, at));
                    w.typed("IFCCURTAINWALLTYPE", ".NOTDEFINED.", &wl.type_name, ent);
                    if let Some(q) = crate::quantities::wall(m, id) {
                        let values = [
                            ("Length", "LENGTH", q.length),
                            ("Height", "LENGTH", q.height.unwrap_or_default()),
                            ("Width", "LENGTH", q.width),
                            ("GrossSideArea", "AREA", q.gross_side / 1e6),
                            ("NetSideArea", "AREA", q.net_side / 1e6),
                        ];
                        w.quantities(ent, "Qto_CurtainWallQuantities", &values, id);
                    }
                    curtain_set(&mut w, m, id, wl, ent);
                    continue;
                }
                // Its outline swept up, mitred where it joins others as the plan's is; attached to a
                // roof or a floor, a closed shell for each piece under (or over) a plane of it.
                let shape = if wl.attach_top.is_none() && wl.attach_base.is_none() {
                    let outline: Vec<P2> = walls::outline(m, id).into_iter().map(local).collect();
                    let profile = w.profile(&outline, &[]);
                    w.body(profile, 0.0, m.own_top(wl) - base, &[axis_rep])
                } else {
                    let breps: Vec<u64> = walls::prisms(m, id, false)
                        .iter()
                        .map(|p| {
                            let mut ring = p.ring.clone();
                            if geom::area(&ring) < 0.0 {
                                ring.reverse();
                            }
                            let up = |q: &P2, plane: &walls::Plane| {
                                let l = local(*q);
                                [l.0, l.1, plane.at(*q) - base]
                            };
                            let (bottom, top): (Vec<_>, Vec<_>) = ring.iter().map(|q| (up(q, &p.bottom), up(q, &p.top))).unzip();
                            w.shell(&bottom, &top)
                        })
                        .collect();
                    let rep = w.add(format!("IFCSHAPEREPRESENTATION(#{},'Body','Brep',({}))", w.body, refs(&breps)));
                    w.add(format!("IFCPRODUCTDEFINITIONSHAPE($,$,(#{rep},#{axis_rep}))"))
                };
                let ent = w.add(format!(
                    "IFCWALL({},$,{},$,{},#{at},#{shape},'{id}',.STANDARD.)",
                    w.guid(ELEMENT, id),
                    s(&wl.type_name),
                    s(&wl.type_name)
                ));
                contained.entry(wl.level).or_default().push(ent);
                let mut props = vec![w.text_property("Location", None, wl.location.name())];
                for (name, to) in [("AttachTop", wl.attach_top), ("AttachBase", wl.attach_base)] {
                    if let Some(to) = to.and_then(|g| m.elements.id(g)) {
                        let global = w.guid(ELEMENT, to);
                        props.push(w.add(format!("IFCPROPERTYSINGLEVALUE({},$,IFCIDENTIFIER({global}),$)", s(name))));
                    }
                }
                w.define(ent, WALL, &props, (WALLED, WALLED_DEFINES), id);
                products.insert(id, ent);
                placed.insert(id, (ent, at));
                w.typed("IFCWALLTYPE", ".STANDARD.", &wl.type_name, ent);
<<<<<<< HEAD
                let values = wall_quantities(m, id);
||||||| 445c3dcfb
                let values = wall_quantities(m, wl, holes.get(&id).map_or(&[][..], |h| h.as_slice()));
=======
                let values = wall_quantities(m, id, wl, holes.get(&id).map_or(&[][..], |h| h.as_slice()));
>>>>>>> bim-par-upstream-moved-s1b
                w.quantities(ent, "Qto_WallBaseQuantities", &values, id);
            }
            Element::Floor(f) | Element::Toposolid(f) => {
                let Some(&(_, storey)) = storeys.get(&f.level) else { continue };
                let at = w.place(Some(storey), (0.0, 0.0, 0.0), None);
                // A toposolid is the ground, as its building pads cut it: an IfcGeographicElement of TERRAIN.
                let topo = matches!(e, Element::Toposolid(_));
                let cut;
                let f = if topo {
                    cut = m.toposolid_cut(f);
                    &cut
                } else {
                    f
                };
                // Level, its outline less its openings swept up to its top; sloped or shaped, a shell round each
                // piece of it.
                let depth = m.floor_depth(f);
                let level = m.floor_top(f).g == P2(0.0, 0.0) && f.shape.is_empty();
                let solid = m.shape_solid(f);
                let shape = if level {
                    let profile = w.profile(&f.boundary, &f.openings);
                    w.body(profile, f.offset - depth, depth, &[])
                } else if let Some(solid) = &solid {
                    let brep = w.polyhedron(solid, m.elevation(f.level));
                    w.solid(&[brep], &[])
                } else {
                    let faces: Vec<Vec<P3>> = m.floor_slabs(f).into_iter().map(|(face, _)| face).collect();
                    w.breps(&faces, m.elevation(f.level), depth)
                };
                if topo {
                    let ent = w.add(format!(
                        "IFCGEOGRAPHICELEMENT({},$,'Toposolid',$,{},#{at},#{shape},'{id}',.TERRAIN.)",
                        w.guid(ELEMENT, id),
                        s(&f.type_name)
                    ));
                    contained.entry(f.level).or_default().push(ent);
                    products.insert(id, ent);
                    continue;
                }
                let ent = w.add(format!(
                    "IFCSLAB({},$,{},$,{},#{at},#{shape},'{id}',.FLOOR.)",
                    w.guid(ELEMENT, id),
                    s(&f.type_name),
                    s(&f.type_name)
                ));
                contained.entry(f.level).or_default().push(ent);
                products.insert(id, ent);
                hosts.insert(id, (ent, at, m.elevation(f.level)));
                w.typed("IFCSLABTYPE", ".FLOOR.", &f.type_name, ent);
                if f.structural {
                    w.load_bearing(ent, "Pset_SlabCommon", id);
                }
                // A level slab measures as its outline less its openings and the shafts through it, through its depth; a
                // sloped or shaped one has no one plan area to give, so its depth, and its volumes: its plan through its depth
                // plumb, as its underside follows its top (`quantities::floor`, which schedules read too).
                let q = crate::quantities::floor_at(m, id, f);
                let values = if q.level {
                    vec![
                        ("Width", "LENGTH", q.depth),
                        ("Perimeter", "LENGTH", q.perimeter),
                        ("GrossArea", "AREA", q.gross_area / 1e6),
                        ("NetArea", "AREA", q.net_area / 1e6),
                        ("GrossVolume", "VOLUME", q.gross_volume / 1e9),
                        ("NetVolume", "VOLUME", q.net_volume / 1e9),
                    ]
                } else {
                    vec![
                        ("Width", "LENGTH", q.depth),
                        ("GrossVolume", "VOLUME", q.gross_volume / 1e9),
                        ("NetVolume", "VOLUME", q.net_volume / 1e9),
                    ]
                };
                w.quantities(ent, "Qto_SlabBaseQuantities", &values, id);
            }
            Element::Ceiling(c) => {
                let Some(&(_, storey)) = storeys.get(&c.level) else { continue };
                let at = w.place(Some(storey), (0.0, 0.0, 0.0), None);
                // Its outline less its openings swept up through its thickness.
                let profile = w.profile(&c.boundary, &c.openings);
                let shape = w.body(profile, c.offset, m.types.ceiling.get(&c.type_name).map_or(0.0, |t| t.thickness), &[]);
                let ent = w.add(format!(
                    "IFCCOVERING({},$,{},$,{},#{at},#{shape},'{id}',.CEILING.)",
                    w.guid(ELEMENT, id),
                    s(&c.type_name),
                    s(&c.type_name)
                ));
                contained.entry(c.level).or_default().push(ent);
                products.insert(id, ent);
                w.typed("IFCCOVERINGTYPE", ".CEILING.", &c.type_name, ent);
                hosts.insert(id, (ent, at, m.elevation(c.level)));
<<<<<<< HEAD
                let q = crate::quantities::ceiling_at(m, id, c);
                let values =
                    [("Width", "LENGTH", q.width), ("GrossArea", "AREA", q.gross_area / 1e6), ("NetArea", "AREA", q.net_area / 1e6)];
                w.quantities(ent, "Qto_CoveringBaseQuantities", &values, id);
||||||| 445c3dcfb
=======
                let net: f64 =
                    m.ceiling_slabs(c).iter().flat_map(|(face, rise)| m.less_shafts(face, *rise).0).map(|r| geom::area(&r).abs()).sum();
                let values = [
                    ("Width", "LENGTH", m.types.ceiling.get(&c.type_name).map_or(0.0, |t| t.thickness)),
                    ("GrossArea", "AREA", geom::area(&c.boundary).abs() / 1e6),
                    ("NetArea", "AREA", net / 1e6),
                ];
                w.quantities(ent, "Qto_CoveringBaseQuantities", &values, id);
>>>>>>> bim-par-upstream-moved-s1b
            }
            Element::Room(r) => {
                let Some(&(_, storey)) = storeys.get(&r.level) else { continue };
                let at = w.place(Some(storey), (0.0, 0.0, 0.0), None);
                // A room that isn't enclosed has no shape to give.
                // As tall as its upper limit and offsets make it, from its base offset; in its colour on plans, if it has one.
                let height = m.room_height(r);
                let shape = match rooms.region(r) {
                    Some(region) => {
                        let profile = w.profile(&region.outer, &region.holes);
                        let style = m.room_colour(r).map(|c| w.surface_style("$", c, "$"));
                        format!("#{}", w.bodies(&[(profile, r.base_offset, height)], &[], style))
                    }
                    None => "$".into(),
                };
                let ent = w.add(format!(
                    "IFCSPACE({},$,{},$,$,#{at},{shape},{},.ELEMENT.,.SPACE.,$)",
                    w.guid(ELEMENT, id),
                    s(&r.number),
                    s(&r.name)
                ));
                // Its areas both ways: gross at the walls' centre lines, net at their faces.
                if let (Some(gross), Some(net)) = (rooms.region_at(r, RoomArea::Centre), rooms.region_at(r, RoomArea::Finish)) {
                    let values = [
                        ("Height", "LENGTH", height),
                        ("GrossPerimeter", "LENGTH", gross.perimeter()),
                        ("NetPerimeter", "LENGTH", net.perimeter()),
                        ("GrossFloorArea", "AREA", gross.area() / 1e6),
                        ("NetFloorArea", "AREA", net.area() / 1e6),
                        ("GrossVolume", "VOLUME", gross.area() * height / 1e9),
                        ("NetVolume", "VOLUME", net.area() * height / 1e9),
                    ];
                    w.quantities(ent, "Qto_SpaceBaseQuantities", &values, id);
                }
                spaces.entry(r.level).or_default().push(ent);
                products.insert(id, ent);
            }
            // A mass: a proxy of object type `Mass`, as Revit writes them, its footprint swept up from its base to its top; lofted,
            // a closed face set, with a property set to say which corner pairs with which.
            Element::Mass(ms) => {
                let Some(&(_, storey)) = storeys.get(&ms.level) else { continue };
                let (bottom, top) = m.span(ms.level, ms.base_offset, ms.top_level, ms.height);
                let at = w.place(Some(storey), (0.0, 0.0, 0.0), None);
                let shape = if ms.lofted() {
                    let skin = crate::massing::tris(&ms.footprint(), &ms.top_ring(), (ms.base_offset, ms.base_offset + top - bottom));
                    let set = w.faceset(&skin);
                    w.tessellated(&[set])
                } else {
                    let profile = w.profile(&ms.footprint(), &[]);
                    w.body(profile, ms.base_offset, top - bottom, &[])
                };
                let ent = w.add(format!(
                    "IFCBUILDINGELEMENTPROXY({},$,{},$,'Mass',#{at},#{shape},'{id}',.USERDEFINED.)",
                    w.guid(ELEMENT, id),
                    s(&ms.name)
                ));
                if ms.lofted() {
                    let loft = serde_json::json!({"bottom": ms.footprint(), "top": ms.top_ring()}).to_string();
                    let prop = w.text_property("Loft", None, &loft);
                    w.define(ent, LOFT, &[prop], (LOFTED, LOFTED_DEFINES), id);
                }
                contained.entry(ms.level).or_default().push(ent);
                products.insert(id, ent);
            }
            // A structural column and an isolated footing are written as a column is, a footing as an IfcFooting; what is
            // structural says it carries load.
            Element::Column(col) | Element::StructuralColumn(col) | Element::Footing(col) => {
                let (Some(&(_, storey)), Some(t)) = (storeys.get(&col.level), m.column_type(e)) else { continue };
                let (bottom, top) = m.column_span(e);
                let at = w.place(Some(storey), (col.at.0, col.at.1, col.base_offset), Some(heading(col.angle)));
                // Its section is its type's, which the type's material profile set holds too.
                let section = Section::new(t.width, t.depth, t.round).with_profile(t.profile.as_ref());
                let profile = w.section_profile(section.clone());
                let shape = w.body(profile, 0.0, top - bottom, &[]);
                let (class, kind) =
                    if matches!(e, Element::Footing(_)) { ("IFCFOOTING", ".PAD_FOOTING.") } else { ("IFCCOLUMN", ".COLUMN.") };
                let ent = w.add(format!(
                    "{class}({},$,{},$,{},#{at},#{shape},'{id}',{kind})",
                    w.guid(ELEMENT, id),
                    s(&col.type_name),
                    s(&col.type_name)
                ));
                contained.entry(col.level).or_default().push(ent);
                products.insert(id, ent);
                match e {
                    Element::StructuralColumn(_) => w.load_bearing(ent, "Pset_ColumnCommon", id),
                    Element::Footing(_) => w.load_bearing(ent, "Pset_FootingCommon", id),
                    _ => {}
                }
                // Placed by the middle of its section: the mid-depth centre, 5.
                if matches!(e, Element::Footing(_)) {
                    w.typed_member("IFCFOOTINGTYPE", ".PAD_FOOTING.", &col.type_name, (section, String::new()), 5, ent);
                    let area = if t.round { std::f64::consts::PI * t.width * t.width / 4.0 } else { t.width * t.depth };
                    let volume = area * (top - bottom) / 1e9;
                    let values = [
                        ("Length", "LENGTH", t.width),
                        ("Width", "LENGTH", if t.round { t.width } else { t.depth }),
                        ("Height", "LENGTH", top - bottom),
                        ("GrossVolume", "VOLUME", volume),
                        ("NetVolume", "VOLUME", volume),
                    ];
                    w.quantities(ent, "Qto_FootingBaseQuantities", &values, id);
                } else {
                    w.typed_member("IFCCOLUMNTYPE", ".COLUMN.", &col.type_name, (section, String::new()), 5, ent);
                    let values = member_quantities(t.width, t.depth, t.round, top - bottom, t.profile.as_ref());
                    w.quantities(ent, "Qto_ColumnBaseQuantities", &values, id);
                }
            }
            // A run: its section swept along its axis, in its material, a member of the system it is in.
            // See the plan and the 3D view for its joints: the file keeps the line and the section a reader
            // comes back to, whatever the mitres show on screen.
            crate::model::run_arm!(r) => {
                let (Some(&(_, storey)), Some(t), Some(g), Some((class, kind))) =
                    (storeys.get(&r.level), m.run_type(e), m.run_geom(e), crate::runs::ifc(e.category()))
                else {
                    continue;
                };
                // Placed at the start of its centre line; its section's x across it, level, its y up.
                let at = w.place(Some(storey), (g.a[0], g.a[1], g.a[2] - m.elevation(r.level)), None);
                // A beam's section is its type's, which the type's material profile set holds too.
                let section = Section::new(g.width, g.depth, g.round).with_profile(t.profile.as_ref());
                let profile = if matches!(e, Element::Beam(_)) {
                    w.section_profile(section.clone())
                } else if g.round {
                    let c = w.point(P2(0.0, 0.0));
                    let centre = w.add(format!("IFCAXIS2PLACEMENT2D(#{c},$)"));
                    w.add(format!("IFCCIRCLEPROFILEDEF(.AREA.,$,#{centre},{})", real(g.width / 2.0)))
                } else {
                    w.rectangle(P2(0.0, 0.0), P2(g.width, g.depth))
                };
                let axis = crate::geom::v3::unit(crate::geom::v3::sub(g.b, g.a));
                let across = if g.vertical() { [1.0, 0.0, 0.0] } else { crate::geom::v3::unit([-axis[1], axis[0], 0.0]) };
                let along = w.aim(axis, across);
                let shape = w.body_along(profile, along, g.length());
                let ent = w.add(format!(
                    "{class}({},$,{},$,{},#{at},#{shape},'{id}',{kind})",
                    w.guid(ELEMENT, id),
                    s(&r.type_name),
                    s(&r.type_name)
                ));
                contained.entry(r.level).or_default().push(ent);
                products.insert(id, ent);
                match e {
                    Element::Beam(_) => {
                        w.load_bearing(ent, "Pset_BeamCommon", id);
                        // Placed by the line its heights are on, the top, the middle or the bottom of its section.
                        let cardinal = cardinal_point(r.justify, g.vertical());
                        w.typed_member("IFCBEAMTYPE", ".BEAM.", &r.type_name, (section, t.material.clone()), cardinal, ent);
                        let values = member_quantities(g.width, g.depth, g.round, g.length(), t.profile.as_ref());
                        w.quantities(ent, "Qto_BeamBaseQuantities", &values, id);
                    }
                    Element::StripFooting(_) => {
                        w.load_bearing(ent, "Pset_FootingCommon", id);
                        let area = if g.round { std::f64::consts::PI * g.width * g.width / 4.0 } else { g.width * g.depth };
                        let volume = area * g.length() / 1e9;
                        let values = [
                            ("Length", "LENGTH", g.length()),
                            ("Width", "LENGTH", g.width),
                            ("Height", "LENGTH", g.depth),
                            ("CrossSectionArea", "AREA", area / 1e6),
                            ("GrossVolume", "VOLUME", volume),
                            ("NetVolume", "VOLUME", volume),
                        ];
                        w.quantities(ent, "Qto_FootingBaseQuantities", &values, id);
                    }
                    // A pipe, duct, conduit, tray, wire or cable: its type is of the segment class it is written as.
                    _ => w.typed(&format!("{class}TYPE"), kind, &r.type_name, ent),
                }
                // A beam's material is in its type's material profile set; the others' is the material itself.
                if !t.material.is_empty() && !matches!(e, Element::Beam(_)) {
                    let material = w.material(m, &t.material);
                    w.add(format!("IFCRELASSOCIATESMATERIAL({},$,$,$,(#{ent}),#{material})", w.guid(RUN_MATERIALS, id)));
                }
                if !r.system.is_empty() {
                    systems.entry(&r.system).or_default().push(ent);
                }
                // Where its heights are on its section, and which category it is, for a reader that finds only a class.
                let props = [w.text_property("Justification", None, r.justify.word()), w.text_property("Category", None, e.category())];
                w.define(ent, RUN, &props, (RUN_PROPERTIES, RUN_DEFINES), id);
            }
            // A component: its category's element, named by its family and type as Revit names them,
            // each form a closed face set styled in its material's colour.
            Element::Component(cp) => {
                let (Some(&(_, storey)), Some(f)) = (storeys.get(&cp.level), m.families.get(&cp.family)) else { continue };
                // As a view at Fine draws it: a form its Visibility Settings keep from Fine is left out.
                let mut pieces = m.component_local_pieces(cp);
                pieces.retain(|p| p.at(crate::graphics::Detail::Fine));
                if pieces.is_empty() {
                    continue;
                }
                // Upright, turned about z; tilted with its work plane, its own axes.
                let placed = m.component_placement(cp);
                let at = if placed.upright {
                    w.place(Some(storey), (cp.at.0, cp.at.1, cp.offset), Some(heading(cp.angle)))
                } else {
                    w.place_tilted(storey, (cp.at.0, cp.at.1, cp.offset), placed.axes[2], placed.axes[0])
                };
                let mut items = Vec::new();
                let mut made_of: Vec<u64> = Vec::new();
                for piece in &pieces {
                    let set = w.faceset(&piece.tris);
                    if !piece.material.trim().is_empty() {
                        let (material, style) = w.material_style(m, piece.material.trim());
                        if let Some(style) = style {
                            w.add(format!("IFCSTYLEDITEM(#{set},(#{style}),$)"));
                        }
                        if !made_of.contains(&material) {
                            made_of.push(material);
                        }
                    }
                    items.push(set);
                }
                let shape = w.tessellated(&items);
                // A door's or a window's family is placed in a wall, never as a component.
                let (entity, kind, object_type) = f.ifc();
                let label = format!("{}:{}", cp.family, cp.type_name);
                let name = s(&label);
                let object = object_type.map_or_else(|| name.clone(), |o| s(&o));
                // What follows its tag, as IFC4 has its class: its predefined type, and what comes round it.
                let class = classes::class(&entity);
                let tail = class.map_or_else(|| format!(",{kind}"), |c| classes::fill(c.1, &kind));
                let ent = w.add(format!("{entity}({},$,{name},$,{object},#{at},#{shape},'{id}'{tail})", w.guid(ELEMENT, id)));
                contained.entry(cp.level).or_default().push(ent);
                // Also in the room its family's room calculation point (else its insertion point) is in.
                if let Some(room) = rooms.component(cp) {
                    in_rooms.entry(room).or_default().push(ent);
                }
                products.insert(id, ent);
                let omniclass = f.omniclass.as_ref().map(|o| (o.number.clone(), o.title.clone()));
                // Its type object, of the class it is written as, where IFC4 has one: with its family's kind's predefined type,
                // or the one it remembers but `USERDEFINED` (which a type object would have to say), else none defined.
                let says = f.kind.is_some() || f.remembered().is_some();
                let type_kind = if kind.is_empty() || says && kind != ".USERDEFINED." { &kind } else { ".NOTDEFINED." };
                if let Some(attributes) = class.and_then(|c| c.2) {
                    let (before, after) = classes::around(attributes);
                    w.typed_with(&format!("{entity}TYPE"), &before, type_kind, &after, &label, ent);
                    if omniclass.is_some() {
                        let key = (format!("{entity}TYPE"), before, after, label.clone(), None);
                        if let Some(b) = w.typed.get_mut(&key) {
                            b.omniclass = omniclass;
                        }
                    }
                } else if let Some(o) = omniclass {
                    // No type object to classify: the occurrence is.
                    w.classified.entry(o).or_default().push(ent);
                }
                // What it's made of: its material, or the set of them.
                let relating = match made_of.as_slice() {
                    [] => None,
                    [one] => Some(*one),
                    many => Some(w.made_of(&name, many)),
                };
                if let Some(r) = relating {
                    w.add(format!("IFCRELASSOCIATESMATERIAL({},$,$,$,(#{ent}),#{r})", w.guid(COMPONENT_MATERIALS, id)));
                }
                // A board's own data: in a property set of BIMCraft's, and its system an IfcDistributionSystem it is assigned to.
                if let Some(panel) = &cp.panel {
                    let mut props = Vec::new();
                    if let Some(amps) = panel.mains {
                        props.push(w.add(format!("IFCPROPERTYSINGLEVALUE('Mains',$,IFCELECTRICCURRENTMEASURE({}),$)", real(amps))));
                    }
                    if let Some(n) = panel.slots {
                        props.push(w.add(format!("IFCPROPERTYSINGLEVALUE('Slots',$,IFCINTEGER({n}),$)")));
                    }
                    if let Some(name) = &panel.distribution {
                        props.push(w.text_property("DistributionSystem", None, name));
                        distribution.entry(name).or_default().push(ent);
                    }
                    if let Some(up) = panel.supply_from {
                        props.push(w.text_property(
                            "SupplyFrom",
                            Some("The GlobalId of the board that supplies this one"),
                            &compress(up.as_u128()),
                        ));
                    }
                    if !props.is_empty() {
                        w.define(ent, PANEL, &props, (PANEL_PROPERTIES, PANEL_DEFINES), id);
                    }
                }
            }
            Element::Stair(st) => {
                let Some(&(_, storey)) = storeys.get(&st.level) else { continue };
                let (base, l) = (m.elevation(st.level), stairs::stair(m, st));
                let at = w.place(Some(storey), (0.0, 0.0, 0.0), None);
                let ent = w.add(format!("IFCSTAIR({},$,'Stair',$,$,#{at},$,'{id}',{})", w.guid(ELEMENT, id), stair_shape(st)));
                contained.entry(st.level).or_default().push(ent);
                products.insert(id, ent);
                let (risers, riser, _) = m.flight(st);
                let kind = m.types.stair.get(&st.type_name);
                let nosing = kind.map_or(0.0, stairs::reach);
                let waist = kind.map_or(0.0, |t| t.slab());
                let held = crate::codes::limits(m, st).rules;
                let treads = if st.spiral.is_some() {
                    "SPIRAL"
                } else if st.path.iter().any(|s| s.arc != 0.0) {
                    "CURVED"
                } else {
                    "WINDER"
                };
                let mut parts = Vec::new();
                let mut flights = Vec::new();
                match stairs::parts_tagged(m, st) {
                    // Built as its type builds it: each solid in the flight, the landing or the stringers it is part of.
                    Some(solids) => {
                        use stairs::PartKind as K;
                        let inside = |ring: &[P2], q: P2| geom::contains(ring, q);
                        let mut of_run: Vec<Vec<u64>> = vec![Vec::new(); l.runs.len()];
                        let mut of_pad: Vec<Vec<u64>> = vec![Vec::new(); l.pads.len()];
                        let mut members = Vec::new();
                        for (k, ring, bottom, top) in &solids {
                            let c = geom::centroid(ring);
                            let brep = w.prism(ring, bottom, top, base);
                            if *k == K::Supports {
                                members.push(brep);
                                continue;
                            }
                            // Its flight: the run it lies over (a nosing reaches a little past it), else the landing or tread under it.
                            let run = l.runs.iter().position(|r| {
                                let along = (c - r.start).dot(r.u);
                                let across = (c - r.start).dot(r.u.perp()).abs();
                                (-r.going() * 0.5..=r.length + 1.0).contains(&along) && across <= r.width / 2.0 + 1.0 && *k != K::Landings
                            });
                            let pad = l.pads.iter().position(|p| inside(&p.ring, c));
                            match (run, pad) {
                                (Some(i), _) => of_run.get_mut(i).map(|v| v.push(brep)),
                                (None, Some(j)) => of_pad.get_mut(j).map(|v| v.push(brep)),
                                (None, None) => of_run.first_mut().or(of_pad.first_mut()).map(|v| v.push(brep)),
                            };
                        }
                        for (i, (run, breps)) in l.runs.iter().zip(of_run).enumerate() {
                            if breps.is_empty() {
                                continue;
                            }
                            let each = if run.risers > 0 { (run.z.1 - run.z.0) / f64::from(run.risers) } else { 0.0 };
                            let going = if run.risers > 1 { run.going() } else { st.tread };
                            let shape = w.solid(&breps, &[]);
                            let fat = w.place(Some(at), (0.0, 0.0, 0.0), None);
                            let f = w.add(format!(
                                "IFCSTAIRFLIGHT({},$,{},$,$,#{fat},#{shape},$,{},{},{},{},.STRAIGHT.)",
                                w.guid(FLIGHT, w.part(id, i)),
                                s(&format!("Flight {}", i + 1)),
                                run.risers,
                                run.risers.saturating_sub(1),
                                real(each),
                                real(going)
                            ));
                            flights.push((f, run.risers, each, going, run.length, w.part(id, i)));
                            parts.push(f);
                        }
                        for (j, (pad, breps)) in l.pads.iter().zip(of_pad).enumerate() {
                            if breps.is_empty() {
                                continue;
                            }
                            let shape = w.solid(&breps, &[]);
                            let pat = w.place(Some(at), (0.0, 0.0, 0.0), None);
                            parts.push(if pad.tread {
                                let guid = w.guid(FLIGHT, w.part(id, 10_000 + j));
                                w.add(format!("IFCSTAIRFLIGHT({guid},$,'Tread',$,$,#{pat},#{shape},$,1,1,{},$,.{treads}.)", real(riser)))
                            } else {
                                w.add(format!("IFCSLAB({},$,'Landing',$,$,#{pat},#{shape},$,.LANDING.)", w.guid(LANDING, w.part(id, j))))
                            });
                        }
                        if !members.is_empty() {
                            let shape = w.solid(&members, &[]);
                            let mat = w.place(Some(at), (0.0, 0.0, 0.0), None);
                            parts.push(
                                w.add(format!("IFCMEMBER({},$,'Stringer',$,$,#{mat},#{shape},$,.STRINGER.)", w.guid(STAIR_MEMBERS, id))),
                            );
                        }
                    }
                    // A stair of no type: each tread a block from the floor up to it, as in 3D; its landings.
                    None => {
                        for (i, run) in l.runs.iter().enumerate() {
                            let each = if run.risers > 0 { (run.z.1 - run.z.0) / f64::from(run.risers) } else { 0.0 };
                            let fat = w.place(Some(at), (run.start.0, run.start.1, run.z.0 - base), Some(run.u));
                            let steps: Vec<(u64, f64, f64)> = (1..run.risers)
                                .map(|k| {
                                    let k = f64::from(k);
                                    (
                                        w.rectangle(P2((k - 0.5) * run.going(), 0.0), P2(run.going(), run.width)),
                                        base - run.z.0,
                                        run.z.0 - base + k * each,
                                    )
                                })
                                .collect();
                            let shape = w.bodies(&steps, &[], None);
                            let going = if run.risers > 1 { run.going() } else { st.tread };
                            let f = w.add(format!(
                                "IFCSTAIRFLIGHT({},$,{},$,$,#{fat},#{shape},$,{},{},{},{},.STRAIGHT.)",
                                w.guid(FLIGHT, w.part(id, i)),
                                s(&format!("Flight {}", i + 1)),
                                run.risers,
                                run.risers.saturating_sub(1),
                                real(each),
                                real(going)
                            ));
                            flights.push((f, run.risers, each, going, run.length, w.part(id, i)));
                            parts.push(f);
                        }
                        parts.extend(w.landings(&l, at, base, id, treads));
                    }
                }
                // The finishes its type lays over its treads, risers and landings: a covering, one of its parts.
                let covers = stairs::covers(m, st);
                if !covers.is_empty() {
                    let breps: Vec<u64> = covers.iter().map(|(ring, bottom, top)| w.prism(ring, bottom, top, base)).collect();
                    let shape = w.solid(&breps, &[]);
                    let cat = w.place(Some(at), (0.0, 0.0, 0.0), None);
                    parts.push(
                        w.add(format!("IFCCOVERING({},$,'Stair Finish',$,$,#{cat},#{shape},$,.FLOORING.)", w.guid(STAIR_COVERS, id))),
                    );
                }
                // What every IFC reader looks for on a stair (Pset_StairCommon) and on each flight (Pset_StairFlightCommon),
                // and its flights' lengths.
                let len = |w: &mut Step, n: &str, v: f64| w.typed_property(n, "IFCPOSITIVELENGTHMEASURE", &real(v.max(0.001)));
                let count = |w: &mut Step, n: &str, v: u32| w.typed_property(n, "IFCCOUNTMEASURE", &v.to_string());
                let walk = match held.walk_line {
                    crate::codes::WalkLine::Centre => st.width / 2.0,
                    crate::codes::WalkLine::NarrowSide => held.walk_line_offset.min(st.width),
                };
                let mut common = vec![
                    count(&mut w, "NumberOfRiser", risers),
                    count(&mut w, "NumberOfTreads", risers.saturating_sub(1)),
                    len(&mut w, "RiserHeight", riser),
                    len(&mut w, "TreadLength", st.tread),
                    w.typed_property("NosingLength", "IFCLENGTHMEASURE", &real(nosing)),
                    len(&mut w, "WalkingLineOffset", walk),
                    len(&mut w, "RequiredHeadroom", held.headroom),
                    w.typed_property("IsExternal", "IFCBOOLEAN", ".F."),
                ];
                if waist > 0.0 {
                    common.push(len(&mut w, "WaistThickness", waist));
                }
                if !st.type_name.is_empty() {
                    common.push(w.add(format!("IFCPROPERTYSINGLEVALUE('Reference',$,IFCIDENTIFIER({}),$)", s(&st.type_name))));
                }
                // Written once with the rest of its `Pset_StairCommon` (its phase's `Status`), as every element's common set is.
                w.common.entry(id).or_insert((ent, "Pset_StairCommon", Vec::new())).2.extend(common);
                for (f, n, each, going, length, key) in flights {
                    let mut props = vec![
                        count(&mut w, "NumberOfRiser", n),
                        count(&mut w, "NumberOfTreads", n.saturating_sub(1)),
                        len(&mut w, "RiserHeight", each),
                        len(&mut w, "TreadLength", going),
                        w.typed_property("NosingLength", "IFCLENGTHMEASURE", &real(nosing)),
                        len(&mut w, "WalkingLineOffset", walk),
                        len(&mut w, "Headroom", held.headroom),
                    ];
                    if waist > 0.0 {
                        props.push(len(&mut w, "WaistThickness", waist));
                    }
                    w.define(f, "Pset_StairFlightCommon", &props, (FLIGHT_PSET, FLIGHT_PSET_DEFINES), key);
                    w.quantities(f, "Qto_StairFlightBaseQuantities", &[("Length", "LENGTH", length)], key);
                }
                // Its own: the stair as BIMCraft holds it and its type, for an import to make it again.
                let mut own = serde_json::to_value(st).unwrap_or_default();
                if let Some(o) = own.as_object_mut() {
                    o.remove("level");
                    o.remove("top_level");
                }
                let mut props = vec![
                    w.text_property("Definition", Some("The stair as BIMCraft holds it, as JSON"), &own.to_string()),
                    w.typed_property("Level Elevation", "IFCLENGTHMEASURE", &real(base)),
                ];
                if let Some(top) = st.top_level {
                    props.push(w.typed_property("Top Level Elevation", "IFCLENGTHMEASURE", &real(m.elevation(top))));
                }
                if let Some(t) = kind {
                    props.push(w.text_property(
                        "Type",
                        Some("Its stair type as BIMCraft holds it, as JSON"),
                        &serde_json::to_string(t).unwrap_or_default(),
                    ));
                }
                w.define(ent, STAIR, &props, (STAIR_OWN, STAIR_OWN_DEFINES), id);
                // Its structure's material.
                if let Some(name) = kind.map(|t| t.material.clone()).filter(|n| !n.is_empty()) {
                    let mat = w.material(m, &name);
                    w.add(format!("IFCRELASSOCIATESMATERIAL({},$,$,$,(#{ent}),#{mat})", w.guid(STAIR_MATERIALS, id)));
                }
                wholes.insert(id, (ent, at, base, parts));
            }
            Element::Ramp(r) => {
                let Some(&(_, storey)) = storeys.get(&r.level) else { continue };
                let (base, l) = (m.elevation(r.level), stairs::ramp(m, r));
                let at = w.place(Some(storey), (0.0, 0.0, 0.0), None);
                let ent = w.add(format!("IFCRAMP({},$,'Ramp',$,$,#{at},$,'{id}',{})", w.guid(ELEMENT, id), shape_of(&r.landings, "RAMP")));
                contained.entry(r.level).or_default().push(ent);
                products.insert(id, ent);
                // Its flights, each solid from the floor up to its slope, as in 3D; its landings.
                let mut parts = Vec::new();
                for (i, run) in l.runs.iter().enumerate() {
                    let g = run.u * ((run.z.1 - run.z.0) / run.length.max(1e-9));
                    let top = walls::Plane { z: run.z.0 - g.dot(run.start), g };
                    let brep = w.prism(&run.ring(), &walls::Plane::flat(base), &top, base);
                    let shape = w.solid(&[brep], &[]);
                    let fat = w.place(Some(at), (0.0, 0.0, 0.0), None);
                    parts.push(
                        w.add(format!("IFCRAMPFLIGHT({},$,'Flight',$,$,#{fat},#{shape},$,.STRAIGHT.)", w.guid(FLIGHT, w.part(id, i)))),
                    );
                }
                parts.extend(w.landings(&l, at, base, id, "STRAIGHT"));
                wholes.insert(id, (ent, at, base, parts));
            }
            // On a stair or a ramp, it's one of its parts; see below.
            // A room separation line: a virtual element along its line, which bounds spaces and is nothing else.
            // A sub-division: its pieces on its host's surface, each a prism from the ground to its top; landscape and water
            // an IfcGeographicElement, the rest (roads, paving, pitches) an IfcCivilElement, its type and role its object type.
            Element::SubDivision(sd) => {
                let Some(level) = m.subdivision_level(sd) else { continue };
                let Some(&(_, storey)) = storeys.get(&level) else { continue };
                let at = w.place(Some(storey), (0.0, 0.0, 0.0), None);
                let base = m.elevation(level);
                let breps: Vec<u64> = m.subdivision_pieces(sd).iter().map(|(ring, bottom, top)| w.prism(ring, bottom, top, base)).collect();
                if breps.is_empty() {
                    continue;
                }
                let shape = w.solid(&breps, &[]);
                let what = if sd.role.is_empty() { sd.type_name.clone() } else { format!("{}: {}", sd.type_name, sd.role) };
                let name = if sd.name.is_empty() { sd.type_name.clone() } else { sd.name.clone() };
                let natural = ["landscape", "water", "stream", "lane/median"].iter().any(|k| sd.role.starts_with(k))
                    || ["Grass", "Meadow", "Planting", "Water"].contains(&sd.type_name.as_str());
                let ent = if natural {
                    w.add(format!(
                        "IFCGEOGRAPHICELEMENT({},$,{},$,{},#{at},#{shape},'{id}',.USERDEFINED.)",
                        w.guid(ELEMENT, id),
                        s(&name),
                        s(&what)
                    ))
                } else {
                    w.add(format!("IFCCIVILELEMENT({},$,{},$,{},#{at},#{shape},'{id}')", w.guid(ELEMENT, id), s(&name), s(&what)))
                };
                contained.entry(level).or_default().push(ent);
                products.insert(id, ent);
            }
            // The site's: planting and water as IfcGeographicElement, the rest (lanes, paving, parking, pitches, play) as
            // IfcCivilElement, each its kind and use as its object type, its 3D view's slabs swept up.
            Element::Site(st) => {
                let Some(&(_, storey)) = storeys.get(&st.level) else { continue };
                let at = w.place(Some(storey), (0.0, 0.0, 0.0), None);
                let base = m.elevation(st.level);
                let pieces = crate::masterplan::solids(m, st);
                if pieces.is_empty() {
                    continue;
                }
                let solids: Vec<(u64, f64, f64)> = pieces
                    .iter()
                    .filter(|(r, lo, hi, _)| r.len() >= 3 && hi > lo)
                    .map(|(r, lo, hi, _)| {
                        let mut ring = r.clone();
                        if geom::area(&ring) < 0.0 {
                            ring.reverse();
                        }
                        (w.profile(&ring, &[]), lo - base, hi - lo)
                    })
                    .collect();
                if solids.is_empty() {
                    continue;
                }
                let shape = w.bodies(&solids, &[], None);
                let what = if st.use_.is_empty() { st.kind.clone() } else { format!("{}: {}", st.kind, st.use_) };
                let name = if st.name.is_empty() { what.clone() } else { st.name.clone() };
                let ent = if matches!(st.kind.as_str(), "landscape" | "tree" | "hedge" | "water" | "stream") {
                    w.add(format!(
                        "IFCGEOGRAPHICELEMENT({},$,{},$,{},#{at},#{shape},'{id}',.USERDEFINED.)",
                        w.guid(ELEMENT, id),
                        s(&name),
                        s(&what)
                    ))
                } else {
                    w.add(format!("IFCCIVILELEMENT({},$,{},$,{},#{at},#{shape},'{id}')", w.guid(ELEMENT, id), s(&name), s(&what)))
                };
                contained.entry(st.level).or_default().push(ent);
                products.insert(id, ent);
            }
            // A property line: a virtual element along it, closed, as a room separation line is.
            Element::PropertyLine(pl) => {
                let Some(&(_, storey)) = storeys.get(&pl.level) else { continue };
                let at = w.place(Some(storey), (0.0, 0.0, 0.0), None);
                let line = w.polyline(&pl.ring());
                let rep = w.add(format!("IFCSHAPEREPRESENTATION(#{axis},'Axis','Curve2D',(#{line}))"));
                let shape = w.add(format!("IFCPRODUCTDEFINITIONSHAPE($,$,(#{rep}))"));
                let name = if pl.name.is_empty() { "Property Line".to_string() } else { pl.name.clone() };
                let ent =
                    w.add(format!("IFCVIRTUALELEMENT({},$,{},$,'{PROPERTY_LINE}',#{at},#{shape},'{id}')", w.guid(ELEMENT, id), s(&name)));
                contained.entry(pl.level).or_default().push(ent);
                products.insert(id, ent);
            }
            Element::RoomSeparator(rs) => {
                let Some(&(_, storey)) = storeys.get(&rs.level) else { continue };
                let at = w.place(Some(storey), (0.0, 0.0, 0.0), None);
                let (a, b) = (w.point(rs.start), w.point(rs.end));
                let line = w.add(format!("IFCPOLYLINE((#{a},#{b}))"));
                let rep = w.add(format!("IFCSHAPEREPRESENTATION(#{axis},'Axis','Curve2D',(#{line}))"));
                let shape = w.add(format!("IFCPRODUCTDEFINITIONSHAPE($,$,(#{rep}))"));
                // IFC4.3's says what it is: a boundary.
                let kind = if w.schema == Schema::Ifc4x3 { ",.BOUNDARY." } else { "" };
                let ent = w.add(format!(
                    "IFCVIRTUALELEMENT({},$,'Room Separation Line',$,'{SEPARATION}',#{at},#{shape},'{id}'{kind})",
                    w.guid(ELEMENT, id)
                ));
                contained.entry(rs.level).or_default().push(ent);
                products.insert(id, ent);
            }
            // A reinforcing bar: a disk swept along each straight piece of its path (a sweep round a sharp corner is no solid
            // IfcOpenShell builds), in the steel it is of.
            Element::Rebar(rb) => {
                let Some(&(_, storey)) = storeys.get(&rb.level) else { continue };
                let at = w.place(Some(storey), (0.0, 0.0, 0.0), None);
                let pts: Vec<u64> =
                    rb.path.iter().map(|q| w.add(format!("IFCCARTESIANPOINT(({},{},{}))", real(q[0]), real(q[1]), real(q[2])))).collect();
                let radius = real(rb.diameter / 2.0);
                let mut disks = Vec::new();
                for (piece, ends) in pts.windows(2).zip(rb.path.windows(2)) {
                    if let ([a, b], [p, q]) = (piece, ends)
                        && crate::rebar::length(&[*p, *q]) > crate::model::TOL
                    {
                        let line = w.add(format!("IFCPOLYLINE((#{a},#{b}))"));
                        // IFC2x3 requires where the sweep starts and ends: the whole of its one segment, 0 to 1.
                        let ends = if w.schema == Schema::Ifc2x3 { "0.,1." } else { "$,$" };
                        disks.push(w.add(format!("IFCSWEPTDISKSOLID(#{line},{radius},$,{ends})")));
                    }
                }
                let rep = w.add(format!("IFCSHAPEREPRESENTATION(#{},'Body','AdvancedSweptSolid',({}))", w.body, refs(&disks)));
                let shape = w.add(format!("IFCPRODUCTDEFINITIONSHAPE($,$,(#{rep}))"));
                let area = std::f64::consts::PI * rb.diameter * rb.diameter / 4.0;
                let ent = w.add(format!(
                    "IFCREINFORCINGBAR({},$,{},$,$,#{at},#{shape},'{id}',{},{},{},{},.NOTDEFINED.,.PLAIN.)",
                    w.guid(ELEMENT, id),
                    s(&format!("Bar {}", rb.diameter)),
                    s(&rb.grade),
                    real(rb.diameter),
                    // In the file's square metres, to twelve places: a bar's section is a ten-thousandth of one.
                    ratio(area / 1e6),
                    real(crate::rebar::length(&rb.path))
                ));
                bars.push((rb.level, rb.host.and_then(|h| m.elements.id(h)), ent));
                products.insert(id, ent);
            }
            Element::Railing(rl) if rl.host.is_none() => {
                let Some(&(_, storey)) = storeys.get(&rl.level) else { continue };
                let ent = w.railing(m, id, rl, storey, m.elevation(rl.level), axis);
                contained.entry(rl.level).or_default().push(ent);
                products.insert(id, ent);
            }
            Element::Roof(r) => {
                let (Some(&(_, storey)), pieces) = (storeys.get(&r.level), m.roof_slabs(r)) else { continue };
                let at = w.place(Some(storey), (0.0, 0.0, 0.0), None);
                // A shaped one is one closed faceted Brep, as a shaped floor is; any other a shell round each piece.
                let breps: Vec<u64> = match m.roof_solid(r) {
                    Some(solid) => vec![w.polyhedron(&solid, m.elevation(r.level))],
                    None => pieces.iter().map(|(face, rise)| w.brep(face, m.elevation(r.level), *rise)).collect(),
                };
                let shape = w.solid(&breps, &[]);
                let kind = match (&r.extrusion, r.slope == 0.0, r.gable || !r.gables.is_empty()) {
                    (Some(x), ..) => [".SHED_ROOF.", ".GABLE_ROOF."].get(x.profile.len().saturating_sub(2)).unwrap_or(&".FREEFORM."),
                    (None, true, _) => ".FLAT_ROOF.",
                    (None, false, true) => ".GABLE_ROOF.",
                    (None, false, false) => ".HIP_ROOF.",
                };
                let ent = w.add(format!(
                    "IFCROOF({},$,{},$,{},#{at},#{shape},'{id}',{kind})",
                    w.guid(ELEMENT, id),
                    s(&r.type_name),
                    s(&r.type_name)
                ));
                contained.entry(r.level).or_default().push(ent);
                products.insert(id, ent);
                // Its type is flat only where the roof is (the test its own kind takes above), else NOTDEFINED.
                let flat = r.extrusion.is_none() && r.slope == 0.0;
                w.typed("IFCROOFTYPE", if flat { ".FLAT_ROOF." } else { ".NOTDEFINED." }, &r.type_name, ent);
                hosts.insert(id, (ent, at, m.elevation(r.level)));
<<<<<<< HEAD
                // Its top's surface before and after its openings and the shafts through it, and what it covers in plan (`quantities::roof`,
                // which schedules read too).
                let q = crate::quantities::roof_at(m, id, r);
                let values = [
                    ("GrossArea", "AREA", q.gross_surface_area / 1e6),
                    ("NetArea", "AREA", q.surface_area / 1e6),
                    ("ProjectedArea", "AREA", q.plan_area / 1e6),
                ];
                w.quantities(ent, "Qto_RoofBaseQuantities", &values, id);
||||||| 445c3dcfb
=======
                // Gross follows the actual planes with authored openings filled; courtyards and joins remain.
                // Net follows the same roof geometry used for export, less its openings and intersecting shafts.
                // A roof whose faces can't be found (a gable edge its footprint doesn't have) has no area to say: none is written.
                let mut gross_roof = r.clone();
                gross_roof.openings.clear();
                if let Ok(faces) = m.roof_faces(&gross_roof) {
                    let mut gross = 0.0;
                    let mut projected = 0.0;
                    for (loops, plane) in faces {
                        if let Some((outer, holes)) = loops.split_first() {
                            let area = geom::area(outer).abs() - holes.iter().map(|h| geom::area(h).abs()).sum::<f64>();
                            projected += area;
                            gross += area * (1.0 + plane.g.dot(plane.g)).sqrt();
                        }
                    }
                    let net: f64 = m
                        .roof_prisms(r)
                        .iter()
                        .map(|(ring, bottom, top)| {
                            let rise = ring.iter().map(|p| top.at(*p) - bottom.at(*p)).fold(0.0, f64::max);
                            let area: f64 = m.less_shafts(&bottom.lift(ring), rise).0.iter().map(|p| geom::area(p).abs()).sum();
                            area * (1.0 + top.g.dot(top.g)).sqrt()
                        })
                        .sum();
                    let values =
                        [("GrossArea", "AREA", gross / 1e6), ("NetArea", "AREA", net / 1e6), ("ProjectedArea", "AREA", projected / 1e6)];
                    w.quantities(ent, "Qto_RoofBaseQuantities", &values, id);
                }
>>>>>>> bim-par-upstream-moved-s1b
            }
            _ => {}
        }
    }
    curtain_parts(&mut w, m, &curtains, &mut products);
    // Railings along stairs and ramps join their parts; each stair and ramp is the sum of its parts.
    for (&id, e) in &m.elements {
        if let Element::Railing(rl) = e
            && let Some((_, at, base, _)) = rl.host.and_then(|h| wholes.get(&m.elements.id(h)?)).cloned()
        {
            let ent = w.railing(m, id, rl, at, base, axis);
            products.insert(id, ent);
            if let Some((_, _, _, parts)) = rl.host.and_then(|h| wholes.get_mut(&m.elements.id(h)?)) {
                parts.push(ent);
            }
        }
    }
    for (id, (ent, _, _, parts)) in &wholes {
        w.add(format!("IFCRELAGGREGATES({},$,$,$,#{ent},({}))", w.guid(PARTS, *id), refs(parts)));
    }
    // A bar is a part of the element it reinforces; one with none, or whose host isn't written, is in its level.
    let mut reinforced: BTreeMap<Id, Vec<u64>> = BTreeMap::new();
    for (level, host, ent) in bars {
        match host.filter(|h| products.contains_key(h)) {
            Some(h) => reinforced.entry(h).or_default().push(ent),
            None => contained.entry(level).or_default().push(ent),
        }
    }
    for (host, parts) in &reinforced {
        if let Some(ent) = products.get(host) {
            w.add(format!("IFCRELAGGREGATES({},$,$,$,#{ent},({}))", w.guid(PARTS, *host), refs(parts)));
        }
    }
    // A shaft voids each floor, ceiling and roof it passes through: an opening in each, its
    // outline swept up the shaft's whole height.
    for (&host, &(ent, at, z)) in &hosts {
        let slabs = match m.elements.get(host) {
            Some(Element::Floor(f)) => m.floor_slabs(f),
            Some(Element::Ceiling(c)) => m.ceiling_slabs(c),
            Some(Element::Roof(r)) => m.roof_slabs(r),
            _ => Vec::new(),
        };
        let mut shafts: Vec<Id> = slabs.iter().flat_map(|(face, rise)| m.less_shafts(face, *rise).1).collect();
        shafts.sort_unstable();
        shafts.dedup();
        for id in shafts {
            let Some(Element::Shaft(sh)) = m.elements.get(id) else { continue };
            let (bottom, top) = m.span(sh.level, sh.base_offset, sh.top_level, sh.height);
            let key = mix(id) ^ host;
            let o_at = w.place(Some(at), (0.0, 0.0, bottom - z), None);
            let profile = w.profile(&sh.boundary, &[]);
            let shape = w.body(profile, 0.0, top - bottom, &[]);
            let opening = w.add(format!("IFCOPENINGELEMENT({},$,'Shaft',$,$,#{o_at},#{shape},'{id}',.OPENING.)", w.guid(SHAFT, key)));
            w.add(format!("IFCRELVOIDSELEMENT({},$,$,$,#{ent},#{opening})", w.guid(SHAFT_VOIDS, key)));
        }
    }
    // What is on a face of a floor, a ceiling, a roof or a wall cuts it with its own voids where they reach it (T16b): an
    // opening for each such component, its body those voids as closed face sets, in its host's frame.
    for (&host, e) in &m.elements {
        let frame: Box<dyn Fn(P3) -> P3> = match e {
            Element::Floor(_) | Element::Ceiling(_) | Element::Roof(_) if hosts.contains_key(&host) => {
                let z = hosts.get(&host).map_or(0.0, |h| h.2);
                Box::new(move |p: P3| [p[0], p[1], p[2] - z])
            }
            Element::Wall(wl) if placed.contains_key(&host) => {
                let (start, u, base) = (wl.start, Axis::of(wl).tangent(0.0), m.own_base(wl));
                Box::new(move |p: P3| {
                    let d = P2(p[0], p[1]) - start;
                    [d.dot(u), d.dot(u.perp()), p[2] - base]
                })
            }
            _ => continue,
        };
        let Some((ent, at)) = hosts.get(&host).map(|h| (h.0, h.1)).or_else(|| placed.get(&host).copied()) else { continue };
        for (by, voids) in crate::view3d::reaching_voids(m, host) {
            let items: Vec<u64> = voids.iter().map(|v| w.faceset(&v.iter().map(|t| t.map(&frame)).collect::<Vec<_>>())).collect();
            let rep = w.add(format!("IFCSHAPEREPRESENTATION(#{},'Body','Tessellation',({}))", w.body, refs(&items)));
            let shape = w.add(format!("IFCPRODUCTDEFINITIONSHAPE($,$,(#{rep}))"));
            let o_at = w.place(Some(at), (0.0, 0.0, 0.0), None);
            let key = mix(by) ^ host;
            let opening =
                w.add(format!("IFCOPENINGELEMENT({},$,'Opening',$,$,#{o_at},#{shape},'{by}',.OPENING.)", w.guid(FACE_OPENING, key)));
            w.add(format!("IFCRELVOIDSELEMENT({},$,$,$,#{ent},#{opening})", w.guid(FACE_VOIDS, key)));
        }
    }
    for (&id, e) in &m.elements {
        let (Element::Door(o) | Element::Window(o)) = e else { continue };
        w.kind = e.category();
        let (Some(t), Some(wl), Some(&(wall, wall_at))) =
            (m.opening_type(e), m.wall(o.host), m.elements.id(o.host).and_then(|h| placed.get(&h)))
        else {
            continue;
        };
        // From its jamb toward the wall's start, square to the wall at its middle, in the wall's frame.
        let axis = Axis::of(wl);
        let (u, way) = (axis.tangent(0.0), axis.tangent(o.offset));
        // The hole is the family's `cut` where it says one; the door or window stands in its middle.
        let (cw, ch) = t.cut();
        let jamb = axis.at(o.offset, walls::centre(m, wl)) - way * (cw / 2.0) - wl.start;
        let at = w.place(Some(wall_at), (jamb.dot(u), jamb.dot(u.perp()), o.sill), Some(P2(way.dot(u), way.dot(u.perp()))));
        // The hole reaches 10 mm past both faces so it cuts cleanly; through a curved wall, past its bow too.
        let bow = axis.radius().map_or(0.0, |r| {
            let inner = r - m.thickness(wl) / 2.0 - walls::centre(m, wl).abs();
            if inner > cw / 2.0 { inner - (inner * inner - cw * cw / 4.0).sqrt() } else { cw }
        });
<<<<<<< HEAD
        let profile = w.rectangle(P2(cw / 2.0, 0.0), P2(cw, m.thickness(wl) + 20.0 + 2.0 * bow));
        let shape = w.body(profile, 0.0, ch, &[]);
        let opening = w.add(format!("IFCOPENINGELEMENT({},$,'Opening',$,$,#{at},#{shape},$,.OPENING.)", w.guid(OPENING, id)));
||||||| 445c3dcfb
        let profile = w.rectangle(P2(t.width / 2.0, 0.0), P2(t.width, m.thickness(wl) + 20.0 + 2.0 * bow));
        let shape = w.body(profile, 0.0, t.height, &[]);
        let opening = w.add(format!("IFCOPENINGELEMENT({},$,'Opening',$,$,#{at},#{shape},$,.OPENING.)", w.guid(OPENING, id)));
=======
        // Of a family whose voids cut the wall, those voids, closed face sets standing at the middle of the opening as its
        // forms do; else the rectangle of its width and height.
        let voids = m.opening_voids_local(e);
        let (opening_at, shape) = if voids.is_empty() {
            let profile = w.rectangle(P2(t.width / 2.0, 0.0), P2(t.width, m.thickness(wl) + 20.0 + 2.0 * bow));
            (at, w.body(profile, 0.0, t.height, &[]))
        } else {
            let items: Vec<u64> = voids.iter().map(|v| w.faceset(v)).collect();
            let rep = w.add(format!("IFCSHAPEREPRESENTATION(#{},'Body','Tessellation',({}))", w.body, refs(&items)));
            (w.place(Some(at), (t.width / 2.0, 0.0, 0.0), None), w.add(format!("IFCPRODUCTDEFINITIONSHAPE($,$,(#{rep}))")))
        };
        let opening = w.add(format!("IFCOPENINGELEMENT({},$,'Opening',$,$,#{opening_at},#{shape},$,.OPENING.)", w.guid(OPENING, id)));
>>>>>>> bim-par-upstream-moved-s1b
        w.add(format!("IFCRELVOIDSELEMENT({},$,$,$,#{wall},#{opening})", w.guid(VOIDS, id)));
<<<<<<< HEAD
        let ent = opening_product(&mut w, m, id, e, o, &t, at, cw);
||||||| 445c3dcfb
        // The door or window itself: a 50 mm panel centred in the wall; of a family, its forms as a component's are,
        // closed face sets in their materials' colours, standing at the middle of the opening.
        let mut made_of: Vec<u64> = Vec::new();
        let (fill_at, shape) = match m.opening_local(e).filter(|_| o.family.is_some()) {
            Some((pieces, _)) => {
                let mut items = Vec::new();
                for piece in &pieces {
                    let set = w.faceset(&piece.tris);
                    if !piece.material.trim().is_empty() {
                        let (material, style) = w.material_style(m, piece.material.trim());
                        if let Some(style) = style {
                            w.add(format!("IFCSTYLEDITEM(#{set},(#{style}),$)"));
                        }
                        if !made_of.contains(&material) {
                            made_of.push(material);
                        }
                    }
                    items.push(set);
                }
                let rep = w.add(format!("IFCSHAPEREPRESENTATION(#{},'Body','Tessellation',({}))", w.body, refs(&items)));
                (w.place(Some(at), (t.width / 2.0, 0.0, 0.0), None), w.add(format!("IFCPRODUCTDEFINITIONSHAPE($,$,(#{rep}))")))
            }
            None => {
                let profile = w.rectangle(P2(t.width / 2.0, 0.0), P2(t.width, 50.0));
                (w.place(Some(at), (0.0, 0.0, 0.0), None), w.body(profile, 0.0, t.height, &[]))
            }
        };
        let (h, wd) = (real(t.height), real(t.width));
        // Named `Family:Type` as Revit names them; a project's own type, by its name.
        let label = o.family.as_ref().map_or_else(|| o.type_name.clone(), |f| format!("{f}:{}", o.type_name));
        let name = s(&label);
        // How it opens, as its family or its type says; a door that says nothing swings.
        let ent = if matches!(e, Element::Door(_)) {
            let operation = Operation::ifc_door(t.operation, o.flip_hand);
            w.add(format!(
                "IFCDOOR({},$,{name},$,{name},#{fill_at},#{shape},{},{h},{wd},.DOOR.,{operation},$)",
                w.guid(ELEMENT, id),
                s(&o.mark)
            ))
        } else {
            let partitioning = Operation::ifc_window_partitioning(t.operation);
            w.add(format!(
                "IFCWINDOW({},$,{name},$,{name},#{fill_at},#{shape},{},{h},{wd},.WINDOW.,{partitioning},$)",
                w.guid(ELEMENT, id),
                s(&o.mark)
            ))
        };
        // Its type object: after its PredefinedType, the operation (a door's) or partitioning (a window's) its type has, that
        // the occurrence's own sizes take precedence over the type's, and no user-defined operation.
        let (class, predefined, how) = if matches!(e, Element::Door(_)) {
            ("IFCDOORTYPE", ".DOOR.", Operation::ifc_door(t.operation, false))
        } else {
            ("IFCWINDOWTYPE", ".WINDOW.", Operation::ifc_window_partitioning(t.operation))
        };
        w.typed_with(class, "", predefined, &format!(",{how},.T.,$"), &label, ent);
=======
        // The door or window itself: a 50 mm panel centred in the wall; of a family, its forms as a component's are,
        // closed face sets in their materials' colours, standing at the middle of the opening.
        let mut made_of: Vec<u64> = Vec::new();
        let (fill_at, shape) = match m.opening_local(e) {
            Some((pieces, _)) => {
                let mut items = Vec::new();
                for piece in &pieces {
                    let set = w.faceset(&piece.tris);
                    if !piece.material.trim().is_empty() {
                        let (material, style) = w.material_style(m, piece.material.trim());
                        if let Some(style) = style {
                            w.add(format!("IFCSTYLEDITEM(#{set},(#{style}),$)"));
                        }
                        if !made_of.contains(&material) {
                            made_of.push(material);
                        }
                    }
                    items.push(set);
                }
                let rep = w.add(format!("IFCSHAPEREPRESENTATION(#{},'Body',{},({}))", w.body, w.meshed(), refs(&items)));
                (w.place(Some(at), (t.width / 2.0, 0.0, 0.0), None), w.add(format!("IFCPRODUCTDEFINITIONSHAPE($,$,(#{rep}))")))
            }
            None => {
                let profile = w.rectangle(P2(t.width / 2.0, 0.0), P2(t.width, 50.0));
                (w.place(Some(at), (0.0, 0.0, 0.0), None), w.body(profile, 0.0, t.height, &[]))
            }
        };
        let (h, wd) = (real(t.height), real(t.width));
        // Named `Family:Type` as Revit names them; a project's own type, by its name.
        let label = o.family.as_ref().map_or_else(|| o.type_name.clone(), |f| format!("{f}:{}", o.type_name));
        let name = s(&label);
        let user_operation = t.operation.and_then(Operation::ifc_door_user).map_or_else(|| "$".into(), s);
        // How it opens, as its family or its type says; a door that says nothing swings.
        let ent = if matches!(e, Element::Door(_)) {
            let operation = Operation::ifc_door(t.operation, o.flip_hand);
            w.add(format!(
                "IFCDOOR({},$,{name},$,{name},#{fill_at},#{shape},{},{h},{wd},.DOOR.,{operation},{user_operation})",
                w.guid(ELEMENT, id),
                s(&o.mark)
            ))
        } else {
            let partitioning = Operation::ifc_window_partitioning(t.operation);
            w.add(format!(
                "IFCWINDOW({},$,{name},$,{name},#{fill_at},#{shape},{},{h},{wd},.WINDOW.,{partitioning},$)",
                w.guid(ELEMENT, id),
                s(&o.mark)
            ))
        };
        // Its type object: after its PredefinedType, the operation (a door's) or partitioning (a window's) its type has, that
        // the occurrence's own sizes take precedence over the type's, and the custom operation where IFC has no enum.
        let (class, predefined, how) = if matches!(e, Element::Door(_)) {
            ("IFCDOORTYPE", ".DOOR.", Operation::ifc_door(t.operation, false))
        } else {
            ("IFCWINDOWTYPE", ".WINDOW.", Operation::ifc_window_partitioning(t.operation))
        };
        let user_operation = if matches!(e, Element::Door(_)) { user_operation } else { "$".into() };
        w.typed_with(class, "", predefined, &format!(",{how},.T.,{user_operation}"), &label, ent);
>>>>>>> bim-par-upstream-moved-s1b
        w.add(format!("IFCRELFILLSELEMENT({},$,$,$,#{opening},#{ent})", w.guid(FILLS, id)));
<<<<<<< HEAD
||||||| 445c3dcfb
        let qto = if matches!(e, Element::Door(_)) { "Qto_DoorBaseQuantities" } else { "Qto_WindowBaseQuantities" };
        let values = [
            ("Width", "LENGTH", t.width),
            ("Height", "LENGTH", t.height),
            ("Perimeter", "LENGTH", 2.0 * (t.width + t.height)),
            ("Area", "AREA", t.width * t.height / 1e6),
        ];
        w.quantities(ent, qto, &values, id);
        // What a family's door or window is made of: its material, or the set of them.
        let relating = match made_of.as_slice() {
            [] => None,
            [one] => Some(*one),
            many => {
                let parts: Vec<u64> = many.iter().map(|x| w.add(format!("IFCMATERIALCONSTITUENT($,$,#{x},$,$)"))).collect();
                Some(w.add(format!("IFCMATERIALCONSTITUENTSET({},$,({}))", s(&o.type_name), refs(&parts))))
            }
        };
        if let Some(r) = relating {
            w.add(format!("IFCRELASSOCIATESMATERIAL({},$,$,$,(#{ent}),#{r})", w.guid(COMPONENT_MATERIALS, id)));
        }
=======
        let qto = if matches!(e, Element::Door(_)) { "Qto_DoorBaseQuantities" } else { "Qto_WindowBaseQuantities" };
        let values = [
            ("Width", "LENGTH", t.width),
            ("Height", "LENGTH", t.height),
            ("Perimeter", "LENGTH", 2.0 * (t.width + t.height)),
            ("Area", "AREA", t.width * t.height / 1e6),
        ];
        w.quantities(ent, qto, &values, id);
        // What a family's door or window is made of: its material, or the set of them.
        let relating = match made_of.as_slice() {
            [] => None,
            [one] => Some(*one),
            many => Some(w.made_of(&s(&o.type_name), many)),
        };
        if let Some(r) = relating {
            w.add(format!("IFCRELASSOCIATESMATERIAL({},$,$,$,(#{ent}),#{r})", w.guid(COMPONENT_MATERIALS, id)));
        }
>>>>>>> bim-par-upstream-moved-s1b
        contained.entry(wl.level).or_default().push(ent);
        products.insert(id, ent);
    }
    // A wall opening (Revit's Wall Opening), and a curtain wall embedded in a basic wall, void the wall they cut: an
    // IfcOpeningElement each, filled by nothing (the curtain wall is its own product beside it).
    for (&id, e) in &m.elements {
        let cuts: Vec<(Id, (f64, f64), (f64, f64))> = match e {
            Element::WallOpening(o) => {
                let (Some(wl), Some(host)) = (m.wall(o.host), m.elements.id(o.host)) else { continue };
                let (along, up) = o.cut(m, wl);
                vec![(host, along, up)]
            }
            Element::Wall(cw) if crate::curtain::curtain_of(m, cw).is_some_and(|c| c.embed) => m
                .elements
                .iter()
                .filter_map(|(&h, he)| match he {
                    Element::Wall(hw) => crate::curtain::embeds(m, cw, hw).map(|(along, up)| (h, along, up)),
                    _ => None,
                })
                .collect(),
            _ => continue,
        };
        for (host, (s0, s1), (z0, z1)) in cuts {
            let (Some(wl), Some(&(wall, wall_at))) = (m.wall(host), placed.get(&host)) else { continue };
            let axis = Axis::of(wl);
            let (cw, ch) = (s1 - s0, z1 - z0);
            let mid = (s0 + s1) / 2.0;
            let (u, way) = (axis.tangent(0.0), axis.tangent(mid));
            let jamb = axis.at(mid, walls::centre(m, wl)) - way * (cw / 2.0) - wl.start;
            let at = w.place(Some(wall_at), (jamb.dot(u), jamb.dot(u.perp()), z0 - m.own_base(wl)), Some(P2(way.dot(u), way.dot(u.perp()))));
            let bow = axis.radius().map_or(0.0, |r| {
                let inner = r - m.thickness(wl) / 2.0 - walls::centre(m, wl).abs();
                if inner > cw / 2.0 { inner - (inner * inner - cw * cw / 4.0).sqrt() } else { cw }
            });
            let profile = w.rectangle(P2(cw / 2.0, 0.0), P2(cw, m.thickness(wl) + 20.0 + 2.0 * bow));
            let shape = w.body(profile, 0.0, ch, &[]);
            let key = mix(id) ^ mix(host);
            let opening = w.add(format!("IFCOPENINGELEMENT({},$,'Opening',$,$,#{at},#{shape},$,.OPENING.)", w.guid(OPENING, key)));
            w.add(format!("IFCRELVOIDSELEMENT({},$,$,$,#{wall},#{opening})", w.guid(VOIDS, key)));
        }
    }
    // Compound types' layers: a layer set for each type used, each layer's material once, with its
    // colour for viewers to shade it in; for each wall type and line its walls stand on, the set's
    // use, from their exterior faces in.
    let layer_set = |w: &mut Step, name: &str, layers: &[Layer]| -> u64 {
        let mut ids = Vec::new();
        for l in layers {
            let material = match l.material.trim() {
                "" => "$".to_string(),
                named => format!("#{}", w.material(m, named)),
            };
            let category = match l.function {
                Function::Structure => "'LoadBearing'",
                Function::Thermal => "'Insulation'",
                Function::Finish | Function::Finish2 => "'Finish'",
                Function::Substrate => "'Substrate'",
                Function::Membrane => "'Membrane'",
            };
            // The variable layer (MOD-16) says so in its description: IFC has no word of its own for a layer that tapers.
            let description = if l.variable { "'Variable'" } else { "$" };
            ids.push(w.add(format!("IFCMATERIALLAYER({material},{},$,$,{description},{category},$)", real(l.thickness))));
        }
        w.add(format!("IFCMATERIALLAYERSET(({}),{},$)", refs(&ids), s(name)))
    };
    let mut sets: BTreeMap<&str, u64> = BTreeMap::new();
    let used: std::collections::BTreeSet<&str> = placed.keys().filter_map(|id| m.wall(*id)).map(|wl| wl.type_name.as_str()).collect();
    for (name, t) in m.types.wall.iter().filter(|(name, t)| !t.layers.is_empty() && used.contains(name.as_str())) {
        sets.insert(name, layer_set(&mut w, name, &t.layers));
    }
    // A compound floor's set, from its top down, for each type and how high its top is over its
    // level; a roof's or a ceiling's set as it is.
    let mut slab_uses: BTreeMap<(&str, &str, String), Vec<u64>> = BTreeMap::new();
    for (&id, &(ent, ..)) in &hosts {
        let (cat, name, offset) = match m.elements.get(id) {
            Some(Element::Floor(f)) => (
                "floor",
                f.type_name.as_str(),
                real(m.floor_top(f).at(f.boundary.first().copied().unwrap_or_default()) - m.elevation(f.level)),
            ),
            Some(Element::Roof(r)) => ("roof", r.type_name.as_str(), String::new()),
            Some(Element::Ceiling(c)) => ("ceiling", c.type_name.as_str(), String::new()),
            _ => continue,
        };
        if !m.type_layers(cat, name).is_empty() {
            slab_uses.entry((cat, name, offset)).or_default().push(ent);
        }
    }
    let mut slab_sets: BTreeMap<(&str, &str), u64> = BTreeMap::new();
    for (k, ((cat, name, offset), ents)) in slab_uses.into_iter().enumerate() {
        let set = match slab_sets.get(&(cat, name)) {
            Some(set) => *set,
            None => {
                let set = layer_set(&mut w, name, m.type_layers(cat, name));
                slab_sets.insert((cat, name), set);
                set
            }
        };
        let relating = if cat == "floor" { w.add(format!("IFCMATERIALLAYERSETUSAGE(#{set},.AXIS3.,.NEGATIVE.,{offset},$)")) } else { set };
        w.add(format!("IFCRELASSOCIATESMATERIAL({},$,$,$,({}),#{relating})", w.guid(SLAB_MATERIALS, k as u64), refs(&ents)));
    }
    let mut uses: BTreeMap<(&str, String), Vec<u64>> = BTreeMap::new();
    for (id, (ent, _)) in &placed {
        if let Some(wl) = m.wall(*id).filter(|wl| sets.contains_key(wl.type_name.as_str())) {
            uses.entry((wl.type_name.as_str(), real(walls::faces(m, wl).0))).or_default().push(*ent);
        }
    }
    for (k, ((name, offset), ents)) in uses.into_iter().enumerate() {
        let Some(set) = sets.get(name) else { continue };
        let usage = w.add(format!("IFCMATERIALLAYERSETUSAGE(#{set},.AXIS2.,.NEGATIVE.,{offset},$)"));
        w.add(format!("IFCRELASSOCIATESMATERIAL({},$,$,$,({}),#{usage})", w.guid(MATERIALS, k as u64), refs(&ents)));
    }
    // A system is an IfcSystem its runs are assigned to; its GlobalIds follow its name, so they stay when another is added.
    for (name, members) in &systems {
        let key = key_of(name);
        let system = w.add(format!("IFCSYSTEM({},$,{},$,$)", w.guid(SYSTEMS, key), s(name)));
        w.add(format!("IFCRELASSIGNSTOGROUP({},$,$,$,({}),$,#{system})", w.guid(SYSTEM_MEMBERS, key), refs(members)));
    }
    // A distribution system is an IfcDistributionSystem, electrical, its boards assigned to it and the building it serves.
    let mut distribution_entity: BTreeMap<&str, u64> = BTreeMap::new();
    for (name, members) in &distribution {
        let key = name.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
        let system = w.add(format!("IFCDISTRIBUTIONSYSTEM({},$,{},$,$,$,.ELECTRICAL.)", w.guid(DISTRIBUTION, key), s(name)));
        distribution_entity.insert(name, system);
        w.add(format!("IFCRELASSIGNSTOGROUP({},$,$,$,({}),$,#{system})", w.guid(DISTRIBUTION_MEMBERS, key), refs(members)));
        w.add(format!("IFCRELSERVICESBUILDINGS({},$,$,$,#{system},(#{building}))", w.guid(DISTRIBUTION_SERVES, key)));
    }
    // A circuit is an IfcDistributionCircuit in the system of its board: its devices assigned to it with its breaker (an
    // IfcProtectiveDevice, which has no place of its own), and the rest of what it holds in a property set of BIMCraft's.
    for (&id, e) in m.elements.iter() {
        let Element::Circuit(c) = e else { continue };
        let Some(board) = m.elements.id(c.panel) else { continue };
        let name = if c.name.trim().is_empty() { format!("Circuit {}", c.number) } else { c.name.clone() };
        let circuit = w.add(format!("IFCDISTRIBUTIONCIRCUIT({},$,{},$,$,$,.ELECTRICAL.)", w.guid(ELEMENT, id), s(&name)));
        let breaker = w.add(format!(
            "IFCPROTECTIVEDEVICE({},$,{},$,$,$,$,$,.CIRCUITBREAKER.)",
            w.guid(BREAKER, id),
            s(&format!("Breaker {}", c.number))
        ));
        let device = [
            w.add(format!("IFCPROPERTYSINGLEVALUE('NumberOfPoles',$,IFCINTEGER({}),$)", c.poles)),
            w.add(format!("IFCPROPERTYSINGLEVALUE('RatedCurrent',$,IFCELECTRICCURRENTMEASURE({}),$)", real(c.rating_a))),
        ];
        w.define(breaker, "Pset_ElectricalDeviceCommon", &device, (BREAKER_PROPERTIES, BREAKER_DEFINES), id);
        let mut members: Vec<u64> = c.devices.iter().filter_map(|g| products.get(&m.elements.id(*g)?).copied()).collect();
        members.push(breaker);
        w.add(format!("IFCRELASSIGNSTOGROUP({},$,$,$,({}),$,#{circuit})", w.guid(CIRCUIT_MEMBERS, id), refs(&members)));
        let system = match m.elements.get(board) {
            Some(Element::Component(b)) => {
                b.panel.as_ref().and_then(|p| p.distribution.as_deref()).and_then(|d| distribution_entity.get(d))
            }
            _ => None,
        };
        if let Some(system) = system {
            w.add(format!("IFCRELAGGREGATES({},$,$,$,#{system},(#{circuit}))", w.guid(CIRCUIT_PARTS, id)));
        }
        let mut props = vec![
            w.add(format!("IFCPROPERTYSINGLEVALUE('Number',$,IFCINTEGER({}),$)", c.number)),
            w.add(format!("IFCPROPERTYSINGLEVALUE('Rating',$,IFCELECTRICCURRENTMEASURE({}),$)", real(c.rating_a))),
            w.add(format!("IFCPROPERTYSINGLEVALUE('Poles',$,IFCINTEGER({}),$)", c.poles)),
            w.add(format!("IFCPROPERTYSINGLEVALUE('DemandFactor',$,IFCREAL({}),$)", real(c.demand_factor))),
            w.text_property("Panel", Some("The GlobalId of the board it is on"), &compress(c.panel.as_u128())),
        ];
        if let Some(v) = &c.voltage {
            props.push(w.text_property("Voltage", None, v));
        }
        if !c.classification.is_empty() {
            props.push(w.text_property("Classification", None, &c.classification));
        }
        if let Some(wires) = c.wires.as_ref().and_then(|x| serde_json::to_string(x).ok()) {
            props.push(w.text_property("Wires", Some("JSON: the section of each conductor, mm², in a wire type of the project"), &wires));
        }
        w.define(circuit, CIRCUIT_SET, &props, (CIRCUIT_PROPERTIES, CIRCUIT_DEFINES), id);
    }
    for (level, (storey, _)) in &storeys {
        if let Some(items) = contained.get(level) {
            w.add(format!(
                "IFCRELCONTAINEDINSPATIALSTRUCTURE({},$,$,$,({}),#{storey})",
                w.guid(CONTAINS, m.elements.id(*level).unwrap_or_default()),
                refs(items)
            ));
        }
        if let Some(items) = spaces.get(level) {
            w.add(format!(
                "IFCRELAGGREGATES({},$,$,$,#{storey},({}))",
                w.guid(SPACES, m.elements.id(*level).unwrap_or_default()),
                refs(items)
            ));
        }
    }
    // Each element's values of the project's parameters: in the set its parameter names for its category, else a property set
    // of its own, `Project Parameters`; lengths in the file's millimetres. A classification's codes go as references, below.
    let mut classified: BTreeMap<(&str, &str), Vec<u64>> = BTreeMap::new();
    for (&id, &ent) in &products {
        let Some(e) = m.elements.get(id) else { continue };
        let Some(params) = e.params() else { continue };
        let mut sets: BTreeMap<&str, Vec<u64>> = BTreeMap::new();
        // A type parameter goes out on each element of the type: IFC has it where a reader of the element looks.
        let of_type = m.parameters.iter().filter(|(_, p)| p.scope == crate::model::Scope::Type).filter_map(|(n, p)| {
            let mine = p.categories.iter().any(|c| c == e.category());
            Some((n, mine.then(|| crate::parameters::value_of(m, e, n, p)).flatten()?))
        });
        for (name, v) in params.iter().chain(of_type) {
            // The project's parameters for its category: a component's family's values are its family's.
            let Some(p) = m.parameters.get(name).filter(|p| p.categories.iter().any(|c| c == e.category())) else { continue };
            if p.classification.is_some() {
                if let Some(code) = v.as_str().filter(|c| !c.trim().is_empty()) {
                    classified.entry((name.as_str(), code)).or_default().push(ent);
                }
                continue;
            }
            let set = p.sets.get(e.category()).map_or(PARAMETERS, String::as_str);
            // A typed stair's `Reference` is its type's, written with it.
            let typed = matches!(e, Element::Stair(st) if !st.type_name.is_empty());
            if own_property(set, name) || (typed && set == "Pset_StairCommon" && name == "Reference") {
                continue;
            }
            let value = match (p.kind, v, v.as_f64()) {
                (ParameterKind::Text, Value::String(t), _) => format!("IFCTEXT({})", s(t)),
                (ParameterKind::Number, _, Some(x)) => format!("IFCREAL({})", real(x)),
                (ParameterKind::Length, _, Some(x)) => format!("IFCLENGTHMEASURE({})", real(x)),
                (ParameterKind::Integer, _, Some(x)) => format!("IFCINTEGER({})", x as i64),
                (ParameterKind::Area, _, Some(x)) => format!("IFCAREAMEASURE({})", real(x)),
                (ParameterKind::Volume, _, Some(x)) => format!("IFCVOLUMEMEASURE({})", real(x)),
                (ParameterKind::Angle, _, Some(x)) => format!("IFCPLANEANGLEMEASURE({})", real(x.to_radians())),
                (ParameterKind::YesNo, Value::Bool(b), _) => format!("IFCBOOLEAN({})", if *b { ".T." } else { ".F." }),
                _ => continue,
            };
            sets.entry(set).or_default().push(w.add(format!("IFCPROPERTYSINGLEVALUE({},$,{value},$)", s(name))));
        }
        let common = common_pset(e);
        for (set, props) in sets {
            if set == PARAMETERS {
                w.define(ent, PARAMETERS, &props, (PROPERTIES, DEFINES), id);
            } else if let Some(c) = common.filter(|c| *c == set) {
                // The element's `Pset_*Common` is written once, with what the export says in it.
                w.common.entry(id).or_insert((ent, c, Vec::new())).2.extend(props);
            } else {
                w.sets.entry((ent, set.to_string())).or_insert((id, Vec::new())).1.extend(props);
            }
        }
    }
    // Each classification system the project's parameters hold codes of, an `IfcClassification`; each code in it a reference,
    // associated with the elements holding it.
    for ((name, code), ents) in &classified {
        let Some(c) = m.parameters.get(*name).and_then(|p| p.classification.as_ref()) else { continue };
        let system = w.classification(&c.system, c.edition.as_deref());
        let reference = w.add(format!("IFCCLASSIFICATIONREFERENCE($,{},$,#{system},$,$)", s(code)));
        let key = key_of(&format!("{name}\u{0}{code}"));
        w.add(format!("IFCRELASSOCIATESCLASSIFICATION({},$,$,$,({}),#{reference})", w.guid(CLASSIFIED, key), refs(ents)));
    }
    // A placed device's connector (the power one, else the first electrical one; a pipe's waits for IFC's ports): `Pset_ElectricalDeviceCommon`, with the poles, and for a power
    // connector the power factor and the voltage (IFC4's types: a ratio, and a bounded value with its set point), and `BIMCraft_Connector` with what IFC has no property for.
    for (&id, &ent) in &products {
        let Some(Element::Component(cp)) = m.elements.get(id) else { continue };
        let Some(connectors) = m.families.get(&cp.family).and_then(|f| f.connector_values(&cp.type_name, &cp.params).ok()) else {
            continue;
        };
        let Some(c) = connectors.iter().find(|c| c.kind == ConnectorKind::Power).or(connectors.iter().find(|c| c.kind.electrical())) else {
            continue;
        };
        let power = c.kind == ConnectorKind::Power;
        let mut device = vec![w.add(format!("IFCPROPERTYSINGLEVALUE('NumberOfPoles',$,IFCINTEGER({}),$)", c.poles))];
        if power {
            device.push(w.add(format!("IFCPROPERTYSINGLEVALUE('PowerFactor',$,IFCNORMALISEDRATIOMEASURE({}),$)", real(c.power_factor))));
            device.push(w.add(format!("IFCPROPERTYBOUNDEDVALUE('RatedVoltage',$,$,$,$,IFCELECTRICVOLTAGEMEASURE({}))", real(c.voltage))));
        }
        w.define(ent, DEVICE_SET, &device, (DEVICE, DEVICE_DEFINES), id);
        let system = serde_json::to_value(c.system).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default();
        let mut own = vec![w.text_property("System", None, &system)];
        if !c.classification.is_empty() {
            own.push(w.text_property("Classification", None, &c.classification));
        }
        if power {
            own.push(w.add(format!("IFCPROPERTYSINGLEVALUE('LoadVA',$,IFCREAL({}),$)", real(c.load_va))));
            for (k, va) in c.load_va_by_phase.iter().enumerate() {
                own.push(w.add(format!("IFCPROPERTYSINGLEVALUE('LoadVAPhase{}',$,IFCREAL({}),$)", k + 1, real(*va))));
            }
        }
        w.define(ent, CONNECTOR_SET, &own, (CONNECTOR, CONNECTOR_DEFINES), id);
    }
    // A wall says whether it is external, `IsExternal` in its `Pset_WallCommon`, by its type's Function as Revit's export
    // does: an Interior or a Core-shaft wall is not, the others are.
    for (&id, &ent) in &products {
        // A curtain wall says so in its `Pset_CurtainWallCommon`, and its panels and mullions as their wall does, in their
        // `Pset_PlateCommon` and `Pset_MemberCommon`.
        let Some(e) = m.elements.get(id) else { continue };
        let wl = match e {
            Element::Wall(wl) => Some(wl),
            _ => crate::curtain::host_of(e).and_then(|h| m.wall(h)),
        };
        let (Some(wl), Some(pset)) = (wl, common_pset(m, e)) else { continue };
        let Some(t) = m.types.wall.get(&wl.type_name) else { continue };
        let external = !matches!(t.function, crate::model::WallFunction::Interior | crate::model::WallFunction::CoreShaft);
        let p = w.add(format!("IFCPROPERTYSINGLEVALUE('IsExternal',$,IFCBOOLEAN({}),$)", if external { ".T." } else { ".F." }));
        w.common.entry(id).or_insert((ent, pset, Vec::new())).2.push(p);
    }
    // A phased project's elements say what the work does to them, as IFC's `Status` (PEnum_ElementStatus) in their `Pset_*Common`: taken down in
    // any phase, DEMOLISH (TEMPORARY when made in that phase too); made in the first phase, EXISTING; else NEW. A door or a
    // window with no phase of its own follows its wall. A project with no phases says nothing: all of it is new work.
    if phasing::any(m) {
        for (&id, &ent) in &products {
            let Some(e) = m.elements.get(id) else { continue };
            let Some(pset) = common_pset(m, e) else { continue };
            let Some(status) = ifc_status(m, e) else { continue };
            let p = w.add(format!("IFCPROPERTYENUMERATEDVALUE('Status',$,(IFCLABEL('{status}')),$)"));
            w.common.entry(id).or_insert((ent, pset, Vec::new())).2.push(p);
        }
    }
    // Each type's identity data: its Type Mark as `Reference` and its Fire Rating as `FireRating` in its `Pset_*Common` where IFC
    // has them; its manufacturer and model in `Pset_ManufacturerTypeInformation`; the rest in `BIMCraft_TypeData`. They are the
    // type's, so they go on the type object (IFC4's `HasPropertySets`, as Revit's exporter does) once for all its occurrences;
    // an element with no type object holds them itself.
    let type_of: BTreeMap<u64, TypeKey> = w.typed.iter().flat_map(|(k, b)| b.occurrences.iter().map(move |o| (*o, k.clone()))).collect();
    let mut written: BTreeSet<&TypeKey> = BTreeSet::new();
    let type_ids = w.type_ids();
    for (&id, &ent) in &products {
        let Some(e) = m.elements.get(id) else { continue };
        let Some(identity) = m.type_identity(e).filter(|i| !i.is_empty()) else { continue };
        let own_type = type_of.get(&ent);
        if own_type.is_some_and(|k| !written.insert(k)) {
            continue;
        }
        let common = common_pset(m, e);
        let mut common_props = Vec::new();
        let mut rest = Vec::new();
        if !identity.type_mark.is_empty() {
            let p = w.typed_text_property("Reference", "IFCIDENTIFIER", &identity.type_mark);
            if common.is_some() { common_props.push(p) } else { rest.push(p) }
        }
        if !identity.fire_rating.is_empty() {
            let p = w.typed_text_property("FireRating", "IFCLABEL", &identity.fire_rating);
            if common.is_some_and(has_fire_rating) { common_props.push(p) } else { rest.push(p) }
        }
        let maker: Vec<u64> = [("Manufacturer", &identity.manufacturer), ("ModelLabel", &identity.model)]
            .into_iter()
            .filter(|(_, v)| !v.is_empty())
            .map(|(k, v)| w.typed_text_property(k, "IFCLABEL", v))
            .collect();
        for (k, v) in [
            ("Description", &identity.description),
            ("Keynote", &identity.keynote),
            ("AssemblyCode", &identity.assembly_code),
            ("URL", &identity.url),
            ("TypeComments", &identity.type_comments),
        ] {
            if !v.is_empty() {
                rest.push(w.typed_text_property(k, "IFCTEXT", v));
            }
        }
        if let Some(cost) = identity.cost {
            rest.push(w.add(format!("IFCPROPERTYSINGLEVALUE('Cost',$,IFCMONETARYMEASURE({}),$)", real(cost))));
        }
        let sets = [
            (common.unwrap_or_default(), common_props, (COMMON, COMMON_DEFINES)),
            (MAKER_SET, maker, (MAKER, MAKER_DEFINES)),
            (TYPE_DATA_SET, rest, (TYPE_DATA, TYPE_DATA_DEFINES)),
        ];
        for (index, (name, props, roles)) in sets.into_iter().enumerate() {
            if props.is_empty() {
                continue;
            }
            match own_type {
                Some(k) => {
                    let set = w.property_set(name, &props, roles.0, type_ids.get(k).copied().unwrap_or_default());
                    if let Some(build) = w.typed.get_mut(k) {
                        build.sets.push(set);
                    }
                }
                // What an occurrence holds in its common set is one set, with what else it says.
                None if index == 0 => w.common.entry(id).or_insert((ent, name, Vec::new())).2.extend(props),
                None => w.define(ent, name, &props, roles, id),
            }
        }
    }
    for (id, (ent, pset, props)) in std::mem::take(&mut w.common) {
        w.define(ent, pset, &props, (COMMON, COMMON_DEFINES), id);
    }
    // The project parameters' values in sets of other programs': a set of each name an element.
    for ((ent, set), (id, props)) in std::mem::take(&mut w.sets) {
        let role = key_of(&set) | 1 << 63;
        w.define(ent, &set, &props, (role, role ^ 1), id);
    }
    w.write_types(m);
    w.write_classifications();
    // Each element's phase and design option, in a property set of its own. The first phase is no value in a
    // model; here an element holding another value names it as its `Phase Created` (said to be implied), for
    // another tool to read. A door or a window holds only what it says: one with no phase follows its wall.
    for (&id, &ent) in &products {
        let Some(e) = m.elements.get(id) else { continue };
        let Some(params) = e.params() else { continue };
        let held = |key: &str| params.get(key).and_then(Value::as_str);
        let [created, demolished, option] = [phasing::CREATED, phasing::DEMOLISHED, phasing::OPTION].map(held);
        if created.is_none() && demolished.is_none() && option.is_none() {
            continue;
        }
        let follows = matches!(e, Element::Door(_) | Element::Window(_));
        let first = m.phases.first().map(String::as_str).filter(|_| !follows);
        let props: Vec<u64> = [
            (phasing::CREATED, created.or(first), created.is_none().then_some(IMPLIED)),
            (phasing::DEMOLISHED, demolished, None),
            (phasing::OPTION, option, None),
        ]
        .into_iter()
        .filter_map(|(name, value, note)| Some(w.text_property(name, note, value?)))
        .collect();
        w.define(ent, PHASING, &props, (PHASED, PHASED_DEFINES), id);
    }
    // The project's phases, in order, when it uses any of it, with the phase filters, overrides and design option
    // sets that differ from what a project read from IFC starts with, as the JSON a project file holds them in. The
    // phases and filters a project in another language starts with are nothing it uses.
    // ponytail: JSON inside an IfcText, which only BIMCraft reads; IfcComplexProperty records if another tool needs them.
    let changed = [
        (ui_msg!("Phase Filters"), !phasing::is_default_filters(&m.phase_filters), serde_json::to_string(&m.phase_filters)),
        ("Phase Overrides", !phasing::is_default_overrides(&m.phase_overrides), serde_json::to_string(&m.phase_overrides)),
        ("Design Option Sets", !m.option_sets.is_empty(), serde_json::to_string(&m.option_sets)),
    ];
    let own = (phasing::phases(m.language), phasing::filters(m.language));
    let used = phasing::any(m)
        || m.phases != own.0
        || m.phase_filters != own.1
        || !phasing::is_default_overrides(&m.phase_overrides)
        || !m.option_sets.is_empty();
    if used {
        let phases: Vec<String> = m.phases.iter().map(|p| format!("IFCTEXT({})", s(p))).collect();
        let mut props = vec![w.add(format!("IFCPROPERTYLISTVALUE('Phases',$,({}),$)", phases.join(",")))];
        for (name, _, json) in changed.into_iter().filter(|(_, changed, _)| *changed) {
            if let Ok(json) = json {
                props.push(w.text_property(name, None, &json));
            }
        }
        w.define(project, PHASING, &props, (PHASED, PHASED_DEFINES), 0);
    }

<<<<<<< HEAD
    // The browser has no system clock in Rust's std (it would panic there): the file's date is left at the epoch.
    #[cfg(not(target_arch = "wasm32"))]
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    #[cfg(target_arch = "wasm32")]
    let now = 0u64;
||||||| 445c3dcfb
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
=======
    // The components standing in each room, referenced in its space (IFC4's "also in"), after everything else, so the rest
    // of the file is as it was without them.
    if reference_rooms {
        for (room, items) in in_rooms {
            if let Some(space) = products.get(&room) {
                w.add(format!("IFCRELREFERENCEDINSPATIALSTRUCTURE({},$,$,$,({}),#{space})", w.guid(REFERENCED, room), refs(&items)));
            }
        }
    }

>>>>>>> bim-par-upstream-moved-s1b
    let app = s(&format!("BIMCraft {}", env!("CARGO_PKG_VERSION")));
    format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('ViewDefinition [{}]'),'2;1');\n\
         FILE_NAME({},'{}',(''),(''),{app},{app},'');\nFILE_SCHEMA(('{}'));\nENDSEC;\nDATA;\n{}ENDSEC;\nEND-ISO-10303-21;\n",
        schema.view(),
        s(&format!("{}.ifc", m.name)),
        utc(now),
        schema.name(),
        w.out
    )
}

#[cfg(test)]
#[path = "ifc_tests.rs"]
mod tests;
