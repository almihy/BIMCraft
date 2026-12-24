//! The adaptive point's tests that look through the 3D view's camera (moved out of `adaptive/revit_tests.rs`).

use crate::adaptive::{Definition, Host, Node, Operation, OrientsTo, WorkPlane};
use crate::family::{CENTER_FRONT_BACK, PlaneRef, Planes};
use crate::geom::v3::P3;
use std::collections::BTreeMap;

/// One of the family's datum planes, as a work plane.
fn datum(guid: crate::ids::Guid) -> WorkPlane {
    WorkPlane::Plane(PlaneRef::Plane(guid))
}

fn adaptive(d: &Definition, number: u32) -> &Node {
    d.nodes
        .iter()
        .find(|n| matches!(&n.operation, Operation::Point { host: Host::Adaptive { number: k, .. }, .. } if *k == number))
        .expect("an adaptive point with that number")
}

/// Four reference points on a 2 m by 1 m rectangle, made adaptive in order: they turn clockwise seen from the family's Z, as the
/// studio's test family does.
fn panel(orients: OrientsTo) -> Definition {
    let mut d = Definition::default();
    let ids: Vec<String> =
        [[0., 0., 0.], [0., 1000., 0.], [2000., 1000., 0.], [2000., 0., 0.]].into_iter().map(|p| d.add_point(p)).collect();
    for id in &ids {
        d.make_adaptive(id).expect("made adaptive");
    }
    for n in &mut d.nodes {
        if let Operation::Point { host: Host::Adaptive { orients: o, .. }, .. } = &mut n.operation {
            *o = orients;
        }
    }
    d
}

#[test]
fn the_camera_finds_where_a_pixel_lands_on_any_plane() {
    let cam = crate::view3d::Camera {
        azimuth: crate::view3d::AZIMUTH,
        elevation: crate::view3d::ELEVATION,
        lens: None,
        target: [0., 0., 0.],
        scale: 0.1,
        width: 800,
        height: 600,
        shift: [0.0; 2],
        clip: None,
    };
    for (origin, normal) in [([0., 0., 0.], [0., 0., 1.]), ([0., 0., 0.], [0., 1., 0.]), ([250., 0., 0.], [1., 0., 0.])] {
        let p = cam.on((400., 300.), origin, normal).expect("the plane is in view");
        let off: f64 = (0..3).map(|i| (p[i] - origin[i]) * normal[i]).sum();
        assert!(off.abs() < 1e-6, "{p:?} is on the plane through {origin:?} square to {normal:?}");
        let (x, y, _) = cam.project(p);
        assert!((x - 400.).abs() < 1e-6 && (y - 300.).abs() < 1e-6, "and under the pixel");
    }
}

/// A camera looking down the family's Y axis, from the front: what a pixel hits on a plane, and how near the eye that is.
fn front_view() -> crate::view3d::Camera {
    crate::view3d::Camera {
        azimuth: -90.,
        elevation: 10.,
        lens: None,
        target: [1000., 0., 0.],
        scale: 0.2,
        width: 800,
        height: 600,
        shift: [0.0; 2],
        clip: None,
    }
}

#[test]
fn pick_finds_the_plane_under_the_pointer_a_points_or_a_datums() {
    let d = panel(OrientsTo::Instance);
    let r = d.evaluate(&BTreeMap::new(), &d.preview);
    let cam = front_view();
    let room = ([-300., -300., -300.], [2300., 1300., 1300.]);
    let pick = |at: P3| {
        let (x, y, _) = cam.project(at);
        r.pick_plane(Planes::default(), &|o, n| cam.on((x, y), o, n), &|p| cam.project(p).2, 70., room)
    };
    // Near point 1, a little up from it: one of point 1's planes standing towards the eye.
    let p1 = adaptive(&d, 1).id.clone();
    let near_p1 = pick([30., 0., 40.]);
    assert!(matches!(&near_p1, Some(WorkPlane::Point { point, .. }) if *point == p1), "{near_p1:?}");
    // Up and away from every point, over Center (Front/Back): that plane.
    assert_eq!(pick([1000., 0., 1000.]), Some(datum(CENTER_FRONT_BACK)));
    // Outside every datum's rectangle and every point's planes: nothing.
    assert_eq!(pick([5000., 0., 5000.]), None);
}
