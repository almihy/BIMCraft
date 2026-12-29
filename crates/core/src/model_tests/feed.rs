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

#[test]
fn a_face_says_where_its_pictures_begin() {
    let mut s = Session::new();
    let ids = |s: &mut Session, script: &str| s.script(script).unwrap();
    ids(&mut s, r#"wall {"points": [[0, 0], [6000, 0]]}"#);
    ids(&mut s, r#"wall {"points": [[0, 9000], [4000, 9000]], "height": 3000, "arc": 90}"#);
    ids(&mut s, r#"floor {"boundary": [[0, 0], [6000, 0], [6000, 4000], [0, 4000]]}"#);
    let of = |s: &Session, category: &str| -> Vec<u64> { s.model.elements.iter().filter(|(_, e)| e.category() == category).map(|(id, _)| *id).collect() };
    let (walls, floor) = (of(&s, "wall"), of(&s, "floor")[0]);
    let mut feeder = Feeder::default();
    let mut next = |s: &Session| {
        let bytes = feeder.next(&s.model, &Scene::new(&s.model), &Look::of_3d(&s.model)).unwrap().bytes;
        parts(&bytes)
    };
    let (said, numbers) = next(&s);
    let origin: [f64; 3] = serde_json::from_value(said["origin"].clone()).unwrap();
    let shape = |said: &Value, id: u64| {
        let key = said["items"].as_array().unwrap().iter().find(|i| i["id"] == id).unwrap()["shape"].clone();
        said["shapes"].as_array().unwrap().iter().find(|x| x["key"] == key).unwrap().clone()
    };
    let near = |v: &Value, want: [f64; 3]| {
        let v: [f64; 3] = serde_json::from_value(v.clone()).unwrap();
        assert!((0..3).all(|k| (v[k] - want[k]).abs() < 1e-5), "{v:?} for {want:?}");
    };
    // A point of the model, mm, where the feed has it.
    let at = |x: f64, y: f64, z: f64| [x / 1000.0 - origin[0], z / 1000.0 - origin[1], -y / 1000.0 - origin[2]];
    let face = |shape: &Value, name: &str| shape["faces"].as_array().unwrap().iter().find(|f| f["face"] == name).unwrap().clone();

    // A straight wall: both sides from the foot of its start; who stands before its outside, to the left of its run, has the start on the right.
    let straight = shape(&said, walls[0]);
    for (name, way) in [("exterior", -1.0), ("interior", 1.0)] {
        let f = face(&straight, name);
        near(&f["origin"], at(0.0, 0.0, 0.0));
        near(&f["along"], [way, 0.0, 0.0]);
        assert!(f.get("angle").is_none() && f.get("round").is_none());
        // Its triangles face the way that makes (normal × along) up.
        let (first, corners, from) = (number(&f["first"]), number(&straight["corners"]), number(&straight["at"]));
        let u = |at: usize| u32::from_le_bytes(numbers[at..at + 4].try_into().unwrap()) as usize;
        let c = u(from + corners * 24 + first * 12);
        let n: [f64; 3] = std::array::from_fn(|k| f64::from(f32::from_le_bytes(numbers[from + corners * 12 + (c * 3 + k) * 4..][..4].try_into().unwrap())));
        assert!((n[2] * way - 1.0).abs() < 1e-3, "{name} faces {n:?}");
    }
    // A curved one goes round its centre, each side at a radius of its own.
    let round = shape(&said, walls[1]);
    let (out, inside) = (face(&round, "exterior"), face(&round, "interior"));
    let r = |f: &Value| f["round"]["radius"].as_f64().unwrap();
    assert!((r(&out) - r(&inside)).abs() > 0.05 && ((r(&out) + r(&inside)) / 2.0 - 4.0 / 2f64.sqrt()).abs() < 0.3, "{out} {inside}");
    near(&out["round"]["at"], at(2000.0, 11_000.0, 0.0));
    // A part's triangles lie together, the faces' within them.
    for s in said["shapes"].as_array().unwrap() {
        let all: usize = s["parts"].as_array().unwrap().iter().map(|p| number(&p[2])).sum();
        assert_eq!(all, number(&s["triangles"]));
        for f in s["faces"].as_array().into_iter().flatten() {
            let (a, n) = (number(&f["first"]), number(&f["count"]));
            assert!(s["parts"].as_array().unwrap().iter().any(|p| number(&p[1]) <= a && a + n <= number(&p[1]) + number(&p[2])), "{f} in {}", s["parts"]);
        }
    }

    // A floor's top by its pattern; aligned otherwise it is sent again, and nothing else is.
    let top = face(&shape(&said, floor), "top");
    near(&top["origin"], at(0.0, 0.0, 0.0));
    near(&top["along"], [1.0, 0.0, 0.0]);
    s.execute("modify", &json!({"id": floor, "pattern_origin": [250, 100], "pattern_angle": 15})).unwrap();
    let (said, _) = next(&s);
    assert_eq!((said["items"].as_array().unwrap().len(), said["shapes"].as_array().unwrap().len()), (1, 1));
    let top = face(&shape(&said, floor), "top");
    near(&top["origin"], at(250.0, 100.0, 0.0));
    assert_eq!(top["angle"], 15.0);
}

#[test]
fn a_bounded_room_says_its_edge_in_a_whole_feed() {
    let mut s = Session::new();
    s.script(r#"wall {"points": [[0, 0], [6000, 0], [6000, 4000], [0, 4000], [0, 0]]}
        room {"point": [3000, 2000], "name": "Lobby"}
        room {"point": [20000, 2000], "name": "Yard"}"#).unwrap();
    let mut feeder = Feeder::default();
    let mut rooms = |s: &Session| parts(&feeder.next(&s.model, &Scene::new(&s.model), &Look::of_3d(&s.model)).unwrap().bytes).0["rooms"].as_array().unwrap().clone();
    let of = |rooms: &[Value], name: &str| rooms.iter().find(|r| r["name"] == name).unwrap().clone();
    let first = rooms(&s);
    let (lobby, yard) = (of(&first, "Lobby"), of(&first, "Yard"));
    let edge: Vec<[f64; 3]> = serde_json::from_value(lobby["outline"].clone()).unwrap();
    let at: [f64; 3] = serde_json::from_value(lobby["at"].clone()).unwrap();
    // Its floor, 6 by 4 m less the walls, round the point it is named at.
    let span = |k: usize| edge.iter().map(|p| p[k]).fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
    let ((x0, x1), (z0, z1)) = (span(0), span(2));
    assert!(x0 < at[0] && at[0] < x1 && z0 < at[2] && at[2] < z1 && edge.iter().all(|p| (p[1] - at[1]).abs() < 1e-9));
    assert!((5.0..6.01).contains(&(x1 - x0)) && (3.0..4.01).contains(&(z1 - z0)), "{} by {}", x1 - x0, z1 - z0);
    assert!(yard.get("outline").is_none(), "no walls round it");
    assert!(of(&rooms(&s), "Lobby").get("outline").is_none(), "an edit does not wait for it");
}
