//! The model as a renderer of light takes it: every surface with what it is made of, copies held once, where the building
//! stands on the earth, its rooms and its cameras. What the realistic view walks through and what a final picture is made of
//! are both this (arqiflow's `2026-12-29-realistic-view-in-the-editor-design.md`).
//!
//! It is made from the 3D view's own [`Scene`], so what the view hides is not in it. Metres, y up: a point `(x, y, z)` mm is at
//! `(x, z, -y)` thousandths, less the feed's `origin`, which keeps a building on its survey grid near zero, where a card's
//! numbers are fine.
//!
//! **The file** is `ARQFEED1`, the length of its JSON (4 bytes, little end first), the JSON, zeros to a multiple of 4, then the
//! shapes' numbers: for each shape its corners' positions (3 `f32` each), their normals (3 each), then its triangles (3 `u32`
//! each, counted from the shape's own first corner). The JSON:
//!
//! | | |
//! |---|---|
//! | `whole` | whether it is all there is, or what changed since the feed before ([`Feeder`]) |
//! | `origin` | what was taken from every point, metres, in the feed's own axes; the same in every feed of one feeder |
//! | `place` | `latitude`, `longitude` (left out where the project's grid is not known), `north`: degrees true north is turned from the plan's up |
//! | `materials` | each `key`, `name`, whether the project `named` it, and its surface ([`crate::appearance::Surface`]); a key sent again is that material changed |
//! | `shapes` | each `key`, `at` (its first byte after the JSON), `corners`, `triangles`, and `parts`: `[material's key, first triangle, how many]` |
//! | `items` | each element's `id`, `category` (a component's is its family's, with its `family` and `type`), its shape's key and, for a copy, `to`: the columns of its place; an id sent again is that element in place of what it was |
//! | `gone` | the elements that are no more, or no more shown |
//! | `levels`, `rooms`, `cameras` | to walk from, and to look from |
//!
//! A key is never given to another thing. A shape no element uses after a feed is forgotten by both: should it come back, it comes
//! as a new one.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::hash::{Hash, Hasher};

use rayon::prelude::*;
use serde_json::{Value, json};

use crate::appearance::{Appearance, Class, Surface};
use crate::geom::v3::{P3, cross, dot, sub, unit};
use crate::graphics::Look;
use crate::model::{Element, Id, Material, Model};
use crate::prim::Rgb;
use crate::view3d::Scene;

/// What the file begins with.
pub const MARK: &[u8; 8] = b"ARQFEED1";

/// What a feed holds, for the one who asked.
pub struct Feed {
    pub bytes: Vec<u8>,
    /// How many elements and shapes are in it.
    pub items: usize,
    pub shapes: usize,
    /// How many triangles the view shows in all, a copy's counted again.
    pub triangles: usize,
}

/// What a triangle is made of: a material of the library by its name, or, where nothing names one, how it is shaded in a thing
/// of its category.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Made {
    Of(String),
    Shaded(&'static str, [u8; 3], u8),
}

/// A shape's numbers, and its triangles by what they are made of.
struct Shape {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    indices: Vec<u32>,
    parts: Vec<(Made, u32, u32)>,
}

/// A direction in the feed's axes.
fn turned(p: P3) -> [f64; 3] {
    [p[0], p[2], -p[1]]
}

impl Shape {
    /// `corners` (mm, the model's axes) less `origin` (metres, the feed's), each triangle with its corners' normals. Corners that agree are one.
    fn of(tris: &[([P3; 3], [P3; 3], Made)], origin: [f64; 3]) -> Shape {
        let mut by: BTreeMap<&Made, Vec<usize>> = BTreeMap::new();
        for (i, (p, _, made)) in tris.iter().enumerate() {
            let n = cross(sub(p[1], p[0]), sub(p[2], p[0]));
            // (Nothing to see of a triangle with no area, and a ray meets it badly.)
            if dot(n, n) > 1e-6 {
                by.entry(made).or_default().push(i);
            }
        }
        let mut out = Shape { positions: vec![], normals: vec![], indices: vec![], parts: vec![] };
        let mut known: HashMap<[u32; 6], u32> = HashMap::new();
        for (made, which) in by {
            let first = (out.indices.len() / 3) as u32;
            for i in &which {
                let (corners, normals, _) = &tris[*i];
                for (p, n) in corners.iter().zip(normals) {
                    let (p, n) = (turned(*p), turned(*n));
                    let p: [f32; 3] = std::array::from_fn(|k| (p[k] / 1000.0 - origin[k] + 0.0) as f32);
                    let n: [f32; 3] = std::array::from_fn(|k| (n[k] + 0.0) as f32);
                    let key = [p[0], p[1], p[2], n[0], n[1], n[2]].map(f32::to_bits);
                    let at = *known.entry(key).or_insert_with(|| {
                        out.positions.push(p);
                        out.normals.push(n);
                        (out.positions.len() - 1) as u32
                    });
                    out.indices.push(at);
                }
            }
            out.parts.push((made.clone(), first, which.len() as u32));
        }
        out
    }

    fn write(&self, out: &mut Vec<u8>) {
        for v in self.positions.iter().chain(&self.normals).flatten() {
            out.extend(v.to_le_bytes());
        }
        for i in &self.indices {
            out.extend(i.to_le_bytes());
        }
    }
}

/// What is said of a surface, as its own fields are named; what is not so is left out.
fn said(s: &Surface) -> Value {
    let mut v = json!({
        "class": s.class.map(|c| c.name()), "color": s.color, "roughness": s.roughness, "metalness": s.metalness, "ior": s.ior,
        "transmission": s.transmission, "thin": s.thin, "tint_distance": s.tint_distance, "glow": s.glow, "coat": s.coat,
        "coat_roughness": s.coat_roughness, "sheen": s.sheen, "translucency": s.translucency, "tile": s.tile, "relief": s.relief,
        "maps": s.maps,
    });
    if let Some(o) = v.as_object_mut() {
        o.retain(|_, x| !x.is_null() && !x.as_object().is_some_and(|o| o.is_empty()));
    }
    v
}

/// The feed of what the default 3D view shows of `m`.
pub fn feed(m: &Model) -> Result<Feed, String> {
    Feeder::default().next(m, &Scene::new(m), &Look::of_3d(m))
}

/// What one reader has been given: the first feed of it is whole, and each after it what is other than in the one before.
#[derive(Default)]
pub struct Feeder {
    /// The feed's origin, metres, once the first is made.
    origin: Option<[f64; 3]>,
    /// Each element's as last sent: its shape's key, its place, its triangles' mark.
    items: HashMap<Id, u64>,
    shapes: HashMap<u64, usize>,
    materials: HashMap<Made, (usize, Value)>,
    /// The next key of a shape.
    next: usize,
    /// What each element's triangles came to, by which making of them it was, as the view looked then: only those made again
    /// since are gone through.
    found: HashMap<Id, (u64, Found)>,
    look: Option<Look>,
}

/// What an element's triangles come to for a feed.
#[derive(Clone, Copy)]
struct Found {
    /// Its shape's mark.
    shape: u64,
    /// How many of them the view shows, and the box round those.
    shown: usize,
    bounds: Option<[P3; 2]>,
    /// Whether it is its family's shape set down again.
    copy: bool,
}

fn grown(bounds: Option<[P3; 2]>, p: P3) -> Option<[P3; 2]> {
    let [lo, hi] = bounds.unwrap_or([p, p]);
    Some([std::array::from_fn(|k| lo[k].min(p[k])), std::array::from_fn(|k| hi[k].max(p[k]))])
}

/// A mark of what it is given, the same for the same: not for keeping, another program's may be another.
fn mark(of: impl Hash) -> u64 {
    let mut h = std::hash::DefaultHasher::new();
    of.hash(&mut h);
    h.finish()
}

fn bits(p: P3) -> [u64; 3] {
    p.map(f64::to_bits)
}

impl Feeder {
    /// The feed that brings a reader of the feeds before it to `scene`, `m`'s, as `look` shows it.
    pub fn next(&mut self, m: &Model, scene: &Scene, look: &Look) -> Result<Feed, String> {
        let plain = look.is_plain();
        let shows = |i: usize| {
            let t = &scene.tris[i];
            (plain || look.shows_part(t.owner, t.part)) && look.draws_vis(t.vis)
        };
        // (A library's place for a material moves when another is added: it is known by its name.)
        let names: Vec<&String> = m.materials.iter().map(|(name, _)| name).collect();
        let named: Vec<u64> = names.iter().map(mark).collect();

        // Each element's shape: a copy's is its family's, held once for each way its triangles are made; another's its own.
        let placed: HashMap<usize, &crate::component_geometry::ComponentInstance> = scene.placements.iter().map(|(at, c)| (*at, c)).collect();
        if self.look.as_ref() != Some(look) {
            self.found.clear();
            self.look = Some(look.clone());
        }
        let found: Vec<Found> = scene
            .spans
            .par_iter()
            .map(|s| {
                if let Some((_, was)) = self.found.get(&s.id).filter(|(made, _)| *made == s.made.0) {
                    return *was;
                }
                let shown = s.at.clone().filter(|i| shows(*i)).count();
                let bounds = s.at.clone().filter(|i| shows(*i)).flat_map(|i| scene.tris[i].p).fold(None, grown);
                let copy = placed.get(&s.at.start).copied().filter(|c| shown == s.at.len() && c.solid());
                // (By its material's name: another colour of it is not another shape.)
                let of = |i: usize| {
                    let t = &scene.tris[i];
                    let name = (t.texture() as usize).checked_sub(1).and_then(|k| named.get(k)).copied();
                    (name, if name.is_some() { (0, 0, 0, 0) } else { (t.color.0, t.color.1, t.color.2, t.clearness()) })
                };
                let shape = match copy {
                    // (Its family's shape by its own corners: a family changed is another shape.)
                    Some(c) => mark((scene.shapes[c.shape].iter().map(|t| t.map(bits)).collect::<Vec<_>>(), s.at.clone().map(of).collect::<Vec<_>>())),
                    None => mark(s.at.clone().filter(|i| shows(*i)).map(|i| (scene.tris[i].p.map(bits), of(i))).collect::<Vec<_>>()),
                };
                Found { shape, shown, bounds, copy: copy.is_some() }
            })
            .collect();
        self.found = scene.spans.iter().zip(&found).map(|(s, f)| (s.id, (s.made.0, *f))).collect();
        let bounds = found.iter().filter_map(|f| f.bounds).flatten().fold(None, grown);
        let whole = self.origin.is_none();
        if whole && bounds.is_none() {
            return Err("the 3D view shows nothing: draw something, or show again what it hides".into());
        }
        let [lo, hi] = bounds.unwrap_or_default();
        // (A whole number of metres, so that the same place is the same number whatever is drawn within it.)
        let middle = turned([(lo[0] + hi[0]) / 2e3, (lo[1] + hi[1]) / 2e3, 0.0]);
        let origin = *self.origin.get_or_insert([middle[0].round(), 0.0, middle[2].round()]);

        let category = |id: Id| m.elements.get(id).map_or("element", |e| crate::graphics::category_of(m, e));
        // A roof without a material is tiles where it slopes, gravel where it is flat.
        let sloped = |s: &crate::view3d::Span| {
            s.at.clone().any(|i| {
                let p = &scene.tris[i].p;
                (0.17..0.985).contains(&unit(cross(sub(p[1], p[0]), sub(p[2], p[0])))[2].abs())
            })
        };
        let flat: BTreeSet<Id> = scene.spans.iter().filter(|s| category(s.id) == "roof" && !sloped(s)).map(|s| s.id).collect();
        let made = |i: usize| {
            let t = &scene.tris[i];
            // (A view's own colour for an element is a drawing's, not what it is made of.)
            match (t.texture() as usize).checked_sub(1).and_then(|k| names.get(k)) {
                Some(name) => Made::Of((*name).clone()),
                None => {
                    let Rgb(r, g, b) = t.color;
                    let what = if flat.contains(&t.owner) { "flatroof" } else { category(t.owner) };
                    Made::Shaded(what, [r, g, b], t.clearness())
                }
            }
        };
        let normals = |i: usize| -> [P3; 3] {
            let p = &scene.tris[i].p;
            let face = unit(cross(sub(p[1], p[0]), sub(p[2], p[0])));
            let curve = scene.smooth.get(i).and_then(Option::as_deref);
            std::array::from_fn(|k| {
                let n = curve.map_or(face, |n| unit(n[k]));
                if dot(n, n) > 0.5 { n } else { face }
            })
        };

        let (mut items, mut to_make, mut now) = (vec![], vec![], HashMap::with_capacity(self.items.len()));
        let mut used = HashSet::new();
        for (s, Found { shape, shown, copy, .. }) in scene.spans.iter().zip(&found) {
            let (shape, copy) = (*shape, copy.then(|| placed.get(&s.at.start).copied()).flatten());
            if *shown == 0 {
                continue;
            }
            let place = copy.map(|c| {
                let v = |p: P3| turned(p);
                let [a, b, up] = c.axes;
                let at = v(c.at);
                [v(a), v(up), v(b).map(|q| -q), std::array::from_fn(|k| at[k] / 1000.0 - origin[k])]
            });
            let sent = mark((shape, place.map(|p| p.map(bits)), category(s.id)));
            now.insert(s.id, sent);
            used.insert(shape);
            let key = *self.shapes.entry(shape).or_insert_with(|| {
                self.next += 1;
                to_make.push((self.next - 1, s, copy));
                self.next - 1
            });
            if self.items.get(&s.id) == Some(&sent) {
                continue;
            }
            let mut item = json!({ "id": s.id, "category": category(s.id), "shape": key });
            if let Some(p) = place {
                item["to"] = json!(p);
            }
            if let Some(Element::Component(c)) = m.elements.get(s.id) {
                item["family"] = c.family.as_str().into();
                item["type"] = c.type_name.as_str().into();
            }
            items.push(item);
        }
        let gone: Vec<Id> = self.items.keys().filter(|id| !now.contains_key(id)).copied().collect();
        self.items = now;
        self.shapes.retain(|shape, _| used.contains(shape));
        let shapes: Vec<(usize, Shape)> = to_make
            .par_iter()
            .map(|(key, s, copy)| {
                let shape = match copy {
                    Some(c) => {
                        let tris: Vec<_> =
                            s.at.clone().zip(&scene.shapes[c.shape]).map(|(i, p)| (*p, normals(i).map(|n| c.local_normal(n)), made(i))).collect();
                        Shape::of(&tris, [0.0; 3])
                    }
                    None => {
                        let tris: Vec<_> = s.at.clone().filter(|i| shows(*i)).map(|i| (scene.tris[i].p, normals(i), made(i))).collect();
                        Shape::of(&tris, origin)
                    }
                };
                (*key, shape)
            })
            .collect();

        // What they are made of: those not sent before, and those sent that are other now.
        let surface = |made: &Made| {
            let (name, named, surface) = match made {
                Made::Of(name) => (name.clone(), true, m.materials.get(name).map(|x| Appearance::default().surface(name, x))),
                Made::Shaded(what, color, clear) => {
                    let usual = Appearance { class: usual_class(what), ..Appearance::default() };
                    let shaded = Material { color: *color, transparency: *clear, ..Material::default() };
                    (what.to_string(), false, Some(usual.surface(what, &shaded)))
                }
            };
            json!({ "name": name, "named": named, "surface": said(&surface.unwrap_or_else(|| Appearance::default().surface("", &Material::default()))) })
        };
        let mut materials = vec![];
        let new: BTreeSet<&Made> = shapes.iter().flat_map(|(_, s)| s.parts.iter().map(|p| &p.0)).filter(|m| !self.materials.contains_key(m)).collect();
        for (made, (key, was)) in &mut self.materials {
            let is = surface(made);
            if is != *was {
                materials.push((*key, is.clone()));
                *was = is;
            }
        }
        for made in new {
            let (key, is) = (self.materials.len(), surface(made));
            materials.push((key, is.clone()));
            self.materials.insert(made.clone(), (key, is));
        }
        materials.sort_by_key(|(key, _)| *key);
        for (key, of) in &mut materials {
            of["key"] = (*key).into();
        }

        let (mut numbers, mut listed) = (Vec::new(), Vec::with_capacity(shapes.len()));
        for (key, s) in &shapes {
            let parts: Vec<Value> = s.parts.iter().map(|(made, first, count)| json!([self.materials[made].0, first, count])).collect();
            listed.push(json!({ "key": key, "at": numbers.len(), "corners": s.positions.len(), "triangles": s.indices.len() / 3, "parts": parts }));
            s.write(&mut numbers);
        }
        let point = |p: P3| {
            let q = turned(p);
            [q[0] / 1000.0 - origin[0], q[1] / 1000.0, q[2] / 1000.0 - origin[2]]
        };
        let (count, made) = (items.len(), shapes.len());
        let said = json!({
            "whole": whole, "name": m.name, "origin": origin, "place": place(m, [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, 0.0]),
            "box": [point([lo[0], hi[1], lo[2]]), point([hi[0], lo[1], hi[2]])],
            "materials": materials.into_iter().map(|(_, v)| v).collect::<Vec<_>>(), "shapes": listed, "items": items, "gone": gone,
            "levels": m.levels().iter().map(|(_, l)| json!({ "name": l.name, "height": l.elevation / 1000.0 })).collect::<Vec<_>>(),
            "rooms": rooms(m, &point), "cameras": cameras(m, &point),
        });
        let mut text = serde_json::to_vec(&said).map_err(|e| e.to_string())?;
        while !(MARK.len() + 4 + text.len()).is_multiple_of(4) {
            text.push(b' ');
        }
        let mut bytes = Vec::with_capacity(MARK.len() + 4 + text.len() + numbers.len());
        bytes.extend(MARK);
        bytes.extend(u32::try_from(text.len()).map_err(|_| "the project is too large for a feed")?.to_le_bytes());
        bytes.extend(text);
        bytes.extend(numbers);
        let triangles = found.iter().map(|f| f.shown).sum();
        Ok(Feed { bytes, items: count, shapes: made, triangles })
    }
}

/// What a thing of a category is made of where nothing says: what one would see in most buildings. None: nothing usual, a plain dull surface.
fn usual_class(category: &str) -> Option<Class> {
    Some(match category {
        "wall" | "column" => Class::Plaster,
        "ceiling" => Class::Paint,
        "floor" | "ramp" | "stair" | "structuralcolumn" | "footing" => Class::Concrete,
        "door" | "casework" | "furniture" => Class::Wood,
        "railing" | "beam" | "curtainmullion" | "mullion" | "airterminal" | "equipment" | "pipe" | "duct" => Class::Metal,
        "plumbing" | "roof" => Class::Tile,
        "planting" => Class::Plant,
        "toposolid" | "flatroof" => Class::Ground,
        _ => return None,
    })
}

/// Where the building stands on the earth and how it is turned.
fn place(m: &Model, middle: P3) -> Value {
    use crate::coordinates::Frame;
    let mut out = json!({ "north": m.angle_to_true_north() });
    if let Ok([longitude, latitude, _]) = m.frames().convert(middle, Frame::Internal, Frame::Wgs84) {
        out["latitude"] = latitude.into();
        out["longitude"] = longitude.into();
    }
    out
}

/// Each room where a person could stand in it, on its floor.
fn rooms(m: &Model, point: &dyn Fn(P3) -> [f64; 3]) -> Vec<Value> {
    m.elements
        .iter()
        .filter_map(|(id, e)| {
            let Element::Room(r) = e else { return None };
            Some(json!({ "id": id, "name": r.name, "at": point([r.point.0, r.point.1, m.elevation(r.level)]) }))
        })
        .collect()
}

/// The project's cameras: where each stands, what it looks at, how wide it sees, degrees (a lens is known by its film's width, and the height follows
/// the picture's shape), and its settings as the project keeps them, those that are a new camera's left out.
fn cameras(m: &Model, point: &dyn Fn(P3) -> [f64; 3]) -> Vec<Value> {
    m.elements
        .iter()
        .filter_map(|(id, e)| {
            let Element::View3D(v) = e else { return None };
            let (c, lens) = (v.camera?, v.lens()?);
            let wide = crate::camera::field_of_view(lens, &c.physical);
            Some(json!({ "id": id, "name": v.name, "eye": point(c.eye), "at": point(c.target), "wide": wide, "lens": lens, "set": c.physical }))
        })
        .collect()
}
