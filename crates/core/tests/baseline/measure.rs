//! What a project holds, as flat names and numbers (`counts/wall`, `figures/floor/area_m2`, `mesh/roof/area`), so that two
//! versions' can be compared. The published engines' own were measured the same way, by a script outside this repository.
//! `src/convert_tests.rs` measures by it too, so it names the engine's modules by `super`, as `record.rs` does.
use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::engine::Session;
use super::gltf;
use super::model::Model;

pub type Figures = BTreeMap<String, f64>;

/// The numbers under `v`, each by its path.
pub fn flat(at: &str, v: &Value, out: &mut Figures) {
    let mut under = |k: String, x: &Value| flat(&if at.is_empty() { k } else { format!("{at}/{k}") }, x, out);
    match v {
        Value::Object(o) => o.iter().for_each(|(k, x)| under(k.clone(), x)),
        Value::Array(a) => a.iter().enumerate().for_each(|(k, x)| under(k.to_string(), x)),
        Value::Number(n) => {
            out.insert(at.to_string(), n.as_f64().unwrap());
        }
        _ => {}
    }
}

/// Whether two figures are the same: counts exactly, the rest to a thousandth of them or the rounding of what was summed.
pub fn same(key: &str, a: f64, b: f64) -> bool {
    if key.starts_with("counts/") || key.starts_with("library/") || key.ends_with("/elements") {
        a == b
    } else {
        (a - b).abs() <= 0.02_f64.max(a.abs() * 1e-3)
    }
}

pub fn of(m: &Model) -> Figures {
    let mut out = Figures::new();
    let mut add = |k: String, by: f64| *out.entry(k).or_insert(0.0) += by;
    let mut s = Session::new();
    s.model = std::sync::Arc::new(m.clone());
    let mut kinds: Vec<&str> = m.elements.values().map(|e| e.category()).collect();
    kinds.iter().for_each(|k| add(format!("counts/{k}"), 1.0));
    m.library.entries().for_each(|(_, e)| add(format!("library/{}", e.kind), 1.0));
    kinds.sort_unstable();
    kinds.dedup();
    for kind in kinds {
        let r = s.execute("elements", &json!({"category": kind, "limit": 100_000})).unwrap();
        for (k, v) in r["elements"].as_array().unwrap().iter().flat_map(|e| e.as_object().unwrap()) {
            if (k.ends_with("_m2") || k.ends_with("_m3") || k == "length" || k == "weight_kg") && v.is_number() {
                add(format!("figures/{kind}/{k}"), v.as_f64().unwrap());
            }
        }
    }
    if let Ok(e) = gltf::export(&super::link::seen(&s.model)) {
        mesh(&e.bytes, &mut out);
    }
    out
}

/// The 3D by category, read out of the glTF: elements drawn, the area of their triangles (m²) and the box round them (m).
fn mesh(glb: &[u8], out: &mut Figures) {
    let word = |at: usize| u32::from_le_bytes(glb[at..at + 4].try_into().unwrap()) as usize;
    let n = word(12);
    let (j, bin): (Value, &[u8]) = (serde_json::from_slice(&glb[20..20 + n]).unwrap(), &glb[28 + n..]);
    let read = |i: &Value| -> Vec<f64> {
        let a = &j["accessors"][i.as_u64().unwrap() as usize];
        let v = &j["bufferViews"][a["bufferView"].as_u64().unwrap() as usize];
        let parts = if a["type"] == "VEC3" { 3 } else { 1 };
        let size = match a["componentType"].as_u64() {
            Some(5125 | 5126) => 4,
            Some(5123) => 2,
            _ => 1,
        };
        let from = (v["byteOffset"].as_u64().unwrap_or(0) + a["byteOffset"].as_u64().unwrap_or(0)) as usize;
        let step = v["byteStride"].as_u64().map_or(size * parts, |s| s as usize);
        let at = (0..a["count"].as_u64().unwrap() as usize).flat_map(|q| (0..parts).map(move |w| from + q * step + w * size));
        at.map(|p| match a["componentType"].as_u64() {
            Some(5126) => f64::from(f32::from_le_bytes(bin[p..p + 4].try_into().unwrap())),
            Some(5125) => f64::from(u32::from_le_bytes(bin[p..p + 4].try_into().unwrap())),
            Some(5123) => f64::from(u16::from_le_bytes(bin[p..p + 2].try_into().unwrap())),
            _ => f64::from(bin[p]),
        })
        .collect()
    };
    for node in j["nodes"].as_array().unwrap().iter().filter(|n| n["mesh"].is_number()) {
        let at = format!("mesh/{}", node["extras"]["category"].as_str().unwrap_or("?"));
        *out.entry(format!("{at}/elements")).or_insert(0.0) += 1.0;
        let moved = |k: usize| node["translation"][k].as_f64().unwrap_or(0.0);
        for p in j["meshes"][node["mesh"].as_u64().unwrap() as usize]["primitives"].as_array().unwrap() {
            if p["mode"].as_u64().unwrap_or(4) != 4 {
                continue;
            }
            let points = read(&p["attributes"]["POSITION"]);
            let corners = if p["indices"].is_number() { read(&p["indices"]) } else { (0..points.len() / 3).map(|i| i as f64).collect() };
            for t in corners.as_chunks::<3>().0 {
                let [a, b, c] = [0, 1, 2].map(|q| [0, 1, 2].map(|k| points[3 * t[q] as usize + k] + moved(k)));
                let (u, w) = ([0, 1, 2].map(|k| b[k] - a[k]), [0, 1, 2].map(|k| c[k] - a[k]));
                let across = [u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0]];
                *out.entry(format!("{at}/area")).or_insert(0.0) += across.iter().map(|x| x * x).sum::<f64>().sqrt() / 2.0;
                for k in 0..3 {
                    let lo = out.entry(format!("{at}/lo/{k}")).or_insert(f64::MAX);
                    *lo = [a, b, c].iter().map(|p| p[k]).fold(*lo, f64::min);
                    let hi = out.entry(format!("{at}/hi/{k}")).or_insert(f64::MIN);
                    *hi = [a, b, c].iter().map(|p| p[k]).fold(*hi, f64::max);
                }
            }
        }
    }
}
