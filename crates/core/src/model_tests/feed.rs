//! `feed`'s tests that drive the Session: what a renderer of light reads is what the 3D view shows.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use crate::engine::Session;
use crate::feed::*;
use crate::graphics::Look;
use crate::view3d::Scene;

/// A feed taken apart: what it says, and its numbers.
fn parts(bytes: &[u8]) -> (Value, Vec<u8>) {
    assert_eq!(&bytes[..8], MARK);
    let n = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    assert_eq!((12 + n) % 4, 0, "the numbers are 4-byte aligned");
    (serde_json::from_slice(&bytes[12..12 + n]).unwrap(), bytes[12 + n..].to_vec())
}

fn number(v: &Value) -> usize {
    v.as_u64().unwrap() as usize
}

/// One who reads feeds, one after another, and keeps what they come to.
#[derive(Default)]
struct Reader {
    /// By key: its corners and normals, its triangles, its parts.
    shapes: BTreeMap<usize, (Vec<[f64; 3]>, Vec<[usize; 3]>, Vec<[usize; 3]>)>,
    materials: BTreeMap<usize, Value>,
    items: BTreeMap<u64, Value>,
}

/// Each element's triangles where they stand, metres, and what each is made of.
type Read = BTreeMap<u64, Vec<([[f64; 3]; 3], Value)>>;

impl Reader {
    fn take(&mut self, bytes: &[u8]) -> Value {
        let (said, numbers) = parts(bytes);
        let f = |at: usize| f64::from(f32::from_le_bytes(numbers[at..at + 4].try_into().unwrap()));
        let u = |at: usize| u32::from_le_bytes(numbers[at..at + 4].try_into().unwrap()) as usize;
        for m in said["materials"].as_array().unwrap() {
            let mut m = m.clone();
            let key = m.as_object_mut().unwrap().remove("key").unwrap();
            self.materials.insert(number(&key), m);
        }
        for s in said["shapes"].as_array().unwrap() {
            let (at, corners) = (number(&s["at"]), number(&s["corners"]));
            for k in corners..corners * 2 {
                assert!(((0..3).map(|q| f(at + (k * 3 + q) * 4).powi(2)).sum::<f64>() - 1.0).abs() < 1e-3, "a unit normal at every corner");
            }
            let p = (0..corners).map(|k| std::array::from_fn(|q| f(at + (k * 3 + q) * 4))).collect();
            let t = (0..number(&s["triangles"])).map(|t| std::array::from_fn(|c| u(at + corners * 24 + (t * 3 + c) * 4))).collect();
            let parts = s["parts"].as_array().unwrap().iter().map(|p| std::array::from_fn(|k| number(&p[k]))).collect();
            assert!(self.shapes.insert(number(&s["key"]), (p, t, parts)).is_none(), "a key is one shape's for ever");
        }
        for id in said["gone"].as_array().unwrap() {
            assert!(self.items.remove(&id.as_u64().unwrap()).is_some(), "only what was there is gone");
        }
        for i in said["items"].as_array().unwrap() {
            self.items.insert(i["id"].as_u64().unwrap(), i.clone());
        }
        // (What nobody uses is forgotten: were it needed again, it would have to be sent again.)
        let used: BTreeSet<usize> = self.items.values().map(|i| number(&i["shape"])).collect();
        self.shapes.retain(|key, _| used.contains(key));
        said
    }

    fn read(&self) -> Read {
        let mut out = BTreeMap::new();
        for (id, i) in &self.items {
            let (p, t, parts) = &self.shapes[&number(&i["shape"])];
            let to: Option<[[f64; 3]; 4]> = i.get("to").map(|t| serde_json::from_value(t.clone()).unwrap());
            let place = |p: [f64; 3]| to.map_or(p, |[x, y, z, o]| std::array::from_fn(|q| x[q] * p[0] + y[q] * p[1] + z[q] * p[2] + o[q]));
            let mine = parts.iter().flat_map(|[m, first, n]| t[*first..first + n].iter().map(|t| (t.map(|c| place(p[c])), self.materials[m].clone()))).collect();
            out.insert(*id, mine);
        }
        out
    }
}

fn read(bytes: &[u8]) -> (Value, Read) {
    let mut r = Reader::default();
    (r.take(bytes), r.read())
}

fn area(t: &[[f64; 3]; 3]) -> f64 {
    let (a, b): ([f64; 3], [f64; 3]) = (std::array::from_fn(|k| t[1][k] - t[0][k]), std::array::from_fn(|k| t[2][k] - t[0][k]));
    let n = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    n.iter().map(|x| x * x).sum::<f64>().sqrt() / 2.0
}

#[test]
fn a_feed_holds_every_element_the_view_shows_where_it_stands() {
    let mut s = Session::new();
    s.script(crate::sample::SAMPLE).unwrap();
    let (said, got) = read(&feed(&s.model).unwrap().bytes);
    let origin: [f64; 3] = serde_json::from_value(said["origin"].clone()).unwrap();
    let mut want: BTreeMap<u64, (f64, [f64; 3], [f64; 3])> = BTreeMap::new();
    for f in Scene::new(&s.model).facets(&Look::of_3d(&s.model)) {
        let t = f.corners.map(|p| [p[0] / 1000.0 - origin[0], p[2] / 1000.0 - origin[1], -p[1] / 1000.0 - origin[2]]);
        let w = want.entry(f.owner).or_insert((0.0, [f64::MAX; 3], [f64::MIN; 3]));
        w.0 += area(&t);
        for p in t {
            for k in 0..3 {
                w.1[k] = w.1[k].min(p[k]);
                w.2[k] = w.2[k].max(p[k]);
            }
        }
    }
    assert_eq!(got.keys().collect::<Vec<_>>(), want.keys().collect::<Vec<_>>());
    for (id, (all, lo, hi)) in want {
        let mine = &got[&id];
        let sum: f64 = mine.iter().map(|(t, _)| area(t)).sum();
        assert!((sum - all).abs() < 1e-3 * all.max(1.0), "element {id}: {sum} m2 for {all}");
        for k in 0..3 {
            let (a, b) = mine.iter().flat_map(|(t, _)| t).fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p[k]), b.max(p[k])));
            assert!((a - lo[k]).abs() < 1e-3 && (b - hi[k]).abs() < 1e-3, "element {id} lies {a}..{b} along {k} for {}..{}", lo[k], hi[k]);
        }
    }
}

#[test]
fn copies_are_held_once_and_a_material_without_a_texture_is_named() {
    let mut s = Session::new();
    s.script(crate::sample::SAMPLE).unwrap();
    let (before, _) = parts(&feed(&s.model).unwrap().bytes);
    let level = s.model.levels()[0].1.name.clone();
    for (k, angle) in [0.0, 30.0, 215.0].into_iter().enumerate() {
        s.execute("component", &json!({"family": "Chair", "at": [20_000.0 + 1_000.0 * k as f64, 5_000.0], "level": level, "angle": angle})).unwrap();
    }
    let (said, _) = parts(&feed(&s.model).unwrap().bytes);
    let count = |v: &Value, k: &str| v[k].as_array().unwrap().len();
    assert_eq!(count(&said, "items"), count(&before, "items") + 3);
    let chairs: Vec<_> = said["items"].as_array().unwrap().iter().filter(|i| i["family"] == "Chair").collect();
    assert!(chairs.len() >= 3 && chairs.iter().all(|i| i["shape"] == chairs[0]["shape"] && i["to"].is_array() && i["category"] == "furniture"));
    let plain = said["materials"].as_array().unwrap().iter().filter(|m| m["named"] == true).filter(|m| s.model.materials[m["name"].as_str().unwrap()].texture.is_none()).count();
    assert!(plain > 0, "a material that is only a colour goes by its name");
}

#[test]
fn a_feed_of_changes_over_the_one_before_is_the_whole_made_fresh() {
    let mut s = Session::new();
    s.script(crate::sample::SAMPLE).unwrap();
    let (mut feeder, mut reader) = (Feeder::default(), Reader::default());
    let mut next = |s: &Session| {
        let said = reader.take(&feeder.next(&s.model, &Scene::new(&s.model), &Look::of_3d(&s.model)).unwrap().bytes);
        let (fresh, want) = read(&feed(&s.model).unwrap().bytes);
        // (Each origin is its first feed's.)
        let origin = |v: &Value| serde_json::from_value::<[f64; 3]>(v["origin"].clone()).unwrap();
        let (a, b) = (origin(&said), origin(&fresh));
        let got = reader.read();
        assert_eq!(got.keys().collect::<Vec<_>>(), want.keys().collect::<Vec<_>>());
        for (id, mine) in &got {
            assert_eq!(mine.len(), want[id].len(), "element {id}'s triangles");
            let sorted = |v: &[([[f64; 3]; 3], Value)], o: [f64; 3]| {
                let mut v: Vec<_> = v.iter().map(|(t, m)| (t.map(|p| std::array::from_fn::<i64, 3, _>(|k| ((p[k] + o[k]) * 1e3).round() as i64)), m.to_string())).collect();
                v.sort();
                v
            };
            for ((t, m), (u, n)) in sorted(mine, a).iter().zip(&sorted(&want[id], b)) {
                assert!(t.iter().flatten().zip(u.iter().flatten()).all(|(x, y)| (x - y).abs() <= 1), "element {id}: {t:?} for {u:?}");
                assert_eq!(m, n);
            }
        }
        said
    };
    let count = |v: &Value, k: &str| v[k].as_array().unwrap().len();
    let all = next(&s);
    assert!(all["whole"] == true && count(&all, "items") > 20);
    let still = next(&s);
    assert!(still["whole"] == false && ["items", "shapes", "materials", "gone"].iter().all(|k| count(&still, k) == 0), "nothing changed, nothing is sent");

    let level = s.model.levels()[0].1.name.clone();
    let chair = s.execute("component", &json!({"family": "Chair", "at": [20_000.0, 5_000.0], "level": level, "angle": 40.0})).unwrap()["id"].as_u64().unwrap();
    let said = next(&s);
    assert_eq!((count(&said, "items"), count(&said, "shapes")), (1, 0), "a copy of what is there is only its place");

    // Another colour of a material is that material alone; one added before it in the library changes nothing that is made of it.
    s.execute("material", &json!({"name": "Timber", "color": [40, 90, 60]})).unwrap();
    let said = next(&s);
    assert_eq!((count(&said, "items"), count(&said, "shapes"), count(&said, "materials")), (0, 0, 1));
    s.execute("material", &json!({"name": "AAA first of all", "color": [1, 2, 3]})).unwrap();
    let said = next(&s);
    assert_eq!((count(&said, "items"), count(&said, "shapes")), (0, 0));

    s.execute("delete", &json!({"ids": [chair]})).unwrap();
    let said = next(&s);
    assert_eq!((count(&said, "items"), said["gone"].clone()), (0, json!([chair])));

    let wall = *s.model.elements.iter().find(|(_, e)| e.category() == "wall").unwrap().0;
    s.execute("move", &json!({"ids": [wall], "by": [250.0, 250.0]})).unwrap();
    let said = next(&s);
    let sent: Vec<&Value> = said["items"].as_array().unwrap().iter().collect();
    assert!(sent.iter().any(|i| i["id"].as_u64() == Some(wall)) && sent.len() < count(&all, "items"), "{} of {} sent", sent.len(), count(&all, "items"));
    assert!(sent.iter().all(|i| i["category"] != "furniture"), "what stands free of the wall is not sent again");
    let moved = sent.len();
    s.execute("move", &json!({"ids": [wall], "by": [-250.0, -250.0]})).unwrap();
    assert_eq!(count(&next(&s), "items"), moved, "back where it was: as many again, their shapes with them");
}
