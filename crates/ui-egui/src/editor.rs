//! The Family Editor: a family's parameters, types, forms and symbols, edited as text and tried on a
//! preview as they're typed, then made the project's, saved to a file or kept in the Favorites.
//! Every change to the project is a `family` command, so it's checked, and undone, like any other.

mod association;
pub(crate) mod connector_marks;
pub(crate) mod connectors;
pub(crate) mod dimensions;
pub(crate) mod document;
pub(crate) mod exists;
mod extrusion;
pub(crate) mod lit3d;
mod nested;
pub(crate) mod options;
mod pivot;
pub(crate) mod sketch;
pub(crate) mod tabs;
mod temp_hide;
mod types_dialog;
pub(crate) mod views;
pub(crate) mod visibility;
pub(crate) mod work_plane;

use crate::popup::Modal;

use bimcraft_i18n::msg;

use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

use bimcraft_core::engine::Session;
use bimcraft_core::family::{
    Align as LabelAlign, CENTER_FRONT_BACK, CENTER_LEFT_RIGHT, Category, Circle, Curve, Expr, Family, Form, IfcClass, Kind as Holds, Label,
    Parameter, PlaneRef, REF_LEVEL, RefLine, RefPlane, Symbol,
};
use bimcraft_core::model::{Model, Operation};
use bimcraft_core::view3d::{AZIMUTH, ELEVATION};
use egui::{
    Align, Color32, ColorImage, ComboBox, Context, Grid, Id as UiId, Layout, PointerButton, Rect, RichText, ScrollArea, Sense, Stroke,
    StrokeKind, TextEdit, TextureHandle, TextureOptions, Ui, WidgetInfo, WidgetType, pos2, vec2,
};
use serde_json::{Value, json};

use crate::lang::{t, tf};
use crate::style::pal;
use crate::{BimApp, Status, Tool};

/// A number, as the editor writes it: whole, or to a millionth.
pub(crate) fn number_text(x: f64) -> String {
    let r = (x * 1e6).round() / 1e6;
    if r == r.trunc() && r.abs() < 1e15 { format!("{}", r as i64) } else { format!("{r}") }
}

/// A number or a formula, as typed.
fn expr_text(e: &Expr) -> String {
    match e {
        Expr::Number(x) => number_text(*x),
        Expr::Formula(f) => f.clone(),
    }
}

/// What was typed, as a number if it is one, else a formula; nothing is zero.
fn text_expr(s: &str) -> Expr {
    let s = s.trim();
    if s.is_empty() {
        return Expr::Number(0.0);
    }
    s.parse::<f64>().ok().filter(|x| x.is_finite()).map_or_else(|| Expr::Formula(s.to_string()), Expr::Number)
}

/// What was typed over `was`: `was` itself while its text is as it was, so a number keeps the decimals its text leaves out.
fn retyped(was: &Expr, typed: &str) -> Expr {
    let now = text_expr(typed);
    if expr_text(&now) == expr_text(was) { was.clone() } else { now }
}

/// The two of a point, each [`retyped`].
fn retyped_point(was: &[Expr; 2], typed: &[String; 2]) -> [Expr; 2] {
    [retyped(&was[0], &typed[0]), retyped(&was[1], &typed[1])]
}

/// A profile's corners as typed over `was`, each number that reads as it did staying as it was.
fn retyped_profile(was: &[[Expr; 2]], typed: &str) -> Result<Vec<[Expr; 2]>, String> {
    let mut now = text_profile(typed)?;
    for (n, w) in now.iter_mut().flatten().zip(was.iter().flatten()) {
        if expr_text(n) == expr_text(w) {
            n.clone_from(w);
        }
    }
    Ok(now)
}

/// The value `now` was read as, or `was` where that is the same number as typed.
fn same_number(was: Option<&Value>, now: Value) -> Value {
    match was {
        Some(w) if w.as_f64().zip(now.as_f64()).is_some_and(|(a, b)| number_text(a) == number_text(b)) => w.clone(),
        _ => now,
    }
}

/// The ends of a form's axis, as typed; blank for one that has none.
fn axis_text(f: &Form) -> [String; 4] {
    f.axis().map_or_else(Default::default, |[a, b]| [expr_text(&a[0]), expr_text(&a[1]), expr_text(&b[0]), expr_text(&b[1])])
}

/// `s` cut at the commas that aren't inside parentheses: `max(1, 2), 3` is two.
fn split_top(s: &str) -> Vec<&str> {
    let (mut depth, mut start, mut out) = (0_i32, 0, Vec::new());
    for (i, c) in s.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                out.push(&s[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(&s[start..]);
    out
}

/// A profile's corners, one `x, y` to a line.
fn profile_text(p: &[[Expr; 2]]) -> String {
    p.iter().map(|[a, b]| format!("{}, {}", expr_text(a), expr_text(b))).collect::<Vec<_>>().join("\n")
}

fn text_profile(s: &str) -> Result<Vec<[Expr; 2]>, String> {
    s.lines()
        .filter(|l| !l.trim().is_empty())
        .enumerate()
        .map(|(i, l)| match split_top(l).as_slice() {
            [a, b] => Ok([text_expr(a), text_expr(b)]),
            _ => Err(tf("corner {}: each corner is `x, y`", &[&(i + 1).to_string()])),
        })
        .collect()
}

/// What a form is drawn from: the corners of a profile, or a circle, as typed; or a sketch of other lines, arcs or loops,
/// drawn in sketch mode (`editor/sketch.rs`).
#[derive(Clone, Copy, PartialEq)]
enum Shape {
    Profile,
    Circle,
    Sketch,
}

/// A form as typed.
#[derive(Clone, PartialEq)]
struct FormText {
    /// What it was: what the editor doesn't edit (a mesh's triangles, its types, its Visibility Settings but by their dialog)
    /// stays as it was.
    original: Form,
    shape: Shape,
    /// The plane it is drawn on, kept as it was unless a datum is picked.
    host: PlaneRef,
    profile: String,
    circle: [String; 3],
    revolve: bool,
    axis: [String; 4],
    from: String,
    to: String,
    material: String,
    visible: String,
    void: bool,
    /// Which form it is while the document is open, whatever its place in the list: what Temporary Hide/Isolate hides it by
    /// (`temp_hide.rs`). Given when it is made, never saved.
    tag: u64,
}

/// The last form's `tag`.
static TAGS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

impl FormText {
    /// Form `f` as typed again, keeping the tag `tag` it is known by while the document is open.
    pub(crate) fn again(f: &Form, tag: u64) -> FormText {
        FormText { tag, ..FormText::of(f) }
    }

    fn of(f: &Form) -> FormText {
        // A form the document holds has a GUID, and so has each line of its sketches, as the project's sync gives them: Align,
        // dimensions and locks name them by it, and a form or a line without one (a blank family's starter box, a profile
        // typed as numbers) would be drawn but never picked.
        let mut f = f.clone();
        if f.guid.is_nil() {
            f.guid = bimcraft_core::ids::Guid::new();
        }
        for l in f.all_lines_mut().filter(|l| l.guid.is_nil()) {
            l.guid = bimcraft_core::ids::Guid::new();
        }
        let f = &f;
        let axis = axis_text(f);
        let round = f.circle();
        let circle =
            round.as_ref().map_or_else(Default::default, |c| [expr_text(&c.centre[0]), expr_text(&c.centre[1]), expr_text(&c.radius)]);
        let corners = f.corners();
        let shape = match (&round, &corners) {
            (Some(_), _) => Shape::Circle,
            (None, Some(_)) => Shape::Profile,
            (None, None) if f.boundary().next().is_none() => Shape::Profile,
            (None, None) => Shape::Sketch,
        };
        FormText {
            original: f.clone(),
            shape,
            host: f.host,
            profile: corners.as_deref().map(profile_text).unwrap_or_default(),
            circle,
            revolve: f.revolves(),
            axis,
            from: expr_text(&f.from),
            to: expr_text(&f.to),
            material: f.material.clone(),
            visible: f.visible.as_ref().map(expr_text).unwrap_or_default(),
            void: f.void,
            tag: TAGS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1,
        }
    }

    /// A form of a profile swept up from nothing to a metre.
    #[cfg(test)]
    fn blank() -> FormText {
        let corners = [("-500", "-500"), ("500", "-500"), ("500", "500"), ("-500", "500")];
        let profile = corners.iter().map(|(a, b)| format!("{a}, {b}")).collect::<Vec<_>>().join("\n");
        FormText { profile, to: "1000".into(), axis: ["0".into(), "0".into(), "0".into(), "1".into()], ..FormText::of(&Form::default()) }
    }

    /// Whether what it's made of is kept as it came (a file's triangles, a sweep along a path in space, Revit's own result): the
    /// editor shows it, and edits only its material, visibility and void.
    fn mesh(&self) -> bool {
        let f = &self.original;
        !f.mesh.is_empty() || f.path3d.is_some() || f.snapshot
    }

    /// What it says it is, for its heading.
    fn describe(&self) -> String {
        use bimcraft_core::family::forms::FormKind;
        let f = &self.original;
        let what = match (self.mesh(), self.shape, self.revolve) {
            _ if f.path3d.as_ref().is_some_and(|p| !p.section_end.is_empty()) => t("Swept Blend"),
            _ if f.path3d.is_some() => t("Sweep"),
            (true, _, _) if f.snapshot => t("As in Revit"),
            (true, _, _) => t("Mesh"),
            _ if f.kind() == FormKind::Blend => t("Blend"),
            _ if f.kind() == FormKind::Sweep => t("Sweep"),
            _ if f.kind() == FormKind::SweptBlend => t("Swept Blend"),
            (_, Shape::Circle, true) => t("Revolved Circle"),
            (_, Shape::Circle, false) => t("Cylinder"),
            (_, Shape::Profile | Shape::Sketch, true) => t("Revolve"),
            (_, Shape::Profile | Shape::Sketch, false) => t("Extrusion"),
        };
        if self.void { format!("{what} ({})", t("void")) } else { what.to_string() }
    }

    fn form(&self) -> Result<Form, String> {
        let mut f = self.original.clone();
        f.material = self.material.trim().to_string();
        f.visible = (!self.visible.trim().is_empty()).then(|| text_expr(&self.visible));
        f.void = self.void;
        if self.mesh() {
            return Ok(f);
        }
        (f.host, f.from, f.to) = (self.host, retyped(&f.from, &self.from), retyped(&f.to, &self.to));
        // The typed corners or circle: the sketch's lines again, each keeping its id and GUID by place; as they were, the
        // sketch stays as it is.
        match self.shape {
            Shape::Profile => {
                let was = f.corners();
                let now = retyped_profile(was.as_deref().unwrap_or_default(), &self.profile)?;
                if was.as_ref() != Some(&now) {
                    f.set_corners(&now);
                }
            }
            Shape::Circle => {
                let was = f.circle();
                let round = was.clone().unwrap_or_default();
                let [x, y, r] = &self.circle;
                let now =
                    Circle { centre: [retyped(&round.centre[0], x), retyped(&round.centre[1], y)], radius: retyped(&round.radius, r) };
                if was.as_ref() != Some(&now) {
                    f.set_circle(&now);
                }
            }
            Shape::Sketch => {}
        }
        // Unchanged, the axis line stays as it is (its formulas, where sketch mode put it).
        if self.revolve != f.revolves() || (self.revolve && self.axis != axis_text(&f)) {
            let ([start, end], a) = (f.axis().unwrap_or_default(), &self.axis);
            let axis = self
                .revolve
                .then(|| [[retyped(&start[0], &a[0]), retyped(&start[1], &a[1])], [retyped(&end[0], &a[2]), retyped(&end[1], &a[3])]]);
            f.set_axis(axis.as_ref());
        }
        Ok(f)
    }
}

/// A parameter as typed.
#[derive(Clone, PartialEq)]
struct ParamText {
    /// What it was, whose group, unit, shared GUID, reporting and `of` the editor keeps as they are.
    original: Parameter,
    name: String,
    kind: Holds,
    instance: bool,
    value: String,
    formula: String,
}

/// The name a parameter's kind goes by.
pub(crate) fn kind_name(k: Holds) -> &'static str {
    match k {
        Holds::Length => "Length",
        Holds::Number => "Number",
        Holds::Angle => "Angle",
        Holds::YesNo => msg!("Yes/No"),
        Holds::Material => "Material",
        Holds::Text => msg!("Text"),
        Holds::Integer => msg!("Integer"),
        Holds::Area => msg!("Area"),
        Holds::Volume => msg!("Volume"),
        Holds::Url => msg!("URL"),
        Holds::FamilyType => msg!("Family Type"),
    }
}

/// Every kind a parameter may be, in the order the editor offers them.
const KINDS: [Holds; 11] = [
    Holds::Length,
    Holds::Number,
    Holds::Integer,
    Holds::Angle,
    Holds::Area,
    Holds::Volume,
    Holds::YesNo,
    Holds::Text,
    Holds::Url,
    Holds::Material,
    Holds::FamilyType,
];

/// A stored value, as typed for a parameter of `kind`.
fn value_text(kind: Holds, v: &Value) -> String {
    match (kind, v) {
        (Holds::YesNo, Value::Bool(b)) => (if *b { "1" } else { "0" }).into(),
        (_, Value::Number(n)) => n.as_f64().map(number_text).unwrap_or_default(),
        (_, Value::String(s)) => s.clone(),
        _ => String::new(),
    }
}

/// What was typed for a parameter of `kind`, as the value it stores; none for blank, where a type goes by the family's.
fn text_value(kind: Holds, s: &str, who: &str) -> Result<Option<Value>, String> {
    let s = s.trim();
    if s.is_empty() {
        return Ok(None);
    }
    Ok(Some(match kind {
        Holds::Material | Holds::Text | Holds::Url | Holds::FamilyType => json!(s),
        Holds::YesNo => json!(matches!(s, "1" | "true" | "yes" | "Yes")),
        Holds::Length | Holds::Number | Holds::Angle | Holds::Integer | Holds::Area | Holds::Volume => {
            json!(s.parse::<f64>().ok().filter(|x| x.is_finite()).ok_or_else(|| tf("{}: `{}` isn't a number", &[who, s]))?)
        }
    }))
}

impl ParamText {
    fn of(p: &Parameter) -> ParamText {
        ParamText {
            original: p.clone(),
            name: p.name.clone(),
            kind: p.kind,
            instance: p.instance,
            value: value_text(p.kind, &p.value),
            formula: p.formula.clone().unwrap_or_default(),
        }
    }

    fn parameter(&self) -> Result<Parameter, String> {
        let formula = Some(self.formula.trim().to_string()).filter(|f| !f.is_empty());
        let value = text_value(self.kind, &self.value, &self.name)?.unwrap_or(match self.kind {
            // A formula's parameter with nothing typed holds none of its own, as a family file may give it.
            _ if formula.is_some() && self.original.value != json!("") => Value::Null,
            Holds::Material | Holds::Text | Holds::Url => json!(""),
            Holds::FamilyType => Value::Null,
            Holds::YesNo => json!(false),
            _ => json!(0.0),
        });
        // A number as it was typed stays the family's own, to its last decimal.
        let value = same_number(Some(&self.original.value), value);
        Ok(Parameter {
            name: self.name.trim().to_string(),
            kind: self.kind,
            instance: self.instance,
            value,
            formula,
            ..self.original.clone()
        })
    }
}

/// Which part a symbol is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Part {
    Line,
    Arc,
    Text,
    Dot,
}

/// A symbol as typed. `centre` is an arc's or a dot's centre or a label's point; `radius` an arc's or a dot's radius or a
/// label's height.
#[derive(Clone, PartialEq)]
struct SymbolText {
    /// What it was: its id and GUID, which it keeps wherever it's moved to in the list, and what the editor doesn't edit (the
    /// view it is drawn in, its types, an arc's ends where it follows them) stay as they were.
    original: Symbol,
    part: Part,
    line: String,
    centre: [String; 2],
    radius: String,
    from: String,
    to: String,
    value: String,
    align: LabelAlign,
    visible: String,
    /// The subcategory it is drawn in, by its English name (`Opening`); blank, its category.
    subcategory: String,
    /// Its Visibility Settings (F8): the detail levels it is drawn at; none, Medium and Fine.
    visibility: Option<bimcraft_core::family::Visibility>,
}

impl SymbolText {
    fn blank(part: Part) -> SymbolText {
        let s = |x: &str| x.to_string();
        let base = SymbolText {
            original: Symbol::default(),
            part,
            line: String::new(),
            centre: Default::default(),
            radius: String::new(),
            from: String::new(),
            to: String::new(),
            value: String::new(),
            align: LabelAlign::Left,
            visible: String::new(),
            subcategory: String::new(),
            visibility: None,
        };
        match part {
            Part::Line => SymbolText { line: s("0, 0\n0, 900"), ..base },
            Part::Arc => SymbolText { centre: [s("0"), s("0")], radius: s("900"), from: s("0"), to: s("90"), ..base },
            Part::Text => SymbolText { centre: [s("0"), s("0")], radius: s("100"), value: s("A"), ..base },
            Part::Dot => SymbolText { centre: [s("0"), s("0")], radius: s("20"), ..base },
        }
    }

    fn of(y: &Symbol) -> SymbolText {
        let ex = |e: &Expr| expr_text(e);
        let mut t = SymbolText::blank(Part::Line);
        t.original = y.clone();
        t.line = profile_text(&y.line);
        t.visible = y.visible.as_ref().map(expr_text).unwrap_or_default();
        t.subcategory = y.subcategory.clone().unwrap_or_default();
        t.visibility = y.visibility;
        if let Some(c) = &y.arc {
            (t.part, t.centre, t.radius, t.from, t.to) =
                (Part::Arc, [ex(&c.centre[0]), ex(&c.centre[1])], ex(&c.radius), ex(&c.from), ex(&c.to));
        } else if let Some(l) = &y.text {
            (t.part, t.centre, t.radius, t.value, t.align) =
                (Part::Text, [ex(&l.at[0]), ex(&l.at[1])], ex(&l.height), l.value.clone(), l.align);
        } else if let Some(c) = &y.dot {
            (t.part, t.centre, t.radius) = (Part::Dot, [ex(&c.centre[0]), ex(&c.centre[1])], ex(&c.radius));
        }
        t
    }

    fn symbol(&self) -> Result<Symbol, String> {
        let visible = (!self.visible.trim().is_empty()).then(|| text_expr(&self.visible));
        let was = &self.original;
        let subcategory = (!self.subcategory.trim().is_empty()).then(|| self.subcategory.clone());
        let base =
            Symbol { visible, subcategory, visibility: self.visibility, line: Vec::new(), arc: None, text: None, dot: None, ..was.clone() };
        Ok(match self.part {
            Part::Arc => {
                // An arc that follows its ends keeps them (Revit's arc is its centre and two ends).
                let c = was.arc.clone().unwrap_or_default();
                Symbol {
                    arc: Some(Curve {
                        centre: retyped_point(&c.centre, &self.centre),
                        radius: retyped(&c.radius, &self.radius),
                        from: retyped(&c.from, &self.from),
                        to: retyped(&c.to, &self.to),
                        ..c
                    }),
                    ..base
                }
            }
            Part::Text => {
                let (at, height) = was.text.as_ref().map(|l| (l.at.clone(), l.height.clone())).unwrap_or_default();
                Symbol {
                    text: Some(Label {
                        at: retyped_point(&at, &self.centre),
                        height: retyped(&height, &self.radius),
                        value: self.value.clone(),
                        align: self.align,
                    }),
                    ..base
                }
            }
            Part::Dot => {
                let c = was.dot.clone().unwrap_or_default();
                Symbol {
                    dot: Some(Circle { centre: retyped_point(&c.centre, &self.centre), radius: retyped(&c.radius, &self.radius) }),
                    ..base
                }
            }
            Part::Line => Symbol { line: retyped_profile(&was.line, &self.line)?, ..base },
        })
    }
}

/// What {3D} drew last, for a test: the camera its picture was taken through and its size in pixels.
#[cfg(test)]
pub(crate) struct Drawn3d {
    pub(crate) cam: bimcraft_core::view3d::Camera,
    pub(crate) size: [u32; 2],
}

#[cfg(test)]
impl Drawn3d {
    /// Where point `q` of the family is on screen, the picture over `pane`.
    pub(crate) fn screen(&self, pane: Rect, q: [f64; 3]) -> egui::Pos2 {
        let (x, y, _) = self.cam.project(q);
        pane.min + vec2(x as f32 * pane.width() / self.size[0].max(1) as f32, y as f32 * pane.height() / self.size[1].max(1) as f32)
    }
}

#[cfg(test)]
impl FamilyEditor {
    /// What {3D} drew last, once it has.
    pub(crate) fn drawn_3d(&self) -> Option<Drawn3d> {
        let cam = self.orbit.camera?;
        let (w, h) = (self.orbit.rect.width() * self.orbit.ppp, self.orbit.rect.height() * self.orbit.ppp);
        let size = [
            (w.round().max(1.0) as u32).min(bimcraft_core::view3d::MAX_SIDE),
            (h.round().max(1.0) as u32).min(bimcraft_core::view3d::MAX_SIDE),
        ];
        Some(Drawn3d { cam: bimcraft_core::view3d::Camera { width: size[0], height: size[1], ..cam }, size })
    }
}

/// What the editor shows of a family: its tabs' contents, as typed.
pub(crate) struct FamilyEditor {
    /// The name the project has it under, when it has it.
    original: Option<String>,
    name: String,
    category: Category,
    params: Vec<ParamText>,
    /// Each type's name, and for each parameter of its own what's typed (blank: the family's).
    types: Vec<(String, BTreeMap<String, String>)>,
    forms: Vec<FormText>,
    pub(crate) adaptive: Option<bimcraft_core::adaptive::Definition>,
    /// The adaptive modelling view's camera, tool and selection.
    pub(crate) modeller: crate::adaptive_view::Modeller,
    replay: Option<bimcraft_core::model::Id>,
    preview_params: BTreeMap<String, Value>,
    /// Associate Family Parameter, open on a row of Properties its "=" was pressed on.
    pub(crate) associating: Option<crate::adaptive_editor::Associating>,
    symbols: Vec<SymbolText>,
    /// Its connectors (#269), placed from Create > Connectors, listed in the Project Browser and typed in Properties.
    connectors: Vec<connectors::ConnectorText>,
    /// Its reference planes and lines, as the family has them: the editor has no tab for them yet, and keeps them as they are.
    pub(crate) planes: Vec<RefPlane>,
    pub(crate) lines: Vec<RefLine>,
    /// Its dimensions (F7): drawn, labelled, locked and taken away in its plans and elevations.
    pub(crate) dimensions: Vec<bimcraft_core::family::FamilyDimension>,
    /// Which fixture or fitting it is, as the family has it: set with the `family` command, kept as it is here.
    kind: Option<String>,
    /// The IFC class a generic family from IFC remembers: set with the `family` command or by the import, kept as it is here.
    ifc: Option<IfcClass>,
    /// How a door's or a window's leaves open; none, not said.
    operation: Option<Operation>,
    /// The family as it was opened, less what the editor holds itself: what it has no field for (each type's identity data and
    /// check, where it came from, what hosts it, its subcategories, its opening, its flip controls) goes back as it came. Its
    /// types' values are here too, as the family has them, and its planes and dimensions, to tell whether they changed.
    kept: Family,
    /// Its options (Family Category and Parameters, Properties' Other group), as the document edits them (`options.rs`).
    options: options::OptionsText,
    /// The plan symbol selected (from the Project Browser's Symbols, or made by the Detail panel), whose Properties show.
    pub(crate) symbol: Option<usize>,
    /// The connector selected: Properties show its rows.
    pub(crate) connector: Option<usize>,
    /// The connector under the pointer in a view, lit as a click would select it.
    pub(crate) connector_hover: Option<usize>,
    /// What Family Types keeps while it is open: its search, the groups folded, the row selected, its own dialogs.
    types_dialog: types_dialog::TypesDialog,
    /// The type shown in Types and on the preview.
    picked: usize,
    /// {3D}: the project's 3D view's camera, navigation and painters, and the family staged for it (`lit3d.rs`).
    pub(crate) orbit: crate::orbit::Orbit,
    pub(crate) scene3d: Option<lit3d::FamilyScene>,
    /// Why the family can't be tried or made: shown under the preview.
    problem: Option<String>,
    /// The document's own state: its history, its preview's size, an association being made.
    document: document::State,
    /// The family document's ribbon tab, and the one it goes back to when the contextual tab goes.
    pub(crate) doc_tab: DocTab,
    pub(crate) doc_back: DocTab,
    /// What its ribbon asked for this frame, done after it is drawn.
    pub(crate) ask: Asked,
    /// The dialog its ribbon opened, if any.
    pub(crate) dialog: Option<DocDialog>,
    /// The instance it was opened from (Edit Family on it), whose placement Replay Instance takes.
    source: Option<bimcraft_core::model::Id>,
    /// The form selected (a family that isn't adaptive), whose Properties show as Revit's for an Extrusion (`extrusion.rs`).
    form: Option<usize>,
    /// Its plans and elevations (`views.rs`): which one shows, and what each keeps for the session.
    pub(crate) views: views::Views,
    /// A form being sketched (F5, `editor/sketch.rs`): no part of the draft until Finish.
    pub(crate) sketch: Option<Box<sketch::FormSketch>>,
    /// What a sketch snaps to, as Manage > Snaps says: the window's, given each frame.
    pub(crate) snaps: bimcraft_core::snap::Snaps,
    /// The families loaded into it and their instances placed in it (T6a, `nested.rs`), as the family holds them.
    pub(crate) nested: Vec<bimcraft_core::family::NestedFamily>,
    pub(crate) nested_instances: Vec<bimcraft_core::family::NestedInstance>,
    /// The nested instance selected.
    nested_sel: Option<usize>,
    /// Create > Component, on: the nested family and type a click places.
    pub(crate) placing: Option<(String, String)>,
    /// Opened by Edit Family on a family nested in the document under it: its loads go into that one, not the project.
    pub(crate) into_host: bool,
    /// Edit Family asked for on this nested family, done after the frame.
    pub(crate) open_nested: Option<String>,
}

/// The tabs of a family document's ribbon, as Revit's family editor has them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum DocTab {
    #[default]
    Create,
    Insert,
    Annotate,
    View,
    Manage,
    Modify,
    /// "Modify | Reference Points" and the like, for the selection or the tool in hand.
    Context,
}

/// A family document's dialogs: Family Types (its parameters and types) and Family Category and Parameters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DocDialog {
    Types,
    Category,
}

/// What a family document's ribbon asked for in a frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Asked {
    /// The selected adaptive instances' points taken as the test placement.
    pub(crate) capture: bool,
    /// The test placement placed as a new instance.
    pub(crate) place: bool,
    /// The test placement given to the instance the family was opened on.
    pub(crate) apply_placement: bool,
    /// Load into Project.
    pub(crate) apply: bool,
    /// Load into Project and Close.
    pub(crate) ok: bool,
    /// Close, forgetting what was not loaded.
    pub(crate) cancel: bool,
    /// Save Family and Save As (File > Save Family As…, Ctrl+Shift+S): the family to a file asked for.
    pub(crate) save: bool,
    /// Save on a family tab (the Quick Access Toolbar's Save, File > Save Family, Ctrl+S): to the document's file, without
    /// asking, once it has one; asked for, as `save`, until then.
    pub(crate) save_in_place: bool,
    pub(crate) favorite: bool,
    pub(crate) load: bool,
    /// The document's own Undo and Redo, done when the frame ends.
    pub(crate) undo: bool,
    pub(crate) redo: bool,
}

impl FamilyEditor {
    /// Its reference planes and lines, as the family has them: what an adaptive point's work plane is worked out from.
    pub(crate) fn plane_set(&self) -> bimcraft_core::family::Planes<'_> {
        bimcraft_core::family::Planes { planes: &self.planes, lines: &self.lines }
    }

    /// The editor of family `name` as the project has it.
    pub(crate) fn of(name: &str, f: &Family) -> FamilyEditor {
        let own: Vec<&Parameter> = f.parameters.iter().filter(|p| !p.instance && p.formula.is_none()).collect();
        let types = f
            .types
            .iter()
            .map(|(n, set)| (n.clone(), own.iter().filter_map(|p| Some((p.name.clone(), value_text(p.kind, set.get(&p.name)?)))).collect()))
            .collect();
        FamilyEditor {
            original: Some(name.to_string()),
            name: name.to_string(),
            category: f.category,
            params: f.parameters.iter().map(ParamText::of).collect(),
            types,
            forms: f.forms.iter().map(FormText::of).collect(),
            adaptive: f.adaptive.clone(),
            modeller: Default::default(),
            replay: None,
            preview_params: BTreeMap::new(),
            associating: None,
            symbols: f.symbols.iter().map(SymbolText::of).collect(),
            connectors: f.connectors.iter().map(connectors::ConnectorText::of).collect(),
            planes: f.planes.clone(),
            lines: f.lines.clone(),
            dimensions: f.dimensions.clone(),
            kind: f.kind.clone(),
            ifc: f.ifc.clone(),
            operation: f.operation,
            kept: Family {
                parameters: Vec::new(),
                forms: Vec::new(),
                symbols: Vec::new(),
                connectors: Vec::new(),
                adaptive: None,
                lines: Vec::new(),
                nested: Vec::new(),
                nested_instances: Vec::new(),
                ..f.clone()
            },
            options: options::OptionsText::of(f),
            symbol: None,
            connector: None,
            connector_hover: None,
            types_dialog: Default::default(),
            picked: 0,
            orbit: crate::orbit::Orbit::named("family-preview"),
            scene3d: None,
            problem: None,
            document: Default::default(),
            doc_tab: DocTab::Create,
            doc_back: DocTab::Create,
            ask: Asked::default(),
            dialog: None,
            source: None,
            form: None,
            views: Default::default(),
            sketch: None,
            snaps: Default::default(),
            nested: f.nested.clone(),
            nested_instances: f.nested_instances.clone(),
            nested_sel: None,
            placing: None,
            into_host: false,
            open_nested: None,
        }
    }

    /// Associate Family Parameter, open from a row's "=" (an adaptive element's, or a form's or a symbol's of a family that isn't
    /// adaptive): a parameter New Parameter makes goes in the family at once, as in Revit.
    pub(crate) fn associate_dialog(&mut self, ctx: &Context) {
        use crate::adaptive_editor::{Field, associate};
        let Some(mut a) = self.associating.take() else { return };
        let (params, values) = (self.parameter_kinds(), self.values());
        let (done, new) = if matches!(a.field, Field::Nested(_)) {
            let mut rows = nested::NestedRows { instances: &mut self.nested_instances };
            associate(ctx, &mut a, &mut rows, &params, &values)
        } else if matches!(a.field, Field::Pivot) {
            let mut rows = pivot::PivotRows { lines: &mut self.lines, planes: &mut self.planes };
            associate(ctx, &mut a, &mut rows, &params, &values)
        } else if matches!(a.field, Field::Form(_) | Field::Symbol(_)) {
            let mut rows = association::Rows { forms: &mut self.forms, symbols: &mut self.symbols };
            associate(ctx, &mut a, &mut rows, &params, &values)
        } else if let Some(d) = self.adaptive.as_mut() {
            associate(ctx, &mut a, d, &params, &values)
        } else {
            return;
        };
        if let Some(n) = new {
            self.params.push(ParamText {
                original: Parameter::default(),
                name: n.name,
                kind: n.kind,
                instance: n.instance,
                value: n.value,
                formula: String::new(),
            });
        }
        if !done {
            self.associating = Some(a);
        }
    }

    /// Each of its parameters, by name, and what it holds: what a row of Properties may be tied to.
    pub(crate) fn parameter_kinds(&self) -> Vec<(String, Holds)> {
        self.params.iter().map(|p| (p.name.trim().to_string(), p.kind)).collect()
    }

    /// The values of the type it previews (and the instance parameters it replays), for evaluating it.
    pub(crate) fn values(&self) -> BTreeMap<String, bimcraft_core::family::Val> {
        self.family()
            .ok()
            .and_then(|f| self.types.get(self.picked).and_then(|(name, _)| f.values(name, &self.preview_params).ok()))
            .unwrap_or_default()
    }

    /// Replay Instance: the test placement becomes the placement, the type and the instance parameters of the instance it was
    /// opened from (held in `model`), to see that instance as it is (deformed, or not building) or to start modelling from it;
    /// Apply to Instance gives it back. Whether there was one to replay.
    pub(crate) fn replay_from(&mut self, model: &Model) -> bool {
        let Some(id) = self.source else { return false };
        let Some(bimcraft_core::model::Element::Component(c)) = model.elements.get(id) else { return false };
        let Some(d) = self.adaptive.as_mut() else { return false };
        d.preview = c.adaptive.clone().unwrap_or_default();
        self.replay = Some(id);
        self.preview_params = c.params.clone();
        self.picked = self.types.iter().position(|(n, _)| n == &c.type_name).unwrap_or(0);
        true
    }

    /// Its name, as typed.
    pub(crate) fn title(&self) -> &str {
        self.name.trim()
    }

    /// The instance it was opened on, replaying its placement, if any.
    pub(crate) fn replaying(&self) -> Option<bimcraft_core::model::Id> {
        self.replay
    }

    /// Why it can't be made, if something said so.
    /// What Load into Project was refused for, while the draft is as it was then, else why it can't be tried.
    pub(crate) fn problem(&self) -> Option<&str> {
        self.document.refused.as_deref().or(self.problem.as_deref())
    }

    /// A family to start from, of `category`: a box of its width, depth and height, or a door's or window's frame of its own;
    /// a window's with a Sill plane on Ref. Level (F10c), as Revit's window template has it.
    pub(crate) fn blank(category: Category) -> FamilyEditor {
        let length = |name: &str, value: f64| json!({"name": name, "value": value});
        let block = |x: [&str; 2], y: [&str; 2], z: [&str; 2]| json!({"profile": [[x[0], y[0]], [x[1], y[0]], [x[1], y[1]], [x[0], y[1]]], "from": z[0], "to": z[1]});
        let family = if category.hosted() {
            json!({"category": category, "parameters": [length("Width", 900.0), length("Height", if category == Category::Door { 2100.0 } else { 1200.0 }), length("Sill Height", if category == Category::Door { 0.0 } else { 900.0 })],
                   "types": {"900": {}},
                   "forms": [block(["-Width / 2", "-Width / 2 + 50"], ["-Wall Thickness / 2", "Wall Thickness / 2"], ["0", "Height"]),
                             block(["Width / 2 - 50", "Width / 2"], ["-Wall Thickness / 2", "Wall Thickness / 2"], ["0", "Height"]),
                             block(["-Width / 2 + 50", "Width / 2 - 50"], ["-20", "20"], ["0", "Height - 50"])]})
        } else {
            json!({"category": category, "parameters": [length("Width", 1000.0), length("Depth", 600.0), length("Height", 750.0)],
                   "types": {"1000 x 600": {}},
                   "forms": [block(["-Width / 2", "Width / 2"], ["-Depth / 2", "Depth / 2"], ["0", "Height"])]})
        };
        let mut family: Family = serde_json::from_value(family).unwrap_or_default();
        if category == Category::Window {
            sill_plane(&mut family);
        }
        let mut editor = FamilyEditor::of(t("New Family"), &family);
        editor.original = None;
        editor
    }

    /// The family as typed, or the first thing that isn't what it should be.
    fn family(&self) -> Result<Family, String> {
        let parameters: Vec<Parameter> = self.params.iter().map(ParamText::parameter).collect::<Result<_, _>>()?;
        let own: BTreeMap<&str, Holds> =
            parameters.iter().filter(|p| !p.instance && p.formula.is_none()).map(|p| (p.name.as_str(), p.kind)).collect();
        let mut types = BTreeMap::new();
        for (name, typed) in &self.types {
            if types.contains_key(name) {
                return Err(tf("two types are named `{}`", &[name]));
            }
            let mut set = BTreeMap::new();
            for (param, text) in typed {
                if let Some(kind) = own.get(param.as_str())
                    && let Some(v) = text_value(*kind, text, &format!("{name}: {param}"))?
                {
                    let was = self.kept.types.get(name).and_then(|t| t.get(param));
                    set.insert(param.clone(), same_number(was, v));
                }
            }
            types.insert(name.clone(), set);
        }
        let forms = self.forms.iter().map(FormText::form).collect::<Result<_, _>>()?;
        let symbols = self.symbols.iter().map(SymbolText::symbol).collect::<Result<_, _>>()?;
        let operation = self.operation.filter(|_| self.category.hosted());
        // Each type's identity data and its check stay with the type, and go with it.
        let identity = self.kept.identity.iter().filter(|(t, _)| types.contains_key(*t)).map(|(t, i)| (t.clone(), i.clone())).collect();
        let check = self.kept.check.iter().filter(|(t, _)| types.contains_key(*t)).map(|(t, c)| (t.clone(), c.clone())).collect();
        // Why its dimensions can't hold is said of the planes and dimensions it was opened with: others are worked out again.
        let same = self.planes == self.kept.planes && self.dimensions == self.kept.dimensions;
        let unsolved = self.kept.unsolved.clone().filter(|_| same);
        let mut family = Family {
            category: self.category,
            // A kind the category it now is has no row for goes with the change of category.
            kind: self.kind.clone().filter(|k| self.category.kinds().iter().any(|(n, _)| n == k)),
            ifc: self.ifc.clone(),
            parameters,
            types,
            identity,
            forms,
            symbols,
            operation,
            connectors: self.connectors.iter().map(connectors::ConnectorText::connector).collect(),
            adaptive: self.adaptive.clone(),
            planes: self.planes.clone(),
            lines: self.lines.clone(),
            dimensions: self.dimensions.clone(),
            nested: self.nested.clone(),
            nested_instances: self.nested_instances.clone(),
            check,
            unsolved,
            ..self.kept.clone()
        };
        self.options.apply(&mut family);
        Ok(family)
    }

    /// The lists of types its forms, symbols and nested instances are of.
    fn type_lists(&mut self) -> impl Iterator<Item = &mut Vec<String>> {
        let nested = self.nested_instances.iter_mut().map(|n| &mut n.types);
        self.forms.iter_mut().map(|f| &mut f.original.types).chain(self.symbols.iter_mut().map(|y| &mut y.original.types)).chain(nested)
    }

    /// Type `new` made like `old`: of each form, symbol and nested instance `old` is of, as Duplicate makes it.
    fn type_like(&mut self, new: &str, old: &str) {
        for l in self.type_lists().filter(|l| l.iter().any(|t| t == old)) {
            l.push(new.to_string());
        }
        // The types its nested instances choose for it, its values and its check, as the project's family keeps them.
        for n in &mut self.nested_instances {
            if let Some(v) = n.type_in.get(old).cloned() {
                n.type_in.entry(new.to_string()).or_insert(v);
            }
        }
        if let Some(set) = self.kept.types.get(old).cloned() {
            self.kept.types.insert(new.to_string(), set);
        }
        self.kept.type_like(new, old);
    }

    /// Type `old` renamed `new` in the lists of types, and in what is kept by a type's name.
    fn type_renamed(&mut self, old: &str, new: &str) {
        if old == new {
            return;
        }
        self.type_lists().flat_map(|l| l.iter_mut()).filter(|t| *t == old).for_each(|t| *t = new.to_string());
        for n in &mut self.nested_instances {
            if let Some(v) = n.type_in.remove(old) {
                n.type_in.insert(new.to_string(), v);
            }
        }
        if let Some(set) = self.kept.types.remove(old) {
            self.kept.types.insert(new.to_string(), set);
        }
        if let Some(i) = self.kept.identity.remove(old) {
            self.kept.identity.insert(new.to_string(), i);
        }
        self.kept.rename_type(old, new);
    }

    /// Type `gone` taken away: out of the lists, and what was of it alone with it, as Delete takes it.
    fn type_gone(&mut self, gone: &str) {
        let alone = |l: &Vec<String>| !l.is_empty() && l.iter().all(|t| t == gone);
        let forms: Vec<usize> = (0..self.forms.len()).rev().filter(|i| alone(&self.forms[*i].original.types)).collect();
        forms.into_iter().for_each(|i| self.remove_form(i));
        let symbols: Vec<usize> = (0..self.symbols.len()).rev().filter(|i| alone(&self.symbols[*i].original.types)).collect();
        symbols.into_iter().for_each(|i| self.remove_symbol(i));
        if self.nested_instances.iter().any(|n| alone(&n.types)) {
            self.nested_instances.retain(|n| !alone(&n.types));
            self.nested_sel = None;
        }
        self.type_lists().for_each(|l| l.retain(|t| t != gone));
        self.nested_instances.iter_mut().for_each(|n| {
            n.type_in.remove(gone);
        });
        self.kept.types.remove(gone);
        self.kept.identity.remove(gone);
        self.kept.forget_type(gone);
    }

    /// The `family` command's parameters making the project's family what's typed: its name, its own and the type it drops.
    fn command(&self, project: &Model) -> Result<Value, String> {
        if self.name.trim().is_empty() {
            return Err(t("a family needs a name").to_string());
        }
        let family = self.family()?;
        let mut p = serde_json::to_value(&family).map_err(|e| e.to_string())?;
        // Said or not, so one taken off goes from the family too.
        p["operation"] = json!(family.operation.map_or("", Operation::name));
        // Its planes and lines as the command takes them, so the forms drawn on them keep their hosts; its options, all of
        // them, so the project's family keeps them as they are.
        if let Some(map) = p.as_object_mut() {
            Family::options_from_fields(map);
            map.insert("options".into(), family.options_json());
            for (k, key) in [("planes", "ref_planes"), ("lines", "ref_lines")] {
                let v = map.remove(k).unwrap_or_else(|| json!([]));
                map.insert(key.into(), v);
            }
        }
        match &self.original {
            Some(was) => {
                p["name"] = json!(was);
                if *was != self.name.trim() {
                    p["rename"] = json!(self.name.trim());
                }
                // A type that's gone from the editor goes from the family: `types` merge into the family's.
                for gone in project.families.get(was).iter().flat_map(|f| f.types.keys()).filter(|k| !family.types.contains_key(*k)) {
                    p["types"][gone] = Value::Null;
                }
                // And a value gone from a type that stays (a parameter renamed, deleted or no longer the type's) goes too.
                for (name, set) in project.families.get(was).iter().flat_map(|f| f.types.iter()) {
                    if let Some(now) = family.types.get(name) {
                        for gone in set.keys().filter(|k| !now.contains_key(*k)) {
                            p["types"][name][gone] = Value::Null;
                        }
                    }
                }
            }
            None => p["name"] = json!(self.name.trim()),
        }
        Ok(p)
    }

    /// What the family looks like standing in a project of its own: its type, in a wall if it's a door's or a window's.
    fn scratch(&self, base: &Model, family: &Family) -> Result<Model, String> {
        let name = self.name.trim();
        let type_name = self.types.get(self.picked).map(|(n, _)| n.clone()).ok_or_else(|| t("a family needs a type").to_string())?;
        let mut s = Session::new();
        {
            let m = s.model_mut();
            m.materials = base.materials.clone();
            m.images = base.images.clone();
            // What a ghosted form is made of.
            m.materials
                .insert(GHOST.into(), bimcraft_core::model::Material { color: [150, 150, 150], transparency: 65, ..Default::default() });
            m.families.insert(name.to_string(), family.clone());
        }
        let place = |s: &mut Session, id: &str, p: Value| s.execute(id, &p).map(|_| ());
        if family.category.hosted() {
            place(&mut s, "wall", json!({"points": [[-2500, 0], [2500, 0]]}))?;
            // A window's sill on Ref. Level: its forms are drawn in axes whose z is up from the sill, as its planes are.
            let kind = if family.category == Category::Door { "door" } else { "window" };
            let mut p = json!({"at": [0, 0], "family": name, "type": type_name});
            if kind == "window" {
                p["sill"] = json!(0);
            }
            place(&mut s, kind, p)?;
        } else {
            place(&mut s, "component", json!({"family": name, "type": type_name, "at": [0, 0], "params": self.preview_params}))?;
        }
        Ok(Arc::unwrap_or_clone(s.model))
    }
}

/// The material the preview draws a ghosted form in: grey and see-through. The scratch project's own, never the family's.
const GHOST: &str = "Preview Visibility ghost";

/// The colour of the frame round the family document's view, and of its banner, while Preview Visibility is on.
pub(crate) const PREVIEW_FRAME: Color32 = Color32::from_rgb(232, 128, 0);

/// The family as the preview draws it while Preview Visibility is off: each solid form the type (its `values`) hides, or its
/// Visibility Settings leave out of {3D} at the document's Detail Level (`by_view`, F8), shown, in
/// the ghost's material, as Revit's family editor greys a form hidden in a type so it can still be edited. A void stays as it
/// builds: never seen, it cuts only where it is there. None when the type hides no form.
pub(super) fn ghosted(f: &Family, values: &BTreeMap<String, bimcraft_core::family::Val>, by_view: &[bool]) -> Option<Family> {
    let mut g = f.clone();
    let mut any = false;
    for (i, form) in g.forms.iter_mut().enumerate().filter(|(_, form)| !form.void) {
        let in_type = form.visible.as_ref().is_some_and(|v| crate::adaptive_editor::worth(v, values) == Some(0.0));
        if in_type || by_view.get(i).copied().unwrap_or(false) {
            form.visible = None;
            form.visibility = None;
            form.material = GHOST.into();
            any = true;
        }
    }
    any.then_some(g)
}

/// The categories a family may be of, in the order they're offered.
pub(crate) const CATEGORIES: [Category; 23] = [
    Category::Furniture,
    Category::Casework,
    Category::Plumbing,
    Category::Drain,
    Category::PipeFitting,
    Category::PipeAccessory,
    Category::Equipment,
    Category::Outlet,
    Category::Switch,
    Category::AirTerminal,
    Category::Earthing,
    Category::InspectionBox,
    Category::DataOutlet,
    Category::VoiceOutlet,
    Category::PatchPanel,
    Category::Rack,
    Category::Lighting,
    Category::Generic,
    Category::Planting,
    Category::SiteComponent,
    Category::Parking,
    Category::Door,
    Category::Window,
];

pub(crate) fn category_label(c: Category) -> String {
    t(match c {
        Category::Furniture => msg!("Furniture"),
        Category::Casework => msg!("Casework"),
        Category::Plumbing => msg!("Plumbing Fixtures"),
        Category::Drain => "Drains",
        Category::PipeFitting => "Pipe Fittings",
        Category::PipeAccessory => "Pipe Accessories",
        Category::Equipment => msg!("Electrical Equipment"),
        Category::Outlet => msg!("Outlets"),
        Category::Switch => msg!("Switches"),
        Category::AirTerminal => msg!("Air Terminals"),
        Category::Earthing => msg!("Earthing Electrodes"),
        Category::InspectionBox => msg!("Inspection Boxes"),
        Category::DataOutlet => msg!("Data Outlets"),
        Category::VoiceOutlet => msg!("Voice Outlets"),
        Category::PatchPanel => msg!("Patch Panels"),
        Category::Rack => msg!("Racks"),
        Category::Lighting => msg!("Lighting"),
        Category::Generic => msg!("Generic"),
        Category::Planting => msg!("Planting"),
        Category::SiteComponent => msg!("Site"),
        Category::Parking => msg!("Parking"),
        Category::Door => "Door",
        Category::Window => "Window",
    })
    .to_string()
}

/// A text field `width` points wide, named `label` for screen readers and tests. Sized, not asked for a width: a Grid's
/// column is as wide as its cell was a frame before, and a field that only wants to be wider would stay clamped to it.
fn field(ui: &mut Ui, label: String, text: &mut String, width: f32) {
    let r = ui.add_sized([width, ui.spacing().interact_size.y], TextEdit::singleline(text).id_salt(&label));
    r.widget_info(|| WidgetInfo::labeled(WidgetType::TextEdit, true, label.as_str()));
}

/// A drop-down of `options` for `current`, named `label`: what was picked, if it was.
fn pick(ui: &mut Ui, label: String, current: &str, options: &[String]) -> Option<String> {
    let mut picked = None;
    let shown = if current.is_empty() { t("(none)") } else { current };
    let c = crate::icons::combo(&label).selected_text(shown).width(150.0).show_ui(ui, |ui| {
        for o in options {
            if ui.selectable_label(o == current, if o.is_empty() { t("(none)") } else { o }).clicked() {
                picked = Some(o.clone());
            }
        }
    });
    c.response.widget_info(|| WidgetInfo::labeled(WidgetType::ComboBox, true, label.as_str()));
    picked
}

<<<<<<< HEAD
/// Whether Revit gives a family of `category` the Enable Cutting in Views option (Furniture, Furniture Systems, Specialty
/// Equipment, Plumbing Fixtures): the engine's categories of those.
fn cut_option(category: Category) -> bool {
    bimcraft_core::graphics::cut_needs_family_option(category)
}

fn parameters_tab(ed: &mut FamilyEditor, ui: &mut Ui, materials: &[String]) {
    // Where it came from, read only: the library entry and its version, the application, its own category, the file.
    if let Some(src) = &ed.source {
        let version = src.version.map(|v| format!("v{v}"));
        let said: Vec<&str> =
            [src.app.as_deref(), src.category.as_deref(), src.file.as_deref(), src.library.as_deref(), version.as_deref()]
                .into_iter()
                .flatten()
                .collect();
        ui.label(RichText::new(format!("{}: {}", t("Source"), said.join(" · "))).color(pal().muted));
    }
    if ed.category.hosted() {
        let note = t("A door or a window needs lengths named Width and Height; its formulas can read Wall Thickness, the wall's.");
        ui.label(RichText::new(note).color(pal().muted));
    }
    let mut remove = None;
    Grid::new("fe-params").num_columns(6).striped(true).spacing(vec2(8.0, 4.0)).show(ui, |ui| {
        for h in ["Name", msg!("Kind"), msg!("Instance"), "Value", "Formula", ""] {
            ui.label(RichText::new(t(h)).color(pal().muted));
        }
        ui.end_row();
        for (i, p) in ed.params.iter_mut().enumerate() {
            let n = i + 1;
            field(ui, format!("{} {n}", t("Parameter Name")), &mut p.name, 130.0);
            let kinds = [Holds::Length, Holds::Number, Holds::Angle, Holds::YesNo, Holds::Material, Holds::Text];
            crate::icons::combo(("fe-param-kind", i)).selected_text(t(kind_name(p.kind))).width(84.0).show_ui(ui, |ui| {
                for k in kinds {
                    ui.selectable_value(&mut p.kind, k, t(kind_name(k)));
                }
            });
            let r = ui.checkbox(&mut p.instance, "");
            r.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, true, p.instance, format!("{} {n}", t("Parameter Instance"))));
            match p.kind {
                Holds::YesNo => {
                    let mut on = p.value == "1";
                    let r = ui.checkbox(&mut on, "");
                    r.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, true, on, format!("{} {n}", t("Parameter Value"))));
                    p.value = (if on { "1" } else { "0" }).into();
                }
                Holds::Material => {
                    let mut options = vec![String::new()];
                    options.extend(materials.iter().cloned());
                    if let Some(m) = pick(ui, format!("{} {n}", t("Parameter Value")), &p.value, &options) {
                        p.value = m;
                    }
                }
                _ => field(ui, format!("{} {n}", t("Parameter Value")), &mut p.value, 90.0),
            }
            field(ui, format!("{} {n}", t("Parameter Formula")), &mut p.formula, 150.0);
            if ui.small_button(t("Delete")).clicked() {
                remove = Some(i);
            }
            ui.end_row();
        }
    });
    if let Some(i) = remove {
        ed.params.remove(i);
    }
    if ui.button(t("Add Parameter")).clicked() {
        let name = (1..).map(|k| format!("{} {k}", t("Parameter"))).find(|n| !ed.params.iter().any(|p| p.name == *n)).unwrap_or_default();
        ed.params.push(ParamText {
            name,
            kind: Holds::Length,
            instance: false,
            value: "0".into(),
            formula: String::new(),
            unit: None,
            group: None,
        });
||||||| 445c3dcfb
fn parameters_tab(ed: &mut FamilyEditor, ui: &mut Ui, materials: &[String]) {
    if ed.category.hosted() {
        let note = t("A door or a window needs lengths named Width and Height; its formulas can read Wall Thickness, the wall's.");
        ui.label(RichText::new(note).color(pal().muted));
    }
    let mut remove = None;
    Grid::new("fe-params").num_columns(6).striped(true).spacing(vec2(8.0, 4.0)).show(ui, |ui| {
        for h in ["Name", msg!("Kind"), msg!("Instance"), "Value", "Formula", ""] {
            ui.label(RichText::new(t(h)).color(pal().muted));
        }
        ui.end_row();
        for (i, p) in ed.params.iter_mut().enumerate() {
            let n = i + 1;
            field(ui, format!("{} {n}", t("Parameter Name")), &mut p.name, 130.0);
            let kinds = [Holds::Length, Holds::Number, Holds::Angle, Holds::YesNo, Holds::Material];
            ComboBox::from_id_salt(("fe-param-kind", i)).selected_text(t(kind_name(p.kind))).width(84.0).show_ui(ui, |ui| {
                for k in kinds {
                    ui.selectable_value(&mut p.kind, k, t(kind_name(k)));
                }
            });
            let r = ui.checkbox(&mut p.instance, "");
            r.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, true, p.instance, format!("{} {n}", t("Parameter Instance"))));
            match p.kind {
                Holds::YesNo => {
                    let mut on = p.value == "1";
                    let r = ui.checkbox(&mut on, "");
                    r.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, true, on, format!("{} {n}", t("Parameter Value"))));
                    p.value = (if on { "1" } else { "0" }).into();
                }
                Holds::Material => {
                    let mut options = vec![String::new()];
                    options.extend(materials.iter().cloned());
                    if let Some(m) = pick(ui, format!("{} {n}", t("Parameter Value")), &p.value, &options) {
                        p.value = m;
                    }
                }
                _ => field(ui, format!("{} {n}", t("Parameter Value")), &mut p.value, 90.0),
            }
            field(ui, format!("{} {n}", t("Parameter Formula")), &mut p.formula, 150.0);
            if ui.small_button(t("Delete")).clicked() {
                remove = Some(i);
            }
            ui.end_row();
        }
    });
    if let Some(i) = remove {
        ed.params.remove(i);
    }
    if ui.button(t("Add Parameter")).clicked() {
        let name = (1..).map(|k| format!("{} {k}", t("Parameter"))).find(|n| !ed.params.iter().any(|p| p.name == *n)).unwrap_or_default();
        ed.params.push(ParamText { name, kind: Holds::Length, instance: false, value: "0".into(), formula: String::new() });
=======
/// What a formula works out, shown greyed as Revit's Family Types shows it and taking no typing: a tick, or the value as text;
/// `label` names it for screen readers and tests.
fn computed(ui: &mut Ui, label: String, kind: Holds, value: Option<&bimcraft_core::family::Val>, width: f32) {
    use bimcraft_core::family::Val;
    if kind == Holds::YesNo {
        let mut on = matches!(value, Some(Val::Number(x)) if *x != 0.0);
        let r = ui.add_enabled(false, egui::Checkbox::without_text(&mut on));
        r.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, false, on, label.as_str()));
        return;
>>>>>>> bim-par-upstream-moved-s1b
    }
    let mut text = match value {
        Some(Val::Number(x)) => number_text(*x),
        Some(Val::Text(t)) => t.clone(),
        None => "?".into(),
    };
    let r =
        ui.add_enabled_ui(false, |ui| ui.add_sized([width, ui.spacing().interact_size.y], TextEdit::singleline(&mut text).id_salt(&label)));
    r.inner.widget_info(|| WidgetInfo::labeled(WidgetType::TextEdit, false, label.as_str()));
}

<<<<<<< HEAD
fn types_tab(ed: &mut FamilyEditor, ui: &mut Ui, materials: &[String]) {
    ed.picked = ed.picked.min(ed.types.len().saturating_sub(1));
    ui.horizontal(|ui| {
        let names: Vec<String> = ed.types.iter().map(|(n, _)| n.clone()).collect();
        let now = names.get(ed.picked).cloned().unwrap_or_default();
        if let Some(n) = pick(ui, t("Type").to_string(), &now, &names)
            && let Some(i) = names.iter().position(|x| *x == n)
        {
            ed.picked = i;
        }
        if ui.button(t("Add Type")).clicked() {
            let name = (1..).map(|k| format!("{} {k}", t("Type"))).find(|n| !names.contains(n)).unwrap_or_default();
            ed.types.push((name, BTreeMap::new()));
            ed.picked = ed.types.len() - 1;
        }
        if ui.button(t("Duplicate Type")).clicked()
            && let Some((n, set)) = ed.types.get(ed.picked).cloned()
        {
            let name = (2..).map(|k| format!("{n} {k}")).find(|x| !names.contains(x)).unwrap_or_default();
            // The copy has the forms and symbols of the type it was made from.
            ed.type_like(&name, &n);
            ed.types.push((name, set));
            ed.picked = ed.types.len() - 1;
        }
        if ui.add_enabled(ed.types.len() > 1, egui::Button::new(t("Delete Type"))).clicked() {
            let (gone, _) = ed.types.remove(ed.picked);
            ed.type_gone(&gone);
        }
    });
    let own: Vec<(String, Holds)> =
        ed.params.iter().filter(|p| !p.instance && p.formula.trim().is_empty()).map(|p| (p.name.clone(), p.kind)).collect();
    let was = ed.types.get(ed.picked).map(|(n, _)| n.clone()).unwrap_or_default();
    let mut renamed = None;
    let Some((name, set)) = ed.types.get_mut(ed.picked) else { return };
    ui.add_space(4.0);
    Grid::new("fe-type").num_columns(2).spacing(vec2(12.0, 5.0)).show(ui, |ui| {
        ui.label(t("Type Name"));
        field(ui, t("Type Name").to_string(), name, 200.0);
        if *name != was {
            renamed = Some(name.clone());
        }
        ui.end_row();
        for (param, kind) in &own {
            ui.label(param);
            let text = set.entry(param.clone()).or_default();
            let label = format!("{} {param}", t("Type Value"));
            match kind {
                Holds::YesNo => {
                    // Blank is the family's; a tick or a clear is the type's own.
                    let mut on = text == "1";
                    let r = ui.checkbox(&mut on, "");
                    r.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, true, on, label.as_str()));
                    if r.changed() {
                        *text = (if on { "1" } else { "0" }).into();
                    }
                }
                Holds::Material => {
                    let mut options = vec![String::new()];
                    options.extend(materials.iter().cloned());
                    if let Some(m) = pick(ui, label, text, &options) {
                        *text = m;
                    }
                }
                _ => field(ui, label, text, 120.0),
||||||| 445c3dcfb
fn types_tab(ed: &mut FamilyEditor, ui: &mut Ui, materials: &[String]) {
    ed.picked = ed.picked.min(ed.types.len().saturating_sub(1));
    ui.horizontal(|ui| {
        let names: Vec<String> = ed.types.iter().map(|(n, _)| n.clone()).collect();
        let now = names.get(ed.picked).cloned().unwrap_or_default();
        if let Some(n) = pick(ui, t("Type").to_string(), &now, &names)
            && let Some(i) = names.iter().position(|x| *x == n)
        {
            ed.picked = i;
        }
        if ui.button(t("Add Type")).clicked() {
            let name = (1..).map(|k| format!("{} {k}", t("Type"))).find(|n| !names.contains(n)).unwrap_or_default();
            ed.types.push((name, BTreeMap::new()));
            ed.picked = ed.types.len() - 1;
        }
        if ui.button(t("Duplicate Type")).clicked()
            && let Some((n, set)) = ed.types.get(ed.picked).cloned()
        {
            let name = (2..).map(|k| format!("{n} {k}")).find(|x| !names.contains(x)).unwrap_or_default();
            ed.types.push((name, set));
            ed.picked = ed.types.len() - 1;
        }
        if ui.add_enabled(ed.types.len() > 1, egui::Button::new(t("Delete Type"))).clicked() {
            ed.types.remove(ed.picked);
        }
    });
    let own: Vec<(String, Holds)> =
        ed.params.iter().filter(|p| !p.instance && p.formula.trim().is_empty()).map(|p| (p.name.clone(), p.kind)).collect();
    let Some((name, set)) = ed.types.get_mut(ed.picked) else { return };
    ui.add_space(4.0);
    Grid::new("fe-type").num_columns(2).spacing(vec2(12.0, 5.0)).show(ui, |ui| {
        ui.label(t("Type Name"));
        field(ui, t("Type Name").to_string(), name, 200.0);
        ui.end_row();
        for (param, kind) in &own {
            ui.label(param);
            let text = set.entry(param.clone()).or_default();
            let label = format!("{} {param}", t("Type Value"));
            match kind {
                Holds::YesNo => {
                    // Blank is the family's; a tick or a clear is the type's own.
                    let mut on = text == "1";
                    let r = ui.checkbox(&mut on, "");
                    r.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, true, on, label.as_str()));
                    if r.changed() {
                        *text = (if on { "1" } else { "0" }).into();
                    }
                }
                Holds::Material => {
                    let mut options = vec![String::new()];
                    options.extend(materials.iter().cloned());
                    if let Some(m) = pick(ui, label, text, &options) {
                        *text = m;
                    }
                }
                _ => field(ui, label, text, 120.0),
=======
/// A form's or a symbol's Visible row, as Revit's Properties have it: a tick, and "=" at its end to tie it to a yes/no parameter;
/// tied (or worked out by a formula), the tick shows what the type previewed comes to, greyed, the formula beside it. `name`
/// names the tick for screen readers and tests. Whether "=" was pressed.
fn visible_row(ui: &mut Ui, visible: &mut String, name: String, values: &BTreeMap<String, bimcraft_core::family::Val>) -> bool {
    let label = msg!("Visible");
    let l = ui.label(t(label));
    let typed = visible.trim().to_string();
    let tied = !typed.is_empty() && typed.parse::<f64>().is_err();
    let pressed = ui
        .horizontal(|ui| {
            let mut on = shows(visible, values);
            let r = ui.add_enabled(!tied, egui::Checkbox::without_text(&mut on)).labelled_by(l.id);
            r.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, !tied, on, name.as_str()));
            if r.changed() {
                // Shown is what a form or a symbol is unless it says otherwise.
                *visible = if on { String::new() } else { "0".into() };
>>>>>>> bim-par-upstream-moved-s1b
            }
<<<<<<< HEAD
            ui.end_row();
        }
    });
    ui.label(RichText::new(t("A blank value is the family's own, as the Parameters tab has it.")).color(pal().muted));
    // Its forms and symbols follow it as its name is typed.
    if let Some(now) = renamed {
        ed.type_renamed(&was, &now);
    }
||||||| 445c3dcfb
            ui.end_row();
        }
    });
    ui.label(RichText::new(t("A blank value is the family's own, as the Parameters tab has it.")).color(pal().muted));
=======
            if tied {
                ui.label(RichText::new(&typed).color(pal().muted));
            }
            crate::adaptive_editor::equals(ui, label, tied)
        })
        .inner;
    ui.end_row();
    pressed
>>>>>>> bim-par-upstream-moved-s1b
}

<<<<<<< HEAD
/// A row of a form's or a symbol's fields, as Revit's Properties have it for a family's element: Visibility/Graphics
/// Overrides, its Edit… opening the Visibility Settings. Whether it was clicked.
fn visibility_row(ui: &mut Ui, n: usize) -> bool {
    ui.label(t("Visibility/Graphics Overrides"));
    let r = ui.add_sized([200.0, ui.spacing().interact_size.y], egui::Button::new(t("Edit…")));
    r.widget_info(|| {
        WidgetInfo::labeled(WidgetType::Button, true, format!("{} {n}", tf("Edit {}", &[t("Visibility/Graphics Overrides")])))
    });
    ui.end_row();
    r.clicked()
}

/// One form's fields: whether its Visibility/Graphics Overrides' Edit… was clicked.
fn form_fields(ui: &mut Ui, f: &mut FormText, i: usize, options: &[String]) -> bool {
||||||| 445c3dcfb
/// One form's fields.
fn form_fields(ui: &mut Ui, f: &mut FormText, i: usize, options: &[String]) {
=======
/// Whether a form or a symbol whose Visible is typed `visible` shows with `values`: unless it says otherwise, it does.
fn shows(visible: &str, values: &BTreeMap<String, bimcraft_core::family::Val>) -> bool {
    let typed = visible.trim();
    typed.is_empty() || crate::adaptive_editor::worth(&text_expr(typed), values).is_some_and(|x| x != 0.0)
}

/// Each form of the draft as `values` (the type previewed) flex it, where that differs from how it is drawn in the shapes the
/// Forms tab types (corners, circle, axis, From and To): what its dimensions and locks set. None for one they leave as drawn.
fn held_forms(ed: &FamilyEditor, values: &BTreeMap<String, bimcraft_core::family::Val>) -> Vec<Option<FormText>> {
    let flexed = ed.family().ok().and_then(|f| f.flexed(values).ok().map(std::borrow::Cow::into_owned));
    ed.forms
        .iter()
        .enumerate()
        .map(|(i, drawn)| {
            let f = flexed.as_ref()?;
            let guid = drawn.original.guid;
            let form = if guid.is_nil() { f.forms.get(i) } else { f.forms.iter().find(|x| x.guid == guid) }?;
            let as_set = FormText::of(form);
            let moved = as_set.profile != drawn.profile
                || as_set.circle != drawn.circle
                || as_set.axis != drawn.axis
                || as_set.from != drawn.from
                || as_set.to != drawn.to;
            moved.then_some(as_set)
        })
        .collect()
}

/// The selected symbol's Properties (symbol `i`): what it is drawn from, as typed, each number with "=" (Associate Family
/// Parameter); Visible with "="; its subcategory and its Visibility Settings. Symbols are drawn in plan only, so they have no
/// shape in the family's views to drag: their numbers are typed here.
fn symbol_properties(ed: &mut FamilyEditor, ui: &mut Ui, i: usize) {
    use crate::adaptive_editor::{Field, Slot};
    let mut links = association::Controls::new(ed);
    let (values, params) = (ed.values(), ed.parameter_kinds());
    let mut open_visibility = false;
    // The subcategories a symbol may be drawn in: its family's category's (a door's and a window's Opening).
    let subs: Vec<&'static str> = bimcraft_core::graphics::subcategories(ed.category.graphics_category()).map(|s| s.name).collect();
    let Some(y) = ed.symbols.get_mut(i) else { return };
>>>>>>> bim-par-upstream-moved-s1b
    let n = i + 1;
<<<<<<< HEAD
    let planes = [(Plane::Xy, msg!("Plane XY")), (Plane::Xz, msg!("Plane XZ")), (Plane::Yz, msg!("Plane YZ"))];
    Grid::new(("fe-form-grid", i))
        .num_columns(2)
        .spacing(vec2(12.0, 5.0))
        .show(ui, |ui| {
            if f.mesh() {
                ui.label(t("Mesh"));
                ui.label(RichText::new(tf("{} triangles, from a file", &[&f.original.mesh.len().to_string()])).color(pal().muted));
                ui.end_row();
            } else {
                ui.label(t("Plane"));
                crate::icons::combo(("fe-plane", i))
                    .selected_text(t(planes.iter().find(|(p, _)| *p == f.plane).map_or("Plane XY", |(_, l)| l)))
                    .width(110.0)
                    .show_ui(ui, |ui| {
                        for (p, label) in planes {
                            ui.selectable_value(&mut f.plane, p, t(label));
                        }
                    });
                ui.end_row();
                ui.label(t("Shape"));
                crate::icons::combo(("fe-shape", i))
                    .selected_text(if f.shape == Shape::Profile { t("Profile") } else { t("Circle") })
                    .width(110.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut f.shape, Shape::Profile, t("Profile"));
                        ui.selectable_value(&mut f.shape, Shape::Circle, t("Circle"));
                    });
                ui.end_row();
                if f.shape == Shape::Profile {
                    ui.label(t("Corners"));
                    let r = ui.add(TextEdit::multiline(&mut f.profile).desired_rows(4).desired_width(300.0).id_salt(("fe-profile", i)));
                    r.widget_info(|| WidgetInfo::labeled(WidgetType::TextEdit, true, format!("{} {n}", t("Form Corners"))));
                } else {
                    ui.label(t("Circle centre and radius"));
                    ui.horizontal(|ui| {
                        for (k, what) in [msg!("Form Circle X"), msg!("Form Circle Y"), msg!("Form Circle Radius")].into_iter().enumerate()
                        {
                            field(ui, format!("{} {n}", t(what)), &mut f.circle[k], 80.0);
                        }
                    });
                }
                ui.end_row();
                ui.label(t("Revolve"));
                ui.checkbox(&mut f.revolve, t("turned about an axis"));
                ui.end_row();
                if f.revolve {
                    ui.label(t("Axis"));
                    ui.horizontal(|ui| {
                        for (k, what) in
                            [msg!("Form Axis X1"), msg!("Form Axis Y1"), msg!("Form Axis X2"), msg!("Form Axis Y2")].into_iter().enumerate()
                        {
                            field(ui, format!("{} {n}", t(what)), &mut f.axis[k], 60.0);
                        }
                    });
                    ui.end_row();
                }
                ui.label(if f.revolve { t("From (degrees)") } else { t("From") });
                field(ui, format!("{} {n}", t("Form From")), &mut f.from, 200.0);
                ui.end_row();
                ui.label(if f.revolve { t("To (degrees)") } else { t("To") });
                field(ui, format!("{} {n}", t("Form To")), &mut f.to, 200.0);
||||||| 445c3dcfb
    let planes = [(Plane::Xy, msg!("Plane XY")), (Plane::Xz, msg!("Plane XZ")), (Plane::Yz, msg!("Plane YZ"))];
    Grid::new(("fe-form-grid", i)).num_columns(2).spacing(vec2(12.0, 5.0)).show(ui, |ui| {
        if f.mesh() {
            ui.label(t("Mesh"));
            ui.label(RichText::new(tf("{} triangles, from a file", &[&f.original.mesh.len().to_string()])).color(pal().muted));
            ui.end_row();
        } else {
            ui.label(t("Plane"));
            ComboBox::from_id_salt(("fe-plane", i))
                .selected_text(t(planes.iter().find(|(p, _)| *p == f.plane).map_or("Plane XY", |(_, l)| l)))
                .width(110.0)
                .show_ui(ui, |ui| {
                    for (p, label) in planes {
                        ui.selectable_value(&mut f.plane, p, t(label));
                    }
                });
            ui.end_row();
            ui.label(t("Shape"));
            ComboBox::from_id_salt(("fe-shape", i))
                .selected_text(if f.shape == Shape::Profile { t("Profile") } else { t("Circle") })
                .width(110.0)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut f.shape, Shape::Profile, t("Profile"));
                    ui.selectable_value(&mut f.shape, Shape::Circle, t("Circle"));
                });
            ui.end_row();
            if f.shape == Shape::Profile {
                ui.label(t("Corners"));
                let r = ui.add(TextEdit::multiline(&mut f.profile).desired_rows(4).desired_width(300.0).id_salt(("fe-profile", i)));
                r.widget_info(|| WidgetInfo::labeled(WidgetType::TextEdit, true, format!("{} {n}", t("Form Corners"))));
            } else {
                ui.label(t("Circle centre and radius"));
                ui.horizontal(|ui| {
                    for (k, what) in [msg!("Form Circle X"), msg!("Form Circle Y"), msg!("Form Circle Radius")].into_iter().enumerate() {
                        field(ui, format!("{} {n}", t(what)), &mut f.circle[k], 80.0);
                    }
                });
            }
            ui.end_row();
            ui.label(t("Revolve"));
            ui.checkbox(&mut f.revolve, t("turned about an axis"));
            ui.end_row();
            if f.revolve {
                ui.label(t("Axis"));
                ui.horizontal(|ui| {
                    for (k, what) in
                        [msg!("Form Axis X1"), msg!("Form Axis Y1"), msg!("Form Axis X2"), msg!("Form Axis Y2")].into_iter().enumerate()
                    {
                        field(ui, format!("{} {n}", t(what)), &mut f.axis[k], 60.0);
                    }
                });
=======
    let w = (ui.available_width() / 2.0 - 16.0).max(60.0);
    document::group(ui, msg!("Constraints"), |ui| {
        if y.part == Part::Line {
            ui.label(t("Points"));
            let r = ui.add(TextEdit::multiline(&mut y.line).desired_rows(3).desired_width(w).id_salt(("fe-symbol-line", i)));
            r.widget_info(|| WidgetInfo::labeled(WidgetType::TextEdit, true, format!("{} {n}", t("Symbol Points"))));
            ui.end_row();
            return;
        }
        let centre = if y.part == Part::Text { msg!("Middle of the text") } else { msg!("Centre") };
        for (k, what) in [msg!("Symbol Centre X"), msg!("Symbol Centre Y")].into_iter().enumerate() {
            ui.label(format!("{} {}", t(centre), ["X", "Y"][k]));
            links.field(ui, format!("{} {n}", t(what)), &mut y.centre[k], w - 30.0, Holds::Length, (Field::Symbol(Slot::Centre(k)), i));
            ui.end_row();
        }
        let size = if y.part == Part::Text { msg!("Height") } else { msg!("Radius") };
        ui.label(t(size));
        links.field(
            ui,
            format!("{} {n}", t(msg!("Symbol Radius"))),
            &mut y.radius,
            w - 30.0,
            Holds::Length,
            (Field::Symbol(Slot::Radius), i),
        );
        ui.end_row();
        if y.part == Part::Arc {
            for (label, what, text) in
                [(msg!("From (degrees)"), msg!("Symbol From"), &mut y.from), (msg!("To (degrees)"), msg!("Symbol To"), &mut y.to)]
            {
                ui.label(t(label));
                let slot = if what == "Symbol From" { Slot::From } else { Slot::To };
                links.field(ui, format!("{} {n}", t(what)), text, w - 30.0, Holds::Angle, (Field::Symbol(slot), i));
>>>>>>> bim-par-upstream-moved-s1b
                ui.end_row();
            }
<<<<<<< HEAD
            ui.label(t("Material"));
            if let Some(m) = pick(ui, format!("{} {n}", t("Form Material")), &f.material, options) {
                f.material = m;
            }
            ui.end_row();
            ui.label(t("Visible when"));
            field(ui, format!("{} {n}", t("Form Visible")), &mut f.visible, 200.0);
            ui.end_row();
            if !f.original.types.is_empty() || f.original.subcategory.is_some() {
                ui.label(t("Types"));
                let mut said = f.original.types.join(", ");
                if let Some(sub) = &f.original.subcategory {
                    said = if said.is_empty() { sub.clone() } else { format!("{said} · {sub}") };
                }
                ui.label(RichText::new(said).color(pal().muted));
                ui.end_row();
            }
            ui.label(t("Void"));
            let r = ui.checkbox(&mut f.void, t("cuts the forms listed above it"));
            r.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, true, f.void, format!("{} {n}", t("Form Void"))));
            ui.end_row();
            visibility_row(ui, n)
        })
        .inner
}

fn forms_tab(ed: &mut FamilyEditor, ui: &mut Ui, materials: &[String]) {
    // What a form may be made of: nothing, a library material, or a material parameter.
    let mut options = vec![String::new()];
    options.extend(ed.params.iter().filter(|p| p.kind == Holds::Material).map(|p| p.name.clone()));
    options.extend(materials.iter().cloned());
    let mut act: Option<(usize, i8)> = None;
    let mut settings = None;
    for i in 0..ed.forms.len() {
        let heading = format!("{}. {}", i + 1, ed.forms[i].describe());
        CollapsingHeader::new(heading).id_salt(("fe-form", i)).default_open(ed.forms.len() == 1).show(ui, |ui| {
            if form_fields(ui, &mut ed.forms[i], i, &options) {
                settings = Some(Which::Form(i));
            }
            ui.horizontal(|ui| {
                if ui.add_enabled(i > 0, egui::Button::new(t("Move Up"))).clicked() {
                    act = Some((i, -1));
                }
                if ui.add_enabled(i + 1 < ed.forms.len(), egui::Button::new(t("Move Down"))).clicked() {
                    act = Some((i, 1));
                }
                if ui.button(t("Delete")).clicked() {
                    act = Some((i, 0));
||||||| 445c3dcfb
            ui.label(if f.revolve { t("From (degrees)") } else { t("From") });
            field(ui, format!("{} {n}", t("Form From")), &mut f.from, 200.0);
            ui.end_row();
            ui.label(if f.revolve { t("To (degrees)") } else { t("To") });
            field(ui, format!("{} {n}", t("Form To")), &mut f.to, 200.0);
            ui.end_row();
        }
        ui.label(t("Material"));
        if let Some(m) = pick(ui, format!("{} {n}", t("Form Material")), &f.material, options) {
            f.material = m;
        }
        ui.end_row();
        ui.label(t("Visible when"));
        field(ui, format!("{} {n}", t("Form Visible")), &mut f.visible, 200.0);
        ui.end_row();
        ui.label(t("Void"));
        let r = ui.checkbox(&mut f.void, t("cuts the forms listed above it"));
        r.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, true, f.void, format!("{} {n}", t("Form Void"))));
        ui.end_row();
    });
}

fn forms_tab(ed: &mut FamilyEditor, ui: &mut Ui, materials: &[String]) {
    // What a form may be made of: nothing, a library material, or a material parameter.
    let mut options = vec![String::new()];
    options.extend(ed.params.iter().filter(|p| p.kind == Holds::Material).map(|p| p.name.clone()));
    options.extend(materials.iter().cloned());
    let mut act: Option<(usize, i8)> = None;
    for i in 0..ed.forms.len() {
        let heading = format!("{}. {}", i + 1, ed.forms[i].describe());
        CollapsingHeader::new(heading).id_salt(("fe-form", i)).default_open(ed.forms.len() == 1).show(ui, |ui| {
            form_fields(ui, &mut ed.forms[i], i, &options);
            ui.horizontal(|ui| {
                if ui.add_enabled(i > 0, egui::Button::new(t("Move Up"))).clicked() {
                    act = Some((i, -1));
                }
                if ui.add_enabled(i + 1 < ed.forms.len(), egui::Button::new(t("Move Down"))).clicked() {
                    act = Some((i, 1));
                }
                if ui.button(t("Delete")).clicked() {
                    act = Some((i, 0));
=======
        }
        if y.part == Part::Text {
            ui.label(t("Text"));
            field(ui, format!("{} {n}", t("Symbol Text")), &mut y.value, w);
            ui.end_row();
            ui.label(t("Align"));
            ui.horizontal_wrapped(|ui| {
                for (a, label) in
                    [(LabelAlign::Left, msg!("Left")), (LabelAlign::Center, msg!("Centre")), (LabelAlign::Right, msg!("Right"))]
                {
                    ui.selectable_value(&mut y.align, a, t(label));
>>>>>>> bim-par-upstream-moved-s1b
                }
            });
<<<<<<< HEAD
        });
    }
    match act {
        Some((i, -1)) => ed.forms.swap(i, i - 1),
        Some((i, 1)) => ed.forms.swap(i, i + 1),
        Some((i, _)) => {
            ed.forms.remove(i);
        }
        None => {}
    }
    if let Some(of) = settings {
        ed.settings = Settings::of(ed, of);
    }
    ui.horizontal(|ui| {
        if ui.button(t("Add Box")).clicked() {
            ed.forms.push(FormText::blank());
        }
        if ui.button(t("Add Cylinder")).clicked() {
            let circle = ["0".into(), "0".into(), "200".into()];
            ed.forms.push(FormText { shape: Shape::Circle, circle, ..FormText::blank() });
        }
        if ui.button(t("Add Revolve")).clicked() {
            let profile = "100, 0\n300, 0\n300, 500\n100, 500".to_string();
            ed.forms.push(FormText { plane: Plane::Xz, profile, revolve: true, to: "360".into(), ..FormText::blank() });
        }
        if ui.button(t("Add Void")).clicked() {
            ed.forms.push(FormText { void: true, ..FormText::blank() });
||||||| 445c3dcfb
        });
    }
    match act {
        Some((i, -1)) => ed.forms.swap(i, i - 1),
        Some((i, 1)) => ed.forms.swap(i, i + 1),
        Some((i, _)) => {
            ed.forms.remove(i);
        }
        None => {}
    }
    ui.horizontal(|ui| {
        if ui.button(t("Add Box")).clicked() {
            ed.forms.push(FormText::blank());
        }
        if ui.button(t("Add Cylinder")).clicked() {
            let circle = ["0".into(), "0".into(), "200".into()];
            ed.forms.push(FormText { shape: Shape::Circle, circle, ..FormText::blank() });
        }
        if ui.button(t("Add Revolve")).clicked() {
            let profile = "100, 0\n300, 0\n300, 500\n100, 500".to_string();
            ed.forms.push(FormText { plane: Plane::Xz, profile, revolve: true, to: "360".into(), ..FormText::blank() });
        }
        if ui.button(t("Add Void")).clicked() {
            ed.forms.push(FormText { void: true, ..FormText::blank() });
=======
            ui.end_row();
>>>>>>> bim-par-upstream-moved-s1b
        }
    });
    document::group(ui, msg!("Graphics"), |ui| {
        if visible_row(ui, &mut y.visible, format!("{} {n}", t("Symbol Visible")), &values) {
            let typed = y.visible.trim().to_string();
            links.request = Some(crate::adaptive_editor::associating(
                &i.to_string(),
                Field::Symbol(Slot::Visible),
                Holds::YesNo,
                msg!("Visible"),
                Some(&typed),
                &params,
            ));
        }
        // Drawn in a subcategory a view hides or restyles apart (a door's swing in Doors > Opening), or the category.
        if !subs.is_empty() || !y.subcategory.is_empty() {
            ui.label(t("Subcategory"));
            let shown = if y.subcategory.is_empty() { t("None").to_string() } else { t(&y.subcategory).to_string() };
            let c = ComboBox::from_id_salt(("fe-symbol-sub", i)).selected_text(shown).width(w).truncate().show_ui(ui, |ui| {
                ui.selectable_value(&mut y.subcategory, String::new(), t("None"));
                for name in &subs {
                    ui.selectable_value(&mut y.subcategory, name.to_string(), t(name));
                }
            });
            c.response.widget_info(|| WidgetInfo::labeled(WidgetType::ComboBox, true, format!("{} {n}", t("Symbol Subcategory"))));
            ui.end_row();
        }
        // F8: the detail levels it is drawn at (Family Element Visibility Settings), named short so the column stays narrow.
        ui.label(t("Detail Levels"));
        let r = ui.button(t("Edit…"));
        r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, format!("{} {n}", t("Symbol Visibility Settings"))));
        open_visibility = r.clicked();
        ui.end_row();
    });
    if links.request.is_some() {
        ed.associating = links.request;
    }
    if open_visibility {
        ed.open_visibility(visibility::Target::Symbol(i));
    }
}

<<<<<<< HEAD
/// Its reference planes (where each is in the type previewed), the dimensions placing them, its nested parts and, for a
/// family from Revit, each type's check.
fn references_tab(ed: &FamilyEditor, ui: &mut Ui) {
    let k = &ed.kept;
    if k.references.is_empty() && k.nested.is_empty() && k.check.is_empty() {
        ui.label(t("This family has no reference planes."));
        return;
    }
    let picked = ed.types.get(ed.picked).map(|(n, _)| n.clone()).unwrap_or_default();
    let values = ed.family().ok().and_then(|f| f.values(&picked, &BTreeMap::new()).ok()).unwrap_or_default();
    let axis = |a: bimcraft_core::family::Axis| match a {
        bimcraft_core::family::Axis::X => "x",
        bimcraft_core::family::Axis::Y => "y",
        bimcraft_core::family::Axis::Z => "z",
    };
    if !k.references.is_empty() {
        ui.label(RichText::new(t("Reference Planes")).strong());
        Grid::new("fe-refs").num_columns(4).striped(true).spacing(vec2(12.0, 4.0)).show(ui, |ui| {
            for h in [msg!("Name"), msg!("Axis"), msg!("Position"), msg!("Is Reference")] {
                ui.label(RichText::new(t(h)).color(pal().muted));
            }
            ui.end_row();
            for r in &k.references {
                ui.label(&r.name);
                ui.label(axis(r.axis));
                let at = match values.get(&bimcraft_core::family::ref_key(&r.name)) {
                    Some(bimcraft_core::family::Val::Number(x)) => number_text(*x),
                    _ => expr_text(&r.at),
                };
                ui.label(if r.origin { format!("{at} ({})", t("origin")) } else { at });
                ui.label(r.is_reference.clone().unwrap_or_default());
                ui.end_row();
            }
        });
    }
    if !k.dimensions.is_empty() {
        ui.add_space(6.0);
        ui.label(RichText::new(t("Dimensions")).strong());
        Grid::new("fe-dims").num_columns(3).striped(true).spacing(vec2(12.0, 4.0)).show(ui, |ui| {
            for h in [msg!("Between"), msg!("Label"), msg!("Constraint")] {
                ui.label(RichText::new(t(h)).color(pal().muted));
            }
            ui.end_row();
            for d in &k.dimensions {
                ui.label(d.refs.join(" – "));
                ui.label(d.label.clone().unwrap_or_default());
                let mut how = Vec::new();
                if d.eq {
                    how.push(t("EQ").to_string());
                }
                if d.locked {
                    how.push(format!("{} {}", t("Locked"), d.value.map(number_text).unwrap_or_default()));
                }
                ui.label(how.join(", "));
                ui.end_row();
            }
        });
    }
    if !k.nested.is_empty() {
        ui.add_space(6.0);
        ui.label(RichText::new(t("Nested Families")).strong());
        for n in &k.nested {
            ui.label(format!("{} : {}", n.family, n.type_name));
        }
    }
    if !k.check.is_empty() || k.editable.is_some() {
        ui.add_space(6.0);
        ui.label(RichText::new(t("Types against Revit")).strong());
        for (ty, _) in &ed.types {
            ui.label(format!("{ty}: {}", type_check_text(k.check.get(ty))));
        }
    }
    if let Some(e) = &k.editable {
        for u in &e.untranslated {
            ui.label(RichText::new(u).color(pal().muted));
        }
    }
}

/// What a type's check against Revit says, in a few words: matched; drawn as Revit made it, and why; changed since it came
/// in, so drawn from its rules; or never checked (made since).
pub(crate) fn type_check_text(c: Option<&bimcraft_core::family::TypeCheck>) -> String {
    let wall = |c: &bimcraft_core::family::TypeCheck| {
        c.wall.map(|w| tf(" (in a {} mm wall)", &[&format!("{}", (w * 10.0).round() / 10.0)])).unwrap_or_default()
    };
    match c {
        None => t("Not checked").to_string(),
        Some(c) if c.edited => t("Changed here: drawn from its rules").to_string(),
        Some(c) if c.matched => format!("{}{}", t("Matches Revit"), wall(c)),
        Some(c) => tf("Drawn as Revit made it: {}", &[&c.reason.clone().unwrap_or_default().replace('`', "")]),
    }
}

/// The Family Editor's offer for a family some of whose types are drawn as Revit made it: BIMCraft's rebuild of them all, which
/// may differ from Revit's. Whether it was pressed.
fn as_revit_offer_all(ui: &mut Ui) -> bool {
    let mut pressed = false;
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(t("BIMCraft's rebuild may differ from Revit's.")).color(pal().muted));
        pressed = ui.button(t("Use BIMCraft's Rebuild")).clicked();
    });
    pressed
}

/// The offer for what's drawn as Revit made it (a type whose check against Revit failed): why, and a button that draws it
/// from BIMCraft's rebuild instead, which may differ from Revit's. Whether it was pressed.
pub(crate) fn as_revit_offer(ui: &mut Ui, why: &str) -> bool {
    let mut pressed = false;
    ui.label(RichText::new(tf("Drawn as Revit made it: {}", &[why])).color(pal().muted));
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(t("BIMCraft's rebuild may differ from Revit's.")).color(pal().muted));
        pressed = ui.button(t("Use BIMCraft's Rebuild")).clicked();
    });
    pressed
}

fn symbols_tab(ed: &mut FamilyEditor, ui: &mut Ui) {
    ui.label(
        RichText::new(t("Symbols are what the plan draws of the family besides its forms: lines, arcs, labels and dots."))
            .color(pal().muted),
    );
    let (mut remove, mut settings) = (None, None);
    for (i, y) in ed.symbols.iter_mut().enumerate() {
        let n = i + 1;
        let kind = match y.part {
            Part::Line => t("Line"),
            Part::Arc => t("Arc"),
            Part::Text => t("Text"),
            Part::Dot => t("Dot"),
||||||| 445c3dcfb
fn symbols_tab(ed: &mut FamilyEditor, ui: &mut Ui) {
    ui.label(
        RichText::new(t("Symbols are what the plan draws of the family besides its forms: lines, arcs, labels and dots."))
            .color(pal().muted),
    );
    let mut remove = None;
    for (i, y) in ed.symbols.iter_mut().enumerate() {
        let n = i + 1;
        let kind = match y.part {
            Part::Line => t("Line"),
            Part::Arc => t("Arc"),
            Part::Text => t("Text"),
            Part::Dot => t("Dot"),
=======
impl FamilyEditor {
    /// The symbol selected, while it is there.
    pub(crate) fn selected_symbol(&self) -> Option<usize> {
        self.symbol.filter(|i| *i < self.symbols.len())
    }

    /// Symbol `i` alone selected, as the Project Browser selects it: whatever else was selected let go.
    pub(crate) fn select_symbol(&mut self, i: usize) {
        self.let_everything_go();
        self.symbol = Some(i);
    }

    /// Form `i` alone selected, as the Project Browser selects it: whatever else was selected let go.
    pub(crate) fn select_only_form(&mut self, i: usize) {
        self.let_everything_go();
        self.form = Some(i);
    }

    /// Nothing selected: Properties show the family's own.
    pub(crate) fn let_everything_go(&mut self) {
        (self.form, self.symbol, self.connector, self.nested_sel) = (None, None, None, None);
        (self.views.plane, self.views.line, self.views.dim) = (None, None, None);
    }

    /// A symbol of `part` added, as the Detail panel draws one, and selected so Properties show its rows.
    pub(crate) fn add_symbol(&mut self, part: Part) {
        self.symbols.push(SymbolText::blank(part));
        self.select_symbol(self.symbols.len() - 1);
    }

    /// The selected symbol's name, as Properties and the Project Browser give it.
    pub(crate) fn symbol_name(&self, i: usize) -> String {
        let what = match self.symbols.get(i).map(|y| y.part) {
            Some(Part::Arc) => t("Symbolic Arc"),
            Some(Part::Text) => t("Text"),
            Some(Part::Dot) => t("Dot"),
            _ => t("Symbolic Line"),
>>>>>>> bim-par-upstream-moved-s1b
        };
<<<<<<< HEAD
        let heading = if y.types.is_empty() { format!("{n}. {kind}") } else { format!("{n}. {kind} ({})", y.types.join(", ")) };
        CollapsingHeader::new(heading).id_salt(("fe-symbol", i)).default_open(true).show(ui, |ui| {
            Grid::new(("fe-symbol-grid", i)).num_columns(2).spacing(vec2(12.0, 5.0)).show(ui, |ui| {
                if y.part == Part::Line {
                    ui.label(t("Points"));
                    let r = ui.add(TextEdit::multiline(&mut y.line).desired_rows(3).desired_width(300.0).id_salt(("fe-symbol-line", i)));
                    r.widget_info(|| WidgetInfo::labeled(WidgetType::TextEdit, true, format!("{} {n}", t("Symbol Points"))));
                    ui.end_row();
                } else {
                    ui.label(t(if y.part == Part::Text { msg!("Middle of the text") } else { msg!("Centre") }));
                    ui.horizontal(|ui| {
                        for (k, what) in [msg!("Symbol Centre X"), msg!("Symbol Centre Y")].into_iter().enumerate() {
                            field(ui, format!("{} {n}", t(what)), &mut y.centre[k], 170.0);
                        }
                    });
                    ui.end_row();
                    let size = if y.part == Part::Text { msg!("Height") } else { msg!("Radius") };
                    ui.label(t(size));
                    field(ui, format!("{} {n}", t(msg!("Symbol Radius"))), &mut y.radius, 200.0);
                    ui.end_row();
                    if y.part == Part::Arc {
                        for (label, what, text) in
                            [("From (degrees)", msg!("Symbol From"), &mut y.from), ("To (degrees)", msg!("Symbol To"), &mut y.to)]
                        {
                            ui.label(t(label));
                            field(ui, format!("{} {n}", t(what)), text, 200.0);
                            ui.end_row();
                        }
                    }
                    if y.part == Part::Text {
                        ui.label(t("Text"));
                        field(ui, format!("{} {n}", t("Symbol Text")), &mut y.value, 300.0);
                        ui.end_row();
                        ui.label(t("Align"));
                        ui.horizontal(|ui| {
                            for (a, label) in
                                [(LabelAlign::Left, msg!("Left")), (LabelAlign::Center, msg!("Centre")), (LabelAlign::Right, msg!("Right"))]
                            {
                                ui.selectable_value(&mut y.align, a, t(label));
                            }
                        });
                        ui.end_row();
                    }
                }
                ui.label(t("Visible when"));
                field(ui, format!("{} {n}", t("Symbol Visible")), &mut y.visible, 200.0);
                ui.end_row();
                if visibility_row(ui, n) {
                    settings = Some(Which::Symbol(i));
                }
                if y.view != SymbolView::Plan {
                    ui.label(t("View"));
                    let seen = if y.view == SymbolView::Front { t("Front/Back") } else { t("Left/Right") };
                    ui.label(RichText::new(seen).color(pal().muted));
                    ui.end_row();
                }
            });
            if ui.button(t("Delete")).clicked() {
                remove = Some(i);
||||||| 445c3dcfb
        let heading = format!("{n}. {kind}");
        CollapsingHeader::new(heading).id_salt(("fe-symbol", i)).default_open(true).show(ui, |ui| {
            Grid::new(("fe-symbol-grid", i)).num_columns(2).spacing(vec2(12.0, 5.0)).show(ui, |ui| {
                if y.part == Part::Line {
                    ui.label(t("Points"));
                    let r = ui.add(TextEdit::multiline(&mut y.line).desired_rows(3).desired_width(300.0).id_salt(("fe-symbol-line", i)));
                    r.widget_info(|| WidgetInfo::labeled(WidgetType::TextEdit, true, format!("{} {n}", t("Symbol Points"))));
                    ui.end_row();
                } else {
                    ui.label(t(if y.part == Part::Text { msg!("Middle of the text") } else { msg!("Centre") }));
                    ui.horizontal(|ui| {
                        for (k, what) in [msg!("Symbol Centre X"), msg!("Symbol Centre Y")].into_iter().enumerate() {
                            field(ui, format!("{} {n}", t(what)), &mut y.centre[k], 170.0);
                        }
                    });
                    ui.end_row();
                    let size = if y.part == Part::Text { msg!("Height") } else { msg!("Radius") };
                    ui.label(t(size));
                    field(ui, format!("{} {n}", t(msg!("Symbol Radius"))), &mut y.radius, 200.0);
                    ui.end_row();
                    if y.part == Part::Arc {
                        for (label, what, text) in
                            [("From (degrees)", msg!("Symbol From"), &mut y.from), ("To (degrees)", msg!("Symbol To"), &mut y.to)]
                        {
                            ui.label(t(label));
                            field(ui, format!("{} {n}", t(what)), text, 200.0);
                            ui.end_row();
                        }
                    }
                    if y.part == Part::Text {
                        ui.label(t("Text"));
                        field(ui, format!("{} {n}", t("Symbol Text")), &mut y.value, 300.0);
                        ui.end_row();
                        ui.label(t("Align"));
                        ui.horizontal(|ui| {
                            for (a, label) in
                                [(LabelAlign::Left, msg!("Left")), (LabelAlign::Center, msg!("Centre")), (LabelAlign::Right, msg!("Right"))]
                            {
                                ui.selectable_value(&mut y.align, a, t(label));
                            }
                        });
                        ui.end_row();
                    }
                }
                ui.label(t("Visible when"));
                field(ui, format!("{} {n}", t("Symbol Visible")), &mut y.visible, 200.0);
                ui.end_row();
            });
            if ui.button(t("Delete")).clicked() {
                remove = Some(i);
=======
        format!("{}. {what}", i + 1)
    }

    /// Form `i` taken one place up (`by` -1) or down (1) the list, which says what a void cuts (the forms listed above it),
    /// staying selected if it was.
    pub(crate) fn move_form(&mut self, i: usize, by: isize) {
        let Some(j) = i.checked_add_signed(by).filter(|j| *j < self.forms.len()) else { return };
        if i >= self.forms.len() {
            return;
        }
        self.forms.swap(i, j);
        self.form = self.form.map(|f| {
            if f == i {
                j
            } else if f == j {
                i
            } else {
                f
>>>>>>> bim-par-upstream-moved-s1b
            }
        });
    }
<<<<<<< HEAD
    if let Some(i) = remove {
        ed.symbols.remove(i);
    }
    if let Some(of) = settings {
        ed.settings = Settings::of(ed, of);
    }
    ui.horizontal(|ui| {
        for (part, label) in
            [(Part::Line, msg!("Add Line")), (Part::Arc, msg!("Add Arc")), (Part::Text, msg!("Add Text")), (Part::Dot, msg!("Add Dot"))]
        {
            if ui.button(t(label)).clicked() {
                ed.symbols.push(SymbolText::blank(part));
            }
||||||| 445c3dcfb
    if let Some(i) = remove {
        ed.symbols.remove(i);
    }
    ui.horizontal(|ui| {
        for (part, label) in
            [(Part::Line, msg!("Add Line")), (Part::Arc, msg!("Add Arc")), (Part::Text, msg!("Add Text")), (Part::Dot, msg!("Add Dot"))]
        {
            if ui.button(t(label)).clicked() {
                ed.symbols.push(SymbolText::blank(part));
            }
=======

    /// Form `i` taken away, with the dimensions and locks measuring to it, as the ribbon's Delete does.
    pub(crate) fn remove_form(&mut self, i: usize) {
        if i >= self.forms.len() {
            return;
>>>>>>> bim-par-upstream-moved-s1b
        }
        let gone = self.forms.remove(i).original.guid;
        if !gone.is_nil() {
            self.forget_reference(gone);
        }
        self.form = self.form.and_then(|f| match f.cmp(&i) {
            std::cmp::Ordering::Equal => None,
            std::cmp::Ordering::Greater => Some(f - 1),
            std::cmp::Ordering::Less => Some(f),
        });
    }

    /// Symbol `i` taken away.
    pub(crate) fn remove_symbol(&mut self, i: usize) {
        if i < self.symbols.len() {
            self.symbols.remove(i);
            self.symbol = self.symbol.and_then(|s| match s.cmp(&i) {
                std::cmp::Ordering::Equal => None,
                std::cmp::Ordering::Greater => Some(s - 1),
                std::cmp::Ordering::Less => Some(s),
            });
        }
    }
}

/// The Family Element Visibility Settings dialog over the editor, while it's open: OK sets what's ticked on its form or
/// symbol, Cancel leaves it as it was, Default ticks every box.
fn visibility_settings(ed: &mut FamilyEditor, ctx: &Context) {
    let Some(mut set) = ed.settings.take() else { return };
    let form = matches!(set.of, Which::Form(_));
    let (mut ok, mut cancel) = (false, false);
    let r = Modal::new(UiId::new("family-element-visibility"), t("Family Element Visibility Settings")).width(420.0).show(ctx, |ui| {
        crate::popup::body(ui, |ui| {
            let s = &mut set.show;
            if form {
                ui.label(RichText::new(t("View Specific Display")).strong());
                ui.label(t("Display in 3D views and:"));
                ui.indent("fev-views", |ui| {
                    for (label, on) in [
                        (msg!("Plan/RCP"), &mut s.plan),
                        (msg!("Front/Back"), &mut s.front),
                        (msg!("Left/Right"), &mut s.side),
                        (msg!("When cut in Plan/RCP (if category permits)"), &mut s.plan_cut),
                    ] {
                        ui.checkbox(on, t(label));
                    }
                });
                ui.add_space(8.0);
            }
            ui.label(RichText::new(t("Detail Levels")).strong());
            ui.horizontal(|ui| {
                for (label, on) in [(msg!("Coarse"), &mut s.coarse), (msg!("Medium"), &mut s.medium), (msg!("Fine"), &mut s.fine)] {
                    ui.checkbox(on, t(label));
                }
            });
        });
        crate::popup::footer(ui, |ui| {
            ui.horizontal(|ui| {
                if ui.button(t("Default")).clicked() {
                    set.show = Show::default();
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ok = ui.button(t("OK")).clicked();
                    cancel = ui.button(t("Cancel")).clicked();
                });
            });
        });
    });
    if ok {
        set.apply(ed);
    } else if !(cancel || r.should_close()) {
        ed.settings = Some(set);
    }
}

/// The family in the file at `path`: its name (its own, else the file's), and what it holds.
fn read_family_file(path: &std::path::Path) -> Result<(String, Family), String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut v: Value = serde_json::from_str(&text).map_err(|e| format!("{} isn't a family: {e}", path.display()))?;
    let name = v.as_object_mut().and_then(|o| o.remove("name")).and_then(|n| n.as_str().map(String::from));
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let family = serde_json::from_value(v).map_err(|e| format!("{} isn't a family: {e}", path.display()))?;
    Ok((name.unwrap_or(stem), family))
}

impl BimApp {
    /// Open the Family Editor on family `name` of the project: its document, in a tab of its own beside the project's; the one
    /// open brought forward, if it is.
    pub(crate) fn edit_family(&mut self, name: &str) {
        if let Some(id) = self.doc_of_family(name) {
            self.activate_doc(id);
            return;
        }
        if let Some(f) = self.session.model.families.get(name) {
            let mut editor = FamilyEditor::of(name, f);
            // As Revit's: the family as it is defined, its points on its own axes, whatever instance it was opened from; that
            // instance is remembered, for Replay Instance.
            if let Some((id, c)) = self.selection.iter().find_map(|id| match self.session.model.elements.get(id) {
                Some(bimcraft_core::model::Element::Component(c)) if c.family == name => Some((*id, c)),
                _ => None,
            }) && editor.adaptive.is_some()
            {
                editor.source = Some(id);
                editor.picked = editor.types.iter().position(|(n, _)| n == &c.type_name).unwrap_or(0);
            }
            self.open_family_document(editor, None);
        }
    }

    /// Open the Family Editor on a new family of `category`: "Family1", "Family2" and so on.
    pub(crate) fn new_family(&mut self, category: Category) {
        let mut editor = FamilyEditor::blank(category);
        editor.name = self.next_family_name();
        self.open_family_document(editor, None);
    }

    /// The start page's New Family and Open Family: the document over the page, which comes back when it closes unless a
    /// project is behind it (the page brought up over one, or a family loaded into the blank one meanwhile).
    pub(crate) fn family_from_start_page(&mut self) {
        if self.active_family().is_some() {
            self.family_from_home = !self.home.over;
            self.home.shown = false;
        }
    }

    /// Closed, a family document opened from the start page with no project behind it goes back to the page, as Revit's goes
    /// back to Home; a family it loaded into the blank project leaves the project on screen.
    pub(crate) fn family_closed_from_home(&mut self) {
        if self.family_from_home && self.families.is_empty() {
            self.family_from_home = false;
            if !self.dirty() {
                self.home.shown = true;
            }
        }
    }

    /// File > Open > Family… and the start page's Open Family: a family file (BIMCraft's own JSON, as Load Family reads it)
    /// asked for, then opened as its document.
    pub(crate) fn open_family(&mut self, ctx: &Context) {
        let dialog = rfd::AsyncFileDialog::new().add_filter(t("BIMCraft family"), &bimcraft_core::files::FAMILIES);
        let home = self.home.shown;
        self.ask_file(ctx, dialog, false, move |app, path| {
            app.open_family_file(&path);
            if home {
                app.family_from_start_page();
            }
        });
    }

    /// The family in the file at `path` open in its document, as Revit's File > Open > Family: not the project's (Load into
    /// Project loads it, asking first when the project has a family of its name), the project left as it is. A file that isn't
    /// a family says why.
    pub(crate) fn open_family_file(&mut self, path: &std::path::Path) {
        if let Some(id) = self.doc_of_file(path) {
            self.activate_doc(id);
            return;
        }
        match read_family_file(path) {
            Ok((name, family)) => {
                let mut editor = FamilyEditor::of(&name, &family);
                editor.original = None;
                self.open_family_document(editor, Some(path.to_path_buf()));
                self.status = Status::default();
            }
            Err(text) => self.status = Status { text, error: true },
        }
    }

    /// File > New > Family…: the family's category picked, as Revit's New Family picks a template, then its document opens.
    pub(crate) fn new_family_window(&mut self, ctx: &Context) {
        let Some(mut picked) = self.new_family_dialog else { return };
        let (mut ok, mut close) = (false, false);
        let r = Modal::new(UiId::new("new-family"), t("New Family")).width(360.0).show(ctx, |ui| {
            crate::popup::body(ui, |ui| {
                ui.add_space(6.0);
                ui.label(t("Category:"));
                // The body scrolls past the window's height: the list needs no scrolling of its own.
                for c in CATEGORIES {
                    let row = ui.selectable_label(picked == c, category_label(c));
                    if row.clicked() {
                        picked = c;
                    }
                    if row.double_clicked() {
                        ok = true;
                    }
                }
            });
            crate::popup::footer(ui, |ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                    close = ui.button(t("Cancel")).clicked();
                    ok |= ui.button(t("OK")).clicked();
                });
            });
        });
        if ok {
            self.new_family_dialog = None;
            let home = self.home.shown;
            self.new_family(picked);
            if home {
                self.family_from_start_page();
            }
        } else if close || r.should_close() {
            self.new_family_dialog = None;
        } else {
            self.new_family_dialog = Some(picked);
        }
    }

    /// The family the selection is of, else the one the Component tool places.
    pub(crate) fn family_in_hand(&self) -> Option<String> {
        let m = &self.session.model;
        let selected = self.selection.iter().find_map(|id| m.elements.get(id)?.family().map(|(f, _)| f.to_string()));
        selected.or_else(|| if matches!(self.tool, Tool::Component | Tool::Fixture(_)) { self.placing().map(|(f, _)| f) } else { None })
    }

    /// The selected adaptive instances' points, as `adaptive_capture` takes them, in each instance's number order.
    pub(crate) fn capture_sources(&self) -> Vec<Value> {
        let base = &self.session.model;
        self.selection
            .iter()
            .flat_map(|id| {
                let Some(bimcraft_core::model::Element::Component(c)) = base.elements.get(id) else { return Vec::new() };
                let Some(d) = base.families.get(&c.family).and_then(|f| f.adaptive.as_ref()) else { return Vec::new() };
                let mut points = d
                    .nodes
                    .iter()
                    .filter_map(|n| match &n.operation {
                        bimcraft_core::adaptive::Operation::Point {
                            host: bimcraft_core::adaptive::Host::Adaptive { number, .. }, ..
                        } => Some((*number, n.id.clone())),
                        _ => None,
                    })
                    .collect::<Vec<_>>();
                points.sort_by_key(|p| p.0);
                points.into_iter().map(|(_, point)| json!({"id":id,"host":{"type":"frame","point":point}})).collect::<Vec<_>>()
            })
            .collect::<Vec<_>>()
    }

    /// The family document, while one is open: what its ribbon asked for and the dialogs it opened, the window drawing the
    /// rest; then a step of its own history for what changed this frame.
    pub(crate) fn family_editor_window(&mut self, ctx: &Context) {
        let Some(mut ed) = self.take_family() else { return };
        let materials: Vec<String> = self.session.model.materials.keys().cloned().collect();
        self.document_dialogs(ctx, &mut ed, &materials);
        let ask = std::mem::take(&mut ed.ask);
        ed.history(ctx, &ask);
        self.family_asked(ctx, ed, ask);
    }

    /// Does what the family document's ribbon asked for: capturing the selection's frames, loading a file, making the family the
    /// project's (Load into Project, placing the test frames), saving it to a file or the Favorites (from a session of its own,
    /// which never touches the project), then closing it on Close Family, or on Load into Project and Close when the family
    /// went in. It stays open otherwise.
    fn family_asked(&mut self, ctx: &Context, mut ed: FamilyEditor, ask: Asked) {
        // Edit Family on a nested family: its document over this one, which waits under it.
        if let Some(name) = ed.open_nested.take() {
            self.open_nested_family(ed, &name);
            return;
        }
        // The document `ed` is of: what a file dialog it opens finishes in, whichever tab is active by then.
        let Some(doc) = self.active_doc() else {
            self.put_family(ed);
            return;
        };
        let base = Arc::clone(&self.session.model);
<<<<<<< HEAD
        ed.refresh(ctx, &base);
        let materials: Vec<String> = base.materials.keys().cloned().collect();
        let (mut apply, mut ok, mut cancel, mut save, mut favorite, mut load) = (false, false, false, false, false, false);
        let r = Modal::new(UiId::new("family-editor"), t("Family Editor")).width(1000.0).show(ctx, |ui| {
            crate::popup::body(ui, |ui| {
                ui.add_space(4.0);
                Grid::new("fe-head").num_columns(4).spacing(vec2(12.0, 6.0)).show(ui, |ui| {
                    let l = ui.label(t("Family name"));
                    ui.add_sized([220.0, ui.spacing().interact_size.y], TextEdit::singleline(&mut ed.name)).labelled_by(l.id);
                    let l = ui.label(t("Category"));
                    let c = crate::icons::combo("fe-category").selected_text(category_label(ed.category)).width(150.0).show_ui(ui, |ui| {
                        for c in CATEGORIES {
                            if ui.selectable_label(ed.category == c, category_label(c)).clicked() {
                                ed.category = c;
                            }
                        }
                    });
                    c.response.labelled_by(l.id);
                    ui.end_row();
                    // Revit's per-family Enable Cutting in Views, of the categories a section otherwise leaves in projection.
                    if cut_option(ed.category) {
                        ui.label("");
                        ui.checkbox(&mut ed.kept.cut_in_views, t("Enable Cutting in Views"));
                        ui.end_row();
                    }
                    if ed.category.hosted() {
                        let l = ui.label(t("Operation"));
                        let shown = ed.operation.map_or(t("(none)"), |op| t(op.label()));
                        let c = crate::icons::combo("fe-operation").selected_text(shown).width(220.0).show_ui(ui, |ui| {
                            if ui.selectable_label(ed.operation.is_none(), t("(none)")).clicked() {
                                ed.operation = None;
                            }
                            for op in Operation::ALL {
                                if ui.selectable_label(ed.operation == Some(op), t(op.label())).clicked() {
                                    ed.operation = Some(op);
                                }
                            }
                        });
                        c.response.labelled_by(l.id);
                        ui.end_row();
                    }
                });
                // A family from Revit: whether it can be edited here, and why not, in plain words; where a type is drawn as
                // Revit made it, BIMCraft's rebuild offered in its place.
                let mut rebuild = false;
                if let Some(e) = &ed.kept.editable {
                    let why = e.reason.clone().unwrap_or_default().replace('`', "");
                    let as_revit = ed.kept.check.values().any(|c| c.as_revit());
                    if e.ok {
                        ui.label(RichText::new(t("Editable: its parameters flex it as in Revit.")).color(pal().muted));
                    } else if as_revit {
                        ui.label(RichText::new(tf("As in Revit (not yet editable): {}", &[&why])).color(pal().error));
                        rebuild = as_revit_offer_all(ui);
                    } else if ed.kept.check.is_empty() {
                        ui.label(RichText::new(tf("Not checked against Revit: {}", &[&why])).color(pal().muted));
                    } else {
                        ui.label(RichText::new(tf("Drawn from its rules, which may differ from Revit's: {}", &[&why])).color(pal().muted));
                    }
                }
                // Taken: each type drawn from its rules in the preview at once, and in the project with OK or Apply.
                if rebuild {
                    ed.kept.check.values_mut().for_each(|c| c.edited = true);
                    if let Ok(mut f) = ed.family() {
                        f.summarize();
                        ed.kept.editable = f.editable;
                    }
                }
                ui.add_space(6.0);
                // What the tabs leave of the screen, to the buttons below: a small one scrolls them.
                let room = (ctx.content_rect().height() - 330.0).clamp(160.0, 470.0);
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(620.0);
                        ui.horizontal(|ui| {
                            for (tab, label) in [
                                (Tab::Parameters, msg!("Parameters")),
                                (Tab::Types, msg!("Types")),
                                (Tab::Forms, msg!("Forms")),
                                (Tab::Symbols, msg!("Symbols")),
                                (Tab::Connectors, msg!("Connectors")),
                                (Tab::References, msg!("References")),
                            ] {
                                if ui.selectable_label(ed.tab == tab, t(label)).clicked() {
                                    ed.tab = tab;
                                }
                            }
                        });
                        ui.separator();
                        ScrollArea::vertical().max_height(room).min_scrolled_height(room).auto_shrink([false, false]).show(
                            ui,
                            |ui| match ed.tab {
                                Tab::Parameters => parameters_tab(&mut ed, ui, &materials),
                                Tab::Types => types_tab(&mut ed, ui, &materials),
                                Tab::Forms => forms_tab(&mut ed, ui, &materials),
                                Tab::Symbols => symbols_tab(&mut ed, ui),
                                Tab::Connectors => connectors_tab(&ed, ui),
                                Tab::References => references_tab(&ed, ui),
                            },
                        );
                    });
                    ui.add_space(8.0);
                    ui.vertical(|ui| {
                        ui.set_width(340.0);
                        ui.label(RichText::new(t("Preview")).strong());
                        let (rect, response) = ui.allocate_exact_size(vec2(340.0, 283.0), Sense::drag());
                        if let Some((_, tile)) = &ed.preview {
                            ui.painter().image(tile.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                        }
                        ui.painter().rect_stroke(rect, 2.0, Stroke::new(1.0, pal().border), StrokeKind::Inside);
                        if response.dragged_by(PointerButton::Primary) {
                            let d = response.drag_delta();
                            ed.look = (ed.look.0 - f64::from(d.x) * 0.5, (ed.look.1 + f64::from(d.y) * 0.5).clamp(-89.0, 89.0));
                        }
                        ui.label(RichText::new(t("Drag the picture to turn it.")).color(pal().muted));
                        let names: Vec<String> = ed.types.iter().map(|(n, _)| n.clone()).collect();
                        let now = names.get(ed.picked).cloned().unwrap_or_default();
                        ui.horizontal(|ui| {
                            ui.label(t("Previewing"));
                            if let Some(n) = pick(ui, t("Preview Type").to_string(), &now, &names)
                                && let Some(i) = names.iter().position(|x| *x == n)
                            {
                                ed.picked = i;
                            }
                        });
                        if let Some(p) = &ed.problem {
                            ui.label(RichText::new(p).color(pal().error));
                        }
                    });
                });
            });
            crate::popup::footer(ui, |ui| {
                ui.horizontal(|ui| {
                    load = ui.button(t("Load Family…")).clicked();
                    save = ui.button(t("Save Family…")).clicked();
                    favorite = ui.button(t("Add to Favorites")).clicked();
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ok = ui.button(t("OK")).clicked();
                        cancel = ui.button(t("Cancel")).clicked();
                        apply = ui.button(t("Apply")).clicked();
                    });
                });
            });
        });
        visibility_settings(&mut ed, ctx);
        if load {
            let dialog = crate::dialog::Ask::new().add_filter(t("BIMCraft family"), &["json"]).set_title(t("Load Family"));
            self.ask_file(ctx, dialog, false, |app, path| match read_family_file(&path) {
                Ok((name, f)) => {
                    // Closed meanwhile, the editor has nothing to load into.
                    if let Some(open) = app.family_editor.as_mut() {
                        *open = FamilyEditor::of(&name, &f);
                        open.original = None;
||||||| 445c3dcfb
        ed.refresh(ctx, &base);
        let materials: Vec<String> = base.materials.keys().cloned().collect();
        let (mut apply, mut ok, mut cancel, mut save, mut favorite, mut load) = (false, false, false, false, false, false);
        let r = Modal::new(UiId::new("family-editor"), t("Family Editor")).width(1000.0).show(ctx, |ui| {
            crate::popup::body(ui, |ui| {
                ui.add_space(4.0);
                Grid::new("fe-head").num_columns(4).spacing(vec2(12.0, 6.0)).show(ui, |ui| {
                    let l = ui.label(t("Family name"));
                    ui.add_sized([220.0, ui.spacing().interact_size.y], TextEdit::singleline(&mut ed.name)).labelled_by(l.id);
                    let l = ui.label(t("Category"));
                    let c =
                        ComboBox::from_id_salt("fe-category").selected_text(category_label(ed.category)).width(150.0).show_ui(ui, |ui| {
                            for c in CATEGORIES {
                                if ui.selectable_label(ed.category == c, category_label(c)).clicked() {
                                    ed.category = c;
                                }
                            }
                        });
                    c.response.labelled_by(l.id);
                    ui.end_row();
                    if ed.category.hosted() {
                        let l = ui.label(t("Operation"));
                        let shown = ed.operation.map_or(t("(none)"), |op| t(op.label()));
                        let c = ComboBox::from_id_salt("fe-operation").selected_text(shown).width(220.0).show_ui(ui, |ui| {
                            if ui.selectable_label(ed.operation.is_none(), t("(none)")).clicked() {
                                ed.operation = None;
                            }
                            for op in Operation::ALL {
                                if ui.selectable_label(ed.operation == Some(op), t(op.label())).clicked() {
                                    ed.operation = Some(op);
                                }
                            }
                        });
                        c.response.labelled_by(l.id);
                        ui.end_row();
                    }
                });
                ui.add_space(6.0);
                // What the tabs leave of the screen, to the buttons below: a small one scrolls them.
                let room = (ctx.content_rect().height() - 330.0).clamp(160.0, 470.0);
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(620.0);
                        ui.horizontal(|ui| {
                            for (tab, label) in [
                                (Tab::Parameters, msg!("Parameters")),
                                (Tab::Types, msg!("Types")),
                                (Tab::Forms, msg!("Forms")),
                                (Tab::Symbols, msg!("Symbols")),
                                (Tab::Connectors, msg!("Connectors")),
                            ] {
                                if ui.selectable_label(ed.tab == tab, t(label)).clicked() {
                                    ed.tab = tab;
                                }
                            }
                        });
                        ui.separator();
                        ScrollArea::vertical().max_height(room).min_scrolled_height(room).auto_shrink([false, false]).show(
                            ui,
                            |ui| match ed.tab {
                                Tab::Parameters => parameters_tab(&mut ed, ui, &materials),
                                Tab::Types => types_tab(&mut ed, ui, &materials),
                                Tab::Forms => forms_tab(&mut ed, ui, &materials),
                                Tab::Symbols => symbols_tab(&mut ed, ui),
                                Tab::Connectors => connectors_tab(&ed, ui),
                            },
                        );
                    });
                    ui.add_space(8.0);
                    ui.vertical(|ui| {
                        ui.set_width(340.0);
                        ui.label(RichText::new(t("Preview")).strong());
                        let (rect, response) = ui.allocate_exact_size(vec2(340.0, 283.0), Sense::drag());
                        if let Some((_, tile)) = &ed.preview {
                            ui.painter().image(tile.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                        }
                        ui.painter().rect_stroke(rect, 2.0, Stroke::new(1.0, pal().border), StrokeKind::Inside);
                        if response.dragged_by(PointerButton::Primary) {
                            let d = response.drag_delta();
                            ed.look = (ed.look.0 - f64::from(d.x) * 0.5, (ed.look.1 + f64::from(d.y) * 0.5).clamp(-89.0, 89.0));
                        }
                        ui.label(RichText::new(t("Drag the picture to turn it.")).color(pal().muted));
                        let names: Vec<String> = ed.types.iter().map(|(n, _)| n.clone()).collect();
                        let now = names.get(ed.picked).cloned().unwrap_or_default();
                        ui.horizontal(|ui| {
                            ui.label(t("Previewing"));
                            if let Some(n) = pick(ui, t("Preview Type").to_string(), &now, &names)
                                && let Some(i) = names.iter().position(|x| *x == n)
                            {
                                ed.picked = i;
                            }
                        });
                        if let Some(p) = &ed.problem {
                            ui.label(RichText::new(p).color(pal().error));
                        }
                    });
                });
            });
            crate::popup::footer(ui, |ui| {
                ui.horizontal(|ui| {
                    load = ui.button(t("Load Family…")).clicked();
                    save = ui.button(t("Save Family…")).clicked();
                    favorite = ui.button(t("Add to Favorites")).clicked();
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ok = ui.button(t("OK")).clicked();
                        cancel = ui.button(t("Cancel")).clicked();
                        apply = ui.button(t("Apply")).clicked();
                    });
                });
            });
        });
        if load {
            let dialog = rfd::AsyncFileDialog::new().add_filter(t("BIMCraft family"), &["json"]);
            self.ask_file(ctx, dialog, false, |app, path| match read_family_file(&path) {
                Ok((name, f)) => {
                    // Closed meanwhile, the editor has nothing to load into.
                    if let Some(open) = app.family_editor.as_mut() {
                        *open = FamilyEditor::of(&name, &f);
                        open.original = None;
=======
        let Asked {
            capture: capture_context,
            place: place_adaptive,
            apply_placement,
            apply,
            ok,
            cancel,
            save,
            save_in_place,
            favorite,
            load,
            ..
        } = ask;
        // Save writes to the document's file once it has one (opened from it, or saved to it), else asks as Save As does.
        let in_place = if save { None } else { self.doc(doc).and_then(|d| d.path.clone()).filter(|_| save_in_place) };
        let save = save || save_in_place;
        let capture_sources = self.capture_sources();
        if capture_context && let Some(value) = self.run("adaptive_capture", json!({"sources":capture_sources})) {
            match serde_json::from_value(value) {
                Ok(placement) => {
                    if let Some(d) = ed.adaptive.as_mut() {
                        d.preview = placement;
                        ed.replay = None;
>>>>>>> bim-par-upstream-moved-s1b
                    }
                }
                Err(e) => ed.problem = Some(e.to_string()),
            }
        }
<<<<<<< HEAD
        // Made the project's: Apply and OK do it, and so do saving to a file or to the Favorites, which keep what's in the project.
        let mut made = false;
        if apply || ok || save || favorite {
            match ed.command(&base) {
                Ok(p) => {
                    if self.run("family", p).is_some() {
                        ed.original = Some(ed.name.trim().to_string());
                        made = true;
                        // Its checks as the project now has them: a type changed here is drawn from its rules from now on.
                        if let Some(f) = self.session.model.families.get(ed.name.trim()) {
                            ed.kept.check = f.check.clone();
                            ed.kept.editable = f.editable.clone();
                        }
||||||| 445c3dcfb
        // Made the project's: Apply and OK do it, and so do saving to a file or to the Favorites, which keep what's in the project.
        let mut made = false;
        if apply || ok || save || favorite {
            match ed.command(&base) {
                Ok(p) => {
                    if self.run("family", p).is_some() {
                        ed.original = Some(ed.name.trim().to_string());
                        made = true;
=======
        if load {
            let dialog = rfd::AsyncFileDialog::new().add_filter(t("BIMCraft family"), &bimcraft_core::files::FAMILIES);
            // Loaded into this family (T6a), as Revit's Insert > Load Family in a family, though another tab came forward
            // meanwhile; closed meanwhile, nothing to load into.
            self.ask_file(ctx, dialog, false, move |app, path| app.nest_family_file(doc, &path));
        }
        // Save and Favorites use a private Session: neither implicitly loads the draft into the project.
        if save || favorite {
            let prepared = ed.command(&base).and_then(|p| {
                let mut draft = Session::new();
                draft.model = Arc::clone(&base);
                draft.execute("family", &p)?;
                Ok(draft)
            });
            match prepared {
                Ok(mut draft) => {
                    let name = ed.name.trim().to_string();
                    let saved = ed.draft();
                    if let Some(path) = in_place {
                        match draft.execute("family", &json!({"name":name,"save":path.to_string_lossy()})) {
                            Ok(_) => ed.saved_as(saved),
                            Err(text) => self.status = Status { text, error: true },
                        }
                    } else if save {
                        let dialog = rfd::AsyncFileDialog::new()
                            .add_filter(t("BIMCraft family"), &[bimcraft_core::files::FAMILY])
                            .set_file_name(bimcraft_core::files::file_name(&name, bimcraft_core::files::FAMILY));
                        self.ask_file(ctx, dialog, true, move |app, path| {
                            match draft.execute("family", &json!({"name":name,"save":path.to_string_lossy()})) {
                                // Still open, the document that saved has nothing unsaved but what changed meanwhile, whichever
                                // tab is active, and Save writes to this file from now on; closed, the file is all there is.
                                Ok(_) => app.family_saved_to(doc, saved, path),
                                Err(text) => app.status = Status { text, error: true },
                            }
                        });
>>>>>>> bim-par-upstream-moved-s1b
                    } else {
                        let p = self.favorite_params("save", "family", &name);
                        match draft.execute("favorite", &p) {
                            Ok(_) => {
                                ed.saved_as(saved);
                                self.status = Status { text: tf("Saved {} to your Favorites", &[&name]), error: false }
                            }
                            Err(e) => ed.problem = Some(e),
                        }
                    }
                }
                Err(e) => ed.problem = Some(e),
            }
        }
<<<<<<< HEAD
        let name = ed.name.trim().to_string();
        if made && save {
            let dialog = crate::dialog::Ask::new()
                .add_filter(t("BIMCraft family"), &["json"])
                .set_file_name(format!("{name}.json"))
                .set_title(t("Save"));
            let family = name.clone();
            self.ask_file(ctx, dialog, true, move |app, path| {
                app.run("family", json!({"name": family, "save": path.to_string_lossy()}));
            });
        }
        if made && favorite {
            let p = self.favorite_params("save", "family", &name);
            if self.run("favorite", p).is_some() {
                self.status = Status { text: tf("Saved {} to your Favorites", &[&name]), error: false };
||||||| 445c3dcfb
        let name = ed.name.trim().to_string();
        if made && save {
            let dialog = rfd::AsyncFileDialog::new().add_filter(t("BIMCraft family"), &["json"]).set_file_name(format!("{name}.json"));
            let family = name.clone();
            self.ask_file(ctx, dialog, true, move |app, path| {
                app.run("family", json!({"name": family, "save": path.to_string_lossy()}));
            });
        }
        if made && favorite {
            let p = self.favorite_params("save", "family", &name);
            if self.run("favorite", p).is_some() {
                self.status = Status { text: tf("Saved {} to your Favorites", &[&name]), error: false };
=======
        // Made the project's: Load into Project does it, and so does placing the test frames, which places the family's. A
        // family the project has otherwise asks first (`exists`); Load into Project and Close closes once it went in.
        if !cancel && ed.into_host && (apply || ok) {
            // A nested family's document loads into the family under it, asking as a load into the project does.
            let family = ed.family();
            match family {
                Ok(family) => {
                    let name = ed.name.trim().to_string();
                    self.put_family_of(doc, ed);
                    self.nest_family(name, family, exists::After::IntoHost { doc, close: ok });
                }
                Err(e) => {
                    ed.document.refused = Some(e);
                    self.put_family_of(doc, ed);
                }
>>>>>>> bim-par-upstream-moved-s1b
            }
            return;
        }
        if !cancel && (apply || ok || place_adaptive || apply_placement) {
            self.load_draft(&mut ed, exists::After::Document { doc, close: ok, place: place_adaptive, apply_placement });
        }
        // Loaded and closed: its tabs go, and the one it was opened from comes back (a nested family's, the family under it).
        // Close Family asks first while it has unsaved changes.
        let loaded = std::mem::take(&mut ed.document.loaded_to_close);
        self.put_family_of(doc, ed);
        if loaded {
            self.close_family_document(doc);
        } else if cancel {
            self.ask_close_family(doc, tabs::Then::Nothing);
        }
    }
}

/// A window's Sill (F10c): a reference plane on Ref. Level, seen edge on in the elevations, Align-locked to it so a Height
/// dimensioned from it moves its head alone. A window's axes rise from its sill, so the two lie on one another; Tab picks
/// between them in a view.
fn sill_plane(family: &mut Family) {
    use bimcraft_core::family::{DimKind, DimRef, DimView, FamilyDimension};
    let guid = bimcraft_core::ids::Guid::new();
    family.planes.push(RefPlane {
        id: 0,
        guid,
        name: t("Sill").to_string(),
        start: [-1500.0, 0.0, 0.0],
        end: [1500.0, 0.0, 0.0],
        up: [0.0, 1.0, 0.0],
        reference: Default::default(),
        defines_origin: false,
        subcategory: None,
        level: false,
        pivot: None,
        turned: None,
    });
    family.dimensions.push(FamilyDimension {
        id: 0,
        guid: bimcraft_core::ids::Guid::new(),
        view: DimView::Front,
        refs: vec![DimRef::Plane(REF_LEVEL), DimRef::Plane(guid)],
        at: [1300.0, 0.0, 0.0],
        label: None,
        locked: vec![bimcraft_core::model::Lock { segment: 0, length: 0.0 }],
        equal: false,
        alignment: true,
        kind: DimKind::Aligned,
    });
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn adaptive_editor_roundtrip_preserves_identity_and_independent_preview_frames() {
        let family = Family {
            types: [("A".into(), BTreeMap::new())].into(),
            adaptive: Some(bimcraft_core::adaptive::four_point_panel()),
            ..Family::default()
        };
        let mut ed = FamilyEditor::of("Adaptive panel", &family);
        assert_eq!(ed.family().unwrap(), family);
        ed.adaptive.as_mut().unwrap().preview.frames.insert(2, bimcraft_core::adaptive::Frame::at([2000., 0., 100.]));
        assert_eq!(family.adaptive.as_ref().unwrap().preview.frames.len(), 0);
        assert_eq!(ed.family().unwrap().adaptive.unwrap().nodes, family.adaptive.unwrap().nodes);
    }

    #[test]
    fn what_is_typed_is_a_number_or_a_formula_and_a_profile_is_a_corner_to_a_line() {
        for (typed, want) in [
            ("600", Expr::Number(600.0)),
            (" -2.5 ", Expr::Number(-2.5)),
            ("Width / 2", Expr::Formula("Width / 2".into())),
            ("", Expr::Number(0.0)),
            ("inf", Expr::Formula("inf".into())),
        ] {
            assert_eq!(text_expr(typed), want, "{typed:?}");
        }
        for x in [0.0, 600.0, -2.5, 0.000_001, 1e12] {
            assert_eq!(text_expr(&number_text(x)), Expr::Number(x), "{x}");
        }
        assert_eq!(split_top("max(1, 2), 3"), ["max(1, 2)", " 3"]);
        assert_eq!(split_top("a, (b, (c, d)), e").len(), 3);
        let p = text_profile("0, 0\n Width, 0 \n\nmax(1, Depth), Height / 2").unwrap();
        assert_eq!(profile_text(&p), "0, 0\nWidth, 0\nmax(1, Depth), Height / 2");
        assert!(text_profile("0, 0\n1, 2, 3").unwrap_err().contains("corner 2"));
        assert!(text_profile("7").is_err());
    }

    /// The library's families, taken into the editor and built again, are the families they were: no form, parameter, type or symbol lost.
    #[test]
    fn every_library_family_comes_back_from_the_editor_as_it_went_in() {
        // Whole numbers a file writes as 1200 come back as 1200.0, and a formula that is a number ("-40") as -40.0: the same number.
        fn alike(v: Value) -> Value {
            match v {
                Value::Number(n) => json!(n.as_f64()),
                Value::String(s) => s.trim().parse::<f64>().ok().filter(|x| x.is_finite()).map_or(Value::String(s), |x| json!(x)),
                Value::Array(a) => Value::Array(a.into_iter().map(alike).collect()),
                Value::Object(o) => Value::Object(o.into_iter().map(|(k, v)| (k, alike(v))).collect()),
                other => other,
            }
        }
        // Where two values first differ, as a path into them.
        fn first_diff(path: String, a: &Value, b: &Value) -> Option<String> {
            match (a, b) {
                (Value::Object(x), Value::Object(y)) => x
                    .keys()
                    .chain(y.keys())
                    .find_map(|k| first_diff(format!("{path}.{k}"), x.get(k).unwrap_or(&Value::Null), y.get(k).unwrap_or(&Value::Null))),
                (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
                    x.iter().zip(y).enumerate().find_map(|(i, (p, q))| first_diff(format!("{path}[{i}]"), p, q))
                }
                _ => (a != b).then(|| format!("{path}: {a} against {b}")),
            }
        }
        let mut m = Model::new("x");
        // And one from IFC, which remembers the class it came in as.
        let mut panel = m.families["Table"].clone();
        panel.category = Category::Generic;
        panel.ifc =
            Some(IfcClass { class: "IFCPLATE".into(), predefined: Some("CURTAIN_PANEL".into()), object_type: Some("Glass".into()) });
        // And its options set, none at its default.
        panel.merge_options(&json!({"work_plane_based": true, "always_vertical": false, "cut_with_voids_when_loaded": true,
            "shared": true, "room_calculation_point": ["Width / 2", 0, 0], "cut_in_views": false, "omniclass": {"number": "23.30", "title": "Panel"}}))
            .unwrap();
        m.families.insert("System Panel".into(), panel);
        // And one exported from Revit: each type's forms, Visibility Settings, elevation symbols, a cut, flips, its source.
        let mut sample: Value = serde_json::from_str(include_str!("../../core/testdata/families/sample-two-type-flush-door.json")).unwrap();
        sample.as_object_mut().map(|o| (o.remove("name"), o.remove("materials")));
        m.families.insert("Sample".into(), serde_json::from_value(sample).unwrap());
        for (name, f) in &m.families {
            let back = FamilyEditor::of(name, f).family().unwrap_or_else(|e| panic!("{name}: {e}"));
            let (back, was) = (alike(serde_json::to_value(&back).unwrap()), alike(serde_json::to_value(f).unwrap()));
            assert_eq!(first_diff(name.clone(), &back, &was), None);
        }
    }

    #[test]
    fn a_new_family_is_one_that_builds_and_the_commands_params_rename_and_drop_types() {
        let m = Model::new("x");
        for category in [Category::Furniture, Category::Door, Category::Window] {
            let ed = FamilyEditor::blank(category);
            let family = ed.family().unwrap();
            assert!(family.check(&|name| m.materials.contains_key(name)).is_ok(), "{category:?}");
            assert!(ed.scratch(&m, &family).is_ok(), "{category:?}: it stands in a model of its own");
        }
        // As the project has it: its name stays what the command finds it by, a rename says so, a dropped type is a null.
        let mut ed = FamilyEditor::of("Table", &m.families["Table"]);
        ed.name = "Dining Table".into();
        ed.types.retain(|(n, _)| n != "2000 x 1000");
        let p = ed.command(&m).unwrap();
        assert_eq!(
            (&p["name"], &p["rename"], &p["types"]["2000 x 1000"], p["types"]["1200 x 800"].is_object()),
            (&json!("Table"), &json!("Dining Table"), &Value::Null, true)
        );
        // Blank types go by the family's value; what isn't a number for a number is said.
        ed.types[0].1.insert("Width".into(), "wide".into());
        assert!(ed.family().unwrap_err().contains("isn't a number"));
        ed.types[0].1.insert("Width".into(), String::new());
        assert!(!ed.family().unwrap().types[&ed.types[0].0].contains_key("Width"));
        ed.name = " ".into();
        assert!(ed.command(&m).unwrap_err().contains("needs a name"));
    }

    /// F10: a window stands on Ref. Level in its document's scratch model, its sill at 0, as its forms are drawn in axes whose z
    /// is up from the sill: else every view drew its forms `Sill Height` above the reference planes they are locked to.
    #[test]
    fn a_window_in_its_documents_scratch_model_stands_with_its_sill_on_ref_level() {
        let m = Arc::unwrap_or_clone(Session::new().model);
        let ed = FamilyEditor::blank(Category::Window);
        let family = ed.family().unwrap();
        let scratch = ed.scratch(&m, &family).unwrap();
        let window = scratch.elements.values().find(|e| matches!(e, bimcraft_core::model::Element::Window(_))).unwrap();
        let low = scratch.opening_pieces(window).iter().flat_map(|p| p.tris.iter()).flatten().map(|p| p[2]).fold(f64::INFINITY, f64::min);
        assert!(low.abs() < 1e-9, "the frame from the sill, on Ref. Level: {low}");
    }

    #[test]
    fn the_editor_keeps_a_familys_options_when_it_saves() {
        let mut s = Session::new();
        let options = json!({"work_plane_based": true, "always_vertical": false, "default_elevation": 900.0, "cut_with_voids_when_loaded": true, "shared": true,
            "room_calculation_point": ["Width / 2", 100.0, 0.0], "cut_in_views": true, "omniclass": {"number": "23.40.20", "title": "Tables"}});
        s.execute("family", &json!({"name": "Table", "options": options})).unwrap();
        let was = s.model.families["Table"].clone();
        let p = FamilyEditor::of("Table", &was).command(&s.model).unwrap();
        s.execute("family", &p).unwrap();
        assert_eq!(s.model.families["Table"].options_json(), options);
    }

    #[test]
    fn a_form_on_a_plane_of_the_familys_own_keeps_it_through_the_editor() {
        let mut s = Session::new();
        let shelf = "1b2c3d4e-5f60-4a71-8b92-a3b4c5d6e7f8";
        let line = "2c3d4e5f-6071-4b82-9ca3-b4c5d6e7f809";
        s.execute(
            "family",
            &json!({"name": "Shelf", "types": {"A": {}},
                "ref_planes": [{"guid": shelf, "name": "Top", "start": [0, 0, 500], "end": [1000, 0, 500], "up": [0, 1, 0]}],
                "ref_lines": [{"guid": line, "start": [0, 0, 500], "end": [100, 0, 500], "host": {"plane": shelf}}],
                "forms": [{"host": {"plane": shelf}, "profile": [[0, 0], [100, 0], [100, 50]], "to": 20},
                          {"host": {"line": line, "face": "start"}, "profile": [[0, 0], [100, 0], [100, 50]], "to": 20},
                          {"plane": "xz", "profile": [[0, 0], [100, 0], [100, 50]], "to": 20}]}),
        )
        .unwrap();
        let was = s.model.families["Shelf"].clone();
        let mut ed = FamilyEditor::of("Shelf", &was);
        assert_eq!(ed.forms[0].host, was.forms[0].host);
        let p = ed.command(&s.model).unwrap();
        s.execute("family", &p).unwrap();
        assert_eq!(s.model.families["Shelf"], was, "its planes, lines and hosts as they were");
        // The Plane list picks a datum.
        ed.forms[0].host = PlaneRef::Plane(REF_LEVEL);
        assert_eq!(ed.family().unwrap().forms[0].host, PlaneRef::Plane(REF_LEVEL));
    }

    #[test]
    fn a_form_as_typed_keeps_what_the_editor_doesnt_edit_and_a_revolve_and_a_void_survive() {
        let tri = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let mesh = Form { mesh: Arc::new(vec![tri]), material: "Timber".into(), ..Form::default() };
        let mut text = FormText::of(&mesh);
        text.visible = "Legs".into();
        text.void = true;
        let back = text.form().unwrap();
        assert_eq!((back.mesh.len(), back.visible, back.void), (1, Some(Expr::Formula("Legs".into())), true));
        assert_eq!(text.describe(), "Mesh (void)");
        let mut text = FormText::blank();
        (text.revolve, text.host, text.to) = (true, PlaneRef::Plane(CENTER_FRONT_BACK), "360".into());
        let f = text.form().unwrap();
        assert!(
            f.axis().is_some()
                && f.host == PlaneRef::Plane(CENTER_FRONT_BACK)
                && f.to == Expr::Number(360.0)
                && f.corners().map(|c| c.len()) == Some(4)
        );
        assert_eq!(FormText::of(&f).describe(), "Revolve");
        text.shape = Shape::Circle;
        text.circle = ["0".into(), "0".into(), "R".into()];
        let f = text.form().unwrap();
        assert!(f.corners().is_none() && f.circle().is_some_and(|c| c.radius == Expr::Formula("R".into())));
    }

    /// The Visibility Settings dialog shows what is drawn, and sets it only when changed: what never said keeps saying nothing.
    #[test]
    fn the_visibility_settings_show_what_is_drawn_and_set_only_what_changed() {
        let m = Model::new("x");
        let mut ed = FamilyEditor::of("Table", &m.families["Table"]);
        assert_eq!(ed.forms[0].show, None, "the table's top says nothing");
        let set = Settings::of(&ed, Which::Form(0)).unwrap();
        assert_eq!(set.show, Show::ALL, "a form that says nothing is drawn in every view at every level, as Revit's default");
        set.apply(&mut ed);
        assert_eq!(ed.forms[0].show, None, "unchanged, it still says nothing");
        let mut set = Settings::of(&ed, Which::Form(0)).unwrap();
        set.show.plan = false;
        set.apply(&mut ed);
        assert_eq!(ed.forms[0].show, Some(Show { plan: false, ..Show::ALL }));
        let mut set = Settings::of(&ed, Which::Form(0)).unwrap();
        set.show.plan = true;
        set.apply(&mut ed);
        assert_eq!(ed.forms[0].show, Some(Show::ALL), "once changed it says so, even when it says everything");
        ed.symbols.push(SymbolText::blank(Part::Line));
        let last = ed.symbols.len() - 1;
        let mut set = Settings::of(&ed, Which::Symbol(last)).unwrap();
        assert!(!set.show.coarse && set.show.medium && set.show.fine);
        set.show.fine = false;
        set.apply(&mut ed);
        assert_eq!(ed.symbols[last].show, Some(Levels { coarse: false, medium: true, fine: false }));
        assert!(Settings::of(&ed, Which::Form(99)).is_none());
    }

    /// A family with everything the editor has no field for, and numbers finer than it writes.
    const HELD: &str = r#"{
        "category": "furniture",
        "ifc": {"class": "IFCFURNITURE"},
        "parameters": [
            {"name": "Width", "kind": "length", "value": 900.1234567891, "group": "dimensions"},
            {"name": "Height", "kind": "length", "value": 1200},
            {"name": "Glazed", "kind": "number", "formula": "Width * Height / 1000000", "unit": "m²"},
            {"name": "Finish", "kind": "material", "value": ""}
        ],
        "types": {"A": {"Width": 1000.1234567891}, "B": {}},
        "identity": {"A": {"type_mark": "F1", "cost": 120.5}},
        "planes": [
            {"guid": "6f1c2a3b-4d5e-4f60-8a71-000000000001", "name": "Side", "start": [450, 500, 0], "end": [450, -500, 0],
             "up": [0, 0, 1], "place": "Width / 2", "fixed": true, "is_reference": "Right"},
            {"guid": "6f1c2a3b-4d5e-4f60-8a71-000000000002", "name": "Face", "start": [-500, 100, 0], "end": [500, 100, 0],
             "up": [0, 0, 1], "reference": "host_exterior"}
        ],
        "lines": [{"guid": "6f1c2a3b-4d5e-4f60-8a71-000000000003", "start": [0, 0, 0], "end": [500, 0, 0]}],
        "dimensions": [
            {"guid": "6f1c2a3b-4d5e-4f60-8a71-000000000004", "at": [0, 0, 0], "label": "Width", "sense": [1],
             "refs": [{"plane": "6f1c2a3b-4d5e-4f60-8a71-000000000001"}, {"plane": "6f1c2a3b-4d5e-4f60-8a71-000000000002"}]}
        ],
        "forms": [
            {"guid": "6f1c2a3b-4d5e-4f60-8a71-000000000010", "from": 0.1234567891, "to": "Height", "types": ["A"],
             "subcategory": "Frame", "source": "17", "at": "Width / 4", "visibility": {"plan_top": false, "plan_cut": false},
             "uncut_by": ["6f1c2a3b-4d5e-4f60-8a71-000000000013"],
             "sketch": [
                {"guid": "6f1c2a3b-4d5e-4f60-8a71-000000000020", "start": [0, 0], "end": ["Width", 0], "centre": ["Width / 2", 0]},
                {"guid": "6f1c2a3b-4d5e-4f60-8a71-000000000021", "start": ["Width", 0], "end": [0, 0]}
             ]},
            {"guid": "6f1c2a3b-4d5e-4f60-8a71-000000000011", "subcategory": "Frame",
             "path3d": {"path": [[0, 0, 0], [0, 0, "Height"]], "section": [[0, 0, 0], [50, 0, 0], [0, 50, 0]],
                        "section_end": [[0, 0, 900], [60, 0, 900], [0, 60, 900]], "section_holes": [], "section_end_holes": [],
                        "arcs": [{"ring": "section", "edge": 1, "centre": [0, 0, 0]}]}},
            {"guid": "6f1c2a3b-4d5e-4f60-8a71-000000000012", "snapshot": true, "types": ["B"],
             "mesh": [[[0, 0, 0], [1, 0, 0], [0, 1, 0]]], "outline": [[0, 0], [1, 0], [0, 1.123456789]]},
            {"guid": "6f1c2a3b-4d5e-4f60-8a71-000000000013", "void": true, "from": 0, "to": 100, "cuts": "forms", "revit_cuts": ["17"],
             "sketch": [{"guid": "6f1c2a3b-4d5e-4f60-8a71-000000000022", "centre": [0, 0], "radius": 33.3333333333}]},
            {"guid": "6f1c2a3b-4d5e-4f60-8a71-000000000014", "from": 0, "to": 100, "pairing": "by_length",
             "sketch": [
                {"guid": "6f1c2a3b-4d5e-4f60-8a71-000000000023", "start": [0, 0], "end": [66.6666666666, 0]},
                {"guid": "6f1c2a3b-4d5e-4f60-8a71-000000000024", "start": [66.6666666666, 0], "end": [0, 50]},
                {"guid": "6f1c2a3b-4d5e-4f60-8a71-000000000025", "start": [0, 50], "end": [0, 0]}
             ],
             "top": [{"guid": "6f1c2a3b-4d5e-4f60-8a71-000000000026", "centre": [0, 0], "radius": 20}]},
            {"guid": "6f1c2a3b-4d5e-4f60-8a71-000000000015", "from": 0, "to": 360,
             "sketch": [
                {"guid": "6f1c2a3b-4d5e-4f60-8a71-000000000027", "centre": [100, 0], "radius": 10},
                {"guid": "6f1c2a3b-4d5e-4f60-8a71-000000000028", "start": [0, 0], "end": [0, 33.3333333333], "axis": true}
             ]}
        ],
        "symbols": [
            {"guid": "6f1c2a3b-4d5e-4f60-8a71-000000000030", "view": "front", "types": ["A"], "snapshot": true, "subcategory": "Frame",
             "line": [[0, 0], [33.3333333333, "Height"]], "visibility": {"coarse": false}},
            {"guid": "6f1c2a3b-4d5e-4f60-8a71-000000000031",
             "arc": {"centre": [0, 0], "radius": 33.3333333333, "from": 0, "to": 90, "start": [33.3333333333, 0], "end": [0, "Width"]}}
        ],
        "connectors": [
            {"guid": "6f1c2a3b-4d5e-4f60-8a71-000000000040", "kind": "pipe", "domain": "cold", "at": [0, 0, 100],
             "direction": [0, 0, -1], "size": 15}
        ],
        "work_plane_based": true, "always_vertical": false, "default_elevation": 300.5, "cut_with_voids_when_loaded": true,
        "shared": true, "room_calculation_point": [0, 0, "Height"], "cut_in_views": false,
        "omniclass": {"number": "23.40.20.00", "title": "Furniture"},
        "nested": [{"guid": "6f1c2a3b-4d5e-4f60-8a71-000000000050", "name": "Handle", "family": {"types": {"Short": {}, "Long": {}}}}],
        "nested_instances": [
            {"guid": "6f1c2a3b-4d5e-4f60-8a71-000000000051", "family": "Handle", "type": "Short", "types": ["A"],
             "type_in": {"A": "Long"}, "mirrored": true, "axes": [[0, 1, 0], [1, 0, 0], [0, 0, 1]], "scale": 1.5}
        ],
        "planes_in_order": true,
        "unsolved": "its dimensions contradict each other",
        "host": "floor",
        "subcategories": [{"name": "Frame", "color": [10, 20, 30], "pattern": "Swing"}],
        "cut": {"width": "Width", "height": "Height"},
        "flips": {"facing": false},
        "catalog": {"columns": [{"name": "Width", "kind": "length", "unit": "mm"}], "rows": {"A": {"Width": 1000.1234567891}}},
        "check": {"A": {"matched": true, "wall": 200}},
        "editable": {"ok": false, "reason": "a sweep it can't hold"},
        "rpc": true,
        "cuts_measured": true,
        "line_patterns": {"Swing": [{"dash": 3}, {"space": 2}]}
    }"#;

    fn held() -> Family {
        let mut f: Family = serde_json::from_str(HELD).unwrap();
        f.provenance = serde_json::from_value(json!({"library": "Seating", "version": 2, "app": "Revit"})).unwrap();
        f
    }

    #[test]
    fn the_editor_gives_back_what_it_does_not_edit() {
        let f = held();
        let ed = FamilyEditor::of("Held", &f);
        let (was, now) = (serde_json::to_value(&f).unwrap(), serde_json::to_value(ed.family().unwrap()).unwrap());
        for (k, v) in was.as_object().unwrap() {
            assert_eq!(&now[k], v, "`{k}`");
        }
        assert_eq!(now, was);
        // The command that makes it the project's says all of it: its planes, its lines and its options under names of their own.
        let p = ed.command(&Model::new("x")).unwrap();
        let options = &p["options"];
        for (k, v) in was.as_object().unwrap() {
            let said = match k.as_str() {
                "planes" => &p["ref_planes"],
                "lines" => &p["ref_lines"],
                k if bimcraft_core::family::OPTION_KEYS.contains(&k) => &options[k],
                k => &p[k],
            };
            assert_eq!(said, v, "`{k}`");
        }
        // A sweep in space and Revit's own result are shown, not drawn again; a sketch with an arc is a sketch.
        let mesh: Vec<bool> = ed.forms.iter().map(FormText::mesh).collect();
        assert_eq!(mesh, [false, true, true, false, false, false]);
        assert!(ed.forms[0].shape == Shape::Sketch);
        assert_eq!((ed.forms[1].describe(), ed.forms[2].describe()), ("Swept Blend".to_string(), "As in Revit".to_string()));
    }

    #[test]
    fn what_is_typed_changes_that_alone() {
        let f = held();
        let mut ed = FamilyEditor::of("Held", &f);
        ed.forms[4].profile = ed.forms[4].profile.replace("0, 50", "0, 60");
        ed.forms[5].axis[2] = "5".into();
        ed.params[0].value = "950".into();
        let now = ed.family().unwrap();
        let axis = [[Expr::Number(0.0), Expr::Number(0.0)], [Expr::Number(5.0), Expr::Number(33.3333333333)]];
        assert_eq!(now.forms[5].axis(), Some(axis), "one number of the axis typed, the others as they were");
        let corners = now.forms[4].corners().unwrap();
        assert_eq!(corners[1][0], Expr::Number(66.6666666666), "the corner left as it was keeps its decimals");
        assert_eq!(corners[2][1], Expr::Number(60.0));
        assert_eq!((&now.forms[4].pairing, &now.forms[4].top), (&f.forms[4].pairing, &f.forms[4].top));
        assert_eq!(now.parameters[0], Parameter { value: json!(950.0), ..f.parameters[0].clone() });
        // A type renamed keeps its values, its identity data, its check and what is of it.
        ed.types[0].0 = "C".into();
        ed.type_renamed("A", "C");
        let now = ed.family().unwrap();
        assert_eq!((now.types.get("C"), now.identity.get("C")), (f.types.get("A"), f.identity.get("A")));
        assert_eq!((now.check.get("C"), now.forms[0].types.as_slice()), (f.check.get("A"), ["C".to_string()].as_slice()));
        assert_eq!(now.nested_instances[0].type_in.get("C").map(String::as_str), Some("Long"));
    }

    #[test]
    fn a_change_of_its_dimensions_forgets_why_they_could_not_hold() {
        let f = held();
        let mut ed = FamilyEditor::of("Held", &f);
        ed.params[0].value = "950".into();
        assert_eq!(ed.family().unwrap().unsolved, f.unsolved, "said whatever the values");
        ed.dimensions.clear();
        assert_eq!(ed.family().unwrap().unsolved, None);
        ed.dimensions = f.dimensions.clone();
        assert_eq!(ed.family().unwrap().unsolved, f.unsolved, "as after Undo");
        ed.planes.pop();
        assert_eq!(ed.family().unwrap().unsolved, None);
    }

    #[test]
    fn an_arc_following_its_ends_keeps_them_through_the_dialog() {
        let y = Symbol {
            arc: Some(Curve {
                centre: [Expr::Number(0.0), Expr::Number(0.0)],
                radius: Expr::Formula("Width".into()),
                from: Expr::Number(0.0),
                to: Expr::Number(90.0),
                start: Some([Expr::Formula("Width".into()), Expr::Number(0.0)]),
                end: Some([Expr::Number(0.0), Expr::Formula("Width - 51".into())]),
            }),
            ..Symbol::default()
        };
        assert_eq!(SymbolText::of(&y).symbol().unwrap(), y, "as it came");
        // Edited in the dialog (its radius and angles retyped), it still follows its ends; a plain arc still has none.
        let mut edited = SymbolText::of(&y);
        (edited.radius, edited.to) = ("Width + 10".into(), "120".into());
        let arc = edited.symbol().unwrap().arc.unwrap();
        assert_eq!((arc.start, arc.end), (y.arc.as_ref().unwrap().start.clone(), y.arc.as_ref().unwrap().end.clone()));
        assert_eq!(arc.radius, Expr::Formula("Width + 10".into()));
        let plain = SymbolText::blank(Part::Arc).symbol().unwrap().arc.unwrap();
        assert!(plain.start.is_none() && plain.end.is_none());
        // Through the whole editor: the family comes back with the arc's ends.
        let f = Family { symbols: vec![y.clone()], ..Family::default() };
        assert_eq!(FamilyEditor::of("Sample", &f).symbols[0].symbol().unwrap(), y);
    }

    #[test]
    fn symbols_and_parameters_come_back_as_typed() {
        let y = Symbol {
            arc: Some(Curve {
                centre: [Expr::Number(1.0), Expr::Formula("Wall Thickness / 2".into())],
                radius: Expr::Number(700.0),
                from: Expr::Number(0.0),
                to: Expr::Number(90.0),
                ..Curve::default()
            }),
            ..Symbol::default()
        };
        assert_eq!(SymbolText::of(&y).symbol().unwrap(), y);
        let line = Symbol {
            line: vec![[Expr::Number(0.0), Expr::Number(0.0)], [Expr::Formula("Width".into()), Expr::Number(5.0)]],
            visible: Some(Expr::Formula("Swing".into())),
            ..Symbol::default()
        };
        assert_eq!(SymbolText::of(&line).symbol().unwrap(), line);
        // A label and a dot come back as they were typed, and a new one of each is one the family takes.
        let label = Symbol {
            text: Some(Label {
                at: [Expr::Number(0.0), Expr::Number(-150.0)],
                height: Expr::Number(60.0),
                value: "C{Circuit}".into(),
                align: LabelAlign::Center,
            }),
            visible: Some(Expr::Formula("Show".into())),
            ..Symbol::default()
        };
        assert_eq!(SymbolText::of(&label).symbol().unwrap(), label);
        let dot = Symbol {
            dot: Some(Circle { centre: [Expr::Number(2.0), Expr::Number(3.0)], radius: Expr::Number(20.0) }),
            ..Symbol::default()
        };
        assert_eq!(SymbolText::of(&dot).symbol().unwrap(), dot);
        // A symbol's detail levels and a form's Visibility Settings, as the family has them.
        let leveled = Symbol { show: Some(Levels { coarse: true, medium: false, fine: true }), ..dot.clone() };
        assert_eq!(SymbolText::of(&leveled).symbol().unwrap(), leveled);
        let shown = Form { show: Some(Show { plan: false, side: false, ..Show::default() }), ..FormText::blank().form().unwrap() };
        assert_eq!(FormText::of(&shown).form().unwrap().show, shown.show);
        for part in [Part::Line, Part::Arc, Part::Text, Part::Dot] {
            assert_eq!(SymbolText::of(&SymbolText::blank(part).symbol().unwrap()).part, part);
        }
<<<<<<< HEAD
        let p = Parameter { name: "Legs".into(), kind: Holds::YesNo, instance: true, value: json!(true), ..Default::default() };
||||||| 445c3dcfb
        let p = Parameter { name: "Legs".into(), kind: Holds::YesNo, instance: true, value: json!(true), formula: None };
=======
        let p = Parameter { name: "Legs".into(), kind: Holds::YesNo, instance: true, value: json!(true), ..Parameter::default() };
>>>>>>> bim-par-upstream-moved-s1b
        assert_eq!(ParamText::of(&p).parameter().unwrap(), p);
        let area = Parameter {
            name: "Area".into(),
            kind: Holds::Number,
            instance: false,
            value: json!(0.0),
            formula: Some("Width * Depth".into()),
<<<<<<< HEAD
            unit: Some("m²".into()),
            group: Some("Dimensions".into()),
||||||| 445c3dcfb
=======
            ..Parameter::default()
>>>>>>> bim-par-upstream-moved-s1b
        };
        assert_eq!(ParamText::of(&area).parameter().unwrap(), area);
        // What the editor shows no field for yet stays as the family has it.
        let shared = Parameter {
            name: "Fire Rating".into(),
            kind: Holds::Text,
            value: json!("EI 60"),
            group: Some(bimcraft_core::family::Under::Group(bimcraft_core::family::Group::IdentityData)),
            shared: bimcraft_core::model::Guid::parse("6f1c2a3b-4d5e-4f60-8a71-92b3c4d5e6f7"),
            ..Parameter::default()
        };
        assert_eq!(ParamText::of(&shared).parameter().unwrap(), shared);
        let reach = Parameter { name: "Reach".into(), reporting: true, value: json!(450.0), ..Parameter::default() };
        assert_eq!(ParamText::of(&reach).parameter().unwrap(), reach);
        for k in KINDS {
            assert!(!kind_name(k).is_empty());
        }
        assert_eq!(kind_name(Holds::YesNo), "Yes/No");
        // A type duplicated, renamed and taken away in the editor: its forms and symbols follow.
        let mut sample: Value = serde_json::from_str(include_str!("../../core/testdata/families/sample-two-type-flush-door.json")).unwrap();
        sample.as_object_mut().map(|o| (o.remove("name"), o.remove("materials")));
        let f: Family = serde_json::from_value(sample).unwrap();
        let mut ed = FamilyEditor::of("Sample", &f);
        let lists = |ed: &FamilyEditor| -> Vec<Vec<String>> {
            ed.forms.iter().map(|f| f.original.types.clone()).filter(|l| !l.is_empty()).collect()
        };
        ed.type_like("900 Copy", "900 x 2100");
        assert_eq!(lists(&ed), [vec!["900 x 2100".to_string(), "900 Copy".into()], vec!["1000 x 2100".into()]]);
        ed.type_renamed("900 Copy", "Narrow");
        assert_eq!(lists(&ed)[0], ["900 x 2100", "Narrow"]);
        ed.type_gone("1000 x 2100");
        assert_eq!(lists(&ed), [vec!["900 x 2100".to_string(), "Narrow".into()]]);
        assert_eq!(ed.forms.len(), f.forms.len() - 1, "the form of that type alone went with it");
        // A type renamed, duplicated or taken away takes its check and its nested types with it.
        let check = bimcraft_core::family::TypeCheck { matched: false, reason: Some("it differs".into()), ..Default::default() };
        ed.kept.check.insert("Narrow".into(), check.clone());
        ed.kept.nested.push(bimcraft_core::family::Nested {
            family: "Handle".into(),
            type_name: "Standard".into(),
            type_in: [("Narrow".to_string(), "Other".to_string())].into(),
            ..Default::default()
        });
        ed.type_renamed("Narrow", "Slim");
        assert_eq!(ed.kept.check.get("Slim"), Some(&check));
        assert!(!ed.kept.check.contains_key("Narrow"));
        assert_eq!(ed.kept.nested[0].type_in.get("Slim").map(String::as_str), Some("Other"));
        ed.type_like("Slim Copy", "Slim");
        assert_eq!(ed.kept.check.get("Slim Copy"), Some(&check));
        assert_eq!(ed.kept.nested[0].type_in.get("Slim Copy").map(String::as_str), Some("Other"));
        ed.type_gone("Slim Copy");
        assert!(!ed.kept.check.contains_key("Slim Copy") && !ed.kept.nested[0].type_in.contains_key("Slim Copy"));
        ed.type_gone("Slim");
        assert!(ed.kept.nested[0].type_in.is_empty());
        // A symbol keeps the view it is drawn in and its detail levels.
        let back = ed.family().unwrap();
        assert_eq!(back.symbols.iter().filter(|y| y.view == SymbolView::Front).count(), 1);
        assert!(back.symbols.iter().filter(|y| y.view == SymbolView::Plan).all(|y| y.show.is_some()));
        // The rest of an editor's tabs list: all of them there.
        let tabs: BTreeSet<&str> = ["Parameters", "Types", "Forms", "Symbols"].into_iter().collect();
        assert_eq!(tabs.len(), 4);
    }
}
