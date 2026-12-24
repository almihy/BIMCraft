//! The made-up projects as scripts (`scenes/*.scene`), which any version's engine runs as far as it can, and today's here.
//! A line is `name = command {json}`: `"$name"` in a later line is the id it made, `"$name.2"` its third; `find` names an
//! element by its fields. A line that starts with `~` is of an older version: today's engine may refuse it.
use std::collections::BTreeMap;
use std::path::PathBuf;

use bimcraft_core::engine::Session;
use serde_json::{Map, Value, json};

pub const SCENES: [&str; 4] = ["building", "site", "services", "documents"];

pub fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/baseline")
}

pub fn blessing() -> bool {
    std::env::var_os("BIMCRAFT_BLESS").is_some()
}

/// A session given the files the scenes read, by the names they read them by.
pub fn session() -> Session {
    let mut s = Session::new();
    for e in std::fs::read_dir(dir().join("assets")).unwrap() {
        let p = e.unwrap().path();
        s.files.give(&format!("fixture/{}", p.file_name().unwrap().to_str().unwrap()), std::fs::read(&p).unwrap());
    }
    s
}

fn put(v: &Value, made: &BTreeMap<String, Vec<Value>>) -> Result<Value, String> {
    let one = |s: &str| -> Result<Value, String> {
        let Some(name) = s.strip_prefix('$').filter(|n| n.starts_with(|c: char| c.is_ascii_lowercase())) else { return Ok(json!(s)) };
        let (name, k) = name.split_once('.').unwrap_or((name, "0"));
        made.get(name).and_then(|ids| ids.get(k.parse::<usize>().ok()?)).cloned().ok_or(format!("nothing was made as {s}"))
    };
    Ok(match v {
        Value::String(s) => one(s)?,
        Value::Array(a) => Value::Array(a.iter().map(|x| put(x, made)).collect::<Result<_, _>>()?),
        Value::Object(o) => {
            let mut out = Map::new();
            for (k, x) in o {
                let k = one(k)?;
                out.insert(k.as_str().map_or_else(|| k.to_string(), str::to_string), put(x, made)?);
            }
            Value::Object(out)
        }
        x => x.clone(),
    })
}

fn find(s: &mut Session, p: &Value) -> Result<Value, String> {
    let r = s.execute("elements", &json!({"category": p["category"], "limit": 100_000}))?;
    let want: Vec<(&String, Value)> = (p.as_object().unwrap().iter())
        .filter(|(k, _)| !matches!(k.as_str(), "category" | "nth"))
        .map(|(k, v)| (k, v.as_u64().and_then(|id| s.model.elements.guid(id)).map_or(v.clone(), |g| json!(g))))
        .collect();
    let all: Vec<&Value> = r["elements"].as_array().unwrap().iter().filter(|e| want.iter().all(|(k, v)| e[*k] == *v)).collect();
    all.get(p["nth"].as_u64().unwrap_or(0) as usize).map(|e| json!({"id": e["id"]})).ok_or(format!("found {}", all.len()))
}

/// Runs scene `name`, and gives what it refused of the lines today's engine should take.
pub fn run(s: &mut Session, name: &str) -> Vec<String> {
    let text = std::fs::read_to_string(dir().join(format!("scenes/{name}.scene"))).unwrap();
    let (mut made, mut refused) = (BTreeMap::new(), Vec::new());
    for (n, line) in text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty() && !l.starts_with('#')) {
        let (line, old) = line.strip_prefix("~ ").map_or((line, false), |l| (l, true));
        let at = line.find('{').unwrap();
        let (head, params) = (line[..at].trim(), serde_json::from_str::<Value>(&line[at..]).unwrap());
        let (name, command) = head.split_once(" = ").map_or((None, head), |(a, b)| (Some(a), b));
        let done = put(&params, &made).and_then(|p| if command == "find" { find(s, &p) } else { s.execute(command, &p) });
        match done {
            Ok(r) => {
                let ids = r["ids"].as_array().filter(|a| !a.is_empty()).cloned();
                let one = ["id", "roof"].iter().find_map(|k| r.get(*k)).cloned();
                if let Some(name) = name {
                    made.insert(name.to_string(), ids.or(one.map(|x| vec![x])).unwrap_or_default());
                }
            }
            Err(e) if !old => refused.push(format!("{}: {head}: {e}", n + 1)),
            Err(_) => {}
        }
    }
    refused
}

/// The projects of the scenes, as today's engine makes them.
pub fn made(name: &str) -> Session {
    let mut linked = session();
    assert_eq!(run(&mut linked, "linked"), [""; 0]);
    let mut s = session();
    s.files.give("fixture/linked.bimcraft", linked.model.to_json().unwrap().into_bytes());
    let refused = run(&mut s, name);
    assert!(refused.is_empty(), "{name}: today's engine refused\n{}", refused.join("\n"));
    s
}
