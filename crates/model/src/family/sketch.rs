//! A form's sketch (F5): the lines and arcs a form's profile is drawn with, on its host plane, in that plane's own axes, as
//! Revit's Create Extrusion and Create Revolve sketch them. Each line is a part of its family, with an id and a GUID of its
//! own, so a dimension or a lock (F7) can name it. Its numbers are numbers or formulas over the family's parameters, as a
//! form's other numbers are: what a sketch is drawn with on screen is numbers, and a profile from before sketches (its
//! corners) keeps its formulas as lines.
//!
//! A form is built from its sketch's lines joined end to end into loops, an outline with its holes, an island in a hole an
//! outline again; every loop is swept (or turned), so several loops make one form of several solids. Lines listed end to end by
//! the same numbers and formulas are loops as they stand, however short; any others are joined as the project's sketches are
//! ([`crate::sketch::solve`]). An arc is cut into chords as it is built, within half a millimetre of it ([`super::sides`]). A
//! revolve's axis is a line of its sketch too, marked `axis`: one at most.
//!
//! In a file and a command a line is one flat object: `{id?, guid?, start: [a, b], end: [a, b], turn?}` (an arc turning
//! `turn` degrees counter-clockwise from its start to its end), `{id?, guid?, start, end, centre?, through?, clockwise?}` (an arc
//! about a point or through one, which follows its ends as they flex; `clockwise` goes with a `centre`, and is not read beside a
//! `through` alone, which says the way round itself), `{id?, guid?, centre: [a, b], radius}` (a whole circle),
//! or a straight one with `axis: true`. A form's `profile`, `circle` and `axis`, the shorthands from before sketches, are read
//! as such lines ([`profile_lines`]).

use serde::{Deserialize, Serialize};

use super::{Circle, Expr, Form, ONE_POINT};
use crate::geom::{P2, Region};
use crate::ids::{Guid, Id};
use crate::model::TOL;
use crate::sketch::{Problem, SketchLine};
use crate::walls::Axis;

/// Lines one form's sketch may have.
pub const MAX_SKETCH: usize = 25_000;

/// A line of a form's sketch: its id and GUID, what it is, and whether it is a revolve's axis.
#[derive(Clone, Debug, PartialEq)]
pub struct FormLine {
    pub id: Id,
    pub guid: Guid,
    pub curve: FormCurve,
    /// A revolve's axis: the line its profile turns about, not a line of the profile.
    pub axis: bool,
}

/// What a sketch line is: from one end to the other, straight or turning, or about a centre or through a point; or a whole circle.
#[derive(Clone, Debug, PartialEq)]
pub enum FormCurve {
    /// From `start` to `end`; with a `turn`, an arc turning so many degrees counter-clockwise (clockwise when negative).
    Line {
        start: [Expr; 2],
        end: [Expr; 2],
        turn: Option<Expr>,
    },
    Circle {
        centre: [Expr; 2],
        radius: Expr,
    },
    /// From `start` to `end` about `centre`, counter-clockwise unless `clockwise` (Revit's arcs): its ends are where they are
    /// said to be, so it follows them as they flex, and one back to its own start is a whole turn. With `through`, a point
    /// between its ends, it is the arc of the three, its `centre` only where they stand in a line (an arched window's head,
    /// whose centre follows its width as no sum of parameters does); given no `centre`, `through` says the way round and
    /// `clockwise` is not read.
    /// It has one of the two at least.
    Arc {
        start: [Expr; 2],
        end: [Expr; 2],
        centre: Option<[Expr; 2]>,
        through: Option<[Expr; 2]>,
        clockwise: bool,
    },
}

/// A sketch line as a file and a command give it.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFormLine {
    #[serde(default, skip_serializing_if = "crate::ids::unset")]
    id: Id,
    #[serde(default, skip_serializing_if = "Guid::is_nil")]
    guid: Guid,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    start: Option<[Expr; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    end: Option<[Expr; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    turn: Option<Expr>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    centre: Option<[Expr; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    radius: Option<Expr>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    through: Option<[Expr; 2]>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    clockwise: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    axis: bool,
}

impl TryFrom<RawFormLine> for FormLine {
    type Error = String;
    fn try_from(r: RawFormLine) -> Result<FormLine, String> {
        let round = r.centre.is_some() || r.through.is_some();
        let curve = match (r.start, r.end, r.centre, r.radius) {
            (Some(start), Some(end), None, None) if !round && !r.clockwise => FormCurve::Line { start, end, turn: r.turn },
            (Some(start), Some(end), centre, None) if round && r.turn.is_none() => {
                FormCurve::Arc { start, end, centre, through: r.through, clockwise: r.clockwise }
            }
            (None, None, Some(centre), Some(radius)) if r.turn.is_none() && r.through.is_none() && !r.clockwise => {
                FormCurve::Circle { centre, radius }
            }
            _ => {
                return Err("a sketch line takes `start` and `end` (and for an arc a `turn`, or a `centre` or a point it goes `through`, \
                            and `clockwise`), or a circle's `centre` and `radius`"
                    .into());
            }
        };
        if r.axis && !matches!(curve, FormCurve::Line { turn: None, .. }) {
            return Err("a revolve's `axis` is a straight line: `start` and `end`".into());
        }
        Ok(FormLine { id: r.id, guid: r.guid, curve, axis: r.axis })
    }
}

impl From<FormLine> for RawFormLine {
    fn from(l: FormLine) -> RawFormLine {
        let mut r = RawFormLine { id: l.id, guid: l.guid, axis: l.axis, ..RawFormLine::default() };
        match l.curve {
            FormCurve::Line { start, end, turn } => (r.start, r.end, r.turn) = (Some(start), Some(end), turn),
            FormCurve::Circle { centre, radius } => (r.centre, r.radius) = (Some(centre), Some(radius)),
            FormCurve::Arc { start, end, centre, through, clockwise } => {
                (r.start, r.end, r.centre, r.through, r.clockwise) = (Some(start), Some(end), centre, through, clockwise);
            }
        }
        r
    }
}

impl Serialize for FormLine {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        RawFormLine::from(self.clone()).serialize(s)
    }
}

impl<'de> Deserialize<'de> for FormLine {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<FormLine, D::Error> {
        FormLine::try_from(RawFormLine::deserialize(d)?).map_err(serde::de::Error::custom)
    }
}

impl crate::library::HasPart for FormLine {
    fn ident(&mut self) -> (&mut Id, &mut Guid) {
        (&mut self.id, &mut self.guid)
    }
}

impl FormLine {
    /// A straight line, with no id yet.
    pub fn line(start: [Expr; 2], end: [Expr; 2]) -> FormLine {
        FormLine { id: 0, guid: Guid::default(), curve: FormCurve::Line { start, end, turn: None }, axis: false }
    }

    /// Its numbers, each once.
    pub fn exprs(&self) -> Vec<&Expr> {
        match &self.curve {
            FormCurve::Line { start, end, turn } => start.iter().chain(end).chain(turn).collect(),
            FormCurve::Circle { centre, radius } => centre.iter().chain([radius]).collect(),
            FormCurve::Arc { start, end, centre, through, .. } => {
                start.iter().chain(end).chain(centre.iter().flatten()).chain(through.iter().flatten()).collect()
            }
        }
    }

    /// Its numbers, each once, to change.
    pub fn exprs_mut(&mut self) -> Vec<&mut Expr> {
        match &mut self.curve {
            FormCurve::Line { start, end, turn } => start.iter_mut().chain(end.iter_mut()).chain(turn.iter_mut()).collect(),
            FormCurve::Circle { centre, radius } => centre.iter_mut().chain([radius]).collect(),
            FormCurve::Arc { start, end, centre, through, .. } => {
                start.iter_mut().chain(end.iter_mut()).chain(centre.iter_mut().flatten()).chain(through.iter_mut().flatten()).collect()
            }
        }
    }

    /// Its points (its ends, its centre, the point it goes through) mapped by `f`; a mirroring `f` (`flip`) turns an arc the other way.
    pub fn map_points(&mut self, f: impl Fn(&[Expr; 2]) -> [Expr; 2], flip: bool) {
        match &mut self.curve {
            FormCurve::Line { start, end, turn } => {
                (*start, *end) = (f(start), f(end));
                if flip && let Some(t) = turn {
                    *t = t.negated();
                }
            }
            FormCurve::Circle { centre, .. } => *centre = f(centre),
            FormCurve::Arc { start, end, centre, through, clockwise } => {
                (*start, *end) = (f(start), f(end));
                for p in centre.iter_mut().chain(through.iter_mut()) {
                    *p = f(p);
                }
                // With no centre, the point it goes through says the way round, mapped as it is.
                *clockwise ^= flip && centre.is_some();
            }
        }
    }

    /// It as the project's sketches draw it, its numbers read by `num`: a line, an arc, or a circle. Refused where a number
    /// can't be read, or what it comes to is no line.
    pub fn curve<'a>(&'a self, num: &mut dyn FnMut(&'a Expr) -> Result<f64, String>) -> Result<SketchLine, String> {
        let pt = |p: &'a [Expr; 2], num: &mut dyn FnMut(&'a Expr) -> Result<f64, String>| -> Result<P2, String> {
            Ok(P2(num(&p[0])?, num(&p[1])?))
        };
        let curve = match &self.curve {
            FormCurve::Line { start, end, turn } => {
                let (a, b) = (pt(start, num)?, pt(end, num)?);
                let turn = match turn {
                    Some(t) => num(t)?,
                    None => 0.0,
                };
                if !(turn.is_finite() && turn.abs() < 360.0) {
                    return Err(format!("an arc turns less than a whole turn either way, not {turn} degrees"));
                }
                let arcs = if turn == 0.0 { Vec::new() } else { vec![turn] };
                crate::curves::Curve::Poly { points: vec![a, b], arcs, closed: false }
            }
            FormCurve::Circle { centre, radius } => {
                let c = pt(centre, num)?;
                let r = num(radius)?;
                if !(r.is_finite() && r > 0.0) {
                    return Err(format!("a circle's radius is {r}; it needs one above zero"));
                }
                crate::curves::Curve::Circle { centre: c, radius: r }
            }
            FormCurve::Arc { start, end, centre, through, clockwise } => {
                let (a, b) = (pt(start, num)?, pt(end, num)?);
                let centre = centre.as_ref().map(|c| pt(c, num)).transpose()?;
                let through = through.as_ref().map(|p| pt(p, num)).transpose()?;
                match arc_about(a, b, centre, through, *clockwise)? {
                    Some((c, _)) if a.dist(b) < ONE_POINT => crate::curves::Curve::Circle { centre: c, radius: a.dist(c) },
                    Some((c, clockwise)) => crate::curves::Curve::arc(a, b, turned(a, b, c, clockwise)),
                    None => crate::curves::Curve::line(a, b),
                }
            }
        };
        Ok(SketchLine { id: self.id, guid: self.guid, ..SketchLine::from(curve) })
    }

    /// The points it is built through, its numbers read by `num`: a straight line's ends, an arc's chords from the one to the
    /// other; and whether it closes on itself (a circle, an arc back to its own start), its first point then not said again.
    pub(super) fn points<'a>(&'a self, num: &mut dyn FnMut(&'a Expr) -> Result<f64, String>) -> Result<(Vec<P2>, bool), String> {
        let FormCurve::Arc { start, end, centre, through, clockwise } = &self.curve else {
            return Ok(match chorded(&self.curve(num)?).curve {
                crate::curves::Curve::Poly { points, closed, .. } => (points, closed),
                other => (other.points(), false),
            });
        };
        let mut pt = |p: &'a [Expr; 2]| -> Result<P2, String> { Ok(P2(num(&p[0])?, num(&p[1])?)) };
        let (a, b) = (pt(start)?, pt(end)?);
        let centre = centre.as_ref().map(&mut pt).transpose()?;
        let through = through.as_ref().map(&mut pt).transpose()?;
        let about = match centre {
            // From the one end's distance to the other's, whatever they come to: a fillet of no radius is a corner.
            Some(given) => Some((through.and_then(|m| super::circumcentre(a, m, b)).unwrap_or(given), *clockwise)),
            None => arc_about(a, b, None, through, *clockwise)?,
        };
        let Some((centre, clockwise)) = about else { return Ok((vec![a, b], false)) };
        let mut points = vec![a];
        points.extend(super::shapes::arc2(a, b, centre, clockwise));
        let whole = a.dist(b) < ONE_POINT;
        if !whole {
            points.push(b);
        }
        Ok((points, whole))
    }
}

/// A loop of a profile with the holes in it, and the corners of its outline two of its lines meet at: the rest are an arc's
/// chords'.
#[derive(Clone, Debug)]
pub(super) struct Loop {
    pub region: Region,
    pub breaks: Vec<usize>,
}

/// What lines are where each is listed after the one it goes on from.
enum Rings {
    /// They aren't listed so.
    Loose,
    /// They are, and can't be built: what their profile does.
    Unsound(&'static str),
    Sound(Vec<Loop>),
}

const NO_AREA: &str = "has no area: it needs three corners or more, or a circle";
const CROSSES: &str = "crosses itself";
/// The most pairs of rings and of their edges looked into for one ring crossing another; a profile of more is joined by
/// [`crate::sketch::solve`], which has limits of its own.
const MAX_CROSSINGS: usize = 50_000_000;

/// Where `lines` are rings as they are listed, each ring's place among them: each line starts at what the one before it ends at,
/// the same numbers and formulas, and the last ends where the first starts; a circle is a ring by itself. None where they aren't.
fn chained(lines: &[&FormLine]) -> Option<Vec<std::ops::Range<usize>>> {
    fn ends(l: &FormLine) -> Option<(&[Expr; 2], &[Expr; 2])> {
        match &l.curve {
            FormCurve::Line { start, end, .. } | FormCurve::Arc { start, end, .. } => Some((start, end)),
            FormCurve::Circle { .. } => None,
        }
    }
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(l) = lines.get(i) {
        let mut next = i + 1;
        if let Some((start, mut at)) = ends(l) {
            while let Some((_, end)) = lines.get(next).and_then(|l| ends(l)).filter(|(from, _)| *from == at) {
                at = end;
                next += 1;
            }
            if at != start {
                return None;
            }
        }
        out.push(i..next);
        i = next;
    }
    Some(out)
}

/// The loops `lines` are as they are listed ([`chained`]), `drawn` the points each is built through, sorted by which lies in
/// which: two side by side are two outlines, one in an outline its hole, one in a hole an outline again. One a hair ([`TOL`])
/// over another's edge lies where the rest of it does. Of two that overlap by more, the later is a hole of the earlier, or
/// beside it where that one is a hole: a revolve (`turned`) turns each ring by itself, whatever they share; any other form's
/// are refused where their caps can't be cut, or where they are no outline and hole of one cap.
fn rings(lines: &[&FormLine], drawn: &[(Vec<P2>, bool)], turned: bool) -> Rings {
    fn around<'p>(points: impl Iterator<Item = &'p P2>) -> [f64; 4] {
        points.fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |b, p| {
            [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)]
        })
    }
    let Some(chains) = chained(lines) else { return Rings::Loose };
    let mut work = chains.len().saturating_mul(chains.len());
    if work > MAX_CROSSINGS {
        return Rings::Loose;
    }
    let rings: Vec<(Vec<P2>, Vec<usize>)> = chains
        .into_iter()
        .map(|chain| {
            let (mut ring, mut breaks) = (Vec::new(), Vec::new());
            for (points, closed) in &drawn[chain] {
                breaks.push(ring.len());
                // An open line's last point is the next one's first.
                ring.extend_from_slice(&points[..points.len().saturating_sub(usize::from(!closed))]);
            }
            super::shapes::ccw_marked(ring, breaks)
        })
        .collect();
    let apart = |a: &[f64; 4], b: &[f64; 4]| a[0] > b[2] || b[0] > a[2] || a[1] > b[3] || b[1] > a[3];
    let boxes: Vec<[f64; 4]> = rings.iter().map(|(ring, _)| around(ring.iter())).collect();
    // The rings each ring lies in.
    let mut within: Vec<Vec<usize>> = vec![Vec::new(); rings.len()];
    // The pairs that overlap by more than a hair, or lie one on the other: the later, the earlier.
    let mut tangled: Vec<(usize, usize)> = Vec::new();
    for i in 0..rings.len() {
        for j in 0..i {
            if apart(&boxes[i], &boxes[j]) {
                continue;
            }
            // Only the edges that reach the other ring's box can meet it.
            let near = |k: usize, other: usize| -> Vec<(P2, P2)> {
                crate::geom::ring_edges(&rings[k].0).filter(|(a, b)| !apart(&around([*a, *b].iter()), &boxes[other])).collect()
            };
            let (mine, its) = (near(i, j), near(j, i));
            work = work.saturating_add(mine.len().saturating_mul(its.len()));
            if work > MAX_CROSSINGS {
                return Rings::Loose;
            }
            let any = |test: &dyn Fn((P2, P2), (P2, P2)) -> bool| mine.iter().any(|e| its.iter().any(|f| test(*e, *f)));
            let meet = any(&|(a, b), (c, d)| super::segments_meet(a, b, c, d));
            let sides = [(i, j), (j, i)].map(|(ring, other)| {
                let (ring, outer) = (&rings[ring].0, &rings[other].0);
                if meet { side_of(ring, outer, &boxes[other], &mut work) } else { lies_in(ring, outer) }
            });
            if work > MAX_CROSSINGS {
                return Rings::Loose;
            }
            // Across each other with none of the four ends near the other edge.
            let clear = |p: P2, (a, b): (P2, P2)| crate::geom::dist_to_segment(p, a, b) > TOL;
            let deep = || {
                any(&|e, f| super::segments_cross(e.0, e.1, f.0, f.1) && clear(e.0, f) && clear(e.1, f) && clear(f.0, e) && clear(f.1, e))
            };
            match sides {
                _ if meet && deep() => tangled.push((i, j)),
                [Some(Side::In), Some(Side::Out) | None] => within[i].push(j),
                [Some(Side::Out) | None, Some(Side::In)] => within[j].push(i),
                [Some(Side::Out), Some(Side::Out) | None] | [None, Some(Side::Out)] => {}
                _ => tangled.push((i, j)),
            }
        }
    }
    for (i, j) in &tangled {
        if within[*j].is_empty() {
            within[*i].push(*j);
        }
    }
    let mut out: Vec<Loop> = Vec::new();
    let mut place = vec![usize::MAX; rings.len()];
    for (i, (ring, breaks)) in rings.iter().enumerate().filter(|(i, _)| within[*i].len().is_multiple_of(2)) {
        if ring.len() < 3 || crate::geom::area(ring) < 1.0 {
            return Rings::Unsound(NO_AREA);
        }
        place[i] = out.len();
        out.push(Loop { region: Region { outer: ring.clone(), holes: Vec::new() }, breaks: breaks.clone() });
    }
    for (i, (ring, _)) in rings.iter().enumerate().filter(|(i, _)| !within[*i].len().is_multiple_of(2)) {
        // Of the outlines it lies in, the innermost; the first of all where it lies in holes alone.
        let of = within[i].iter().filter(|j| within[**j].len().is_multiple_of(2)).max_by_key(|j| within[**j].len());
        place[i] = of.map_or(0, |j| place[*j]);
        if let Some(l) = out.get_mut(place[i]) {
            l.region.holes.push(ring.iter().rev().copied().collect());
        }
    }
    if !turned {
        if tangled.iter().any(|(i, j)| place[*i] != place[*j]) {
            return Rings::Unsound(CROSSES);
        }
        let shared: std::collections::BTreeSet<usize> = tangled.iter().map(|(i, _)| place[*i]).collect();
        if shared.iter().filter_map(|k| out.get(*k)).any(|l| super::caps(std::slice::from_ref(&l.region)).is_err()) {
            return Rings::Unsound(CROSSES);
        }
    }
    if out.iter().any(|l| l.region.holes.is_empty() && super::cap(&l.region.outer).is_err()) {
        return Rings::Unsound(CROSSES);
    }
    Rings::Sound(out)
}

/// Where a ring lies of another.
enum Side {
    In,
    Out,
    /// Partly in it and partly out, each by more than [`TOL`].
    Across,
}

/// The corners of `ring` and the middles of its edges.
fn marks_of(ring: &[P2]) -> impl Iterator<Item = P2> + '_ {
    ring.iter().copied().chain(crate::geom::ring_edges(ring).map(|(a, b)| (a + b) * 0.5))
}

/// Where `ring` lies of `outer`, which it doesn't meet: by a point of it that isn't on `outer`'s edge. None where it has none.
fn lies_in(ring: &[P2], outer: &[P2]) -> Option<Side> {
    let on = |p: P2| crate::geom::ring_edges(outer).any(|(a, b)| crate::geom::dist_to_segment(p, a, b) < ONE_POINT);
    marks_of(ring).find(|p| !on(*p)).map(|p| if crate::geom::contains(outer, p) { Side::In } else { Side::Out })
}

/// Where `ring` lies of `outer`, whose box is `reach` and which it meets: by its points further than [`TOL`] from `outer`'s
/// edge, by the furthest where none is. None where all of it is on that edge. `work` counts the edges looked at.
fn side_of(ring: &[P2], outer: &[P2], reach: &[f64; 4], work: &mut usize) -> Option<Side> {
    let (mut inside, mut outside) = (false, false);
    let mut furthest: Option<(f64, bool)> = None;
    for p in marks_of(ring) {
        if p.0 < reach[0] - TOL || p.1 < reach[1] - TOL || p.0 > reach[2] + TOL || p.1 > reach[3] + TOL {
            outside = true;
        } else {
            *work = work.saturating_add(outer.len());
            if *work > MAX_CROSSINGS {
                return None;
            }
            let off = crate::geom::ring_edges(outer).map(|(a, b)| crate::geom::dist_to_segment(p, a, b)).fold(f64::INFINITY, f64::min);
            if off < ONE_POINT {
                continue;
            }
            let lies = crate::geom::contains(outer, p);
            if off > TOL {
                inside |= lies;
                outside |= !lies;
            } else if furthest.is_none_or(|(d, _)| off > d) {
                furthest = Some((off, lies));
            }
        }
        if inside && outside {
            return Some(Side::Across);
        }
    }
    let lies = if inside || outside { Some(inside) } else { furthest.map(|(_, lies)| lies) };
    lies.map(|lies| if lies { Side::In } else { Side::Out })
}

/// The loops `lines` make, read by `num`: as they are listed where each goes on from the one before ([`rings`]), else joined by
/// [`crate::sketch::solve`]. Each outline is counter-clockwise, its holes clockwise. `what` names them in what is said, a
/// profile beside the form's own sketch; none, that sketch. `turned`, it is a revolve's.
pub(super) fn loops_of<'a>(
    lines: &[&'a FormLine],
    what: Option<&str>,
    turned: bool,
    num: &mut dyn FnMut(&'a Expr) -> Result<f64, String>,
) -> Result<Vec<Loop>, String> {
    let said = |e: String| match what {
        Some(what) => format!("its {what}: {e}"),
        None => e,
    };
    let name = what.unwrap_or("profile");
    let mut drawn = Vec::with_capacity(lines.len());
    let mut count = 0;
    for l in lines {
        let points = l.points(num).map_err(said)?;
        // Each corner makes four triangles at least, two of a side and one of each end.
        count += points.0.len();
        if count > super::MAX_BUILT / 4 {
            return Err(format!("its {name} would make more than {} triangles", super::MAX_BUILT));
        }
        drawn.push(points);
    }
    let why = match rings(lines, &drawn, turned) {
        Rings::Sound(loops) => return Ok(loops),
        Rings::Unsound(why) => Some(why),
        Rings::Loose => None,
    };
    let bits = |p: &P2| [p.0.to_bits(), p.1.to_bits()];
    let ends: std::collections::HashSet<[u64; 2]> =
        drawn.iter().flat_map(|(p, _)| p.first().into_iter().chain(p.last())).map(bits).collect();
    let sketch: Vec<SketchLine> = lines
        .iter()
        .zip(drawn)
        .map(|(l, (points, closed))| {
            let curve = crate::curves::Curve::Poly { points, arcs: Vec::new(), closed };
            SketchLine { id: l.id, guid: l.guid, ..SketchLine::from(curve) }
        })
        .collect();
    match (crate::sketch::solve(&sketch), why) {
        (Ok(solved), None) => Ok(solved
            .regions
            .into_iter()
            .map(|region| {
                let breaks = (0..region.outer.len()).filter(|i| ends.contains(&bits(&region.outer[*i]))).collect();
                Loop { region, breaks }
            })
            .collect()),
        // Rings that are listed so and cross or run along each other are named where, as any lines that do are.
        (Err(problems), why) if why.is_none() || problems.iter().any(|p| matches!(p, Problem::Cross { .. } | Problem::Overlap { .. })) => {
            Err(said(crate::sketch::say(&problems, &crate::sketch::namer(&sketch))))
        }
        (_, why) => Err(format!("its {name} {}", why.unwrap_or(CROSSES))),
    }
}

/// Where an arc of a sketch ([`FormCurve::Arc`]) from `a` to `b` has its centre, and whether it runs clockwise about it; none
/// where it is straight (the point it goes `through` is in line with its ends, and it was given no centre).
pub(super) fn arc_about(a: P2, b: P2, centre: Option<P2>, through: Option<P2>, clockwise: bool) -> Result<Option<(P2, bool)>, String> {
    let of_three = through.and_then(|m| super::circumcentre(a, m, b).map(|c| (m, c)));
    let (c, clockwise) = match (of_three, centre) {
        (Some((_, c)), Some(_)) => (c, clockwise),
        // From `a` round to a point between them and on to `b`: clockwise where they turn right.
        (Some((m, c)), None) => (c, (m - a).cross(b - m) < 0.0),
        (None, Some(c)) => (c, clockwise),
        (None, None) if a.dist(b) < ONE_POINT => return Err("an arc back to its own start needs its `centre`".into()),
        (None, None) => return Ok(None),
    };
    let r = a.dist(c);
    if !(r.is_finite() && r > 0.0) {
        return Err(format!("an arc's radius is {r}; it needs one above zero"));
    }
    Ok(Some((c, clockwise)))
}

/// Degrees the arc from `a` to `b` about `c` turns, counter-clockwise, negative where it is `clockwise`: less than a whole turn;
/// nothing where both ends are one way from `c`.
fn turned(a: P2, b: P2, c: P2, clockwise: bool) -> f64 {
    let angle = |p: P2| (p.1 - c.1).atan2(p.0 - c.0).to_degrees();
    let turn = (if clockwise { angle(a) - angle(b) } else { angle(b) - angle(a) }).rem_euclid(360.0);
    match turn {
        t if t >= 360.0 - 1e-9 => 0.0,
        t if clockwise => -t,
        t => t,
    }
}

/// The ends and turn of a straight line or an arc, or a circle's centre and radius: what [`FormLine::curve`] gives, read
/// back as sketch lines are drawn. None for what a form's sketch doesn't hold (an ellipse, a spline, a polyline of more
/// than one piece).
pub fn line_of(l: &SketchLine) -> Option<FormLine> {
    use crate::curves::Curve;
    let n = |x: f64| Expr::Number(x);
    let pt = |p: P2| [n(p.0), n(p.1)];
    let curve = match &l.curve {
        Curve::Poly { points, arcs, closed: false } if points.len() == 2 => {
            let turn = arcs.first().copied().filter(|t| *t != 0.0);
            FormCurve::Line { start: pt(points[0]), end: pt(points[1]), turn: turn.map(n) }
        }
        Curve::Circle { centre, radius } => FormCurve::Circle { centre: pt(*centre), radius: n(*radius) },
        _ => return None,
    };
    Some(FormLine { id: l.id, guid: l.guid, curve, axis: false })
}

/// Sketch lines as a form's sketch holds them: each polyline cut into its pieces (the first keeping the line's id and GUID),
/// an ellipse or a spline left out (a form's sketch has none).
pub fn lines_of(lines: &[SketchLine]) -> Vec<FormLine> {
    let mut out = Vec::new();
    for l in lines {
        match line_of(l) {
            Some(f) => out.push(f),
            None => {
                for (k, piece) in crate::curves::explode(&l.curve).into_iter().enumerate() {
                    let sl = SketchLine::from(piece);
                    if let Some(mut f) = line_of(&sl) {
                        if k == 0 {
                            (f.id, f.guid) = (l.id, l.guid);
                        }
                        out.push(f);
                    }
                }
            }
        }
    }
    out
}

/// A profile's corners, in turn, as a closed loop of straight lines, the last back to the first.
pub fn profile_lines(corners: &[[Expr; 2]]) -> Vec<FormLine> {
    let n = corners.len();
    (0..n).map(|i| FormLine::line(corners[i].clone(), corners[(i + 1) % n].clone())).collect()
}

/// A circle as a sketch line.
pub fn circle_line(c: &Circle) -> FormLine {
    FormLine { id: 0, guid: Guid::default(), curve: FormCurve::Circle { centre: c.centre.clone(), radius: c.radius.clone() }, axis: false }
}

/// A revolve's axis as a sketch line.
pub fn axis_line(axis: &[[Expr; 2]; 2]) -> FormLine {
    FormLine { axis: true, ..FormLine::line(axis[0].clone(), axis[1].clone()) }
}

/// `new` (lines drawn on screen, by sketch mode) with what `old` held where they are the same: a line that keeps the GUID
/// it had and comes, read by `num`, to where it was shown (`shown`: `old` as the type flexes it, F7b; within [`TOL`]) keeps
/// what `old` holds, its formulas; a line moved or new holds numbers.
pub fn kept(old: &[FormLine], shown: &[FormLine], new: Vec<FormLine>, num: &mut dyn FnMut(&Expr) -> Result<f64, String>) -> Vec<FormLine> {
    let mut same = |a: &FormLine, b: &FormLine| -> bool {
        let (Ok(x), Ok(y)) = (a.curve(num), b.curve(num)) else { return false };
        let (px, py) = (x.curve.handles(), y.curve.handles());
        matches!(&x.curve, crate::curves::Curve::Circle { .. }) == matches!(&y.curve, crate::curves::Curve::Circle { .. })
            && px.len() == py.len()
            && px.iter().zip(&py).all(|(p, q)| p.dist(*q) <= TOL)
            && (x.curve.length() - y.curve.length()).abs() <= TOL
    };
    new.into_iter()
        .map(|l| {
            let was = old.iter().find(|o| !o.guid.is_nil() && o.guid == l.guid && o.axis == l.axis);
            let seen = shown.iter().find(|o| !o.guid.is_nil() && o.guid == l.guid && o.axis == l.axis).or(was);
            match (was, seen) {
                (Some(o), Some(s)) if same(s, &l) => o.clone(),
                _ => l,
            }
        })
        .collect()
}

impl Form {
    /// The lines of its profile: all of its sketch but its axis.
    pub fn boundary(&self) -> impl Iterator<Item = &FormLine> {
        self.sketch.iter().filter(|l| !l.axis)
    }

    /// Its axis' line, when it is a revolve.
    pub fn axis_line(&self) -> Option<&FormLine> {
        self.sketch.iter().find(|l| l.axis)
    }

    /// The ends of its axis, when it is a revolve.
    pub fn axis(&self) -> Option<[[Expr; 2]; 2]> {
        self.axis_ends().map(|[a, b]| [a.clone(), b.clone()])
    }

    /// The ends of its axis, as it holds them.
    pub fn axis_ends(&self) -> Option<[&[Expr; 2]; 2]> {
        match self.axis_line().map(|l| &l.curve) {
            Some(FormCurve::Line { start, end, .. }) => Some([start, end]),
            _ => None,
        }
    }

    /// Whether it is a revolve: its sketch has an axis.
    pub fn revolves(&self) -> bool {
        self.axis_line().is_some()
    }

    /// Its profile's corners in turn, when its profile is one closed loop of straight lines, each starting where the one
    /// before it ended, as a profile from before sketches is (and as the Forms tab's corners type one).
    pub fn corners(&self) -> Option<Vec<[Expr; 2]>> {
        Some(self.corner_refs()?.into_iter().cloned().collect())
    }

    /// Its corners as it holds them, as [`Form::corners`] finds them.
    fn corner_refs(&self) -> Option<Vec<&[Expr; 2]>> {
        let lines: Vec<&FormLine> = self.boundary().collect();
        if lines.is_empty() {
            return None;
        }
        let mut out = Vec::with_capacity(lines.len());
        for (i, l) in lines.iter().enumerate() {
            let FormCurve::Line { start, end, turn: None } = &l.curve else { return None };
            let FormCurve::Line { start: next, .. } = &lines[(i + 1) % lines.len()].curve else { return None };
            if end != next {
                return None;
            }
            out.push(start);
        }
        Some(out)
    }

    /// Its profile's circle, when its profile is one circle.
    pub fn circle(&self) -> Option<Circle> {
        self.circle_ref().map(|(centre, radius)| Circle { centre: centre.clone(), radius: radius.clone() })
    }

    /// Its circle's centre and radius as it holds them.
    pub(crate) fn circle_ref(&self) -> Option<(&[Expr; 2], &Expr)> {
        let mut lines = self.boundary();
        match (lines.next().map(|l| &l.curve), lines.next()) {
            (Some(FormCurve::Circle { centre, radius }), None) => Some((centre, radius)),
            _ => None,
        }
    }

    /// Its profile made these corners, a closed loop of straight lines: the lines it had keep their ids and GUIDs by place.
    pub fn set_corners(&mut self, corners: &[[Expr; 2]]) {
        self.set_boundary(profile_lines(corners));
    }

    /// Its profile made this circle, its line keeping the id and GUID of its profile's first.
    pub fn set_circle(&mut self, c: &Circle) {
        self.set_boundary(vec![circle_line(c)]);
    }

    /// Its profile's lines made `lines`, each without an id taking the one at its place before; its axis stays.
    pub fn set_boundary(&mut self, mut lines: Vec<FormLine>) {
        let mut old: Vec<FormLine> = self.boundary().cloned().collect();
        crate::library::keep_parts(&mut old, &mut lines);
        let axis = self.axis_line().cloned();
        self.sketch = lines;
        self.sketch.extend(axis);
    }

    /// Its axis made `axis` (none, no longer a revolve), its line keeping the id and GUID it had.
    pub fn set_axis(&mut self, axis: Option<&[[Expr; 2]; 2]>) {
        let was = self.axis_line().cloned();
        self.sketch.retain(|l| !l.axis);
        if let Some(a) = axis {
            let mut line = axis_line(a);
            if let Some(w) = was {
                (line.id, line.guid) = (w.id, w.guid);
            }
            self.sketch.push(line);
        }
    }

    /// Its sketch's lines without an id of their own taking those of `old`'s by place, its profile's from its profile's and
    /// its axis' from its axis': a form given again keeps its lines.
    pub fn keep_lines(&mut self, old: &Form) {
        for axis in [false, true] {
            let mut was = old.sketch.iter().filter(|l| l.axis == axis);
            for l in self.sketch.iter_mut().filter(|l| l.axis == axis) {
                let Some(o) = was.next() else { break };
                if crate::ids::unset(&l.id) && l.guid.is_nil() {
                    (l.id, l.guid) = (o.id, o.guid);
                }
            }
        }
        // A Blend's top and a sweep's profiles (F6), each from its own.
        let keep = |new: &mut [FormLine], old: &[FormLine]| {
            for (l, o) in new.iter_mut().zip(old) {
                if crate::ids::unset(&l.id) && l.guid.is_nil() {
                    (l.id, l.guid) = (o.id, o.guid);
                }
            }
        };
        keep(&mut self.top, &old.top);
        if let (Some(s), Some(o)) = (self.sweep.as_mut(), old.sweep.as_ref()) {
            keep(&mut s.profile, &o.profile);
            keep(&mut s.end, &o.end);
        }
    }

    /// Its sketch's numbers, each once, and its top's and profiles' (F6).
    pub fn sketch_exprs(&self) -> impl Iterator<Item = &Expr> {
        self.all_lines().flat_map(FormLine::exprs)
    }

    /// The loops its profile makes, read by `num` for a type: each outline counter-clockwise with its holes clockwise, the
    /// first drawn first; an arc cut into chords. Refused, saying why: a number it can't read, more lines than it may have, a
    /// profile with no area, and the problems [`crate::sketch::solve`] names (lines that don't close, cross or overlap), each line by its id.
    pub fn loops<'a>(&'a self, num: &mut dyn FnMut(&'a Expr) -> Result<f64, String>) -> Result<Vec<Region>, String> {
        let lines: Vec<&'a FormLine> = self.boundary().collect();
        if self.sketch.len() > MAX_SKETCH {
            return Err(format!("its sketch has {} lines, more than {MAX_SKETCH}", self.sketch.len()));
        }
        if self.sketch.iter().filter(|l| l.axis).count() > 1 {
            return Err("its sketch has more than one axis: a revolve turns about one".into());
        }
        if lines.is_empty() {
            return Err("its sketch has no lines: draw its profile".into());
        }
        Ok(loops_of(&lines, None, self.revolves(), num)?.into_iter().map(|l| l.region).collect())
    }
}

/// Sketch lines read off screen checked as Finish Edit Mode checks them, before any form is made of them: what
/// [`crate::sketch::solve`] finds wrong (lines that don't close into loops, cross or overlap, no lines at all), with each
/// line's place in `lines`; then, for a revolve, its `axis` (none, more than one) and loops that cross it.
pub fn finish_check(lines: &[SketchLine], axis: Option<[P2; 2]>, revolve: bool) -> Result<(), Finish> {
    let drawn: Vec<SketchLine> = lines.iter().map(chorded).collect();
    let solved = crate::sketch::solve(&drawn).map_err(Finish::Problems)?;
    if revolve {
        let [a, b] = axis.ok_or(Finish::NoAxis)?;
        if a.dist(b) <= TOL {
            return Err(Finish::NoAxis);
        }
        let left = (b - a).unit().perp();
        let sides: Vec<f64> = solved
            .regions
            .iter()
            .flat_map(|r| r.outer.iter().chain(r.holes.iter().flatten()))
            .map(|p| (*p - a).dot(left))
            .map(|d| if d.abs() <= TOL { 0.0 } else { d })
            .collect();
        if sides.iter().any(|d| *d < 0.0) && sides.iter().any(|d| *d > 0.0) {
            return Err(Finish::CrossesAxis);
        }
    }
    Ok(())
}

/// Why Finish Edit Mode can't make a form of a sketch.
#[derive(Clone, Debug, PartialEq)]
pub enum Finish {
    /// The lines don't make loops, as [`crate::sketch::solve`] says.
    Problems(Vec<Problem>),
    /// A revolve with no axis line.
    NoAxis,
    /// A revolve's profile on both sides of its axis.
    CrossesAxis,
}

/// A line or an arc as straight pieces, an arc's as many as keep within half a millimetre of it ([`super::sides`]), a circle's
/// all round: what a form is built of, and what its loops are found from. It keeps its id and GUID.
fn chorded(l: &SketchLine) -> SketchLine {
    use crate::curves::Curve;
    let curve = match &l.curve {
        Curve::Poly { points, arcs, closed: false } if points.len() == 2 && arcs.first().is_some_and(|t| *t != 0.0) => {
            let ax = Axis::new(points[0], points[1], arcs[0]);
            let n = super::sides(arcs[0].to_radians(), ax.radius().unwrap_or(0.0));
            let len = ax.length();
            let mut pts: Vec<P2> = (0..n).map(|k| ax.at(len * k as f64 / n as f64, 0.0)).collect();
            pts[0] = points[0];
            pts.push(points[1]);
            Curve::Poly { points: pts, arcs: Vec::new(), closed: false }
        }
        Curve::Circle { centre, radius } => {
            let n = super::sides(std::f64::consts::TAU, *radius);
            let ring = (0..n)
                .map(|k| (k as f64 * std::f64::consts::TAU / n as f64).sin_cos())
                .map(|(s, c)| P2(centre.0 + radius * c, centre.1 + radius * s))
                .collect();
            Curve::Poly { points: ring, arcs: Vec::new(), closed: true }
        }
        other => other.clone(),
    };
    SketchLine { curve, ..l.clone() }
}

/// The most edges of other forms a sketch snaps to and picks.
pub const MAX_EDGES: usize = 20_000;
/// How far a reference plane's trace runs either way across a sketch's plane, mm: past anything a family holds.
const TRACE: f64 = 100_000.0;
/// How far apart, degrees, two faces of a solid turn at an edge for it to be one of its edges as drawn: less, and it is a
/// facet of a curved surface or a cap's diagonal.
const CREASE: f64 = 20.0;

/// What a sketch on a plane snaps to and picks (F5), in that plane's own axes: the traces of the family's reference planes
/// across it (lines with no ends), and the edges of its other forms and its reference lines, as seen square on to it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Targets {
    pub traces: Vec<(P2, P2)>,
    pub segments: Vec<(P2, P2)>,
}

/// The edges of solid `tris` as drawn: where two faces meet at more than [`CREASE`], or where a face has no neighbour.
pub fn creases(tris: &[[crate::geom::v3::P3; 3]]) -> Vec<(crate::geom::v3::P3, crate::geom::v3::P3)> {
    use crate::geom::v3::{P3, cross, dot};
    use std::collections::HashMap;
    let key = |p: &P3| p.map(|x| (x * 1e3).round() as i64);
    // Each edge by its ends to the micron: its ends, and the normals of the faces that share it.
    type Shared = (P3, P3, Vec<P3>);
    let mut edges: HashMap<([i64; 3], [i64; 3]), Shared> = HashMap::new();
    for t in tris {
        let n = cross(std::array::from_fn(|i| t[1][i] - t[0][i]), std::array::from_fn(|i| t[2][i] - t[0][i]));
        let len = dot(n, n).sqrt();
        if len <= 1e-12 {
            continue;
        }
        let n = n.map(|x| x / len);
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            let (ka, kb) = (key(&a), key(&b));
            if ka == kb {
                continue;
            }
            let id = if ka < kb { (ka, kb) } else { (kb, ka) };
            edges.entry(id).or_insert_with(|| (a, b, Vec::new())).2.push(n);
        }
    }
    let crease = CREASE.to_radians().cos();
    let mut out: Vec<(P3, P3)> = edges
        .into_values()
        .filter(|(_, _, ns)| match ns.as_slice() {
            [a, b] => dot(*a, *b) < crease,
            _ => true,
        })
        .map(|(a, b, _)| (a, b))
        .collect();
    out.sort_by(|x, y| {
        x.0.partial_cmp(&y.0).unwrap_or(std::cmp::Ordering::Equal).then(x.1.partial_cmp(&y.1).unwrap_or(std::cmp::Ordering::Equal))
    });
    out.truncate(MAX_EDGES);
    out
}

impl super::Family {
    /// The edges of its forms but `skip` (the one being sketched again), sized by `values`, in its own axes, and its
    /// reference lines and the lines its reference planes were drawn as: what Pick Lines picks in {3D}.
    pub fn edges_3d(
        &self,
        values: &std::collections::BTreeMap<String, super::Val>,
        skip: Option<usize>,
    ) -> Vec<(crate::geom::v3::P3, crate::geom::v3::P3)> {
        let mut read = std::collections::HashMap::new();
        let mut out: Vec<(crate::geom::v3::P3, crate::geom::v3::P3)> = Vec::new();
        for i in (0..self.forms.len()).filter(|i| Some(*i) != skip) {
            if let Ok(Some(piece)) = self.solid(i, values, &mut read) {
                out.extend(creases(&piece.tris));
            }
            if out.len() >= MAX_EDGES {
                break;
            }
        }
        out.extend(self.lines.iter().map(|l| (l.start, l.end)));
        out.extend(self.planes.iter().filter(|p| !p.datum()).map(|p| (p.start, p.end)));
        out.truncate(MAX_EDGES);
        out
    }

    /// What a sketch on `host` snaps to, in its axes ([`Targets`]): each reference plane's trace across it (none for one
    /// parallel to it), and the other forms' edges and the reference lines seen square on to it (none for one square to it).
    pub fn sketch_targets(
        &self,
        values: &std::collections::BTreeMap<String, super::Val>,
        host: &super::PlaneRef,
        skip: Option<usize>,
    ) -> Targets {
        use crate::geom::v3::{cross, dot};
        let Ok(f) = self.frame(host) else { return Targets::default() };
        let mut t = Targets::default();
        for plane in &self.planes {
            let g = plane.frame();
            let d = cross(f.z, g.z);
            let dd = dot(d, d);
            if dd < 1e-12 {
                continue;
            }
            // The point of both planes nearest the family's origin, and the way their crossing runs.
            let (h1, h2) = (dot(f.z, f.origin), dot(g.z, g.origin));
            let (a, b) = (cross(g.z, d), cross(d, f.z));
            let p0: crate::geom::v3::P3 = std::array::from_fn(|i| (h1 * a[i] + h2 * b[i]) / dd);
            let (q, _) = f.local(p0);
            let u = P2(dot(d, f.x), dot(d, f.y)).unit();
            t.traces.push((q - u * TRACE, q + u * TRACE));
        }
        for (a, b) in self.edges_3d(values, skip) {
            let ((p, _), (q, _)) = (f.local(a), f.local(b));
            if p.dist(q) > TOL {
                t.segments.push((p, q));
            }
        }
        t
    }
}

/// Edge `(a, b)` of the family seen square on to plane `f`: its ends in the plane's axes, or why it has no line there.
pub fn on_plane(f: &super::Frame, (a, b): (crate::geom::v3::P3, crate::geom::v3::P3)) -> Result<(P2, P2), String> {
    let ((p, _), (q, _)) = (f.local(a), f.local(b));
    if p.dist(q) <= TOL {
        return Err("it runs square to the work plane: it has no line on it".into());
    }
    Ok((p, q))
}
