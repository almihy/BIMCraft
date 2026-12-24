//! An elevation's mark in plan, and the side of its reference it looks from: what the drawings and every motion ask. How an
//! elevation is placed on an edge is the core's (`elevation.rs`).

use crate::geom::{P2, micron};
use crate::model::{Section, TOL};

/// Where an elevation's mark stands: where it was put, else at the middle of its line.
pub fn mark(v: &Section) -> P2 {
    v.mark.unwrap_or((v.start + v.end) * 0.5)
}

/// `v` brought round to look at its reference from the side its mark stands on, when it has one and doesn't already:
/// whether it changed. Its line keeps its length and stays square to the way it looks; when the mark alone went to the
/// other side, the line follows it there, as far from the reference as it was.
pub fn settle(v: &mut Section) -> bool {
    let Some([a, b]) = v.reference else { return false };
    let n = (b - a).unit().perp();
    let side = |q: P2| (q - a).dot(n);
    let d = side(mark(v));
    if d.abs() <= TOL || n == P2(0.0, 0.0) {
        return false;
    }
    // It looks to its left: along the reference when that is to the left, against it otherwise.
    let look = if d > 0.0 { n * -1.0 } else { n };
    let along = P2(look.1, -look.0);
    let (mut mid, half) = ((v.start + v.end) * 0.5, v.start.dist(v.end) / 2.0);
    if v.mark.is_some() && v.looking().dot(look) < 0.0 && side(mid) * d < 0.0 {
        mid = mid - n * (2.0 * side(mid));
    }
    let (start, end) = (mid - along * half, mid + along * half);
    if start.dist(v.start) <= TOL && end.dist(v.end) <= TOL {
        return false;
    }
    (v.start, v.end) = (micron(start), micron(end));
    true
}
