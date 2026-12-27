//! Families, solid by solid (`families.json`): what each type of every family builds and draws, measured so that a solid
//! mirrored, turned over, turned inside out or moved is another one, which its volume and its box alone don't say.
//!
//! The families are those of `scenes/families.scene`, the engine's own library and `assets/door.json`; `families-odd.scene` holds
//! those today's engine opens and the check that comes with upstream's would refuse. The record is compared with the same families
//! come by four ways: from the project saved (`saved/today-families.bimcraft.gz`), from its entries, from the family files
//! (`families/*.json`, as `family {path}` reads them), and from the scene's commands run now.
//!
//! What the engine is asked, the measures and the comparing are in `record.rs`.
use bimcraft_core::model::Model;
use bimcraft_core::sync::entries;
use serde_json::{Map, Value, json};

use crate::measure::of;
use crate::record::{alike, compare, differs, record, solid};
use crate::saved::{gz, opened, text_of};
use crate::scene::{blessing, dir, run, session};

const PROJECTS: [&str; 2] = ["families", "families-odd"];
/// Families that must be another at the width no type has: a record that didn't move would prove nothing.
const FLEXING: [&str; 8] =
    ["Parametric", "Arched window", "Lopsided door", "Bracket", "Carrier of brackets", "Holder of its own", "Some types only", "Styles"];

type Tris = Vec<[[f64; 3]; 3]>;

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

type Way = fn(&str) -> Result<Map<String, Value>, String>;

#[test]
fn every_family_builds_what_it_built() {
    built_as_recorded(&[("saved", |p| saved(p, ".bimcraft.gz")), ("from their files", from_files), ("by commands", from_commands)]);
}

#[test]
#[ignore = "until 0.6: entries of before are not converted yet"]
fn every_family_of_entries_builds_what_it_built() {
    built_as_recorded(&[("as entries", |p| saved(p, "-kept.entries.gz"))]);
}

/// Whether line `l` of what differs in a family made by commands is so by design: the starter doors' and windows' opening lines
/// are of the subcategory Opening now, which Object Styles has; and a type renamed after a family placed it is placed still.
fn made_otherwise(l: &str) -> bool {
    let starter = ["Single Door", "Double Door", "Sliding Door", "Sliding Window"].iter().any(|n| l.contains(&format!(": {n}: ")));
    (starter && l.contains(": plan at ") && l.ends_with(": subcategory null then, \"Opening\" now"))
        || l.contains(": Odd nested type: A: solids: new: ")
}

/// A project, the way its families came, and the record of them, or why there is none.
type Found<'a> = (&'a str, &'a str, Result<Map<String, Value>, String>);

/// Compares the record of each project with its families come by each of `ways`.
fn built_as_recorded(ways: &[(&'static str, Way)]) {
    let found: Vec<Found> = std::thread::scope(|t| {
        let jobs: Vec<_> = PROJECTS.iter().flat_map(|p| ways.iter().map(|(way, get)| (*p, *way, *get))).collect();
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
                Ok(now) => {
                    let lines = compare(&at, &was, now, *way != "from their files");
                    wrong.extend(lines.into_iter().filter(|l| *way != "by commands" || !made_otherwise(l)));
                }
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
