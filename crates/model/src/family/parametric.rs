//! What a family from Revit keeps in BIMCraft beside its parts: how its reference planes are placed for each type, its type
//! catalog, and the check of its parametric result against Revit's own per type (`check`, `editable`). [`Family::placed_planes`]
//! places the planes one axis at a time, as Revit's regeneration does: what is fixed stays (the origin, the host's faces, a plane
//! that says so), a labelled dimension keeps its parameter's value, a locked one its own, an EQ one spaces its chain equally, and
//! a plane nothing places stays where it is. That is for a family whose planes are placed in order (`planes_in_order`), whose
//! lines and forms are then solved with the planes held there (`constraints.rs`).

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::constraints::MAX_DIM_REFS;
use super::{
    DATUMS, DimRef, Expr, Family, FamilyDimension, Kind, MAX_COORD, MAX_TEXT, RefPlane, Unsat, Val, nameable, names, number, one_line,
};
use crate::ids::Guid;

/// The most references all of a family's dimensions between planes measure between together, where they place its planes.
pub const MAX_DIMENSION_REFERENCES: usize = 4 * MAX_DIM_REFS;
/// Rows and columns a type catalog may hold.
pub const MAX_CATALOG: usize = 1000;
/// How far apart what a dimension says and where its planes end up may be, mm, before it is over-constrained.
const SOLVED: f64 = 0.01;

/// The family axis a reference plane is square to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Axis {
    #[default]
    X,
    Y,
    Z,
}

impl Axis {
    pub const ALL: [Axis; 3] = [Axis::X, Axis::Y, Axis::Z];

    pub fn index(self) -> usize {
        match self {
            Axis::X => 0,
            Axis::Y => 1,
            Axis::Z => 2,
        }
    }
}

/// A column of a type catalog: its name, its kind (`length`, `number`, `text`…) and its unit, as Revit's catalog header says.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CatalogColumn {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
}

/// A type catalog (Revit's `.txt` beside a family): its columns and a row of values for each type it offers.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    #[serde(default)]
    pub columns: Vec<CatalogColumn>,
    #[serde(default)]
    pub rows: BTreeMap<String, BTreeMap<String, Value>>,
}

/// Whether a type's parametric result matched Revit's own when the family came in, and why not: the check runs once, at
/// import, for each type as Revit exported it ([`Family::run_check`]). A matched type draws its parametric forms; one that
/// didn't, Revit's (its `snapshot` forms and symbols), until someone changes it. `edited`: changed since it came in (its values,
/// the family's definition, or switched to BIMCraft's rebuild): BIMCraft's rebuild is what it is from then on, drawn whatever
/// the check said, and never compared with Revit's result again. `wall`: a door's or a window's, the thickness of the wall
/// Revit's result was made in, which it was checked in; `opening`: the opening Revit cut in it. A type with no check (one made since, not like another) was never
/// checked.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TypeCheck {
    pub matched: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub edited: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wall: Option<f64>,
    /// A door's or a window's opening in the wall as Revit made it, mm: its width, its height and where it starts over the
    /// sill (negative: below it). The check compared it with the one BIMCraft cuts; a type drawn as Revit made it cuts it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opening: Option<[f64; 3]>,
    /// What isn't wrong enough to fail the type but that someone should know: a form or a void of the definition that is not
    /// a closed solid, which is therefore cut by the older, limited cutter ([`Family::open_forms`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

impl TypeCheck {
    /// Whether it draws Revit's result: it didn't match, and nobody has changed it since.
    pub fn as_revit(&self) -> bool {
        !self.matched && !self.edited
    }
}

/// Whether the family can be edited in BIMCraft as in Revit's Family Editor: every type matched and nothing left
/// untranslated; else why not, in plain words, and what the translation couldn't carry over.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Editable {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub untranslated: Vec<String>,
}

/// The name a plane's position goes by among a type's values: what `ref(Name)` reads.
pub fn ref_key(name: &str) -> String {
    format!("ref({name})")
}

impl Family {
    /// Whether it carries Revit's own result for some types (`snapshot` forms or symbols): the fallback.
    pub fn has_snapshot(&self) -> bool {
        self.forms.iter().any(|f| f.snapshot) || self.symbols.iter().any(|y| y.snapshot)
    }

    /// Whether type `type_name` draws Revit's own result (its `snapshot` forms and symbols) rather than its parametric ones:
    /// one whose check failed and that nobody has changed since ([`TypeCheck::as_revit`]), or any type of a family that came
    /// with Revit's result and no definition. A type never checked (made since) draws its definition.
    pub fn draws_snapshot(&self, type_name: &str) -> bool {
        if !self.has_snapshot() {
            return false;
        }
        match self.check.get(type_name) {
            Some(c) => c.as_revit(),
            None => {
                !self.has_parametric()
                    && (self.forms.iter().any(|f| f.snapshot && f.of_type(type_name))
                        || self.symbols.iter().any(|y| y.snapshot && y.of_type(type_name)))
            }
        }
    }

    /// Whether a nested part of this family, type `type_name` sized by `values` (what its parent hands it, worked out in a wall
    /// `wall` thick), is drawn as Revit made it ([`Family::draws_snapshot`]) rather than from its definition. Revit always
    /// regenerates a nested family with the values its parent hands it, so its result for the type is right only at the
    /// type's own values: where the parent hands others, the definition draws it (a family with no definition keeps Revit's).
    pub(crate) fn draws_revit_result(&self, type_name: &str, values: &BTreeMap<String, Val>, wall: f64) -> bool {
        if !self.draws_snapshot(type_name) {
            return false;
        }
        if !self.has_parametric() {
            return true;
        }
        let Ok(own) = self.values_in(type_name, &BTreeMap::new(), wall) else { return true };
        values.iter().all(|(k, v)| match (v, own.get(k)) {
            (Val::Number(a), Some(Val::Number(b))) => (a - b).abs() <= 0.01,
            (Val::Number(_), _) => false,
            _ => true,
        })
    }

    /// Whether a nested part's solids are Revit's own forms ([`Family::draws_snapshot_forms`]): always for an RPC family's, and
    /// else where Revit's result is right at the values its parent hands it ([`Family::draws_revit_result`]).
    pub(crate) fn draws_revit_forms(&self, type_name: &str, values: &BTreeMap<String, Val>, wall: f64) -> bool {
        (self.draws_snapshot_forms(type_name) && !self.draws_snapshot(type_name)) || self.draws_revit_result(type_name, values, wall)
    }

    /// Whether type `type_name`'s solids are Revit's own result (its `snapshot` forms): when it draws that result
    /// ([`Family::draws_snapshot`]), and always for an RPC family's, whose 3D is a render placeholder no rules can rebuild.
    pub fn draws_snapshot_forms(&self, type_name: &str) -> bool {
        (self.rpc && self.forms.iter().any(|f| f.snapshot && f.of_type(type_name))) || self.draws_snapshot(type_name)
    }

    /// Where each plane of its own that is square to one of its axes is for these `values` (a type's parameters worked out), by
    /// GUID: along +x, +y or +z, mm, whichever way its normal looks. For a family whose planes are placed in order; none in
    /// another. Where the `place` of one reads where another is for these values, no dimension moves any: they stand as
    /// [`Family::standing_planes`] has them, and that is no error by itself. Where its dimensions can't all hold, why, in either
    /// case: they stand so then too.
    pub fn placed_planes(&self, values: &BTreeMap<String, Val>) -> Result<BTreeMap<Guid, f64>, String> {
        if !self.planes_in_order {
            return Ok(BTreeMap::new());
        }
        if let Some(why) = &self.unsolved {
            return Err(why.clone());
        }
        let (stands, reading) = self.stands(values)?;
        let placed = self.place(reading.as_ref().unwrap_or(&stands), values, &[], &[]).map_err(|e| e.message)?;
        Ok(if reading.is_some() { stands } else { placed })
    }

    /// Why its dimensions can't place its planes in order for these values, and which of them are in it: none where they can, and
    /// for a family whose planes stand as they are drawn.
    pub fn unplaceable(&self, values: &BTreeMap<String, Val>) -> Option<Unsat> {
        if !self.planes_in_order || self.unsolved.is_some() {
            return None;
        }
        let (stands, reading) = self.stands(values).ok()?;
        self.place(reading.as_ref().unwrap_or(&stands), values, &[], &[]).err()
    }

    /// Where each plane of its own square to one of its axes stands along it (+x, +y or +z) if no dimension moves it: at its
    /// `place`, or as drawn. A `place` that reads another plane's reads where that one, listed before it, stands. One whose
    /// `place` can't be worked out is left out.
    pub(super) fn standing_planes(&self, values: &BTreeMap<String, Val>) -> BTreeMap<Guid, f64> {
        let mut known = self.unplaced(values);
        let (mut out, mut read) = (BTreeMap::new(), HashMap::new());
        for p in self.planes.iter().filter(|p| !p.datum()) {
            let Some(axis) = p.square_to() else { continue };
            let Ok(x) = p.place.as_ref().map_or(Ok(p.start[axis.index()]), |e| number(e, &known, &mut read)) else { continue };
            // Owned where a place reads another's alone: nothing else asks where one stands.
            if let Cow::Owned(known) = &mut known {
                known.insert(ref_key(&p.name), Val::Number(x));
            }
            out.insert(p.guid, x);
        }
        out
    }

    /// [`Family::standing_planes`], and, where the `place` of one reads where another is for these values (an `if` that takes its
    /// other side reads none), what its dimensions are asked of: those, with each that reads one listed after it. Why, where one
    /// can't be worked out even so.
    #[allow(clippy::type_complexity)]
    fn stands(&self, values: &BTreeMap<String, Val>) -> Result<(BTreeMap<Guid, f64>, Option<BTreeMap<Guid, f64>>), String> {
        let (stands, bare) = (self.standing_planes(values), self.unplaced(values));
        let own = || self.planes.iter().filter(|p| !p.datum() && p.square_to().is_some());
        // Where no place says where another plane is, each was worked out there already.
        if matches!(bare, Cow::Borrowed(_)) && own().all(|p| stands.contains_key(&p.guid)) {
            return Ok((stands, None));
        }
        let mut known = bare.clone();
        if let Cow::Owned(known) = &mut known {
            known.extend(own().filter_map(|p| Some((ref_key(&p.name), Val::Number(*stands.get(&p.guid)?)))));
        }
        let (mut read, mut reading) = (HashMap::new(), None);
        for p in own() {
            let Some(place) = &p.place else { continue };
            if let Err(e) = number(place, &bare, &mut read) {
                let Ok(x) = number(place, &known, &mut read) else { return Err(format!("{}: {e}", said(p))) };
                reading.get_or_insert_with(|| stands.clone()).insert(p.guid, x);
            }
        }
        Ok((stands, reading))
    }

    /// `values` without where any plane is, which they hold once its planes were placed for them; as they are where no `place`
    /// reads one.
    fn unplaced<'a>(&self, values: &'a BTreeMap<String, Val>) -> Cow<'a, BTreeMap<String, Val>> {
        let reads = |e: &Expr| matches!(e, Expr::Formula(f) if names(f).is_ok_and(|n| n.iter().any(|n| n.starts_with("ref("))));
        if !self.planes.iter().filter_map(|p| p.place.as_ref()).any(reads) {
            return Cow::Borrowed(values);
        }
        Cow::Owned(values.iter().filter(|(k, _)| !k.starts_with("ref(")).map(|(k, v)| (k.clone(), v.clone())).collect())
    }

    /// Where its planes go when those of `pins` are put where they say (along the family's own axes), the labels of the dimensions
    /// `free` (by place) let go: a family flexed for `values` already, so each other plane stays where it is drawn unless a
    /// dimension moves it. Where its dimensions don't place its planes for these values, those of `pins` alone move.
    pub(super) fn dragged_planes(
        &self,
        values: &BTreeMap<String, Val>,
        pins: &[(Guid, f64)],
        free: &[usize],
    ) -> Result<BTreeMap<Guid, f64>, Unsat> {
        let own = self.planes.iter().filter(|p| !p.datum());
        let mut stands: BTreeMap<Guid, f64> = own.filter_map(|p| Some((p.guid, p.start[p.square_to()?.index()]))).collect();
        let placed = self.placed_planes(values).and_then(|_| match self.stands(values)? {
            (_, Some(_)) => Err("its dimensions place no plane while the place of one reads where another is".to_string()),
            _ => Ok(()),
        });
        if let Err(e) = placed {
            // Its labels place nothing, so no drag gives them another length.
            if !free.is_empty() {
                return Err(Unsat::from(e));
            }
            stands.extend(pins.iter().copied());
            return Ok(stands);
        }
        self.place(&stands, values, pins, free)
    }

    /// Whether dimension `d` is one its planes are placed by, in order: between planes alone, each square to one of the family's
    /// axes and turned by no pivot. The others are solved with the planes held ([`Family::solve`]).
    pub(super) fn places_planes(&self, d: &FamilyDimension) -> bool {
        let in_order = |g: &Guid| self.planes.iter().any(|p| p.guid == *g && p.in_order().is_some()) || DATUMS.contains(g);
        self.planes_in_order && d.kind.is_aligned() && d.refs.iter().all(|r| matches!(r, DimRef::Plane(g) if in_order(g)))
    }

    /// `stands`, each plane that is placed in order where the fixed ones, `pins` and its dimensions put it, but the labels of
    /// those of `free`; one nothing places where it stands. Over or wrongly constrained, why.
    fn place(
        &self,
        stands: &BTreeMap<Guid, f64>,
        values: &BTreeMap<String, Val>,
        pins: &[(Guid, f64)],
        free: &[usize],
    ) -> Result<BTreeMap<Guid, f64>, Unsat> {
        let mut out = stands.clone();
        let placing: Vec<(usize, &FamilyDimension)> = self.dimensions.iter().enumerate().filter(|(_, d)| self.places_planes(d)).collect();
        for axis in Axis::ALL {
            let planes: Vec<&RefPlane> = self.planes.iter().filter(|p| p.in_order() == Some(axis)).collect();
            if planes.iter().all(|p| p.datum()) {
                continue;
            }
            let at: Vec<f64> = planes.iter().map(|p| stands.get(&p.guid).copied().unwrap_or(0.0)).collect();
            let alone = |k: usize| -> Vec<f64> { (0..planes.len()).map(|j| if j == k { 1.0 } else { 0.0 }).collect() };
            let mut rows: Vec<Equation> = Vec::new();
            // What is put somewhere, and what stays where it is: the planes at the origin, and a host's face (where the wall puts it).
            for (k, p) in planes.iter().enumerate() {
                if let Some((_, to)) = pins.iter().find(|(g, _)| *g == p.guid) {
                    rows.push(Equation { of: alone(k), to: *to, who: said(p), dim: None });
                } else if p.stays() {
                    rows.push(Equation { of: alone(k), to: at[k], who: format!("{}, which stays", said(p)), dim: None });
                }
            }
            for &(i, d) in &placing {
                let who = format!("dimension {}", i + 1);
                let wrong = |message: String| Unsat { message, dims: vec![i], over: true };
                let ks: Vec<Option<usize>> =
                    d.refs.iter().map(|r| planes.iter().position(|p| matches!(r, DimRef::Plane(g) if *g == p.guid))).collect();
                // A dimension of another axis is that axis' to solve.
                if ks.iter().all(Option::is_none) {
                    continue;
                }
                let ks: Vec<usize> = ks
                    .into_iter()
                    .collect::<Option<_>>()
                    .ok_or_else(|| wrong(format!("{who} measures between planes along different axes")))?;
                let sense = |j: usize| if d.sense.as_ref().and_then(|s| s.get(j)).is_some_and(|s| *s < 0) { -1.0 } else { 1.0 };
                let gap = |j: usize| {
                    let mut a = vec![0.0; planes.len()];
                    a[ks[j + 1]] += sense(j);
                    a[ks[j]] -= sense(j);
                    a
                };
                if d.equal {
                    for j in 0..ks.len().saturating_sub(2) {
                        let of = gap(j).iter().zip(gap(j + 1)).map(|(x, y)| x - y).collect();
                        rows.push(Equation { of, to: 0.0, who: format!("{who} (EQ)"), dim: Some(i) });
                    }
                }
                // A reporting parameter says what the dimension comes to.
                let label = d.label.as_deref().filter(|l| !self.reporting(l));
                if let Some(label) = label {
                    if free.contains(&i) {
                        continue;
                    }
                    let Some(Val::Number(x)) = values.get(label) else {
                        return Err(wrong(format!("{who}: its label `{label}` isn't a number parameter of the family")));
                    };
                    if ks.len() != 2 {
                        return Err(wrong(format!("{who}: a labelled dimension measures between two planes")));
                    }
                    rows.push(Equation { of: gap(0), to: *x, who, dim: Some(i) });
                    continue;
                }
                for l in d.locked.iter().filter(|l| l.segment + 1 < ks.len()) {
                    rows.push(Equation { of: gap(l.segment), to: l.length, who: who.clone(), dim: Some(i) });
                }
            }
            for (p, x) in planes.iter().zip(solve_rows(rows, &at)?).filter(|(p, _)| !p.datum()) {
                out.insert(p.guid, x);
            }
        }
        Ok(out)
    }

    /// Which way each of `refs`, planes in the order a dimension measures between them, is from the one before it as it is drawn:
    /// the `sense` of a dimension drawn between them. None where each is toward +x, +y or +z, which is what none says, and in a
    /// family whose planes aren't placed in order, where none is read.
    pub fn sense_between(&self, refs: &[DimRef]) -> Option<Vec<i8>> {
        let ways: Vec<i8> = refs.windows(2).map(|w| way_between(&self.planes, &w[0], &w[1])).collect();
        (self.planes_in_order && ways.contains(&-1)).then_some(ways)
    }

    /// The formulas that read where a plane is, by its name (`ref(Name)`), saying the name it has now: those planes of `was`, its
    /// planes before a change, that have another name since. What renames a plane calls it.
    pub fn planes_renamed(&mut self, was: &[RefPlane]) {
        let renamed: BTreeMap<String, String> = was
            .iter()
            .filter(|p| !p.datum() && !p.name.is_empty() && !p.guid.is_nil())
            .filter_map(|p| Some((p.name.clone(), self.planes.iter().find(|q| q.guid == p.guid)?.name.clone())))
            .filter(|(from, to)| !to.is_empty() && from != to)
            .collect();
        if !renamed.is_empty() {
            self.formulas_mut(&mut |f| *f = super::reworded(f, true, &|n| renamed.get(n).map(String::as_str)));
        }
    }

    /// Whether plane `g` may be taken away: no formula reads where it is (`ref(Name)`); else which does. What deletes a plane asks
    /// it first.
    pub fn plane_unread(&self, g: Guid) -> Result<(), String> {
        let Some(p) = self.planes.iter().find(|p| p.guid == g && !p.name.is_empty()) else { return Ok(()) };
        let key = ref_key(&p.name);
        match super::validate::every_formula(self).into_iter().find(|(_, f)| names(f).is_ok_and(|n| n.contains(&key))) {
            Some((who, f)) => Err(format!("plane `{}` can't go while {who} reads where it is: formula `{f}`", p.name)),
            None => Ok(()),
        }
    }

    /// Whether `d`, one its planes are placed by, is labelled with the thickness of the wall a door or a window stands in.
    pub(super) fn labels_a_wall(&self, d: &FamilyDimension) -> bool {
        self.category.hosted() && d.label.as_deref() == Some(super::WALL) && self.places_planes(d)
    }

    /// Whether what it keeps of Revit's is sound: its planes that are placed in order named as a formula can say them (`ref(Name)`);
    /// the dimensions that place them between planes it has, labelled with number parameters; its nested parts' types and axes; its
    /// catalog and its types' checks, within the limits.
    pub(crate) fn check_parametric(&self) -> Result<(), String> {
        let placing = |d: &&FamilyDimension| self.planes_in_order && d.kind.is_aligned() && d.refs.iter().all(is_plane);
        // Each is a row of the solver for every gap it measures: all of them together are bounded, as the solver's work is, at every
        // draw.
        if self.dimensions.iter().filter(placing).map(|d| d.refs.len()).sum::<usize>() > MAX_DIMENSION_REFERENCES {
            return Err(format!("its dimensions measure between more than {MAX_DIMENSION_REFERENCES} references in all"));
        }
        if self.planes_in_order
            && let Some(p) = self.planes.iter().find(|p| !p.datum() && !p.name.is_empty() && !nameable(&p.name))
        {
            let shown: String = p.name.chars().take(40).collect();
            return Err(format!("plane `{shown}`: a name starts with a letter and holds letters, digits, `_` and spaces"));
        }
        for (i, d) in self.dimensions.iter().enumerate() {
            let who = format!("dimension {}", i + 1);
            if d.sense.as_ref().is_some_and(|s| s.len() > d.refs.len()) {
                return Err(format!("{who}: it has more senses than gaps"));
            }
            if !placing(&d) {
                continue;
            }
            if d.refs.len() < 2 {
                return Err(format!("{who}: it measures between two references or more"));
            }
            let has = |r: &DimRef| matches!(r, DimRef::Plane(g) if DATUMS.contains(g) || self.planes.iter().any(|p| p.guid == *g));
            if let Some(r) = d.refs.iter().find(|r| !has(r)) {
                return Err(format!("{who}: {r} isn't one of the family's planes"));
            }
            // A door's or a window's `Wall Thickness` is the wall it stands in (a nested window's own `Wall` plane follows it).
            if let Some(label) = &d.label
                && !self.labels_a_wall(d)
                && !self.parameters.iter().any(|p| p.name == *label && matches!(p.kind, Kind::Length | Kind::Number | Kind::Angle))
            {
                let shown: String = label.chars().take(40).collect();
                return Err(format!("{who}: its label `{shown}` isn't a length or number parameter of the family"));
            }
            if d.locked.iter().any(|l| !l.length.is_finite() || l.length.abs() > MAX_COORD) {
                return Err(format!("{who}: its lock isn't a usable length"));
            }
        }
        for (i, n) in self.nested_instances.iter().enumerate() {
            let who = format!("nested part {}", i + 1);
            if !one_line(&n.family, MAX_TEXT) || !one_line(&n.type_name, MAX_TEXT) {
                return Err(format!("{who}: it names a family and a type"));
            }
            if let Some(t) = n.types.iter().find(|t| !self.types.contains_key(*t)) {
                let shown: String = t.chars().take(40).collect();
                return Err(format!("{who}: its `types` name `{shown}`, which isn't one of the family's types"));
            }
            if let Some(a) = &n.axes {
                let det = a[0][0] * (a[1][1] * a[2][2] - a[1][2] * a[2][1]) - a[0][1] * (a[1][0] * a[2][2] - a[1][2] * a[2][0])
                    + a[0][2] * (a[1][0] * a[2][1] - a[1][1] * a[2][0]);
                if a.iter().flatten().any(|x| !x.is_finite() || x.abs() > 1e3) || det.abs() < 1e-6 {
                    return Err(format!("{who}: its `axes` are three directions that aren't flat"));
                }
            }
            if n.type_in.len() > super::MAX_TYPES || n.type_in.iter().any(|(t, v)| !self.types.contains_key(t) || !one_line(v, MAX_TEXT)) {
                return Err(format!("{who}: its `type_in` names a type of the family and the nested family's type for it"));
            }
            if n.params.len() > super::MAX_PARAMETERS {
                return Err(format!("{who}: it sets more than {} parameters", super::MAX_PARAMETERS));
            }
        }
        if let Some(c) = &self.catalog
            && (c.columns.len() > MAX_CATALOG || c.rows.len() > MAX_CATALOG || c.rows.values().any(|r| r.len() > MAX_CATALOG))
        {
            return Err(format!("its type catalog holds more than {MAX_CATALOG} rows or columns"));
        }
        // What a type's check kept of the wall and the opening Revit cut sizes the wall's cut for a type drawn as Revit made it.
        let size = |x: f64| x.is_finite() && (1.0..=MAX_COORD).contains(&x);
        for (t, c) in &self.check {
            let shown: String = t.chars().take(40).collect();
            if c.wall.is_some_and(|w| !size(w)) {
                return Err(format!("its check of type `{shown}`: its wall isn't a usable size"));
            }
            if c.opening.is_some_and(|[w, h, b]| !size(w) || !size(h) || !b.is_finite() || b.abs() > MAX_COORD) {
                return Err(format!("its check of type `{shown}`: its opening isn't a usable size"));
            }
        }
        Ok(())
    }

    /// Type `new`, made like `old` (Duplicate), checked as `old` was: a duplicate of a type that matched, or that was changed
    /// since, is parametric; one of a type drawn as Revit made it is drawn so too, till it is changed.
    pub(crate) fn check_like(&mut self, new: &str, old: &str) {
        if let Some(c) = self.check.get(old).cloned() {
            self.check.insert(new.to_string(), c);
        }
    }
}

impl RefPlane {
    /// The family's own axis it is square to; none for one on a slope.
    fn square_to(&self) -> Option<Axis> {
        let z = self.frame().z;
        Axis::ALL.into_iter().find(|k| z[k.index()].abs() > 1.0 - 1e-9)
    }

    /// The axis it is placed along in a family whose planes are placed in order; none for one on a slope, and one a pivot turns.
    pub(super) fn in_order(&self) -> Option<Axis> {
        self.square_to().filter(|_| self.pivot.is_none())
    }

    /// Whether no dimension moves it.
    fn stays(&self) -> bool {
        self.datum() || self.fixed || self.defines_origin || self.reference.host_face()
    }
}

/// What a message calls a plane.
fn said(p: &RefPlane) -> String {
    if p.name.is_empty() { "a plane with no name".into() } else { format!("plane `{}`", p.name) }
}

fn is_plane(r: &DimRef) -> bool {
    matches!(r, DimRef::Plane(_))
}

/// Which way plane `b` is from plane `a` as `planes` are drawn, along the family's own axis they are square to: -1 toward -x, -y or
/// -z, else +1.
pub(super) fn way_between(planes: &[RefPlane], a: &DimRef, b: &DimRef) -> i8 {
    let at = |r: &DimRef| match r {
        DimRef::Plane(g) if DATUMS.contains(g) => Some((None, 0.0)),
        DimRef::Plane(g) => {
            planes.iter().find(|p| p.guid == *g).and_then(|p| Some((Some(p.square_to()?), p.start[p.square_to()?.index()])))
        }
        _ => None,
    };
    match (at(a), at(b)) {
        (Some((ka, x)), Some((kb, y))) if (ka == kb || ka.is_none() || kb.is_none()) && y < x - 1e-9 => -1,
        _ => 1,
    }
}

/// One thing the planes of an axis are to meet: how many times each is counted (by column), what they come to, what says it, and
/// the dimension it is of, if one.
struct Equation {
    of: Vec<f64>,
    to: f64,
    who: String,
    dim: Option<usize>,
}

/// The places of `at.len()` planes meeting every one of `rows`, a plane none of them places at its `at`: Gauss-Jordan elimination,
/// the free columns given their place. Over-constrained (two that can't both hold), which.
fn solve_rows(mut rows: Vec<Equation>, at: &[f64]) -> Result<Vec<f64>, Unsat> {
    let n = at.len();
    let mut pivots: Vec<(usize, usize)> = Vec::new();
    let mut r = 0;
    for c in 0..n {
        let Some(best) = (r..rows.len()).max_by(|a, b| rows[*a].of[c].abs().total_cmp(&rows[*b].of[c].abs())) else { break };
        if rows[best].of[c].abs() < 1e-9 {
            continue;
        }
        rows.swap(r, best);
        let lead = rows[r].of[c];
        rows[r].of.iter_mut().for_each(|x| *x /= lead);
        rows[r].to /= lead;
        let (pivot, to) = (rows[r].of.clone(), rows[r].to);
        for (_, row) in rows.iter_mut().enumerate().filter(|(k, _)| *k != r) {
            let f = row.of[c];
            if f.abs() < 1e-12 {
                continue;
            }
            for (x, p) in row.of.iter_mut().zip(&pivot) {
                *x -= f * p;
            }
            row.to -= f * to;
        }
        pivots.push((r, c));
        r += 1;
        if r == rows.len() {
            break;
        }
    }
    // What's left over is an equation of nothing: it holds, or two dimensions say different things.
    for left in rows.iter().skip(r) {
        if left.of.iter().all(|x| x.abs() < 1e-9) && left.to.abs() > SOLVED {
            return Err(Unsat {
                message: format!("it is over-constrained: {} can't hold with the others (off by {:.1} mm)", left.who, left.to.abs()),
                dims: left.dim.into_iter().collect(),
                over: true,
            });
        }
    }
    let mut placed = vec![false; n];
    pivots.iter().for_each(|(_, c)| placed[*c] = true);
    let mut x: Vec<f64> = at.to_vec();
    for (row, c) in &pivots {
        let rest: f64 = (0..n).filter(|k| !placed[*k]).map(|k| rows[*row].of[k] * at[k]).sum();
        x[*c] = rows[*row].to - rest;
    }
    if x.iter().any(|v| !v.is_finite() || v.abs() > MAX_COORD) {
        return Err(Unsat::from("its planes end up out of reach: a dimension's value isn't usable".to_string()));
    }
    Ok(x)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::convert::before::family as before;
    use crate::family::constraints::Edit;
    use crate::family::sketch::FormCurve;

    fn row(a: &[f64], b: f64) -> Equation {
        Equation { of: a.to_vec(), to: b, who: "d".into(), dim: Some(0) }
    }

    fn guid(n: u64) -> Guid {
        Guid::seeded(11, n)
    }

    /// `f`, in our shape of before, as it was read then and as it is read today.
    fn both(f: &Value) -> (before::Family, Family) {
        let mut now = f.clone();
        crate::convert::family::from_ours(&mut now, 5);
        (serde_json::from_value(f.clone()).unwrap(), serde_json::from_value(now).unwrap())
    }

    /// The values of type `t` with `Width` as given, in a wall `wall` thick, then and today.
    fn sized(old: &before::Family, new: &Family, t: &str, width: Option<f64>, wall: f64) -> (Values, BTreeMap<String, Val>) {
        let given: BTreeMap<String, f64> = width.map(|w| ("Width".to_string(), w)).into_iter().collect();
        let seeds = given.iter().map(|(k, x)| (k.clone(), Val::Number(*x))).collect();
        (old.values_given(t, &given, wall).unwrap(), new.values_seeded(t, &BTreeMap::new(), wall, &seeds).unwrap())
    }

    type Values = BTreeMap<String, before::Val>;

    /// A window's planes: across x the width, its middle kept at the origin; across y the wall's faces, a plane behind one of them
    /// and one as far from the middle as the wall is thick; across z the sill by a formula, a lock over it, and one nothing places.
    fn window() -> Value {
        json!({
            "category": "window",
            "parameters": [{"name": "Width", "value": 900}, {"name": "Height", "value": 1200}, {"name": "Times", "kind": "number", "value": 70}],
            "types": {"A": {}, "B": {"Width": 1500, "Height": 600, "Times": 45}},
            "references": [
                {"name": "Left", "axis": "x", "at": -400},
                {"name": "Middle", "axis": "x", "at": 0, "origin": true},
                {"name": "Right", "axis": "x", "at": 410},
                {"name": "Out", "axis": "y", "at": "Wall Thickness / 2", "is_reference": "host_exterior"},
                {"name": "In", "axis": "y", "at": "-(Wall Thickness / 2)", "is_reference": "host_interior"},
                {"name": "Behind", "axis": "y", "at": 10},
                {"name": "Far", "axis": "y", "at": 20},
                {"name": "Sill", "axis": "z", "at": "Height / 4"},
                {"name": "Head", "axis": "z", "at": 0},
                {"name": "Loose", "axis": "z", "at": 77}
            ],
            "dimensions": [
                {"refs": ["Left", "Right"], "label": "Width"},
                {"refs": ["Left", "Middle", "Right"], "eq": true},
                {"refs": ["Out", "Behind"], "label": "Times", "sense": [-1]},
                {"refs": ["Middle Y", "Far"], "label": "Wall Thickness", "sense": [-1]},
                {"refs": ["Head", "Sill"], "locked": true, "value": -330},
                {"refs": ["Left", "Right"], "label": "Width"}
            ]
        })
    }

    #[test]
    fn planes_stand_where_our_solver_put_them() {
        let mut f = window();
        f["references"].as_array_mut().unwrap().push(json!({"name": "Middle Y", "axis": "y", "at": 0, "origin": true}));
        let (old, new) = both(&f);
        assert!(new.planes_in_order && new.unsolved.is_none());
        for (t, width, wall) in [("A", None, 200.0), ("B", None, 330.0), ("A", Some(1234.5), 90.0), ("B", Some(3.0), 200.0)] {
            let (was, now) = sized(&old, &new, t, width, wall);
            let (was, placed) = (old.solve(&was).unwrap(), new.placed_planes(&now).unwrap());
            let flexed = new.flexed(&now).unwrap();
            assert_eq!(was.len(), new.planes.len() - 3);
            for (p, q) in new.planes.iter().zip(&flexed.planes).skip(3) {
                let k = p.square_to().unwrap().index();
                let what = format!("{t}, {width:?}, {wall}: {}", p.name);
                assert!((placed[&p.guid] - was[&p.name]).abs() < 1e-9, "{what}: {} for {}", placed[&p.guid], was[&p.name]);
                assert!((q.start[k] - was[&p.name]).abs() < 1e-9 && (q.end[k] - q.start[k]).abs() < 1e-9, "{what}: {:?}", q.start);
                assert_eq!(now[&ref_key(&p.name)], Val::Number(placed[&p.guid]), "{what}");
            }
        }
    }

    #[test]
    fn planes_their_dimensions_cant_place_stand_at_their_place_or_as_drawn() {
        // A lock of 1000 between the planes `Width` holds apart: it holds in a type 1000 wide alone.
        let mut f = window();
        f["references"].as_array_mut().unwrap().push(json!({"name": "Middle Y", "axis": "y", "at": 0, "origin": true}));
        f["dimensions"][5] = json!({"refs": ["Left", "Right"], "locked": true, "value": 1000});
        let (old, new) = both(&f);
        let (was, now) = sized(&old, &new, "A", Some(1000.0), 200.0);
        assert!(old.solve(&was).is_ok() && new.placed_planes(&now).is_ok());
        let (was, now) = sized(&old, &new, "A", None, 200.0);
        assert!(old.solve(&was).is_err());
        let e = new.placed_planes(&now).unwrap_err();
        assert!(e.contains("over-constrained") && e.contains("dimension"), "{e}");
        let flexed = new.flexed(&now).unwrap();
        let at = |name: &str, k: usize| flexed.planes.iter().find(|p| p.name == name).unwrap().start[k];
        assert_eq!((at("Left", 0), at("Right", 0), at("Out", 1), at("Sill", 2)), (-400.0, 410.0, 100.0, 300.0));
        assert_eq!(now["ref(Left)"], Val::Number(-400.0));
        // So for one that could never hold, whatever its values.
        let mut unsolved = new.clone();
        unsolved.dimensions.pop();
        assert!(unsolved.placed_planes(&now).is_ok());
        unsolved.unsolved = Some("a lock says no length".into());
        assert_eq!(unsolved.placed_planes(&now), Err("a lock says no length".into()));
        assert_eq!(unsolved.flexed(&now).unwrap().planes, flexed.planes);
    }

    /// `Left` and `Right`, `Width` apart, and `Side` across y, placed by a formula of `Width`; a block whose west side is locked to
    /// `Left`.
    fn block() -> Family {
        let across_x = |n: u64, name: &str, x: f64| json!({"guid": guid(n), "name": name, "start": [x, -1000, 0], "end": [x, 1000, 0], "up": [0, 0, 1000]});
        let corners = [[-450, 0], [450, 0], [450, 100], [-450, 100]];
        let sketch: Vec<Value> =
            (0..4).map(|k| json!({"guid": guid(10 + k as u64), "start": corners[k], "end": corners[(k + 1) % 4]})).collect();
        serde_json::from_value(json!({
            "parameters": [{"name": "Width", "value": 900}],
            "types": {"A": {}, "Wide": {"Width": 1200}},
            "planes": [
                across_x(1, "Left", -450.0),
                across_x(2, "Right", 450.0),
                {"guid": guid(3), "name": "Side", "start": [-1000, 50, 0], "end": [1000, 50, 0], "up": [0, 0, 1000], "place": "Width / 2 - 400"}
            ],
            "planes_in_order": true,
            "dimensions": [
                {"guid": guid(4), "refs": [{"plane": guid(1)}, {"plane": guid(2)}], "at": [0, -200, 0], "label": "Width"},
                {"guid": guid(5), "refs": [{"plane": guid(1)}, {"form": guid(9), "line": guid(13)}], "at": [0, -300, 0],
                 "locked": [{"segment": 0, "length": 0}], "alignment": true}
            ],
            "forms": [{"guid": guid(9), "sketch": sketch, "to": "ref(Right) - ref(Left)"}]
        }))
        .unwrap()
    }

    #[test]
    fn what_is_locked_to_a_placed_plane_follows_it() {
        let f = block();
        assert_eq!(f.check(&|_| true), Ok(()));
        for (t, left, side) in [("A", -450.0, 50.0), ("Wide", -750.0, 200.0)] {
            let values = f.values(t, &BTreeMap::new()).unwrap();
            // The first plane goes, the later one stays; one nothing places is where its place says.
            assert_eq!([&values["ref(Left)"], &values["ref(Right)"]], [&Val::Number(left), &Val::Number(450.0)]);
            assert_eq!(values["ref(Side)"], Val::Number(side));
            let pieces = f.pieces(&values).unwrap();
            let west = pieces[0].outline.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
            assert!((west - left).abs() < 1e-6 && (pieces[0].top - (450.0 - left)).abs() < 1e-6, "{t}: {west}, {}", pieces[0].top);
        }
    }

    #[test]
    fn a_plane_whose_place_reads_another_leaves_them_all_standing() {
        let mut f = block();
        f.planes[5].place = Some(Expr::Formula("if(Width > 1000, ref(Left) + 40, 25)".into()));
        // `Wide` reads `Left`: nothing is placed, which is no fault. `A` doesn't.
        assert_eq!(f.check(&|_| true), Ok(()));
        for (t, places) in [("A", [-450.0, 450.0, 25.0]), ("Wide", [-450.0, 450.0, -410.0])] {
            let values = f.values(t, &BTreeMap::new()).unwrap();
            let placed = f.placed_planes(&values).unwrap();
            assert_eq!([1, 2, 3].map(|n| placed[&guid(n)]), places, "{t}");
            assert_eq!(["ref(Left)", "ref(Right)", "ref(Side)"].map(|k| values[k].clone()), places.map(Val::Number), "{t}");
        }
        // Dragged there, a plane goes alone: `Width` holds nothing it could change.
        let edits = f.drag_plane(&f.values("Wide", &BTreeMap::new()).unwrap(), guid(1), -500.0).unwrap();
        assert!(edits.contains(&Edit::Plane(guid(1), -500.0)), "{edits:?}");
        assert!(!edits.iter().any(|e| matches!(e, Edit::Parameter(..)) || matches!(e, Edit::Plane(g, _) if *g != guid(1))), "{edits:?}");
        // Dimensions that contradict each other are a fault there as in `A`, and move nothing.
        let mut both = f.clone();
        both.dimensions.push(FamilyDimension {
            guid: guid(6),
            label: None,
            locked: vec![crate::model::Lock { segment: 0, length: 800.0 }],
            ..f.dimensions[0].clone()
        });
        for (t, places) in [("A", [-450.0, 450.0, 25.0]), ("Wide", [-450.0, 450.0, -410.0])] {
            let values = both.values(t, &BTreeMap::new()).unwrap();
            let e = both.placed_planes(&values).unwrap_err();
            assert!(e.contains("over-constrained"), "{t}: {e}");
            assert_eq!(["ref(Left)", "ref(Right)", "ref(Side)"].map(|k| values[k].clone()), places.map(Val::Number), "{t}");
        }
        // One that reads a plane listed after it has no place of its own, but its dimensions are asked with it where that puts it.
        let mut later = block();
        later.planes[3].place = Some(Expr::Formula("ref(Right) - 1200".into()));
        (later.planes[3].fixed, later.planes[4].fixed) = (true, true);
        let placed = later.placed_planes(&later.values("Wide", &BTreeMap::new()).unwrap()).unwrap();
        assert_eq!([1, 2, 3].map(|n| placed.get(&guid(n)).copied()), [None, Some(450.0), Some(200.0)]);
        assert!(later.placed_planes(&later.values("A", &BTreeMap::new()).unwrap()).is_err());
        // One that can't be worked out even so is an error, and says which.
        f.planes[5].place = Some(Expr::Formula("ref(Side) + 1".into()));
        let e = f.placed_planes(&f.values("A", &BTreeMap::new()).unwrap()).unwrap_err();
        assert!(e.starts_with("plane `Side`: "), "{e}");
    }

    #[test]
    fn an_arc_about_a_centre_moved_is_a_line_with_its_turn_and_a_whole_one_a_circle() {
        let n = |x: f64, y: f64| [Expr::Number(x), Expr::Number(y)];
        let mut f = block();
        // The block's front is half a circle, which starts where the side locked to `Left` ends.
        let front =
            FormCurve::Arc { start: n(-450.0, 0.0), end: n(450.0, 0.0), centre: Some(n(0.0, 0.0)), through: None, clockwise: false };
        f.forms[0].sketch[0].curve = front.clone();
        let drawn = f.flexed(&f.values("A", &BTreeMap::new()).unwrap()).unwrap().into_owned();
        assert_eq!(drawn.forms[0].sketch[0].curve, front);
        let values = f.values("Wide", &BTreeMap::new()).unwrap();
        let wide = f.flexed(&values).unwrap().into_owned();
        let FormCurve::Line { start, end, turn: Some(Expr::Number(turn)) } = &wide.forms[0].sketch[0].curve else {
            panic!("{:?}", wide.forms[0].sketch[0].curve)
        };
        assert_eq!((start, end), (&n(-750.0, 0.0), &n(450.0, 0.0)));
        assert!((turn - 180.0).abs() < 1e-9, "{turn}");
        let front = f.pieces(&values).unwrap()[0].outline.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
        assert!((front + 600.0).abs() < 10.0, "{front}");

        // One back to its own start, its radius labelled.
        let round: Family = serde_json::from_value(json!({
            "parameters": [{"name": "R", "value": 70}],
            "types": {"A": {}},
            "forms": [{"guid": guid(9), "sketch": [{"guid": guid(10), "start": [80, 20], "end": [80, 20], "centre": [30, 20]}], "to": 10}],
            "dimensions": [{"guid": guid(4), "kind": "radial", "refs": [{"form": guid(9), "line": guid(10)}], "at": [0, 0, 0], "label": "R"}]
        }))
        .unwrap();
        let now = round.flexed(&round.values("A", &BTreeMap::new()).unwrap()).unwrap().into_owned();
        assert_eq!(now.forms[0].sketch[0].curve, FormCurve::Circle { centre: n(30.0, 20.0), radius: Expr::Number(70.0) });
    }

    #[test]
    fn a_placed_plane_dragged_changes_the_parameter_between_or_takes_the_others_along() {
        let f = block();
        let values = f.values("Wide", &BTreeMap::new()).unwrap();
        let moved = |edits: &[Edit], g: Guid| edits.iter().find_map(|e| matches!(e, Edit::Plane(h, _) if *h == g).then(|| e.clone()));
        let edits = f.drag_plane(&values, guid(1), -500.0).unwrap();
        assert!(edits.contains(&Edit::Parameter("Width".into(), 950.0)), "{edits:?}");
        assert_eq!((moved(&edits, guid(1)), moved(&edits, guid(2))), (Some(Edit::Plane(guid(1), -500.0)), None));
        // Locked, the label keeps its length and the other plane goes along.
        let mut locked = f.clone();
        locked.dimensions[0].locked = vec![crate::model::Lock { segment: 0, length: 1200.0 }];
        let edits = locked.drag_plane(&values, guid(1), -500.0).unwrap();
        assert!(!edits.iter().any(|e| matches!(e, Edit::Parameter(..))), "{edits:?}");
        assert_eq!(moved(&edits, guid(2)), Some(Edit::Plane(guid(2), 700.0)));
        // Past the other, the dimension would be the other way round.
        assert!(f.drag_plane(&values, guid(1), 600.0).is_err_and(|e| e.message.contains("other way round")));
        // Across y, told along the plane's normal, which looks along -y.
        let edits = f.drag_plane(&values, guid(3), 30.0).unwrap();
        assert_eq!(edits, [Edit::Plane(guid(3), 30.0)]);
    }

    #[test]
    fn a_plane_renamed_is_renamed_in_formulas() {
        let mut f = block();
        f.parameters.push(serde_json::from_value(json!({"name": "Left", "value": 5})).unwrap());
        f.forms[0].visible = Some(Expr::Formula("Left > 0".into()));
        f.planes[5].place = Some(Expr::Formula("ref(Left) + 40".into()));
        let was = f.planes.clone();
        // Two that change names with each other, all at once.
        (f.planes[3].name, f.planes[4].name) = ("Right".into(), "Left".into());
        f.planes_renamed(&was);
        assert_eq!(f.forms[0].to, Expr::Formula("ref(Left) - ref(Right)".into()));
        assert_eq!(f.planes[5].place, Some(Expr::Formula("ref(Right) + 40".into())));
        // The parameter of its name is another thing.
        assert_eq!(f.forms[0].visible, Some(Expr::Formula("Left > 0".into())));
        assert!(f.unknown_names().is_empty(), "{:?}", f.unknown_names());
        // One a formula reads can't go, and the formula is named.
        let e = f.plane_unread(guid(2)).unwrap_err();
        assert!(e.contains("`Left`") && e.contains("form 1") && e.contains("`ref(Left) - ref(Right)`"), "{e}");
        assert_eq!(f.plane_unread(guid(3)), Ok(()));
        // Nor may it have a name no formula can say; it may have none.
        f.planes[5].name = "Left/Right".into();
        let e = f.check_held(&|_| true).unwrap_err();
        assert!(e.starts_with("plane `Left/Right`: a name starts with a letter"), "{e}");
        f.planes[5].name.clear();
        assert_eq!(f.check_held(&|_| true), Ok(()));
    }

    #[test]
    fn a_dimension_that_loses_a_plane_keeps_the_way_of_the_others() {
        let mut f = block();
        let refs = [guid(2), guid(1)].map(DimRef::Plane);
        assert_eq!(f.sense_between(&refs), Some(vec![-1]));
        assert_eq!(f.sense_between(&[refs[1], refs[0]]), None);
        // Across y toward -y, which is the way the plane looks.
        assert_eq!(f.sense_between(&[DimRef::Plane(guid(3)), DimRef::Plane(crate::family::CENTER_FRONT_BACK)]), Some(vec![-1]));
        f.dimensions[0].refs = vec![refs[0], DimRef::Plane(crate::family::CENTER_LEFT_RIGHT), refs[1]];
        f.dimensions[0].label = None;
        f.dimensions[0].sense = Some(vec![1, -1]);
        f.forget_reference(crate::family::CENTER_LEFT_RIGHT);
        assert_eq!((&f.dimensions[0].refs[..], &f.dimensions[0].sense), (&refs[..], &Some(vec![-1])));
    }

    #[test]
    fn rows_place_what_they_say_and_leave_the_rest_where_it_is() {
        // Centre at 0, Right - Left = 900, EQ: Centre - Left = Right - Centre; Top free.
        let rows = vec![row(&[0.0, 1.0, 0.0, 0.0], 0.0), row(&[-1.0, 0.0, 1.0, 0.0], 900.0), row(&[-1.0, 2.0, -1.0, 0.0], 0.0)];
        let x = solve_rows(rows, &[-100.0, 5.0, 100.0, 777.0]).unwrap();
        assert!((x[0] + 450.0).abs() < 1e-9 && x[1].abs() < 1e-9 && (x[2] - 450.0).abs() < 1e-9 && x[3] == 777.0, "{x:?}");
        // Two dimensions that disagree.
        let e = solve_rows(vec![row(&[-1.0, 1.0], 900.0), row(&[-1.0, 1.0], 800.0)], &[0.0, 0.0]).unwrap_err();
        assert!(e.message.contains("over-constrained") && e.over && e.dims == [0], "{e}");
        // Two that agree are no conflict.
        assert!(solve_rows(vec![row(&[-1.0, 1.0], 900.0), row(&[-2.0, 2.0], 1800.0)], &[0.0, 0.0]).is_ok());
    }
}
