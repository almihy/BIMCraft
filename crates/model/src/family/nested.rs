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
//!
//! In a project the family of a shared one's name is its definition, and every copy follows it: [`Model::nest_project_families`]
//! gives a family whose parts name a family of the project a copy of it, both shared by that, and [`Model::refresh_shared`]
//! makes every shared copy the project's as it is now.
use super::*;
use crate::geom::v3::{dot, sub};
use crate::ids::{Guid, Id};
use crate::model::Model;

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

    /// How many families it holds, at every depth.
    fn held(&self) -> usize {
        self.nested.iter().map(|n| 1 + n.family.held()).sum()
    }

    /// How many levels of nested families it holds.
    fn levels(&self) -> usize {
        self.nested.iter().map(|n| 1 + n.family.levels()).max().unwrap_or(0)
    }

    /// Whether it may be held as a shared family within the families `chain`, the outermost first: no deeper than families
    /// nest, and none of `chain` shared within it, which would be in itself.
    fn fits_in(&self, chain: &[String]) -> bool {
        fn none_of(f: &Family, chain: &[String]) -> bool {
            f.nested.iter().all(|n| !(n.family.shared && chain.contains(&n.name)) && none_of(&n.family, chain))
        }
        chain.len() + self.levels() <= MAX_NESTING && none_of(self, chain)
    }

    /// It without the ids of its parts, at every depth, nor the GUIDs of the families it nests, which nothing names: what two
    /// copies of one definition are the same by. A project's library gives its own family's parts theirs, and no copy's.
    fn without_ids(&self) -> Family {
        fn clear(f: &mut Family) {
            f.forms.iter_mut().for_each(|x| {
                x.id = 0;
                x.all_lines_mut().for_each(|l| l.id = 0);
            });
            f.symbols.iter_mut().for_each(|x| x.id = 0);
            f.connectors.iter_mut().for_each(|x| x.id = 0);
            f.planes.iter_mut().for_each(|x| x.id = 0);
            f.lines.iter_mut().for_each(|x| x.id = 0);
            f.dimensions.iter_mut().for_each(|x| x.id = 0);
            f.nested_instances.iter_mut().for_each(|x| x.id = 0);
            for n in &mut f.nested {
                (n.id, n.guid) = (0, Guid::default());
                clear(&mut n.family);
            }
        }
        let mut f = self.clone();
        clear(&mut f);
        f
    }

    /// Whether it and `other` are one definition, whatever ids their parts have in the project or the file each is in.
    pub fn same_as(&self, other: &Family) -> bool {
        self == other || self.without_ids() == other.without_ids()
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
    let exists = has(name).is_some_and(|f| !f.same_as(incoming));
    let otherwise = |(n, def): &(String, Family)| n != name && has(n).is_some_and(|f| !f.same_as(def));
    let shared = incoming.shared_within().into_iter().filter(otherwise).map(|(n, _)| n).collect();
    (exists, shared)
}

/// Whether two values are the same, a number however it is written (`900` and `900.0`).
fn same_value(a: &Value, b: &Value) -> bool {
    match (a.as_f64(), b.as_f64()) {
        (Some(x), Some(y)) => x == y,
        _ => a == b,
    }
}

/// Explicit reloads retain part identities, project-only types and the types' identity data. Instance overrides stay on their
/// elements. With `keep_values` the values of `old`'s types stay where the parameter is still of its kind, and a type they change
/// is edited: it is drawn by its rules, not as Revit made it.
#[doc(hidden)]
pub fn family_reload(mut incoming: Family, old: &Family, keep_values: bool) -> Family {
    let compatible = |p: &Parameter| {
        old.parameters.iter().find(|q| {
            q.name == p.name
                && q.kind == p.kind
                && q.instance == p.instance
                && q.shared == p.shared
                && !q.reporting
                && !p.reporting
                && q.of == p.of
                && q.formula.is_none()
                && p.formula.is_none()
        })
    };
    let came = (keep_values && !incoming.check.is_empty()).then(|| (incoming.types.clone(), incoming.parameters.clone()));
    // Keep incoming defaults on new types before replacing the family's defaults.
    if keep_values {
        for (name, values) in &mut incoming.types {
            if !old.types.contains_key(name) {
                for p in incoming.parameters.iter().filter(|p| !p.instance && !p.reporting && p.formula.is_none()) {
                    values.entry(p.name.clone()).or_insert_with(|| p.value.clone());
                }
            }
        }
    }
    for (name, values) in &old.types {
        let only_in_project = !incoming.types.contains_key(name);
        let target = incoming.types.entry(name.clone()).or_default();
        if keep_values || only_in_project {
            for p in incoming.parameters.iter().filter(|p| !p.instance) {
                if let Some(q) = compatible(p) {
                    target.insert(p.name.clone(), values.get(&p.name).unwrap_or(&q.value).clone());
                }
            }
        }
    }
    if keep_values {
        for p in &mut incoming.parameters {
            if let Some(q) = compatible(p) {
                p.value.clone_from(&q.value);
            }
        }
    }
    if let Some((types, parameters)) = came {
        for (t, c) in &mut incoming.check {
            let (Some(was), Some(now)) = (types.get(t), incoming.types.get(t)) else { continue };
            let mut set = parameters.iter().zip(&incoming.parameters).filter(|(q, _)| !q.instance && q.formula.is_none());
            c.edited |= set.any(|(q, k)| !same_value(was.get(&q.name).unwrap_or(&q.value), now.get(&k.name).unwrap_or(&k.value)));
        }
    }
    for (t, identity) in old.identity.iter().filter(|(t, _)| old.types.contains_key(*t)) {
        incoming.identity.entry(t.clone()).or_insert_with(|| identity.clone());
    }
    let mut old = old.clone();
    crate::library::keep_parts(&mut old.forms, &mut incoming.forms);
    old.forms.iter().zip(incoming.forms.iter_mut()).for_each(|(o, n)| n.keep_lines(o));
    crate::library::keep_parts(&mut old.symbols, &mut incoming.symbols);
    crate::library::keep_parts(&mut old.connectors, &mut incoming.connectors);
    crate::library::keep_parts(&mut old.planes, &mut incoming.planes);
    crate::library::keep_parts(&mut old.lines, &mut incoming.lines);
    crate::library::keep_parts(&mut old.dimensions, &mut incoming.dimensions);
    crate::library::keep_parts(&mut old.nested, &mut incoming.nested);
    crate::library::keep_parts(&mut old.nested_instances, &mut incoming.nested_instances);
    incoming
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
            Some(own) if !own.same_as(&def) => {
                asked.push(s.clone());
                match answers.get(&s).copied().unwrap_or_default() {
                    Keep::Project => {
                        incoming.replace_shared(&s, &own);
                    }
                    Keep::Family => {
                        let overwritten = family_reload(def, &own, false);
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
        && !list[i].family.same_as(&incoming)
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
        Some(i) if work[i].family.same_as(&incoming) => {
            report.unchanged = true;
            // The list's own, whose parts keep the ids they have.
            work[i].family.clone()
        }
        Some(i) => {
            let keep = overwrite.unwrap_or(true);
            let defaults: Vec<Parameter> = incoming.parameters.iter().filter(|p| p.instance).cloned().collect();
            let mut now = family_reload(incoming, &work[i].family, keep);
            // An instance parameter's default kept is every type's: none is as Revit made it.
            let kept = |p: &Parameter| defaults.iter().any(|q| q.name == p.name && !same_value(&q.value, &p.value));
            if now.parameters.iter().filter(|p| p.instance).any(kept) {
                now.check.values_mut().for_each(|c| c.edited = true);
            }
            now.summarize();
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

/// The families of `families`, each after those `needs` names of it, so that what is made of one is made of it as it will be.
/// Families that need each other come in some order, each once.
fn in_order<'a>(families: &'a BTreeMap<String, Family>, needs: &dyn Fn(&'a Family) -> BTreeSet<&'a str>) -> Vec<String> {
    let (mut out, mut seen) = (Vec::new(), BTreeSet::new());
    for start in families.keys() {
        // Each family to come, and whether what it needs has.
        let mut stack = vec![(start.as_str(), false)];
        while let Some((name, ready)) = stack.pop() {
            if ready {
                out.push(name.to_string());
            } else if let Some(f) = families.get(name)
                && seen.insert(name)
            {
                stack.push((name, true));
                stack.extend(needs(f).into_iter().map(|n| (n, false)));
            }
        }
    }
    out
}

/// The families of `families` that parts of `f` itself are of and it doesn't hold, each once, in the parts' order.
fn lacking<'a>(f: &'a Family, families: &BTreeMap<String, Family>) -> Vec<&'a str> {
    let mut out: Vec<&str> = Vec::new();
    for name in f.nested_instances.iter().map(|x| x.family.as_str()) {
        if !out.contains(&name) && f.nested_family(name).is_none() && families.contains_key(name) {
            out.push(name);
        }
    }
    out
}

/// [`lacking`] of `f` and of every family it holds.
fn lacking_within<'a>(f: &'a Family, families: &BTreeMap<String, Family>, out: &mut BTreeSet<&'a str>) {
    out.extend(lacking(f, families));
    f.nested.iter().for_each(|n| lacking_within(&n.family, families, out));
}

/// The shared families of `families` that `f` holds copies of, but for those within such a copy.
fn copied<'a>(f: &'a Family, families: &BTreeMap<String, Family>, out: &mut BTreeSet<&'a str>) {
    for n in &f.nested {
        if n.family.shared && families.get(&n.name).is_some_and(|own| own.shared) {
            out.insert(&n.name);
        } else {
            copied(&n.family, families, out);
        }
    }
}

/// Copies of a project's families put into one that lacks them ([`Model::nest_project_families`]).
struct Filling<'a> {
    families: &'a BTreeMap<String, Family>,
    /// How many more families it may hold.
    room: usize,
    /// Those a copy was made of.
    copied: BTreeSet<String>,
}

impl Filling<'_> {
    /// `f` and what it holds, within the families `chain` (the project's family first, `f` last), given what their parts lack.
    fn fill(&mut self, f: &mut Family, chain: &mut Vec<String>) {
        for n in &mut f.nested {
            chain.push(n.name.clone());
            self.fill(&mut n.family, chain);
            chain.pop();
        }
        let wanted: Vec<String> = lacking(f, self.families).into_iter().map(String::from).collect();
        for name in wanted {
            let Some(own) = self.families.get(&name) else { continue };
            let size = 1 + own.held();
            if f.nested.len() >= MAX_NESTED || size > self.room || chain.contains(&name) || !own.fits_in(chain) {
                continue;
            }
            self.room -= size;
            // From before, a material or words a part of a project's family set by a number or a formula did nothing.
            if crate::convert::converting() {
                let words = |k: &String| own.parameters.iter().any(|p| p.name == *k && p.kind.text());
                f.nested_instances.iter_mut().filter(|x| x.family == name).for_each(|x| x.params.retain(|k, _| !words(k)));
            }
            f.nested.push(NestedFamily { name: name.clone(), family: Family { shared: true, ..own.clone() }, ..Default::default() });
            self.copied.insert(name);
        }
    }
}

/// Every shared copy in `list`, within the families `chain`, made the family of its name in `families` where that is shared too;
/// whether any was otherwise. `plain` holds the project's without their ids, as they are asked for; `room`, how many more
/// families may be held. One that couldn't be held as it is now stays as it was.
fn refresh(
    list: &mut [NestedFamily],
    chain: &mut Vec<String>,
    families: &BTreeMap<String, Family>,
    plain: &mut BTreeMap<String, Family>,
    room: &mut usize,
) -> bool {
    let mut any = false;
    for n in list {
        let Some(own) = families.get(&n.name).filter(|own| own.shared && n.family.shared) else {
            chain.push(n.name.clone());
            any |= refresh(&mut n.family.nested, chain, families, plain, room);
            chain.pop();
            continue;
        };
        if n.family == *own || n.family.without_ids() == *plain.entry(n.name.clone()).or_insert_with(|| own.without_ids()) {
            continue;
        }
        let (had, has) = (n.family.held(), own.held());
        if chain.contains(&n.name) || !own.fits_in(chain) || has > *room + had {
            continue;
        }
        *room = *room + had - has;
        n.family = own.clone();
        any = true;
    }
    any
}

impl Model {
    /// Gives each family whose nested parts, or those of a family it holds, are of a family of the project it doesn't hold a copy
    /// of that one, whole: the copy and the project's are shared by it. One it holds already by that name stays. A family is never
    /// put in itself, nor deeper or in greater number than families nest: such a part is left without
    /// ([`Family::faults`] says it).
    pub fn nest_project_families(&mut self) {
        let lacks = |f: &Family| {
            let mut out = BTreeSet::new();
            lacking_within(f, &self.families, &mut out);
            !out.is_empty()
        };
        if !self.families.values().any(lacks) {
            return;
        }
        let order = in_order(&self.families, &|f| {
            let mut out = BTreeSet::new();
            lacking_within(f, &self.families, &mut out);
            out
        });
        let mut shared = BTreeSet::new();
        for name in order {
            let Some(mut f) = self.families.get(&name).cloned() else { continue };
            let mut filling =
                Filling { families: &self.families, room: MAX_NESTED_TOTAL.saturating_sub(f.held()), copied: BTreeSet::new() };
            filling.fill(&mut f, &mut vec![name.clone()]);
            let mut made = filling.copied;
            if !made.is_empty() {
                shared.append(&mut made);
                self.families.insert(name, f);
            }
        }
        for name in shared {
            if self.families.get(&name).is_some_and(|f| !f.shared)
                && let Some(f) = self.families.get_mut(&name)
            {
                f.shared = true;
            }
        }
    }

    /// Makes every shared copy of a family in another, at any depth, the project's shared family of that name as it is now: one
    /// definition of each. A copy the project has no shared family of the name of stays as it is. Copies that differ by their
    /// parts' ids alone are the same, so nothing changes where nothing did.
    pub fn refresh_shared(&mut self) {
        if self.families.values().all(|f| f.nested.is_empty()) {
            return;
        }
        // Those copied first, so that what is copied holds its own copies as they will be.
        let order = in_order(&self.families, &|f| {
            let mut out = BTreeSet::new();
            copied(f, &self.families, &mut out);
            out
        });
        let mut plain = BTreeMap::new();
        for name in order {
            let Some(f) = self.families.get(&name).filter(|f| !f.nested.is_empty()) else { continue };
            let mut room = MAX_NESTED_TOTAL.saturating_sub(f.held());
            let mut nested = f.nested.clone();
            if refresh(&mut nested, &mut vec![name.clone()], &self.families, &mut plain, &mut room)
                && let Some(f) = self.families.get_mut(&name)
            {
                f.nested = nested;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::family::TypeCheck;
    use crate::library::Kind as Entry;

    /// Family `name` as a file of before says it.
    fn before(name: &str, v: Value) -> Family {
        crate::family::site::from_library(name, v).unwrap()
    }

    /// A block 100 square from `from` up to `to`.
    fn block(from: f64, to: f64) -> Value {
        json!({"profile": [[0, 0], [100, 0], [100, 100], [0, 100]], "from": from, "to": to})
    }

    /// How high it reaches in type `t`, and how many solids it is.
    fn built(f: &Family, t: &str) -> (f64, usize) {
        let pieces = f.pieces(&f.values(t, &BTreeMap::new()).unwrap()).unwrap();
        (pieces.iter().map(|p| p.top).fold(f64::NEG_INFINITY, f64::max), pieces.len())
    }

    /// A project of before of `families`, opened.
    fn opened(families: &[(&str, Value)]) -> Model {
        let mut m = Model::new("Doors");
        for (name, v) in families {
            m.families.insert(name.to_string(), before(name, v.clone()));
        }
        let held = crate::convert::Converting::new();
        m.nest_project_families();
        m.refresh_shared();
        drop(held);
        m.sync_library();
        for (name, _) in families {
            assert_eq!(m.families[*name].check_held(&|_| true), Ok(()), "{name}");
        }
        m
    }

    /// A lever 50 high, on a door whose panel is 1000 high, at 1000 over its foot.
    fn doors() -> Model {
        opened(&[
            ("Lever", json!({"types": {"A": {}, "B": {}}, "forms": [block(0.0, 50.0)]})),
            (
                "Door",
                json!({"types": {"D": {}, "E": {}}, "forms": [block(0.0, 1000.0)],
                    "nested": [{"family": "Lever", "type": "A", "at": [0, 0, 1000], "type_in": {"E": "B"}}]}),
            ),
        ])
    }

    /// Whether every copy of `Lever` in `Door` is the project's.
    fn one_lever(m: &Model) -> bool {
        m.families["Door"].nested_family("Lever").is_some_and(|n| n.family.same_as(&m.families["Lever"]))
    }

    #[test]
    fn a_family_a_nested_part_names_is_copied_and_shared_by_it() {
        let m = doors();
        assert!(m.families["Lever"].shared && one_lever(&m));
        assert!(!m.families["Door"].shared);
        assert_eq!(built(&m.families["Door"], "D"), (1050.0, 2));
        // Once more changes nothing, though the library gave the project's own parts ids since.
        let mut again = m.clone();
        again.nest_project_families();
        again.refresh_shared();
        assert!(again.families.same_allocation(&m.families));
    }

    #[test]
    fn a_family_held_already_wins_and_one_it_holds_is_given_what_its_parts_lack() {
        let part = |name: &str, z: f64| json!({"family": name, "type": "A", "at": [0, 0, z]});
        let of = |to: f64| json!({"types": {"A": {}}, "forms": [block(0.0, to)]});
        // The door's own Lever is 80 high; its Panel is its own too, and has a Rose of the project's on it.
        let panel = json!({"types": {"A": {}}, "forms": [block(0.0, 200.0)], "nested": [part("Rose", 200.0)]});
        let m = opened(&[
            ("Lever", of(50.0)),
            ("Rose", of(10.0)),
            (
                "Door",
                json!({"types": {"A": {}}, "embedded": {"Lever": of(80.0), "Panel": panel},
                    "nested": [part("Lever", 0.0), part("Panel", 0.0)]}),
            ),
        ]);
        let door = &m.families["Door"];
        assert!(!m.families["Lever"].shared && !door.nested_family("Lever").unwrap().family.shared);
        let panel = &door.nested_family("Panel").unwrap().family;
        assert!(!panel.shared && panel.nested_family("Rose").unwrap().family.shared && m.families["Rose"].shared);
        assert!(door.nested_family("Rose").is_none());
        assert_eq!(built(door, "A"), (210.0, 3));
        // The Rose follows the project's inside the Panel; the door's own Lever follows nothing.
        let mut m = m.clone();
        for name in ["Rose", "Lever"] {
            m.families.get_mut(name).unwrap().forms[0].to = Expr::Number(500.0);
        }
        m.refresh_shared();
        assert_eq!(built(&m.families["Door"], "A"), (700.0, 3));
    }

    #[test]
    fn families_nested_deep_or_in_each_other_are_held_and_end() {
        // Each stands on the next: the deepest is copied first, and none deeper than families nest.
        let on = |next: &str| json!({"types": {"A": {}}, "forms": [block(0.0, 10.0)], "nested": [{"family": next, "type": "A", "at": [0, 0, 10]}]});
        let names: Vec<String> = (0..9).map(|k| format!("F{k}")).collect();
        let list: Vec<(&str, Value)> =
            (0..9).map(|k| (names[k].as_str(), on(names.get(k + 1).map_or("nothing", String::as_str)))).collect();
        let m = opened(&list);
        assert!(m.families.values().all(|f| f.levels() <= MAX_NESTING));
        assert_eq!(built(&m.families["F4"], "A"), (50.0, 5));
        assert_eq!(built(&m.families["F8"], "A"), (10.0, 1));
        // Two that nest each other: neither is put in itself.
        let m = opened(&[("P", on("Q")), ("Q", on("P"))]);
        assert!(!m.families["P"].nests("P") && !m.families["Q"].nests("Q"));
    }

    #[test]
    fn words_a_part_set_by_a_number_did_nothing_before_and_do_nothing_now() {
        let families = [
            (
                "Knob",
                json!({"parameters": [{"name": "Finish", "kind": "material", "value": "Oak"}, {"name": "Size", "value": 10}],
                "types": {"A": {}}, "forms": [{"profile": [[0, 0], [9, 0], [9, 9]], "to": "Size", "material": "Finish"}]}),
            ),
            (
                "Door",
                json!({"types": {"A": {}}, "nested": [{"family": "Knob", "type": "A", "at": [0, 0, 0], "params": {"Finish": 3, "Size": 30}}]}),
            ),
        ];
        let m = opened(&families);
        let door = &m.families["Door"];
        assert_eq!(door.nested_instances[0].params, BTreeMap::from([("Size".to_string(), Expr::Number(30.0))]));
        assert_eq!(door.faults(&|_| true), Vec::<String>::new());
        assert_eq!(built(door, "A"), (30.0, 1));
        // A part placed today says what it means.
        let mut m = Model::new("Today");
        for (name, v) in &families {
            m.families.insert(name.to_string(), before(name, v.clone()));
        }
        m.families.get_mut("Door").unwrap().nested_instances[0].params.insert("Finish".into(), Expr::Formula("Brass".into()));
        m.nest_project_families();
        assert!(m.families["Door"].nested_instances[0].params.contains_key("Finish"));
    }

    #[test]
    fn one_person_changes_the_handle_another_the_door() {
        let base = doors();
        // One makes the lever 70 high; the other puts a sill on the door.
        let mut one = base.clone();
        one.families.get_mut("Lever").unwrap().forms[0].to = Expr::Number(70.0);
        one.refresh_shared();
        assert!(one_lever(&one));
        let mut other = base.clone();
        let sill = before("Sill", json!({"types": {"D": {}}, "forms": [block(0.0, 20.0)]})).forms.remove(0);
        other.families.get_mut("Door").unwrap().forms.push(Form { guid: Guid::seeded(9, 9), ..sill });
        other.refresh_shared();
        // Each is told of the family the other changed, in either order: the door comes with the lever it had then.
        let told = |m: &mut Model, from: &Model, name: &str| {
            m.families.insert(name.to_string(), from.families[name].clone());
            m.refresh_shared();
        };
        let mut ends = Vec::new();
        for order in [["Lever", "Door"], ["Door", "Lever"]] {
            let mut m = base.clone();
            for name in order {
                told(&mut m, if name == "Lever" { &one } else { &other }, name);
            }
            ends.push(m);
        }
        told(&mut one, &other, "Door");
        told(&mut other, &one, "Lever");
        ends.extend([one, other]);
        for m in &ends {
            assert!(one_lever(m) && m.families["Door"].same_as(&ends[0].families["Door"]));
            assert_eq!(built(&m.families["Door"], "D"), (1070.0, 3));
        }
    }

    /// The same told as two people's pages tell it, by the entries of what each changed, and by the room that hears both.
    #[test]
    fn one_person_changes_the_handle_another_the_door_through_entries() {
        use crate::merge::{Changes, changes, entries, open};
        let base = doors();
        let door = |c: &Changes| c.project.keys().any(|k| *k == format!("families/{}", base.library.guid(&Entry::Family, "Door").unwrap()));
        let mut one = base.clone();
        one.families.get_mut("Lever").unwrap().forms[0].to = Expr::Number(70.0);
        one.refresh_shared();
        let mut other = base.clone();
        let sill = before("Sill", json!({"types": {"D": {}}, "forms": [block(0.0, 20.0)]})).forms.remove(0);
        other.families.get_mut("Door").unwrap().forms.push(Form { guid: Guid::seeded(9, 9), id: 0, ..sill });
        other.sync_library();
        let (handle, sill) = (changes(&base, &one).unwrap(), changes(&base, &other).unwrap());
        assert!(!door(&handle), "the handle does not send the door: {:?}", handle.project.keys());
        assert!(door(&sill));
        let hear = |m: &Model, c: &Changes| {
            let (m, said) = m.merged(c, &Default::default(), &Default::default()).unwrap();
            assert!(said.refused.is_empty() && said.waiting_project.is_empty(), "{:?} {:?}", said.refused, said.waiting_project.keys());
            m
        };
        let mut room = entries(&base).unwrap();
        room.project.extend(handle.project.clone());
        room.project.extend(sill.project.clone());
        let (late, said) = open(&room).unwrap();
        assert_eq!(said, Default::default());
        for m in [hear(&hear(&base, &handle), &sill), hear(&hear(&base, &sill), &handle), hear(&one, &sill), hear(&other, &handle), late] {
            assert!(one_lever(&m));
            assert_eq!(built(&m.families["Door"], "D"), (1070.0, 3));
        }

        // One takes the lever out of the project while the other changes the door: the door keeps the lever it had.
        let mut without = base.clone();
        without.families.remove("Lever");
        without.sync_library();
        let c = changes(&base, &without).unwrap();
        assert!(door(&c), "its copy is its own now");
        let m = hear(&hear(&base, &c), &sill);
        assert_eq!(built(&m.families["Door"], "D"), (1050.0, 3));
        // A room that holds neither opens the door without it, and says so.
        let mut room = entries(&base).unwrap();
        let lever = base.library.guid(&Entry::Family, "Lever").unwrap().to_string();
        room.project.retain(|k, _| !k.contains(&lever));
        let (m, said) = open(&room).unwrap();
        assert!(said.refused.is_empty() && said.notes.iter().any(|n| n.contains("`Door`") && n.contains("`Lever`")), "{said:?}");
        assert_eq!((built(&m.families["Door"], "D").0, m.families.contains_key("Lever")), (1000.0, false));
    }

    #[test]
    fn a_renamed_shared_family_keeps_its_parents() {
        let mut m = doors();
        // Renamed as the `family` command does: the copies and the parts placed of them with it.
        let lever = m.families.remove("Lever").unwrap();
        m.families.insert("Handle".into(), lever);
        let door = m.families.get_mut("Door").unwrap();
        door.nested[0].name = "Handle".into();
        door.nested_instances[0].family = "Handle".into();
        m.families.get_mut("Handle").unwrap().forms[0].to = Expr::Number(60.0);
        m.nest_project_families();
        m.refresh_shared();
        let door = &m.families["Door"];
        assert_eq!((door.nested.len(), built(door, "D")), (1, (1060.0, 2)));
        // A type of it renamed is followed by what places it.
        m.sync_library();
        assert!(m.move_entry(&Entry::FamilyType, "Handle: B", "Handle: Long"));
        m.refresh_shared();
        let door = &m.families["Door"];
        assert_eq!(door.nested_instances[0].type_for("E"), "Long");
        assert_eq!(built(door, "E"), (1060.0, 2));
        // One deleted leaves its copies, and so does one no longer shared.
        let was = door.clone();
        m.families.get_mut("Handle").unwrap().shared = false;
        m.refresh_shared();
        assert_eq!(m.families["Door"], was);
        m.families.remove("Handle");
        m.nest_project_families();
        m.refresh_shared();
        assert_eq!(m.families["Door"], was);
    }

    #[test]
    fn a_type_renamed_deleted_and_duplicated_in_a_converted_family() {
        let of = |to: f64, types: Value| {
            let mut v = block(0.0, to);
            v["types"] = types;
            v
        };
        let line = |types: Value| json!({"line": [[0, 0], [100, 0]], "types": types});
        let mut f = before(
            "Shelf",
            json!({
                "types": {"A": {}, "B": {}, "C": {}},
                "forms": [of(100.0, json!(["A"])), of(200.0, json!(["A", "B"])), of(300.0, json!(["C"])), block(0.0, 10.0)],
                "symbols": [line(json!(["A"])), line(json!(["B"])), line(json!([]))],
                "embedded": {"Knob": {"types": {"K": {}, "L": {}}, "forms": [block(0.0, 1.0)]}},
                "nested": [{"family": "Knob", "type": "K", "at": [0, 0, 0], "types": ["A", "C"], "type_in": {"A": "L"}}],
                "check": {"A": {"matched": true}, "B": {"matched": false}}
            }),
        );
        // What type `t` draws: how high, its solids, its marks, and the type of the knob it places.
        let draws = |f: &Family, t: &str| {
            assert_eq!(f.check_held(&|_| true), Ok(()));
            let (top, solids) = built(f, t);
            (top, solids, f.marks(&f.values(t, &BTreeMap::new()).unwrap()).unwrap().len(), f.nested_instances[0].type_for(t).to_string())
        };
        let (a, b, c) = (draws(&f, "A"), draws(&f, "B"), draws(&f, "C"));
        assert_eq!((a.0, a.1, a.2, &*a.3), (200.0, 4, 2, "L"));
        assert_eq!((b.0, b.1, b.2), (200.0, 2, 2));
        assert_eq!((c.0, c.1, c.2, &*c.3), (300.0, 3, 1, "K"));
        // Renamed, it draws what it drew.
        f.rename_type("A", "A2");
        let values = f.types.remove("A").unwrap();
        f.types.insert("A2".into(), values);
        assert_eq!((draws(&f, "A2"), draws(&f, "B"), draws(&f, "C")), (a.clone(), b.clone(), c.clone()));
        assert!(f.check["A2"].matched && !f.check.contains_key("A"));
        // Duplicated, the copy draws the same, and the others what they drew.
        f.types.insert("A3".into(), BTreeMap::new());
        f.type_like("A3", "A2");
        assert_eq!((draws(&f, "A3"), draws(&f, "A2"), draws(&f, "B"), draws(&f, "C")), (a.clone(), a.clone(), b.clone(), c.clone()));
        // Deleted, what was of it alone goes, and nothing is drawn in every type for it.
        for t in ["A2", "A3"] {
            f.forget_type(t);
            f.types.remove(t);
        }
        assert_eq!((draws(&f, "B"), draws(&f, "C")), (b, c));
        assert_eq!((f.forms.len(), f.symbols.len()), (3, 2));
        assert!(f.nested_instances[0].type_in.is_empty() && f.nested_instances[0].types == ["C"]);
    }

    #[test]
    fn a_family_nested_again_the_same_leaves_the_list_as_it_was() {
        let held = |id: u64| {
            let mut f = before("Lever", json!({"types": {"A": {}}, "forms": [block(0.0, 50.0)]}));
            f.shared = true;
            f.forms[0].id = id;
            f
        };
        let entry = |name: &str, family: Family| NestedFamily { name: name.into(), family, ..Default::default() };
        // The door beside it holds a copy of it too.
        let mut door = before("Door", json!({"types": {"D": {}}, "forms": [block(0.0, 1000.0)]}));
        door.nested.push(entry("Lever", held(7)));
        let was = vec![entry("Lever", held(7)), entry("Door", door)];
        let mut list = was.clone();
        assert!(held(7) != held(0) && held(7).same_as(&held(0)));
        let done = nest_into(&mut list, "Lever", held(0), None, &BTreeMap::new()).unwrap();
        assert!(done.unchanged && !done.overwritten);
        assert_eq!(list, was);
    }

    #[test]
    fn a_type_whose_values_a_reload_keeps_is_edited() {
        let shelf = |width: f64, a: Value| {
            let mut f = before(
                "Shelf",
                json!({"parameters": [{"name": "Width", "value": 500}, {"name": "Lean", "value": width, "instance": true}],
                "types": {"A": a, "B": {}}, "forms": [block(0.0, 10.0)]}),
            );
            f.check = ["A", "B"].map(|t| (t.to_string(), TypeCheck::default())).into();
            f
        };
        let edited = |f: &Family| (f.check["A"].edited, f.check["B"].edited);
        let old = shelf(1.0, json!({"Width": 700}));
        let new = shelf(1.0, json!({"Width": 900}));
        let kept = family_reload(new.clone(), &old, true);
        assert_eq!((&kept.types["A"]["Width"], edited(&kept)), (&json!(700), (true, false)));
        let taken = family_reload(new.clone(), &old, false);
        assert_eq!((&taken.types["A"]["Width"], edited(&taken)), (&json!(900), (false, false)));
        // The same number written otherwise is no change.
        assert_eq!(edited(&family_reload(shelf(1.0, json!({"Width": 700.0})), &old, true)), (false, false));
        // In a family that nests it, a kept default of an instance parameter is every type's.
        for (lean, want) in [(1.0, (true, false)), (2.0, (true, true))] {
            let mut list = vec![NestedFamily { name: "Shelf".into(), family: old.clone(), ..Default::default() }];
            nest_into(&mut list, "Shelf", shelf(lean, json!({"Width": 900})), Some(true), &BTreeMap::new()).unwrap();
            assert_eq!(edited(&list[0].family), want);
        }
    }
}
