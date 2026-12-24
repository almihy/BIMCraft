//! Project parameters as a set: what a definition and a dictionary are, what an import would do ([`plan`]), and what uses
//! each. The commands that do it are the core's (`commands/parameters.rs`), as is the one parameter's own edit, `parameter`.
//!
//! A parameter's identity is its library GUID, whatever it is called here. A *dictionary* is a plain file of definitions
//! (`.bimparams`) a team keeps wherever it likes; a project holds a copy of the definitions it uses and which dictionary
//! each came from ([`ProjectParameter::dictionary`]), so it never needs the file to open, and a newer file changes nothing
//! until it is imported. Nothing here fetches anything: a dictionary is a local path.
//!
//! An import is read ([`table`]), planned ([`plan`]) and only then applied, so a dry run says what would happen, row by row,
//! with the same code that does it. Revit's shared parameter files are read and never written.

pub mod table;

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::family::{self, Category};
use crate::ids::Guid;
use crate::library::Kind as LibKind;
use crate::model::{Element, MAX_TEXT, Model, PARAMETER_CATEGORIES, ParameterKind, ProjectParameter, Scope, category};

/// The extension of a dictionary's file.
pub const DICTIONARY_EXTENSION: &str = "bimparams";
/// The version of the dictionary file this BIMCraft writes; a file of a newer one is refused.
pub const DICTIONARY_FORMAT: u32 = 1;
/// The most dictionaries a project keeps loaded.
#[doc(hidden)]
pub const MAX_DICTIONARIES: usize = 256;

/// What a parameter is, apart from any project: what a dictionary holds for it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Definition {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guid: Option<Guid>,
    pub name: String,
    #[serde(default)]
    pub kind: ParameterKind,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub group: String,
    /// Whether it may be changed in Properties, where the file says: where it doesn't, a project keeps what it has, and a new one
    /// can be changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read_only: Option<bool>,
    /// Each element's or each type's, where the file says: where it doesn't, a project keeps what it has, and a new one is an instance's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<Scope>,
    /// The categories it is usually for, as the file names them; a project may take others.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub categories: Vec<String>,
}

/// A dictionary's file.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Dictionary {
    pub format: u32,
    /// Made once, so a dictionary renamed is the same dictionary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guid: Option<Guid>,
    pub name: String,
    /// A label of the team's own: `2026 standard`. Nothing compares it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub version: String,
    /// Counts up with every change to the file: what tells a project it is behind.
    #[serde(default)]
    pub revision: u64,
    /// The day it last changed, `YYYY-MM-DD`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub changed: String,
    #[serde(default)]
    pub parameters: Vec<Definition>,
}

/// A dictionary a project has taken parameters from: where it was and the version it was at.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DictionaryRef {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub path: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub version: String,
    /// The file's revision when it was last imported.
    #[serde(default)]
    pub revision: u64,
}

/// The categories whose elements have no type: a type parameter can't be for them.
pub const TYPELESS: [&str; 5] = ["room", "stair", "ramp", "mass", "project"];

/// The category of project parameters a family's elements are.
pub fn family_category(c: Category) -> &'static str {
    match c {
        Category::Door => "door",
        Category::Window => "window",
        _ => "component",
    }
}

/// The library entry of the type `e` is of: a system type's, or its family's. None for what has no type.
pub fn type_entry(e: &Element) -> Option<(LibKind, String)> {
    use crate::model::run_arm;
    if let Some((f, t)) = e.family() {
        return Some((LibKind::FamilyType, format!("{f}: {t}")));
    }
    let name = match e {
        Element::Wall(w) => &w.type_name,
        Element::Floor(x) => &x.type_name,
        Element::Ceiling(x) => &x.type_name,
        Element::Roof(x) => &x.type_name,
        Element::Railing(x) => &x.type_name,
        Element::Column(c) | Element::StructuralColumn(c) | Element::Footing(c) => &c.type_name,
        Element::Door(o) | Element::Window(o) => &o.type_name,
        run_arm!(r) => &r.type_name,
        _ => return None,
    };
    Some((LibKind::Type(e.category().to_string()), name.clone()))
}

/// The GUID of the type `e` is of.
pub fn type_guid(m: &Model, e: &Element) -> Option<Guid> {
    let (kind, name) = type_entry(e)?;
    m.library.guid(&kind, &name)
}

/// What `e` reads of project parameter `name`, which is `p`: its own, or its type's.
pub fn value_of<'a>(m: &Model, e: &'a Element, name: &str, p: &'a ProjectParameter) -> Option<&'a serde_json::Value> {
    match p.scope {
        Scope::Instance => e.params()?.get(name),
        Scope::Type => p.type_values.get(&type_guid(m, e)?),
    }
}

/// The category of parameters the library's type entry `kind` and `name` is for.
#[doc(hidden)]
pub fn category_of_type(m: &Model, kind: &LibKind, name: &str) -> Option<String> {
    match kind {
        LibKind::Type(c) => Some(c.clone()),
        LibKind::FamilyType => {
            let (family, _) = name.split_once(": ")?;
            Some(family_category(m.families.get(family)?.category).to_string())
        }
        _ => None,
    }
}

/// A family with a parameter of `name` that isn't tied to `p`, the project's of that name.
pub(crate) fn family_clash<'a>(m: &'a Model, name: &str, p: &ProjectParameter) -> Option<&'a str> {
    let own = m.library.guid(&LibKind::Parameter, name);
    let ours = |g: Guid| Some(g) == own || p.same_as.contains(&g);
    m.families.iter().find(|(_, f)| f.parameters.iter().any(|q| q.name == name && !q.shared.is_some_and(ours))).map(|(n, _)| n.as_str())
}

/// A family with a parameter tied to the project's `name`.
#[doc(hidden)]
pub fn family_tied<'a>(m: &'a Model, name: &str) -> Option<&'a str> {
    let own = m.library.guid(&LibKind::Parameter, name)?;
    m.families.iter().find(|(_, f)| f.parameters.iter().any(|q| q.shared == Some(own))).map(|(n, _)| n.as_str())
}

/// `p`'s values of types no longer of its categories, taken off.
#[doc(hidden)]
pub fn keep_type_values_of_categories(m: &Model, p: &mut ProjectParameter) {
    if p.type_values.is_empty() {
        return;
    }
    let categories = p.categories.clone();
    p.type_values.retain(|g, _| {
        m.library.by_guid(*g).and_then(|(_, e)| category_of_type(m, &e.kind, &e.name)).is_some_and(|c| categories.contains(&c))
    });
}

/// `p`, the parameter `name`, made `scope`: to a type's, its elements' values are wiped; to an instance's, each type's value is
/// copied onto its elements. What happened and to how many.
#[doc(hidden)]
pub fn switch_scope(m: &mut Model, name: &str, p: &mut ProjectParameter, scope: Scope) -> (&'static str, usize) {
    let families = m.families.clone();
    let theirs = |e: &Element| e.family().and_then(|(f, _)| families.get(f)).is_some_and(|f| f.parameters.iter().any(|q| q.name == name));
    let mut n = 0;
    p.scope = scope;
    if scope == Scope::Type {
        for e in m.elements.values_mut() {
            if p.categories.iter().any(|c| c == e.category())
                && !theirs(e)
                && let Some(params) = e.params_mut()
                && params.remove(name).is_some()
            {
                n += 1;
            }
        }
        return ("wiped", n);
    }
    let held = std::mem::take(&mut p.type_values);
    let guids: Vec<(crate::ids::Id, Guid)> = m
        .elements
        .iter()
        .filter(|(_, e)| p.categories.iter().any(|c| c == e.category()) && !theirs(e))
        .filter_map(|(id, e)| Some((*id, type_guid(m, e)?)))
        .collect();
    for (id, g) in guids {
        if let (Some(v), Some(params)) = (held.get(&g), m.elements.get_mut(id).and_then(Element::params_mut)) {
            params.insert(name.to_string(), v.clone());
            n += 1;
        }
    }
    ("copied", n)
}

/// A parameter's kind, as a family's parameter holds it: an integer, an area and a volume go in a family as numbers.
pub fn family_kind(k: ParameterKind) -> family::Kind {
    match k {
        ParameterKind::Text => family::Kind::Text,
        ParameterKind::Length => family::Kind::Length,
        ParameterKind::Angle => family::Kind::Angle,
        ParameterKind::YesNo => family::Kind::YesNo,
        ParameterKind::Number | ParameterKind::Integer | ParameterKind::Area | ParameterKind::Volume => family::Kind::Number,
    }
}

/// A family's parameter's kind, as a definition holds it: a material's name as text.
pub fn definition_kind(k: family::Kind) -> ParameterKind {
    match k {
        family::Kind::Text | family::Kind::Material | family::Kind::Url | family::Kind::FamilyType => ParameterKind::Text,
        family::Kind::Integer => ParameterKind::Integer,
        family::Kind::Area => ParameterKind::Area,
        family::Kind::Volume => ParameterKind::Volume,
        family::Kind::Length => ParameterKind::Length,
        family::Kind::Angle => ParameterKind::Angle,
        family::Kind::YesNo => ParameterKind::YesNo,
        family::Kind::Number => ParameterKind::Number,
    }
}

/// The word a table gives a kind.
pub fn kind_word(k: ParameterKind) -> &'static str {
    match k {
        ParameterKind::Text => "text",
        ParameterKind::Number => "number",
        ParameterKind::Integer => "integer",
        ParameterKind::Length => "length",
        ParameterKind::Area => "area",
        ParameterKind::Volume => "volume",
        ParameterKind::Angle => "angle",
        ParameterKind::YesNo => "yes/no",
    }
}

/// Categories that are ours under another program's name, Revit's above all.
const NAMED_CATEGORIES: [(&str, &str); 23] = [
    ("projectinformation", "project"),
    ("walls", "wall"),
    ("floors", "floor"),
    ("ceilings", "ceiling"),
    ("roofs", "roof"),
    ("doors", "door"),
    ("windows", "window"),
    ("rooms", "room"),
    ("columns", "column"),
    ("structuralcolumns", "structuralcolumn"),
    ("structuralfoundations", "footing"),
    ("structuralfoundation", "footing"),
    ("structuralframing", "beam"),
    ("stairs", "stair"),
    ("ramps", "ramp"),
    ("railings", "railing"),
    ("mass", "mass"),
    ("pipes", "pipe"),
    ("ducts", "duct"),
    ("conduits", "conduit"),
    ("cabletrays", "cabletray"),
    ("wires", "wire"),
    ("cables", "cable"),
];

/// Categories we have no category of, whose elements here are components: a parameter for one of them is for all components.
const BROAD_CATEGORIES: [&str; 24] = [
    "furniture",
    "furnituresystems",
    "casework",
    "plumbingfixtures",
    "mechanicalequipment",
    "electricalequipment",
    "electricalfixtures",
    "lightingfixtures",
    "lightingdevices",
    "genericmodels",
    "specialtyequipment",
    "sprinklers",
    "firealarmdevices",
    "communicationdevices",
    "datadevices",
    "securitydevices",
    "nursecalldevices",
    "telephonedevices",
    "planting",
    "entourage",
    "site",
    "parking",
    "medicalequipment",
    "foodserviceequipment",
];

/// The category `raw` names by itself, and whether it stands for more than that category holds.
pub fn match_category(raw: &str) -> Option<(&'static str, bool)> {
    let trimmed = raw.trim();
    let bare = trimmed.strip_prefix("OST_").unwrap_or(trimmed);
    let key: String = bare.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect();
    if let Some(c) = PARAMETER_CATEGORIES.iter().find(|c| **c == key) {
        return Some((c, false));
    }
    if let Some((_, c)) = NAMED_CATEGORIES.iter().find(|(n, _)| *n == key) {
        return Some((c, false));
    }
    BROAD_CATEGORIES.contains(&key.as_str()).then_some(("component", true))
}

/// `name` rewritten in `formula` to `new`, whole names only. A formula's names may hold spaces, so what stands next to it across
/// spaces is part of the same name: `Height` isn't in `Height2`, `Finish Height` or `Height 2`.
pub fn rename_in_formula(formula: &str, name: &str, new: &str) -> String {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    if name.is_empty() {
        return formula.to_string();
    }
    let mut out = String::with_capacity(formula.len());
    let mut from = 0;
    while let Some(at) = formula.get(from..).and_then(|r| r.find(name)).map(|i| i + from) {
        let end = at + name.len();
        out.push_str(formula.get(from..at).unwrap_or(""));
        let before = formula.get(..at).unwrap_or("").trim_end().chars().next_back();
        let after = formula.get(end..).unwrap_or("").trim_start().chars().next();
        out.push_str(if before.is_none_or(|c| !word(c)) && after.is_none_or(|c| !word(c)) { new } else { name });
        from = end;
    }
    out.push_str(formula.get(from..).unwrap_or(""));
    out
}

/// Whether `formula` names `name`, as a whole word.
pub fn formula_names(formula: &str, name: &str) -> bool {
    rename_in_formula(formula, name, "\u{1}") != formula
}

/// What `e` holds of parameter `old`, held under `new`: its value, and a schedule's calculated fields. (What the library's
/// names reach, a schedule's fields and filters and a tag's label, `Element::lib_refs_mut` reaches.)
pub(crate) fn rename_values(e: &mut Element, old: &str, new: &str) {
    if let Element::Schedule(sc) = e {
        for f in &mut sc.fields {
            if let Some(text) = &mut f.formula {
                *text = rename_in_formula(text, old, new);
            }
        }
    }
    if let Some(params) = e.params_mut()
        && let Some(v) = params.remove(old)
    {
        params.insert(new.to_string(), v);
    }
}

/// A row of an import, once planned: what happens to it.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Planned {
    /// What the file calls it.
    pub name: String,
    /// What it will be called here.
    pub here: String,
    pub guid: Option<Guid>,
    pub kind: ParameterKind,
    /// Each element's or each type's, as it will be.
    pub scope: Scope,
    /// `create`, `modify`, `existing`, `conflict` or `skip`.
    pub status: &'static str,
    /// What changes, or what stands in the way.
    pub notes: Vec<String>,
    /// A name taken here by another GUID: it waits for `same`, `separate` or `skip`.
    pub decide: bool,
    /// The categories it will be for.
    pub categories: Vec<String>,
    /// The file's names for categories no category here answers.
    pub unmapped: Vec<String>,
    /// The file's names for categories that land on a wider one here.
    pub broad: Vec<String>,
    #[doc(hidden)]
    #[serde(skip)]
    pub definition: Definition,
    #[doc(hidden)]
    #[serde(skip)]
    pub same_as: Option<Guid>,
    #[doc(hidden)]
    #[serde(skip)]
    pub existing: Option<String>,
}

/// What a person, or an agent, has said about an import.
#[derive(Debug, Default)]
pub struct Choices {
    /// The file's names for categories, each to a category here or, none, to be left out.
    pub map: BTreeMap<String, Option<String>>,
    /// A parameter here of the same name and another GUID: `same`, `separate` or `skip`.
    pub resolve: BTreeMap<String, String>,
    /// The categories of the rows that name none.
    pub categories: Vec<String>,
    /// Take off the categories the file doesn't list.
    pub replace_categories: bool,
    /// Instance or type, by the file's name, over what the file says.
    pub scopes: BTreeMap<String, Scope>,
    /// Only these, by the file's name.
    pub names: Option<BTreeSet<String>>,
}

/// A property's name as a project parameter's: what a formula can say, each character it can't made a space.
pub fn parameter_name(raw: &str) -> Option<String> {
    let spaced: String = raw.chars().map(|c| if c.is_alphanumeric() || c == '_' { c } else { ' ' }).collect();
    Some(spaced.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|n| family::nameable(n))
}

/// The parameter here that `guid` is: its own, or one it has been said to be the same as.
pub fn here_by_guid(m: &Model, guid: Guid) -> Option<String> {
    if let Some((_, e)) = m.library.by_guid(guid)
        && e.kind == LibKind::Parameter
    {
        return Some(e.name.clone());
    }
    m.parameters.iter().find(|(_, p)| p.same_as.contains(&guid)).map(|(n, _)| n.clone())
}

/// A name this project has free, from `base`: itself, else ` 2`, ` 3`…
#[doc(hidden)]
pub fn free_name(m: &Model, base: &str, taken: &BTreeSet<String>) -> String {
    std::iter::once(base.to_string())
        .chain((2..).map(|i| format!("{base} {i}")))
        .find(|n| !m.parameters.contains_key(n) && !taken.contains(n))
        .unwrap_or_else(|| base.to_string())
}

/// What `rows` would do to `m`, as `choices` say. Changes nothing.
pub fn plan(m: &Model, rows: &[Definition], choices: &Choices) -> Vec<Planned> {
    let mut taken: BTreeSet<String> = BTreeSet::new();
    let mut out = Vec::new();
    for row in rows {
        if choices.names.as_ref().is_some_and(|n| !n.contains(&row.name)) {
            continue;
        }
        let mut one = Planned { name: row.name.clone(), guid: row.guid, kind: row.kind, definition: row.clone(), ..Default::default() };
        let said = choices.scopes.get(&row.name).copied().or(row.scope);
        // A row that stops short still says what it would be.
        one.scope = said.unwrap_or_default();
        // The categories, through the map, then by their names.
        let mut cats: BTreeSet<String> = BTreeSet::new();
        for raw in &row.categories {
            match choices.map.get(raw) {
                Some(Some(ours)) if PARAMETER_CATEGORIES.contains(&category(ours).as_str()) => {
                    cats.insert(category(ours));
                }
                Some(_) => {}
                None => match m.parameter_map.get(raw) {
                    Some(Some(ours)) if PARAMETER_CATEGORIES.contains(&ours.as_str()) => {
                        cats.insert(ours.clone());
                    }
                    Some(_) => {}
                    None => match match_category(raw) {
                        Some((c, broad)) => {
                            cats.insert(c.to_string());
                            if broad {
                                one.broad.push(raw.clone());
                            }
                        }
                        None => one.unmapped.push(raw.clone()),
                    },
                },
            }
        }
        if row.categories.is_empty() {
            cats.extend(choices.categories.iter().map(|c| category(c)).filter(|c| PARAMETER_CATEGORIES.contains(&c.as_str())));
        }
        let clean = parameter_name(&row.name).unwrap_or_default();
        if clean.is_empty() {
            one.status = "skip";
            one.notes.push("a name starts with a letter or `_`; this one can't be made into one".into());
            out.push(one);
            continue;
        }
        if clean != row.name {
            one.notes.push(format!("named `{clean}`: a name holds letters, digits, `_` and spaces"));
        }
        let by_guid = row.guid.and_then(|g| here_by_guid(m, g));
        let by_name = m.parameters.contains_key(&clean).then(|| clean.clone());
        let resolved = choices.resolve.get(&row.name).map(String::as_str);
        // Which parameter here it is, if any.
        let mut here = by_guid.clone();
        if here.is_none() && by_name.is_some() {
            match (row.guid, resolved) {
                // A table with no GUIDs says who it is by name.
                (None, _) | (_, Some("same")) => {
                    here = by_name.clone();
                    if row.guid.is_some() {
                        one.same_as = row.guid;
                        one.notes.push(format!("the same as `{clean}` here, from now on"));
                    }
                }
                (_, Some("skip")) => {
                    one.status = "skip";
                    one.here = clean;
                    out.push(one);
                    continue;
                }
                (_, Some("separate")) => {}
                _ => {
                    one.status = "conflict";
                    one.decide = true;
                    one.here = clean.clone();
                    one.notes.push(format!("`{clean}` here is another parameter, with another GUID: is it the same one?"));
                    out.push(one);
                    continue;
                }
            }
        }
        match here {
            Some(name) => {
                let Some(p) = m.parameters.get(&name) else { continue };
                one.existing = Some(name.clone());
                let mut wanted = cats.clone();
                if !choices.replace_categories || row.categories.is_empty() {
                    wanted.extend(p.categories.iter().cloned());
                }
                // The file's name is the parameter's only if its GUID is the parameter's own, not one it was said to be.
                let own = row.guid.is_some_and(|g| m.library.by_guid(g).is_some_and(|(_, e)| e.kind == LibKind::Parameter));
                let new_name = if own && clean != name && !m.parameters.contains_key(&clean) { clean.clone() } else { name.clone() };
                if new_name != name {
                    one.notes.push(format!("renamed from `{name}`"));
                }
                if own && clean != name && m.parameters.contains_key(&clean) {
                    one.notes.push(format!("stays `{name}`: `{clean}` here is another parameter"));
                }
                if row.kind != p.kind {
                    if has_values(m, &name) {
                        one.status = "conflict";
                        one.notes.push(format!(
                            "`{name}` holds {} here and has values; the file says {}. Take them away first",
                            kind_word(p.kind),
                            kind_word(row.kind)
                        ));
                    } else {
                        one.notes.push(format!("{} instead of {}", kind_word(row.kind), kind_word(p.kind)));
                    }
                }
                for (word, changed) in [
                    ("description", !row.description.is_empty() && row.description != p.description),
                    ("group", !row.group.is_empty() && family::Under::read(&row.group) != p.group),
                    ("whether it can be changed", row.read_only.is_some_and(|r| r != p.read_only)),
                ] {
                    if changed {
                        one.notes.push(format!("its {word}"));
                    }
                }
                one.scope = said.unwrap_or(p.scope);
                if one.scope != p.scope {
                    one.notes.push(match one.scope {
                        Scope::Type => "a type parameter instead of an instance one: its elements' values are wiped".to_string(),
                        Scope::Instance => {
                            "an instance parameter instead of a type one: each type's value is copied to its elements".to_string()
                        }
                    });
                }
                let now: BTreeSet<String> = p.categories.iter().cloned().collect();
                let added: Vec<&String> = wanted.difference(&now).collect();
                let gone: Vec<&String> = now.difference(&wanted).collect();
                if !added.is_empty() {
                    one.notes.push(format!("for {} too", join(&added)));
                }
                if !gone.is_empty() {
                    one.notes.push(format!("no longer for {}: their elements lose their values", join(&gone)));
                }
                if wanted.is_empty() {
                    one.status = "conflict";
                    one.notes.push("it needs a category".into());
                }
                if one.status.is_empty() {
                    let changed = one.notes.iter().any(|n| !n.starts_with("stays ") && !n.starts_with("named "));
                    one.status = if changed { "modify" } else { "existing" };
                }
                one.here = new_name;
                one.categories = wanted.into_iter().collect();
            }
            None => {
                one.scope = said.unwrap_or_default();
                one.here = free_name(m, &clean, &taken);
                if one.here != clean {
                    one.notes.push(format!("kept apart from `{clean}` here, as `{}`", one.here));
                }
                if cats.is_empty() {
                    one.status = "conflict";
                    one.notes.push("it needs a category: give it one, or map the file's".into());
                } else {
                    one.status = "create";
                }
                one.categories = cats.into_iter().collect();
            }
        }
        if one.status != "conflict"
            && one.scope == Scope::Type
            && let Some(c) = one.categories.iter().find(|c| TYPELESS.contains(&c.as_str()))
        {
            let note = format!("{c}s have no types: make it an instance parameter, or take {c} off");
            one.status = "conflict";
            one.notes.push(note);
        }
        if one.status != "conflict"
            && (crate::paint::reserved(&one.here) || crate::phasing::reserved(&one.here) || crate::massing::reserved(&one.here))
        {
            one.status = "conflict";
            one.notes.push(format!("elements hold other things under `{}`; rename it in the file", one.here));
        }
        if one.status != "conflict"
            && let Some(c) = one.categories.iter().find(|c| crate::schedule::own_field(c, &one.here))
        {
            let note = format!("{c}s have a `{}` of their own; rename it in the file", one.here);
            one.status = "conflict";
            one.notes.push(note);
        }
        if one.status != "conflict"
            && one.categories.iter().any(|c| c == "component")
            && let Some(f) = m.families.iter().find_map(|(n, f)| {
                let tied = |g: Guid| Some(g) == row.guid || m.library.guid(&LibKind::Parameter, &one.here) == Some(g);
                f.parameters.iter().any(|q| q.name == one.here && !q.shared.is_some_and(tied)).then_some(n)
            })
        {
            let note = format!("family `{f}` has a parameter `{}`; rename it in the file", one.here);
            one.status = "conflict";
            one.notes.push(note);
        }
        taken.insert(one.here.clone());
        out.push(one);
    }
    out
}

#[doc(hidden)]
pub fn join<S: std::fmt::Display>(items: &[S]) -> String {
    items.iter().map(|s| s.to_string()).collect::<Vec<_>>().join(", ")
}

/// Whether an element of its categories holds a value of project parameter `name`.
fn has_values(m: &Model, name: &str) -> bool {
    let Some(p) = m.parameters.get(name) else { return false };
    !p.type_values.is_empty() || m.elements.values().any(|e| holds_value(m, e, name) && p.categories.iter().any(|c| c == e.category()))
}

/// Whether `e` holds a value of `name` that's the project parameter's, not its family's parameter of that name.
#[doc(hidden)]
pub fn holds_value(m: &Model, e: &Element, name: &str) -> bool {
    let theirs = e.family().and_then(|(f, _)| m.families.get(f)).is_some_and(|f| f.parameters.iter().any(|q| q.name == name));
    !theirs && e.params().is_some_and(|ps| ps.contains_key(name))
}

#[doc(hidden)]
pub fn clip(t: &str) -> String {
    t.chars().take(MAX_TEXT).collect()
}

/// A parameter of the project as a dictionary or a table holds it.
pub fn definition(m: &Model, name: &str) -> Option<Definition> {
    let p = m.parameters.get(name)?;
    Some(Definition {
        guid: m.library.guid(&LibKind::Parameter, name),
        name: name.to_string(),
        kind: p.kind,
        description: p.description.clone(),
        group: p.group.as_ref().map(|u| u.label().to_string()).unwrap_or_default(),
        read_only: Some(p.read_only),
        scope: Some(p.scope),
        categories: p.categories.clone(),
    })
}

/// What names each parameter: its values, schedules, view filters, tags and calculated fields.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Usage {
    pub values: usize,
    pub schedules: usize,
    pub filters: usize,
    pub tags: usize,
    pub formulas: usize,
}

impl Usage {
    pub fn used(&self) -> bool {
        self.values + self.schedules + self.filters + self.tags + self.formulas > 0
    }
}

/// [`Usage`] of parameter `name`.
pub fn usage(m: &Model, name: &str) -> Usage {
    let mut u = Usage { filters: m.view_filters.values().filter(|f| f.rules.iter().any(|r| r.field == name)).count(), ..Usage::default() };
    for e in m.elements.values() {
        match e {
            Element::Schedule(sc) => {
                let plain = sc.fields.iter().any(|f| f.formula.is_none() && f.name == name)
                    || sc.filters.iter().any(|f| f.field == name)
                    || sc.sort.iter().any(|x| x.field == name);
                u.schedules += usize::from(plain);
                u.formulas += sc.fields.iter().filter(|f| f.formula.as_deref().is_some_and(|t| formula_names(t, name))).count();
            }
            Element::Tag(t) if t.label.as_deref() == Some(name) => u.tags += 1,
            _ => u.values += usize::from(holds_value(m, e, name)),
        }
    }
    u.values += m.parameters.get(name).map_or(0, |p| p.type_values.len());
    u
}
