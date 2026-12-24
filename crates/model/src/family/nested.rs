//! Nested families (T6a): families loaded into a family, and their instances placed in it, as Revit's Insert > Load Family and
//! Component do inside the Family Editor. A host carries each nested family's whole definition (`NestedFamily`), so a family
//! file holds what it nests; an instance (`NestedInstance`) places one of its types on a plane of the host, at a point of that
//! plane, an offset along its normal and a turn about it, its parameters set by numbers or formulas over the host's (Revit's
//! "=", Associate Family Parameter). The host's pieces and marks take the instances' own, so everything that reads
//! [`Family::pieces_at`] (plans, sections, the 3D view, IFC, `render`) shows them.
//!
//! A nested family's own `shared` option makes it shared: loading the host into a project (or into another family) loads its
//! shared nested families there too, asking about the ones the target has defined otherwise ("Shared Family Already Loaded"),
//! and one definition of a shared family is kept across the target. The instances are built into the host either way: a
//! shared instance as an element of its own in the project (scheduled, tagged, selected apart) is T6b's.
use super::*;
use crate::geom::v3::{dot, sub};
use crate::ids::{Guid, Id};

/// How many levels of nested families a project's family may hold under it.
pub const MAX_NESTING: usize = 5;
/// How many families one family may nest.
pub const MAX_NESTED: usize = 256;
/// How many nested instances one family may place.
pub const MAX_NESTED_INSTANCES: usize = 256;
/// How many nested definitions one family's tree may hold, at every depth.
pub const MAX_NESTED_TOTAL: usize = 1024;
/// The most a nested instance may be scaled by.
const MAX_SCALE: f64 = 1000.0;
/// How many nested instances one build of a family may build, at every depth: what a hostile tree (a thousand instances of a
/// thousand instances) is stopped by.
pub const MAX_NESTED_BUILDS: usize = 2048;

/// A family loaded into another: its name there and its whole definition, carried inside the host.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NestedFamily {
    #[serde(default, skip_serializing_if = "crate::ids::unset")]
    pub id: Id,
    #[serde(default, skip_serializing_if = "Guid::is_nil")]
    pub guid: Guid,
    pub name: String,
    pub family: Family,
}

/// An instance of a nested family placed in its host: a type of `family`, on the host's plane `host` (Ref. Level when none) at
/// `at` in that plane's axes, `offset` along its normal and turned `angle` degrees about it; `visible` whether it is there.
/// `params` sets the nested family's parameters: a number, or a formula over the host's parameters (`Width / 2`); a material,
/// a text or a URL parameter names a host parameter of its kind, or holds the material's name or the words.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NestedInstance {
    #[serde(default, skip_serializing_if = "crate::ids::unset")]
    pub id: Id,
    #[serde(default, skip_serializing_if = "Guid::is_nil")]
    pub guid: Guid,
    pub family: String,
    #[serde(rename = "type")]
    pub type_name: String,
    #[serde(default)]
    pub host: PlaneRef,
    #[serde(default)]
    pub at: [Expr; 2],
    #[serde(default)]
    pub offset: Expr,
    #[serde(default)]
    pub angle: Expr,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible: Option<Expr>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, Expr>,
    /// Its Visibility Settings (F8), over those of each of its family's forms and symbols.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visibility: Option<super::Visibility>,
    /// The types of its host it is in; none, every one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub types: Vec<String>,
    /// The type of its family each of its host's types chooses, where they choose others than `type`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub type_in: BTreeMap<String, String>,
    /// Whether it is mirrored across its own x.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mirrored: bool,
    /// Its own x, y and z axes in its host's (a face-based part on a wall's face), in place of `host`'s and `angle`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axes: Option<[[f64; 3]; 3]>,
    /// How much it is scaled about its insertion point (a number or a formula over its host's parameters; none, as it is):
    /// Revit's planting symbol is its base family drawn at its host's `Height` over the base's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<Expr>,
}

impl NestedInstance {
    /// Every formula of its own place: `at`, `offset`, `angle`, `visible` and `scale` (its parameters' are [`Family::instance_exprs`]').
    pub fn place_exprs(&self) -> impl Iterator<Item = &Expr> {
        self.at.iter().chain([&self.offset, &self.angle]).chain(&self.visible).chain(&self.scale)
    }

    /// Whether it is in type `type_name` of its host: one it names, or any when it names none.
    pub fn of_type(&self, type_name: &str) -> bool {
        self.types.is_empty() || self.types.iter().any(|t| t == type_name)
    }

    /// The type of its family that its host's type `host` places.
    pub fn type_for(&self, host: &str) -> &str {
        self.type_in.get(host).map_or(self.type_name.as_str(), String::as_str)
    }
}

/// Which version of a shared nested family a target keeps when the family loaded has it otherwise.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Keep {
    /// The target's own, as it is: the family loaded takes it.
    #[default]
    Project,
    /// The one in the family loaded, overwriting the target's.
    Family,
}

/// What a build of nested instances may still cost.
#[derive(Debug, Default)]
pub struct Meter {
    builds: usize,
    /// The triangles built of shared families, and whether one is being built.
    shared: usize,
    in_shared: bool,
}

impl Meter {
    fn spend(&mut self) -> Result<(), String> {
        self.builds += 1;
        if self.builds > MAX_NESTED_BUILDS {
            Err(format!("its nested instances build more than {MAX_NESTED_BUILDS} instances, at every depth"))
        } else {
            Ok(())
        }
    }

    /// Whether it is a nested instance's family being built, not the one asked for.
    pub(super) fn nested(&self) -> bool {
        self.builds > 0
    }

    /// The triangles of the shared families' copies it counted.
    pub(super) fn shared(&self) -> usize {
        self.shared
    }
}

/// Where an instance stands in its host: its origin and axes in the host's, and how many times as large it is.
#[derive(Clone, Copy, Debug)]
struct Placed {
    origin: P3,
    x: P3,
    y: P3,
    z: P3,
    scale: f64,
}

impl Placed {
    fn point(&self, p: P3) -> P3 {
        let p = p.map(|x| x * self.scale);
        std::array::from_fn(|k| self.origin[k] + self.x[k] * p[0] + self.y[k] * p[1] + self.z[k] * p[2])
    }

    fn right_handed(&self) -> bool {
        dot(cross(self.x, self.y), self.z) > 0.0
    }

    /// Whether it stands upright: its z the host's, so its plan marks are drawn in the host's plan.
    fn level(&self) -> bool {
        self.z[2] > 1.0 - 1e-9
    }
}

/// A nested instance worked out: its family, that family's values, and where it stands.
type Instanced<'a> = (&'a Family, BTreeMap<String, Val>, Placed);

/// The nested family named `name` in `list`.
pub fn find<'a>(list: &'a [NestedFamily], name: &str) -> Option<&'a NestedFamily> {
    list.iter().find(|n| n.name == name)
}

impl Family {
    /// The family it nests under `name`.
    pub fn nested_family(&self, name: &str) -> Option<&NestedFamily> {
        find(&self.nested, name)
    }

    /// Instance `inst`'s parameter values worked out over the host's `values`: the nested family's parameter, its kind, and
    /// what it comes to, a yes or no as 1 or 0. A text-like parameter takes a host parameter's words where it names one, else its
    /// own. One its family hasn't or works out itself, and words given as a number, set nothing ([`Family::faults`] says them).
    fn instance_seeds(
        &self,
        inst: &NestedInstance,
        nested: &Family,
        values: &BTreeMap<String, Val>,
    ) -> Result<BTreeMap<String, Val>, String> {
        let mut out = BTreeMap::new();
        let mut read = HashMap::new();
        for (name, e) in &inst.params {
            let Some(p) = nested.parameters.iter().find(|p| p.name == *name && p.formula.is_none()) else { continue };
            let v = if p.kind.text() {
                match e {
                    Expr::Formula(s) => match values.get(s.as_str()) {
                        Some(Val::Text(t)) if self.parameters.iter().any(|q| q.name == *s) => Val::Text(t.clone()),
                        _ => Val::Text(s.clone()),
                    },
                    Expr::Number(_) => continue,
                }
            } else {
                let x = number(e, values, &mut read).map_err(|e| format!("`{name}`: {e}"))?;
                Val::Number(match p.kind {
                    Kind::YesNo => truth(x != 0.0),
                    Kind::Integer => x.round(),
                    _ => x,
                })
            };
            out.insert(name.clone(), v);
        }
        Ok(out)
    }

    /// Nested instance `i`, worked out for the host's `values`: its family, that family's values for the type the host's type
    /// places and its parameters, and where it stands; none where it isn't in the host's type, `visible` says it isn't there, or
    /// its family isn't nested.
    fn placed_instance(&self, i: usize, values: &BTreeMap<String, Val>) -> Result<Option<Instanced<'_>>, String> {
        let inst = &self.nested_instances[i];
        let host = type_of(values);
        if !inst.of_type(host) {
            return Ok(None);
        }
        let mut read = HashMap::new();
        if let Some(v) = &inst.visible
            && number(v, values, &mut read)? == 0.0
        {
            return Ok(None);
        }
        let Some(nested) = self.nested_family(&inst.family) else { return Ok(None) };
        let seeds = self.instance_seeds(inst, &nested.family, values)?;
        let wall = wall_of(values);
        let own = nested
            .family
            .values_seeded(inst.type_for(host), &BTreeMap::new(), wall, &seeds)
            .map_err(|e| format!("`{}`: {e}", inst.family))?;
        let frame = self.frame(&inst.host).map_err(|e| format!("its host: {e}"))?;
        let (x, y) = (number(&inst.at[0], values, &mut read)?, number(&inst.at[1], values, &mut read)?);
        let offset = number(&inst.offset, values, &mut read)?;
        let angle = number(&inst.angle, values, &mut read)?;
        let (s, c) = angle.to_radians().sin_cos();
        let scale = match &inst.scale {
            None => 1.0,
            Some(e) => number(e, values, &mut read)?,
        };
        if !(scale > 0.0 && scale <= MAX_SCALE) {
            return Err(format!("its scale is {scale}; it needs a number above zero and up to {MAX_SCALE}"));
        }
        // Its own axes as given, or its host's turned about the normal and mirrored across its x.
        let flip = if inst.mirrored { -1.0 } else { 1.0 };
        let [x_axis, y_axis, z_axis] =
            inst.axes.unwrap_or([add(mul(frame.x, c), mul(frame.y, s)), add(mul(frame.x, -flip * s), mul(frame.y, flip * c)), frame.z]);
        let placed = Placed { origin: frame.point(P2(x, y), offset), x: x_axis, y: y_axis, z: z_axis, scale };
        Ok(Some((&nested.family, own, placed)))
    }

    /// Its nested instances' pieces, sized by `values` (the host's), where each stands in it.
    pub(super) fn nested_pieces(&self, values: &BTreeMap<String, Val>, meter: &mut Meter) -> Result<Vec<Piece>, String> {
        let mut out = Vec::new();
        for i in 0..self.nested_instances.len() {
            out.extend(self.instance_built(i, values, meter).map_err(|e| format!("nested instance {}: {e}", i + 1))?);
        }
        Ok(out)
    }

    /// How many triangles its nested instances build, sized by `values` (the host's), but those of shared families, whose copies
    /// are the project's own: an instance of one isn't built.
    pub(super) fn nested_triangles(&self, values: &BTreeMap<String, Val>, meter: &mut Meter) -> Result<usize, String> {
        let mut built = 0;
        for (i, inst) in self.nested_instances.iter().enumerate() {
            if self.nested_family(&inst.family).is_some_and(|n| n.family.shared) {
                continue;
            }
            built += self.instance_built(i, values, meter)?.iter().map(|p| p.tris.len()).sum::<usize>();
        }
        // One of its own may place a shared one.
        Ok(built.saturating_sub(meter.shared()))
    }

    /// Nested instance `i`'s pieces, sized by `values` (the host's), where it stands in the host flexed for them: what a view
    /// picks it by. Empty where it isn't there or doesn't build.
    pub fn instance_pieces(&self, i: usize, values: &BTreeMap<String, Val>) -> Vec<Piece> {
        // A type drawn as Revit made it has its nested parts in its own forms.
        if self.draws_snapshot_forms(type_of(values)) {
            return Vec::new();
        }
        let Ok(flexed) = self.flexed(values) else { return Vec::new() };
        flexed.instance_built(i, values, &mut Meter::default()).unwrap_or_default()
    }

    /// Nested instance `i`'s pieces, sized by `values`, in the host's axes.
    fn instance_built(&self, i: usize, values: &BTreeMap<String, Val>, meter: &mut Meter) -> Result<Vec<Piece>, String> {
        let mut out = Vec::new();
        if i >= self.nested_instances.len() {
            return Ok(out);
        }
        let Some((nested, own, placed)) = self.placed_instance(i, values)? else { return Ok(out) };
        meter.spend()?;
        let within = meter.in_shared;
        meter.in_shared |= nested.shared;
        let pieces = nested.pieces_metered(&own, None, meter);
        meter.in_shared = within;
        let pieces = pieces?;
        if nested.shared && !within {
            meter.shared += pieces.iter().map(|p| p.tris.len()).sum::<usize>();
        }
        let mirrored = !placed.right_handed();
        for piece in pieces {
            let mut tris: Vec<[P3; 3]> = piece.tris.iter().map(|t| t.map(|p| placed.point(p))).collect();
            if mirrored {
                tris.iter_mut().for_each(|t| t.swap(1, 2));
            }
            let (bottom, top) = heights(&tris);
            // A mirrored ring runs the other way round: turned, it runs as it did.
            let at = |ring: &[P2]| -> Vec<P2> {
                let mut out: Vec<P2> = ring.iter().map(|p| placed.point([p.0, p.1, 0.0])).map(|q| P2(q[0], q[1])).collect();
                if mirrored {
                    out.reverse();
                }
                out
            };
            let (outline, holes) = if placed.level() {
                (at(&piece.outline), piece.holes.iter().map(|h| at(h)).collect())
            } else {
                (crate::geom::hull(tris.iter().flatten().map(|p| P2(p[0], p[1])).collect()), Vec::new())
            };
            let vis = super::Visibility::both(piece.vis, self.nested_instances[i].visibility);
            out.push(Piece { tris, outline, holes, bottom, top, vis, ..piece });
        }
        Ok(out)
    }

    /// Its nested instances' marks in `view`, sized by `values`: each of a family's own symbols whose view looks the way this one
    /// does as it stands (its plan symbols in the host's plan where it stands upright, and in the host's front where it is turned
    /// onto a face), there, and drawn at `detail` if it says.
    pub(super) fn nested_marks(
        &self,
        values: &BTreeMap<String, Val>,
        view: SymbolView,
        detail: Option<crate::graphics::Detail>,
        meter: &mut Meter,
    ) -> Result<Vec<Marked>, String> {
        let mut out = Vec::new();
        for (i, inst) in self.nested_instances.iter().enumerate() {
            let seen = |v: super::Visibility| match view {
                SymbolView::Plan => v.plan,
                SymbolView::Front => v.front_back,
                SymbolView::Side => v.left_right,
            };
            if inst.visibility.is_some_and(|v| !seen(v) || detail.is_some_and(|d| !v.at(d))) {
                continue;
            }
            let who = |e: String| format!("nested instance {}: {e}", i + 1);
            let Some((nested, own, placed)) = self.placed_instance(i, values).map_err(who)? else { continue };
            let axes = [placed.x, placed.y, placed.z];
            let mut spent = false;
            for inner in [SymbolView::Plan, SymbolView::Front, SymbolView::Side] {
                if dot(axes[inner.axis()], view.normal()).abs() < 1.0 - 1e-6 {
                    continue;
                }
                if !spent {
                    meter.spend().map_err(who)?;
                    spent = true;
                }
                for (mark, sub) in nested.marks_metered(&own, inner, detail, meter).map_err(who)? {
                    let mut mark = mark.map(|p| view.flat(placed.point(inner.lift(p))));
                    if let Mark::Dot { radius, .. } = &mut mark {
                        *radius *= placed.scale;
                    }
                    out.push((mark, sub));
                }
            }
            if out.len() > MAX_SYMBOLS * 4 {
                return Err(who(format!("its nested parts draw more than {} marks", MAX_SYMBOLS * 4)));
            }
        }
        Ok(out)
    }

    /// Whether it nests a family named `name`, at any depth.
    pub fn nests(&self, name: &str) -> bool {
        self.nested.iter().any(|n| n.name == name || n.family.nests(name))
    }

    /// The shared families nested in it, each once (the first met), reached through shared ones only: a family that isn't
    /// shared keeps what it nests to itself.
    pub fn shared_within(&self) -> Vec<(String, Family)> {
        let mut out: Vec<(String, Family)> = Vec::new();
        let mut stack: Vec<&NestedFamily> = self.nested.iter().rev().collect();
        let mut seen = 0;
        while let Some(n) = stack.pop() {
            seen += 1;
            if seen > MAX_NESTED_TOTAL * 4 {
                break;
            }
            if !n.family.shared {
                continue;
            }
            if !out.iter().any(|(name, _)| *name == n.name) {
                out.push((n.name.clone(), n.family.clone()));
            }
            stack.extend(n.family.nested.iter().rev());
        }
        out
    }

    /// Each shared family nested in it, at any depth, made one definition: the first copy met, going down its nested
    /// families in their order (each family before what it nests: the one [`Family::shared_within`] reports), every other
    /// copy rewritten to it, as Revit holds one definition of a shared family. Rewriting a copy may change a family that
    /// nests it, so the walk is repeated until nothing changes, at most as deep as nesting goes. Whether anything changed.
    pub fn unify_shared(&mut self) -> bool {
        let mut any = false;
        for _ in 0..=MAX_NESTING + 1 {
            let mut changed = false;
            for (name, _) in self.shared_within() {
                // Its first copy as it is now, after the names before it were made one.
                let Some((_, first)) = self.shared_within().into_iter().find(|(n, _)| *n == name) else { continue };
                changed |= self.replace_shared(&name, &first);
            }
            any |= changed;
            if !changed {
                break;
            }
        }
        any
    }

    /// Every shared family nested in it named `name`, at any depth, made `definition`: one definition of a shared family.
    /// Whether any was.
    pub fn replace_shared(&mut self, name: &str, definition: &Family) -> bool {
        replace_shared(&mut self.nested, name, definition, MAX_NESTING + 1)
    }

    /// Its parameters an instance's `params` name that hold words (a material, text, a URL): what is no formula there.
    pub fn instance_words<'a>(&self, inst: &'a NestedInstance) -> Vec<&'a str> {
        let Some(n) = self.nested_family(&inst.family) else { return Vec::new() };
        inst.params.keys().filter(|k| n.family.parameters.iter().any(|p| p.name == **k && p.kind.text())).map(String::as_str).collect()
    }

    /// Each formula instance `inst`'s parameters hold over the host's, but the words (a material, text, a URL), which name a
    /// host parameter or are words.
    pub fn instance_exprs<'a>(&self, inst: &'a NestedInstance) -> Vec<(&'a str, &'a Expr)> {
        let words = self.instance_words(inst);
        inst.params.iter().filter(|(k, _)| !words.contains(&k.as_str())).map(|(k, e)| (k.as_str(), e)).collect()
    }

    /// Whether its nested families and instances are sound, `chain` the names of the families it is nested in (its own
    /// first, where known) and `total` the definitions counted so far in the tree: names unique and none of the chain's (no
    /// family is loaded into itself), within the caps, each definition sound in turn; each instance of a family it nests and
    /// one of its types, on one of its planes, setting parameters that family has and may be set. What a saved family may have
    /// of these and still be held is said in `faults`: an instance of a family or a type that isn't there, or that sets what
    /// can't be set so, a name with spaces round it, a family of its own that a family it is in is named as. `said` is
    /// [`Family::check_in`]'s.
    pub(super) fn check_nested(
        &self,
        has_material: &dyn Fn(&str) -> bool,
        chain: &mut Vec<String>,
        total: &mut usize,
        faults: &mut Vec<String>,
        said: bool,
    ) -> Result<(), String> {
        if self.nested.len() > MAX_NESTED {
            return Err(format!("it nests more than {MAX_NESTED} families"));
        }
        if self.nested_instances.len() > MAX_NESTED_INSTANCES {
            return Err(format!("it places more than {MAX_NESTED_INSTANCES} nested instances"));
        }
        if !self.nested.is_empty() && chain.len() > MAX_NESTING {
            return Err(format!("its families are nested more than {MAX_NESTING} deep"));
        }
        for (i, n) in self.nested.iter().enumerate() {
            let who = format!("nested family `{}`", n.name.chars().take(40).collect::<String>());
            let named = || format!("nested family {}: a name of 1 to {MAX_TEXT} characters on one line, no spaces round it", i + 1);
            if !one_line(&n.name, MAX_TEXT) {
                return Err(named());
            }
            if n.name.trim() != n.name {
                faults.push(named());
            }
            if self.nested[..i].iter().any(|m| m.name == n.name) {
                return Err(format!("{who}: two nested families have that name"));
            }
            if chain.contains(&n.name) {
                let itself = format!("{who}: a family can't be loaded into itself, nor into a family it nests");
                // A copy of its own is another family of the name; a shared one is the family it is in.
                if n.family.shared {
                    return Err(itself);
                }
                faults.push(itself);
            }
            *total += 1;
            if *total > MAX_NESTED_TOTAL {
                return Err(format!("its tree holds more than {MAX_NESTED_TOTAL} nested families"));
            }
            chain.push(n.name.clone());
            let mut its = Vec::new();
            let checked = n.family.check_in(has_material, chain, total, &mut its, said);
            chain.pop();
            faults.extend(its.into_iter().map(|e| format!("{who}: {e}")));
            checked.map_err(|e| format!("{who}: {e}"))?;
        }
        let long = |e: &Expr| matches!(e, Expr::Formula(f) if f.chars().count() > MAX_FORMULA);
        for (i, inst) in self.nested_instances.iter().enumerate() {
            let who = format!("nested instance {}", i + 1);
            self.frame(&inst.host).map_err(|e| format!("{who}: its host: {e}"))?;
            if inst.place_exprs().any(long) || inst.params.values().any(long) {
                return Err(format!("{who}: a formula of it is longer than {MAX_FORMULA} characters"));
            }
            let Some(n) = self.nested_family(&inst.family) else {
                let shown: String = inst.family.chars().take(40).collect();
                faults.push(format!("{who}: it places `{shown}`, which the family doesn't nest"));
                continue;
            };
            for t in self.missing_types(inst, n) {
                let names: Vec<&str> = n.family.types.keys().map(String::as_str).collect();
                faults.push(format!(
                    "{who}: `{}` has no type `{}` (it has {})",
                    inst.family,
                    t.chars().take(40).collect::<String>(),
                    names.join(", ")
                ));
            }
            for (name, e) in &inst.params {
                let Some(p) = n.family.parameters.iter().find(|p| p.name == *name) else {
                    let shown: String = name.chars().take(40).collect();
                    faults.push(format!("{who}: `{shown}` isn't a parameter of `{}`", inst.family));
                    continue;
                };
                if p.formula.is_some() {
                    faults.push(format!("{who}: `{name}` is worked out by a formula of `{}`: it can't be set from here", inst.family));
                    continue;
                }
                if p.reporting {
                    return Err(format!("{who}: `{name}` is a reporting parameter: it reads a dimension and is set by none"));
                }
                if p.kind == Kind::FamilyType {
                    return Err(format!("{who}: `{name}` is a family type: setting one from its host is T24's"));
                }
                faults.extend(self.param_fault(name, p, e, has_material).map(|e| format!("{who}: {e}")));
            }
        }
        Ok(())
    }

    /// Why instance parameter `name`, the nested family's `p`, can't be set to `e`, if it can't.
    fn param_fault(&self, name: &str, p: &Parameter, e: &Expr, has_material: &dyn Fn(&str) -> bool) -> Option<String> {
        if !p.kind.text() {
            let Expr::Number(x) = e else { return None };
            return (!x.is_finite() || x.abs() > MAX_COORD).then(|| format!("`{name}` is {x}, not a usable number"));
        }
        let Expr::Formula(s) = e else {
            return Some(format!("`{name}` is {}: it takes words or a parameter's name, not a number", p.kind.said()));
        };
        if s.chars().count() > MAX_TEXT || s.chars().any(char::is_control) {
            return Some(format!("`{name}`: words of up to {MAX_TEXT} characters on one line"));
        }
        match self.parameters.iter().find(|q| q.name == *s) {
            Some(q) if q.kind != p.kind => {
                Some(format!("`{name}` is {} and `{s}` is {}: associate it with one of its kind", p.kind.said(), q.kind.said()))
            }
            None if p.kind == Kind::Material && !has_material(s) => {
                Some(format!("`{name}`: there's no material or material parameter `{s}`"))
            }
            _ => None,
        }
    }

    /// The types instance `inst` is of in some type of this family that `n`, the family it places, hasn't.
    fn missing_types<'a>(&self, inst: &'a NestedInstance, n: &NestedFamily) -> BTreeSet<&'a str> {
        let used = self.types.keys().filter(|t| inst.of_type(t)).map(|t| inst.type_for(t));
        used.filter(|t| !n.family.types.contains_key(*t)).collect()
    }

    /// Whether one of its instances in type `type_name` is of a type its family hasn't: nothing of that type is drawn then.
    pub(super) fn places_a_missing_type(&self, type_name: &str) -> bool {
        self.nested_instances
            .iter()
            .filter(|i| i.of_type(type_name))
            .any(|i| self.nested_family(&i.family).is_some_and(|n| !n.family.types.contains_key(i.type_for(type_name))))
    }

    /// Its nested families and instances drawn on the plane or line `guid`: `nested instance 2`.
    pub(super) fn nested_on(&self, guid: Guid) -> impl Iterator<Item = String> + '_ {
        self.nested_instances
            .iter()
            .enumerate()
            .filter(move |(_, n)| n.host.guid() == guid)
            .map(|(i, _)| format!("nested instance {}", i + 1))
    }
}

/// Every shared family in `list` named `name`, at most `depth` deep, made `definition`; whether any was.
fn replace_shared(list: &mut [NestedFamily], name: &str, definition: &Family, depth: usize) -> bool {
    if depth == 0 {
        return false;
    }
    let mut any = false;
    for n in list.iter_mut() {
        if n.name == name && n.family.shared {
            if n.family != *definition {
                n.family = definition.clone();
                any = true;
            }
        } else {
            any |= replace_shared(&mut n.family.nested, name, definition, depth - 1);
        }
    }
    any
}

/// What loading family `incoming`, named `name`, into a target holding `has` asks: whether the target has `name` defined
/// otherwise (Family Already Exists), and the shared families nested in it that the target has otherwise (Shared Family
/// Already Loaded).
pub fn conflicts(incoming: &Family, name: &str, has: &dyn Fn(&str) -> Option<Family>) -> (bool, Vec<String>) {
    let exists = has(name).is_some_and(|f| f != *incoming);
    let shared =
        incoming.shared_within().into_iter().filter(|(n, def)| n != name && has(n).is_some_and(|f| f != *def)).map(|(n, _)| n).collect();
    (exists, shared)
}

/// The shared families nested in `incoming` (a family loaded into a target holding `has`) made one definition each within it
/// ([`Family::unify_shared`]), then reconciled with the target's, as `answers` say for each the target has otherwise (none:
/// the target's own): `Keep::Project` gives `incoming` the target's,
/// `Keep::Family` overwrites the target's with `incoming`'s, its values too (as `version_and_values` does, keeping the
/// target's own types and part identities). What the target
/// takes: each shared family it gains or has overwritten, by name; and the names it was asked about.
pub fn reconcile_shared(
    incoming: &mut Family,
    name: &str,
    has: &dyn Fn(&str) -> Option<Family>,
    answers: &BTreeMap<String, Keep>,
) -> (Vec<(String, Family)>, Vec<String>) {
    let (mut takes, mut asked): (Vec<(String, Family)>, Vec<String>) = (Vec::new(), Vec::new());
    // Its copies of each shared family made one first (the first met), so what the target takes of one never brings back
    // another's copy that differs.
    incoming.unify_shared();
    for (s, def) in incoming.shared_within() {
        if s == name {
            continue;
        }
        match has(&s) {
            Some(own) if own != def => {
                asked.push(s.clone());
                match answers.get(&s).copied().unwrap_or_default() {
                    Keep::Project => {
                        incoming.replace_shared(&s, &own);
                    }
                    Keep::Family => {
                        let overwritten = crate::commands::family_reload(def, &own, false);
                        incoming.replace_shared(&s, &overwritten);
                        takes.push((s, overwritten));
                    }
                }
            }
            Some(_) => {}
            None => takes.push((s, def)),
        }
    }
    // A shared family taken from the target (Keep::Project) or overwritten may be nested in another taken before it, whose
    // definition was read before the change: each taken as `incoming` holds it once all are made, so every definition the
    // target takes holds the same copies, in whatever order they are applied.
    incoming.unify_shared();
    let now = incoming.shared_within();
    for (s, def) in &mut takes {
        if let Some((_, current)) = now.iter().find(|(n, _)| n == s) {
            def.clone_from(current);
        }
    }
    (takes, asked)
}

/// What loading a family into a family did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Nesting {
    /// It was there already, defined the same: nothing changed.
    pub unchanged: bool,
    /// It was there already, defined otherwise, and overwritten.
    pub overwritten: bool,
    /// The shared families nested in it the host had otherwise, which were asked about.
    pub shared_asked: Vec<String>,
    /// The shared families nested in it the host gained.
    pub shared_added: Vec<String>,
}

/// Family `incoming` loaded into the nested families `list` under `name`, as Revit's Insert > Load Family in a family does:
/// the shared families nested in it reconciled with `list`'s as `answers` say ([`reconcile_shared`]) and the ones `list`
/// hasn't added to it; then `incoming` itself, added, or over one of that name defined otherwise as `overwrite` says (`Some(true)`:
/// `version`, keeping `list`'s values where they fit; `Some(false)`: `version_and_values`), refused when it doesn't say. A
/// shared family is one definition across `list`, at every depth. `list` is unchanged on a refusal.
pub fn nest_into(
    list: &mut Vec<NestedFamily>,
    name: &str,
    mut incoming: Family,
    overwrite: Option<bool>,
    answers: &BTreeMap<String, Keep>,
) -> Result<Nesting, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("a nested family needs a name".into());
    }
    if incoming.nests(name) {
        return Err(format!("`{name}` nests a family of its own name: a family can't be loaded into itself"));
    }
    let mut report = Nesting::default();
    let at = list.iter().position(|n| n.name == name);
    if let Some(i) = at
        && list[i].family != incoming
        && overwrite.is_none()
    {
        return Err(format!(
            "it nests a family `{name}` already, defined otherwise: load it with `overwrite` `version` or `version_and_values`"
        ));
    }
    let mut work = list.clone();
    let has = |n: &str| find(&work, n).map(|f| f.family.clone());
    let (takes, asked) = reconcile_shared(&mut incoming, name, &has, answers);
    report.shared_asked = asked;
    for (s, def) in takes {
        match work.iter().position(|n| n.name == s) {
            Some(j) => work[j].family = def.clone(),
            None => {
                report.shared_added.push(s.clone());
                work.push(NestedFamily { name: s.clone(), family: def.clone(), ..Default::default() });
            }
        }
        replace_shared(&mut work, &s, &def, MAX_NESTING + 1);
    }
    let now = match at {
        Some(i) if work[i].family == incoming => {
            report.unchanged = true;
            incoming
        }
        Some(i) => {
            let keep = overwrite.unwrap_or(true);
            let now = crate::commands::family_reload(incoming, &work[i].family, keep);
            work[i].family = now.clone();
            report.overwritten = true;
            now
        }
        None => {
            work.push(NestedFamily { name: name.to_string(), family: incoming.clone(), ..Default::default() });
            incoming
        }
    };
    if now.shared {
        replace_shared(&mut work, name, &now, MAX_NESTING + 1);
    }
    *list = work;
    Ok(report)
}

/// `p`, a point of family `f`, in the axes of its plane `host`: where on the plane it lies (x, y) and how far along its
/// normal, for placing an instance at a point picked in a view.
pub fn on_plane(f: &Family, host: &PlaneRef, p: P3) -> Option<(P2, f64)> {
    let frame = f.frame(host).ok()?;
    let d = sub(p, frame.origin);
    Some((P2(dot(d, frame.x), dot(d, frame.y)), dot(d, frame.z)))
}
