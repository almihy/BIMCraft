//! Our families' shape and builder of formats 18 to 33, kept to read them by. Never changed.
//!
//! What a family's voids cut from its forms: a closed form cut by a closed void is cut on the solid kernel
//! ([`bimcraft_geom::solid`], Manifold), with no limit on how many triangles either has; a form or a void that is not a closed
//! solid (a triangle soup with holes, as Revit's result can be) is cut by [`csg::subtract`], the older cutter, which has one
//! ([`csg::MAX_TRIANGLES`]). The family check says which forms are not closed ([`Family::open_forms`]).

use std::collections::HashMap;

use bimcraft_geom::solid::{Origin, Solid3};

use crate::csg;
use crate::geom::v3::{P3, dot};

/// What a form of the family's solid is cut from, and what a void is, to the kernel: told apart in the solids' origins.
const FORM: Origin = Origin { element: 0, layer: 0, curve: None };
const VOID: Origin = Origin { element: 0, layer: 1, curve: None };

/// How near equal two volumes are, as a share, for a cut to have taken nothing.
const SAME: f64 = 1e-12;

/// How near, mm, a void's face lies to a parallel face of the form for the two to be one face, as the older cutter takes them
/// ([`csg`]'s tolerance): Revit's own geometry tolerance is about 0.15 mm, and a void's face is 0.02 to 0.06 mm off the face it is
/// meant to be flush with.
const FLUSH: f64 = 0.1;
/// How far, mm, a snapped face is put out of the form past its face, so the void goes cleanly through it and not exactly along it.
const THROUGH: f64 = 0.01;
/// How parallel two unit normals are: their dot's distance from 1.
const PARALLEL: f64 = 1e-9;

/// A void ready to cut with: its triangles, its box, and its solid where it is a closed one (else why not).
pub(super) struct Void<'a> {
    /// Its form's index in the family's list.
    pub form: usize,
    tris: &'a [[P3; 3]],
    bounds: (P3, P3),
    solid: Result<Solid3, String>,
}

impl<'a> Void<'a> {
    pub fn new(form: usize, tris: &'a [[P3; 3]]) -> Void<'a> {
        Void { form, tris, bounds: bounds(tris), solid: as_solid(tris, VOID) }
    }
}

/// `tris` as a closed solid, or why it isn't one.
pub(super) fn as_solid(tris: &[[P3; 3]], origin: Origin) -> Result<Solid3, String> {
    Solid3::from_triangles(tris, origin).map_err(|e| e.to_string())
}

/// The corners of the box round `tris`.
fn bounds(tris: &[[P3; 3]]) -> (P3, P3) {
    tris.iter().flatten().fold(([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]), |(lo, hi), p| {
        (std::array::from_fn(|k| lo[k].min(p[k])), std::array::from_fn(|k| hi[k].max(p[k])))
    })
}

/// Whether two boxes touch or overlap.
fn meet(a: (P3, P3), b: (P3, P3)) -> bool {
    const EPS: f64 = 1e-5;
    (0..3).all(|k| b.0[k] <= a.1[k] + EPS && b.1[k] >= a.0[k] - EPS)
}

/// `form`, a closed surface of triangles turned outward, less what each of `voids` takes of it: what is left, as triangles
/// (none if the voids swallow it); the form as it was where no void reaches it. Its cut faces are the form's own surface, so
/// they take its material. Closed voids go to the kernel in one operation; the rest, and every void where the form is not
/// closed, to [`csg::subtract`], which `meter` counts.
pub(super) fn cut(form: &[[P3; 3]], voids: &[&Void], meter: &mut csg::Meter) -> Result<Vec<[P3; 3]>, String> {
    let reach = bounds(form);
    let voids: Vec<&&Void> = voids.iter().filter(|v| meet(reach, v.bounds)).collect();
    if voids.is_empty() {
        return Ok(form.to_vec());
    }
    let (mut tris, mut old): (Vec<[P3; 3]>, Vec<&&Void>) = (form.to_vec(), voids.clone());
    if let Ok(solid) = as_solid(form, FORM) {
        let (closed, open): (Vec<&&Void>, Vec<&&Void>) = voids.into_iter().partition(|v| v.solid.is_ok());
        old = open;
        if !closed.is_empty() {
            // A void whose face is a hair off a face of the form is put on it, a hair out: the cut leaves no skin.
            let planes = Planes::of(&solid);
            let snapped: Vec<Solid3> =
                closed.iter().filter_map(|v| v.solid.as_ref().ok()).map(|v| planes.snap(v).unwrap_or_else(|| v.clone())).collect();
            let left = solid.difference_all(snapped.iter());
            let (before, after) = (solid.volume(), left.volume());
            // A void that took nothing leaves the form's own triangles, not the kernel's.
            if left.triangle_count() != solid.triangle_count() || (before - after).abs() > SAME * before.abs() {
                tris = left.triangles().into_iter().map(|t| t.p).collect();
            }
        }
    }
    for v in old {
        tris = csg::subtract(&tris, v.tris, meter).map_err(|e| format!("form {}: {e}", v.form + 1))?;
    }
    Ok(tris)
}

/// The planes of a closed form's faces: each as its outward unit normal and its offset (`normal . x = offset`).
struct Planes(Vec<(P3, f64)>);

/// A grid cell of a unit normal, 0.001 across: parallel normals are in the same cell or a next one.
type Cell = [i32; 3];

fn cell(n: P3) -> Cell {
    n.map(|c| (c * 1000.0).round() as i32)
}

impl Planes {
    fn of(form: &Solid3) -> Planes {
        let mut seen: HashMap<(Cell, i64), ()> = HashMap::new();
        let mut out = Vec::new();
        for t in form.triangles() {
            // A triangle of no area has no normal worth a plane.
            if t.normal == [0.0; 3] {
                continue;
            }
            let d = dot(t.normal, t.p[0]);
            if seen.insert((cell(t.normal), (d * 1e4).round() as i64), ()).is_none() {
                out.push((t.normal, d));
            }
        }
        Planes(out)
    }

    /// `void` with each corner that lies within [`FLUSH`] of a form face parallel to a face of the void that meets there moved
    /// onto that face's plane and [`THROUGH`] out of the form. None where nothing moves, or the result is not a solid of about
    /// the void's volume.
    fn snap(&self, void: &Solid3) -> Option<Solid3> {
        let tris = void.triangles();
        // Each corner's place (by its bits), and the normals of the void's faces that meet there.
        let mut at: HashMap<[u64; 3], usize> = HashMap::new();
        let mut corners: Vec<(P3, Vec<P3>)> = Vec::new();
        let mut index: Vec<[usize; 3]> = Vec::with_capacity(tris.len());
        for t in &tris {
            let ids = t.p.map(|p| {
                *at.entry(p.map(f64::to_bits)).or_insert_with(|| {
                    corners.push((p, Vec::new()));
                    corners.len() - 1
                })
            });
            if t.normal != [0.0; 3] {
                for &i in &ids {
                    let ns = &mut corners[i].1;
                    if !ns.iter().any(|n| dot(*n, t.normal) > 1.0 - PARALLEL) {
                        ns.push(t.normal);
                    }
                }
            }
            index.push(ids);
        }
        // The void's corner normals by cell, each also as its opposite (a face of the void may turn either way to the form's).
        let mut grid: HashMap<Cell, Vec<(usize, P3)>> = HashMap::new();
        for (i, (_, ns)) in corners.iter().enumerate() {
            for n in ns {
                grid.entry(cell(*n)).or_default().push((i, *n));
                grid.entry(cell(n.map(|c| -c))).or_default().push((i, n.map(|c| -c)));
            }
        }
        // For each corner, the nearest form plane of each direction within reach.
        let mut moves: Vec<Vec<(P3, f64)>> = vec![Vec::new(); corners.len()];
        for (n, d) in &self.0 {
            let c = cell(*n);
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        let Some(found) = grid.get(&[c[0] + dx, c[1] + dy, c[2] + dz]) else { continue };
                        for &(i, m) in found {
                            let off = dot(*n, corners[i].0) - d;
                            if dot(*n, m) < 1.0 - PARALLEL || off.abs() > FLUSH {
                                continue;
                            }
                            match moves[i].iter_mut().find(|(k, _)| dot(*k, *n).abs() > 1.0 - PARALLEL) {
                                Some(kept) if kept.1.abs() <= off.abs() => {}
                                Some(kept) => *kept = (*n, off),
                                None => moves[i].push((*n, off)),
                            }
                        }
                    }
                }
            }
        }
        if moves.iter().all(Vec::is_empty) {
            return None;
        }
        // Onto the plane and a hair out of the form: the form's outward normal `n`, `off` away from it now.
        let to: Vec<P3> = corners
            .iter()
            .zip(&moves)
            .map(|((p, _), by)| {
                by.iter().fold(*p, |q, (n, off)| {
                    let go = THROUGH - off;
                    [q[0] + n[0] * go, q[1] + n[1] * go, q[2] + n[2] * go]
                })
            })
            .collect();
        let moved: Vec<[P3; 3]> = index.iter().map(|ids| ids.map(|i| to[i])).collect();
        let made = Solid3::from_triangles(&moved, VOID).ok()?;
        let (was, is) = (void.volume(), made.volume());
        (is > 0.0 && (is - was).abs() <= 0.1 * was.abs()).then_some(made)
    }
}
