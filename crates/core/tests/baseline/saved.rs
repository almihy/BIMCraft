//! Saved projects (`saved/*.gz`), each with what its own engine said of it beside it (`.json`): opened by today's engine they
//! hold the same, but for what the sidecar's `on_opening` lists, and saved and opened again they are what they were.
use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use bimcraft_core::engine::Session;
use bimcraft_core::ids::Guid;
use bimcraft_core::model::Model;
use bimcraft_core::sync::{Changes, entries};
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use serde_json::{Map, Value, json};

use crate::measure::{Figures, flat, of, same};
use crate::scene::{SCENES, blessing, dir, made, session};

pub fn gz(text: &str) -> Vec<u8> {
    let mut z = GzEncoder::new(Vec::new(), Compression::best());
    z.write_all(text.as_bytes()).unwrap();
    z.finish().unwrap()
}

pub fn text_of(path: &Path) -> String {
    let bytes = std::fs::read(path).unwrap();
    let mut out = String::new();
    if bytes.starts_with(&[0x1f, 0x8b]) {
        GzDecoder::new(bytes.as_slice()).read_to_string(&mut out).unwrap();
        return out;
    }
    String::from_utf8(bytes).unwrap()
}

/// A model and what was left out of it: a project's text, or a model as merge entries (`{"elements": {guid: json}, "project":
/// {key: json}, "ids": {guid: id}}`), taken in as Arqiflow's server opens one it keeps: the settings, then the elements.
pub fn opened(text: &str) -> Result<(Model, Vec<String>), String> {
    let v: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    if v.get("format").is_some() {
        return Model::read(text);
    }
    let (mut s, mut left) = (Session::new(), Vec::new());
    for part in [
        json!({"elements": {}, "project": v["project"], "complete": true}),
        json!({"elements": v["elements"], "project": {}, "ids": v["ids"]}),
    ] {
        let m = s.merge(&Changes::read(&part.to_string())?, &BTreeSet::new())?;
        left.extend(m.refused.iter().map(|(what, why)| format!("{what}: {why}")));
        left.extend(m.waiting.iter().map(|g| format!("{g} waits for an entry it names")));
        left.extend(m.waiting_project.keys().map(|k| format!("{k} waits for an entry it names")));
    }
    Ok(((*s.model).clone(), left))
}

/// The GUIDs of the elements a file holds, read with no engine.
fn guids(text: &str) -> BTreeSet<Guid> {
    let v: Value = serde_json::from_str(text).unwrap();
    let es = v["elements"].as_object().unwrap();
    es.iter().filter_map(|(k, e)| Guid::parse(e.get("guid").and_then(Value::as_str).unwrap_or(k))).collect()
}

/// Whether what is at `path` is a model as entries, not a project's file.
pub fn as_entries(path: &Path) -> bool {
    path.to_str().is_some_and(|p| p.ends_with(".entries.gz"))
}

/// Checks the project at `path` against its sidecar; `name` is what a failure calls it. What is wrong, a line each.
pub fn check(path: &Path, sidecar: &Path, name: &str) -> Vec<String> {
    let text = text_of(path);
    let mut side: Value = serde_json::from_str(&std::fs::read_to_string(sidecar).unwrap()).unwrap();
    let mut was = Figures::new();
    ["counts", "library", "figures", "mesh"].iter().for_each(|k| flat(k, &side[*k], &mut was));
    let (mut wrong, mut found) = (Vec::new(), Map::new());
    match opened(&text) {
        Err(e) => {
            found.insert("refused".into(), json!(e));
        }
        Ok((m, left)) => {
            let now = of(&m);
            let changed: Map<String, Value> = (was.keys().chain(now.keys()).collect::<BTreeSet<_>>().into_iter())
                .filter(|k| !(was.contains_key(*k) && now.contains_key(*k) && same(k, was[*k], now[*k])))
                .map(|k| (k.clone(), json!([was.get(k), now.get(k).map(|x| (x * 1000.0).round() / 1000.0)])))
                .collect();
            let lost = guids(&text).iter().filter(|g| m.elements.id(**g).is_none()).count();
            for (k, v, none) in [
                ("left_out", json!(left), left.is_empty()),
                ("changed", json!(changed), changed.is_empty()),
                ("elements_lost", json!(lost), lost == 0),
            ] {
                if !none {
                    found.insert(k.into(), v);
                }
            }
            // Saved and opened again it is what it was, every element under its GUID.
            let saved = m.to_json().unwrap();
            let (again, left) = Model::read(&saved).unwrap();
            if !left.is_empty() || again.to_json().unwrap() != saved {
                wrong.push(format!("{name}: saved and opened again it is not the same ({left:?})"));
            }
        }
    }
    let found = Value::Object(found);
    if blessing() {
        side["on_opening"] = found;
        std::fs::write(sidecar, serde_json::to_string_pretty(&side).unwrap() + "\n").unwrap();
    } else if !alike(&side["on_opening"], &found) {
        let show = |v: &Value| v.to_string().chars().take(1500).collect::<String>();
        wrong.push(format!(
            "{name}: opening it changes it otherwise than recorded\n  recorded {}\n  now      {}",
            show(&side["on_opening"]),
            show(&found)
        ));
    }
    wrong
}

/// Checks that the project at `path`, told as the entries people edit together by, is taken in as it is. What is wrong, a line each.
pub fn check_entries(path: &Path, name: &str) -> Vec<String> {
    let mut wrong = Vec::new();
    // One that does not open is `check`'s to say.
    let Ok((m, _)) = opened(&text_of(path)) else { return wrong };
    let kept = entries(&m).unwrap();
    match opened(&json!({"elements": kept.elements, "project": kept.project, "ids": kept.ids}).to_string()) {
        Ok((e, left)) => {
            let differ = entries(&e).unwrap();
            let same = |g: &Guid, t: &Option<String>| differ.elements.get(g).is_some_and(|d| d == t || by_guid(d) == by_guid(t));
            let gone = kept.elements.iter().filter(|(g, t)| !same(g, t)).count();
            if !left.is_empty() || gone > 0 {
                let first = kept.elements.iter().find(|(g, t)| !same(g, t));
                let show = |t: Option<&Option<String>>| {
                    t.and_then(Option::as_ref).map_or("gone".into(), |t| t.chars().take(1200).collect::<String>())
                };
                let first = first.map(|(g, t)| format!("\n  was {}\n  now {}", show(Some(t)), show(differ.elements.get(g))));
                wrong.push(format!(
                    "{name}: as entries, {gone} elements differ and {} were refused: {:?}{}",
                    left.len(),
                    left.first(),
                    first.unwrap_or_default()
                ));
            }
        }
        Err(e) => wrong.push(format!("{name}: as entries: {e}")),
    }
    wrong
}

/// An entry with the number of each of its parts (a shape's point, a sketch's line) replaced by the part's GUID wherever it is
/// told: entries carry the numbers of elements (`ids`), and a part is given its number anew by whoever takes it in.
fn by_guid(entry: &Option<String>) -> Option<Value> {
    fn parts(v: &Value, out: &mut Map<String, Value>) {
        match v {
            Value::Object(o) => {
                if let (Some(id), Some(g)) = (o.get("id").filter(|x| x.is_u64()), o.get("guid")) {
                    out.insert(id.to_string(), g.clone());
                }
                o.values().for_each(|x| parts(x, out));
            }
            Value::Array(a) => a.iter().for_each(|x| parts(x, out)),
            _ => {}
        }
    }
    fn put(v: &mut Value, of: &Map<String, Value>) {
        match v {
            Value::Object(o) => o.values_mut().for_each(|x| put(x, of)),
            Value::Array(a) => a.iter_mut().for_each(|x| put(x, of)),
            Value::Number(n) => {
                if let Some(g) = of.get(&n.to_string()) {
                    *v = g.clone();
                }
            }
            _ => {}
        }
    }
    let mut v: Value = serde_json::from_str(entry.as_ref()?).unwrap();
    let mut of = Map::new();
    parts(&v, &mut of);
    put(&mut v, &of);
    Some(v)
}

/// Whether two records of what opening changes are the same, their figures to tolerance.
fn alike(a: &Value, b: &Value) -> bool {
    let but = |v: &Value| {
        let mut v = v.clone();
        v.as_object_mut().map(|o| o.remove("changed"));
        v
    };
    let pairs = |v: &Value| v["changed"].as_object().cloned().unwrap_or_default();
    let (x, y) = (pairs(a), pairs(b));
    but(a) == but(b)
        && x.len() == y.len()
        && x.iter().all(|(k, p)| {
            y.get(k).is_some_and(|q| match (p[1].as_f64(), q[1].as_f64()) {
                (Some(p), Some(q)) => same(k, p, q),
                (p, q) => p == q,
            })
        })
}

/// The projects of `folder`, in order: `(file, sidecar)`.
pub fn projects(folder: &Path) -> Vec<(PathBuf, PathBuf)> {
    let mut all: Vec<PathBuf> = std::fs::read_dir(folder).unwrap().map(|e| e.unwrap().path()).collect();
    all.sort();
    let name = |p: &Path| p.file_name().unwrap().to_str().unwrap().to_string();
    let holds = |p: &PathBuf| [".bimcraft.gz", ".entries.gz", ".bimcraft"].iter().find_map(|x| name(p).strip_suffix(x).map(str::to_string));
    all.iter().filter_map(|p| holds(p).map(|n| (p.clone(), folder.join(n + ".json")))).collect()
}

/// Runs `check` over `all`, four at a time, each with its name; fails with what is wrong.
fn each(all: &[(PathBuf, PathBuf)], check: impl Fn(&Path, &Path, &str) -> Vec<String> + Sync) {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let wrong = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|t| {
        for _ in 0..4 {
            t.spawn(|| {
                while let Some((p, side)) = all.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    let name = p.file_name().unwrap().to_str().unwrap().to_string();
                    let found = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| check(p, side, &name)))
                        .unwrap_or_else(|_| vec![format!("{name}: panicked")]);
                    wrong.lock().unwrap().extend(found);
                }
            });
        }
    });
    let mut wrong = wrong.into_inner().unwrap();
    wrong.sort();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn projects_saved_by_every_version_open_whole_and_save_the_same() {
    let mut all = projects(&dir().join("saved"));
    assert!(all.len() >= 50, "{} projects", all.len());
    all.retain(|(p, _)| !as_entries(p));
    assert!(all.len() >= 50, "{} files", all.len());
    each(&all, check);
}

#[test]
#[ignore = "until 0.6: entries of before are not converted yet"]
fn projects_kept_as_entries_open_whole_and_are_told_the_same() {
    let all = projects(&dir().join("saved"));
    let kept: Vec<(PathBuf, PathBuf)> = all.iter().filter(|(p, _)| as_entries(p)).cloned().collect();
    assert!(kept.len() >= 6, "{} kept as entries", kept.len());
    each(&kept, check);
    each(&all, |p, _, name| check_entries(p, name));
}

/// What every project has otherwise than at the baseline, by design: its survey and its base point are its own and no elements,
/// what its title blocks' fields said is its information, and its library has an entry for each point, the site, the spot coordinates' types, the room types and
/// the stair types.
const OTHERWISE: [&str; 8] = [
    "counts/project",
    "counts/surveypoint",
    "counts/projectbasepoint",
    "library/coordinate-point",
    "library/location",
    "library/spot-coordinate-type",
    "library/type:room",
    "library/type:stair",
];

/// What the building's commands make otherwise, by design, and what it comes to: a roof given its walls' line and an overhang has
/// its eaves that far beyond the line, where the line itself was its eaves (a saved one stays as it was), and two walls are attached
/// to one of them.
const EAVES: [(&str, f64); 11] = [
    ("figures/roof/area_m2", 371.35),
    ("figures/roof/surface_area_m2", 409.57),
    ("figures/roof/volume_m3", 106.38),
    ("figures/wall/area_m2", 556.21),
    ("figures/wall/volume_m3", 147.986),
    ("mesh/roof/area", 1536.589),
    ("mesh/roof/hi/0", 68.2),
    ("mesh/roof/hi/1", 8.969),
    ("mesh/roof/hi/2", 0.4),
    ("mesh/roof/lo/0", -0.4),
    ("mesh/wall/area", 4053.340),
];

/// The scenes run through today's commands hold what the saved project of today's engine holds.
#[test]
fn the_scenes_still_make_what_they_made() {
    for name in SCENES {
        let now = of(&Model::read(&made(name).model.to_json().unwrap()).unwrap().0);
        let side: Value = serde_json::from_str(&std::fs::read_to_string(dir().join(format!("saved/today-{name}.json"))).unwrap()).unwrap();
        let mut was = Figures::new();
        ["counts", "library", "figures", "mesh"].iter().for_each(|k| flat(k, &side[*k], &mut was));
        if name == "building" {
            was.extend(EAVES.iter().map(|(k, x)| (k.to_string(), *x)));
        }
        let differ: Vec<String> = (was.keys().chain(now.keys()).collect::<BTreeSet<_>>().into_iter())
            .filter(|k| !OTHERWISE.contains(&k.as_str()))
            .filter(|k| !(was.contains_key(*k) && now.contains_key(*k) && same(k, was[*k], now[*k])))
            .map(|k| format!("{name} {k}: {:?} then, {:?} now", was.get(k), now.get(k)))
            .collect();
        assert!(differ.is_empty(), "{}", differ.join("\n"));
    }
}

/// Makes `saved/today-*`: the scenes by today's engine, as projects, and all of them as entries. Never after the merge:
/// `BIMCRAFT_BLESS=1 cargo test -p bimcraft-core --test baseline -- --ignored make_todays`.
#[test]
#[ignore = "writes the fixtures"]
fn make_todays() {
    assert!(blessing(), "set BIMCRAFT_BLESS=1");
    std::fs::write(dir().join("assets/plan.dwg"), bimcraft_core::dxf::dwg::sample::plan().unwrap()).unwrap();
    let write = |name: &str, suffix: &str, text: &str, m: &Model| {
        let mut side = json!({"made_by": "the engine at the baseline"});
        if let Some(f) = serde_json::from_str::<Value>(text).unwrap().get("format") {
            side["format"] = f.clone();
        }
        for (k, v) in of(m) {
            let v = (v * 1000.0).round() / 1000.0;
            let mut at = &mut side;
            for part in k.splitn(if k.starts_with("library/") { 2 } else { 9 }, '/') {
                at = &mut at[part];
            }
            *at = json!(v);
        }
        std::fs::write(dir().join(format!("saved/{name}.{suffix}")), gz(text)).unwrap();
        std::fs::write(dir().join(format!("saved/{name}.json")), serde_json::to_string_pretty(&side).unwrap() + "\n").unwrap();
    };
    let _ = session();
    for name in SCENES {
        let text = made(name).model.to_json().unwrap();
        let (m, left) = Model::read(&text).unwrap();
        assert_eq!(left, [""; 0], "{name}");
        write(&format!("today-{name}"), "bimcraft.gz", &text, &m);
        let e = entries(&m).unwrap();
        let kept = json!({"revision": 1, "elements": e.elements, "project": e.project, "ids": e.ids});
        write(&format!("today-{name}-kept"), "entries.gz", &kept.to_string(), &m);
    }
}
