//! What a family's own shape says about itself, as the `family` command reports it: what blocks a
//! change, and what is worth knowing without blocking it. Everything found is reported, not only
//! the first thing, and the geometry is worked out around what doesn't build rather than stopped by
//! it — a family with three faults is told about all three at once.

use std::collections::{BTreeMap, BTreeSet};

use super::{DEFAULT_WALL, Expr, Family, HEIGHT, Kind, Load, MAX_FORMULA, Val, WALL, WIDTH, names, not_a_parameter};
use crate::model::Model;

/// `f`'s errors, which a change may not go ahead with, and its warnings, which don't stop it: its
/// formulas read over its own parameters, [`Family::check`]'s own findings (a family that builds,
/// its materials in the library, its types setting parameters it has), and what its forms' boxes
/// say about a door's or a window's opening and its wall.
pub(crate) fn problems(f: &Family, has_material: &dyn Fn(&str) -> bool) -> (Vec<String>, Vec<String>) {
    let mut errors = Vec::new();
    formulas(f, &mut errors);
    // A room calculation point's name is the check's to refuse too, in the same words: said once.
    let (faults, refused) = f.checked(has_material, true);
    for e in faults.into_iter().chain(refused.err()) {
        if !errors.contains(&e) {
            errors.push(e);
        }
    }
    let mut warnings = Vec::new();
    geometry(f, &mut warnings);
    // A reporting parameter no dimension is labelled with holds what it was given.
    warnings.extend(
        f.parameters
            .iter()
            .filter(|p| p.reporting && !f.dimensions.iter().any(|d| d.label.as_deref() == Some(p.name.as_str())))
            .map(|p| format!("parameter `{}` reports no dimension: it holds its value", p.name)),
    );
    (errors, warnings)
}

/// Every formula of the family read: the ones that don't read, saying why and where they stop, the ones that say a name it
/// has no parameter of, and the ones that read words. `Wall Thickness`, the wall's own, counts as one of a door's or a
/// window's; no other family's formulas may say it.
fn formulas(f: &Family, out: &mut Vec<String>) {
    for (who, formula) in every_formula(f) {
        // A formula longer than what it may be is `Family::check`'s to count, not read again here.
        if formula.chars().count() > MAX_FORMULA {
            continue;
        }
        match names(formula) {
            Err(e) => out.push(format!("{who}: {e}")),
            Ok(found) => {
                for n in found {
                    if !known(f, &n) {
                        out.push(format!("{who}: formula `{formula}`: {}", not_a_parameter(&n, &f.parameters)));
                    } else if let Some(p) = f.parameters.iter().find(|p| p.name == n && p.kind.text() && p.kind != Kind::Material) {
                        // Words a formula can't read; a material's name is refused where it is worked out, as it always was.
                        out.push(format!("{who}: formula `{formula}` reads `{n}`, which is {}: a formula reads numbers", p.kind.said()));
                    }
                }
            }
        }
    }
}

/// Whether a formula of `f` may say `name`: one of its parameters, a door's or a window's `Wall Thickness`, or `ref(Name)` of a
/// plane of its own where its planes are placed in order ([`super::ref_key`]).
fn known(f: &Family, name: &str) -> bool {
    let plane = |n: &str| f.planes_in_order && f.planes.iter().any(|p| !p.datum() && p.name == n);
    f.parameters.iter().any(|p| p.name == name)
        || (f.category.hosted() && name == WALL)
        || name.strip_prefix("ref(").and_then(|n| n.strip_suffix(')')).is_some_and(plane)
}

/// Each name a formula of `f` says that isn't one of its parameters: the formula, the name, and what holds it.
pub(crate) fn unknown_names(f: &Family) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    for (who, formula) in every_formula(f) {
        if formula.chars().count() > MAX_FORMULA {
            continue;
        }
        for n in names(formula).unwrap_or_default() {
            if !known(f, &n) {
                out.push((who.clone(), formula.to_string(), n));
            }
        }
    }
    out
}

/// What is wrong with `f`'s formulas' names, a line each, said as [`Family::problems`] says them.
pub(crate) fn unknown_said(f: &Family) -> Vec<String> {
    unknown_names(f)
        .into_iter()
        .map(|(who, formula, n)| format!("{who}: formula `{formula}`: {}", not_a_parameter(&n, &f.parameters)))
        .collect()
}

/// What a command must leave true of the families it made or changed, which [`Family::check`] doesn't ask of every family
/// because a file from before it may break it and still open: no formula says a name that isn't one of its family's
/// parameters. A family changed that held one before passes while the change adds no new one, so a command that only
/// touches it in passing (a material renamed) isn't refused for what it found; the `family` command, which edits it, asks
/// all of them ([`Family::problems`]). `before` is the project the command began with.
pub(crate) fn check_family_edits(now: &Model, before: &Model) -> Result<(), String> {
    if now.families.same_allocation(&before.families) {
        return Ok(());
    }
    for (name, f) in now.families.iter() {
        let was = before.families.get(name);
        if was == Some(f) {
            continue;
        }
        let old: BTreeSet<(String, String)> = was.map(unknown_names).unwrap_or_default().into_iter().map(|(_, x, n)| (x, n)).collect();
        let new: Vec<String> = unknown_names(f)
            .into_iter()
            .filter(|(_, x, n)| !old.contains(&(x.clone(), n.clone())))
            .map(|(who, formula, n)| format!("family `{name}`: {who}: formula `{formula}`: {}", not_a_parameter(&n, &f.parameters)))
            .collect();
        if !new.is_empty() {
            return Err(new.join("\n"));
        }
    }
    Ok(())
}

/// Every formula the family holds, each with what holds it (`parameter `Width``, `form 2`, …): its parameters', its forms'
/// sizes and `visible`, its symbols' sizes and `visible`, its planes' places, the opening it cuts, its room calculation
/// point's, its connectors', its adaptive definition's and its nested instances'. A part that holds a formula is listed here
/// as [`Family::rename_parameter`] walks it, so no formula goes unread.
pub(crate) fn every_formula(f: &Family) -> Vec<(String, &str)> {
    fn add<'a>(out: &mut Vec<(String, &'a str)>, who: &dyn Fn() -> String, e: &'a Expr) {
        if let Expr::Formula(formula) = e {
            out.push((who(), formula.as_str()));
        }
    }
    let mut out: Vec<(String, &str)> = Vec::new();
    for p in &f.parameters {
        if let Some(formula) = &p.formula {
            out.push((format!("parameter `{}`", p.name), formula.as_str()));
        }
    }
    for (i, form) in f.forms.iter().enumerate() {
        for e in form.exprs() {
            add(&mut out, &|| format!("form {}", i + 1), e);
        }
    }
    for (i, sym) in f.symbols.iter().enumerate() {
        let label = sym.text.iter().flat_map(|l| l.at.iter().chain([&l.height]));
        let dot = sym.dot.iter().flat_map(|c| c.centre.iter().chain([&c.radius]));
        let arc = sym.arc.iter().flat_map(super::Curve::exprs);
        let exprs = sym.line.iter().flatten().chain(&sym.visible).chain(arc).chain(label).chain(dot);
        for e in exprs {
            add(&mut out, &|| format!("symbol {}", i + 1), e);
        }
    }
    for (p, e) in f.planes.iter().filter_map(|p| Some((p, p.place.as_ref()?))) {
        add(&mut out, &|| format!("plane `{}`", p.name), e);
    }
    for e in f.cut.iter().flat_map(|c| [&c.width, &c.height]) {
        add(&mut out, &|| "its `cut`".to_string(), e);
    }
    for e in f.room_calculation_point.iter().flatten() {
        add(&mut out, &|| "`room_calculation_point`".to_string(), e);
    }
    for (i, c) in f.connectors.iter().enumerate() {
        let loads: &[Expr] = match &c.load_va {
            Load::One(e) => std::slice::from_ref(e),
            Load::PerPhase(v) => v,
        };
        let placed = c.at.iter().chain(&c.direction).flatten().chain(&c.size);
        for e in [&c.voltage, &c.power_factor].into_iter().chain(loads).chain(placed) {
            add(&mut out, &|| format!("connector {}", i + 1), e);
        }
    }
    if let Some(d) = &f.adaptive {
        for (id, e) in d.exprs() {
            add(&mut out, &|| format!("adaptive element `{id}`"), e);
        }
    }
    // A nested instance's place and the parameters it sets but its words, which name a host parameter or are words.
    for (i, inst) in f.nested_instances.iter().enumerate() {
        for e in inst.place_exprs() {
            add(&mut out, &|| format!("nested instance {}", i + 1), e);
        }
        for (k, e) in f.instance_exprs(inst) {
            add(&mut out, &|| format!("nested instance {}'s `{k}`", i + 1), e);
        }
    }
    out
}

/// What the forms' boxes say, over every type: a void that reaches no solid it may cut (but a door's or a window's, which
/// cuts its wall), a door's or
/// a window's form wholly outside the opening it stands in, one thicker than the wall it's in, a
/// plan with nothing drawn on it, a door's leaf drawn shut in a plan that draws it open, and a part fixed to a leaf hidden in plan
/// that a plan draws all the same. A fault every type has is one warning naming all of them.
fn geometry(f: &Family, out: &mut Vec<String>) {
    if f.category.hosted() && !f.symbols.iter().any(|y| y.view == super::SymbolView::Plan) {
        out.push("its plan draws no symbols: a door's or a window's plan shows its swing or its sill, and this one shows nothing".into());
    }
    for i in f.shut_leaves() {
        out.push(format!(
            "form {}: a door's leaf, shut in its opening, is drawn in plan beside its swing; as Revit's door families do, give it `visibility: {{plan: false}}` and draw the leaf open with its symbols (a panel as thick as the leaf, square to the wall)",
            i + 1
        ));
    }
    for (i, _) in f.leaf_parts() {
        out.push(format!(
            "form {}: part of a door's leaf, shut in its opening, is drawn in plan while its leaf is not; as in Revit, a kick plate, lever or rose fixed to the leaf goes with it: give it the leaf's `visibility: {{plan: false}}`",
            i + 1
        ));
    }
    let number = |values: &BTreeMap<String, Val>, name: &str| match values.get(name) {
        Some(Val::Number(x)) => Some(*x),
        _ => None,
    };
    let mut faults: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for ty in f.types.keys() {
        // A type whose formulas don't work out has `Family::check`'s error to say so; its geometry is beyond telling.
        let Ok(values) = f.values_in(ty, &BTreeMap::new(), DEFAULT_WALL) else {
            continue;
        };
        let shapes = f.shapes(&values);
        let wall = number(&values, WALL).unwrap_or(DEFAULT_WALL);
        for void in shapes.iter().filter(|s| s.void) {
            let cuts = f.forms.get(void.index).map(super::Form::cuts).unwrap_or_default();
            let cut =
                cuts.forms() && shapes.iter().any(|solid| !solid.void && f.cutter_applies(solid.index, void.index) && void.over(solid));
            // A door's or a window's cuts its wall ([`Family::host_voids`]), where it reaches it, unless it cuts the forms alone.
            let host = f.category.hosted() && cuts.host();
            // A work plane-based family's cuts the face it is placed on ([`Family::face_voids`]), where it reaches it.
            if !cut && !(f.work_plane_based && cuts.host()) && (!host || void.max[1] <= -wall / 2.0 || void.min[1] >= wall / 2.0) {
                let what = if host { "no solid form it may cut, nor its wall" } else { "no solid form it may cut" };
                faults
                    .entry(format!("form {}: its void passes through {what}; it cuts nothing", void.index + 1))
                    .or_default()
                    .insert(ty.clone());
            }
        }
        if !f.category.hosted() {
            continue;
        }
        let (width, height) = match f.cut_size(&values) {
            Ok(Some((w, h))) => (Some(w), Some(h)),
            _ => (number(&values, WIDTH), number(&values, HEIGHT)),
        };
        for solid in shapes.iter().filter(|s| !s.void) {
            if let (Some(w), Some(h)) = (width, height)
                && w > 0.0
                && h > 0.0
                && solid.outside(w / 2.0, 0.0, h)
            {
                faults
                    .entry(format!(
                        "form {}: it lies wholly outside the opening (x {}…{} mm, z {}…{} mm)",
                        solid.index + 1,
                        whole(solid.min[0]),
                        whole(solid.max[0]),
                        whole(solid.min[2]),
                        whole(solid.max[2])
                    ))
                    .or_default()
                    .insert(ty.clone());
            }
            let across = solid.max[1] - solid.min[1];
            if across > wall + 1e-6 {
                faults
                    .entry(format!(
                        "form {}: it is {} mm thick across the wall where the wall is {} mm",
                        solid.index + 1,
                        whole(across),
                        whole(wall)
                    ))
                    .or_default()
                    .insert(ty.clone());
            }
        }
    }
    for (what, types) in faults {
        let types: Vec<String> = types.iter().map(|t| format!("`{t}`")).collect();
        out.push(format!("{what} (in type {})", types.join(", ")));
    }
}

/// A length in mm, said as whole tenths of a millimetre: a warning tells a size, not a sum of
/// floating point noise, and never `-0`.
fn whole(mm: f64) -> String {
    let mm = (mm * 10.0).round() / 10.0 + 0.0;
    format!("{mm}")
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::family::constraints::MAX_DIM_REFS;
    use crate::family::{DimRef, MAX_FORMS, MAX_NESTED, MAX_PARAMETERS, MAX_PLANES, MAX_SYMBOLS, MAX_WORDS};
    use crate::ids::Guid;

    fn family(v: Value) -> Family {
        serde_json::from_value(v).unwrap()
    }

    fn any(_: &str) -> bool {
        true
    }

    /// A box 100 wide with a length worked out from another, a material and a text.
    fn handle() -> Value {
        json!({
            "parameters": [
                {"name": "Length", "value": 100},
                {"name": "Half", "formula": "Length / 2"},
                {"name": "Finish", "kind": "material"},
                {"name": "Notes", "kind": "text"}
            ],
            "types": {"Standard": {}},
            "forms": [{"profile": [[0, 0], ["Length", 0], ["Length", 50], [0, 50]], "to": 10}]
        })
    }

    /// A family of one type holding `Handle` and placing it as `instance` says.
    fn holding(instance: Value) -> Value {
        let mut placed = json!({"family": "Handle", "type": "Standard"});
        placed.as_object_mut().unwrap().extend(instance.as_object().unwrap().clone());
        json!({"types": {"A": {}}, "nested": [{"name": "Handle", "family": handle()}], "nested_instances": [placed]})
    }

    /// A family of one type whose planes, `Left`, `Middle` and `Right` across x and `Front` across y, are placed in order by
    /// `dimensions` (the planes each measures between, and what else it says).
    fn planned(dimensions: &[(&[&str], Value)], unsolved: Option<&str>) -> Value {
        let names = ["Left", "Middle", "Right", "Front"];
        let guid = |name: &str| Guid::seeded(7, names.iter().position(|n| *n == name).unwrap() as u64);
        let planes: Vec<Value> = [("Left", -450.0), ("Middle", 0.0), ("Right", 450.0)]
            .iter()
            .map(|(n, x)| json!({"guid": guid(n), "name": n, "start": [x, -1000, 0], "end": [x, 1000, 0], "up": [0, 0, 1000]}))
            .chain([json!({"guid": guid("Front"), "name": "Front", "start": [-1000, 90, 0], "end": [1000, 90, 0], "up": [0, 0, 1000]})])
            .collect();
        let dimensions: Vec<Value> = dimensions
            .iter()
            .map(|(between, says)| {
                let refs: Vec<Value> = between.iter().map(|n| json!({"plane": guid(n)})).collect();
                let mut d = json!({"refs": refs, "at": [0, -500, 0]});
                d.as_object_mut().unwrap().extend(says.as_object().unwrap().clone());
                d
            })
            .collect();
        let mut f = json!({
            "parameters": [{"name": "Width", "value": 900}],
            "types": {"A": {}},
            "planes": planes,
            "planes_in_order": true,
            "dimensions": dimensions,
            "forms": [{"profile": [["ref(Left)", 0], ["ref(Right)", 0], ["ref(Right)", 40], ["ref(Left)", 40]], "to": 2100}]
        });
        if let Some(why) = unsolved {
            f["unsolved"] = json!(why);
        }
        f
    }

    #[test]
    fn a_family_our_check_took_is_held_and_says_its_faults() {
        let mut spaced = holding(json!({"family": " Handle"}));
        spaced["nested"][0]["name"] = json!(" Handle");
        let (width, lock) = (json!({"label": "Width"}), json!({"locked": [{"segment": 0, "length": 500}]}));
        let rows = [
            ("a parameter the family lacks", holding(json!({"params": {"Gone": 5}})), "nested instance 1: `Gone` isn't a parameter"),
            ("a parameter a formula works out", holding(json!({"params": {"Half": 5}})), "nested instance 1: `Half` is worked out"),
            ("a material set by a number", holding(json!({"params": {"Finish": 5}})), "nested instance 1: `Finish` is a material"),
            ("a type the family lacks", holding(json!({"type": "Old"})), "nested instance 1: `Handle` has no type `Old`"),
            ("a family it doesn't hold", holding(json!({"family": "Knob"})), "nested instance 1: it places `Knob`"),
            (
                "dimensions that contradict each other",
                planned(&[(&["Left", "Right"], width.clone()), (&["Left", "Right"], lock.clone())], None),
                "type `A`: ",
            ),
            (
                "a lock with no value",
                planned(&[(&["Left", "Right"], json!({}))], Some("dimension 1 is locked but says no length")),
                "dimension 1 is locked but says no length",
            ),
            (
                "a label over two gaps",
                planned(&[(&["Left", "Middle", "Right"], width)], Some("dimension 1 is labelled or locked over more than one gap")),
                "dimension 1: ",
            ),
            (
                "a lock over two gaps",
                planned(&[(&["Left", "Middle", "Right"], lock)], Some("dimension 1 is labelled or locked over more than one gap")),
                "dimension 1 is labelled or locked",
            ),
            (
                "a dimension across two axes",
                planned(&[(&["Left", "Front"], json!({}))], Some("dimension 1 measures between planes along different axes")),
                "dimension 1: ",
            ),
            ("a dimension that names a plane twice", planned(&[(&["Left", "Left", "Right"], json!({}))], None), "dimension 1: "),
            ("a name with a space before it", spaced, "nested family 1: "),
        ];
        for (what, v, says) in rows {
            let f = family(v);
            assert_eq!(f.check_held(&any), Ok(()), "{what}");
            let faults = f.faults(&any);
            assert!(faults.len() == 1 && faults[0].contains(says), "{what}: {faults:?}");
            assert_eq!(f.check(&any), Err(faults[0].clone()), "{what}");
        }
        // A text of two lines is no fault: a new one may be so too.
        let mut lines = handle();
        lines["parameters"][3]["value"] = json!("one\ntwo");
        lines["types"]["Standard"] = json!({"Notes": "three\nfour"});
        let f = family(lines);
        assert_eq!((f.check_held(&any), f.faults(&any), f.check(&any)), (Ok(()), Vec::new(), Ok(())));
    }

    #[test]
    fn what_was_never_held_is_refused_as_it_was_saved_too() {
        let mut f = family(handle());
        f.forms[0].material = "Oak".into();
        assert!(f.check_held(&|_| false).is_err_and(|e| e.contains("`Oak`")));
        assert!(f.faults(&|_| false).is_empty());
        // In a family it holds, said with its name.
        let mut f = family(holding(json!({})));
        f.nested[0].family.parameters[1].formula = Some("Longth / 2".into());
        assert!(f.check_held(&any).is_err_and(|e| e.contains("nested family `Handle`") && e.contains("Longth")));
    }

    #[test]
    fn a_nested_parameter_that_cant_be_set_is_skipped() {
        let plain = family(holding(json!({})));
        let odd = family(holding(json!({"params": {"Gone": 5, "Half": 5, "Finish": 5}})));
        let pieces = |f: &Family| f.pieces(&f.values("A", &BTreeMap::new()).unwrap()).unwrap();
        assert_eq!(pieces(&odd), pieces(&plain));
        assert_eq!(pieces(&plain).len(), 1);
        // One of a family that isn't held draws nothing, and stops nothing.
        assert!(pieces(&family(holding(json!({"family": "Knob"})))).is_empty());
    }

    #[test]
    fn a_nested_yes_or_no_set_by_a_number_is_one_or_nought() {
        for (flag, top) in [(json!(2), 50.0), (json!("1000 - 600"), 50.0), (json!(-0.5), 50.0), (json!(0), 10.0)] {
            let mut v = holding(json!({"params": {"Flag": flag}}));
            let handle = &mut v["nested"][0]["family"];
            handle["parameters"][3] = json!({"name": "Flag", "kind": "yesno"});
            handle["forms"][0]["to"] = json!("10 + Flag * 40");
            let f = family(v);
            assert_eq!((f.check_held(&any), f.faults(&any)), (Ok(()), Vec::new()), "{flag}");
            let pieces = f.pieces(&f.values("A", &BTreeMap::new()).unwrap()).unwrap();
            assert!(pieces.len() == 1 && (pieces[0].top - top).abs() < 1e-6, "{flag}: {}", pieces[0].top);
        }
    }

    #[test]
    fn a_family_of_forty_types_and_thirty_parts_opens() {
        // A hundred little pyramids, 400 triangles.
        let mesh: Vec<Value> = (0..100)
            .flat_map(|i| {
                let x = f64::from(i) * 20.0;
                let [a, b, c, d] = [[x, 0.0, 0.0], [x + 10.0, 0.0, 0.0], [x, 10.0, 0.0], [x, 0.0, 10.0]];
                [json!([a, c, b]), json!([a, b, d]), json!([b, c, d]), json!([c, a, d])]
            })
            .collect();
        let types: serde_json::Map<String, Value> = (0..40).map(|i| (format!("T{i}"), json!({}))).collect();
        let parts: Vec<Value> = (0..30).map(|i| json!({"family": "Handle", "type": "Standard", "at": [0, i * 50]})).collect();
        let mut f = family(json!({
            "types": types,
            "nested": [{"name": "Handle", "family": {"shared": true, "types": {"Standard": {}}, "forms": [{"mesh": mesh}]}}],
            "nested_instances": parts
        }));
        assert_eq!((f.check_held(&any), f.faults(&any), f.check(&any)), (Ok(()), Vec::new(), Ok(())));
        // Its own copies count, a shared family's don't: 480,000 triangles are too many.
        f.nested[0].family.shared = false;
        assert!(f.check_held(&any).is_err_and(|e| e.contains("triangles together")));
    }

    #[test]
    fn a_family_of_the_old_limits_loads() {
        let parameters: Vec<Value> = (0..MAX_PARAMETERS)
            .map(|i| match i {
                0 => json!({"name": "P0", "value": 10}),
                1 => json!({"name": "P1", "kind": "text", "value": "a".repeat(MAX_WORDS)}),
                2 => json!({"name": "P2", "formula": format!("P0{}", " + 1".repeat(255))}),
                _ => json!({"name": format!("P{i}"), "value": i}),
            })
            .collect();
        let form = json!({"profile": [[0, 0], ["P0", 0], ["P0", 10], [0, 10]], "to": 10});
        let mut f = family(json!({"parameters": parameters, "types": {"A": {}}, "forms": vec![form; MAX_FORMS]}));
        assert_eq!((f.parameters.len(), f.forms.len()), (256, 8192));
        assert_eq!((f.check_held(&any), f.faults(&any)), (Ok(()), Vec::new()));
        f.forms.push(f.forms[0].clone());
        assert!(f.check_held(&any).is_err_and(|e| e.contains("more than 8192 forms")));
        f.forms.truncate(1);
        f.parameters.push(f.parameters[0].clone());
        assert!(f.check_held(&any).is_err_and(|e| e.contains("more than 256 parameters")));
    }

    #[test]
    fn a_family_of_the_old_limits_of_planes_symbols_and_nested_families_loads() {
        let guid = |i: usize| Guid::seeded(7, i as u64);
        // Its three datums are planes too.
        let planes: Vec<Value> = (0..MAX_PLANES - 3)
            .map(|i| json!({"guid": guid(i), "name": format!("P{i}"), "start": [i * 10, -1000, 0], "end": [i * 10, 1000, 0], "up": [0, 0, 1000]}))
            .collect();
        let refs: Vec<Value> = (0..MAX_DIM_REFS).map(|i| json!({"plane": guid(i)})).collect();
        let nested: Vec<Value> = (0..MAX_NESTED).map(|i| json!({"name": format!("N{i}"), "family": {"types": {"A": {}}}})).collect();
        let f = family(json!({
            "types": {"A": {}},
            "planes": planes,
            "dimensions": [{"refs": refs, "at": [0, -500, 0]}],
            "symbols": vec![json!({"line": [[0, 0], [10, 0]]}); MAX_SYMBOLS],
            "nested": nested
        }));
        assert_eq!((f.planes.len(), f.dimensions[0].refs.len(), f.symbols.len(), f.nested.len()), (512, 256, 8192, 256));
        assert_eq!((f.check_held(&any), f.faults(&any)), (Ok(()), Vec::new()));
        // One more of each is refused.
        let more = |change: &dyn Fn(&mut Family)| {
            let mut f = f.clone();
            change(&mut f);
            f.check_held(&any)
        };
        assert!(more(&|f| f.planes.push(f.planes[3].clone())).is_err_and(|e| e.contains("more than 512 planes")));
        assert!(more(&|f| f.symbols.push(f.symbols[0].clone())).is_err_and(|e| e.contains("more than 8192 symbols")));
        assert!(more(&|f| f.nested.push(f.nested[0].clone())).is_err_and(|e| e.contains("more than 256 families")));
        let another = f.planes[3 + MAX_DIM_REFS].guid;
        assert!(more(&|f| f.dimensions[0].refs.push(DimRef::Plane(another))).is_err_and(|e| e.starts_with("dimension 1: ")));
    }

    #[test]
    fn a_parameter_renamed_is_renamed_in_every_part_and_a_plane_of_its_name_is_not() {
        let mut v = planned(&[(&["Left", "Right"], json!({"label": "Width"}))], None);
        v["planes"][3]["place"] = json!("Width / 10");
        v["forms"][0]["to"] = json!("Width + ref(Width) + ref(Left)");
        let mut f = family(v);
        f.planes[4].name = "Width".into();
        f.rename_parameter("Width", "Span");
        assert_eq!(f.planes[6].place, Some(Expr::Formula("Span / 10".into())));
        assert_eq!(f.forms[0].to, Expr::Formula("Span + ref(Width) + ref(Left)".into()));
        assert_eq!(f.dimensions[0].label.as_deref(), Some("Span"));
        assert!(unknown_names(&f).is_empty(), "{:?}", unknown_names(&f));
        // A plane it hasn't is no name a formula may say.
        f.planes[4].name = "Middle".into();
        assert_eq!(unknown_names(&f).into_iter().map(|(_, _, n)| n).collect::<Vec<_>>(), ["ref(Width)"]);
    }
}
