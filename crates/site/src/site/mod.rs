//! The site and masterplan, drawn in the same model as the building (Arqiflow's "site option B";
//! [docs/areas/site.md](../../../../docs/areas/site.md)): roads and lanes, parking, paving, landscape, water, planting,
//! pitches and play, hedges, streams and ramps, each a `site` element holding what a person drew (`props`, its truth) and
//! the shape everything reads (`outline`, worked out from the truth by [`shapes::normalise`]). A car park's aisles, bays and
//! columns are laid out by [`parking::lay_out`].
//!
//! This module is pure geometry: it knows nothing of the model's elements, so the shapes can be tested against Arqiflow's
//! fixtures on their own. The element, its commands and its drawing live where every element's do (`model.rs`,
//! `commands.rs`, `render.rs`, `view3d.rs`).
//!
//! Units: millimetres, x east, y north; angles degrees counter-clockwise from x. Points are `[x, y]`, a path's points
//! `[x, y]` or `[x, y, bulge]` (the bulge as DXF has it, on the piece that starts at that point: 0 straight, the tangent of
//! a quarter of the arc's angle, positive counter-clockwise).

pub mod parking;
pub mod shapes;

use serde::{Deserialize, Serialize};

use crate::geom::P2;

/// What a person drew, by name, in millimetres (lengths and points), degrees (angles) and plain numbers (counts, a
/// gradient in percent, a bulge). The names and what each kind takes are in docs/areas/site.md, the same as Arqiflow's
/// masterplan elements' `props` with lengths in millimetres instead of metres.
pub type Props = serde_json::Map<String, serde_json::Value>;

/// A polygon of the plan: its outline counter-clockwise, its holes clockwise, mm.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Poly {
    pub outer: Vec<P2>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub holes: Vec<Vec<P2>>,
}

/// Survey bearing (north/south toward east/west), and azimuth clockwise from north, of the line from `a` to `b`.
/// A survey measures from north on the map, not the project's +y: `rotation` is the georeference's (degrees
/// counterclockwise from the map's east to the project's x axis), and the project's directions turn by it as its map
/// conversion turns them; 0 for a project with none, whose +y is north.
/// Both are rounded to the nearest second; integer arithmetic carries seconds into minutes/degrees.
pub fn bearing(a: P2, b: P2, rotation: f64) -> (String, f64) {
    let (sin, cos) = rotation.to_radians().sin_cos();
    let d = b - a;
    let d = P2(d.0 * cos - d.1 * sin, d.0 * sin + d.1 * cos);
    let azimuth = d.0.atan2(d.1).to_degrees().rem_euclid(360.0);
    let seconds = (azimuth * 3600.0).round() as i64 % (360 * 3600);
    let (ns, angle, ew) = match seconds {
        s if s <= 90 * 3600 => ("N", s, "E"),
        s if s <= 180 * 3600 => ("S", 180 * 3600 - s, "E"),
        s if s <= 270 * 3600 => ("S", s - 180 * 3600, "W"),
        s => ("N", 360 * 3600 - s, "W"),
    };
    (format!("{ns} {}°{:02}'{:02}\" {ew}", angle / 3600, angle / 60 % 60, angle % 60), seconds as f64 / 3600.0)
}
