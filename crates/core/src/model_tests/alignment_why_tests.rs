//! `alignment`'s tests that drive the Session (moved out of `alignment.rs`).

use crate::geom::P2;
use crate::ids::Id;

use crate::alignment::*;
use crate::engine::Session;

/// An alignment says which wall it lines up with, so the window can say why a point snapped.
#[test]
fn an_alignment_names_the_wall_it_lines_up_with() {
    let mut s = Session::new();
    s.script(r#"wall {"points": [[0, 0], [5000, 0]]}"#).unwrap();
    let wall = s.model.elements.iter().find(|(_, e)| e.category() == "wall").map(|(id, _)| *id).unwrap();
    let level = s.model.levels()[0].0;
    let config = AlignmentConfig {
        enabled: true,
        tolerance: 50.0,
        endpoints: true,
        midpoints: true,
        faces: true,
        intersections: true,
        angles: false,
    };
    let service = AlignmentGuideService::from_model(&s.model, level, config);
    let found = service.find_alignments(P2(5005.0, 3000.0), Some(P2(0.0, 3000.0)), 50.0);
    assert!(found.first().is_some_and(|a| a.wall_id == Some(wall)), "{found:?}");
}

/// A slanted wall, a level, and the service over them: what a line drawn beside it borrows.
fn beside_a_slanted_wall() -> (Session, Id) {
    let mut s = Session::new();
    s.script(r#"wall {"points": [[0, 0], [4000, 2309]]}"#).unwrap();
    let level = s.model.levels()[0].0;
    (s, level)
}

/// A guide the cursor is near runs through the point being drawn from, parallel to the wall beside
/// it: Plasticity's `Parallel`, the direction taken and made exact.
#[test]
fn a_line_borrows_the_direction_of_the_wall_beside_it() {
    let (s, level) = beside_a_slanted_wall();
    let config = AlignmentConfig { angles: false, ..AlignmentConfig::default() };
    let service = AlignmentGuideService::from_model(&s.model, level, config);
    let start = P2(0.0, 2000.0);
    let along = P2(4000.0, 2309.0) * (1.0 / P2(4000.0, 2309.0).length());
    // A thousand millimetres out along the wall's direction, 7 mm off it.
    let cursor = start + along * 1000.0 + P2(-along.1, along.0) * 7.0;

    let found = service.find_alignments(cursor, Some(start), 80.0);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(matches!(found[0].axis, AlignmentAxis::Inferred { of: Inference::Parallel, .. }), "{found:?}");
    assert!(found[0].axis.direction().cross(along).abs() < 1e-9, "the wall's own direction");
    assert_eq!(found[0].reference_point, start, "through the point being drawn from");
    assert!(found[0].snapped_point.dist(cursor) <= 80.0, "on the guide");
    assert!((found[0].snapped_point - start).cross(along).abs() < 1e-3, "the snapped point is on it");
}

/// Square to the line beside it, the same guide turned by ninety degrees.
#[test]
fn a_line_borrows_the_direction_square_to_the_wall_beside_it() {
    let (s, level) = beside_a_slanted_wall();
    let config = AlignmentConfig { angles: false, ..AlignmentConfig::default() };
    let service = AlignmentGuideService::from_model(&s.model, level, config);
    let start = P2(0.0, 2000.0);
    let along = P2(4000.0, 2309.0) * (1.0 / P2(4000.0, 2309.0).length());
    let square = P2(-along.1, along.0);
    let cursor = start + square * 1000.0 + along * 7.0;

    let found = service.find_alignments(cursor, Some(start), 80.0);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(matches!(found[0].axis, AlignmentAxis::Inferred { of: Inference::Perpendicular, .. }), "{found:?}");
    assert!(found[0].snapped_point.dist(cursor) <= 80.0);
    assert!((found[0].snapped_point - start).dot(along).abs() < 1e-3, "square to the wall, through the start");
}

/// A borrowed direction and an axis guide crossing: the point is where they meet, as Plasticity's
/// `Intersection, Parallel` locks both degrees of freedom at once.
#[test]
fn a_borrowed_direction_crosses_an_axis_guide_where_the_two_meet() {
    let mut s = Session::new();
    s.script(r#"wall {"points": [[0, 0], [4000, 2309]]}"#).unwrap();
    s.script(r#"wall {"points": [[1000, 6000], [1000, 7000]]}"#).unwrap();
    let level = s.model.levels()[0].0;
    let config = AlignmentConfig { angles: false, ..AlignmentConfig::default() };
    let service = AlignmentGuideService::from_model(&s.model, level, config);
    let start = P2(0.0, 2000.0);
    // Near the vertical wall's end (x = 1000) and near the slanted wall's parallel through `start`.
    let cursor = P2(1005.0, 2580.0);

    let found = service.find_alignments(cursor, Some(start), 80.0);
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(found[0].axis, AlignmentAxis::X);
    assert!(matches!(found[1].axis, AlignmentAxis::Inferred { of: Inference::Parallel, .. }), "{found:?}");
    assert_eq!(found[0].snapped_point, found[1].snapped_point, "one point, both guides");
    assert!((found[0].snapped_point.0 - 1000.0).abs() < 1e-3, "on the vertical guide");
    assert!((found[0].snapped_point.1 - 2577.35).abs() < 0.1, "and on the borrowed one");
}

/// A detail line is something to line up with, as a wall is: its ends and the direction it runs.
#[test]
fn a_detail_line_is_something_to_line_up_with() {
    let mut s = Session::new();
    s.script(r#"detail_line {"points": [[0, 0], [4000, 2309]]}"#).unwrap();
    let level = s.model.levels()[0].0;
    let config = AlignmentConfig { angles: false, ..AlignmentConfig::default() };
    let service = AlignmentGuideService::from_model(&s.model, level, config);

    // Its far end's x, as a vertical guide.
    let found = service.find_alignments(P2(4005.0, 1000.0), None, 80.0);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].axis, AlignmentAxis::X);
    assert!((found[0].snapped_point.0 - 4000.0).abs() < 1e-3);

    // And its direction, borrowed for a line drawn from elsewhere.
    let start = P2(0.0, 3000.0);
    let along = P2(4000.0, 2309.0) * (1.0 / P2(4000.0, 2309.0).length());
    let cursor = start + along * 1000.0 + P2(-along.1, along.0) * 7.0;
    let found = service.find_alignments(cursor, Some(start), 80.0);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(matches!(found[0].axis, AlignmentAxis::Inferred { of: Inference::Parallel, .. }), "{found:?}");
}

/// Every direction is within tolerance of a cursor still on its start point, so none is borrowed.
#[test]
fn a_guide_is_not_borrowed_at_the_point_it_starts_from() {
    let (s, level) = beside_a_slanted_wall();
    let config = AlignmentConfig { angles: false, ..AlignmentConfig::default() };
    let service = AlignmentGuideService::from_model(&s.model, level, config);
    let start = P2(1234.0, 2000.0);

    assert!(service.find_alignments(start, Some(start), 80.0).is_empty(), "on the start point");
    assert!(service.find_alignments(start + P2(5.0, 0.0), Some(start), 80.0).is_empty(), "a hair off it");
}

/// A crossing further from the cursor than half again the tolerance is no point it is choosing:
/// two guides a few degrees apart would otherwise meet far away and fling it there.
#[test]
fn a_crossing_too_far_from_the_cursor_is_not_taken() {
    let mut s = Session::new();
    s.script(r#"wall {"points": [[0, 0], [0, 100]]}"#).unwrap();
    s.script(r#"wall {"points": [[1000, 0], [1174, 985]]}"#).unwrap();
    let level = s.model.levels()[0].0;
    let config = AlignmentConfig { angles: false, ..AlignmentConfig::default() };
    let service = AlignmentGuideService::from_model(&s.model, level, config);
    // The vertical guide is x = 0; the borrowed one crosses it at (0, -567). The cursor is on the
    // first and 24 mm off the second, 136 mm from where they meet: inside 2 × tolerance, past 1.5.
    let start = P2(100.0, 0.0);
    let found = service.find_alignments(P2(0.0, -431.0), Some(start), 80.0);

    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].axis, AlignmentAxis::X);
    assert_eq!(found[0].snapped_point, P2(0.0, -431.0), "the cursor's own point, not the far crossing");
}

/// A direction a wall does not run in is not borrowed: no jump onto a line the cursor is nowhere near.
#[test]
fn a_direction_no_line_runs_in_is_not_borrowed() {
    let (s, level) = beside_a_slanted_wall();
    let config = AlignmentConfig { angles: false, ..AlignmentConfig::default() };
    let service = AlignmentGuideService::from_model(&s.model, level, config);
    let start = P2(0.0, 2000.0);
    let sixty = 60.0_f64.to_radians();
    let cursor = start + P2(sixty.cos(), sixty.sin()) * 1000.0;

    assert!(service.find_alignments(cursor, Some(start), 80.0).is_empty());
}

/// A marked wall face extends along its own line, not the wall's centre line: the shaft's inner face is a face.
#[test]
fn a_marked_face_extends_along_its_own_line() {
    let (s, c) = (std::f64::consts::FRAC_1_SQRT_2, std::f64::consts::FRAC_1_SQRT_2);
    let u = P2(s, c);
    // The inner face of a 45° wall whose centre line is 100 mm to its right: the face is the one marked.
    let face = P2(-s, c) * 100.0;
    let source = GuideSource { a: face - u * 3000.0, b: face + u * 3000.0, id: None };
    let service =
        AlignmentGuideService::from_context(&GuideContext { lines: vec![source], ..Default::default() }, AlignmentConfig::default());
    // On the face's extension, past either end of the drawn segment.
    let cursor = face + u * 8000.0 + P2(-s, c) * 4.0;
    let found = service.find_alignments(cursor, None, 80.0);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(matches!(found[0].axis, AlignmentAxis::Collinear { .. }), "{found:?}");
    assert!(found[0].snapped_point.dist(face + u * 8000.0) < 0.01, "the face's extension, not the centre line: {found:?}");
    // 100 mm off the face's line either way is too far for the guide.
    assert!(service.find_alignments(face + u * 8000.0 + P2(-s, c) * 120.0, None, 80.0).is_empty());
}

/// A pinned rotated corner lends the directions of the walls that meet there, so a shaft can run along them;
/// world X and Y alone would be useless on a 45° building.
#[test]
fn a_pinned_rotated_corner_lends_its_walls_directions() {
    let (s, c) = (std::f64::consts::FRAC_1_SQRT_2, std::f64::consts::FRAC_1_SQRT_2);
    let corner = P2(5000.0, 5000.0);
    let u = P2(s, c);
    let v = P2(-s, c);
    let ctx = GuideContext {
        points: vec![ReferencePoint { point: corner, kind: ReferenceType::Endpoint, wall_id: None }],
        lines: vec![
            GuideSource { a: corner, b: corner + u * 4000.0, id: None },
            GuideSource { a: corner, b: corner + v * 4000.0, id: None },
        ],
        ..Default::default()
    };
    let service = AlignmentGuideService::from_context(&ctx, AlignmentConfig::default());
    // Far along one wall's direction, 6 mm off it: only that direction answers.
    let cursor = corner + u * 3000.0 + v * 6.0;
    let found = service.find_alignments(cursor, None, 80.0);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(matches!(found[0].axis, AlignmentAxis::Collinear { along } if along.dist(u) < 1e-9), "{found:?}");
    assert!(found[0].snapped_point.dist(corner + u * 3000.0) < 0.01, "{found:?}");
}

/// The real 45°-rotated building: start on the upper-right wall's inner face, draw square off it, mark the inner
/// re-entrant wall's face, and the two meet at the shaft's corner. The outer peaks and corners of the building
/// cast nothing, because the context holds only what the drawing touches and what the user marked.
#[test]
fn the_shaft_off_a_rotated_wall_meets_the_marked_inner_face() {
    let s = std::f64::consts::FRAC_1_SQRT_2;
    let u = P2(s, s);
    let n = P2(-s, s);
    let start = P2(20_000.0, 30_000.0);
    let start_face = GuideSource { a: start - u * 6000.0, b: start + u * 6000.0, id: None };
    // The inner re-entrant wall's face runs on the other diagonal; its extension crosses the shaft's line at `q`.
    let q = start + n * 4000.0;
    let inner_face = GuideSource { a: q - u * 5000.0, b: q + u * 5000.0, id: None };

    // Before marking, the shaft is square to the wall it started on, and nothing else.
    let ctx = GuideContext { chain: vec![start], lines: vec![start_face], ..Default::default() };
    let service = AlignmentGuideService::from_context(&ctx, AlignmentConfig::default());
    let cursor = q + u * 12.0;
    let found = service.find_alignments(cursor, Some(start), 80.0);
    assert_eq!(found.len(), 1, "one perpendicular, no outer rays: {found:?}");
    assert!(matches!(found[0].axis, AlignmentAxis::Inferred { of: Inference::Perpendicular, .. }), "{:?}", found[0].axis);

    // Mark the inner face: the shaft's line and the face's extension cross, and the point takes both.
    let ctx = GuideContext { chain: vec![start], lines: vec![start_face, inner_face], ..Default::default() };
    let service = AlignmentGuideService::from_context(&ctx, AlignmentConfig::default());
    let found = service.find_alignments(q + u * 8.0, Some(start), 80.0);
    assert_eq!(found.len(), 2, "the crossing names both guides: {found:?}");
    assert!(found.iter().any(|a| matches!(a.axis, AlignmentAxis::Inferred { of: Inference::Perpendicular, .. })), "{found:?}");
    assert!(found.iter().any(|a| matches!(a.axis, AlignmentAxis::Collinear { .. })), "{found:?}");
    assert!(!found.iter().any(|a| matches!(a.axis, AlignmentAxis::X | AlignmentAxis::Y)), "no world rays: {found:?}");
    for a in &found {
        assert!(a.snapped_point.dist(q) < 0.01, "the shaft's corner is where they cross: {found:?}");
    }
}

/// Nothing the drawing never touched gives a guide: the local context never walks the model.
#[test]
fn a_model_of_other_walls_casts_nothing() {
    let mut s = Session::new();
    s.script(r#"wall {"points": [[0, 0], [9000, 9000]]}"#).unwrap();
    let service = AlignmentGuideService::from_context(&GuideContext::default(), AlignmentConfig::default());
    let found = service.find_alignments(P2(2000.0, 8000.0), Some(P2(0.0, 0.0)), 80.0);
    assert!(found.is_empty(), "{found:?}");
}

/// A mark is the user's explicit choice, so it outranks the Snap switches; the chain's own points are the drawing's
/// and stay gated by them.
#[test]
fn a_marked_point_outranks_the_snap_switches_and_the_chain_does_not() {
    let pinned = P2(4000.0, 4000.0);
    let chain = P2(1000.0, 1000.0);
    let ctx = GuideContext {
        chain: vec![chain],
        points: vec![ReferencePoint { point: pinned, kind: ReferenceType::Midpoint, wall_id: None }],
        ..Default::default()
    };
    let config = AlignmentConfig { endpoints: false, midpoints: false, ..Default::default() };
    let service = AlignmentGuideService::from_context(&ctx, config);
    // Six millimetres off the pin's north line: the pin still lends it.
    let found = service.find_alignments(P2(4500.0, pinned.1 + 6.0), None, 80.0);
    assert!(found.iter().any(|a| (a.snapped_point.1 - pinned.1).abs() < 0.01), "{found:?}");
    // The chain's point is gated by `endpoints`, so it lends nothing.
    let found = service.find_alignments(P2(chain.0 + 6.0, 2500.0), None, 80.0);
    assert!(found.is_empty(), "{found:?}");
}
