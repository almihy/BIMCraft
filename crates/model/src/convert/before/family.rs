//! Our families' shape and builder of formats 18 to 33, kept to read them by. Never changed.
//!
//! What a file of those formats says of a family, and what BIMCraft built of it: what a conversion compares its result with
//! ([`super::super::family`]), and what the reader of Revit's families still writes in.

use bimcraft_i18n::{msg, ui_msg};

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{cutting, shapes};
use crate::csg;
use crate::geom::P2;
use crate::geom::v3::{P3, add, cross, mul};
use crate::model::{MAX_COORD, MAX_TEXT};

pub(crate) use super::parametric::{
    Axis, Catalog, CatalogColumn, Dimension, DimensionKind, Editable, MAX_DIMENSION_REFERENCES, MAX_DIMENSIONS, MAX_NESTED, MAX_NESTING,
    MAX_REFERENCES, Nested, Reference, TypeCheck, ref_key,
};

/// What a family is: how IFC names its components; a door or a window is hosted in a wall, which
/// its `Width` and `Height` open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Category {
    #[default]
    Furniture,
    Casework,
    /// A sanitary fixture: a basin, a WC, a sink, a shower.
    Plumbing,
    /// A floor drain.
    Drain,
    /// An elbow, a tee: what joins pipes, a component with a connector at each end.
    PipeFitting,
    /// A valve, a cleanout.
    PipeAccessory,
    /// A distribution board.
    Equipment,
    /// A power outlet (tomada).
    Outlet,
    /// A light switch (interruptor).
    Switch,
    /// A lightning air terminal (captor).
    AirTerminal,
    /// An earthing electrode (haste de aterramento).
    Earthing,
    /// An earthing inspection box (caixa de inspeção).
    InspectionBox,
    Lighting,
    Generic,
    /// A data outlet (ponto de dados).
    DataOutlet,
    /// A voice outlet (ponto de voz).
    VoiceOutlet,
    /// A patch panel.
    PatchPanel,
    /// A rack.
    Rack,
    Door,
    Window,
    /// A tree, a shrub, a hedge: Revit's Planting.
    Planting,
    /// A bike rack, a bench, play equipment: Revit's Site (components).
    #[serde(rename = "sitecomponent")]
    SiteComponent,
    /// A parking space (a bay): Revit's Parking.
    Parking,
}

impl Category {
    /// Whether a family of it stands in a wall: a door's or a window's, drawn in the opening's own axes (x along
    /// the wall from the opening's middle, y across it toward the wall's left, z up from its sill).
    pub fn hosted(self) -> bool {
        matches!(self, Category::Door | Category::Window)
    }
}

/// What a hosted family reads of its wall: the thickness, mm, in formulas.
pub(crate) const WALL: &str = "Wall Thickness";
/// A wall as thick as this is assumed where a hosted family is built without one: 200 mm.
pub(crate) const DEFAULT_WALL: f64 = 200.0;
/// The parameters that open a hosted family's wall: its width and its height, and the height of its sill.
pub(crate) const WIDTH: &str = msg!("Width");
pub(crate) const HEIGHT: &str = msg!("Height");
pub(crate) const SILL: &str = ui_msg!("Sill Height");

/// What a parameter holds. `text` is a string a schedule shows and no formula reads (Revit's Text parameter).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Kind {
    #[default]
    Length,
    Number,
    Angle,
    YesNo,
    Material,
    Text,
}

/// A parameter: a type's (each type its own value) or, `instance`, each component's.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Parameter {
    pub name: String,
    #[serde(default)]
    pub kind: Kind,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub instance: bool,
    /// Where no type or component sets it: a number (yes/no, true or false), a material's name, or a text's words.
    #[serde(default)]
    pub value: Value,
    /// Computed from the others, as Revit's formulas are.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub formula: Option<String>,
    /// The unit a `number` is shown in (`m²`, `W`, `%`): said beside it, never converted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    /// Revit's parameter group (`Dimensions`, `Construction`, `Identity Data`): Properties and Type Properties list it under it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
}

fn yes() -> bool {
    true
}

fn is_yes(b: &bool) -> bool {
    *b
}

/// Revit's Visibility Settings of a family's form (Family Element Visibility Settings: Plan/RCP, Front/Back, Left/Right, When
/// cut in Plan/RCP, Coarse/Medium/Fine): the detail levels a view draws it at, and whether a plan (or a ceiling plan), a view
/// along the family's y (its front or back) and a view along its x (its left or right) draw it. Each is true unless it says
/// otherwise.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Show {
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub coarse: bool,
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub medium: bool,
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub fine: bool,
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub plan: bool,
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub front: bool,
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub side: bool,
    /// Revit's Top/Bottom: a plan draws it seen from above, wholly below its cut plane.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub plan_top: bool,
    /// Revit's Plan/RCP when cut: a plan draws it where its cut plane passes through it.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub plan_cut: bool,
}

impl Default for Show {
    fn default() -> Show {
        Show { coarse: true, medium: true, fine: true, plan: true, front: true, side: true, plan_top: true, plan_cut: true }
    }
}

impl Show {
    /// What both say draws: a nested part's settings over those of a form of the family it is of.
    pub fn and(self, o: Show) -> Show {
        Show {
            coarse: self.coarse && o.coarse,
            medium: self.medium && o.medium,
            fine: self.fine && o.fine,
            plan: self.plan && o.plan,
            front: self.front && o.front,
            side: self.side && o.side,
            plan_top: self.plan_top && o.plan_top,
            plan_cut: self.plan_cut && o.plan_cut,
        }
    }

    /// Whether a view at detail level `d` draws it.
    pub fn at(&self, d: crate::graphics::Detail) -> bool {
        use crate::graphics::Detail;
        match d {
            Detail::Coarse => self.coarse,
            Detail::Medium => self.medium,
            Detail::Fine => self.fine,
        }
    }
}

/// The detail levels a symbol is drawn at (Revit's Visibility Settings of a symbolic line), each true unless it says.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Levels {
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub coarse: bool,
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub medium: bool,
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub fine: bool,
}

impl Default for Levels {
    fn default() -> Levels {
        Levels { coarse: true, medium: true, fine: true }
    }
}

impl Levels {
    /// What a symbol that says nothing is drawn at: every detail level but Coarse.
    pub const UNSAID: Levels = Levels { coarse: false, medium: true, fine: true };

    /// What a symbol whose settings are `levels` is drawn at: its settings, or what a symbol that says nothing is drawn at.
    pub fn of(levels: Option<Levels>) -> Levels {
        levels.unwrap_or(Levels::UNSAID)
    }

    /// Whether a view at detail level `d` draws it.
    pub fn at(&self, d: crate::graphics::Detail) -> bool {
        Show { coarse: self.coarse, medium: self.medium, fine: self.fine, ..Show::default() }.at(d)
    }
}

/// The plane a symbol's points are in: `plan`, (x, y) seen from above; `front`, (x, z) seen from the family's front, looking
/// along +y (Revit's Front elevation of a family; its Back mirrors it); `side`, (y, z) seen from +x looking along −x (Revit's
/// Right; Left mirrors it).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum SymbolView {
    #[default]
    Plan,
    Front,
    Side,
}

impl SymbolView {
    fn is_plan(&self) -> bool {
        *self == SymbolView::Plan
    }

    /// The direction a view looks along, in the family's axes (up for a plan, along y for a front, along x for a side).
    fn normal(self) -> P3 {
        let mut n = [0.0; 3];
        n[self.axis()] = 1.0;
        n
    }

    /// Which of the family's axes (x 0, y 1, z 2) a view looks along.
    fn axis(self) -> usize {
        match self {
            SymbolView::Plan => 2,
            SymbolView::Front => 1,
            SymbolView::Side => 0,
        }
    }

    /// A point of this view's drawing, in the family's axes: a plan's (x, y) at the floor, a front's (x, z) and a side's (y, z).
    fn lift(self, q: P2) -> P3 {
        match self {
            SymbolView::Plan => [q.0, q.1, 0.0],
            SymbolView::Front => [q.0, 0.0, q.1],
            SymbolView::Side => [0.0, q.0, q.1],
        }
    }

    /// A point of the family's axes as this view draws it: (x, y), (x, z) or (y, z).
    fn flat(self, p: P3) -> P2 {
        match self {
            SymbolView::Plan => P2(p[0], p[1]),
            SymbolView::Front => P2(p[0], p[2]),
            SymbolView::Side => P2(p[1], p[2]),
        }
    }
}

/// Where a family came from, which the engine carries and shows and never acts on: the firm library's entry and its version
/// (set by whoever hands the definition over to load), the application and its own category name (`Revit 2025`, `Doors`),
/// and the file (`Single-Flush.rfa`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Source {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub library: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
}

/// What a family is hosted by, as Revit's families are: a level (the default), a wall (a door, a window), a floor, a ceiling, a
/// roof, a face, or nothing at all. A door's and a window's stand in a wall whatever it says; the others place on a level.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Host {
    #[default]
    Level,
    Wall,
    Floor,
    Ceiling,
    Roof,
    Face,
    #[serde(rename = "none")]
    Unhosted,
}

impl Host {
    fn is_level(&self) -> bool {
        *self == Host::Level
    }
}

/// A subcategory of a family's category, as Revit's (`Frame/Mullion`, `Panel`, `Plan Swing`, `Elevation Swing`): its line
/// colour, its material, its line weights (seen, cut) and its line pattern where it sets them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Subcategory {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<String>,
    /// The pen its lines are drawn in where they are seen (Revit's Line Weight, Projection), 1 to 16; none, its category's. Revit's
    /// -1, a subcategory with no weight (a category that has no cut), reads as none.
    #[serde(default, deserialize_with = "weight", skip_serializing_if = "Option::is_none")]
    pub projection: Option<crate::pen::Pen>,
    /// The pen its forms are outlined in where a view cuts them (Line Weight, Cut), 1 to 16; none, its category's.
    #[serde(default, deserialize_with = "weight", skip_serializing_if = "Option::is_none")]
    pub cut: Option<crate::pen::Pen>,
    /// The line pattern its lines are drawn in, by name: one of the family's `line_patterns` or the project's; none, solid.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern: Option<String>,
}

/// A line weight as Revit says it: a pen, or -1 (or null) where it has none, which is none.
fn weight<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<crate::pen::Pen>, D::Error> {
    match Option::<f64>::deserialize(d)? {
        Some(n) if n < 0.0 => Ok(None),
        Some(n) => serde_json::from_value(serde_json::json!(n)).map(Some).map_err(serde::de::Error::custom),
        None => Ok(None),
    }
}

/// A door's or a window's opening in its wall where it isn't `Width` by `Height` (a frame outside the leaf): numbers or
/// formulas over the family's parameters, mm. Rectangular, from the sill up, centred on the opening.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Cut {
    pub width: Expr,
    pub height: Expr,
}

/// Whether a family has Revit's flip controls: `hand` (left and right) and `facing` (in and out). Without one, the canvas
/// shows no arrow for it; the `flip` command flips it all the same, as Revit's API does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Flips {
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub hand: bool,
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub facing: bool,
}

impl Default for Flips {
    fn default() -> Flips {
        Flips { hand: true, facing: true }
    }
}

impl Flips {
    fn is_default(&self) -> bool {
        *self == Flips::default()
    }
}

/// A number, or a formula over the family's parameters.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub(crate) enum Expr {
    Number(f64),
    Formula(String),
}

impl Default for Expr {
    fn default() -> Expr {
        Expr::Number(0.0)
    }
}

/// Where a form's profile is drawn: across the family's x and y, swept up; or upright, across x
/// and z, swept along y; or across y and z, swept along x.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Plane {
    #[default]
    Xy,
    Xz,
    Yz,
}

/// A round profile.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Circle {
    pub centre: [Expr; 2],
    pub radius: Expr,
}

/// A round line: its middle, its radius, and the angles it runs between, degrees counter-clockwise from +x. Where it has
/// `start` and `end` (points in the family's plane, as Revit's arc is its centre and two ends, constrained), its angles
/// follow them as they move: it runs from the angle of `start` about its middle to the angle of `end`, the way round
/// that `from` and `to` say (counter-clockwise when `to` is not below `from`, else clockwise), a whole turn when the two
/// ends are one point (or on one line from its middle); its radius is `start`'s distance from its middle, not `radius`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Curve {
    pub centre: [Expr; 2],
    pub radius: Expr,
    #[serde(default)]
    pub from: Expr,
    #[serde(default)]
    pub to: Expr,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<[Expr; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<[Expr; 2]>,
}

/// An arc worked out: its middle, its radius, and the angles it runs between, degrees, counter-clockwise from +x.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Sweep {
    pub centre: P2,
    pub radius: f64,
    pub from: f64,
    pub to: f64,
}

/// How near two ends are one point, mm: an arc between them is a whole turn.
const ONE_POINT: f64 = 1e-6;

impl Curve {
    /// Its every number or formula.
    pub fn exprs(&self) -> impl Iterator<Item = &Expr> {
        self.centre.iter().chain([&self.radius, &self.from, &self.to]).chain(self.start.iter().flatten()).chain(self.end.iter().flatten())
    }

    /// Whether it follows its ends: it has both.
    pub fn follows_ends(&self) -> bool {
        self.start.is_some() && self.end.is_some()
    }

    /// Its middle, its radius and its angles, worked out by `values`. Where it follows its ends, its angles are those of its
    /// ends about its middle; the way round is that of the `from` and `to` it was given.
    pub(crate) fn sweep<'a>(
        &'a self,
        values: &BTreeMap<String, Val>,
        read: &mut HashMap<&'a str, Result<Node, String>>,
    ) -> Result<Sweep, String> {
        let mut n = |e: &'a Expr| number(e, values, read);
        let (centre, radius, from, to) = (P2(n(&self.centre[0])?, n(&self.centre[1])?), n(&self.radius)?, n(&self.from)?, n(&self.to)?);
        let (Some(start), Some(end)) = (&self.start, &self.end) else { return Ok(Sweep { centre, radius, from, to }) };
        let (start, end) = (P2(n(&start[0])?, n(&start[1])?), P2(n(&end[0])?, n(&end[1])?));
        let angle = |p: P2| (p.1 - centre.1).atan2(p.0 - centre.0).to_degrees();
        let (a0, a1) = (angle(start), angle(end));
        let ccw = to >= from;
        let mut turn = if start.dist(end) < ONE_POINT {
            360.0
        } else if ccw {
            (a1 - a0).rem_euclid(360.0)
        } else {
            (a0 - a1).rem_euclid(360.0)
        };
        // Ends at one angle but at different distances from the middle (nothing to turn through) are the whole way round.
        if turn < 1e-9 && start.dist(end) >= ONE_POINT {
            turn = 360.0;
        }
        // Its ends set its radius: where nothing binds the radius to a parameter, the ends' distance from the middle is it.
        Ok(Sweep { centre, radius: centre.dist(start), from: a0, to: if ccw { a0 + turn } else { a0 - turn } })
    }
}

/// Which side of its point a label's lettering starts, is centred or ends.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Align {
    #[default]
    Left,
    Center,
    Right,
}

impl Align {
    fn is_left(&self) -> bool {
        *self == Align::Left
    }
}

/// A label a symbol letters: capitals `height` mm tall, `at` the middle of the line of text vertically, where `{Parameter Name}` in `value` reads
/// that parameter of the family, started, centred or ended (`align`) at `at`; it is drawn upright and unmirrored whatever the component does.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Label {
    pub at: [Expr; 2],
    pub height: Expr,
    pub value: String,
    #[serde(default, skip_serializing_if = "Align::is_left")]
    pub align: Align,
}

/// A mark a family's plan draws in its own axes, sized by its parameters: the polyline of a `line` or an `arc`, a solid
/// disc, or a label: its anchor, which is placed with the component, and its lettering, which never is (it is drawn upright,
/// by [`lettering`], wherever it ends up).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Mark {
    Line(Vec<P2>),
    Dot { centre: P2, radius: f64 },
    Label { at: P2, height: f64, text: String, align: Align },
}

/// A mark with the subcategory of the symbol it came from: what the pens, colour and pattern it is drawn in come from.
pub(crate) type Marked = (Mark, Option<String>);

impl Mark {
    /// The same mark with every point taken through `f`.
    pub fn map(&self, f: impl Fn(P2) -> P2) -> Mark {
        match self {
            Mark::Line(pts) => Mark::Line(pts.iter().map(|p| f(*p)).collect()),
            Mark::Dot { centre, radius } => Mark::Dot { centre: f(*centre), radius: *radius },
            Mark::Label { at, height, text, align } => Mark::Label { at: f(*at), height: *height, text: text.clone(), align: *align },
        }
    }

    /// The same mark drawn `k` times as large about the origin: its points and a dot's radius, not a label's lettering.
    pub fn scaled(&self, k: f64) -> Mark {
        match self {
            Mark::Dot { radius, .. } => match self.map(|p| P2(p.0 * k, p.1 * k)) {
                Mark::Dot { centre, .. } => Mark::Dot { centre, radius: radius * k },
                other => other,
            },
            _ => self.map(|p| P2(p.0 * k, p.1 * k)),
        }
    }
}

/// A mark a family's plan draws in its own axes, and no view shows otherwise (a door's swing, a socket's circle): a `line`
/// through points, an `arc`, a `text` label or a `dot`, a solid disc; `visible` (a yes/no parameter, or a formula) whether it's
/// there.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Symbol {
    /// Its id and GUID, as an element's: given when it's made, kept while it stays where it is in its list.
    #[serde(default, skip_serializing_if = "crate::ids::unset")]
    pub id: crate::ids::Id,
    #[serde(default, skip_serializing_if = "crate::ids::Guid::is_nil")]
    pub guid: crate::ids::Guid,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub line: Vec<[Expr; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arc: Option<Curve>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<Label>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dot: Option<Circle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible: Option<Expr>,
    /// The plane its points are in, and so the views that draw it: plans (the default), or sections and elevations along
    /// the family's y (`front`) or x (`side`).
    #[serde(default, skip_serializing_if = "SymbolView::is_plan")]
    pub view: SymbolView,
    /// The detail levels it is drawn at; none, every level but Coarse.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show: Option<Levels>,
    /// The types it is drawn in; none, every type.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub types: Vec<String>,
    /// One of its family's `subcategories`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subcategory: Option<String>,
    /// Revit's own result for its types, kept as the check and the fallback: drawn only in a type that draws Revit's
    /// ([`Family::draws_snapshot`]), and a parametric one only in a type that doesn't.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub snapshot: bool,
}

impl Symbol {
    /// Whether a view at detail level `d` draws it: at the levels its `show` says, else at every level but Coarse.
    pub fn drawn_at(&self, d: crate::graphics::Detail) -> bool {
        Levels::of(self.show).at(d)
    }
}

/// What a connector joins: `power` carries a load, `switch` only switches one, `pipe` joins a pipe of its `domain`, `data`
/// a data cable and `earthing` an earthing conductor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ConnectorKind {
    #[default]
    Power,
    Switch,
    Pipe,
    Data,
    Earthing,
}

/// What a pipe connector carries: cold or hot water, waste (sewage), vent, storm water or gas.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Domain {
    Cold,
    Hot,
    Waste,
    Vent,
    Storm,
    Gas,
}

/// Which way what it carries goes through it: into the family (`in`, as water into a basin), out of it (`out`, as waste
/// from a WC) or either way (`both`, the default).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Flow {
    In,
    Out,
    #[default]
    Both,
}

impl Flow {
    fn is_both(&self) -> bool {
        *self == Flow::Both
    }
}

/// How a connector's load is shared among its poles: the same on each (`power-balanced`), or each its own
/// (`power-unbalanced`); a `switch` has none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum ConnectorSystem {
    #[default]
    PowerBalanced,
    PowerUnbalanced,
    Switch,
}

/// A connector's load in volt-amperes: one number (shared evenly among the poles), or, for an unbalanced connector,
/// one for each pole.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub(crate) enum Load {
    One(Expr),
    PerPhase(Vec<Expr>),
}

impl Default for Load {
    fn default() -> Load {
        Load::One(Expr::default())
    }
}

/// Where a family joins a system, as Revit's connector does: what an electrical device draws, what a switch controls, where
/// a pipe or a cable meets it. `voltage`, `load_va` and `power_factor` are numbers or formulas over the family's parameters,
/// so a type or a component can set them, and so are its place (`at`, in the family's axes: x along it, y to its left, z up
/// from its base), the way it faces (`direction`, out of the family: the way a pipe leaves it) and its `size`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Connector {
    /// Its id and GUID, as an element's: given when it's made, kept while it stays where it is in its list.
    #[serde(default, skip_serializing_if = "crate::ids::unset")]
    pub id: crate::ids::Id,
    #[serde(default, skip_serializing_if = "crate::ids::Guid::is_nil")]
    pub guid: crate::ids::Guid,
    /// What it's called in its family (`Waste`, `Cold water`), for people; none is fine.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub kind: ConnectorKind,
    /// How a `power` connector shares its load, or `switch`; the other kinds have none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system: Option<ConnectorSystem>,
    /// What a `pipe` connector carries; none on a pipe fitting or accessory, which takes its pipe's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub domain: Option<Domain>,
    #[serde(default, skip_serializing_if = "Flow::is_both")]
    pub flow: Flow,
    /// Where it is, mm, in the family's axes. A `pipe`, `data` or `earthing` connector has one; an electrical device's may.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<[Expr; 3]>,
    /// The way it faces, out of the family, in its axes: any length but none. A `pipe` connector has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<[Expr; 3]>,
    /// Its size, mm: a pipe connector's nominal diameter, which it has.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<Expr>,
    #[serde(default = "one_pole")]
    pub poles: u8,
    /// Volts.
    #[serde(default)]
    pub voltage: Expr,
    #[serde(default)]
    pub load_va: Load,
    #[serde(default = "unity")]
    pub power_factor: Expr,
    /// What the device is for: `lighting`, `receptacle`…, as a schedule would group it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub classification: String,
}

fn one_pole() -> u8 {
    1
}

fn unity() -> Expr {
    Expr::Number(1.0)
}

/// A solid of a family, in its own axes (x along the component's angle, y to its left, z up from
/// its base): a profile drawn in `plane` and swept across it from `from` to `to`; or, with an
/// `axis`, turned about it from `from` to `to` degrees; or triangles, as a file brings them. A
/// material's name, or a material parameter's, says what it's made of; `visible` (a yes/no
/// parameter, or a formula) whether it's there. A `void` is no solid: it cuts the solid forms listed
/// before it that it passes through, and is never seen itself.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Form {
    /// Its id and GUID, as an element's: given when it's made, kept while it stays where it is in its list.
    #[serde(default, skip_serializing_if = "crate::ids::unset")]
    pub id: crate::ids::Id,
    #[serde(default, skip_serializing_if = "crate::ids::Guid::is_nil")]
    pub guid: crate::ids::Guid,
    #[serde(default)]
    pub plane: Plane,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub profile: Vec<[Expr; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub circle: Option<Circle>,
    #[serde(default)]
    pub from: Expr,
    #[serde(default)]
    pub to: Expr,
    /// A revolve: the line in the sketch plane its profile turns about, right-handed from the axis'
    /// first point toward its second; its `from` and `to` are angles, a full turn at most.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axis: Option<[[Expr; 2]; 2]>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub void: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub material: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible: Option<Expr>,
    /// Shared, so an undo step's copy of the model doesn't copy it.
    #[serde(default, skip_serializing_if = "no_mesh")]
    pub mesh: Arc<Vec<[P3; 3]>>,
    /// Revit's Visibility Settings: the detail levels and the views it is drawn in; none (it says nothing), every one, as
    /// Revit's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show: Option<Show>,
    /// The types it is built in; none, every type. A family exported from Revit carries each type's own geometry.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub types: Vec<String>,
    /// A `mesh`'s outline seen from above, in the family's axes, as whoever made it traced it, in place of the hull round it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outline: Vec<[f64; 2]>,
    /// One of its family's `subcategories`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subcategory: Option<String>,
    /// Rings inside its `profile` its sweep leaves open (Revit's inner loops of an extrusion's sketch).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub holes: Vec<Vec<[Expr; 2]>>,
    /// A blend: its profile at `to`, its `profile` being the one at `from`; the sides run between corners paired as Revit
    /// pairs them (one for one where both have as many, else along their lengths from the corners nearest each other).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub top: Vec<[Expr; 2]>,
    /// A sweep: the line its profile follows, points in the family's axes (an arc as short chords), and its profile there,
    /// `section`, points in the family's axes at the path's first point; a swept blend's profile at the path's last point is
    /// `section_end`, as many corners as `section`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub path: Vec<[Expr; 3]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub section: Vec<[Expr; 3]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub section_end: Vec<[Expr; 3]>,
    /// Loops inside a sweep's profile (a tube's inside), at the path's first point, and a swept blend's at its last: swept
    /// with it as holes. A true arc of hole `k` is a `section` (or `section_end`) arc of `hole` `k + 1`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub section_holes: Vec<Vec<[Expr; 3]>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub section_end_holes: Vec<Vec<[Expr; 3]>>,
    /// A revolve's sketch plane, where it is along the axis it is square to (none, through the family's origin).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<Expr>,
    /// Edges of its rings that are true arcs (Revit's arcs in its sketches): drawn as a circle is, kept as arcs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub arcs: Vec<Bend>,
    /// Revit's own result for its types, kept as the check and the fallback ([`Family::draws_snapshot`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub snapshot: bool,
    /// The id of the Revit definition form it was made from, which every form it was split into carries: what a void's `cuts`
    /// name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// A void's, where it came from Revit: the `source` ids of the forms Revit says it cuts. Kept as Revit said it and used for
    /// nothing: Revit's lists leave out forms its void plainly cuts (and say none for one that does), and name solids made after
    /// the void, which it doesn't cut. A void cuts every solid listed before it that it reaches, whatever this says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cuts: Option<Vec<String>>,
}

/// Which ring of a form an arc is an edge of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Ring {
    #[default]
    Profile,
    Top,
    Hole,
    Path,
    Section,
    SectionEnd,
}

impl Ring {
    fn is_profile(&self) -> bool {
        *self == Ring::Profile
    }
}

/// An edge of a form's ring that is a true arc: the edge from corner `edge` to the next (the last to the first in a closed
/// ring), about `centre` (two numbers in a plane's ring, three in a sweep's), counter-clockwise unless `clockwise`, about
/// `normal` in 3D; its ends are the corners, so it follows them as they flex, and its radius goes from one's to the other's.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Bend {
    #[serde(default, skip_serializing_if = "Ring::is_profile")]
    pub ring: Ring,
    /// Which hole, for a `hole`'s.
    #[serde(default, skip_serializing_if = "is_naught")]
    pub hole: usize,
    pub edge: usize,
    pub centre: Vec<Expr>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub clockwise: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub normal: Option<[f64; 3]>,
    /// A point the arc passes through between its corners (two numbers in a plane's ring): where it is given, the arc is the
    /// one through its two corners and it, its `centre` worked out from them (an arched window's head, whose centre and
    /// radius follow its width as no sum of parameters does).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub through: Vec<Expr>,
}

fn is_naught(n: &usize) -> bool {
    *n == 0
}

impl Form {
    /// Every number or formula it is sized by.
    pub fn exprs(&self) -> Vec<&Expr> {
        let circle = self.circle.iter().flat_map(|c| c.centre.iter().chain([&c.radius]));
        self.profile
            .iter()
            .flatten()
            .chain([&self.from, &self.to])
            .chain(&self.visible)
            .chain(circle)
            .chain(self.axis.iter().flatten().flatten())
            .chain(self.holes.iter().flatten().flatten())
            .chain(self.top.iter().flatten())
            .chain(self.path.iter().flatten())
            .chain(self.section.iter().flatten())
            .chain(self.section_end.iter().flatten())
            .chain(self.section_holes.iter().flatten().flatten())
            .chain(self.section_end_holes.iter().flatten().flatten())
            .chain(self.arcs.iter().flat_map(|b| b.centre.iter().chain(&b.through)))
            .chain(&self.at)
            .collect()
    }

    /// Whether it is built in type `type_name`: one it names, or any when it names none.
    pub fn of_type(&self, type_name: &str) -> bool {
        self.types.is_empty() || self.types.iter().any(|t| t == type_name)
    }
}

fn no_mesh(mesh: &Arc<Vec<[P3; 3]>>) -> bool {
    mesh.is_empty()
}

/// A family: its parameters, its types (each its type parameters' values where they aren't the
/// parameters' own) and its forms.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Family {
    #[serde(default)]
    pub category: Category,
    /// Which fixture or fitting of its category it is (`wc`, `bend`…), one of [`Category::kinds`]: IFC writes its
    /// components' predefined type from it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// The IFC class its components came in from a file as, which a generic family's go back out as.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ifc: Option<IfcClass>,
    #[serde(default)]
    pub parameters: Vec<Parameter>,
    #[serde(default)]
    pub types: BTreeMap<String, BTreeMap<String, Value>>,
    /// Each type's identity data (Type Mark, Manufacturer…), by the type's name: only those that hold any.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub identity: BTreeMap<String, crate::type_data::TypeIdentity>,
    #[serde(default)]
    pub forms: Vec<Form>,
    /// What its plan draws besides its forms: lines, arcs, labels and dots of its own, in any category.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub symbols: Vec<Symbol>,
    /// How a door's or a window's leaves open, which IFC and schedules say; none, a door swings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operation: Option<crate::model::Operation>,
    /// Where it joins a system: an electrical device's load, a switch. At most one is `power`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub connectors: Vec<Connector>,
    /// Where it came from: a firm library's entry, an application, a file. Carried and shown, never acted on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
    /// What it is hosted by, as Revit says it: a level unless it says.
    #[serde(default, skip_serializing_if = "Host::is_level")]
    pub host: Host,
    /// Its category's subcategories its forms and symbols are drawn in.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub subcategories: Vec<Subcategory>,
    /// A door's or a window's opening in its wall, where it isn't `Width` by `Height`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cut: Option<Cut>,
    /// Whether it has Revit's flip controls.
    #[serde(default, skip_serializing_if = "Flips::is_default")]
    pub flips: Flips,
    /// Its reference planes, which formulas read as `ref(Name)`, and the dimensions between them that place them per type.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub references: Vec<Reference>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dimensions: Vec<Dimension>,
    /// Other families placed in it, as Revit's nested families: its own `embedded` ones first, else the project's.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nested: Vec<Nested>,
    /// The families its nested parts are of that it holds itself, by name, as Revit's family holds a nested family that isn't
    /// shared: never one of the project's, so the project's list shows only what is placed in it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub embedded: BTreeMap<String, Family>,
    /// Its type catalog, as Revit's `.txt` beside a family.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub catalog: Option<Catalog>,
    /// Per type, whether its parametric result matched Revit's own when it came in ([`Family::run_check`]).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub check: BTreeMap<String, TypeCheck>,
    /// Whether it can be edited as in Revit's Family Editor, and why not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub editable: Option<Editable>,
    /// Whether it is a Revit RPC planting (a tree, a person): the 3D Revit draws of it is a render placeholder, so its check
    /// compares only its plan and its 3D is always Revit's own result ([`Family::draws_snapshot_forms`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rpc: bool,
    /// Whether what each of its voids cuts (`Form::cuts`) was measured from the instance (the definition's `cuts_by` is `instance`).
    /// Then a void cuts exactly the solids it names, whatever their order in the family; a family without it (every package
    /// before the add-in measured) has a void cut every solid listed before it that it reaches.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cuts_measured: bool,
    /// Revit's per-family "Enable Cutting in Views" (Family Category and Parameters), which Furniture, Furniture Systems,
    /// Specialty Equipment and Plumbing Fixtures have since Revit 2023: only then does a section or a plan's cut plane cut the
    /// family's components (see [`crate::graphics::cuttable`]); off, they stay in projection. Revit's default is off, and it is
    /// type-independent. Of no other category (they are always cut or never cut).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cut_in_views: bool,
    /// The line patterns its subcategories name, by name, as Revit's Line Patterns the family was made with: each added to the
    /// project's when the family is loaded, unless the project has one of the name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub line_patterns: BTreeMap<String, crate::lines::LinePattern>,
}

impl Symbol {
    /// Whether it is drawn in type `type_name`: one it names, or any when it names none.
    pub fn of_type(&self, type_name: &str) -> bool {
        self.types.is_empty() || self.types.iter().any(|t| t == type_name)
    }
}

/// The IFC class a product came in as, which a generic family remembers (BIMCraft has no element for it): the class as STEP
/// writes it (`IFCPLATE`), its predefined type (`CURTAIN_PANEL`), and the object type that says what it is where its predefined
/// type is `USERDEFINED` or its type object is named otherwise.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct IfcClass {
    pub class: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub predefined: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object_type: Option<String>,
}

/// A parameter's value, worked out: a number (yes/no, 1 or 0), or a material's name.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Val {
    Number(f64),
    Text(String),
}

/// A form's solid in the family's own axes: its triangles, its caps' first; its outline seen from
/// above, from its bottom to its top, what it's made of; a round one's sides read as one surface.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Piece {
    pub tris: Vec<[P3; 3]>,
    pub caps: usize,
    pub outline: Vec<P2>,
    pub bottom: f64,
    pub top: f64,
    pub material: String,
    pub round: bool,
    /// Its form's Visibility Settings ([`Form::show`]); none, every view at every level.
    pub show: Option<Show>,
    /// Its form's subcategory ([`Form::subcategory`]): the pens it is outlined in come from it, else from its category.
    pub subcategory: Option<String>,
}

/// Where one form lies before any void cuts it: its box in the family's own axes (x along a
/// component's angle, y to its left, z up from its base), which is all a warning about where a form
/// stands needs. [`Family::shapes`] works them out, one per form that builds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Shape {
    /// Its place in [`Family::forms`], counting from zero.
    pub index: usize,
    pub void: bool,
    pub min: P3,
    pub max: P3,
}

/// How deep a formula may nest.
const MAX_DEPTH: usize = 64;
/// Sides a full turn of a curve is drawn with at least.
const SEGMENTS: usize = 32;
/// Sides a full turn of a curve is drawn with at most.
const MOST_SEGMENTS: usize = 256;
/// How far a chord of a curve may sag from it, mm: Revit's fine tessellation, which the check compares with, stays within a
/// fraction of a millimetre of the true surface.
pub(crate) const SAG: f64 = 0.5;

/// Sides an arc of `turn` radians at radius `r` is drawn with: at least 32 a turn, enough that no chord sags more than [`SAG`],
/// at most 256 a turn. (A millionth of a side is float noise, not a side.)
pub(crate) fn sides(turn: f64, r: f64) -> usize {
    use std::f64::consts::TAU;
    let turn = turn.abs();
    let base = (turn / TAU * SEGMENTS as f64 - 1e-9).ceil();
    let by_sag = if r.is_finite() && r > SAG { (turn / (2.0 * (1.0 - SAG / r).acos()) - 1e-9).ceil() } else { 0.0 };
    let most = (turn / TAU * MOST_SEGMENTS as f64 - 1e-9).ceil().max(1.0);
    base.max(by_sag).clamp(1.0, most) as usize
}
/// Degrees a symbol's arc turns between the corners it is drawn with.
const ARC_STEP: f64 = 3.75;
/// Formulas one may take from in a row: `A` from `B` from `C`…
pub(crate) const MAX_CHAIN: usize = 16;
/// Triangles one form, as a file brings it, may have.
pub(crate) const MAX_TRIANGLES: usize = 100_000;
/// Parameters, forms, symbols and types one family may have: as many as a family exported from Revit, which carries each
/// type's own forms, may bring.
pub(crate) const MAX_PARAMETERS: usize = 256;
pub(crate) const MAX_SYMBOLS: usize = 8192;
/// Corners one ring of a family's form may have (a profile, a hole, a blend's top, a sweep's section), and points its path.
pub(crate) const MAX_RING: usize = 1024;
/// Points one symbol's `line` may have.
pub(crate) const MAX_SYMBOL_POINTS: usize = 1024;
/// Characters a text parameter's value, a subcategory's name or a source's field may hold.
pub(crate) const MAX_WORDS: usize = 1024;
pub(crate) const MAX_TYPES: usize = 1000;

/// A formula, read.
pub(crate) enum Node {
    Number(f64),
    Name(String),
    Minus(Box<Node>),
    /// A sum's or a product's first term, then each operator and term after it: flat, so a long one
    /// doesn't nest.
    Chain(Box<Node>, Vec<(char, Node)>),
    Op(char, Box<Node>, Box<Node>),
    Call(String, Vec<Node>),
}

/// Reads a formula: comparisons over sums over products over powers, which are right-associative.
struct Reader {
    chars: Vec<char>,
    at: usize,
    depth: usize,
}

impl Reader {
    fn peek(&mut self) -> Option<char> {
        while self.chars.get(self.at).is_some_and(|c| c.is_whitespace()) {
            self.at += 1;
        }
        self.chars.get(self.at).copied()
    }

    fn eat(&mut self, c: char) -> bool {
        let found = self.peek() == Some(c);
        self.at += usize::from(found);
        found
    }

    /// One level deeper; refused past `MAX_DEPTH`, so a hostile formula can't exhaust the stack.
    fn deeper(&mut self) -> Result<(), String> {
        self.depth += 1;
        if self.depth > MAX_DEPTH { Err(format!("it's nested too deep (more than {MAX_DEPTH} levels)")) } else { Ok(()) }
    }

    fn compare(&mut self) -> Result<Node, String> {
        self.deeper()?;
        let a = self.sum()?;
        let op = match self.peek() {
            Some('<') => {
                self.at += 1;
                if self.eat('=') { 'l' } else { '<' }
            }
            Some('>') => {
                self.at += 1;
                if self.eat('=') { 'g' } else { '>' }
            }
            Some('=') => {
                self.at += 1;
                '='
            }
            _ => {
                self.depth -= 1;
                return Ok(a);
            }
        };
        let b = self.sum()?;
        self.depth -= 1;
        Ok(Node::Op(op, Box::new(a), Box::new(b)))
    }

    fn sum(&mut self) -> Result<Node, String> {
        let first = self.product()?;
        let mut rest = Vec::new();
        while let Some(op @ ('+' | '-')) = self.peek() {
            self.at += 1;
            rest.push((op, self.product()?));
        }
        Ok(if rest.is_empty() { first } else { Node::Chain(Box::new(first), rest) })
    }

    fn product(&mut self) -> Result<Node, String> {
        let first = self.power()?;
        let mut rest = Vec::new();
        while let Some(op @ ('*' | '/')) = self.peek() {
            self.at += 1;
            rest.push((op, self.power()?));
        }
        Ok(if rest.is_empty() { first } else { Node::Chain(Box::new(first), rest) })
    }

    fn power(&mut self) -> Result<Node, String> {
        let a = self.unary()?;
        if !self.eat('^') {
            return Ok(a);
        }
        self.deeper()?;
        let b = self.power()?;
        self.depth -= 1;
        Ok(Node::Op('^', Box::new(a), Box::new(b)))
    }

    fn unary(&mut self) -> Result<Node, String> {
        match self.peek() {
            Some(sign @ ('-' | '+')) => {
                self.at += 1;
                self.deeper()?;
                let a = self.unary()?;
                self.depth -= 1;
                Ok(if sign == '-' { Node::Minus(Box::new(a)) } else { a })
            }
            _ => self.atom(),
        }
    }

    fn atom(&mut self) -> Result<Node, String> {
        match self.peek() {
            Some('(') => {
                self.at += 1;
                let a = self.compare()?;
                if self.eat(')') { Ok(a) } else { Err("a `(` isn't closed".into()) }
            }
            Some(c) if c.is_ascii_digit() || c == '.' => {
                let start = self.at;
                while self.chars.get(self.at).is_some_and(|c| c.is_ascii_digit() || *c == '.') {
                    self.at += 1;
                }
                // An exponent: 1e6, 2.5E-3.
                if self.chars.get(self.at).is_some_and(|c| matches!(c, 'e' | 'E')) {
                    let sign = usize::from(self.chars.get(self.at + 1).is_some_and(|c| matches!(c, '+' | '-')));
                    if self.chars.get(self.at + 1 + sign).is_some_and(char::is_ascii_digit) {
                        self.at += 1 + sign;
                        while self.chars.get(self.at).is_some_and(char::is_ascii_digit) {
                            self.at += 1;
                        }
                    }
                }
                let text: String = self.chars.get(start..self.at).unwrap_or_default().iter().collect();
                text.parse().map(Node::Number).map_err(|_| format!("`{text}` isn't a number"))
            }
            // A name may hold spaces, as Revit's do: `Leg Height`.
            Some(c) if c.is_alphabetic() || c == '_' => {
                let start = self.at;
                while self.chars.get(self.at).is_some_and(|c| c.is_alphanumeric() || *c == '_' || *c == ' ') {
                    self.at += 1;
                }
                let name: String = self.chars.get(start..self.at).unwrap_or_default().iter().collect::<String>().trim_end().to_string();
                if !self.eat('(') {
                    return Ok(Node::Name(name));
                }
                let mut args = Vec::new();
                if !self.eat(')') {
                    loop {
                        args.push(self.compare()?);
                        if self.eat(')') {
                            break;
                        }
                        if !self.eat(',') {
                            return Err(format!("`{name}(` needs a `,` or a `)`"));
                        }
                    }
                }
                Ok(Node::Call(name, args))
            }
            Some(c) => Err(format!("`{c}` can't start a value there")),
            None => Err("something's missing at its end".into()),
        }
    }
}

fn truth(b: bool) -> f64 {
    if b { 1.0 } else { 0.0 }
}

/// Node `n`'s value: its names' from `get`; an `if` works out only the branch it takes.
fn value(n: &Node, get: &mut dyn FnMut(&str) -> Result<f64, String>) -> Result<f64, String> {
    Ok(match n {
        Node::Number(x) => *x,
        Node::Name(name) => get(name)?,
        Node::Minus(a) => -value(a, get)?,
        Node::Chain(first, rest) => {
            let mut x = value(first, get)?;
            for (op, n) in rest {
                let y = value(n, get)?;
                x = match op {
                    '+' => x + y,
                    '-' => x - y,
                    '*' => x * y,
                    _ => x / y,
                };
            }
            x
        }
        Node::Op(op, a, b) => {
            let (x, y) = (value(a, get)?, value(b, get)?);
            match op {
                '+' => x + y,
                '-' => x - y,
                '*' => x * y,
                '/' => x / y,
                '^' => x.powf(y),
                '<' => truth(x < y),
                '>' => truth(x > y),
                'l' => truth(x <= y),
                'g' => truth(x >= y),
                // Equal to within float noise, as Revit compares.
                _ => truth((x - y).abs() <= 1e-9 * x.abs().max(y.abs()).max(1.0)),
            }
        }
        Node::Call(f, args) => {
            let one = |get: &mut dyn FnMut(&str) -> Result<f64, String>| match args.as_slice() {
                [a] => value(a, get),
                _ => Err(format!("`{f}` takes one value, not {}", args.len())),
            };
            let deg = |x: f64| x.to_radians();
            match f.to_lowercase().as_str() {
                // Where a reference plane is for the type: `ref(Left)`.
                "ref" => match args.as_slice() {
                    [Node::Name(name)] => get(&ref_key(name))?,
                    _ => return Err("`ref` takes the name of one of the family's references: `ref(Left)`".into()),
                },
                "if" => match args.as_slice() {
                    [c, a, b] => value(if value(c, get)? != 0.0 { a } else { b }, get)?,
                    _ => return Err(format!("`{f}` takes a condition and two values, not {} values", args.len())),
                },
                name @ ("and" | "or" | "min" | "max") => {
                    if args.is_empty() {
                        return Err(format!("`{f}` takes one value or more"));
                    }
                    let xs = args.iter().map(|a| value(a, get)).collect::<Result<Vec<f64>, String>>()?;
                    match name {
                        "and" => truth(xs.iter().all(|x| *x != 0.0)),
                        "or" => truth(xs.iter().any(|x| *x != 0.0)),
                        "min" => xs.iter().copied().fold(f64::INFINITY, f64::min),
                        _ => xs.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                    }
                }
                "not" => truth(one(get)? == 0.0),
                "abs" => one(get)?.abs(),
                "sqrt" => one(get)?.sqrt(),
                "round" => one(get)?.round(),
                "roundup" => one(get)?.ceil(),
                "rounddown" => one(get)?.floor(),
                "sin" => deg(one(get)?).sin(),
                "cos" => deg(one(get)?).cos(),
                "tan" => deg(one(get)?).tan(),
                "asin" => one(get)?.asin().to_degrees(),
                "acos" => one(get)?.acos().to_degrees(),
                "atan" => one(get)?.atan().to_degrees(),
                "exp" => one(get)?.exp(),
                "ln" => one(get)?.ln(),
                "log" => one(get)?.log10(),
                "pi" if args.is_empty() => std::f64::consts::PI,
                _ => return Err(format!("`{f}` isn't a function: there are {FUNCTIONS}")),
            }
        }
    })
}

/// The functions a formula calls.
const FUNCTIONS: &str =
    "ref, if, and, or, not, min, max, abs, sqrt, round, roundup, rounddown, sin, cos, tan, asin, acos, atan, exp, ln, log and pi()";

/// The names `formula` reads, in every branch of its `if`s; or why it can't be worked out: it
/// doesn't read, or calls a function there isn't or with the wrong number of values.
pub(crate) fn names(formula: &str) -> Result<Vec<String>, String> {
    fn walk(n: &Node, out: &mut Vec<String>) -> Result<(), String> {
        match n {
            Node::Number(_) => {}
            Node::Name(name) if !out.contains(name) => out.push(name.clone()),
            Node::Name(_) => {}
            Node::Minus(a) => walk(a, out)?,
            Node::Chain(first, rest) => {
                walk(first, out)?;
                for (_, n) in rest {
                    walk(n, out)?;
                }
            }
            Node::Op(_, a, b) => {
                walk(a, out)?;
                walk(b, out)?;
            }
            Node::Call(f, args) if f.eq_ignore_ascii_case("ref") => match args.as_slice() {
                [Node::Name(name)] => {
                    let key = ref_key(name);
                    if !out.contains(&key) {
                        out.push(key);
                    }
                }
                _ => return Err("`ref` takes the name of one of the family's references: `ref(Left)`".into()),
            },
            Node::Call(f, args) => {
                let fits = match f.to_lowercase().as_str() {
                    "if" => args.len() == 3,
                    "and" | "or" | "min" | "max" => !args.is_empty(),
                    "pi" => args.is_empty(),
                    "not" | "abs" | "sqrt" | "round" | "roundup" | "rounddown" | "sin" | "cos" | "tan" | "asin" | "acos" | "atan"
                    | "exp" | "ln" | "log" => args.len() == 1,
                    _ => return Err(format!("`{f}` isn't a function: there are {FUNCTIONS}")),
                };
                if !fits {
                    return Err(format!("`{f}` doesn't take {} values", args.len()));
                }
                for a in args {
                    walk(a, out)?;
                }
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(&parse(formula)?, &mut out).map_err(|e| format!("formula `{formula}`: {e}"))?;
    Ok(out)
}

/// `formula` worked out, its parameters' values from `get`: numbers, lengths in mm and angles in
/// degrees; a comparison is 1 when it holds, else 0.
pub(crate) fn eval(formula: &str, get: &mut dyn FnMut(&str) -> Result<f64, String>) -> Result<f64, String> {
    worked(formula, &parse(formula)?, get)
}

/// `formula`, read.
fn parse(formula: &str) -> Result<Node, String> {
    if formula.trim().is_empty() {
        return Err("a formula is empty".into());
    }
    let mut r = Reader { chars: formula.chars().collect(), at: 0, depth: 0 };
    // Where it stopped, a character of the formula counted from 1: what can't be read is worth
    // pointing at, not only naming.
    let node = match r.compare() {
        Ok(node) => node,
        Err(e) => return Err(format!("formula `{formula}`: {e} (character {})", r.at + 1)),
    };
    match r.peek() {
        Some(c) => Err(format!("formula `{formula}`: `{c}` follows where it should end (character {})", r.at + 1)),
        None => Ok(node),
    }
}

/// `formula`, read as `node`, worked out: a number, or why it isn't one.
fn worked(formula: &str, node: &Node, get: &mut dyn FnMut(&str) -> Result<f64, String>) -> Result<f64, String> {
    let said = |e: String| format!("formula `{formula}`: {e}");
    let x = value(node, get).map_err(said)?;
    if x.is_finite() { Ok(x) } else { Err(said(format!("it comes to {x}, which isn't a number"))) }
}

/// Whether `text` is of 1 to `most` characters on one line.
pub(crate) fn one_line(text: &str, most: usize) -> bool {
    !text.trim().is_empty() && text.chars().count() <= most && !text.chars().any(char::is_control)
}

/// Whether `name` is one a formula can say: a letter or `_` first, then letters, digits, `_` and
/// spaces, none at its end; up to `MAX_TEXT` long.
pub(crate) fn nameable(name: &str) -> bool {
    name.chars().next().is_some_and(|c| c.is_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_alphanumeric() || c == '_' || c == ' ')
        && !name.ends_with(' ')
        && name.chars().count() <= MAX_TEXT
}

/// A stored value read as parameter `p` holds it.
pub(crate) fn read(p: &Parameter, v: &Value) -> Result<Val, String> {
    let bad = |what: &str| format!("parameter `{}` holds {what}, not {v}", p.name);
    match p.kind {
        Kind::Material => match v {
            Value::String(s) => Ok(Val::Text(s.clone())),
            Value::Null => Ok(Val::Text(String::new())),
            _ => Err(bad("a material's name")),
        },
        Kind::YesNo => match v {
            Value::Bool(b) => Ok(Val::Number(truth(*b))),
            Value::Null => Ok(Val::Number(0.0)),
            v => v.as_f64().filter(|x| x.is_finite()).map(|x| Val::Number(truth(x != 0.0))).ok_or_else(|| bad("yes or no")),
        },
        Kind::Text => match v {
            Value::String(s) => Ok(Val::Text(s.clone())),
            Value::Null => Ok(Val::Text(String::new())),
            _ => Err(bad("text")),
        },
        Kind::Length | Kind::Number | Kind::Angle => match v {
            Value::Null => Ok(Val::Number(0.0)),
            v => v.as_f64().filter(|x| x.is_finite()).map(Val::Number).ok_or_else(|| bad("a number")),
        },
    }
}

impl Family {
    /// Whether `name` is one of its material parameters.
    pub fn material_parameter(&self, name: &str) -> bool {
        self.parameters.iter().any(|p| p.name == name && p.kind == Kind::Material)
    }

    /// A mesh form's traced `outline` that crosses itself taken away, so its hull stands for it, as a draw would have it: tested
    /// once, as the family is loaded, not at every draw of every type (a ring's pairs of edges are many); in the families it
    /// holds itself too.
    pub fn clear_crossing_outlines(&mut self) {
        for x in &mut self.forms {
            if x.outline.len() > 2 && crosses_itself(&x.outline.iter().map(|[a, b]| P2(*a, *b)).collect::<Vec<_>>()) {
                x.outline.clear();
            }
        }
        self.embedded.values_mut().for_each(Family::clear_crossing_outlines);
    }

    /// Its parameters' values for type `type_name`, a component's `instance` values over them, and
    /// its formulas worked out; a hosted family's in a wall of the usual thickness.
    pub fn values(&self, type_name: &str, instance: &BTreeMap<String, Value>) -> Result<BTreeMap<String, Val>, String> {
        self.values_in(type_name, instance, DEFAULT_WALL)
    }

    /// [`Family::values`], with a hosted family's wall `wall` mm thick: what its formulas read as `Wall Thickness`.
    pub fn values_in(&self, type_name: &str, instance: &BTreeMap<String, Value>, wall: f64) -> Result<BTreeMap<String, Val>, String> {
        let set = self.types.get(type_name).ok_or_else(|| {
            let names: Vec<&str> = self.types.keys().map(String::as_str).collect();
            format!("type `{type_name}` doesn't exist (there are: {})", names.join(", "))
        })?;
        let mut done = BTreeMap::new();
        if self.category.hosted() {
            done.insert(WALL.to_string(), Val::Number(wall));
        }
        for p in &self.parameters {
            self.resolve(&p.name, set, instance, &mut done, &mut Vec::new())?;
        }
        // Where its references are for the type: solved, else where each stands (the check says why it isn't solved).
        let _ = self.place_references(&mut done);
        Ok(done)
    }

    /// [`Family::values_in`] with `given` (a parent family's numbers for a nested part's parameters) over its types' and its
    /// instance values: what a nested part of it is sized by.
    pub fn values_given(&self, type_name: &str, given: &BTreeMap<String, f64>, wall: f64) -> Result<BTreeMap<String, Val>, String> {
        let mut types = self.types.clone();
        let set = types.get_mut(type_name).ok_or_else(|| format!("type `{type_name}` doesn't exist"))?;
        let mut instance = BTreeMap::new();
        for (k, x) in given {
            let Some(p) = self.parameters.iter().find(|p| p.name == *k && p.formula.is_none()) else { continue };
            let v = match p.kind {
                Kind::YesNo => Value::Bool(*x != 0.0),
                Kind::Length | Kind::Number | Kind::Angle => serde_json::json!(x),
                Kind::Material | Kind::Text => continue,
            };
            if p.instance {
                instance.insert(k.clone(), v);
            } else {
                set.insert(k.clone(), v);
            }
        }
        let set = set.clone();
        let mut done = BTreeMap::new();
        if self.category.hosted() {
            done.insert(WALL.to_string(), Val::Number(wall));
        }
        for p in &self.parameters {
            self.resolve(&p.name, &set, &instance, &mut done, &mut Vec::new())?;
        }
        let _ = self.place_references(&mut done);
        Ok(done)
    }

    /// Parameter `name`'s value, and those it takes from, into `done`; `path`, the formulas being
    /// worked out, catches one that comes back to itself.
    fn resolve(
        &self,
        name: &str,
        set: &BTreeMap<String, Value>,
        instance: &BTreeMap<String, Value>,
        done: &mut BTreeMap<String, Val>,
        path: &mut Vec<String>,
    ) -> Result<Val, String> {
        if let Some(v) = done.get(name) {
            return Ok(v.clone());
        }
        let p = self.parameters.iter().find(|p| p.name == name).ok_or_else(|| format!("`{name}` isn't one of its parameters"))?;
        if path.iter().any(|n| n == name) {
            return Err(format!("`{name}`'s formula comes back to itself"));
        }
        let v = match &p.formula {
            Some(_) if path.len() >= MAX_CHAIN => {
                return Err(format!("`{name}` takes from formulas taking from more than {MAX_CHAIN} others in a row: nested too deep"));
            }
            Some(f) => {
                path.push(name.to_string());
                let x = eval(f, &mut |n: &str| match self.resolve(n, set, instance, done, path)? {
                    Val::Number(x) => Ok(x),
                    Val::Text(_) => Err(format!("`{n}` is a material or text, not a number")),
                });
                path.pop();
                Val::Number(x.map_err(|e| format!("parameter `{name}`: {e}"))?)
            }
            None => read(p, if p.instance { instance.get(name) } else { set.get(name) }.unwrap_or(&p.value))?,
        };
        done.insert(name.to_string(), v.clone());
        Ok(v)
    }

    /// Its visible forms' solids in type `type_name` (those of no type, and those of it), sized by `values`, less what its
    /// voids cut.
    pub fn pieces(&self, type_name: &str, values: &BTreeMap<String, Val>) -> Result<Vec<Piece>, String> {
        self.pieces_with(type_name, values, &|_| None)
    }

    /// [`Family::pieces`] with its nested parts, the families they are of found by `others` (the project's).
    pub fn pieces_with(&self, type_name: &str, values: &BTreeMap<String, Val>, others: Others) -> Result<Vec<Piece>, String> {
        let snapshot = self.draws_snapshot_forms(type_name);
        self.build(
            type_name,
            values,
            &mut HashMap::new(),
            &mut csg::Meter::default(),
            Build { snapshot, others, depth: 0, spent: &std::cell::Cell::new(0) },
        )
    }

    /// The marks of its visible symbols `pick` keeps, sized by `values`, each worked out and checked.
    pub(crate) fn marks_where<'a>(&'a self, values: &BTreeMap<String, Val>, pick: &dyn Fn(&Symbol) -> bool) -> Result<Vec<Mark>, String> {
        Ok(self.marks_where_styled(values, pick)?.into_iter().map(|(m, _)| m).collect())
    }

    /// [`Family::marks_where`], each mark with the subcategory of the symbol it came from.
    fn marks_where_styled<'a>(&'a self, values: &BTreeMap<String, Val>, pick: &dyn Fn(&Symbol) -> bool) -> Result<Vec<Marked>, String> {
        let mut read = HashMap::new();
        let mut out = Vec::new();
        for (i, sym) in self.symbols.iter().enumerate() {
            if !pick(sym) {
                continue;
            }
            let said = |e: String| format!("symbol {}: {e}", i + 1);
            let ways = usize::from(!sym.line.is_empty())
                + usize::from(sym.arc.is_some())
                + usize::from(sym.text.is_some())
                + usize::from(sym.dot.is_some());
            if ways != 1 || sym.line.len() > MAX_SYMBOL_POINTS {
                return Err(said(format!(
                    "it takes a `line` of up to {MAX_SYMBOL_POINTS} points, an `arc`, a `text` or a `dot`, one of them"
                )));
            }
            if let Some(v) = &sym.visible
                && number(v, values, &mut read).map_err(said)? == 0.0
            {
                continue;
            }
            let mut n = |e: &'a Expr| number(e, values, &mut read).map_err(said);
            if let Some(c) = &sym.dot {
                let (centre, r) = (P2(n(&c.centre[0])?, n(&c.centre[1])?), n(&c.radius)?);
                if r <= 0.0 {
                    return Err(said(format!("its dot has radius {r}; it needs a radius above zero")));
                }
                out.push((Mark::Dot { centre, radius: r }, sym.subcategory.clone()));
                continue;
            }
            if let Some(l) = &sym.text {
                let (at, height) = (P2(n(&l.at[0])?, n(&l.at[1])?), n(&l.height)?);
                if height <= 0.0 {
                    return Err(said(format!("its text has height {height}; it needs a height above zero")));
                }
                let text = said_text(&l.value, values).map_err(said)?;
                out.push((Mark::Label { at, height, text, align: l.align }, sym.subcategory.clone()));
                continue;
            }
            let mut pts = Vec::new();
            for [a, b] in &sym.line {
                pts.push(P2(n(a)?, n(b)?));
            }
            if let Some(c) = &sym.arc {
                let Sweep { centre, radius: r, from, to } = c.sweep(values, &mut read).map_err(said)?;
                if r <= 0.0 || (to - from).abs() > 360.0 + 1e-9 || to == from {
                    return Err(said(format!(
                        "its arc has radius {r} and runs from {from} to {to} degrees; it needs a radius above zero and up to a full turn"
                    )));
                }
                let steps = ((to - from).abs() / ARC_STEP).ceil().max(1.0) as usize;
                pts.extend((0..=steps).map(|k| {
                    let (s, c) = (from + (to - from) * k as f64 / steps as f64).to_radians().sin_cos();
                    P2(centre.0 + r * c, centre.1 + r * s)
                }));
            }
            out.push((Mark::Line(pts), sym.subcategory.clone()));
        }
        Ok(out)
    }

    /// Its visible forms' solids, sized by `values`, less what its voids cut; `read`, its formulas as
    /// read already, and `cuts`, what the cutting may still cost.
    pub(crate) fn build<'a>(
        &'a self,
        type_name: &str,
        values: &BTreeMap<String, Val>,
        read: &mut HashMap<&'a str, Result<Node, String>>,
        cuts: &mut csg::Meter,
        how: Build,
    ) -> Result<Vec<Piece>, String> {
        let (mut out, mut voids) = (Vec::new(), Vec::new());
        // The form each solid of `out` is of: what a measured void's `cuts` names.
        let mut of: Vec<usize> = Vec::new();
        for i in 0..self.forms.len() {
            if !self.forms[i].of_type(type_name) || self.forms[i].snapshot != how.snapshot {
                continue;
            }
            let what = format!("form {}", i + 1);
            let Some(piece) = self.solid(i, values, read).map_err(|e| format!("{what}: {e}"))? else {
                continue;
            };
            if self.forms[i].void {
                voids.push((i, out.len(), piece.tris));
            } else {
                of.push(i);
                out.push(piece);
            }
        }
        // Each void cut from every solid listed before it that it reaches (Revit's `cuts` lists of before the add-in measured them
        // don't limit it: they leave out forms its void cuts and name some it doesn't). Where they were measured
        // (`cuts_measured`), a void that names the forms it cuts cuts those and only those, whatever their order. A cut solid is
        // no longer one round surface, and its outline seen from above is as it was. ponytail: a notch or a hole doesn't show in
        // plan; trace it if it must.
        // A closed form cut by closed voids is cut on the solid kernel, a form or void that isn't closed by `csg` ([`cutting`]).
        let voids: Vec<(usize, usize, cutting::Void)> =
            voids.iter().map(|(i, before, tris)| (*i, *before, cutting::Void::new(*i, tris))).collect();
        for (k, piece) in out.iter_mut().enumerate() {
            let mine: Vec<&cutting::Void> = voids
                .iter()
                .filter(|(i, before, _)| match self.cuts_measured.then(|| self.forms[*i].cuts.as_ref()).flatten() {
                    Some(list) => self.forms[of[k]].source.as_ref().is_some_and(|src| list.contains(src)),
                    None => k < *before,
                })
                .map(|(_, _, v)| v)
                .collect();
            if mine.is_empty() {
                continue;
            }
            let tris = cutting::cut(&piece.tris, &mine, cuts)?;
            if tris != piece.tris {
                let (bottom, top) = heights(&tris);
                *piece = Piece {
                    caps: tris.len(),
                    tris,
                    bottom,
                    top,
                    round: false,
                    outline: std::mem::take(&mut piece.outline),
                    material: std::mem::take(&mut piece.material),
                    show: piece.show,
                    subcategory: piece.subcategory.take(),
                };
            }
        }
        // Its nested parts: Revit's result for a type has them in its own forms already.
        if !how.snapshot {
            for (i, n) in self.nested.iter().enumerate().filter(|(_, n)| n.of_type(type_name)) {
                let said = |e: String| format!("nested part {} ({}): {e}", i + 1, n.family);
                out.extend(self.nested_pieces(n, n.type_for(type_name), values, read, cuts, how).map_err(said)?);
            }
        }
        out.retain(|p| !p.tris.is_empty());
        Ok(out)
    }

    /// Nested part `n`'s solids in this family's axes, sized by this family's `values`: none where it isn't there or the
    /// project has no family of its name.
    fn nested_pieces<'a>(
        &'a self,
        n: &'a Nested,
        inner_type: &str,
        values: &BTreeMap<String, Val>,
        read: &mut HashMap<&'a str, Result<Node, String>>,
        cuts: &mut csg::Meter,
        how: Build,
    ) -> Result<Vec<Piece>, String> {
        if let Some(v) = &n.visible
            && number(v, values, read)? == 0.0
        {
            return Ok(Vec::new());
        }
        let Some(inner) = self.nested_family(&n.family, how.others) else { return Ok(Vec::new()) };
        if how.depth >= MAX_NESTING {
            return Err(format!("nested more than {MAX_NESTING} deep"));
        }
        let mut given = BTreeMap::new();
        for (k, e) in &n.params {
            given.insert(k.clone(), number(e, values, read)?);
        }
        let wall = match values.get(WALL) {
            Some(Val::Number(x)) => *x,
            _ => DEFAULT_WALL,
        };
        let inner_values = inner.values_given(inner_type, &given, wall)?;
        how.spent.set(how.spent.get() + 1);
        if how.spent.get() > MAX_NESTED {
            return Err(format!("it builds more than {MAX_NESTED} nested parts in all"));
        }
        let deeper = Build {
            snapshot: inner.draws_revit_forms(inner_type, &inner_values, wall),
            others: how.others,
            depth: how.depth + 1,
            spent: how.spent,
        };
        let pieces = inner.build(inner_type, &inner_values, &mut HashMap::new(), cuts, deeper)?;
        let (at, axes) = nested_frame(n, values, read)?;
        let det = crate::geom::v3::dot(axes[0], cross(axes[1], axes[2]));
        let mirrored = det < 0.0;
        let scale = nested_scale(n, values, read)?;
        let place = |p: P3| add(at, add(add(mul(axes[0], p[0] * scale), mul(axes[1], p[1] * scale)), mul(axes[2], p[2] * scale)));
        let plan = |q: &P2| {
            let p = place([q.0, q.1, 0.0]);
            P2(p[0], p[1])
        };
        Ok(pieces
            .into_iter()
            .map(|pc| {
                let tris = pc
                    .tris
                    .iter()
                    .map(|[a, b, c]| if mirrored { [place(*a), place(*c), place(*b)] } else { [place(*a), place(*b), place(*c)] })
                    .collect::<Vec<_>>();
                // Upright, its outline from above is its own placed; turned onto a face, the hull of what it comes to.
                let upright = axes[2] == [0.0, 0.0, 1.0];
                let mut outline: Vec<P2> = if upright {
                    pc.outline.iter().map(plan).collect()
                } else {
                    crate::geom::hull(tris.iter().flatten().map(|p: &P3| P2(p[0], p[1])).collect())
                };
                if mirrored && upright {
                    outline.reverse();
                }
                let (bottom, top) = heights(&tris);
                // Drawn where both its nested part's settings and its own form's say.
                let show = match (n.show, pc.show) {
                    (Some(a), Some(b)) => Some(a.and(b)),
                    (a, b) => a.or(b),
                };
                Piece { tris, outline, bottom, top, show, ..pc }
            })
            .collect())
    }

    /// Form `i`'s own solid, sized by `values`, before any void cuts it: `None` where its `visible`
    /// says it isn't there. `read`, its formulas as read already.
    pub(crate) fn solid<'a>(
        &'a self,
        i: usize,
        values: &BTreeMap<String, Val>,
        read: &mut HashMap<&'a str, Result<Node, String>>,
    ) -> Result<Option<Piece>, String> {
        let form = &self.forms[i];
        let mut num = |e: &'a Expr| number(e, values, read);
        if let Some(v) = &form.visible
            && num(v)? == 0.0
        {
            return Ok(None);
        }
        let material = match values.get(&form.material) {
            Some(Val::Text(m)) => m.clone(),
            _ => form.material.clone(),
        };
        let piece = if !form.mesh.is_empty() {
            mesh(&form.mesh, &form.outline, material)?
        } else if !form.path.is_empty() {
            let holes = form.section_holes.iter().chain(&form.section_end_holes);
            if form.path.len() > MAX_RING
                || form.section.len() > MAX_RING
                || form.section_end.len() > MAX_RING
                || form.section_holes.len() + form.section_end_holes.len() > MAX_RING
                || holes.clone().any(|h| h.len() > MAX_RING)
            {
                return Err(format!("its path or its profile has more than {MAX_RING} points"));
            }
            if !form.section_end_holes.is_empty() && form.section_end_holes.len() != form.section_holes.len() {
                return Err("a swept blend has as many loops inside its profile at its end as at its start".into());
            }
            let mut pts =
                |v: &'a [[Expr; 3]]| -> Result<Vec<P3>, String> { v.iter().map(|[a, b, c]| Ok([num(a)?, num(b)?, num(c)?])).collect() };
            let (path, section, end) = (pts(&form.path)?, pts(&form.section)?, pts(&form.section_end)?);
            let mut inner = Vec::new();
            for (k, h) in form.section_holes.iter().enumerate() {
                inner.push((k, pts(h)?, form.section_end_holes.get(k).map(|e| pts(e)).transpose()?.unwrap_or_default()));
            }
            let mut bends = |ring: Ring, hole: usize| -> Result<Vec<(usize, P3, P3, bool)>, String> {
                let mut out = Vec::new();
                for b in form.arcs.iter().filter(|b| b.ring == ring && b.hole == hole) {
                    let [x, y, z] = b.centre.as_slice() else { return Err("an arc of a sweep has a centre of three numbers".into()) };
                    out.push((b.edge, [num(x)?, num(y)?, num(z)?], b.normal.unwrap_or([0.0, 0.0, 1.0]), b.clockwise));
                }
                Ok(out)
            };
            let closed = path.len() > 2 && path.first() == path.last();
            let path = shapes::bent3(path, &bends(Ring::Path, 0)?, closed);
            let section = shapes::bent3(section, &bends(Ring::Section, 0)?, true);
            let end = shapes::bent3(end, &bends(Ring::SectionEnd, 0)?, true);
            let mut holes = Vec::new();
            for (k, s, e) in inner {
                let s = shapes::bent3(s, &bends(Ring::Section, k + 1)?, true);
                let e = shapes::bent3(e, &bends(Ring::SectionEnd, k + 1)?, true);
                if s.len() > MAX_RING * 4 || e.len() > MAX_RING * 4 {
                    return Err(format!("its arcs come to more than {} points", MAX_RING * 4));
                }
                holes.push((s, e));
            }
            if section.len() > MAX_RING * 4 || path.len() > MAX_RING * 4 {
                return Err(format!("its arcs come to more than {} points", MAX_RING * 4));
            }
            // Counted before it is built: a path and a profile each of thousands of points would make tens of millions.
            let around = section.len().max(end.len()) + holes.iter().map(|(s, e)| s.len().max(e.len())).sum::<usize>();
            too_fine(path.len().saturating_mul(around).saturating_mul(2).saturating_add(4 * section.len()), "sweep")?;
            hulled(shapes::along_holed(&path, &section, &end, &holes)?, material)
        } else {
            if !form.outline.is_empty() {
                return Err("an `outline` is a `mesh`'s: a `profile` or a `circle` has its own".into());
            }
            let ring: Vec<P2> = match &form.circle {
                Some(c) => {
                    let (x, y, r) = (num(&c.centre[0])?, num(&c.centre[1])?, num(&c.radius)?);
                    if r <= 0.0 {
                        return Err(format!("its circle's radius is {r}; it needs one above zero"));
                    }
                    let n = sides(std::f64::consts::TAU, r);
                    (0..n).map(|k| (k as f64 * std::f64::consts::TAU / n as f64).sin_cos()).map(|(s, c)| P2(x + r * c, y + r * s)).collect()
                }
                None if form.profile.len() > MAX_RING => return Err(format!("its profile has more than {MAX_RING} corners")),
                None => form.profile.iter().map(|[a, b]| Ok(P2(num(a)?, num(b)?))).collect::<Result<_, String>>()?,
            };
            // Its true arcs, drawn as a circle is.
            let mut bends = |ring: Ring, hole: usize| -> Result<Vec<(usize, P2, bool)>, String> {
                let corners: &[[Expr; 2]] = match ring {
                    Ring::Top => &form.top,
                    Ring::Hole => form.holes.get(hole).map_or(&[], Vec::as_slice),
                    _ => &form.profile,
                };
                let mut out = Vec::new();
                for b in form.arcs.iter().filter(|b| b.ring == ring && b.hole == hole) {
                    let [x, y] = b.centre.as_slice() else { return Err("an arc of a profile has a centre of two numbers".into()) };
                    let mut centre = P2(num(x)?, num(y)?);
                    // Through a point between its corners: the circle through the three.
                    if let ([tx, ty], Some(a), Some(c)) =
                        (b.through.as_slice(), corners.get(b.edge), corners.get((b.edge + 1) % corners.len().max(1)))
                    {
                        let (a, m, c) = (P2(num(&a[0])?, num(&a[1])?), P2(num(tx)?, num(ty)?), P2(num(&c[0])?, num(&c[1])?));
                        if let Some(o) = circumcentre(a, m, c) {
                            centre = o;
                        }
                    }
                    out.push((b.edge, centre, b.clockwise));
                }
                Ok(out)
            };
            let (profile_bends, top_bends) = (bends(Ring::Profile, 0)?, bends(Ring::Top, 0)?);
            let hole_bends = (0..form.holes.len()).map(|k| bends(Ring::Hole, k)).collect::<Result<Vec<_>, _>>()?;
            let (ring, ring_breaks) = if form.circle.is_none() {
                shapes::bent2_marked(ring, &profile_bends)
            } else {
                let at = (0..ring.len()).collect();
                (ring, at)
            };
            let (from, to) = (num(&form.from)?, num(&form.to)?);
            if ring.len() < 3 || crate::geom::area(&ring).abs() < 1.0 {
                return Err("its profile has no area: it needs three corners or more, or a circle".into());
            }
            // A blend may run down: its profile at `from` above its top at `to`.
            let down = !form.top.is_empty() && to < from;
            if to <= from && !down {
                let unit = if form.axis.is_some() { " degrees" } else { "" };
                return Err(format!("sweeps nothing: from {from} to {to}{unit}"));
            }
            let (ring, ring_breaks) = if crate::geom::area(&ring) < 0.0 {
                let n = ring.len();
                (ring.into_iter().rev().collect(), ring_breaks.into_iter().map(|b| n - 1 - b).collect())
            } else {
                (ring, ring_breaks)
            };
            // A revolve's sketch plane where it is along the axis it is square to: its triangles moved there.
            let lift = match &form.at {
                Some(e) => embed(form.plane, P2(0.0, 0.0), num(e)?),
                None => [0.0; 3],
            };
            let lifted = |tris: Vec<[P3; 3]>| -> Vec<[P3; 3]> { tris.into_iter().map(|t| t.map(|q| add(q, lift))).collect() };
            // A revolve of a profile with holes (a ring's section): the profile turned, less each hole turned.
            if let (Some([p, q]), false, true) = (&form.axis, form.holes.is_empty(), form.top.is_empty()) {
                if to - from > 360.0 || form.holes.len() > MAX_RING || form.holes.iter().any(|h| h.len() > MAX_RING) {
                    return Err(format!("it turns more than all the way round, or its holes have more than {MAX_RING} corners"));
                }
                let mut corner = |c: &'a [Expr; 2]| -> Result<P2, String> { Ok(P2(num(&c[0])?, num(&c[1])?)) };
                let axis = [corner(p)?, corner(q)?];
                let (tris, _) = revolve(&ring, axis, (from, to), form.plane)?;
                let mut tris = lifted(tris);
                for (h, b) in form.holes.iter().zip(&hole_bends) {
                    let hole: Vec<P2> = h.iter().map(|[a, c]| Ok(P2(num(a)?, num(c)?))).collect::<Result<_, String>>()?;
                    let hole = shapes::bent2(hole, b);
                    let hole = if crate::geom::area(&hole) < 0.0 { hole.into_iter().rev().collect() } else { hole };
                    let (inner, _) = revolve(&hole, axis, (from, to), form.plane)?;
                    let inner = lifted(inner);
                    tris.extend(inner.into_iter().map(|[a, b, c]| [a, c, b]));
                }
                return Ok(Some(Piece { show: form.show, subcategory: form.subcategory.clone(), ..hulled(tris, material) }));
            }
            if !form.top.is_empty() || !form.holes.is_empty() {
                if form.top.len() > MAX_RING || form.holes.len() > MAX_RING || form.holes.iter().any(|h| h.len() > MAX_RING) {
                    return Err(format!("its top or its holes have more than {MAX_RING} corners"));
                }
                if form.axis.is_some() || form.circle.is_some() {
                    return Err("a `top` or `holes` go with a `profile` swept across its plane, not turned or round".into());
                }
                let mut ring_of =
                    |v: &'a [[Expr; 2]]| -> Result<Vec<P2>, String> { v.iter().map(|[a, b]| Ok(P2(num(a)?, num(b)?))).collect() };
                let tris = if form.top.is_empty() {
                    let holes = form.holes.iter().map(|h| ring_of(h)).collect::<Result<Vec<_>, _>>()?;
                    let holes: Vec<Vec<P2>> = holes.into_iter().zip(&hole_bends).map(|(h, b)| shapes::bent2(h, b)).collect();
                    too_fine((ring.len() + holes.iter().map(Vec::len).sum::<usize>()).saturating_mul(4), "profile")?;
                    shapes::holed(&ring, &holes, from, to, form.plane)?
                } else {
                    let (top, top_breaks) = shapes::bent2_marked(ring_of(&form.top)?, &top_bends);
                    if top.len() < 3 || crate::geom::area(&top).abs() < 1.0 {
                        return Err("its top has no area: it needs three corners or more".into());
                    }
                    too_fine((ring.len() + top.len()).saturating_mul(4), "blend")?;
                    shapes::blend((&ring, &ring_breaks), (&top, &top_breaks), from, to, form.plane)?
                };
                return Ok(Some(Piece { show: form.show, subcategory: form.subcategory.clone(), ..hulled(tris, material) }));
            }
            match &form.axis {
                Some([p, q]) => {
                    if to - from > 360.0 {
                        return Err(format!("turns more than all the way round: from {from} to {to} degrees, 360 at most"));
                    }
                    let mut corner = |c: &'a [Expr; 2]| -> Result<P2, String> { Ok(P2(num(&c[0])?, num(&c[1])?)) };
                    let axis = [corner(p)?, corner(q)?];
                    let (tris, outline) = revolve(&ring, axis, (from, to), form.plane)?;
                    let tris = lifted(tris);
                    let outline = outline.into_iter().map(|q| P2(q.0 + lift[0], q.1 + lift[1])).collect();
                    let (bottom, top) = heights(&tris);
                    Piece { caps: tris.len(), tris, outline, bottom, top, material, round: false, show: None, subcategory: None }
                }
                None => {
                    let (tris, caps) = sweep(&ring, from, to, form.plane)?;
                    let span = |k: usize| {
                        ring.iter()
                            .map(|p| if k == 0 { p.0 } else { p.1 })
                            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| (lo.min(x), hi.max(x)))
                    };
                    let ((a0, a1), (b0, b1)) = (span(0), span(1));
                    let (outline, bottom, top) = match form.plane {
                        Plane::Xy => (ring.clone(), from, to),
                        Plane::Xz => (vec![P2(a0, from), P2(a1, from), P2(a1, to), P2(a0, to)], b0, b1),
                        Plane::Yz => (vec![P2(from, a0), P2(to, a0), P2(to, a1), P2(from, a1)], b0, b1),
                    };
                    Piece { tris, caps, outline, bottom, top, material, round: form.circle.is_some(), show: None, subcategory: None }
                }
            }
        };
        Ok(Some(Piece { show: form.show, subcategory: form.subcategory.clone(), ..piece }))
    }

    /// Where each of its forms lies, sized by `values`, before any void cuts it: its place in
    /// `forms`, whether it is a void, and the box its solid fills in the family's own axes. A form
    /// that builds to nothing on its own — a formula it can't read, a profile with no area — is left
    /// out: what a warning tells is best worked out around it, not stopped by it.
    pub fn shapes(&self, type_name: &str, values: &BTreeMap<String, Val>) -> Vec<Shape> {
        let mut read = HashMap::new();
        let mut out = Vec::new();
        let which = self.draws_snapshot_forms(type_name);
        for i in (0..self.forms.len()).filter(|i| self.forms[*i].of_type(type_name) && self.forms[*i].snapshot == which) {
            let Some(piece) = self.solid(i, values, &mut read).ok().flatten() else {
                continue;
            };
            let mut min = [f64::INFINITY; 3];
            let mut max = [f64::NEG_INFINITY; 3];
            for p in piece.tris.iter().flatten() {
                for k in 0..3 {
                    min[k] = min[k].min(p[k]);
                    max[k] = max[k].max(p[k]);
                }
            }
            if min[0].is_finite() && max[0].is_finite() {
                out.push(Shape { index: i, void: self.forms[i].void, min, max });
            }
        }
        out
    }

    /// Whether it has a parametric definition: forms, symbols or nested parts that aren't Revit's result.
    pub fn has_parametric(&self) -> bool {
        self.forms.iter().any(|f| !f.snapshot) || self.symbols.iter().any(|y| !y.snapshot) || !self.nested.is_empty()
    }
}

/// The names between braces in a label's `value`: `{Circuit}` reads the parameter `Circuit`.
fn fields(value: &str) -> Result<Vec<&str>, String> {
    let (mut out, mut rest) = (Vec::new(), value);
    while let Some(open) = rest.find('{') {
        let Some(close) = rest[open..].find('}') else {
            return Err("its text has a `{` with no `}` to close it".into());
        };
        out.push(rest[open + 1..open + close].trim());
        rest = &rest[open + close + 1..];
    }
    Ok(out)
}

/// A label's `value` with each `{Parameter}` replaced by that parameter's value: a number as plainly as it reads (3, 2.5), a
/// material by its name.
fn said_text(value: &str, values: &BTreeMap<String, Val>) -> Result<String, String> {
    let mut out = String::new();
    let mut rest = value;
    for name in fields(value)? {
        let Some(open) = rest.find('{') else { break };
        out.push_str(&rest[..open]);
        let close = rest[open..].find('}').unwrap_or(0) + open;
        rest = &rest[close + 1..];
        match values.get(name) {
            Some(Val::Number(x)) => {
                let plain = format!("{x:.3}");
                out.push_str(plain.trim_end_matches('0').trim_end_matches('.'));
            }
            Some(Val::Text(t)) => out.push_str(t),
            None => return Err(format!("its text reads `{{{name}}}`, which isn't one of the family's parameters")),
        }
        if out.chars().count() > MAX_TEXT {
            break;
        }
    }
    out.push_str(rest);
    if out.trim().is_empty() {
        return Err("its text is empty; give it a `value` with something to letter".into());
    }
    if out.chars().count() > MAX_TEXT {
        return Err(format!("its text is longer than {MAX_TEXT} characters"));
    }
    Ok(out)
}

pub(crate) fn number<'a>(
    e: &'a Expr,
    values: &BTreeMap<String, Val>,
    read: &mut HashMap<&'a str, Result<Node, String>>,
) -> Result<f64, String> {
    let x = match e {
        Expr::Number(x) => *x,
        Expr::Formula(f) => match read.entry(f.as_str()).or_insert_with(|| parse(f)) {
            Ok(node) => worked(f, node, &mut |n: &str| match values.get(n) {
                Some(Val::Number(x)) => Ok(*x),
                Some(Val::Text(_)) => Err(format!("`{n}` is a material or text, not a number")),
                None => Err(format!("`{n}` isn't one of its parameters")),
            })?,
            Err(e) => return Err(e.clone()),
        },
    };
    if x.is_finite() && x.abs() <= MAX_COORD { Ok(x) } else { Err(format!("{x} is not a usable number")) }
}

/// Three numbers or formulas, worked out.
fn point<'a>(
    v: &'a [Expr; 3],
    values: &BTreeMap<String, Val>,
    read: &mut HashMap<&'a str, Result<Node, String>>,
) -> Result<[f64; 3], String> {
    Ok([number(&v[0], values, read)?, number(&v[1], values, read)?, number(&v[2], values, read)?])
}

/// Where nested part `n` stands in its parent sized by `values`, and its own x, y and z axes in the parent's: given, or turned
/// about z and mirrored across its x.
fn nested_frame<'a>(
    n: &'a Nested,
    values: &BTreeMap<String, Val>,
    read: &mut HashMap<&'a str, Result<Node, String>>,
) -> Result<(P3, [P3; 3]), String> {
    let at = point(&n.at, values, read)?;
    let (sin, cos) = number(&n.rotation, values, read)?.to_radians().sin_cos();
    let flip = if n.mirrored { -1.0 } else { 1.0 };
    Ok((at, n.axes.unwrap_or([[cos, sin, 0.0], [-flip * sin, flip * cos, 0.0], [0.0, 0.0, 1.0]])))
}

/// How many times as large nested part `n` is drawn, sized by `values`: one where it says nothing; else a number above zero.
fn nested_scale<'a>(
    n: &'a Nested,
    values: &BTreeMap<String, Val>,
    read: &mut HashMap<&'a str, Result<Node, String>>,
) -> Result<f64, String> {
    let Some(e) = &n.scale else { return Ok(1.0) };
    let k = number(e, values, read)?;
    if !(k.is_finite() && k > 0.0 && k <= MAX_SCALE) {
        return Err(format!("its scale is {k}; it needs a number above zero and up to {MAX_SCALE}"));
    }
    Ok(k)
}

/// The centre of the circle through `a`, `m` and `c`; none where they lie on a line.
pub(crate) fn circumcentre(a: P2, m: P2, c: P2) -> Option<P2> {
    let d = 2.0 * (a.0 * (m.1 - c.1) + m.0 * (c.1 - a.1) + c.0 * (a.1 - m.1));
    if d.abs() < 1e-9 {
        return None;
    }
    let (sa, sm, sc) = (a.0 * a.0 + a.1 * a.1, m.0 * m.0 + m.1 * m.1, c.0 * c.0 + c.1 * c.1);
    let o = P2((sa * (m.1 - c.1) + sm * (c.1 - a.1) + sc * (a.1 - m.1)) / d, (sa * (c.0 - m.0) + sm * (a.0 - c.0) + sc * (m.0 - a.0)) / d);
    (o.0.is_finite() && o.1.is_finite()).then_some(o)
}

/// A piece of `tris`, its outline the hull round them from above.
fn hulled(tris: Vec<[P3; 3]>, material: String) -> Piece {
    let (bottom, top) = heights(&tris);
    let outline = crate::geom::hull(tris.iter().flatten().map(|p| P2(p[0], p[1])).collect());
    Piece { caps: tris.len(), tris, outline, bottom, top, material, round: false, show: None, subcategory: None }
}

/// The most a nested part may be scaled by.
const MAX_SCALE: f64 = 1000.0;

/// The families a nested part may be of, by name: the project's.
pub(crate) type Others<'o> = &'o dyn Fn(&str) -> Option<&'o Family>;

/// How [`Family::build`] builds: Revit's own forms or the parametric ones, the families nested parts are of, how deep.
#[derive(Clone, Copy)]
pub(crate) struct Build<'o, 's> {
    pub(crate) snapshot: bool,
    pub(crate) others: Others<'o>,
    pub(crate) depth: usize,
    /// Nested parts built so far, of every depth: at most [`MAX_NESTED`].
    pub(crate) spent: &'s std::cell::Cell<usize>,
}

/// How low and how high `tris` reach.
fn heights(tris: &[[P3; 3]]) -> (f64, f64) {
    tris.iter().flatten().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| (lo.min(p[2]), hi.max(p[2])))
}

/// The point of a plane's sketch at `p`, `t` along the way it's swept; with `t` zero, the direction
/// `p` is in the family's axes.
pub(crate) fn embed(plane: Plane, p: P2, t: f64) -> P3 {
    match plane {
        Plane::Xy => [p.0, p.1, t],
        Plane::Xz => [p.0, t, p.1],
        Plane::Yz => [t, p.0, p.1],
    }
}

/// The triangles that cap a profile `ring`, counter-clockwise; or why it can't be capped: it crosses itself.
pub(crate) fn cap(ring: &[P2]) -> Result<Vec<[usize; 3]>, String> {
    let pt = |i: usize| ring.get(i).copied().unwrap_or_default();
    let caps = crate::geom::triangulate(ring);
    let covered: f64 = caps.iter().map(|[a, b, c]| (pt(*b) - pt(*a)).cross(pt(*c) - pt(*a)) / 2.0).sum();
    let area = crate::geom::area(ring);
    if (covered - area).abs() > 1e-6 * area + 1e-3 {
        return Err("its profile crosses itself".into());
    }
    Ok(caps)
}

/// `ring`, counter-clockwise in `plane`, swept across it from `from` to `to`: its caps, then its
/// sides, every triangle turned out; and how many the caps take.
fn sweep(ring: &[P2], from: f64, to: f64, plane: Plane) -> Result<(Vec<[P3; 3]>, usize), String> {
    let at = |p: P2, t: f64| embed(plane, p, t);
    let pt = |i: usize| ring.get(i).copied().unwrap_or_default();
    let caps = cap(ring)?;
    let mut tris = Vec::with_capacity(caps.len() * 2 + ring.len() * 2);
    for &[a, b, c] in &caps {
        tris.push([at(pt(a), to), at(pt(b), to), at(pt(c), to)]);
        tris.push([at(pt(a), from), at(pt(c), from), at(pt(b), from)]);
    }
    for (a, b) in crate::geom::ring_edges(ring) {
        let (a0, b0, a1, b1) = (at(a, from), at(b, from), at(a, to), at(b, to));
        tris.push([a0, b0, b1]);
        tris.push([a0, b1, a1]);
    }
    // Across x and z the sweep runs along y: a mirror image of the others' axes, so its triangles
    // turn the other way to face out.
    if plane == Plane::Xz {
        tris.iter_mut().for_each(|t| t.swap(1, 2));
    }
    Ok((tris, caps.len() * 2))
}

/// `ring`, counter-clockwise in `plane`, turned about the line through `axis` (in `plane`) from `from` to
/// `to` degrees, right-handed from the axis' first point toward its second: its triangles, every one turned
/// out, a full turn's sides only and a part-turn's with its two ends capped; and its outline seen from above.
fn revolve(ring: &[P2], [p0, p1]: [P2; 2], (from, to): (f64, f64), plane: Plane) -> Result<(Vec<[P3; 3]>, Vec<P2>), String> {
    if p0.dist(p1) < 1e-6 {
        return Err("its axis starts and ends at one point: it needs a direction".into());
    }
    let caps = cap(ring)?;
    // Each corner's distance along the axis, and out from it to its left (none, on it).
    let (along, left) = ((p1 - p0).unit(), (p1 - p0).unit().perp());
    let reach: Vec<(f64, f64)> =
        ring.iter().map(|c| ((*c - p0).dot(along), (*c - p0).dot(left))).map(|(t, r)| (t, if r.abs() < 1e-6 { 0.0 } else { r })).collect();
    let (least, most) = reach.iter().fold((0.0_f64, 0.0_f64), |(lo, hi), (_, r)| (lo.min(*r), hi.max(*r)));
    if least < 0.0 && most > 0.0 {
        return Err("its profile crosses its axis: draw it to one side of it".into());
    }
    if least == 0.0 && most == 0.0 {
        return Err("its profile lies along its axis: it needs some width off it".into());
    }
    // In 3D: along the axis (`u`), out from it (`n`), and the way a corner out to its left turns (`w`). One out to
    // the right turns the other way, which turns its triangles inside out.
    let (o, u, n) = (embed(plane, p0, 0.0), embed(plane, along, 0.0), embed(plane, left, 0.0));
    let w = cross(u, n);
    let turn = to - from;
    let full = turn > 360.0 - 1e-9;
    let steps = sides(turn.to_radians(), most.max(-least));
    let angle = |k: usize| (from + turn * (if full { k % steps } else { k }) as f64 / steps as f64).to_radians().sin_cos();
    let at = |i: usize, k: usize| -> P3 {
        let (t, r) = reach.get(i).copied().unwrap_or_default();
        let (s, c) = angle(k);
        add(add(o, mul(u, t)), mul(add(mul(n, c), mul(w, s)), r)).map(|x| (x * 1e9).round() / 1e9 + 0.0)
    };
    let mut tris = Vec::new();
    let mut push = |t: [P3; 3]| {
        // A corner on the axis stays put as it turns, which leaves a side with no area.
        if t[0] != t[1] && t[1] != t[2] && t[0] != t[2] {
            tris.push(if least < 0.0 { [t[0], t[2], t[1]] } else { t });
        }
    };
    if !full {
        for &[a, b, c] in &caps {
            push([at(a, steps), at(b, steps), at(c, steps)]);
            push([at(a, 0), at(c, 0), at(b, 0)]);
        }
    }
    for i in 0..ring.len() {
        let j = (i + 1) % ring.len();
        for k in 0..steps {
            let (a0, b0, a1, b1) = (at(i, k), at(j, k), at(i, k + 1), at(j, k + 1));
            push([a0, b0, b1]);
            push([a0, b1, a1]);
        }
    }
    // Seen from above, a part-turn about an upright axis is a slice of a ring from the profile's widest to its
    // narrowest; any other, the hull of what it comes to. ponytail: the hull stands for the outline of the rest.
    let outline = if u[0].abs() < 1e-9 && u[1].abs() < 1e-9 && !full {
        let inner = reach.iter().map(|(_, r)| r.abs()).fold(f64::INFINITY, f64::min);
        // A profile to the axis' right is out along minus `n`.
        let side = if least < 0.0 { -1.0 } else { 1.0 };
        let arc = |r: f64, k: usize| {
            let (s, c) = angle(k);
            P2(o[0] + side * r * (n[0] * c + w[0] * s), o[1] + side * r * (n[1] * c + w[1] * s))
        };
        let mut pts: Vec<P2> = (0..=steps).map(|k| arc(most.max(-least), k)).collect();
        if inner > 0.0 {
            pts.extend((0..=steps).rev().map(|k| arc(inner, k)));
        } else {
            pts.push(P2(o[0], o[1]));
        }
        if crate::geom::area(&pts) < 0.0 {
            pts.reverse();
        }
        pts
    } else {
        crate::geom::hull(tris.iter().flatten().map(|p| P2(p[0], p[1])).collect())
    };
    Ok((tris, outline))
}

/// Refuses a form whose triangles, counted before they are made, come to more than a piece may hold.
fn too_fine(triangles: usize, what: &str) -> Result<(), String> {
    if triangles > MAX_TRIANGLES {
        return Err(format!("its {what} would make more than {MAX_TRIANGLES} triangles"));
    }
    Ok(())
}

/// How near a point is to a line, or a segment's end to another's, for them to meet, mm (an area, for the turn of three points).
const MEET: f64 = 1e-9;

/// The most points of a traced outline a draw tests for crossing itself; a longer one was tested as its family was loaded.
const TESTED_AT_DRAW: usize = 1024;

/// Whether the closed `ring` crosses or touches itself: two of its edges that share no corner meet.
fn crosses_itself(ring: &[P2]) -> bool {
    let n = ring.len();
    let edge = |i: usize| (ring[i], ring[(i + 1) % n]);
    (0..n).any(|i| {
        let (a, b) = edge(i);
        // Edge `i + 1` and, round the ring's end, edge `n - 1` for the first, share a corner with it.
        (i + 2..n).filter(|j| !(i == 0 && *j == n - 1)).any(|j| {
            let (c, d) = edge(j);
            segments_meet(a, b, c, d)
        })
    })
}

/// Whether the segments `a`-`b` and `c`-`d` meet: cross, touch or overlap.
fn segments_meet(a: P2, b: P2, c: P2, d: P2) -> bool {
    let turn = |p: P2, q: P2, r: P2| (q - p).cross(r - p);
    let within = |p: P2, q: P2, r: P2| {
        r.0 >= p.0.min(q.0) - MEET && r.0 <= p.0.max(q.0) + MEET && r.1 >= p.1.min(q.1) - MEET && r.1 <= p.1.max(q.1) + MEET
    };
    let (d1, d2, d3, d4) = (turn(c, d, a), turn(c, d, b), turn(a, b, c), turn(a, b, d));
    if ((d1 > MEET && d2 < -MEET) || (d1 < -MEET && d2 > MEET)) && ((d3 > MEET && d4 < -MEET) || (d3 < -MEET && d4 > MEET)) {
        return true;
    }
    (d1.abs() <= MEET && within(c, d, a))
        || (d2.abs() <= MEET && within(c, d, b))
        || (d3.abs() <= MEET && within(a, b, c))
        || (d4.abs() <= MEET && within(a, b, d))
}

/// A form a file brought as triangles: its outline seen from above, the one it `traced` (counter-clockwise), else the hull
/// round them.
fn mesh(tris: &[[P3; 3]], traced: &[[f64; 2]], material: String) -> Result<Piece, String> {
    if tris.len() > MAX_TRIANGLES {
        return Err(format!("it has more than {MAX_TRIANGLES} triangles"));
    }
    if tris.iter().flatten().flatten().any(|x| !x.is_finite() || x.abs() > MAX_COORD) {
        return Err("a corner of it isn't a usable number".into());
    }
    let (bottom, top) = tris.iter().flatten().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| (lo.min(p[2]), hi.max(p[2])));
    let outline = if traced.is_empty() {
        // ponytail: the convex hull stands for its outline where none was traced.
        crate::geom::hull(tris.iter().flatten().map(|p| P2(p[0], p[1])).collect())
    } else {
        if traced.len() < 3 || traced.len() > crate::model::MAX_POINTS {
            return Err(format!("its `outline` has {} points: it takes 3 to {}", traced.len(), crate::model::MAX_POINTS));
        }
        if traced.iter().flatten().any(|x| !x.is_finite() || x.abs() > MAX_COORD) {
            return Err("a point of its `outline` isn't a usable number".into());
        }
        let ring: Vec<P2> = traced.iter().map(|[x, y]| P2(*x, *y)).collect();
        // A long one was tested when it was loaded ([`Family::clear_crossing_outlines`]); here, every draw of every type would
        // test its pairs of edges again.
        if traced.len() <= TESTED_AT_DRAW && crosses_itself(&ring) {
            // A traced outline that zig-zags or crosses itself fills nothing: the hull stands for it, as if none was traced.
            crate::geom::hull(tris.iter().flatten().map(|p| P2(p[0], p[1])).collect())
        } else if crate::geom::area(&ring) < 0.0 {
            ring.into_iter().rev().collect()
        } else {
            ring
        }
    };
    Ok(Piece { tris: tris.to_vec(), caps: tris.len(), outline, bottom, top, material, round: false, show: None, subcategory: None })
}
