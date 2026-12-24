//! Work planes: the plane a 3D view sketches on, as Revit's Work Plane > Set, and more than Revit's: a level, a surface of
//! the model (a wall's face, a roof's slope), or the plane through three points, each moved off by an offset along its
//! normal. A 3D view keeps its own (`View3D::work_plane`, set by the `work_plane` command); without one it sketches on the
//! lowest level, as Revit's 3D view does.
//!
//! A work plane may lie at any angle, upright too, for what is sketched on a wall (an opening, later). What is set on it is
//! up to the tool: floors, ceilings, roofs and shafts need a level one ([`is_level`]), and stand on the level below it
//! ([`host`]).
//!
//! Apart from the view's plane, a tool that draws on what is under the cursor (Wall, a component) takes the 3D view's
//! cursor plane (`bimcraft-render`'s `view3d::cursor_plane`): the level face there, at its height, as a level and an offset
//! over it, which the plan's tools and their commands take; where nothing is under the cursor, the lowest level's plane.

use serde::{Deserialize, Serialize};

use crate::geom::P2;
use crate::geom::v3::{P3, add, cross, dot, mul, sub, unit};
use crate::model::{Element, Guid, Id, MAX_COORD, Model, TOL};
use crate::walls::Plane;

/// A 3D view's work plane: on `level`, through three `points`, on a `surface` picked on the model, or on a reference plane
/// of the project (`ref_plane`, T12); `offset` mm off it, along its normal (up, for a level).
///
/// On a reference plane it follows the plane: the plane moved or turned moves it. Its `surface` is kept beside it as where
/// the plane is now ([`Model::settle_work_planes`], after every command), so a build that doesn't know `ref_plane` (which
/// leaves the key out as it reads the file) reads the same plane, only no longer following it: what Dissociate makes of it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkPlane {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<Guid>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub offset: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub points: Option<Box<[[f64; 3]; 3]>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface: Option<Surface>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ref_plane: Option<Guid>,
}

/// A surface of the model a work plane was set on: a point of it and the way it faces.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Surface {
    pub point: [f64; 3],
    pub normal: [f64; 3],
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

/// A plane in space: a point of it, and its normal, a unit vector.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub origin: P3,
    pub normal: P3,
}

impl Frame {
    /// The level plane at height `z`.
    pub fn flat(z: f64) -> Frame {
        Frame { origin: [0.0, 0.0, z], normal: [0.0, 0.0, 1.0] }
    }

    /// How steep it is, degrees from level: 0 lying level, 90 upright.
    pub fn slope(&self) -> f64 {
        self.normal[2].abs().clamp(0.0, 1.0).acos().to_degrees()
    }

    /// As a plane over the plan, as a sketch is drawn on: none for an upright one.
    pub fn over_plan(&self) -> Option<Plane> {
        let [nx, ny, nz] = self.normal;
        (nz.abs() > 1e-9).then(|| {
            let g = P2(-nx / nz, -ny / nz);
            Plane { z: self.origin[2] - g.dot(P2(self.origin[0], self.origin[1])), g }
        })
    }

    /// Two unit vectors across it: across is level (east on a level plane), up goes up it (north on a level one).
    pub fn axes(&self) -> (P3, P3) {
        let level = cross([0.0, 0.0, 1.0], self.normal);
        let across = if dot(level, level) < 1e-12 { [1.0, 0.0, 0.0] } else { unit(level) };
        (across, unit(cross(self.normal, across)))
    }

    /// The point of it nearest `p`.
    pub fn nearest(&self, p: P3) -> P3 {
        sub(p, mul(self.normal, dot(sub(p, self.origin), self.normal)))
    }

    /// Moved `by` mm along its normal.
    pub fn moved(self, by: f64) -> Frame {
        Frame { origin: add(self.origin, mul(self.normal, by)), ..self }
    }
}

impl From<Plane> for Frame {
    /// A plane over the plan, as a sloped floor's top is, as a plane in space.
    fn from(p: Plane) -> Frame {
        Frame { origin: [0.0, 0.0, p.z], normal: unit([-p.g.0, -p.g.1, 1.0]) }
    }
}

impl WorkPlane {
    /// On level `level`, `offset` mm above it.
    pub fn on(level: Guid, offset: f64) -> WorkPlane {
        WorkPlane { level: Some(level), offset, ..WorkPlane::default() }
    }

    /// The plane it is in `m`, or what's wrong with it, said so as to be fixed.
    pub fn resolve(&self, m: &Model) -> Result<Frame, String> {
        if !self.offset.is_finite() || self.offset.abs() > MAX_COORD {
            return Err(format!("its offset {} isn't a length", self.offset));
        }
        if let Some(g) = self.ref_plane {
            if self.level.is_some() || self.points.is_some() {
                return Err("a work plane on a `ref_plane` has no `level` or `points` beside it".into());
            }
            let f = match m.elements.get(g) {
                Some(Element::RefPlane(rp)) => rp.frame(),
                Some(e) => return Err(format!("its `ref_plane` is a {}, not a reference plane", e.category())),
                None => return Err("its reference plane isn't in the project".into()),
            };
            return Ok(Frame { origin: f.origin, normal: f.z }.moved(self.offset));
        }
        let plane = match (&self.level, &self.points, &self.surface) {
            (Some(level), None, None) => {
                if m.elements.get(*level).is_none() {
                    return Err("its level isn't in the project".into());
                }
                Frame::flat(m.elevation(*level))
            }
            (None, Some(points), None) => through(points)?,
            (None, None, Some(s)) => on_surface(s)?,
            (None, None, None) => return Err("a work plane needs a `level`, three `points` or a `surface`".into()),
            _ => return Err("a work plane is on a `level`, through three `points` or on a `surface`: only one of them".into()),
        };
        Ok(plane.moved(self.offset))
    }

    /// How steep it is, degrees from level: 0 for one on a level.
    pub fn slope(&self, m: &Model) -> f64 {
        self.resolve(m).map_or(0.0, |p| p.slope())
    }

    /// What the Work Plane dialog calls it, as Revit's Current Work Plane: `Level : Level 1`, `Reference Plane : Ramp` (its
    /// id where it has no name); a surface `Surface` and three points `Three points`. Its offset is not said.
    pub fn name(&self, m: &Model) -> String {
        if let Some(g) = self.ref_plane {
            return match m.elements.get(g) {
                Some(Element::RefPlane(rp)) if !rp.name.is_empty() => format!("Reference Plane : {}", rp.name),
                _ => format!("Reference Plane : {}", m.shown(g)),
            };
        }
        match (&self.level, &self.surface, &self.points) {
            (Some(g), ..) => format!("Level : {}", m.level(*g).map(|l| l.name.as_str()).unwrap_or_default()),
            (None, Some(_), _) => "Surface".into(),
            (None, None, Some(_)) => "Three points".into(),
            // Unset: the lowest level, as the view sketches on.
            _ => m.levels().first().map(|(_, l)| format!("Level : {}", l.name)).unwrap_or_default(),
        }
    }

    /// The same plane, no longer following its reference plane (Dissociate): where the plane is now, as a surface. None for
    /// one that follows nothing.
    pub fn dissociated(&self, m: &Model) -> Option<WorkPlane> {
        self.ref_plane?;
        let f = WorkPlane { offset: 0.0, ..self.clone() }.resolve(m).ok()?;
        Some(WorkPlane { surface: Some(Surface { point: f.origin, normal: f.normal }), ref_plane: None, ..self.clone() })
    }
}

impl Model {
    /// The 3D views whose work plane follows a reference plane and isn't where the plane is now, each with its work plane
    /// as it is to be: its `surface` where the plane is; or, the plane gone, dissociated where it last was.
    pub fn unsettled_work_planes(&self) -> Vec<(Id, WorkPlane)> {
        self.rare("view3d")
            .into_iter()
            .filter_map(|id| {
                let Some(Element::View3D(v)) = self.elements.get(id) else { return None };
                let wp = v.work_plane.as_ref()?;
                let g = wp.ref_plane?;
                let next = match self.elements.get(g) {
                    Some(Element::RefPlane(rp)) => {
                        let f = rp.frame();
                        WorkPlane { surface: Some(Surface { point: f.origin, normal: f.z }), ..(**wp).clone() }
                    }
                    _ => WorkPlane { ref_plane: None, ..(**wp).clone() },
                };
                (next != **wp).then_some((id, next))
            })
            .collect()
    }

    /// Each 3D view's work plane that follows a reference plane put where the plane is ([`Model::unsettled_work_planes`]).
    pub fn settle_work_planes(&mut self) {
        for (id, wp) in self.unsettled_work_planes() {
            if let Some(Element::View3D(v)) = self.elements.get_mut(id) {
                v.work_plane = Some(Box::new(wp));
            }
        }
    }
}

/// The work planes a 3D view may be set on by name, as the Work Plane dialog's Name lists them: each level, low to high
/// (`Level : Level 1`), then each named reference plane of the project by name (`Reference Plane : Ramp`).
pub fn choices(m: &Model) -> Vec<(WorkPlane, String)> {
    let mut out: Vec<(WorkPlane, String)> =
        m.levels().into_iter().map(|(id, l)| (WorkPlane::on(m.guid(id), 0.0), format!("Level : {}", l.name))).collect();
    let mut planes: Vec<(String, Guid)> = m
        .rare("refplane")
        .into_iter()
        .filter_map(|id| match m.elements.get(id) {
            Some(Element::RefPlane(rp)) if !rp.name.is_empty() => Some((rp.name.clone(), m.guid(id))),
            _ => None,
        })
        .collect();
    planes.sort();
    out.extend(
        planes.into_iter().map(|(n, g)| (WorkPlane { ref_plane: Some(g), ..WorkPlane::default() }, format!("Reference Plane : {n}"))),
    );
    out
}

/// The work plane named `name`: a label [`choices`] lists, or a level's or a named reference plane's own name. A name that
/// is both a level's and a plane's is refused, naming both labels, as is one that is neither.
pub fn by_name(m: &Model, name: &str) -> Result<WorkPlane, String> {
    let all = choices(m);
    let name = name.trim();
    if let Some((wp, _)) = all.iter().find(|(_, label)| label == name) {
        return Ok(wp.clone());
    }
    let bare: Vec<&(WorkPlane, String)> = all.iter().filter(|(_, label)| label.split_once(" : ").is_some_and(|(_, n)| n == name)).collect();
    match bare[..] {
        [(wp, _)] => Ok(wp.clone()),
        [] => {
            let names: Vec<&str> = all.iter().map(|(_, l)| l.as_str()).collect();
            Err(format!("no level or named reference plane is `{name}`; the work planes by name are: {}", names.join(", ")))
        }
        _ => {
            let labels: Vec<&str> = bare.iter().map(|(_, l)| l.as_str()).collect();
            Err(format!("`{name}` names more than one work plane; give one of {}", labels.join(" and ")))
        }
    }
}

/// The work plane element `id` was drawn on, for Pick a line: a wall, a beam, a pipe or another element drawn along a line
/// on a level, that level (a beam's work plane is its level, as Revit's). None for anything else.
pub fn sketched_in(m: &Model, id: Id) -> Option<WorkPlane> {
    let e = m.elements.get(id)?;
    let along_a_line = matches!(e, Element::Wall(_)) || matches!(e, crate::model::run_arm!(_r));
    along_a_line.then(|| m.level_of(e)).flatten().map(|g| WorkPlane::on(g, 0.0))
}

/// Whether plane `p` lies level: what a floor, a ceiling, a roof or a shaft can be sketched on.
pub fn is_level(p: &Frame) -> bool {
    p.normal[0].abs() < 1e-9 && p.normal[1].abs() < 1e-9
}

fn place(p: &[f64; 3]) -> bool {
    p.iter().all(|v| v.is_finite() && v.abs() <= MAX_COORD)
}

/// The plane through three points, facing up where it isn't upright: refused when they lie along a line.
pub fn through(points: &[[f64; 3]; 3]) -> Result<Frame, String> {
    if !points.iter().all(place) {
        return Err("a point of the work plane isn't a place in the project".into());
    }
    let [a, b, c] = *points;
    let (u, v) = (sub(b, a), sub(c, a));
    let n = cross(u, v);
    let size = dot(n, n).sqrt();
    let len = |d: P3| dot(d, d).sqrt();
    let longest = len(u).max(len(v)).max(len(sub(c, b)));
    // A triangle of no area, or one less than a millimetre high: they lie along a line.
    if size.is_nan() || size <= TOL * longest.max(1.0) {
        return Err("the work plane's three points lie along a line: pick three that make a triangle".into());
    }
    let n = mul(n, 1.0 / size);
    let n = if n[2] < -1e-9 { mul(n, -1.0) } else { n };
    Ok(Frame { origin: a, normal: n })
}

/// The plane of a surface picked on the model.
fn on_surface(s: &Surface) -> Result<Frame, String> {
    if !place(&s.point) {
        return Err("the work plane's surface point isn't a place in the project".into());
    }
    let size = dot(s.normal, s.normal).sqrt();
    if !(size.is_finite() && size > 1e-9) {
        return Err("the work plane's surface `normal` is the way it faces, [x, y, z], and can't be [0, 0, 0]".into());
    }
    Ok(Frame { origin: s.point, normal: mul(s.normal, 1.0 / size) })
}

/// The level what's made at `at` on plane `p` stands on, and how far above it it is there: the highest level at or below
/// the plane, else the lowest.
pub fn host(m: &Model, p: Plane, at: P2) -> Option<(Id, f64)> {
    let z = p.at(at);
    let levels = m.levels();
    let (id, l) = levels.iter().rev().find(|(_, l)| l.elevation <= z + TOL).or(levels.first())?;
    z.is_finite().then_some((*id, z - l.elevation))
}

/// How far apart a work plane's grid lines are over a patch `span` mm across, so about 5 to 20 of them span it: the least of
/// 10, 50, 100, 500, 1000 mm and on (5 and 10 times) that leaves at most 20.
pub fn grid_step(span: f64) -> f64 {
    let mut step = 10.0;
    let mut five = true;
    while span.is_finite() && span / step > 20.0 && step < 1e9 {
        step *= if five { 5.0 } else { 2.0 };
        five = !five;
    }
    step
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_grid_steps_10_50_100_500_1000_mm_so_about_5_to_20_lines_span_it() {
        use super::grid_step;
        for (span, step) in [
            (100.0, 10.0),
            (200.0, 10.0),
            (201.0, 50.0),
            (1100.0, 100.0),
            (1600.0, 100.0),
            (2100.0, 500.0),
            (9000.0, 500.0),
            (15000.0, 1000.0),
            (30000.0, 5000.0),
        ] {
            assert_eq!(grid_step(span), step, "{span}");
            assert!(span / step <= 20.0);
        }
    }
}
