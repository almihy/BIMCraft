//! Whose file a project's text is: ours, BIMCraft's own, one from before the two parted, or one that both make now. Each side
//! numbered its formats on its own from 18, so the number alone doesn't say. [`origin`] tells it from the text, before anything
//! is read of it; [`holds`] names what a file of BIMCraft's own holds that this build can't keep, and [`refuse`] says so.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::library::Kind;
use crate::model::{Element, FORMAT};

/// The first format of a project that says whose it is (`lineage`), and the one this build writes. 90 to 99 were the trial builds'.
pub const MERGED_FROM: u32 = 100;
pub const MERGED_FORMAT: u32 = 100;
/// What a project's `lineage` says.
pub const LINEAGE: &str = "arqiflow";

/// The first number the trial builds wrote with a lineage; what they wrote below [`MERGED_FROM`] nothing reads any more.
const TRIAL_FROM: u32 = 90;
/// The last format both sides share.
const SHARED_LAST: u32 = 17;
/// The last format ours wrote with no lineage.
const OURS_LAST: u32 = 33;
/// The last format BIMCraft's own releases wrote. Its unreleased builds wrote 23 to 32.
const UPSTREAM_LAST: u32 = 22;
/// How many of the things a file holds a refusal names.
const NAMED: usize = 10;

/// Which steps a file's text and its model go through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    /// Up to 17, from before the two parted.
    Shared,
    /// Ours, 18 to 33.
    Ours,
    /// BIMCraft's own, from 18.
    Upstream,
    /// With a lineage: it has every shape of today's.
    Merged,
}

/// Whose a file is, the number it says, and the numbers our steps and BIMCraft's own start from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Origin {
    pub line: Line,
    pub format: u32,
    pub ours_from: u32,
    pub up_from: u32,
}

/// Whose file `v` is; an error for one this build doesn't read.
pub fn origin(v: &Value) -> Result<Origin, String> {
    let o = told(v)?;
    if o.line == Line::Upstream && o.format > FORMAT {
        return Err(newer(o.format.into(), FORMAT));
    }
    Ok(o)
}

/// As [`origin`], but a later release of BIMCraft's own, which this build doesn't read, is told for what it is.
pub(super) fn told(v: &Value) -> Result<Origin, String> {
    let said = v.get("format").map_or(Some(0), Value::as_u64).ok_or("`format` must be a whole number")?;
    let format = u32::try_from(said).unwrap_or(u32::MAX);
    match v.get("lineage") {
        None => {}
        Some(Value::String(l)) if l.is_empty() => {}
        Some(_) if (TRIAL_FROM..MERGED_FROM).contains(&format) => {
            return Err(format!("a trial build of the merge wrote it (file format {format}), which no other build reads"));
        }
        Some(Value::String(l)) if l == LINEAGE => {
            if (MERGED_FROM..=MERGED_FORMAT).contains(&format) {
                let upstream = v.get("upstream").and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok()).unwrap_or(0);
                return Ok(Origin { line: Line::Merged, format, ours_from: format, up_from: upstream });
            }
            if format > MERGED_FORMAT {
                return Err(newer(said, MERGED_FORMAT));
            }
        }
        Some(_) => return Err(newer(said, MERGED_FORMAT)),
    }
    // What every file of BIMCraft's own has had since 20 or since its Family Editor, and ours never wrote.
    let planes = v.get("families").and_then(Value::as_object).is_some_and(|fs| fs.values().any(|f| f.get("planes").is_some()));
    if planes || v.pointer("/types/room").is_some() || v.get("coordinates").is_some() {
        return if format <= UPSTREAM_LAST {
            Ok(Origin { line: Line::Upstream, format, ours_from: SHARED_LAST + 1, up_from: format })
        } else {
            Err(newer(said, FORMAT))
        };
    }
    match format {
        0..=SHARED_LAST => Ok(Origin { line: Line::Shared, format, ours_from: format, up_from: format }),
        // BIMCraft's own step to 18 came after the two parted, so ours starts under it.
        _ if format <= OURS_LAST => Ok(Origin { line: Line::Ours, format, ours_from: format, up_from: SHARED_LAST }),
        _ => Err(newer(said, OURS_LAST)),
    }
}

/// Whose the stored model is whose settings say `says` of their `format`, `lineage` and `upstream`. One that says no lineage is
/// ours of the last format, whatever number it says: that is the number its room was made with, and what our engines put in it
/// since has the shapes of their last. What it may hold from before is found by shape ([`super::raw`]).
pub fn origin_of_entries(says: &Value) -> Result<Origin, String> {
    match says.get("lineage") {
        None | Some(Value::Null) => {}
        Some(Value::String(l)) if l.is_empty() => {}
        Some(_) => return told(says),
    }
    Ok(Origin { line: Line::Ours, format: OURS_LAST, ours_from: OURS_LAST, up_from: SHARED_LAST })
}

fn newer(format: u64, upto: u32) -> String {
    format!("it was saved by a newer BIMCraft (file format {format}; this one reads up to {upto}): update BIMCraft to open it")
}

/// What a file of BIMCraft's own holds that this build can't keep, each with how many: what both sides know by one name and
/// mean otherwise, which every later test would pass, and the categories of elements and the kinds of library entries that this
/// build doesn't know. None for any other file.
pub fn holds(v: &Value, o: &Origin) -> Vec<String> {
    if o.line != Line::Upstream {
        return Vec::new();
    }
    let mut found = Found::default();
    for t in v.pointer("/types/wall").and_then(Value::as_object).into_iter().flat_map(|ts| ts.values()) {
        if t.pointer("/curtain/columns").is_some() {
            found.add("curtain wall type", "curtain wall types");
        }
    }
    let there = |e: &Value, key: &str| e.get(key).is_some_and(|x| !x.is_null());
    let mut kinds: BTreeMap<&str, bool> = BTreeMap::new();
    for e in elements(v) {
        let Some(category) = e.get("category").and_then(Value::as_str) else { continue };
        match category {
            "wall" => {
                if there(e, "curtain") {
                    found.add("curtain wall changed by hand", "curtain walls changed by hand");
                }
                if there(e, "panel_of") {
                    found.add("wall in a curtain wall's panel", "walls in curtain walls' panels");
                }
            }
            "door" | "window" if e.get("cell").is_some_and(Value::is_object) => {
                found.add(&format!("{category} in a curtain wall's panel"), &format!("{category}s in curtain walls' panels"));
            }
            "toposolid" => found.add("toposolid", "toposolids"),
            "image" if e.get("picture").is_some() => found.add("image", "images"),
            "ramp" if e.get("path").and_then(Value::as_array).is_some_and(|p| p.iter().any(Value::is_object)) => {
                found.add("ramp along a path", "ramps along a path");
            }
            _ => {
                if !*kinds.entry(category).or_insert_with(|| known(category)) {
                    found.add(&format!("`{category}` element"), &format!("`{category}` elements"));
                }
            }
        }
    }
    for kind in v.get("library").and_then(Value::as_object).into_iter().flat_map(|l| l.values()).filter_map(|e| e.get("kind")?.as_str()) {
        if Kind::parse(kind).is_none() {
            found.add(&format!("library entry of the kind `{kind}`"), &format!("library entries of the kind `{kind}`"));
        }
    }
    found.0.into_iter().map(|(one, many, n)| format!("{n} {}", if n == 1 { one } else { many })).collect()
}

/// The refusal of a file that holds `holds`, naming ten of them at most; `Ok` for none.
pub fn refuse(holds: &[String]) -> Result<(), String> {
    if holds.is_empty() {
        return Ok(());
    }
    let mut said = holds.iter().take(NAMED).map(String::as_str).collect::<Vec<_>>().join(", ");
    if holds.len() > NAMED {
        said += &format!(" and {} more", holds.len() - NAMED);
    }
    Err(format!("it was saved by a newer version of BIMCraft than this build has taken in; it holds: {said}"))
}

/// What was found, one and several of it by name, and how many, in the order it was met.
#[derive(Default)]
struct Found(Vec<(String, String, usize)>);

impl Found {
    fn add(&mut self, one: &str, many: &str) {
        match self.0.iter_mut().find(|(o, ..)| o == one) {
            Some((.., n)) => *n += 1,
            None => self.0.push((one.into(), many.into(), 1)),
        }
    }
}

/// Whether an element may be of `category`: serde names the variants when it meets one it doesn't know.
fn known(category: &str) -> bool {
    match serde_json::from_value::<Element>(json!({"category": category})) {
        Ok(_) => true,
        Err(e) => !e.to_string().starts_with("unknown variant"),
    }
}

/// Every element a project's text holds: its own, and the members of its groups' types.
fn elements(v: &Value) -> impl Iterator<Item = &Value> {
    let own = v.get("elements").and_then(Value::as_object).into_iter().flat_map(|es| es.values());
    let members = ["detail_groups", "model_groups"]
        .into_iter()
        .filter_map(move |key| v.get(key)?.as_object())
        .flat_map(|groups| groups.values())
        .filter_map(|g| g.get("members")?.as_array())
        .flatten()
        .filter_map(|m| m.get("element"));
    own.chain(members)
}
