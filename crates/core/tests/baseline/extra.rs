//! What no sidecar says of a saved project, as today's engine has it: its stairs, the rows of its points, property lines and a
//! storefront, the heights its spots and level heads print, its IFC's GUIDs, and its walls' outlines to the last bit.
//! `figures-extra.json` holds them by section, by fixture, then by GUID.
use std::collections::{BTreeMap, BTreeSet};

use bimcraft_core::engine::Session;
use bimcraft_core::geom::P2;
use bimcraft_core::model::{Element, Id, Model};
use bimcraft_core::prim::{Part, Prim};
use bimcraft_core::render::{self, Drawing};
use bimcraft_core::{ifc, solids, stairs, walls};
use serde_json::{Map, Value, json};

use crate::saved::{opened, text_of};
use crate::scene::{blessing, dir};

type Px = (f32, f32);

fn text(name: &str) -> String {
    text_of(&dir().join(format!("saved/{name}.bimcraft.gz")))
}

fn model(name: &str) -> Model {
    opened(&text(name)).unwrap().0
}

fn session(m: &Model) -> Session {
    let mut s = Session::new();
    s.model = std::sync::Arc::new(m.clone());
    s
}

/// Every project ours saved, by name.
fn ours() -> Vec<String> {
    let all = std::fs::read_dir(dir().join("saved")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap());
    let mut all: Vec<String> =
        all.filter(|n| n.starts_with("ours-")).filter_map(|n| n.strip_suffix(".bimcraft.gz").map(str::to_string)).collect();
    all.sort();
    all
}

fn by_guid(m: &Model, want: impl Fn(Id, &Element) -> Option<Value>) -> Value {
    let all = m.elements.iter().filter_map(|(&id, e)| Some((m.elements.guid(id)?.to_string(), want(id, e)?)));
    Value::Object(all.collect())
}

// ---- Stairs ----

/// `x` to a ten-thousandth of a millimetre, and no minus zero.
fn mm(x: f64) -> f64 {
    (x * 1e4).round() / 1e4 + 0.0
}

fn at(p: P2) -> [f64; 2] {
    [mm(p.0), mm(p.1)]
}

/// The plans a project has: its levels, then its plan views, each by its name.
fn plans(m: &Model) -> Vec<(Id, String)> {
    let name = |e: &Element| match e {
        Element::Level(l) => Some(l.name.clone()),
        Element::PlanView(v) => Some(format!("view {}", v.name)),
        _ => None,
    };
    m.elements.iter().filter_map(|(&id, e)| Some((id, name(e)?))).collect()
}

/// The lines (no lettering, no fill) element `id` is drawn with, each by its two ends in the model, mm to a tenth.
fn lines(d: &Drawing, id: Id) -> Vec<[f64; 4]> {
    let tenth = |x: f64| (x * 10.0).round() / 10.0 + 0.0;
    let mine = d.prims.iter().zip(&d.owners).zip(&d.parts).filter(|((_, o), p)| **o == Some(id) && **p != Part::Text);
    mine.filter_map(|((p, _), _)| match p {
        Prim::Line { pts, .. } => {
            let (a, b) = (d.view.mm(*pts.first()?), d.view.mm(*pts.last()?));
            Some([a.0, a.1, b.0, b.1].map(tenth))
        }
        _ => None,
    })
    .collect()
}

/// Each stair: its runs, its landings, the boxes of its solids, and its lines in each plan that shows it.
fn stairs_of(m: &Model) -> Value {
    let all = solids::solids(m);
    let drawn: Vec<(String, Drawing)> = plans(m).into_iter().map(|(id, name)| (name, render::plan(m, id, 2000, 1500))).collect();
    by_guid(m, |id, e| {
        let Element::Stair(st) = e else { return None };
        let l = stairs::stair(m, st);
        let runs: Vec<Value> = (l.runs.iter())
            .map(|r| {
                json!({"start": at(r.start), "end": at(r.end()), "width": mm(r.width), "z": [mm(r.z.0), mm(r.z.1)], "risers": r.risers})
            })
            .collect();
        let pads: Vec<Value> =
            l.pads.iter().map(|p| json!({"ring": p.ring.iter().map(|q| at(*q)).collect::<Vec<_>>(), "z": mm(p.z)})).collect();
        let boxes: Vec<[f64; 6]> = (all.iter().filter(|s| s.owner() == id))
            .filter_map(|s| solids::bounds(s.corners().into_iter()))
            .map(|[a, b]| [a[0], a[1], a[2], b[0], b[1], b[2]].map(mm))
            .collect();
        let plans: Map<String, Value> =
            drawn.iter().map(|(name, d)| (name.clone(), lines(d, id))).filter(|(_, l)| !l.is_empty()).map(|(n, l)| (n, json!(l))).collect();
        Some(json!({"runs": runs, "pads": pads, "boxes": boxes, "plans": plans}))
    })
}

// ---- Rows ----

/// The rows `elements` answers with for `category`.
fn rows(s: &mut Session, category: &str) -> Vec<Value> {
    let r = s.execute("elements", &json!({"category": category, "limit": 100_000})).unwrap();
    r["elements"].as_array().unwrap().clone()
}

/// `rows` by GUID; one that opening the file makes anew (its GUID isn't in `text`) by its category and name, its id, its GUID
/// and every other new one it names left out: they are another each time.
fn keyed(rows: Vec<Value>, text: &str) -> Value {
    fn mask(v: &mut Value, text: &str) {
        match v {
            Value::String(s) if s.len() == 36 && s.matches('-').count() == 4 && !text.contains(s.as_str()) => *v = json!("(new)"),
            Value::Array(a) => a.iter_mut().for_each(|x| mask(x, text)),
            Value::Object(o) => o.values_mut().for_each(|x| mask(x, text)),
            _ => {}
        }
    }
    let mut out = Map::new();
    for mut r in rows {
        let guid = r["guid"].as_str().unwrap().to_string();
        let mut key = guid.clone();
        if !text.contains(&guid) {
            key = format!("{} {}", r["category"].as_str().unwrap(), r["name"].as_str().unwrap_or_default()).trim().to_string();
            r["id"] = json!("(new)");
        }
        mask(&mut r, text);
        assert!(out.insert(key.clone(), r).is_none(), "two rows are {key}");
    }
    Value::Object(out)
}

fn site_rows(name: &str) -> Value {
    let mut s = session(&model(name));
    let all = ["surveypoint", "projectbasepoint", "propertyline"].iter().flat_map(|c| rows(&mut s, c)).collect();
    keyed(all, &text(name))
}

/// The storefront wall's row, and those of its grid, panels, mullions and doors.
fn storefront_rows(name: &str) -> Value {
    let mut s = session(&model(name));
    let wall = rows(&mut s, "wall").into_iter().find(|w| w["type"] == "Storefront").unwrap();
    let mut all = vec![wall.clone()];
    for c in ["curtaingrid", "curtainpanel", "mullion", "door"] {
        all.extend(rows(&mut s, c).into_iter().filter(|r| r["host"] == wall["guid"]));
    }
    keyed(all, &text(name))
}

// ---- Heights ----

/// The strokes of the lettering element `id` is drawn with, in the order drawn.
fn letters(d: &Drawing, id: Id) -> Vec<Vec<Px>> {
    let mine = d.prims.iter().zip(&d.owners).zip(&d.parts).filter(|((_, o), p)| **o == Some(id) && **p == Part::Text);
    mine.filter_map(|((p, _), _)| if let Prim::Line { pts, .. } = p { Some(pts.clone()) } else { None }).collect()
}

/// Whether `drawn` is `text` lettered, wherever it stands and whatever its size.
fn reads(drawn: &[Vec<Px>], text: &str) -> bool {
    let want = bimcraft_geom::font::strokes(text, 0.0, 0.0, 10.0);
    let place = |all: &[Vec<Px>]| {
        let lo = all.iter().flatten().fold((f32::MAX, f32::MAX), |a, p| (a.0.min(p.0), a.1.min(p.1)));
        let hi = all.iter().flatten().fold((f32::MIN, f32::MIN), |a, p| (a.0.max(p.0), a.1.max(p.1)));
        (lo, (hi.0 - lo.0).max(hi.1 - lo.1).max(1e-6))
    };
    if want.is_empty() || want.len() != drawn.len() {
        return false;
    }
    let ((a, m), (b, n)) = (place(&want), place(drawn));
    let near = |p: &Px, q: &Px| ((p.0 - a.0) / m - (q.0 - b.0) / n).abs() < 0.004 && ((p.1 - a.1) / m - (q.1 - b.1) / n).abs() < 0.004;
    want.iter().zip(drawn).all(|(p, q)| p.len() == q.len() && p.iter().zip(q).all(|(p, q)| near(p, q)))
}

/// What of `texts` the lettering `drawn` is; in its place, what is wrong.
fn read(drawn: &[Vec<Px>], texts: &[String]) -> Value {
    let said = texts.iter().find(|t| reads(drawn, t));
    said.map_or_else(|| json!(format!("{} strokes that are none of {texts:?}", drawn.len())), |t| json!(t))
}

/// The text each spot and each level's head prints: `was` (what was kept) if that is what is drawn, else what its value makes.
/// The heads are read in a section made over the whole project, as few of the projects have one.
fn heights(m: &Model, was: &Value) -> Value {
    let mut s = session(m);
    let seen = s.execute("elevation", &json!({"start": [-90_000, -90_000], "end": [90_000, -90_000], "name": "Baseline heights"}));
    seen.unwrap();
    let units = m.units;
    let mut out = Map::new();
    let guid = |id: Id| m.elements.guid(id).unwrap().to_string();
    let section = |m: &Model, id: Id| render::section(m, id, render::section_fit(m, id, 2000, 1500));
    let of = |g: &str| was[g].as_str().map(str::to_string);
    let wide = *s.model.elements.iter().find(|(_, e)| matches!(e, Element::Elevation(v) if v.name == "Baseline heights")).unwrap().0;
    let heads = section(&s.model, wide);
    for (id, l) in m.levels() {
        // Its name, then its height.
        let (g, drawn) = (guid(id), letters(&heads, id));
        let name = bimcraft_geom::font::strokes(&l.name, 0.0, 0.0, 10.0).len().min(drawn.len());
        let (head, rest) = drawn.split_at(name);
        let texts: Vec<String> = of(&g).into_iter().chain([units.length(l.elevation)]).collect();
        out.insert(
            g,
            if reads(head, &l.name) { read(rest, &texts) } else { json!(format!("{} strokes that are not {}", drawn.len(), l.name)) },
        );
    }
    let rows: BTreeMap<String, Value> =
        rows(&mut session(m), "spot").into_iter().map(|r| (r["guid"].as_str().unwrap().to_string(), r)).collect();
    for (&id, e) in m.elements.iter() {
        let Element::Spot(sp) = e else { continue };
        let view = m.elements.id(sp.view).unwrap();
        let d = if m.section(view).is_some() { section(m, view) } else { render::plan(m, view, 2000, 1500) };
        let g = guid(id);
        let value = |k: &str| rows[&g][k].as_f64();
        let texts = [
            value("slope").map(|x| format!("{x}%")),
            value("elevation").map(|z| units.length(z)),
            value("elevation").map(|z| format!("+{}", units.length(z))),
            value("elevation").map(|z| format!("±{}", units.length(z))),
        ];
        let texts: Vec<String> = of(&g).into_iter().chain(texts.into_iter().flatten()).chain(["?".into()]).collect();
        let said = read(&letters(&d, id), &texts);
        out.insert(g, said);
    }
    Value::Object(out)
}

// ---- IFC, walls ----

/// Every `GlobalId` of the project's IFC, with its class.
fn ifc_guids(m: &Model) -> Value {
    let mut out = Map::new();
    for line in ifc::export(m).lines() {
        let Some((class, rest)) = line.split_once('=').and_then(|(_, r)| r.trim().split_once('(')) else { continue };
        let Some(id) = rest.strip_prefix('\'').and_then(|r| r.split_once('\'')).map(|(id, _)| id) else { continue };
        if id.len() == 22 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$') {
            assert!(out.insert(id.to_string(), json!(class)).is_none(), "{id} twice");
        }
    }
    Value::Object(out)
}

/// The outline of every wall of the file and the lines of its layers, each number as the shortest text that reads as the same
/// one: to the last bit.
fn outlines(m: &Model, text: &str) -> Value {
    let points = |l: &[P2]| l.iter().map(|p| format!("{:?},{:?}", p.0, p.1)).collect::<Vec<_>>().join(" ");
    let index = walls::Index::new(m);
    by_guid(m, |id, e| {
        let Element::Wall(_) = e else { return None };
        if !text.contains(&m.elements.guid(id)?.to_string()) {
            return None;
        }
        let (outline, layers) = (walls::outline(m, id), walls::layer_lines(m, id));
        assert_eq!(outline, walls::outline_in(m, id, Some(&index)), "through the index");
        Some(json!({"outline": points(&outline), "layers": layers.iter().map(|l| points(l)).collect::<Vec<_>>()}))
    })
}

// ---- The record ----

fn found(was: &Value) -> BTreeMap<String, Value> {
    let each = |names: &[String], f: &(dyn Fn(&str) -> Value + Sync)| {
        let next = std::sync::atomic::AtomicUsize::new(0);
        let out = std::sync::Mutex::new(Map::new());
        std::thread::scope(|t| {
            for _ in 0..3 {
                t.spawn(|| {
                    while let Some(n) = names.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                        let v = f(n);
                        out.lock().unwrap().insert(n.clone(), v);
                    }
                });
            }
        });
        Value::Object(out.into_inner().unwrap())
    };
    let names = |l: &[&str]| l.iter().map(|n| n.to_string()).collect::<Vec<_>>();
    BTreeMap::from([
        ("stairs".to_string(), each(&names(&["ours-32-building", "ours-33-building"]), &|n| stairs_of(&model(n)))),
        (
            "rows".into(),
            json!({"ours-27-site": site_rows("ours-27-site"), "ours-33-site": site_rows("ours-33-site"), "ours-33-building": storefront_rows("ours-33-building")}),
        ),
        ("heights".into(), each(&ours(), &|n| heights(&model(n), &was["heights"][n]))),
        ("ifc_guids".into(), json!({"ours-33-building": ifc_guids(&model("ours-33-building"))})),
        ("outlines".into(), each(&ours(), &|n| outlines(&model(n), &text(n)))),
    ])
}

/// How far apart two numbers of a section may be: the last bit is asked only of text.
fn room(section: &str) -> f64 {
    if section == "stairs" { 0.1001 } else { 1e-6 }
}

/// What is otherwise in `b` than in `a`, a line each; lists of lists of numbers (boxes, lines) in any order, a line either way
/// round.
fn differ(at: &str, a: &Value, b: &Value, by: f64, out: &mut Vec<String>) {
    let flat = |v: &Value| {
        v.as_array().is_some_and(|l| {
            !l.is_empty() && l.iter().all(|x| x.as_array().is_some_and(|x| matches!(x.len(), 4 | 6) && x.iter().all(Value::is_number)))
        })
    };
    let nums = |v: &Value| v.as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect::<Vec<_>>();
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            for k in x.keys().chain(y.keys()).collect::<BTreeSet<_>>() {
                match (x.get(k), y.get(k)) {
                    (Some(p), Some(q)) => differ(&format!("{at}/{k}"), p, q, by, out),
                    (p, _) => out.push(format!("{at}/{k}: {}", if p.is_some() { "gone" } else { "new" })),
                }
            }
        }
        (Value::Array(x), Value::Array(y)) if flat(a) && flat(b) => {
            let near = |p: &[f64], q: &[f64]| p.len() == q.len() && p.iter().zip(q).all(|(p, q)| (p - q).abs() <= by);
            let mut left: Vec<Vec<f64>> = y.iter().map(nums).collect();
            for p in x.iter().map(nums) {
                let turned = if let [a, b, c, d] = p[..] { vec![c, d, a, b] } else { p.clone() };
                match left.iter().position(|q| near(&p, q) || near(&turned, q)) {
                    Some(i) => drop(left.swap_remove(i)),
                    None => out.push(format!("{at}: {p:?} gone")),
                }
            }
            left.iter().for_each(|q| out.push(format!("{at}: {q:?} new")));
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
            x.iter().zip(y).enumerate().for_each(|(i, (p, q))| differ(&format!("{at}/{i}"), p, q, by, out));
        }
        (Value::Number(p), Value::Number(q)) if (p.as_f64().unwrap() - q.as_f64().unwrap()).abs() <= by => {}
        _ if a == b => {}
        _ => out.push(format!("{at}: {a} then, {b} now")),
    }
}

/// Whether line `l` of [`differ`] is so by design: the ids of the survey and the base point, which are the library's now; a
/// property line's `segments`, which its row says too; and IFC GUIDs of what the export had not (none may be gone).
fn otherwise(was: &Value, l: &str) -> bool {
    let point = |at: &str| {
        let category = at.strip_suffix("/id").and_then(|row| was.pointer(&format!("/{row}/category")));
        category.is_some_and(|c| c == "surveypoint" || c == "projectbasepoint")
    };
    let more = |at: &str| at.starts_with("rows/") && at.ends_with("/segments");
    l.split_once(": ").is_some_and(|(at, what)| point(at) || (what == "new" && (at.starts_with("ifc_guids/") || more(at))))
}

fn file() -> std::path::PathBuf {
    dir().join("figures-extra.json")
}

#[test]
fn stairs_rows_heights_ifc_guids_and_wall_outlines_are_what_they_were() {
    let was: Value = serde_json::from_str(&std::fs::read_to_string(file()).unwrap()).unwrap();
    let mut wrong = Vec::new();
    for (section, now) in found(&was) {
        let mut lines = Vec::new();
        differ(&section, &was[&section], &now, room(&section), &mut lines);
        wrong.extend(lines.into_iter().filter(|l| !otherwise(&was, l)));
    }
    assert!(wrong.is_empty(), "{} differ\n{}", wrong.len(), wrong.iter().take(200).cloned().collect::<Vec<_>>().join("\n"));
}

/// Writes `figures-extra.json`, an element a line. Never after the merge:
/// `BIMCRAFT_BLESS=1 cargo test -p bimcraft-core --test baseline -- --ignored make_the_extra_figures`.
#[test]
#[ignore = "writes the record"]
fn make_the_extra_figures() {
    assert!(blessing(), "set BIMCRAFT_BLESS=1");
    let mut out = String::from("{\n");
    let all = found(&Value::Null);
    for (i, (section, fixtures)) in all.iter().enumerate() {
        out += &format!("{}: {{\n", json!(section));
        let fixtures: BTreeMap<&String, &Value> = fixtures.as_object().unwrap().iter().collect();
        for (k, (name, of)) in fixtures.iter().enumerate() {
            let of: BTreeMap<&String, &Value> = of.as_object().unwrap().iter().collect();
            let lines: Vec<String> = of.iter().map(|(g, v)| format!("{}: {v}", json!(g))).collect();
            out += &format!("{}: {{\n{}\n}}{}\n", json!(name), lines.join(",\n"), if k + 1 < fixtures.len() { "," } else { "" });
        }
        out += if i + 1 < all.len() { "},\n" } else { "}\n" };
    }
    out += "}\n";
    std::fs::write(file(), out).unwrap();
}
