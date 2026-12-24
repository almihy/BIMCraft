//! Whether a property boundary is one: the outline of a plot, in the project's millimetres. Its sides' bearings are
//! [`crate::site::bearing`]'s.
use crate::geom::P2;

/// Reuse the bounded sketch solver: reject crossings, touching nonadjacent edges, spikes and zero-length edges. A line of
/// an older project may be any of these, so it is told of and never refused as its file is read.
#[doc(hidden)]
pub fn check(who: &str, points: &[P2]) -> Result<(), String> {
    crate::sketch::solve_one(&crate::sketch::lines_of(points, &[])).map(|_| ()).map_err(|problems| {
        format!("{who}: its property boundary isn't simple: {}", crate::sketch::say(&problems, &|i| format!("edge {i}")))
    })
}
