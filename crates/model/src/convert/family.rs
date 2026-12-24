//! A family of ours as formats up to 33 held it, brought to the shape a family has today: its profiles, blends and sweeps
//! sketched on planes ([`FormLine`]), its references as planes of its own and its dimensions between them, its nested parts and the
//! families it holds, and what its measured voids cut. It is changed in its text, before anything is left out of it or read,
//! with the shape and the builder it had in [`before`](super::before) to work out what depends on its sizes. No solid of it
//! changes: a sweep whose sketch would build another one keeps its path in space ([`Path3d`](today::Path3d)).
//!
//! Every part gets a GUID, worked out from the family's own and from its place, so two copies converted apart agree. What can't
//! be kept is said.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde::Serialize;
use serde_json::{Map, Value, json};

use super::before::{family as before, shapes};
use super::seed_of;
use crate::family as today;
use crate::family::sketch::{FormCurve, FormLine};
use crate::family::{Expr, PlaneRef, RefPlane, Reference};
use crate::geom::P2;
use crate::geom::v3::{P3, add, cross, dot, mul, sub};
use crate::ids::Guid;
use crate::library::{Kind, stable_guid};
use crate::model::{Lock, MAX_COORD};

/// What a part is, in the number its GUID is worked out from: with its place in its list.
const FORM: u64 = 1;
const SYMBOL: u64 = 2;
const CONNECTOR: u64 = 3;
const PLANE: u64 = 4;
const DIMENSION: u64 = 5;
const INSTANCE: u64 = 6;
/// And which list of its form's a sketch line is in.
const SKETCH: u64 = 1;
const TOP: u64 = 2;
const PROFILE: u64 = 3;
const END: u64 = 4;

/// The keys of a form that today's hasn't, or says otherwise.
const OLD_KEYS: [&str; 17] = [
    "plane",
    "profile",
    "circle",
    "axis",
    "holes",
    "top",
    "arcs",
    "path",
    "section",
    "section_end",
    "section_holes",
    "section_end_holes",
    "show",
    "cuts",
    "at",
    "from",
    "to",
];

/// Family `f` in today's shape, where it is in ours of before; as it is where it isn't, so a second time changes nothing.
/// `seed` is what the GUIDs of its parts are worked out from. What it says: what of it was lost or can't hold.
pub fn from_ours(f: &mut Value, seed: u64) -> Vec<String> {
    let mut notes = Vec::new();
    if is_ours(f)
        && let Some(o) = f.as_object_mut()
    {
        converted(o, seed, &mut notes);
    }
    notes
}

/// Whether `f` is in our shape of before: today's always says its `planes`, and ours never had any of these keys.
fn is_ours(f: &Value) -> bool {
    let Some(o) = f.as_object() else { return false };
    let mut forms = o.get("forms").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_object);
    !["planes", "nested_instances", "lines"].iter().any(|k| o.contains_key(*k))
        && !forms.any(|x| ["host", "sketch", "visibility"].iter().any(|k| x.contains_key(*k)))
}

fn converted(o: &mut Map<String, Value>, seed: u64, notes: &mut Vec<String>) {
    // Its triangles are moved and never read, and the families it holds are converted each on its own.
    let meshes: Vec<Option<Value>> = list(o, "forms").iter_mut().map(|x| x.as_object_mut()?.remove("mesh")).collect();
    let embedded = o.remove("embedded");
    let (as_it_was, said) = (o.clone(), notes.len());
    let mut taken = BTreeSet::from(today::DATUMS);
    let kinds = [
        ("forms", FORM),
        ("symbols", SYMBOL),
        ("connectors", CONNECTOR),
        ("references", PLANE),
        ("dimensions", DIMENSION),
        ("nested", INSTANCE),
    ];
    for (key, kind) in kinds {
        given(list(o, key), kind, seed, &mut taken);
    }
    // A check that says `flexed` said by it what `edited` does.
    if let Some(Value::Object(checks)) = o.get_mut("check") {
        for c in checks.values_mut().filter_map(Value::as_object_mut) {
            if let Some(x) = c.remove("flexed") {
                c.entry("edited").or_insert(x);
            }
        }
    }
    let old = match read(Value::Object(o.clone()), notes) {
        Ok(old) => old,
        Err(e) => {
            // Its own reader stopped at it, and so will today's.
            *o = as_it_was;
            notes.truncate(said);
            for (x, m) in list(o, "forms").iter_mut().zip(meshes) {
                if let (Some(x), Some(m)) = (x.as_object_mut(), m) {
                    x.insert("mesh".into(), m);
                }
            }
            o.extend(embedded.map(|e| ("embedded".to_string(), e)));
            notes.push(format!("it can't be read, so it is left as it was: {e}"));
            return;
        }
    };
    let meshes: Vec<Option<Value>> = meshes.into_iter().map(|m| m.filter(|m| m.as_array().is_some_and(|m| !m.is_empty()))).collect();
    let embedded: BTreeMap<String, Value> = match embedded {
        Some(Value::Object(all)) => all.into_iter().collect(),
        _ => BTreeMap::new(),
    };

    planes(o, &old, &meshes, notes);
    instances(o, &old, &embedded, notes);
    let sizes = Sizes::of(&old);
    for (i, ((x, was), mesh)) in list(o, "forms").iter_mut().zip(&old.forms).zip(meshes).enumerate() {
        if let Some(x) = x.as_object_mut() {
            form(x, was, mesh, old.category.hosted(), &sizes, &mut |n: &str| notes.push(format!("form {}: {n}", i + 1)));
        }
    }
    if old.cuts_measured {
        measured(list(o, "forms"), &old);
    }
    for y in list(o, "symbols").iter_mut().filter_map(Value::as_object_mut) {
        if let Some(levels) = y.remove("show").filter(|s| !s.is_null()) {
            y.insert("visibility".into(), levels);
        }
    }
    for p in list(o, "parameters").iter_mut().filter_map(Value::as_object_mut) {
        let Some(under) = p.get("group").and_then(Value::as_str).map(today::Under::read) else { continue };
        match under {
            Some(under) => p.insert("group".into(), value(&under)),
            None => p.remove("group"),
        };
    }
    if let Some(source) = o.remove("source") {
        o.insert("provenance".into(), source);
    }
    // Off is the category's own default.
    if !old.cut_in_views {
        o.remove("cut_in_views");
    }

    let mut held = Vec::new();
    for (name, mut family) in embedded {
        let guid = stable_guid(seed, Some(&Kind::Family), &name);
        let said = from_ours(&mut family, seed_of(guid));
        notes.extend(said.into_iter().map(|n| format!("the nested family `{name}`: {n}")));
        held.push(json!({"guid": guid, "name": name, "family": family}));
    }
    if !held.is_empty() {
        o.insert("nested".into(), Value::Array(held));
    }
}

/// The list under `key`, none where there is none.
fn list<'a>(o: &'a mut Map<String, Value>, key: &str) -> &'a mut [Value] {
    match o.get_mut(key) {
        Some(Value::Array(a)) => a,
        _ => &mut [],
    }
}

fn value<T: Serialize>(x: &T) -> Value {
    serde_json::to_value(x).unwrap_or_default()
}

/// Each of `list` a GUID: its own, where it has one no other part has, else one of `seed`, what it is and its place.
fn given(list: &mut [Value], kind: u64, seed: u64, taken: &mut BTreeSet<Guid>) {
    for (i, x) in list.iter_mut().enumerate() {
        let Some(x) = x.as_object_mut() else { continue };
        let own = x.get("guid").and_then(Value::as_str).and_then(Guid::parse).filter(|g| g.pending().is_none());
        if own.is_none_or(|g| !taken.insert(g)) {
            let made = Guid::seeded(seed, (kind << 32) | i as u64);
            taken.insert(made);
            x.insert("guid".into(), value(&made));
        }
    }
}

/// `f` as our types of before read it, a key they don't know passed over: it stays in the text for today's reader to judge, but in
/// what is made anew, where it is said.
fn read(mut f: Value, notes: &mut Vec<String>) -> Result<before::Family, String> {
    if let Ok(old) = serde_json::from_value(f.clone()) {
        return Ok(old);
    }
    for key in crate::lenient::unknown::<before::Family>(&f) {
        let steps: Vec<&str> = key.split('/').skip(1).collect();
        if matches!(steps[..], ["references" | "dimensions" | "nested", ..] | ["forms", _, _, _, ..]) {
            notes.push(format!("`{}` isn't something it can hold, so it was left out", key.trim_start_matches('/')));
        }
        crate::lenient::remove(&mut f, &key);
    }
    serde_json::from_value(f).map_err(|e| e.to_string())
}

fn now(e: &before::Expr) -> Expr {
    match e {
        before::Expr::Number(x) => Expr::Number(*x),
        before::Expr::Formula(f) => Expr::Formula(f.clone()),
    }
}

fn pair(p: &[before::Expr; 2]) -> [Expr; 2] {
    [now(&p[0]), now(&p[1])]
}

// ---- Its planes and dimensions ----

/// Its references as planes of its own after the three datums, placed in the order they were, and its dimensions between them.
fn planes(o: &mut Map<String, Value>, old: &before::Family, meshes: &[Option<Value>], notes: &mut Vec<String>) {
    o.remove("references");
    let first = old.types.keys().next().map(String::as_str).unwrap_or_default();
    let values = old.values(first, &BTreeMap::new()).unwrap_or_default();
    let mut origins: [bool; 3] = [false; 3];
    let mut named = BTreeSet::new();
    let mut own = Vec::new();
    // Where each stands along its axis in the first type, if nothing moves it.
    let mut stands: Vec<(before::Axis, f64)> = Vec::new();
    for r in &old.references {
        let a = worth(&r.at, &values).unwrap_or(0.0);
        stands.push((r.axis, a));
        let (start, end, up) = match r.axis {
            before::Axis::X => ([a, -1000.0, 0.0], [a, 1000.0, 0.0], [0.0, 0.0, 1000.0]),
            before::Axis::Y => ([-1000.0, a, 0.0], [1000.0, a, 0.0], [0.0, 0.0, 1000.0]),
            before::Axis::Z => ([-1000.0, 0.0, a], [1000.0, 0.0, a], [0.0, 1000.0, 0.0]),
        };
        // The first at the origin in each direction takes it from the datum; a second one, and one that isn't at 0, only stay.
        let defines_origin = r.origin && r.at == before::Expr::Number(0.0) && !origins[r.axis.index()];
        origins[r.axis.index()] |= defines_origin;
        let word = r.is_reference.as_deref();
        let fixed = r.origin || word.is_some_and(|w| w.starts_with("host_"));
        let formula = matches!(r.at, before::Expr::Formula(_));
        let (reference, said) = reference(word, &mut named);
        own.push(RefPlane {
            id: r.id,
            guid: r.guid,
            name: r.name.clone(),
            start,
            end,
            up,
            reference,
            defines_origin,
            subcategory: None,
            level: false,
            pivot: None,
            place: (formula || (fixed && !defines_origin)).then(|| now(&r.at)),
            fixed,
            is_reference: if said { None } else { r.is_reference.clone() },
            turned: None,
        });
    }
    let mut all = today::datums();
    for (datum, axis) in all.iter_mut().zip([before::Axis::Z, before::Axis::Y, before::Axis::X]) {
        datum.defines_origin = !origins[axis.index()];
    }
    all.extend(own);
    o.insert("planes".into(), value(&all));
    if !old.references.is_empty() {
        o.insert("planes_in_order".into(), json!(true));
        if let Some(why) = unsolvable(old) {
            notes.push(format!("its planes stand where they are drawn, as they did: {why}"));
            o.insert("unsolved".into(), json!(why));
        }
    }
    let dimensions = dimensions(old, meshes, &stands, &values, notes);
    if dimensions.is_empty() {
        o.remove("dimensions");
    } else {
        o.insert("dimensions".into(), value(&dimensions));
    }
}

/// What a plane whose Is Reference was `word` is to its component, and whether that says all of the word. Each of Left through Top
/// is one plane's, the first's that said it (`named`).
fn reference(word: Option<&str>, named: &mut BTreeSet<Reference>) -> (Reference, bool) {
    let found = match word {
        None => return (Reference::Weak, true),
        Some("not") => Reference::NotAReference,
        Some("center_lr") => Reference::CenterLeftRight,
        Some("center_fb") => Reference::CenterFrontBack,
        Some(w) => match serde_json::from_value(json!(w)) {
            Ok(found) => found,
            Err(_) => return (Reference::NotAReference, false),
        },
    };
    if found.named() && !named.insert(found) { (Reference::Weak, false) } else { (found, true) }
}

/// Why its dimensions can't place its references whatever its values are, if they can't: then each stood where it was drawn. Two
/// that say different things are for each type to find.
fn unsolvable(old: &before::Family) -> Option<String> {
    let axis = |n: &String| old.references.iter().find(|r| r.name == *n).map(|r| r.axis);
    old.dimensions.iter().enumerate().filter(|(_, d)| d.kind == before::DimensionKind::Linear).find_map(|(i, d)| {
        let who = format!("dimension {}", i + 1);
        let axes: BTreeSet<Option<before::Axis>> = d.refs.iter().map(axis).collect();
        if axes.len() > 1 {
            return Some(format!("{who} measures between planes along different axes"));
        }
        if d.refs.len() < 2 || d.eq || (d.label.is_none() && !d.locked) {
            return None;
        }
        if d.label.is_none() && d.value.is_none() {
            return Some(format!("{who} is locked but says no length"));
        }
        (d.refs.len() != 2).then(|| format!("{who} is labelled or locked over more than one gap"))
    })
}

/// Its dimensions between its planes. Drawn clear of its forms, one beyond the other.
fn dimensions(
    old: &before::Family,
    meshes: &[Option<Value>],
    stands: &[(before::Axis, f64)],
    values: &Values,
    notes: &mut Vec<String>,
) -> Vec<today::FamilyDimension> {
    if old.dimensions.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let [lo, hi] = reach(old, meshes, stands, values);
    for (i, d) in old.dimensions.iter().enumerate() {
        let who = format!("dimension {}", i + 1);
        if d.kind != before::DimensionKind::Linear {
            let what = value(&d.kind);
            notes
                .push(format!("{who} was left out: it is {}, and only one between planes was ever read", what.as_str().unwrap_or("round")));
            continue;
        }
        if d.eq && (d.label.is_some() || d.locked) {
            notes.push(format!(
                "{who} keeps its planes equally far apart; its label or its lock, which held nothing beside that, was left out"
            ));
        }
        let found: Vec<(Guid, before::Axis)> =
            d.refs.iter().filter_map(|n| old.references.iter().find(|r| r.name == *n)).map(|r| (r.guid, r.axis)).collect();
        let along = found.first().map(|(_, a)| *a).unwrap_or_default();
        let label = d.label.clone().filter(|_| !d.eq);
        let lock = d.value.filter(|_| d.locked && !d.eq);
        let mut sense = d.sense.clone().map(|mut s| {
            s.truncate(d.refs.len().saturating_sub(1));
            s
        });
        // A lock is a length: one below zero is as far the other way. A labelled one's says nothing beside its label.
        if label.is_none() && lock.is_some_and(|x| x < 0.0) {
            let s = sense.get_or_insert_default();
            match s.first_mut() {
                Some(way) => *way = if *way < 0 { 1 } else { -1 },
                None => s.push(-1),
            }
        }
        let clear = 200.0 * (i + 1) as f64;
        let middle = |k: usize| (lo[k] + hi[k]) / 2.0;
        let (view, at) = match along {
            before::Axis::X => (today::DimView::Plan, [middle(0), lo[1] - clear, 0.0]),
            before::Axis::Y => (today::DimView::Plan, [lo[0] - clear, middle(1), 0.0]),
            before::Axis::Z => (today::DimView::Front, [lo[0] - clear, 0.0, middle(2)]),
        };
        out.push(today::FamilyDimension {
            id: d.id,
            guid: d.guid,
            view,
            refs: found.into_iter().map(|(g, _)| today::DimRef::Plane(g)).collect(),
            at: at.map(|x| x.clamp(-MAX_COORD, MAX_COORD)),
            label,
            locked: lock.map(|x| Lock { segment: 0, length: x.abs() }).into_iter().collect(),
            equal: d.eq,
            alignment: false,
            kind: today::DimKind::Aligned,
            sense: sense.filter(|s| !s.is_empty()),
        });
    }
    out
}

/// The box round its forms in its first type and round its planes: its least and its greatest corner.
fn reach(old: &before::Family, meshes: &[Option<Value>], stands: &[(before::Axis, f64)], values: &Values) -> [P3; 2] {
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    let mut on = |k: usize, x: f64| (lo[k], hi[k]) = (lo[k].min(x), hi[k].max(x));
    for (axis, x) in stands {
        on(axis.index(), *x);
    }
    let first = old.types.keys().next().map(String::as_str).unwrap_or_default();
    for s in old.shapes(first, values) {
        (0..3).for_each(|k| {
            on(k, s.min[k]);
            on(k, s.max[k]);
        });
    }
    let corners = meshes.iter().flatten().filter_map(Value::as_array).flatten().filter_map(Value::as_array).flatten();
    for p in corners.filter_map(Value::as_array) {
        for (k, x) in p.iter().take(3).enumerate() {
            if let Some(x) = x.as_f64() {
                on(k, x);
            }
        }
    }
    for k in 0..3 {
        if lo[k] > hi[k] {
            (lo[k], hi[k]) = (0.0, 0.0);
        }
    }
    [lo, hi]
}

// ---- Its nested parts ----

/// Its nested parts as instances on its Ref. Level. A material or a text one set by a number set nothing, and is taken out where
/// the family it is of is held here (`embedded`).
fn instances(o: &mut Map<String, Value>, old: &before::Family, embedded: &BTreeMap<String, Value>, notes: &mut Vec<String>) {
    o.remove("nested");
    let mut out = Vec::new();
    for (i, n) in old.nested.iter().enumerate() {
        let words: BTreeSet<&str> = embedded
            .get(&n.family)
            .and_then(|f| f.get("parameters"))
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|p| matches!(p.get("kind").and_then(Value::as_str), Some("material" | "text")))
            .filter_map(|p| p.get("name").and_then(Value::as_str))
            .collect();
        for k in n.params.keys().filter(|k| words.contains(k.as_str())) {
            notes.push(format!("nested part {}: it set `{k}`, a material or words, by a number, which did nothing: left out", i + 1));
        }
        let [x, y, z] = &n.at;
        out.push(today::NestedInstance {
            id: n.id,
            guid: n.guid,
            family: n.family.clone(),
            type_name: n.type_name.clone(),
            host: PlaneRef::Plane(today::REF_LEVEL),
            at: [now(x), now(y)],
            offset: now(z),
            angle: now(&n.rotation),
            visible: n.visible.as_ref().map(now),
            params: n.params.iter().filter(|(k, _)| !words.contains(k.as_str())).map(|(k, e)| (k.clone(), now(e))).collect(),
            visibility: n.show.map(visibility),
            types: n.types.clone(),
            type_in: n.type_in.clone(),
            mirrored: n.mirrored,
            axes: n.axes,
            scale: n.scale.as_ref().map(now),
        });
    }
    if !out.is_empty() {
        o.insert("nested_instances".into(), value(&out));
    }
}

fn visibility(s: before::Show) -> today::Visibility {
    today::Visibility {
        plan: s.plan,
        front_back: s.front,
        left_right: s.side,
        coarse: s.coarse,
        medium: s.medium,
        fine: s.fine,
        only_when_cut: false,
        plan_top: s.plan_top,
        plan_cut: s.plan_cut,
    }
}

// ---- Its forms ----

/// Form `x`, which was `was` with the triangles `mesh`, in today's shape: what it is drawn with on its host, and its keys by their
/// names today.
fn form(x: &mut Map<String, Value>, was: &before::Form, mesh: Option<Value>, hosted: bool, sizes: &Sizes, say: &mut dyn FnMut(&str)) {
    let mut gone: Map<String, Value> = OLD_KEYS.iter().filter_map(|k| x.remove_entry(*k)).collect();
    if let Some(cuts) = gone.remove("cuts").filter(|c| !c.is_null()) {
        x.insert("revit_cuts".into(), cuts);
    }
    if let Some(s) = was.show {
        x.insert("visibility".into(), value(&visibility(s)));
    }
    // Ours never cut the wall with a door's or a window's void, which today's does unless it says so.
    if was.void && hosted {
        x.insert("cuts".into(), json!("forms"));
    }
    let mut made = if let Some(mesh) = mesh {
        x.insert("mesh".into(), mesh);
        today::Form { from: now(&was.from), to: now(&was.to), ..today::Form::default() }
    } else if !was.path.is_empty() {
        match sizes.flat(was) {
            Some(flat) => flat,
            None => {
                let keys = ["path", "section", "section_end", "section_holes", "section_end_holes"];
                let mut path: Map<String, Value> = keys
                    .iter()
                    .filter_map(|k| gone.remove_entry(*k))
                    .filter(|(_, v)| v.as_array().is_some_and(|v| !v.is_empty()))
                    .collect();
                if !was.arcs.is_empty() {
                    path.insert("arcs".into(), value(&was.arcs));
                }
                x.insert("path3d".into(), Value::Object(path));
                today::Form::default()
            }
        }
    } else {
        drawn_on(was, say)
    };
    // A line is a part of its own, known by its form and its place in it.
    let seed = seed_of(was.guid);
    let (mut profile, mut end) = made.sweep.take().map(|s| (s.profile, s.end)).unwrap_or_default();
    for (lines, ring) in [(&mut made.sketch, SKETCH), (&mut made.top, TOP), (&mut profile, PROFILE), (&mut end, END)] {
        for (k, l) in lines.iter_mut().enumerate() {
            l.guid = Guid::seeded(seed, (ring << 32) | k as u64);
        }
    }
    x.insert("host".into(), value(&made.host));
    x.insert("from".into(), value(&made.from));
    x.insert("to".into(), value(&made.to));
    if !made.sketch.is_empty() {
        x.insert("sketch".into(), value(&made.sketch));
    }
    if !made.top.is_empty() {
        x.insert("top".into(), value(&made.top));
    }
    if !profile.is_empty() {
        x.insert("sweep".into(), value(&today::forms::Swept { profile, end }));
    }
    if let Some(at) = &made.at {
        x.insert("at".into(), value(at));
    }
    if let Some(pairing) = &made.pairing {
        x.insert("pairing".into(), value(pairing));
    }
}

/// An extrusion, a revolve or a blend, `was`, sketched on the datum its plane was.
fn drawn_on(was: &before::Form, say: &mut dyn FnMut(&str)) -> today::Form {
    use before::Ring;
    let front = was.plane == before::Plane::Xz;
    let host = PlaneRef::Plane(match was.plane {
        before::Plane::Xy => today::REF_LEVEL,
        before::Plane::Xz => today::CENTER_FRONT_BACK,
        before::Plane::Yz => today::CENTER_LEFT_RIGHT,
    });
    if was.arcs.iter().any(|b| b.centre.len() != 2) {
        say("an arc of it has no centre on its plane, so it is straight");
    }
    let arcs = |ring: Ring, hole: usize| -> Vec<(usize, Arc)> {
        let mut out = Vec::new();
        for b in was.arcs.iter().filter(|b| b.ring == ring && b.hole == hole) {
            let [x, y] = b.centre.as_slice() else { continue };
            let through = match b.through.as_slice() {
                [x, y] => Some([now(x), now(y)]),
                _ => None,
            };
            out.push((b.edge, Arc { centre: [now(x), now(y)], through, clockwise: b.clockwise }));
        }
        out
    };
    let ring = |corners: &[[before::Expr; 2]], arcs: Vec<(usize, Arc)>| looped(&corners.iter().map(pair).collect::<Vec<_>>(), &arcs);
    let mut sketch = match &was.circle {
        Some(c) => {
            let curve = FormCurve::Circle { centre: pair(&c.centre), radius: now(&c.radius) };
            vec![FormLine { id: 0, guid: Guid::default(), curve, axis: false }]
        }
        None => ring(&was.profile, arcs(Ring::Profile, 0)),
    };
    let (from, to) = (now(&was.from), now(&was.to));
    if !was.top.is_empty() {
        if !was.holes.is_empty() || was.axis.is_some() {
            say("it is a blend: the holes or the axis it also held, which did nothing, were left out");
        }
        // Its base stays its base: its ends don't change places as an extrusion's do.
        let (from, to) = if front { (from.negated(), to.negated()) } else { (from, to) };
        // Curve to curve where its ends have as many; else as far along the one as along the other.
        let by_curve = was.profile.len() == was.top.len() && was.top.len() >= 2;
        let pairing = (!by_curve).then_some(today::Pairing::ByLength);
        return today::Form { host, sketch, from, to, top: ring(&was.top, arcs(Ring::Top, 0)), pairing, ..today::Form::default() };
    }
    for (k, h) in was.holes.iter().enumerate() {
        sketch.extend(ring(h, arcs(Ring::Hole, k)));
    }
    if let Some([p, q]) = &was.axis {
        sketch.push(FormLine { axis: true, ..FormLine::line(pair(p), pair(q)) });
        let at = was.at.as_ref().map(|e| if front { now(e).negated() } else { now(e) });
        return today::Form { host, sketch, from, to, at, ..today::Form::default() };
    }
    // Center (Front/Back) looks along -y: what ran from `from` to `to` along y runs from -`to` to -`from`.
    let (from, to) = if front { (to.negated(), from.negated()) } else { (from, to) };
    today::Form { host, sketch, from, to, ..today::Form::default() }
}

/// What the voids of a family that measured them cut, as Revit said it: a void before a solid cuts it where it names it, one
/// after it where it names it not, does not.
fn measured(forms: &mut [Value], old: &before::Family) {
    let meet = |a: &[String], b: &[String]| a.is_empty() || b.is_empty() || a.iter().any(|t| b.contains(t));
    for (i, void) in old.forms.iter().enumerate().filter(|(_, f)| f.void) {
        let Some(cuts) = &void.cuts else { continue };
        let cuts: BTreeSet<&str> = cuts.iter().map(String::as_str).collect();
        for (k, solid) in
            old.forms.iter().enumerate().filter(|(_, f)| !f.void && f.snapshot == void.snapshot && meet(&f.types, &void.types))
        {
            let named = solid.source.as_deref().is_some_and(|s| cuts.contains(s));
            let key = match (named, i < k) {
                (true, true) => "cut_by",
                (false, false) => "uncut_by",
                _ => continue,
            };
            let to = forms.get_mut(k).and_then(Value::as_object_mut).map(|x| x.entry(key).or_insert_with(|| json!([])));
            if let Some(Value::Array(to)) = to {
                to.push(value(&void.guid));
            }
        }
    }
}

// ---- Lines and arcs ----

/// An arc of a ring, on its plane: about `centre`, or through a point between its ends.
struct Arc {
    centre: [Expr; 2],
    through: Option<[Expr; 2]>,
    clockwise: bool,
}

/// `corners` joined each to the next and the last to the first, the edges `arcs` names round.
fn looped(corners: &[[Expr; 2]], arcs: &[(usize, Arc)]) -> Vec<FormLine> {
    let next = |i: usize| &corners[(i + 1) % corners.len()];
    (0..corners.len()).map(|i| line(&corners[i], next(i), arcs.iter().find(|(e, _)| *e == i).map(|(_, a)| a))).collect()
}

fn line(a: &[Expr; 2], b: &[Expr; 2], arc: Option<&Arc>) -> FormLine {
    let mut line = FormLine::line(a.clone(), b.clone());
    if let Some(arc) = arc {
        line.curve = match turn(a, b, arc) {
            Some(t) => FormCurve::Line { start: a.clone(), end: b.clone(), turn: Some(Expr::Number(t)) },
            None => FormCurve::Arc {
                start: a.clone(),
                end: b.clone(),
                centre: Some(arc.centre.clone()),
                through: arc.through.clone(),
                clockwise: arc.clockwise,
            },
        };
    }
    line
}

/// How far an arc whose every number is a number turns, degrees counter-clockwise: none where one is a formula, as a turn can't
/// follow a width, where its ends are not as far from its centre, or where it is a whole turn or none.
fn turn(a: &[Expr; 2], b: &[Expr; 2], arc: &Arc) -> Option<f64> {
    let point = |p: &[Expr; 2]| match p {
        [Expr::Number(x), Expr::Number(y)] => Some(P2(*x, *y)),
        _ => None,
    };
    let (a, b, given) = (point(a)?, point(b)?, point(&arc.centre)?);
    let through = arc.through.as_ref().map(point);
    let centre = match through {
        Some(m) => before::circumcentre(a, m?, b).unwrap_or(given),
        None => given,
    };
    if (a.dist(centre) - b.dist(centre)).abs() > 1e-6 || a.dist(b) < 1e-6 {
        return None;
    }
    let angle = |p: P2| (p.1 - centre.1).atan2(p.0 - centre.0).to_degrees();
    let turn = (if arc.clockwise { angle(a) - angle(b) } else { angle(b) - angle(a) }).rem_euclid(360.0);
    (1e-6..=360.0 - 1e-6).contains(&turn).then_some(if arc.clockwise { -turn } else { turn })
}

// ---- Sweeps ----

/// What a family's formulas read, worked out.
type Values = BTreeMap<String, before::Val>;

fn worth(e: &before::Expr, values: &Values) -> Option<f64> {
    before::number(e, values, &mut HashMap::new()).ok()
}

fn point(p: &[before::Expr; 3], values: &Values) -> Option<P3> {
    Some([worth(&p[0], values)?, worth(&p[1], values)?, worth(&p[2], values)?])
}

fn unit(a: P3) -> Option<P3> {
    let l = dot(a, a).sqrt();
    (l > 1e-9 && l.is_finite()).then(|| mul(a, 1.0 / l))
}

/// Sizes no type of a family has, by what its lengths are times: near its own, all at once.
const ODD: [f64; 2] = [1.0371, 0.9293];
/// And far from them, all at once and each alone: a family that holds this one may give it any.
const FAR: [f64; 2] = [0.02, 20.0];

/// What the `i`th parameter, `x` in a type, is at a size `by` times the type's. A number and a yes or no are other only far away.
fn another(kind: before::Kind, x: f64, by: f64, i: usize) -> f64 {
    let far = FAR.contains(&by);
    match kind {
        before::Kind::Length => (if far && x.abs() < 1.0 { 1000.0 } else { x }) * by + 0.37 * (i + 1) as f64,
        before::Kind::YesNo if far => 1.0 - x,
        _ if far => {
            if by < 1.0 {
                0.0
            } else {
                x * by + 1.0
            }
        }
        _ => x,
    }
}

/// A family's sizes, which a sweep of it is built at both ways: every type's, and some no type has.
struct Sizes {
    /// Its parameters, types, references and dimensions alone.
    family: before::Family,
    /// What its formulas read in each of its types, where that works out.
    types: Vec<(String, Values)>,
    /// What a sweep of numbers alone reads: nothing.
    nothing: Values,
}

impl Sizes {
    fn of(old: &before::Family) -> Sizes {
        let family = before::Family {
            category: old.category,
            parameters: old.parameters.clone(),
            types: old.types.clone(),
            references: old.references.clone(),
            dimensions: old.dimensions.clone(),
            ..before::Family::default()
        };
        let sweeps = old.forms.iter().any(|f| !f.path.is_empty());
        let names = family.types.keys().filter(|_| sweeps);
        let types = names.filter_map(|t| Some((t.clone(), family.values(t, &BTreeMap::new()).ok()?))).collect();
        Sizes { family, types, nothing: Values::new() }
    }

    /// Sweep `was` as a path sketched on a plane and a profile square to it, where that builds the same solid at every size; none
    /// where it doesn't, where a component or its wall sizes it, and for a path no plane across an axis holds.
    fn flat(&self, was: &before::Form) -> Option<today::Form> {
        // Whether it is there, and what it is made of, is no part of its shape.
        let was = before::Form { visible: None, material: String::new(), ..was.clone() };
        let (types, others) = self.sizes(&was)?;
        let first = types.first()?;
        [2, 1, 0].into_iter().filter_map(|k| sketched(&was, k, first)).find(|made| same_at(&was, made, &types, others.as_deref()))
    }

    /// The sizes `was` is to be the same at: its types', and, where it follows what they set, some no type has. A sweep of numbers
    /// alone has one. None where a formula of it doesn't work out, and where it follows what each component says for itself, or its
    /// wall: today's builder refuses a profile too large for its path's bend and a leg of no length, which ours drew, and one
    /// refused form is a component that draws nothing.
    fn sizes(&self, was: &before::Form) -> Option<(Vec<&Values>, Option<Vec<Values>>)> {
        let mut todo = Vec::new();
        for e in was.exprs() {
            if let before::Expr::Formula(f) = e {
                todo.extend(before::names(f).ok()?);
            }
        }
        if todo.is_empty() && was.exprs().iter().all(|e| matches!(e, before::Expr::Number(_))) {
            return Some((vec![&self.nothing], None));
        }
        // What those are worked out from, down to what a person sets.
        let mut read: BTreeSet<String> = BTreeSet::new();
        while let Some(name) = todo.pop() {
            if !read.insert(name.clone()) {
                continue;
            }
            if name.starts_with("ref(") {
                todo.extend(self.family.dimensions.iter().filter_map(|d| d.label.clone()));
                for r in &self.family.references {
                    if let before::Expr::Formula(f) = &r.at {
                        todo.extend(before::names(f).unwrap_or_default());
                    }
                }
            } else if let Some(f) = self.family.parameters.iter().find(|p| p.name == name).and_then(|p| p.formula.as_ref()) {
                todo.extend(before::names(f).ok()?);
            }
        }
        let set: Vec<&before::Parameter> =
            self.family.parameters.iter().filter(|p| p.formula.is_none() && read.contains(&p.name)).collect();
        if set.iter().any(|p| p.instance) || (self.family.category.hosted() && read.contains(before::WALL)) {
            return None;
        }
        let of: Vec<&(String, Values)> = self.types.iter().filter(|(t, _)| was.of_type(t)).collect();
        let (first, now) = *of.first()?;
        let types: Vec<&Values> = of.into_iter().map(|(_, v)| v).collect();
        if set.is_empty() {
            return Some((types, None));
        }
        let mut family = self.family.clone();
        family.types.retain(|t, _| t == first);
        let own = family.types.get(first)?.clone();
        // All of them `by` times what they are in the first type, or the `only`th alone.
        let mut sized = |by: f64, only: Option<usize>| -> Option<Values> {
            let mut values = own.clone();
            for (i, p) in set.iter().enumerate().filter(|(i, _)| only.is_none_or(|k| k == *i)) {
                if let Some(before::Val::Number(x)) = now.get(&p.name) {
                    values.insert(p.name.clone(), json!(another(p.kind, *x, by, i)));
                }
            }
            family.types.insert(first.clone(), values);
            family.values(first, &BTreeMap::new()).ok()
        };
        let mut others: Vec<Values> = ODD.into_iter().filter_map(|by| sized(by, None)).collect();
        for by in FAR {
            others.extend(sized(by, None));
            others.extend((0..set.len()).filter_map(|i| sized(by, Some(i))));
        }
        Some((types, Some(others)))
    }
}

/// Whether `made` builds the solid `was` did, by today's builder and by its own: at each of `types`, and at those of `others` it
/// builds at, one at least.
fn same_at(was: &before::Form, made: &today::Form, types: &[&Values], others: Option<&[Values]>) -> bool {
    let numbers = was.exprs();
    let was = before::Family { forms: vec![was.clone()], ..before::Family::default() };
    let made = today::Family { forms: vec![made.clone()], ..today::Family::default() };
    // None where it didn't build itself.
    let built = |values: &Values| -> Option<bool> {
        let was = was.solid(0, values, &mut HashMap::new()).ok().flatten()?;
        let values: BTreeMap<String, today::Val> = values
            .iter()
            .map(|(k, v)| {
                let v = match v {
                    before::Val::Number(x) => today::Val::Number(*x),
                    before::Val::Text(t) => today::Val::Text(t.clone()),
                };
                (k.clone(), v)
            })
            .collect();
        let made = made.solid(0, &values, &mut HashMap::new()).ok().flatten();
        Some(made.is_some_and(|made| Measure::of(&was.tris).same(&Measure::of(&made.tris))))
    };
    // Its numbers are all its solid is made of, so sizes that give it the same ones are built once.
    let (mut formulas, mut tried) = (HashMap::new(), HashMap::new());
    let mut same = |values: &Values| -> Option<bool> {
        let at = numbers.iter().map(|e| before::number(e, values, &mut formulas).ok().map(f64::to_bits)).collect::<Option<Vec<u64>>>()?;
        *tried.entry(at).or_insert_with(|| built(values))
    };
    types.iter().all(|v| same(v) == Some(true))
        && others.is_none_or(|others| {
            let mut found = false;
            for v in others {
                match same(v) {
                    Some(false) => return false,
                    Some(true) => found = true,
                    None => {}
                }
            }
            found
        })
}

/// A profile's plane, square to a leg of its path: what a point of the profile is on it, x to the right looking along the leg and
/// y along the host's normal.
enum Across<'a> {
    /// The leg runs along an axis: each number is one of the point's less one of the leg's, or its negative. The family's axis the
    /// plane's x and its y are along, and which way each runs.
    Exact { leg: &'a [before::Expr; 3], x: (usize, f64), y: (usize, f64) },
    /// Everything is a number.
    Numbers { leg: P3, x: P3, y: P3 },
}

impl Across<'_> {
    fn put(&self, p: &[before::Expr; 3]) -> Option<[Expr; 2]> {
        match self {
            Across::Exact { leg, x, y } => {
                Some([*x, *y].map(|(k, way)| if way > 0.0 { less(&p[k], &leg[k]) } else { less(&leg[k], &p[k]) }))
            }
            Across::Numbers { leg, x, y } => {
                let p = sub(point(p, &Values::new())?, *leg);
                Some([Expr::Number(dot(p, *x)), Expr::Number(dot(p, *y))])
            }
        }
    }

    /// The loop `corners` of a profile, its edges that are `arcs` round; `normal`, the way its plane looks.
    fn ring(&self, corners: &[[before::Expr; 3]], arcs: &[&before::Bend], normal: P3) -> Option<Vec<FormLine>> {
        let points = corners.iter().map(|p| self.put(p)).collect::<Option<Vec<_>>>()?;
        let mut round = Vec::new();
        for b in arcs {
            let centre: &[before::Expr; 3] = b.centre.as_slice().try_into().ok()?;
            let side = dot(unit(b.normal.unwrap_or(UP))?, normal);
            if side.abs() < 0.5 {
                return None;
            }
            round.push((b.edge, Arc { centre: self.put(centre)?, through: None, clockwise: b.clockwise != (side < 0.0) }));
        }
        Some(looped(&points, &round))
    }
}

/// What an arc in space turns about where it doesn't say.
const UP: P3 = [0.0, 0.0, 1.0];

/// `a` less `b`: a number where both are, nothing where they are one, else a formula of the two.
fn less(a: &before::Expr, b: &before::Expr) -> Expr {
    use before::Expr::{Formula, Number};
    match (a, b) {
        (Number(x), Number(y)) => Expr::Number(x - y),
        _ if a == b => Expr::Number(0.0),
        (_, Number(0.0)) => now(a),
        (Number(0.0), Formula(_)) => now(b).negated(),
        (Formula(f), Number(y)) => Expr::Formula(format!("({f}) - ({y})")),
        (Number(x), Formula(g)) => Expr::Formula(format!("{x} - ({g})")),
        (Formula(f), Formula(g)) => Expr::Formula(format!("({f}) - ({g})")),
    }
}

/// Sweep `was` with its path sketched on the datum across axis `k` (x 0, y 1, z 2) and its profile square to it, its leg found at
/// `values`; none where its path isn't on a plane across that axis, or its profile's numbers are neither its own less the leg's
/// nor all numbers: worked out of formulas, they would stop following them.
fn sketched(was: &before::Form, k: usize, values: &Values) -> Option<today::Form> {
    use before::Ring;
    let arcs = |ring: Ring, hole: usize| -> Vec<&before::Bend> { was.arcs.iter().filter(|b| b.ring == ring && b.hole == hole).collect() };
    // The datum's own axes along the family's, and which way its normal looks.
    let (u, v, host, looks) = match k {
        0 => (1, 2, today::CENTER_LEFT_RIGHT, 1.0),
        1 => (0, 2, today::CENTER_FRONT_BACK, -1.0),
        _ => (0, 1, today::REF_LEVEL, 1.0),
    };
    let mut normal = [0.0; 3];
    normal[k] = looks;
    let height = &was.path.first()?[k];
    let edges = was.path.len().checked_sub(1).filter(|n| *n > 0)?;
    let bends = arcs(Ring::Path, 0);
    let blended = !was.section_end.is_empty();
    if was.path.iter().any(|p| p[k] != *height)
        || bends.iter().any(|b| b.edge >= edges)
        || !was.section_end_holes.is_empty()
        || (blended && (edges != 1 || !was.section_holes.is_empty()))
    {
        return None;
    }
    let bend = |i: usize| bends.iter().find(|b| b.edge == i);
    let mut sketch = Vec::with_capacity(edges);
    for i in 0..edges {
        let on = |p: &[before::Expr]| [now(&p[u]), now(&p[v])];
        let arc = match bend(i) {
            None => None,
            Some(b) => {
                let side = dot(unit(b.normal.unwrap_or(UP))?, normal);
                if side.abs() < 1.0 - 1e-9 || b.centre.len() != 3 {
                    return None;
                }
                Some(Arc { centre: on(&b.centre), through: None, clockwise: b.clockwise != (side < 0.0) })
            }
        };
        sketch.push(line(&on(&was.path[i]), &on(&was.path[i + 1]), arc.as_ref()));
    }

    let (path, edge_of) = drawn(&was.path, &bends, false, values)?;
    if path.windows(2).any(|w| dot(sub(w[1], w[0]), sub(w[1], w[0])) < 1e-12) {
        return None;
    }
    let leg = leg_of(&path, &drawn(&was.section, &arcs(Ring::Section, 0), true, values)?.0)?;
    // To the right of someone looking along a leg.
    let right = |leg: usize| -> Option<P3> {
        let d = unit(sub(path[leg + 1], path[leg]))?;
        let mut r = [0.0; 3];
        (r[u], r[v]) = (d[v], -d[u]);
        Some(r)
    };
    let x = right(leg)?;
    let (from, to) = (&was.path[edge_of[leg]], &was.path[edge_of[leg] + 1]);
    let straight = bend(edge_of[leg]).is_none();
    let (start, end) = if let Some(m) = [u, v].into_iter().find(|m| straight && from[*m] == to[*m]) {
        let across = || Across::Exact { leg: from, x: (m, x[m]), y: (k, looks) };
        (across(), across())
    } else if was.exprs().iter().all(|e| matches!(e, before::Expr::Number(_))) {
        let last = path.len() - 1;
        (Across::Numbers { leg: path[leg], x, y: normal }, Across::Numbers { leg: path[last], x: right(last - 1)?, y: normal })
    } else {
        return None;
    };
    // The way the profile's own plane looks: back along the leg.
    let mut profile = start.ring(&was.section, &arcs(Ring::Section, 0), cross(x, normal))?;
    for (h, hole) in was.section_holes.iter().enumerate() {
        profile.extend(start.ring(hole, &arcs(Ring::Section, h + 1), cross(x, normal))?);
    }
    let end =
        if blended { end.ring(&was.section_end, &arcs(Ring::SectionEnd, 0), cross(right(path.len() - 2)?, normal))? } else { Vec::new() };
    let at = if looks < 0.0 { now(height).negated() } else { now(height) };
    let made = today::Form {
        host: PlaneRef::Plane(host),
        sketch,
        sweep: Some(today::forms::Swept { profile, end }),
        at: (at != Expr::Number(0.0)).then_some(at),
        ..today::Form::default()
    };
    let long = made.exprs().into_iter().any(|e| matches!(e, Expr::Formula(f) if f.chars().count() > today::MAX_FORMULA));
    (!long).then_some(made)
}

/// `ring` as it was drawn in space, its edges that are `arcs` in chords (`closed`: its last corner joined to its first), and the
/// edge each of its points is on, going on from it.
fn drawn(ring: &[[before::Expr; 3]], arcs: &[&before::Bend], closed: bool, values: &Values) -> Option<(Vec<P3>, Vec<usize>)> {
    let corners = ring.iter().map(|p| point(p, values)).collect::<Option<Vec<_>>>()?;
    let (mut out, mut edges) = (Vec::new(), Vec::new());
    for (i, p) in corners.iter().enumerate() {
        out.push(*p);
        if (closed || i + 1 < corners.len())
            && let Some(b) = arcs.iter().find(|b| b.edge == i)
        {
            let centre = point(b.centre.as_slice().try_into().ok()?, values)?;
            out.extend(shapes::arc3(*p, corners[(i + 1) % corners.len()], centre, b.normal.unwrap_or(UP), b.clockwise));
        }
        edges.resize(out.len(), i);
    }
    Some((out, edges))
}

/// The leg of `path` the profile `section` is drawn square to, as [`shapes::along_holed`] finds it: of those its plane is square
/// to, the one nearest its middle; the first where it is square to none.
fn leg_of(path: &[P3], section: &[P3]) -> Option<usize> {
    let legs = path.windows(2).map(|w| Some((w[0], unit(sub(w[1], w[0]))?, sub(w[1], w[0])))).collect::<Option<Vec<_>>>()?;
    let centre = mul(section.iter().fold([0.0; 3], |a, p| add(a, *p)), 1.0 / section.len().max(1) as f64);
    let facing = unit((0..section.len()).map(|i| cross(section[i], section[(i + 1) % section.len()])).fold([0.0; 3], add));
    let nearest = facing.and_then(|facing| {
        legs.iter()
            .enumerate()
            .filter(|(_, (_, dir, _))| dot(facing, *dir).abs() > 0.95)
            .map(|(i, (from, dir, whole))| {
                let t = dot(sub(centre, *from), *dir).clamp(0.0, dot(*whole, *dir).max(0.0));
                let off = sub(sub(centre, *from), mul(*dir, t));
                (i, dot(off, off))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
    });
    Some(nearest.map_or(0, |(i, _)| i))
}

// ---- What a solid measures ----

/// What a solid of triangles comes to: enough to tell it from one moved, mirrored or turned over, which its volume and its box
/// alone don't.
#[derive(Clone, Copy, Debug)]
struct Measure {
    volume: f64,
    centroid: P3,
    lo: P3,
    hi: P3,
    /// Its second moments about its centroid: xx, yy, zz, xy, yz, zx.
    second: [f64; 6],
}

impl Measure {
    fn of(tris: &[[P3; 3]]) -> Measure {
        let (lo, hi) = tris.iter().flatten().fold(([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]), |(lo, hi), p| {
            (std::array::from_fn(|k| lo[k].min(p[k])), std::array::from_fn(|k| hi[k].max(p[k])))
        });
        const PAIRS: [(usize, usize); 6] = [(0, 0), (1, 1), (2, 2), (0, 1), (1, 2), (2, 0)];
        // From the middle of its box, where its numbers are smallest: each triangle and that point enclose a part of it.
        let middle = mul(add(lo, hi), 0.5);
        let (mut volume, mut first, mut second) = (0.0, [0.0; 3], [0.0; 6]);
        for t in tris {
            let [a, b, c] = t.map(|p| sub(p, middle));
            let part = dot(a, cross(b, c)) / 6.0;
            let sum = add(add(a, b), c);
            volume += part;
            first = add(first, mul(sum, part / 4.0));
            for (s, (i, j)) in second.iter_mut().zip(PAIRS) {
                *s += part / 20.0 * (a[i] * a[j] + b[i] * b[j] + c[i] * c[j] + sum[i] * sum[j]);
            }
        }
        let from_middle = if volume == 0.0 { [0.0; 3] } else { mul(first, 1.0 / volume) };
        for (s, (i, j)) in second.iter_mut().zip(PAIRS) {
            *s -= volume * from_middle[i] * from_middle[j];
        }
        Measure { volume, centroid: add(middle, from_middle), lo, hi, second }
    }

    /// Whether the two are one solid: their volumes to a millionth, their centroids and boxes to a hundredth of a millimetre, their
    /// second moments to a hundred-thousandth of the largest.
    fn same(&self, o: &Measure) -> bool {
        let near = |a: P3, b: P3| (0..3).all(|k| (a[k] - b[k]).abs() <= 0.01);
        let largest = self.second.iter().fold(0.0_f64, |m, x| m.max(x.abs()));
        (self.volume - o.volume).abs() <= 1e-6 * self.volume.abs()
            && near(self.centroid, o.centroid)
            && near(self.lo, o.lo)
            && near(self.hi, o.hi)
            && self.second.iter().zip(o.second).all(|(a, b)| (a - b).abs() <= 1e-5 * largest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEED: u64 = 0x5EED;

    /// Family `f` as our types of before read it and as today's read what it is converted to, that text, and what was said.
    fn both(f: &Value) -> (before::Family, today::Family, Value, Vec<String>) {
        let old = serde_json::from_value(f.clone()).unwrap();
        let mut made = f.clone();
        let said = from_ours(&mut made, SEED);
        let new: today::Family = serde_json::from_value(made.clone()).unwrap_or_else(|e| panic!("{e}: {made}"));
        new.check_held(&|_| true).unwrap();
        (old, new, made, said)
    }

    /// Fails unless type `t` of the two builds the same solids, `n` of them.
    fn same(old: &before::Family, new: &today::Family, t: &str, n: usize) {
        same_with(old, new, t, json!({}), n);
    }

    /// And of a component of it that says `own` for itself.
    fn same_with(old: &before::Family, new: &today::Family, t: &str, own: Value, n: usize) {
        let own: BTreeMap<String, Value> = serde_json::from_value(own).unwrap();
        let was = old.pieces(t, &old.values(t, &own).unwrap()).unwrap();
        let now = new.pieces(&new.values(t, &own).unwrap()).unwrap();
        assert_eq!((was.len(), now.len()), (n, n), "{t}");
        for (i, (a, b)) in was.iter().zip(&now).enumerate() {
            let (a, b) = (Measure::of(&a.tris), Measure::of(&b.tris));
            assert!(a.volume > 1.0 && a.same(&b), "solid {} of {t}: {a:?}, now {b:?}", i + 1);
        }
    }

    /// Type `Odd` of both, its values `set`: sizes no type of the family has.
    fn sized(old: &mut before::Family, new: &mut today::Family, set: Value) {
        let set: BTreeMap<String, Value> = serde_json::from_value(set).unwrap();
        old.types.insert("Odd".into(), set.clone());
        new.types.insert("Odd".into(), set);
    }

    fn length(name: &str, value: f64) -> Value {
        json!({"name": name, "kind": "length", "value": value})
    }

    /// A box between the references `Left` and `Right`, and those references' `at`.
    fn between(left: Value, right: Value, dimensions: Value) -> Value {
        json!({
            "category": "generic",
            "parameters": [length("Width", 300.0)],
            "types": {"A": {}, "B": {"Width": 500}},
            "references": [
                {"name": "Left", "axis": "x", "at": left},
                {"name": "Middle", "axis": "x", "at": 0, "origin": true},
                {"name": "Right", "axis": "x", "at": right},
            ],
            "dimensions": dimensions,
            "forms": [{"profile": [["ref(Left)", 0], ["ref(Right)", 0], ["ref(Right)", 100], ["ref(Left)", 160]], "to": 50}],
        })
    }

    #[test]
    fn a_solid_is_told_from_one_moved_mirrored_or_turned_over() {
        // A wedge with no two sides alike, turned out: from its caps and its sides.
        let wedge = |f: &dyn Fn(P3) -> P3, flip: bool| -> Measure {
            let (a, b) = ([[0.0, 0.0, 0.0], [30.0, 0.0, 0.0], [0.0, 10.0, 0.0]], [[0.0, 0.0, 7.0], [30.0, 0.0, 7.0], [0.0, 10.0, 7.0]]);
            let mut tris = vec![[a[0], a[2], a[1]], b];
            for i in 0..3 {
                let j = (i + 1) % 3;
                tris.extend([[a[i], a[j], b[j]], [a[i], b[j], b[i]]]);
            }
            Measure::of(&tris.into_iter().map(|t| t.map(f)).map(|[a, b, c]| if flip { [a, c, b] } else { [a, b, c] }).collect::<Vec<_>>())
        };
        let as_is = wedge(&|p| p, false);
        assert!((as_is.volume - 1050.0).abs() < 1e-9, "{as_is:?}");
        assert!((as_is.centroid[0] - 10.0).abs() < 1e-9 && (as_is.centroid[2] - 3.5).abs() < 1e-9, "{as_is:?}");
        // The second moment of a prism along its length is V h² / 12.
        assert!((as_is.second[2] - 1050.0 * 49.0 / 12.0).abs() < 1e-6, "{as_is:?}");
        assert!(as_is.same(&wedge(&|p| p, false)));
        assert!(!as_is.same(&wedge(&|p| add(p, [0.0, 0.02, 0.0]), false)));
        assert!(!as_is.same(&wedge(&|p| [30.0 - p[0], p[1], p[2]], true)));
        assert!(!as_is.same(&wedge(&|p| p, true)));
    }

    #[test]
    fn a_blend_across_the_front_keeps_its_base_and_top() {
        let wide = json!([[0, 0], [400, 0], [400, 300], [0, 260]]);
        let narrow = json!([[50, 20], [150, 20], [150, 90], [50, 60]]);
        for plane in ["xy", "xz", "yz"] {
            for (from, to) in [(30, 230), (230, 30)] {
                let f = json!({"types": {"A": {}}, "forms": [{"plane": plane, "profile": wide, "top": narrow, "from": from, "to": to}]});
                let (old, new, _, said) = both(&f);
                assert!(said.is_empty(), "{said:?}");
                same(&old, &new, "A", 1);
            }
        }
        // Its ends are negated and stay in their places; an extrusion's change them.
        let front = |top: Value| {
            let form = json!({"plane": "xz", "profile": wide, "top": top, "from": 30, "to": "D"});
            json!({"types": {"A": {}}, "parameters": [length("D", 230.0)], "forms": [form]})
        };
        let (old, new, made, _) = both(&front(narrow.clone()));
        assert_eq!((&made["forms"][0]["from"], &made["forms"][0]["to"]), (&json!(-30.0), &json!("-(D)")));
        assert_eq!(made["forms"][0].get("pairing"), None);
        same(&old, &new, "A", 1);
        let (old, new, made, _) = both(&front(json!([])));
        assert_eq!((&made["forms"][0]["from"], &made["forms"][0]["to"]), (&json!("-(D)"), &json!(-30.0)));
        same(&old, &new, "A", 1);
        // Ends of three and of four curves go on being joined along their lengths.
        let (old, new, made, _) = both(&front(json!([[50, 20], [150, 20], [150, 90]])));
        assert_eq!(made["forms"][0]["pairing"], "by_length");
        same(&old, &new, "A", 1);
    }

    #[test]
    fn a_plane_across_y_keeps_its_side() {
        let f = json!({
            "parameters": [length("Depth", 120.0)],
            "types": {"A": {}, "B": {"Depth": 210}},
            "references": [
                {"name": "Far", "axis": "y", "at": 300},
                {"name": "Farther", "axis": "y", "at": "Depth * 3"},
                {"name": "Up", "axis": "z", "at": 40},
            ],
            "forms": [{"plane": "xz", "profile": [[0, 0], [90, 0], [90, 60], [0, "ref(Up)"]], "from": "ref(Far)", "to": "ref(Farther)"}],
        });
        let (old, new, made, said) = both(&f);
        assert!(said.is_empty(), "{said:?}");
        let [far, farther, up] = &new.planes[3..] else { panic!("{:?}", new.planes) };
        assert_eq!((far.start, far.end, &far.place), ([-1000.0, 300.0, 0.0], [1000.0, 300.0, 0.0], &None));
        // Its place is along +y, though the plane looks along -y.
        assert_eq!((farther.start[1], &farther.place), (360.0, &Some(Expr::Formula("Depth * 3".into()))));
        assert_eq!(far.frame().z, [0.0, -1.0, 0.0]);
        assert_eq!((up.start[2], up.frame().z), (40.0, [0.0, 0.0, 1.0]));
        assert_eq!(made["planes_in_order"], true);
        same(&old, &new, "A", 1);
        same(&old, &new, "B", 1);
    }

    #[test]
    fn two_planes_at_the_origin_convert() {
        let mut f = between(json!(-150), json!(190), json!([{"refs": ["Third", "Right"], "label": "Width"}]));
        let more = [
            json!({"name": "Second", "axis": "x", "at": 0, "origin": true}),
            json!({"name": "Third", "axis": "x", "at": 25, "origin": true}),
        ];
        f["references"].as_array_mut().unwrap().extend(more);
        let (old, new, _, said) = both(&f);
        assert!(said.is_empty(), "{said:?}");
        let of = |name: &str| new.planes.iter().find(|p| p.name == name).unwrap();
        assert_eq!((of("Middle").defines_origin, &of("Middle").place), (true, &None));
        for (name, at) in [("Second", 0.0), ("Third", 25.0)] {
            let p = of(name);
            assert_eq!((p.defines_origin, p.fixed, &p.place), (false, true, &Some(Expr::Number(at))), "{name}");
        }
        assert!(!of("Center (Left/Right)").defines_origin && of("Center (Front/Back)").defines_origin && of("Ref. Level").defines_origin);
        new.check_held(&|_| true).unwrap();
        same(&old, &new, "A", 1);
        same(&old, &new, "B", 1);
    }

    #[test]
    fn a_planes_is_reference_is_kept_or_its_word_is() {
        let words = ["not", "center_lr", "left", "left", "host_exterior", "host_ext", "level"];
        let references: Vec<Value> =
            words.iter().enumerate().map(|(i, w)| json!({"name": format!("P{i}"), "axis": "x", "at": 10 * i, "is_reference": w})).collect();
        let f = json!({"types": {"A": {}}, "references": references, "forms": [{"profile": [[0, 0], [9, 0], [9, 9]], "to": 9}]});
        let (_, new, _, _) = both(&f);
        let want = [
            (Reference::NotAReference, false, None),
            (Reference::CenterLeftRight, false, None),
            (Reference::Left, false, None),
            (Reference::Weak, false, Some("left")),
            (Reference::HostExterior, true, None),
            (Reference::NotAReference, true, Some("host_ext")),
            (Reference::NotAReference, false, Some("level")),
        ];
        for (p, (reference, fixed, word)) in new.planes[3..].iter().zip(want) {
            assert_eq!((p.reference, p.fixed, p.is_reference.as_deref()), (reference, fixed, word), "{}", p.name);
        }
    }

    #[test]
    fn an_equal_dimension_with_a_lock_stands_as_before() {
        let dimensions = json!([
            {"refs": ["Left", "Right"], "label": "Width"},
            {"refs": ["Left", "Middle", "Right"], "eq": true, "locked": true, "value": 999},
        ]);
        let (old, new, _, said) = both(&between(json!(-10), json!(190), dimensions));
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].starts_with("dimension 2 keeps its planes equally far apart"), "{said:?}");
        let d = &new.dimensions[1];
        assert!(d.equal && d.locked.is_empty() && d.label.is_none(), "{d:?}");
        assert_eq!(new.unsolved, None);
        same(&old, &new, "A", 1);
        same(&old, &new, "B", 1);
    }

    #[test]
    fn a_lock_with_no_value_leaves_the_planes() {
        let dimensions = json!([{"refs": ["Left", "Right"], "label": "Width"}, {"refs": ["Middle", "Right"], "locked": true}]);
        let (old, new, _, said) = both(&between(json!(-140), json!("Width - 20"), dimensions));
        assert_eq!(new.unsolved.as_deref(), Some("dimension 2 is locked but says no length"));
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(new.dimensions[1].locked.is_empty());
        let right = new.planes.iter().find(|p| p.name == "Right").unwrap();
        assert_eq!(right.place, Some(Expr::Formula("Width - 20".into())));
        same(&old, &new, "A", 1);
        same(&old, &new, "B", 1);

        // The others that could never hold, and one that holds the other way round.
        let unsolved = |dimension: Value| {
            let mut f = between(json!(-140), json!(180), json!([dimension]));
            f["references"].as_array_mut().unwrap().push(json!({"name": "Front", "axis": "y", "at": -30}));
            let (old, new, _, _) = both(&f);
            same(&old, &new, "A", 1);
            new.unsolved.is_some()
        };
        assert!(unsolved(json!({"refs": ["Left", "Middle", "Right"], "label": "Width"})));
        assert!(unsolved(json!({"refs": ["Left", "Front"]})));
        assert!(!unsolved(json!({"refs": ["Left", "Middle", "Right"]})));
        assert!(!unsolved(json!({"refs": ["Right", "Left"], "locked": true, "value": -250})));
        let (_, new, _, _) = both(&between(json!(-140), json!(180), json!([{"refs": ["Right", "Left"], "locked": true, "value": -250}])));
        assert_eq!((new.dimensions[0].locked[0].length, &new.dimensions[0].sense), (250.0, &Some(vec![-1])));
    }

    #[test]
    fn a_plane_placed_by_where_another_is_leaves_them_all_where_they_stood() {
        // `Side` as `at` says, and a block from it to `Right`.
        let sided = |at: &str, dimensions: Value| {
            let mut f = between(json!(-140), json!(180), dimensions);
            f["references"].as_array_mut().unwrap().push(json!({"name": "Side", "axis": "x", "at": at}));
            let profile = json!([["ref(Side)", 0], ["ref(Right)", 0], ["ref(Right)", 90], ["ref(Side)", 90]]);
            f["forms"].as_array_mut().unwrap().push(json!({"profile": profile, "to": 70}));
            f
        };
        let where_they_are = |old: &before::Family, new: &today::Family, t: &str, wall: f64, places: [f64; 3]| {
            let (was, now) = (old.values_in(t, &BTreeMap::new(), wall).unwrap(), new.values_in(t, &BTreeMap::new(), wall).unwrap());
            for (name, at) in ["ref(Left)", "ref(Right)", "ref(Side)"].into_iter().zip(places) {
                assert!(matches!(was[name], before::Val::Number(x) if (x - at).abs() < 1e-9), "{t}, {wall}: {name}");
                assert!(matches!(now[name], today::Val::Number(x) if (x - at).abs() < 1e-9), "{t}, {wall}: {name}");
            }
            // Nor is it anything wrong with the family, or with a value given it.
            assert!(new.placed_planes(&now).is_ok(), "{t}, {wall}");
        };
        let width = json!([{"refs": ["Left", "Right"], "label": "Width"}]);
        // In every type, and with no dimension that would place one.
        for dimensions in [width.clone(), json!([])] {
            let (mut old, mut new, _, said) = both(&sided("ref(Left) + 40", dimensions));
            assert_eq!((&new.unsolved, said.len()), (&None, 0), "{said:?}");
            sized(&mut old, &mut new, json!({"Width": 777}));
            for t in ["A", "B", "Odd"] {
                where_they_are(&old, &new, t, 200.0, [-140.0, 180.0, -100.0]);
                same(&old, &new, t, 2);
            }
        }
        // In one type alone: the others' are placed.
        let mut f = sided("if(Width > 1000, ref(Left) + 40, 25)", width.clone());
        f["types"]["Big"] = json!({"Width": 1200});
        let (old, new, _, said) = both(&f);
        assert_eq!((&new.unsolved, said.len()), (&None, 0), "{said:?}");
        for (t, places) in [("A", [-120.0, 180.0, 25.0]), ("B", [-320.0, 180.0, 25.0]), ("Big", [-140.0, 180.0, -100.0])] {
            where_they_are(&old, &new, t, 200.0, places);
            same(&old, &new, t, 2);
        }
        // In walls of one side of a thickness.
        for (at, thin, thick) in [
            ("if(Wall Thickness > 250, ref(Left) + 40, 25)", [-120.0, 180.0, 25.0], [-140.0, 180.0, -100.0]),
            ("if(Wall Thickness < 250, ref(Left) + 40, 25)", [-140.0, 180.0, -100.0], [-120.0, 180.0, 25.0]),
        ] {
            let mut f = sided(at, width.clone());
            f["category"] = json!("window");
            f["parameters"].as_array_mut().unwrap().push(length("Height", 900.0));
            let (old, new, _, _) = both(&f);
            assert_eq!(new.unsolved, None, "{at}");
            where_they_are(&old, &new, "A", 200.0, thin);
            where_they_are(&old, &new, "A", 300.0, thick);
        }
    }

    /// A cube, a void before it that names it and one that doesn't, and one after it that doesn't and one that does.
    fn cut() -> Value {
        let block =
            |x: i32, source: &str| json!({"profile": [[x, 0], [x + 100, 0], [x + 100, 100], [x, 100]], "to": 100, "source": source});
        let void = |x: i32, y: i32, cuts: Value| json!({"profile": [[x, y], [x + 20, y], [x + 20, y + 30], [x, y + 30]], "from": -10, "to": 60, "void": true, "cuts": cuts});
        json!({
            "types": {"A": {}},
            "cuts_measured": true,
            "forms": [void(10, 10, json!(["one"])), void(10, 60, json!(["other"])), block(0, "one"), void(60, 10, json!([])), void(60, 60, json!(["one"]))],
        })
    }

    #[test]
    fn measured_cuts_become_cut_by_and_uncut_by() {
        let (old, new, made, said) = both(&cut());
        assert!(said.is_empty(), "{said:?}");
        let [names, not, solid, after_not, after] = new.forms.as_slice() else { panic!("{}", new.forms.len()) };
        assert_eq!((&solid.cut_by, &solid.uncut_by), (&vec![names.guid], &vec![after_not.guid]));
        assert!(!solid.cut_by.contains(&not.guid) && !solid.uncut_by.contains(&after.guid));
        assert_eq!(made["forms"][0]["revit_cuts"], json!(["one"]));
        assert_eq!(made["forms"][0].get("cuts"), None);
        same(&old, &new, "A", 1);

        // Not measured, the lists say nothing: a void cuts what is before it. Nor do voids and solids of no common type.
        let mut f = cut();
        f["cuts_measured"] = json!(false);
        let (old, new, _, _) = both(&f);
        assert!(new.forms.iter().all(|f| f.cut_by.is_empty() && f.uncut_by.is_empty()));
        same(&old, &new, "A", 1);
        let mut f = cut();
        f["types"] = json!({"A": {}, "B": {}});
        f["forms"][0]["types"] = json!(["B"]);
        f["forms"][2]["types"] = json!(["A"]);
        let (old, new, _, _) = both(&f);
        assert!(new.forms[2].cut_by.is_empty());
        same(&old, &new, "A", 1);
    }

    #[test]
    fn measured_cuts_inside_an_embedded_family_convert() {
        let f = json!({
            "types": {"A": {}},
            "embedded": {"Block": cut()},
            "nested": [{"family": "Block", "type": "A", "at": [500, 40, 25], "rotation": 30, "mirrored": true}],
        });
        let (old, new, _, said) = both(&f);
        assert!(said.is_empty(), "{said:?}");
        let inner = &new.nested[0].family;
        assert_eq!(inner.forms[2].cut_by, [inner.forms[0].guid]);
        assert_eq!(inner.forms[2].uncut_by, [inner.forms[3].guid]);
        same(&old, &new, "A", 1);
    }

    /// A door with parts of every kind, none of them with a GUID, the family it holds the same.
    fn everything() -> Value {
        let square = json!([[0, 0], [90, 0], [90, 60], [0, 40]]);
        let small = json!([[20, 10], [40, 10], [40, 30], [20, 30]]);
        let forms = json!([
            {"profile": square, "holes": [small], "to": 20, "show": {"front": false, "plan_top": false}},
            {"circle": {"centre": [0, 0], "radius": 30}, "from": 30, "to": 40},
            {"plane": "xz", "profile": [[10, 50], [40, 50], [40, 80]], "axis": [[0, 0], [0, 1]], "to": 270, "at": 15},
            {"profile": square, "top": small, "from": 100, "to": 140},
            {"path": [[0, 0, 200], [100, 0, 200], [100, 80, 200]], "section": [[0, -5, 200], [0, 9, 200], [0, 5, 212]]},
            {"path": [[0, 0, 300], [100, 0, 300]], "section": [[0, -5, 300], [0, 9, 300], [0, 5, 312]], "section_end": [[100, -3, 300], [100, 4, 300], [100, 2, 306]]},
            {"path": [[0, 0, 400], [60, 70, 500]], "section": [[0, -5, 400], [0, 9, 400], [0, 5, 412]]},
            {"profile": [[50, 10], [60, 10], [60, 30], [50, 30]], "from": -5, "to": 25, "void": true},
        ]);
        let parts = json!({
            "category": "generic",
            "parameters": [length("Width", 90.0), {"name": "Finish", "kind": "material", "value": ""}, {"name": "Tall", "kind": "length", "value": 60, "group": " "}],
            "types": {"A": {}},
            "identity": {"A": {"type_mark": "T1"}},
            "source": {"app": "Revit 2025"},
            "references": [{"name": "Left", "axis": "x", "at": 0, "origin": true}, {"name": "Right", "axis": "x", "at": 90}],
            "dimensions": [{"refs": ["Left", "Right"], "label": "Width"}, {"refs": ["Left", "Right"]}],
            "connectors": [{"kind": "data", "at": [0, 0, 0]}],
            "symbols": [{"line": [[0, 0], ["Width", 0]], "show": {"coarse": true, "medium": false}}, {"dot": {"centre": [0, 0], "radius": 5}}],
            "forms": forms,
        });
        let mut door = parts.clone();
        door["category"] = json!("door");
        door["parameters"].as_array_mut().unwrap().push(length("Height", 200.0));
        door["embedded"] = json!({"Handle": parts, "Rose": {"types": {"A": {}}, "embedded": {"Handle": parts}, "nested": [{"family": "Handle", "type": "A"}]}});
        door["nested"] = json!([
            {"family": "Handle", "type": "A", "at": ["Width", 0, 90], "params": {"Width": "Width / 2", "Finish": 3}, "show": {"side": false}},
            {"family": "Rose", "type": "A"},
            {"family": "Elsewhere", "type": "Big", "params": {"Finish": 3}},
        ]);
        door
    }

    #[test]
    fn no_two_parts_of_a_converted_family_share_a_guid() {
        fn guids(v: &Value, out: &mut Vec<String>) {
            match v {
                Value::Object(o) => o.iter().for_each(|(k, v)| match v {
                    Value::String(g) if k == "guid" => out.push(g.clone()),
                    v => guids(v, out),
                }),
                Value::Array(a) => a.iter().for_each(|v| guids(v, out)),
                _ => {}
            }
        }
        fn parts(f: &today::Family) -> usize {
            let lines: usize = f.forms.iter().map(|x| x.all_lines().count()).sum();
            let own = f.planes.len() - 3 + f.forms.len() + f.symbols.len() + f.connectors.len() + f.dimensions.len();
            own + lines + f.nested.len() + f.nested_instances.len() + f.nested.iter().map(|n| parts(&n.family)).sum::<usize>()
        }
        let (_, new, made, _) = both(&everything());
        let mut all = Vec::new();
        guids(&made, &mut all);
        let datums: Vec<String> = today::DATUMS.iter().map(Guid::to_string).collect();
        all.retain(|g| !datums.contains(g));
        assert_eq!(all.len(), parts(&new), "every part has one");
        assert_eq!(all.iter().collect::<BTreeSet<_>>().len(), all.len(), "and none another's");
        // Two copies converted apart agree; one of another family has others.
        assert_eq!(both(&everything()).2, made);
        let mut other = everything();
        from_ours(&mut other, SEED + 1);
        assert_ne!(other["forms"][0]["guid"], made["forms"][0]["guid"]);
        // A part that has one keeps it, and of two that have one the first does.
        let own = Guid::seeded(1, 1);
        let mut f = everything();
        f["forms"][3]["guid"] = json!(own);
        f["symbols"][0]["guid"] = json!(own);
        let (_, new, _, _) = both(&f);
        assert_eq!(new.forms[3].guid, own);
        assert_ne!(new.symbols[0].guid, own);
    }

    #[test]
    fn converting_a_family_twice_changes_nothing() {
        for f in [
            everything(),
            cut(),
            json!({"types": {"A": {}}}),
            json!({"types": {"A": {}}, "forms": [{"circle": {"centre": [0, 0], "radius": 9}, "to": 9}]}),
        ] {
            let mut once = f;
            from_ours(&mut once, SEED);
            let mut twice = once.clone();
            assert_eq!(from_ours(&mut twice, SEED + 1), Vec::<String>::new());
            assert_eq!(twice, once);
        }
        // What isn't a family of ours is left alone.
        for v in [
            json!(null),
            json!([1]),
            json!({"planes": [], "forms": [{"profile": [[0, 0]]}]}),
            json!({"forms": [{"host": {}, "plane": "xz"}]}),
        ] {
            let mut same = v.clone();
            assert_eq!(from_ours(&mut same, SEED), Vec::<String>::new());
            assert_eq!(same, v);
        }
    }

    #[test]
    fn every_kind_of_part_goes_by_its_name_today() {
        let (old, new, made, said) = both(&everything());
        same(&old, &new, "A", old.pieces("A", &old.values("A", &BTreeMap::new()).unwrap()).unwrap().len());
        assert_eq!(new.provenance.as_ref().and_then(|p| p.app.as_deref()), Some("Revit 2025"));
        assert_eq!(new.parameters[2].group, None);
        assert_eq!(made["forms"][0]["visibility"], json!({"front_back": false, "plan_top": false}));
        assert_eq!(made["symbols"][0]["visibility"], json!({"coarse": true, "medium": false}));
        // A door's void leaves the wall its opening; another family's says nothing.
        assert_eq!(new.forms[7].cuts, Some(today::Cuts::Forms));
        assert_eq!(new.nested[0].family.forms[7].cuts, None);
        assert_eq!(made["forms"][2]["at"], json!(-15.0));
        // A number is no material, and it is said for the family that is known here.
        assert_eq!(new.nested_instances[0].params.keys().collect::<Vec<_>>(), ["Width"]);
        assert_eq!(new.nested_instances[2].params.keys().collect::<Vec<_>>(), ["Finish"]);
        assert_eq!(said.iter().filter(|n| n.contains("`Finish`")).count(), 1, "{said:?}");
        // The sweeps: a path on a plane is a sketch, one across space is not.
        use today::forms::FormKind;
        let kinds: Vec<FormKind> = new.forms[4..7].iter().map(today::Form::kind).collect();
        assert_eq!(kinds, [FormKind::Sweep, FormKind::SweptBlend, FormKind::Sweep3d]);

        let mut f = json!({"types": {"A": {}}, "check": {"A": {"matched": false, "flexed": true}}, "cut_in_views": false, "later": 1});
        assert!(from_ours(&mut f, SEED).is_empty());
        assert_eq!(f["check"]["A"], json!({"matched": false, "edited": true}));
        assert_eq!(f.get("cut_in_views"), None);
        assert_eq!(f["later"], 1, "a key nobody knows is for the reader to leave out and say");
    }

    #[test]
    fn an_arched_head_follows_its_width_after_conversion() {
        let mut f = json!({
            "parameters": [length("Width", 1000.0), length("Height", 1300.0)],
            "types": {"Narrow": {}, "Wide": {"Width": 1600}},
            "forms": [{
                "plane": "xz", "to": 70,
                "profile": [["-Width / 2", 0], ["Width / 2", 0], ["Width / 2", "Height - 200"], ["-Width / 2", "Height - 200"]],
                "arcs": [{"edge": 2, "centre": [0, "Height - 825"], "through": [0, "Height"]}],
            }],
        });
        let (mut old, mut new, made, _) = both(&f);
        let head = &made["forms"][0]["sketch"][2];
        assert_eq!((&head["through"], &head["centre"], head.get("turn")), (&json!([0.0, "Height"]), &json!([0.0, "Height - 825"]), None));
        sized(&mut old, &mut new, json!({"Width": 1234, "Height": 1410}));
        for t in ["Narrow", "Wide", "Odd"] {
            same(&old, &new, t, 1);
        }
        // Of numbers alone it is an arc with a turn, either way round.
        for clockwise in [false, true] {
            f["types"] = json!({"A": {}});
            f["forms"] = json!([{
                "profile": [[0, 0], [200, 0], [200, 120], [0, 160]], "to": 60,
                "arcs": [{"edge": 1, "centre": [if clockwise { 220 } else { 180 }, 60], "clockwise": clockwise}],
            }]);
            let (old, new, made, _) = both(&f);
            let turn = made["forms"][0]["sketch"][1]["turn"].as_f64().unwrap();
            assert_eq!(turn < 0.0, clockwise, "{turn}");
            same(&old, &new, "A", 1);
        }
    }

    #[test]
    fn a_sweep_on_a_plane_is_sketched_and_follows_its_width() {
        // An L of a path on each plane, off the datum, and a lopsided profile on its first leg and on its second.
        let turned = |k: usize, p: [Value; 3]| -> Value {
            let [along, across, up] = p;
            match k {
                0 => json!([up, along, across]),
                1 => json!([along, up, across]),
                _ => json!([along, across, up]),
            }
        };
        let profile = [(-10, 0), (30, 0), (30, 8), (6, 20), (-10, 20)];
        for k in 0..3 {
            let path = json!([
                turned(k, [json!(0), json!("Drop"), json!(50)]),
                turned(k, [json!("Width"), json!("Drop"), json!(50)]),
                turned(k, [json!("Width"), json!("Drop + 250"), json!(50)]),
            ]);
            let first: Vec<Value> =
                profile.iter().map(|(a, b)| turned(k, [json!(0), json!(format!("Drop + {a}")), json!(50 + b)])).collect();
            let second: Vec<Value> =
                profile.iter().map(|(a, b)| turned(k, [json!(format!("Width + {a}")), json!("Drop + 250"), json!(50 + b)])).collect();
            for (leg, section) in [first, second].into_iter().enumerate() {
                let f = json!({
                    "parameters": [length("Width", 3000.0), length("Drop", 40.0)],
                    "types": {"A": {}},
                    "forms": [{"path": path, "section": section}],
                });
                let (mut old, mut new, made, _) = both(&f);
                assert_eq!(new.forms[0].kind(), today::forms::FormKind::Sweep, "across {k}, leg {leg}: {made}");
                assert_eq!(new.forms[0].at, Some(Expr::Number(if k == 1 { -50.0 } else { 50.0 })));
                sized(&mut old, &mut new, json!({"Width": 411}));
                same(&old, &new, "A", 1);
                same(&old, &new, "Odd", 1);
            }
        }
        // A leg askew that follows a formula stays as it was, in space, rather than turn into numbers.
        let askew = json!([["0", 0, 50], ["Width", "Width / 2", 50]]);
        let f = json!({
            "parameters": [length("Width", 300.0)],
            "types": {"A": {}},
            "forms": [{"path": askew, "section": [[0, -10, 50], [0, 30, 50], [0, 6, 70]], "arcs": []}],
        });
        let (mut old, mut new, made, _) = both(&f);
        assert_eq!(made["forms"][0]["path3d"]["path"], askew);
        assert_eq!(made["forms"][0]["path3d"].get("arcs"), None);
        sized(&mut old, &mut new, json!({"Width": 411}));
        same(&old, &new, "A", 1);
        same(&old, &new, "Odd", 1);
    }

    #[test]
    fn a_sweep_that_could_be_given_a_bend_too_tight_stays_in_space() {
        use today::forms::FormKind;
        // 30 mm of its profile lie inside its bend, on a leg `along` long.
        let bent = |along: Value, parameters: Value| {
            json!({
                "parameters": parameters,
                "types": {"A": {}},
                "forms": [{"path": [[0, 0, 50], [along, 0, 50], [along, 250, 50]], "section": [[0, -30, 50], [0, 30, 50], [0, 6, 70]]}],
            })
        };
        // A component says its own length: one shorter than the bend needs is drawn as it was.
        let (old, new, _, _) = both(&bent(json!("Depth"), json!([{"name": "Depth", "kind": "length", "value": 300, "instance": true}])));
        assert_eq!(new.forms[0].kind(), FormKind::Sweep3d);
        for depth in [300, 25] {
            same_with(&old, &new, "A", json!({"Depth": depth}), 1);
        }
        // A type's length and its yes or no, which a family that holds it may set.
        let long = json!([{"name": "Long", "kind": "yesno", "value": true}]);
        for (f, set) in [
            (bent(json!("Depth"), json!([length("Depth", 300.0)])), json!({"Depth": 25})),
            (bent(json!("if(Long, 300, 20)"), long), json!({"Long": false})),
        ] {
            let (mut old, mut new, made, _) = both(&f);
            assert_eq!(new.forms[0].kind(), FormKind::Sweep3d, "{made}");
            sized(&mut old, &mut new, set);
            same(&old, &new, "A", 1);
            same(&old, &new, "Odd", 1);
        }
        // A straight one has no bend to be too tight.
        let rail = json!({
            "parameters": [length("Depth", 300.0)],
            "types": {"A": {}},
            "forms": [{"path": [[0, 0, 50], ["Depth", 0, 50]], "section": [[0, -30, 50], [0, 30, 50], [0, 6, 70]]}],
        });
        let (mut old, mut new, made, _) = both(&rail);
        assert_eq!(new.forms[0].kind(), FormKind::Sweep, "{made}");
        sized(&mut old, &mut new, json!({"Depth": 25}));
        same(&old, &new, "Odd", 1);
        // In a wall of any thickness, a sweep that follows it stays in space.
        let mut door = bent(json!(before::WALL), json!([]));
        door["category"] = json!("door");
        let mut made = door;
        from_ours(&mut made, SEED);
        assert_eq!(made["forms"][0]["path3d"]["path"][1][0], json!(before::WALL));
    }

    #[test]
    fn a_family_that_cant_be_read_is_left_as_it_was() {
        let f = json!({
            "types": {"A": {}},
            "check": {"A": {"matched": false, "flexed": true}},
            "references": [{"name": "Left", "axis": "x", "at": 0, "odd": 1}],
            "forms": [{"profile": "none", "to": 9}, {"mesh": [[[0, 0, 0], [9, 0, 0], [0, 9, 0]]]}, {"mesh": []}],
            "embedded": {"Block": cut()},
        });
        let mut made = f.clone();
        let said = from_ours(&mut made, SEED);
        assert_eq!(made, f);
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].starts_with("it can't be read"), "{said:?}");
    }

    #[test]
    fn a_key_an_arc_cant_hold_is_said_and_left_out_in_space_too() {
        let mut f = json!({
            "types": {"A": {}},
            "forms": [{
                "path": [[0, 0, 400], [60, 70, 500]],
                "section": [[0, -5, 400], [0, 9, 400], [0, 5, 412]],
                "arcs": [{"ring": "section", "edge": 0, "centre": [0, 2, 400], "odd": 1}],
            }],
        });
        let said = from_ours(&mut f, SEED);
        assert_eq!(said, ["`forms/0/arcs/0/odd` isn't something it can hold, so it was left out"]);
        assert_eq!(f["forms"][0]["path3d"]["arcs"], json!([{"ring": "section", "edge": 0, "centre": [0.0, 2.0, 400.0]}]));
    }
}
