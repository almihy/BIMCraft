//! Families, solid by solid (`families.json`): what each type of every family builds and draws, measured so that a solid
//! mirrored, turned over, turned inside out or moved is another one, which its volume and its box alone don't say.
//!
//! The families are those of `scenes/families.scene`, the engine's own library and `assets/door.json`; `families-odd.scene` holds
//! those today's engine opens and the check that comes with upstream's would refuse. The record is compared with the same families
//! come by four ways: from the project saved (`saved/today-families.bimcraft.gz`), from its entries, from the family files
//! (`families/*.json`, as `family {path}` reads them), and from the scene's commands run now.
//!
//! What the engine is asked is all in [`shown`] and [`setting`]; the rest is arithmetic of this file's own.
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use bimcraft_core::engine::Session;
use bimcraft_core::family::{Category, Kind, Mark, Piece, Show, SymbolView};
use bimcraft_core::geom::P2;
use bimcraft_core::graphics::Detail;
use bimcraft_core::model::{Component, Element, Model, Opening};
use bimcraft_core::sync::entries;
use serde_json::{Map, Value, json};

use crate::measure::of;
use crate::saved::{gz, opened, text_of};
use crate::scene::{blessing, dir, run, session};

const PROJECTS: [&str; 2] = ["families", "families-odd"];
const LEVELS: [(&str, Detail); 3] = [("coarse", Detail::Coarse), ("medium", Detail::Medium), ("fine", Detail::Fine)];
/// Families that must be another at the width no type has: a record that didn't move would prove nothing.
const FLEXING: [&str; 8] =
    ["Parametric", "Arched window", "Lopsided door", "Bracket", "Carrier of brackets", "Holder of its own", "Some types only", "Styles"];

type P3 = [f64; 3];
type Tris = Vec<[P3; 3]>;

// ---- What a solid and a mark come to ----

/// `x` to a ten-thousandth of a millimetre, and no minus zero.
fn mm(x: f64) -> f64 {
    (x * 1e4).round() / 1e4 + 0.0
}

/// `x` to ten figures.
fn figures(x: f64) -> f64 {
    format!("{x:.9e}").parse::<f64>().unwrap() + 0.0
}

/// A solid's volume (mm³, below zero where it is inside out), its centre of volume, its box, and its second moments about that
/// centre: xx, yy, zz, xy, yz, zx. A mirrored solid's products change sign where its centre doesn't move.
fn solid(tris: &[[P3; 3]]) -> Value {
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in tris.iter().flatten() {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    // Summed as tetrahedra from the middle of the box, where the figures are smallest.
    let mid: P3 = std::array::from_fn(|k| (lo[k] + hi[k]) / 2.0);
    let (mut v, mut first, mut second) = (0.0, [0.0; 3], [0.0; 6]);
    const PAIRS: [(usize, usize); 6] = [(0, 0), (1, 1), (2, 2), (0, 1), (1, 2), (2, 0)];
    for t in tris {
        let [a, b, c]: [P3; 3] = t.map(|p| std::array::from_fn(|k| p[k] - mid[k]));
        let det = a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0]);
        let sum: P3 = std::array::from_fn(|k| a[k] + b[k] + c[k]);
        v += det / 6.0;
        first.iter_mut().zip(sum).for_each(|(m, x)| *m += det / 24.0 * x);
        for (m, (i, j)) in second.iter_mut().zip(PAIRS) {
            *m += det / 120.0 * (sum[i] * sum[j] + a[i] * a[j] + b[i] * b[j] + c[i] * c[j]);
        }
    }
    let off: P3 = if v.abs() < 1e-6 { [0.0; 3] } else { first.map(|x| x / v) };
    for (m, (i, j)) in second.iter_mut().zip(PAIRS) {
        *m -= v * off[i] * off[j];
    }
    let centre: P3 = std::array::from_fn(|k| mm(mid[k] + off[k]));
    json!({"volume": figures(v), "centre": centre, "lo": lo.map(mm), "hi": hi.map(mm), "moments": second.map(figures)})
}

/// A piece: its solid, what it is of, its outline seen from above, and where it is drawn.
fn piece(p: &Piece) -> Value {
    let levels = |on: &dyn Fn(Detail) -> bool| LEVELS.iter().filter(|(_, d)| on(*d)).map(|(n, _)| *n).collect::<Vec<_>>().join(" ");
    let show = Show::in_view(p.show);
    let mut out = solid(&p.tris);
    out["material"] = json!(p.material);
    if let Some(s) = &p.subcategory {
        out["subcategory"] = json!(s);
    }
    out["at"] = json!(levels(&|d| p.at(d)));
    out["in_plan"] = json!(levels(&|d| p.in_plan(d)));
    let off = [("front", show.front), ("side", show.side), ("plan_top", show.plan_top), ("plan_cut", show.plan_cut)];
    let off: Vec<&str> = off.iter().filter(|(_, on)| !on).map(|(n, _)| *n).collect();
    if !off.is_empty() {
        out["not_in"] = json!(off.join(" "));
    }
    let (xs, ys) = (p.outline.iter().map(|q| q.0), p.outline.iter().map(|q| q.1));
    if !p.outline.is_empty() {
        let twice: f64 =
            (0..p.outline.len()).map(|i| (p.outline[i], p.outline[(i + 1) % p.outline.len()])).map(|(a, b)| a.0 * b.1 - b.0 * a.1).sum();
        out["outline_area"] = json!(figures(twice / 2.0));
        out["outline"] = json!([
            mm(xs.clone().fold(f64::INFINITY, f64::min)),
            mm(ys.clone().fold(f64::INFINITY, f64::min)),
            mm(xs.fold(f64::NEG_INFINITY, f64::max)),
            mm(ys.fold(f64::NEG_INFINITY, f64::max))
        ]);
    }
    out
}

/// A mark: a line by its ends, its length and its middle by length; a dot; a label.
fn mark((m, subcategory): &(Mark, Option<String>)) -> Value {
    let at = |p: P2| [mm(p.0), mm(p.1)];
    let mut out = match m {
        Mark::Line(pts) => {
            let (mut long, mut mid) = (0.0, P2(0.0, 0.0));
            for w in pts.windows(2) {
                let l = (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1);
                long += l;
                mid = P2(mid.0 + l * (w[0].0 + w[1].0) / 2.0, mid.1 + l * (w[0].1 + w[1].1) / 2.0);
            }
            let (from, to) = (pts.first().copied().unwrap_or_default(), pts.last().copied().unwrap_or_default());
            let mid = if long > 0.0 { P2(mid.0 / long, mid.1 / long) } else { from };
            json!({"line": [at(from), at(to)], "length": mm(long), "middle": at(mid)})
        }
        Mark::Dot { centre, radius } => json!({"dot": at(*centre), "radius": mm(*radius)}),
        Mark::Label { at: p, height, text, align } => json!({"text": text, "at": at(*p), "height": mm(*height), "align": align}),
    };
    if let Some(s) = subcategory {
        out["subcategory"] = json!(s);
    }
    out
}

/// The marks of each level of detail, those that draw the same together: `{"coarse medium": […], "fine": […]}`.
fn by_level(marks: impl Fn(Detail) -> Vec<Value>) -> Value {
    let mut out: Vec<(String, Vec<Value>)> = Vec::new();
    for (name, d) in LEVELS {
        let now = marks(d);
        match out.iter_mut().find(|(_, m)| *m == now) {
            Some((names, _)) => *names = format!("{names} {name}"),
            None => out.push((name.to_string(), now)),
        }
    }
    Value::Object(out.into_iter().filter(|(_, m)| !m.is_empty()).map(|(k, m)| (k, json!(m))).collect())
}

// ---- What the engine is asked ----

/// What type `ty` of family `name` of `m` is, with `params` of its own, a door or a window in `wall` (its GUID, its thickness).
/// A family that doesn't build has no solids.
fn shown(m: &Model, name: &str, ty: &str, params: &Value, (wall, thick): (&Value, f64)) -> Value {
    let f = &m.families[name];
    let mut out = Map::new();
    let mut put = |k: &str, v: Value| {
        if !(v.is_null() || v.as_object().is_some_and(Map::is_empty)) {
            out.insert(k.into(), v);
        }
    };
    let pieces = if f.category.hosted() {
        let o: Opening =
            serde_json::from_value(json!({"type": ty, "family": name, "host": wall, "offset": 5000, "params": params})).unwrap();
        let e = if f.category == Category::Window { Element::Window(o) } else { Element::Door(o) };
        put("plan", by_level(|d| m.opening_marks_styled(&e, d).iter().map(mark).collect()));
        let size = m.opening_dims(&e).ok().map(|t| {
            let (w, h) = t.hole.unwrap_or((t.width, t.height));
            json!({"width": mm(t.width), "height": mm(t.height), "sill": mm(t.sill), "cut": [mm(w), mm(h)]})
        });
        put("opening", json!(size));
        m.opening_local(&e).map(|(p, _)| p).unwrap_or_default()
    } else {
        let c: Component =
            serde_json::from_value(json!({"family": name, "type": ty, "level": wall, "at": [0, 0], "params": params})).unwrap();
        put("plan", by_level(|d| m.component_marks_styled(&c, d).iter().map(mark).collect()));
        m.component_local_pieces(&c)
    };
    put("solids", json!(pieces.iter().map(piece).collect::<Vec<_>>()));
    // Its elevations' lines, which only a view of the model draws otherwise.
    let given: BTreeMap<String, Value> = serde_json::from_value(params.clone()).unwrap();
    if let Ok(values) = f.values_in(ty, &given, thick) {
        let others = |n: &str| m.families.get(n);
        for (key, view) in [("front", SymbolView::Front), ("side", SymbolView::Side)] {
            put(key, by_level(|d| f.marks_styled(ty, &values, view, Some(d), &others).unwrap_or_default().iter().map(mark).collect()));
        }
    }
    put("check", json!(f.check.get(ty)));
    Value::Object(out)
}

/// The first type of family `name` that is drawn from its rules, the length that sizes it (`Width`, else its first), whether that
/// is each component's own, and a value of it no type has.
fn setting(m: &Model, name: &str) -> Option<(String, String, bool, f64)> {
    let f = &m.families[name];
    let ty = f.types.keys().find(|t| !f.check.get(*t).is_some_and(|c| c.as_revit()))?;
    let mut lengths = f.parameters.iter().filter(|p| p.kind == Kind::Length && p.formula.is_none());
    let p = lengths.clone().find(|p| p.name == "Width").or_else(|| lengths.next())?;
    let of = |t: &str| f.types[t].get(&p.name).unwrap_or(&p.value).as_f64();
    let taken: Vec<f64> = f.types.keys().filter_map(|t| of(t)).collect();
    let mut value = (of(ty)? * 1.07 + 3.0).round();
    while taken.contains(&value) {
        value += 1.0;
    }
    Some((ty.clone(), p.name.clone(), p.instance, value))
}

/// The record of families `names` of `m`, or of every one: `{family: {type: what it shows}}`; beside its types, one of them at a
/// width no type has (`Small, Width 645`), and a door's or a window's in a thicker wall (`900, wall 300`).
fn record(m: Model, names: Option<&[String]>) -> Result<Map<String, Value>, String> {
    let mut s = Session::new();
    s.model = Arc::new(m);
    // Walls of the test's own, clear of the project's, for doors and windows; any GUID does for a component's level.
    let mut wall = |y: f64, ty: &str| -> Result<Value, String> {
        let r = s.execute("wall", &json!({"points": [[0, y], [10_000, y]], "type": ty}))?;
        let id = r["ids"][0].as_u64().ok_or("`wall` says no id")?;
        Ok(json!(s.model.elements.guid(id).ok_or("the wall is not there")?))
    };
    let (thin, thick) = (wall(-90_000.0, "Generic - 200mm")?, wall(-95_000.0, "Exterior - 300mm")?);
    let m = &*s.model;
    let all: Vec<String> = m.families.keys().filter(|n| names.is_none_or(|k| k.contains(n))).cloned().collect();
    let mut out = Map::new();
    for name in all {
        let mut types = Map::new();
        let f = &m.families[&name];
        for t in f.types.keys() {
            types.insert(t.clone(), shown(m, &name, t, &json!({}), (&thin, 200.0)));
            if f.category.hosted() {
                types.insert(format!("{t}, wall 300"), shown(m, &name, t, &json!({}), (&thick, 300.0)));
            }
        }
        if let Some((t, p, own, x)) = setting(m, &name) {
            let now = if own {
                shown(m, &name, &t, &json!({&p: x}), (&thin, 200.0))
            } else {
                let mut wider = m.clone();
                if let Some(set) = wider.families.get_mut(&name).and_then(|f| f.types.get_mut(&t)) {
                    set.insert(p.clone(), json!(x));
                }
                shown(&wider, &name, &t, &json!({}), (&thin, 200.0))
            };
            types.insert(format!("{t}, {p} {x}"), now);
        }
        out.insert(name, Value::Object(types));
    }
    Ok(out)
}

// ---- Comparing ----

/// Whether two values of the record are the same: words exactly; a volume to a millionth, a length or a place to 0.01 mm.
fn alike(key: &str, a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            let room = match key {
                "volume" => 1e-3 + 1e-6 * x.abs(),
                "outline_area" => 0.1 + 1e-5 * x.abs(),
                _ => 0.0102,
            };
            (x - y).abs() <= room
        }
        (Value::Array(x), Value::Array(y)) if key == "moments" => {
            let get = |v: &[Value]| v.iter().map(|x| x.as_f64().unwrap()).collect::<Vec<f64>>();
            let (x, y) = (get(x), get(y));
            // A product may be nothing beside the rest: all six to the same share of the three squares.
            let room = 1.0 + 2e-5 * x[..3].iter().map(|v| v.abs()).sum::<f64>();
            x.len() == y.len() && x.iter().zip(&y).all(|(x, y)| (x - y).abs() <= room)
        }
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(x, y)| alike(key, x, y)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| alike(k, v, w))),
        _ => a == b,
    }
}

fn short(v: &Value) -> String {
    v.to_string().chars().take(420).collect()
}

/// What differs between two lists of solids or marks, whatever their order: each of `was` with no twin in `now`, with the
/// one left that is nearest it, and each left over.
fn apart(at: &str, was: &[Value], now: &[Value], out: &mut Vec<String>) {
    let mut left: Vec<&Value> = now.iter().collect();
    let mut gone = Vec::new();
    for a in was {
        match left.iter().position(|b| alike("", a, b)) {
            Some(k) => {
                left.remove(k);
            }
            None => gone.push(a),
        }
    }
    let far = |a: &Value, b: &Value| -> f64 {
        let p = |v: &Value, k: usize| v["centre"][k].as_f64().unwrap_or(0.0);
        (0..3).map(|k| (p(a, k) - p(b, k)).powi(2)).sum()
    };
    for a in gone {
        let nearest = (0..left.len()).min_by(|i, j| far(a, left[*i]).total_cmp(&far(a, left[*j])));
        out.push(match nearest.map(|k| left.remove(k)) {
            Some(b) => {
                let keys: BTreeSet<&String> = [a, b].iter().filter_map(|v| v.as_object()).flat_map(Map::keys).collect();
                let differ: Vec<String> = (keys.into_iter())
                    .filter(|k| !alike(k, &a[k.as_str()], &b[k.as_str()]))
                    .map(|k| format!("{k} {} then, {} now", short(&a[k.as_str()]), short(&b[k.as_str()])))
                    .collect();
                format!("{at}: {}", differ.join("; "))
            }
            None => format!("{at}: gone: {}", short(a)),
        });
    }
    out.extend(left.iter().map(|b| format!("{at}: new: {}", short(b))));
}

/// What differs between two records of one type.
fn differs(at: &str, was: &Value, now: &Value, out: &mut Vec<String>) {
    let keys: BTreeSet<&String> = [was, now].iter().filter_map(|v| v.as_object()).flat_map(Map::keys).collect();
    for k in keys {
        let (a, b) = (&was[k.as_str()], &now[k.as_str()]);
        let here = format!("{at}: {k}");
        match (a, b) {
            (Value::Array(x), Value::Array(y)) => apart(&here, x, y, out),
            (Value::Object(x), Value::Object(y)) if matches!(k.as_str(), "plan" | "front" | "side") => {
                for level in x.keys().chain(y.keys()).collect::<BTreeSet<_>>() {
                    let list = |o: &Map<String, Value>| o.get(level).and_then(Value::as_array).cloned().unwrap_or_default();
                    apart(&format!("{here} at {level}"), &list(x), &list(y), out);
                }
            }
            _ if !alike(k, a, b) => out.push(format!("{here}: {} then, {} now", short(a), short(b))),
            _ => {}
        }
    }
}

/// What differs between the record of a project and the same families come by `way`; `whole` where it should have them all.
fn compare(way: &str, was: &Map<String, Value>, now: &Map<String, Value>, whole: bool) -> Vec<String> {
    let mut out = Vec::new();
    for (name, types) in was {
        let Some(found) = now.get(name) else {
            if whole {
                out.push(format!("{way}: {name}: the family is gone"));
            }
            continue;
        };
        let (a, b) = (types.as_object().unwrap(), found.as_object().unwrap());
        for t in a.keys().chain(b.keys()).collect::<BTreeSet<_>>() {
            match (a.get(t), b.get(t)) {
                (Some(x), Some(y)) => differs(&format!("{way}: {name}: {t}"), x, y, &mut out),
                (Some(_), None) => out.push(format!("{way}: {name}: {t}: the type is gone")),
                _ => out.push(format!("{way}: {name}: {t}: a type that was not there")),
            }
        }
    }
    out.extend(now.keys().filter(|n| !was.contains_key(*n)).map(|n| format!("{way}: {n}: a family that is not in the record")));
    out
}

// ---- The families ----

/// The families scene `project` makes, by name, in its order.
fn names(project: &str) -> Vec<String> {
    let text = std::fs::read_to_string(dir().join(format!("scenes/{project}.scene"))).unwrap();
    let made = text.lines().filter_map(|l| l.strip_prefix("family ")).map(|l| serde_json::from_str::<Value>(l).unwrap());
    made.filter_map(|p| p["name"].as_str().map(str::to_string)).collect()
}

/// The families of `project` that are recorded: every one of the first, the engine's own among them; of the odd ones, the scene's.
fn asked(project: &str) -> Option<Vec<String>> {
    (project != "families").then(|| names(project))
}

fn saved(project: &str, suffix: &str) -> Result<Map<String, Value>, String> {
    let (m, left) = opened(&text_of(&dir().join(format!("saved/today-{project}{suffix}"))))?;
    if !left.is_empty() {
        return Err(format!("opening it left out {left:?}"));
    }
    record(m, asked(project).as_deref())
}

/// The scene's families read from their files, in its order.
fn from_files(project: &str) -> Result<Map<String, Value>, String> {
    let (mut s, mut refused, names) = (session(), Vec::new(), names(project));
    for name in &names {
        let file = format!("{name}.json");
        let bytes = std::fs::read(dir().join("families").join(&file)).map_err(|e| format!("families/{file}: {e}"))?;
        s.files.give(&format!("family/{file}"), bytes);
        if let Err(e) = s.execute("family", &json!({"path": format!("family/{file}"), "name": name})) {
            refused.push(format!("{name}: {e}"));
        }
    }
    if !refused.is_empty() {
        return Err(format!("refused\n  {}", refused.join("\n  ")));
    }
    record((*s.model).clone(), Some(&names))
}

fn from_commands(project: &str) -> Result<Map<String, Value>, String> {
    let mut s = session();
    let refused = run(&mut s, project);
    if !refused.is_empty() {
        return Err(format!("refused\n  {}", refused.join("\n  ")));
    }
    record((*s.model).clone(), asked(project).as_deref())
}

/// The record as it is written: a line for each type.
fn written(all: &Map<String, Value>) -> String {
    let types = |v: &Value| {
        let lines: Vec<String> = v.as_object().unwrap().iter().map(|(t, x)| format!("  {}: {x}", json!(t))).collect();
        lines.join(",\n")
    };
    let families: Vec<String> = all.iter().map(|(n, v)| format!(" {}: {{\n{}\n }}", json!(n), types(v))).collect();
    format!("{{\n{}\n}}\n", families.join(",\n"))
}

#[test]
fn every_family_builds_what_it_built() {
    type Way = fn(&str) -> Result<Map<String, Value>, String>;
    let ways: [(&str, Way); 4] = [
        ("saved", |p| saved(p, ".bimcraft.gz")),
        ("as entries", |p| saved(p, "-kept.entries.gz")),
        ("from their files", from_files),
        ("by commands", from_commands),
    ];
    let found: Vec<(&str, &str, Result<Map<String, Value>, String>)> = std::thread::scope(|t| {
        let jobs: Vec<_> = PROJECTS.iter().flat_map(|p| ways.map(|(way, get)| (*p, way, get))).collect();
        let running: Vec<_> = jobs.into_iter().map(|(p, way, get)| (p, way, t.spawn(move || get(p)))).collect();
        running.into_iter().map(|(p, way, j)| (p, way, j.join().unwrap_or_else(|_| Err("panicked".into())))).collect()
    });
    let file = |p: &str| dir().join(format!("{p}.json"));
    if blessing() {
        for (p, _, r) in found.iter().filter(|(_, way, _)| *way == "saved") {
            if let Ok(all) = r {
                std::fs::write(file(p), written(all)).unwrap();
            }
        }
    }
    let mut wrong = Vec::new();
    for p in PROJECTS {
        let was: Map<String, Value> = serde_json::from_str(&std::fs::read_to_string(file(p)).unwrap()).unwrap();
        for (_, way, r) in found.iter().filter(|(q, _, _)| *q == p) {
            let at = format!("{p}, {way}");
            match r {
                Ok(now) => wrong.extend(compare(&at, &was, now, *way != "from their files")),
                Err(e) => wrong.push(format!("{at}: {e}")),
            }
        }
        // The record is of something: each family that flexes is another at the width no type has.
        for name in FLEXING.iter().filter(|_| p == "families") {
            let types = was[*name].as_object().unwrap();
            let wide =
                types.iter().find_map(|(t, v)| t.split_once(", ").filter(|(_, x)| !x.starts_with("wall ")).map(|(b, _)| (&types[b], v)));
            let mut moved = Vec::new();
            if let Some((a, b)) = wide {
                differs("", a, b, &mut moved);
            }
            if moved.is_empty() {
                wrong.push(format!("{name}: the record has it the same at a width no type has"));
            }
        }
    }
    let more = wrong.len().saturating_sub(200);
    wrong.truncate(200);
    assert!(wrong.is_empty(), "{}\n(and {more} more)", wrong.join("\n"));
}

/// A prism from ring `a` at z `from` to ring `b`, as many corners, at `to`; both counter-clockwise and convex.
fn between(a: &[[f64; 2]], from: f64, b: &[[f64; 2]], to: f64) -> Tris {
    let (lo, hi) = (|i: usize| [a[i][0], a[i][1], from], |i: usize| [b[i][0], b[i][1], to]);
    let mut out = Vec::new();
    for i in 0..a.len() {
        let j = (i + 1) % a.len();
        out.extend([[lo(i), lo(j), hi(j)], [lo(i), hi(j), hi(i)]]);
        if i > 0 && j > 0 {
            out.extend([[lo(0), lo(j), lo(i)], [hi(0), hi(i), hi(j)]]);
        }
    }
    out
}

/// The record sees what volume and box don't: a blend whose ends are swapped, a profile mirrored within its box (its centre
/// where it was), a solid inside out.
#[test]
fn the_record_tells_a_solid_from_its_mirror_image() {
    let square = |h: f64| [[-h, -h], [h, -h], [h, h], [-h, h]];
    let same_box = |a: &Value, b: &Value| ["volume", "lo", "hi"].iter().all(|k| alike(k, &a[*k], &b[*k]));
    // The frustum of the findings: 100 square and 50 square, 30 apart, 175,000 mm³ either way up.
    let up = solid(&between(&square(50.0), 0.0, &square(25.0), 30.0));
    let down = solid(&between(&square(25.0), 0.0, &square(50.0), 30.0));
    assert!(alike("volume", &up["volume"], &json!(175_000.0)), "{up}");
    assert!(same_box(&up, &down) && !alike("", &up, &down), "{up}\n{down}");
    // A leaning block and its mirror image: one volume, one box and one centre.
    let (right, left) = ([[0.0, 0.0], [60.0, 0.0], [100.0, 40.0], [40.0, 40.0]], [[40.0, 0.0], [100.0, 0.0], [60.0, 40.0], [0.0, 40.0]]);
    let (a, b) = (solid(&between(&right, 0.0, &right, 10.0)), solid(&between(&left, 0.0, &left, 10.0)));
    assert!(same_box(&a, &b) && alike("", &a["centre"], &b["centre"]) && !alike("", &a, &b), "{a}\n{b}");
    // A box's are its volume by its side squared over 12, for each side: 60 by 40 by 10.
    let ring = [[0.0, 0.0], [60.0, 0.0], [60.0, 40.0], [0.0, 40.0]];
    let c = solid(&between(&ring, 0.0, &ring, 10.0));
    assert!(alike("moments", &c["moments"], &json!([7_200_000.0, 3_200_000.0, 200_000.0, 0.0, 0.0, 0.0])), "{c}");
    let out: Tris = between(&right, 0.0, &right, 10.0).into_iter().map(|[p, q, r]| [p, r, q]).collect();
    assert!(!alike("", &a, &solid(&out)), "inside out");
}

/// Makes `saved/today-families*` (the scenes by today's engine, as projects and as entries, as `saved.rs` makes the others) and
/// `families/*.json` (each family as `family {save}` writes it). Never after the merge:
/// `BIMCRAFT_BLESS=1 cargo test -p bimcraft-core --test baseline -- --ignored make_todays`.
#[test]
#[ignore = "writes the fixtures"]
fn make_todays_families() {
    assert!(blessing(), "set BIMCRAFT_BLESS=1");
    let write = |name: &str, suffix: &str, text: &str, m: &Model| {
        let mut side = json!({"made_by": "the engine at the baseline"});
        if let Some(f) = serde_json::from_str::<Value>(text).unwrap().get("format") {
            side["format"] = f.clone();
        }
        for (k, v) in of(m) {
            let mut at = &mut side;
            for part in k.splitn(if k.starts_with("library/") { 2 } else { 9 }, '/') {
                at = &mut at[part];
            }
            *at = json!((v * 1000.0).round() / 1000.0);
        }
        std::fs::write(dir().join(format!("saved/{name}.{suffix}")), gz(text)).unwrap();
        std::fs::write(dir().join(format!("saved/{name}.json")), serde_json::to_string_pretty(&side).unwrap() + "\n").unwrap();
    };
    std::fs::create_dir_all(dir().join("families")).unwrap();
    let mut refused = Vec::new();
    for project in PROJECTS {
        let mut s = session();
        refused.extend(run(&mut s, project).into_iter().map(|e| format!("{project}: {e}")));
        for name in names(project) {
            let file = dir().join(format!("families/{name}.json"));
            if let Err(e) = s.execute("family", &json!({"name": name, "save": file})) {
                refused.push(format!("{project}: saving {name}: {e}"));
            }
        }
        let text = s.model.to_json().unwrap();
        let (m, left) = Model::read(&text).unwrap();
        refused.extend(left.into_iter().map(|e| format!("{project}: opened again it leaves out {e}")));
        write(&format!("today-{project}"), "bimcraft.gz", &text, &m);
        let e = entries(&m).unwrap();
        let kept = json!({"revision": 1, "elements": e.elements, "project": e.project, "ids": e.ids});
        write(&format!("today-{project}-kept"), "entries.gz", &kept.to_string(), &m);
    }
    assert!(refused.is_empty(), "{}", refused.join("\n"));
}
