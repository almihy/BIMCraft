//! Revit's Review Warnings: what is questionable in a model without making it wrong.
//!
//! [`Model::check`] refuses only what would break the model (a reference to nothing, a number that is not a number, a shape
//! the geometry cannot build). A judgment about design is a [`Warning`] here: two openings that overlap, a door wider than its
//! wall's run or past its end, a sill under the wall's base or over its top, walls that overlap or sit on each other, a wall
//! slightly off axis, a room that is not enclosed or that another room already has, a family of devices with no connector.
//! So is a fault that a file from before a rule may hold, which only a command that makes it is refused for
//! ([`Model::check_edits`]): a property line that crosses itself, what [`crate::family::Family::faults`] finds in a family.
//! The model keeps all of them, as Revit does, and says so to whoever made the change ([`Session::execute`] adds the ones a
//! command made to its result) and to whoever asks (`warnings`, the Warnings list of the window).
//!
//! The warnings are worked out from the model, not stored in it, so a file holds none and an undo takes them back with the
//! change. [`Model::review`] works out all of them; [`Model::review_since`] brings a model's up to date from those of the
//! model it was made of, working out again only what the change reached. Tests hold the two to the same answer.

use crate::geom::{self, P2, Region};
use crate::ids::{Changed, Guid, Id};
use crate::model::{Element, HostRef, Hosted, Model, TOL, Unbound};
use crate::walls::{self, Axis};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

/// How much a warning matters. Revit lists them all as warnings; a note is one that changes nothing a person would see or
/// measure (an element a hair off axis).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Warning,
    Note,
}

/// One thing amiss: which rule it breaks, what to say about it, and the elements it is about.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Warning {
    /// The rule, one of [`RULES`]'s ids.
    pub rule: &'static str,
    pub severity: Severity,
    /// What is amiss and what would put it right, in words an architect reads.
    pub message: String,
    /// The elements it is about, by GUID: what Show selects.
    pub elements: Vec<Guid>,
    /// What makes it the same warning after a change that leaves it standing: the rule and this.
    #[serde(skip)]
    key: String,
}

impl Warning {
    fn new(rule: &'static str, severity: Severity, message: String, elements: Vec<Guid>) -> Warning {
        let mut key: Vec<Guid> = elements.clone();
        key.sort_unstable();
        let key = key.iter().map(ToString::to_string).collect::<Vec<_>>().join(",");
        Warning { rule, severity, message, elements, key }
    }

    /// The same warning of a later model: the same rule about the same elements (or, for a rule that is about a family, the
    /// same family). Its message may have changed with the numbers in it.
    pub fn same_as(&self, other: &Warning) -> bool {
        self.rule == other.rule && self.key == other.key
    }

    /// As an agent reads it: the rule, the severity, the message, and the elements by id and by GUID.
    pub fn json(&self, m: &Model) -> Value {
        json!({
            "rule": self.rule,
            "severity": self.severity,
            "message": self.message,
            "elements": self.elements.iter().filter_map(|g| m.elements.id(*g)).collect::<Vec<Id>>(),
            "guids": self.elements,
        })
    }
}

/// The rules, each with the id its warnings carry and what it says is amiss.
pub const RULES: &[(&str, &str)] = &[
    ("openings_overlap", "doors or windows that overlap in their wall"),
    ("opening_past_wall", "a door or window wider than its wall's run, or past its end"),
    ("opening_outside_height", "a door or window whose sill is under its wall's base or at or over its top"),
    ("stair_top_under_foot", "a stair by its runs whose top is at or under its foot"),
    ("walls_overlap", "walls whose bodies overlap"),
    ("identical_instances", "identical elements in the same place"),
    ("wall_off_axis", "a wall or a grid slightly off axis"),
    ("room_not_enclosed", "a room the walls and separation lines do not close round"),
    ("room_redundant", "a room in a space another room has"),
    ("device_no_connector", "a family of devices with no connector, counted as a load of zero"),
    ("duplicate_type_mark", "types of one category that share a Type Mark"),
    ("property_line_crosses", "a property line whose boundary crosses itself or lies along itself"),
    ("family_fault", "a family with a fault that a change to it would be refused for"),
    ("component_off_face", "a component its host's face no longer reaches"),
    ("circuit_no_devices", "a circuit with no devices, a spare"),
    ("circuit_over_wire", "a circuit's breaker rated over what its hot wire carries"),
];

/// The most overlapping pairs one wall's openings list: a wall of thousands of doors on one spot is one problem.
const MAX_PAIRS_PER_WALL: usize = 500;
/// How far off an axis, in degrees, a wall is "slightly off axis": more is a choice, less a rounding.
const OFF_AXIS: (f64, f64) = (1e-4, 1.0);

/// What [`compute`] works out: every element, or those of a set.
struct Scope<'a> {
    ids: Option<&'a BTreeSet<Id>>,
    /// The model the elements changed from: where what has gone, or has moved, stood.
    before: Option<&'a Model>,
}

impl Scope<'_> {
    fn takes(&self, id: Id) -> bool {
        self.ids.is_none_or(|s| s.contains(&id))
    }

    /// Its elements that are in `m`.
    fn elements<'m>(&'m self, m: &'m Model) -> Box<dyn Iterator<Item = (Id, &'m Element)> + 'm> {
        match self.ids {
            None => Box::new(m.elements.iter().map(|(id, e)| (*id, e))),
            Some(ids) => Box::new(ids.iter().filter_map(move |id| Some((*id, m.elements.get(*id)?)))),
        }
    }
}

/// What a room's boundary reaches, as it was when the room's warnings were last worked out.
#[derive(Clone, Debug, PartialEq)]
enum Reach {
    /// The loop of lines round its point, and the islands in it.
    Region(Region),
    /// Not enclosed, or in a wall: no loop to say where a change would matter, so a change on its level counts.
    Everywhere,
    /// A frozen room: it keeps the boundary it has, whatever the walls do.
    Fixed,
}

impl Reach {
    /// The same reach, the loop's corners the same to the tolerance, whichever corner it starts at (found among other lines it may).
    #[cfg(debug_assertions)]
    fn same_as(&self, o: &Reach) -> bool {
        fn ring(a: &[P2], b: &[P2]) -> bool {
            a.len() == b.len() && (0..b.len()).any(|k| a.iter().enumerate().all(|(i, p)| p.dist(b[(i + k) % b.len()]) <= 10.0 * TOL))
        }
        match (self, o) {
            (Reach::Region(a), Reach::Region(b)) => {
                ring(&a.outer, &b.outer) && a.holes.len() == b.holes.len() && a.holes.iter().all(|h| b.holes.iter().any(|k| ring(h, k)))
            }
            (Reach::Everywhere, Reach::Everywhere) | (Reach::Fixed, Reach::Fixed) => true,
            _ => false,
        }
    }
}

/// What each room of a model reaches, so that after a change only the rooms it reached are looked at again.
#[derive(Clone, Debug, Default, PartialEq)]
struct RoomReach {
    /// Whether every room of the model is in it: else a change may have reached any.
    whole: bool,
    rooms: HashMap<Id, Reach>,
}

/// The warnings of a model, the worst first, and what is kept with them to bring them up to date from after a change.
#[derive(Clone, Debug, Default)]
pub struct Review {
    pub warnings: Arc<Vec<Warning>>,
    rooms: Arc<RoomReach>,
}

// How many times, in this thread, the whole model was reviewed, how many times a review was brought up to date, and how many
// rooms were worked out: what tests hold the engine to (a remote change, an undo or a script is not a reason to review everything
// again, nor a wall moved in one room a reason to look at every room).
#[cfg(debug_assertions)]
thread_local! {
    #[doc(hidden)]
    pub static REVIEWS: std::cell::Cell<(usize, usize, usize)> = const { std::cell::Cell::new((0, 0, 0)) };
}

impl Review {
    /// Tests hold what is kept to what the whole model makes: the same warnings, and, where the rooms are all kept, the same
    /// reach for each.
    #[cfg(debug_assertions)]
    #[doc(hidden)]
    pub fn assert_whole(&self, m: &Model) {
        // (What the check itself works out is not counted.)
        let counted = REVIEWS.with(std::cell::Cell::get);
        let whole = m.whole(None);
        REVIEWS.with(|c| c.set(counted));
        assert_eq!(*self.warnings, *whole.warnings, "the warnings brought up to date differ from those of the whole model");
        if self.rooms.whole {
            let (a, b) = (&self.rooms.rooms, &whole.rooms.rooms);
            assert_eq!(a.len(), b.len(), "the rooms kept differ from the whole model's");
            for (id, reach) in a {
                assert!(
                    b.get(id).is_some_and(|w| reach.same_as(w)),
                    "room {id}: what it reaches, brought up to date, is {reach:?}, not {:?}",
                    b.get(id)
                );
            }
        }
    }
}

impl Model {
    /// Every warning of the model, the worst first, then by rule and element.
    pub fn review(&self) -> Vec<Warning> {
        self.reviewed().warnings.to_vec()
    }

    /// [`Model::review`], with what brings it up to date after a change.
    pub fn reviewed(&self) -> Review {
        #[cfg(debug_assertions)]
        REVIEWS.with(|c| c.set((c.get().0 + 1, c.get().1, c.get().2)));
        self.whole(None)
    }

    /// [`Model::reviewed`] of a model made of `before`, whose warnings `prev` are: the faults of the families that are as they
    /// were are not looked for again.
    fn reviewed_over(&self, before: &Model, prev: &Review) -> Review {
        #[cfg(debug_assertions)]
        REVIEWS.with(|c| c.set((c.get().0 + 1, c.get().1, c.get().2)));
        self.whole(Some((before, prev.warnings.as_slice())))
    }

    /// [`Model::review`], not counted: what the tests hold the answers of [`Model::review_since`] to.
    #[cfg(debug_assertions)]
    #[doc(hidden)]
    pub fn review_whole(&self) -> Vec<Warning> {
        self.whole(None).warnings.to_vec()
    }

    /// [`Model::review`] with what brings it up to date, not counted: the tests' own look at a model.
    #[cfg(debug_assertions)]
    #[doc(hidden)]
    pub fn whole_review(&self) -> Review {
        self.whole(None)
    }

    /// Every warning, those of families taken from `kept` (the model this one was made of, and its warnings) where they stand.
    fn whole(&self, kept: Option<(&Model, &[Warning])>) -> Review {
        let mut out = Vec::new();
        let mut reach = RoomReach { whole: true, ..RoomReach::default() };
        compute(self, &Scope { ids: None, before: None }, None, &mut out);
        family_faults(self, kept, &mut out);
        room_pass(self, None, &mut reach, &mut out);
        sort(self, &mut out);
        Review { warnings: Arc::new(out), rooms: Arc::new(reach) }
    }

    /// [`Model::review`] of this model, which a command made of `before`, whose warnings `prev` are: those about what changed
    /// (and what points at it) are dropped and worked out again, the rest are as they were. The same answer as `review`, which
    /// it is where what changed reaches the whole project (a level, a roof or a floor a wall is attached to, a type or any
    /// setting) or isn't known.
    pub fn review_since(&self, before: &Model, prev: &[Warning]) -> Vec<Warning> {
        let prev = Review { warnings: Arc::new(prev.to_vec()), rooms: Arc::default() };
        self.reviewed_since(before, &prev).warnings.to_vec()
    }

    /// [`Model::review_since`], with what the rooms reach kept too, so that only the rooms a change reached are worked out
    /// again: a wall moved in one room is no work for the others, nor for those of another level it does not reach.
    pub fn reviewed_since(&self, before: &Model, prev: &Review) -> Review {
        #[cfg(debug_assertions)]
        REVIEWS.with(|c| c.set((c.get().0, c.get().1 + 1, c.get().2)));
        let Changed::Ids(changed) = self.changed_since(before) else { return self.reviewed_over(before, prev) };
        if changed.is_empty() {
            return prev.clone();
        }
        let both = |id: Id| [self, before].into_iter().filter_map(move |m| m.elements.get(id));
        let reaches_all = |e: &Element| matches!(e, Element::Level(_) | Element::Roof(_) | Element::Floor(_) | Element::Toposolid(_));
        if changed.iter().any(|id| both(*id).any(reaches_all)) {
            return self.reviewed_over(before, prev);
        }
        let bounds = |e: &Element| {
            matches!(e, Element::Wall(_) | Element::Room(_) | Element::RoomSeparator(_) | Element::Column(_) | Element::StructuralColumn(_))
        };
        // What changed, and what points at it (an opening's wall's change is the opening's).
        let lookup = self.lookup();
        let mut ids = changed.clone();
        for id in &changed {
            if let Some(g) = self.elements.guid(*id) {
                ids.extend(lookup.referrers(&g));
            }
        }
        // The rooms are looked at again when what changed bounds them, or what points at what changed does.
        let rooms = ids.iter().any(|id| both(*id).any(bounds));
        // A change to nothing a rule looks at (a tag, a dimension, a view, a sheet, a note, a schedule) leaves the warnings as they were.
        if !ids.iter().any(|id| both(*id).any(watched)) {
            return prev.clone();
        }
        // The families of the components that changed: a family's warning is about all its devices, so they are worked out again.
        let families: BTreeSet<&str> = ids
            .iter()
            .flat_map(|id| both(*id))
            .filter_map(|e| if let Element::Component(c) = e { Some(c.family.as_str()) } else { None })
            .collect();
        let gone: BTreeSet<Guid> = ids.iter().filter_map(|id| self.elements.guid(*id).or_else(|| before.elements.guid(*id))).collect();
        // The rooms the change reached (none, or all when that is not known), whose warnings are worked out again.
        let reached = if rooms { rooms_reached(self, before, &ids, &prev.rooms) } else { Some(BTreeMap::new()) };
        let of_room = |w: &Warning| {
            w.rule.starts_with("room_")
                && reached
                    .as_ref()
                    .is_none_or(|r| w.elements.first().and_then(|g| self.elements.id(*g)).is_none_or(|id| r.contains_key(&id)))
        };
        let scope = Scope { ids: Some(&ids), before: Some(before) };
        // A group of twins grows or shrinks with one of its members' change, though the others are as they were.
        let twins = twin_keys(self, &scope).unwrap_or_default();
        let twinned = |w: &Warning| {
            w.rule == "identical_instances"
                && w.elements.iter().any(|g| self.elements.get(*g).and_then(|e| identity(self, e)).is_some_and(|k| twins.contains(&k)))
        };
        let mut out: Vec<Warning> = prev
            .warnings
            .iter()
            .filter(|w| {
                !(w.rule == "device_no_connector" && families.contains(w.key.as_str()))
                    && !of_room(w)
                    && !twinned(w)
                    && !w.elements.iter().any(|g| gone.contains(g))
            })
            .cloned()
            .collect();
        compute(self, &scope, Some(&families), &mut out);
        let mut reach = if rooms { (*prev.rooms).clone() } else { RoomReach::default() };
        if rooms {
            room_pass(self, reached.as_ref(), &mut reach, &mut out);
        }
        sort(self, &mut out);
        Review { warnings: Arc::new(out), rooms: if rooms { Arc::new(reach) } else { Arc::clone(&prev.rooms) } }
    }

    /// What the warnings are now that were not among `prev`: those of the same rule about other elements.
    pub fn new_warnings<'a>(now: &'a [Warning], prev: &[Warning]) -> Vec<&'a Warning> {
        let held: BTreeSet<(&str, &str)> = prev.iter().map(|w| (w.rule, w.key.as_str())).collect();
        now.iter().filter(|w| !held.contains(&(w.rule, w.key.as_str()))).collect()
    }

    /// What is amiss in the model but doesn't make it wrong, as messages: those of [`Model::review`]. `check` refuses a model;
    /// these it accepts.
    pub fn warnings(&self) -> Vec<String> {
        self.review().into_iter().map(|w| w.message).collect()
    }
}

fn sort(m: &Model, out: &mut [Warning]) {
    let ids = |w: &Warning| w.elements.iter().map(|g| m.elements.id(*g).unwrap_or(0)).collect::<Vec<Id>>();
    out.sort_by_cached_key(|w| (w.severity, w.rule, ids(w), w.key.clone()));
}

/// The kinds of element some rule looks at: a change to any other leaves every warning as it was.
fn watched(e: &Element) -> bool {
    matches!(
        e,
        Element::Wall(_)
            | Element::Grid(_)
            | Element::Door(_)
            | Element::Window(_)
            | Element::Column(_)
            | Element::StructuralColumn(_)
            | Element::Footing(_)
            | Element::Component(_)
            | Element::Room(_)
            | Element::RoomSeparator(_)
            | Element::PropertyLine(_)
            | Element::Circuit(_)
            | Element::Stair(_)
    )
}

/// The warnings about `scope`'s elements, and (`families`) about the families of devices named (all of them, when none is),
/// added to `out`. The rooms' are [`room_pass`], the families' own faults [`family_faults`].
fn compute(m: &Model, scope: &Scope, families: Option<&BTreeSet<&str>>, out: &mut Vec<Warning>) {
    openings(m, scope, out);
    stairs(m, scope, out);
    walls_and_grids(m, scope, out);
    identical(m, scope, out);
    devices(m, families, out);
    property_lines(m, scope, out);
    off_faces(m, scope, out);
    circuits(m, scope, out);
    // Types are settings: a change to one is a full review (`changed_since` is not `Ids`), and a change to elements keeps these.
    if scope.ids.is_none() {
        duplicate_type_marks(m, out);
    }
}

/// Whether two elements can conflict, as Revit's warnings take it: not when they are in different options of one design option set
/// (only one is ever there). A main-model element and one in an option do conflict, as do options of different sets. Phases play
/// no part: Revit's identical-instances and overlap warnings ignore them, so a wall demolished and the wall that replaces it, in
/// the same place, still warn.
fn coexist(m: &Model, a: &Element, b: &Element) -> bool {
    use crate::phasing::{OPTION, value};
    !matches!(
        (value(m, a, OPTION).and_then(|v| v.split_once(": ")), value(m, b, OPTION).and_then(|v| v.split_once(": "))),
        (Some((set_a, option_a)), Some((set_b, option_b))) if set_a == set_b && option_a != option_b
    )
}

/// The maximal sets of `ids` (sorted) whose members all coexist with one another, of two or more, each sorted. Elements in
/// different options of one set are never together, so a group of one in each option of a set and one in the main model is
/// two sets (each option's with the main model's), not one.
fn coexisting_sets(m: &Model, ids: &[Id]) -> Vec<Vec<Id>> {
    let n = ids.len();
    let ok: Vec<Vec<bool>> = (0..n)
        .map(|i| {
            (0..n)
                .map(|j| i != j && matches!((m.elements.get(ids[i]), m.elements.get(ids[j])), (Some(x), Some(y)) if coexist(m, x, y)))
                .collect()
        })
        .collect();
    // Bron-Kerbosch with a pivot.
    fn grow(ok: &[Vec<bool>], r: &mut Vec<usize>, p: Vec<usize>, x: Vec<usize>, found: &mut Vec<Vec<usize>>) {
        if p.is_empty() {
            if x.is_empty() {
                found.push(r.clone());
            }
            return;
        }
        let pivot = p.iter().chain(x.iter()).copied().max_by_key(|u| p.iter().filter(|v| ok[*u][**v]).count()).unwrap_or(p[0]);
        let (mut p, mut x) = (p, x);
        for v in p.clone().into_iter().filter(|v| !ok[pivot][*v]) {
            r.push(v);
            grow(ok, r, p.iter().copied().filter(|u| ok[v][*u]).collect(), x.iter().copied().filter(|u| ok[v][*u]).collect(), found);
            r.pop();
            p.retain(|u| *u != v);
            x.push(v);
        }
    }
    let mut found = Vec::new();
    grow(&ok, &mut Vec::new(), (0..n).collect(), Vec::new(), &mut found);
    let mut sets: Vec<Vec<Id>> = found
        .into_iter()
        .filter(|c| c.len() >= 2)
        .map(|mut c| {
            c.sort_unstable();
            c.into_iter().map(|i| ids[i]).collect()
        })
        .collect();
    sets.sort();
    sets
}

fn cat(m: &Model, id: Id) -> &'static str {
    m.elements.get(id).map_or("element", Element::category)
}

fn round(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// A door or window in a wall: what the rules about openings ask of it.
struct Placed {
    id: Id,
    start: f64,
    end: f64,
    sill: f64,
    head: f64,
}

/// The rules about doors and windows, of those in `scope` and those they share a wall with.
fn openings(m: &Model, scope: &Scope, out: &mut Vec<Warning>) {
    let mut hosts: BTreeSet<Guid> = BTreeSet::new();
    match scope.ids {
        None => {
            for e in m.elements.values() {
                if let Element::Door(o) | Element::Window(o) = e {
                    hosts.insert(o.host);
                }
            }
        }
        Some(ids) => {
            for id in ids {
                match m.elements.get(*id) {
                    Some(Element::Door(o) | Element::Window(o)) => {
                        hosts.insert(o.host);
                    }
                    Some(Element::Wall(_)) => {
                        hosts.extend(m.elements.guid(*id));
                    }
                    _ => {}
                }
            }
        }
    }
    let lookup = m.lookup();
    for host in hosts {
        let (Some(wall_id), Some(w)) = (m.elements.id(host), m.wall(host)) else { continue };
        let (length, base) = (Axis::of(w).length(), m.own_base(w));
        let mut placed: Vec<Placed> = Vec::new();
        for id in lookup.referrers(&host) {
            let Some(e @ (Element::Door(o) | Element::Window(o))) = m.elements.get(id) else { continue };
            if o.host != host {
                continue;
            }
            let Ok(t) = m.opening_dims(e) else { continue };
            placed.push(Placed {
                id,
                start: o.offset - t.width / 2.0,
                end: o.offset + t.width / 2.0,
                sill: o.sill,
                head: o.sill + t.height,
            });
            if !scope.takes(id) {
                continue;
            }
            let (a, b) = (o.offset - t.width / 2.0, o.offset + t.width / 2.0);
            let who = format!("{} {id}", e.category());
            if t.width > length + TOL {
                out.push(Warning::new(
                    "opening_past_wall",
                    Severity::Warning,
                    format!(
                        "{who} is {} mm wide, wider than wall {wall_id}'s run, {} mm: shorten it or lengthen the wall",
                        round(t.width),
                        round(length)
                    ),
                    vec![m.guid(id)],
                ));
            } else if a < -TOL || b > length + TOL {
                let (side, by) = if a < -TOL { ("start", -a) } else { ("end", b - length) };
                out.push(Warning::new(
                    "opening_past_wall",
                    Severity::Warning,
                    format!(
                        "{who} reaches {} mm past the {side} of wall {wall_id}, {} mm long (it spans {} to {} mm along it): move it along the wall",
                        round(by),
                        round(length),
                        round(a),
                        round(b)
                    ),
                    vec![m.guid(id)],
                ));
            }
            if o.sill < 0.0 {
                out.push(Warning::new(
                    "opening_outside_height",
                    Severity::Warning,
                    format!("{who}: its sill, {} mm, is under the base of wall {wall_id}; give it a sill of 0 or more", round(o.sill)),
                    vec![m.guid(id)],
                ));
            }
            let top = [a, o.offset, b].map(|s| walls::top_at(m, w, s)).into_iter().fold(f64::INFINITY, f64::min) - base;
            if o.sill > top - TOL {
                out.push(Warning::new(
                    "opening_outside_height",
                    Severity::Warning,
                    format!(
                        "{who}: its sill, {} mm, is at or over the top of wall {wall_id}, {} mm up from its base there, so nothing of it is in the wall; lower its sill or raise the wall's top",
                        round(o.sill),
                        round(top)
                    ),
                    vec![m.guid(id)],
                ));
            }
        }
        // Openings share a wall's place only where they share its height too: one over the other is not an overlap, and a
        // storefront wall with a window a storey is a wall whose windows overlap in plan alone.
        placed.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.id.cmp(&b.id)));
        let mut pairs = 0;
        'sweep: for (i, a) in placed.iter().enumerate() {
            for b in placed.iter().skip(i + 1) {
                if b.start > a.end + TOL {
                    break;
                }
                if a.end > b.start + TOL
                    && a.head > b.sill + TOL
                    && b.head > a.sill + TOL
                    && (scope.takes(a.id) || scope.takes(b.id))
                    && matches!((m.elements.get(a.id), m.elements.get(b.id)), (Some(x), Some(y)) if coexist(m, x, y))
                {
                    let (low, high) = if a.id < b.id { (a.id, b.id) } else { (b.id, a.id) };
                    out.push(Warning::new(
                        "openings_overlap",
                        Severity::Warning,
                        format!(
                            "{} {low} and {} {high} overlap in wall {wall_id}: move one of them along the wall",
                            cat(m, low),
                            cat(m, high)
                        ),
                        vec![m.guid(low), m.guid(high)],
                    ));
                    pairs += 1;
                    if pairs >= MAX_PAIRS_PER_WALL {
                        break 'sweep;
                    }
                }
            }
        }
    }
}

/// Degrees a direction is off the nearest axis: 0 along x or y, up to 45.
fn off_axis(d: P2) -> f64 {
    let angle = d.1.atan2(d.0).to_degrees();
    ((angle + 45.0).rem_euclid(90.0) - 45.0).abs()
}

/// The walls in `scope` that overlap another, and the walls and grids in it that are slightly off axis.
fn walls_and_grids(m: &Model, scope: &Scope, out: &mut Vec<Warning>) {
    let mut taken: Vec<Id> = Vec::new();
    match scope.ids {
        None => taken.extend(m.elements.iter().filter(|(_, e)| matches!(e, Element::Wall(_) | Element::Grid(_))).map(|(id, _)| *id)),
        Some(ids) => {
            taken.extend(ids.iter().copied().filter(|id| matches!(m.elements.get(*id), Some(Element::Wall(_) | Element::Grid(_)))))
        }
    }
    let off = |who: String, id: Id, d: P2, out: &mut Vec<Warning>| {
        let dev = off_axis(d);
        if dev > OFF_AXIS.0 && dev <= OFF_AXIS.1 {
            out.push(Warning::new(
                "wall_off_axis",
                Severity::Note,
                format!("{who} is {dev:.4}° off the {} axis: make it exactly {}, or turn it clearly", axis_name(d), axis_name(d)),
                vec![m.guid(id)],
            ));
        }
    };
    let lookup = m.lookup();
    for id in taken {
        match m.elements.get(id) {
            Some(Element::Grid(g)) => off(format!("grid {id}"), id, g.end - g.start, out),
            Some(Element::Wall(w)) => {
                let axis = Axis::of(w);
                if axis.radius().is_some() {
                    continue;
                }
                off(format!("wall {id}"), id, w.end - w.start, out);
                let Some(line) = centre_line(m, w) else { continue };
                // The walls near this one, which the lookup finds by plan tile and height.
                let reach = walls::reach(m, w);
                let Some(b) = reach else { continue };
                let grow = m.types.wall.values().map(|t| t.thickness.abs()).fold(0.0, f64::max) + 2.0 * TOL;
                for other in lookup.walls_near_at(&[(b, m.base_z(w), m.top_z(w))], grow) {
                    // Each pair once, from the lower id, or from whichever is in scope.
                    if other == id || (other < id && scope.takes(other)) {
                        continue;
                    }
                    let Some(v) = m.wall(other) else { continue };
                    if !walls::stacked(m, w, v) {
                        continue;
                    }
                    let Some(second) = centre_line(m, v) else { continue };
                    if let Some(along) = overlap_of(&line, m.thickness(w), &second, m.thickness(v))
                        && !same_wall(m, w, v)
                        // A curtain wall embedded in the other stands in the opening it cuts there, as Revit's does.
                        && crate::curtain::embeds(m, w, v).is_none()
                        && crate::curtain::embeds(m, v, w).is_none()
                        && matches!((m.elements.get(id), m.elements.get(other)), (Some(x), Some(y)) if coexist(m, x, y))
                    {
                        let (low, high) = if id < other { (id, other) } else { (other, id) };
                        out.push(Warning::new(
                            "walls_overlap",
                            Severity::Warning,
                            format!("walls {low} and {high} overlap for {} mm: join them, move one, or delete one", round(along)),
                            vec![m.guid(low), m.guid(high)],
                        ));
                    }
                }
            }
            _ => {}
        }
    }
}

fn axis_name(d: P2) -> &'static str {
    if d.0.abs() >= d.1.abs() { "x" } else { "y" }
}

/// A straight wall's centre line, as its two ends.
fn centre_line(m: &Model, w: &crate::model::Wall) -> Option<[P2; 2]> {
    let axis = Axis::of(w);
    if axis.radius().is_some() {
        return None;
    }
    let c = walls::centre(m, w);
    let line = [axis.at(0.0, c), axis.at(axis.length(), c)];
    (line[0].is_finite() && line[1].is_finite() && line[0].dist(line[1]) > TOL).then_some(line)
}

/// How far, mm, two straight walls' bodies overlap along their length, when they lie side by side (parallel, their centre lines
/// closer than their thicknesses' half-sum, or on one another); `None` when they only meet or cross.
fn overlap_of(a: &[P2; 2], ta: f64, b: &[P2; 2], tb: f64) -> Option<f64> {
    let (d, e) = ((a[1] - a[0]).unit(), (b[1] - b[0]).unit());
    if d.cross(e).abs() > 1e-4 {
        return None;
    }
    let lateral = d.cross(b[0] - a[0]).abs();
    if lateral >= (ta + tb) / 2.0 - TOL && lateral > TOL {
        return None;
    }
    let along = |p: P2| d.dot(p - a[0]);
    let (b0, b1) = (along(b[0]), along(b[1]));
    let len = a[0].dist(a[1]);
    let overlap = b0.max(b1).min(len) - b0.min(b1).max(0.0);
    (overlap > TOL).then_some(overlap)
}

/// Whether two walls are one wall twice: the same ends (either way round), type, base and height.
fn same_wall(m: &Model, a: &crate::model::Wall, b: &crate::model::Wall) -> bool {
    wall_identity(m, a) == wall_identity(m, b)
}

fn wall_identity(m: &Model, w: &crate::model::Wall) -> String {
    let ends = {
        let (a, b) = (point(w.start), point(w.end));
        if w.arc == 0.0 && b < a { (b, a, 0) } else { (a, b, tenths(w.arc)) }
    };
    let _ = m;
    format!(
        "wall {} {} {ends:?} {} {:?} {} {}",
        w.type_name,
        w.level,
        tenths(w.base_offset),
        w.top_level,
        tenths(w.height),
        tenths(w.top_offset),
    )
}

fn tenths(v: f64) -> i64 {
    (v * 10.0).round() as i64
}

fn point(p: P2) -> (i64, i64) {
    (tenths(p.0), tenths(p.1))
}

/// What makes an element the same as another standing where it does: all it is made of, to a tenth of a millimetre. `None` for
/// what the rule does not look at.
fn identity(m: &Model, e: &Element) -> Option<String> {
    Some(match e {
        Element::Wall(w) => wall_identity(m, w),
        Element::Column(c) | Element::StructuralColumn(c) | Element::Footing(c) => format!(
            "{} {} {} {:?} {} {} {:?} {}",
            e.category(),
            c.type_name,
            c.level,
            point(c.at),
            tenths(c.angle),
            tenths(c.base_offset),
            c.top_level,
            tenths(c.height)
        ),
        Element::Component(c) => format!(
            "component {} {} {} {:?} {} {} {} {}",
            c.family,
            c.type_name,
            c.level,
            point(c.at),
            tenths(c.angle),
            tenths(c.offset),
            c.mirrored,
            serde_json::to_string(&c.params).unwrap_or_default()
        ),
        _ => return None,
    })
}

/// What the elements of `scope` are the same as, where one has twins: their identities now, and before the change.
fn twin_keys(m: &Model, scope: &Scope) -> Option<BTreeSet<String>> {
    scope.ids.map(|ids| {
        let keys = |m: &Model| ids.iter().filter_map(|id| m.elements.get(*id).and_then(|e| identity(m, e))).collect::<Vec<_>>();
        keys(m).into_iter().chain(scope.before.map(keys).unwrap_or_default()).collect()
    })
}

/// Whether elements of this kind can be one another's twins.
fn twin_kind(e: &Element) -> bool {
    matches!(e, Element::Wall(_) | Element::Column(_) | Element::StructuralColumn(_) | Element::Footing(_) | Element::Component(_))
}

/// The elements that may be `e`'s twins in `m`, `e` itself among them: the elements of its kind where it stands, found by what the
/// model keeps (a plan tile and a height for a wall, the kind's few for a column, a group and a height for a component), not among
/// every element. Every twin is among them; others may be.
fn twin_candidates(m: &Model, lookup: &crate::derived::Lookup, e: &Element) -> Vec<Id> {
    match e {
        Element::Wall(w) => {
            // A wall attached to what is over or under it has heights of the model's, which a twin of its own may not share.
            let (lo, hi) = if w.attach_base.is_some() || w.attach_top.is_some() {
                (f64::NEG_INFINITY, f64::INFINITY)
            } else {
                (m.base_z(w), m.top_z(w))
            };
            lookup.walls_near_at(&[(crate::derived::axis_box(w), lo, hi)], 2.0 * TOL).into_iter().collect()
        }
        // The few columns of a project, and a footing among the elements a plan finds no other way: those at its point.
        Element::Column(c) | Element::StructuralColumn(c) => {
            let at = point(c.at);
            let found = lookup.rare("column").chain(lookup.rare("structuralcolumn"));
            found
                .filter(|id| matches!(m.elements.get(*id), Some(Element::Column(o) | Element::StructuralColumn(o)) if point(o.at) == at))
                .collect()
        }
        Element::Footing(c) => {
            let at = point(c.at);
            lookup.other().filter(|id| matches!(m.elements.get(*id), Some(Element::Footing(o)) if point(o.at) == at)).collect()
        }
        Element::Component(c) => {
            let base = m.elevation(c.level) + c.offset;
            lookup.group_between(&crate::derived::component_group(c), base, base).into_iter().collect()
        }
        _ => Vec::new(),
    }
}

/// Elements of one kind that are one another's twins: each group of them, when one is in `scope`.
fn identical(m: &Model, scope: &Scope, out: &mut Vec<Warning>) {
    // With a scope, only the keys of what it holds are looked for, among the elements of the kinds that can be twins, and of
    // those only where the scope's elements stand (now, and before the change).
    let wanted = twin_keys(m, scope);
    if wanted.as_ref().is_some_and(BTreeSet::is_empty) {
        return;
    }
    let mut groups: HashMap<String, Vec<Id>> = HashMap::new();
    let mut take = |id: Id, e: &Element| {
        if let Some(key) = identity(m, e)
            && wanted.as_ref().is_none_or(|w| w.contains(&key))
        {
            groups.entry(key).or_default().push(id);
        }
    };
    match scope.ids {
        None => {
            for (id, e) in m.elements.iter().filter(|(_, e)| twin_kind(e)) {
                take(*id, e);
            }
        }
        Some(ids) => {
            let lookup = m.lookup();
            let mut near: BTreeSet<Id> = BTreeSet::new();
            for id in ids {
                for model in [Some(m), scope.before].into_iter().flatten() {
                    if let Some(e) = model.elements.get(*id).filter(|e| twin_kind(e)) {
                        near.extend(twin_candidates(m, &lookup, e));
                    }
                }
            }
            for id in near {
                if let Some(e) = m.elements.get(id).filter(|e| twin_kind(e)) {
                    take(id, e);
                }
            }
        }
    }
    for (_, mut ids) in groups {
        // Each set of twins that can all be in the model together: elements in other options of one set are no twins of one
        // another, though each may be one of a main-model element's.
        ids.sort_unstable();
        for set in coexisting_sets(m, &ids) {
            let what = cat(m, set[0]);
            let list = set.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ");
            out.push(Warning::new(
                "identical_instances",
                Severity::Warning,
                format!("{what}s {list} are identical and in the same place: delete the extra{}", if set.len() > 2 { "s" } else { "" }),
                set.iter().map(|id| m.guid(*id)).collect(),
            ));
        }
    }
}

/// How far past a change, mm, a room's boundary may be changed by it: a wall's faces, and the ends of the walls joined to it.
fn reach_pad(m: &Model) -> f64 {
    (4.0 * m.types.wall.values().map(|t| t.thickness.abs()).fold(0.0, f64::max)).max(1000.0)
}

/// The rooms the walls don't close round, and those in a space another room has: those of `only` (each with the window its
/// boundary can be looked for in, when it has one), or all of them. What each room's boundary reaches is kept in `reach`, for
/// the next change to tell which rooms it reached.
fn room_pass(m: &Model, only: Option<&BTreeMap<Id, Option<[f64; 4]>>>, reach: &mut RoomReach, out: &mut Vec<Warning>) {
    if only.is_none() {
        reach.rooms.clear();
        reach.whole = true;
    }
    // A room that is no more is no more reached.
    reach.rooms.retain(|id, _| matches!(m.elements.get(*id), Some(Element::Room(_))));
    let pad = reach_pad(m);
    let rooms = crate::rooms::Rooms::new(m);
    // The other rooms of the model, by id: those that may have the space a room is in (the rooms there were and those the change
    // brought, whatever their ids).
    let mut others: Vec<Id> = reach.rooms.keys().copied().chain(only.into_iter().flat_map(|o| o.keys().copied())).collect();
    others.sort_unstable();
    others.dedup();
    let mut found: Vec<(Id, Reach, Result<(), Unbound>)> = Vec::new();
    for (id, e) in m.elements.iter() {
        let Element::Room(r) = e else { continue };
        let window = match only {
            None => None,
            Some(o) => match o.get(id) {
                None => continue,
                Some(w) => *w,
            },
        };
        #[cfg(debug_assertions)]
        REVIEWS.with(|c| c.set((c.get().0, c.get().1, c.get().2 + 1)));
        // Among the lines near where the room was and where the change put them, when that is known; else among the level's.
        let near = window.and_then(|w| {
            let (g, in_wall) = crate::rooms::Rooms::within(m, w, pad).loop_near(r, m.room_area)?;
            let verdict = if in_wall {
                Err(Unbound::NotEnclosed)
            } else {
                match shares(m, &others, *id, r, &g) {
                    Some(other) => Err(Unbound::Shared(other)),
                    None => Ok(()),
                }
            };
            let reach = if in_wall { Reach::Everywhere } else { Reach::Region(g) };
            Some((reach, verdict))
        });
        let (now, verdict) = near.unwrap_or_else(|| {
            let bound = rooms.bound(r, m.room_area);
            let reach = if r.kept.is_some() {
                Reach::Fixed
            } else {
                match &bound {
                    Ok(g) => Reach::Region(g.clone()),
                    Err(Unbound::Shared(_)) => rooms.loop_at(r.level, m.room_area, r.point).map_or(Reach::Everywhere, Reach::Region),
                    Err(Unbound::NotEnclosed) => Reach::Everywhere,
                }
            };
            (reach, bound.map(|_| ()))
        });
        found.push((*id, now, verdict));
    }
    for (id, now, verdict) in found {
        reach.rooms.insert(id, now);
        let Some(Element::Room(r)) = m.elements.get(id) else { continue };
        match verdict {
            Ok(()) => {}
            Err(Unbound::NotEnclosed) => out.push(Warning::new(
                "room_not_enclosed",
                Severity::Warning,
                format!("room {id} ({} {}) is not enclosed: the walls around it no longer close", r.number, r.name),
                vec![m.guid(id)],
            )),
            Err(Unbound::Shared(other)) => out.push(Warning::new(
                "room_redundant",
                Severity::Warning,
                format!(
                    "room {id} ({} {}) is in the space room {} has; two rooms can't share one, so it is unbounded: delete one, \
                     or part them with a room separation line",
                    r.number,
                    r.name,
                    m.shown(other)
                ),
                vec![m.guid(id), m.guid(other)],
            )),
        }
    }
}

/// The room placed before room `id` (of a lower id) on its level whose point lies in `g`: the one that has the space.
/// (Of `others`, the rooms there were, and the rooms there are now among them: a room the change made is of a higher id.)
fn shares(m: &Model, others: &[Id], id: Id, r: &crate::model::Room, g: &Region) -> Option<Id> {
    others.iter().copied().filter(|o| *o < id).find(|o| {
        matches!(m.elements.get(*o), Some(Element::Room(x)) if m.same(x.level, r.level)
                && crate::rooms::share_a_phase(m, x, r) && crate::model::region_holds(g, x.point))
    })
}

/// Something that changed which bounds rooms: where it stood, in the model it was in, and what it was.
struct Mover<'a> {
    model: &'a Model,
    e: &'a Element,
    /// The box in plan the change may have touched: the element's own, grown.
    near: [f64; 4],
}

impl Mover<'_> {
    /// Whether it may bound the rooms of `level`, whose rooms are cut at height `z`: a wall or a column that spans it, a
    /// separation line or a room of the level.
    fn bounds(&self, m: &Model, level: Guid, z: f64) -> bool {
        match self.e {
            Element::Wall(w) => self.model.spans(w, z),
            e @ (Element::Column(_) | Element::StructuralColumn(_)) => self.model.column_spans(e, z),
            Element::RoomSeparator(s) => m.same(s.level, level),
            Element::Room(r) => m.same(r.level, level),
            _ => false,
        }
    }
}

/// The rooms a change reached: those that changed themselves, and those whose boundary, as it was, meets what changed (in the
/// model before it and in the model now) and may be bounded by it. Each with the box its boundary can be looked for in (that
/// boundary's and where the change stood), none for a room with no boundary to go by. `None` when that cannot be said (the rooms
/// kept are not all of them, or something that changed has no shape to look for), and then every room is looked at again.
fn rooms_reached(m: &Model, before: &Model, ids: &BTreeSet<Id>, kept: &RoomReach) -> Option<BTreeMap<Id, Option<[f64; 4]>>> {
    if !kept.whole {
        return None;
    }
    let pad = reach_pad(m);
    let grown = |b: [f64; 4]| [b[0] - pad, b[1] - pad, b[2] + pad, b[3] + pad];
    let mut movers: Vec<Mover<'_>> = Vec::new();
    let mut reached: BTreeMap<Id, Option<[f64; 4]>> = BTreeMap::new();
    for id in ids {
        for model in [m, before] {
            let Some(e) = model.elements.get(*id) else { continue };
            let near = match e {
                Element::Wall(w) => walls::reach(model, w)?,
                Element::Column(_) | Element::StructuralColumn(_) => {
                    let ring = model.column_outline(e);
                    if ring.is_empty() {
                        return None;
                    }
                    ring_box(&ring)
                }
                Element::RoomSeparator(s) => ring_box(&[s.start, s.end]),
                Element::Room(r) => {
                    if std::ptr::eq(model, m) {
                        reached.insert(*id, None);
                    }
                    ring_box(&[r.point])
                }
                _ => continue,
            };
            movers.push(Mover { model, e, near: grown(near) });
        }
    }
    for (id, reach) in &kept.rooms {
        if reached.contains_key(id) {
            continue;
        }
        let Some(Element::Room(r)) = m.elements.get(*id) else { continue };
        let z = m.elevation(r.level) + m.level(r.level).map_or(crate::model::CUT_HEIGHT, |l| l.computation_height);
        let on_level = |c: &&Mover<'_>| c.bounds(m, r.level, z);
        match reach {
            Reach::Fixed => {}
            Reach::Everywhere => {
                if movers.iter().any(|c| on_level(&c)) {
                    reached.insert(*id, None);
                }
            }
            Reach::Region(g) => {
                let mut window = ring_box(&g.outer);
                let mut hit = false;
                for c in movers.iter().filter(on_level).filter(|c| region_meets(&c.near, g)) {
                    hit = true;
                    window = [window[0].min(c.near[0]), window[1].min(c.near[1]), window[2].max(c.near[2]), window[3].max(c.near[3])];
                }
                if hit {
                    // Where the room's point is is in it too.
                    window = [window[0].min(r.point.0), window[1].min(r.point.1), window[2].max(r.point.0), window[3].max(r.point.1)];
                    reached.insert(*id, Some(window));
                }
            }
        }
    }
    Some(reached)
}

/// The box `[x0, y0, x1, y1]` round some points.
fn ring_box(points: &[P2]) -> [f64; 4] {
    let pad = 2.0 * TOL;
    points.iter().fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |b, p| {
        [b[0].min(p.0 - pad), b[1].min(p.1 - pad), b[2].max(p.0 + pad), b[3].max(p.1 + pad)]
    })
}

/// Whether the box meets the region: its outer ring or an island's crosses it, or it lies wholly in the region and not in an island.
fn region_meets(b: &[f64; 4], g: &Region) -> bool {
    if g.outer.is_empty() {
        return true;
    }
    let outer = ring_box(&g.outer);
    if b[0] > outer[2] || b[2] < outer[0] || b[1] > outer[3] || b[3] < outer[1] {
        return false;
    }
    for ring in std::iter::once(&g.outer).chain(g.holes.iter()) {
        if geom::ring_edges(ring).any(|(p, q)| segment_meets(b, p, q)) {
            return true;
        }
    }
    // No ring crosses the box: it is wholly inside the region, wholly in an island, or wholly outside it.
    let corner = P2(b[0], b[1]);
    geom::contains(&g.outer, corner) && !g.holes.iter().any(|h| geom::contains(h, corner))
}

/// Whether the segment from `p` to `q` meets the box (Liang and Barsky's clipping).
fn segment_meets(b: &[f64; 4], p: P2, q: P2) -> bool {
    let d = (q.0 - p.0, q.1 - p.1);
    let (mut lo, mut hi) = (0.0_f64, 1.0_f64);
    for (dir, room) in [(-d.0, p.0 - b[0]), (d.0, b[2] - p.0), (-d.1, p.1 - b[1]), (d.1, b[3] - p.1)] {
        if dir == 0.0 {
            if room < 0.0 {
                return false;
            }
        } else {
            let t = room / dir;
            if dir < 0.0 {
                if t > hi {
                    return false;
                }
                lo = lo.max(t);
            } else {
                if t < lo {
                    return false;
                }
                hi = hi.min(t);
            }
        }
    }
    true
}

/// The families of lighting, outlets or switches in use that hold no connector, so their devices count as a load of zero (a
/// family of plan symbols alone, a symbol set's, is no device). One warning for each family, about its placed devices; with
/// `only`, of those families alone. Most projects have no such family, and then nothing is looked through.
fn devices(m: &Model, only: Option<&BTreeSet<&str>>, out: &mut Vec<Warning>) {
    let bare: BTreeSet<&str> = m
        .families
        .iter()
        .filter(|(name, f)| {
            only.is_none_or(|o| o.contains(name.as_str()))
                && f.category.electrical_device()
                && f.connectors.is_empty()
                && !(f.forms.is_empty() && !f.symbols.is_empty())
        })
        .map(|(name, _)| name.as_str())
        .collect();
    if bare.is_empty() {
        return;
    }
    let mut placed: BTreeMap<&str, Vec<Id>> = BTreeMap::new();
    for (id, e) in m.elements.iter() {
        if let Element::Component(c) = e
            && let Some(name) = bare.get(c.family.as_str()).copied()
        {
            placed.entry(name).or_default().push(*id);
        }
    }
    for (name, ids) in placed {
        let k = ids.len();
        let mut w = Warning::new(
            "device_no_connector",
            Severity::Warning,
            format!(
                "family `{name}` has no connector, so its {k} placed device{} count{} as a load of zero: give it one with `family` `connectors`",
                if k == 1 { "" } else { "s" },
                if k == 1 { "s" } else { "" }
            ),
            ids.iter().map(|id| m.guid(*id)).collect(),
        );
        // About the family: placing one more device of it is no new warning.
        w.key = name.to_string();
        out.push(w);
    }
}

/// Types of one category that share a non-empty Type Mark (Revit's "Elements have duplicate 'Type Mark' values"): a mark names one
/// type, so a schedule or a tag that reads it names two. One warning for each mark, about those types (by their library GUIDs: a
/// type is no element of the plan, so Show has nothing to select). A project's types and a family's are of one category when
/// both are doors, both windows, or both of one component category. Only types change it, and a changed type is a changed
/// setting, a full review: a review of a change to elements keeps the warnings it had.
fn duplicate_type_marks(m: &Model, out: &mut Vec<Warning>) {
    use crate::library::Kind;
    let mut marked: BTreeMap<(String, String), Vec<(Guid, String)>> = BTreeMap::new();
    for (_, entry) in m.library.entries() {
        let (category, label, mark) = match &entry.kind {
            Kind::Type(category) => {
                let Some(identity) = m.identity_of(category, &entry.name) else { continue };
                (category.clone(), entry.name.clone(), identity.type_mark.clone())
            }
            Kind::FamilyType => {
                let Some((name, ty)) = entry.name.split_once(": ") else { continue };
                let Some(family) = m.families.get(name) else { continue };
                let Some(identity) = family.identity.get(ty) else { continue };
                (format!("{:?}", family.category).to_lowercase(), entry.name.clone(), identity.type_mark.clone())
            }
            _ => continue,
        };
        if !mark.is_empty() {
            marked.entry((category, mark)).or_default().push((entry.guid, label));
        }
    }
    for ((category, mark), types) in marked {
        if types.len() < 2 {
            continue;
        }
        let names = types.iter().map(|(_, label)| format!("`{label}`")).collect::<Vec<_>>().join(", ");
        out.push(Warning::new(
            "duplicate_type_mark",
            Severity::Warning,
            format!("{category} types {names} have the same Type Mark, `{mark}`: give each its own, so a mark names one type"),
            types.iter().map(|(guid, _)| *guid).collect(),
        ));
    }
}

/// The stairs of `scope` by their runs whose top came to or under their foot (a level moved, or the stair's own): they climb the
/// risers their runs say, so [`Model::check`] takes them. A level's change is a full review.
fn stairs(m: &Model, scope: &Scope, out: &mut Vec<Warning>) {
    for (id, e) in scope.elements(m) {
        let Element::Stair(st) = e else { continue };
        let (bottom, top) = m.stair_span(st);
        if !st.flights.is_empty() && top <= bottom + TOL {
            out.push(Warning::new(
                "stair_top_under_foot",
                Severity::Warning,
                format!("stair {id}: its top ({top} mm) is not above its foot ({bottom} mm); check its levels and offsets"),
                vec![m.guid(id)],
            ));
        }
    }
}

/// The property lines of `scope` whose boundary crosses itself. A command that draws one so is refused
/// ([`Model::check_edits`]); a file may hold one.
fn property_lines(m: &Model, scope: &Scope, out: &mut Vec<Warning>) {
    for (id, e) in scope.elements(m) {
        if let Element::PropertyLine(pl) = e
            && let Some(said) = crate::sketch::crossings(pl)
        {
            out.push(Warning::new(
                "property_line_crosses",
                Severity::Warning,
                format!("property line {id}: its boundary crosses itself: {said}; redraw it with `property_line_edit`"),
                vec![m.guid(id)],
            ));
        }
    }
}

/// The components of `scope` hosted on a face that no longer reaches them (Revit's lost association): past a wall's end or out
/// of its height, out of a floor's, a ceiling's or a roof's outline or in an opening. Each keeps to the face's plane. A host's
/// change brings its components into the scope, as they point at it.
fn off_faces(m: &Model, scope: &Scope, out: &mut Vec<Warning>) {
    for (id, e) in scope.elements(m) {
        let Element::Component(c) = e else { continue };
        let Some(h @ Hosted { host: HostRef::Face { .. }, .. }) = c.host else { continue };
        if m.host_at(&h).is_none_or(|at| at.on) {
            continue;
        }
        let on = m.work_plane_name(c);
        out.push(Warning::new(
            "component_off_face",
            Severity::Warning,
            format!(
                "component {id} is off its host's face ({on}): it stays on the face's plane carried on; move it back onto the \
                 face, or put it on another work plane with `edit_work_plane`"
            ),
            vec![m.guid(id)],
        ));
    }
}

/// What is amiss in the circuits of `scope`: one with no device (a spare, a note), and a breaker that its hot wire cannot
/// carry. What a wire carries is its type's, a setting, whose change is a full review.
fn circuits(m: &Model, scope: &Scope, out: &mut Vec<Warning>) {
    for (id, e) in scope.elements(m) {
        let Element::Circuit(c) = e else { continue };
        let on = m.elements.id(c.panel).map(|p| format!(" of board {p}")).unwrap_or_default();
        if c.devices.is_empty() {
            out.push(Warning::new(
                "circuit_no_devices",
                Severity::Note,
                format!("circuit {id} (no. {}){on} has no devices: it is a spare", c.number),
                vec![m.guid(id)],
            ));
        }
        if let Some(w) = &c.wires
            && let Some(carries) = m.wire_ampacity(&w.hot.wire_type, w.hot.section)
            && c.rating_a > carries
        {
            out.push(Warning::new(
                "circuit_over_wire",
                Severity::Warning,
                format!(
                    "circuit {id} (no. {}){on}: its {} A breaker is more than the {carries} A its {} mm² {} hot wire carries",
                    c.number, c.rating_a, w.hot.section, w.hot.wire_type
                ),
                vec![m.guid(id)],
            ));
        }
    }
}

/// What parts a family's name from its fault in the key of a `family_fault` warning: no name holds it.
const FAULT_OF: char = '\u{1}';

/// The faults the families hold that a command which edits them would be refused for ([`crate::family::Family::faults`]), a
/// warning each, about the family (by its library GUID: Show has nothing to select). Only a family or the materials' names
/// change them, both settings, so only a full review looks; and one after a change takes from `kept`, the model before it and
/// its warnings, those of each family that is as it was, as looking builds every type of it.
fn family_faults(m: &Model, kept: Option<(&Model, &[Warning])>, out: &mut Vec<Warning>) {
    let kept = kept.filter(|(before, _)| before.materials.keys().eq(m.materials.keys()));
    let mut held: HashMap<&str, Vec<String>> = HashMap::new();
    for w in kept.into_iter().flat_map(|(_, prev)| prev.iter()).filter(|w| w.rule == "family_fault") {
        if let Some((name, fault)) = w.key.split_once(FAULT_OF) {
            held.entry(name).or_default().push(fault.to_string());
        }
    }
    let all_as_they_were = kept.is_some_and(|(before, _)| before.families.same_allocation(&m.families));
    for (name, f) in m.families.iter() {
        let as_it_was = all_as_they_were || kept.and_then(|(before, _)| before.families.get(name)).is_some_and(|was| was == f);
        let faults = if as_it_was { held.remove(name.as_str()).unwrap_or_default() } else { f.faults(&|n| m.materials.contains_key(n)) };
        for fault in faults {
            let mut w = Warning::new(
                "family_fault",
                Severity::Warning,
                format!("family `{name}`: {fault}; put it right in the Family Editor or with `family`"),
                m.library.guid(&crate::library::Kind::Family, name).into_iter().collect(),
            );
            w.key = format!("{name}{FAULT_OF}{fault}");
            out.push(w);
        }
    }
}
