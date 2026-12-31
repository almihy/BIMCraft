//! Where a picture laid on an element's face begins and which way it runs, for a renderer that lays a material's pictures on it
//! ([`crate::feed`]). A floor's top goes by its pattern's alignment, as its plan's lines do; a wall's sides from the foot of its
//! start, along it, and round it where it curves. A face with none is the renderer's to begin at its own corner.

use crate::geom::v3::{P3, unit};
use crate::hosting::{FaceRole, slab_side};
use crate::model::{Element, Model};
use crate::walls::Axis;

/// One face's, mm in the model's axes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Lay {
    /// The face, as the scene names it: `top`, `exterior`, `interior`.
    pub face: &'static str,
    pub origin: P3,
    /// The way a picture's width runs at `origin`: to the right as one stands in front of the face. Its height runs along the
    /// face's normal × this.
    pub along: P3,
    /// Turned over that, degrees, against the clock as one stands in front of it.
    pub angle: f64,
    /// A curve's: a point of the upright line it goes round. Its radius is the face's own.
    pub round: Option<P3>,
}

/// The faces of `e` that say it.
pub(crate) fn lays(m: &Model, e: &Element) -> Vec<Lay> {
    match e {
        Element::Floor(f) | Element::Toposolid(f) => {
            let (top, o) = (m.floor_top(f), f.pattern_origin);
            vec![Lay { face: FaceRole::Top.name(), origin: [o.0, o.1, top.at(o)], along: unit([1.0, 0.0, top.g.0]), angle: f.pattern_angle, round: None }]
        }
        Element::Wall(w) => {
            let (axis, z) = (Axis::of(w), m.elevation(w.level) + w.base_offset);
            let t = axis.tangent(0.0);
            let round = axis.centre().map(|c| [c.0, c.1, z]);
            // (Its exterior is to the left of its start to its end: who stands before that sees its start on the right.)
            [(FaceRole::Exterior, -1.0), (FaceRole::Interior, 1.0)]
                .map(|(face, way)| Lay { face: face.name(), origin: [w.start.0, w.start.1, z], along: [t.0 * way, t.1 * way, 0.0], angle: 0.0, round })
                .to_vec()
        }
        _ => vec![],
    }
}

/// The face a triangle turned `n` of `e` is on, where the scene has no name for it: the ground's.
pub(crate) fn face_of(e: Option<&Element>, named: &'static str, n: P3) -> &'static str {
    match e {
        Some(Element::Toposolid(_)) => slab_side(n).map_or("", |f| f.name()),
        _ => named,
    }
}
