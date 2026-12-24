//! What walls, floors, ceilings and roofs measure: the one place schedules (Area, Volume, Perimeter), element JSON and IFC's
//! `Qto_*BaseQuantities` read their numbers from, so a schedule and an exported file never disagree. Lengths are in mm, areas in
//! mm², volumes in mm³; each reader converts.
//!
//! The rules, as Revit's: a wall's area is one side of it, less the doors and windows in it; its volume is its solid's, joined
//! to the walls it meets (a corner counted once), cut by them and by what it is attached to. A floor's area is its top's (a
//! sloped one's stretched by its slope), less its openings and the shafts through it, its volume the solid's; a ceiling's, its
//! outline less its openings and the shafts, through its thickness; a roof's area is its surface (its plan stretched by its
//! slope) less its openings and the shafts, its volume the solid's.
//!
//! The volumes (the net ones of walls, floors, ceilings and roofs, a column's) are read from the element's closed solids
//! (`solids::element_solids`: its layers' pieces unioned by Manifold, a curved face taken as the cylinder it lies on), not
//! summed over the pieces. Areas are measured as they were.

use crate::geom::{self, P2};
use crate::model::{Ceiling, Element, Floor, Id, Model, Roof};
use crate::solids::Solid;
use crate::walls::{self, Axis, Plane};

/// What a wall measures.
#[derive(Clone, Debug, PartialEq)]
pub struct WallQ {
    /// Along its location line.
    pub length: f64,
    pub width: f64,
    /// Its height; none where it is attached to a roof or a floor, which makes it no one height.
    pub height: Option<f64>,
    /// One side, with and without the openings: the area of the middle of its thickness, as it stands (cut where it is joined
    /// to other walls, up to what it is attached to).
    pub gross_side: f64,
    pub net_side: f64,
    pub gross_volume: f64,
    pub net_volume: f64,
}

/// Wall `id`, measured from its solids (`solids::wall_volume`, over `walls::prisms`): where each door and window really is along it and up it, held to the
/// wall (one past its end, or under its base, cuts only what is in it; two that overlap cut what they cover once), the top
/// where it is attached, its arc, and its corners once (the mitre shares them between the walls that meet). Its volume is the
/// solid's, without the openings (gross) and with them (net); its side is the area of the middle of its thickness (its
/// volume through its thickness: a straight, free wall's length by its height, a curved one's along its own middle and not
/// along its location line), the openings' taken off it. None for an id that is no wall.
pub fn wall(m: &Model, id: Id) -> Option<WallQ> {
    let wl = m.wall(id)?;
    let (length, width) = (Axis::of(wl).length(), m.thickness(wl));
    // A curtain wall has no solid of its own: its face is its grid's, its length by its height, and it holds nothing (its
    // panels and mullions hold theirs, [`panel`] and [`mullion`], so a sum over walls and their parts counts nothing twice).
    if crate::curtain::is_curtain(m, wl) {
        let height = m.own_top(wl) - m.own_base(wl);
        let side = (length * height).max(0.0);
        return Some(WallQ { length, width, height: Some(height), gross_side: side, net_side: side, gross_volume: 0.0, net_volume: 0.0 });
    }
    // The solids are the model's own, kept: a wall's, and its volume before its openings, are made once for each snapshot.
    let solids = m.solids();
    let gross_volume = solids.wall_gross_volume(m, id).unwrap_or_default();
    let net_volume = solids.cache.get(m, id).volume().min(gross_volume);
    let side = |v: f64| if width > 0.0 { v / width } else { 0.0 };
    let height = (wl.attach_top.is_none() && wl.attach_base.is_none()).then(|| m.top_z(wl) - m.base_z(wl));
    Some(WallQ { length, width, height, gross_side: side(gross_volume), net_side: side(net_volume), gross_volume, net_volume })
}

/// Wall `id`'s volume as it was before its solids, summed over its prisms (`walls::prisms`): each one's plan through how far its top
/// lies over its bottom at its middle, the plan of a curved wall's piece true to its arc. What the solids' volume is held to in
/// the tests.
#[doc(hidden)]
pub fn wall_volume_by_prisms(m: &Model, id: Id, openings: bool) -> f64 {
    walls::prisms(m, id, openings).iter().map(|p| prism_volume(&p.ring, &p.bottom, &p.top, p.curve)).sum()
}

/// What a prism holds: its plan through how far its top lies over its bottom at its middle (both are planes, so exact),
/// the plan of a curved wall's piece true to its arc, not to the chords the ring is drawn with.
fn prism_volume(ring: &[P2], bottom: &Plane, top: &Plane, curve: Option<(P2, f64)>) -> f64 {
    let c = geom::centroid(ring);
    plan_of(ring, curve) * (top.at(c) - bottom.at(c)).max(0.0)
}

/// What a piece of an element as the 3D view makes it holds, by the old sums: a prism's (above), a slab's plan through its rise, a
/// box's, a mesh's by its triangles (one that is not closed has no volume to speak of). What an element's solid leaves out of its
/// quantity, the pieces the solid kernel refuses, is held to ([`crate::solids::ElementSolids::volume`]).
pub(crate) fn piece_volume(piece: &Solid) -> f64 {
    match piece {
        Solid::Prism { ring, bottom, top, curve, .. } => prism_volume(ring, bottom, top, *curve),
        Solid::Slab { face, rise, .. } => {
            let ring: Vec<P2> = face.iter().map(|p| P2(p[0], p[1])).collect();
            geom::area(&ring).abs() * rise.max(0.0)
        }
        Solid::Box { a, c, z, .. } => (a.1 - a.0).abs() * (c.1 - c.0).abs() * (z.1 - z.0).abs(),
        Solid::Mesh { tris, .. } => {
            let det = |a: [f64; 3], b: [f64; 3], c: [f64; 3]| {
                a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0])
            };
            (tris.iter().map(|[a, b, c]| det(*a, *b, *c)).sum::<f64>() / 6.0).abs()
        }
    }
}

/// A prism's plan area: its ring's, and for each edge that runs between two points of one circle about a curved wall's centre,
/// the segment between the chord and the arc, added where the wall is on the centre's side of the edge and taken off where it is
/// beyond.
fn plan_of(ring: &[P2], curve: Option<(P2, f64)>) -> f64 {
    let signed = geom::area(ring);
    // One of a negative radius is no arc: it is how a stair's bent underside is kept.
    let Some((centre, _)) = curve.filter(|(_, r)| *r >= 0.0) else { return signed.abs() };
    let toward = signed.signum();
    let on_arc = geom::ring_edges(ring).filter_map(|(a, b)| {
        let (ra, rb, chord) = (a.dist(centre), b.dist(centre), a.dist(b));
        if chord < 1e-6 || ra < 1e-6 || (ra - rb).abs() > 1e-4 {
            return None;
        }
        let turn = 2.0 * (chord / (2.0 * ra)).clamp(-1.0, 1.0).asin();
        let segment = ra * ra / 2.0 * (turn - turn.sin());
        Some(if (b - a).cross(centre - a) * toward > 0.0 { segment } else { -segment })
    });
    signed.abs() + on_arc.sum::<f64>()
}

/// What a floor measures.
#[derive(Clone, Debug, PartialEq)]
pub struct SlabQ {
    /// How thick it is: its type's, plumb.
    pub depth: f64,
    /// Round its outline.
    pub perimeter: f64,
    /// Its top's area (a sloped one's stretched by its slope, as Revit's), over its outline, and that less its openings and the
    /// shafts through it.
    pub gross_area: f64,
    pub net_area: f64,
    /// What it holds; under a variable layer, less where its top falls. A sloped or shaped one's is its plan through its
    /// depth plumb, as its underside follows its top.
    pub gross_volume: f64,
    pub net_volume: f64,
    /// Whether it is level, with one area to give.
    pub level: bool,
}

/// The id of the element `pick` finds `target` in: found by where it is, for what is measured from a reference alone.
fn id_of<'a, T: 'a>(m: &'a Model, target: &T, pick: impl Fn(&'a Element) -> Option<&'a T>) -> Option<Id> {
    m.elements.iter().find(|(_, e)| pick(e).is_some_and(|x| std::ptr::eq(x, target))).map(|(id, _)| *id)
}

/// What element `id` holds, mm³: its layers' solids, as the model keeps them ([`Model::solids`]).
fn solid_volume(m: &Model, id: Id) -> f64 {
    m.solids().cache.get(m, id).volume()
}

/// Floor `f`, measured (its volume from its solids when it is one of the model's floors; the ground's, a toposolid's, from its
/// prisms).
pub fn floor(m: &Model, f: &Floor) -> SlabQ {
    floor_with(m, f, id_of(m, f, |e| if let Element::Floor(g) = e { Some(g) } else { None }), true)
}

/// [`floor`] for floor `id` of `m`, which is `f`: no search for where it is.
pub fn floor_at(m: &Model, id: Id, f: &Floor) -> SlabQ {
    floor_with(m, f, matches!(m.elements.get(id), Some(Element::Floor(_))).then_some(id), true)
}

/// [`floor_at`] without its volume (`net_volume` is 0): what asks only for the areas builds no solid.
pub fn floor_areas_at(m: &Model, f: &Floor) -> SlabQ {
    floor_with(m, f, None, false)
}

/// `volume`: whether to measure `net_volume` (from the solid of floor `id` where it is one, else the prisms), or leave it 0.
fn floor_with(m: &Model, f: &Floor, id: Option<Id>, volume: bool) -> SlabQ {
    let depth = m.floor_depth(f);
    let level = m.floor_top(f).g == P2(0.0, 0.0) && f.shape.is_empty();
    let outline = geom::area(&f.boundary).abs();
    // Its top over the whole outline, openings closed: its shape's triangles, else its one plane.
    let top = m.shape_triangles(f);
    let gross_area = if f.shape.is_empty() || top.is_empty() {
        outline * stretch(&m.floor_top(f))
    } else {
        top.iter().map(|(ring, plane)| geom::area(ring).abs() * stretch(plane)).sum()
    };
    let net_area: f64 = pieces(m, m.floor_prisms(f)).map(|(ring, _, top)| geom::area(&ring).abs() * stretch(&top)).sum();
    let gross_volume =
        if level { outline * depth } else { m.shape_solid_over(f, &[]).map_or(outline * depth, |s| crate::model::volume(&s)) };
    let net_volume = if volume { id.map_or_else(|| m.floor_volume(f), |id| solid_volume(m, id)) } else { 0.0 };
    SlabQ { depth, perimeter: geom::perimeter(&f.boundary), gross_area, net_area, gross_volume, net_volume, level }
}

/// What a ceiling measures.
#[derive(Clone, Debug, PartialEq)]
pub struct CoveringQ {
    pub width: f64,
    pub perimeter: f64,
    pub gross_area: f64,
    pub net_area: f64,
    pub volume: f64,
}

/// Ceiling `c`, measured.
pub fn ceiling(m: &Model, c: &Ceiling) -> CoveringQ {
    ceiling_with(m, c, id_of(m, c, |e| if let Element::Ceiling(g) = e { Some(g) } else { None }), true)
}

/// [`ceiling`] for ceiling `id` of `m`, which is `c`.
pub fn ceiling_at(m: &Model, id: Id, c: &Ceiling) -> CoveringQ {
    ceiling_with(m, c, matches!(m.elements.get(id), Some(Element::Ceiling(_))).then_some(id), true)
}

/// [`ceiling_at`] without its volume (0): what asks only for the areas builds no solid.
pub fn ceiling_areas_at(m: &Model, c: &Ceiling) -> CoveringQ {
    ceiling_with(m, c, None, false)
}

fn ceiling_with(m: &Model, c: &Ceiling, id: Option<Id>, volume: bool) -> CoveringQ {
    let net_area: f64 = m.ceiling_slabs(c).iter().map(|(face, rise)| plan_area(&m.less_shafts(face, *rise).0)).sum();
    let width = m.types.ceiling.get(&c.type_name).map_or(0.0, |t| t.thickness);
    CoveringQ {
        width,
        perimeter: geom::perimeter(&c.boundary),
        gross_area: geom::area(&c.boundary).abs(),
        net_area,
        volume: if volume { id.map_or(net_area * width, |id| solid_volume(m, id)) } else { 0.0 },
    }
}

/// What a roof measures.
#[derive(Clone, Debug, PartialEq)]
pub struct RoofQ {
    pub thickness: f64,
    pub perimeter: f64,
    /// What it covers in plan: its outline less its courtyards, its openings and the shafts through it.
    pub plan_area: f64,
    /// Its top surface (each slope's plan area stretched by the slope) before its openings and the shafts through it: its
    /// courtyards are not part of it.
    pub gross_surface_area: f64,
    /// The same less its openings and the shafts through it, as Revit's roof Area.
    pub surface_area: f64,
    /// What it holds: its solid's, less its openings and the shafts through it. A shaped flat roof's is its plan through its
    /// thickness plumb, not its surface through it.
    pub volume: f64,
}

/// Roof `r`, measured.
pub fn roof(m: &Model, r: &Roof) -> RoofQ {
    roof_with(m, r, id_of(m, r, |e| if let Element::Roof(g) = e { Some(g) } else { None }), true)
}

/// [`roof`] for roof `id` of `m`, which is `r`.
pub fn roof_at(m: &Model, id: Id, r: &Roof) -> RoofQ {
    roof_with(m, r, matches!(m.elements.get(id), Some(Element::Roof(_))).then_some(id), true)
}

/// [`roof_at`] without its volume (0): what asks only for the areas builds no solid.
pub fn roof_areas_at(m: &Model, r: &Roof) -> RoofQ {
    roof_with(m, r, None, false)
}

fn roof_with(m: &Model, r: &Roof, id: Option<Id>, volume: bool) -> RoofQ {
    let outline = m.roof_outline(r);
    // A face's loops are its outline and then its holes, wound the other way: their areas, signed, add up.
    let gross_surface_area: f64 = m
        .roof_faces(r)
        .unwrap_or_default()
        .iter()
        .map(|(loops, plane)| loops.iter().map(|l| geom::area(l)).sum::<f64>().abs() * stretch(plane))
        .sum();
    let (mut plan_area, mut surface_area, mut by_prisms) = (0.0, 0.0, 0.0);
    for (ring, bottom, top) in pieces(m, m.roof_prisms(r)) {
        let plan = geom::area(&ring).abs();
        let c = geom::centroid(&ring);
        plan_area += plan;
        surface_area += plan * stretch(&top);
        by_prisms += plan * (top.at(c) - bottom.at(c)).max(0.0);
    }
    let thickness = m.types.roof.get(&r.type_name).map_or(0.0, |t| t.thickness);
    let volume = if !volume { 0.0 } else { id.map_or(by_prisms, |id| solid_volume(m, id)) };
    RoofQ { thickness, perimeter: geom::perimeter(&outline), plan_area, gross_surface_area, surface_area, volume }
}

/// What a curtain panel measures: its width along its wall and its height (mm), how thick its type is, the area of its face
/// (mm²) and what it holds (mm³). An empty panel (Revit's Empty System Panel) is an open cell: it has its face and holds nothing.
#[derive(Clone, Debug, PartialEq)]
pub struct PanelQ {
    pub width: f64,
    pub height: f64,
    pub thickness: f64,
    pub area: f64,
    pub volume: f64,
}

/// Curtain panel `p`, measured: a flat sheet between its grid lines, as its solid is.
pub fn panel(m: &Model, p: &crate::curtain::Panel) -> PanelQ {
    let (width, height) = p.size();
    let (width, height) = (width.max(0.0), height.max(0.0));
    let thickness = m.types.curtain_panel.get(&p.type_name).filter(|t| !t.empty).map_or(0.0, |t| t.thickness);
    PanelQ { width, height, thickness, area: width * height, volume: width * height * thickness }
}

/// What a mullion measures: its length as it is cut at its ends (mm), how deep it is across its wall and how wide along it
/// (a circular one its diameter both ways), the area of its section (mm²) and what it holds (mm³).
#[derive(Clone, Debug, PartialEq)]
pub struct MullionQ {
    pub length: f64,
    pub thickness: f64,
    pub width: f64,
    pub round: bool,
    pub section: f64,
    pub volume: f64,
}

/// Mullion `x`, measured: its type's section along its length, as its solid is. None when its type is gone.
pub fn mullion(m: &Model, x: &crate::curtain::Mullion) -> Option<MullionQ> {
    let t = m.types.mullion.get(&x.type_name)?;
    let (length, width) = (x.length(), t.width());
    let section = if t.round { std::f64::consts::PI * t.thickness * t.thickness / 4.0 } else { width * t.thickness };
    Some(MullionQ { length, thickness: t.thickness, width, round: t.round, section, volume: section * length })
}

/// What a column measures.
#[derive(Clone, Debug, PartialEq)]
pub struct ColumnQ {
    /// Its height: from its base to its top.
    pub height: f64,
    /// What it holds: its solid's, a round one's the circle's through its height.
    pub volume: f64,
}

/// Column `id` (a column, a structural column or a footing), measured from its solid. None for another element.
pub fn column(m: &Model, id: Id) -> Option<ColumnQ> {
    let e = m.elements.get(id)?;
    e.column()?;
    let (bottom, top) = m.column_span(e);
    Some(ColumnQ { height: top - bottom, volume: solid_volume(m, id) })
}

/// A slab's prisms (each a ring in plan from its underside's plane up to its top's) with the shafts through it taken out: what is
/// left of each, as the rings and the planes they lie between.
fn pieces(m: &Model, prisms: Vec<(Vec<P2>, Plane, Plane)>) -> impl Iterator<Item = (Vec<P2>, Plane, Plane)> + '_ {
    prisms.into_iter().flat_map(move |(ring, bottom, top)| {
        let rise = ring.iter().map(|q| top.at(*q) - bottom.at(*q)).fold(0.0, f64::max);
        m.less_shafts(&bottom.lift(&ring), rise).0.into_iter().map(move |piece| (piece, bottom, top))
    })
}

/// How much a plane's surface exceeds its plan: 1 over `cos` of its slope.
fn stretch(plane: &Plane) -> f64 {
    (1.0 + plane.g.dot(plane.g)).sqrt()
}

/// The area of `rings` in plan.
fn plan_area(rings: &[Vec<P2>]) -> f64 {
    rings.iter().map(|r| geom::area(r).abs()).sum()
}
