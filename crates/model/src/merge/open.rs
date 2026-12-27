//! A whole stored model opened: the entries of a room as they were kept ([`Changes`]), put together as the project a file would
//! hold and read by the road a file takes ([`Model::read`]), so that one kept before the conversion is brought to today's shapes
//! by the same code as a file. What cannot be taken in is out of the model and named, never dropped without a word, and never
//! the reason for more to go than what stands on it.

use std::collections::{BTreeMap, BTreeSet};

use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::{Changes, MAX_ENTRY, id_of_project};
use crate::convert::{self, Converting, Line, Origin, Read};
use crate::ids::{BLOCKS, Elements, FIRST_ID, Guid, Id};
use crate::library::Library;
use crate::memory::Budget;
use crate::model::{Element, Model};
use crate::{lenient, sync_settings};

/// What opening a stored model did, beside the model.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Opened {
    /// What bringing it to today's shapes has to say, in words.
    pub notes: Vec<String>,
    /// What this version doesn't know of an entry that is in the model without it.
    pub left_out: Vec<LeftOut>,
    /// The entries that are not in the model.
    pub refused: Vec<Refused>,
    /// Whether it was from before the conversion.
    pub converted: bool,
}

/// A part of an entry left out.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LeftOut {
    /// The entry: an element's GUID, or a key of the settings.
    pub what: String,
    /// Where it was in the element, or in the setting's `entry`, as a JSON pointer.
    pub at: String,
    /// Its JSON.
    pub text: String,
}

/// An entry left out whole.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Refused {
    /// An element's GUID, or a key of the settings (that of the body, where an entry has two).
    pub what: String,
    pub error: String,
    /// The entry as it was given.
    pub text: String,
}

impl Opened {
    /// `{notes, left_out: [{what, at, text}], refused: [{what, error, text}], converted}`.
    pub fn to_json(&self) -> Value {
        serde_json::to_value(self).unwrap_or_default()
    }
}

type Project = BTreeMap<String, Option<String>>;

/// [`open`] of a stored model's text: `{elements: {guid: json}, project: {key: json}, ids: {guid: id}}`, any other key passed over.
/// An element told under what is no GUID is refused as any other that can't be read.
pub fn open_text(text: &str) -> Result<(Model, Opened), String> {
    #[derive(Deserialize)]
    struct Kept {
        #[serde(default)]
        elements: BTreeMap<String, Option<String>>,
        #[serde(default)]
        project: Project,
        #[serde(default)]
        ids: BTreeMap<String, Value>,
    }
    let kept: Kept = serde_json::from_str(text).map_err(|e| format!("it is no stored model: {e}"))?;
    let mut c = Changes { project: kept.project, complete: true, ..Changes::default() };
    let mut nameless = Vec::new();
    for (g, e) in kept.elements {
        match Guid::parse(&g) {
            Some(guid) => drop(c.elements.insert(guid, e)),
            None => nameless.push(Refused { what: g, error: "it is not under an element's GUID".into(), text: e.unwrap_or_default() }),
        }
    }
    c.ids = kept.ids.iter().filter_map(|(g, id)| Some((Guid::parse(g)?, id.as_u64()?))).collect();
    let (m, mut said) = open(&c)?;
    said.refused.splice(0..0, nameless);
    Ok((m, said))
}

/// The model whose entries are `c`, all it has, whether `c` says `complete` or not: those from before the conversion brought to
/// today's shapes, and the whole checked. An error only where `c` holds no project's settings, or says a format this version doesn't
/// read; else there is always a model, and what is not in it is in [`Opened`].
pub fn open(c: &Changes) -> Result<(Model, Opened), String> {
    if c.project.values().all(Option::is_none) {
        return Err("it is no stored model: it holds nothing of a project's settings".into());
    }
    let kept = Kept::of(c)?;
    let mut said = Opened { converted: kept.origin.line != Line::Merged, ..Opened::default() };
    let elements = kept.elements(&mut said);
    let mut project: Project = BTreeMap::new();
    for (k, text) in &c.project {
        match text {
            Some(t) if sync_settings::is_own(k) => said.refused.push(Refused {
                what: k.clone(),
                error: "it is each copy's own, no setting of the project's".into(),
                text: t.clone(),
            }),
            Some(_) => drop(project.insert(k.clone(), text.clone())),
            None => {}
        }
    }

    // All of it at once; where a setting stops the reader, the settings are sifted, and all that is left is read.
    let again = || kept.elements(&mut Opened::default());
    let mut read = match kept.read(&project, elements) {
        Ok(read) => read,
        Err(_) => {
            kept.sift(&mut project, &mut said, false);
            kept.read(&project, again())?
        }
    };
    // The whole must hold too. The settings are asked apart from the elements, which are held against them.
    if read.model.check().is_err() {
        if bare(&read.model, Elements::new()).check().is_err() {
            kept.sift(&mut project, &mut said, true);
            read = kept.read(&project, again())?;
        }
        kept.sound(&mut read, &mut said)?;
    }
    said.refused.append(&mut read.refused);
    said.left_out.append(&mut read.left_out);
    said.notes.append(&mut read.notes);
    said.refused.sort_by(|a, b| a.what.cmp(&b.what));
    Ok((read.model, said))
}

/// The id a project's own count is at, past those of `ids` it gave: none from the blocks pages are given ([`BLOCKS`] up), which a
/// server counts, and would give again.
fn next_of<'a>(ids: impl Iterator<Item = &'a Id>) -> Id {
    ids.filter(|id| **id < BLOCKS).max().map_or(FIRST_ID, |id| id + 1)
}

/// `m` with `elements` in place of its own, and the library that goes with them.
fn bare(m: &Model, elements: Elements) -> Model {
    let mut out = sync_settings::without_elements(m);
    out.elements = elements;
    out.sync_library_stable();
    out
}

/// What a stored model is read by.
struct Kept<'a> {
    c: &'a Changes,
    origin: Origin,
    /// A project of nothing, with its `uid`: what the settings are taken into.
    empty: Model,
}

/// A stored model as it was read.
struct Got {
    model: Model,
    notes: Vec<String>,
    left_out: Vec<LeftOut>,
    refused: Vec<Refused>,
}

impl<'a> Kept<'a> {
    fn of(c: &'a Changes) -> Result<Kept<'a>, String> {
        let told = |k: &str| c.project.get(k).and_then(Option::as_deref);
        let mut says = Map::new();
        for k in ["format", "lineage", "upstream"] {
            if let Some(text) = told(k) {
                says.insert(k.into(), serde_json::from_str(text).map_err(|e| format!("its `{k}` is not readable: {e}"))?);
            }
        }
        let mut empty = Model::new("");
        empty.uid = told("uid").and_then(|t| t.trim().parse().ok()).unwrap_or(0);
        empty.library = Library::default();
        empty.elements = Elements::new();
        Ok(Kept { c, origin: convert::origin_of_entries(&Value::Object(says))?, empty })
    }

    /// The text `what`, a GUID or a key, was told with.
    fn text(&self, what: &str) -> String {
        let element = Guid::parse(what).and_then(|g| self.c.elements.get(&g));
        element.or_else(|| self.c.project.get(what)).cloned().flatten().unwrap_or_default()
    }

    /// The elements as JSON, each by the id it goes under: the one it is told, or where it is told none, or one that another has,
    /// the next free after them all, in the order of the GUIDs. Those that are no element's JSON at all go in `said`.
    fn elements(&self, said: &mut Opened) -> Vec<(Id, Guid, Value)> {
        let mut read = Vec::new();
        for (g, text) in &self.c.elements {
            let Some(text) = text else { continue };
            let wrong = if g.pending().is_some() {
                "it is not under an element's GUID".to_string()
            } else if text.len() >= MAX_ENTRY {
                format!("too large ({} bytes)", text.len())
            } else {
                match serde_json::from_str::<Value>(text) {
                    // Each copy's own, made again where it is shown: never told, and nothing of the model's.
                    Ok(v) if v["category"] == "link" && v["path"].as_str().is_some_and(|p| p.starts_with(crate::link::FROM_TEXT)) => {
                        said.left_out.push(LeftOut { what: g.to_string(), at: String::new(), text: text.clone() });
                        continue;
                    }
                    Ok(v) if v.is_object() => {
                        read.push((*g, v));
                        continue;
                    }
                    Ok(_) => "not an element: it is no JSON object".into(),
                    Err(e) => format!("not an element: {e}"),
                }
            };
            said.refused.push(Refused { what: g.to_string(), error: wrong, text: text.clone() });
        }
        let mut held = BTreeSet::new();
        let ids: Vec<Option<Id>> =
            read.iter().map(|(g, _)| self.c.ids.get(g).copied().filter(|id| id_of_project(*id) && held.insert(*id))).collect();
        let mut next = next_of(held.iter());
        let mut out = Vec::with_capacity(read.len());
        for ((g, v), id) in read.into_iter().zip(ids) {
            let id = id.unwrap_or_else(|| {
                next += 1;
                next - 1
            });
            out.push((id, g, v));
        }
        out
    }

    /// The settings `project` as a file has them, and the library; what taking them in has to say goes in `notes`.
    fn settings(&self, project: &Project, notes: &mut Vec<String>) -> Result<(Map<String, Value>, Library), String> {
        let mut map = Map::new();
        let done = sync_settings::apply(&self.empty, &mut map, project, true)?;
        // What a file always says.
        map.entry("name").or_insert_with(|| json!(""));
        map.entry("uid").or_insert_with(|| json!(self.empty.uid));
        for (k, n) in [("format", self.origin.format), ("upstream", self.origin.up_from)] {
            map.insert(k.into(), json!(n));
        }
        map.insert("lineage".into(), json!(if self.origin.line == Line::Merged { convert::LINEAGE } else { "" }));
        notes.extend(done.fixes.iter().map(|(k, now)| {
            let what = sync_settings::label_of(k).unwrap_or_default();
            let named = |t: &str| serde_json::from_str::<String>(t).unwrap_or_default();
            match now {
                Some(now) => format!("{what} `{}`: a second of that name, `{}` now", named(&self.text(k)), named(now)),
                None => format!("{what} `{k}` has no name: it is what is left of one taken out, and is left out"),
            }
        }));
        notes.extend(sync_settings::nested_filled(&mut map, &|| None));
        Ok((map, done.library))
    }

    /// `library` with its entries numbered past the numbers that the parts of what is told have (a type's layer, a family's form, a
    /// sketch's line): those are kept, so that a model kept and opened again says what it said.
    fn numbered(library: &Library, map: &Map<String, Value>, elements: &[(Id, Guid, Value)]) -> Result<Library, String> {
        fn numbers(v: &Value, out: &mut BTreeSet<Id>) {
            match v {
                Value::Object(o) => {
                    if o.contains_key("guid") {
                        out.extend(o.get("id").and_then(Value::as_u64));
                    }
                    o.values().for_each(|v| numbers(v, out));
                }
                Value::Array(a) => a.iter().for_each(|v| numbers(v, out)),
                _ => {}
            }
        }
        let mut held: BTreeSet<Id> = elements.iter().map(|(id, ..)| *id).collect();
        map.values().chain(elements.iter().map(|(.., v)| v)).for_each(|v| numbers(v, &mut held));
        let entries = library.entries().rev().map(|(_, e)| (None, e.clone())).collect();
        Library::default().rebuilt(entries, &|id| !held.contains(&id))
    }

    /// The model of `project` and `elements`, by the road a file takes. An error is a setting's: an element that can't be read is
    /// refused alone.
    fn read(&self, project: &Project, elements: Vec<(Id, Guid, Value)>) -> Result<Got, String> {
        let mut notes = Vec::new();
        let (mut map, library) = self.settings(project, &mut notes)?;
        let library = Self::numbered(&library, &map, &elements)?;
        map.insert("library".into(), serde_json::to_value(&library).map_err(|e| e.to_string())?);
        let (mut refused, mut left_out) = (Vec::new(), Vec::new());
        let mut guids: BTreeMap<Id, Guid> = BTreeMap::new();
        let mut es = Map::new();
        // Free of the elements' own ids and of the library's.
        let mut next = next_of(elements.iter().map(|(id, ..)| id));
        for (mut id, g, mut v) in elements {
            if let Some((_, e)) = library.by_guid(g) {
                let error = format!("{} `{}` has its GUID", e.kind.label(), e.name);
                refused.push(Refused { what: g.to_string(), error, text: self.text(&g.to_string()) });
                continue;
            }
            if library.taken(id) {
                while library.taken(next) {
                    next += 1;
                }
                id = next;
                next += 1;
            }
            v["guid"] = json!(g);
            guids.insert(id, g);
            es.insert(id.to_string(), v);
        }
        map.insert("next_id".into(), json!(next));
        map.insert("elements".into(), Value::Object(es));
        let mut v = Value::Object(map);
        let said = {
            let _held = (self.origin.line != Line::Merged).then(Converting::new);
            convert::raw(&mut v, &self.origin)?
        };

        // Each element read alone, without what this version doesn't know of it.
        let es = match v.get_mut("elements").map(Value::take) {
            Some(Value::Object(es)) => es,
            _ => Map::new(),
        };
        v["elements"] = Value::Object(Map::new());
        type One = (Id, Guid, Result<Element, String>, Vec<(String, String)>);
        let es: Vec<(String, Value)> = es.into_iter().collect();
        let one = |(id, mut v): (String, Value)| -> Option<One> {
            let id: Id = id.parse().ok()?;
            let guid = *guids.get(&id)?;
            let left = lenient::trimmed(&mut v);
            v.as_object_mut()?.remove("guid");
            Some((id, guid, Element::deserialize(v).map_err(|e| format!("not an element: {e}")), left))
        };
        let mut items = Vec::with_capacity(es.len());
        for (id, guid, e, left) in es.into_par_iter().filter_map(one).collect::<Vec<One>>() {
            match e {
                Ok(e) => {
                    items.push((id, guid, e));
                    left_out.extend(left.into_iter().map(|(at, text)| LeftOut { what: guid.to_string(), at, text }));
                }
                Err(error) => refused.push(Refused { what: guid.to_string(), error, text: self.text(&guid.to_string()) }),
            }
        }
        let elements = Elements::of_read(items).ok_or("two of its elements have one id")?;

        let (mut m, left) = Model::read_rest(&mut v, &self.origin, Vec::new(), Vec::new(), &Budget::none())?;
        m.elements = elements;
        let (model, Read { left_out: left, notes: more }) = Model::after_read((m, left), &self.origin, said);
        for (at, text) in left {
            let (what, at) = sync_settings::told_by(&library, &at);
            left_out.push(LeftOut { what, at, text });
        }
        notes.extend(more);
        Ok(Got { model, notes, left_out, refused })
    }

    /// Takes out of `project` the entries the reader, or with `checked` the model's check, stops at, and names each in `said`: every
    /// one is read alone first, which finds those wrong in themselves; the rest are then taken in together, by halves, and those that
    /// can't be are tried again as long as more come in, as one may stand on another that came after it.
    fn sift(&self, project: &mut Project, said: &mut Opened, checked: bool) {
        let try_these = |keys: &Project, checked: bool| -> Result<(), String> {
            let got = self.read(keys, Vec::new())?;
            if checked { got.model.check() } else { Ok(()) }
        };
        let of = |groups: &[&Vec<String>]| -> Project {
            groups.iter().flat_map(|g| g.iter()).map(|k| (k.clone(), project.get(k).cloned().flatten())).collect()
        };
        let groups = sync_settings::groups(project);
        let mut out: Vec<(&Vec<String>, String)> = Vec::new();
        let mut left: Vec<&Vec<String>> = Vec::new();
        for g in &groups {
            match try_these(&of(&[g]), false) {
                Ok(()) => left.push(g),
                Err(e) => out.push((g, e)),
            }
        }
        let mut good = Project::new();
        loop {
            let (before, mut again) = (good.len(), Vec::new());
            halves(
                &left,
                &mut |some| {
                    let mut with = good.clone();
                    with.extend(of(some));
                    try_these(&with, checked)?;
                    good = with;
                    Ok(())
                },
                &mut again,
            );
            if again.is_empty() || good.len() == before {
                out.extend(again);
                break;
            }
            left = again.into_iter().map(|(g, _)| g).collect();
        }
        for (g, error) in out {
            let Some(what) = g.first() else { continue };
            said.refused.push(Refused { what: what.clone(), error, text: self.text(what) });
        }
        *project = good;
    }

    /// Takes out of a model whose settings hold the elements its check stops at, each named, and then those that stood on them.
    fn sound(&self, got: &mut Got, said: &mut Opened) -> Result<(), String> {
        while let Err(why) = got.model.check() {
            let mut bad = got.model.faults();
            if bad.is_empty() {
                // None is wrong by itself: it is what one is beside the others.
                bad.extend(odd_one(&got.model));
            }
            if bad.is_empty() {
                return Err(why);
            }
            let m = &mut got.model;
            for (id, error) in bad {
                let what = m.guid(id).to_string();
                m.elements.remove(id);
                let text = self.text(&what);
                said.refused.push(Refused { what, error, text });
            }
            m.pinned.retain(|g| m.elements.id(*g).is_some());
            m.forget_stale_wall_joins();
            m.sync_library_stable();
        }
        Ok(())
    }
}

/// What says whether some groups of keys can be taken in, and why not.
type Take<'f, 'g> = dyn FnMut(&[&'g Vec<String>]) -> Result<(), String> + 'f;

/// `take` asked for all of `some`, else for each half, on until each it refuses is alone: those, with why, in `not`.
fn halves<'g>(some: &[&'g Vec<String>], take: &mut Take<'_, 'g>, not: &mut Vec<(&'g Vec<String>, String)>) {
    if some.is_empty() {
        return;
    }
    match (take(some), some) {
        (Ok(()), _) => {}
        (Err(e), [one]) => not.push((one, e)),
        (Err(_), _) => {
            let (left, right) = some.split_at(some.len() / 2);
            halves(left, take, not);
            halves(right, take, not);
        }
    }
}

/// The first element of `m` that makes its check fail beside those it stands on and those before it, with why: the elements are put
/// in the order of what points at what, what is pointed at first, and as many of them taken as pass.
fn odd_one(m: &Model) -> Option<(Id, String)> {
    let mut order: Vec<Id> = Vec::with_capacity(m.elements.len());
    let mut seen: BTreeSet<Id> = BTreeSet::new();
    for id in m.elements.keys() {
        // What it points at, and on, each before what points at it.
        let mut stack = vec![(*id, false)];
        while let Some((id, done)) = stack.pop() {
            if done {
                order.push(id);
            } else if seen.insert(id) {
                stack.push((id, true));
                let refs = m.elements.get(id).map(Element::refs).unwrap_or_default();
                stack.extend(refs.iter().filter_map(|g| m.elements.id(*g)).filter(|r| !seen.contains(r)).map(|r| (r, false)));
            }
        }
    }
    let first = |n: usize| -> Result<(), String> {
        let some = order.iter().take(n).filter_map(|id| Some((*id, m.elements.guid(*id)?, m.elements.get(*id)?.clone())));
        bare(m, Elements::of_read(some.collect()).ok_or("two of its elements have one id")?).check()
    };
    // `good` of them pass, `bad` do not.
    let (mut good, mut bad) = (0, order.len());
    let mut why = first(bad).err()?;
    first(good).ok()?;
    while bad - good > 1 {
        let mid = good + (bad - good) / 2;
        match first(mid) {
            Ok(()) => good = mid,
            Err(e) => (bad, why) = (mid, e),
        }
    }
    order.get(good).map(|id| (*id, why))
}
