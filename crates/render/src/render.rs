//! Plan views: what a level's plan shows, as a display list of filled rings and polylines in
//! pixels, drawn to SVG or PNG. Drafting conventions: walls and columns the cut plane passes
//! through get a heavy outline and grey poché, and below it a thin one (faint past the view
//! range's bottom); doors a leaf and swing, windows glass lines, stairs their risers up to the cut
//! line and a walk line, roofs their ridge and hips (dashed overhead, below the view range's top),
//! rooms a tag, grids a long dash and a dot with a bubble at each end, dimensions witness lines and ticks
//! (an arc for an angle, an arrow for a radius), door and window tags their mark in a box, text
//! notes their lines, spot elevations a triangle and their height, sections their line and head,
//! elevations a marker, sloped floors their slope arrow, shafts their outline and a cross; all of
//! it inside the plan's crop region. A level's reflected ceiling plan cuts its walls higher, over
//! the doors, and looks up at its ceilings: their outlines and tiles. Sections and elevations draw the
//! same way along their line and up: the cut in poché, levels and grids, notes and spot
//! elevations, over the 3D view's hidden-line picture of what lies beyond.

use bimcraft_i18n::msg;

use std::f64::consts::PI;
use std::fmt::Write;

use tiny_skia::{Color, FillRule, IntSize, LineCap, LineJoin, Paint, PathBuilder, Pixmap, PixmapPaint, Stroke, StrokeDash, Transform};

use crate::geom::{self, P2};
use crate::graphics::{Detail, Look, scale_of};
use crate::model::Guid;
use crate::model::{
    CEILING_CUT, Ceiling, DetailLine, DimKind, Dimension, Element, FilledRegion, Floor, Function, Id, Key, Layer, Model, Note, Opening,
    OpeningWay, Operation, Pattern, PlanRange, Railing, Ramp, Roof, Section, Shaft, Stair, TOL, Tag, View3D, Wall,
};
use crate::pen::{Pen, Weights};
pub use crate::prim::{INK, LIGHT_POCHE, OPAQUE, PAPER, POCHE, Part, Prim, Rgb, Rule, View};
use crate::solids::Solid;
use crate::styles::{BY_CATEGORY, ObjectStyle};
use crate::units::Units;
use crate::view3d::{self, Camera, Clip, Image, Scene};
pub use crate::view3d::{FragmentStats, SectionCache};
use crate::walls::{self, Axis};
use crate::{font, massing, solids, stairs};

mod crop;
mod dimensions;
use dimensions::dimension;
<<<<<<< HEAD
pub mod curtain_grid;
mod curtain_wall;
mod hatch;
#[doc(hidden)]
pub mod regions;
mod section_cut;
mod site;
||||||| 445c3dcfb
mod regions;
=======
mod regions;
mod spots;
pub use spots::leader_end;
>>>>>>> bim-par-upstream-moved-s1b

const FAINT: Rgb = Rgb(120, 120, 120);
const GRID: Rgb = Rgb(60, 100, 150);
/// A reference plane's line in plan.
pub(crate) const REFERENCE_PLANE: Rgb = Rgb(70, 140, 90);
/// A mass's outline, dashed.
const MASS: Rgb = Rgb(88, 112, 168);
/// BIMCraft's own colours for a light ground, each with the one a dark canvas draws it in, as light as reads on it (at least
/// 4.5 : 1 against its ground): a grid's blue, a mass's.
pub const ON_DARK: [(Rgb, Rgb); 2] = [(GRID, Rgb(120, 165, 220)), (MASS, Rgb(140, 160, 225))];
/// Room for grid bubbles and the view title around the drawing, px.
#[doc(hidden)]
pub const MARGIN: f64 = 70.0;
const BUBBLE: f32 = 11.0;

impl Drawing {
    /// Whether primitive `i`'s corners are mitred ([`Part::mitred`]).
    pub(crate) fn mitred(&self, i: usize) -> bool {
        self.parts.get(i).is_none_or(|p| p.mitred())
    }
}

/// What of it lies inside the box from pixel `lo` to `hi`: a fill's rings clipped, a line in
/// the pieces inside, a picture's whole pixels inside.
fn cropped(prim: Prim, lo: (f32, f32), hi: (f32, f32)) -> Vec<Prim> {
    let mm = |p: (f32, f32)| P2(f64::from(p.0), f64::from(p.1));
    let px = |p: P2| (p.0 as f32, p.1 as f32);
    match prim {
        Prim::Fill { rings, color, rule, alpha } => {
            let rings: Vec<Vec<(f32, f32)>> = rings.iter().map(|r| clip_ring(r, lo, hi)).filter(|r| r.len() >= 3).collect();
            if rings.is_empty() { Vec::new() } else { vec![Prim::Fill { rings, color, rule, alpha }] }
        }
        Prim::Line { pts, width, color, dash, closed, alpha } => {
            let inside = |p: &(f32, f32)| (lo.0..=hi.0).contains(&p.0) && (lo.1..=hi.1).contains(&p.1);
            if pts.iter().all(inside) {
                return vec![Prim::Line { pts, width, color, dash, closed, alpha }];
            }
            let close = closed.then(|| pts.last().copied().zip(pts.first().copied())).flatten();
            let mut runs: Vec<Vec<(f32, f32)>> = Vec::new();
            for (a, b) in pts.iter().copied().zip(pts.iter().copied().skip(1)).chain(close) {
                let Some((p, q)) = clip(mm(a), mm(b), mm(lo), mm(hi)) else { continue };
                let (p, q) = (px(p), px(q));
                match runs.last_mut() {
                    Some(run) if run.last() == Some(&p) => run.push(q),
                    _ => runs.push(vec![p, q]),
                }
            }
            runs.into_iter().map(|pts| Prim::Line { pts, width, color, dash: dash.clone(), closed: false, alpha }).collect()
        }
        Prim::Image { at, width, height, rgba, ink } => {
            let side = |lo: f32, hi: f32, from: f32, n: u32| {
                let first = (lo - from).ceil().clamp(0.0, n as f32) as u32;
                (first, ((hi - from).floor().clamp(0.0, n as f32) as u32).max(first))
            };
            let ((x0, x1), (y0, y1)) = (side(lo.0, hi.0, at.0, width), side(lo.1, hi.1, at.1, height));
            if x1 == x0 || y1 == y0 {
                return Vec::new();
            }
            let row = (x1 - x0) as usize * 4;
            let mut kept = Vec::with_capacity(row * (y1 - y0) as usize);
            for y in y0..y1 {
                let from = (y as usize * width as usize + x0 as usize) * 4;
                kept.extend_from_slice(rgba.get(from..from + row).unwrap_or_default());
            }
            vec![Prim::Image { at: (at.0 + x0 as f32, at.1 + y0 as f32), width: x1 - x0, height: y1 - y0, rgba: kept, ink }]
        }
    }
}

<<<<<<< HEAD
/// A primitive with its owner, part, pen and halftone, taken out of a drawing to be pushed again.
type Kept = (Prim, Option<Id>, Part, Option<Pen>, bool);
||||||| 445c3dcfb
/// Model millimetres (y up) to image pixels (y down). In a section or elevation, the first
/// coordinate runs along its line from its start, the second up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// Pixels per millimetre.
    pub scale: f64,
    pub cx: f64,
    pub cy: f64,
    pub width: u32,
    pub height: u32,
}

impl View {
    pub fn px(&self, p: P2) -> (f32, f32) {
        (
            (f64::from(self.width) / 2.0 + (p.0 - self.cx) * self.scale) as f32,
            (f64::from(self.height) / 2.0 - (p.1 - self.cy) * self.scale) as f32,
        )
    }

    /// The model point at a pixel: the inverse of [`View::px`].
    pub fn mm(&self, (x, y): (f32, f32)) -> P2 {
        P2(
            self.cx + (f64::from(x) - f64::from(self.width) / 2.0) / self.scale,
            self.cy - (f64::from(y) - f64::from(self.height) / 2.0) / self.scale,
        )
    }
}
=======
/// Model millimetres (y up) to image pixels (y down). In a section or elevation, the first
/// coordinate runs along its line from its start, the second up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// Pixels per millimetre.
    pub scale: f64,
    pub cx: f64,
    pub cy: f64,
    pub width: u32,
    pub height: u32,
    /// How far the model is turned on screen about the view's middle, degrees counter-clockwise: a plan oriented to true
    /// north turns it by the angle to true north ([`view_angle`]); 0, project north up.
    pub angle: f64,
}

impl View {
    /// The turn's sine and cosine; none for a view not turned, which takes the plain path.
    fn turn(&self) -> Option<(f64, f64)> {
        (self.angle != 0.0 && self.angle.is_finite()).then(|| self.angle.to_radians().sin_cos())
    }

    pub fn px(&self, p: P2) -> (f32, f32) {
        let (mut dx, mut dy) = (p.0 - self.cx, p.1 - self.cy);
        if let Some((sin, cos)) = self.turn() {
            (dx, dy) = (dx * cos - dy * sin, dx * sin + dy * cos);
        }
        ((f64::from(self.width) / 2.0 + dx * self.scale) as f32, (f64::from(self.height) / 2.0 - dy * self.scale) as f32)
    }

    /// The model point at a pixel: the inverse of [`View::px`].
    pub fn mm(&self, (x, y): (f32, f32)) -> P2 {
        let (mut dx, mut dy) =
            ((f64::from(x) - f64::from(self.width) / 2.0) / self.scale, -(f64::from(y) - f64::from(self.height) / 2.0) / self.scale);
        if let Some((sin, cos)) = self.turn() {
            (dx, dy) = (dx * cos + dy * sin, -dx * sin + dy * cos);
        }
        P2(self.cx + dx, self.cy + dy)
    }

    /// A model direction (a vector, mm) as it runs on screen, px: x right, y down.
    pub fn along(&self, v: P2) -> (f64, f64) {
        let (mut dx, mut dy) = (v.0, v.1);
        if let Some((sin, cos)) = self.turn() {
            (dx, dy) = (dx * cos - dy * sin, dx * sin + dy * cos);
        }
        (dx * self.scale, -dy * self.scale)
    }

    /// The model box the view shows: its four corners' bounds, the whole of it however it is turned.
    pub fn shown(&self) -> [P2; 2] {
        let (w, h) = (self.width as f32, self.height as f32);
        let corners = [self.mm((0.0, 0.0)), self.mm((w, 0.0)), self.mm((0.0, h)), self.mm((w, h))];
        let lo = corners.iter().fold(P2(f64::MAX, f64::MAX), |a, p| P2(a.0.min(p.0), a.1.min(p.1)));
        let hi = corners.iter().fold(P2(f64::MIN, f64::MIN), |a, p| P2(a.0.max(p.0), a.1.max(p.1)));
        [lo, hi]
    }
}
>>>>>>> bim-par-upstream-moved-s1b

pub struct Drawing {
    pub view: View,
    pub prims: Vec<Prim>,
    /// The element each primitive draws, for picking and highlighting.
    pub owners: Vec<Option<Id>>,
    /// What each primitive draws of its element, for overrides.
    pub parts: Vec<Part>,
    /// The pen each stroke or pattern dot is drawn in, for [`Drawing::weigh`] to size; none for other fills, pictures, lettering and
    /// what is sized already (a view's lines on a sheet).
    pub pens: Vec<Option<Pen>>,
<<<<<<< HEAD
    /// Whether each primitive is halftone, its colour halfway to the paper (baked in, as paper and pictures draw it): a screen
    /// with a dark ground draws it halfway to that ground instead, as Revit fades halftone toward the background. Read through
    /// [`Drawing::half`]: it may be shorter than `prims`, those past it not halftone.
    pub halftone: Vec<bool>,
    /// Whether the primitives pushed next are halftone.
    half: bool,
||||||| 445c3dcfb
=======
    /// The subcategory each primitive is drawn in (`dooropening`), for its object style and the view's overrides of it; none,
    /// its owner's category. It may be shorter than `prims`, which a primitive pushed past it isn't in.
    pub(crate) subs: Vec<Option<&'static str>>,
>>>>>>> bim-par-upstream-moved-s1b
    regions: regions::Layers,
    /// What it could not draw as asked, in English (a fill pattern too dense, or unsupported lettering): for a front end to say.
    pub notes: Vec<String>,
    /// What the pens draw in this view, mm on paper: the project's line weights at its scale.
    pub(crate) weights: Weights,
    /// The element being drawn now, and the part of it.
    owner: Option<Id>,
    pub(crate) part: Part,
    sub: Option<&'static str>,
    /// How big annotation is drawn, times the pixels it is drawn in: see [`annotation`].
    #[doc(hidden)]
    pub k: f32,
    /// How many times [`crate::prim::DENSITY`] pixels a mm of the paper the view stands for is, so the pens' size: `k`, not
    /// clamped ([`paper_of`]).
    paper: f32,
    /// How much of what the view cuts it draws.
    detail: Detail,
    /// Whether it is for a screen, where a dense drawing zoomed out may be drawn simplified ([`crate::cad::lod`]); a picture
    /// or paper draws every entity.
    pub(crate) screen: bool,
    pattern_styles: std::collections::BTreeMap<Id, [crate::graphics::Style; 2]>,
    /// What a pick takes before anything under it: Site's points, which stand on walls' corners and the like.
    pub(crate) on_top: Vec<Id>,
}

impl Drawing {
    /// A copy through the same view, each primitive as `f` makes it, its owners, parts and pens kept: how it prints in other
    /// colours or other lines.
    pub fn restyled(&self, f: impl Fn(&Prim) -> Prim) -> Drawing {
        let mut d = Drawing::new(self.view);
        d.prims = self.prims.iter().map(f).collect();
        d.owners = self.owners.clone();
        d.parts = self.parts.clone();
        d.pens = self.pens.clone();
        d.notes = self.notes.clone();
        d
    }

    /// Nothing yet, through `view`.
    pub fn new(view: View) -> Drawing {
        Drawing {
            view,
            prims: Vec::new(),
            owners: Vec::new(),
            parts: Vec::new(),
            pens: Vec::new(),
<<<<<<< HEAD
            halftone: Vec::new(),
            half: false,
||||||| 445c3dcfb
=======
            subs: Vec::new(),
>>>>>>> bim-par-upstream-moved-s1b
            regions: regions::Layers::default(),
            notes: Vec::new(),
            weights: Weights::default(),
            owner: None,
            part: Part::Projection,
            sub: None,
            k: 1.0,
            paper: 1.0,
            detail: Detail::Fine,
            screen: false,
            pattern_styles: std::collections::BTreeMap::new(),
            on_top: Vec::new(),
        }
    }
    /// Finish the model layer before view-specific regions and annotation are drawn.
    pub(crate) fn model_under_regions(&mut self, section: Option<Id>) {
        self.linked_under();
        self.regions = regions::Layers::new(self.prims.len(), section);
    }
    /// The picture the section drawn under the regions is over, which they keep the ink of: given by whoever has it, else drawn
    /// when a region first wants it.
    pub(crate) fn picture(&mut self, m: &Model, section: Id, image: &Image) {
        if regions::wanted(m, section) {
            self.regions.picture(image, self.view);
        }
    }

    /// What the primitives pushed next draw.
    pub(crate) fn own(&mut self, owner: Option<Id>) {
        self.owner = owner;
    }
    /// The part of their element the primitives pushed next draw.
    pub(crate) fn part(&mut self, part: Part) {
        self.part = part;
    }
    pub(crate) fn push(&mut self, p: Prim) {
        self.push_pen(p, None);
    }
    /// The subcategory the primitives pushed next are drawn in.
    pub(crate) fn sub(&mut self, sub: Option<&'static str>) {
        self.sub = sub;
    }
    /// The subcategory of each primitive, as long as `prims`.
    fn take_subs(&mut self) -> Vec<Option<&'static str>> {
        let mut subs = std::mem::take(&mut self.subs);
        subs.resize(self.prims.len(), None);
        subs
    }
    fn push_pen(&mut self, p: Prim, pen: Option<Pen>) {
        self.subs.resize(self.prims.len(), None);
        self.subs.push(self.sub);
        self.prims.push(p);
        self.owners.push(self.owner);
        self.parts.push(self.part);
        self.pens.push(pen);
        if self.half {
            self.set_half(self.prims.len() - 1);
        }
    }
    /// Whether the primitives pushed next are halftone ([`Drawing::halftone`]).
    pub(crate) fn halftone_next(&mut self, half: bool) {
        self.half = half;
    }
    /// Whether primitive `i` is halftone ([`Drawing::halftone`]).
    pub fn half(&self, i: usize) -> bool {
        self.halftone.get(i).copied().unwrap_or(false)
    }
    /// Primitive `i` halftone ([`Drawing::halftone`]).
    /// Its primitives drawn as `look` says ([`Look::dress`]): colours, weights and dashes overridden, some in halftone.
    pub fn dress(&mut self, look: &Look) {
        for i in look.dress(&mut self.prims, &self.owners, &self.parts, &mut self.pens) {
            self.set_half(i);
        }
    }
    pub(crate) fn set_half(&mut self, i: usize) {
        if self.halftone.len() <= i {
            self.halftone.resize(i + 1, false);
        }
        self.halftone[i] = true;
    }
    /// Each primitive's halftone ([`Drawing::half`]), taken out to be pushed again.
    fn take_halves(&mut self) -> Vec<bool> {
        let halves = (0..self.prims.len()).map(|i| self.half(i)).collect();
        self.halftone.clear();
        halves
    }
    /// A line through pixels `pts` in `pen`, `dash`ed if it says.
    pub(crate) fn stroke(&mut self, pts: Vec<(f32, f32)>, pen: Pen, color: Rgb, dash: Option<Vec<f32>>, closed: bool) {
        let width = self.width(pen);
        self.push_pen(Prim::line(pts, width, color, dash, closed), Some(pen));
    }
    /// [`Drawing::stroke`], `alpha` opaque.
    pub(crate) fn stroke_seen(&mut self, pts: Vec<(f32, f32)>, pen: Pen, color: Rgb, dash: Option<Vec<f32>>, closed: bool, alpha: u8) {
        let width = self.width(pen);
        self.push_pen(Prim::Line { pts, width, color, dash, closed, alpha }, Some(pen));
    }
    /// One shared path for detail lines and region boundaries, in paper units.
    fn styled(&mut self, m: &Model, st: &crate::lines::LineStyle, mut pts: Vec<(f32, f32)>, closed: bool) {
        let k = crate::prim::DENSITY as f32 * self.paper;
        let pattern = st.pattern.as_ref().and_then(|n| m.line_patterns.get(n));
        let color = Rgb(st.color[0], st.color[1], st.color[2]);
        if let Some(p) = pattern.filter(|p| !p.is_dash()) {
            if closed && let Some(first) = pts.first().copied() {
                pts.push(first);
            }
            let part = std::mem::replace(&mut self.part, Part::LinePattern);
            for graphic in p.geometry(&pts, k, (self.weights.mm(st.pen, true) * crate::prim::DENSITY) as f32 * self.paper, color) {
                self.push_pen(graphic.prim, graphic.weighted.then_some(st.pen));
            }
            self.part = part;
        } else {
            self.stroke(pts, st.pen, color, pattern.and_then(|p| p.dash(k)), closed);
        }
    }

    /// Each line's width as its pen draws it in this view, as annotation where `annotation` says its owner is, else as
    /// the model: the last step of drawing a view, once its overrides have set their pens.
    pub(crate) fn weigh(&mut self, annotation: impl Fn(Option<Id>) -> bool) {
        let (weights, k) = (self.weights, self.paper);
        for ((prim, owner), pen) in self.prims.iter_mut().zip(&self.owners).zip(&self.pens) {
            let Some(pen) = pen else { continue };
            let width = (weights.mm(*pen, annotation(*owner)) * crate::prim::DENSITY) as f32 * k;
            match prim {
                Prim::Line { width: w, .. } => *w = width,
                // Only dot fills carry a pen. Other fills and font outlines keep their geometry.
                Prim::Fill { rings, .. } => {
                    let bounds = rings.iter().flatten().fold(((f32::MAX, f32::MAX), (f32::MIN, f32::MIN)), |(lo, hi), &(x, y)| {
                        ((lo.0.min(x), lo.1.min(y)), (hi.0.max(x), hi.1.max(y)))
                    });
                    let ((l, t), (r, b)) = bounds;
                    let diameter = r - l;
                    if diameter > 0.0 && diameter.is_finite() {
                        let k = if width > 0.0 { width } else { 1.0 } / diameter;
                        let (cx, cy) = ((l + r) * 0.5, (t + b) * 0.5);
                        for (x, y) in rings.iter_mut().flatten() {
                            *x = cx + (*x - cx) * k;
                            *y = cy + (*y - cy) * k;
                        }
                    }
                }
                _ => {}
            }
        }
    }
    /// What a link builds, first, so what the project draws lies over it: each kept in the order it was drawn in.
    pub(crate) fn linked_under(&mut self) {
        let under = |o: &Option<Id>| o.is_some_and(crate::link::is_linked);
        if !self.owners.iter().any(under) {
            return;
        }
<<<<<<< HEAD
        let halves = self.take_halves();
||||||| 445c3dcfb
=======
        let subs = self.take_subs();
>>>>>>> bim-par-upstream-moved-s1b
        let prims = std::mem::take(&mut self.prims);
<<<<<<< HEAD
        let mut all: Vec<Kept> = prims
||||||| 445c3dcfb
        let mut all: Vec<(Prim, Option<Id>, Part, Option<Pen>)> = prims
=======
        type Kept = (Prim, Option<Id>, Part, Option<Pen>, Option<&'static str>);
        let mut all: Vec<Kept> = prims
>>>>>>> bim-par-upstream-moved-s1b
            .into_iter()
            .zip(std::mem::take(&mut self.owners))
            .zip(std::mem::take(&mut self.parts))
            .zip(std::mem::take(&mut self.pens))
<<<<<<< HEAD
            .zip(halves)
            .map(|((((p, o), part), pen), half)| (p, o, part, pen, half))
||||||| 445c3dcfb
            .map(|(((p, o), part), pen)| (p, o, part, pen))
=======
            .zip(subs)
            .map(|((((p, o), part), pen), sub)| (p, o, part, pen, sub))
>>>>>>> bim-par-upstream-moved-s1b
            .collect();
        all.sort_by_key(|(_, o, ..)| !under(o));
<<<<<<< HEAD
        for (p, o, part, pen, half) in all {
            keep(self, p, o, part, pen, half);
||||||| 445c3dcfb
        for (p, o, part, pen) in all {
            self.prims.push(p);
            self.owners.push(o);
            self.parts.push(part);
            self.pens.push(pen);
=======
        for (p, o, part, pen, sub) in all {
            self.prims.push(p);
            self.owners.push(o);
            self.parts.push(part);
            self.pens.push(pen);
            self.subs.push(sub);
>>>>>>> bim-par-upstream-moved-s1b
        }
    }
    /// The solid fills of a surface pushed since `from` (a floor's pattern or its background, filled), first, in the order they
    /// were drawn in: under all else pushed since, so a room's colour lies over them and under their lines.
    fn solid_fills_under(&mut self, from: usize) {
        fn put<T>(v: &mut Vec<T>, from: usize, order: &[usize]) {
            let mut tail: Vec<Option<T>> = v.drain(from.min(v.len())..).map(Some).collect();
            v.extend(order.iter().filter_map(|&i| tail.get_mut(i.checked_sub(from)?).and_then(Option::take)));
        }
        let solid = |i: &usize| {
            self.parts.get(*i) == Some(&Part::Pattern)
                && matches!(self.pens.get(*i), Some(None))
                && matches!(self.prims.get(*i), Some(Prim::Fill { .. }))
        };
        let mut order: Vec<usize> = (from..self.prims.len()).collect();
        if !order.iter().any(solid) {
            return;
        }
        order.sort_by_key(|i| !solid(i));
        put(&mut self.prims, from, &order);
        put(&mut self.owners, from, &order);
        put(&mut self.parts, from, &order);
        put(&mut self.pens, from, &order);
    }
    /// Each line marked [`BY_CATEGORY`] in the pen its owner's object style gives, cut or in projection as its part is: before
    /// a view's overrides set theirs.
    pub(crate) fn by_category(&mut self, style: impl Fn(Option<Id>, Option<&'static str>) -> ObjectStyle) {
        let subs = &self.subs;
        for (i, ((pen, owner), part)) in self.pens.iter_mut().zip(&self.owners).zip(&self.parts).enumerate() {
            if *pen == Some(BY_CATEGORY) {
                let st = style(*owner, subs.get(i).copied().flatten());
                *pen = Some(if *part == Part::Cut { st.cut } else { st.projection });
            }
        }
    }
    /// `rings` filled, each turned the same way round, so where they overlap or meet they fill as one.
    pub(crate) fn fill(&mut self, rings: &[Vec<P2>], color: Rgb) {
        if rings.is_empty() {
            return;
        }
        let rings = rings
            .iter()
            .map(|r| {
                let mut r: Vec<P2> = if geom::area(r) < 0.0 { r.iter().rev().copied().collect() } else { r.clone() };
                r.dedup();
                r.iter().map(|p| self.view.px(*p)).collect()
            })
            .collect();
        self.push(Prim::fill(rings, color));
    }
    /// `pts` joined in `pen`, as wide as it is on the paper the view stands for.
    pub(crate) fn line(&mut self, pts: &[P2], pen: Pen, color: Rgb, closed: bool) {
        let pts = pts.iter().map(|p| self.view.px(*p)).collect();
        self.stroke(pts, pen, color, None, closed);
    }
    /// [`Drawing::line`], dashed.
    pub(crate) fn dashed(&mut self, pts: &[P2], pen: Pen, color: Rgb, closed: bool) {
        let pts = pts.iter().map(|p| self.view.px(*p)).collect();
        let dash = self.dash(&DASHED);
        self.stroke(pts, pen, color, dash, closed);
    }
    /// A model line's dashes, `pattern` its on and off lengths in pixels of a sheet's drawing, on the paper this view stands
    /// for: they zoom with it, as its pens do ([`on_paper`]).
    pub(crate) fn dash(&self, pattern: &[f32]) -> Option<Vec<f32>> {
        on_paper(pattern, self.paper)
    }
    /// An annotation line's dashes (a grid's, a level's, a section's mark), as big as its lettering ([`Drawing::k`]).
    fn note_dash(&self, pattern: &[f32]) -> Option<Vec<f32>> {
        on_paper(pattern, self.k)
    }
    /// How many times [`sheet::DENSITY`] pixels a mm of the paper this view stands for is: what its pens, dashes and
    /// drafting patterns are sized by.
    pub(crate) fn paper(&self) -> f32 {
        self.paper
    }
    /// How many pixels wide `pen` draws here as the model: 0 for a hairline, which every painter draws as thin as it
    /// can. [`Drawing::weigh`] sizes annotation's at the end.
    #[doc(hidden)]
    pub fn width(&self, pen: Pen) -> f32 {
        (self.weights.mm(pen, false) * crate::prim::DENSITY) as f32 * self.paper
    }
    /// How many times wider than their weights' own width a drawing's pens are, for the zoom it was drawn at: what a screen
    /// divides its lines' widths by, so that a line's width on screen is its weight's at the view's scale and no wider as the view is
    /// zoomed in, as in Revit (a picture and a sheet keep the paper's: a line is as wide as on the paper the view stands for). A
    /// pattern's dashes are the paper's still, and grow with the zoom.
    pub fn pen_zoom(&self) -> f32 {
        if self.paper.is_finite() && self.paper > 0.0 { self.paper } else { 1.0 }
    }
    /// `px` pixels of annotation, as big as the view's scale makes them.
    fn px(&self, px: f32) -> f32 {
        px * self.k
    }

    /// The primitives pushed since `from`, grown `k` times about pixel `about`: annotation is laid out one pixel to the
    /// pixel and made as big as its view's scale says.
    fn grow(&mut self, from: usize, about: (f32, f32)) {
        let k = self.k;
        let at = |p: &mut (f32, f32)| *p = (about.0 + (p.0 - about.0) * k, about.1 + (p.1 - about.1) * k);
        for (prim, part) in self.prims.iter_mut().zip(&self.parts).skip(from).filter(|_| k != 1.0) {
            match prim {
                Prim::Fill { rings, .. } => rings.iter_mut().flatten().for_each(at),
                // A letter's strokes grow with it; a pen's lines are sized at the end ([`Drawing::weigh`]).
                Prim::Line { pts, width, .. } => {
                    pts.iter_mut().for_each(at);
                    if *part == Part::Text {
                        *width = (*width * k).max(1.0);
                    }
                }
                Prim::Image { .. } => {}
            }
        }
    }

    /// `text` centred on `at` px, capitals `height` px tall.
    pub(crate) fn text(&mut self, text: &str, at: (f32, f32), height: f32, color: Rgb) {
        self.text_turned(text, at, height, 0.0, color);
    }

    /// What's drawn cropped to the box from pixel `lo` to `hi`, but for the primitives of the
    /// elements `keep` takes.
    pub(crate) fn crop(&mut self, lo: (f32, f32), hi: (f32, f32), keep: impl Fn(Option<Id>) -> bool) {
<<<<<<< HEAD
        let halves = self.take_halves();
||||||| 445c3dcfb
=======
        let subs = self.take_subs();
>>>>>>> bim-par-upstream-moved-s1b
        let (prims, owners, parts) = (std::mem::take(&mut self.prims), std::mem::take(&mut self.owners), std::mem::take(&mut self.parts));
        let pens = std::mem::take(&mut self.pens);
<<<<<<< HEAD
        for ((((prim, owner), part), pen), half) in prims.into_iter().zip(owners).zip(parts).zip(pens).zip(halves) {
            for piece in if keep(owner) { vec![prim] } else { cropped(prim, lo, hi) } {
                self::keep(self, piece, owner, part, pen, half);
            }
        }
    }

    /// The fills and lines pushed since `from` made `alpha` opaque.
    fn see_through(&mut self, from: usize, alpha: u8) {
        if alpha == OPAQUE {
            return;
        }
        for p in self.prims.iter_mut().skip(from) {
            match p {
                Prim::Fill { alpha: a, .. } | Prim::Line { alpha: a, .. } => *a = alpha,
                Prim::Image { .. } => {}
||||||| 445c3dcfb
        for (((prim, owner), part), pen) in prims.into_iter().zip(owners).zip(parts).zip(pens) {
            for piece in if keep(owner) { vec![prim] } else { prim.cropped(lo, hi) } {
                self.prims.push(piece);
                self.owners.push(owner);
                self.parts.push(part);
                self.pens.push(pen);
=======
        for ((((prim, owner), part), pen), sub) in prims.into_iter().zip(owners).zip(parts).zip(pens).zip(subs) {
            for piece in if keep(owner) { vec![prim] } else { prim.cropped(lo, hi) } {
                self.prims.push(piece);
                self.owners.push(owner);
                self.parts.push(part);
                self.pens.push(pen);
                self.subs.push(sub);
>>>>>>> bim-par-upstream-moved-s1b
            }
        }
    }

    /// `text` centred on `(x, y)` px, capitals `height` px tall, turned `angle` radians clockwise
    /// on screen (y runs down).
<<<<<<< HEAD
    pub(crate) fn text_turned(&mut self, text: &str, at: (f32, f32), height: f32, angle: f32, color: Rgb) {
        self.text_shaped(text, at, height, angle, (1.0, false), color);
    }

    /// [`Drawing::text_turned`], its letters `wide` times as wide as the lettering draws them and, `mirrored`, read backwards,
    /// each letter mirrored, as a drawing's text may be (DXF's width factor and backward flag).
    pub(crate) fn text_shaped(
        &mut self,
        text: &str,
        (x, y): (f32, f32),
        height: f32,
        angle: f32,
        (wide, mirrored): (f32, bool),
        color: Rgb,
    ) {
||||||| 445c3dcfb
    pub(crate) fn text_turned(&mut self, text: &str, (x, y): (f32, f32), height: f32, angle: f32, color: Rgb) {
=======
    pub(crate) fn text_turned(&mut self, text: &str, (x, y): (f32, f32), height: f32, angle: f32, color: Rgb) {
        // Only this lettering path substitutes '?' directly. Notes have their own font fallback.
        for ch in text.chars() {
            if self.notes.len() >= 32 {
                break;
            }
            if !font::has(ch) {
                let note = format!("Drawing lettering has no glyph for U+{:04X}; drawn as a question mark (?)", ch as u32);
                if !self.notes.contains(&note) {
                    self.notes.push(note);
                }
            }
        }
>>>>>>> bim-par-upstream-moved-s1b
        let (s, c) = angle.sin_cos();
        let w = font::width(text, height);
        let across = if mirrored { -wide } else { wide };
        let part = std::mem::replace(&mut self.part, Part::Text);
        let turned = |(a, b): (f32, f32)| (a * across, b);
        let placed = |(a, b): (f32, f32)| (x + a * c - b * s, y + a * s + b * c);
        if let Some(label) = font::label(text) {
            // What the lettering has no letter for (Arabic, joined and read from the right): letters of a font, filled.
            let at = |&(a, b): &(f32, f32)| placed(turned((a * height - w / 2.0, b * height + height / 2.0)));
            for (line, wide) in &label.strokes {
                self.push(Prim::line(line.iter().map(at).collect(), (wide * height).max(1.0), color, None, false));
            }
            for letter in &label.fill {
                self.push(Prim::fill(letter.iter().map(|r| r.iter().map(at).collect()).collect(), color));
            }
        } else {
            for pts in font::strokes(text, -w / 2.0, height / 2.0, height) {
                let pts = pts.into_iter().map(turned).map(placed).collect();
                self.push(Prim::line(pts, (height / 10.0).max(1.0), color, None, false));
            }
        }
        self.part = part;
    }

    /// The element drawn nearest the pixel `at`, within `tol` px. Inside a fill beats lying on a
    /// line, so a grid line along a wall doesn't hide the wall; of equally near ones the last
    /// drawn, which shows on top, wins.
    pub fn pick(&self, at: (f32, f32), tol: f32) -> Option<Id> {
        self.pick_all(at, tol).first().copied()
    }

    /// Every element drawn within `tol` px of `at`, in the order [`Drawing::pick`] prefers them:
    /// what Tab cycles through.
    pub fn pick_all(&self, at: (f32, f32), tol: f32) -> Vec<Id> {
        let p = P2(f64::from(at.0), f64::from(at.1));
        let ring = |pts: &[(f32, f32)]| -> Vec<P2> { pts.iter().map(|&(x, y)| P2(f64::from(x), f64::from(y))).collect() };
        let edges = |pts: &[P2], closed: bool| {
            let open = pts.windows(2).filter_map(|w| match w {
                [a, b] => Some(geom::dist_to_segment(p, *a, *b)),
                _ => None,
            });
            let close = match (closed, pts.first(), pts.last()) {
                (true, Some(a), Some(b)) => Some(geom::dist_to_segment(p, *b, *a)),
                _ => None,
            };
            open.chain(close).fold(f64::INFINITY, f64::min)
        };
        // Each element's nearest primitive: its distance, and how late it's drawn.
        let mut near: std::collections::BTreeMap<Id, (f64, usize)> = std::collections::BTreeMap::new();
        for (order, (prim, owner)) in self.prims.iter().zip(&self.owners).enumerate() {
            // What a link builds is drawn and snapped to, never picked.
            let Some(id) = owner.filter(|id| !crate::link::is_linked(*id)) else { continue };
            let picture = self.parts.get(order) == Some(&Part::Picture);
            let d = match prim {
                // An image underlay gives way to whatever else is near, as Revit's does.
                Prim::Image { at, width, height, rgba, .. } if picture => {
                    drawn_near(p, (*at, *width, *height), rgba, tol).max(f64::from(tol))
                }
                Prim::Fill { rings, .. } => {
                    let rings: Vec<Vec<P2>> = rings.iter().map(|r| ring(r)).collect();
                    if rings.iter().filter(|r| geom::contains(r, p)).count() % 2 == 1 {
                        -1.0
                    } else {
                        rings.iter().map(|r| edges(r, true)).fold(f64::INFINITY, f64::min)
                    }
                }
                Prim::Line { pts, width, closed, .. } => (edges(&ring(pts), *closed) - f64::from(*width) / 2.0).max(0.0),
                Prim::Image { at, width, height, rgba, .. } => drawn_near(p, (*at, *width, *height), rgba, tol),
            };
            if d <= f64::from(tol) && near.get(&id).is_none_or(|&(b, _)| d <= b) {
                near.insert(id, (d, order));
            }
        }
        let mut found: Vec<(Id, (f64, usize))> = near.into_iter().collect();
        let top = |id: &Id| !self.on_top.contains(id);
        found.sort_by(|a, b| top(&a.0).cmp(&top(&b.0)).then(a.1.0.total_cmp(&b.1.0)).then(b.1.1.cmp(&a.1.1)));
        found.into_iter().map(|(id, _)| id).collect()
    }

    /// The elements drawn wholly inside the box between pixels `a` and `b`: Revit's window
    /// selection. With `crossing`, the ones it touches too.
    pub fn in_box(&self, a: (f32, f32), b: (f32, f32), crossing: bool) -> Vec<Id> {
        let (lo, hi) = ((a.0.min(b.0), a.1.min(b.1)), (a.0.max(b.0), a.1.max(b.1)));
        let inside = |q: &(f32, f32)| (lo.0..=hi.0).contains(&q.0) && (lo.1..=hi.1).contains(&q.1);
        // Each element: whether all of it is inside, and whether any of it is.
        let mut seen: std::collections::BTreeMap<Id, (bool, bool)> = std::collections::BTreeMap::new();
        for (prim, owner) in self.prims.iter().zip(&self.owners) {
            let Some(id) = owner.filter(|id| !crate::link::is_linked(*id)) else { continue };
            let corners;
            let (rings, closed): (Vec<&[(f32, f32)]>, bool) = match prim {
                Prim::Fill { rings, .. } => (rings.iter().map(Vec::as_slice).collect(), true),
                Prim::Image { at, width, height, .. } => {
                    corners = Prim::corners(*at, *width, *height);
                    (vec![corners.as_slice()], true)
                }
                Prim::Line { pts, closed, .. } => (vec![pts.as_slice()], *closed),
            };
            let all = rings.iter().all(|r| r.iter().all(inside));
            let any = rings.iter().any(|r| {
                let last = closed.then(|| (r.last(), r.first()));
                r.windows(2)
                    .filter_map(|w| Some((w.first()?, w.get(1)?)))
                    .chain(last.into_iter().filter_map(|(p, q)| Some((p?, q?))))
                    .any(|(p, q)| clips(*p, *q, lo, hi))
                    || r.iter().any(inside)
            });
            let e = seen.entry(id).or_insert((true, false));
            *e = (e.0 && all, e.1 || any);
        }
        seen.into_iter().filter(|(_, (all, any))| if crossing { *any } else { *all }).map(|(id, _)| id).collect()
    }
}

/// How far pixel point `p` is from the nearest pixel a picture (its corner, width and height) draws, of those within `tol`: -1
/// on one, and none where all within it are clear. A picture picks where it isn't clear: a scan's where its points are.
fn drawn_near(p: P2, (at, width, height): ((f32, f32), u32, u32), rgba: &[u8], tol: f32) -> f64 {
    let (x, y) = (p.0 - f64::from(at.0), p.1 - f64::from(at.1));
    let r = f64::from(tol).ceil() + 1.0;
    let span = |v: f64, n: u32| ((v - r).floor().max(0.0) as u32, (v + r).ceil().clamp(0.0, f64::from(n)) as u32);
    let ((x0, x1), (y0, y1)) = (span(x, width), span(y, height));
    let mut best = f64::INFINITY;
    for py in y0..y1 {
        for px in x0..x1 {
            let alpha = (py as usize * width as usize + px as usize) * 4 + 3;
            if rgba.get(alpha).is_none_or(|a| *a == 0) {
                continue;
            }
            let (dx, dy) = ((x - f64::from(px) - 0.5).abs() - 0.5, (y - f64::from(py) - 0.5).abs() - 0.5);
            if dx <= 0.0 && dy <= 0.0 {
                return -1.0;
            }
            best = best.min(dx.max(0.0).hypot(dy.max(0.0)));
        }
    }
    best
}

/// The outlines of the walls and columns a plan cutting at height `z` cuts, but for those `look` hides.
fn cut_outlines(m: &Model, elements: &[(Id, &Element)], z: f64, look: &Look, index: Option<&walls::Index>) -> Vec<(Id, Vec<P2>)> {
    elements
        .iter()
        .filter(|(id, _)| look.shows(*id))
        .filter_map(|&(id, e)| match e {
            // A curtain wall has no solid to cut: its panels and mullions are drawn each as it is cut (`curtain_wall`).
            Element::Wall(w) if crate::curtain::is_curtain(m, w) => None,
            Element::Wall(w) if m.spans(w, z) => Some((id, walls::outline_in(m, id, index))),
            _ => stands(m, id, e, index).filter(|(_, bottom, top)| *bottom <= z && z < *top).map(|(outline, ..)| (id, outline)),
        })
        .collect()
}

/// What a column (a structural one, a footing) or a run (a beam, a strip footing) `id` of `e` takes in plan, and the
/// heights it reaches: its outline, its bottom and its top. A run's outline is its joined one, through `index`, as a
/// wall's is in a plan.
#[doc(hidden)]
pub fn stands(m: &Model, id: Id, e: &Element, index: Option<&walls::Index>) -> Option<(Vec<P2>, f64, f64)> {
    if e.column().is_some() {
        let (bottom, top) = m.column_span(e);
        return Some((m.column_outline(e), bottom, top));
    }
    let g = m.run_geom(e)?;
    let (bottom, top) = g.z_span();
    Some((crate::runs::outline_in(m, id, index), bottom, top))
}

/// The walls and columns a plan sees below its cut plane, down to its view depth: their outlines,
/// and their tops; but for those `look` hides.
fn seen_below(m: &Model, elements: &[(Id, &Element)], r: &PlanRange, look: &Look, index: Option<&walls::Index>) -> Vec<(Id, Vec<P2>, f64)> {
    elements
        .iter()
        .filter(|(id, _)| look.shows(*id))
        .filter_map(|&(id, e)| {
            // A footing or a run hangs under the level it is drawn on, its top flush with the view's bottom: that is seen.
            let flush = if matches!(e, Element::Footing(_) | crate::model::run_arm!(_)) { TOL } else { 0.0 };
            let (outline, top) = match e {
                // A curtain wall seen below is its panels and mullions, each drawn as it is seen (`curtain_wall`).
                Element::Wall(w) if crate::curtain::is_curtain(m, w) => return None,
                Element::Wall(w) => {
                    let top = m.top_z(w);
                    // Joining a wall scans its neighbours. Reject other storeys before
                    // building their outlines; a plan only needs walls in its depth range.
                    if !(r.depth < top && top <= r.cut) {
                        return None;
                    }
                    (walls::outline_in(m, id, index), top)
                }
                _ if e.run().is_some() => {
                    let top = m.run_geom(e)?.z_span().1;
                    // Joining a run scans its neighbours too: reject what the plan doesn't see first.
                    if !(r.depth - flush < top && top <= r.cut) {
                        return None;
                    }
                    let (outline, _, top) = stands(m, id, e, index)?;
                    (outline, top)
                }
                _ => {
                    let (outline, _, top) = stands(m, id, e, index)?;
                    (outline, top)
                }
            };
            (r.depth - flush < top && top <= r.cut).then_some((id, outline, top))
        })
        .collect()
}

/// What a floor plan's passes look at, in order of id: every element but those of the kinds below that can't show in it,
/// by what each pass asks of them (a superset of what the passes draw, which is all their filters need): walls, columns
/// and runs that don't reach from its view depth up to its cut plane (runs: its top), doors and windows in walls it doesn't
/// cut, components it doesn't see, rooms, room separators and bars of other levels, ceilings, and other views' annotation.
/// A ceiling plan (`up`) looks at every element.
fn plan_elements<'a>(
    m: &'a Model,
    key: Guid,
    level: Guid,
    r: &PlanRange,
    up: bool,
    components: &mut crate::component_geometry::Components<'a>,
) -> Vec<(Id, &'a Element)> {
    if up {
        return m.elements.iter().map(|(id, e)| (*id, e)).collect();
    }
    let found = plan_candidates(m, key, level, r, components);
    let candidates = found.iter().filter_map(|id| Some((*id, m.elements.get(*id)?)));
    let shown: Vec<(Id, &Element)> = plan_filter(m, key, level, r, components, candidates);
    // Its twin, which tests hold it to: every element of the model, each asked the same.
    if crate::selfcheck::on(crate::selfcheck::Check::PlanElements) {
        let every = plan_filter(m, key, level, r, components, m.elements.iter().map(|(id, e)| (*id, e)));
        assert!(
            every.iter().map(|(id, _)| id).eq(shown.iter().map(|(id, _)| id)),
            "a plan's elements found from the lookup aren't every element that shows in it"
        );
    }
    shown
}

/// The elements that may show in plan `key` of `level`, range `r`, by id: every one that does, and others. From the
/// lookup: the walls whose heights reach the range, the doors and windows in them, the components and runs whose own
/// heights reach it once their group's geometry is added, the annotation in the plan (and in its parent's), the level's
/// rooms, the columns, and the rest of the kinds a plan finds among all of them.
fn plan_candidates<'a>(
    m: &'a Model,
    key: Guid,
    level: Guid,
    r: &PlanRange,
    components: &mut crate::component_geometry::Components<'a>,
) -> std::collections::BTreeSet<Id> {
    let lookup = m.lookup();
    // Every height a plan asks of an element, a hair over and under.
    let lo = r.depth.min(r.cut).min(r.top) - TOL - 1.0;
    let hi = r.cut.max(r.top).max(r.depth) + 1.0;
    let mut out: std::collections::BTreeSet<Id> = lookup.other().collect();
    for wall in lookup.walls_between(lo, hi) {
        out.insert(wall);
        let g = m.guid(wall);
        out.extend(lookup.referrers(&g).filter(|id| matches!(m.elements.get(*id), Some(Element::Door(_) | Element::Window(_)))));
    }
    for (group, one) in lookup.groups() {
        let found = match (group, m.elements.get(one)) {
            (crate::derived::Group::Component { .. }, Some(Element::Component(c))) => {
                let (under, over) = components.local_heights(c);
                if under > over {
                    // No geometry: none of them shows.
                    continue;
                }
                lookup.group_between(group, lo - over - 1.0, hi - under + 1.0)
            }
            (crate::derived::Group::Run { .. }, Some(e)) => match m.run_type(e) {
                Some(t) => {
                    let grow = 2.0 * t.width.abs().max(t.depth.abs()) + 1.0;
                    lookup.group_between(group, lo - grow, hi + grow)
                }
                None => lookup.group_between(group, f64::NAN, f64::NAN),
            },
            _ => lookup.group_between(group, f64::NAN, f64::NAN),
        };
        out.extend(found);
    }
    out.extend(lookup.referrers(&key));
    if let Some(Element::PlanView(crate::model::PlanView { parent: Some(p), .. })) = m.elements.get(key) {
        out.extend(lookup.referrers(p));
    }
    out.extend(lookup.referrers(&level));
    out.extend(tags_of_level(m, &lookup, level));
    out.extend(lookup.rare("column"));
    out.extend(lookup.rare("structuralcolumn"));
    out
}

/// The tags that may be in plan `key` of `level` with no view of their own, by id: those of what is of the level
/// (`Model::level_of`), what points at it, the doors and windows in its walls, the railings on its stairs and ramps, and
/// the annotation in its plan views.
fn tags_of_level(m: &Model, lookup: &crate::derived::Lookup, level: Guid) -> std::collections::BTreeSet<Id> {
    let mut hosts: Vec<Id> = lookup.referrers(&level).collect();
    let mut more = Vec::new();
    for &id in &hosts {
        if matches!(m.elements.get(id), Some(Element::Wall(_) | Element::Stair(_) | Element::Ramp(_) | Element::PlanView(_))) {
            more.extend(lookup.referrers(&m.guid(id)));
        }
    }
    hosts.extend(more);
    hosts
        .into_iter()
        .flat_map(|h| lookup.referrers(&m.guid(h)).collect::<Vec<_>>())
        .filter(|id| matches!(m.elements.get(*id), Some(Element::Tag(t)) if t.view.is_none()))
        .collect()
}

/// Of `candidates`, those that may show in plan `key` of `level`, range `r`.
fn plan_filter<'a>(
    m: &'a Model,
    key: Guid,
    level: Guid,
    r: &PlanRange,
    components: &mut crate::component_geometry::Components<'a>,
    candidates: impl Iterator<Item = (Id, &'a Element)>,
) -> Vec<(Id, &'a Element)> {
    // What reaches from the view depth (and a hair under it: a footing's or a run's top flush with it) to the range's top.
    let reaches = |bottom: f64, top: f64| bottom <= r.top && top > r.depth - TOL;
    candidates
        .filter(|(id, e)| match e {
            Element::Wall(w) => m.base_z(w) <= r.cut && m.top_z(w) > r.depth - TOL,
            Element::Door(o) | Element::Window(o) => m.wall(o.host).is_some_and(|w| m.spans(w, r.cut)),
            // A curtain wall's own, where the wall's grid may show: it is laid from the wall's own base to its own top,
            // whatever the wall is attached to, a mullion on its border reaching no farther.
            Element::CurtainPanel(_) | Element::Mullion(_) | Element::CurtainGrid(_) => {
                crate::curtain::host_of(e).and_then(|h| m.wall(h)).is_some_and(|w| m.own_base(w) <= r.cut && m.own_top(w) > r.depth - TOL)
            }
            Element::Component(c) => {
                let (bottom, top) = components.heights_of(c);
                // Its plan symbols are annotation of its level, whatever height its forms reach.
                bottom < r.cut && top > r.depth
                    || c.level == level && m.families.get(&c.family).is_some_and(|f| !f.symbols.is_empty() || !f.nested.is_empty())
            }
            Element::Room(x) => x.level == level,
            Element::RoomSeparator(x) => x.level == level,
<<<<<<< HEAD
            Element::Site(x) => x.level == level,
            Element::PropertyLine(x) => x.level == level,
||||||| 445c3dcfb
=======
            Element::PropertyLine(pl) => pl.level == level,
>>>>>>> bim-par-upstream-moved-s1b
            Element::Rebar(_) => m.level_of(e) == Some(level),
            Element::Ceiling(_) => false,
            // A 3D view's own dimension shows in no plan.
            Element::Dimension3D(_) => false,
            Element::Text(_)
            | Element::DetailLine(_)
            | Element::FilledRegion(_)
            | Element::Dimension(_)
            | Element::Tag(_)
            | Element::Spot(_)
            | Element::DetailGroup(_)
            | Element::RepeatingDetail(_) => m.annotation_in(e, key),
            _ if e.column().is_some() => stands(m, *id, e, None).is_none_or(|(_, bottom, top)| reaches(bottom, top)),
            _ if e.run().is_some() => m.run_geom(e).is_none_or(|g| {
                let (bottom, top) = g.z_span();
                reaches(bottom, top)
            }),
            _ => true,
        })
        .collect()
}

/// Cut outlines filled together: each colour, whether it is halftone, and the outlines it fills.
type Unions = Vec<((Rgb, bool), Vec<Vec<P2>>)>;

/// The cut outlines `look` fills in the same colour, together, so no seam shows where two fills
/// meet: each colour, whether it is halftone, and the outlines it fills.
fn cut_unions(look: &Look, outlines: impl Iterator<Item = (Id, Vec<P2>)>) -> Unions {
    let mut unions: Unions = Vec::new();
    for (id, o) in outlines {
        let color = (look.cut_fill(id, POCHE), look.half(id));
        match unions.iter_mut().find(|(c, _)| *c == color) {
            Some((_, rings)) => rings.push(o),
            None => unions.push((color, vec![o])),
        }
    }
    unions
}

/// The object style of `owner`'s category; with no owner, what a project's categories start with.
fn style_of(m: &Model, owner: Option<Id>, sub: Option<&'static str>) -> ObjectStyle {
    if let Some(sub) = sub {
        return m.object_style(sub);
    }
    owner.and_then(|id| m.elements.get(id)).map_or_else(|| m.object_style(""), |e| m.object_style_of(e))
}

/// Whether what `owner` is draws in the annotation's pens: a dimension, a tag, text, a spot elevation, a grid, a level, a
/// room's tag, the mark of a section or an elevation. The rest is the model's.
fn annotates(m: &Model, owner: Option<Id>) -> bool {
    matches!(
        owner.and_then(|id| m.elements.get(id)),
        Some(
            Element::Dimension(_)
                | Element::Tag(_)
                | Element::Text(_)
                | Element::Spot(_)
                | Element::Grid(_)
                | Element::Level(_)
                | Element::Room(_)
                | Element::Section(_)
                | Element::Elevation(_)
        )
    )
}

/// What of each cut outline is the edge of what the view cuts, as runs of points: its edges, but for the stretches
/// another outline lies against on their outer side, where two walls meet at a join or one runs into another; where two
/// runs meet, each carried on `reach` mm round the corner ([`turn_corners`]).
/// Boxes `(lo, hi)` by cells of a grid, to find those within `past` of one another without asking each of every other.
struct BoxGrid<'a> {
    boxes: &'a [(P2, P2)],
    past: f64,
    side: f64,
    cells: std::collections::HashMap<(i64, i64), Vec<usize>>,
    /// The boxes too big (or not finite) for cells: near anything.
    big: Vec<usize>,
}

impl<'a> BoxGrid<'a> {
    /// The most cells one box goes in.
    const MAX_CELLS: i64 = 256;

    fn new(boxes: &'a [(P2, P2)], past: f64) -> BoxGrid<'a> {
        // Cells about as big as a box is, by the median of their larger sides.
        let mut sides: Vec<f64> =
            boxes.iter().map(|(lo, hi)| (hi.0 - lo.0).max(hi.1 - lo.1)).filter(|s| s.is_finite() && *s >= 0.0).collect();
        sides.sort_by(f64::total_cmp);
        let side = sides.get(sides.len() / 2).copied().unwrap_or(1.0).max(1.0) + 2.0 * past;
        let mut grid = BoxGrid { boxes, past, side, cells: std::collections::HashMap::new(), big: Vec::new() };
        for (i, b) in boxes.iter().enumerate() {
            match grid.cells_of(b) {
                Some([x0, y0, x1, y1]) => {
                    for x in x0..=x1 {
                        for y in y0..=y1 {
                            grid.cells.entry((x, y)).or_default().push(i);
                        }
                    }
                }
                None => grid.big.push(i),
            }
        }
        grid
    }

    /// The cells box `b`, grown by `past`, reaches; none when it is too big for them.
    fn cells_of(&self, (lo, hi): &(P2, P2)) -> Option<[i64; 4]> {
        let cell = |v: f64| (v / self.side).floor();
        let c = [cell(lo.0 - self.past), cell(lo.1 - self.past), cell(hi.0 + self.past), cell(hi.1 + self.past)];
        if !c.iter().all(|v| v.is_finite() && v.abs() < 1e15) {
            return None;
        }
        let [x0, y0, x1, y1] = c.map(|v| v as i64);
        ((x1 - x0 + 1).saturating_mul(y1 - y0 + 1) <= Self::MAX_CELLS).then_some([x0, y0, x1, y1])
    }

    /// The boxes but `i` within `past` of box `i`, and perhaps others near, in order: those in a cell it reaches, and the
    /// big ones (with box `i` big, every one).
    fn near(&self, i: usize) -> Vec<usize> {
        let Some(b) = self.boxes.get(i) else { return Vec::new() };
        let mut found: Vec<usize> = match self.cells_of(b) {
            Some([x0, y0, x1, y1]) => {
                let mut v: Vec<usize> = self.big.clone();
                for x in x0..=x1 {
                    for y in y0..=y1 {
                        v.extend(self.cells.get(&(x, y)).into_iter().flatten().copied());
                    }
                }
                v
            }
            None => (0..self.boxes.len()).collect(),
        };
        found.sort_unstable();
        found.dedup();
        let ((a, b), past) = (*b, self.past);
        found
            .into_iter()
            .filter(|&j| {
                j != i
                    && self
                        .boxes
                        .get(j)
                        .is_some_and(|(c, d)| a.0 <= d.0 + past && c.0 <= b.0 + past && a.1 <= d.1 + past && c.1 <= b.1 + past)
            })
            .collect()
    }
}

fn cut_edges(outlines: &[(Id, Vec<P2>)], reach: f64, cleans: &dyn Fn(Id, Id) -> bool) -> Vec<(Id, Vec<Vec<P2>>)> {
    // How far past an edge, outward, a point is looked for in another outline: mm.
    const PAST: f64 = 1.0;
    let boxes: Vec<(P2, P2)> = outlines
        .iter()
        .map(|(_, o)| {
            o.iter().fold((P2(f64::MAX, f64::MAX), P2(f64::MIN, f64::MIN)), |(lo, hi), p| {
                (P2(lo.0.min(p.0), lo.1.min(p.1)), P2(hi.0.max(p.0), hi.1.max(p.1)))
            })
        })
        .collect();
    let near = |i: usize, j: usize| {
        let ((a, b), (c, d)) = (boxes[i], boxes[j]);
        i != j && a.0 <= d.0 + PAST && c.0 <= b.0 + PAST && a.1 <= d.1 + PAST && c.1 <= b.1 + PAST
    };
    let grid = BoxGrid::new(&boxes, PAST);
    let mut out = Vec::with_capacity(outlines.len());
    for (i, (id, o)) in outlines.iter().enumerate() {
        let found = grid.near(i);
        // Its twin, which tests hold it to: every outline asked.
        if crate::selfcheck::on(crate::selfcheck::Check::NearOutlines) {
            assert_eq!(found, (0..outlines.len()).filter(|&j| near(i, j)).collect::<Vec<_>>(), "the outlines near outline {i}");
        }
        let found: Vec<usize> = found.into_iter().filter(|&j| near(i, j)).collect();
        let others: Vec<&[P2]> = found.iter().map(|&j| outlines[j].1.as_slice()).collect();
        // Those it cleans up with: no line shows where it meets one of them.
        let merged: Vec<&[P2]> = found.iter().filter(|&&j| cleans(*id, outlines[j].0)).map(|&j| outlines[j].1.as_slice()).collect();
        if others.is_empty() {
            let mut ring = o.clone();
            ring.extend(o.first().copied());
            out.push((*id, vec![ring]));
            continue;
        }
        // Outward is to the right of a counter-clockwise ring.
        let ccw = geom::area(o) > 0.0;
        let mut runs: Vec<Vec<P2>> = Vec::new();
        for (a, b) in geom::ring_edges(o) {
            let len = a.dist(b);
            if len <= 0.0 {
                continue;
            }
            // Cut where another outline's edge crosses it, or starts or ends on it.
            let mut ts = vec![0.0, 1.0];
            for (c, e) in others.iter().flat_map(|r| geom::ring_edges(r)) {
                ts.extend(geom::crossing(a, b, c, e));
                for p in [c, e] {
                    if geom::dist_to_segment(p, a, b) < 1e-6 * len.max(1.0) {
                        ts.push(geom::param_on_segment(p, a, b));
                    }
                }
            }
            ts.sort_by(f64::total_cmp);
            ts.dedup_by(|x, y| (*x - *y) * len < 1e-6);
            let out_of = ((b - a).perp() * if ccw { -1.0 } else { 1.0 }).unit() * PAST;
            for w in ts.windows(2) {
                let (p, q) = (a + (b - a) * w[0], a + (b - a) * w[1]);
                let probe = (p + q) * 0.5 + out_of;
                if merged.iter().any(|r| geom::contains(r, probe)) {
                    continue;
                }
                match runs.last_mut() {
                    Some(run) if run.last().is_some_and(|l| l.dist(p) < 1e-9) => run.push(q),
                    _ => runs.push(vec![p, q]),
                }
            }
        }
        // A run that ends where the first starts goes on round.
        if runs.len() > 1
            && let (Some(first), Some(last)) = (runs.first().and_then(|r| r.first().copied()), runs.last().and_then(|r| r.last().copied()))
            && first.dist(last) < 1e-9
        {
            let mut last = runs.pop().unwrap_or_default();
            last.extend(runs[0].iter().skip(1));
            runs[0] = last;
        }
        out.push((*id, runs));
    }
    turn_corners(&mut out, reach);
    out
}

/// A run of [`cut_edges`] in its category's pen: one that comes back to where it starts (an outline nothing lies against)
/// closed, so none of its corners is a line's round end.
fn ink_cut(d: &mut Drawing, run: &[P2]) {
    match run.split_last() {
        Some((last, ring)) if ring.len() > 2 && ring[0].dist(*last) < 1e-9 => d.line(ring, BY_CATEGORY, INK, true),
        _ => d.line(run, BY_CATEGORY, INK, false),
    }
}

/// Each run that ends where another ends (two walls' outlines meeting at a corner) carried on `reach` mm (or the other's
/// first edge, if shorter) along the other: so the corner is a join inside a line, mitred square, not two ends meeting with
/// a notch between them. What's carried on draws over the other's line, in its place.
fn turn_corners(runs: &mut [(Id, Vec<Vec<P2>>)], reach: f64) {
    // Every end: its point, and the way its run goes from it.
    let ends: Vec<(P2, P2)> = runs
        .iter()
        .flat_map(|(_, rs)| rs)
        .filter(|r| r.len() >= 2 && r.first().zip(r.last()).is_some_and(|(a, b)| a.dist(*b) > 1e-9))
        .flat_map(|r| {
            let n = r.len();
            [(r[0], r[1]), (r[n - 1], r[n - 2])]
        })
        .collect();
    // The ends by cell of a micron (a match is within a millionth of a millimetre, in its cell or the next); the ends
    // that aren't finite numbers are asked every time.
    const CELL: f64 = 1e-3;
    let key = |p: P2| ((p.0 / CELL).floor(), (p.1 / CELL).floor());
    let fits = |(x, y): (f64, f64)| x.is_finite() && y.is_finite() && x.abs() < 1e15 && y.abs() < 1e15;
    let mut cells: std::collections::HashMap<(i64, i64), Vec<usize>> = std::collections::HashMap::new();
    let mut loose = Vec::new();
    for (i, (p, _)) in ends.iter().enumerate() {
        match key(*p) {
            k if fits(k) => cells.entry((k.0 as i64, k.1 as i64)).or_default().push(i),
            _ => loose.push(i),
        }
    }
    let on = |at: P2, from: P2| {
        let matches = |i: &usize| ends.get(*i).is_some_and(|(p, q)| p.dist(at) < 1e-6 && q.dist(from) > 1e-9);
        // The first that matches, as a search of every end in order would find.
        let first = match key(at) {
            k if fits(k) => {
                let (x, y) = (k.0 as i64, k.1 as i64);
                let near = (x - 1..=x + 1).flat_map(|x| (y - 1..=y + 1).map(move |y| (x, y)));
                near.filter_map(|c| cells.get(&c)).flatten().chain(&loose).copied().filter(matches).min()
            }
            _ => (0..ends.len()).find(matches),
        };
        if crate::selfcheck::on(crate::selfcheck::Check::RunEnd) {
            assert_eq!(first, (0..ends.len()).find(|i| matches(i)), "the end a run carries on along");
        }
        first.and_then(|i| ends.get(i)).map(|(p, q)| {
            let len = p.dist(*q);
            *p + (*q - *p) * (reach.min(len) / len)
        })
    };
    for r in runs.iter_mut().flat_map(|(_, rs)| rs.iter_mut()) {
        let n = r.len();
        if n < 2 || r[0].dist(r[n - 1]) <= 1e-9 {
            continue;
        }
        let (head, tail) = (on(r[0], r[1]), on(r[n - 1], r[n - 2]));
        if let Some(q) = tail {
            r.push(q);
        }
        if let Some(q) = head {
            r.insert(0, q);
        }
    }
}

/// How far plan `key` is turned on screen, degrees counter-clockwise: oriented to true north, the active site's rotation (the
/// angle to true north, clockwise from project north), so true north is up; else 0.
pub fn view_angle(m: &Model, key: impl Key) -> f64 {
    match crate::graphics::graphics_of(m, key) {
        Some(g) if g.orientation == crate::graphics::Orientation::TrueNorth => {
            let a = m.site().rotation;
            if a.is_finite() { a } else { 0.0 }
        }
        _ => 0.0,
    }
}

/// `p` turned `angle` degrees counter-clockwise about the origin.
fn turn(p: P2, angle: f64) -> P2 {
    let (sin, cos) = angle.to_radians().sin_cos();
    P2(p.0 * cos - p.1 * sin, p.0 * sin + p.1 * cos)
}

/// [`fit`] for a view turned `angle`: the points fitted as they lie on screen, the middle taken back to the model's.
pub(crate) fn fit_turned(pts: &[P2], width: u32, height: u32, n: f64, angle: f64) -> View {
    if angle == 0.0 {
        return fit(pts, width, height, n);
    }
    let on_screen: Vec<P2> = pts.iter().map(|p| turn(*p, angle)).collect();
    let v = fit(&on_screen, width, height, n);
    let c = turn(P2(v.cx, v.cy), -angle);
    View { cx: c.0, cy: c.1, angle, ..v }
}

/// Where [`plan`] and [`ceiling_plan`] stand the view of `level` to fit it into `width` x `height` px, without drawing it: what
/// a window asks of a plan it fits, a tower's storey being a drawing of a hundred thousand primitives.
pub fn plan_fit(m: &Model, level: impl Key, width: u32, height: u32, ceiling: bool) -> View {
    let level = m.guid(level);
    let shows = if ceiling { plan_shows(m, level) } else { plan_extent(m, level) };
    fit_turned(&shows, width, height, scale_of(m, level), view_angle(m, level))
}

/// The plan of `level` fitted into `width` x `height` px, as an image of it is made: with its name lettered at its bottom left.
pub fn plan(m: &Model, level: impl Key, width: u32, height: u32) -> Drawing {
<<<<<<< HEAD
    let view = fit(&plan_extent(m, level), width, height, scale_of(m, level));
    draw_plan(m, level, view, false, annotation(m, level, view), scale_of(m, level), Out::Picture)
}

/// Plan `plan` (a plan view, or a level's own plan) as a sheet's viewport shows it, fitted into `width` x `height` px: its
/// crop region (or all it shows), its annotation at its scale, no name lettered under it. With the view it is drawn through,
/// which places anything else drawn over it (model millimetres to its pixels). A `height` of 0 is the plan's own shape:
/// as many pixels high as its extent is to `width` across.
///
/// A section or an elevation is drawn as a sheet draws it: its picture (where it cuts, what it sees up to its far clip) with
/// its lines over it, fitted to its crop at its scale, its name left off; its view's first coordinate runs along its line
/// from its start, the second up.
pub fn viewport(m: &Model, plan: impl Key, width: u32, height: u32) -> (Drawing, View) {
    if m.section(plan).is_some() {
        return section_viewport(m, plan, width, height);
    }
    let n = scale_of(m, plan);
    let extent = plan_extent(m, plan);
    let height = if height > 0 {
        height
    } else {
        let lo = extent.iter().fold(P2(f64::MAX, f64::MAX), |a, p| P2(a.0.min(p.0), a.1.min(p.1)));
        let hi = extent.iter().fold(P2(f64::MIN, f64::MIN), |a, p| P2(a.0.max(p.0), a.1.max(p.1)));
        own_height(width, (!extent.is_empty()).then_some((hi.0 - lo.0, hi.1 - lo.1)))
    };
    let view = fit(&extent, width, height, n);
    (draw_plan(m, plan, view, false, annotation(m, plan, view), n, Out::Paper), view)
}

/// The height of a picture `width` px across of something `across` x `up` mm: its own shape, no flatter than a quarter of
/// its width and no taller than four times it; three quarters of it when it shows nothing.
fn own_height(width: u32, size: Option<(f64, f64)>) -> u32 {
    let tall = size.map(|(across, up)| up.max(1000.0) / across.max(1000.0));
    let tall = tall.filter(|t| t.is_finite()).map_or(0.75, |t| t.clamp(0.25, 4.0));
    (f64::from(width) * tall).round().max(1.0) as u32
}

/// [`viewport`] of section or elevation `id`.
fn section_viewport(m: &Model, id: impl Key, width: u32, height: u32) -> (Drawing, View) {
    let work = SectionWork::new(m);
    let height = if height > 0 {
        height
    } else {
        own_height(width, section_bare(m, &work, id, &|| false).map(|[lo, hi]| (hi.0 - lo.0, hi.1 - lo.1)))
    };
    let view = section_fit_with(m, &work, id, width, height);
    let picture = section_picture_in(m, &work, id, view, &[]);
    let over = section_in(m, &work, id, view, annotation(m, id, view), scale_of(m, id), picture.as_ref());
    let mut d = Drawing::new(view);
    (d.k, d.paper, d.detail, d.weights) = (over.k, over.paper, over.detail, over.weights);
    if let Some(img) = picture {
        d.own(m.elements.id(id));
        d.push(Prim::Image { at: (0.0, 0.0), width: img.width, height: img.height, rgba: img.rgba, ink: false });
    }
    // Its name, owned by no element, is the slide's or the sheet's to give: left off, as a sheet's viewport leaves it.
    let halves: Vec<bool> = (0..over.prims.len()).map(|i| over.half(i)).collect();
    for (((prim, owner), part), half) in over.prims.into_iter().zip(over.owners).zip(over.parts).zip(halves) {
        if owner.is_some() {
            d.own(owner);
            d.part(part);
            d.halftone_next(half);
            d.push(prim);
        }
    }
    d.halftone_next(false);
    d.notes = over.notes;
    (d, view)
||||||| 445c3dcfb
    let view = fit(&plan_extent(m, level), width, height, scale_of(m, level));
    draw_plan(m, level, view, false, annotation(m, level, view), scale_of(m, level), true)
=======
    let level = m.guid(level);
    let view = fit_turned(&plan_extent(m, level), width, height, scale_of(m, level), view_angle(m, level));
    draw_plan(m, level, view, false, annotation(m, level, view), scale_of(m, level), true)
>>>>>>> bim-par-upstream-moved-s1b
}

/// What a plan of `level` takes on paper: all it shows, or cropped, its crop region and the grids'
/// ends at its edges.
pub(crate) fn plan_extent(m: &Model, level: impl Key) -> Vec<P2> {
    match m.shown_crop(level) {
        None => plan_shows(m, level),
        Some([lo, hi]) => {
            let lookup = m.lookup();
            let grids = lookup.grids().filter_map(|id| match m.elements.get(id) {
                Some(Element::Grid(g)) => clip(g.start, g.end, lo, hi),
                _ => None,
            });
            [lo, hi].into_iter().chain(grids.flat_map(|(a, b)| [a, b])).collect()
        }
    }
}

/// Everything a plan of `level` shows, uncropped: its walls, floors, rooms, dimensions, tags,
/// notes and spot elevations, the grids, the marks of the sections and elevations, and its CAD imports.
#[doc(hidden)]
pub fn plan_shows(m: &Model, plan: impl Key) -> Vec<P2> {
    let key = m.guid(plan);
    let shows = plan_shows_among(m, key, true);
    // Its twin, which tests hold it to, as [`draw_plan`]'s.
    if crate::selfcheck::on(crate::selfcheck::Check::PlanShows) {
        assert!(
            shows == regions::uncounted(|| plan_shows_among(m, key, false)),
            "a plan shows other things among the elements that may show in it"
        );
    }
    shows
}

fn plan_shows_among(m: &Model, key: Guid, among: bool) -> Vec<P2> {
    // The plan's own guid says what it is: its graphics, range and annotation; its level is what it shows of the model.
    let level = m.plan_level(key).map_or(key, |l| m.guid(l));
    let r = m.shown_range(key);
    let look = Look::of(m, key);
    let index = match m.derived.made(&m.elements) {
        Some(_) if among => None,
        _ => Some(walls::Index::new(m)),
    };
    let index = index.as_ref();
    let mut components = crate::component_geometry::Components::new(m);
    let elements: Vec<(Id, &Element)> =
        if among { plan_elements(m, key, level, &r, false, &mut components) } else { m.elements.iter().map(|(id, e)| (*id, e)).collect() };
    let mut extent: Vec<P2> = cut_outlines(m, &elements, r.cut, &look, index).into_iter().flat_map(|(_, o)| o).collect();
    extent.extend(seen_below(m, &elements, &r, &look, index).into_iter().flat_map(|(_, o, _)| o));
<<<<<<< HEAD
    extent.extend(curtain_wall::shows(m, &elements, &r, &look));
||||||| 445c3dcfb
=======
    // Industrial doors include equipment above and off the opening: Zoom to Fit must retain those dashed outlines too.
    for (_, e) in elements.iter().filter(|(id, _)| look.shows(*id)) {
        if let Element::Door(o) = e
            && let (Some(t), Some(w)) = (m.opening_type(e), m.wall(o.host))
            && t.operation.is_some_and(crate::model::Operation::industrial)
            && o.family.is_none()
            && m.spans(w, r.cut)
            && m.own_base(w) + o.sill <= r.cut
            && r.cut < m.own_base(w) + o.sill + t.height
        {
            extent.extend(m.opening_pieces(e).into_iter().flat_map(|p| p.outline));
        }
    }
>>>>>>> bim-par-upstream-moved-s1b
    // What it shows besides what is cut and seen: of its level, in it, or of the kinds a plan looks for among all.
    let rest: Vec<(Id, &Element)> = if among {
        let lookup = m.lookup();
        let mut ids: std::collections::BTreeSet<Id> = lookup.other().collect();
        ids.extend(lookup.referrers(&level));
        ids.extend(tags_of_level(m, &lookup, level));
        ids.extend(lookup.referrers(&key));
        if let Some(Element::PlanView(crate::model::PlanView { parent: Some(p), .. })) = m.elements.get(key) {
            ids.extend(lookup.referrers(p));
        }
        ids.into_iter().filter_map(|id| Some((id, m.elements.get(id)?))).collect()
    } else {
        m.elements.iter().map(|(id, e)| (*id, e)).collect()
    };
    for (id, e) in rest.iter().filter(|(id, _)| look.shows(*id)) {
        match e {
            Element::CadImport(ci) if ci.level == level && ci.view.is_none_or(|v| v == key) => {
                extent.extend(m.cad_box(*id).into_iter().flatten())
            }
            Element::Floor(Floor { level: l, boundary, .. })
            | Element::Toposolid(Floor { level: l, boundary, .. })
            | Element::Ceiling(Ceiling { level: l, boundary, .. })
            | Element::Shaft(Shaft { level: l, boundary, .. })
                if *l == level =>
            {
                extent.extend(boundary)
            }
            Element::Site(st) if st.level == level => extent.extend(st.outline.iter().flat_map(|p| p.outer.iter().copied())),
            Element::PropertyLine(pl) if pl.level == level => extent.extend(pl.ring()),
            Element::SubDivision(sd) if m.subdivision_level(sd) == Some(level) => extent.extend(sd.boundary.iter().copied()),
            Element::Room(r) if r.level == level => extent.push(r.point),
            Element::Mass(ms) if m.mass_cut_by(ms, r.cut) => extent.extend(m.mass_outline(ms, r.cut)),
            Element::Component(c) if c.level == level => {
                extent.extend(components.outlines(c));
                for mark in m.component_marks(c, Detail::Fine) {
                    match mark {
                        crate::family::Mark::Line(pts) => extent.extend(pts),
                        crate::family::Mark::Dot { centre, .. } => extent.push(centre),
                        crate::family::Mark::Label { at, .. } => extent.push(at),
                    }
                }
            }
            Element::Grid(g) => extent.extend([g.start, g.end]),
            Element::RoomSeparator(rs) if rs.level == level => extent.extend([rs.start, rs.end]),
            Element::PropertyLine(pl) if pl.level == level => extent.extend(&pl.points),
            Element::Dimension(dm) if m.annotation_in(e, key) => extent.push(dm.at),
            Element::Section(v) | Element::Elevation(v) => extent.extend([v.start, v.end].into_iter().chain(v.mark)),
            Element::Tag(t) if m.annotation_in(e, key) => extent.extend(m.anchor(t.host).map(|a| a + t.offset)),
<<<<<<< HEAD
            Element::Stair(Stair { level: l, top_level: t, height: h, .. })
            | Element::Ramp(Ramp { level: l, top_level: t, height: h, .. })
                if {
                    let (base, top) = m.span(*l, 0.0, *t, *h);
                    flight(m, level, &r, base, top).is_some()
                } =>
||||||| 445c3dcfb
            Element::Stair(Stair { level: l, top_level: t, .. }) | Element::Ramp(Ramp { level: l, top_level: t, .. })
                if *l == level || *t == Some(level) =>
=======
            // A multistorey stair is on the plan of every level it passes.
            Element::Stair(st) if st.multistorey && m.storeys(st).iter().any(|s| s.0 == level) => {
                if let Some(l) = stairs::layout(m, e) {
                    extent.extend(l.runs.iter().flat_map(|r| r.ring()).chain(l.pads.into_iter().flat_map(|p| p.ring)));
                }
            }
            Element::Stair(Stair { level: l, top_level: t, .. }) | Element::Ramp(Ramp { level: l, top_level: t, .. })
                if *l == level || *t == Some(level) =>
>>>>>>> bim-par-upstream-moved-s1b
            {
                if let Some(l) = stairs::layout(m, e) {
                    extent.extend(l.runs.iter().flat_map(|r| r.ring()).chain(l.pads.into_iter().flat_map(|p| p.ring)));
                }
            }
            Element::Railing(rl) if m.level_of(e) == Some(level) => extent.extend(stairs::railing(m, rl).into_iter().map(|(p, _)| p)),
            crate::model::run_arm!(_) if m.level_of(e) == Some(level) => extent.extend(crate::runs::outline_in(m, *id, index)),
            Element::Roof(r) if r.level == level || m.level_above(level) == Some(r.level) => extent.extend(m.roof_outline(r)),
            Element::Text(n) if m.annotation_in(e, key) => extent.extend([Some(n.at), n.leader].into_iter().flatten()),
            Element::DetailLine(l) if m.annotation_in(e, key) => extent.extend(l.curve.points()),
            Element::FilledRegion(r) if m.annotation_in(e, key) => extent.extend(r.sketch.iter().flat_map(|l| l.points())),
            Element::DetailGroup(g) if m.annotation_in(e, key) => extent.push(g.at),
            Element::RepeatingDetail(r) if m.annotation_in(e, key) => extent.extend([r.start, r.end]),
            Element::Spot(sp) if m.annotation_in(e, key) => extent.push(sp.at),
            _ => {}
        }
    }
    extent
}

/// An element that isn't in the model yet, drawn as a plan would draw it, its primitives owned
/// by `id`: what a tool previews. Annotation, doors, windows, columns, components, stairs, ramps, railings, roofs and masses only.
pub fn sketch(m: &Model, view: View, id: Id, e: &Element) -> Drawing {
    let mut d = Drawing::new(view);
    d.owner = Some(id);
    // Annotation as big as the view it will be in draws it.
    let on = m.annotation_plan(e);
    d.k = on.map_or(1.0, |v| annotation(m, v, view));
    // Its pens as the view it will be in draws them: annotation's, or the plan of its level's.
    let n = on.or_else(|| m.level_of(e)).map_or_else(|| m.units.default_scale(), |v| scale_of(m, v));
    (d.weights, d.paper) = (m.line_weights().at(n), paper_of(n, view.scale));
    match e {
        Element::Dimension(dm) => dimension(&mut d, m, dm),
        Element::Tag(t) => tag(&mut d, m, t, &crate::rooms::Rooms::new(m)),
        Element::Text(n) => note(&mut d, m, n),
        Element::DetailLine(l) => detail_line(&mut d, m, l),
        Element::FilledRegion(r) => filled_region(&mut d, m, r),
        Element::DetailGroup(g) => detail_group(&mut d, m, g),
        Element::RepeatingDetail(r) => r.groups().iter().for_each(|g| detail_group(&mut d, m, g)),
        Element::Spot(sp) if sp.slope => slope_mark(&mut d, sp.at, m.spot_slope(sp)),
        Element::Spot(sp) if sp.coordinate => spots::spot_coordinate(&mut d, m, sp),
        Element::Spot(sp) => spot_mark(&mut d, view.px(sp.at), m.spot_reads(sp), m.units),
        Element::Section(v) => section_mark(&mut d, v),
        Element::Elevation(v) => elevation_mark(&mut d, v),
        Element::Column(_) | Element::StructuralColumn(_) | Element::Footing(_) => {
            for ring in std::iter::once(m.column_outline(e)).chain(m.column_holes(e)) {
                d.line(&ring, Pen::HEAVY, INK, true);
            }
        }
        crate::model::run_arm!(_) => {
            if let Some(g) = m.run_geom(e) {
                // What is already in the model joins as the plan draws it; an element a tool previews before
                // creating it has no neighbours yet and takes its plain rectangle.
                let ring = if m.elements.get(id) == Some(e) { crate::runs::outline(m, id) } else { g.footprint() };
                d.line(&ring, Pen::HEAVY, INK, true)
            }
        }
        Element::Component(c) => {
            component(&mut d, m, e, &m.component_pieces(c));
            let shown = m.component_marks_styled(c, d.detail);
            family_marks(&mut d, m, e, &shown);
        }
        // Drawn at its sill, where the cut plane would pass through it whatever the plan's cut is.
        Element::Door(o) | Element::Window(o) => {
            if let Some(w) = m.wall(o.host) {
<<<<<<< HEAD
                opening(&mut d, m, e, o, w, m.own_base(w) + o.sill, true, None);
||||||| 445c3dcfb
                opening(&mut d, m, e, o, w, m.own_base(w) + o.sill, true);
=======
                opening(&mut d, m, e, o, w, m.own_base(w) + o.sill, true, &|_| false);
>>>>>>> bim-par-upstream-moved-s1b
            }
        }
<<<<<<< HEAD
        Element::Stair(st) => stair(&mut d, m, st, st.level, &m.shown_range(st.level)),
        Element::Ramp(r) => ramp(&mut d, m, r, r.level, &m.shown_range(r.level)),
||||||| 445c3dcfb
        Element::Stair(st) => stair(&mut d, m, st, st.level),
        Element::Ramp(r) => ramp(&mut d, m, r, r.level),
=======
        Element::Stair(st) => stair(&mut d, m, st, st.level, &StairSubs::default()),
        Element::Ramp(r) => ramp(&mut d, m, r, r.level),
>>>>>>> bim-par-upstream-moved-s1b
        Element::Railing(rl) => d.line(&stairs::railing(m, rl).into_iter().map(|(p, _)| p).collect::<Vec<_>>(), Pen::MEDIUM, INK, false),
        Element::RoomSeparator(rs) => d.line(&[rs.start, rs.end], Pen::PROJECTION, INK, false),
        Element::PropertyLine(pl) => {
            property_outline(&mut d, pl);
            property_label(&mut d, m, pl, &[]);
        }
        Element::Roof(r) => roof(&mut d, m, id, r),
        Element::Mass(ms) => d.dashed(&ms.boundary, Pen::MEDIUM, MASS, true),
        // A site tool's preview: the element as its plan draws it.
        Element::Site(st) => site::site(&mut d, id, st),
        Element::PropertyLine(pl) => site::property_line(&mut d, id, pl),
        Element::SubDivision(sd) => site::subdivision(&mut d, m, id, sd),
        _ => {}
    }
    let annotation = on.is_some() || matches!(e, Element::Section(_) | Element::Elevation(_));
    let style = m.object_style_of(e);
    d.by_category(|_, _| style);
    d.weigh(|_| annotation);
    d
}

/// A bounded dash-dot outline.
fn property_outline(d: &mut Drawing, pl: &crate::model::PropertyLine) {
    let px: Vec<(f32, f32)> = pl.points.iter().chain(pl.points.first()).map(|p| d.view.px(*p)).collect();
    let length: f32 = px.windows(2).map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1)).sum();
    let pattern = [(24.0_f32, true), (5.0, false), (2.0, true), (5.0, false)];
    if !length.is_finite() || length > 360_000.0 {
        d.line(&pl.points, BY_CATEGORY, INK, true);
    } else {
        let (mut part, mut left) = (0, pattern[0].0);
        for w in px.windows(2) {
            let (a, b) = (w[0], w[1]);
            let len = (b.0 - a.0).hypot(b.1 - a.1);
            if len <= 0.0 {
                continue;
            }
            let mut at = 0.0;
            while at < len {
                let next = (at + left).min(len);
                if pattern[part].1 {
                    let p = |t: f32| (a.0 + (b.0 - a.0) * t / len, a.1 + (b.1 - a.1) * t / len);
                    d.stroke(vec![p(at), p(next)], BY_CATEGORY, INK, None, false);
                }
                left -= next - at;
                at = next;
                if left <= 0.05 {
                    part = (part + 1) % pattern.len();
                    left = pattern[part].0;
                }
            }
        }
    }
}

/// Actual lettering bounds, including round stroke caps and accents.
fn text_bounds(prims: &[Prim]) -> Option<[f32; 4]> {
    let mut bounds: Option<[f32; 4]> = None;
    for p in prims {
        if let Prim::Line { pts, width, .. } = p {
            for &(x, y) in pts {
                let r = width / 2.0;
                bounds = Some(match bounds {
                    None => [x - r, y - r, x + r, y + r],
                    Some(b) => [b[0].min(x - r), b[1].min(y - r), b[2].max(x + r), b[3].max(y + r)],
                });
            }
        }
    }
    bounds
}

/// Keep the centroid label unless it conflicts with a visible room tag. Move only the property
/// lettering above conflicting tags, with a paper-sized gap; no model or room anchor is edited.
/// Room bounds run from bottom to top, so one pass also clears rooms met on the way up.
fn property_label(d: &mut Drawing, m: &Model, pl: &crate::model::PropertyLine, rooms: &[[f32; 4]]) {
    let from = d.prims.len();
    let (x, y) = d.view.px(geom::centroid(&pl.points));
    let height = d.px(10.0);
    d.text(&pl.name, (x, y - height), height, INK);
    let (area, unit) = m.units.area(geom::area(&pl.points).abs());
    d.text(&format!("{area:.2} {unit}"), (x, y + height), height, INK);
    let Some(mut b) = text_bounds(&d.prims[from..]) else { return };
    let gap = d.px(4.0).max(2.0);
    let mut dy = 0.0;
    for r in rooms {
        if b[0] < r[2] + gap && r[0] < b[2] + gap && b[1] < r[3] + gap && r[1] < b[3] + gap {
            let shift = r[1] - gap - b[3];
            b[1] += shift;
            b[3] += shift;
            dy += shift;
        }
    }
    if dy != 0.0 {
        for p in &mut d.prims[from..] {
            *p = p.clone().moved(0.0, dy);
        }
    }
}

/// A reinforcing bar seen from above: its line, with each point once after another, thin; a bar that stands, a dot as thick as it
/// is. `seen` keeps what was drawn, so what lies on it is not drawn again.
fn bar_in_plan(d: &mut Drawing, rb: &crate::model::Rebar, dashed: bool, seen: &mut std::collections::HashSet<Vec<(i64, i64)>>) {
    let mut pts: Vec<P2> = Vec::new();
    for p in &rb.path {
        let q = P2(p[0], p[1]);
        if pts.last().is_none_or(|last| last.dist(q) > TOL) {
            pts.push(q);
        }
    }
    let px: Vec<(f32, f32)> = pts.iter().map(|p| d.view.px(*p)).collect();
    if !seen.insert(px.iter().map(|(x, y)| ((x * 10.0).round() as i64, (y * 10.0).round() as i64)).collect()) {
        return;
    }
    match pts.as_slice() {
        [] => {}
        [at] => {
            // At least a pixel across, so a thin bar seen end on is there.
            let r = (rb.diameter / 2.0).max(1.0 / d.view.scale);
            let ring: Vec<P2> = (0..12).map(|i| *at + crate::model::heading(f64::from(i) * 30.0) * r).collect();
            d.fill(&[ring], INK);
        }
        _ => {
            let dash = if dashed { d.dash(&DASHED) } else { None };
            d.stroke(px, BY_CATEGORY, INK, dash, false)
        }
    }
}

/// How far past the lowest and highest heights a section's grids run, mm.
const GRID_PAST: f64 = 600.0;

/// The layers of the type of `id`, a wall, floor, roof or ceiling, that its section is drawn in: none for an element that has
/// none, or whose layers have no thickness (as `view3d::layered_indexed` takes them).
fn layer_table(m: &Model, id: Id) -> Option<&[Layer]> {
    let layers = match m.elements.get(id)? {
        Element::Wall(w) => m.type_layers("wall", &w.type_name),
        Element::Floor(f) | Element::Toposolid(f) => m.type_layers("floor", &f.type_name),
        Element::Roof(r) => m.type_layers("roof", &r.type_name),
        Element::Ceiling(c) => m.type_layers("ceiling", &c.type_name),
        _ => return None,
    };
    (layers.iter().map(|l| l.thickness).sum::<f64>() > 0.0).then_some(layers)
}

/// Bounds of external data used by cached level/model extents. Names and floating
/// point bits suffice: no scan points, drawing entities or old models are retained.
struct ExtentSources {
    clouds: Vec<(String, [[u64; 3]; 2])>,
    cads: Vec<(String, Option<[[u64; 2]; 2]>)>,
}

impl ExtentSources {
    fn cloud(cloud: &crate::cloud::Cloud) -> [[u64; 3]; 2] {
        let (lo, hi) = cloud.bounds();
        [lo.map(f64::to_bits), hi.map(f64::to_bits)]
    }

    fn cad(cad: &crate::cad::Cad) -> Option<[[u64; 2]; 2]> {
        cad.bulk().map(|bounds| bounds.map(|p| [p.0.to_bits(), p.1.to_bits()]))
    }

    fn of(m: &Model) -> Self {
        Self {
            clouds: m.clouds.iter().map(|(name, cloud)| (name.clone(), Self::cloud(cloud))).collect(),
            cads: m.cads.iter().map(|(name, cad)| (name.clone(), Self::cad(cad))).collect(),
        }
    }

    fn is_of(&self, m: &Model) -> bool {
        self.clouds.len() == m.clouds.len()
            && self.cads.len() == m.cads.len()
            && self.clouds.iter().zip(&m.clouds).all(|((name, bounds), (current, cloud))| name == current && *bounds == Self::cloud(cloud))
            && self.cads.iter().zip(&m.cads).all(|((name, bounds), (current, cad))| name == current && *bounds == Self::cad(cad))
    }
}

/// Geometry inputs, without holding a model snapshot or old library data.
/// Weak allocation identities also detach on in-place library edits.
struct GeometryKey {
    elements: (u64, u64),
    types: crate::shared::Identity<crate::model::Types>,
    materials: crate::shared::Identity<std::collections::BTreeMap<String, crate::model::Material>>,
    families: crate::shared::Identity<std::collections::BTreeMap<String, crate::family::Family>>,
    language: crate::language::Language,
    extents: ExtentSources,
}

impl GeometryKey {
    fn of(m: &Model) -> Self {
        Self {
            elements: m.elements.state(),
            types: m.types.identity(),
            materials: m.materials.identity(),
            families: m.families.identity(),
            language: m.language,
            extents: ExtentSources::of(m),
        }
    }
    fn is_of(&self, m: &Model) -> bool {
        self.elements == m.elements.state()
            && self.types.is_of(&m.types)
            && self.materials.is_of(&m.materials)
            && self.families.is_of(&m.families)
            && self.language == m.language
            && self.extents.is_of(m)
    }
}

/// Structural counts for opt-in component-extrema preparation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PreparationStats {
    pub deferred_components: usize,
    /// Round runs whose tubes are made only for a view that needs them.
    pub deferred_runs: usize,
    pub resolved_components: usize,
}

/// The element solids a snapshot's [`SectionWork`] made, with the pieces they were made of: for the next snapshot's work to take
/// over what an edit left as it was ([`SectionWork::inherit_solids`]).
#[derive(Default)]
pub struct SolidCarry {
    entries: Vec<(Id, std::sync::Arc<solids::ElementSolids>, Vec<solids::Solid>)>,
}

impl SolidCarry {
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// A snapshot's section/elevation geometry, component extrema or deferred envelopes,
/// and exact model extent. `new` prepares the full oracle; `new_deferred` can resolve
/// supported component extrema lazily when fitting or datum queries need them.
pub struct SectionWork {
    /// Elements and geometry-definition identities; stale work is rebuilt even after a library-only edit.
    of: GeometryKey,
    solids: solids::PreparedSolids,
    ranges: std::collections::HashMap<Id, std::ops::Range<usize>>,
    #[doc(hidden)]
    pub placed: Vec<(Id, Vec<[f64; 3]>)>,
    /// Each element's box (as `placed` lists them, by id).
    #[doc(hidden)]
    pub boxes: Vec<Option<[[f64; 3]; 2]>>,
    extent: std::sync::OnceLock<[P2; 2]>,
    /// Beside `placed`, by place, not by id: a framing query asks of every element, and a hash each would cost more than
    /// the components' points it saves. Empty when nothing is deferred.
    deferred: Vec<Option<std::sync::OnceLock<Vec<[f64; 3]>>>>,
    deferred_components: usize,
    deferred_runs: usize,
    resolved: std::sync::atomic::AtomicUsize,
    /// The element solids a section is cut through, made when first asked for and kept for as long as this work is of its
    /// model (`solids::SolidCache`).
    solid_cache: solids::SolidCache,
}

impl SectionWork {
    pub fn new(m: &Model) -> Self {
        let (solids, placed, boxes) = solids::solids_and_extremes(m);
        let solids = solids::PreparedSolids::Owned(solids);
        // Each element's solids lie together, in the order of the elements.
        let mut ranges: std::collections::HashMap<Id, std::ops::Range<usize>> = std::collections::HashMap::new();
        for (i, s) in solids.iter().enumerate() {
            ranges.entry(s.owner()).and_modify(|r| r.end = i + 1).or_insert(i..i + 1);
        }
        SectionWork {
            of: GeometryKey::of(m),
            solids,
            ranges,
            placed,
            boxes,
            extent: std::sync::OnceLock::new(),
            deferred: Default::default(),
            deferred_components: 0,
            deferred_runs: 0,
            resolved: Default::default(),
            solid_cache: Default::default(),
        }
    }

    /// Cooperative geometry preparation. No partial work is returned.
    pub fn new_cancellable(m: &Model, cancelled: &(dyn Fn() -> bool + Sync)) -> Option<Self> {
        let (solids, placed, boxes) = solids::solids_and_extremes_cancellable(m, cancelled)?;
        Self::assembled_cancellable(m, solids::PreparedSolids::Owned(solids), placed, boxes, cancelled)
    }

    /// Opt-in envelope preparation. Exact extrema are resolved only when a fitting
    /// or datum query needs them; `new` remains the full-computation oracle.
    pub fn new_deferred(m: &Model) -> Self {
        Self::new_deferred_cancellable(m, &|| false).unwrap_or_else(|| Self::new(m))
    }

    /// Cooperative [`Self::new_deferred`]. The lazy queries are cancellable too
    /// ([`section_fit_cancellable`], [`SectionOverlay::new_cancellable`]): a cancelled one
    /// leaves each component's extrema whole or unresolved, and the model's extent unset.
    pub fn new_deferred_cancellable(m: &Model, cancelled: &(dyn Fn() -> bool + Sync)) -> Option<Self> {
        let ((solids, placed, boxes), deferred) = solids::solids_and_extremes_deferred(m, cancelled)?;
        let mut work = Self::assembled_cancellable(m, solids::PreparedSolids::Owned(solids), placed, boxes, cancelled)?;
        for ((id, _), d) in work.placed.iter().zip(&deferred) {
            match m.elements.get(*id) {
                Some(Element::Component(_)) if *d => work.deferred_components += 1,
                _ if *d => work.deferred_runs += 1,
                _ => {}
            }
        }
        if work.deferred_components + work.deferred_runs > 0 {
            work.deferred = deferred.into_iter().map(|d| d.then(std::sync::OnceLock::new)).collect();
        }
        (!cancelled()).then_some(work)
    }

    pub fn preparation_stats(&self) -> PreparationStats {
        PreparationStats {
            deferred_components: self.deferred_components,
            deferred_runs: self.deferred_runs,
            resolved_components: self.resolved.load(std::sync::atomic::Ordering::Relaxed),
        }
    }

    pub(crate) fn from_prepared_cancellable(
        m: &Model,
        (solids, placed, boxes): solids::PreparedMade,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Option<Self> {
        Self::assembled_cancellable(m, solids::PreparedSolids::Cached(solids), placed, boxes, cancelled)
    }

    fn assembled_cancellable(
        m: &Model,
        solids: solids::PreparedSolids,
        placed: Vec<(Id, Vec<[f64; 3]>)>,
        boxes: Vec<Option<[[f64; 3]; 2]>>,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Option<Self> {
        if cancelled() {
            return None;
        }
        let mut ranges: std::collections::HashMap<Id, std::ops::Range<usize>> = std::collections::HashMap::new();
        for (i, s) in solids.iter().enumerate() {
            if i % 256 == 0 && cancelled() {
                return None;
            }
            ranges.entry(s.owner()).and_modify(|r| r.end = i + 1).or_insert(i..i + 1);
        }
        Some(SectionWork {
            of: GeometryKey::of(m),
            solids,
            ranges,
            placed,
            boxes,
            extent: std::sync::OnceLock::new(),
            deferred: Default::default(),
            deferred_components: 0,
            deferred_runs: 0,
            resolved: Default::default(),
            solid_cache: Default::default(),
        })
    }

    /// How many elements' solids it holds, made or taken over from an earlier snapshot's work ([`Self::inherit_solids`]).
    pub fn solids_kept(&self) -> usize {
        self.solid_cache.len()
    }

    /// What this work's solids leave for the next snapshot's work: each element's solids it made, with the pieces of the
    /// element they were made of (to tell, then, which are still what the new model's pieces say).
    pub fn solid_carry(&self) -> SolidCarry {
        let entries = self
            .solid_cache
            .entries()
            .into_iter()
            .map(|(id, es)| {
                let pieces = self.ranges.get(&id).map(|r| self.solids.in_range(r.clone()).cloned().collect()).unwrap_or_default();
                (id, es, pieces)
            })
            .collect();
        SolidCarry { entries }
    }

    /// Takes over from `carry` (of the work of model `before`, which this is of `after`, an edit of it) the solids of every
    /// element the edit left as it was, so that a section after an edit builds only what the edit touched. An element's solids
    /// are what its pieces and its type's layers and materials and families make of it, so they are kept when none of those is
    /// other than before: `after` came by edits of elements only (`Model::changed_since`, which says everything else), the
    /// element is none of those edited nor one of those pointing at or pointed at by one (a door's wall, a level's elements), and
    /// its pieces, as this work made them (a wall mitred where it joins another, cut at its doors, a floor less its shafts),
    /// are the pieces the solids were made of. A component's pieces are not kept in a work (only its extremes), so it is kept
    /// by the first two. Returns how many it took over.
    pub fn inherit_solids(&self, carry: SolidCarry, before: &Model, after: &Model) -> usize {
        use crate::ids::Changed;
        if !self.of.is_of(after) {
            return 0;
        }
        let Changed::Ids(changed) = after.changed_since(before) else { return 0 };
        let (old, new) = (before.lookup(), after.lookup());
        let mut touched: std::collections::BTreeSet<Id> = changed.clone();
        for &id in &changed {
            for (m, lookup) in [(before, &old), (after, &new)] {
                let Some(e) = m.elements.get(id) else { continue };
                if let Some(g) = m.elements.guid(id) {
                    touched.extend(lookup.referrers(&g));
                }
                touched.extend(e.refs().iter().filter_map(|g| after.elements.id(*g)));
            }
        }
        let mut taken = 0;
        for (id, solids, was) in carry.entries {
            if touched.contains(&id) || after.elements.get(id).is_none() {
                continue;
            }
            let now = self.ranges.get(&id).map(|r| self.solids.in_range(r.clone()));
            let same = match now {
                Some(now) => {
                    let now: Vec<&Solid> = now.collect();
                    now.len() == was.len() && now.iter().zip(&was).all(|(a, b)| *a == b)
                }
                None => was.is_empty(),
            };
            if same {
                self.solid_cache.adopt(id, solids);
                taken += 1;
            }
        }
        taken
    }

    /// The box of element `id`: `placed` lists elements as the model does, by id. None tells a caller nothing of where it is.
    #[doc(hidden)]
    pub fn box_of(&self, id: Id) -> Option<&[[f64; 3]; 2]> {
        let at = self.placed.binary_search_by_key(&id, |(id, _)| *id).ok()?;
        self.boxes.get(at)?.as_ref()
    }

    /// The cell of what `placed` holds at `at`, if its points are deferred.
    fn cell(&self, at: usize) -> Option<&std::sync::OnceLock<Vec<[f64; 3]>>> {
        self.deferred.get(at)?.as_ref()
    }

    fn known_points<'s>(&'s self, at: usize, points: &'s Vec<[f64; 3]>) -> Option<&'s Vec<[f64; 3]>> {
        match self.cell(at) {
            Some(cell) => cell.get(),
            None => Some(points),
        }
    }

    fn points<'s, 'm>(
        &'s self,
        m: &'m Model,
        (at, id): (usize, Id),
        points: &'s Vec<[f64; 3]>,
        components: &mut crate::component_geometry::Components<'m>,
    ) -> &'s Vec<[f64; 3]> {
        let Some(cell) = self.cell(at) else { return points };
        cell.get_or_init(|| {
            let points = m.elements.get(id).map_or_else(Vec::new, |e| solids::lazy_points(m, id, e, components));
            self.resolved.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            points
        })
    }

    fn deferred_heights(&self, m: &Model, look: &Look, cancelled: &(dyn Fn() -> bool + Sync)) -> Option<(f64, f64)> {
        let mut out = m.levels().iter().map(|(_, level)| level.elevation).fold((f64::MAX, f64::MIN), |(lo, hi), z| (lo.min(z), hi.max(z)));
        for (i, ((id, _), bounds)) in self.placed.iter().zip(&self.boxes).enumerate() {
            if i % 256 == 0 && cancelled() {
                return None;
            }
            if self.cell(i).is_none()
                && look.shows(*id)
                && let Some([lo, hi]) = bounds
            {
                out = (out.0.min(lo[2]), out.1.max(hi[2]));
            }
        }
        let mut components = crate::component_geometry::Components::new(m);
        for (at, ((id, points), bounds)) in self.placed.iter().zip(&self.boxes).enumerate() {
            if self.cell(at).is_some() && bounds.is_none_or(|[lo, hi]| lo[2] < out.0 || hi[2] > out.1) && look.shows(*id) {
                if cancelled() {
                    return None;
                }
                for p in self.points(m, (at, *id), points, &mut components) {
                    out = (out.0.min(p[2]), out.1.max(p[2]));
                }
            }
        }
        Some(if out.0 <= out.1 { out } else { (0.0, 3000.0) })
    }

    /// Whether every geometry source still belongs to the same immutable definitions.
    fn is_of(&self, m: &Model) -> bool {
        self.of.is_of(m)
    }

    /// The solids `look` shows, but the components'.
    fn shown<'a>(&'a self, look: &'a Look) -> impl Iterator<Item = &'a solids::Solid> + 'a {
        self.solids.iter().filter(|s| look.shows_part(s.owner(), s.part()))
    }

    /// The lowest and highest of each element `look` shows: its box's, which are its points'.
    fn heights<'a>(&'a self, look: &'a Look) -> impl Iterator<Item = (f64, f64)> + 'a {
        self.placed.iter().zip(&self.boxes).filter(|((id, _), _)| look.shows(*id)).filter_map(|(_, b)| b.map(|[lo, hi]| (lo[2], hi[2])))
    }

    /// The least and the most of `along` (a measure linear in plan, as far along a line) over the points of every element
    /// `look` shows: of the elements whose boxes reach past what another surely reaches, their points. Of a box, `along` is
    /// the most at one of its corners, which no point inside it passes, its sums rounded as they are.
    fn along_range(&self, m: &Model, look: &Look, along: impl Fn(P2) -> f64, cancelled: &(dyn Fn() -> bool + Sync)) -> Option<(f64, f64)> {
        #[allow(clippy::type_complexity)]
        let mut shown: Vec<(usize, Id, &Vec<[f64; 3]>, (f64, f64))> = Vec::new();
        for (i, ((id, p), b)) in self.placed.iter().zip(&self.boxes).enumerate() {
            if i % 256 == 0 && cancelled() {
                return None;
            }
            if !look.shows(*id) {
                continue;
            }
            let reach = b.map_or((f64::NEG_INFINITY, f64::INFINITY), |[lo, hi]| {
                let xs = [P2(lo[0], lo[1]), P2(hi[0], lo[1]), P2(hi[0], hi[1]), P2(lo[0], hi[1])].map(&along);
                let (a, z) = xs.iter().fold((f64::MAX, f64::MIN), |(a, z), x| (a.min(*x), z.max(*x)));
                // Not finite numbers: asked of its points.
                if a.is_finite() && z.is_finite() { (a, z) } else { (f64::NEG_INFINITY, f64::INFINITY) }
            });
            shown.push((i, *id, p, reach));
        }
        // What some point surely reaches: each element's first point.
        let first = |at, p| self.known_points(at, p).and_then(|p| p.first()).map(|q| along(P2(q[0], q[1]))).filter(|x| !x.is_nan());
        let (least, most) =
            shown.iter().filter_map(|(at, _, p, _)| first(*at, p)).fold((f64::MAX, f64::MIN), |(a, z), x| (a.min(x), z.max(x)));
        let mut out = (f64::MAX, f64::MIN);
        let mut components = crate::component_geometry::Components::new(m);
        for (at, id, p, (a, z)) in &shown {
            if *a <= least || *z >= most {
                if cancelled() {
                    return None;
                }
                for q in self.points(m, (*at, *id), p, &mut components) {
                    let x = along(P2(q[0], q[1]));
                    out = (out.0.min(x), out.1.max(x));
                }
            }
        }
        Some(out)
    }

    /// [`Model::model_extent`] of `m`, the model it was made of.
    /// Kept only when it is whole: a query cancelled part of the way sets nothing.
    fn extent(&self, m: &Model, cancelled: &(dyn Fn() -> bool + Sync)) -> Option<[P2; 2]> {
        if let Some(extent) = self.extent.get() {
            return Some(*extent);
        }
        // Each box's lowest and highest corners in plan: the least and most of its points either way.
        let extent = if self.deferred.is_empty() {
            m.model_extent_of(self.boxes.iter().flatten().flat_map(|[lo, hi]| [P2(lo[0], lo[1]), P2(hi[0], hi[1])]))
        } else {
            let look = Look::default();
            let (x0, x1) = self.along_range(m, &look, |p| p.0, cancelled)?;
            let (y0, y1) = self.along_range(m, &look, |p| p.1, cancelled)?;
            m.model_extent_of([P2(x0, y0), P2(x1, y1)].into_iter().filter(|_| x0 <= x1 && y0 <= y1))
        };
        // Its twin, which tests hold it to: of every solid's corners.
        if crate::selfcheck::on(crate::selfcheck::Check::ModelExtent) {
            assert_eq!(extent, m.model_extent(), "the model's extent from the components' farthest points");
        }
        Some(*self.extent.get_or_init(|| extent))
    }
}

fn heights(m: &Model, w: &SectionWork, look: &Look, cancelled: &(dyn Fn() -> bool + Sync)) -> Option<(f64, f64)> {
    let of = |solids: &mut dyn Iterator<Item = (f64, f64)>| {
        let zs = m.levels().into_iter().map(|(_, l)| l.elevation).chain(solids.flat_map(|(a, b)| [a, b]));
        let (lo, hi) = zs.fold((f64::MAX, f64::MIN), |(lo, hi), z| (lo.min(z), hi.max(z)));
        if lo <= hi { (lo, hi) } else { (0.0, 3000.0) }
    };
    let found = if w.deferred.is_empty() { of(&mut w.heights(look)) } else { w.deferred_heights(m, look, cancelled)? };
    // Its twin, which tests hold it to: of every solid the look shows.
    if crate::selfcheck::on(crate::selfcheck::Check::ViewHeights) {
        assert_eq!(found, of(&mut solids::solids(m).iter().filter(|s| look.shows(s.owner())).map(|s| s.heights())), "a view's heights");
    }
    Some(found)
}

/// The crop region of view `id` as it shows: a cropped plan's corners; a cropped section's or
/// elevation's line, along it, and its crop's heights. None for a view that isn't cropped, or
/// another element.
pub fn crop_region(m: &Model, id: impl Key) -> Option<[P2; 2]> {
    match m.elements.get(id)? {
        Element::Level(l) => l.crop,
        Element::PlanView(v) => v.crop,
        Element::Section(v) | Element::Elevation(v) => v.crop.map(|[bottom, top]| [P2(0.0, bottom), P2(v.start.dist(v.end), top)]),
        _ => None,
    }
}

/// The heights section or elevation `id` would crop to: all of the model's, as far as its grids
/// reach past them.
#[doc(hidden)]
pub fn section_heights(m: &Model, id: impl Key) -> [f64; 2] {
    let (lo, hi) = heights(m, &SectionWork::new(m), &Look::of(m, id), &|| false).unwrap_or((0.0, 3000.0));
    [lo - GRID_PAST, hi + GRID_PAST]
}

/// How far along its line, from its start, section or elevation `v` shows: cropped, from its start
/// to its end; else as far as anything it shows reaches (what lies beyond its line, its levels and
/// its grids), and its line.
fn span(m: &Model, w: &SectionWork, v: &Section, look: &Look, cancelled: &(dyn Fn() -> bool + Sync)) -> Option<(f64, f64)> {
    let len = v.start.dist(v.end);
    if v.crop.is_some() {
        return Some((0.0, len));
    }
    let u = (v.end - v.start).unit();
    let along = |q: P2| (q - v.start).dot(u);
    let (least, most) = w.along_range(m, look, along, cancelled)?;
    // Nothing shown, nothing found: no reach of its own.
    let solids = [least, most].into_iter().filter(|_| least <= most);
    // Its twin, which tests hold it to: every corner of every solid the look shows, as far along the line.
    if crate::selfcheck::on(crate::selfcheck::Check::ViewReach) {
        let fold = |xs: &mut dyn Iterator<Item = f64>| xs.fold((f64::MAX, f64::MIN), |(lo, hi), x| (lo.min(x), hi.max(x)));
        let every = solids::solids(m);
        let all = fold(&mut every.iter().filter(|s| look.shows(s.owner())).flat_map(|s| s.corners()).map(|p| along(P2(p[0], p[1]))));
        assert_eq!((least, most), all, "how far along its line a view's solids reach");
    }
    let levels = level_spans(m, w, v, look, cancelled)?.into_iter().flat_map(|(_, a, b)| [a, b]);
    let lookup = m.lookup();
    let grids = lookup.grids().filter(|id| look.shows(*id)).filter_map(|id| match m.elements.get(id) {
        Some(Element::Grid(g)) => geom::line_intersection(v.start, v.end, g.start, g.end).map(along),
        _ => None,
    });
    Some(solids.chain(levels).chain(grids).fold((0.0, len), |(lo, hi), x| (lo.min(x), hi.max(x))))
}

/// Where level `level` ends in section or elevation `view`, along its line from its start: its near
/// end and its far one, as far as the view shows. None where it doesn't show it.
pub fn level_ends(m: &Model, level: impl Key, view: impl Key) -> Option<(f64, f64)> {
    let v = m.section(view)?;
    let look = Look::of(m, view);
    let w = SectionWork::new(m);
    let (first, last) = span(m, &w, v, &look, &|| false)?;
    let level = m.elements.id(level)?;
    let (_, a, b) = level_spans(m, &w, v, &look, &|| false)?.into_iter().find(|(id, ..)| *id == level)?;
    let (a, b) = (a.max(first), b.min(last));
    (a < b).then_some((a, b))
}

fn section_level_ends(
    m: &Model,
    work: &SectionWork,
    id: Id,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Option<std::collections::BTreeMap<Id, (f64, f64)>> {
    let Some(v) = m.section(id) else { return Some(Default::default()) };
    let look = Look::of(m, id);
    let (first, last) = span(m, work, v, &look, cancelled)?;
    let spans = level_spans(m, work, v, &look, cancelled)?;
    Some(
        spans
            .into_iter()
            .filter_map(|(level, a, b)| {
                let (a, b) = (a.max(first), b.min(last));
                (a < b).then_some((level, (a, b)))
            })
            .collect(),
    )
}

/// The levels section or elevation `v` sees, each from how far along its line to how far: where
/// its extent lies, past its line (within its depth).
fn level_spans(m: &Model, w: &SectionWork, v: &Section, look: &Look, cancelled: &(dyn Fn() -> bool + Sync)) -> Option<Vec<(Id, f64, f64)>> {
    let u = (v.end - v.start).unit();
    let past = |q: P2| (q - v.start).dot(v.looking());
    let mut spans = Vec::new();
    for (id, l) in m.levels().into_iter().filter(|(id, _)| look.shows(*id)) {
        let [lo, hi] = match l.extent {
            Some(extent) => extent,
            None => w.extent(m, cancelled)?,
        };
        let corners = [lo, P2(hi.0, lo.1), hi, P2(lo.0, hi.1)];
        let (near, far) = corners.iter().fold((f64::MAX, f64::MIN), |(a, b), q| (a.min(past(*q)), b.max(past(*q))));
        if far < -TOL || v.depth.is_some_and(|d| near > d) {
            continue;
        }
        let (a, b) = corners.iter().fold((f64::MAX, f64::MIN), |(a, b), q| (a.min((*q - v.start).dot(u)), b.max((*q - v.start).dot(u))));
        spans.push((id, a, b));
    }
    Some(spans)
}

/// The heights a section or elevation shows: its crop's, else all of the model's.
fn shown_heights(m: &Model, w: &SectionWork, v: &Section, look: &Look, cancelled: &(dyn Fn() -> bool + Sync)) -> Option<(f64, f64)> {
    match v.crop {
        Some([bottom, top]) => Some((bottom, top)),
        None => heights(m, w, look, cancelled),
    }
}

/// The view section or elevation `id` fits into `width` x `height` px: along its line from its
/// start, and up, with room for its levels' names and its grids' bubbles, which are as big as its
/// scale makes them.
pub fn section_fit(m: &Model, id: impl Key, width: u32, height: u32) -> View {
    section_fit_with(m, &SectionWork::new(m), id, width, height)
}

/// Fit a section using work retained with the same immutable model snapshot.
pub fn section_fit_with(m: &Model, work: &SectionWork, id: impl Key, width: u32, height: u32) -> View {
    section_fit_cancellable(m, work, id, width, height, &|| false).unwrap_or_else(|| fit(&[], width, height, m.units.default_scale()))
}

/// [`section_fit_with`] on a worker: None only when cancelled, between components' extrema. What isn't a section still has
/// its empty frame.
pub fn section_fit_cancellable(
    m: &Model,
    work: &SectionWork,
    id: impl Key,
    width: u32,
    height: u32,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Option<View> {
    if cancelled() {
        return None;
    }
    if !work.is_of(m) {
        let fresh = SectionWork::new_cancellable(m, cancelled)?;
        return section_fit_cancellable(m, &fresh, id, width, height, cancelled);
    }
    if m.section(id).is_none() {
        return Some(fit(&[], width, height, m.units.default_scale()));
    }
    let [lo, hi] = section_bare(m, work, id, cancelled)?;
    let (n, names) = (scale_of(m, id), level_names(m));
    Some(fit_by(|scale| [lo, P2(hi.0 + f64::from(annotation_of(n, scale) * names) / scale, hi.1)], width, height, n))
}

/// What section or elevation `id` shows, along its line and up, at `scale` px per mm, its annotation `k` times the size it is
/// laid out at: from its start to its end, past its lowest and highest heights, with room past the end for the widest
/// level name.
pub(crate) fn section_extent(m: &Model, w: &SectionWork, id: impl Key, scale: f64, k: f32) -> Option<[P2; 2]> {
    let [lo, hi] = section_bare(m, w, id, &|| false)?;
    Some([lo, P2(hi.0 + f64::from(k * level_names(m)) / scale, hi.1)])
}

/// Section or elevation `id` along its line, past its lowest and highest heights: all it shows but the names of its levels.
/// Cropped, from its start to its end; else as far as anything it shows reaches.
fn section_bare(m: &Model, w: &SectionWork, id: impl Key, cancelled: &(dyn Fn() -> bool + Sync)) -> Option<[P2; 2]> {
    let v = m.section(id)?;
    let look = Look::of(m, id);
    let ((lo, hi), (first, last)) = (shown_heights(m, w, v, &look, cancelled)?, span(m, w, v, &look, cancelled)?);
    Some([P2(first, lo - GRID_PAST), P2(last, hi + GRID_PAST)])
}

/// The room, px, the widest level name or height takes past the end of a section's line, drawn at the size it is laid out at.
fn level_names(m: &Model) -> f32 {
    m.levels().iter().map(|(_, l)| font::width(&l.name, 10.0).max(font::width(&m.units.length(m.level_shown(l)), 10.0))).fold(0.0, f32::max)
        + 12.0
}

/// The camera, and what it keeps, that show what section or elevation `id` sees through `view`.
pub fn section_camera(m: &Model, id: impl Key, view: View) -> Option<(Camera, Clip)> {
    let v = m.section(id)?;
    let (u, back) = ((v.end - v.start).unit(), v.looking() * -1.0);
    let at = v.start + u * view.cx;
    let cam = Camera {
        azimuth: back.1.atan2(back.0).to_degrees(),
        elevation: 0.0,
        scale: view.scale,
        target: [at.0, at.1, view.cy],
        width: view.width,
        height: view.height,
        lens: None,
        shift: [0.0; 2],
        clip: None,
    };
    let column = |s: f64| f64::from(view.width) / 2.0 + (s - view.cx) * view.scale;
    let row = |z: f64| f64::from(view.height) / 2.0 - (z - view.cy) * view.scale;
    let rows = v.crop.map_or((f64::NEG_INFINITY, f64::INFINITY), |[bottom, top]| (row(top), row(bottom)));
    let columns = match v.crop {
        Some(_) => (column(0.0), column(v.start.dist(v.end))),
        None => (f64::NEG_INFINITY, f64::INFINITY),
    };
    Some((cam, Clip { near: 0.0, far: v.depth, x: columns, y: rows }))
}

/// What section or elevation `id` sees past its line through `view`, in hidden line: the
/// picture its cut, levels and grids ([`section`]) go over.
pub fn section_image(m: &Model, scene: &Scene, id: impl Key, view: View, tints: &[(Id, Rgb)]) -> Option<Image> {
    let (cam, clip) = section_camera(m, id, view)?;
    Some(scene.cut_in(&cam, &clip, tints, &Look::of(m, id)))
}

/// What section or elevation `id` sees past its line through `view`, in hidden line, as [`section_image`] draws it from
/// the whole scene: drawn from a scene of only what can show in it ([`Scene::section`]), the same to the pixel.
pub fn section_picture(m: &Model, id: impl Key, view: View, tints: &[(Id, Rgb)]) -> Option<Image> {
    section_picture_in(m, &SectionWork::new(m), id, view, tints)
}

/// [`section_picture`] and the drawing over it, [`section_over`], through `view`, the picture `pixels` (its view at the
/// screen's pixels): the whole model's work done once for both.
pub fn section_picture_and_over(m: &Model, id: Id, view: View, pixels: View, tints: &[(Id, Rgb)]) -> (Option<Image>, Drawing) {
    section_picture_and_over_with(m, &SectionWork::new(m), id, view, pixels, tints)
}

/// [`section_picture_and_over`] of `work`, which a front end keeps with model `m` (made again here if it is of another).
pub fn section_picture_and_over_with(
    m: &Model,
    work: &SectionWork,
    id: Id,
    view: View,
    pixels: View,
    tints: &[(Id, Rgb)],
) -> (Option<Image>, Drawing) {
    let fresh;
    let w = if work.is_of(m) {
        work
    } else {
        fresh = SectionWork::new(m);
        &fresh
    };
    let picture = section_picture_in(m, w, id, pixels, tints);
    let drawing = section_in(m, w, id, view, annotation(m, id, view), scale_of(m, id), picture.as_ref());
    (picture, drawing)
}

/// A section picture using work retained with the supplied model snapshot.
pub fn section_picture_with(m: &Model, work: &SectionWork, id: Id, view: View, tints: &[(Id, Rgb)]) -> Option<Image> {
    if work.is_of(m) { section_picture_in(m, work, id, view, tints) } else { section_picture(m, id, view, tints) }
}

/// Render on a worker, checking cancellation between geometry/raster chunks.
/// `work` must belong to this exact immutable model snapshot.
pub fn section_picture_cancellable(
    m: &Model,
    work: &SectionWork,
    id: Id,
    view: View,
    tints: &[(Id, Rgb)],
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Option<Image> {
    if cancelled() {
        return None;
    }
    if !work.is_of(m) {
        let fresh = SectionWork::new_cancellable(m, cancelled)?;
        return section_picture_cancellable(m, &fresh, id, view, tints, cancelled);
    }
    let (cam, clip) = section_camera(m, id, view)?;
    let look = Look::of(m, id);
    let scene = Scene::section_cancellable(m, (&work.solids, &work.ranges, &work.placed, &work.boxes), &cam, &clip, &look, cancelled)?;
    let image = scene.picture_cancellable(&cam, Some(&clip), tints, &look, cancelled);
    (!cancelled()).then_some(image)
}

/// [`section_picture`], of `w`'s solids and points.
pub(crate) fn section_picture_in(m: &Model, w: &SectionWork, id: impl Key, view: View, tints: &[(Id, Rgb)]) -> Option<Image> {
    let (cam, clip) = section_camera(m, id, view)?;
    let look = Look::of(m, id);
    let picture = Scene::section(m, (&w.solids, &w.ranges, &w.placed, &w.boxes), &cam, &clip, &look).cut_in(&cam, &clip, tints, &look);
    // Its twin, which tests hold it to: the picture of the whole scene.
    if crate::selfcheck::on(crate::selfcheck::Check::SectionPicture)
        && let Err(e) = picture.same_as(&Scene::new(m).cut_in(&cam, &clip, tints, &look))
    {
        #[allow(clippy::panic)]
        {
            panic!("a section's picture from what can show in it isn't the whole scene's: {e}");
        }
    }
    Some(picture)
}

/// What section or elevation `id` draws over its picture through `view`: where its line cuts
/// the solids, in poché; its levels, named past its end; the grids it crosses; its notes and spot
/// elevations; and its name. Cropped, only what lies between its crop's heights.
pub fn section(m: &Model, id: impl Key, view: View) -> Drawing {
    section_in(m, &SectionWork::new(m), id, view, annotation(m, id, view), scale_of(m, id), None)
}

/// [`section`], over `picture`, which [`section_image`] drew (at `view`'s size or a multiple of it): what its regions keep of
/// the picture's ink comes from there, instead of from a picture drawn again, which costs as much as the picture does.
pub fn section_over(m: &Model, id: impl Key, view: View, picture: &Image) -> Drawing {
    section_in(m, &SectionWork::new(m), id, view, annotation(m, id, view), scale_of(m, id), Some(picture))
}

/// Section or elevation `id` as `section` draws it, its annotation `k` times the size it is laid out at: a sheet's, at
/// paper size. Its pens are the line weights' at the scale `k` and `view` make, a viewport's.
pub fn section_at(m: &Model, id: impl Key, view: View, k: f32) -> Drawing {
    section_in(m, &SectionWork::new(m), id, view, k, f64::from(k) * crate::prim::DENSITY / view.scale, None)
}

/// [`section_at`], over `picture` as [`section_over`] is.
pub fn section_at_over(m: &Model, id: impl Key, view: View, k: f32, picture: &Image) -> Drawing {
    section_at_over_in(m, &SectionWork::new(m), id, view, k, picture)
}

/// [`section_at_over`], of `w`'s solids and points.
pub(crate) fn section_at_over_in(m: &Model, w: &SectionWork, id: impl Key, view: View, k: f32, picture: &Image) -> Drawing {
    section_in(m, w, id, view, k, f64::from(k) * crate::prim::DENSITY / view.scale, Some(picture))
}

/// The model cut and datums for one immutable snapshot and framing. Repainting
/// view annotations/region ink reads this base without constructing or cutting solids.
/// Keep it with the exact model snapshot supplied to `new`.
pub struct SectionOverlay {
    id: Id,
    base: Drawing,
    levels: std::collections::BTreeMap<Id, (f64, f64)>,
}

impl SectionOverlay {
    pub fn new(m: &Model, work: &SectionWork, id: Id, view: View) -> Self {
        if !work.is_of(m) {
            return Self::new(m, &SectionWork::new(m), id, view);
        }
        Self {
            id,
            base: section_base(m, work, id, view, annotation(m, id, view), scale_of(m, id)),
            levels: section_level_ends(m, work, id, &|| false).unwrap_or_default(),
        }
    }

    /// Cached datum endpoints for lightweight grips; never rebuild geometry on hover/selection.
    pub fn levels(&self) -> &std::collections::BTreeMap<Id, (f64, f64)> {
        &self.levels
    }

    pub fn new_cancellable(m: &Model, work: &SectionWork, id: Id, view: View, cancelled: &(dyn Fn() -> bool + Sync)) -> Option<Self> {
        if !work.is_of(m) {
            let fresh = SectionWork::new_cancellable(m, cancelled)?;
            return Self::new_cancellable(m, &fresh, id, view, cancelled);
        }
        let base = section_base_cancellable(m, work, id, view, annotation(m, id, view), scale_of(m, id), cancelled)?;
        if cancelled() {
            return None;
        }
        let levels = section_level_ends(m, work, id, cancelled)?;
        (!cancelled()).then_some(Self { id, base, levels })
    }

    pub fn draw(&self, m: &Model, picture: Option<&Image>) -> Drawing {
        self.draw_cancellable(m, picture, &|| false).unwrap_or_else(|| Drawing::new(self.base.view))
    }

    pub fn draw_cancellable(&self, m: &Model, picture: Option<&Image>, cancelled: &(dyn Fn() -> bool + Sync)) -> Option<Drawing> {
        if cancelled() {
            return None;
        }
        let b = &self.base;
        let mut d = Drawing {
            view: b.view,
            prims: b.prims.clone(),
            owners: b.owners.clone(),
            parts: b.parts.clone(),
            pens: b.pens.clone(),
<<<<<<< HEAD
            halftone: b.halftone.clone(),
            half: false,
||||||| 445c3dcfb
=======
            subs: b.subs.clone(),
>>>>>>> bim-par-upstream-moved-s1b
            regions: regions::Layers::new(b.regions.end(), Some(self.id)),
            notes: b.notes.clone(),
            weights: b.weights,
            owner: None,
            part: b.part,
            sub: None,
            k: b.k,
            paper: b.paper,
            detail: b.detail,
            screen: b.screen,
            pattern_styles: b.pattern_styles.clone(),
            on_top: b.on_top.clone(),
        };
        if let Some(image) = picture {
            behind_model(&mut d, m, image);
            curtain_wall::behind(&mut d, m, image);
            d.picture(m, self.id, image);
        }
        section_finish_cancellable(m, self.id, d, cancelled)
    }
}

/// [`section_at`], its pens the line weights' at 1 : `n`.
fn section_in(m: &Model, work: &SectionWork, id: impl Key, view: View, k: f32, n: f64, picture: Option<&Image>) -> Drawing {
    let mut d = section_base(m, work, id, view, k, n);
    let Some(id) = m.elements.id(id) else { return d };
    if let Some(image) = picture {
        behind_model(&mut d, m, image);
        curtain_wall::behind(&mut d, m, image);
        d.picture(m, id, image);
    }
    section_finish(m, id, d)
}

fn section_base(m: &Model, work: &SectionWork, id: impl Key, view: View, k: f32, n: f64) -> Drawing {
    section_base_cancellable(m, work, id, view, k, n, &|| false).unwrap_or_else(|| Drawing::new(view))
}

fn section_base_cancellable(
    m: &Model,
    work: &SectionWork,
    id: impl Key,
    view: View,
    k: f32,
    n: f64,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Option<Drawing> {
    if cancelled() {
        return None;
    }
    let mut d = Drawing::new(view);
    (d.k, d.paper, d.detail, d.weights) = (k, paper_of(n, view.scale), detail_of(m, id), m.line_weights().at(n));
    let Some(v) = m.section(id) else { return Some(d) };
    let look = Look::of(m, id);
    d.pattern_styles = look.pattern_styles();
    // Its images on the background layer, under all of it; where its picture shows the model they're cleared.
    images(&mut d, m, m.guid(id), crate::raster::DrawLayer::Background, Some(&look));
    let u = (v.end - v.start).unit();
    let (first, last) = span(m, work, v, &look, cancelled)?;
    // Each element's cut pieces, filled as one so where they meet (a roof's slopes at its ridge)
    // leaves no seam.
    d.part(Part::Cut);
<<<<<<< HEAD
    let Cut { layered: layers, loose, dots, .. } = cut_model(m, work, v, &look, (first, last), cancelled)?;
    let mut cuts: std::collections::BTreeMap<Id, Vec<Vec<P2>>> = loose;
    for (id, by_layer) in &layers {
        cuts.entry(*id).or_default().extend(by_layer.iter().flat_map(|(_, rings)| rings.iter().cloned()));
||||||| 445c3dcfb
    // A bar lies inside the concrete it reinforces, so its cuts are dots over that poché, not pieces of it.
    let mut dots: Vec<(Id, Vec<P2>)> = Vec::new();
    // A mass is outlined where the line cuts it, below, not filled.
    // What lies all on one side of the line's upright plane is cut by none of it, whatever it is made of.
    let side = |q: P2| (q - v.start).dot(u.perp());
    let one_side = |id: Id| {
        work.box_of(id).is_some_and(|[lo, hi]| {
            let s = [P2(lo[0], lo[1]), P2(hi[0], lo[1]), P2(hi[0], hi[1]), P2(lo[0], hi[1])].map(side);
            s.iter().all(|x| *x > 1e-3) || s.iter().all(|x| *x < -1e-3)
        })
    };
    // Its twin, which tests hold it to: what is left out cuts nothing.
    #[cfg(test)]
    for s in solids.iter().filter(|s| one_side(s.owner())) {
        if cancelled() {
            return None;
        }
        assert!(s.cuts(v.start + u * first, u, last - first).is_empty(), "{} is cut by a line it lies all on one side of", s.owner());
    }
    for s in solids.iter().filter(|s| !matches!(m.elements.get(s.owner()), Some(Element::Mass(_))) && !one_side(s.owner())) {
        if cancelled() {
            return None;
        }
        let bar = matches!(m.elements.get(s.owner()), Some(Element::Rebar(_)));
        // Cut from where the view begins, then back along the line from its start.
        for ring in s.cuts(v.start + u * first, u, last - first) {
            let ring: Vec<P2> = ring.into_iter().map(|q| P2(q.0 + first, q.1)).collect();
            if bar { dots.push((s.owner(), ring)) } else { cuts.entry(s.owner()).or_default().push(ring) }
        }
    }
    // The round runs not made yet: only those whose boxes the line's plane crosses.
    let mut lazy = crate::component_geometry::Components::new(m);
    for (at, (id, _)) in work.placed.iter().enumerate() {
        if work.cell(at).is_none() || !look.shows(*id) {
            continue;
        }
        let Some(e) = m.elements.get(*id).filter(|e| e.run().is_some()) else { continue };
        if cfg!(not(test)) && one_side(*id) {
            continue;
        }
        if cancelled() {
            return None;
        }
        for s in view3d::lazy_solids(m, *id, e, &mut lazy) {
            let rings = s.cuts(v.start + u * first, u, last - first);
            // Its twin, which tests hold it to: what is left out cuts nothing.
            #[cfg(test)]
            assert!(!one_side(*id) || rings.is_empty(), "{id} is cut by a line it lies all on one side of");
            for ring in rings {
                cuts.entry(*id).or_default().push(ring.into_iter().map(|q| P2(q.0 + first, q.1)).collect());
            }
        }
=======
    // A bar lies inside the concrete it reinforces, so its cuts are dots over that poché, not pieces of it.
    let mut dots: Vec<(Id, Vec<P2>)> = Vec::new();
    // A mass is outlined where the line cuts it, below, not filled.
    // What lies all on one side of the line's upright plane is cut by none of it, whatever it is made of.
    let side = |q: P2| (q - v.start).dot(u.perp());
    let one_side = |id: Id| {
        work.box_of(id).is_some_and(|[lo, hi]| {
            let s = [P2(lo[0], lo[1]), P2(hi[0], lo[1]), P2(hi[0], hi[1]), P2(lo[0], hi[1])].map(side);
            s.iter().all(|x| *x > 1e-3) || s.iter().all(|x| *x < -1e-3)
        })
    };
    // Its twin, which tests hold it to: what is left out cuts nothing.
    #[cfg(test)]
    for s in solids.iter().filter(|s| one_side(s.owner())) {
        if cancelled() {
            return None;
        }
        assert!(s.cuts(v.start + u * first, u, last - first).is_empty(), "{} is cut by a line it lies all on one side of", s.owner());
    }
    // A family's form whose Visibility Settings keep it out of this view's cut isn't cut (F8).
    for s in solids
        .iter()
        .filter(|s| !matches!(m.elements.get(s.owner()), Some(Element::Mass(_))) && !one_side(s.owner()) && look.forms_show(s.vis(), true))
    {
        if cancelled() {
            return None;
        }
        let bar = matches!(m.elements.get(s.owner()), Some(Element::Rebar(_)));
        // Cut from where the view begins, then back along the line from its start.
        for ring in s.cuts(v.start + u * first, u, last - first) {
            let ring: Vec<P2> = ring.into_iter().map(|q| P2(q.0 + first, q.1)).collect();
            if bar { dots.push((s.owner(), ring)) } else { cuts.entry(s.owner()).or_default().push(ring) }
        }
    }
    // The round runs not made yet, and the components a section cuts (the work holds none of theirs): only those whose
    // boxes the line's plane crosses.
    let mut lazy = crate::component_geometry::Components::new(m);
    let cut_component = |e: &Element| match e {
        Element::Component(c) => m.families.get(&c.family).is_some_and(crate::family::Family::cuts_in_views),
        _ => false,
    };
    for (at, (id, _)) in work.placed.iter().enumerate() {
        if !look.shows(*id) {
            continue;
        }
        let Some(e) = m.elements.get(*id).filter(|e| (e.run().is_some() && work.cell(at).is_some()) || cut_component(e)) else {
            continue;
        };
        if cfg!(not(test)) && one_side(*id) {
            continue;
        }
        if cancelled() {
            return None;
        }
        for s in view3d::lazy_solids(m, *id, e, &mut lazy).into_iter().filter(|s| look.forms_show(s.vis(), true)) {
            let rings = s.cuts(v.start + u * first, u, last - first);
            // Its twin, which tests hold it to: what is left out cuts nothing.
            #[cfg(test)]
            assert!(!one_side(*id) || rings.is_empty(), "{id} is cut by a line it lies all on one side of");
            for ring in rings {
                cuts.entry(*id).or_default().push(ring.into_iter().map(|q| P2(q.0 + first, q.1)).collect());
            }
        }
>>>>>>> bim-par-upstream-moved-s1b
    }
    // Poché, then the edge of what is cut over it: joined walls show their union, as in plan, filled
    // as one first so no seam shows where pieces meet.
    d.owner = None;
    let mut unions: Unions = Vec::new();
    for (owner, rings) in &cuts {
        if cancelled() {
            return None;
        }
        let color = (look.cut_fill(*owner, POCHE), look.half(*owner));
        match unions.iter_mut().find(|(c, _)| *c == color) {
            Some((_, all)) => all.extend(rings.iter().cloned()),
            None => unions.push((color, rings.clone())),
        }
    }
    for ((color, half), rings) in unions {
        if cancelled() {
            return None;
        }
        d.halftone_next(half);
        d.fill(&rings, color);
    }
    d.halftone_next(false);
    for (owner, rings) in &cuts {
        if cancelled() {
            return None;
        }
        d.owner = Some(*owner);
        if pattern_style(&d, true).is_some() {
            d.fill(rings, PAPER);
            override_patterns(&mut d, m, rings, true, (P2(0.0, 0.0), 0.0));
        } else {
            d.fill(rings, POCHE);
        }
    }
    let pieces: Vec<(Id, Vec<P2>)> = cuts.iter().flat_map(|(owner, rings)| rings.iter().map(|r| (*owner, r.clone()))).collect();
    for (owner, runs) in cut_edges(&pieces, 1.0 / d.view.scale, &|_, _| true) {
        if cancelled() {
            return None;
        }
        d.owner = Some(owner);
        for run in runs {
            ink_cut(&mut d, &run);
        }
    }
    for (owner, ring) in dots {
        if cancelled() {
            return None;
        }
        d.owner = Some(owner);
        d.fill(std::slice::from_ref(&ring), INK);
        ink_cut(&mut d, &ring);
    }
    // Each layer of a compound wall, floor, roof or ceiling it cuts: its material's cut pattern over the layer's own pieces,
    // and a thin line along each boundary between two (up the wall, along the floor), as long as the layers lie together.
    let lookup = m.lookup();
<<<<<<< HEAD
||||||| 445c3dcfb
    for (wall, w) in section_walls(m, &lookup, v, first, last) {
        if cancelled() {
            return None;
        }
        let layers = m.type_layers("wall", &w.type_name);
        if layers.is_empty() || !look.shows(wall) || d.detail == Detail::Coarse {
            continue;
        }
        d.owner = Some(wall);
        let geometry = walls::layer_geometry(m, wall, None);
        let intervals = if geometry.joined() {
            // At a butt the core and its neighbouring finish can end at different stations.
            // A section can also run lengthwise into the return and cross only its cap.
            (0..layers.len()).map(|k| view3d::crossings(&geometry.band(k), v.start, u)).collect::<Vec<_>>()
        } else {
            let crossings: Vec<Vec<f64>> = geometry
                .lines
                .iter()
                .map(|line| {
                    let mut xs: Vec<f64> = line
                        .windows(2)
                        .filter_map(|seg| {
                            let &[p, q] = seg else { return None };
                            let x = geom::line_intersection(v.start, v.end, p, q).filter(|x| geom::dist_to_segment(*x, p, q) < 1e-6)?;
                            Some((x - v.start).dot(u))
                        })
                        .collect();
                    xs.sort_by(f64::total_cmp);
                    xs.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
                    xs
                })
                .collect();
            crossings
                .windows(2)
                .map(|pair| {
                    let (a, b) = (&pair[0], &pair[1]);
                    if a.len() == b.len() { a.iter().copied().zip(b.iter().copied()).collect() } else { Vec::new() }
                })
                .collect()
        };
        for (layer, spans) in layers.iter().zip(intervals) {
            for (s0, s1) in spans {
                let (s0, s1) = (s0.min(s1).max(first), s0.max(s1).min(last));
                for r in cuts.get(&wall).into_iter().flatten() {
                    let part = geom::clip(&geom::clip(r, |q| q.0 - s0), |q| s1 - q.0);
                    if part.len() >= 3 {
                        let room = (s1 - s0) * d.view.scale;
                        cut_layer(&mut d, m, layer, &part, P2(1.0, 0.0), room);
                    }
                }
            }
        }
        for line in geometry.interfaces() {
            for seg in line.windows(2) {
                let &[p, q] = seg else { continue };
                let Some(x) = geom::line_intersection(v.start, v.end, p, q).filter(|x| geom::dist_to_segment(*x, p, q) < 1e-6) else {
                    continue;
                };
                let along = (x - v.start).dot(u);
                if !(first..=last).contains(&along) {
                    continue;
                }
                let own = work.solids.in_range(work.ranges.get(&wall).cloned().unwrap_or(0..0));
                // A butt interface can lie on the body edge; test either side of that edge.
                let n = (q - p).unit().perp() * 1e-6;
                for s in own.filter(|s| s.owner() == wall && (s.over(x) || geometry.joined() && (s.over(x + n) || s.over(x - n)))) {
                    let (z0, z1) = s.z_at(x);
                    d.part(Part::Pattern);
                    d.line(&[P2(along, z0), P2(along, z1)], Pen::PROJECTION, INK, false);
                    d.part(Part::Cut);
                }
            }
        }
    }
    // Each layer of a compound floor, roof or ceiling it cuts: its material's cut pattern, a thin
    // line between each two, parallel to its faces.
=======
    for (wall, w) in section_walls(m, &lookup, v, first, last) {
        if cancelled() {
            return None;
        }
        let layers = m.type_layers("wall", &w.type_name);
        if layers.is_empty() || !look.shows(wall) || d.detail == Detail::Coarse {
            continue;
        }
        d.owner = Some(wall);
        let geometry = walls::layer_geometry(m, wall, None);
        let intervals = if geometry.joined() {
            // At a butt the core and its neighbouring finish can end at different stations.
            // A section can also run lengthwise into the return and cross only its cap.
            (0..layers.len()).map(|k| view3d::crossings(&geometry.band(k), v.start, u)).collect::<Vec<_>>()
        } else {
            let crossings: Vec<Vec<f64>> = geometry
                .lines
                .iter()
                .map(|line| {
                    let mut xs: Vec<f64> = line
                        .windows(2)
                        .filter_map(|seg| {
                            let &[p, q] = seg else { return None };
                            let x = geom::line_intersection(v.start, v.end, p, q).filter(|x| geom::dist_to_segment(*x, p, q) < 1e-6)?;
                            Some((x - v.start).dot(u))
                        })
                        .collect();
                    xs.sort_by(f64::total_cmp);
                    xs.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
                    xs
                })
                .collect();
            crossings
                .windows(2)
                .map(|pair| {
                    let (a, b) = (&pair[0], &pair[1]);
                    if a.len() == b.len() { a.iter().copied().zip(b.iter().copied()).collect() } else { Vec::new() }
                })
                .collect()
        };
        for (layer, spans) in layers.iter().zip(intervals) {
            for (s0, s1) in spans {
                let (s0, s1) = (s0.min(s1).max(first), s0.max(s1).min(last));
                for r in cuts.get(&wall).into_iter().flatten() {
                    let part = geom::clip(&geom::clip(r, |q| q.0 - s0), |q| s1 - q.0);
                    if part.len() >= 3 {
                        let room = (s1 - s0) * d.view.scale;
                        cut_layer(&mut d, m, layer, &part, P2(1.0, 0.0), room);
                    }
                }
            }
        }
        for line in geometry.interfaces() {
            for seg in line.windows(2) {
                let &[p, q] = seg else { continue };
                let Some(x) = geom::line_intersection(v.start, v.end, p, q).filter(|x| geom::dist_to_segment(*x, p, q) < 1e-6) else {
                    continue;
                };
                let along = (x - v.start).dot(u);
                if !(first..=last).contains(&along) {
                    continue;
                }
                // A butt interface can lie on the body edge; test either side of that edge.
                let n = (q - p).unit().perp() * 1e-6;
                let own: Vec<&view3d::Solid> = work
                    .solids
                    .in_range(work.ranges.get(&wall).cloned().unwrap_or(0..0))
                    .filter(|s| s.owner() == wall && (s.over(x) || geometry.joined() && (s.over(x + n) || s.over(x - n))))
                    .collect();
                // Where a door's or a window's voids cut the wall there, up the wall's cut alone, round their shape.
                let spans: Vec<(f64, f64)> = if own.iter().any(|s| matches!(s, view3d::Solid::Mesh { .. })) {
                    let rings = cuts.get(&wall).into_iter().flatten();
                    rings.flat_map(|r| view3d::crossings(r, P2(along, 0.0), P2(0.0, 1.0))).collect()
                } else {
                    own.iter().map(|s| s.z_at(x)).collect()
                };
                for (z0, z1) in spans {
                    d.part(Part::Pattern);
                    d.line(&[P2(along, z0), P2(along, z1)], Pen::PROJECTION, INK, false);
                    d.part(Part::Cut);
                }
            }
        }
    }
    // Each layer of a compound floor, roof or ceiling it cuts: its material's cut pattern, a thin
    // line between each two, parallel to its faces.
>>>>>>> bim-par-upstream-moved-s1b
    let coarse = d.detail == Detail::Coarse;
    for (&owner, by_layer) in layers.iter().filter(|_| !coarse) {
        if cancelled() {
            return None;
        }
        let Some(table) = layer_table(m, owner) else { continue };
        let wall = matches!(m.elements.get(owner), Some(Element::Wall(_)));
        d.owner = Some(owner);
<<<<<<< HEAD
        for (k, rings) in by_layer {
            let Some(layer) = table.get(usize::from(*k)) else { continue };
            for ring in rings {
                // Its courses level in a wall; along the slope in a floor, roof or ceiling.
                let course = if wall { P2(1.0, 0.0) } else { section_cut::course_of(ring) };
                let room = section_cut::width_of(ring) * d.view.scale;
                cut_layer(&mut d, m, layer, ring, course, room);
||||||| 445c3dcfb
        for r in rings {
            let &[a0, b0, b1, a1] = r.as_slice() else { continue };
            // Where each layer starts down from the top at each end.
            let down = |top: P2, bottom: P2| {
                let depth = top.1 - bottom.1;
                crate::model::Variable::bounds(variable, layers, depth)
                    .into_iter()
                    .map(|x| if depth.abs() > 1e-9 { top + (bottom - top) * (x / depth) } else { top })
                    .collect::<Vec<P2>>()
            };
            let (at_a, at_b) = (down(a1, a0), down(b1, b0));
            for (k, layer) in layers.iter().enumerate() {
                let (Some(&p), Some(&q), Some(&p2), Some(&q2)) = (at_a.get(k), at_b.get(k), at_a.get(k + 1), at_b.get(k + 1)) else {
                    continue;
                };
                let room = (p.1 - p2.1).abs().min((q.1 - q2.1).abs()) * d.view.scale;
                cut_layer(&mut d, m, layer, &[p2, q2, q, p], (q - p).unit(), room);
                if k > 0 {
                    d.part(Part::Pattern);
                    d.line(&[p, q], Pen::PROJECTION, INK, false);
                    d.part(Part::Cut);
                }
=======
        for r in rings {
            let Some([a0, b0, b1, a1]) = quad(r) else { continue };
            // Where each layer starts down from the top at each end.
            let down = |top: P2, bottom: P2| {
                let depth = top.1 - bottom.1;
                crate::model::Variable::bounds(variable, layers, depth)
                    .into_iter()
                    .map(|x| if depth.abs() > 1e-9 { top + (bottom - top) * (x / depth) } else { top })
                    .collect::<Vec<P2>>()
            };
            let (at_a, at_b) = (down(a1, a0), down(b1, b0));
            for (k, layer) in layers.iter().enumerate() {
                let (Some(&p), Some(&q), Some(&p2), Some(&q2)) = (at_a.get(k), at_b.get(k), at_a.get(k + 1), at_b.get(k + 1)) else {
                    continue;
                };
                let room = (p.1 - p2.1).abs().min((q.1 - q2.1).abs()) * d.view.scale;
                cut_layer(&mut d, m, layer, &[p2, q2, q, p], (q - p).unit(), room);
                if k > 0 {
                    d.part(Part::Pattern);
                    d.line(&[p, q], Pen::PROJECTION, INK, false);
                    d.part(Part::Cut);
                }
>>>>>>> bim-par-upstream-moved-s1b
            }
        }
        d.part(Part::Pattern);
        for run in section_cut::interfaces(by_layer) {
            d.line(&run, Pen::PROJECTION, INK, false);
        }
        d.part(Part::Cut);
    }
    // Where two walls join, the line between their layers of different materials (a section along the return of a corner shows the
    // line between the two cores when they differ; where they are of one material the walls show as one), as thin as the lines
    // between the layers of one wall.
    if !coarse {
        let mut rings: Vec<section_cut::JoinRing> = Vec::new();
        for (&owner, by_layer) in &layers {
            if !matches!(m.elements.get(owner), Some(Element::Wall(_))) {
                continue;
            }
            let Some(table) = layer_table(m, owner) else { continue };
            for (k, rs) in by_layer {
                let Some(layer) = table.get(usize::from(*k)) else { continue };
                rings.extend(rs.iter().map(|r| (owner, layer.material.as_str(), r.as_slice())));
            }
        }
        d.part(Part::Pattern);
        for (owner, run) in section_cut::joins(&rings) {
            if cancelled() {
                return None;
            }
            d.owner = Some(owner);
            d.line(&run, Pen::PROJECTION, INK, false);
        }
        d.part(Part::Cut);
    }
    for (mid, e) in lookup.rare("mass").filter(|id| look.shows(*id)).filter_map(|id| Some((id, m.elements.get(id)?))) {
        if cancelled() {
            return None;
        }
        let Element::Mass(ms) = e else { continue };
        let (z0, z1) = m.span(ms.level, ms.base_offset, ms.top_level, ms.height);
        d.owner = Some(mid);
        // Lofted, where the line cuts its skin.
        if ms.lofted() {
            for line in
                massing::section_lines(&massing::tris(&ms.footprint(), &ms.top_ring(), (z0, z1)), v.start + u * first, u, last - first)
            {
                let line: Vec<P2> = line.into_iter().map(|q| P2(q.0 + first, q.1)).collect();
                d.dashed(&line, BY_CATEGORY, MASS, false);
            }
            continue;
        }
        for (s0, s1) in solids::crossings(&ms.boundary, v.start, u) {
            let (a, b) = (s0.max(first), s1.min(last));
            if b - a > 1e-6 {
                d.dashed(&[P2(a, z0), P2(b, z0), P2(b, z1), P2(a, z1)], BY_CATEGORY, MASS, true);
            }
        }
    }
    d.owner = None;
    d.part(Part::Projection);
    let (lo, hi) = shown_heights(m, work, v, &look, cancelled)?;
    if v.crop.is_some() {
        let (a, b) = (d.view.px(P2(first, hi)), d.view.px(P2(last, lo)));
        d.crop(a, b, |_| false);
    }
    d.model_under_regions(m.elements.id(id));
    // Each level over as much of its extent as the view sees, named past its end.
    for (level, from, to) in level_spans(m, work, v, &look, cancelled)? {
        if cancelled() {
            return None;
        }
        let (from, to) = (from.max(first), to.min(last));
        let Some(l) = m.level(level).filter(|l| from < to && ((lo..=hi).contains(&l.elevation) || v.crop.is_none())) else { continue };
        d.owner = Some(level);
        let (a, b) = (d.view.px(P2(from, l.elevation)), d.view.px(P2(to, l.elevation)));
        let dash = d.note_dash(&[12.0, 4.0]);
        d.stroke(vec![a, b], Pen::PROJECTION, INK, dash, false);
        for (text, dy) in [(l.name.clone(), -8.0), (m.units.length(m.level_shown(l)), 8.0)] {
            let h = d.px(10.0);
            d.text(&text, (b.0 + d.px(8.0) + font::width(&text, h) / 2.0, b.1 + d.px(dy)), h, INK);
        }
    }
    // Grids running into what it sees: across its line, reaching past it (within its depth).
    let past = |q: P2| (q - v.start).dot(v.looking());
    for (grid_id, e) in lookup.grids().filter(|id| look.shows(*id)).filter_map(|id| Some((id, m.elements.get(id)?))) {
        if cancelled() {
            return None;
        }
        if let Element::Grid(g) = e
            && let Some(x) = geom::line_intersection(v.start, v.end, g.start, g.end)
            && past(g.start).max(past(g.end)) >= -TOL
            && v.depth.is_none_or(|far| past(g.start).min(past(g.end)) <= far)
            && (first..=last).contains(&(x - v.start).dot(u))
        {
            let along = (x - v.start).dot(u);
            d.owner = Some(grid_id);
            grid(&mut d, P2(along, lo - GRID_PAST), P2(along, hi + GRID_PAST), &g.name);
        }
    }
    // Reference planes square to it (Revit's rule: their normal across the way it looks), their trace dashed green over
    // the whole frame and named at its end; one it looks straight at, or askew, has none.
    let look3 = v.looking();
    let mut lettered = Lettered::default();
    let (corner_a, corner_b) = (d.view.mm((0.0, 0.0)), d.view.mm((d.view.width as f32, d.view.height as f32)));
    let (lo_v, hi_v) =
        (P2(corner_a.0.min(corner_b.0), corner_a.1.min(corner_b.1)), P2(corner_a.0.max(corner_b.0), corner_a.1.max(corner_b.1)));
    for plane_id in m.rare("refplane") {
        if cancelled() {
            return None;
        }
        let Some(Element::RefPlane(rp)) = m.elements.get(plane_id).filter(|_| look.shows(plane_id)) else { continue };
        let n = rp.frame().z;
        if (n[0] * look3.0 + n[1] * look3.1).abs() > 1e-6 {
            continue;
        }
        // n·p = n·start over the view's (along, up): a·s + b·z = c.
        let (a, b) = (n[0] * u.0 + n[1] * u.1, n[2]);
        let c = n[0] * (rp.start[0] - v.start.0) + n[1] * (rp.start[1] - v.start.1) + n[2] * rp.start[2];
        let k = a * a + b * b;
        if k < 1e-12 {
            continue;
        }
        let foot = P2(a * c / k, b * c / k);
        let along = P2(-b, a) * (1.0 / k.sqrt());
        let far = 1e7;
        if let Some((p, q)) = clip(foot - along * far, foot + along * far, lo_v, hi_v) {
            // Drawn from its lower or left end, so the name sits at the top or the right.
            let (p, q) = if (q.1 - p.1).abs() > (q.0 - p.0).abs() {
                if q.1 < p.1 { (q, p) } else { (p, q) }
            } else if q.0 < p.0 {
                (q, p)
            } else {
                (p, q)
            };
            d.owner = Some(plane_id);
            let (pa, pb) = (d.view.px(p), d.view.px(q));
            d.stroke(vec![pa, pb], Pen::FINE, REFERENCE_PLANE, Some(vec![10.0, 5.0]), false);
            lettered.traces.push((plane_id, pa, pb));
        }
    }
    // Their names once every trace is known, in the order they were drawn: each inside the frame, by the end it reaches
    // (the trace runs to the frame's edge); crowded there, by the other end, inside the frame too, or beside the trace.
    for (plane_id, pa, pb) in lettered.traces.clone() {
        let Some(Element::RefPlane(rp)) = m.elements.get(plane_id) else { continue };
        d.owner = Some(plane_id);
        let len = (pb.0 - pa.0).hypot(pb.1 - pa.1).max(1e-3);
        let dir = ((pb.0 - pa.0) / len, (pb.1 - pa.1) / len);
        let h = d.px(10.0);
        let room = ((font::width(&rp.name, h) + d.px(16.0)) * dir.0.abs() + (h + d.px(16.0)) * dir.1.abs()).min(len / 2.0);
        let short = (pb.0 - dir.0 * room, pb.1 - dir.1 * room);
        let short_a = (pa.0 + dir.0 * room, pa.1 + dir.1 * room);
        plane_name_px(&mut d, [(pa, short), (pb, short_a)], &rp.name, &mut lettered);
    }
    d.owner = None;
    cut_traces(&mut d, &lettered);
    if cancelled() {
        return None;
    }
    // The curtain walls it looks at: their extents and hand-made grid lines, for the cursor.
    curtain_wall::in_section(&mut d, m, v, &look, (first, last));
    Some(d)
}

<<<<<<< HEAD
/// What a section cuts, ring by ring: `(element, layer, ring)`.
#[doc(hidden)]
pub type CutRings = Vec<(Id, Option<u16>, Vec<P2>)>;
pub use section_cut::Region;
/// What a section cuts as regions: `(element, layer, region)`, in the section's own plane. A closed layer solid's cut is a region
/// for each outline with the holes in it, the real outline of the cut (a window along a wall is a hole in it), where
/// [`CutRings`] holds the simple rings the raster fill is made of.
pub type CutRegions = Vec<(Id, u16, Region)>;

/// What section or elevation `id` cuts, for the tests to read: each ring (counter-clockwise, simple) of each element, as `(element,
/// layer, ring)`, in the section's own plane (x along its line from its start, y up, mm); `layer` is that of the element's type for
/// a closed solid, none for what is cut as an open piece, a round run or a bar. None for an id that is no section or elevation.
#[doc(hidden)]
pub fn section_cut_rings(m: &Model, id: impl Key) -> Option<CutRings> {
    let v = m.section(id)?;
    let look = Look::of(m, id);
    let work = SectionWork::new(m);
    section_cut_rings_in(m, &work, v, &look)
}

/// [`section_cut_rings`] of `w`'s solids, which keep what they cut for the next section.
#[doc(hidden)]
pub fn section_cut_rings_with(m: &Model, w: &SectionWork, id: impl Key) -> Option<CutRings> {
    let v = m.section(id)?;
    let look = Look::of(m, id);
    section_cut_rings_in(m, w, v, &look)
}

/// What section `id` cuts as regions, an outline and the holes in it each ([`CutRegions`]): the closed layer solids' cut only (an
/// open piece, a round run and a bar have no regions), in the order of their elements and layers.
#[doc(hidden)]
pub fn section_cut_regions(m: &Model, id: impl Key) -> Option<CutRegions> {
    section_cut_regions_with(m, &SectionWork::new(m), id)
}

/// [`section_cut_regions`] of `w`'s solids, which keep what they cut for the next section.
#[doc(hidden)]
pub fn section_cut_regions_with(m: &Model, w: &SectionWork, id: impl Key) -> Option<CutRegions> {
    let v = m.section(id)?;
    let look = Look::of(m, id);
    let span = span(m, w, v, &look, &|| false)?;
    let cut = cut_model(m, w, v, &look, span, &|| false)?;
    Some(
        cut.regions
            .into_iter()
            .flat_map(|(id, by_layer)| by_layer.into_iter().flat_map(move |(k, rs)| rs.into_iter().map(move |r| (id, k, r))))
            .collect(),
    )
}

fn section_cut_rings_in(m: &Model, w: &SectionWork, v: &Section, look: &Look) -> Option<CutRings> {
    let span = span(m, w, v, look, &|| false)?;
    let Cut { layered, loose, dots, .. } = cut_model(m, w, v, look, span, &|| false)?;
    let mut out: CutRings = Vec::new();
    for (id, by_layer) in layered {
        out.extend(by_layer.into_iter().flat_map(|(k, rings)| rings.into_iter().map(move |r| (id, Some(k), r))));
    }
    out.extend(loose.into_iter().flat_map(|(id, rings)| rings.into_iter().map(move |r| (id, None, r))));
    out.extend(dots.into_iter().map(|(id, r)| (id, None, r)));
    out.sort_by_key(|(id, k, _)| (*id, *k));
    Some(out)
}

/// What a section's line cuts of the model.
#[derive(Default)]
struct Cut {
    /// Each element's closed layer solids' rings, by layer.
    layered: std::collections::BTreeMap<Id, section_cut::LayerRings>,
    /// The rings of what is cut in no layer: an open piece, a round run made as the cut asks.
    loose: std::collections::BTreeMap<Id, Vec<Vec<P2>>>,
    /// A bar's cuts: dots over the concrete it lies in.
    dots: Vec<(Id, Vec<P2>)>,
    /// The same cuts as `layered` as regions (an outline and its holes), by element and layer.
    regions: std::collections::BTreeMap<Id, section_cut::LayerRegions>,
}

/// What the vertical plane of section `v` cuts of every element `look` shows, from `first` to `last` along its line (as
/// `span` finds them), in the section's own plane: x along its line from its start, y up, mm. None, cancelled.
fn cut_model(
    m: &Model,
    work: &SectionWork,
    v: &Section,
    look: &Look,
    (first, last): (f64, f64),
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Option<Cut> {
    let u = (v.end - v.start).unit();
    let mut out = Cut::default();
    // What lies all on one side of the line's upright plane is cut by none of it, whatever it is made of.
    let side = |q: P2| (q - v.start).dot(u.perp());
    let one_side = |id: Id| {
        work.box_of(id).is_some_and(|[lo, hi]| {
            let s = [P2(lo[0], lo[1]), P2(hi[0], lo[1]), P2(hi[0], hi[1]), P2(lo[0], hi[1])].map(side);
            s.iter().all(|x| *x > 1e-3) || s.iter().all(|x| *x < -1e-3)
        })
    };
    // Its twin, which tests hold it to: what is left out cuts nothing.
    if crate::selfcheck::on(crate::selfcheck::Check::OneSide) {
        for s in work.shown(look).filter(|s| one_side(s.owner())) {
            if cancelled() {
                return None;
            }
            assert!(s.cuts(v.start + u * first, u, last - first).is_empty(), "{} is cut by a line it lies all on one side of", s.owner());
        }
    }
    // Every element the line's plane may cross, cut from its solids: one closed solid to each layer, so the doors, windows and
    // components are cut as well as the walls; what is not a solid (a pipe's tube, a family's open form) is cut as it was.
    // Cut from where the view begins, then back along the line from its start.
    let origin = (v.start + u * first, u);
    if let Some(frame) = crate::solid::Frame::vertical(origin.0, u) {
        for (at, (id, _)) in work.placed.iter().enumerate() {
            let Some(e) = m.elements.get(*id) else { continue };
            // A round run whose tubes are not made yet (a deferred preparation) is cut from its solids as the full preparation's
            // is: they are made here, for just the runs whose boxes the line's plane crosses.
            let lazy = e.run().is_some() && work.cell(at).is_some();
            // A mass is outlined where the line cuts it, not filled. What Revit does not cut (a sofa, a light fitting, a pipe
            // fitting, a basin) stays in the picture beyond the line.
            if !look.shows(*id) || matches!(e, Element::Mass(_)) || !crate::graphics::cuttable(m, e) {
                continue;
            }
            // Its twin, which tests hold it to: what is left out cuts nothing, so a lazy run is made and cut all the same.
            let twin = lazy && crate::selfcheck::on(crate::selfcheck::Check::OneSideLazy);
            let aside = one_side(*id);
            if aside && !twin {
                continue;
            }
            if cancelled() {
                return None;
            }
            // Only the forms of a family the section draws are cut (its detail level, the way it looks at the family).
            let cut =
                section_cut::cut_element(&work.solid_cache.get(m, *id), &frame, origin, last - first, first, &|vis| look.draws_vis(vis));
            if aside {
                assert!(cut.is_empty(), "{id} is cut by a line it lies all on one side of");
                continue;
            }
            if cut.is_empty() {
                continue;
            }
            // A bar lies inside the concrete it reinforces, so its cuts are dots over that poché, not pieces of it.
            if matches!(e, Element::Rebar(_)) {
                out.dots.extend(cut.rings().map(|r| (*id, r.clone())));
                continue;
            }
            if !cut.open.is_empty() {
                out.loose.entry(*id).or_default().extend(cut.open);
            }
            if !cut.layers.is_empty() {
                out.layered.insert(*id, cut.layers);
                out.regions.insert(*id, cut.regions);
            }
        }
    }
    Some(out)
}

||||||| 445c3dcfb
=======
/// A reference plane's name, lettered beyond its end `b` (from `a`), in model points; by its other end, or beside its line,
/// where a name lettered before is in the way ([`plane_name_px`]).
fn plane_name(d: &mut Drawing, a: P2, b: P2, name: &str, lettered: &mut Lettered) {
    let (pa, pb) = (d.view.px(a), d.view.px(b));
    plane_name_px(d, [(pa, pb), (pb, pa)], name, lettered);
}

/// A family's reference lines over a drawing of one of its views (F4), each from one end to the other in the view's
/// millimetres: solid, in the reference planes' green and the thinnest pen, thinner than a plane's dashed trace, as Revit
/// draws them. One seen end on (shorter than a pixel) has nothing to draw. They are owned by nothing: not picked.
pub(crate) fn reference_lines(d: &mut Drawing, lines: &[(P2, P2)]) {
    d.own(None);
    d.part(Part::Projection);
    for &(a, b) in lines {
        let (pa, pb) = (d.view.px(a), d.view.px(b));
        if (pb.0 - pa.0).hypot(pb.1 - pa.1) >= 1.0 {
            d.stroke(vec![pa, pb], Pen::HAIRLINE, REFERENCE_PLANE, None, false);
        }
    }
}

/// What a drawing's reference-plane names are placed among: the boxes the names lettered so far take up, in pixels
/// (`[left, top, right, bottom]`), and every plane's trace it draws, each with its plane, in pixels.
#[derive(Default)]
struct Lettered {
    boxes: Vec<[f32; 4]>,
    traces: Vec<Trace>,
}

/// A reference plane's trace in a drawing: the plane, and its ends in pixels.
type Trace = (Id, (f32, f32), (f32, f32));

/// How many steps along its trace a crowded reference plane's name is tried at, beside it, by each end and on each side.
const NAME_STEPS: usize = 3;

/// A reference plane's name, in the planes' green, lettered just beyond the end of its trace (pixels): `ends[0]` the end it
/// goes by alone, `ends[1]` the other, each as (from, to), lettered beyond `to`. Where it would overlap a name `lettered`
/// before, as two planes close together would have them, it goes beyond the other end; crowded there too, it goes beside
/// its trace, its box a hair off the line just inside an end: by the first end, on one side then the other, then by the
/// other end, then a name's extent and a gap further in, [`NAME_STEPS`] times. The first place clear of the other names and
/// of the other planes' traces inside the picture is taken (else the first clear of the names inside it, else the first
/// clear of them; else where it goes alone). Where a trace runs on under a name (its own beyond its end, in an elevation
/// whose traces reach the frame), [`cut_traces`] stops it short of the name. So a name always touches its own plane's line, never stands
/// where it could be read as another's, and a plane alone is named as it always was.
fn plane_name_px(d: &mut Drawing, ends: [((f32, f32), (f32, f32)); 2], name: &str, lettered: &mut Lettered) {
    if name.is_empty() {
        return;
    }
    let h = d.px(10.0);
    let w = font::width(name, h);
    let (gap, hair) = (d.px(6.0), d.px(2.0));
    let axes = |e: usize| {
        let (a, b) = ends[e];
        let len = (b.0 - a.0).hypot(b.1 - a.1).max(1e-3);
        (b, ((b.0 - a.0) / len, (b.1 - a.1) / len))
    };
    let boxed = |at: (f32, f32)| (at, [at.0 - w / 2.0, at.1 - h / 2.0, at.0 + w / 2.0, at.1 + h / 2.0]);
    // Beyond each end, along the trace: for an upright trace, its half height is enough.
    let beyond = |e: usize| {
        let (b, dir) = axes(e);
        let reach = (w / 2.0 + gap) * dir.0.abs() + (h / 2.0 + gap) * dir.1.abs();
        boxed((b.0 + dir.0 * reach, b.1 + dir.1 * reach))
    };
    // Beside the trace by end `e`, on `side` (1 or -1), `n` steps in from it.
    let beside = |e: usize, side: f32, n: usize| {
        let (b, dir) = axes(e);
        let across = (-dir.1 * side, dir.0 * side);
        let along = (w / 2.0) * dir.0.abs() + (h / 2.0) * dir.1.abs();
        let off = (w / 2.0) * across.0.abs() + (h / 2.0) * across.1.abs() + hair;
        let back = along + (2.0 * along + gap) * n as f32;
        boxed((b.0 - dir.0 * back + across.0 * off, b.1 - dir.1 * back + across.1 * off))
    };
    let mut places = vec![beyond(0), beyond(1)];
    for n in 0..NAME_STEPS {
        for e in 0..2 {
            places.extend([beside(e, 1.0, n), beside(e, -1.0, n)]);
        }
    }
    let clear = |r: &[f32; 4]| lettered.boxes.iter().all(|o| r[2] <= o[0] || o[2] <= r[0] || r[3] <= o[1] || o[3] <= r[1]);
    // Moved, a name also keeps off every other plane's trace, so it can't be read as that one's.
    let own = d.owner;
    let apart =
        |r: &[f32; 4]| clear(r) && !lettered.traces.iter().any(|(id, a, b)| Some(*id) != own && clips(*a, *b, (r[0], r[1]), (r[2], r[3])));
    let (width, height) = (d.view.width as f32, d.view.height as f32);
    let inside = |r: &[f32; 4]| r[0] >= 0.0 && r[1] >= 0.0 && r[2] <= width && r[3] <= height;
    let (at, r) = if clear(&places[0].1) {
        places[0]
    } else {
        places
            .iter()
            .find(|(_, r)| apart(r) && inside(r))
            .or_else(|| places.iter().find(|(_, r)| clear(r) && inside(r)))
            .or_else(|| places.iter().find(|(_, r)| clear(r)))
            .copied()
            .unwrap_or(places[0])
    };
    lettered.boxes.push(r);
    d.text(name, at, h, REFERENCE_PLANE);
}

/// Every reference plane's trace of `d` cut where a name `lettered` lies on it, a gap round the name: a trace stops short of
/// its own name, as Revit's runs up to it, and passes under no other plane's.
fn cut_traces(d: &mut Drawing, lettered: &Lettered) {
    if lettered.boxes.is_empty() {
        return;
    }
    // A gap round the name, however small the view letters it.
    let gap = d.px(3.0).max(4.0);
    let boxes: Vec<[f32; 4]> = lettered.boxes.iter().map(|r| [r[0] - gap, r[1] - gap, r[2] + gap, r[3] + gap]).collect();
    for i in 0..d.prims.len() {
        let Prim::Line { pts, dash: Some(_), color, .. } = &d.prims[i] else { continue };
        if *color != REFERENCE_PLANE || pts.len() != 2 || d.parts.get(i) == Some(&Part::Text) {
            continue;
        }
        let (a, b) = (pts[0], pts[1]);
        // The parts of the line, 0 to 1 along it, inside each box.
        let mut out: Vec<(f32, f32)> = Vec::new();
        for r in &boxes {
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let (mut t0, mut t1) = (0.0f32, 1.0f32);
            let mut hit = true;
            for (p, q) in [(-dx, a.0 - r[0]), (dx, r[2] - a.0), (-dy, a.1 - r[1]), (dy, r[3] - a.1)] {
                if p == 0.0 {
                    if q < 0.0 {
                        hit = false;
                    }
                } else if p < 0.0 {
                    t0 = t0.max(q / p);
                } else {
                    t1 = t1.min(q / p);
                }
            }
            if hit && t0 < t1 {
                out.push((t0, t1));
            }
        }
        if out.is_empty() {
            continue;
        }
        out.sort_by(|x, y| x.0.total_cmp(&y.0));
        let mut keep: Vec<(f32, f32)> = Vec::new();
        let mut from = 0.0f32;
        for (t0, t1) in out {
            if t0 > from {
                keep.push((from, t0));
            }
            from = from.max(t1);
        }
        if from < 1.0 {
            keep.push((from, 1.0));
        }
        let at = |t: f32| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
        // A stub left between a name and the frame's edge goes too: the trace ends at its name.
        let least = d.px(16.0).max(12.0);
        let mut pieces =
            keep.into_iter().filter(|(t0, t1)| (t1 - t0) * (b.0 - a.0).hypot(b.1 - a.1) > least).map(|(t0, t1)| vec![at(t0), at(t1)]);
        let Some(first) = pieces.next() else { continue };
        let rest: Vec<Vec<(f32, f32)>> = pieces.collect();
        let template = d.prims[i].clone();
        if let Prim::Line { pts, .. } = &mut d.prims[i] {
            *pts = first;
        }
        let (owner, part, pen, sub) = (d.owners[i], d.parts[i], d.pens.get(i).copied().flatten(), d.subs.get(i).copied().flatten());
        for piece in rest {
            let Prim::Line { width, color, dash, closed, .. } = template.clone() else { continue };
            d.subs.resize(d.prims.len(), None);
            d.subs.push(sub);
            d.prims.push(Prim::Line { pts: piece, width, color, dash, closed });
            d.owners.push(owner);
            d.parts.push(part);
            d.pens.push(pen);
        }
    }
}

>>>>>>> bim-par-upstream-moved-s1b
fn section_finish(m: &Model, id: Id, d: Drawing) -> Drawing {
    let view = d.view;
    section_finish_cancellable(m, id, d, &|| false).unwrap_or_else(|| Drawing::new(view))
}

fn section_finish_cancellable(m: &Model, id: Id, mut d: Drawing, cancelled: &(dyn Fn() -> bool + Sync)) -> Option<Drawing> {
    if cancelled() {
        return None;
    }
    let Some(v) = m.section(id) else { return Some(d) };
    let (lookup, look, view) = (m.lookup(), Look::of(m, id), d.view);
    // Its images on the foreground layer, over the model.
    images(&mut d, m, m.guid(id), crate::raster::DrawLayer::Foreground, Some(&look));
    // What is drawn in it, from what points at it: its regions, notes, details and spot elevations.
    let own: Vec<(Id, &Element)> =
        lookup.referrers(&m.guid(id)).filter(|id| look.shows(*id)).filter_map(|id| Some((id, m.elements.get(id)?))).collect();
    // Filled regions over the model, under the annotation.
    for &(nid, e) in &own {
        if cancelled() {
            return None;
        }
        if let Element::FilledRegion(r) = e
            && m.same(r.view, id)
        {
            d.owner = Some(nid);
            filled_region(&mut d, m, r);
        }
    }
    for &(nid, e) in &own {
        if cancelled() {
            return None;
        }
        d.owner = Some(nid);
        match e {
            Element::Text(n) if m.same(n.view, id) => note(&mut d, m, n),
            Element::DetailLine(l) if m.same(l.view, id) => detail_line(&mut d, m, l),
            Element::DetailGroup(g) if m.same(g.view, id) => detail_group(&mut d, m, g),
            Element::RepeatingDetail(r) if m.same(r.view, id) => r.groups().iter().for_each(|g| detail_group(&mut d, m, g)),
            // A spot slope reads a plan's floor or roof; a section has none to show.
            Element::Spot(sp) if m.same(sp.view, id) && !sp.slope => {
                let z = m.spot_value(sp).unwrap_or(sp.at.1);
                spot_mark(&mut d, view.px(P2(sp.at.0, z)), Some(z), m.units);
            }
            _ => {}
        }
    }
<<<<<<< HEAD
    elevation_symbols(&mut d, m, v, &look, cancelled)?;
||||||| 445c3dcfb
=======
    // Site's three points, where the view's graphics show them: along the line from its start, and up.
    let graphics = crate::graphics::graphics_of(m, id).map_or_else(Default::default, |g| g.resolved(m).into_owned());
    let u = (v.end - v.start).unit();
    origin_marks(&mut d, m, |c| !graphics.hides(c), |q: [f64; 3]| Some(P2((P2(q[0], q[1]) - v.start).dot(u), q[2])));
>>>>>>> bim-par-upstream-moved-s1b
    d.owner = None;
<<<<<<< HEAD
    d.by_category(|o| style_of(m, o));
    d.dress(&look);
||||||| 445c3dcfb
    d.by_category(|o| style_of(m, o));
    look.dress(&mut d);
=======
    d.by_category(|o, sub| style_of(m, o, sub));
    look.dress(&mut d);
>>>>>>> bim-par-upstream-moved-s1b
    d.weigh(|o| annotates(m, o));
    let at = (24.0 + font::width(&v.name, 16.0) / 2.0, view.height as f32 - 26.0);
    d.text_turned(&v.name, at, 16.0, 0.0, INK);
    (!cancelled()).then_some(d)
}

/// The symbolic lines of the families a section or an elevation `v` sees, as Revit draws them in a view along a family's y
/// (its `front` symbols: a door's Elevation Swing) or x (its `side` ones), at the view's detail level ([`Model::elevation_lines`]):
/// those of the components, doors and windows it shows that stand in front of it, past its line and within its depth, in
/// their category's projection pen. None, cancelled.
fn elevation_symbols(d: &mut Drawing, m: &Model, v: &Section, look: &Look, cancelled: &(dyn Fn() -> bool + Sync)) -> Option<()> {
    let families: std::collections::BTreeSet<&str> = m
        .families
        .iter()
        // A family whose elevation lines all come from a nested part has none of its own.
        .filter(|(_, f)| f.symbols.iter().any(|y| y.view != crate::family::SymbolView::Plan) || !f.nested.is_empty())
        .map(|(n, _)| n.as_str())
        .collect();
    if families.is_empty() {
        return Some(());
    }
    let (u, looking) = ((v.end - v.start).unit(), v.looking());
    let depth = v.depth.unwrap_or(f64::INFINITY);
    let was = d.part;
    d.part(Part::Projection);
    for (&id, e) in m.elements.iter().filter(|(id, _)| look.shows(**id)) {
        if !e.family().is_some_and(|(f, _)| families.contains(f)) {
            continue;
        }
        if cancelled() {
            return None;
        }
        d.owner = Some(id);
        for (line, sub) in m.elevation_lines(e, looking, d.detail) {
            // Before the line or past the depth, it isn't seen.
            let ahead = |p: &[f64; 3]| (P2(p[0], p[1]) - v.start).dot(looking);
            if line.iter().any(|p| ahead(p) < -1e-6 || ahead(p) > depth) {
                continue;
            }
            let pts: Vec<P2> = line.iter().map(|p| P2((P2(p[0], p[1]) - v.start).dot(u), p[2])).collect();
            family_line(d, m, e, sub.as_deref(), &pts, false, false);
        }
    }
    d.part(was);
    Some(())
}

/// Section or elevation `id` through `view`, as a PNG: its picture, and its drawing over it.
pub fn section_png(m: &Model, id: impl Key, view: View) -> Result<Vec<u8>, String> {
    section_png_noted(m, id, view).map(|(png, _)| png)
}

/// [`section_png`], and what its drawing could not draw as asked ([`Drawing::notes`]).
pub fn section_png_noted(m: &Model, id: impl Key, view: View) -> Result<(Vec<u8>, Vec<String>), String> {
    let w = SectionWork::new(m);
    let image = section_picture_in(m, &w, id, view, &[]).ok_or_else(|| format!("{id} is not a section or an elevation"))?;
    let size = tiny_skia::IntSize::from_wh(image.width, image.height).ok_or("the image size is out of range")?;
    let drawing = section_in(m, &w, id, view, annotation(m, id, view), scale_of(m, id), Some(&image));
    let mut pm = Pixmap::from_vec(image.rgba, size).ok_or("the image size is out of range")?;
    paint(&mut pm, &drawing, Transform::identity(), None);
    Ok((pm.encode_png().map_err(|e| e.to_string())?, drawing.notes))
}

/// The plan of `level` as `view` shows it: what a canvas that pans and zooms draws.
pub fn draw(m: &Model, level: impl Key, view: View) -> Drawing {
    draw_plan(m, level, view, false, annotation(m, level, view), scale_of(m, level), Out::Screen)
}

/// The reflected ceiling plan of `level` fitted into `width` x `height` px.
pub fn ceiling_plan(m: &Model, level: impl Key, width: u32, height: u32) -> Drawing {
<<<<<<< HEAD
    let view = fit(&plan_shows(m, level), width, height, scale_of(m, level));
    draw_plan(m, level, view, true, annotation(m, level, view), scale_of(m, level), Out::Picture)
||||||| 445c3dcfb
    let view = fit(&plan_shows(m, level), width, height, scale_of(m, level));
    draw_plan(m, level, view, true, annotation(m, level, view), scale_of(m, level), true)
=======
    let level = m.guid(level);
    let view = fit_turned(&plan_shows(m, level), width, height, scale_of(m, level), view_angle(m, level));
    draw_plan(m, level, view, true, annotation(m, level, view), scale_of(m, level), true)
>>>>>>> bim-par-upstream-moved-s1b
}

/// The reflected ceiling plan of `level` as `view` shows it: cut [`CEILING_CUT`] above the level
/// (over the doors) and looking up, at the ceilings up to the level above, as a floor plan lies
/// (not mirrored). Its grids and its sections' marks; no annotation of the floor plan's.
pub fn draw_ceiling(m: &Model, level: impl Key, view: View) -> Drawing {
    draw_plan(m, level, view, true, annotation(m, level, view), scale_of(m, level), Out::Screen)
}

/// How big the annotation of view `id` is drawn through `view`, times the size it is laid out at. A view with a scale
/// holds it as paper at that scale would: its lettering and marks a fixed size on paper, which `scale` mm of the model per
/// mm of paper and `view` showing `view.scale` pixels to the mm make of it ([`crate::prim::DENSITY`] pixels to a mm of paper); on
/// a sheet, where the viewport sets the scale, it is 1. A view with no scale of its own is at the units' default
/// ([`crate::units::Units::default_scale`]). A shortcut: clamped to a tenth and ten times, so a hostile scale or zoom
/// can't draw lettering a screen tall; widen it if a plan at 1 : 10000 on screen wants more. The pens aren't clamped
/// ([`paper_of`], [`Drawing::width`]): a line is as wide as on the paper the view stands for, however far in or out.
pub fn annotation(m: &Model, id: impl Key, view: View) -> f32 {
    annotation_of(scale_of(m, id), view.scale)
}

/// [`annotation`] for a view at scale 1 : `n` shown at `scale` pixels to the mm.
fn annotation_of(n: f64, scale: f64) -> f32 {
    (n * scale / crate::prim::DENSITY).clamp(0.1, 10.0) as f32
}

/// A dash, 2 mm on and 1 mm off on the paper.
pub(crate) const DASHED: [f32; 2] = [10.0, 5.0];

/// `pattern`'s on and off lengths, pixels of a sheet's drawing, at `k` times them: none, so a solid line, where a repeat would be
/// under two pixels or isn't a number, as a line pattern's is.
pub(crate) fn on_paper(pattern: &[f32], k: f32) -> Option<Vec<f32>> {
    let dash: Vec<f32> = pattern.iter().map(|x| x * k).collect();
    let repeat: f32 = dash.iter().sum();
    (repeat.is_finite() && repeat >= 2.0 && dash.iter().all(|x| *x >= 0.0)).then_some(dash)
}

/// [`annotation_of`] unclamped, what sizes the pens: but for a hostile scale or zoom, 0 (a hairline) when it isn't a
/// number and no more than a million.
fn paper_of(n: f64, scale: f64) -> f32 {
    let k = n * scale / crate::prim::DENSITY;
    if k.is_finite() && k > 0.0 { k.min(1e6) as f32 } else { 0.0 }
}

/// The level of detail view `id` draws at: its own, or its template's where that controls it.
fn detail_of(m: &Model, id: impl Key) -> Detail {
    crate::graphics::graphics_of(m, id).map_or_else(Detail::default, |g| g.resolved(m).detail)
}

/// Plan `level` as `draw` draws it, its annotation `k` times the size it is laid out at: a sheet's, at paper size.
pub fn draw_at(m: &Model, level: impl Key, view: View, k: f32) -> Drawing {
    draw_plan(m, level, view, false, k, f64::from(k) * crate::prim::DENSITY / view.scale, Out::Paper)
}

/// The points of the scans a plan sees, from its cut plane down to its view depth, as Revit draws a point cloud in plan: from
/// above, each a dot [`view3d::DOT`] pixels wide in its colour (or the view's), the highest at each pixel on top, no more than
/// [`view3d::DRAWN`] of them among the scans. Each scan is one picture, no bigger than its dots and clear where it has none, so
/// it picks where its points are.
fn scans(d: &mut Drawing, m: &Model, range: &PlanRange, look: &Look) {
    let placed: Vec<(Id, &crate::model::PointCloud, &crate::cloud::Cloud)> = m
        .rare("pointcloud")
        .into_iter()
        .filter_map(|id| Some((id, m.elements.get(id)?)))
        .filter_map(|(id, e)| match e {
            Element::PointCloud(pc) if look.shows(id) => Some((id, pc, m.clouds.get(&pc.cloud)?)),
            _ => None,
        })
        .collect();
    let step = view3d::every(placed.iter().map(|(_, _, c)| c.len()).sum());
    let (w, h) = (i64::from(d.view.width), i64::from(d.view.height));
    let (dot, half) = (view3d::DOT as i64, view3d::DOT as f64 / 2.0);
    let grey = Rgb(crate::cloud::GREY, crate::cloud::GREY, crate::cloud::GREY);
    for (id, pc, cloud) in placed {
        let place = m.cloud_place(pc);
        let colours = cloud.colours();
        // Each point it sees: its dot's corner, px, its height and its colour.
        let mut seen: Vec<(i64, i64, f64, Rgb)> = Vec::new();
        for (i, p) in cloud.points().iter().enumerate().step_by(step) {
            let [x, y, z] = place(*p);
            if !(range.depth - TOL..=range.cut).contains(&z) {
                continue;
            }
            let (px, py) = d.view.px(P2(x, y));
            let (x0, y0) = ((f64::from(px) - half).round(), (f64::from(py) - half).round());
            if !(x0 > -(dot as f64) && y0 > -(dot as f64) && x0 < w as f64 && y0 < h as f64) {
                continue;
            }
            let base = colours.and_then(|c| c.get(i)).map_or(grey, |c| Rgb(c[0], c[1], c[2]));
            seen.push((x0 as i64, y0 as i64, z, look.surface(id, base)));
        }
        let Some((lo, hi)) = seen.iter().fold(None, |b: Option<((i64, i64), (i64, i64))>, &(x, y, ..)| {
            let ((x0, y0), (x1, y1)) = b.unwrap_or(((x, y), (x, y)));
            Some(((x0.min(x), y0.min(y)), (x1.max(x), y1.max(y))))
        }) else {
            continue;
        };
        let (lo, hi) = ((lo.0.max(0), lo.1.max(0)), ((hi.0 + dot).min(w), (hi.1 + dot).min(h)));
        let (pw, ph) = ((hi.0 - lo.0).max(0) as usize, (hi.1 - lo.1).max(0) as usize);
        let mut top = vec![f64::NEG_INFINITY; pw * ph];
        let mut rgba = vec![0; pw * ph * 4];
        for (x0, y0, z, c) in seen {
            for py in y0.max(lo.1)..(y0 + dot).min(hi.1) {
                for px in x0.max(lo.0)..(x0 + dot).min(hi.0) {
                    let k = (py - lo.1) as usize * pw + (px - lo.0) as usize;
                    if let (Some(t), Some(out)) = (top.get_mut(k), rgba.get_mut(4 * k..4 * k + 4))
                        && z > *t
                    {
                        *t = z;
                        out.copy_from_slice(&[c.0, c.1, c.2, 255]);
                    }
                }
            }
        }
        d.own(Some(id));
        d.push(Prim::Image { at: (lo.0 as f32, lo.1 as f32), width: pw as u32, height: ph as u32, rgba, ink: look.filled(id) });
    }
    d.own(None);
}

/// The CAD drawings a plan shows, under all the rest but its scans, as Revit draws an import in the background: those placed on
/// its level, in each of its plans or in this one only, of the layers the import and the view show, as the view's Imported
/// Categories draw them.
fn cad_imports(d: &mut Drawing, m: &Model, key: crate::ids::Guid, level: crate::ids::Guid, look: &Look) {
    for (id, e) in m.rare("cadimport").into_iter().filter_map(|id| Some((id, m.elements.get(id)?))) {
        let Element::CadImport(ci) = e else { continue };
        if ci.level != level || ci.view.is_some_and(|v| v != key) || !look.shows(id) {
            continue;
        }
        let Some(cad) = m.cads.get(&ci.cad) else { continue };
        d.own(Some(id));
<<<<<<< HEAD
        cad_drawing(d, cad, ci, look.hidden_layers(&ci.cad), look.import_look(&ci.cad));
||||||| 445c3dcfb
        for ent in &cad.dxf().entities {
            if !cad.shows(ent, &ci.hidden) || in_view.is_some_and(|l| l.contains(&ent.layer)) || !seen(ent.shape.bounds()) {
                continue;
            }
            let color = cad.color(ent, ci.colors).unwrap_or(INK);
            match &ent.shape {
                Shape::Text { at, height, angle, text, align, .. } => {
                    let px = (height * k) as f32;
                    if px < 1.0 {
                        continue;
                    }
                    let wide = f64::from(font::width(text, px)) / k;
                    let (u, v) =
                        (P2(angle.to_radians().cos(), angle.to_radians().sin()), P2(-angle.to_radians().sin(), angle.to_radians().cos()));
                    let left = match align.h {
                        Horizontal::Left => *at,
                        Horizontal::Center => *at - u * (wide / 2.0),
                        Horizontal::Right => *at - u * wide,
                    };
                    let base = match align.v {
                        Vertical::Baseline | Vertical::Bottom => left,
                        Vertical::Middle => left - v * (height / 2.0),
                        Vertical::Top => left - v * *height,
                    };
                    let middle = d.view.px(place(base + u * (wide / 2.0) + v * (height / 2.0)));
                    d.text_turned(text, middle, px, -((angle + ci.angle).to_radians()) as f32, color);
                }
                Shape::Point(_) => {}
                Shape::Fill { rings, solid } => {
                    let rings: Vec<Vec<P2>> = rings.iter().map(|r| r.iter().map(|p| place(*p)).collect()).collect();
                    let fill = if *solid { color } else { Rgb(pale(color.0), pale(color.1), pale(color.2)) };
                    d.fill(&rings, fill);
                }
                shape => {
                    let dash = cad.dash(ent).map(|[a, b]| [(a * k) as f32, (b * k) as f32]).filter(|[a, b]| *a >= 1.0 && *b >= 1.0);
                    for (pts, closed) in crate::cad::paths(shape) {
                        let px = pts.iter().map(|p| d.view.px(place(*p))).collect();
                        d.stroke(px, cad.pen(ent), color, dash.map(|d| d.to_vec()), closed);
                    }
                }
            }
        }
=======
        for ent in &cad.dxf().entities {
            if !cad.shows(ent, &ci.hidden) || in_view.is_some_and(|l| l.contains(&ent.layer)) || !seen(ent.shape.bounds()) {
                continue;
            }
            let color = cad.color(ent, ci.colors).unwrap_or(INK);
            match &ent.shape {
                Shape::Text { at, height, angle, text, align, .. } => {
                    let px = (height * k) as f32;
                    if px < 1.0 {
                        continue;
                    }
                    let wide = f64::from(font::width(text, px)) / k;
                    let (u, v) =
                        (P2(angle.to_radians().cos(), angle.to_radians().sin()), P2(-angle.to_radians().sin(), angle.to_radians().cos()));
                    let left = match align.h {
                        Horizontal::Left => *at,
                        Horizontal::Center => *at - u * (wide / 2.0),
                        Horizontal::Right => *at - u * wide,
                    };
                    let base = match align.v {
                        Vertical::Baseline | Vertical::Bottom => left,
                        Vertical::Middle => left - v * (height / 2.0),
                        Vertical::Top => left - v * *height,
                    };
                    let middle = d.view.px(place(base + u * (wide / 2.0) + v * (height / 2.0)));
                    d.text_turned(text, middle, px, -((angle + ci.angle + d.view.angle).to_radians()) as f32, color);
                }
                Shape::Point(_) => {}
                Shape::Fill { rings, solid } => {
                    let rings: Vec<Vec<P2>> = rings.iter().map(|r| r.iter().map(|p| place(*p)).collect()).collect();
                    let fill = if *solid { color } else { Rgb(pale(color.0), pale(color.1), pale(color.2)) };
                    d.fill(&rings, fill);
                }
                shape => {
                    let dash = cad.dash(ent).map(|[a, b]| [(a * k) as f32, (b * k) as f32]).filter(|[a, b]| *a >= 1.0 && *b >= 1.0);
                    for (pts, closed) in crate::cad::paths(shape) {
                        let px = pts.iter().map(|p| d.view.px(place(*p))).collect();
                        d.stroke(px, cad.pen(ent), color, dash.map(|d| d.to_vec()), closed);
                    }
                }
            }
        }
>>>>>>> bim-par-upstream-moved-s1b
    }
    d.own(None);
}

/// Pixels of a run of a drawing, those nearer than [`ONE_PIXEL`] to the last kept left out (the last always kept): zoomed out,
/// a dense drawing's many points under a pixel are the run as it shows, in a fraction of the points.
fn thinned(pts: impl Iterator<Item = (f32, f32)>) -> Vec<(f32, f32)> {
    let mut out: Vec<(f32, f32)> = Vec::new();
    let mut last = None;
    for q in pts {
        last = Some(q);
        if out.last().is_none_or(|p| (q.0 - p.0).abs() >= ONE_PIXEL || (q.1 - p.1).abs() >= ONE_PIXEL) {
            out.push(q);
        }
    }
    if let (Some(q), Some(p)) = (last, out.last())
        && q != *p
    {
        out.push(q);
    }
    out
}

/// The colour an import's fill or hatch is drawn in, of its own colour `own`: lighter when its layer's settings in the view's
/// Imported Categories (`over`) are halftone. As in Revit, an import's Patterns can't be overridden, and its Lines' colour is
/// its lines' and text's only.
fn import_fill(over: Option<&crate::graphics::Override>, own: Rgb) -> Rgb {
    if over.is_some_and(|o| o.halftone) { halftone(own) } else { own }
}

/// A colour halfway to the paper, as halftone draws it.
fn halftone(c: Rgb) -> Rgb {
    Rgb(c.0 + (255 - c.0) / 2, c.1 + (255 - c.1) / 2, c.2 + (255 - c.2) / 2)
}

/// How near two points of a drawing's run may come on screen before the second is left out, px.
const ONE_PIXEL: f32 = 0.75;
/// The most points of a fill's ring drawn as they are, never thinned.
const FEW: usize = 16;

/// A CAD drawing placed by `ci` (in the view's terms), of the layers it and `in_view` show, what lies in the view, as `look` (the
/// view's Imported Categories) draws it: each entity in its colour (the view's ink where it has none, or the import draws in
/// black), its pen and its linetype, and its lines and text in what its layer's override (else its import's) gives instead,
/// lighter in halftone; a solid hatch filled (by odd parity: its islands are holes), a patterned one drawn with its pattern
/// ([`hatch`]) or, with none, as a pale fill of its colour; text lettered at its height and width, turned, aligned and
/// mirrored as the drawing has it. Only the entities in the view are looked at, and a run's points under a pixel apart are
/// drawn as one. On a screen, a dense drawing zoomed out is drawn from its level of detail in the page's order: pictures of its
/// small entities' cells with its big fills drawn into them ([`cad_cells`]), and its other big entities one by one between
/// them. An import's, and a PDF's lines where its image shows them.
fn cad_drawing(
    d: &mut Drawing,
    cad: &crate::cad::Cad,
    ci: &crate::model::CadImport,
    in_view: Option<&std::collections::BTreeSet<String>>,
    look: Option<&crate::graphics::ImportLook>,
) {
    use crate::cad::lod::Step;
    if look.is_some_and(|l| l.all.hidden) {
        return;
    }
    // The view in the drawing's units, to leave out what lies outside it.
    let (w, h) = (d.view.width as f32, d.view.height as f32);
    let view = [d.view.mm((0.0, 0.0)), d.view.mm((w, 0.0)), d.view.mm((w, h)), d.view.mm((0.0, h))];
    let Some([lo, hi]) = crate::dxf::union(view.map(|q| {
        let p = crate::model::cad_unplace(ci, q);
        [p, p]
    })) else {
        return;
    };
    // On a screen its entities are drawn a way round the view too, for the view to move over.
    let round = if d.screen { (hi - lo) * ROUND_A_SCREEN } else { P2(0.0, 0.0) };
    let (near, far) = (lo - round, hi + round);
    // What the frame may draw of its hatches' patterns, and the smallest a pattern's cell may be on it before a hatch is its
    // tint.
    let (budget, least) = if d.screen { (hatch::SCREEN_POINTS, hatch::SCREEN_PX) } else { (hatch::PAPER_POINTS, hatch::PAPER_PX) };
    let mut ents = CadEntities { cad, ci, in_view, look, lo, hi, overrides: std::collections::HashMap::new(), budget, least };
    // Pixels to a unit of the drawing along whichever way it is the most: a cell of the band drawn is no more than a pixel.
    let most = ci.scale.abs().max((ci.scale * ci.stretch).abs()) * d.view.scale;
    if let Some((lod, band)) = cad.lod_band(most).filter(|_| d.screen)
        && let Some(picture) = cad_picture(ci, (in_view, look), lod, band)
        && cad_fills_fit(d, ci, lod, band, [lo, hi])
    {
        let meets = |i: usize| lod.entity_box(i).is_some_and(|b| b[0] <= far.0 && b[2] >= near.0 && b[1] <= far.1 && b[3] >= near.1);
        let cells_half = look.is_some_and(|l| {
            let shown = |name: &&String| !(ci.hidden.contains(*name) || in_view.is_some_and(|v| v.contains(*name)));
            lod.layers.iter().filter(shown).all(|name| l.of_layer(name).halftone)
        });
        let mut pictures = 0;
        for step in &band.steps {
            match step {
                Step::Picture(runs) => {
                    // A picture of cells is halftone where every layer it may draw is: on a dark screen, one of a drawing
                    // halftone in part keeps its halftone layers' cells halfway to the paper.
                    d.halftone_next(cells_half);
                    cad_cells(d, ci, (&picture, pictures, runs), band.cell, [lo, hi], &|i| ents.fill(i));
                    d.halftone_next(false);
                    pictures += 1;
                }
                Step::Whole(list) => {
                    for i in list.iter().map(|i| *i as usize).filter(|i| meets(*i)) {
                        ents.draw(d, i);
                    }
                }
            }
        }
        return;
    }
    for i in cad.entities_in(near, far) {
        ents.draw(d, i);
    }
}

/// How far round a screen's view a drawing's entities are drawn, of the view's own size each way: what a canvas shows moved, before
/// it is drawn again where the view came to rest, has the drawing there (as the canvas keeps its triangles that far round).
const ROUND_A_SCREEN: f64 = 0.5;

/// A CAD drawing's entities being drawn ([`cad_drawing`]): the drawing, its placement, the layers the view hides and how it
/// draws them, the view's box in the drawing's units, each layer's override worked out once, and what is left of the frame's
/// budget for its hatches' patterns and the smallest a cell of one may be.
struct CadEntities<'a> {
    cad: &'a crate::cad::Cad,
    ci: &'a crate::model::CadImport,
    in_view: Option<&'a std::collections::BTreeSet<String>>,
    look: Option<&'a crate::graphics::ImportLook>,
    lo: P2,
    hi: P2,
    overrides: std::collections::HashMap<String, crate::graphics::Override>,
    budget: usize,
    least: f64,
}

impl CadEntities<'_> {
    /// Whether entity `e` is shown: its layer isn't hidden by the import or the view.
    fn shows(&self, e: &crate::dxf::Entity) -> bool {
        self.cad.shows(e, &self.ci.hidden) && !self.in_view.is_some_and(|l| l.contains(&e.layer))
    }

    /// The override entity `e`'s layer is drawn with, if the view sets how its import draws.
    fn over(&mut self, e: &crate::dxf::Entity) -> Option<crate::graphics::Override> {
        let look = self.look?;
        if let Some(o) = self.overrides.get(&e.layer) {
            return Some(o.clone());
        }
        let o = look.of_layer(&e.layer);
        self.overrides.insert(e.layer.clone(), o.clone());
        Some(o)
    }

    /// Entity `i` if it is a fill shown: its rings, its colour as drawn (its own, halftone or not; a patterned hatch with no
    /// pattern held pale, as [`CadEntities::draw`] fills it) and its opacity.
    fn fill(&self, i: usize) -> Option<CadFill<'_>> {
        let e = self.cad.dxf().entity(i)?;
        let crate::dxf::Shape::Fill { solid, tile, .. } = &e.shape else { return None };
        if !self.shows(&e) {
            return None;
        }
        let half = self.look.is_some_and(|l| l.of_layer(&e.layer).halftone);
        let own = self.cad.color(&e, self.ci.colors).unwrap_or(INK);
        let own = if *solid || tile.is_some() { own } else { Rgb(pale(own.0), pale(own.1), pale(own.2)) };
        let alpha = e.alpha;
        let rings = match e {
            std::borrow::Cow::Borrowed(crate::dxf::Entity { shape: crate::dxf::Shape::Fill { rings, .. }, .. }) => {
                std::borrow::Cow::Borrowed(rings.as_slice())
            }
            std::borrow::Cow::Owned(crate::dxf::Entity { shape: crate::dxf::Shape::Fill { rings, .. }, .. }) => {
                std::borrow::Cow::Owned(rings)
            }
            _ => return None,
        };
        Some((rings, if half { halftone(own) } else { own }, alpha))
    }

    /// Draws entity `i`, if it is shown: all of it halftone, or none ([`Drawing::halftone`]).
    fn draw(&mut self, d: &mut Drawing, i: usize) {
        let Some(layer) = self.cad.dxf().layer_of(i) else { return };
        let half = self.look.is_some_and(|l| self.overrides.get(layer).map_or_else(|| l.of_layer(layer).halftone, |o| o.halftone));
        d.halftone_next(half);
        self.draw_one(d, i);
        d.halftone_next(false);
    }

    /// [`CadEntities::draw`], halftone or not as it sets.
    fn draw_one(&mut self, d: &mut Drawing, i: usize) {
        use crate::dxf::{Horizontal, Shape, Vertical};
        let (cad, ci) = (self.cad, self.ci);
        let Some(ent) = cad.dxf().entity(i) else { return };
        let ent = &*ent;
        if !self.shows(ent) {
            return;
        }
        let over = self.over(ent);
        let lines = over.as_ref().map(|o| &o.projection);
        let mut color = lines.and_then(|s| s.color).map_or_else(|| cad.color(ent, ci.colors).unwrap_or(INK), |[r, g, b]| Rgb(r, g, b));
        if over.as_ref().is_some_and(|o| o.halftone) {
            color = halftone(color);
        }
        let place = crate::model::cad_place(ci);
        let frame = d.view;
        // Pixels to each of the drawing's units.
        let k = ci.scale * frame.scale;
        let px_of = |p: &P2| frame.px(place(*p));
        match &ent.shape {
            Shape::Text { at, height, angle, text, align, wide: factor, mirrored, font, .. } => {
                let px = (height * k) as f32;
                if px < 1.0 {
                    return;
                }
                let run = if *mirrored { -1.0 } else { 1.0 };
                let (u, v) =
                    (P2(angle.to_radians().cos(), angle.to_radians().sin()), P2(-angle.to_radians().sin(), angle.to_radians().cos()));
                // A drawing's text, lettered in its style's font as the drawing's own program letters it: its shapes laid
                // from where its pen starts, which a font that writes leftward (an old Arabic SHX font) ends at.
                if let Some(font) = font {
                    let l = crate::dxf::fonts::lettered(font, text, *factor);
                    let (start, wide) = (f64::from(l.start) * height, f64::from(l.width) * height);
                    let pen = match align.h {
                        Horizontal::Left => *at,
                        Horizontal::Center => *at - u * (run * (start + wide / 2.0)),
                        Horizontal::Right => *at - u * (run * (start + wide)),
                    };
                    let base = match align.v {
                        Vertical::Baseline | Vertical::Bottom => pen,
                        Vertical::Middle => pen - v * (height / 2.0),
                        Vertical::Top => pen - v * *height,
                    };
                    let to = |&(x, y): &(f32, f32)| frame.px(place(base + u * (run * f64::from(x) * height) + v * (f64::from(y) * height)));
                    let pen = lines.and_then(|s| s.weight).unwrap_or_else(|| cad.pen(ent));
                    let part = std::mem::replace(&mut d.part, Part::Text);
                    for line in &l.strokes {
                        d.stroke_seen(line.iter().map(to).collect(), pen, color, None, false, ent.alpha);
                    }
                    for letter in &l.fills {
                        let rings = letter.iter().map(|r| r.iter().map(to).collect()).collect();
                        d.push(Prim::Fill { rings, color, rule: Rule::EvenOdd, alpha: ent.alpha });
                    }
                    d.part = part;
                    return;
                }
                let h = align.h;
                // Its width as drawn, and the way its letters run: backwards when it is mirrored.
                let wide = f64::from(font::width(text, px)) / k * factor;
                let left = match h {
                    Horizontal::Left => *at,
                    Horizontal::Center => *at - u * (run * wide / 2.0),
                    Horizontal::Right => *at - u * (run * wide),
                };
                let base = match align.v {
                    Vertical::Baseline | Vertical::Bottom => left,
                    Vertical::Middle => left - v * (height / 2.0),
                    Vertical::Top => left - v * *height,
                };
                // Its angle on screen: the drawing's turned by the import's, and mirrored when the import is.
                let turned = if ci.stretch < 0.0 { -angle } else { *angle };
                let middle = frame.px(place(base + u * (run * wide / 2.0) + v * (height / 2.0)));
                let from = d.prims.len();
                d.text_shaped(text, middle, px, -((turned + ci.angle).to_radians()) as f32, (*factor as f32, *mirrored), color);
                d.see_through(from, ent.alpha);
            }
            Shape::Point(_) => {}
            // A hatch's boundaries fill by odd parity, as DXF's do: an island in it is a hole.
            Shape::Fill { rings, solid, tile, shade } => {
                // In its own colour, halftone or not.
                let own = import_fill(over.as_ref(), cad.color(ent, ci.colors).unwrap_or(INK));
                // Drawn with its pattern, its cell laid again cut to it; where the cell is too small to see, its tint.
                // One the view doesn't reach (drawn for the view to move over) is its tint: the frame's patterns are the view's.
                let [low, high] = ent.shape.bounds();
                let seen = low.0 <= self.hi.0 && high.0 >= self.lo.0 && low.1 <= self.hi.1 && high.1 >= self.lo.1;
                if let Some(t) = tile.as_ref().filter(|_| seen) {
                    let px = |p: P2| frame.px(place(p));
                    let color = |c: [u8; 3]| {
                        let c = match ci.colors {
                            crate::cad::Colors::Preserve => Rgb(c[0], c[1], c[2]),
                            crate::cad::Colors::Invert => Rgb(255 - c[0], 255 - c[1], 255 - c[2]),
                            crate::cad::Colors::Black => INK,
                        };
                        import_fill(over.as_ref(), c)
                    };
                    let look = hatch::Look { px: &px, color: &color, k };
                    let view = [self.lo.0, self.lo.1, self.hi.0, self.hi.1];
                    if hatch::draw(d, t, rings, view, &look, self.least, &mut self.budget) {
                        return;
                    }
                }
                let fill = if *solid || tile.is_some() { own } else { Rgb(pale(own.0), pale(own.1), pale(own.2)) };
                // A ring of a few points is drawn as it is: thinned, a band of a gradient narrower than a pixel would be a dot.
                let px: Vec<Vec<(f32, f32)>> = rings
                    .iter()
                    .map(|r| if r.len() <= FEW { r.iter().map(px_of).collect() } else { thinned(r.iter().map(px_of)) })
                    .collect();
                if px.iter().all(|r| r.len() < 3) {
                    // Under a pixel: a dot of its colour, so a dense hatch still reads as one.
                    if let Some(&q) = px.iter().flatten().next() {
                        d.stroke_seen(vec![q, (q.0 + ONE_PIXEL, q.1)], Pen::FINE, fill, None, false, ent.alpha);
                    }
                    return;
                }
                let rings = px.into_iter().filter(|r| r.len() >= 3).collect();
                // A gradient's band keeps its colours on a dark canvas, as a picture does.
                let part = if *shade { std::mem::replace(&mut d.part, Part::Shade) } else { d.part };
                d.push(Prim::Fill { rings, color: fill, rule: Rule::EvenOdd, alpha: ent.alpha });
                d.part = part;
            }
            shape => {
                let pen = lines.and_then(|s| s.weight).unwrap_or_else(|| cad.pen(ent));
                // Its dashes in pixels (the override's pattern, else its linetype's); a pattern whose cycle is under a few
                // pixels draws solid, as it would look.
                let dash = match lines.and_then(|s| s.dash) {
                    Some(k) => k.pattern(),
                    None => cad
                        .dash(ent)
                        .map(|d| d.into_iter().map(|x| (x * k) as f32).collect::<Vec<f32>>())
                        .filter(|d| d.iter().sum::<f32>() >= 3.0 && d.iter().skip(1).step_by(2).any(|gap| *gap >= 0.5)),
                };
                for (pts, closed) in crate::cad::paths(shape) {
                    let mut px = thinned(pts.iter().map(px_of));
                    if px.len() == 1
                        && let Some(&q) = px.first()
                    {
                        px.push((q.0 + ONE_PIXEL, q.1));
                    }
                    let closed = closed && px.len() > 2;
                    d.stroke_seen(px, pen, color, dash.clone(), closed, ent.alpha);
                }
            }
        }
    }
}

// The images placed in view `key` (a plan, with a dependent view's parent's, a section, an elevation or a sheet) on `layer`
/// that `look` shows (all on a sheet, which has none), each drawn over its corners in the view's terms.
pub(crate) fn images(d: &mut Drawing, m: &Model, key: Guid, layer: crate::raster::DrawLayer, look: Option<&Look>) {
    // Back to front, as Arrange orders them.
    let mut ids: Vec<(i32, Id)> = m
        .rare("image")
        .into_iter()
        .filter_map(|id| match m.elements.get(id) {
            Some(Element::Image(im)) => Some((im.order, id)),
            _ => None,
        })
        .collect();
    ids.sort_unstable();
    for (_, id) in ids {
        let Some(e @ Element::Image(im)) = m.elements.get(id) else { continue };
        if im.layer != layer || !(im.view == key || m.annotation_in(e, key)) || look.is_some_and(|l| !l.shows(id)) {
            continue;
        }
        let Some(t) = m.image_types.get(&im.type_name) else { continue };
        let corners = im.corners().map(|q| {
            let (x, y) = d.view.px(q);
            (f64::from(x), f64::from(y))
        });
        d.own(Some(id));
        let part = std::mem::replace(&mut d.part, Part::Picture);
        // Its picture over the part of it the picture covers (all of it, but for a page drawn from its lines): none, nothing.
        if let Some([u0, v0, u1, v1]) = t.covers() {
            let [tl, tr, _, bl] = corners;
            let at = |u: f64, v: f64| (tl.0 + (tr.0 - tl.0) * u + (bl.0 - tl.0) * v, tl.1 + (tr.1 - tl.1) * u + (bl.1 - tl.1) * v);
            if let Some(p) = crate::raster::picture(t, (d.view.width, d.view.height), [at(u0, v0), at(u1, v0), at(u1, v1), at(u0, v1)]) {
                d.push(p);
            }
        }
        // A page drawn from its lines: they go over its picture, of the layers it and the view show.
        if t.drawn()
            && look.is_none_or(|l| l.draws_pdf_lines(&im.type_name))
            && let Some((cad, ci)) = im.lines_placed(t, im.view)
        {
            cad_drawing(
                d,
                &cad,
                &ci,
                look.and_then(|l| l.hidden_pdf_layers(&im.type_name)),
                look.and_then(|l| l.pdf_import_look(&im.type_name)),
            );
        }
        d.part = part;
    }
    d.own(None);
}

/// Clears the pixels of the background images in `d` that lie where `picture` (a section's, over the same view) shows the
/// model: behind it, as Revit draws an image on the background layer.
fn behind_model(d: &mut Drawing, m: &Model, picture: &Image) {
    let view = d.view;
    let (rx, ry) = (f64::from(picture.width) / f64::from(view.width.max(1)), f64::from(picture.height) / f64::from(view.height.max(1)));
    for ((prim, owner), part) in d.prims.iter_mut().zip(&d.owners).zip(&d.parts) {
        let back = owner.and_then(|id| match m.elements.get(id) {
            Some(Element::Image(im)) => Some(im.layer == crate::raster::DrawLayer::Background),
            _ => None,
        });
        if *part != Part::Picture || back != Some(true) {
            continue;
        }
        if let Prim::Image { at, width, rgba, .. } = prim {
            let (w, ax, ay) = (*width as usize, f64::from(at.0), f64::from(at.1));
            for (i, px) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let (x, y) = (ax + (i % w) as f64 + 0.5, ay + (i / w) as f64 + 0.5);
                if picture.covered(x * rx, y * ry) {
                    px[3] = 0;
                }
            }
        }
    }
}

/// The picture of `band` (of a drawing placed by `ci`, its level of detail `lod`) for the view's look of it: its layers'
/// marks in their colours as the view draws them (the import's colours, its ink inverted or black as the import says; a line's
/// in its layer's override's colour; halftone, a fill's as a line's), none for a layer it hides. Made once for that look
/// ([`crate::cad::lod::Lod::picture`]); none when it would hold too much.
fn cad_picture(
    ci: &crate::model::CadImport,
    (in_view, look): (Option<&std::collections::BTreeSet<String>>, Option<&crate::graphics::ImportLook>),
    lod: &crate::cad::lod::Lod,
    band: &crate::cad::lod::Band,
) -> Option<std::sync::Arc<crate::cad::lod::Picture>> {
    use crate::cad::Colors;
    use std::hash::{Hash, Hasher};
    // Each layer as the view draws it: hidden, or its override's colour and halftone.
    let seen: Vec<Option<(Option<Rgb>, bool)>> = lod
        .layers
        .iter()
        .map(|name| {
            if ci.hidden.contains(name) || in_view.is_some_and(|l| l.contains(name)) {
                return None;
            }
            let over = look.map(|l| l.of_layer(name));
            let color = over.as_ref().and_then(|o| o.projection.color).map(|[r, g, b]| Rgb(r, g, b));
            Some((color, over.as_ref().is_some_and(|o| o.halftone)))
        })
        .collect();
    let mut key = std::collections::hash_map::DefaultHasher::new();
    ci.colors.name().hash(&mut key);
    for s in &seen {
        s.map(|(c, half)| (c.map(|c| (c.0, c.1, c.2)), half)).hash(&mut key);
    }
    let color = |l: usize, own: Option<Rgb>, fill: bool| -> Option<Rgb> {
        let (over, half) = (*seen.get(l)?)?;
        let own = match (ci.colors, own) {
            (Colors::Preserve, Some(c)) => c,
            (Colors::Invert, Some(c)) => Rgb(255 - c.0, 255 - c.1, 255 - c.2),
            _ => INK,
        };
        // As drawn whole: a layer's Lines' colour is its lines' and text's, never its fills'.
        let c = if fill { own } else { over.unwrap_or(own) };
        Some(if half { halftone(c) } else { c })
    };
    lod.picture(band, key.finish(), &color)
}

/// The most pixels a frame's big fills drawn into the pictures of a drawing's level of detail may cover among them: past it,
/// the drawing is drawn entity by entity.
const MOST_FILLED: f64 = 32e6;

/// Whether the big fills `band`'s pictures draw (of a drawing placed by `ci`) cover few enough of the frame's pixels, the
/// part of each in the box from `lo` to `hi` (the view, in the drawing's units), to draw them into the pictures.
fn cad_fills_fit(
    d: &Drawing,
    ci: &crate::model::CadImport,
    lod: &crate::cad::lod::Lod,
    band: &crate::cad::lod::Band,
    [lo, hi]: [P2; 2],
) -> bool {
    let k = (ci.scale.abs() * d.view.scale) * ((ci.scale * ci.stretch).abs() * d.view.scale);
    let mut covered = 0.0;
    for step in &band.steps {
        let crate::cad::lod::Step::Picture(runs) = step else { continue };
        for run in runs {
            let crate::cad::lod::Run::Fill(i) = run else { continue };
            let Some(b) = lod.entity_box(*i as usize) else { continue };
            let (w, h) = ((b[2].min(hi.0) - b[0].max(lo.0)).max(0.0), (b[3].min(hi.1) - b[1].max(lo.1)).max(0.0));
            covered += w * h * k;
        }
    }
    covered <= MOST_FILLED
}

/// A big fill a picture of cells draws: its rings, its colour as drawn and its opacity.
type CadFill<'c> = (std::borrow::Cow<'c, [Vec<P2>]>, Rgb, u8);

/// Picture `p` of a drawing's level of detail (placed by `ci`), its runs `runs`, the part of it in the box from `lo` to `hi`
/// in the drawing's units, drawn as one image ([`Part::Cells`]) in the page's order: each run of cells the pixels their ink
/// makes, a big fill (`fill` gives its rings, colour and opacity; none, it is hidden) filled where it covers. A cell's ink
/// (its lines as long as they are and a pixel wide, as the finest pen draws on a screen, their round ends; its fills as much
/// of it as they cover) is spread over the four pixels round its middle: a pixel is as opaque as its fills cover it, and its
/// lines over them as opaque as their ink, laid at random, covers it.
fn cad_cells<'c>(
    d: &mut Drawing,
    ci: &crate::model::CadImport,
    (picture, p, runs): (&crate::cad::lod::Picture, usize, &[crate::cad::lod::Run]),
    cell: f64,
    [lo, hi]: [P2; 2],
    fill: &dyn Fn(usize) -> Option<CadFill<'c>>,
) {
    let place = crate::model::cad_place(ci);
    let frame = d.view;
    // The pixels the picture may reach: its grid in the view, a pixel round.
    let [glo, ghi] = picture.bounds();
    let (from, to) = (P2(lo.0.max(glo.0), lo.1.max(glo.1)), P2(hi.0.min(ghi.0), hi.1.min(ghi.1)));
    if !(from.0 <= to.0 && from.1 <= to.1) {
        return;
    }
    let corners = [from, P2(to.0, from.1), to, P2(from.0, to.1)].map(|q| frame.px(place(q)));
    let (w, h) = (frame.width as f32, frame.height as f32);
    let (xs, ys) = (corners.map(|c| c.0), corners.map(|c| c.1));
    let x0 = (xs.iter().copied().fold(f32::INFINITY, f32::min) - 1.0).floor().clamp(0.0, w);
    let y0 = (ys.iter().copied().fold(f32::INFINITY, f32::min) - 1.0).floor().clamp(0.0, h);
    let x1 = (xs.iter().copied().fold(f32::NEG_INFINITY, f32::max) + 1.0).ceil().clamp(0.0, w);
    let y1 = (ys.iter().copied().fold(f32::NEG_INFINITY, f32::max) + 1.0).ceil().clamp(0.0, h);
    let (pw, ph) = ((x1 - x0) as usize, (y1 - y0) as usize);
    if pw == 0 || ph == 0 {
        return;
    }
    // Pixels a cell is across (along a line, near enough for a stretched drawing): a cell's line ink is a pixel wide line
    // through it that long; its fill ink, the share of it covered, is that many pixels squared.
    let (kx, ky) = (ci.scale.abs() * frame.scale, (ci.scale * ci.stretch).abs() * frame.scale);
    let across = ((kx * ky).sqrt() * cell) as f32;
    // The picture, premultiplied; each run's lines' ink and fills' as it is summed, px², their colours times them; the pixels
    // a run touched; and the box round all it touched.
    let mut out = vec![[0.0_f32; 4]; pw * ph];
    let mut ink = vec![[0.0_f32; 8]; pw * ph];
    let mut touched: Vec<usize> = Vec::new();
    let mut seen = [usize::MAX, usize::MAX, 0, 0];
    let mark = |i: usize, seen: &mut [usize; 4]| {
        let (x, y) = (i % pw, i / pw);
        *seen = [seen[0].min(x), seen[1].min(y), seen[2].max(x + 1), seen[3].max(y + 1)];
    };
    for (r, run) in runs.iter().enumerate() {
        if let crate::cad::lod::Run::Fill(i) = run {
            let Some((rings, rgb, alpha)) = fill(*i as usize) else { continue };
            let px: Vec<Vec<(f32, f32)>> = rings
                .iter()
                .map(|ring| {
                    ring.iter()
                        .map(|q| {
                            let (x, y) = frame.px(place(*q));
                            (x - x0, y - y0)
                        })
                        .collect()
                })
                .collect();
            let c = [f32::from(rgb.0), f32::from(rgb.1), f32::from(rgb.2)];
            fill_into(&mut out, (pw, ph), &px, c, f32::from(alpha) / 255.0, &mut |i| mark(i, &mut seen));
            continue;
        }
        for (c, cell) in picture.run_in(p, r, lo, hi) {
            let all = crate::cad::lod::ink_of(cell.ink) as f32 * if cell.fill { across * across } else { across };
            let rgb = [f32::from(cell.rgb.0), f32::from(cell.rgb.1), f32::from(cell.rgb.2)];
            // Its middle's pixel, and the four round it by how near.
            let (px, py) = frame.px(place(c));
            let (fx, fy) = (px - x0 - 0.5, py - y0 - 0.5);
            let (ix, iy) = (fx.floor(), fy.floor());
            let (tx, ty) = (fx - ix, fy - iy);
            let o = if cell.fill { 4 } else { 0 };
            for (dx, dy, share) in [(0, 0, (1.0 - tx) * (1.0 - ty)), (1, 0, tx * (1.0 - ty)), (0, 1, (1.0 - tx) * ty), (1, 1, tx * ty)] {
                let (x, y) = (ix as i64 + dx, iy as i64 + dy);
                if x < 0 || y < 0 || x >= pw as i64 || y >= ph as i64 {
                    continue;
                }
                let at = y as usize * pw + x as usize;
                if let Some(q) = ink.get_mut(at) {
                    if q.iter().all(|v| *v == 0.0) {
                        touched.push(at);
                    }
                    let a = all * share;
                    for (k, v) in [rgb[0] * a, rgb[1] * a, rgb[2] * a, a].into_iter().enumerate() {
                        if let Some(s) = q.get_mut(o + k) {
                            *s += v;
                        }
                    }
                }
            }
        }
        // The run over what's under it: each pixel its fills, as opaque as they cover it, and its lines over them, as opaque as
        // strokes laid one over another at random cover it (1 - e^-ink).
        for at in touched.drain(..) {
            let (Some(q), Some(o)) = (ink.get_mut(at), out.get_mut(at)) else { continue };
            let (l, f) = (q[3], q[7]);
            let al = if l > 0.0 && l.is_finite() { 1.0 - (-l).exp() } else { 0.0 };
            let af = if f > 0.0 && f.is_finite() { f.min(1.0) } else { 0.0 };
            let src_a = al + af * (1.0 - al);
            if src_a > 0.0 {
                let ch = |k: usize| {
                    let line = if l > 0.0 { q[k] / l * al } else { 0.0 };
                    let under = if f > 0.0 { q[4 + k] / f * af * (1.0 - al) } else { 0.0 };
                    line + under
                };
                let src = [ch(0), ch(1), ch(2), src_a];
                for (k, v) in src.into_iter().enumerate() {
                    o[k] = v + o[k] * (1.0 - src_a);
                }
                mark(at, &mut seen);
            }
            *q = [0.0; 8];
        }
    }
    // What it touched, as one image.
    let [sx0, sy0, sx1, sy1] = seen;
    if sx0 >= sx1 || sy0 >= sy1 {
        return;
    }
    let (iw, ih) = (sx1 - sx0, sy1 - sy0);
    let mut rgba = vec![0_u8; iw * ih * 4];
    for y in 0..ih {
        for x in 0..iw {
            let (Some(o), Some(px)) = (out.get((sy0 + y) * pw + sx0 + x), rgba.get_mut((y * iw + x) * 4..(y * iw + x) * 4 + 4)) else {
                continue;
            };
            if o[3] > 0.0 {
                let c = |v: f32| (v / o[3]).round().clamp(0.0, 255.0) as u8;
                px.copy_from_slice(&[c(o[0]), c(o[1]), c(o[2]), (o[3] * 255.0).round().clamp(0.0, 255.0) as u8]);
            }
        }
    }
    let part = std::mem::replace(&mut d.part, Part::Cells);
    d.push(Prim::Image { at: (x0 + sx0 as f32, y0 + sy0 as f32), width: iw as u32, height: ih as u32, rgba, ink: false });
    d.part = part;
}

/// Fills rings `rings` (pixels of a picture `pw` by `ph`, by odd parity) into `out` (premultiplied) in colour `c` at opacity
/// `alpha`, each pixel by how much of it they cover (four rows of samples a pixel, each across exactly), telling `seen` each
/// pixel it covers.
fn fill_into(
    out: &mut [[f32; 4]],
    (pw, ph): (usize, usize),
    rings: &[Vec<(f32, f32)>],
    c: [f32; 3],
    alpha: f32,
    seen: &mut dyn FnMut(usize),
) {
    // Each edge that isn't level: its top, its bottom, and its x at the top and its slope, top down.
    let mut edges: Vec<(f32, f32, f32, f32)> = Vec::new();
    for r in rings.iter().filter(|r| r.len() >= 3) {
        for (i, a) in r.iter().enumerate() {
            let Some(b) = r.get((i + 1) % r.len()) else { continue };
            if !(a.0.is_finite() && a.1.is_finite() && b.0.is_finite() && b.1.is_finite()) || a.1 == b.1 {
                continue;
            }
            let (t, z) = if a.1 < b.1 { (a, b) } else { (b, a) };
            edges.push((t.1, z.1, t.0, (z.0 - t.0) / (z.1 - t.1)));
        }
    }
    if edges.is_empty() {
        return;
    }
    edges.sort_by(|a, b| a.0.total_cmp(&b.0));
    let top = edges.iter().map(|e| e.0).fold(f32::INFINITY, f32::min).floor().max(0.0) as usize;
    let bottom = (edges.iter().map(|e| e.1).fold(f32::NEG_INFINITY, f32::max).ceil().max(0.0) as usize).min(ph);
    let mut cover = vec![0.0_f32; pw];
    let (mut active, mut next): (Vec<usize>, usize) = (Vec::new(), 0);
    let mut xs: Vec<f32> = Vec::new();
    const SUB: usize = 4;
    for y in top..bottom {
        let (mut lo, mut hi) = (pw, 0);
        for s in 0..SUB {
            let sy = y as f32 + (s as f32 + 0.5) / SUB as f32;
            while let Some(e) = edges.get(next).filter(|e| e.0 <= sy) {
                let _ = e;
                active.push(next);
                next += 1;
            }
            active.retain(|i| edges.get(*i).is_some_and(|e| e.1 > sy));
            xs.clear();
            xs.extend(active.iter().filter_map(|i| edges.get(*i)).filter(|e| e.0 <= sy).map(|e| e.2 + (sy - e.0) * e.3));
            xs.sort_by(f32::total_cmp);
            for pair in xs.as_chunks::<2>().0 {
                let (a, b) = (pair[0].clamp(0.0, pw as f32), pair[1].clamp(0.0, pw as f32));
                if b <= a {
                    continue;
                }
                let (ia, ib) = (a.floor() as usize, (b.floor() as usize).min(pw));
                let share = 1.0 / SUB as f32;
                lo = lo.min(ia);
                hi = hi.max((ib + 1).min(pw));
                if ia == ib {
                    if let Some(v) = cover.get_mut(ia) {
                        *v += (b - a) * share;
                    }
                    continue;
                }
                if let Some(v) = cover.get_mut(ia) {
                    *v += (ia as f32 + 1.0 - a) * share;
                }
                for v in cover.get_mut(ia + 1..ib).unwrap_or_default() {
                    *v += share;
                }
                if let Some(v) = cover.get_mut(ib) {
                    *v += (b - ib as f32) * share;
                }
            }
        }
        for x in lo..hi {
            let Some(v) = cover.get_mut(x) else { continue };
            let a = v.min(1.0) * alpha;
            *v = 0.0;
            if a <= 0.0 {
                continue;
            }
            let at = y * pw + x;
            if let Some(o) = out.get_mut(at) {
                *o = [c[0] * a + o[0] * (1.0 - a), c[1] * a + o[1] * (1.0 - a), c[2] * a + o[2] * (1.0 - a), a + o[3] * (1.0 - a)];
                seen(at);
            }
        }
    }
}

// A channel of a colour most of the way to the paper: a patterned hatch's fill.
fn pale(v: u8) -> u8 {
    v + (255 - v) / 4 * 3
}

/// A floor plan of `plan`, or `up`, its reflected ceiling plan; `titled`, with its name lettered at its bottom left (an image of
/// it has it; a window letters it itself over the canvas, and shows it in the view's tab, and a sheet has it under its viewport). Its annotation `k` times the size it
/// is laid out at, its pens the line weights' at 1 : `n`.
/// What a plan is drawn for: a picture of it (titled with its name), a screen (where a dense drawing zoomed out is drawn
/// simplified), or paper (a sheet's viewport).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Out {
    Picture,
    Screen,
    Paper,
}

fn draw_plan(m: &Model, plan: impl Key, view: View, up: bool, k: f32, n: f64, out: Out) -> Drawing {
    let key = m.guid(plan);
    let d = draw_plan_among(m, key, view, up, k, n, out, true);
    // Its twin, which tests hold it to: every element looked at, the walls joined through an index of every wall.
    if crate::selfcheck::on(crate::selfcheck::Check::DrawPlan) {
        let every = regions::uncounted(|| draw_plan_among(m, key, view, up, k, n, out, false));
        let same = d.prims.len() == every.prims.len()
            && d.owners == every.owners
            && d.parts == every.parts
            && d.prims.iter().zip(&every.prims).all(|(a, b)| a.points() == b.points());
        assert!(same, "a plan drawn among the elements that may show in it isn't the plan drawn among every element");
    }
    d
}

/// [`draw_plan`] of plan `key`: with `among`, its passes look only at the elements that may show in it
/// ([`plan_elements`]), its walls joined through the model's lookup when it is made; else at every element, through an
/// index of every wall.
#[allow(clippy::too_many_arguments)]
fn draw_plan_among(m: &Model, key: Guid, view: View, up: bool, k: f32, n: f64, out: Out, among: bool) -> Drawing {
    let titled = out == Out::Picture;
    // The plan's own guid says what it is: its graphics, range, crop and annotation; its level is what it shows of the model.
    let level = m.plan_level(key).map_or(key, |l| m.guid(l));
    let index = match m.derived.made(&m.elements) {
        Some(_) if among => None,
        _ => Some(walls::Index::new(m)),
    };
    let index = index.as_ref();
    let mut d = Drawing::new(view);
    (d.k, d.paper, d.detail, d.weights) = (k, paper_of(n, view.scale), detail_of(m, key), m.line_weights().at(n));
    d.screen = out == Out::Screen;
    let look = Look::of(m, key);
    let shown = |id: Id| look.shows(id);
    d.pattern_styles = look.pattern_styles();
    // A ceiling plan looks up from its own cut, whatever box its floor plan follows.
    let mut range = if up { m.plan_range(key) } else { m.shown_range(key) };
    if up {
        range.cut = m.elevation(level) + CEILING_CUT;
        range.top = range.top.max(range.cut);
    }
    let mut components = crate::component_geometry::Components::new(m);
    let elements: Vec<(Id, &Element)> =
        if among { plan_elements(m, key, level, &range, up, &mut components) } else { m.elements.iter().map(|(id, e)| (*id, e)).collect() };
    let all = || elements.iter().map(|(id, e)| (id, *e));
    // The scans it sees, under all the rest; then its CAD drawings.
    if !up {
        scans(&mut d, m, &range, &look);
        cad_imports(&mut d, m, key, level, &look);
    }
<<<<<<< HEAD
    // Its images on the background layer, behind the model.
    images(&mut d, m, key, crate::raster::DrawLayer::Background, Some(&look));
||||||| 445c3dcfb
=======
    // A ceiling plan isn't cropped: the crop region is the floor plan's.
    let crop = m.shown_crop(key).filter(|_| !up);
    // Cropped, annotation shows whole while its anchor is inside the crop, and not at all outside it.
    let inside = |p: P2| crop.is_none_or(|[lo, hi]| (lo.0..=hi.0).contains(&p.0) && (lo.1..=hi.1).contains(&p.1));
    // Every room of the level is found among the same lines, which take each wall's joins and heights to find: once.
    let rooms = crate::rooms::Rooms::new(m);
    // Each room it shows: its region, or that it is redundant. Its colour is a fill of that region behind the model, as
    // Revit's colour fill is: under whatever stands in the room and under a floor's lines, and over a floor's solid fill.
    let mut bounded: std::collections::BTreeMap<Id, (Option<geom::Region>, bool)> = std::collections::BTreeMap::new();
    let under = d.prims.len();
    for (&id, e) in all().filter(|_| !up).filter(|(id, _)| shown(**id)) {
        let Element::Room(r) = e else { continue };
        if r.level != level || !inside(r.point) {
            continue;
        }
        // A frozen room has its boundary: the level's lines are found only for those that don't.
        let (region, redundant) = match &r.kept {
            Some(k) => (k.at(m.room_area).cloned(), false),
            // Two rooms can't share a space: the one placed later is left unbounded, Revit's redundant room.
            None => match rooms.loop_at(r.level, m.room_area, r.point) {
                Some(g) if rooms.before(r, &g).is_some() => (None, true),
                g => (g, false),
            },
        };
        if let (Some([red, green, blue]), Some(g)) = (m.room_colour(r), &region) {
            let rings: Vec<Vec<P2>> = std::iter::once(g.outer.clone()).chain(g.holes.iter().cloned()).collect();
            d.owner = Some(id);
            d.fill(&rings, Rgb(red, green, blue));
        }
        bounded.insert(id, (region, redundant));
    }
    let coloured = d.prims.len() > under;
>>>>>>> bim-par-upstream-moved-s1b
    // Floors whose tops it sees, from the cut plane down to the view depth: their outlines and their
    // openings', the holes shafts cut in them, and a sloped one's slope arrow. The ground first (toposolids, as their
    // building pads cut them), then the site's elements on it (`render/site.rs`), then the building's floors.
    for pass in 0..2 {
        if pass == 1 && !up {
            site::draw(&mut d, m, level, &elements, &shown);
        }
<<<<<<< HEAD
        for (&id, e) in all().filter(|_| !up).filter(|(id, _)| shown(**id)) {
            let cut;
            let f = match (pass, e) {
                (0, Element::Toposolid(t)) => {
                    cut = m.toposolid_cut(t);
                    &cut
                }
                (1, Element::Floor(f)) => f,
                _ => continue,
            };
            let top = m.floor_top(f);
            let (lo, hi) =
                f.boundary.iter().map(|q| top.at(*q)).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), z| (lo.min(z), hi.max(z)));
            if hi < range.depth || lo > range.cut {
                continue;
            }
            d.owner = Some(id);
            // Surface overrides also work on an unpatterned material and at coarse detail.
            let material = m.type_layers("floor", &f.type_name).first().and_then(|l| m.materials.get(&l.material));
            // In plan a shaped top is its outline: its patterns go over it whole, not plane by plane, or each plane's edge would
            // show as a seam through a fill (a terrain's thousands of them).
            let flat = (!f.shape.is_empty()).then(|| crate::model::Floor { shape: Default::default(), ..f.clone() });
            for (face, rise) in m.floor_slabs(flat.as_ref().unwrap_or(f)) {
                for piece in m.less_shafts(&face, rise).0 {
                    let replaced = override_patterns(&mut d, m, std::slice::from_ref(&piece), false, (f.pattern_origin, f.pattern_angle));
                    if !replaced
                        && d.detail == Detail::Fine
                        && let Some(x) = material
                    {
                        match x.surface_pattern.as_ref().and_then(|n| m.fill_patterns.get(n)) {
                            Some(p) => fill_pattern(
                                &mut d,
                                p,
                                std::slice::from_ref(&piece),
                                std::slice::from_ref(&piece),
                                x.surface_ink(FAINT),
                                (f.pattern_origin, f.pattern_angle),
                            ),
                            None => surface(&mut d, &piece, x.surface, x.surface_ink(FAINT)),
                        }
||||||| 445c3dcfb
        d.owner = Some(id);
        // Surface overrides also work on an unpatterned material and at coarse detail.
        let material = m.type_layers("floor", &f.type_name).first().and_then(|l| m.materials.get(&l.material));
        for (face, rise) in m.floor_slabs(f) {
            for piece in m.less_shafts(&face, rise).0 {
                let replaced = override_patterns(&mut d, m, std::slice::from_ref(&piece), false, (f.pattern_origin, f.pattern_angle));
                if !replaced
                    && d.detail == Detail::Fine
                    && let Some(x) = material
                {
                    match x.surface_pattern.as_ref().and_then(|n| m.fill_patterns.get(n)) {
                        Some(p) => fill_pattern(
                            &mut d,
                            p,
                            std::slice::from_ref(&piece),
                            std::slice::from_ref(&piece),
                            FAINT,
                            (f.pattern_origin, f.pattern_angle),
                        ),
                        None => surface(&mut d, &piece, x.surface, FAINT),
=======
        d.owner = Some(id);
        // Surface overrides also work on an unpatterned material and at coarse detail.
        let material = m.type_layers("floor", &f.type_name).first().and_then(|l| m.materials.get(&l.material));
        // The holes the voids of what is on its faces cut it with, where they are just under its top (T16b).
        let cut_by = slab_holes(m, id, crate::hosting::FaceRole::Top);
        for (face, rise) in m.floor_slabs(f) {
            for piece in less_holes(m.less_shafts(&face, rise).0, &cut_by) {
                let replaced = override_patterns(&mut d, m, std::slice::from_ref(&piece), false, (f.pattern_origin, f.pattern_angle));
                if !replaced
                    && d.detail == Detail::Fine
                    && let Some(x) = material
                {
                    match x.surface_pattern.as_ref().and_then(|n| m.fill_patterns.get(n)) {
                        Some(p) => fill_pattern(
                            &mut d,
                            p,
                            std::slice::from_ref(&piece),
                            std::slice::from_ref(&piece),
                            FAINT,
                            (f.pattern_origin, f.pattern_angle),
                        ),
                        None => surface(&mut d, &piece, x.surface, FAINT),
>>>>>>> bim-par-upstream-moved-s1b
                    }
                }
            }
<<<<<<< HEAD
            for ring in std::iter::once(&f.boundary).chain(&f.openings) {
                d.line(ring, BY_CATEGORY, FAINT, true);
            }
            // A shaped one's creases: the edges of each of its planes, as thin as its outline; or, drawn as a toposolid is, its
            // contours.
            if f.contours > 0.0 {
                if !f.contours_hidden {
                    contours(&mut d, m, f);
                }
            } else if !f.shape.is_empty() {
                for (loops, _) in m.shape_planes(f).unwrap_or_default() {
                    for ring in &loops {
                        d.line(ring, BY_CATEGORY, FAINT, true);
                    }
||||||| 445c3dcfb
        }
        for ring in std::iter::once(&f.boundary).chain(&f.openings) {
            d.line(ring, BY_CATEGORY, FAINT, true);
        }
        // A shaped one's creases: the edges of each of its planes, as thin as its outline.
        if !f.shape.is_empty() {
            for (loops, _) in m.shape_planes(f).unwrap_or_default() {
                for ring in &loops {
                    d.line(ring, BY_CATEGORY, FAINT, true);
=======
        }
        for ring in std::iter::once(&f.boundary).chain(&f.openings).chain(&cut_by) {
            d.line(ring, BY_CATEGORY, FAINT, true);
        }
        // A shaped one's creases: the edges of each of its planes, as thin as its outline.
        if !f.shape.is_empty() {
            for (loops, _) in m.shape_planes(f).unwrap_or_default() {
                for ring in &loops {
                    d.line(ring, BY_CATEGORY, FAINT, true);
>>>>>>> bim-par-upstream-moved-s1b
                }
            }
            holes(&mut d, m, &m.floor_slabs(f));
            if let Some([tail, head]) = f.arrow.filter(|_| f.slope != 0.0) {
                slope_arrow(&mut d, tail, head, f.slope);
            }
        }
    }
<<<<<<< HEAD
    // The Parking subcategories the view hides, by the names its family's symbols give them.
    let parking_hidden: Vec<String> = {
        let g = crate::graphics::graphics_of(m, key).map_or_else(Default::default, |g| g.resolved(m).into_owned());
        [("parkingline", crate::family::site::STALL_LINES), ("parkingmarking", crate::family::site::MARKINGS)]
            .into_iter()
            .filter(|(k, _)| g.hides(k))
            .map(|(_, n)| m.language.word(n).to_string())
            .collect()
    };
||||||| 445c3dcfb
=======
    if coloured {
        d.solid_fills_under(under);
    }
>>>>>>> bim-par-upstream-moved-s1b
    // Components it sees, in projection, as Revit draws furniture: whole while any of one is under
    // the cut plane and over the view depth; and the symbols of those on its level.
    for (&id, e) in all().filter(|(id, _)| shown(**id)) {
        let Element::Component(c) = e else { continue };
        let mut pieces = components.pieces(c);
        d.owner = Some(id);
        if !up && !pieces.is_empty() {
            let (bottom, top) = components.heights(c);
            if bottom < range.cut && top > range.depth {
<<<<<<< HEAD
                component(&mut d, m, e, &pieces);
||||||| 445c3dcfb
                component(&mut d, m, &pieces);
=======
                // Its forms the plan's Visibility Settings leave out (F8) aren't drawn, nor hide what is under them.
                pieces.retain(|p| plan_draws(p, d.detail, range.cut));
                component(&mut d, m, &pieces);
>>>>>>> bim-par-upstream-moved-s1b
            }
        }
<<<<<<< HEAD
        // Its symbols are annotation of its level: in that level's plan and ceiling plan, whatever height its forms reach; each
        // at the detail levels it says (none, all but Coarse).
        if c.level == level {
            let mut shown = m.component_marks_styled(c, d.detail);
            // A parking space's stall lines and markings, each a subcategory a view hides apart (Revit's Parking).
            if !parking_hidden.is_empty() && crate::carpark::is_bay(m, c) {
                shown.retain(|(_, sub)| sub.as_deref().is_none_or(|s| !parking_hidden.iter().any(|h| h == s)));
            }
            family_marks(&mut d, m, e, &shown);
||||||| 445c3dcfb
        // Its symbols are annotation of its level: in that level's plan and ceiling plan, whatever height its forms reach.
        if c.level == level && d.detail != Detail::Coarse {
            marks(&mut d, &m.component_marks(c));
=======
        // Its symbols are annotation of its level: in that level's plan and ceiling plan, whatever height its forms reach, at
        // the detail levels their Visibility Settings say (Medium and Fine, unless they say).
        if c.level == level {
            let shown = m.component_marks_in(c, d.detail);
            marks(&mut d, &shown);
>>>>>>> bim-par-upstream-moved-s1b
        }
    }
    // Walls and columns below the cut plane, as seen from it; past the bottom, faint.
    for (id, o, top) in seen_below(m, &elements, &range, &look, index).into_iter().filter(|_| !up) {
        d.owner = Some(id);
        override_patterns(&mut d, m, std::slice::from_ref(&o), false, (P2(0.0, 0.0), 0.0));
        let ink = if top > range.bottom - TOL { INK } else { FAINT };
        d.line(&o, BY_CATEGORY, ink, true);
        // A door or window rising past a wall's top notches it: the notch's sides, seen from above.
        if matches!(m.elements.get(id), Some(Element::Wall(_))) {
            for side in walls::notches(m, id) {
                d.line(&side, BY_CATEGORY, ink, false);
            }
        }
    }
    // A curtain wall's panels and mullions the plan sees and does not cut: below its cut plane, or over a ceiling plan's.
    curtain_wall::seen(&mut d, m, &elements, &range, &look, up);
    // A run's centre line, faint and dashed, where it is seen but not cut: Revit's mark of a beam, and where to pick it.
    for (&id, e) in all().filter(|_| !up).filter(|(id, _)| shown(**id)) {
        let Some(g) = m.run_geom(e).filter(|g| !g.vertical()) else { continue };
        let (lo, hi) = g.z_span();
        let seen = range.depth - TOL < hi && hi <= range.cut;
        let over = range.cut < lo && lo <= range.top;
        if seen || over {
            d.owner = Some(id);
            let pts = [P2(g.a[0], g.a[1]), P2(g.b[0], g.b[1])].iter().map(|p| d.view.px(*p)).collect();
            let dash = d.dash(&[14.0, 5.0]);
            d.stroke(pts, BY_CATEGORY, FAINT, dash, false);
        }
    }
    // Looking up from its cut, a reflected ceiling plan sees the beams and columns over it, up to the ceilings: their outlines,
    // in projection. One over a ceiling it lies above is hidden by that ceiling.
    if up {
        let ceilings: Vec<(f64, &Ceiling)> = all()
            .filter(|(id, _)| shown(**id))
            .filter_map(|(_, e)| match e {
                Element::Ceiling(c) => Some((m.elevation(c.level) + c.offset, c)),
                _ => None,
            })
            .filter(|(z, _)| range.cut < *z && *z <= range.top)
            .collect();
        for (&id, e) in all().filter(|(id, _)| shown(**id)) {
            if !matches!(e, Element::Beam(_)) && e.column().is_none() {
                continue;
            }
            let Some((outline, bottom, _)) = stands(m, id, e, index) else { continue };
            if !(range.cut < bottom && bottom <= range.top) || outline.is_empty() {
                continue;
            }
            let mid = outline.iter().fold(P2(0.0, 0.0), |s, p| s + *p) * (1.0 / outline.len() as f64);
            let hidden = ceilings
                .iter()
                .any(|(z, c)| *z <= bottom + TOL && geom::contains(&c.boundary, mid) && !c.openings.iter().any(|o| geom::contains(o, mid)));
            if !hidden {
                d.owner = Some(id);
                d.line(&outline, BY_CATEGORY, INK, true);
            }
        }
    }
    d.part(Part::Cut);
    let outlines = cut_outlines(m, &elements, range.cut, &look, index);
    // Poché first, then the outlines over it, but for where walls meet at their joins: only the edge
    // of their union is inked (`cut_edges`). The union is filled first, as one for each colour the
    // view fills them in, so no seam shows where two fills meet.
    // What a link builds is filled apart, for [`Drawing::linked_under`] to put under the project's.
    let (under, own): (Vec<_>, Vec<_>) = outlines.iter().partition(|(id, _)| crate::link::is_linked(*id));
    for (group, owner) in [(under, Some(crate::link::UNION)), (own, None)] {
        d.owner = owner;
<<<<<<< HEAD
        for ((color, half), rings) in cut_unions(&look, group.into_iter().map(|(id, o)| (*id, o.clone()))) {
            d.halftone_next(half);
||||||| 445c3dcfb
        for (color, rings) in cut_unions(&look, group.into_iter().map(|(id, o)| (*id, o.clone()))) {
=======
        for (color, rings) in cut_unions(
            &look,
            group
                .into_iter()
                .filter(|(id, _)| m.elements.get(*id).is_none_or(|e| m.column_holes(e).is_empty()))
                .map(|(id, o)| (*id, o.clone())),
        ) {
>>>>>>> bim-par-upstream-moved-s1b
            d.fill(&rings, color);
        }
        d.halftone_next(false);
    }
    // At coarse detail walls are paper between their two lines: their union is papered as one first, so the poché under it
    // shows through no seam where two walls' own fills meet at a join.
    if d.detail == Detail::Coarse {
        d.owner = None;
        let walls = outlines.iter().filter(|(id, _)| m.wall(*id).is_some() && !crate::link::is_linked(*id)).map(|(id, o)| (*id, o.clone()));
        for (_, rings) in cut_unions(&look, walls) {
            d.fill(&rings, PAPER);
        }
    }
    // One fill per wall or column: in one even-odd fill, overlapping walls would cancel out.
    for (id, o) in &outlines {
        d.owner = Some(*id);
<<<<<<< HEAD
        let rings = std::slice::from_ref(o);
        let wall_type = match m.elements.get(*id) {
            Some(Element::Wall(w)) => m.types.wall.get(&w.type_name),
            _ => None,
        };
||||||| 445c3dcfb
        let rings = std::slice::from_ref(o);
=======
        let rings: Vec<_> = std::iter::once(o.clone()).chain(m.elements.get(*id).map(|e| m.column_holes(e)).unwrap_or_default()).collect();
        // `fill` unions same-winding pieces. Subtract holes before filling so the
        // visible material and the pickable material remain the same.
        let pieces = rings.iter().skip(1).fold(vec![o.clone()], |pieces, hole| walls::minus(&pieces, hole));
>>>>>>> bim-par-upstream-moved-s1b
        if pattern_style(&d, true).is_some() {
<<<<<<< HEAD
            d.fill(rings, PAPER);
            override_patterns(&mut d, m, rings, true, (P2(0.0, 0.0), 0.0));
        } else if let Some(t) = wall_type.filter(|_| d.detail == Detail::Coarse) {
            // A wall at coarse detail is its two lines, as Revit's, filled only with its type's Coarse Scale Fill Pattern
            // in its colour.
            d.fill(rings, PAPER);
            if let Some(p) = t.coarse_fill.as_ref().and_then(|n| m.fill_patterns.get(n)) {
                let [r, g, b] = t.coarse_color;
                fill_pattern(&mut d, p, rings, rings, Rgb(r, g, b), (P2(0.0, 0.0), 0.0));
            }
||||||| 445c3dcfb
            d.fill(rings, PAPER);
            override_patterns(&mut d, m, rings, true, (P2(0.0, 0.0), 0.0));
=======
            d.fill(&pieces, PAPER);
            override_patterns(&mut d, m, &rings, true, (P2(0.0, 0.0), 0.0));
>>>>>>> bim-par-upstream-moved-s1b
        } else {
            d.fill(&pieces, POCHE);
        }
    }
    // A wall's lines stop where an opening the plan cuts leaves it: Revit's wall is cut by its openings, its face lines ending at
    // the jambs (the opening draws them, in the wall's cut pen).
    let gaps = opening_gaps(m, all().map(|(id, e)| (*id, e)), range.cut, &shown);
    // Revit's Wall Join Display, at coarse detail: with "Clean same type wall joins", two walls of two types show the line
    // where they meet, unless their join is set to Clean Join.
    let apart = d.detail == Detail::Coarse && look.same_type_joins();
    let cleans = |a: Id, b: Id| {
        let (Some(x), Some(y)) = (m.wall(a), m.wall(b)) else { return true };
        let (ga, gb) = (m.guid(a), m.guid(b));
        !apart
            || x.type_name == y.type_name
            || m.wall_joins.iter().any(|j| {
                j.display == crate::model::JoinDisplay::Clean
                    && j.ends.iter().all(|(g, _)| *g == ga || *g == gb)
                    && j.ends[0].0 != j.ends[1].0
            })
    };
    for (id, runs) in cut_edges(&outlines, 1.0 / d.view.scale, &cleans) {
        d.owner = Some(id);
        let own = gaps.get(&id).map_or(&[][..], Vec::as_slice);
        for run in runs {
            ink_cut_around(&mut d, &run, own);
        }
    }
    for (id, _) in &outlines {
        let holes = m.elements.get(*id).map(|e| m.column_holes(e)).unwrap_or_default();
        if !holes.is_empty() {
            d.owner = Some(*id);
            for hole in &holes {
                d.line(hole, Pen::HEAVY, INK, true);
            }
        }
    }
    // A compound wall's layers: each its material's cut pattern where it's wide enough to hold it,
    // else lighter where it isn't the wall's structure; a thin line between each two. A column the plan cuts stands in the wall's
    // way: its poche is solid, so the layers stop at its outline.
    let columns: Vec<&[P2]> =
        outlines.iter().filter(|(id, _)| m.elements.get(*id).is_some_and(|e| e.column().is_some())).map(|(_, o)| o.as_slice()).collect();
    for (&id, e) in all() {
        let Element::Wall(w) = e else { continue };
        let layers = m.type_layers("wall", &w.type_name);
        if !m.spans(w, range.cut) || !shown(id) || crate::curtain::is_curtain(m, w) {
            continue;
        }
        d.owner = Some(id);
        let geometry = walls::layer_geometry(m, id, index);
        // A join set not to clean up shows the line its walls butt on, at any detail and whatever the walls are made of.
        for line in geometry.butts() {
            for part in lines_outside_columns(line, &columns) {
                d.line(&part, BY_CATEGORY, INK, false);
            }
        }
        if layers.is_empty() || d.detail == Detail::Coarse {
            continue;
        }
        let along = (w.end - w.start).unit();
        for (k, layer) in layers.iter().enumerate() {
            let room = layer.thickness * d.view.scale;
            for piece in outside_columns(geometry.bands(k).to_vec(), &columns) {
                cut_layer(&mut d, m, layer, &piece, along, room);
            }
        }
        // The lines between the layers are detail, as the hatching is: a cut's weight is its outline's.
        d.part(Part::Pattern);
        for line in geometry.interfaces() {
            for part in lines_outside_columns(line, &columns) {
                d.line(&part, Pen::PROJECTION, INK, false);
            }
        }
        d.part(Part::Cut);
    }
    // What the view's Visibility/Graphics says, as its template has it: the subcategories it hides.
    let graphics = crate::graphics::graphics_of(m, key).map_or_else(Default::default, |g| g.resolved(m).into_owned());
    for (&id, e) in all() {
        // The opening is the wall's: with neither the wall nor the opening shown, there is nothing to leave a gap in.
        if let Element::Door(o) | Element::Window(o) = e
            && let Some(w) = m.wall(o.host)
            && m.spans(w, range.cut)
            && (shown(id) || m.elements.id(o.host).is_some_and(shown))
        {
            d.owner = Some(id);
<<<<<<< HEAD
            // Its jambs are its wall's own outline where the wall is drawn.
            opening(&mut d, m, e, o, w, range.cut, shown(id), m.elements.id(o.host).filter(|wall| shown(*wall)));
||||||| 445c3dcfb
            opening(&mut d, m, e, o, w, range.cut, shown(id));
=======
            opening(&mut d, m, e, o, w, range.cut, shown(id), &|sub| graphics.hides(sub));
        }
        // A component on one of a wall's faces whose voids cut it (T16b): the wall cleared where the cut plane passes through
        // them, as a door's voids clear it. The hole is the wall's: the component hidden, it is still there.
        if let Element::Wall(w) = e
            && shown(id)
            && m.spans(w, range.cut)
        {
            for (by, voids) in m.hosted_voids(id) {
                d.owner = Some(by).filter(|c| shown(*c));
                let past = 3.0 / d.view.scale;
                wall_voids(&mut d, &Axis::of(w), walls::faces(m, w), past, &voids, range.cut);
            }
>>>>>>> bim-par-upstream-moved-s1b
        }
    }
    // A wall opening or an embedded curtain wall: the gap it cuts between the wall's faces, its jambs the wall's outline there.
    for (wall, _) in walls_with_other_cuts(m, range.cut, &shown) {
        let Some(w) = m.wall(wall) else { continue };
        let (axis, (ext, int)) = (Axis::of(w), walls::faces(m, w));
        d.owner = Some(wall);
        for (g0, g1) in other_gaps_at(m, wall, range.cut) {
            let gap: Vec<P2> = axis.points(g0, g1, int).into_iter().chain(axis.points(g1, g0, ext)).collect();
            d.fill(&[gap], PAPER);
            for s in [g0, g1] {
                d.line(&[axis.at(s, int), axis.at(s, ext)], BY_CATEGORY, INK, false);
            }
        }
    }
    // A curtain wall's panels and mullions the plan cuts, and the wall's own extents for the cursor.
    curtain_wall::cut(&mut d, m, &elements, &range, &look, up);
    d.part(Part::Projection);
    // How the view shows a stair's parts: its subcategories, each hidden or overridden, and the plan display it may set.
    let stair_subs = StairSubs::of(m, key);
    // Rooms > Reference and Site's three origins: off unless the view shows them.
    let reference = !graphics.hides("roomreference");
    // Bars seen from above that lie where another was drawn (a column's stirrups, up its height) are drawn once.
    let mut bars_seen: std::collections::HashSet<Vec<(i64, i64)>> = std::collections::HashSet::new();
    // The reference planes' names lettered so far, among every upright plane's trace: one crowded goes elsewhere.
    let mut lettered = Lettered::default();
    for (&id, e) in all().filter(|(id, _)| shown(**id)) {
        if let Element::RefPlane(rp) = e
            && rp.upright()
        {
            let (a, b) = (P2(rp.start[0], rp.start[1]), P2(rp.end[0], rp.end[1]));
            if let Some((a, b)) = crop.map_or(Some((a, b)), |[lo, hi]| clip(a, b, lo, hi)) {
                lettered.traces.push((id, d.view.px(a), d.view.px(b)));
            }
        }
    }
    let mut room_labels = Vec::new();
    for (&id, e) in all().filter(|(id, _)| shown(**id)) {
        d.owner = Some(id);
        match e {
            // An upright reference plane, in every plan, a dashed line along it (cropped as a grid is); one that isn't upright
            // has no line in plan.
            Element::RefPlane(rp) if rp.upright() => {
                let (a, b) = (P2(rp.start[0], rp.start[1]), P2(rp.end[0], rp.end[1]));
                if let Some((a, b)) = crop.map_or(Some((a, b)), |[lo, hi]| clip(a, b, lo, hi)) {
                    d.dashed(&[a, b], Pen::FINE, REFERENCE_PLANE, false);
                    plane_name(&mut d, a, b, &rp.name, &mut lettered);
                }
            }
            // Cropped, a grid stops at the crop's edge, with its bubbles there.
            Element::Grid(g) => {
                if let Some((a, b)) = crop.map_or(Some((g.start, g.end)), |[lo, hi]| clip(g.start, g.end, lo, hi)) {
                    grid(&mut d, a, b, &g.name);
                }
            }
            Element::Room(r) if r.level == level && inside(r.point) && !up => {
                // Its region was found for its colour, which is drawn behind the model.
                let (region, redundant) = bounded.remove(&id).unwrap_or_default();
                let area = region.as_ref().map_or_else(
                    || m.language.word(if redundant { msg!("REDUNDANT") } else { msg!("NOT ENCLOSED") }).to_string(),
                    |g| {
                        let (area, unit) = m.units.area(g.area());
                        format!("{area:.2} {unit}")
                    },
                );
                // Its reference, as Revit's: a cross from the point it was placed at, out along the diagonals to its boundary
                // (the square an unbounded room covers), the room's own lines, so a click on it picks the room.
                if reference {
                    let square;
                    let (outer, holes): (&[P2], &[Vec<P2>]) = match &region {
                        Some(g) => (&g.outer, &g.holes),
                        None => {
                            square = crate::model::unbounded_square(r.point);
                            (&square, &[])
                        }
                    };
                    let edges = || geom::ring_edges(outer).chain(holes.iter().flat_map(|h| geom::ring_edges(h)));
                    for dir in [P2(1.0, 1.0), P2(-1.0, 1.0), P2(-1.0, -1.0), P2(1.0, -1.0)] {
                        if let Some(end) = geom::ray_hit(r.point, dir, edges()) {
                            d.stroke(vec![d.view.px(r.point), d.view.px(end)], BY_CATEGORY, INK, None, false);
                        }
                    }
                }
                let (x, y) = d.view.px(r.point);
                let from = d.prims.len();
                d.text(&r.name, (x, y - 16.0), 13.0, INK);
                d.text(&r.number, (x, y), 10.0, INK);
                d.text(&area, (x, y + 14.0), 10.0, INK);
                d.grow(from, (x, y));
                if let Some(bounds) = text_bounds(&d.prims[from..]) {
                    room_labels.push(bounds);
                }
            }
            // A shaft the plane cuts: its outline, and a cross.
            Element::Shaft(sh) => {
                let (bottom, top) = m.span(sh.level, sh.base_offset, sh.top_level, sh.height);
                if bottom <= range.cut && range.cut < top {
                    shaft(&mut d, &sh.boundary);
                }
            }
            // Over the cut plane, under the view range's top: its outline, and its tiles.
            Element::Ceiling(c) if up => {
                let z = m.elevation(c.level) + c.offset;
                if range.cut < z && z <= range.top {
                    ceiling(&mut d, m, id, c);
                }
            }
            _ if up => {}
            // A mass the plane passes through: its outline, dashed.
            Element::Mass(ms) if m.mass_cut_by(ms, range.cut) => d.dashed(&m.mass_outline(ms, range.cut), BY_CATEGORY, MASS, true),
<<<<<<< HEAD
            Element::Stair(st) => stair(&mut d, m, st, m.guid(level), &range),
            Element::Ramp(r) => ramp(&mut d, m, r, m.guid(level), &range),
||||||| 445c3dcfb
            Element::Stair(st) => stair(&mut d, m, st, level),
            Element::Ramp(r) => ramp(&mut d, m, r, level),
=======
            Element::Stair(st) => stair(&mut d, m, st, level, &stair_subs),
            Element::Ramp(r) => ramp(&mut d, m, r, level),
>>>>>>> bim-par-upstream-moved-s1b
            Element::Railing(rl) if m.level_of(e) == Some(level) => railing(&mut d, m, rl, range.cut),
            Element::PropertyLine(pl) if pl.level == level => property_outline(&mut d, pl),
            // A room separation line: a thin line, on its own level's plan only.
            Element::RoomSeparator(rs) if rs.level == level => {
                let pts = vec![d.view.px(rs.start), d.view.px(rs.end)];
                d.stroke(pts, BY_CATEGORY, INK, None, false);
            }
            Element::Roof(r) if r.level == level => roof(&mut d, m, id, r),
            // Overhead, from below: its edges, round its courtyards too, dashed, while its eaves are under
            // the view range's top.
            Element::Roof(r) => {
                let eave = m
                    .roof_faces(r)
                    .into_iter()
                    .flatten()
                    .flat_map(|(loops, p)| loops.into_iter().flatten().map(move |q| p.at(q)))
                    .fold(f64::INFINITY, f64::min);
                if range.cut < eave && eave <= range.top {
                    for ring in std::iter::once(&m.roof_outline(r)).chain(&r.courtyards) {
                        let pts = ring.iter().map(|p| d.view.px(*p)).collect();
                        let dash = d.dash(&DASHED);
                        d.stroke(pts, BY_CATEGORY, INK, dash, true);
                    }
                }
            }
            // A reinforcing bar of this level: solid where the cut plane is over its lowest point, dashed over the plane and under
            // the view range's top.
            Element::Rebar(rb) if m.level_of(e) == Some(level) => {
                let base = m.elevation(level);
                let lo = rb.path.iter().map(|p| base + p[2]).fold(f64::INFINITY, f64::min);
                if lo <= range.cut {
                    bar_in_plan(&mut d, rb, false, &mut bars_seen);
                } else if lo <= range.top {
                    bar_in_plan(&mut d, rb, true, &mut bars_seen);
                }
            }
            // Overhead too: a run over the cut plane and under the view range's top, dashed.
            crate::model::run_arm!(_) => {
                if m.run_geom(e).is_some_and(|g| range.cut < g.z_span().0 && g.z_span().0 <= range.top) {
                    let pts = crate::runs::outline_in(m, id, index).iter().map(|p| d.view.px(*p)).collect();
                    let dash = d.dash(&DASHED);
                    d.stroke(pts, BY_CATEGORY, INK, dash, true);
                }
            }
            _ => {}
        }
    }
<<<<<<< HEAD
    // Its images on the foreground layer, in front of the model.
    images(&mut d, m, key, crate::raster::DrawLayer::Foreground, Some(&look));
||||||| 445c3dcfb
=======
    // Property text waits for room bounds, independent of element creation order. Hidden,
    // other-level and cropped-out room tags never take space here.
    room_labels.sort_by(|a, b| b[3].total_cmp(&a[3]));
    for (&id, e) in all().filter(|_| !up).filter(|(id, _)| shown(**id)) {
        if let Element::PropertyLine(pl) = e
            && pl.level == level
        {
            d.owner = Some(id);
            property_label(&mut d, m, pl, &room_labels);
        }
    }
>>>>>>> bim-par-upstream-moved-s1b
    d.model_under_regions(None);
    // Regions replace model backgrounds; non-masking ones retain the visible model foreground.
    for (&id, e) in all().filter(|_| !up).filter(|(id, _)| shown(**id)) {
        if let Element::FilledRegion(r) = e
            && m.annotation_in(e, key)
        {
            d.owner = Some(id);
            filled_region(&mut d, m, r);
        }
    }
    // Site's three origins, where the view shows them.
    origin_marks(&mut d, m, |c| !graphics.hides(c), |q: [f64; 3]| Some(P2(q[0], q[1])).filter(|p| inside(*p)));
    // Annotation last, over the model; sections and elevations show on every plan. A floor plan's
    // annotation is its own.
    for (&id, e) in all().filter(|(id, _)| shown(**id)) {
        d.owner = Some(id);
        match e {
            Element::Dimension(_)
            | Element::Tag(_)
            | Element::Text(_)
            | Element::Spot(_)
            | Element::DetailLine(_)
            | Element::DetailGroup(_)
            | Element::RepeatingDetail(_)
                if up => {}
            Element::Dimension(dm) if m.annotation_in(e, key) && inside(dm.at) => dimension(&mut d, m, dm),
            Element::Tag(t)
                if m.annotation_in(e, key)
                    && m.elements.id(t.host).is_some_and(shown)
                    && m.anchor(t.host).is_some_and(|a| inside(a + t.offset)) =>
            {
                tag(&mut d, m, t, &rooms)
            }
            // A circuit, on the plan of its board's level, which is none of an annotation's own views.
            Element::Circuit(c) if !up && m.level_of(e) == Some(level) => circuit_mark(&mut d, m, c),
            Element::Text(n) if m.annotation_in(e, key) && inside(n.at) => note(&mut d, m, n),
            Element::DetailLine(l) if m.annotation_in(e, key) => detail_line(&mut d, m, l),
            Element::DetailGroup(g) if m.annotation_in(e, key) => detail_group(&mut d, m, g),
            Element::RepeatingDetail(r) if m.annotation_in(e, key) => r.groups().iter().for_each(|g| detail_group(&mut d, m, g)),
            Element::Spot(sp) if sp.slope && m.annotation_in(e, key) && inside(sp.at) => slope_mark(&mut d, sp.at, m.spot_slope(sp)),
            Element::Spot(sp) if sp.coordinate && m.annotation_in(e, key) && inside(sp.at) => spots::spot_coordinate(&mut d, m, sp),
            Element::Spot(sp) if m.annotation_in(e, key) && inside(sp.at) => spot_mark(&mut d, view.px(sp.at), m.spot_reads(sp), m.units),
            // A section's line is cropped as a line is.
            Element::Section(v) => section_mark(&mut d, v),
<<<<<<< HEAD
            Element::Elevation(v) if inside(v.start + (v.end - v.start) * 0.5) => elevation_mark(&mut d, v),
            // A camera isn't drawn on a plan, as Revit's: only while its view is selected (`camera_marks`).
||||||| 445c3dcfb
            Element::Elevation(v) if inside(v.start + (v.end - v.start) * 0.5) => elevation_mark(&mut d, v),
            // A camera stands on its level's plan: a symbol at its eye, and a line to what it looks at.
            Element::View3D(v) if !up && v.camera.is_some_and(|c| m.camera_level(c.eye[2]) == m.elements.id(level)) => {
                camera_mark(&mut d, v)
            }
=======
            Element::Elevation(v) if inside(crate::elevation::mark(v)) => elevation_mark(&mut d, v),
            // A camera stands on its level's plan: a symbol at its eye, and a line to what it looks at.
            Element::View3D(v) if !up && v.camera.is_some_and(|c| m.camera_level(c.eye[2]) == m.elements.id(level)) => {
                camera_mark(&mut d, v)
            }
>>>>>>> bim-par-upstream-moved-s1b
            _ => {}
        }
    }
    // Grids stop at the crop's edge on their own, and annotation is whole or not there: the rest is cut.
    if let Some([lo, hi]) = crop {
        let (a, b) = (d.view.px(lo), d.view.px(hi));
        d.crop((a.0.min(b.0), a.1.min(b.1)), (a.0.max(b.0), a.1.max(b.1)), |o| {
            o.and_then(|id| m.elements.get(id)).is_some_and(|e| {
                matches!(
                    e,
                    Element::Grid(_)
                        | Element::Room(_)
                        | Element::Dimension(_)
                        | Element::Tag(_)
                        | Element::Circuit(_)
                        | Element::Text(_)
                        | Element::Spot(_)
                        | Element::Elevation(_)
                )
            })
        });
    }
    d.owner = None;
<<<<<<< HEAD
    d.by_category(|o| style_of(m, o));
    d.dress(&look);
||||||| 445c3dcfb
    d.by_category(|o| style_of(m, o));
    look.dress(&mut d);
=======
    d.by_category(|o, sub| style_of(m, o, sub));
    look.dress(&mut d);
>>>>>>> bim-par-upstream-moved-s1b
    if let Some(g) = crate::graphics::graphics_of(m, key) {
        linework(&mut d, m, &g.linework);
    }
    d.weigh(|o| annotates(m, o));
    if titled {
        let mut title = m.view_name(key).map_or_else(String::new, str::to_string);
        if up {
            title = format!("{title} ({})", m.language.word("Ceiling Plan"));
        }
        let at = (24.0 + font::width(&title, 16.0) / 2.0, view.height as f32 - 26.0);
        d.text_turned(&title, at, 16.0, 0.0, INK);
    }
    d
}

/// A line of a family `e`'s (a door's, a window's, a component's), of its subcategory `sub` where it has one: in the project's Object Style of
/// `Category/Subcategory` (its cut pen where `cut`, else its projection pen; its colour and its line pattern), each as far as it
/// says one; else in its category's pen as a family's lines are.
fn family_line(d: &mut Drawing, m: &Model, e: &Element, sub: Option<&str>, pts: &[P2], cut: bool, closed: bool) {
    let Some(style) = sub.and_then(|s| m.subcategory_style(crate::graphics::category_of(m, e), s)) else {
        return d.line(pts, BY_CATEGORY, INK, closed);
    };
    let pen = (if cut { style.cut } else { style.projection }).unwrap_or(BY_CATEGORY);
    let color = style.color.unwrap_or([INK.0, INK.1, INK.2]);
    let line = crate::lines::LineStyle { pen, color, pattern: style.pattern.clone() };
    let px = pts.iter().map(|p| d.view.px(*p)).collect();
    d.styled(m, &line, px, closed);
}

/// [`marks`] of a family `e`'s (a door's, a window's, a component's): each in the subcategory of the symbol it came from
/// ([`family_line`]).
fn family_marks(d: &mut Drawing, m: &Model, e: &Element, marks: &[crate::family::Marked]) {
    use crate::family::Mark;
    for (mark, sub) in marks {
        match mark {
            Mark::Line(pts) => family_line(d, m, e, sub.as_deref(), pts, false, false),
            Mark::Label { at, height, text, align } => {
                for line in crate::family::lettering(text, *at, *height, *align) {
                    family_line(d, m, e, sub.as_deref(), &line, false, false);
                }
            }
            dot => self::marks(d, std::slice::from_ref(dot)),
        }
    }
}

/// A family's plan marks, in the model's axes: its lines and lettering in the category's pen, its dots solid ink.
fn marks(d: &mut Drawing, marks: &[crate::family::Mark]) {
    use crate::family::Mark;
    for mark in marks {
        match mark {
            Mark::Line(pts) => d.line(pts, BY_CATEGORY, INK, false),
            Mark::Label { at, height, text, align } => {
                for line in crate::family::lettering(text, *at, *height, *align) {
                    d.line(&line, BY_CATEGORY, INK, false);
                }
            }
            Mark::Dot { centre, radius } => {
                const SIDES: usize = 24;
                let ring = (0..SIDES)
                    .map(|k| {
                        let (s, c) = (std::f64::consts::TAU * k as f64 / SIDES as f64).sin_cos();
                        P2(centre.0 + radius * c, centre.1 + radius * s)
                    })
                    .collect::<Vec<_>>();
                d.fill(&[ring], INK);
            }
        }
    }
}

/// Whether a plan at `detail` cutting at height `cut` draws `p`, as its form's Visibility Settings say (F8): where it has
/// none, always.
fn plan_draws(p: &crate::family::Piece, detail: Detail, cut: f64) -> bool {
    p.vis.is_none_or(|v| v.in_plan(detail, p.bottom < cut && cut < p.top))
}

/// A component seen from above: each of its forms' outlines, but where a higher form covers it (a
/// table's top over its legs).
fn component(d: &mut Drawing, m: &Model, e: &Element, pieces: &[crate::family::Piece]) {
    // Only the forms a plan at its detail level draws, as their Visibility Settings say.
    let kept: Vec<crate::family::Piece>;
    let pieces = if pieces.iter().all(|p| p.in_plan(d.detail)) {
        pieces
    } else {
        kept = pieces.iter().filter(|p| p.in_plan(d.detail)).cloned().collect();
        &kept
    };
    if pattern_style(d, false).is_some() {
        for p in pieces {
            let own = p.holes.iter().fold(vec![p.outline.clone()], |rings, h| walls::minus(&rings, h));
            let visible = pieces.iter().filter(|q| q.top > p.top + 1e-6).fold(own, |rings, q| walls::minus(&rings, &q.outline));
            override_patterns(d, m, &visible, false, (P2(0.0, 0.0), 0.0));
        }
    }
    for (i, p) in pieces.iter().enumerate() {
        // Its outline and the holes in it (a sweep round a closed path).
        for (a, b) in std::iter::once(&p.outline).chain(&p.holes).flat_map(|r| geom::ring_edges(r)) {
            let len = a.dist(b);
            if len < 1e-9 {
                continue;
            }
            let u = (b - a) * (1.0 / len);
            let mut hidden: Vec<(f64, f64)> = pieces
                .iter()
                .enumerate()
                .filter(|(j, q)| *j != i && q.top > p.top + 1e-6)
                .flat_map(|(_, q)| solids::crossings(&q.outline, a, u))
                .map(|(s0, s1)| (s0.max(0.0), s1.min(len)))
                .filter(|(s0, s1)| s1 > s0)
                .collect();
            hidden.sort_by(|x, y| x.0.total_cmp(&y.0));
            let mut at = 0.0;
            for (s0, s1) in hidden {
                if s0 > at {
                    family_line(d, m, e, p.subcategory.as_deref(), &[a + u * at, a + u * s0], false, false);
                }
                at = f64::max(at, s1);
            }
            if at < len {
                family_line(d, m, e, p.subcategory.as_deref(), &[a + u * at, b], false, false);
            }
        }
    }
}

/// The outlines of the holes shafts cut in a floor's or a ceiling's slabs.
/// The holes in plan that the voids of the components on face `seen` of floor, ceiling or roof `id` cut it with
/// ([`Model::hosted_voids`]): each void's slice a millimetre inside that face, under its middle, which is what a plan looking
/// at that face sees of it. None where nothing on its faces has voids that reach that far.
fn slab_holes(m: &Model, id: Id, seen: crate::hosting::FaceRole) -> Vec<Vec<P2>> {
    let Some(g) = m.elements.guid(id) else { return Vec::new() };
    let inward = if seen == crate::hosting::FaceRole::Top { -1.0 } else { 1.0 };
    view3d::host_holes(m, id, |q| m.face_at(g, seen, [q.0, q.1]).filter(|a| a.on).map(|a| a.point[2] + inward))
}

/// `pieces` less each of `holes`: convex pieces where there are any, else as they are.
fn less_holes(pieces: Vec<Vec<P2>>, holes: &[Vec<P2>]) -> Vec<Vec<P2>> {
    holes.iter().fold(pieces, |left, hole| walls::minus(&left, hole))
}

fn holes(d: &mut Drawing, m: &Model, slabs: &[(Vec<[f64; 3]>, f64)]) {
    let cut: std::collections::BTreeSet<Id> = slabs.iter().flat_map(|(face, rise)| m.less_shafts(face, *rise).1).collect();
    for id in cut {
        if let Some(Element::Shaft(sh)) = m.elements.get(id) {
            d.line(&sh.boundary, Pen::PROJECTION, FAINT, true);
        }
    }
}

/// A slope arrow from `tail` up to `head`, and its slope beside its middle.
fn slope_arrow(d: &mut Drawing, tail: P2, head: P2, slope: f64) {
    d.line(&[tail, head], Pen::PROJECTION, INK, false);
    let (a, b) = (d.view.px(tail), d.view.px(head));
    let (x, y) = arrow(d, a, b);
    let text = format!("{}°", figure(slope));
    // Beside it, to its left on screen.
    let clear = font::width(&text, d.px(10.0)) / 2.0 * y.abs() + d.px(6.0) * x.abs() + d.px(4.0);
    d.text(&text, ((a.0 + b.0) / 2.0 + y * clear, (a.1 + b.1) / 2.0 - x * clear), d.px(10.0), INK);
}

/// A shaft cut in plan: its outline, and the diagonals of its box across it.
fn shaft(d: &mut Drawing, ring: &[P2]) {
    d.line(ring, BY_CATEGORY, INK, true);
    let Some((lo, hi)) = bounds(ring) else { return };
    for (from, to) in [(lo, hi), (P2(lo.0, hi.1), P2(hi.0, lo.1))] {
        let u = (to - from).unit();
        for (s0, s1) in solids::crossings(ring, from - u, u) {
            d.line(&[from - u + u * s0, from - u + u * s1], Pen::PROJECTION, INK, false);
        }
    }
}

/// How far apart a cut pattern's lines are, px of a sheet's drawing: a drafting pattern, 1.2 mm on the paper whatever the
/// scale, and zoomed as the paper is.
const GAP: f64 = 6.0;
/// How far apart a surface pattern's lines are, mm: a model pattern, its tiles and courses their
/// size in the building (a tile 200 mm square, a brick 250 by 100).
const MODULE: f64 = 100.0;
/// How wide a layer is to be, px of a sheet's drawing, to show its pattern: 0.8 mm on the paper (an 80 mm layer at 1 : 100),
/// whatever the zoom; narrower, it's filled instead.
const PATTERN_ROOM: f64 = 4.0;

/// Whether the boxes round two sets of points overlap: the quick test before the exact one.
fn boxes_meet(a: &[P2], b: &[P2]) -> bool {
    let bounds = |pts: &[P2]| {
        pts.iter().fold((P2(f64::INFINITY, f64::INFINITY), P2(f64::NEG_INFINITY, f64::NEG_INFINITY)), |(lo, hi), q| {
            (P2(lo.0.min(q.0), lo.1.min(q.1)), P2(hi.0.max(q.0), hi.1.max(q.1)))
        })
    };
    let ((alo, ahi), (blo, bhi)) = (bounds(a), bounds(b));
    alo.0 <= bhi.0 && blo.0 <= ahi.0 && alo.1 <= bhi.1 && blo.1 <= ahi.1
}

/// `rings` less the outlines of the columns the plan cuts (convex, a rectangle or a round one's polygon): what of a wall's layer
/// is not inside one.
fn outside_columns(rings: Vec<Vec<P2>>, columns: &[&[P2]]) -> Vec<Vec<P2>> {
    columns.iter().fold(rings, |rings, hole| {
        rings.into_iter().flat_map(|r| if boxes_meet(&r, hole) { geom::subtract_convex(&r, hole) } else { vec![r] }).collect()
    })
}

/// The parts of `line` outside the columns' outlines.
fn lines_outside_columns(line: &[P2], columns: &[&[P2]]) -> Vec<Vec<P2>> {
    columns.iter().fold(vec![line.to_vec()], |lines, hole| {
        lines.into_iter().flat_map(|l| if boxes_meet(&l, hole) { geom::line_outside_convex(&l, hole) } else { vec![l] }).collect()
    })
}

/// A layer where it's cut, along `ring`: where it's `room` px wide or more, its material's cut
/// pattern over the paper, its courses along unit `u`; else, unless it's its element's structure
/// (which stays poché), lighter.
fn cut_layer(d: &mut Drawing, m: &Model, layer: &Layer, ring: &[P2], u: P2, room: f64) {
    let over = pattern_style(d, true);
    // The paper's pixels: the layer as wide on it, and the pattern's lines as far apart, however near the view is.
    let paper = f64::from(d.paper);
    let room = if paper > 0.0 { room / paper } else { 0.0 };
    let gap = GAP * paper;
    if over.as_ref().is_some_and(|s| s.foreground.is_some()) {
        return;
    }
    let material = m.materials.get(&layer.material);
    let pattern = material.map_or(Pattern::None, |x| x.cut);
    let fill = material.and_then(|x| x.cut_pattern.as_ref()).and_then(|n| m.fill_patterns.get(n));
    if let Some(p) = fill.filter(|_| room >= PATTERN_ROOM && d.detail == Detail::Fine) {
        // A fill pattern of the project's, its courses along the layer.
        if over.is_none() {
            d.fill(&[ring.to_vec()], PAPER);
        }
        fill_pattern(d, p, &[ring.to_vec()], &[ring.to_vec()], INK, (P2(0.0, 0.0), u.1.atan2(u.0).to_degrees()));
    } else if pattern != Pattern::None && room >= PATTERN_ROOM && gap >= 2.0 && d.detail == Detail::Fine {
        if over.is_none() {
            d.fill(&[ring.to_vec()], PAPER);
        }
        hatch(d, ring, pattern, u, INK, gap / d.view.scale);
    } else if layer.function != Function::Structure && over.is_none() {
        d.fill(&[ring.to_vec()], LIGHT_POCHE);
    }
}

<<<<<<< HEAD
/// A surface pattern over `ring`, where its lines are far enough apart to read; a solid one at any scale.
||||||| 445c3dcfb
/// A surface pattern over `ring`, where its lines are far enough apart to read.
=======
/// What a 3D view's section box shows where it cuts element `owner` (one of its layers, where `layer` is one), over `ring` (mm,
/// in the box face's plane), as a section at 1 : `n` and `detail` shows it: the view's cut pattern override where it gives one,
/// else the layer's material's cut pattern, its courses along unit `u`. The colour a solid pattern fills it with, if one does,
/// and the strokes of the rest in their colours, mm in the same plane.
pub(crate) fn cap_fill(
    m: &Model,
    look: &Look,
    (owner, layer): (Id, Option<&Layer>),
    ring: &[P2],
    u: P2,
    (n, detail): (f64, Detail),
) -> (Option<Rgb>, Vec<([P2; 2], Rgb)>) {
    let (lo, hi) = ring.iter().fold((P2(f64::MAX, f64::MAX), P2(f64::MIN, f64::MIN)), |(lo, hi), q| {
        (P2(lo.0.min(q.0), lo.1.min(q.1)), P2(hi.0.max(q.0), hi.1.max(q.1)))
    });
    let over = look.pattern_style(owner, true).cloned();
    if ring.len() < 3 || lo.0 > hi.0 || !(n.is_finite() && n > 0.0) || (over.is_none() && layer.is_none()) {
        return (None, Vec::new());
    }
    // A drawing as dense as a sheet's, of the paper the view stands for: its patterns spaced as they print.
    let scale = sheet::DENSITY / n;
    let side = |a: f64| ((a * scale).ceil() + 4.0).clamp(1.0, f64::from(u16::MAX)) as u32;
    let view =
        View { angle: 0.0, scale, cx: (lo.0 + hi.0) / 2.0, cy: (lo.1 + hi.1) / 2.0, width: side(hi.0 - lo.0), height: side(hi.1 - lo.1) };
    let mut d = Drawing::new(view);
    (d.paper, d.detail, d.owner) = (paper_of(n, scale), detail, Some(owner));
    if let Some(s) = over {
        d.pattern_styles.insert(owner, [Default::default(), s]);
        override_patterns(&mut d, m, &[ring.to_vec()], true, (P2(0.0, 0.0), 0.0));
    } else if let Some(layer) = layer {
        // How wide the layer is: a strip's area over half its length round.
        let round: f64 = geom::ring_edges(ring).map(|(a, b)| a.dist(b)).sum();
        let room = if round > 0.0 { 2.0 * geom::area(ring).abs() / round * scale } else { 0.0 };
        cut_layer(&mut d, m, layer, ring, u, room);
    }
    let (mut base, mut strokes) = (None, Vec::new());
    for (prim, part) in d.prims.iter().zip(&d.parts) {
        match prim {
            Prim::Fill { color, .. } if *part == Part::Pattern => base = Some(*color),
            Prim::Line { pts, color, .. } => {
                strokes.extend(pts.windows(2).filter_map(|w| Some(([view.mm(*w.first()?), view.mm(*w.get(1)?)], *color))))
            }
            _ => {}
        }
    }
    (base, strokes)
}

/// A surface pattern over `ring`, where its lines are far enough apart to read.
>>>>>>> bim-par-upstream-moved-s1b
fn surface(d: &mut Drawing, ring: &[P2], pattern: Pattern, color: Rgb) {
    if pattern == Pattern::Solid || MODULE * d.view.scale >= GAP / 2.0 {
        hatch(d, ring, pattern, P2(1.0, 0.0), color, MODULE);
    }
}

/// The most contour lines a floor's plan draws: past it, its contours are too close to read at any scale.
const MOST_CONTOURS: i64 = 2000;

/// A floor's contours in plan, as Revit draws a toposolid's: where its top stands at each whole number of `contours` over
/// zero, thin, every fifth heavier.
fn contours(d: &mut Drawing, m: &Model, f: &crate::model::Floor) {
    let step = f.contours;
    let faces = m.floor_faces(f);
    let zs = faces.iter().flat_map(|(ring, plane)| ring.iter().map(move |q| plane.at(*q)));
    let (lo, hi) = zs.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), z| (lo.min(z), hi.max(z)));
    if !(lo.is_finite() && hi.is_finite()) || ((hi - lo) / step) as i64 > MOST_CONTOURS {
        return;
    }
    for (ring, plane) in &faces {
        let (a, b) = ring.iter().map(|q| plane.at(*q)).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), z| (lo.min(z), hi.max(z)));
        for k in (a / step).ceil() as i64..=(b / step).floor() as i64 {
            let at = k as f64 * step;
            // A convex face crosses a level line at two points of its edges, each edge counted from below to above.
            let cross: Vec<P2> = ring
                .iter()
                .zip(ring.iter().cycle().skip(1))
                .filter_map(|(p, q)| {
                    let (zp, zq) = (plane.at(*p), plane.at(*q));
                    ((zp < at) != (zq < at)).then(|| *p + (*q - *p) * ((at - zp) / (zq - zp)))
                })
                .collect();
            if let [p, q] = cross.as_slice() {
                let pen = if k.rem_euclid(5) == 0 { Pen::PROJECTION } else { Pen::FINE };
                d.line(&[*p, *q], pen, FAINT, false);
            }
        }
    }
}

/// `pattern` over `ring` (model mm), as far as the view shows it: its lines `gap` mm apart, thin,
/// its courses along unit `u`; an insulation's zigzag along the ring's length, side to side.
fn hatch(d: &mut Drawing, ring: &[P2], pattern: Pattern, u: P2, color: Rgb, gap: f64) {
    let part = std::mem::replace(&mut d.part, Part::Pattern);
    hatching(d, ring, pattern, u, color, gap);
    d.part = part;
}

fn hatching(d: &mut Drawing, ring: &[P2], pattern: Pattern, u: P2, color: Rgb, gap: f64) {
    // The box the view shows, whole however it is turned.
    let [lo, hi] = d.view.shown();
    let ring = [(P2(1.0, 0.0), lo.0), (P2(-1.0, 0.0), -hi.0), (P2(0.0, 1.0), lo.1), (P2(0.0, -1.0), -hi.1)]
        .into_iter()
        .fold(ring.to_vec(), |r, (n, k)| geom::clip(&r, |q| q.dot(n) - k));
    if ring.len() < 3 || pattern == Pattern::None {
        return;
    }
    if pattern == Pattern::Solid {
        d.fill(&[ring], color);
        return;
    }
    let span = |dir: P2| ring.iter().map(|q| q.dot(dir)).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| (a.min(x), b.max(x)));
    let n = u.perp();
    let mut segment = |d: &mut Drawing, from: P2, dir: P2, s0: f64, s1: f64| {
        for (a, b) in solids::crossings(&ring, from, dir) {
            let (a, b) = (a.max(s0), b.min(s1));
            if b > a {
                d.line(&[from + dir * a, from + dir * b], Pen::FINE, color, false);
            }
        }
    };
    // Lines along `dir`, `step` apart across it, `shift` along it from line to line.
    let lines = |d: &mut Drawing, dir: P2, step: f64, seg: &mut dyn FnMut(&mut Drawing, P2, P2, f64, f64)| {
        let ((a0, _), (c0, c1)) = (span(dir), span(dir.perp()));
        if (c1 - c0) / step > 2000.0 {
            return;
        }
        let mut k = (c0 / step).ceil();
        while k * step <= c1 {
            seg(d, dir.perp() * (k * step) + dir * (a0 - 1.0), dir, f64::NEG_INFINITY, f64::INFINITY);
            k += 1.0;
        }
    };
    let turned = |deg: f64| {
        let (sin, cos) = deg.to_radians().sin_cos();
        P2(u.0 * cos - u.1 * sin, u.0 * sin + u.1 * cos)
    };
    match pattern {
        Pattern::None | Pattern::Solid => {}
        Pattern::Diagonal => lines(d, turned(45.0), gap, &mut segment),
        Pattern::Crosshatch => {
            lines(d, turned(45.0), gap * 1.4, &mut segment);
            lines(d, turned(-45.0), gap * 1.4, &mut segment);
        }
        Pattern::Horizontal => lines(d, u, gap, &mut segment),
        Pattern::Vertical => lines(d, n, gap, &mut segment),
        Pattern::Grid => {
            lines(d, u, gap * 2.0, &mut segment);
            lines(d, n, gap * 2.0, &mut segment);
        }
        // Courses along `u`, their joints staggered half a brick from course to course.
        Pattern::Brick => {
            lines(d, u, gap, &mut segment);
            let ((a0, a1), (c0, c1)) = (span(u), span(n));
            if (a1 - a0) / gap * (c1 - c0) / gap > 40_000.0 {
                return;
            }
            let mut k = (c0 / gap).floor();
            while k * gap <= c1 {
                let stagger = if (k as i64).rem_euclid(2) == 0 { 0.0 } else { gap * 1.25 };
                let mut j = ((a0 - stagger) / (gap * 2.5)).floor();
                while j * gap * 2.5 + stagger <= a1 {
                    let from = u * (j * gap * 2.5 + stagger) + n * (k * gap);
                    segment(d, from, n, 0.0, gap);
                    j += 1.0;
                }
                k += 1.0;
            }
        }
        // Stipple: a dot every so often, each nudged its own way.
        Pattern::Concrete => {
            let ((a0, a1), (c0, c1)) = (span(u), span(n));
            let step = gap * 1.3;
            if (a1 - a0) / step * (c1 - c0) / step > 40_000.0 {
                return;
            }
            let dot = 0.8 / d.view.scale;
            let mut k = (c0 / step).floor();
            while k * step <= c1 {
                let mut j = (a0 / step).floor();
                while j * step <= a1 {
                    let h = crate::model::mix((j as i64 as u64).wrapping_mul(0x9E37) ^ (k as i64 as u64));
                    let (x, y) = ((h & 0xffff) as f64 / 65535.0, ((h >> 16) & 0xffff) as f64 / 65535.0);
                    let at = u * ((j + x) * step) + n * ((k + y) * step);
                    if geom::contains(&ring, at) {
                        d.line(&[at, at + u * dot], Pen::STIPPLE, color, false);
                    }
                    j += 1.0;
                }
                k += 1.0;
            }
        }
        // A batt's zigzag along the ring's longer way, touching its sides.
        Pattern::Insulation => {
            let (along, across) = if span(u).1 - span(u).0 >= span(n).1 - span(n).0 { (u, n) } else { (n, u) };
            let ((a0, a1), (c0, c1)) = (span(along), span(across));
            let wave = (c1 - c0).max(gap);
            if (a1 - a0) / wave > 5000.0 {
                return;
            }
            let mut i = 0.0;
            while a0 + i * wave / 2.0 <= a1 {
                let side = |i: f64| if (i as i64).rem_euclid(2) == 0 { c0 } else { c1 };
                let (p, q) =
                    (along * (a0 + i * wave / 2.0) + across * side(i), along * (a0 + (i + 1.0) * wave / 2.0) + across * side(i + 1.0));
                let len = p.dist(q);
                if len > 0.0 {
                    segment(d, p, (q - p).unit(), 0.0, len);
                }
                i += 1.0;
            }
        }
    }
}

/// A ceiling in its reflected ceiling plan: its outline and its openings', the holes shafts cut in
/// it, and with a grid, its tiles: lines through its middle, a tile apart, stopping at the holes.
fn ceiling(d: &mut Drawing, m: &Model, id: Id, c: &Ceiling) {
    let slabs = m.ceiling_slabs(c);
    // Its bottom layer's surface pattern, or the view's foreground and background.
    let material = m.type_layers("ceiling", &c.type_name).last().and_then(|l| m.materials.get(&l.material));
    // The holes the voids of what is on its faces cut it with, where they are just over its underside (T16b).
    let cut_by = slab_holes(m, id, crate::hosting::FaceRole::Bottom);
    for (face, rise) in &slabs {
        for piece in less_holes(m.less_shafts(face, *rise).0, &cut_by) {
            let replaced = override_patterns(d, m, std::slice::from_ref(&piece), false, (P2(0.0, 0.0), 0.0));
            if !replaced && let Some(x) = material {
                match x.surface_pattern.as_ref().and_then(|n| m.fill_patterns.get(n)) {
                    Some(p) => fill_pattern(
                        d,
                        p,
                        std::slice::from_ref(&piece),
                        std::slice::from_ref(&piece),
                        x.surface_ink(INK),
                        (P2(0.0, 0.0), 0.0),
                    ),
                    None => surface(d, &piece, x.surface, x.surface_ink(INK)),
                }
            }
        }
    }
    for ring in std::iter::once(&c.boundary).chain(&c.openings).chain(&cut_by) {
        d.line(ring, BY_CATEGORY, INK, true);
    }
    holes(d, m, &slabs);
    if pattern_style(d, false).is_some_and(|s| s.foreground.is_some()) {
        return;
    }
    let (Some(t), Some((lo, hi))) = (m.types.ceiling.get(&c.type_name), bounds(&c.boundary)) else { return };
    // ponytail: tiles square to the axes; a ceiling's own grid angle when rooms turn.
    if t.grid <= 0.0 || (hi.0 - lo.0).max(hi.1 - lo.1) / t.grid > 2000.0 {
        return;
    }
    let pieces: Vec<Vec<P2>> = slabs.iter().flat_map(|(face, rise)| less_holes(m.less_shafts(face, *rise).0, &cut_by)).collect();
    let mid = (lo + hi) * 0.5;
    for (u, across, (a, b)) in
        [(P2(0.0, 1.0), P2(1.0, 0.0), (lo.0 - mid.0, hi.0 - mid.0)), (P2(1.0, 0.0), P2(0.0, 1.0), (lo.1 - mid.1, hi.1 - mid.1))]
    {
        let n = ((a / t.grid).ceil() as i64, (b / t.grid).floor() as i64);
        for k in n.0..=n.1 {
            // A micron off the grid: a line along an edge between two pieces (where a hole cuts the
            // ceiling up) pairs with neither and would vanish.
            let from = mid + across * (k as f64 * t.grid + 1e-3) - u * (hi - lo).length();
            for piece in &pieces {
                for (s0, s1) in solids::crossings(piece, from, u) {
                    d.line(&[from + u * s0, from + u * s1], Pen::PROJECTION, INK, false);
                }
            }
        }
    }
}

/// The corners of the box around `ring`.
fn bounds(ring: &[P2]) -> Option<(P2, P2)> {
    let first = *ring.first()?;
    Some(ring.iter().fold((first, first), |(lo, hi), p| (P2(lo.0.min(p.0), lo.1.min(p.1)), P2(hi.0.max(p.0), hi.1.max(p.1)))))
}

/// The part of the segment from `p` to `q` inside the box from `lo` to `hi` (Liang-Barsky); its
/// ends as they were where they're inside.
pub(crate) fn clip(p: P2, q: P2, lo: P2, hi: P2) -> Option<(P2, P2)> {
    let d = q - p;
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for (pk, qk) in [(-d.0, p.0 - lo.0), (d.0, hi.0 - p.0), (-d.1, p.1 - lo.1), (d.1, hi.1 - p.1)] {
        if pk == 0.0 {
            if qk < 0.0 {
                return None;
            }
        } else if pk < 0.0 {
            t0 = t0.max(qk / pk);
        } else {
            t1 = t1.min(qk / pk);
        }
    }
    (t0 <= t1).then(|| (if t0 > 0.0 { p + d * t0 } else { p }, if t1 < 1.0 { p + d * t1 } else { q }))
}

/// Whether the segment from `p` to `q` passes through the box from `lo` to `hi`.
fn clips(p: (f32, f32), q: (f32, f32), lo: (f32, f32), hi: (f32, f32)) -> bool {
    let mm = |p: (f32, f32)| P2(f64::from(p.0), f64::from(p.1));
    clip(mm(p), mm(q), mm(lo), mm(hi)).is_some()
}

/// The part of a ring inside the box from `lo` to `hi`, side by side (Sutherland-Hodgman): exact
/// for the convex rings plans fill.
fn clip_ring(ring: &[(f32, f32)], lo: (f32, f32), hi: (f32, f32)) -> Vec<(f32, f32)> {
    let mut pts = ring.to_vec();
    // Each side of the box: which coordinate, where, and whether inside lies above it.
    for (x, bound, above) in [(true, lo.0, true), (true, hi.0, false), (false, lo.1, true), (false, hi.1, false)] {
        let at = |p: (f32, f32)| if x { p.0 } else { p.1 };
        let inside = |p: (f32, f32)| if above { at(p) >= bound } else { at(p) <= bound };
        let cross = |a: (f32, f32), b: (f32, f32)| {
            let t = (bound - at(a)) / (at(b) - at(a));
            (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
        };
        let n = pts.len();
        let mut kept = Vec::with_capacity(n + 4);
        for i in 0..n {
            let (a, b) = (pts[(i + n - 1) % n], pts[i]);
            match (inside(a), inside(b)) {
                (true, true) => kept.push(b),
                (true, false) => kept.push(cross(a, b)),
                (false, true) => kept.extend([cross(a, b), b]),
                (false, false) => {}
            }
        }
        pts = kept;
    }
    pts
}

/// A view fitting `pts` into the image, leaving the margin free: see [`fit_by`].
fn fit(pts: &[P2], width: u32, height: u32, n: f64) -> View {
    let lo = pts.iter().fold(P2(f64::MAX, f64::MAX), |a, p| P2(a.0.min(p.0), a.1.min(p.1)));
    let hi = pts.iter().fold(P2(f64::MIN, f64::MIN), |a, p| P2(a.0.max(p.0), a.1.max(p.1)));
    let (lo, hi) = if pts.is_empty() { (P2(-5000.0, -5000.0), P2(5000.0, 5000.0)) } else { (lo, hi) };
    fit_by(|_| [lo, hi], width, height, n)
}

/// A view fitting what `extent` says is shown at a scale (px per mm) into the image, leaving the margin free: `MARGIN` px
/// round it, and as many times that as the annotation of a view at 1 : `n` is bigger than on screen ([`annotation_of`]), which
/// would otherwise outgrow it. The annotation's size and so the margin follow the scale the view comes out at, so that is
/// found by halving: the largest scale at which the view and its margin fit.
fn fit_by(extent: impl Fn(f64) -> [P2; 2], width: u32, height: u32, n: f64) -> View {
    let fits = |scale: f64| {
        let [lo, hi] = extent(scale);
        let room = |px: u32| (f64::from(px) - 2.0 * MARGIN * f64::from(annotation_of(n, scale)).max(1.0)).max(1.0);
        (hi.0 - lo.0).max(1000.0) * scale <= room(width) && (hi.1 - lo.1).max(1000.0) * scale <= room(height)
    };
    // A view is at least a metre across, so no scale is past a pixel to the mm of the image's smaller side.
    let (mut fits_at, mut too_big) = (0.0, f64::from(width.min(height).max(1)) / 1000.0);
    for _ in 0..48 {
        let mid = (fits_at + too_big) / 2.0;
        *(if fits(mid) { &mut fits_at } else { &mut too_big }) = mid;
    }
    let [lo, hi] = extent(fits_at);
    View { angle: 0.0, scale: fits_at, cx: (lo.0 + hi.0) / 2.0, cy: (lo.1 + hi.1) / 2.0, width, height }
}

/// A slab's cut piece in a section as its four corners, `[a0, b0, b1, a1]`: its bottom from left to right, then its top from
/// right to left, as an uncut slab's comes. One a void cut (a mesh's slice, its points in any order, with points along its
/// edges) is taken to its corners when it has two upright sides; a recess's or any other shape has none, and its layers are
/// not drawn.
fn quad(r: &[P2]) -> Option<[P2; 4]> {
    if let &[a0, b0, b1, a1] = r
        && a0.0 < b0.0
        && (a0.0 - a1.0).abs() < 1e-6
        && (b0.0 - b1.0).abs() < 1e-6
    {
        return Some([a0, b0, b1, a1]);
    }
    let n = r.len();
    let corners: Vec<P2> = (0..n)
        .filter(|&i| {
            let (a, b, c) = (r[(i + n - 1) % n], r[i], r[(i + 1) % n]);
            (b - a).cross(c - b).abs() > 1e-6 * (b - a).length().max(1.0) * (c - b).length().max(1.0)
        })
        .map(|i| r[i])
        .collect();
    // As it was before any void: four points in the order an uncut slab's come.
    let as_given = || if let &[a0, b0, b1, a1] = r { Some([a0, b0, b1, a1]) } else { None };
    let &[_, _, _, _] = corners.as_slice() else { return as_given() };
    let mut by_x = corners;
    by_x.sort_by(|p, q| p.0.total_cmp(&q.0));
    let (l, h) = (by_x[0..2].to_vec(), by_x[2..4].to_vec());
    if (l[0].0 - l[1].0).abs() > 1e-3 || (h[0].0 - h[1].0).abs() > 1e-3 || h[0].0 - l[0].0 < 1e-6 {
        return as_given();
    }
    let low = |v: &[P2]| if v[0].1 < v[1].1 { (v[0], v[1]) } else { (v[1], v[0]) };
    let ((a0, a1), (b0, b1)) = (low(&l), low(&h));
    Some([a0, b0, b1, a1])
}

/// Where the cut plane at height `cut` passes through `voids` in a wall along `axis` with faces `ext` and `int` off it: the
/// wall cleared there, inside its faces (and `past` beyond them, where the outlines' outer halves are), so a void deeper than
/// the wall clears no more than the wall; its edges across the wall, the jambs.
fn wall_voids(d: &mut Drawing, axis: &Axis, (ext, int): (f64, f64), past: f64, voids: &[Vec<[view3d::P3; 3]>], cut: f64) {
    let off = |q: P2| axis.project(q).1;
    for ring in voids.iter().flat_map(|v| view3d::level_slice(v, cut)) {
        let clear = geom::clip(&geom::clip(&ring, |q| ext + past - off(q)), |q| off(q) - (int - past));
        if clear.len() >= 3 {
            d.fill(&[clear], PAPER);
        }
        let inside = geom::clip(&geom::clip(&ring, |q| ext - off(q)), |q| off(q) - int);
        // An edge along a face is the face's; one across the wall, from face to face, is a jamb (F10: a ring whose jambs
        // ran straight from one face to the other lost them).
        let on = |q: P2, face: f64| (off(q) - face).abs() < 1e-6;
        for (a, b) in geom::ring_edges(&inside) {
            let along = (on(a, ext) && on(b, ext)) || (on(a, int) && on(b, int));
            if inside.len() >= 3 && !along {
                d.line(&[a, b], Pen::HEAVY, INK, false);
            }
        }
    }
}

/// What covers a point besides the cut, for [`below_cut`], and the edges where that cover starts and stops.
type Cover<'a> = (&'a dyn Fn(P2) -> bool, &'a [(P2, P2)]);

/// The most triangles [`below_cut`] looks at in all: past them, each form's outline stands for what is below the cut.
const MAX_BELOW: usize = 600;

/// What `pieces` (each with a part below height `cut`) show below it, seen from above (F10b): for each, the edges of what it
/// covers in plan below the cut (its triangles clipped there and laid flat), but where the cut (`cut_rings`, and what `over`
/// says covers a point: the wall cut round the opening) or the part below the cut of a piece reaching higher covers both
/// sides of it. An edge is the shadow's where one side of it is in the
/// shadow and the other not, so the triangles a cut leaves split along a face draw nothing between them.
fn below_cut(pieces: &[&crate::family::Piece], cut_rings: &[Vec<P2>], (over, over_edges): Cover, cut: f64) -> Vec<(P2, P2)> {
    let shadows: Vec<(Vec<[P2; 3]>, f64)> = pieces
        .iter()
        .map(|p| {
            let tris = below_tris(&p.tris, cut);
            let top = tris.iter().flatten().map(|q| q[2]).fold(f64::NEG_INFINITY, f64::max);
            let flat = tris.iter().map(|t| t.map(|q| P2(q[0], q[1]))).filter(|t| (t[1] - t[0]).cross(t[2] - t[0]).abs() > 1e-6).collect();
            (flat, top)
        })
        .collect();
    let mut out = Vec::new();
    if shadows.iter().map(|(t, _)| t.len()).sum::<usize>() > MAX_BELOW {
        // Too many to sort out: each one's outline, as a component's is drawn.
        for p in pieces {
            out.extend(geom::ring_edges(&p.outline));
        }
        return out;
    }
    let inside = |tris: &[[P2; 3]], q: P2| {
        tris.iter().any(|t| {
            let (d0, d1, d2) = ((t[1] - t[0]).cross(q - t[0]), (t[2] - t[1]).cross(q - t[1]), (t[0] - t[2]).cross(q - t[2]));
            (d0 > 0.0 && d1 > 0.0 && d2 > 0.0) || (d0 < 0.0 && d1 < 0.0 && d2 < 0.0)
        })
    };
    let mut seen: std::collections::HashSet<[i64; 4]> = std::collections::HashSet::new();
    // What an edge is split at, where it meets or crosses one: every piece's edges, the cut's and what `over` covers from.
    let splits: Vec<(P2, P2)> = shadows
        .iter()
        .flat_map(|(t, _)| t.iter().flat_map(|t| [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])]))
        .chain(cut_rings.iter().flat_map(|r| geom::ring_edges(r)))
        .chain(over_edges.iter().copied())
        .collect();
    for (i, (tris, top)) in shadows.iter().enumerate() {
        let covered = |q: P2| {
            over(q)
                || cut_rings.iter().any(|r| r.len() >= 3 && geom::contains(r, q))
                || shadows.iter().enumerate().any(|(j, (other, t))| j != i && *t > top + 1e-6 && inside(other, q))
        };
        let edges: Vec<(P2, P2)> = tris.iter().flat_map(|t| [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])]).collect();
        for &(a, b) in &edges {
            let len = a.dist(b);
            if len < 1e-6 {
                continue;
            }
            let u = (b - a) * (1.0 / len);
            // Split where another edge meets it or crosses it, so each piece of it is the shadow's edge or not along it.
            let mut at = vec![0.0, len];
            for &(c, e) in &splits {
                for q in [c, e] {
                    let s = (q - a).dot(u);
                    if s > 1e-6 && s < len - 1e-6 && (q - a).cross(u).abs() < 1e-6 {
                        at.push(s);
                    }
                }
                let v = e - c;
                let den = u.cross(v);
                if den.abs() > 1e-12 {
                    let s = (c - a).cross(v) / den;
                    let r = (c - a).cross(u) / den;
                    if s > 1e-6 && s < len - 1e-6 && (-1e-9..=1.0 + 1e-9).contains(&r) {
                        at.push(s);
                    }
                }
            }
            at.sort_by(f64::total_cmp);
            at.dedup_by(|x, y| (*x - *y).abs() < 1e-6);
            let n = u.perp() * 0.05;
            for w in at.windows(2) {
                let (p, q) = (a + u * w[0], a + u * w[1]);
                let mid = (p + q) * 0.5;
                let (left, right) = (mid + n, mid - n);
                // Not the shadow's edge, covered on both sides, or where the cut's line is drawn already.
                let on_cut = cut_rings.iter().any(|r| geom::ring_edges(r).any(|(c, e)| geom::dist_to_segment(mid, c, e) < 0.1));
                if inside(tris, left) == inside(tris, right) || (covered(left) && covered(right)) || on_cut {
                    continue;
                }
                let key = |x: P2| [(x.0 * 1e3).round() as i64, (x.1 * 1e3).round() as i64];
                let (kp, kq) = (key(p), key(q));
                let k = if kp < kq { [kp[0], kp[1], kq[0], kq[1]] } else { [kq[0], kq[1], kp[0], kp[1]] };
                if seen.insert(k) {
                    out.push((p, q));
                }
            }
        }
    }
    out
}

/// The part of the triangles `tris` below height `cut`: each clipped there, cut into triangles again.
fn below_tris(tris: &[[view3d::P3; 3]], cut: f64) -> Vec<[view3d::P3; 3]> {
    let mut out = Vec::new();
    for t in tris {
        let mut poly: Vec<view3d::P3> = Vec::with_capacity(4);
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            if a[2] <= cut {
                poly.push(a);
            }
            if (a[2] < cut) != (b[2] < cut) && (a[2] - b[2]).abs() > 1e-12 {
                let s = (cut - a[2]) / (b[2] - a[2]);
                poly.push(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * s));
            }
        }
        for k in 1..poly.len().saturating_sub(1) {
            out.push([poly[0], poly[k], poly[k + 1]]);
        }
    }
    out
}

/// The gaps the doors and windows the plan at height `cut` cuts leave in their walls, by wall: each a polygon from jamb to jamb
/// and a little past the wall's two faces, convex pieces (an opening in an arc wall is curved), where the wall and the opening
/// are shown ([`opening`]).
fn opening_gaps<'a>(
    m: &Model,
    elements: impl Iterator<Item = (Id, &'a Element)>,
    cut: f64,
    shown: &dyn Fn(Id) -> bool,
) -> std::collections::HashMap<Id, Vec<Vec<P2>>> {
    // How far past the faces a gap reaches, so a face's line lies inside it: mm.
    const PAST: f64 = 0.5;
    let mut out: std::collections::HashMap<Id, Vec<Vec<P2>>> = std::collections::HashMap::new();
    for (id, e) in elements {
        let (Element::Door(o) | Element::Window(o)) = e else { continue };
        let (Some(w), Some(wall)) = (m.wall(o.host), m.elements.id(o.host)) else { continue };
        if !(m.spans(w, cut) && (shown(id) || shown(wall))) {
            continue;
        }
        let Some(t) = m.opening_type(e) else { continue };
        let (width, height) = t.cut();
        let bottom = m.own_base(w) + o.sill;
        if !(bottom <= cut && cut < bottom + height) {
            continue;
        }
        let (axis, (ext, int)) = (Axis::of(w), walls::faces(m, w));
        let (g0, g1) = ((o.offset - width / 2.0).max(0.0), (o.offset + width / 2.0).min(axis.length()));
        if g1 - g0 <= 0.0 {
            continue;
        }
        let gap: Vec<P2> = axis.points(g0, g1, int - PAST).into_iter().chain(axis.points(g1, g0, ext + PAST)).collect();
        out.entry(wall).or_default().extend(walls::convex_pieces(&gap));
    }
    // Wall openings and embedded curtain walls cut their walls' lines too.
    for (wall, _) in walls_with_other_cuts(m, cut, shown) {
        let Some(w) = m.wall(wall) else { continue };
        let (axis, (ext, int)) = (Axis::of(w), walls::faces(m, w));
        for (g0, g1) in other_gaps_at(m, wall, cut) {
            let gap: Vec<P2> = axis.points(g0, g1, int - PAST).into_iter().chain(axis.points(g1, g0, ext + PAST)).collect();
            out.entry(wall).or_default().extend(walls::convex_pieces(&gap));
        }
    }
    out
}

/// The walls of the model the plan cut at `cut` passes through, shown, that something other than a door or window cuts
/// (a wall opening, an embedded curtain wall).
fn walls_with_other_cuts(m: &Model, cut: f64, shown: &dyn Fn(Id) -> bool) -> Vec<(Id, ())> {
    let mut hosts: std::collections::BTreeSet<Id> = m
        .elements
        .iter()
        .filter_map(|(_, e)| match e {
            Element::WallOpening(o) => m.elements.id(o.host),
            _ => None,
        })
        .collect();
    if m.types.wall.values().any(|t| t.curtain.as_ref().is_some_and(|c| c.embed)) {
        hosts.extend(m.elements.iter().filter(|(_, e)| matches!(e, Element::Wall(_))).map(|(id, _)| *id));
    }
    hosts.into_iter().filter(|id| shown(*id) && m.wall(*id).is_some_and(|w| m.spans(w, cut) && !crate::curtain::is_curtain(m, w))).map(|id| (id, ())).collect()
}

/// The stretches along wall `wall` (mm from its start, held to its ends) that its wall openings and embedded curtain
/// walls cut at the plan's cut plane `cut`.
fn other_gaps_at(m: &Model, wall: Id, cut: f64) -> Vec<(f64, f64)> {
    let Some(w) = m.wall(wall) else { return Vec::new() };
    let length = Axis::of(w).length();
    walls::other_cuts(m, wall)
        .into_iter()
        .filter(|(_, (z0, z1))| *z0 <= cut && cut < *z1)
        .map(|((s0, s1), _)| (s0.max(0.0), s1.min(length)))
        .filter(|(g0, g1)| g1 - g0 > 0.0)
        .collect()
}

/// [`ink_cut`] of `run`, but for what lies in `gaps`: the parts outside them, each a line of its own.
fn ink_cut_around(d: &mut Drawing, run: &[P2], gaps: &[Vec<P2>]) {
    if gaps.is_empty() {
        return ink_cut(d, run);
    }
    let holes: Vec<&[P2]> = gaps.iter().map(Vec::as_slice).collect();
    let mut parts = lines_outside_columns(run, &holes);
    // Nothing of it was in a gap: it is as it was (a ring stays a ring).
    if parts.len() == 1 && parts[0].len() == run.len() {
        return ink_cut(d, run);
    }
    // A ring that starts and ends outside the gaps is one line through its start, not two that meet there.
    let closed = run.len() > 2 && run.first().zip(run.last()).is_some_and(|(a, b)| a.dist(*b) < 1e-9);
    if closed && parts.len() > 1 && parts[0].first() == run.first() && parts[parts.len() - 1].last() == run.last() {
        let tail = parts.remove(0);
        if let Some(last) = parts.last_mut() {
            last.extend(tail.into_iter().skip(1));
        }
    }
    for part in parts {
        d.line(&part, BY_CATEGORY, INK, false);
    }
}

/// A door or window the cut plane at height `cut` passes through: a gap in the wall, jambs, and
<<<<<<< HEAD
/// a leaf with its swing, or glass. `walled` is its wall where that is drawn: the jambs are the wall's own outline then, in its cut
/// pen (a sketch, or a wall a view doesn't show, has its opening draw them).
#[allow(clippy::too_many_arguments)]
fn opening(d: &mut Drawing, m: &Model, e: &Element, o: &Opening, w: &Wall, cut: f64, shown: bool, walled: Option<Id>) {
    let Some(t) = m.opening_type(e) else { return };
    let bottom = m.own_base(w) + o.sill;
    // The gap is the opening it cuts: its family's `cut` where it says one.
    let (width, height) = t.cut();
    if !(bottom <= cut && cut < bottom + height) {
||||||| 445c3dcfb
/// a leaf with its swing, or glass.
fn opening(d: &mut Drawing, m: &Model, e: &Element, o: &Opening, w: &Wall, cut: f64, shown: bool) {
    let Some(t) = m.opening_type(e) else { return };
    let bottom = m.own_base(w) + o.sill;
    if !(bottom <= cut && cut < bottom + t.height) {
=======
/// a leaf with its swing, or glass.
#[allow(clippy::too_many_arguments)]
fn opening(d: &mut Drawing, m: &Model, e: &Element, o: &Opening, w: &Wall, cut: f64, shown: bool, hides: &dyn Fn(&str) -> bool) {
    let Some(h) = walls::hole(m, w, e, o) else { return };
    if !(h.bottom <= cut && cut < h.top) {
>>>>>>> bim-par-upstream-moved-s1b
        return;
    }
    let (axis, (ext, int)) = (Axis::of(w), walls::faces(m, w));
<<<<<<< HEAD
    let (s0, s1) = (o.offset - width / 2.0, o.offset + width / 2.0);
    // The gap is the wall's: where an opening reaches past the wall's end (a warning, not a refusal), only the part in it is cut.
    let (g0, g1) = (s0.max(0.0), s1.min(axis.length()));
    if g1 - g0 <= 0.0 {
        return;
    }
    // The gap between the faces; along an arc, an arc. The wall's own lines stop at it (`opening_gaps`), so it paints only what
    // lies inside: the poché and the layers' hatch.
    let gap: Vec<P2> = axis.points(g0, g1, int).into_iter().chain(axis.points(g1, g0, ext)).collect();
||||||| 445c3dcfb
    let (s0, s1) = (o.offset - t.width / 2.0, o.offset + t.width / 2.0);
    // Clear a little past the faces too, where the outlines' outer halves are; along an arc, an arc.
    let past = 3.0 / d.view.scale;
    let gap: Vec<P2> = axis.points(s0, s1, int - past).into_iter().chain(axis.points(s1, s0, ext + past)).collect();
=======
    let (s0, s1) = (h.s0, h.s1);
    // Clear a little past the faces too, where the outlines' outer halves are; along an arc, an arc.
    let past = 3.0 / d.view.scale;
    let gap: Vec<P2> = axis.points(s0, s1, int - past).into_iter().chain(axis.points(s1, s0, ext + past)).collect();
>>>>>>> bim-par-upstream-moved-s1b
    // The opening is the wall's: a hidden door or window leaves it, outlined, owned by no one.
    let owner = d.owner;
    if !shown {
        d.own(None);
    }
<<<<<<< HEAD
    d.fill(&[gap], PAPER);
    // The jambs are where the wall is cut: the wall's own outline there, in its cut pen.
    if walled.is_some() {
        d.own(walled);
    }
    for s in [g0, g1] {
        d.line(&[axis.at(s, int), axis.at(s, ext)], if walled.is_some() { BY_CATEGORY } else { Pen::HEAVY }, INK, false);
||||||| 445c3dcfb
    d.fill(&[gap], PAPER);
    for s in [s0, s1] {
        d.line(&[axis.at(s, int), axis.at(s, ext)], Pen::HEAVY, INK, false);
=======
    // Of a family whose voids cut the wall: where the cut plane passes through them, inside the wall's faces (a void deeper
    // than the wall clears no more than the wall), its edges across the wall the jambs.
    let voids = if o.family.is_some() { m.opening_voids(e) } else { Vec::new() };
    if voids.is_empty() {
        d.fill(&[gap], PAPER);
        for s in [s0, s1] {
            d.line(&[axis.at(s, int), axis.at(s, ext)], Pen::HEAVY, INK, false);
        }
    } else {
        wall_voids(d, &axis, (ext, int), past, &voids, cut);
>>>>>>> bim-par-upstream-moved-s1b
    }
    d.own(owner);
<<<<<<< HEAD
    // At coarse, a window is its gap, as are a family's forms and symbols that say nothing of their detail levels; a door of
    // the project's own type still shows its leaf and swing, as Revit's Single-Flush draws its panel and Plan Swing at every
    // detail level, and so does a family's form or symbol whose Visibility Settings say Coarse.
    if !shown || (d.detail == Detail::Coarse && o.family.is_none() && !matches!(e, Element::Door(_))) {
||||||| 445c3dcfb
    if !shown || d.detail == Detail::Coarse {
=======
    if !shown {
>>>>>>> bim-par-upstream-moved-s1b
        return;
    }
    // Of a family: the forms a plan at its detail level draws (as Revit's Visibility Settings say: cut by its Plan/RCP when
    // cut, wholly under the cut plane seen from above by its Top/Bottom, as Revit draws a door's or a window's forms below
    // the cut; a door's leaf, shut in the opening, says no and is drawn open by its symbols), outlined, and the lines of its
    // symbols drawn at that level (a door's swing). A form
    // with Visibility Settings is drawn where they say (F8); one without, as before, at Medium and Fine.
    if o.family.is_some() {
<<<<<<< HEAD
        let detail = d.detail;
        for piece in m.opening_pieces(e).iter().filter(|p| p.in_plan_cut(detail, cut, true)) {
            // What the cut plane crosses is drawn as its section (a frame's jambs, their rebates and stops), as Revit's plan draws
            // it, in its subcategory's cut weight; what lies under the plane is drawn by its outline from above.
            let sub = piece.subcategory.as_deref();
            if piece.bottom < cut - crate::family::check::CUT_EPS && cut < piece.top {
                for (run, closed) in crate::family::compare::section_runs(&piece.tris, cut) {
                    family_line(d, m, e, sub, &run, true, closed);
                }
            } else {
                family_line(d, m, e, sub, &piece.outline, false, true);
            }
||||||| 445c3dcfb
        for piece in m.opening_pieces(e).iter().filter(|p| p.bottom <= cut && cut < p.top) {
            d.line(&piece.outline, BY_CATEGORY, INK, true);
=======
        let detail = d.detail;
        let drawn = |p: &crate::family::Piece| match p.vis {
            Some(v) => v.in_plan(detail, true),
            None => detail != Detail::Coarse,
        };
        // Where it is cut, as the plane cuts it (F10: a frame extruded across the wall is cut as its two jambs, not
        // outlined whole); its outline where the cut finds no ring.
        let pieces = m.opening_pieces(e);
        let mut cut_rings: Vec<Vec<P2>> = Vec::new();
        for piece in pieces.iter().filter(|p| p.bottom <= cut && cut < p.top && drawn(p)) {
            let rings = view3d::level_slice(&piece.tris, cut);
            if rings.is_empty() {
                d.line(&piece.outline, BY_CATEGORY, INK, true);
                cut_rings.push(piece.outline.clone());
            }
            for ring in rings {
                d.line(&ring, BY_CATEGORY, INK, true);
                cut_rings.push(ring);
            }
>>>>>>> bim-par-upstream-moved-s1b
        }
        d.part(Part::Projection);
<<<<<<< HEAD
        family_marks(d, m, e, &m.opening_marks_styled(e, detail));
||||||| 445c3dcfb
        marks(d, &m.opening_marks(e));
=======
        // What lies below the cut plane (F10b: a sill member, the frame's lower rail between its jambs), seen from it in
        // projection, as walls below the cut are: each form's outline there, but where the cut or a higher form covers it.
        // Nothing above the cut is drawn.
        let seen = |p: &crate::family::Piece| match p.vis {
            Some(v) => v.in_plan(detail, p.bottom <= cut && cut < p.top),
            None => detail != Detail::Coarse,
        };
        let below: Vec<&crate::family::Piece> = pieces.iter().filter(|p| p.bottom < cut - 1e-6 && seen(p)).collect();
        // The wall cut round the opening covers what lies under it: within its faces, but where the opening clears it.
        let void_rings: Vec<Vec<P2>> = voids.iter().flat_map(|v| view3d::level_slice(v, cut)).collect();
        let (lo, hi) = (ext.min(int), ext.max(int));
        let wall_covers = |q: P2| {
            let (s, off) = axis.project(q);
            let cleared = if voids.is_empty() { s0 < s && s < s1 } else { void_rings.iter().any(|r| r.len() >= 3 && geom::contains(r, q)) };
            lo < off && off < hi && !cleared
        };
        // Where the wall's cover starts and stops: its faces, and the opening's sides or its voids' slices.
        let mut edges: Vec<(P2, P2)> = Vec::new();
        for off in [ext, int] {
            let face = axis.points(0.0, axis.length(), off);
            edges.extend(face.windows(2).map(|w| (w[0], w[1])));
        }
        if voids.is_empty() {
            edges.extend([s0, s1].map(|s| (axis.at(s, int), axis.at(s, ext))));
        } else {
            edges.extend(void_rings.iter().flat_map(|r| geom::ring_edges(r)));
        }
        for (a, b) in below_cut(&below, &cut_rings, (&wall_covers, &edges), cut) {
            d.line(&[a, b], BY_CATEGORY, INK, false);
        }
        // Each in its subcategory, which the view may hide (Doors > Opening: the swing) or draw its own way.
        for (mark, sub) in m.opening_marks_in(e, detail) {
            if sub.is_some_and(hides) {
                continue;
            }
            d.sub(sub);
            marks(d, std::slice::from_ref(&mark));
        }
        d.sub(None);
>>>>>>> bim-par-upstream-moved-s1b
        d.part(Part::Cut);
        return;
    }
    if d.detail == Detail::Coarse {
        return;
    }
    if matches!(e, Element::Door(_)) {
<<<<<<< HEAD
        if let Some(way) = m.opening_way(e) {
            door_leaves(d, &axis, &way, t.operation.unwrap_or(Operation::Swing), t.leaf());
        }
||||||| 445c3dcfb
        // Swinging to the wall's left (its exterior side), or flipped, its right; hung on the jamb
        // toward its start, or flipped, its end.
        let side = if o.flip_facing { int } else { ext };
        let (hinge, free) = if o.flip_hand { (s1, s0) } else { (s0, s1) };
        let pivot = axis.at(hinge, side);
        let out = axis.tangent(hinge).perp() * if o.flip_facing { -1.0 } else { 1.0 };
        let shut = axis.at(free, side);
        let open = pivot + out * pivot.dist(shut);
        d.line(&[pivot, open], BY_CATEGORY, INK, false);
        // What the leaf sweeps is seen, not cut.
        d.part(Part::Projection);
        d.line(&arc(pivot, open, shut, 24), BY_CATEGORY, INK, false);
        d.part(Part::Cut);
=======
        if m.opening_type(e).and_then(|t| t.operation).is_some_and(crate::model::Operation::industrial) {
            // Identical panel footprints are drawn once, cut in preference to seen or overhead equipment.
            let mut outlines: Vec<(Vec<P2>, u8)> = Vec::new();
            for piece in m.opening_pieces(e) {
                let how = if piece.bottom <= cut && cut < piece.top {
                    0
                } else if piece.top <= cut {
                    1
                } else {
                    2
                };
                if let Some((_, previous)) = outlines.iter_mut().find(|(ring, _)| *ring == piece.outline) {
                    *previous = (*previous).min(how);
                } else {
                    outlines.push((piece.outline, how));
                }
            }
            for (ring, how) in outlines {
                if how > 0 {
                    d.part(Part::Projection);
                }
                if how == 2 {
                    d.dashed(&ring, BY_CATEGORY, INK, true);
                } else {
                    d.line(&ring, BY_CATEGORY, INK, true);
                }
                d.part(Part::Cut);
            }
            return;
        }
        // Swinging to the wall's left (its exterior side), or flipped, its right; hung on the jamb
        // toward its start, or flipped, its end.
        let side = if o.flip_facing { int } else { ext };
        let (hinge, free) = if o.flip_hand { (s1, s0) } else { (s0, s1) };
        let pivot = axis.at(hinge, side);
        let out = axis.tangent(hinge).perp() * if o.flip_facing { -1.0 } else { 1.0 };
        let shut = axis.at(free, side);
        let open = pivot + out * pivot.dist(shut);
        // The leaf open and what it sweeps: Doors > Opening, as a family door's swing.
        if !hides("dooropening") {
            d.sub(Some("dooropening"));
            d.line(&[pivot, open], BY_CATEGORY, INK, false);
            // What the leaf sweeps is seen, not cut.
            d.part(Part::Projection);
            d.line(&arc(pivot, open, shut, 24), BY_CATEGORY, INK, false);
            d.part(Part::Cut);
            d.sub(None);
        }
>>>>>>> bim-par-upstream-moved-s1b
    } else {
        for across in [int, (ext + int) / 2.0, ext] {
            d.line(&axis.points(s0, s1, across), Pen::PROJECTION, INK, false);
        }
    }
}

<<<<<<< HEAD
/// A door's leaves in plan, as Revit's door families draw them (`way`: [`Model::opening_way`]; `thick`: the leaf's
/// thickness): each leaf a panel, outlined in the door's cut pen, and a swinging leaf open square to its wall on the face it
/// swings to, with the arc its free edge sweeps, seen, in the projection pen (Plan Swing). One leaf swings from its hinged
/// jamb; a double door's two from both jambs, meeting in the middle; a sliding one's leaf lies on the side it slides on,
/// past a fixed one on the other side; a double sliding door's two meet in the middle of the wall; a folding one's two
/// panels fold toward the hinged jamb, half open; a fixed one is a panel in the middle of the wall, shut.
fn door_leaves(d: &mut Drawing, axis: &Axis, way: &OpeningWay, op: Operation, thick: f64) {
    let (hinge, free) = (way.hinge, way.free);
    let mid = (hinge + free) / 2.0;
    let toward = (free - hinge).signum();
    let centre = (way.face + way.back) / 2.0;
    // A panel lying along the wall, from `a` to `b` along it and from `off0` to `off1` across.
    let along = |d: &mut Drawing, a: f64, b: f64, off0: f64, off1: f64| {
        let ring: Vec<P2> = axis.points(a, b, off0).into_iter().chain(axis.points(b, a, off1)).collect();
        d.line(&ring, BY_CATEGORY, INK, true);
    };
    // A panel from `a` to `b`, `thick` to its left.
    let panel = |d: &mut Drawing, a: P2, b: P2, side: f64| {
        let n = (b - a).unit().perp() * (thick * side);
        d.line(&[a, b, b + n, a + n], BY_CATEGORY, INK, true);
    };
    // A leaf hinged at `at` along the wall, its free edge at `to`: open square to the wall, inside the opening, and the arc.
    let swing = |d: &mut Drawing, at: f64, to: f64| {
        let (pivot, shut) = (axis.at(at, way.face), axis.at(to, way.face));
        let (u, out) = (axis.tangent(at) * (to - at).signum(), axis.tangent(at).perp() * way.to);
        let open = pivot + out * pivot.dist(shut);
        d.line(&[pivot, open, open + u * thick, pivot + u * thick], BY_CATEGORY, INK, true);
        // What the leaf sweeps is seen, not cut.
        d.part(Part::Projection);
        d.line(&arc(pivot, open, shut, 24), BY_CATEGORY, INK, false);
        d.part(Part::Cut);
    };
    match op {
        Operation::Swing => swing(d, hinge, free),
        Operation::DoubleSwing => {
            swing(d, hinge, mid);
            swing(d, free, mid);
        }
        Operation::Sliding => {
            // The sliding leaf on the face it opens to, over the free half and past the middle by a leaf; the fixed
            // one behind it over the hinged half.
            along(d, mid - toward * thick, free, centre, centre + way.to * thick);
            along(d, hinge, mid + toward * thick, centre - way.to * thick, centre);
        }
        Operation::DoubleSliding => {
            along(d, hinge, mid, centre - thick / 2.0, centre + thick / 2.0);
            along(d, mid, free, centre - thick / 2.0, centre + thick / 2.0);
        }
        Operation::Folding => {
            // Two panels, each half the opening, folded 45° out from the hinged jamb on the face it opens to.
            let (pivot, u) = (axis.at(hinge, way.face), axis.tangent(hinge) * toward);
            let out = axis.tangent(hinge).perp() * way.to;
            let half = (free - hinge).abs() / 2.0;
            let k = std::f64::consts::FRAC_1_SQRT_2;
            let knee = pivot + (u + out) * (k * half);
            let end = knee + (u - out) * (k * half);
            // Each panel's thickness inside the fold, toward the wall.
            let side = |a: P2, b: P2| if (b - a).perp().dot(out) > 0.0 { -1.0 } else { 1.0 };
            panel(d, pivot, knee, side(pivot, knee));
            panel(d, knee, end, side(knee, end));
        }
        Operation::Fixed => along(d, hinge, free, centre - thick / 2.0, centre + thick / 2.0),
||||||| 445c3dcfb
/// A stair in the plan of `level`. From its own level: its risers up to the cut plane, a cut line
/// across the run there, the rest (and the landings over the cut plane) dashed, and its walk line
/// marked UP. From the level it climbs to: all of it, and the walk line marked DN.
fn stair(d: &mut Drawing, m: &Model, st: &Stair, level: impl Key) {
    let level = m.guid(level);
    let up = st.level == level;
    if !up && st.top_level != Some(level) {
        return;
=======
use crate::model::PlanPart as Shown;

/// How a storey of a stair is drawn in a plan: what is under the break mark and what is over it, whether the mark is
/// drawn, the dashes of a full line (none: unbroken) and of a hidden one, and the fill of what is in full lines.
struct StairLook<'a> {
    below: Shown,
    above: Shown,
    mark: bool,
    full: Option<&'a crate::lines::LineStyle>,
    hidden: Option<&'a crate::lines::LineStyle>,
    fill: Option<&'a crate::fills::FillPattern>,
    /// Whether its treads are numbered.
    numbers: bool,
    /// What the view does with each of its parts.
    subs: &'a StairSubs,
}

/// What a view does with a stair's subcategories ([`crate::graphics::STAIR_SUBS`]): each hidden, or drawn as its override
/// says; and how stairs show in its plan, where it sets that over their types.
#[derive(Default)]
pub(crate) struct StairSubs {
    hidden: [bool; 9],
    paint: [Option<crate::graphics::Override>; 9],
    ways: Option<crate::model::PlanShows>,
}

impl StairSubs {
    /// As view `key` has them.
    pub(crate) fn of(m: &Model, key: impl Key) -> StairSubs {
        let Some(own) = crate::graphics::graphics_of(m, key) else { return StairSubs::default() };
        let g = own.resolved(m);
        let mut out = StairSubs { ways: g.stairs, ..StairSubs::default() };
        for (i, sub) in crate::graphics::STAIR_SUBS.iter().enumerate() {
            out.hidden[i] = g.hides(sub);
            out.paint[i] = g.categories.get(*sub).filter(|o| !o.projection.is_empty() || o.halftone).cloned();
        }
        out
    }

    /// Whether part `p` is hidden.
    fn hides(&self, p: crate::graphics::StairPart) -> bool {
        self.hidden.get(p as usize).copied().unwrap_or(false)
    }

    /// What was drawn from primitive `from` on, as part `p`'s override says: its colour, weight and dashes, halftone.
    fn dress(&self, d: &mut Drawing, p: crate::graphics::StairPart, from: usize) {
        let Some(Some(o)) = self.paint.get(p as usize) else { return };
        let style = &o.projection;
        let paper = d.paper();
        for i in from..d.prims.len() {
            if let Some(prim) = d.prims.get_mut(i) {
                match prim {
                    Prim::Line { color, dash, .. } => {
                        if let Some([r, g, b]) = style.color {
                            *color = Rgb(r, g, b);
                        }
                        if let Some(k) = style.dash {
                            *dash = k.pattern(paper);
                        }
                        if o.halftone {
                            *color = crate::graphics::halftone(*color);
                        }
                    }
                    Prim::Fill { color, .. } => {
                        if let Some([r, g, b]) = style.color {
                            *color = Rgb(r, g, b);
                        }
                        if o.halftone {
                            *color = crate::graphics::halftone(*color);
                        }
                    }
                    _ => {}
                }
            }
            if let (Some(w), Some(pen)) = (style.weight, d.pens.get_mut(i)) {
                *pen = Some(w);
            }
        }
    }
}

/// A stair in the plan of `level`, as its type says it shows there (a stair of no type as stairs always did). On its
/// own level: its risers up to the cut plane in full lines, a break mark across the run there, the rest hidden, and
/// its walk line marked UP. On the level it climbs to: all of it, the walk line marked DN. On the level below it:
/// nothing, unless its type shows it there. On a level a multistorey stair passes, both the storey that climbs from it
/// and the one that comes up to it from below.
fn stair(d: &mut Drawing, m: &Model, st: &Stair, level: impl Key, subs: &StairSubs) {
    use crate::graphics::StairPart as P;
    let level = m.guid(level);
    let storeys = stairs::storeys(m, st);
    let kind = m.types.stair.get(&st.type_name);
    let ways = subs.ways.unwrap_or_else(|| kind.map(|t| t.plan).unwrap_or_default());
    let here = storeys.iter().position(|(on, _)| *on == level);
    // The storey that ends on this level, seen from above; the one that stands on it; and the one over it, standing
    // on the level above.
    let under = match here {
        Some(i) => i.checked_sub(1).and_then(|j| storeys.get(j)),
        None if st.top_level == Some(level) => storeys.last(),
        None => None,
    };
    let over = here.and_then(|i| storeys.get(i));
    let overhead = m.level_above(level).and_then(|up| storeys.iter().find(|(on, _)| *on == up));
    if under.is_none() && over.is_none() && overhead.is_none() {
        return;
>>>>>>> bim-par-upstream-moved-s1b
    }
<<<<<<< HEAD
}

/// The heights a stair or a ramp from `base` up to `top` shows between in the plan of `level`, range `r`, as Revit draws
/// them: from the level below (or its base, and only when it reaches this level) up to the view range's top, solid to the cut plane and dashed over it (the
/// `<Above>` lines). None where none of it is in that.
#[derive(Clone, Copy, Debug)]
struct Flight {
    /// Its lowest height shown, and its highest.
    lo: f64,
    hi: f64,
    /// The cut plane, and the plan's level's elevation: under it, it comes up from the level below (DN).
    cut: f64,
    floor: f64,
}

fn flight(m: &Model, level: Guid, r: &PlanRange, base: f64, top: f64) -> Option<Flight> {
    let floor = m.elevation(level);
    let below = m.levels().into_iter().rev().find(|(_, l)| l.elevation < floor - TOL).map(|(_, l)| l.elevation);
    // What comes up from the level below shows when it reaches this one (Revit's stair arriving, drawn DN); what stops
    // under it is below the view's range.
    let lo = if top >= floor - TOL { below.map_or(base, |b| base.max(b)) } else { base.max(floor) };
    let hi = top.min(r.top.max(r.cut));
    (lo < hi - TOL && base < hi && top > lo).then_some(Flight { lo, hi, cut: r.cut, floor })
}

/// The pieces of the stretch from `a` (height `za`) to `b` (`zb`) that a plan shows, `f`: each from and to, and whether it
/// is over the cut plane (dashed).
fn shown_pieces(f: &Flight, a: P2, za: f64, b: P2, zb: f64) -> Vec<(P2, P2, bool)> {
    let at = |z: f64| if (zb - za).abs() < 1e-9 { 0.0 } else { ((z - za) / (zb - za)).clamp(0.0, 1.0) };
    let (lo, hi) = if za <= zb { (at(f.lo), at(f.hi)) } else { (at(f.hi), at(f.lo)) };
    let flat = (zb - za).abs() < 1e-9;
    if flat && !(f.lo - TOL <= za && za <= f.hi + TOL) {
        return Vec::new();
    }
    let (t0, t1) = if flat { (0.0, 1.0) } else { (lo.min(hi), lo.max(hi)) };
    if t1 - t0 < 1e-9 {
        return Vec::new();
    }
    let p = |t: f64| a + (b - a) * t;
    let z = |t: f64| za + (zb - za) * t;
    let tc = if flat { f64::NAN } else { at(f.cut) };
    if tc > t0 && tc < t1 {
        vec![(p(t0), p(tc), z((t0 + tc) / 2.0) > f.cut), (p(tc), p(t1), z((tc + t1) / 2.0) > f.cut)]
    } else {
        vec![(p(t0), p(t1), z((t0 + t1) / 2.0) > f.cut + 1e-9)]
    }
}

/// A walk line's part between heights `lo` and `hi`.
fn walk_between(line: &[(P2, f64)], lo: f64, hi: f64) -> Vec<(P2, f64)> {
    let mut out: Vec<(P2, f64)> = Vec::new();
    for w in line.windows(2) {
        let [(a, za), (b, zb)] = [w[0], w[1]];
        let at = |z: f64| if (zb - za).abs() < 1e-9 { 0.0 } else { ((z - za) / (zb - za)).clamp(0.0, 1.0) };
        let (t0, t1) = if (zb - za).abs() < 1e-9 {
            if lo - TOL <= za && za <= hi + TOL { (0.0, 1.0) } else { continue }
        } else {
            let (x, y) = (at(lo), at(hi));
            (x.min(y), x.max(y))
        };
        if t1 - t0 < 1e-9 {
            continue;
        }
        for t in [t0, t1] {
            let q = (a + (b - a) * t, za + (zb - za) * t);
            if out.last().is_none_or(|l| l.0.dist(q.0) > 1e-6) {
                out.push(q);
            }
        }
    }
    out
}

/// A stair's or a ramp's walk lines in a plan: UP from the plan's level (or its base) up, DN from it down to the level
/// below.
fn walks(d: &mut Drawing, m: &Model, line: &[(P2, f64)], f: &Flight) {
    let up = walk_between(line, f.floor.max(f.lo), f.hi);
    if up.len() >= 2 {
        walk(d, m, &up, true);
    }
    if f.lo < f.floor - TOL {
        let down = walk_between(line, f.lo, f.floor);
        if down.len() >= 2 {
            walk(d, m, &down, false);
        }
    }
}

/// A stair in the plan of `level`, range `r`, on every level it crosses as Revit draws it ([`flight`]): its risers, its
/// sides and its landings from the level below up to the cut plane, a cut line across the run there, the rest up to the
/// view range's top dashed, and its walk line marked UP from the level, DN below it.
fn stair(d: &mut Drawing, m: &Model, st: &Stair, level: Guid, r: &PlanRange) {
    let (base, top) = m.span(st.level, 0.0, st.top_level, st.height);
    let Some(f) = flight(m, level, r, base, top) else { return };
    let (_, each, _) = m.flight(st);
    let l = stairs::stair(m, st);
    let half = st.width / 2.0;
    // The riser the cut plane passes through, counted from the first.
    let cut = if each > 0.0 { ((f.cut - base) / each).floor() } else { f64::INFINITY };
    // Risers below the run drawn.
    let mut below = 0.0;
||||||| 445c3dcfb
    let (_, each, _) = m.flight(st);
    let l = stairs::stair(m, st);
    let half = st.width / 2.0;
    // The riser the cut plane passes through, counted from the first; from above, none.
    let rise = m.shown_range(level).cut - m.elevation(st.level);
    let cut = if up && each > 0.0 { (rise / each).floor() } else { f64::INFINITY };
    // Risers below the run drawn.
    let mut below = 0.0;
=======
    // The plane's height over the floor of its own level: where every storey's break mark is.
    let high = m.shown_range(level).cut - m.elevation(level);
    // A type's line style, else the project's style of that name in its language or in English.
    let style = |name: Option<&String>, usual: &str| {
        name.and_then(|n| m.line_styles.get(n)).or_else(|| m.line_styles.get(m.language.word(usual))).or_else(|| m.line_styles.get(usual))
    };
    let look = |way: crate::model::PlanShow| {
        let (below, above, mark) = way.look()?;
        Some(StairLook {
            below,
            above,
            mark,
            full: kind.and_then(|t| style(Some(&t.line_visible), crate::lines::MEDIUM)),
            hidden: style(kind.map(|t| &t.line_hidden), crate::lines::HIDDEN),
            fill: kind.and_then(|t| m.fill_patterns.get(&t.fill)),
            numbers: kind.is_some_and(|t| t.numbers),
            subs,
        })
    };
    let floor = |l: &stairs::Layout| l.walk.first().map_or(0.0, |w| w.1);
    if let Some(look) = overhead.and_then(|_| look(ways.below))
        && let Some((_, l)) = overhead
    {
        flights(d, m, st, l, floor(l) + high, &look);
    }
    let seen = under.and_then(|_| look(ways.above));
    if let (Some(look), Some((_, l))) = (&seen, under) {
        flights(d, m, st, l, floor(l) + high, look);
    }
    let mut up = over.and_then(|_| look(ways.same));
    // Where the storey below is drawn, what is hidden over the mark is under it: left out.
    if let (Some(look), true) = (&mut up, seen.is_some())
        && look.above == Shown::Hidden
    {
        look.above = Shown::Out;
    }
    if let (Some(look), Some((_, l))) = (&up, over) {
        flights(d, m, st, l, floor(l) + high, look);
    }
    if subs.hides(P::Path) {
        return;
    }
    let from = d.prims.len();
    let marks = kind.map_or((crate::model::ArrowHead::default(), crate::model::WalkStart::default()), |t| (t.arrow, t.walk_start));
    let rounded = kind.is_some_and(|t| t.walk_rounded);
    let walk_marked = |d: &mut Drawing, m: &Model, line: &[(P2, f64)], up: bool, marks| {
        if rounded {
            walk_marked(d, m, &round_corners(line, kind.map_or(0.0, |_| st.width / 2.0)), up, marks)
        } else {
            walk_marked(d, m, line, up, marks)
        }
    };
    match (over.filter(|_| up.is_some()), under.filter(|_| seen.is_some())) {
        (Some((_, l)), None) => walk_marked(d, m, &l.walk, true, marks),
        (None, Some((_, l))) => walk_marked(d, m, &l.walk, false, marks),
        // Up to the break mark; and down from the far end to it, along the storey below.
        (Some((_, l)), Some((_, below))) => {
            let (foot, top) = (floor(l), l.walk.last().map_or(0.0, |w| w.1));
            let share = if top > foot { (high / (top - foot)).clamp(0.0, 1.0) } else { 1.0 };
            walk_marked(d, m, &part(&l.walk, 0.0, share), true, marks);
            walk_marked(d, m, &part(&below.walk, share, 1.0), false, marks);
        }
        (None, None) => {}
    }
    subs.dress(d, P::Path, from);
}

/// `line` with each corner it turns rounded off, `r` from it at most along each side (half a side at most).
fn round_corners(line: &[(P2, f64)], r: f64) -> Vec<(P2, f64)> {
    let mut out: Vec<(P2, f64)> = line.first().copied().into_iter().collect();
    for w in line.windows(3) {
        let &[(a, _), (b, zb), (c, _)] = w else { continue };
        let (u, v) = ((b - a), (c - b));
        if u.length() < 1e-6 || v.length() < 1e-6 || u.unit().dot(v.unit()) > 0.999 {
            out.push((b, zb));
            continue;
        }
        let k = r.min(u.length() / 2.0).min(v.length() / 2.0);
        let (p, q) = (b - u.unit() * k, b + v.unit() * k);
        for i in 0..=8 {
            let t = f64::from(i) / 8.0;
            let pt = p * ((1.0 - t) * (1.0 - t)) + b * (2.0 * t * (1.0 - t)) + q * (t * t);
            out.push((pt, zb));
        }
    }
    if line.len() > 1 {
        out.extend(line.last().copied());
    }
    out
}

/// A stair's walk line with the marks its type gives it: the head at its top, the mark at its foot, and UP or DN.
fn walk_marked(d: &mut Drawing, m: &Model, line: &[(P2, f64)], up: bool, (head, foot): (crate::model::ArrowHead, crate::model::WalkStart)) {
    use crate::model::{ArrowHead, WalkStart};
    let mut pts: Vec<P2> = line.iter().map(|(p, _)| *p).collect();
    pts.dedup_by(|a, b| a.dist(*b) < 1e-6);
    if !up {
        pts.reverse();
    }
    let (Some(&first), Some(&second), [.., before, last]) = (pts.first(), pts.get(1), pts.as_slice()) else { return };
    let label = m.language.word(if up { msg!("UP") } else { msg!("DN") });
    d.line(&pts, Pen::PROJECTION, INK, false);
    let (a, b) = (d.view.px(*before), d.view.px(*last));
    let len = (b.0 - a.0).hypot(b.1 - a.1).max(1e-3);
    let (x, y) = ((b.0 - a.0) / len, (b.1 - a.1) / len);
    let (long, wide) = (d.px(10.0), d.px(4.0));
    let (l, r) = ((b.0 - x * long - y * wide, b.1 - y * long + x * wide), (b.0 - x * long + y * wide, b.1 - y * long - x * wide));
    let width = d.width(Pen::PROJECTION);
    match head {
        ArrowHead::Filled => d.push(Prim::Fill { rings: vec![vec![b, l, r]], color: INK }),
        ArrowHead::Open => d.stroke(vec![l, b, r], Pen::PROJECTION, INK, None, false),
        ArrowHead::Hollow => d.stroke(vec![b, l, r], Pen::PROJECTION, INK, None, true),
        ArrowHead::Tick => {
            let (p, q) = ((b.0 - y * wide * 1.5, b.1 + x * wide * 1.5), (b.0 + y * wide * 1.5, b.1 - x * wide * 1.5));
            d.stroke(vec![p, q], Pen::PROJECTION, INK, None, false);
        }
        ArrowHead::None => {}
    }
    let _ = width;
    let s = d.view.px(first);
    let ring = |k: f32| -> Vec<(f32, f32)> {
        (0..16)
            .map(|i| {
                let t = i as f32 / 16.0 * std::f32::consts::TAU;
                (s.0 + k * t.cos(), s.1 + k * t.sin())
            })
            .collect()
    };
    match foot {
        WalkStart::Dot => d.push(Prim::Fill { rings: vec![ring(d.px(2.5))], color: INK }),
        WalkStart::Circle => d.stroke(ring(d.px(3.5)), Pen::PROJECTION, INK, None, true),
        WalkStart::None => {}
    }
    let (a, b) = (d.view.px(first), d.view.px(second));
    let len = (b.0 - a.0).hypot(b.1 - a.1).max(1e-3);
    let (x, y) = ((b.0 - a.0) / len, (b.1 - a.1) / len);
    // Before the walk line's start, clear of it however long the word is.
    let back = font::width(label, d.px(9.0)) / 2.0 * x.abs() + d.px(5.0) * y.abs() + d.px(8.0);
    d.text(label, (a.0 - x * back, a.1 - y * back), d.px(9.0), INK);
}

/// The stretch of `line` between two shares of its length, `from` and `to`.
fn part(line: &[(P2, f64)], from: f64, to: f64) -> Vec<(P2, f64)> {
    let total: f64 = line.windows(2).map(|w| w.first().zip(w.get(1)).map_or(0.0, |(a, b)| a.0.dist(b.0))).sum();
    let (from, to) = (from * total, to * total);
    let mut out = Vec::new();
    let mut d = 0.0;
    for w in line.windows(2) {
        let &[(a, za), (b, zb)] = w else { continue };
        let len = a.dist(b);
        let at = |x: f64| {
            let f = if len > 0.0 { (x - d) / len } else { 0.0 };
            (a + (b - a) * f, za + (zb - za) * f)
        };
        if d + len >= from && d <= to {
            if out.is_empty() {
                out.push(at(from.max(d)));
            }
            out.push(at(to.min(d + len)));
        }
        d += len;
    }
    out
}

/// The runs and landings of one storey of stair `st`, as `look` draws what is under the plane at height `cut` and what
/// is over it, with a break mark across the run the plane passes through where the look has one.
fn flights(d: &mut Drawing, m: &Model, st: &Stair, l: &stairs::Layout, cut: f64, look: &StairLook) {
    use crate::graphics::StairPart as P;
    let subs = look.subs;
    let line = |d: &mut Drawing, a: P2, b: P2, over: bool, part: P| {
        if subs.hides(part) {
            return;
        }
        let (style, dash) = match if over { look.above } else { look.below } {
            Shown::Full => (look.full, None),
            Shown::Hidden => (look.hidden, Some(vec![6.0, 4.0])),
            Shown::Out => return,
        };
        let from = d.prims.len();
        let pts = vec![d.view.px(a), d.view.px(b)];
        match style {
            Some(s) => d.styled(m, s, pts, false),
            None => d.stroke(pts, BY_CATEGORY, INK, dash, false),
        }
        subs.dress(d, part, from);
    };
    // The fill of what is drawn in full lines, under the lines.
    let filled = |d: &mut Drawing, ring: Vec<P2>, over: bool, part: P| {
        if subs.hides(part) {
            return;
        }
        if let (Some(p), Shown::Full) = (look.fill, if over { look.above } else { look.below }) {
            fill_pattern(d, p, std::slice::from_ref(&ring), std::slice::from_ref(&ring), INK, (P2(0.0, 0.0), 0.0));
        }
    };
    let kind = m.types.stair.get(&st.type_name);
    let mark = kind.map_or(crate::model::CutMark::default(), |t| t.cut_mark);
    // Seen from above, a tread's front edge stands out past its riser by its nosing; and a stringer's inner edge runs
    // inside each side.
    let nosing = kind.map_or(0.0, stairs::reach);
    let stringer = kind.and_then(|t| t.side_stringers()).map_or(0.0, |(w, _)| w);
>>>>>>> bim-par-upstream-moved-s1b
    for run in &l.runs {
        let half = run.width / 2.0;
        let at = |along: f64, across: f64| run.start + run.u * along + run.u.perp() * across;
        let each = if run.risers > 0 { (run.z.1 - run.z.0) / f64::from(run.risers) } else { 0.0 };
        // How deep its treads are: a flight drawn along a path has its own.
        let tread = if run.risers > 1 { run.going() } else { st.tread };
        // Where the plane passes: half a tread past the last riser under it.
        let split = if each > 0.0 && cut.is_finite() {
            ((((cut - run.z.0) / each).floor() + 0.5) * tread).clamp(0.0, run.length)
        } else {
            run.length
        };
        if split > 0.0 {
            filled(d, vec![at(0.0, -half), at(split, -half), at(split, half), at(0.0, half)], false, P::Runs);
        }
        if split < run.length {
            filled(d, vec![at(split, -half), at(run.length, -half), at(run.length, half), at(split, half)], true, P::Runs);
        }
        for k in 0..run.risers {
            let k = f64::from(k);
<<<<<<< HEAD
            let z = base + (below + k) * each;
            if z >= f.lo - TOL && z + each <= f.hi + TOL {
                segment(d, at(k * st.tread, -half), at(k * st.tread, half), below + k > cut);
            }
||||||| 445c3dcfb
            segment(d, at(k * st.tread, -half), at(k * st.tread, half), below + k > cut);
=======
            let edge = if k > 0.0 { (k * tread - nosing).max(0.0) } else { 0.0 };
            line(d, at(edge, -half + stringer), at(edge, half - stringer), run.z.0 + k * each > cut + 1e-6, P::Runs);
        }
        if stringer > 0.0 && stringer < half {
            for side in [-half + stringer, half - stringer] {
                if split > 0.0 {
                    line(d, at(0.0, side), at(split, side), false, P::Supports);
                }
                if split < run.length {
                    line(d, at(split, side), at(run.length, side), true, P::Supports);
                }
            }
>>>>>>> bim-par-upstream-moved-s1b
        }
<<<<<<< HEAD
        // Along the run, where a height is (half a tread past its riser), clamped to it.
        let along = |z: f64| if each > 0.0 { (((z - base) / each - below + 0.5) * st.tread).clamp(0.0, run.length) } else { 0.0 };
        let (from, to) = (along(f.lo), along(f.hi));
        let line = ((cut - below + 0.5) * st.tread).clamp(from, to);
||||||| 445c3dcfb
        let line = ((cut - below + 0.5) * st.tread).clamp(0.0, run.length);
=======
>>>>>>> bim-par-upstream-moved-s1b
        for side in [-half, half] {
<<<<<<< HEAD
            if line > from {
                segment(d, at(from, side), at(line, side), false);
||||||| 445c3dcfb
            if line > 0.0 {
                segment(d, at(0.0, side), at(line, side), false);
=======
            let part = if stringer > 0.0 { P::Supports } else { P::Runs };
            if split > 0.0 {
                line(d, at(0.0, side), at(split, side), false, part);
>>>>>>> bim-par-upstream-moved-s1b
            }
<<<<<<< HEAD
            if line < to {
                segment(d, at(line, side), at(to, side), true);
||||||| 445c3dcfb
            if line < run.length {
                segment(d, at(line, side), at(run.length, side), true);
=======
            if split < run.length {
                line(d, at(split, side), at(run.length, side), true, part);
>>>>>>> bim-par-upstream-moved-s1b
            }
        }
<<<<<<< HEAD
        if cut >= below && line < run.length && line > from && line < to {
            d.line(&[at(line - 0.4 * st.tread, -half), at(line + 0.4 * st.tread, half)], Pen::PROJECTION, INK, false);
||||||| 445c3dcfb
        if cut >= below && line < run.length {
            d.line(&[at(line - 0.4 * st.tread, -half), at(line + 0.4 * st.tread, half)], Pen::PROJECTION, INK, false);
=======
        // The break mark: across the run on the slant, as the type draws it.
        if look.mark && cut >= run.z.0 && split < run.length && !subs.hides(P::CutMark) {
            let (a, b) = (at(split - 0.4 * tread, -half), at(split + 0.4 * tread, half));
            let from = d.prims.len();
            cut_mark(d, a, b, run.u * (0.22 * tread), mark);
            subs.dress(d, P::CutMark, from);
>>>>>>> bim-par-upstream-moved-s1b
        }
    }
    // Where a run climbs onto a landing, its last riser is drawn at the nosing: the landing's edge on the riser is left out.
    let near = |q: P2, a: P2, b: P2| {
        let d = b - a;
        let f = if d.dot(d) > 0.0 { ((q - a).dot(d) / d.dot(d)).clamp(0.0, 1.0) } else { 0.0 };
        q.dist(a + d * f) < 1.0
    };
    let on_riser = |a: P2, b: P2| {
        nosing > 0.0
            && l.runs.iter().filter(|r| r.risers > 1).any(|r| {
                let n = r.u.perp() * (r.width / 2.0);
                near(a, r.end() - n, r.end() + n) && near(b, r.end() - n, r.end() + n)
            })
    };
    // A stringed stair's stringers round its landings, where its type has them: their inner edges.
    let round = kind.filter(|t| t.landing_stringers && !t.monolithic()).and_then(|t| t.side_stringers().or_else(|| t.centre_stringer()));
    for pad in &l.pads {
<<<<<<< HEAD
        if pad.z >= f.lo - TOL && pad.z <= f.hi + TOL {
            for (a, b) in geom::ring_edges(&pad.ring) {
                segment(d, a, b, pad.z > f.cut);
            }
||||||| 445c3dcfb
        let over = up && pad.z - m.elevation(st.level) > rise;
        for (a, b) in geom::ring_edges(&pad.ring) {
            segment(d, a, b, over);
=======
        let over = pad.z > cut + 1e-6;
        let part = if pad.tread { P::Runs } else { P::Landings };
        filled(d, pad.ring.clone(), over, part);
        for (a, b) in geom::ring_edges(&pad.ring) {
            if !on_riser(a, b) {
                line(d, a, b, over, part);
            }
        }
        if let (Some((w, _)), false) = (round, pad.tread) {
            for ((_, a), (_, b)) in stairs::landing_stringers(l, pad, w) {
                line(d, a, b, over, P::Supports);
            }
>>>>>>> bim-par-upstream-moved-s1b
        }
    }
<<<<<<< HEAD
    walks(d, m, &l.walk, &f);
||||||| 445c3dcfb
    walk(d, m, &l.walk, up);
=======
    if look.numbers && !subs.hides(P::Numbers) {
        let from = d.prims.len();
        numbers(d, m, st, l, cut, look);
        subs.dress(d, P::Numbers, from);
    }
    if !look.mark {
        return;
    }
    // The plane passing through a winder, a spiral's tread or one drawn by hand: the break mark across the lowest of them
    // over it, square to the walk line there, when no run is cut.
    let in_run = l.runs.iter().any(|run| cut >= run.z.0 && cut < run.z.1);
    let lowest = l.pads.iter().filter(|p| p.tread && p.z > cut + 1e-6).min_by(|a, b| a.z.total_cmp(&b.z));
    let under = l.walk.first().is_some_and(|w| w.1 <= cut);
    if let (false, true, true, Some(pad)) = (in_run, under, cut.is_finite(), lowest) {
        let c = geom::centroid(&pad.ring);
        // The way the stair goes there: along the stretch of the walk line nearest the tread's middle.
        let way = l.walk.windows(2).filter_map(|w| Some((w.first()?.0, w.get(1)?.0))).filter(|(a, b)| a.dist(*b) > 1e-6).min_by(|x, y| {
            let far = |(a, b): &(P2, P2)| ((*a + *b) * 0.5).dist(c);
            far(x).total_cmp(&far(y))
        });
        if let Some((a, b)) = way {
            let u = (b - a).unit();
            let n = u.perp();
            // Where the line across the tread through its middle leaves it, on each side.
            let reach: Vec<f64> = geom::ring_edges(&pad.ring)
                .filter_map(|(p, q)| {
                    let (e, den) = (q - p, n.0 * (q - p).1 - n.1 * (q - p).0);
                    if den.abs() < 1e-9 {
                        return None;
                    }
                    let t = ((p - c).0 * e.1 - (p - c).1 * e.0) / den;
                    let k = ((p - c).0 * n.1 - (p - c).1 * n.0) / den;
                    (-1e-9..=1.0 + 1e-9).contains(&k).then_some(t)
                })
                .collect();
            let (lo, hi) = reach.iter().fold((0.0f64, 0.0f64), |(lo, hi), t| (lo.min(*t), hi.max(*t)));
            if hi - lo > 1.0 && !subs.hides(P::CutMark) {
                let start = d.prims.len();
                cut_mark(d, c + n * lo, c + n * hi, u * (0.2 * st.tread), mark);
                subs.dress(d, P::CutMark, start);
            }
        }
    }
}

/// A stair's break mark from `a` to `b` across it, `jog` the way the stair goes, in the type's style.
fn cut_mark(d: &mut Drawing, a: P2, b: P2, jog: P2, style: crate::model::CutMark) {
    use crate::model::CutMark;
    let mid = |f: f64| a + (b - a) * f;
    match style {
        CutMark::Zigzag => d.line(&[a, mid(0.44) + jog, mid(0.56) - jog, b], Pen::PROJECTION, INK, false),
        CutMark::Straight => d.line(&[a, b], Pen::PROJECTION, INK, false),
        CutMark::Double => {
            let k = jog * 0.35;
            d.line(&[a - k, b - k], Pen::PROJECTION, INK, false);
            d.line(&[a + k, b + k], Pen::PROJECTION, INK, false);
        }
        CutMark::Wave => {
            let mut pts = vec![a];
            for i in 0..=16 {
                let f = 0.35 + 0.3 * f64::from(i) / 16.0;
                let w = (std::f64::consts::TAU * (f - 0.35) / 0.3).sin();
                pts.push(mid(f) + jog * (0.6 * w));
            }
            pts.push(b);
            d.line(&pts, Pen::PROJECTION, INK, false);
        }
    }
}

/// Each tread of one storey of a stair numbered from its foot up, the number on the tread's middle a little to the
/// right of the walk line; where the tread is left out, so is its number.
fn numbers(d: &mut Drawing, m: &Model, st: &Stair, l: &stairs::Layout, cut: f64, look: &StairLook) {
    let foot = l.walk.first().map_or(0.0, |w| w.1);
    let each = l.runs.iter().find(|r| r.risers > 0).map_or_else(|| m.flight(st).1, |r| (r.z.1 - r.z.0) / f64::from(r.risers));
    if each <= 0.0 {
        return;
    }
    let mut treads: Vec<(P2, f64)> = Vec::new();
    for run in &l.runs {
        let step = if run.risers > 0 { (run.z.1 - run.z.0) / f64::from(run.risers) } else { 0.0 };
        let tread = if run.risers > 1 { run.going() } else { st.tread };
        for k in 1..run.risers {
            let k = f64::from(k);
            treads.push((run.start + run.u * ((k - 0.5) * tread) - run.u.perp() * (run.width / 4.0), run.z.0 + k * step));
        }
    }
    // A winder or a spiral's tread: to the right of the stretch of walk line nearest its middle.
    let aside = |c: P2| {
        let way = l.walk.windows(2).filter_map(|w| Some((w.first()?.0, w.get(1)?.0))).filter(|(a, b)| a.dist(*b) > 1e-6).min_by(|x, y| {
            let far = |(a, b): &(P2, P2)| geom::dist_to_segment(c, *a, *b);
            far(x).total_cmp(&far(y))
        });
        way.map_or(c, |(a, b)| c - (b - a).unit().perp() * (l.width / 4.0))
    };
    treads.extend(l.pads.iter().filter(|p| p.tread).map(|p| (aside(geom::centroid(&p.ring)), p.z)));
    treads.retain(|(_, z)| *z > foot + each / 2.0);
    treads.sort_by(|a, b| a.1.total_cmp(&b.1));
    let size = d.px(7.0);
    for (i, (at, z)) in treads.into_iter().enumerate() {
        let shown = if z > cut + 1e-6 { look.above } else { look.below };
        if shown == Shown::Out {
            continue;
        }
        let label = (i + 1).to_string();
        let p = d.view.px(at);
        d.text(&label, p, size, INK);
    }
>>>>>>> bim-par-upstream-moved-s1b
}

/// A ramp in the plan of `level`, range `r`, on every level it crosses as Revit draws it ([`flight`]): its runs' sides and
/// ends and its landings from the level below up to the cut plane, the rest up to the view range's top dashed, a cut line
/// across it at the cut plane, and its walk line marked UP from the level, DN below it. A curved run's chords show as one
/// curve: no line across where they meet.
fn ramp(d: &mut Drawing, m: &Model, r: &Ramp, level: Guid, range: &PlanRange) {
    let (base, top) = m.span(r.level, 0.0, r.top_level, r.height);
    let Some(f) = flight(m, level, range, base, top) else { return };
    let l = stairs::ramp(m, r);
<<<<<<< HEAD
    for (i, run) in l.runs.iter().enumerate() {
        let ring = run.ring(r.width);
        let [s0, e0, e1, s1] = [ring[0], ring[1], ring[2], ring[3]];
        for (a, b) in [(s0, e0), (s1, e1)] {
            for (p, q, over) in shown_pieces(&f, a, run.z.0, b, run.z.1) {
                segment(d, p, q, over);
            }
        }
        // Its ends across: where it starts from a landing or the ground, and where it stops.
        let ends_here = l.runs.get(i + 1).is_none_or(|next| !next.joined);
        for (go, a, b, z) in [(!run.joined, s0, s1, run.z.0), (ends_here, e0, e1, run.z.1)] {
            if go && z >= f.lo - TOL && z <= f.hi + TOL {
                segment(d, a, b, z > f.cut + 1e-9);
            }
        }
        // The cut line, where the cut plane crosses it.
        if run.z.0 < f.cut && f.cut < run.z.1 && f.cut < f.hi {
            let t = (f.cut - run.z.0) / (run.z.1 - run.z.0);
            let (p, q) = (s0 + (e0 - s0) * t, s1 + (e1 - s1) * t);
            let lean = run.u * (r.width.min(run.length) * 0.15);
            d.line(&[p - lean, q + lean], Pen::PROJECTION, INK, false);
||||||| 445c3dcfb
    let cut = if up { m.plan_range(level).cut } else { f64::INFINITY };
    let rings = l.runs.iter().map(|run| (run.ring(r.width), run.z.0)).chain(l.pads.iter().map(|p| (p.ring.clone(), p.z)));
    for (ring, z) in rings {
        for (a, b) in geom::ring_edges(&ring) {
            segment(d, a, b, z > cut);
=======
    let cut = if up { m.plan_range(level).cut } else { f64::INFINITY };
    let rings = l.runs.iter().map(|run| (run.ring(), run.z.0)).chain(l.pads.iter().map(|p| (p.ring.clone(), p.z)));
    for (ring, z) in rings {
        for (a, b) in geom::ring_edges(&ring) {
            segment(d, a, b, z > cut);
>>>>>>> bim-par-upstream-moved-s1b
        }
    }
    for pad in &l.pads {
        if pad.z >= f.lo - TOL && pad.z <= f.hi + TOL {
            for (a, b) in geom::ring_edges(&pad.ring) {
                segment(d, a, b, pad.z > f.cut + 1e-9);
            }
        }
    }
    walks(d, m, &l.walk, &f);
}

/// A railing in a plan cutting at height `cut`: its line, solid where what it runs along is under
/// the cut plane, dashed over it.
fn railing(d: &mut Drawing, m: &Model, rl: &Railing, cut: f64) {
    for w in stairs::railing(m, rl).windows(2) {
        let &[(a, za), (b, zb)] = w else { continue };
        let parts = if (za > cut) != (zb > cut) {
            let mid = a + (b - a) * ((cut - za) / (zb - za));
            vec![(a, mid, za > cut), (mid, b, zb > cut)]
        } else {
            vec![(a, b, za > cut)]
        };
        for (p, q, over) in parts {
            let pts = vec![d.view.px(p), d.view.px(q)];
            d.stroke(pts, BY_CATEGORY, INK, over.then(|| vec![6.0, 4.0]), false);
        }
    }
}

/// A line from `a` to `b`, one pixel wide; dashed, `over`.
fn segment(d: &mut Drawing, a: P2, b: P2, over: bool) {
    let pts = vec![d.view.px(a), d.view.px(b)];
    d.stroke(pts, BY_CATEGORY, INK, over.then(|| vec![6.0, 4.0]), false);
}

/// A stair's or a ramp's walk line, its arrow at the top, marked UP at its foot; from above, the
/// other way, marked DN.
fn walk(d: &mut Drawing, m: &Model, line: &[(P2, f64)], up: bool) {
    let mut pts: Vec<P2> = line.iter().map(|(p, _)| *p).collect();
    pts.dedup_by(|a, b| a.dist(*b) < 1e-6);
    if !up {
        pts.reverse();
    }
    let (Some(&first), Some(&second), [.., before, last]) = (pts.first(), pts.get(1), pts.as_slice()) else { return };
    let label = m.language.word(if up { msg!("UP") } else { msg!("DN") });
    d.line(&pts, Pen::PROJECTION, INK, false);
    arrow(d, d.view.px(*before), d.view.px(*last));
    let (a, b) = (d.view.px(first), d.view.px(second));
    let len = (b.0 - a.0).hypot(b.1 - a.1).max(1e-3);
    let (x, y) = ((b.0 - a.0) / len, (b.1 - a.1) / len);
    // Before the walk line's start, clear of it however long the word is.
    let back = font::width(label, d.px(9.0)) / 2.0 * x.abs() + d.px(5.0) * y.abs() + d.px(8.0);
    d.text(label, (a.0 - x * back, a.1 - y * back), d.px(9.0), INK);
}

/// An arrowhead at pixel `b`, pointing from `a`; the way it points, on screen.
fn arrow(d: &mut Drawing, a: (f32, f32), b: (f32, f32)) -> (f32, f32) {
    let len = (b.0 - a.0).hypot(b.1 - a.1).max(1e-3);
    let (x, y) = ((b.0 - a.0) / len, (b.1 - a.1) / len);
    let (long, wide) = (d.px(10.0), d.px(4.0));
    let head = vec![b, (b.0 - x * long - y * wide, b.1 - y * long + x * wide), (b.0 - x * long + y * wide, b.1 - y * long - x * wide)];
    d.push(Prim::fill(vec![head], INK));
    (x, y)
}

/// A roof in the plan of its level: its outline, and where its slopes meet, its ridges, hips and
/// valleys.
// ponytail: openings aren't drawn; a dormer's roof covers its own. Draw them for skylights.
fn roof(d: &mut Drawing, m: &Model, id: Id, r: &Roof) {
    let faces = m.roof_faces(r).map_or_else(|_| vec![m.roof_outline(r)], |f| f.into_iter().flat_map(|(loops, _)| loops).collect());
    // A shaped one's creases thin, as a shaped floor's are, its outline and courtyards as any roof's.
    let shaped = !r.shape.is_empty();
    for f in faces {
        override_patterns(d, m, std::slice::from_ref(&f), false, (P2(0.0, 0.0), 0.0));
        d.line(&f, BY_CATEGORY, if shaped { FAINT } else { INK }, true);
    }
    if shaped {
        for ring in std::iter::once(&r.boundary).chain(&r.courtyards) {
            d.line(ring, BY_CATEGORY, INK, true);
        }
    }
    // The holes the voids of what is on its faces cut it with, where they are just under its top (T16b).
    for ring in slab_holes(m, id, crate::hosting::FaceRole::Top) {
        d.line(&ring, BY_CATEGORY, INK, true);
    }
}

/// The short arc around `center` from `from` to `to`, as `n` segments.
fn arc(center: P2, from: P2, to: P2, n: u32) -> Vec<P2> {
    let (a, b) = (from - center, to - center);
    let start = a.1.atan2(a.0);
    let mut sweep = b.1.atan2(b.0) - start;
    if sweep > PI {
        sweep -= 2.0 * PI;
    } else if sweep < -PI {
        sweep += 2.0 * PI;
    }
    (0..=n)
        .map(|i| {
            let t = start + sweep * f64::from(i) / f64::from(n);
            center + P2(t.cos(), t.sin()) * a.length()
        })
        .collect()
}

/// A number as a dimension shows it: to the hundredth, without trailing zeros.
fn figure(x: f64) -> String {
    format!("{}", (x * 100.0).round() / 100.0 + 0.0)
}

/// Fill pattern `p` over `rings` (model mm; `pieces`, the same with their holes cut out, for a solid one) in `color`, its
/// lines thin, started at `placed`'s origin and turned its angle. Lines closer than a pixel are too dense to read: left out,
/// and so are all of them when there would be more than a drawing can hold, which `d.notes` says.
fn fill_pattern(d: &mut Drawing, p: &crate::fills::FillPattern, rings: &[Vec<P2>], pieces: &[Vec<P2>], color: Rgb, placed: (P2, f64)) {
    let part = std::mem::replace(&mut d.part, Part::Pattern);
    if p.is_solid() {
        d.fill(pieces, color);
        d.part = part;
        return;
    }
    let [lo, hi] = d.view.shown();
    let window = (lo, hi);
    // A drafting pattern's mm are the view's paper's.
    let k = match p.target {
        crate::fills::Target::Drafting => (crate::prim::DENSITY as f32 * d.paper) as f64 / d.view.scale,
        crate::fills::Target::Model => 1.0,
    };
    let closest = p.lines.iter().map(|l| l.spacing).fold(f64::INFINITY, f64::min) * k * d.view.scale;
    if closest >= 1.0 {
        match crate::fills::strokes_placed(p, rings, k, window, 50_000, placed) {
            Some(strokes) => {
                for [a, b] in strokes {
                    d.line(&[a, b], Pen::FINE, color, false);
                }
            }
            None => {
                let who = d.owner.map_or_else(|| "a fill pattern".to_string(), |id| format!("the fill pattern of element {id}"));
                let note =
                    format!("{who} has more lines than a view can hold at this scale, so none is drawn: zoom in, or space its lines wider");
                if d.notes.len() < 32 && !d.notes.contains(&note) {
                    d.notes.push(note);
                }
            }
        }
    }
    d.part = part;
}

fn pattern_style(d: &Drawing, cut: bool) -> Option<crate::graphics::Style> {
    let s = d.pattern_styles.get(&d.owner?)?.get(usize::from(cut))?;
    (s.foreground.is_some() || s.background.is_some()).then(|| s.clone())
}

/// The overridden layers, clipped to the same pieces as the original surface. Whether its foreground replaces the material's.
fn override_patterns(d: &mut Drawing, m: &Model, pieces: &[Vec<P2>], cut: bool, placed: (P2, f64)) -> bool {
    let Some(s) = pattern_style(d, cut) else { return false };
    for layer in [&s.background, &s.foreground].into_iter().flatten() {
        let Some(p) = layer.pattern.as_ref().and_then(|n| m.fill_patterns.get(n)) else { continue };
        let [r, g, b] = layer.color;
        fill_pattern(d, p, pieces, pieces, Rgb(r, g, b), placed);
    }
    s.foreground.is_some()
}

/// A filled region: over the paper where its type masks, its background pattern, then its foreground, each in its colour
/// (a solid one filled, a drafting one's lengths mm on the view's paper, a model one's mm), then its boundary's lines in
/// their style, unless it has none. A sketch that doesn't close draws nothing.
pub(crate) fn filled_region(d: &mut Drawing, m: &Model, r: &FilledRegion) {
    let Some(t) = m.region_types.get(&r.type_name) else { return };
    let Ok(profile) = crate::sketch::solve(&r.sketch) else { return };
    let part = std::mem::replace(&mut d.part, Part::Pattern);
    // A view's override of the type's foreground or background replaces that layer's pattern and colour.
    let over = pattern_style(d, false);
    let layers: Vec<(&crate::fills::FillPattern, Rgb)> = [
        (&t.background, t.background_color, over.as_ref().and_then(|s| s.background.as_ref())),
        (&t.foreground, t.foreground_color, over.as_ref().and_then(|s| s.foreground.as_ref())),
    ]
    .into_iter()
    .filter_map(|(name, color, layer)| {
        let (name, [cr, cg, cb]) = layer.map_or((name, color), |p| (&p.pattern, p.color));
        Some((name.as_ref().and_then(|n| m.fill_patterns.get(n))?, Rgb(cr, cg, cb)))
    })
    .collect();
    for region in &profile.regions {
        let rings: Vec<Vec<P2>> = std::iter::once(region.outer.clone()).chain(region.holes.iter().cloned()).collect();
        // Its outline less its holes, as convex pieces: a solid fill and a mask need them, and they cost more than a
        // pattern's lines do, which run through the rings as they are.
        let pieces = if t.masking || layers.iter().any(|(p, _)| p.is_solid()) {
            region.holes.iter().fold(vec![region.outer.clone()], |ps, hole| walls::minus(&ps, hole))
        } else {
            Vec::new()
        };
        if t.masking {
            d.fill(&pieces, PAPER);
            regions::mask(d, &pieces);
        }
        let before_patterns = d.prims.len();
        for (p, color) in &layers {
            fill_pattern(d, p, &rings, &pieces, *color, (r.pattern_origin, r.pattern_angle));
        }
        if !t.masking && d.prims.len() > before_patterns {
            regions::foreground(d, m, &rings);
        }
    }
    d.part = part;
    // Each boundary line in its own style, else the region's; an invisible one, or one of a region with invisible lines
    // and no style of its own, not at all.
    for l in r.sketch.iter().filter(|l| !l.invisible) {
        let Some(st) = l.style.as_ref().or(r.line_style.as_ref()).and_then(|n| m.line_styles.get(n)) else { continue };
        let pts = l.points().into_iter().map(|p| d.view.px(p)).collect();
        d.styled(m, st, pts, false);
    }
}

/// A detail line, in its style's pen, colour and pattern: its dashes as long on the paper the view stands for as the
/// pattern says, solid where they'd be too small to see.
pub(crate) fn detail_line(d: &mut Drawing, m: &Model, l: &DetailLine) {
    let Some(st) = m.line_styles.get(&l.style) else { return };
    // A closed one is stroked as a ring, so its dashes and its corner run on round its first point.
    let closed = l.curve.is_closed() && l.insulation.is_none();
    let mut pts: Vec<(f32, f32)> = l.drawn().into_iter().map(|p| d.view.px(p)).collect();
    if closed && pts.len() > 2 {
        pts.pop();
    }
    let [r, g, b] = st.color;
    d.styled(m, st, pts, closed);
    // Its centre marks: a cross 3 mm across on paper, solid.
    if l.centre_mark {
        let arm = d.px((1.5 * crate::prim::DENSITY) as f32);
        for c in l.curve.centres() {
            let (x, y) = d.view.px(c);
            d.stroke(vec![(x - arm, y), (x + arm, y)], st.pen, Rgb(r, g, b), None, false);
            d.stroke(vec![(x, y - arm), (x, y + arm)], st.pen, Rgb(r, g, b), None, false);
        }
    }
}

/// The edge element `id` draws in plan `key` nearest `at`, within `reach` mm: a straight piece of one of its lines, its
/// ends in plan mm. What Linework picks.
pub fn edge_at(m: &Model, key: Id, id: Id, at: P2, reach: f64) -> Option<(P2, P2)> {
    line_at(m, key, id, at, reach, false)
}

/// Every edge element `id` draws in plan `key` within `reach` mm of `at` (as [`edge_at`] finds one) and a little past it,
/// nearest first: an edge at the rim of the reach is still seen. What says which Linework is on an edge that is drawn.
pub fn edges_at(m: &Model, key: Id, id: Id, at: P2, reach: f64) -> Vec<(P2, P2)> {
    lines_at(m, key, id, at, reach, false).into_iter().map(|(_, a, b)| (a, b)).collect()
}

/// The line of element `id`'s fill pattern in plan `key` nearest `at`, within `reach` mm, its ends in plan mm: what Align
/// moves a region's or a floor's model pattern by.
pub fn pattern_line_at(m: &Model, key: Id, id: Id, at: P2, reach: f64) -> Option<(P2, P2)> {
    line_at(m, key, id, at, reach, true)
}

fn line_at(m: &Model, key: Id, id: Id, at: P2, reach: f64, pattern: bool) -> Option<(P2, P2)> {
    lines_at(m, key, id, at, reach, pattern).into_iter().find(|(dist, ..)| *dist <= 10.0).map(|(_, a, b)| (a, b))
}

/// The straight pieces of element `id`'s lines in plan `key` (its fill pattern's, when `pattern`) within `reach` mm of `at`
/// and half a pixel more, nearest first, each with its distance in pixels, 10 of which are `reach`.
fn lines_at(m: &Model, key: Id, id: Id, at: P2, reach: f64, pattern: bool) -> Vec<(f64, P2, P2)> {
    // A window round the point, 10 px to `reach`, drawn without the view's own linework (an edge drawn unseen is still one).
    let scale = 10.0 / reach.max(1.0);
    let view = View { angle: 0.0, scale, cx: at.0, cy: at.1, width: 1000, height: 1000 };
    if !pattern {
        let centerlines: Option<Vec<Vec<P2>>> = match m.elements.get(id).filter(|e| m.annotation_in(e, key)) {
            Some(Element::DetailLine(l)) => Some(vec![l.curve.points()]),
            Some(Element::FilledRegion(r)) => Some(r.sketch.iter().map(|l| l.points()).collect()),
            _ => None,
        };
        if let Some(lines) = centerlines {
            let mut out: Vec<_> = lines
                .iter()
                .flat_map(|pts| pts.windows(2))
                .map(|w| (geom::dist_to_segment(at, w[0], w[1]) * scale, w[0], w[1]))
                .filter(|(d, ..)| *d <= 10.5)
                .collect();
            out.sort_by(|a, b| a.0.total_cmp(&b.0));
            return out;
        }
    }
    let bare;
    let m = match crate::graphics::graphics_of(m, key).filter(|g| !g.linework.is_empty()) {
        Some(_) => {
            let mut c = m.clone();
            if let Some(g) = c.elements.get_mut(c.plan_source(key)).and_then(crate::graphics::graphics_mut) {
                g.linework.clear();
            }
            bare = c;
            &bare
        }
        None => m,
    };
    let d = draw(m, key, view);
    let q = view.px(at);
    let near = |a: (f32, f32), b: (f32, f32)| geom::dist_to_segment(P2(f64::from(q.0), f64::from(q.1)), pt(a), pt(b));
    let mut out: Vec<_> = (d.prims.iter().zip(&d.owners).zip(&d.parts))
        .filter(|((_, o), part)| {
            **o == Some(id) && if pattern { **part == Part::Pattern } else { !matches!(part, Part::Text | Part::Pattern) }
        })
        .flat_map(|((p, _), _)| match p {
            Prim::Line { pts, closed, .. } => segments(pts, *closed),
            _ => Vec::new(),
        })
        .map(|(a, b)| (near(a, b), view.mm(a), view.mm(b)))
        .filter(|(dist, ..)| *dist <= 10.5)
        .collect();
    out.sort_by(|x, y| x.0.total_cmp(&y.0));
    out
}

fn pt((x, y): (f32, f32)) -> P2 {
    P2(f64::from(x), f64::from(y))
}

/// A line's straight pieces, round to its first point again where it's closed.
fn segments(pts: &[(f32, f32)], closed: bool) -> Vec<((f32, f32), (f32, f32))> {
    let mut out: Vec<_> = pts.windows(2).map(|w| (w[0], w[1])).collect();
    if closed && pts.len() > 2 {
        out.extend(pts.last().copied().zip(pts.first().copied()));
    }
    out
}

/// The view's Linework: each edge it lists drawn in its line style, or not at all, where its element draws a line along it
/// (within a pixel of it, as far as the two overlap); the rest of the element's lines as they were. One pass over the
/// drawing: an element's lines are split along its edges one after another, in the order the view lists them.
fn linework(d: &mut Drawing, m: &Model, items: &[crate::graphics::Linework]) {
    let px_per_mm = crate::prim::DENSITY as f32 * d.paper;
    let mut edges: std::collections::HashMap<Id, Vec<Edge>> = std::collections::HashMap::new();
    for l in items {
        let Some(id) = m.elements.id(l.element) else { continue };
        let style = l.style.as_ref().and_then(|n| m.line_styles.get(n)).map(|st| {
            let dash = st.pattern.as_ref().and_then(|p| m.line_patterns.get(p)).and_then(|p| p.dash(px_per_mm));
            EdgeStyle {
                pen: st.pen,
                color: Rgb(st.color[0], st.color[1], st.color[2]),
                dash,
                pattern: st.pattern.as_ref().and_then(|n| m.line_patterns.get(n)).filter(|p| !p.is_dash()).cloned(),
            }
        });
        if l.style.is_some() && style.is_none() {
            continue;
        }
        let (a, b) = (pt(d.view.px(l.from)), pt(d.view.px(l.to)));
        let len = a.dist(b);
        if len < 1e-3 {
            continue;
        }
        edges.entry(id).or_default().push(Edge { a, u: (b - a) * (1.0 / len), len, style, k: px_per_mm });
    }
    if edges.is_empty() {
        return;
    }
<<<<<<< HEAD
    let halves = d.take_halves();
||||||| 445c3dcfb
=======
    let subs = d.take_subs();
>>>>>>> bim-par-upstream-moved-s1b
    let prims = std::mem::take(&mut d.prims);
    let (owners, parts, pens) = (std::mem::take(&mut d.owners), std::mem::take(&mut d.parts), std::mem::take(&mut d.pens));
<<<<<<< HEAD
    for ((((prim, owner), part), pen), half) in prims.into_iter().zip(owners).zip(parts).zip(pens).zip(halves) {
||||||| 445c3dcfb
    for (((prim, owner), part), pen) in prims.into_iter().zip(owners).zip(parts).zip(pens) {
=======
    for ((((prim, owner), part), pen), sub) in prims.into_iter().zip(owners).zip(parts).zip(pens).zip(subs) {
        d.sub = sub;
>>>>>>> bim-par-upstream-moved-s1b
        let mine = owner.and_then(|id| edges.get(&id)).filter(|_| !matches!(part, Part::Text | Part::Pattern));
        let (Some(mine), Prim::Line { .. }) = (mine, &prim) else {
            keep(d, prim, owner, part, pen, half);
            continue;
        };
        let mut pieces = vec![(prim, pen)];
        for edge in mine {
            pieces = pieces.into_iter().flat_map(|(prim, pen)| along(prim, pen, edge)).collect();
        }
        for (prim, pen) in pieces {
            let pattern = mine
                .iter()
                .rev()
                .find(|edge| {
                    let Prim::Line { pts, .. } = &prim else { return false };
                    pts.iter().all(|&p| {
                        let p = pt(p) - edge.a;
                        p.cross(edge.u).abs() <= 1.0 && p.dot(edge.u) >= -0.01 && p.dot(edge.u) <= edge.len + 0.01
                    })
                })
                .and_then(|edge| {
                    let style = edge.style.as_ref()?;
                    Some((style.pattern.as_ref()?, style.color, edge.k))
                });
            if let (Some((pattern, color, k)), Prim::Line { pts, .. }, Some(pen)) = (pattern, &prim, pen) {
                for graphic in pattern.geometry(pts, k, d.width(pen), color) {
                    keep(d, graphic.prim, owner, Part::LinePattern, graphic.weighted.then_some(pen), half);
                }
            } else {
                keep(d, prim, owner, part, pen, half);
            }
        }
    }
    d.sub = None;
}

/// An edge of Linework in pixels: its start `a`, the way it runs `u` for `len`, and the style it takes (none, unseen).
struct Edge {
    a: P2,
    u: P2,
    len: f64,
    style: Option<EdgeStyle>,
    k: f32,
}

struct EdgeStyle {
    pen: Pen,
    color: Rgb,
    dash: Option<Vec<f32>>,
    pattern: Option<crate::lines::LinePattern>,
}

/// The line `prim`, split where `edge` begins and ends along it: the pieces on the edge in its style (gone, when it is
/// unseen), the rest as they were. A line off the edge comes back whole.
fn along(prim: Prim, pen: Option<Pen>, edge: &Edge) -> Vec<(Prim, Option<Pen>)> {
    let Prim::Line { pts, width, color, dash, closed, alpha } = &prim else { return vec![(prim, pen)] };
    let Edge { a, u, len, style, .. } = edge;
    // Each piece of the line, marked when it lies on the edge.
    let mut runs: Vec<(bool, Vec<(f32, f32)>)> = Vec::new();
    let mut put = |on: bool, p: P2, q: P2| {
        let (p, q) = ((p.0 as f32, p.1 as f32), (q.0 as f32, q.1 as f32));
        match runs.last_mut() {
            Some((was, run)) if *was == on && run.last() == Some(&p) => run.push(q),
            _ => runs.push((on, vec![p, q])),
        }
    };
    for (p, q) in segments(pts, *closed) {
        let (p, q) = (pt(p), pt(q));
        let across = |r: P2| (r - *a).cross(*u).abs();
        let (sp, sq) = ((p - *a).dot(*u), (q - *a).dot(*u));
        let (lo, hi) = (sp.min(sq).max(0.0), sp.max(sq).min(*len));
        if across(p) > 1.0 || across(q) > 1.0 || hi - lo < 0.5 {
            put(false, p, q);
            continue;
        }
        // Along from p: before the edge, on it, after it.
        let at = |s: f64| p + (q - p) * ((s - sp) / (sq - sp));
        let (s0, s1) = if sp <= sq { (lo, hi) } else { (hi, lo) };
        let (x0, x1) = (at(s0), at(s1));
        if p.dist(x0) > 0.01 {
            put(false, p, x0);
        }
        put(true, x0, x1);
        if x1.dist(q) > 0.01 {
            put(false, x1, q);
        }
    }
    if !runs.iter().any(|(on, _)| *on) {
        return vec![(prim, pen)];
    }
    runs.into_iter()
        .filter_map(|(on, run)| match (on, style) {
            (false, _) => {
                Some((Prim::Line { pts: run, width: *width, color: *color, dash: dash.clone(), closed: false, alpha: *alpha }, pen))
            }
            (true, Some(EdgeStyle { pen: p, color: c, dash: k, .. })) => {
                Some((Prim::Line { pts: run, width: *width, color: *c, dash: k.clone(), closed: false, alpha: *alpha }, Some(*p)))
            }
            (true, None) => None,
        })
        .collect()
}

<<<<<<< HEAD
/// `prim` back in the drawing, with its owner, part, pen and halftone.
fn keep(d: &mut Drawing, prim: Prim, owner: Option<Id>, part: Part, pen: Option<Pen>, half: bool) {
||||||| 445c3dcfb
/// `prim` back in the drawing, with its owner, part and pen.
fn keep(d: &mut Drawing, prim: Prim, owner: Option<Id>, part: Part, pen: Option<Pen>) {
=======
/// `prim` back in the drawing, with its owner, part and pen.
fn keep(d: &mut Drawing, prim: Prim, owner: Option<Id>, part: Part, pen: Option<Pen>) {
    d.subs.resize(d.prims.len(), None);
    d.subs.push(d.sub);
>>>>>>> bim-par-upstream-moved-s1b
    d.prims.push(prim);
    d.owners.push(owner);
    d.parts.push(part);
    d.pens.push(pen);
    if half {
        d.set_half(d.prims.len() - 1);
    }
}

/// A detail group's members where it puts them: its regions under its lines and notes.
pub(crate) fn detail_group(d: &mut Drawing, m: &Model, g: &crate::groups::DetailGroup) {
    let members = crate::groups::placed(m, g);
    for e in &members {
        if let Element::FilledRegion(r) = e {
            filled_region(d, m, r);
        }
    }
    for e in &members {
        match e {
            Element::DetailLine(l) => detail_line(d, m, l),
            Element::Text(n) => note(d, m, n),
            _ => {}
        }
    }
}

/// A text note's type, laid out: what its drawing and a front end's editor read.
pub fn note_layout(m: &Model, n: &Note) -> crate::text::Layout {
    let t = m.text_types.get(&n.type_name).cloned().unwrap_or_default();
    crate::text::layout(&t, &n.text, &crate::text::styles(&t, &n.text, n.override_format, &n.runs))
}

/// Where a note's layout lands in a drawing: the pixel of its top left, the pixels a mm of paper is, and how far it is
/// turned, radians clockwise on screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoteFrame {
    pub at: (f32, f32),
    pub k: f32,
    pub angle: f32,
}

impl NoteFrame {
    /// Point `(x, y)` of the layout (mm, y down) as a pixel of the drawing.
    pub fn px(&self, (x, y): (f64, f64)) -> (f32, f32) {
        let (sin, cos) = self.angle.sin_cos();
        let (x, y) = (x as f32 * self.k, y as f32 * self.k);
        (self.at.0 + x * cos - y * sin, self.at.1 + x * sin + y * cos)
    }

    /// Pixel `p` of the drawing as a point of the layout.
    pub fn mm(&self, p: (f32, f32)) -> (f64, f64) {
        let (sin, cos) = self.angle.sin_cos();
        let (dx, dy) = (p.0 - self.at.0, p.1 - self.at.1);
        let k = self.k.max(f32::EPSILON);
        (f64::from((dx * cos + dy * sin) / k), f64::from((-dx * sin + dy * cos) / k))
    }
}

impl Drawing {
    /// Where note `n` lands in this drawing.
    pub fn note_frame(&self, n: &Note) -> NoteFrame {
        // Counter-clockwise in the view, clockwise on screen.
        NoteFrame { at: self.view.px(n.at), k: self.px(crate::prim::DENSITY as f32), angle: -(n.angle.to_radians() as f32) }
    }
}

/// A text note: its lines down from its top left corner in its type's lettering, turned as it is, its border when its
/// type has one, and its leader with an arrow at its end.
pub(crate) fn note(d: &mut Drawing, m: &Model, n: &Note) {
    let t = m.text_types.get(&n.type_name).cloned().unwrap_or_default();
    let layout = note_layout(m, n);
    let frame = d.note_frame(n);
    let color = Rgb(t.color[0], t.color[1], t.color[2]);
    lettering(d, &layout, frame, color);
    let off = if t.border { t.border_offset } else { 0.4 * t.size };
    if t.border {
        let [l, top, r, b] = layout.frame(t.border_offset);
        let ring = [(l, top), (r, top), (r, b), (l, b)].into_iter().map(|p| frame.px(p)).collect();
        d.stroke(ring, t.border_pen, color, None, true);
    }
    if let Some(to) = n.leader {
        // From the side nearer where it points.
        let to = d.view.px(to);
        let right = frame.mm(to).0 > layout.width / 2.0;
        let from = frame.px((if right { layout.width + off } else { -off }, t.size / 2.0));
        d.stroke(vec![from, to], Pen::PROJECTION, INK, None, false);
        arrow(d, from, to);
    }
}

/// `layout` lettered where `frame` puts it, in `color`: a note's text, or a title block's.
pub(crate) fn lettering(d: &mut Drawing, layout: &crate::text::Layout, frame: NoteFrame, color: Rgb) {
    let f = |(x, y): (f32, f32)| frame.px((f64::from(x), f64::from(y)));
    let k = frame.k;
    let part = std::mem::replace(&mut d.part, Part::Text);
    let drawn = layout.drawn();
    for letter in &drawn.fill {
        d.push(Prim::fill(letter.iter().map(|r| r.iter().copied().map(f).collect()).collect(), color));
    }
    for (pts, width) in drawn.strokes {
        d.push(Prim::line(pts.into_iter().map(f).collect(), (width * k).max(1.0), color, None, false));
    }
    for (a, b) in drawn.underlines {
        d.push(Prim::Line {
            pts: vec![frame.px(a), frame.px(b)],
            width: (drawn.underline_width * k).max(1.0),
            color,
            dash: None,
            closed: false,
            alpha: crate::prim::OPAQUE,
        });
    }
    d.part = part;
}

/// Where lettering with its top left at paper point `top_left`, turned `angle` degrees counter-clockwise, lands in `d`.
pub(crate) fn frame_at(d: &Drawing, top_left: P2, angle: f64) -> NoteFrame {
    NoteFrame { at: d.view.px(top_left), k: d.px(crate::prim::DENSITY as f32), angle: -(angle.to_radians() as f32) }
}

/// A spot elevation's mark at pixel `at`: a triangle standing on the point, and the height it
/// reads over a line beside it, in `units`.
fn spot_mark(d: &mut Drawing, (x, y): (f32, f32), z: Option<f64>, units: Units) {
    let from = d.prims.len();
    d.push(Prim::fill(vec![vec![(x, y), (x + 5.0, y - 8.0), (x - 5.0, y - 8.0)]], INK));
    let text = z.map_or_else(|| "?".into(), |z| height(units, z));
    let w = font::width(&text, 10.0);
    d.stroke(vec![(x - 5.0, y - 8.0), (x + 9.0 + w, y - 8.0)], Pen::PROJECTION, INK, None, false);
    d.text(&text, (x + 7.0 + w / 2.0, y - 16.0), 10.0, INK);
    d.grow(from, (x, y));
}

/// A spot slope: from its point an arrow 24 px long pointing downhill, and the fall over it, as `1.5%`; on the level, `0%`
/// alone; `?` while its host has no top there.
fn slope_mark(d: &mut Drawing, at: P2, read: Option<(f64, Option<P2>)>) {
    let from = d.prims.len();
    let (x, y) = d.view.px(at);
    let text = read.map_or_else(|| "?".into(), |(f, _)| format!("{}%", figure(f)));
    let w = font::width(&text, 10.0);
    match read.and_then(|(_, way)| way) {
        Some(way) => {
            // Downhill on paper: the way in plan, as the view turns it, 24 px long.
            let (fx, fy) = d.view.px(at + way * 1000.0);
            let (dx, dy) = (fx - x, fy - y);
            let n = dx.hypot(dy).max(1e-6);
            let (ux, uy) = (dx / n, dy / n);
            let tip = (x + ux * 24.0, y + uy * 24.0);
            d.stroke(vec![(x, y), tip], Pen::PROJECTION, INK, None, false);
            let back = (tip.0 - ux * 6.0, tip.1 - uy * 6.0);
            let side = (-uy * 3.0, ux * 3.0);
            d.push(Prim::Fill {
                rings: vec![vec![tip, (back.0 + side.0, back.1 + side.1), (back.0 - side.0, back.1 - side.1)]],
                color: INK,
                rule: crate::prim::Rule::NonZero,
                alpha: crate::prim::OPAQUE,
            });
            // Its fall beside the arrow's middle, upright.
            d.text(&text, (x + ux * 12.0 + w / 2.0 + 4.0 * uy.abs(), y + uy * 12.0 - 8.0), 10.0, INK);
        }
        None => d.text(&text, (x + w / 2.0 + 4.0, y - 8.0), 10.0, INK),
    }
    d.grow(from, (x, y));
}

/// A height as a spot elevation reads it, signed: ±0, +3000, -600, +9'-10 1/8".
fn height(units: Units, z: f64) -> String {
    let shown = units.length(z);
    match shown.strip_prefix('-') {
        Some(_) => shown,
        // What rounds to nothing reads as nothing, either side.
        None if units.length(0.0) == shown => format!("±{shown}"),
        None => format!("+{shown}"),
    }
}

/// A tag: a door's mark in a box, a window's in a hexagon, over a paper fill; any other element's label as plain
/// text over a paper fill; with a leader, a line to the point it names.
fn tag(d: &mut Drawing, m: &Model, t: &Tag, rooms: &crate::rooms::Rooms) {
    let Some(anchor) = m.anchor(t.host) else { return };
    let head = anchor + t.offset;
    if t.leader {
        d.line(&[anchor, head], Pen::PROJECTION, INK, false);
    }
    let text = m.tag_text_with(t, rooms);
    let (x, y) = d.view.px(head);
    let from = d.prims.len();
    let (w, h) = ((font::width(&text, 10.0) / 2.0 + 5.0).max(8.0), 8.0);
    let ring = if matches!(m.elements.get(t.host), Some(Element::Window(_))) {
        vec![(x - w - 4.0, y), (x - w, y - h), (x + w, y - h), (x + w + 4.0, y), (x + w, y + h), (x - w, y + h)]
    } else {
        vec![(x - w, y - h), (x + w, y - h), (x + w, y + h), (x - w, y + h)]
    };
    d.push(Prim::fill(vec![ring.clone()], PAPER));
    // Openings' marks sit in a box or a hexagon; anything else's label is plain text.
    if matches!(m.elements.get(t.host), Some(Element::Door(_) | Element::Window(_))) {
        d.stroke(ring, Pen::PROJECTION, INK, None, true);
    }
    d.text(&text, (x, y), 10.0, INK);
    d.grow(from, (x, y));
}

/// A circuit in the plan of its board's level: its home run, a dashed line from its first device toward the board (up to 800 mm,
/// never past the middle) with an arrowhead, and its number in a tag past the head. A circuit with no device, or whose board has no
/// place, is not drawn.
fn circuit_mark(d: &mut Drawing, m: &Model, c: &crate::electrical::Circuit) {
    let Some(from) = c.devices.iter().find_map(|g| m.anchor(*g)) else { return };
    let Some(to) = m.anchor(c.panel) else { return };
    let length = from.dist(to);
    if length < 1.0 {
        return;
    }
    let head = from + (to - from).unit() * (length / 2.0).min(800.0);
    d.dashed(&[from, head], Pen::PROJECTION, INK, false);
    let (a, b) = (d.view.px(from), d.view.px(head));
    let from_prim = d.prims.len();
    let (ux, uy) = arrow(d, a, b);
    // The number, in a tag past the arrowhead.
    let text = c.number.to_string();
    let (x, y) = (b.0 + ux * 16.0, b.1 + uy * 16.0);
    let (w, h) = ((font::width(&text, 10.0) / 2.0 + 5.0).max(8.0), 8.0);
    d.push(Prim::Fill { rings: vec![vec![(x - w, y - h), (x + w, y - h), (x + w, y + h), (x - w, y + h)]], color: PAPER });
    d.text(&text, (x, y), 10.0, INK);
    d.grow(from_prim, (x, y));
}

/// The way a section or elevation looks, on screen (y down).
fn looking_px(view: &View, v: &Section) -> (f32, f32) {
    let (x, y) = view.along(v.looking());
    let n = x.hypot(y).max(1e-12);
    ((x / n) as f32, (y / n) as f32)
}

/// A section's line in plan, dashed, with its head at its start (a flag pointing the way it
/// looks, its name behind it) and a tick at its end.
fn section_mark(d: &mut Drawing, v: &Section) {
    let (a, b) = (d.view.px(v.start), d.view.px(v.end));
    let dash = d.note_dash(&[18.0, 5.0]);
    d.stroke(vec![a, b], Pen::MEDIUM, INK, dash, false);
    let (lx, ly) = looking_px(&d.view, v);
    let len = (b.0 - a.0).hypot(b.1 - a.1).max(1e-3);
    let (ux, uy) = ((b.0 - a.0) / len, (b.1 - a.1) / len);
    let from = d.prims.len();
    d.push(Prim::fill(vec![vec![a, (a.0 + ux * 12.0, a.1 + uy * 12.0), (a.0 + lx * 12.0, a.1 + ly * 12.0)]], INK));
    let back = font::width(&v.name, 10.0) / 2.0 + 8.0;
    d.text(&v.name, (a.0 - ux * back, a.1 - uy * back), 10.0, INK);
    d.grow(from, a);
    let from = d.prims.len();
    d.stroke(vec![b, (b.0 + lx * 9.0, b.1 + ly * 9.0)], Pen::MEDIUM, INK, None, false);
    d.grow(from, b);
}

/// An elevation's marker in plan, where its mark stands (its line's middle unless it was moved apart): a circle with a flag pointing the way it
/// looks, and its name behind it.
fn elevation_mark(d: &mut Drawing, v: &Section) {
    const R: f32 = 9.0;
    let c = d.view.px(crate::elevation::mark(v));
    let from = d.prims.len();
    let ring: Vec<(f32, f32)> = (0..32)
        .map(|i| {
            let t = f64::from(i) * PI / 16.0;
            (c.0 + R * t.cos() as f32, c.1 + R * t.sin() as f32)
        })
        .collect();
    d.push(Prim::fill(vec![ring.clone()], PAPER));
    d.stroke(ring, Pen::BUBBLE, INK, None, true);
    let (lx, ly) = looking_px(&d.view, v);
    let side = (-ly * R * 0.8, lx * R * 0.8);
    let flag = vec![(c.0 + side.0, c.1 + side.1), (c.0 + lx * (R + 7.0), c.1 + ly * (R + 7.0)), (c.0 - side.0, c.1 - side.1)];
    d.push(Prim::fill(vec![flag], INK));
    let back = R + 6.0 + font::width(&v.name, 10.0) / 2.0 * lx.abs() + 6.0 * ly.abs();
    d.text(&v.name, (c.0 - lx * back, c.1 - ly * back), 10.0, INK);
    d.grow(from, c);
}

/// A grid line drawn as a long dash and a dot, with a bubble holding its name beyond each end.
fn grid(d: &mut Drawing, start: P2, end: P2, name: &str) {
    let (a, b) = (d.view.px(start), d.view.px(end));
    // ISO 128-23 draws an axis as a long dash and a dot; a plain dash reads as a hidden edge. The dot
    // is 2 px because egui's kept canvas loses a 1 px one while a view moves (`retained.rs`).
    let dash = d.note_dash(&[14.0, 3.0, 2.0, 3.0]);
    d.stroke(vec![a, b], Pen::PROJECTION, GRID, dash, false);
    let len = (b.0 - a.0).hypot(b.1 - a.1).max(1e-3);
    let dir = ((b.0 - a.0) / len, (b.1 - a.1) / len);
    for ((x, y), k) in [(a, -BUBBLE), (b, BUBBLE)] {
        let from = d.prims.len();
        let c = (x + dir.0 * k, y + dir.1 * k);
        let ring = (0..32).map(|i| {
            let t = f64::from(i) * PI / 16.0;
            (c.0 + BUBBLE * t.cos() as f32, c.1 + BUBBLE * t.sin() as f32)
        });
        d.stroke(ring.collect(), Pen::BUBBLE, GRID, None, true);
        d.text(name, c, 10.0, GRID);
        d.grow(from, (x, y));
    }
}

<<<<<<< HEAD
/// The cameras of the 3D views `shown` (those selected: Revit shows a camera on a plan only then, or with Show Camera) that
/// stand on plan `plan`'s level, as `view` draws it: each one's symbol at its eye, its line to what it looks at and its name,
/// the view as each one's owner, for a front end to draw over the plan and pick.
pub fn camera_marks(m: &Model, plan: impl Key, view: View, shown: &[Id]) -> Drawing {
    let level = m.plan_level(plan).map_or_else(|| m.elements.id(plan), Some);
    let n = scale_of(m, plan);
    let mut d = Drawing::new(view);
    (d.k, d.paper, d.weights) = (annotation(m, plan, view), paper_of(n, view.scale), m.line_weights().at(n));
    for id in shown {
        if let Some(Element::View3D(v)) = m.elements.get(*id)
            && v.camera.is_some_and(|c| m.camera_level(c.eye[2]) == level)
        {
            d.owner = Some(*id);
            camera_mark(&mut d, v);
        }
    }
    d.owner = None;
    d.weigh(|_| true);
    d
}

||||||| 445c3dcfb
=======
/// Site's three origins where `shows` says a view shows them, and `inside` its crop: the Internal Origin as two arrows along
/// the project's x and y, the Project Base Point as a circle with a cross in it, the Survey Point as a circle with a
/// triangle in it, as Revit draws them. Annotation-sized, and no element's, so never picked.
pub(crate) fn origin_marks(d: &mut Drawing, m: &Model, shows: impl Fn(&str) -> bool, to: impl Fn([f64; 3]) -> Option<P2>) {
    const R: f32 = 9.0;
    const BLUE: Rgb = Rgb(40, 80, 170);
    let ring = |c: (f32, f32)| -> Vec<(f32, f32)> {
        (0..40)
            .map(|i| {
                let t = f64::from(i) * PI / 20.0;
                (c.0 + R * t.cos() as f32, c.1 + R * t.sin() as f32)
            })
            .collect()
    };
    let co = &m.coordinates;
    use crate::coordinates::Point;
    d.owner = Point::Internal.id(m);
    if shows("internalorigin")
        && let Some(at) = to([0.0; 3])
    {
        let (x, y) = d.view.px(at);
        let from = d.prims.len();
        for (ink, (dx, dy)) in [(Rgb(200, 40, 40), (1.0, 0.0)), (Rgb(30, 150, 60), (0.0, -1.0))] {
            let tip = (x + dx * 24.0, y + dy * 24.0);
            d.stroke(vec![(x, y), tip], Pen::PROJECTION, ink, None, false);
            let (px, py) = (-dy, dx);
            let head = vec![
                (tip.0 - dx * 6.0 + px * 3.5, tip.1 - dy * 6.0 + py * 3.5),
                tip,
                (tip.0 - dx * 6.0 - px * 3.5, tip.1 - dy * 6.0 - py * 3.5),
            ];
            d.stroke(head, Pen::PROJECTION, ink, None, false);
        }
        d.grow(from, (x, y));
        d.on_top.extend(d.owner);
    }
    d.owner = Point::Base.id(m);
    if shows("projectbasepoint")
        && let Some(at) = to(co.base)
    {
        let c = d.view.px(at);
        let from = d.prims.len();
        d.stroke(ring(c), Pen::PROJECTION, BLUE, None, true);
        let k = R * std::f32::consts::FRAC_1_SQRT_2;
        d.stroke(vec![(c.0 - k, c.1 - k), (c.0 + k, c.1 + k)], Pen::PROJECTION, BLUE, None, false);
        d.stroke(vec![(c.0 - k, c.1 + k), (c.0 + k, c.1 - k)], Pen::PROJECTION, BLUE, None, false);
        d.grow(from, c);
        d.on_top.extend(d.owner);
    }
    d.owner = Point::Survey.id(m);
    if shows("surveypoint")
        && let Some(at) = to(co.survey)
    {
        let c = d.view.px(at);
        let from = d.prims.len();
        d.stroke(ring(c), Pen::PROJECTION, BLUE, None, true);
        let h = R * 0.8;
        d.stroke(vec![(c.0, c.1 - h), (c.0 + h * 0.87, c.1 + h * 0.5), (c.0 - h * 0.87, c.1 + h * 0.5)], Pen::PROJECTION, BLUE, None, true);
        d.grow(from, c);
        d.on_top.extend(d.owner);
    }
    d.owner = None;
}

>>>>>>> bim-par-upstream-moved-s1b
/// A camera's symbol in plan, at its eye: a little body pointing the way it looks, a line to what it looks at, and its name
/// behind it. Drawn as a section's or an elevation's mark is (the symbol grows with the view's annotation).
fn camera_mark(d: &mut Drawing, v: &View3D) {
    let Some(cam) = v.camera else { return };
    let a = d.view.px(P2(cam.eye[0], cam.eye[1]));
    let b = d.view.px(P2(cam.target[0], cam.target[1]));
    // The line to what it looks at, dashed, at the model's size.
    let dash = d.dash(&[12.0, 6.0]);
    d.stroke(vec![a, b], Pen::PROJECTION, INK, dash, false);
    // The symbol, drawn at its own size then grown as the view's annotation is.
    let len = (b.0 - a.0).hypot(b.1 - a.1).max(1e-3);
    let (ux, uy) = ((b.0 - a.0) / len, (b.1 - a.1) / len);
    let (px, py) = (-uy, ux);
    let from = d.prims.len();
    // The body: a small box square to the line, centred a little behind the eye.
    let (back, half, depth) = (-7.0f32, 9.0f32, 8.0f32);
    let c = (a.0 + ux * back, a.1 + uy * back);
    let body = vec![
        (c.0 - ux * depth + px * half, c.1 - uy * depth + py * half),
        (c.0 + ux * depth + px * half, c.1 + uy * depth + py * half),
        (c.0 + ux * depth - px * half, c.1 + uy * depth - py * half),
        (c.0 - ux * depth - px * half, c.1 - uy * depth - py * half),
    ];
    d.push(Prim::fill(vec![body.clone()], PAPER));
    d.stroke(body, Pen::BUBBLE, INK, None, true);
    // The lens: a small dark circle at the front, toward the target.
    let lc = (c.0 + ux * (depth + 3.0), c.1 + uy * (depth + 3.0));
    let ring: Vec<(f32, f32)> = (0..16)
        .map(|i| (lc.0 + 3.5 * (f64::from(i) * PI / 8.0).cos() as f32, lc.1 + 3.5 * (f64::from(i) * PI / 8.0).sin() as f32))
        .collect();
    d.push(Prim::fill(vec![ring], INK));
    // Its name behind the eye, against the way it looks.
    let name_at = (a.0 - ux * (14.0 + font::width(&v.name, 10.0) / 2.0), a.1 - uy * (14.0 + font::width(&v.name, 10.0) / 2.0));
    d.text(&v.name, name_at, 10.0, INK);
    d.grow(from, a);
}

/// A camera seen in plan as Revit shows it while its view is selected (Show Camera): its eye, its target, and its view cone,
/// the field of view's two sides out to the far clip plane and the far clip line across them. Each point is a grip: the eye
/// moves the camera (the target stays), the target aims it, the far line's middle sets the far clip, a side's middle the
/// field of view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cone {
    pub eye: P2,
    pub target: P2,
    /// The far clip line's ends, left and right as the camera looks, and its middle.
    pub far_left: P2,
    pub far_right: P2,
    pub far: P2,
    /// Each side's middle, left then right: the field of view's grips.
    pub sides: [P2; 2],
    /// How far ahead of the eye the far line is in plan, mm.
    pub reach: f64,
    /// Whether the far line clips (Clip Manually on); else it only shows the cone going on past the target.
    pub clipped: bool,
}

/// The plan's unit way from the eye toward the target, and how steeply it looks (the cosine of its pitch): none for a camera
/// looking straight up or down.
fn plan_way(cam: &crate::model::ViewCamera) -> Option<(P2, f64)> {
    let d = P2(cam.target[0] - cam.eye[0], cam.target[1] - cam.eye[1]);
    let across = d.0.hypot(d.1);
    let whole = cam.target_distance();
    (across > TOL && whole > TOL).then(|| (P2(d.0 / across, d.1 / across), across / whole))
}

/// The cone of 3D view `v`'s camera in plan: out to its far clip plane while Clip Manually is on, else a quarter past its
/// target (so the far line's grip stands clear of the target's). None for a view without a camera, or
/// one looking straight down.
pub fn camera_cone(v: &View3D) -> Option<Cone> {
    let cam = v.camera?;
    let lens = v.perspective.map_or(crate::camera::LENS, |p| p.lens);
    cone_of(&cam, lens, v.lens().is_some())
}

/// [`camera_cone`] for camera `cam` through focal length `lens`, in `perspective` or orthographic. Its far clip (in
/// perspective only, which alone clips) is a plane square to the way the picture looks: with the tilt corrected, the way
/// turned by it (upright for a two-point perspective), so the cone reaches as far on the plan as the plane cuts.
pub fn cone_of(cam: &crate::model::ViewCamera, lens: f64, perspective: bool) -> Option<Cone> {
    let (way, cos) = plan_way(cam)?;
    let eye = P2(cam.eye[0], cam.eye[1]);
    let target = P2(cam.target[0], cam.target[1]);
    let clipped = cam.physical.clip_on && perspective;
    let pitch = cos.clamp(-1.0, 1.0).acos().copysign(cam.target[2] - cam.eye[2]) - cam.vertical_tilt().atan();
    let reach = if clipped { cam.physical.far * pitch.clamp(-1.55, 1.55).cos() } else { eye.dist(target) * 1.25 };
    let half = (crate::camera::field_of_view(lens, &cam.physical) / 2.0).to_radians();
    let side = |k: f64| {
        let (c, s) = (half.cos(), half.sin() * k);
        let dir = P2(way.0 * c - way.1 * s, way.0 * s + way.1 * c);
        eye + dir * (reach / half.cos().max(1e-6))
    };
    let (far_left, far_right) = (side(1.0), side(-1.0));
    let far = eye + way * reach;
    let mid = |a: P2| eye + (a - eye) * 0.5;
    Some(Cone { eye, target, far_left, far_right, far, sides: [mid(far_left), mid(far_right)], reach, clipped })
}

/// Where a camera's grip, dragged to plan point `to`, puts it, as the `camera` command's params: the eye (`which` 0, its
/// height kept, the target staying), the target (1), the far clip (2: Clip Manually on, as far along the way it looks as `to`
/// is), a side (3 or 4: the field of view twice the angle `to` makes with the way it looks). None where it would put nothing.
pub fn camera_grip(cam: &crate::model::ViewCamera, which: usize, to: P2) -> Option<serde_json::Value> {
    let (way, cos) = plan_way(cam)?;
    let eye = P2(cam.eye[0], cam.eye[1]);
    match which {
        0 => Some(serde_json::json!({"eye": [to.0, to.1, cam.eye[2]]})),
        1 => (to.dist(eye) > TOL).then(|| serde_json::json!({"target": [to.0, to.1, cam.target[2]]})),
        2 => {
            let along = (to - eye).dot(way);
            (along > TOL).then(|| serde_json::json!({"clip": true, "far": (along / cos.max(1e-6)).max(cam.physical.near + 1.0)}))
        }
        3 | 4 => {
            let d = to - eye;
            let along = d.dot(way);
            let off = (way.0 * d.1 - way.1 * d.0).abs();
            // Within what a camera's lens sees ([`fov_limits`](crate::camera::fov_limits)), as far as the drag goes.
            let (narrow, wide) = crate::camera::fov_limits();
            (along > TOL).then(|| serde_json::json!({"fov": (2.0 * off.atan2(along).to_degrees()).clamp(narrow + 1e-3, wide - 1e-3)}))
        }
        _ => None,
    }
}

/// The camera's cone over a plan drawn through `v`: its sides and far line, the line to its target, and a grip at each
/// point, as [`Cone`] lists them; for a front end to draw in its own colours.
pub fn cone_lines(c: &Cone) -> [[P2; 2]; 4] {
    [[c.eye, c.far_left], [c.eye, c.far_right], [c.far_left, c.far_right], [c.eye, c.target]]
}

/// The eye of the nearest camera whose mark (body, lens or name) the cursor at pixel `at` is over, so that a click on
/// the mark lands on the camera's eye, never on a corner of its symbol. None off a camera's mark. The body, lens and
/// name sizes are those `render::camera_mark` draws with.
pub fn camera_at(m: &Model, level: Id, v: &View, at: (f32, f32), shown: &[Id]) -> Option<(Id, P2)> {
    let (x, y) = at;
    let plan = m.plan_level(level).unwrap_or(level);
    shown
        .iter()
        .filter_map(|&id| {
            let Some(Element::View3D(view)) = m.elements.get(id) else { return None };
            let c = view.camera?;
            if m.camera_level(c.eye[2]) != Some(plan) {
                return None;
            }
            let eye = P2(c.eye[0], c.eye[1]);
            let target = P2(c.target[0], c.target[1]);
            let a = v.px(eye);
            let b = v.px(target);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let len = (dx * dx + dy * dy).sqrt();
            let (ux, uy) = if len > 1e-6 { (dx / len, dy / len) } else { (1.0, 0.0) };
            let (px, py) = (-uy, ux);
            let (back, half, depth) = (-7.0, 9.0, 8.0);
            let c = (a.0 + ux * back, a.1 + uy * back);
            let body = [
                (c.0 - ux * depth + px * half, c.1 - uy * depth + py * half),
                (c.0 + ux * depth + px * half, c.1 + uy * depth + py * half),
                (c.0 + ux * depth - px * half, c.1 + uy * depth - py * half),
                (c.0 - ux * depth - px * half, c.1 - uy * depth - py * half),
            ];
            let lens = (c.0 + ux * (depth + 3.0), c.1 + uy * (depth + 3.0));
            let w = font::width(&view.name, 10.0);
            let name = (a.0 - ux * (14.0 + w / 2.0), a.1 - uy * (14.0 + w / 2.0));
            let on_body = inside_polygon((x, y), &body);
            let on_lens = (x - lens.0).powi(2) + (y - lens.1).powi(2) <= 5.5f32.powi(2);
            let on_name = (x - name.0).abs() <= w / 2.0 + 2.0 && (y - name.1).abs() <= 7.0;
            (on_body || on_lens || on_name).then_some(((x - a.0).powi(2) + (y - a.1).powi(2), id, eye))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, id, eye)| (id, eye))
}

/// Whether `p` lies inside `polygon`, by the even-odd rule. A camera's mark is a turned box, so its corners are not
/// axis-aligned.
fn inside_polygon(p: (f32, f32), polygon: &[(f32, f32)]) -> bool {
    let mut inside = false;
    let mut j = polygon.len().saturating_sub(1);
    for i in 0..polygon.len() {
        let (xi, yi) = polygon[i];
        let (xj, yj) = polygon[j];
        if (yi > p.1) != (yj > p.1) && p.0 < (xj - xi) * (p.1 - yi) / (yj - yi) + xi {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn hex(c: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", c.0, c.1, c.2)
}

/// A dash's lengths, a space between each: as SVG's `stroke-dasharray` and PDF's `d` take them.
pub(crate) fn spaced(dash: &[f32]) -> String {
    dash.iter().map(f32::to_string).collect::<Vec<_>>().join(" ")
}

/// SVG path data for a polyline or ring.
fn path_data(pts: &[(f32, f32)], closed: bool) -> String {
    let mut s = String::new();
    for (i, (x, y)) in pts.iter().enumerate() {
        let _ = write!(s, "{}{x:.1} {y:.1}", if i == 0 { "M" } else { " L" });
    }
    if closed {
        s.push_str(" Z");
    }
    s
}

/// The drawing as SVG. Each run of primitives that draw one element sits in `<g data-id="…">`, the element's id in the
/// model, so a page showing it can pick and highlight elements; primitives of no element stand bare. Painting order is the
/// display list's: a group never reorders what it holds.
pub fn svg(d: &Drawing) -> String {
    let (w, h) = (d.view.width, d.view.height);
    let mut s = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}"><rect width="{w}" height="{h}" fill="{}"/>"#,
        hex(PAPER)
    );
    let mut open: Option<Id> = None;
    for (i, p) in d.prims.iter().enumerate() {
        let owner = d.owners.get(i).copied().flatten();
        if owner != open {
            if open.is_some() {
                s.push_str("</g>");
            }
            if let Some(id) = owner {
                let _ = write!(s, r#"<g data-id="{id}">"#);
            }
            open = owner;
        }
        let _ = match p {
            Prim::Fill { rings, color, rule, alpha } => {
                let data: Vec<String> = rings.iter().map(|r| path_data(r, true)).collect();
                let rule = if *rule == Rule::EvenOdd { r#" fill-rule="evenodd""# } else { "" };
                write!(s, r#"<path d="{}" fill="{}"{rule}{}/>"#, data.join(" "), hex(*color), opacity("fill", *alpha))
            }
            Prim::Line { pts, width, color, dash, closed, alpha } => {
                let dash = dash.as_ref().map_or_else(String::new, |d| format!(r#" stroke-dasharray="{}""#, spaced(d)));
                // A hairline (pen 0) is one pixel of whatever shows the SVG, at any zoom.
                let width = if *width > 0.0 { format!(r#"{width}""#) } else { r#"1" vector-effect="non-scaling-stroke""#.to_string() };
                write!(
                    s,
                    r#"<path d="{}" fill="none" stroke="{}" stroke-width="{width} stroke-linecap="round" stroke-linejoin="{}"{dash}{}/>"#,
                    path_data(pts, *closed),
                    hex(*color),
                    if d.mitred(i) { "miter" } else { "round" },
                    opacity("stroke", *alpha)
                )
            }
            Prim::Image { at, width, height, rgba, .. } => match picture(*width, *height, rgba).and_then(|pm| pm.encode_png().ok()) {
                Some(png) => write!(
                    s,
                    r#"<image x="{}" y="{}" width="{width}" height="{height}" href="data:image/png;base64,{}"/>"#,
                    at.0,
                    at.1,
                    crate::files::base64(&png)
                ),
                None => Ok(()),
            },
        };
    }
    if open.is_some() {
        s.push_str("</g>"); // the group of the element drawn last
    }
    s.push_str("</svg>\n");
    s
}

/// An SVG paint's opacity attribute (`fill` or `stroke`), when it isn't opaque.
fn opacity(paint: &str, alpha: u8) -> String {
    if alpha == OPAQUE { String::new() } else { format!(r#" {paint}-opacity="{:.3}""#, f32::from(alpha) / 255.0) }
}

fn path(rings: &[&[(f32, f32)]], closed: bool) -> Option<tiny_skia::Path> {
    let mut pb = PathBuilder::new();
    for ring in rings {
        for (i, &(x, y)) in ring.iter().enumerate() {
            if i == 0 { pb.move_to(x, y) } else { pb.line_to(x, y) }
        }
        if closed {
            pb.close();
        }
    }
    pb.finish()
}

/// `d`'s pixels, row by row as red, green, blue and alpha, drawn on paper or over `under` (a section's picture at its size):
/// what a front end shows as a texture.
pub fn rgba(d: &Drawing, under: Option<&view3d::Image>) -> Result<Vec<u8>, String> {
    let mut pm = match under.filter(|i| i.width == d.view.width && i.height == d.view.height) {
        Some(i) => picture(i.width, i.height, &i.rgba).ok_or("the image size is out of range")?,
        None => {
            let mut pm = Pixmap::new(d.view.width, d.view.height).ok_or("the image size is out of range")?;
            pm.fill(Color::from_rgba8(PAPER.0, PAPER.1, PAPER.2, 255));
            pm
        }
    };
    paint(&mut pm, d, Transform::identity(), None);
    Ok(pm.take())
}

/// A family's floor plan (F4), as Revit's family editor draws it: the project's plan of `level` (`draw`), and over it each
/// component's forms seen from above whatever their height (a family's plan sees all of it), and where a form crosses the
/// cut plane, its cut outline in the cut pen ([`crate::family::views::plan_cut`]). Project plans never cut a component.
pub(crate) fn family_plan(m: &Model, level: Id, view: View) -> Drawing {
    let mut d = draw(m, level, view);
    let cut = m.level(level).map_or(crate::model::CUT_HEIGHT, |l| l.view_range.cut);
    let look = Look::of(m, level);
    let mut extra = Drawing::new(view);
    (extra.k, extra.paper, extra.detail, extra.weights) = (d.k, d.paper, d.detail, d.weights);
    for (&id, e) in m.elements.iter() {
        let Element::Component(c) = e else { continue };
        if !look.shows(id) {
            continue;
        }
        let mut pieces = m.component_pieces(c);
        pieces.retain(|p| plan_draws(p, d.detail, cut));
        extra.owner = Some(id);
        extra.part(Part::Projection);
        component(&mut extra, m, &pieces);
        extra.part(Part::Cut);
        for p in pieces.iter().filter(|p| p.bottom < cut && p.top > cut) {
            for ring in crate::family::views::plan_cut(&p.tris, cut) {
                extra.line(&ring, Pen::CUT, INK, true);
            }
        }
    }
    extra.owner = None;
    extra.part(Part::Projection);
    extra.by_category(|o, sub| style_of(m, o, sub));
    look.dress(&mut extra);
    extra.weigh(|o| annotates(m, o));
    let subs = extra.take_subs();
    for ((((prim, owner), part), pen), sub) in extra.prims.into_iter().zip(extra.owners).zip(extra.parts).zip(extra.pens).zip(subs) {
        d.subs.resize(d.prims.len(), None);
        d.subs.push(sub);
        d.prims.push(prim);
        d.owners.push(owner);
        d.parts.push(part);
        d.pens.push(pen);
    }
    d
}

/// A picture of `width` x `height` premultiplied RGBA pixels as a PNG: what a front end's screenshot is written as.
pub fn rgba_png(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    if rgba.len() as u64 != u64::from(width) * u64::from(height) * 4 {
        return Err(format!("{} bytes aren't a picture of {width} x {height}", rgba.len()));
    }
    picture(width, height, rgba).ok_or("the image size is out of range")?.encode_png().map_err(|e| e.to_string())
}

pub fn png(d: &Drawing) -> Result<Vec<u8>, String> {
    let mut pm = Pixmap::new(d.view.width, d.view.height).ok_or("the image size is out of range")?;
    pm.fill(Color::from_rgba8(PAPER.0, PAPER.1, PAPER.2, 255));
    paint(&mut pm, d, Transform::identity(), None);
    pm.encode_png().map_err(|e| e.to_string())
}

<<<<<<< HEAD
/// A picture's pixels (each its colour and how opaque it is, as a front end takes them) as a pixmap, whose colours are
/// times how opaque they are.
||||||| 445c3dcfb
/// A picture's pixels as a pixmap.
=======
/// The most pixels [`raster`] makes: a page at 1200 dpi on A0 is about 700 million, too many for memory; this is A1 at 600.
pub const MAX_RASTER_PIXELS: u64 = 300_000_000;

/// `d` painted on white paper `width` × `height` px, each of its pixels `k` of the paper's and the drawing's origin at `(x, y)`
/// of it, painted only inside `clip` (left, top, width, height, px) when there is one: its pixels as RGBA, row by row, every
/// one opaque. What a page printed from a drawing at a scale is made of.
pub fn raster(d: &Drawing, width: u32, height: u32, k: f32, (x, y): (f32, f32), clip: Option<[f32; 4]>) -> Result<Vec<u8>, String> {
    if u64::from(width) * u64::from(height) > MAX_RASTER_PIXELS {
        return Err(format!("a picture {width} × {height} px is too large to make; lower its resolution"));
    }
    if !(k.is_finite() && k > 0.0 && x.is_finite() && y.is_finite()) {
        return Err("the drawing's place on the picture is not a number".to_string());
    }
    let mut pm = Pixmap::new(width, height).ok_or("the image size is out of range")?;
    pm.fill(Color::from_rgba8(PAPER.0, PAPER.1, PAPER.2, 255));
    let mask = match clip {
        Some([l, t, w, h]) => {
            let mut mask = tiny_skia::Mask::new(width, height).ok_or("the image size is out of range")?;
            let rect = tiny_skia::Rect::from_xywh(l, t, w, h).ok_or("the printable area is empty")?;
            mask.fill_path(&PathBuilder::from_rect(rect), FillRule::Winding, false, Transform::identity());
            Some(mask)
        }
        None => None,
    };
    paint(&mut pm, d, Transform::from_row(k, 0.0, 0.0, k, x, y), mask.as_ref());
    Ok(pm.take())
}

/// A picture's pixels as a pixmap.
>>>>>>> bim-par-upstream-moved-s1b
fn picture(width: u32, height: u32, rgba: &[u8]) -> Option<Pixmap> {
    let mut held = rgba.to_vec();
    for px in held.as_chunks_mut::<4>().0 {
        let a = u16::from(px[3]);
        if a < 255 {
            for c in &mut px[..3] {
                *c = (u16::from(*c) * a / 255) as u8;
            }
        }
    }
    Pixmap::from_vec(held, IntSize::from_wh(width, height)?)
}

/// The display list drawn over what `pm` holds.
fn paint(pm: &mut Pixmap, d: &Drawing, t: Transform, clip: Option<&tiny_skia::Mask>) {
    for (i, p) in d.prims.iter().enumerate() {
        let mut paint = Paint { anti_alias: true, ..Paint::default() };
        match p {
            Prim::Fill { rings, color, rule, alpha } => {
                paint.set_color_rgba8(color.0, color.1, color.2, *alpha);
                let rings: Vec<&[(f32, f32)]> = rings.iter().map(Vec::as_slice).collect();
                let rule = if *rule == Rule::EvenOdd { FillRule::EvenOdd } else { FillRule::Winding };
                if let Some(path) = path(&rings, true) {
<<<<<<< HEAD
                    pm.fill_path(&path, &paint, rule, Transform::identity(), None);
||||||| 445c3dcfb
                    pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
=======
                    pm.fill_path(&path, &paint, FillRule::Winding, t, clip);
>>>>>>> bim-par-upstream-moved-s1b
                }
            }
            Prim::Line { pts, width, color, dash, closed, alpha } => {
                paint.set_color_rgba8(color.0, color.1, color.2, *alpha);
                let stroke = Stroke {
                    width: *width,
                    line_cap: LineCap::Round,
                    line_join: if d.mitred(i) { LineJoin::Miter } else { LineJoin::Round },
                    dash: dash.clone().and_then(|d| StrokeDash::new(d, 0.0)),
                    ..Stroke::default()
                };
                if let Some(path) = path(&[pts], *closed) {
                    pm.stroke_path(&path, &paint, &stroke, t, clip);
                }
            }
            Prim::Image { at, width, height, rgba, .. } => {
                if let Some(img) = picture(*width, *height, rgba) {
                    // At its own size it lands on whole pixels, as it always has; scaled, it is smoothed.
                    let (x, y, quality) = if t.is_identity() {
                        (at.0.round() as i32, at.1.round() as i32, tiny_skia::FilterQuality::Nearest)
                    } else {
                        (0, 0, tiny_skia::FilterQuality::Bilinear)
                    };
                    let t = if t.is_identity() { t } else { t.pre_translate(at.0, at.1) };
                    pm.draw_pixmap(x, y, img.as_ref(), &PixmapPaint { quality, ..PixmapPaint::default() }, t, clip);
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "render_tests.rs"]
mod tests;

<<<<<<< HEAD
#[cfg(test)]
#[path = "lines_pattern_tests.rs"]
mod lines_pattern_tests;
||||||| 445c3dcfb
    /// A room's colour fills its region on the plan, under its name, and a project file keeps it.
    #[test]
    fn a_rooms_colour_fills_its_region_on_the_plan_and_the_file_keeps_it() {
        let mut s = house();
        let room = s.model.elements.iter().find(|(_, e)| matches!(e, Element::Room(_))).map(|(id, _)| *id).unwrap();
        let level = s.model.levels()[0].0;
        let view = View { scale: 0.05, cx: 4000.0, cy: 3000.0, width: 800, height: 600 };
        let fills = |m: &Model| {
            draw(m, level, view).prims.iter().filter(|p| matches!(p, Prim::Fill { color, .. } if *color == Rgb(200, 120, 40))).count()
        };
        assert_eq!(fills(&s.model), 0);
        s.execute("modify", &serde_json::json!({"ids": [room], "colour": [200, 120, 40]})).unwrap();
        assert_eq!(fills(&s.model), 1, "its region, in its colour");
        let (back, left_out) = Model::read(&s.model.to_json().unwrap()).unwrap();
        assert!(left_out.is_empty() && fills(&back) == 1, "{left_out:?}");
    }

    fn house() -> Session {
        let mut s = Session::new();
        s.script(
            r#"wall {"points": [[0,0],[8000,0],[8000,6000],[0,6000]], "closed": true}
               door {"at": [2000, 0]}
               window {"at": [8000, 3000]}
               room {"point": [4000, 3000], "name": "Living"}
               grid {"start": [0, -2000], "end": [0, 8000]}"#,
        )
        .unwrap();
        s
    }

    fn pixel(png: &[u8], (x, y): (f32, f32)) -> (u8, u8, u8) {
        let pm = tiny_skia::Pixmap::decode_png(png).unwrap();
        let c = pm.pixel(x as u32, y as u32).unwrap();
        (c.red(), c.green(), c.blue())
    }

    /// Without its lookup a model finds its levels and hosts by going through every element, for each element it prepares:
    /// 116 s for the 100-storey tower, not 2 s. Every way of making a work builds it first.
    #[test]
    fn a_works_elements_are_in_id_order_and_each_finds_its_box() {
        let m = crate::sample::tower::drawn(crate::sample::tower::Plate::SMALL, 2, Default::default()).unwrap();
        for work in [SectionWork::new(&m), SectionWork::new_deferred(&m), SectionCache::default().work(&m)] {
            assert!(work.placed.windows(2).all(|w| w[0].0 < w[1].0), "by id, as a box is searched for");
            for ((id, _), b) in work.placed.iter().zip(&work.boxes) {
                assert_eq!(work.box_of(*id), b.as_ref());
            }
        }
    }

    #[test]
    fn every_section_work_prepares_on_a_built_lookup() {
        let s = house();
        let never = || false;
        type Maker<'a> = (&'a str, &'a dyn Fn(&Model));
        let makers: [Maker; 5] = [
            ("new", &|m| drop(SectionWork::new(m))),
            ("new_cancellable", &|m| drop(SectionWork::new_cancellable(m, &never))),
            ("new_deferred", &|m| drop(SectionWork::new_deferred(m))),
            ("new_deferred_cancellable", &|m| drop(SectionWork::new_deferred_cancellable(m, &never))),
            ("SectionCache::work", &|m| drop(SectionCache::default().work(m))),
        ];
        for (name, make) in makers {
            let bare = (*s.model).clone();
            assert!(bare.derived.made(&bare.elements).is_none(), "a copy starts without its lookup");
            make(&bare);
            assert!(bare.derived.made(&bare.elements).is_some(), "{name} prepared without the model's lookup");
        }
    }

    #[test]
    fn deferred_component_queries_keep_the_full_geometry_oracles() {
        let mut s = house();
        s.execute("component", &serde_json::json!({"family":"Desk","type":"1400 x 700","at":[4000,3000],"offset":300})).unwrap();
        let id = s.execute("section", &serde_json::json!({"start":[-1000,-1000],"end":[9000,-1000]})).unwrap()["id"].as_u64().unwrap();
        let work = SectionWork::new_deferred(&s.model);
        let view = section_fit_with(&s.model, &work, id, 400, 300);
        let overlay = SectionOverlay::new(&s.model, &work, id, view);
        let picture = section_picture_with(&s.model, &work, id, view, &[]).unwrap();
        assert!(!png(&overlay.draw(&s.model, Some(&picture))).unwrap().is_empty());
        assert_eq!(work.preparation_stats().resolved_components, 0);
    }

    #[test]
    fn cancelled_section_stages_do_not_publish_partial_geometry_or_pictures() {
        let mut s = house();
        let id = s.execute("section", &serde_json::json!({"start": [-1000,3000], "end": [9000,3000]})).unwrap()["id"].as_u64().unwrap();
        assert!(SectionWork::new_cancellable(&s.model, &|| true).is_none());
        let calls = std::sync::atomic::AtomicUsize::new(0);
        assert!(SectionWork::new_cancellable(&s.model, &|| calls.fetch_add(1, std::sync::atomic::Ordering::Relaxed) >= 3).is_none());
        assert!(calls.load(std::sync::atomic::Ordering::Relaxed) <= 6, "geometry must stop within a few cancellation checkpoints");
        let work = SectionWork::new(&s.model);
        let view = section_fit(&s.model, id, 400, 300);
        assert!(SectionOverlay::new_cancellable(&s.model, &work, id, view, &|| true).is_none());
        assert!(section_picture_cancellable(&s.model, &work, id, view, &[], &|| true).is_none());
        let picture = section_picture_cancellable(&s.model, &work, id, view, &[], &|| false).unwrap();
        picture.same_as(&section_picture(&s.model, id, view, &[]).unwrap()).unwrap();
    }

    #[test]
    fn retained_section_tints_match_fresh_pictures_and_region_ink() {
        let mut s = house();
        let id = s.execute("section", &serde_json::json!({"start": [-1000,3000], "end": [9000,3000]})).unwrap()["id"].as_u64().unwrap();
        s.execute(
            "filled_region",
            &serde_json::json!({"view": id, "type": "Crosshatch", "sketch": [
                [[0,0],[10000,0]], [[10000,0],[10000,4000]], [[10000,4000],[0,4000]], [[0,4000],[0,0]]
            ]}),
        )
        .unwrap();
        let view = section_fit(&s.model, id, 400, 300);
        let work = SectionWork::new(&s.model);
        let overlay = SectionOverlay::new(&s.model, &work, id, view);
        for (level, ends) in overlay.levels() {
            assert_eq!(Some(*ends), level_ends(&s.model, *level, id));
        }
        let mut image = section_picture(&s.model, id, view, &[]).unwrap();
        let original = image.rgba.clone();
        let visible: Vec<_> = image.shows().into_iter().collect();
        assert!(!visible.is_empty());
        let mut paints: Vec<_> = visible.iter().map(|id| vec![(*id, Rgb(37, 99, 235))]).collect();
        paints.push(visible.iter().map(|id| (*id, Rgb(220, 40, 60))).collect());
        paints.push(vec![]);
        for tints in paints {
            assert!(image.retint_section(&tints));
            if !tints.is_empty() {
                assert_ne!(image.rgba, original, "the fixture must exercise tinted pixels");
            }
            let fresh = section_picture(&s.model, id, view, &tints).unwrap();
            image.same_as(&fresh).unwrap();
            assert_eq!(png(&overlay.draw(&s.model, Some(&image))).unwrap(), png(&section_over(&s.model, id, view, &fresh)).unwrap());
        }
        assert_eq!(image.rgba, original, "clearing selection restores the original paint");
    }

    #[test]
    fn plans_fill_cut_walls_with_poche_and_open_them_at_doors() {
        let s = house();
        let d = plan(&s.model, 100000, 800, 600);
        let png = png(&d).unwrap();
        assert_eq!(pixel(&png, d.view.px(P2(6000.0, 0.0))), (POCHE.0, POCHE.1, POCHE.2), "solid wall");
        assert_eq!(pixel(&png, d.view.px(P2(2000.0, 0.0))), (255, 255, 255), "the door's gap");
        assert_eq!(pixel(&png, d.view.px(P2(1000.0, 5000.0))), (255, 255, 255), "the room, away from its tag");
    }

    #[test]
    fn wall_corners_close_solid_without_a_notch() {
        let s = house();
        let d = plan(&s.model, 100000, 800, 600);
        let png = png(&d).unwrap();
        // Where the top and right walls overlap, and the square their ends stretch over, inside their outline.
        assert_eq!(pixel(&png, d.view.px(P2(8000.0, 6000.0))), (POCHE.0, POCHE.1, POCHE.2));
        assert_eq!(pixel(&png, d.view.px(P2(8020.0, 6020.0))), (POCHE.0, POCHE.1, POCHE.2));
    }

    /// Every pixel of the plan inside `outline` (`MARGIN` mm in from its edge, where its own inked edge ends) is poche: nothing is
    /// drawn inside a column.
    fn solid_inside(d: &Drawing, png: &[u8], outline: &[P2], what: &str) {
        let (lo, hi) = outline.iter().fold((P2(f64::MAX, f64::MAX), P2(f64::MIN, f64::MIN)), |(lo, hi), q| {
            (P2(lo.0.min(q.0), lo.1.min(q.1)), P2(hi.0.max(q.0), hi.1.max(q.1)))
        });
        // Decoded once: `pixel` would decode the picture for each point.
        let pm = tiny_skia::Pixmap::decode_png(png).unwrap();
        let (mut x, mut seen) = (lo.0 + MARGIN, 0);
        while x < hi.0 - MARGIN {
            let mut y = lo.1 + MARGIN;
            while y < hi.1 - MARGIN {
                if geom::contains(outline, P2(x, y)) {
                    let (px, py) = d.view.px(P2(x, y));
                    let c = pm.pixel(px as u32, py as u32).unwrap();
                    assert_eq!((c.red(), c.green(), c.blue()), (POCHE.0, POCHE.1, POCHE.2), "{what}: ({x}, {y}) is inked");
                    seen += 1;
                }
                y += 10.0;
            }
            x += 10.0;
        }
        assert!(seen > 100, "{what}: only {seen} points were looked at");
    }

    #[test]
    fn a_wall_that_meets_a_column_leaves_the_column_solid_and_unlined() {
        let mut s = Session::new();
        // A 300 x 300 column at 3000, 0. A plain wall runs into it from the west, ending at its centre; a layered one (a finish layer
        // and a structure layer, 150 mm each, which draw a line between them) starts at its right edge's middle, flush with it, and runs east;
        // a third runs right through it, north to south.
        s.script(
            r#"type {"category": "wall", "name": "Cavity", "layers": [{"function": "finish", "thickness": 150}, {"function": "structure", "thickness": 150}]}
               type {"category": "column", "name": "Square 300", "width": 300, "depth": 300}
               column {"at": [3000, 0], "type": "Square 300"}
               wall {"points": [[0, 0], [3000, 0]], "type": "Generic - 200mm"}
               wall {"points": [[3150, 0], [6000, 0]], "type": "Cavity"}
               wall {"points": [[3000, -2000], [3000, 2000]], "type": "Cavity"}"#,
        )
        .unwrap();
        let column = s.model.elements.values().find(|e| e.column().is_some()).unwrap();
        let outline = s.model.column_outline(column);
        let d = plan(&s.model, 100000, 1600, 500);
        let png = png(&d).unwrap();
        solid_inside(&d, &png, &outline, "the column");
        // And where the flush wall's end meets the column's edge there is no seam either, on its structure side (the finish side is
        // the layer's own tint, and the line between the layers, at 0, starts there).
        for (x, y) in [(3140.0, -100.0), (3140.0, -50.0), (3150.0, -100.0), (3150.0, -50.0)] {
            assert_eq!(pixel(&png, d.view.px(P2(x, y))), (POCHE.0, POCHE.1, POCHE.2), "no seam at {x}, {y}");
        }
    }

    #[test]
    fn walls_meet_at_any_angle_without_a_seam_and_show_their_layers_and_arcs() {
        let mut s = Session::new();
        s.script(
            r#"type {"category": "wall", "name": "Cavity", "layers": [{"function": "finish", "thickness": 100}, {"function": "structure", "thickness": 200}]}
               wall {"points": [[0, 0], [0, 4000], [4000, 6309.401]], "type": "Cavity"}
               wall {"points": [[6000, 0], [10000, 0]], "arc": 90}"#,
        )
        .unwrap();
        let d = plan(&s.model, 100000, 800, 600);
        let png = png(&d).unwrap();
        let at = |x: f64, y: f64| pixel(&png, d.view.px(P2(x, y)));
        // Where the two walls meet at 120°, solid: no seam down their mitre.
        assert_eq!(at(0.0, 4000.0), (POCHE.0, POCHE.1, POCHE.2));
        // Going north, its exterior is west: the finish there lighter than the structure, a line between.
        assert_eq!((at(-100.0, 2000.0), at(50.0, 2000.0)), ((LIGHT_POCHE.0, LIGHT_POCHE.1, LIGHT_POCHE.2), (POCHE.0, POCHE.1, POCHE.2)));
        assert!(at(-50.0, 2000.0).0 < 100);
        // A quarter circle turning left from west to east bulges south: its crown solid, its chord's middle clear.
        assert_eq!((at(8000.0, 2000.0 - 2828.427), at(8000.0, 0.0)), ((POCHE.0, POCHE.1, POCHE.2), (PAPER.0, PAPER.1, PAPER.2)));
    }

    #[test]
    fn a_plan_of_another_level_leaves_these_walls_out() {
        let s = house();
        let d = plan(&s.model, 100001, 800, 600);
        assert!(!d.prims.is_empty(), "the grid and the view title still show");
        assert!(!d.prims.iter().any(|p| matches!(p, Prim::Fill { color, .. } if *color == POCHE)));
    }

    #[test]
    fn a_plan_drawn_at_a_given_view_maps_the_model_through_it() {
        let s = house();
        let fitted = plan(&s.model, 100000, 800, 600);
        let window = draw(&s.model, 100000, fitted.view);
        let n = window.prims.len();
        assert!(n < fitted.prims.len() && fitted.owners[..n] == window.owners[..], "the same display list, with an image's title after it");
        assert!(fitted.owners[n..].iter().all(Option::is_none));
        // Zoomed in twice on the house's top right corner: the corner lands mid-image.
        let view = View { scale: fitted.view.scale * 2.0, cx: 8000.0, cy: 6000.0, ..fitted.view };
        let png = png(&draw(&s.model, 100000, view)).unwrap();
        assert_eq!(pixel(&png, (400.0, 300.0)), (POCHE.0, POCHE.1, POCHE.2));
        let back = view.mm(view.px(P2(1234.0, -567.0)));
        assert!(back.dist(P2(1234.0, -567.0)) < 0.01, "{back:?}");
    }

    #[test]
    fn an_image_of_a_plan_letters_its_name_and_the_window_and_a_sheet_do_not() {
        let s = house();
        // The lettering is lines of no element's, drawn last.
        let title = |d: &Drawing| d.owners.last() == Some(&None);
        let fitted = plan(&s.model, 100000, 800, 600);
        assert!(title(&fitted), "an image names its view at its bottom left");
        assert!(title(&ceiling_plan(&s.model, 100000, 800, 600)));
        assert!(!title(&draw(&s.model, 100000, fitted.view)), "the tab names it in the window");
        assert!(!title(&draw_ceiling(&s.model, 100000, fitted.view)));
        assert!(!title(&draw_at(&s.model, 100000, fitted.view, 1.0)), "and the viewport under it on a sheet");
    }

    #[test]
    fn every_primitive_names_the_element_it_draws() {
        let s = house();
        let d = plan(&s.model, 100000, 800, 600);
        assert_eq!(d.owners.len(), d.prims.len());
        // Walls 100002 to 100005, then the door, the window, the room and the grid.
        for id in 100_002..=100_009 {
            assert!(d.owners.contains(&Some(id)), "element {id} draws nothing");
        }
        assert_eq!(d.owners.last(), Some(&None), "the view title belongs to no element");
    }

    #[test]
    fn pick_finds_the_element_drawn_nearest_a_point() {
        let s = house();
        let d = plan(&s.model, 100000, 800, 600);
        let at = |x, y| d.view.px(P2(x, y));
        assert_eq!(d.pick(at(2000.0, 0.0), 4.0), Some(100006), "the door, drawn over its wall");
        assert_eq!(d.pick(at(6000.0, 0.0), 4.0), Some(100002), "the wall");
        assert_eq!(d.pick(at(0.0, 3000.0), 4.0), Some(100005), "the wall, under a grid line on its centre line");
        let (x, y) = at(6000.0, -100.0);
        assert_eq!(d.pick((x, y + 3.0), 4.0), Some(100002), "just outside the wall's face");
        assert_eq!(d.pick(at(8000.0, 3000.0), 4.0), Some(100007), "the window");
        assert_eq!(d.pick(at(4000.0, 3000.0), 10.0), Some(100008), "the room, by its tag");
        assert_eq!(d.pick(at(0.0, -1500.0), 4.0), Some(100009), "the grid line");
        assert_eq!(d.pick(at(4000.0, 1200.0), 4.0), None, "the floor of the room, away from its tag");
    }

    #[test]
    fn pick_all_lists_what_is_near_and_boxes_select_inside_or_crossing() {
        let s = house();
        let d = plan(&s.model, 100000, 800, 600);
        let at = |x, y| d.view.px(P2(x, y));
        assert_eq!(d.pick_all(at(2000.0, 0.0), 4.0), [100006, 100002], "the door, then its wall: Tab's order");
        // A box around the window, across the wall it's in.
        let (a, b) = (at(7000.0, 2000.0), at(9000.0, 4000.0));
        assert_eq!(d.in_box(a, b, false), [100007], "a window selects what is all inside");
        assert_eq!(d.in_box(b, a, true), [100003, 100007], "a crossing box also what it touches");
    }

    #[test]
    fn a_tag_on_a_wall_or_a_room_draws_its_label_as_plain_text_over_the_plan() {
        let mut s = house();
        // The wall's type, and the room's area, each a little up and to the right of the point it names.
        let first = |cat: &str| s.model.elements.iter().find(|(_, e)| e.category() == cat).map(|(id, _)| *id).unwrap();
        let (wall_id, room_id) = (first("wall"), first("room"));
        s.script(&format!("tag {{\"ids\": [{wall_id}], \"leader\": true}}\ntag {{\"ids\": [{room_id}], \"label\": \"Area\"}}")).unwrap();
        let d = plan(&s.model, 100000, 800, 600);
        let png = png(&d).unwrap();
        let tag_on = |host: Id| {
            s.model.elements.iter().find_map(|(id, e)| match e {
                Element::Tag(t) if t.host == s.model.guid(host) => Some((*id, s.model.anchor(host).unwrap() + t.offset)),
                _ => None,
            })
        };
        let (wall, room) = (tag_on(wall_id), tag_on(room_id));
        let ((wall_tag, wall_head), (room_tag, room_head)) = (wall.unwrap(), room.unwrap());
        assert_eq!((wall_head, room_head), (P2(4400.0, 400.0), P2(4400.0, 3400.0)));
        // Picked where it is drawn, and no box round it: the paper fill stops short of a ring the way a door's box has.
        assert_eq!(d.pick(d.view.px(wall_head), 2.0), Some(wall_tag));
        assert_eq!(d.pick(d.view.px(room_head), 2.0), Some(room_tag));
        let (x, y) = d.view.px(wall_head);
        let (r, g, b) = pixel(&png, (x, y - 8.0));
        assert!(r > 200 && g > 200 && b > 200, "no box above a plain label: {:?}", (r, g, b));
        // Its leader runs from the wall's middle up to the label.
        let (lx, ly) = d.view.px(P2(4200.0, 200.0));
        let (r, g, b) = pixel(&png, (lx, ly));
        assert!(r < 200 && g < 200 && b < 200, "the leader line");
    }

    #[test]
    fn dimensions_and_tags_draw_over_the_plan() {
        let mut s = house();
        // The outer faces of the left and right walls, measured below the house; then every door and window tagged.
        s.script("dimension {\"refs\": [[-100, 3000], [8100, 3000]], \"at\": [4000, -1500]}\ntag {}").unwrap();
        let d = plan(&s.model, 100000, 800, 600);
        let png = png(&d).unwrap();
        let dark = |at: (f32, f32)| {
            let (r, g, b) = pixel(&png, at);
            r < 200 && g < 200 && b < 200
        };
        assert!(dark(d.view.px(P2(1000.0, -1500.0))), "the dimension line");
        assert!(dark(d.view.px(P2(-100.0, -1000.0))), "a witness line, down from the left wall's outer face");
        assert_eq!(d.pick(d.view.px(P2(1000.0, -1500.0)), 4.0), Some(100010));
        // The door's tag, a box outside the wall (the door swings in). The window faces its wall's
        // exterior side, its left: this house is drawn counter-clockwise, so that's in, and so is its tag.
        let (x, y) = d.view.px(P2(2000.0, -500.0));
        assert!(dark((x, y - 8.0)), "the top of the door tag's box");
        assert_eq!(d.pick((x, y), 2.0), Some(100011));
        assert_eq!(d.pick(d.view.px(P2(7500.0, 3000.0)), 2.0), Some(100012));
    }

    /// The house with a section (11) across it, west to east at y = 3000 so it looks north, and
    /// the South elevation (12).
    fn cut() -> Session {
        let mut s = house();
        s.script("section {\"start\": [-1000, 3000], \"end\": [9000, 3000]}\nelevation {\"facing\": \"south\"}").unwrap();
        s
    }

    #[test]
    fn sections_cut_walls_in_poche_and_show_what_is_beyond() {
        let s = cut();
        let view = section_fit(&s.model, 100010, 800, 600);
        let png = section_png(&s.model, 100010, view).unwrap();
        // Along the section from its start at x = -1000; up from Level 1.
        let at = |x: f64, z: f64| view.px(P2(x + 1000.0, z));
        assert_eq!(pixel(&png, at(40.0, 1500.0)), (POCHE.0, POCHE.1, POCHE.2), "the west wall, cut (beside grid 1, on its centre line)");
        assert_eq!(pixel(&png, at(4000.0, 1500.0)), (255, 255, 255), "the north wall beyond, in hidden line");
        let d = section(&s.model, 100010, view);
        assert_eq!(d.pick(at(0.0, 1500.0), 2.0), Some(100005), "the cut is the wall's to pick");
        assert_eq!(d.pick(at(4000.0, 3000.0), 3.0), Some(100001), "Level 2's line");
        assert_eq!(d.pick(at(0.0, 3700.0), 3.0), Some(100009), "grid 1, where it crosses the section");
    }

    #[test]
    fn a_wall_cut_in_section_draws_the_pen_it_draws_cut_in_plan() {
        let s = cut();
        let view = section_fit(&s.model, 100010, 800, 600);
        let d = section(&s.model, 100010, view);
        let widest = (d.prims.iter().zip(&d.owners))
            .filter_map(|(p, o)| match p {
                Prim::Line { width, .. } if *o == Some(100005) => Some(*width),
                _ => None,
            })
            .fold(0.0, f32::max);
        assert!((widest - d.width(Pen::CUT)).abs() < 1e-4, "{widest} against {}", d.width(Pen::CUT));
    }

    #[test]
    fn elevations_show_the_walls_they_look_at_and_cut_nothing() {
        let s = cut();
        let Some(Element::Elevation(e)) = s.model.elements.get(100011) else { panic!("no elevation") };
        let start = e.start;
        let view = section_fit(&s.model, 100011, 800, 600);
        let png = section_png(&s.model, 100011, view).unwrap();
        // The south wall's face, between the door and the corner, from the south.
        let p = view.px(P2(6000.0 - start.0, 1500.0));
        assert_eq!(pixel(&png, p), (255, 255, 255));
        let d = section(&s.model, 100011, view);
        assert!(d.prims.iter().all(|p| !matches!(p, Prim::Fill { color, .. } if *color == POCHE)), "no cut");
        assert_eq!(d.pick(view.px(P2(0.0 - start.0, 3700.0)), 3.0), Some(100009), "grid 1 runs into what it sees");
        assert_eq!(
            view3d::Scene::new(&s.model)
                .cut(&section_camera(&s.model, 100011, view).unwrap().0, &section_camera(&s.model, 100011, view).unwrap().1, &[])
                .pick(f64::from(p.0), f64::from(p.1)),
            Some(100_002)
        );
    }

    #[test]
    fn plans_mark_sections_and_elevations() {
        let s = cut();
        let d = plan(&s.model, 100000, 800, 600);
        assert_eq!(d.pick(d.view.px(P2(-500.0, 3000.0)), 3.0), Some(100010), "the section's line");
        let Some(Element::Elevation(e)) = s.model.elements.get(100011) else { panic!("no elevation") };
        let mid = e.start + (e.end - e.start) * 0.5;
        assert_eq!(d.pick(d.view.px(mid), 3.0), Some(100011), "the elevation's marker");
    }

    #[test]
    fn plans_cut_columns_draw_stairs_and_show_roofs_from_both_sides() {
        let mut s = house();
        // Walls 3 to 6, door 7, window 8, room 9, grid 10; then a column 11, a stair 12 and a roof 13.
        s.script("column {\"at\": [6000, 4000]}\nstair {\"start\": [1000, 1500], \"end\": [1000, 2500]}\nroof {}").unwrap();
        let d = plan(&s.model, 100000, 800, 600);
        let png = png(&d).unwrap();
        assert_eq!(pixel(&png, d.view.px(P2(6000.0, 4000.0))), (POCHE.0, POCHE.1, POCHE.2), "the column, cut");
        // The stair: its first treads, and its arrow up the middle.
        assert_eq!(d.pick(d.view.px(P2(1400.0, 1500.0 + 280.0)), 2.0), Some(100011), "a tread");
        // The roof overhead, dashed, from below; seen from its own level, its hips run to the corners.
        assert_eq!(d.pick(d.view.px(P2(4000.0, -600.0)), 2.0), Some(100012), "the roof's edge, overhead");
        let up = plan(&s.model, 100001, 800, 600);
        let corner = up.view.px(P2(-600.0, -600.0));
        let hip = up.view.px(P2(-600.0 + 600.0, -600.0 + 600.0));
        assert_eq!(up.pick(((corner.0 + hip.0) / 2.0, (corner.1 + hip.1) / 2.0), 2.0), Some(100012), "a hip");
    }

    #[test]
    fn sections_cut_roofs_along_their_slope() {
        let mut s = house();
        s.script("roof {}\nsection {\"start\": [4000, -2000], \"end\": [4000, 8000]}").unwrap();
        // The roof 11, the section 12 (running north, looking west): its cut of the roof at the ridge.
        let view = section_fit(&s.model, 100011, 800, 600);
        let d = section(&s.model, 100011, view);
        let ridge = 3000.0 + 3100.0 * 30f64.to_radians().tan();
        let at = view.px(P2(2000.0 + 3000.0, ridge + 100.0));
        assert_eq!(d.pick(at, 2.0), Some(100010));
        let png = section_png(&s.model, 100011, view).unwrap();
        assert_eq!(pixel(&png, at), (POCHE.0, POCHE.1, POCHE.2));
    }

    #[test]
    fn plans_draw_what_their_view_range_sees() {
        let mut s = house();
        // A low wall across the room (11), 900 mm tall; a floor (12); the roof over it all (13).
        s.script("wall {\"points\": [[1000, 4500], [5000, 4500]], \"height\": 900}\nfloor {}\nroof {}").unwrap();
        let d = plan(&s.model, 100000, 800, 600);
        let png = png(&d).unwrap();
        // Cut at 1200: the window (900 to 2400 up) is open, and the low wall below the cut is seen from
        // above, its outline thin and no poché.
        assert_eq!(pixel(&png, d.view.px(P2(8050.0, 3000.0))), (255, 255, 255), "the window's opening");
        assert_eq!(d.pick(d.view.px(P2(3000.0, 4600.0)), 2.0), Some(100010));
        assert_eq!(pixel(&png, d.view.px(P2(3000.0, 4500.0))), (255, 255, 255));
        assert!(d.owners.contains(&Some(100012)), "the roof overhead, under the level above");
        // Cut above the window's head, the wall runs solid past it; with the top under the roof's
        // eaves, the roof isn't seen.
        s.execute("modify", &serde_json::json!({"id": 100000, "view_range": {"cut": 2500, "top": 2600}})).unwrap();
        let d = plan(&s.model, 100000, 800, 600);
        assert_eq!(pixel(&png_of(&d), d.view.px(P2(8000.0, 3000.0))), (POCHE.0, POCHE.1, POCHE.2));
        assert!(!d.owners.contains(&Some(100012)));
        // From Level 2, the floor below shows once the view depth reaches down to it.
        assert!(!plan(&s.model, 100001, 800, 600).owners.contains(&Some(100011)));
        s.execute("modify", &serde_json::json!({"id": 100001, "view_range": {"depth": -3000}})).unwrap();
        assert!(plan(&s.model, 100001, 800, 600).owners.contains(&Some(100011)));
    }

    fn png_of(d: &Drawing) -> Vec<u8> {
        png(d).unwrap()
    }

    #[test]
    fn crop_regions_clip_plans_and_sections() {
        let mut s = house();
        s.execute("crop", &serde_json::json!({"view": 100000, "region": [[-1000, -1000], [4000, 4000]]})).unwrap();
        let d = plan(&s.model, 100000, 800, 600);
        assert!((d.view.cx - 1500.0).abs() < 1.0 && (d.view.cy - 1500.0).abs() < 1.0, "fitted to the crop: {:?}", d.view);
        assert!(!d.owners.contains(&Some(100003)), "the east wall lies outside");
        assert_eq!(d.pick(d.view.px(P2(3000.0, 0.0)), 2.0), Some(100002), "the south wall, up to the crop's edge");
        assert_eq!(d.pick(d.view.px(P2(5000.0, 0.0)), 2.0), None);
        // Annotation is whole or not there: the room's tag, its point on the crop's edge, keeps its name whole.
        assert!(d.owners.contains(&Some(100008)));
        let name = d.view.px(P2(4000.0 + 300.0, 3000.0));
        assert!(d.pick((name.0, name.1 - 16.0 * d.k), 3.0) == Some(100008), "the name past the crop's edge");
        // Grid 1 stops at the crop's edge, its bubble there.
        let (x, y) = d.view.px(P2(0.0, 4000.0));
        assert_eq!(d.pick((x + 11.0 * d.k, y - 11.0 * d.k), 2.0), Some(100009));
        // A section cropped to the ground floor's lower part: Level 2 isn't in it, and the cut wall stops.
        s.script("section {\"start\": [-1000, 3000], \"end\": [9000, 3000]}").unwrap();
        s.execute("crop", &serde_json::json!({"view": 100010, "region": [[0, -100], [5000, 2000]]})).unwrap();
        let view = section_fit(&s.model, 100010, 800, 600);
        let d = section(&s.model, 100010, view);
        assert!(!d.owners.contains(&Some(100001)) && d.owners.contains(&Some(100000)), "only the levels inside");
        let png = section_png(&s.model, 100010, view).unwrap();
        // (Beside grid 1, on the wall's centre line.)
        assert_eq!(pixel(&png, view.px(P2(950.0, 1500.0))), (POCHE.0, POCHE.1, POCHE.2), "the west wall, cut");
        assert_eq!(pixel(&png, view.px(P2(950.0, 2500.0))), (255, 255, 255), "above the crop");
    }

    #[test]
    fn notes_spot_elevations_and_dimensions_draw_in_their_views() {
        let mut s = house();
        // A note (11), a floor (12) and a spot elevation on it (13); a slanted wall (14) and an angular
        // dimension (15) between it and the south wall; a round column (16) and a radial dimension (17).
        s.script(
            r#"text {"text": "NOTE", "at": [1000, 5000]}
               floor {}
               spot {"at": [2000, 2000]}
               wall {"points": [[0, 0], [3000, 3000]], "type": "Interior - 100mm"}
               dimension {"kind": "angular", "refs": [[4000, 0], [1500, 1500]], "at": [2500, 1000]}
               column {"at": [6000, 4000], "type": "Round 300"}
               dimension {"kind": "radial", "refs": [[6150, 4000]], "at": [6800, 4800]}"#,
        )
        .unwrap();
        let d = plan(&s.model, 100000, 800, 600);
        let png = png(&d).unwrap();
        let dark = |at: (f32, f32)| {
            let (r, g, b) = pixel(&png, at);
            r < 200 && g < 200 && b < 200
        };
        // The note: its first letter's upright, just right of and below its top left corner.
        let (x, y) = d.view.px(P2(1000.0, 5000.0));
        assert_eq!(d.pick((x + 1.0, y + 6.0), 2.0), Some(100010));
        // The spot elevation's mark: a triangle standing on the point.
        let (x, y) = d.view.px(P2(2000.0, 2000.0));
        assert!(dark((x, y - 4.0)), "its triangle");
        assert_eq!(d.pick((x, y - 3.0), 2.0), Some(100012));
        // The angular dimension's arc, 1000 mm out from the corner at 45° / 2 round from east.
        let r = P2(2500.0, 1000.0).length();
        let mid = P2(22.5f64.to_radians().cos(), 22.5f64.to_radians().sin()) * r;
        assert_eq!(d.pick(d.view.px(mid), 2.0), Some(100014));
        // The radial one's line, from the column's centre toward `at`.
        let along = P2(6000.0, 4000.0) + (P2(6800.0, 4800.0) - P2(6000.0, 4000.0)) * 0.5;
        assert_eq!(d.pick(d.view.px(along), 2.0), Some(100016));
        // In a section: a spot elevation at its point, and a note.
        s.script("section {\"start\": [-1000, 3000], \"end\": [9000, 3000]}\nspot {\"at\": [3000, 2000], \"view\": 100017}\ntext {\"text\": \"N\", \"at\": [5000, 2500], \"view\": 100017}").unwrap();
        let view = section_fit(&s.model, 100017, 800, 600);
        let d = section(&s.model, 100017, view);
        let (x, y) = view.px(P2(3000.0, 2000.0));
        assert_eq!(d.pick((x, y - 3.0), 2.0), Some(100018));
        assert!(d.owners.contains(&Some(100019)));
    }

    #[test]
    fn spot_elevations_read_signed_heights_in_the_project_units() {
        assert_eq!(
            [height(Units::Millimetres, 0.3), height(Units::Millimetres, 3000.0), height(Units::Millimetres, -600.0)],
            ["±0", "+3000", "-600"]
        );
        assert_eq!([height(Units::Metres, 0.0), height(Units::FeetInches, 3000.0)], ["±0.00", "+9'-10 1/8\""]);
    }

    #[test]
    fn plans_show_slope_arrows_and_shafts_and_the_holes_they_cut() {
        let mut s = house();
        // A ramp (11) rising east; an upper floor (12); a shaft (13) from Level 1 up through it.
        s.script(
            r#"floor {"boundary": [[1000, 500], [7000, 500], [7000, 2000], [1000, 2000]], "slope": 5, "arrow": [[1000, 1250], [7000, 1250]]}
               floor {"level": 100001, "boundary": [[0, 0], [8000, 0], [8000, 6000], [0, 6000]]}
               shaft {"boundary": [[3000, 3000], [4000, 3000], [4000, 5000], [3000, 5000]]}"#,
        )
        .unwrap();
        let d = plan(&s.model, 100000, 800, 600);
        let ramp: Vec<&Prim> = d.prims.iter().zip(&d.owners).filter(|(_, o)| **o == Some(100010)).map(|(p, _)| p).collect();
        assert!(ramp.iter().any(|p| matches!(p, Prim::Fill { color, .. } if *color == INK)), "its slope arrow's head");
        // Cut by Level 1's plan, the shaft shows its outline and a cross; from Level 2, the hole in its floor.
        assert_eq!(d.pick(d.view.px(P2(3500.0, 4000.0)), 2.0), Some(100012), "where its cross crosses");
        let up = plan(&s.model, 100001, 800, 600);
        assert!(!up.owners.contains(&Some(100012)));
        assert_eq!(up.pick(up.view.px(P2(3500.0, 3000.0)), 2.0), Some(100011), "the hole's edge");
    }

    #[test]
    fn ceiling_plans_look_up_at_ceilings_over_walls_cut_above_the_doors() {
        let mut s = house();
        // A tiled ceiling (11) in the room, its grid through its middle: 600 mm squares from (4000, 3000).
        s.script(r#"ceiling {"point": [4000, 1500], "type": "Tile 600 x 600"}"#).unwrap();
        let d = ceiling_plan(&s.model, 100000, 800, 600);
        let png = png(&d).unwrap();
        assert_eq!(pixel(&png, d.view.px(P2(2000.0, 0.0))), (POCHE.0, POCHE.1, POCHE.2), "cut at 2300 mm, over the door");
        assert_eq!(pixel(&png, d.view.px(P2(8050.0, 3000.0))), (255, 255, 255), "the window's opening, cut");
        let (r, g, b) = pixel(&png, d.view.px(P2(4000.0, 1500.0)));
        assert!(r < 200 && g < 200 && b < 200, "a grid line: {:?}", (r, g, b));
        assert_eq!(d.pick(d.view.px(P2(4300.0, 1500.0)), 2.0), None, "the middle of a tile");
        assert!(d.owners.contains(&Some(100010)) && !d.owners.contains(&Some(100008)), "the ceiling; no room tag");
        assert!(!plan(&s.model, 100000, 800, 600).owners.contains(&Some(100010)), "a floor plan looks down");
        // A section cuts it.
        s.script("section {\"start\": [-1000, 3000], \"end\": [9000, 3000]}").unwrap();
        let view = section_fit(&s.model, 100011, 800, 600);
        assert_eq!(section(&s.model, 100011, view).pick(view.px(P2(5000.0, 2610.0)), 2.0), Some(100010));
    }

    #[test]
    fn ceiling_plans_see_the_beams_over_their_cut_up_to_the_ceiling() {
        let mut s = house();
        // A ceiling at 2600 mm. Beams: one hanging below it, its bottom at 2450; one over it, its bottom at 2700; one
        // outside the room, over no ceiling, its bottom at 2700 too.
        s.script(
            r#"ceiling {"point": [4000, 1500]}
               beam {"points": [[1000, 1500], [7000, 1500]], "offset": 2450, "justify": "bottom"}
               beam {"points": [[1000, 4500], [7000, 4500]], "offset": 2700, "justify": "bottom"}
               beam {"points": [[9000, 0], [9000, 6000]], "offset": 2700, "justify": "bottom"}"#,
        )
        .unwrap();
        let beams: Vec<u64> = s.model.elements.iter().filter(|(_, e)| matches!(e, Element::Beam(_))).map(|(id, _)| *id).collect();
        let [under, over, outside] = beams[..] else { panic!("{beams:?}") };
        let d = ceiling_plan(&s.model, 100000, 800, 600);
        assert!(d.owners.contains(&Some(under)), "seen below the ceiling, in projection");
        assert!(!d.owners.contains(&Some(over)), "hidden by the ceiling under it");
        assert!(d.owners.contains(&Some(outside)), "over no ceiling, seen");
        // Its outline, not its centre line: an edge picks it, its middle doesn't.
        let half = s.model.elements.iter().find_map(|(id, e)| match e {
            Element::Beam(_) => stands(&s.model, *id, e, None).map(|(o, ..)| {
                let ys = o.iter().map(|p| p.1);
                (ys.clone().fold(f64::NEG_INFINITY, f64::max) - ys.fold(f64::INFINITY, f64::min)) / 2.0
            }),
            _ => None,
        });
        let half = half.unwrap();
        assert_eq!(d.pick(d.view.px(P2(4000.0, 1500.0 + half)), 2.0), Some(under));
    }

    #[test]
    fn plans_draw_stairs_that_turn_ramps_and_railings() {
        let mut s = house();
        // A stair (11) turning right at a landing and its railings (12, 13); a ramp (14) turning back
        // at a landing; a railing (15) along a path.
        s.script(
            r#"stair {"start": [1000, 1000], "angle": 90, "landings": [{"at": 8, "turn": -90}]}
               railing {"host": 100010}
               ramp {"start": [-6000, -3000], "angle": 0, "height": 600, "landings": [{"at": 300, "turn": 180}]}
               railing {"path": [[0, 7000], [4000, 7000]]}"#,
        )
        .unwrap();
        let d = plan(&s.model, 100000, 800, 600);
        let at = |x, y| d.view.px(P2(x, y));
        assert_eq!(d.pick(at(2340.0, 3200.0), 2.0), Some(100010), "a riser of the run past the landing");
        assert_eq!(d.pick(at(550.0, 2000.0), 1.0), Some(100011), "the left railing, in from the stair's edge");
        assert_eq!(d.pick(at(-4200.0, -3600.0), 2.0), Some(100013), "the ramp's edge");
        assert_eq!(d.pick(at(2000.0, 7000.0), 2.0), Some(100014));
        let drawn = |d: &Drawing, id, f: &dyn Fn(&Prim) -> bool| d.prims.iter().zip(&d.owners).any(|(p, o)| *o == Some(id) && f(p));
        let arrow = |p: &Prim| matches!(p, Prim::Fill { color, .. } if *color == INK);
        assert!(drawn(&d, 100010, &arrow) && drawn(&d, 100013, &arrow), "walk lines ending in arrows");
        assert!(drawn(&d, 100010, &|p| matches!(p, Prim::Line { dash: Some(_), .. })), "above the cut plane, dashed");
        let up = plan(&s.model, 100001, 800, 600);
        assert!(up.owners.contains(&Some(100010)) && !up.owners.contains(&Some(100013)), "from above: the stair, not the ramp");
    }

    #[test]
    fn svg_and_png_are_well_formed() {
        let s = house();
        let d = plan(&s.model, 100000, 640, 480);
        let svg = svg(&d);
        assert!(svg.starts_with("<svg") && svg.trim_end().ends_with("</svg>"), "{svg}");
        assert_eq!(svg.matches("<path").count(), d.prims.len());
        let pm = tiny_skia::Pixmap::decode_png(&png(&d).unwrap()).unwrap();
        assert_eq!((pm.width(), pm.height()), (640, 480));
    }

    /// How tall the lettering element `id` draws is, px: its tallest stroke.
    fn lettering(d: &Drawing, id: Id) -> f32 {
        (d.prims.iter().zip(&d.owners).zip(&d.parts))
            .filter(|((_, o), p)| **o == Some(id) && **p == Part::Text)
            .filter_map(|((prim, _), _)| match prim {
                Prim::Line { pts, .. } => {
                    Some(pts.iter().map(|p| p.1).fold(f32::MIN, f32::max) - pts.iter().map(|p| p.1).fold(f32::MAX, f32::min))
                }
                _ => None,
            })
            .fold(0.0, f32::max)
    }

    /// Eight by six metres of walls built of layers, with a door (7) and a window (8).
    fn layered_house() -> Session {
        let mut s = Session::new();
        s.script(
            r#"wall {"points": [[0,0],[8000,0],[8000,6000],[0,6000]], "closed": true, "type": "Exterior - 300mm"}
               door {"at": [2000, 0]}
               window {"at": [8000, 3000]}"#,
        )
        .unwrap();
        s
    }

    /// How wide the bubble element `id` draws is (its widest closed line), px.
    fn bubble(d: &Drawing, id: Id) -> f32 {
        (d.prims.iter().zip(&d.owners))
            .filter(|(_, o)| **o == Some(id))
            .filter_map(|(prim, _)| match prim {
                Prim::Line { pts, closed: true, .. } => {
                    Some(pts.iter().map(|p| p.0).fold(f32::MIN, f32::max) - pts.iter().map(|p| p.0).fold(f32::MAX, f32::min))
                }
                _ => None,
            })
            .fold(0.0, f32::max)
    }

    /// How far, px, the middle of the bubble element `id` draws is from the nearer of the line's `ends`.
    fn bubble_gap(d: &Drawing, id: Id, ends: [(f32, f32); 2]) -> f32 {
        (d.prims.iter().zip(&d.owners))
            .filter(|(_, o)| **o == Some(id))
            .filter_map(|(prim, _)| match prim {
                Prim::Line { pts, closed: true, .. } => {
                    let n = pts.len() as f32;
                    Some((pts.iter().map(|p| p.0).sum::<f32>() / n, pts.iter().map(|p| p.1).sum::<f32>() / n))
                }
                _ => None,
            })
            .flat_map(|c| ends.map(|e| (c.0 - e.0).hypot(c.1 - e.1)))
            .fold(f32::MAX, f32::min)
    }

    #[test]
    fn a_views_scale_sizes_its_annotation_as_paper_at_that_scale_holds_it() {
        let mut s = house();
        s.execute("scale", &serde_json::json!({"view": 100000, "scale": 50})).unwrap();
        // A tenth of a pixel to the mm: at 1 : 50, annotation is the size it has been all along (10 px lettering is
        // 2 mm of paper, DENSITY px to the mm).
        let view = View { scale: 0.1, cx: 4000.0, cy: 3000.0, width: 1000, height: 800 };
        let grid = |s: &Session, view: View| {
            let d = draw(&s.model, 100000, view);
            (lettering(&d, 100009), bubble(&d, 100009))
        };
        let (text, ring) = grid(&s, view);
        assert!((text - 10.0).abs() < 1.0 && (ring - 22.0).abs() < 1.0, "{text} {ring}");
        // The bubble stands where it did, its middle a bubble's radius, times k, past the grid's end.
        let ends = [view.px(P2(0.0, -2000.0)), view.px(P2(0.0, 8000.0))];
        assert!((bubble_gap(&draw(&s.model, 100000, view), 100009, ends) - 11.0).abs() < 0.5);
        for (n, k) in [(50, 1.0), (100, 2.0), (200, 4.0), (25, 0.5)] {
            s.execute("scale", &serde_json::json!({"view": 100000, "scale": n})).unwrap();
            let (t, r) = grid(&s, view);
            assert!((t - text * k).abs() < 1.0 && (r - ring * k).abs() < 1.0, "1 : {n}: {t} {r}");
            let gap = bubble_gap(&draw(&s.model, 100000, view), 100009, ends);
            assert!((gap - 11.0 * k).abs() < 0.5, "1 : {n}: the bubble grows about the grid's end: {gap}");
        }
        // Zoomed in twice, the same view's annotation is twice the size: a screen showing 1 mm as 0.2 px, at 1 : 100.
        s.execute("scale", &serde_json::json!({"view": 100000, "scale": 100})).unwrap();
        let (t, _) = grid(&s, View { scale: 0.2, ..view });
        assert!((t - text * 4.0).abs() < 2.0, "{t}");
    }

    #[test]
    fn a_sections_scale_sizes_its_annotation_and_a_sheet_keeps_paper_size() {
        let mut s = house();
        s.script("section {\"start\": [-1000, 3000], \"end\": [9000, 3000]}").unwrap();
        // The section's own line, from its start, and up.
        let view = View { scale: 0.1, cx: 5000.0, cy: 1500.0, width: 1200, height: 800 };
        s.execute("scale", &serde_json::json!({"view": 100010, "scale": 50})).unwrap();
        let none = lettering(&section(&s.model, 100010, view), 100009);
        assert!((none - 10.0).abs() < 1.0, "{none}");
        s.execute("scale", &serde_json::json!({"view": 100010, "scale": 100})).unwrap();
        let hundred = lettering(&section(&s.model, 100010, view), 100009);
        assert!((hundred - 2.0 * none).abs() < 1.0, "{hundred}");
        // On paper, at the viewport's scale, annotation is paper size whatever the view's own says.
        s.script("sheet {\"name\": \"Plans\"}\nplace {\"sheet\": \"A101\", \"view\": 100000, \"scale\": 100}").unwrap();
        // The sheet is 12, its viewport 13.
        let before = png(&crate::sheet::draw(&s.model, 100011).unwrap()).unwrap();
        s.execute("scale", &serde_json::json!({"view": 100000, "scale": 20})).unwrap();
        assert_eq!(png(&crate::sheet::draw(&s.model, 100011).unwrap()).unwrap(), before);
    }

    /// How many of the hatching lines (thin), then of the lines between layers, element `id` draws.
    fn layer_detail(d: &Drawing, id: Id) -> (usize, usize) {
        let lines = |wide: bool| {
            (d.prims.iter().zip(&d.owners).zip(&d.parts))
                .filter(|((prim, o), p)| {
                    **o == Some(id)
                        && **p == Part::Pattern
                        && matches!(prim, Prim::Line { width, .. } if (*width >= d.width(Pen::PROJECTION) - 1e-4) == wide)
                })
                .count()
        };
        (lines(false), lines(true))
    }

    /// How many primitives element `id` draws.
    fn drawn_by(d: &Drawing, id: Id) -> usize {
        d.owners.iter().filter(|o| **o == Some(id)).count()
    }

    #[test]
    fn a_plans_detail_level_takes_patterns_then_layers_then_symbols_away() {
        let mut s = layered_house();
        s.script(
            r#"type {"category": "floor", "name": "Tiled", "layers": [{"material": "Ceramic tile", "thickness": 20}, {"material": "Concrete", "thickness": 180}]}
               floor {"type": "Tiled"}"#,
        )
        .unwrap();
        // Walls 3 to 6, the door 7, the window 8, the floor 9; layers 100 mm wide are 20 px, wide enough for their patterns.
        let view = View { scale: 0.2, cx: 4000.0, cy: 3000.0, width: 2000, height: 1400 };
        let all = |s: &Session| {
            let d = draw(&s.model, 100000, view);
            (layer_detail(&d, 100002), drawn_by(&d, 100006), drawn_by(&d, 100007), layer_detail(&d, 100008).0)
        };
        let (fine, fine_door, fine_window, fine_floor) = all(&s);
        assert!(fine.0 > 0 && fine.1 > 0 && fine_floor > 0, "{fine:?} {fine_floor}: its patterns, and the lines between layers");
        s.execute("detail", &serde_json::json!({"view": 100000, "detail": "medium"})).unwrap();
        // The layers stay, the patterns go.
        assert_eq!(all(&s), ((0, fine.1), fine_door, fine_window, 0));
        s.execute("detail", &serde_json::json!({"view": 100000, "detail": "coarse"})).unwrap();
        let (coarse, door, window, floor) = all(&s);
        assert_eq!((coarse, floor), ((0, 0), 0), "one poché");
        assert!(door < fine_door && window < fine_window, "an opening is its gap and jambs: {door} {window}");
        assert!(door >= 3 && window >= 3, "which are still there");
        // The ceiling plan is the same level's.
        assert!(drawn_by(&ceiling_plan(&s.model, 100000, 800, 600), 100002) > 0);
    }

    /// The extremes of what `d` draws, px: left, top, right, bottom.
    fn drawn_extent(d: &Drawing) -> [f32; 4] {
        let mut e = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        let pts = d.prims.iter().flat_map(|p| match p {
            Prim::Fill { rings, .. } => rings.iter().flatten().copied().collect::<Vec<_>>(),
            Prim::Line { pts, .. } => pts.clone(),
            Prim::Image { .. } => Vec::new(),
        });
        for (x, y) in pts {
            e = [e[0].min(x), e[1].min(y), e[2].max(x), e[3].max(y)];
        }
        e
    }

    #[test]
    fn a_big_scale_leaves_room_round_a_view_for_the_annotation_it_makes_big() {
        let mut s = house();
        // The section is 11, the elevation 12.
        s.script("section {\"start\": [-1000, 3000], \"end\": [9000, 3000]}\nelevation {\"facing\": \"south\"}").unwrap();
        let (w, h) = (1000, 800);
        let mut reached = Vec::new();
        for n in [10, 20, 100, 500, 5000] {
            for view in [100000, 100010, 100011] {
                s.execute("scale", &serde_json::json!({"view": view, "scale": n})).unwrap();
            }
            let (flat, ceiling) = (plan(&s.model, 100000, w, h), ceiling_plan(&s.model, 100000, w, h));
            let cut = |id| section(&s.model, id, section_fit(&s.model, id, w, h));
            for (what, d) in [("plan", flat), ("ceiling plan", ceiling), ("section", cut(11)), ("elevation", cut(12))] {
                let [l, t, r, b] = drawn_extent(&d);
                assert!(l >= 0.0 && t >= 0.0 && r <= w as f32 && b <= h as f32, "1 : {n}, {what}: {l} {t} {r} {b} in {w} x {h}");
                if what == "plan" {
                    reached.push((n, d.view.scale));
                }
            }
        }
        // The room is the annotation's, no more: a plan at 1 : 20 is as large as one at 1 : 10, whose annotation is smaller
        // than the least room, and at 1 : 500 not so small that the drawing is a dot.
        let at = |n| reached.iter().find(|(k, _)| *k == n).map(|(_, s)| *s).unwrap();
        assert_eq!(at(20), at(10));
        assert!(at(500) > at(10) / 4.0 && at(500) < at(10), "{reached:?}");
    }

    #[test]
    fn a_tools_sketch_of_annotation_is_the_size_its_view_would_draw_it() {
        let mut s = house();
        let view = View { scale: 0.1, cx: 4000.0, cy: 3000.0, width: 1000, height: 800 };
        let spot = Element::Spot(crate::model::Spot { view: s.model.guid(100000), at: P2(4000.0, 3000.0), host: None, slope: false });
        let text = |s: &Session| lettering(&sketch(&s.model, view, 99, &spot), 99);
        s.execute("scale", &serde_json::json!({"view": 100000, "scale": 50})).unwrap();
        let none = text(&s);
        s.execute("scale", &serde_json::json!({"view": 100000, "scale": 100})).unwrap();
        assert!((text(&s) - 2.0 * none).abs() < 1.0, "{none} {}", text(&s));
    }

    #[test]
    fn a_sections_detail_level_takes_the_same_away_of_what_it_cuts() {
        let mut s = layered_house();
        s.script("section {\"start\": [-1000, 3000], \"end\": [9000, 3000]}").unwrap();
        // The section is 9.
        let view = section_fit(&s.model, 100008, 1600, 1000);
        // Walls 6 and 4 are cut, west and east.
        let all = |s: &Session| layer_detail(&section(&s.model, 100008, view), 100005);
        let fine = all(&s);
        assert!(fine.0 > 0 && fine.1 > 0, "{fine:?}");
        s.execute("detail", &serde_json::json!({"view": "Section 1", "detail": "medium"})).unwrap();
        assert_eq!(all(&s), (0, fine.1));
        s.execute("detail", &serde_json::json!({"view": 100008, "detail": "coarse"})).unwrap();
        assert_eq!(all(&s), (0, 0));
    }

    /// The widest line wall `id` draws through `view`, px.
    fn widest(s: &Session, view: View, id: Id) -> f32 {
        let d = draw(&s.model, 100000, view);
        (d.prims.iter().zip(&d.owners))
            .filter_map(|(p, o)| match p {
                Prim::Line { width, .. } if *o == Some(id) => Some(*width),
                _ => None,
            })
            .fold(0.0, f32::max)
    }

    fn first_wall(s: &Session) -> Id {
        s.model.elements.iter().find_map(|(id, e)| matches!(e, Element::Wall(_)).then_some(*id)).unwrap()
    }

    #[test]
    fn a_line_is_its_pens_width_on_the_paper_its_view_stands_for() {
        let mut s = house();
        let wall = first_wall(&s);
        // A tenth of a pixel to the mm at 1 : 50 is 5 px to a mm of paper: a cut wall's outline, pen 10, is as wide as the
        // project's line weights say at 1 : 50.
        let view = View { scale: 0.1, cx: 4000.0, cy: 3000.0, width: 1000, height: 800 };
        s.execute("scale", &serde_json::json!({"view": 100000, "scale": 50})).unwrap();
        let at_50 = widest(&s, view, wall);
        let mm = s.model.line_weights().at(50.0).mm(Pen::CUT, false) as f32;
        assert!((at_50 - mm * 5.0).abs() < 1e-4, "{at_50}");
        // At 1 : 100 the same screen stands for half the paper, so the pen is twice the pixels; zoomed in twice, twice again.
        s.execute("scale", &serde_json::json!({"view": 100000, "scale": 100})).unwrap();
        assert!((widest(&s, view, wall) - 3.5).abs() < 1e-4, "pen 10, 0.35 mm: {}", widest(&s, view, wall));
        assert!((widest(&s, View { scale: 0.2, ..view }, wall) - 7.0).abs() < 1e-4);
        // However far in or out: a pixel to the mm is 20 times the paper (35 px), a 500th of one a 25th (0.07 px).
        assert!((widest(&s, View { scale: 1.0, ..view }, wall) - 35.0).abs() < 1e-3, "{}", widest(&s, View { scale: 1.0, ..view }, wall));
        assert!((widest(&s, View { scale: 0.002, ..view }, wall) - 0.07).abs() < 1e-5);
        // A weight overridden is a pen too.
        s.execute("graphics", &serde_json::json!({"view": 100000, "categories": {"walls": {"cut": {"weight": 13}}}})).unwrap();
        assert!((widest(&s, view, wall) - 0.7 * 5.0 * 2.0).abs() < 1e-4, "pen 13, 0.7 mm: {}", widest(&s, view, wall));
    }

    #[test]
    fn pen_0_is_a_hairline_at_any_scale_and_zoom_and_still_prints() {
        let mut s = house();
        let wall = first_wall(&s);
        s.execute("graphics", &serde_json::json!({"view": 100000, "categories": {"walls": {"cut": {"weight": 0}}}})).unwrap();
        for (n, zoom) in [(50, 0.1), (200, 0.1), (100, 0.5)] {
            s.execute("scale", &serde_json::json!({"view": 100000, "scale": n})).unwrap();
            let view = View { scale: zoom, cx: 4000.0, cy: 3000.0, width: 1000, height: 800 };
            assert_eq!(widest(&s, view, wall), 0.0, "1 : {n} at {zoom}");
        }
        // Width 0 is the thinnest line the device draws: the PNG draws it, the SVG a pixel that zooming doesn't widen, the
        // PDF its own hairline (`0 w`).
        let view = View { scale: 0.1, cx: 4000.0, cy: 3000.0, width: 1000, height: 800 };
        let d = draw(&s.model, 100000, view);
        let img = tiny_skia::Pixmap::decode_png(&png(&d).unwrap()).unwrap();
        // The north wall, 200 mm thick on its axis: its outside face.
        let (x, y) = view.px(P2(5000.0, 6100.0));
        let dark = (y as u32 - 3..y as u32 + 3).filter_map(|y| img.pixel(x as u32, y)).filter(|c| c.red() < 128).count();
        assert!(dark >= 1, "the wall's outside face is drawn");
        assert!(svg(&d).contains(r#"stroke-width="1" vector-effect="non-scaling-stroke""#));
        assert!(crate::pdf::contents(&d, P2(200.0, 160.0)).0.contains(" 0 w "));
    }

    #[test]
    fn a_view_always_has_a_scale_and_one_without_its_own_is_at_1_100() {
        let mut s = house();
        let view = View { scale: 0.1, cx: 4000.0, cy: 3000.0, width: 1000, height: 800 };
        let none = png(&draw(&s.model, 100000, view)).unwrap();
        assert_eq!(s.execute("scale", &serde_json::json!({"view": 100000})).unwrap()["scale"], 100.0);
        s.execute("scale", &serde_json::json!({"view": 100000, "scale": 100})).unwrap();
        assert_eq!(png(&draw(&s.model, 100000, view)).unwrap(), none);
        let e = s.execute("scale", &serde_json::json!({"view": 100000, "scale": null})).unwrap_err();
        assert!(e.contains("always has a scale"), "{e}");
    }

    #[test]
    fn a_cut_walls_outline_is_inked_over_its_poche_and_not_across_its_joins() {
        let s = house();
        // At 1 : 100 a cut outline (pen 10, 0.35 mm on paper) is 35 mm of the model wide; at a fifth of a pixel to the mm, 7 px.
        let view = View { scale: 0.2, cx: 6000.0, cy: 1000.0, width: 1000, height: 800 };
        let d = draw(&s.model, 100000, view);
        let png = png(&d).unwrap();
        // Two pixels inside the south wall's outer face (its axis on y = 0, 200 mm thick): the outline, whole.
        assert_eq!(pixel(&png, view.px(P2(6000.0, -90.0))), (INK.0, INK.1, INK.2), "the outline over the poché");
        assert_eq!(pixel(&png, view.px(P2(6000.0, 90.0))), (INK.0, INK.1, INK.2), "and on its inner face");
        // Where two walls meet at a corner, the mitre between them is poché, no line.
        assert_eq!(pixel(&png, view.px(P2(8000.0, 0.0))), (POCHE.0, POCHE.1, POCHE.2));
        assert_eq!(pixel(&png, view.px(P2(8040.0, 40.0))), (POCHE.0, POCHE.1, POCHE.2));
    }

    #[test]
    fn lettering_turns_its_corners_round_while_a_pens_lines_turn_them_square() {
        let view = View { scale: 1.0, cx: 0.0, cy: 0.0, width: 400, height: 200 };
        let mut d = Drawing::new(view);
        d.text("VW", (200.0, 100.0), 80.0, INK);
        d.line(&[P2(-150.0, 0.0), P2(-100.0, 50.0), P2(-50.0, 0.0)], Pen::MEDIUM, INK, false);
        let svg = svg(&d);
        let joins: Vec<&str> = svg.split("stroke-linejoin=\"").skip(1).filter_map(|s| s.split('"').next()).collect();
        assert_eq!(joins.last(), Some(&"miter"), "the pen's line");
        assert!(joins.len() > 2 && joins[..joins.len() - 1].iter().all(|j| *j == "round"), "{joins:?}");
        let (pdf, _) = crate::pdf::contents(&d, P2(100.0, 50.0));
        assert!(pdf.contains(" 1 j ") && pdf.trim_end().rsplit('\n').next().is_some_and(|l| l.contains(" 0 j ")), "{pdf}");
    }

    #[test]
    fn a_wall_on_its_own_is_inked_all_round_as_one_closed_line_square_at_every_corner() {
        let mut s = Session::new();
        s.script(r#"wall {"points": [[0, 0], [4000, 0]]}"#).unwrap();
        // Half a pixel to the mm: the outline, 35 mm of the model wide at 1 : 100, reaches 17.5 mm past each corner, so 15 mm
        // out each way is ink at a square corner and paper at a round one (21 mm from it).
        let view = View { scale: 0.5, cx: 2000.0, cy: 0.0, width: 2400, height: 400 };
        let d = draw(&s.model, 100000, view);
        let cut: Vec<bool> = d
            .prims
            .iter()
            .zip(&d.parts)
            .filter_map(|(p, part)| match p {
                Prim::Line { closed, .. } if *part == Part::Cut => Some(*closed),
                _ => None,
            })
            .collect();
        assert_eq!(cut, [true], "one closed line, no ends");
        let png = png(&d).unwrap();
        for (x, y) in [(-15.0, -115.0), (4015.0, -115.0), (4015.0, 115.0), (-15.0, 115.0)] {
            assert_eq!(pixel(&png, view.px(P2(x, y))), (INK.0, INK.1, INK.2), "the corner by ({x}, {y}), square");
        }
    }

    #[test]
    fn where_two_walls_cut_outlines_meet_at_a_corner_they_join_square_with_no_notch() {
        let s = house();
        // The house's south-east corner: the south wall's axis on y = 0, the east's on x = 8000, both 200 mm thick, so the
        // outer corner is at (8100, -100). The outline, 35 mm of the model wide at 1 : 100, reaches 17.5 mm past it each way,
        // a square corner: 15 mm out each way is inside that square, outside a rounded one (21 mm from the corner, past its
        // 17.5 mm radius). Half a pixel to the mm, to see it.
        let view = View { scale: 0.5, cx: 8000.0, cy: 0.0, width: 1000, height: 800 };
        let d = draw(&s.model, 100000, view);
        let png = png(&d).unwrap();
        assert_eq!(pixel(&png, view.px(P2(8115.0, -115.0))), (INK.0, INK.1, INK.2), "the outer corner, square");
        // Each wall's run goes on round the corner into the other's: one line, joined, not two ends meeting.
        let corner = view.px(P2(8100.0, -100.0));
        let through = d.prims.iter().zip(&d.parts).any(|(p, part)| match p {
            Prim::Line { pts, .. } if *part == Part::Cut => {
                pts.len() > 2 && pts[1..pts.len() - 1].iter().any(|q| (q.0 - corner.0).abs() < 0.01 && (q.1 - corner.1).abs() < 0.01)
            }
            _ => false,
        });
        assert!(through, "a run turns the corner");
    }
}
=======
    #[test]
    fn a_plan_is_fitted_where_its_drawing_stands_without_being_drawn() {
        let s = house();
        for (id, _) in s.model.levels() {
            for (w, h) in [(800, 600), (1600, 1000), (240, 160)] {
                assert_eq!(plan_fit(&s.model, id, w, h, false), plan(&s.model, id, w, h).view, "{id} {w} x {h}");
                assert_eq!(plan_fit(&s.model, id, w, h, true), ceiling_plan(&s.model, id, w, h).view, "{id} {w} x {h} up");
            }
        }
    }

    /// A room type's colour fills its rooms' regions on the plan, under their names, and a project file keeps it.
    #[test]
    fn a_rooms_colour_fills_its_region_on_the_plan_and_the_file_keeps_it() {
        let mut s = house();
        let room = s.model.elements.iter().find(|(_, e)| matches!(e, Element::Room(_))).map(|(id, _)| *id).unwrap();
        let level = s.model.levels()[0].0;
        let view = View { angle: 0.0, scale: 0.05, cx: 4000.0, cy: 3000.0, width: 800, height: 600 };
        let fills = |m: &Model| {
            draw(m, level, view).prims.iter().filter(|p| matches!(p, Prim::Fill { color, .. } if *color == Rgb(200, 120, 40))).count()
        };
        assert_eq!(fills(&s.model), 0);
        // The colour is its type's; a room has none of its own.
        assert!(s.execute("modify", &serde_json::json!({"ids": [room], "colour": [200, 120, 40]})).unwrap_err().contains("its type's"));
        s.execute("type", &serde_json::json!({"category": "room", "name": "Standard", "colour": [200, 120, 40]})).unwrap();
        assert_eq!(fills(&s.model), 1, "its region, in its colour");
        let (back, left_out) = Model::read(&s.model.to_json().unwrap()).unwrap();
        assert!(left_out.is_empty() && fills(&back) == 1, "{left_out:?}");
    }

    /// F10: a family window whose void runs straight through the wall (its slice a rectangle from face to face, no corner
    /// between) draws both jambs across the wall, heavy, as one whose slice has a point in the wall's middle does.
    #[test]
    fn a_void_straight_through_the_wall_draws_both_jambs() {
        let mut s = Session::new();
        s.script(include_str!("../../../ci/family-window.txt")).unwrap();
        let level = s.model.levels()[0].0;
        let view = View { angle: 0.0, scale: 0.2, cx: 4000.0, cy: 0.0, width: 800, height: 600 };
        let d = draw(&s.model, level, view);
        // The south window, 1200 x 1500 at 4000: its jambs at 3400 and 4600, from the exterior face (y -100) to the interior's.
        for x in [3400.0, 4600.0] {
            let across = d.prims.iter().any(|p| match p {
                Prim::Line { pts, width, .. } if pts.len() == 2 && *width >= 2.0 => {
                    let (a, b) = (view.mm(pts[0]), view.mm(pts[1]));
                    (a.0 - x).abs() < 1.0 && (b.0 - x).abs() < 1.0 && (a.1 - b.1).abs() > 190.0
                }
                _ => false,
            });
            assert!(across, "a jamb across the wall at {x}");
        }
    }

    /// A room's colour lies behind the model, as Revit's colour fill does: a floor's solid fill doesn't hide it, the floor's
    /// pattern lines and whatever stands in the room are drawn over it.
    #[test]
    fn a_rooms_colour_is_under_the_model_and_over_a_floors_solid_fill() {
        let mut s = house();
        let level = s.model.levels()[0].0;
        s.script(
            r#"floor {"boundary": [[0,0],[8000,0],[8000,6000],[0,6000]]}
               column {"at": [6000, 4500]}
               type {"category": "room", "name": "Standard", "colour": [255, 0, 255]}"#,
        )
        .unwrap();
        let style = serde_json::json!({
            "foreground": {"pattern": "Horizontal", "color": [0, 0, 0]},
            "background": {"pattern": "Solid fill", "color": [255, 128, 64]}
        });
        s.execute("graphics", &serde_json::json!({"view": "Level 1", "categories": {"floor": {"projection": style}}})).unwrap();
        let d = draw(&s.model, level, View { angle: 0.0, scale: 0.1, cx: 4000.0, cy: 3000.0, width: 1000, height: 800 });
        let pm = tiny_skia::Pixmap::decode_png(&png(&d).unwrap()).unwrap();
        // The room's inside, clear of its walls, its name and the column.
        let (lo, hi) = (d.view.px(P2(500.0, 2000.0)), d.view.px(P2(3000.0, 500.0)));
        let (mut pink, mut orange, mut black) = (0, 0, 0);
        for y in lo.1.min(hi.1) as u32..lo.1.max(hi.1) as u32 {
            for x in lo.0 as u32..hi.0 as u32 {
                let c = pm.pixel(x, y).unwrap();
                match (c.red(), c.green(), c.blue()) {
                    (255, 0, 255) => pink += 1,
                    (255, 128, 64) => orange += 1,
                    // A thin line's pixels are its ink mixed with what is under it.
                    _ => black += 1,
                }
            }
        }
        assert_eq!(orange, 0, "the floor's solid fill is under the room's colour");
        assert!(pink > 10_000, "the room's colour shows: {pink}");
        assert!(black > 500, "the floor's pattern lines are over it: {black}");
        let column = pixel(&png(&d).unwrap(), d.view.px(P2(6000.0, 4500.0)));
        assert_ne!(column, (255, 0, 255), "a column in the room is over its colour");
        // Where no room is, the floor's solid fill is seen as before.
        s.execute("type", &serde_json::json!({"category": "room", "name": "Standard", "colour": null})).unwrap();
        let d = draw(&s.model, level, d.view);
        assert_eq!(pixel(&png(&d).unwrap(), d.view.px(P2(1000.0, 1020.0))), (255, 128, 64));
    }

    fn house() -> Session {
        let mut s = Session::new();
        s.script(
            r#"wall {"points": [[0,0],[8000,0],[8000,6000],[0,6000]], "closed": true}
               door {"at": [2000, 0]}
               window {"at": [8000, 3000]}
               room {"point": [4000, 3000], "name": "Living"}
               grid {"start": [0, -2000], "end": [0, 8000]}"#,
        )
        .unwrap();
        s
    }

    fn pixel(png: &[u8], (x, y): (f32, f32)) -> (u8, u8, u8) {
        let pm = tiny_skia::Pixmap::decode_png(png).unwrap();
        let c = pm.pixel(x as u32, y as u32).unwrap();
        (c.red(), c.green(), c.blue())
    }

    /// Without its lookup a model finds its levels and hosts by going through every element, for each element it prepares:
    /// 116 s for the 100-storey tower, not 2 s. Every way of making a work builds it first.
    #[test]
    fn a_works_elements_are_in_id_order_and_each_finds_its_box() {
        let m = crate::sample::tower::drawn(crate::sample::tower::Plate::SMALL, 2, Default::default()).unwrap();
        for work in [SectionWork::new(&m), SectionWork::new_deferred(&m), SectionCache::default().work(&m)] {
            assert!(work.placed.windows(2).all(|w| w[0].0 < w[1].0), "by id, as a box is searched for");
            for ((id, _), b) in work.placed.iter().zip(&work.boxes) {
                assert_eq!(work.box_of(*id), b.as_ref());
            }
        }
    }

    #[test]
    fn every_section_work_prepares_on_a_built_lookup() {
        let s = house();
        let never = || false;
        type Maker<'a> = (&'a str, &'a dyn Fn(&Model));
        let makers: [Maker; 5] = [
            ("new", &|m| drop(SectionWork::new(m))),
            ("new_cancellable", &|m| drop(SectionWork::new_cancellable(m, &never))),
            ("new_deferred", &|m| drop(SectionWork::new_deferred(m))),
            ("new_deferred_cancellable", &|m| drop(SectionWork::new_deferred_cancellable(m, &never))),
            ("SectionCache::work", &|m| drop(SectionCache::default().work(m))),
        ];
        for (name, make) in makers {
            let bare = (*s.model).clone();
            assert!(bare.derived.made(&bare.elements).is_none(), "a copy starts without its lookup");
            make(&bare);
            assert!(bare.derived.made(&bare.elements).is_some(), "{name} prepared without the model's lookup");
        }
    }

    #[test]
    fn deferred_component_queries_keep_the_full_geometry_oracles() {
        let mut s = house();
        s.execute("component", &serde_json::json!({"family":"Desk","type":"1400 x 700","at":[4000,3000],"offset":300})).unwrap();
        let id = s.execute("section", &serde_json::json!({"start":[-1000,-1000],"end":[9000,-1000]})).unwrap()["id"].as_u64().unwrap();
        let work = SectionWork::new_deferred(&s.model);
        let view = section_fit_with(&s.model, &work, id, 400, 300);
        let overlay = SectionOverlay::new(&s.model, &work, id, view);
        let picture = section_picture_with(&s.model, &work, id, view, &[]).unwrap();
        assert!(!png(&overlay.draw(&s.model, Some(&picture))).unwrap().is_empty());
        assert_eq!(work.preparation_stats().resolved_components, 0);
    }

    #[test]
    fn cancelled_section_stages_do_not_publish_partial_geometry_or_pictures() {
        let mut s = house();
        let id = s.execute("section", &serde_json::json!({"start": [-1000,3000], "end": [9000,3000]})).unwrap()["id"].as_u64().unwrap();
        assert!(SectionWork::new_cancellable(&s.model, &|| true).is_none());
        let calls = std::sync::atomic::AtomicUsize::new(0);
        assert!(SectionWork::new_cancellable(&s.model, &|| calls.fetch_add(1, std::sync::atomic::Ordering::Relaxed) >= 3).is_none());
        assert!(calls.load(std::sync::atomic::Ordering::Relaxed) <= 6, "geometry must stop within a few cancellation checkpoints");
        let work = SectionWork::new(&s.model);
        let view = section_fit(&s.model, id, 400, 300);
        assert!(SectionOverlay::new_cancellable(&s.model, &work, id, view, &|| true).is_none());
        assert!(section_picture_cancellable(&s.model, &work, id, view, &[], &|| true).is_none());
        let picture = section_picture_cancellable(&s.model, &work, id, view, &[], &|| false).unwrap();
        picture.same_as(&section_picture(&s.model, id, view, &[]).unwrap()).unwrap();
    }

    #[test]
    fn retained_section_tints_match_fresh_pictures_and_region_ink() {
        let mut s = house();
        let id = s.execute("section", &serde_json::json!({"start": [-1000,3000], "end": [9000,3000]})).unwrap()["id"].as_u64().unwrap();
        s.execute(
            "filled_region",
            &serde_json::json!({"view": id, "type": "Crosshatch", "sketch": [
                [[0,0],[10000,0]], [[10000,0],[10000,4000]], [[10000,4000],[0,4000]], [[0,4000],[0,0]]
            ]}),
        )
        .unwrap();
        let view = section_fit(&s.model, id, 400, 300);
        let work = SectionWork::new(&s.model);
        let overlay = SectionOverlay::new(&s.model, &work, id, view);
        for (level, ends) in overlay.levels() {
            assert_eq!(Some(*ends), level_ends(&s.model, *level, id));
        }
        let mut image = section_picture(&s.model, id, view, &[]).unwrap();
        let original = image.rgba.clone();
        let visible: Vec<_> = image.shows().into_iter().collect();
        assert!(!visible.is_empty());
        let mut paints: Vec<_> = visible.iter().map(|id| vec![(*id, Rgb(37, 99, 235))]).collect();
        paints.push(visible.iter().map(|id| (*id, Rgb(220, 40, 60))).collect());
        paints.push(vec![]);
        for tints in paints {
            assert!(image.retint_section(&tints));
            if !tints.is_empty() {
                assert_ne!(image.rgba, original, "the fixture must exercise tinted pixels");
            }
            let fresh = section_picture(&s.model, id, view, &tints).unwrap();
            image.same_as(&fresh).unwrap();
            assert_eq!(png(&overlay.draw(&s.model, Some(&image))).unwrap(), png(&section_over(&s.model, id, view, &fresh)).unwrap());
        }
        assert_eq!(image.rgba, original, "clearing selection restores the original paint");
    }

    #[test]
    fn plans_fill_cut_walls_with_poche_and_open_them_at_doors() {
        let s = house();
        let d = plan(&s.model, 100000, 800, 600);
        let png = png(&d).unwrap();
        assert_eq!(pixel(&png, d.view.px(P2(6000.0, 0.0))), (POCHE.0, POCHE.1, POCHE.2), "solid wall");
        assert_eq!(pixel(&png, d.view.px(P2(2000.0, 0.0))), (255, 255, 255), "the door's gap");
        assert_eq!(pixel(&png, d.view.px(P2(1000.0, 5000.0))), (255, 255, 255), "the room, away from its tag");
    }

    #[test]
    fn wall_corners_close_solid_without_a_notch() {
        let s = house();
        let d = plan(&s.model, 100000, 800, 600);
        let png = png(&d).unwrap();
        // Where the top and right walls overlap, and the square their ends stretch over, inside their outline.
        assert_eq!(pixel(&png, d.view.px(P2(8000.0, 6000.0))), (POCHE.0, POCHE.1, POCHE.2));
        assert_eq!(pixel(&png, d.view.px(P2(8020.0, 6020.0))), (POCHE.0, POCHE.1, POCHE.2));
    }

    /// Every pixel of the plan inside `outline` (`MARGIN` mm in from its edge, where its own inked edge ends) is poche: nothing is
    /// drawn inside a column.
    fn solid_inside(d: &Drawing, png: &[u8], outline: &[P2], what: &str) {
        let (lo, hi) = outline.iter().fold((P2(f64::MAX, f64::MAX), P2(f64::MIN, f64::MIN)), |(lo, hi), q| {
            (P2(lo.0.min(q.0), lo.1.min(q.1)), P2(hi.0.max(q.0), hi.1.max(q.1)))
        });
        // Decoded once: `pixel` would decode the picture for each point.
        let pm = tiny_skia::Pixmap::decode_png(png).unwrap();
        let (mut x, mut seen) = (lo.0 + MARGIN, 0);
        while x < hi.0 - MARGIN {
            let mut y = lo.1 + MARGIN;
            while y < hi.1 - MARGIN {
                if geom::contains(outline, P2(x, y)) {
                    let (px, py) = d.view.px(P2(x, y));
                    let c = pm.pixel(px as u32, py as u32).unwrap();
                    assert_eq!((c.red(), c.green(), c.blue()), (POCHE.0, POCHE.1, POCHE.2), "{what}: ({x}, {y}) is inked");
                    seen += 1;
                }
                y += 10.0;
            }
            x += 10.0;
        }
        assert!(seen > 100, "{what}: only {seen} points were looked at");
    }

    #[test]
    fn a_wall_that_meets_a_column_leaves_the_column_solid_and_unlined() {
        let mut s = Session::new();
        // A 300 x 300 column at 3000, 0. A plain wall runs into it from the west, ending at its centre; a layered one (a finish layer
        // and a structure layer, 150 mm each, which draw a line between them) starts at its right edge's middle, flush with it, and runs east;
        // a third runs right through it, north to south.
        s.script(
            r#"type {"category": "wall", "name": "Cavity", "layers": [{"function": "finish", "thickness": 150}, {"function": "structure", "thickness": 150}]}
               type {"category": "column", "name": "Square 300", "width": 300, "depth": 300}
               column {"at": [3000, 0], "type": "Square 300"}
               wall {"points": [[0, 0], [3000, 0]], "type": "Generic - 200mm"}
               wall {"points": [[3150, 0], [6000, 0]], "type": "Cavity"}
               wall {"points": [[3000, -2000], [3000, 2000]], "type": "Cavity"}"#,
        )
        .unwrap();
        let column = s.model.elements.values().find(|e| e.column().is_some()).unwrap();
        let outline = s.model.column_outline(column);
        let d = plan(&s.model, 100000, 1600, 500);
        let png = png(&d).unwrap();
        solid_inside(&d, &png, &outline, "the column");
        // And where the flush wall's end meets the column's edge there is no seam either, on its structure side (the finish side is
        // the layer's own tint, and the line between the layers, at 0, starts there).
        for (x, y) in [(3140.0, -100.0), (3140.0, -50.0), (3150.0, -100.0), (3150.0, -50.0)] {
            assert_eq!(pixel(&png, d.view.px(P2(x, y))), (POCHE.0, POCHE.1, POCHE.2), "no seam at {x}, {y}");
        }
    }

    #[test]
    fn walls_meet_at_any_angle_without_a_seam_and_show_their_layers_and_arcs() {
        let mut s = Session::new();
        s.script(
            r#"type {"category": "wall", "name": "Cavity", "layers": [{"function": "finish", "thickness": 100}, {"function": "structure", "thickness": 200}]}
               wall {"points": [[0, 0], [0, 4000], [4000, 6309.401]], "type": "Cavity"}
               wall {"points": [[6000, 0], [10000, 0]], "arc": 90}"#,
        )
        .unwrap();
        let d = plan(&s.model, 100000, 800, 600);
        let png = png(&d).unwrap();
        let at = |x: f64, y: f64| pixel(&png, d.view.px(P2(x, y)));
        // Where the two walls meet at 120°, solid: no seam down their mitre.
        assert_eq!(at(0.0, 4000.0), (POCHE.0, POCHE.1, POCHE.2));
        // Going north, its exterior is west: the finish there lighter than the structure, a line between.
        assert_eq!((at(-100.0, 2000.0), at(50.0, 2000.0)), ((LIGHT_POCHE.0, LIGHT_POCHE.1, LIGHT_POCHE.2), (POCHE.0, POCHE.1, POCHE.2)));
        assert!(at(-50.0, 2000.0).0 < 100);
        // A quarter circle turning left from west to east bulges south: its crown solid, its chord's middle clear.
        assert_eq!((at(8000.0, 2000.0 - 2828.427), at(8000.0, 0.0)), ((POCHE.0, POCHE.1, POCHE.2), (PAPER.0, PAPER.1, PAPER.2)));
    }

    #[test]
    fn a_plan_of_another_level_leaves_these_walls_out() {
        let s = house();
        let d = plan(&s.model, 100001, 800, 600);
        assert!(!d.prims.is_empty(), "the grid and the view title still show");
        assert!(!d.prims.iter().any(|p| matches!(p, Prim::Fill { color, .. } if *color == POCHE)));
    }

    #[test]
    fn a_plan_drawn_at_a_given_view_maps_the_model_through_it() {
        let s = house();
        let fitted = plan(&s.model, 100000, 800, 600);
        let window = draw(&s.model, 100000, fitted.view);
        let n = window.prims.len();
        assert!(n < fitted.prims.len() && fitted.owners[..n] == window.owners[..], "the same display list, with an image's title after it");
        assert!(fitted.owners[n..].iter().all(Option::is_none));
        // Zoomed in twice on the house's top right corner: the corner lands mid-image.
        let view = View { scale: fitted.view.scale * 2.0, cx: 8000.0, cy: 6000.0, ..fitted.view };
        let png = png(&draw(&s.model, 100000, view)).unwrap();
        assert_eq!(pixel(&png, (400.0, 300.0)), (POCHE.0, POCHE.1, POCHE.2));
        let back = view.mm(view.px(P2(1234.0, -567.0)));
        assert!(back.dist(P2(1234.0, -567.0)) < 0.01, "{back:?}");
    }

    #[test]
    fn an_image_of_a_plan_letters_its_name_and_the_window_and_a_sheet_do_not() {
        let s = house();
        // The lettering is lines of no element's, drawn last.
        let title = |d: &Drawing| d.owners.last() == Some(&None);
        let fitted = plan(&s.model, 100000, 800, 600);
        assert!(title(&fitted), "an image names its view at its bottom left");
        assert!(title(&ceiling_plan(&s.model, 100000, 800, 600)));
        assert!(!title(&draw(&s.model, 100000, fitted.view)), "the tab names it in the window");
        assert!(!title(&draw_ceiling(&s.model, 100000, fitted.view)));
        assert!(!title(&draw_at(&s.model, 100000, fitted.view, 1.0)), "and the viewport under it on a sheet");
    }

    #[test]
    fn every_primitive_names_the_element_it_draws() {
        let s = house();
        let d = plan(&s.model, 100000, 800, 600);
        assert_eq!(d.owners.len(), d.prims.len());
        // Walls 100002 to 100005, then the door, the window, the room and the grid.
        for id in 100_002..=100_009 {
            assert!(d.owners.contains(&Some(id)), "element {id} draws nothing");
        }
        assert_eq!(d.owners.last(), Some(&None), "the view title belongs to no element");
    }

    #[test]
    fn pick_finds_the_element_drawn_nearest_a_point() {
        let s = house();
        let d = plan(&s.model, 100000, 800, 600);
        let at = |x, y| d.view.px(P2(x, y));
        assert_eq!(d.pick(at(2000.0, 0.0), 4.0), Some(100006), "the door, drawn over its wall");
        assert_eq!(d.pick(at(6000.0, 0.0), 4.0), Some(100002), "the wall");
        assert_eq!(d.pick(at(0.0, 3000.0), 4.0), Some(100005), "the wall, under a grid line on its centre line");
        let (x, y) = at(6000.0, -100.0);
        assert_eq!(d.pick((x, y + 3.0), 4.0), Some(100002), "just outside the wall's face");
        assert_eq!(d.pick(at(8000.0, 3000.0), 4.0), Some(100007), "the window");
        assert_eq!(d.pick(at(4000.0, 3000.0), 10.0), Some(100008), "the room, by its tag");
        assert_eq!(d.pick(at(0.0, -1500.0), 4.0), Some(100009), "the grid line");
        assert_eq!(d.pick(at(4000.0, 1200.0), 4.0), None, "the floor of the room, away from its tag");
    }

    #[test]
    fn pick_all_lists_what_is_near_and_boxes_select_inside_or_crossing() {
        let s = house();
        let d = plan(&s.model, 100000, 800, 600);
        let at = |x, y| d.view.px(P2(x, y));
        assert_eq!(d.pick_all(at(2000.0, 0.0), 4.0), [100006, 100002], "the door, then its wall: Tab's order");
        // A box around the window, across the wall it's in.
        let (a, b) = (at(7000.0, 2000.0), at(9000.0, 4000.0));
        assert_eq!(d.in_box(a, b, false), [100007], "a window selects what is all inside");
        assert_eq!(d.in_box(b, a, true), [100003, 100007], "a crossing box also what it touches");
    }

    #[test]
    fn a_tag_on_a_wall_or_a_room_draws_its_label_as_plain_text_over_the_plan() {
        let mut s = house();
        // The wall's type, and the room's area, each a little up and to the right of the point it names.
        let first = |cat: &str| s.model.elements.iter().find(|(_, e)| e.category() == cat).map(|(id, _)| *id).unwrap();
        let (wall_id, room_id) = (first("wall"), first("room"));
        s.script(&format!("tag {{\"ids\": [{wall_id}], \"leader\": true}}\ntag {{\"ids\": [{room_id}], \"label\": \"Area\"}}")).unwrap();
        let d = plan(&s.model, 100000, 800, 600);
        let png = png(&d).unwrap();
        let tag_on = |host: Id| {
            s.model.elements.iter().find_map(|(id, e)| match e {
                Element::Tag(t) if t.host == s.model.guid(host) => Some((*id, s.model.anchor(host).unwrap() + t.offset)),
                _ => None,
            })
        };
        let (wall, room) = (tag_on(wall_id), tag_on(room_id));
        let ((wall_tag, wall_head), (room_tag, room_head)) = (wall.unwrap(), room.unwrap());
        assert_eq!((wall_head, room_head), (P2(4400.0, 400.0), P2(4400.0, 3400.0)));
        // Picked where it is drawn, and no box round it: the paper fill stops short of a ring the way a door's box has.
        assert_eq!(d.pick(d.view.px(wall_head), 2.0), Some(wall_tag));
        assert_eq!(d.pick(d.view.px(room_head), 2.0), Some(room_tag));
        let (x, y) = d.view.px(wall_head);
        let (r, g, b) = pixel(&png, (x, y - 8.0));
        assert!(r > 200 && g > 200 && b > 200, "no box above a plain label: {:?}", (r, g, b));
        // Its leader runs from the wall's middle up to the label.
        let (lx, ly) = d.view.px(P2(4200.0, 200.0));
        let (r, g, b) = pixel(&png, (lx, ly));
        assert!(r < 200 && g < 200 && b < 200, "the leader line");
    }

    #[test]
    fn dimensions_and_tags_draw_over_the_plan() {
        let mut s = house();
        // The outer faces of the left and right walls, measured below the house; then every door and window tagged.
        s.script("dimension {\"refs\": [[-100, 3000], [8100, 3000]], \"at\": [4000, -1500]}\ntag {}").unwrap();
        let d = plan(&s.model, 100000, 800, 600);
        let png = png(&d).unwrap();
        let dark = |at: (f32, f32)| {
            let (r, g, b) = pixel(&png, at);
            r < 200 && g < 200 && b < 200
        };
        assert!(dark(d.view.px(P2(1000.0, -1500.0))), "the dimension line");
        assert!(dark(d.view.px(P2(-100.0, -1000.0))), "a witness line, down from the left wall's outer face");
        assert_eq!(d.pick(d.view.px(P2(1000.0, -1500.0)), 4.0), Some(100010));
        // The door's tag, a box outside the wall (the door swings in). The window faces its wall's
        // exterior side, its left: this house is drawn counter-clockwise, so that's in, and so is its tag.
        let (x, y) = d.view.px(P2(2000.0, -500.0));
        assert!(dark((x, y - 8.0)), "the top of the door tag's box");
        assert_eq!(d.pick((x, y), 2.0), Some(100011));
        assert_eq!(d.pick(d.view.px(P2(7500.0, 3000.0)), 2.0), Some(100012));
    }

    /// The house with a section (11) across it, west to east at y = 3000 so it looks north, and
    /// the South elevation (12).
    fn cut() -> Session {
        let mut s = house();
        s.script("section {\"start\": [-1000, 3000], \"end\": [9000, 3000]}\nelevation {\"facing\": \"south\"}").unwrap();
        s
    }

    #[test]
    fn sections_cut_walls_in_poche_and_show_what_is_beyond() {
        let s = cut();
        let view = section_fit(&s.model, 100010, 800, 600);
        let png = section_png(&s.model, 100010, view).unwrap();
        // Along the section from its start at x = -1000; up from Level 1.
        let at = |x: f64, z: f64| view.px(P2(x + 1000.0, z));
        assert_eq!(pixel(&png, at(40.0, 1500.0)), (POCHE.0, POCHE.1, POCHE.2), "the west wall, cut (beside grid 1, on its centre line)");
        assert_eq!(pixel(&png, at(4000.0, 1500.0)), (255, 255, 255), "the north wall beyond, in hidden line");
        let d = section(&s.model, 100010, view);
        assert_eq!(d.pick(at(0.0, 1500.0), 2.0), Some(100005), "the cut is the wall's to pick");
        assert_eq!(d.pick(at(4000.0, 3000.0), 3.0), Some(100001), "Level 2's line");
        assert_eq!(d.pick(at(0.0, 3700.0), 3.0), Some(100009), "grid 1, where it crosses the section");
    }

    #[test]
    fn a_wall_cut_in_section_draws_the_pen_it_draws_cut_in_plan() {
        let s = cut();
        let view = section_fit(&s.model, 100010, 800, 600);
        let d = section(&s.model, 100010, view);
        let widest = (d.prims.iter().zip(&d.owners))
            .filter_map(|(p, o)| match p {
                Prim::Line { width, .. } if *o == Some(100005) => Some(*width),
                _ => None,
            })
            .fold(0.0, f32::max);
        assert!((widest - d.width(Pen::CUT)).abs() < 1e-4, "{widest} against {}", d.width(Pen::CUT));
    }

    #[test]
    fn elevations_show_the_walls_they_look_at_and_cut_nothing() {
        let s = cut();
        let Some(Element::Elevation(e)) = s.model.elements.get(100011) else { panic!("no elevation") };
        let start = e.start;
        let view = section_fit(&s.model, 100011, 800, 600);
        let png = section_png(&s.model, 100011, view).unwrap();
        // The south wall's face, between the door and the corner, from the south.
        let p = view.px(P2(6000.0 - start.0, 1500.0));
        assert_eq!(pixel(&png, p), (255, 255, 255));
        let d = section(&s.model, 100011, view);
        assert!(d.prims.iter().all(|p| !matches!(p, Prim::Fill { color, .. } if *color == POCHE)), "no cut");
        assert_eq!(d.pick(view.px(P2(0.0 - start.0, 3700.0)), 3.0), Some(100009), "grid 1 runs into what it sees");
        assert_eq!(
            view3d::Scene::new(&s.model)
                .cut(&section_camera(&s.model, 100011, view).unwrap().0, &section_camera(&s.model, 100011, view).unwrap().1, &[])
                .pick(f64::from(p.0), f64::from(p.1)),
            Some(100_002)
        );
    }

    #[test]
    fn a_plan_draws_a_grid_as_a_technical_drawing_draws_an_axis() {
        let s = house();
        let d = plan(&s.model, 100000, 800, 600);
        let dash = d
            .prims
            .iter()
            .zip(&d.owners)
            .find_map(|(p, o)| match p {
                Prim::Line { dash: Some(dash), .. } if *o == Some(100009) => Some(dash.clone()),
                _ => None,
            })
            .unwrap_or_else(|| panic!("grid 1's line"));
        // ISO 128-23 draws an axis as a long dash and a dot, never a plain dash, which reads as a hidden edge.
        assert_eq!(dash.len(), 4, "a long dash, a gap, a dot, a gap: {dash:?}");
        assert!(dash[2] < dash[0] / 4.0, "the dot is a dot, not a third dash: {dash:?}");
    }

    #[test]
    fn plans_mark_sections_and_elevations() {
        let s = cut();
        let d = plan(&s.model, 100000, 800, 600);
        assert_eq!(d.pick(d.view.px(P2(-500.0, 3000.0)), 3.0), Some(100010), "the section's line");
        let Some(Element::Elevation(e)) = s.model.elements.get(100011) else { panic!("no elevation") };
        let mid = e.start + (e.end - e.start) * 0.5;
        assert_eq!(d.pick(d.view.px(mid), 3.0), Some(100011), "the elevation's marker");
    }

    #[test]
    fn plans_cut_columns_draw_stairs_and_show_roofs_from_both_sides() {
        let mut s = house();
        // Walls 3 to 6, door 7, window 8, room 9, grid 10; then a column 11, a stair 12 and a roof 13.
        s.script("column {\"at\": [6000, 4000]}\nstair {\"start\": [1000, 1500], \"end\": [1000, 2500]}\nroof {}").unwrap();
        let d = plan(&s.model, 100000, 800, 600);
        let png = png(&d).unwrap();
        assert_eq!(pixel(&png, d.view.px(P2(6000.0, 4000.0))), (POCHE.0, POCHE.1, POCHE.2), "the column, cut");
        // The stair: its first treads, and its arrow up the middle.
        assert_eq!(d.pick(d.view.px(P2(1400.0, 1500.0 + 280.0)), 2.0), Some(100011), "a tread");
        // The roof overhead, dashed, from below; seen from its own level, its hips run to the corners.
        assert_eq!(d.pick(d.view.px(P2(4000.0, -600.0)), 2.0), Some(100012), "the roof's edge, overhead");
        let up = plan(&s.model, 100001, 800, 600);
        let corner = up.view.px(P2(-600.0, -600.0));
        let hip = up.view.px(P2(-600.0 + 600.0, -600.0 + 600.0));
        assert_eq!(up.pick(((corner.0 + hip.0) / 2.0, (corner.1 + hip.1) / 2.0), 2.0), Some(100012), "a hip");
    }

    #[test]
    fn sections_cut_roofs_along_their_slope() {
        let mut s = house();
        s.script("roof {}\nsection {\"start\": [4000, -2000], \"end\": [4000, 8000]}").unwrap();
        // The roof 11, the section 12 (running north, looking west): its cut of the roof at the ridge.
        let view = section_fit(&s.model, 100011, 800, 600);
        let d = section(&s.model, 100011, view);
        let ridge = 3000.0 + 3100.0 * 30f64.to_radians().tan();
        let at = view.px(P2(2000.0 + 3000.0, ridge + 100.0));
        assert_eq!(d.pick(at, 2.0), Some(100010));
        let png = section_png(&s.model, 100011, view).unwrap();
        assert_eq!(pixel(&png, at), (POCHE.0, POCHE.1, POCHE.2));
    }

    #[test]
    fn plans_draw_what_their_view_range_sees() {
        let mut s = house();
        // A low wall across the room (11), 900 mm tall; a floor (12); the roof over it all (13).
        s.script("wall {\"points\": [[1000, 4500], [5000, 4500]], \"height\": 900}\nfloor {}\nroof {}").unwrap();
        let d = plan(&s.model, 100000, 800, 600);
        let png = png(&d).unwrap();
        // Cut at 1200: the window (900 to 2400 up) is open, and the low wall below the cut is seen from
        // above, its outline thin and no poché.
        assert_eq!(pixel(&png, d.view.px(P2(8050.0, 3000.0))), (255, 255, 255), "the window's opening");
        assert_eq!(d.pick(d.view.px(P2(3000.0, 4600.0)), 2.0), Some(100010));
        assert_eq!(pixel(&png, d.view.px(P2(3000.0, 4500.0))), (255, 255, 255));
        assert!(d.owners.contains(&Some(100012)), "the roof overhead, under the level above");
        // Cut above the window's head, the wall runs solid past it; with the top under the roof's
        // eaves, the roof isn't seen.
        s.execute("modify", &serde_json::json!({"id": 100000, "view_range": {"cut": 2500, "top": 2600}})).unwrap();
        let d = plan(&s.model, 100000, 800, 600);
        assert_eq!(pixel(&png_of(&d), d.view.px(P2(8000.0, 3000.0))), (POCHE.0, POCHE.1, POCHE.2));
        assert!(!d.owners.contains(&Some(100012)));
        // From Level 2, the floor below shows once the view depth reaches down to it.
        assert!(!plan(&s.model, 100001, 800, 600).owners.contains(&Some(100011)));
        s.execute("modify", &serde_json::json!({"id": 100001, "view_range": {"depth": -3000}})).unwrap();
        assert!(plan(&s.model, 100001, 800, 600).owners.contains(&Some(100011)));
    }

    fn png_of(d: &Drawing) -> Vec<u8> {
        png(d).unwrap()
    }

    #[test]
    fn crop_regions_clip_plans_and_sections() {
        let mut s = house();
        s.execute("crop", &serde_json::json!({"view": 100000, "region": [[-1000, -1000], [4000, 4000]]})).unwrap();
        let d = plan(&s.model, 100000, 800, 600);
        assert!((d.view.cx - 1500.0).abs() < 1.0 && (d.view.cy - 1500.0).abs() < 1.0, "fitted to the crop: {:?}", d.view);
        assert!(!d.owners.contains(&Some(100003)), "the east wall lies outside");
        assert_eq!(d.pick(d.view.px(P2(3000.0, 0.0)), 2.0), Some(100002), "the south wall, up to the crop's edge");
        assert_eq!(d.pick(d.view.px(P2(5000.0, 0.0)), 2.0), None);
        // Annotation is whole or not there: the room's tag, its point on the crop's edge, keeps its name whole.
        assert!(d.owners.contains(&Some(100008)));
        let name = d.view.px(P2(4000.0 + 300.0, 3000.0));
        assert!(d.pick((name.0, name.1 - 16.0 * d.k), 3.0) == Some(100008), "the name past the crop's edge");
        // Grid 1 stops at the crop's edge, its bubble there.
        let (x, y) = d.view.px(P2(0.0, 4000.0));
        assert_eq!(d.pick((x + 11.0 * d.k, y - 11.0 * d.k), 2.0), Some(100009));
        // A section cropped to the ground floor's lower part: Level 2 isn't in it, and the cut wall stops.
        s.script("section {\"start\": [-1000, 3000], \"end\": [9000, 3000]}").unwrap();
        s.execute("crop", &serde_json::json!({"view": 100010, "region": [[0, -100], [5000, 2000]]})).unwrap();
        let view = section_fit(&s.model, 100010, 800, 600);
        let d = section(&s.model, 100010, view);
        assert!(!d.owners.contains(&Some(100001)) && d.owners.contains(&Some(100000)), "only the levels inside");
        let png = section_png(&s.model, 100010, view).unwrap();
        // (Beside grid 1, on the wall's centre line.)
        assert_eq!(pixel(&png, view.px(P2(950.0, 1500.0))), (POCHE.0, POCHE.1, POCHE.2), "the west wall, cut");
        assert_eq!(pixel(&png, view.px(P2(950.0, 2500.0))), (255, 255, 255), "above the crop");
    }

    #[test]
    fn notes_spot_elevations_and_dimensions_draw_in_their_views() {
        let mut s = house();
        // A note (11), a floor (12) and a spot elevation on it (13); a slanted wall (14) and an angular
        // dimension (15) between it and the south wall; a round column (16) and a radial dimension (17).
        s.script(
            r#"text {"text": "NOTE", "at": [1000, 5000]}
               floor {}
               spot {"at": [2000, 2000]}
               wall {"points": [[0, 0], [3000, 3000]], "type": "Interior - 100mm"}
               dimension {"kind": "angular", "refs": [[4000, 0], [1500, 1500]], "at": [2500, 1000]}
               column {"at": [6000, 4000], "type": "Round 300"}
               dimension {"kind": "radial", "refs": [[6150, 4000]], "at": [6800, 4800]}"#,
        )
        .unwrap();
        let d = plan(&s.model, 100000, 800, 600);
        let png = png(&d).unwrap();
        let dark = |at: (f32, f32)| {
            let (r, g, b) = pixel(&png, at);
            r < 200 && g < 200 && b < 200
        };
        // The note: its first letter's upright, just right of and below its top left corner.
        let (x, y) = d.view.px(P2(1000.0, 5000.0));
        assert_eq!(d.pick((x + 1.0, y + 6.0), 2.0), Some(100010));
        // The spot elevation's mark: a triangle standing on the point.
        let (x, y) = d.view.px(P2(2000.0, 2000.0));
        assert!(dark((x, y - 4.0)), "its triangle");
        assert_eq!(d.pick((x, y - 3.0), 2.0), Some(100012));
        // The angular dimension's arc, 1000 mm out from the corner at 45° / 2 round from east.
        let r = P2(2500.0, 1000.0).length();
        let mid = P2(22.5f64.to_radians().cos(), 22.5f64.to_radians().sin()) * r;
        assert_eq!(d.pick(d.view.px(mid), 2.0), Some(100014));
        // The radial one's line, from the column's centre toward `at`.
        let along = P2(6000.0, 4000.0) + (P2(6800.0, 4800.0) - P2(6000.0, 4000.0)) * 0.5;
        assert_eq!(d.pick(d.view.px(along), 2.0), Some(100016));
        // In a section: a spot elevation at its point, and a note.
        s.script("section {\"start\": [-1000, 3000], \"end\": [9000, 3000]}\nspot {\"at\": [3000, 2000], \"view\": 100017}\ntext {\"text\": \"N\", \"at\": [5000, 2500], \"view\": 100017}").unwrap();
        let view = section_fit(&s.model, 100017, 800, 600);
        let d = section(&s.model, 100017, view);
        let (x, y) = view.px(P2(3000.0, 2000.0));
        assert_eq!(d.pick((x, y - 3.0), 2.0), Some(100018));
        assert!(d.owners.contains(&Some(100019)));
    }

    #[test]
    fn a_spot_coordinate_draws_a_cross_and_its_north_over_its_east() {
        let mut s = house();
        s.script(r#"spot_coordinate {"at": [2000, 2000]}"#).unwrap();
        let d = plan(&s.model, 100000, 800, 600);
        let png = png(&d).unwrap();
        let (x, y) = d.view.px(P2(2000.0, 2000.0));
        let (r, g, b) = pixel(&png, (x + 3.0, y));
        assert!(r < 200 && g < 200 && b < 200, "its cross");
        assert_eq!(d.pick((x + 3.0, y), 2.0), Some(100010));
    }

    #[test]
    fn spot_elevations_read_signed_heights_in_the_project_units() {
        assert_eq!(
            [height(Units::Millimetres, 0.3), height(Units::Millimetres, 3000.0), height(Units::Millimetres, -600.0)],
            ["±0", "+3000", "-600"]
        );
        assert_eq!([height(Units::Metres, 0.0), height(Units::FeetInches, 3000.0)], ["±0.00", "+9'-10 1/8\""]);
    }

    #[test]
    fn plans_show_slope_arrows_and_shafts_and_the_holes_they_cut() {
        let mut s = house();
        // A ramp (11) rising east; an upper floor (12); a shaft (13) from Level 1 up through it.
        s.script(
            r#"floor {"boundary": [[1000, 500], [7000, 500], [7000, 2000], [1000, 2000]], "slope": 5, "arrow": [[1000, 1250], [7000, 1250]]}
               floor {"level": 100001, "boundary": [[0, 0], [8000, 0], [8000, 6000], [0, 6000]]}
               shaft {"boundary": [[3000, 3000], [4000, 3000], [4000, 5000], [3000, 5000]]}"#,
        )
        .unwrap();
        let d = plan(&s.model, 100000, 800, 600);
        let ramp: Vec<&Prim> = d.prims.iter().zip(&d.owners).filter(|(_, o)| **o == Some(100010)).map(|(p, _)| p).collect();
        assert!(ramp.iter().any(|p| matches!(p, Prim::Fill { color, .. } if *color == INK)), "its slope arrow's head");
        // Cut by Level 1's plan, the shaft shows its outline and a cross; from Level 2, the hole in its floor.
        assert_eq!(d.pick(d.view.px(P2(3500.0, 4000.0)), 2.0), Some(100012), "where its cross crosses");
        let up = plan(&s.model, 100001, 800, 600);
        assert!(!up.owners.contains(&Some(100012)));
        assert_eq!(up.pick(up.view.px(P2(3500.0, 3000.0)), 2.0), Some(100011), "the hole's edge");
    }

    #[test]
    fn ceiling_plans_look_up_at_ceilings_over_walls_cut_above_the_doors() {
        let mut s = house();
        // A tiled ceiling (11) in the room, its grid through its middle: 600 mm squares from (4000, 3000).
        s.script(r#"ceiling {"point": [4000, 1500], "type": "Tile 600 x 600"}"#).unwrap();
        let d = ceiling_plan(&s.model, 100000, 800, 600);
        let png = png(&d).unwrap();
        assert_eq!(pixel(&png, d.view.px(P2(2000.0, 0.0))), (POCHE.0, POCHE.1, POCHE.2), "cut at 2300 mm, over the door");
        assert_eq!(pixel(&png, d.view.px(P2(8050.0, 3000.0))), (255, 255, 255), "the window's opening, cut");
        let (r, g, b) = pixel(&png, d.view.px(P2(4000.0, 1500.0)));
        assert!(r < 200 && g < 200 && b < 200, "a grid line: {:?}", (r, g, b));
        assert_eq!(d.pick(d.view.px(P2(4300.0, 1500.0)), 2.0), None, "the middle of a tile");
        assert!(d.owners.contains(&Some(100010)) && !d.owners.contains(&Some(100008)), "the ceiling; no room tag");
        assert!(!plan(&s.model, 100000, 800, 600).owners.contains(&Some(100010)), "a floor plan looks down");
        // A section cuts it.
        s.script("section {\"start\": [-1000, 3000], \"end\": [9000, 3000]}").unwrap();
        let view = section_fit(&s.model, 100011, 800, 600);
        assert_eq!(section(&s.model, 100011, view).pick(view.px(P2(5000.0, 2610.0)), 2.0), Some(100010));
    }

    #[test]
    fn ceiling_plans_see_the_beams_over_their_cut_up_to_the_ceiling() {
        let mut s = house();
        // A ceiling at 2600 mm. Beams: one hanging below it, its bottom at 2450; one over it, its bottom at 2700; one
        // outside the room, over no ceiling, its bottom at 2700 too.
        s.script(
            r#"ceiling {"point": [4000, 1500]}
               beam {"points": [[1000, 1500], [7000, 1500]], "offset": 2450, "justify": "bottom"}
               beam {"points": [[1000, 4500], [7000, 4500]], "offset": 2700, "justify": "bottom"}
               beam {"points": [[9000, 0], [9000, 6000]], "offset": 2700, "justify": "bottom"}"#,
        )
        .unwrap();
        let beams: Vec<u64> = s.model.elements.iter().filter(|(_, e)| matches!(e, Element::Beam(_))).map(|(id, _)| *id).collect();
        let [under, over, outside] = beams[..] else { panic!("{beams:?}") };
        let d = ceiling_plan(&s.model, 100000, 800, 600);
        assert!(d.owners.contains(&Some(under)), "seen below the ceiling, in projection");
        assert!(!d.owners.contains(&Some(over)), "hidden by the ceiling under it");
        assert!(d.owners.contains(&Some(outside)), "over no ceiling, seen");
        // Its outline, not its centre line: an edge picks it, its middle doesn't.
        let half = s.model.elements.iter().find_map(|(id, e)| match e {
            Element::Beam(_) => stands(&s.model, *id, e, None).map(|(o, ..)| {
                let ys = o.iter().map(|p| p.1);
                (ys.clone().fold(f64::NEG_INFINITY, f64::max) - ys.fold(f64::INFINITY, f64::min)) / 2.0
            }),
            _ => None,
        });
        let half = half.unwrap();
        assert_eq!(d.pick(d.view.px(P2(4000.0, 1500.0 + half)), 2.0), Some(under));
    }

    #[test]
    fn plans_draw_stairs_that_turn_ramps_and_railings() {
        let mut s = house();
        // A stair (11) turning right at a landing and its railings (12, 13); a ramp (14) turning back
        // at a landing; a railing (15) along a path.
        s.script(
            r#"stair {"start": [1000, 1000], "angle": 90, "landings": [{"at": 8, "turn": -90}]}
               railing {"host": 100010}
               ramp {"start": [-6000, -3000], "angle": 0, "height": 600, "landings": [{"at": 300, "turn": 180}]}
               railing {"path": [[0, 7000], [4000, 7000]]}"#,
        )
        .unwrap();
        let d = plan(&s.model, 100000, 800, 600);
        let at = |x, y| d.view.px(P2(x, y));
        assert_eq!(d.pick(at(2340.0, 3200.0), 2.0), Some(100010), "a riser of the run past the landing");
        assert_eq!(d.pick(at(550.0, 2000.0), 1.0), Some(100011), "the left railing, in from the stair's edge");
        assert_eq!(d.pick(at(-4200.0, -3600.0), 2.0), Some(100013), "the ramp's edge");
        assert_eq!(d.pick(at(2000.0, 7000.0), 2.0), Some(100014));
        let drawn = |d: &Drawing, id, f: &dyn Fn(&Prim) -> bool| d.prims.iter().zip(&d.owners).any(|(p, o)| *o == Some(id) && f(p));
        let arrow = |p: &Prim| matches!(p, Prim::Fill { color, .. } if *color == INK);
        assert!(drawn(&d, 100010, &arrow) && drawn(&d, 100013, &arrow), "walk lines ending in arrows");
        assert!(drawn(&d, 100010, &|p| matches!(p, Prim::Line { dash: Some(_), .. })), "above the cut plane, dashed");
        let up = plan(&s.model, 100001, 800, 600);
        assert!(up.owners.contains(&Some(100010)) && !up.owners.contains(&Some(100013)), "from above: the stair, not the ramp");
    }

    #[test]
    fn the_plan_of_a_level_a_stair_passes_shows_it_going_up_and_coming_from_below() {
        let mut s = house();
        s.script(
            r#"level {"name": "Level 3", "elevation": 6000}
               stair {"start": [20000, 0], "angle": 90, "width": 1200, "top_level": "Level 3", "multistorey": true}"#,
        )
        .unwrap();
        let id = *s.model.elements.iter().find(|(_, e)| matches!(e, Element::Stair(_))).unwrap().0;
        let levels: Vec<Id> = s.model.levels().into_iter().map(|(id, _)| id).collect();
        let of = |level: Id| {
            let d = plan(&s.model, level, 800, 600);
            let mine: Vec<Prim> = d.prims.iter().zip(&d.owners).filter(|(_, o)| **o == Some(id)).map(|(p, _)| p.clone()).collect();
            let arrows = mine.iter().filter(|p| matches!(p, Prim::Fill { color, .. } if *color == INK)).count();
            let dashed = mine.iter().any(|p| matches!(p, Prim::Line { dash: Some(_), .. }));
            // The stair is in the picture: its far end, 4480 north of its foot.
            let (x, y) = d.view.px(P2(20000.0, 4400.0));
            (arrows, dashed, (0.0..800.0).contains(&x) && (0.0..600.0).contains(&y))
        };
        // Where it starts: up, the rest dashed over the cut. Where it passes: up to the break mark and down from past it,
        // nothing dashed, the storey below seen there. Where it ends: down alone.
        assert_eq!(of(levels[0]), (1, true, true));
        assert_eq!(of(levels[1]), (2, false, true));
        assert_eq!(of(levels[2]), (1, false, true));
    }

    #[test]
    fn svg_and_png_are_well_formed() {
        let s = house();
        let d = plan(&s.model, 100000, 640, 480);
        let svg = svg(&d);
        assert!(svg.starts_with("<svg") && svg.trim_end().ends_with("</svg>"), "{svg}");
        assert_eq!(svg.matches("<path").count(), d.prims.len());
        let pm = tiny_skia::Pixmap::decode_png(&png(&d).unwrap()).unwrap();
        assert_eq!((pm.width(), pm.height()), (640, 480));
    }

    /// How tall the lettering element `id` draws is, px: its tallest stroke.
    fn lettering(d: &Drawing, id: Id) -> f32 {
        (d.prims.iter().zip(&d.owners).zip(&d.parts))
            .filter(|((_, o), p)| **o == Some(id) && **p == Part::Text)
            .filter_map(|((prim, _), _)| match prim {
                Prim::Line { pts, .. } => {
                    Some(pts.iter().map(|p| p.1).fold(f32::MIN, f32::max) - pts.iter().map(|p| p.1).fold(f32::MAX, f32::min))
                }
                _ => None,
            })
            .fold(0.0, f32::max)
    }

    /// Eight by six metres of walls built of layers, with a door (7) and a window (8).
    fn layered_house() -> Session {
        let mut s = Session::new();
        s.script(
            r#"wall {"points": [[0,0],[8000,0],[8000,6000],[0,6000]], "closed": true, "type": "Exterior - 300mm"}
               door {"at": [2000, 0]}
               window {"at": [8000, 3000]}"#,
        )
        .unwrap();
        s
    }

    /// How wide the bubble element `id` draws is (its widest closed line), px.
    fn bubble(d: &Drawing, id: Id) -> f32 {
        (d.prims.iter().zip(&d.owners))
            .filter(|(_, o)| **o == Some(id))
            .filter_map(|(prim, _)| match prim {
                Prim::Line { pts, closed: true, .. } => {
                    Some(pts.iter().map(|p| p.0).fold(f32::MIN, f32::max) - pts.iter().map(|p| p.0).fold(f32::MAX, f32::min))
                }
                _ => None,
            })
            .fold(0.0, f32::max)
    }

    /// How far, px, the middle of the bubble element `id` draws is from the nearer of the line's `ends`.
    fn bubble_gap(d: &Drawing, id: Id, ends: [(f32, f32); 2]) -> f32 {
        (d.prims.iter().zip(&d.owners))
            .filter(|(_, o)| **o == Some(id))
            .filter_map(|(prim, _)| match prim {
                Prim::Line { pts, closed: true, .. } => {
                    let n = pts.len() as f32;
                    Some((pts.iter().map(|p| p.0).sum::<f32>() / n, pts.iter().map(|p| p.1).sum::<f32>() / n))
                }
                _ => None,
            })
            .flat_map(|c| ends.map(|e| (c.0 - e.0).hypot(c.1 - e.1)))
            .fold(f32::MAX, f32::min)
    }

    #[test]
    fn a_views_scale_sizes_its_annotation_as_paper_at_that_scale_holds_it() {
        let mut s = house();
        s.execute("scale", &serde_json::json!({"view": 100000, "scale": 50})).unwrap();
        // A tenth of a pixel to the mm: at 1 : 50, annotation is the size it has been all along (10 px lettering is
        // 2 mm of paper, DENSITY px to the mm).
        let view = View { angle: 0.0, scale: 0.1, cx: 4000.0, cy: 3000.0, width: 1000, height: 800 };
        let grid = |s: &Session, view: View| {
            let d = draw(&s.model, 100000, view);
            (lettering(&d, 100009), bubble(&d, 100009))
        };
        let (text, ring) = grid(&s, view);
        assert!((text - 10.0).abs() < 1.0 && (ring - 22.0).abs() < 1.0, "{text} {ring}");
        // The bubble stands where it did, its middle a bubble's radius, times k, past the grid's end.
        let ends = [view.px(P2(0.0, -2000.0)), view.px(P2(0.0, 8000.0))];
        assert!((bubble_gap(&draw(&s.model, 100000, view), 100009, ends) - 11.0).abs() < 0.5);
        for (n, k) in [(50, 1.0), (100, 2.0), (200, 4.0), (25, 0.5)] {
            s.execute("scale", &serde_json::json!({"view": 100000, "scale": n})).unwrap();
            let (t, r) = grid(&s, view);
            assert!((t - text * k).abs() < 1.0 && (r - ring * k).abs() < 1.0, "1 : {n}: {t} {r}");
            let gap = bubble_gap(&draw(&s.model, 100000, view), 100009, ends);
            assert!((gap - 11.0 * k).abs() < 0.5, "1 : {n}: the bubble grows about the grid's end: {gap}");
        }
        // Zoomed in twice, the same view's annotation is twice the size: a screen showing 1 mm as 0.2 px, at 1 : 100.
        s.execute("scale", &serde_json::json!({"view": 100000, "scale": 100})).unwrap();
        let (t, _) = grid(&s, View { scale: 0.2, ..view });
        assert!((t - text * 4.0).abs() < 2.0, "{t}");
    }

    #[test]
    fn a_sections_scale_sizes_its_annotation_and_a_sheet_keeps_paper_size() {
        let mut s = house();
        s.script("section {\"start\": [-1000, 3000], \"end\": [9000, 3000]}").unwrap();
        // The section's own line, from its start, and up.
        let view = View { angle: 0.0, scale: 0.1, cx: 5000.0, cy: 1500.0, width: 1200, height: 800 };
        s.execute("scale", &serde_json::json!({"view": 100010, "scale": 50})).unwrap();
        let none = lettering(&section(&s.model, 100010, view), 100009);
        assert!((none - 10.0).abs() < 1.0, "{none}");
        s.execute("scale", &serde_json::json!({"view": 100010, "scale": 100})).unwrap();
        let hundred = lettering(&section(&s.model, 100010, view), 100009);
        assert!((hundred - 2.0 * none).abs() < 1.0, "{hundred}");
        // On paper, at the viewport's scale, annotation is paper size whatever the view's own says.
        s.script("sheet {\"name\": \"Plans\"}\nplace {\"sheet\": \"A101\", \"view\": 100000, \"scale\": 100}").unwrap();
        // The sheet is 12, its viewport 13.
        let before = png(&crate::sheet::draw(&s.model, 100011).unwrap()).unwrap();
        s.execute("scale", &serde_json::json!({"view": 100000, "scale": 20})).unwrap();
        assert_eq!(png(&crate::sheet::draw(&s.model, 100011).unwrap()).unwrap(), before);
    }

    /// How many of the hatching lines (thin), then of the lines between layers, element `id` draws.
    fn layer_detail(d: &Drawing, id: Id) -> (usize, usize) {
        let lines = |wide: bool| {
            (d.prims.iter().zip(&d.owners).zip(&d.parts))
                .filter(|((prim, o), p)| {
                    **o == Some(id)
                        && **p == Part::Pattern
                        && matches!(prim, Prim::Line { width, .. } if (*width >= d.width(Pen::PROJECTION) - 1e-4) == wide)
                })
                .count()
        };
        (lines(false), lines(true))
    }

    /// How many primitives element `id` draws.
    fn drawn_by(d: &Drawing, id: Id) -> usize {
        d.owners.iter().filter(|o| **o == Some(id)).count()
    }

    #[test]
    fn a_plans_detail_level_takes_patterns_then_layers_then_symbols_away() {
        let mut s = layered_house();
        s.script(
            r#"type {"category": "floor", "name": "Tiled", "layers": [{"material": "Ceramic tile", "thickness": 20}, {"material": "Concrete", "thickness": 180}]}
               floor {"type": "Tiled"}"#,
        )
        .unwrap();
        // Walls 3 to 6, the door 7, the window 8, the floor 9; layers 100 mm wide are 20 px, wide enough for their patterns.
        let view = View { angle: 0.0, scale: 0.2, cx: 4000.0, cy: 3000.0, width: 2000, height: 1400 };
        let all = |s: &Session| {
            let d = draw(&s.model, 100000, view);
            (layer_detail(&d, 100002), drawn_by(&d, 100006), drawn_by(&d, 100007), layer_detail(&d, 100008).0)
        };
        let (fine, fine_door, fine_window, fine_floor) = all(&s);
        assert!(fine.0 > 0 && fine.1 > 0 && fine_floor > 0, "{fine:?} {fine_floor}: its patterns, and the lines between layers");
        s.execute("detail", &serde_json::json!({"view": 100000, "detail": "medium"})).unwrap();
        // The layers stay, the patterns go.
        assert_eq!(all(&s), ((0, fine.1), fine_door, fine_window, 0));
        s.execute("detail", &serde_json::json!({"view": 100000, "detail": "coarse"})).unwrap();
        let (coarse, door, window, floor) = all(&s);
        assert_eq!((coarse, floor), ((0, 0), 0), "one poché");
        assert!(door < fine_door && window < fine_window, "an opening is its gap and jambs: {door} {window}");
        assert!(door >= 3 && window >= 3, "which are still there");
        // The ceiling plan is the same level's.
        assert!(drawn_by(&ceiling_plan(&s.model, 100000, 800, 600), 100002) > 0);
    }

    /// The extremes of what `d` draws, px: left, top, right, bottom.
    fn drawn_extent(d: &Drawing) -> [f32; 4] {
        let mut e = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        let pts = d.prims.iter().flat_map(|p| match p {
            Prim::Fill { rings, .. } => rings.iter().flatten().copied().collect::<Vec<_>>(),
            Prim::Line { pts, .. } => pts.clone(),
            Prim::Image { .. } => Vec::new(),
        });
        for (x, y) in pts {
            e = [e[0].min(x), e[1].min(y), e[2].max(x), e[3].max(y)];
        }
        e
    }

    #[test]
    fn a_big_scale_leaves_room_round_a_view_for_the_annotation_it_makes_big() {
        let mut s = house();
        // The section is 11, the elevation 12.
        s.script("section {\"start\": [-1000, 3000], \"end\": [9000, 3000]}\nelevation {\"facing\": \"south\"}").unwrap();
        let (w, h) = (1000, 800);
        let mut reached = Vec::new();
        for n in [10, 20, 100, 500, 5000] {
            for view in [100000, 100010, 100011] {
                s.execute("scale", &serde_json::json!({"view": view, "scale": n})).unwrap();
            }
            let (flat, ceiling) = (plan(&s.model, 100000, w, h), ceiling_plan(&s.model, 100000, w, h));
            let cut = |id| section(&s.model, id, section_fit(&s.model, id, w, h));
            for (what, d) in [("plan", flat), ("ceiling plan", ceiling), ("section", cut(11)), ("elevation", cut(12))] {
                let [l, t, r, b] = drawn_extent(&d);
                assert!(l >= 0.0 && t >= 0.0 && r <= w as f32 && b <= h as f32, "1 : {n}, {what}: {l} {t} {r} {b} in {w} x {h}");
                if what == "plan" {
                    reached.push((n, d.view.scale));
                }
            }
        }
        // The room is the annotation's, no more: a plan at 1 : 20 is as large as one at 1 : 10, whose annotation is smaller
        // than the least room, and at 1 : 500 not so small that the drawing is a dot.
        let at = |n| reached.iter().find(|(k, _)| *k == n).map(|(_, s)| *s).unwrap();
        assert_eq!(at(20), at(10));
        assert!(at(500) > at(10) / 4.0 && at(500) < at(10), "{reached:?}");
    }

    #[test]
    fn a_tools_sketch_of_annotation_is_the_size_its_view_would_draw_it() {
        let mut s = house();
        let view = View { angle: 0.0, scale: 0.1, cx: 4000.0, cy: 3000.0, width: 1000, height: 800 };
        let spot = Element::Spot(crate::model::Spot::new(s.model.guid(100000), P2(4000.0, 3000.0)));
        let text = |s: &Session| lettering(&sketch(&s.model, view, 99, &spot), 99);
        s.execute("scale", &serde_json::json!({"view": 100000, "scale": 50})).unwrap();
        let none = text(&s);
        s.execute("scale", &serde_json::json!({"view": 100000, "scale": 100})).unwrap();
        assert!((text(&s) - 2.0 * none).abs() < 1.0, "{none} {}", text(&s));
    }

    #[test]
    fn a_sections_detail_level_takes_the_same_away_of_what_it_cuts() {
        let mut s = layered_house();
        s.script("section {\"start\": [-1000, 3000], \"end\": [9000, 3000]}").unwrap();
        // The section is 9.
        let view = section_fit(&s.model, 100008, 1600, 1000);
        // Walls 6 and 4 are cut, west and east.
        let all = |s: &Session| layer_detail(&section(&s.model, 100008, view), 100005);
        let fine = all(&s);
        assert!(fine.0 > 0 && fine.1 > 0, "{fine:?}");
        s.execute("detail", &serde_json::json!({"view": "Section 1", "detail": "medium"})).unwrap();
        assert_eq!(all(&s), (0, fine.1));
        s.execute("detail", &serde_json::json!({"view": 100008, "detail": "coarse"})).unwrap();
        assert_eq!(all(&s), (0, 0));
    }

    /// The widest line wall `id` draws through `view`, px.
    fn widest(s: &Session, view: View, id: Id) -> f32 {
        let d = draw(&s.model, 100000, view);
        (d.prims.iter().zip(&d.owners))
            .filter_map(|(p, o)| match p {
                Prim::Line { width, .. } if *o == Some(id) => Some(*width),
                _ => None,
            })
            .fold(0.0, f32::max)
    }

    fn first_wall(s: &Session) -> Id {
        s.model.elements.iter().find_map(|(id, e)| matches!(e, Element::Wall(_)).then_some(*id)).unwrap()
    }

    #[test]
    fn a_line_is_its_pens_width_on_the_paper_its_view_stands_for() {
        let mut s = house();
        let wall = first_wall(&s);
        // A tenth of a pixel to the mm at 1 : 50 is 5 px to a mm of paper: a cut wall's outline, pen 10, is as wide as the
        // project's line weights say at 1 : 50.
        let view = View { angle: 0.0, scale: 0.1, cx: 4000.0, cy: 3000.0, width: 1000, height: 800 };
        s.execute("scale", &serde_json::json!({"view": 100000, "scale": 50})).unwrap();
        let at_50 = widest(&s, view, wall);
        let mm = s.model.line_weights().at(50.0).mm(Pen::CUT, false) as f32;
        assert!((at_50 - mm * 5.0).abs() < 1e-4, "{at_50}");
        // At 1 : 100 the same screen stands for half the paper, so the pen is twice the pixels; zoomed in twice, twice again.
        s.execute("scale", &serde_json::json!({"view": 100000, "scale": 100})).unwrap();
        assert!((widest(&s, view, wall) - 3.5).abs() < 1e-4, "pen 10, 0.35 mm: {}", widest(&s, view, wall));
        assert!((widest(&s, View { scale: 0.2, ..view }, wall) - 7.0).abs() < 1e-4);
        // However far in or out: a pixel to the mm is 20 times the paper (35 px), a 500th of one a 25th (0.07 px).
        assert!((widest(&s, View { scale: 1.0, ..view }, wall) - 35.0).abs() < 1e-3, "{}", widest(&s, View { scale: 1.0, ..view }, wall));
        assert!((widest(&s, View { scale: 0.002, ..view }, wall) - 0.07).abs() < 1e-5);
        // A weight overridden is a pen too.
        s.execute("graphics", &serde_json::json!({"view": 100000, "categories": {"walls": {"cut": {"weight": 13}}}})).unwrap();
        assert!((widest(&s, view, wall) - 0.7 * 5.0 * 2.0).abs() < 1e-4, "pen 13, 0.7 mm: {}", widest(&s, view, wall));
    }

    #[test]
    fn cut_hatches_and_dashes_are_on_the_paper_and_zoom_with_it() {
        let mut s = Session::new();
        s.script(
            r#"material {"name": "Hatched", "cut": "diagonal"}
               type {"category": "wall", "name": "Hatched Wall", "layers": [{"material": "Hatched", "thickness": 500}]}
               wall {"points": [[0, 0], [4000, 0]], "type": "Hatched Wall"}
               beam {"points": [[0, 2000], [4000, 2000]], "offset": 300, "justify": "bottom"}"#,
        )
        .unwrap();
        let wall = s.model.elements.iter().find_map(|(id, e)| matches!(e, Element::Wall(_)).then_some(*id)).unwrap();
        let beam = s.model.elements.iter().find_map(|(id, e)| matches!(e, Element::Beam(_)).then_some(*id)).unwrap();
        let level = s.model.levels()[0].0;
        let at = |m: &Model, zoom: f64| draw(m, level, View { angle: 0.0, scale: zoom, cx: 2000.0, cy: 1000.0, width: 2000, height: 1600 });
        let hatch = |d: &Drawing| {
            (d.prims.iter().zip(&d.owners).zip(&d.parts))
                .filter(|((p, o), part)| **o == Some(wall) && **part == Part::Pattern && matches!(p, Prim::Line { .. }))
                .count()
        };
        let dash = |d: &Drawing| {
            (d.prims.iter().zip(&d.owners)).find_map(|(p, o)| match p {
                Prim::Line { dash: Some(dash), .. } if *o == Some(beam) => Some(dash.clone()),
                _ => None,
            })
        };
        let (near, far) = (at(&s.model, 0.2), at(&s.model, 0.1));
        // The paper zooms: as many hatch lines across the wall however near, each dash twice as long twice as near.
        assert!(hatch(&far) > 0);
        assert_eq!(hatch(&near), hatch(&far));
        let (dn, df) = (dash(&near).unwrap(), dash(&far).unwrap());
        assert!(dn.iter().zip(&df).all(|(n, f)| (n - 2.0 * f).abs() < 1e-3), "{dn:?} {df:?}");
        // An override's dash too.
        s.execute("graphics", &serde_json::json!({"view": level, "elements": {beam.to_string(): {"projection": {"dash": "dotted"}}}}))
            .unwrap();
        let (dn, df) = (dash(&at(&s.model, 0.2)).unwrap(), dash(&at(&s.model, 0.1)).unwrap());
        assert!(dn.iter().zip(&df).all(|(n, f)| (n - 2.0 * f).abs() < 1e-3), "{dn:?} {df:?}");
    }

    #[test]
    fn pen_0_is_a_hairline_at_any_scale_and_zoom_and_still_prints() {
        let mut s = house();
        let wall = first_wall(&s);
        s.execute("graphics", &serde_json::json!({"view": 100000, "categories": {"walls": {"cut": {"weight": 0}}}})).unwrap();
        for (n, zoom) in [(50, 0.1), (200, 0.1), (100, 0.5)] {
            s.execute("scale", &serde_json::json!({"view": 100000, "scale": n})).unwrap();
            let view = View { angle: 0.0, scale: zoom, cx: 4000.0, cy: 3000.0, width: 1000, height: 800 };
            assert_eq!(widest(&s, view, wall), 0.0, "1 : {n} at {zoom}");
        }
        // Width 0 is the thinnest line the device draws: the PNG draws it, the SVG a pixel that zooming doesn't widen, the
        // PDF its own hairline (`0 w`).
        let view = View { angle: 0.0, scale: 0.1, cx: 4000.0, cy: 3000.0, width: 1000, height: 800 };
        let d = draw(&s.model, 100000, view);
        let img = tiny_skia::Pixmap::decode_png(&png(&d).unwrap()).unwrap();
        // The north wall, 200 mm thick on its axis: its outside face.
        let (x, y) = view.px(P2(5000.0, 6100.0));
        let dark = (y as u32 - 3..y as u32 + 3).filter_map(|y| img.pixel(x as u32, y)).filter(|c| c.red() < 128).count();
        assert!(dark >= 1, "the wall's outside face is drawn");
        assert!(svg(&d).contains(r#"stroke-width="1" vector-effect="non-scaling-stroke""#));
        assert!(crate::pdf::contents(&d, P2(200.0, 160.0)).0.contains(" 0 w "));
    }

    #[test]
    fn a_view_always_has_a_scale_and_one_without_its_own_is_at_1_100() {
        let mut s = house();
        let view = View { angle: 0.0, scale: 0.1, cx: 4000.0, cy: 3000.0, width: 1000, height: 800 };
        let none = png(&draw(&s.model, 100000, view)).unwrap();
        assert_eq!(s.execute("scale", &serde_json::json!({"view": 100000})).unwrap()["scale"], 100.0);
        s.execute("scale", &serde_json::json!({"view": 100000, "scale": 100})).unwrap();
        assert_eq!(png(&draw(&s.model, 100000, view)).unwrap(), none);
        let e = s.execute("scale", &serde_json::json!({"view": 100000, "scale": null})).unwrap_err();
        assert!(e.contains("always has a scale"), "{e}");
    }

    #[test]
    fn a_cut_walls_outline_is_inked_over_its_poche_and_not_across_its_joins() {
        let s = house();
        // At 1 : 100 a cut outline (pen 10, 0.35 mm on paper) is 35 mm of the model wide; at a fifth of a pixel to the mm, 7 px.
        let view = View { angle: 0.0, scale: 0.2, cx: 6000.0, cy: 1000.0, width: 1000, height: 800 };
        let d = draw(&s.model, 100000, view);
        let png = png(&d).unwrap();
        // Two pixels inside the south wall's outer face (its axis on y = 0, 200 mm thick): the outline, whole.
        assert_eq!(pixel(&png, view.px(P2(6000.0, -90.0))), (INK.0, INK.1, INK.2), "the outline over the poché");
        assert_eq!(pixel(&png, view.px(P2(6000.0, 90.0))), (INK.0, INK.1, INK.2), "and on its inner face");
        // Where two walls meet at a corner, the mitre between them is poché, no line.
        assert_eq!(pixel(&png, view.px(P2(8000.0, 0.0))), (POCHE.0, POCHE.1, POCHE.2));
        assert_eq!(pixel(&png, view.px(P2(8040.0, 40.0))), (POCHE.0, POCHE.1, POCHE.2));
    }

    #[test]
    fn lettering_turns_its_corners_round_while_a_pens_lines_turn_them_square() {
        let view = View { angle: 0.0, scale: 1.0, cx: 0.0, cy: 0.0, width: 400, height: 200 };
        let mut d = Drawing::new(view);
        d.text("VW", (200.0, 100.0), 80.0, INK);
        d.line(&[P2(-150.0, 0.0), P2(-100.0, 50.0), P2(-50.0, 0.0)], Pen::MEDIUM, INK, false);
        let svg = svg(&d);
        let joins: Vec<&str> = svg.split("stroke-linejoin=\"").skip(1).filter_map(|s| s.split('"').next()).collect();
        assert_eq!(joins.last(), Some(&"miter"), "the pen's line");
        assert!(joins.len() > 2 && joins[..joins.len() - 1].iter().all(|j| *j == "round"), "{joins:?}");
        let (pdf, _) = crate::pdf::contents(&d, P2(100.0, 50.0));
        // Round is ` 1 j`; mitred is the PDF's own join, so it is said by saying none.
        let strokes: Vec<&str> = pdf.lines().filter(|l| l.contains(" RG ")).collect();
        assert!(strokes.len() > 2 && strokes[..strokes.len() - 1].iter().all(|l| l.contains(" 1 j ")), "{pdf}");
        assert!(strokes.last().is_some_and(|l| !l.contains(" j ")), "{pdf}");
    }

    #[test]
    fn a_wall_on_its_own_is_inked_all_round_as_one_closed_line_square_at_every_corner() {
        let mut s = Session::new();
        s.script(r#"wall {"points": [[0, 0], [4000, 0]]}"#).unwrap();
        // Half a pixel to the mm: the outline, 35 mm of the model wide at 1 : 100, reaches 17.5 mm past each corner, so 15 mm
        // out each way is ink at a square corner and paper at a round one (21 mm from it).
        let view = View { angle: 0.0, scale: 0.5, cx: 2000.0, cy: 0.0, width: 2400, height: 400 };
        let d = draw(&s.model, 100000, view);
        let cut: Vec<bool> = d
            .prims
            .iter()
            .zip(&d.parts)
            .filter_map(|(p, part)| match p {
                Prim::Line { closed, .. } if *part == Part::Cut => Some(*closed),
                _ => None,
            })
            .collect();
        assert_eq!(cut, [true], "one closed line, no ends");
        let png = png(&d).unwrap();
        for (x, y) in [(-15.0, -115.0), (4015.0, -115.0), (4015.0, 115.0), (-15.0, 115.0)] {
            assert_eq!(pixel(&png, view.px(P2(x, y))), (INK.0, INK.1, INK.2), "the corner by ({x}, {y}), square");
        }
    }

    #[test]
    fn where_two_walls_cut_outlines_meet_at_a_corner_they_join_square_with_no_notch() {
        let s = house();
        // The house's south-east corner: the south wall's axis on y = 0, the east's on x = 8000, both 200 mm thick, so the
        // outer corner is at (8100, -100). The outline, 35 mm of the model wide at 1 : 100, reaches 17.5 mm past it each way,
        // a square corner: 15 mm out each way is inside that square, outside a rounded one (21 mm from the corner, past its
        // 17.5 mm radius). Half a pixel to the mm, to see it.
        let view = View { angle: 0.0, scale: 0.5, cx: 8000.0, cy: 0.0, width: 1000, height: 800 };
        let d = draw(&s.model, 100000, view);
        let png = png(&d).unwrap();
        assert_eq!(pixel(&png, view.px(P2(8115.0, -115.0))), (INK.0, INK.1, INK.2), "the outer corner, square");
        // Each wall's run goes on round the corner into the other's: one line, joined, not two ends meeting.
        let corner = view.px(P2(8100.0, -100.0));
        let through = d.prims.iter().zip(&d.parts).any(|(p, part)| match p {
            Prim::Line { pts, .. } if *part == Part::Cut => {
                pts.len() > 2 && pts[1..pts.len() - 1].iter().any(|q| (q.0 - corner.0).abs() < 0.01 && (q.1 - corner.1).abs() < 0.01)
            }
            _ => false,
        });
        assert!(through, "a run turns the corner");
    }

    /// The text a drawing letters for element `id`: how many strokes of lettering it owns.
    fn lettered_by(d: &Drawing, id: Id) -> usize {
        d.owners.iter().zip(&d.parts).filter(|(o, p)| **o == Some(id) && **p == Part::Text).count()
    }

    /// F4: a reference plane with a name prints it in plan, beyond its end, as Revit's does; one without prints nothing.
    #[test]
    fn a_named_reference_plane_prints_its_name_in_plan() {
        let mut s = house();
        let id = |v: serde_json::Value| v["id"].as_u64().unwrap();
        let named =
            id(s.execute("reference_plane", &serde_json::json!({"name": "Axis", "start": [2000, -1000], "end": [2000, 7000]})).unwrap());
        let bare = id(s.execute("reference_plane", &serde_json::json!({"start": [5000, -1000], "end": [5000, 7000]})).unwrap());
        let level = s.model.levels()[0].0;
        let d = plan(&s.model, level, 800, 600);
        assert!(lettered_by(&d, named) > 0, "its name is lettered");
        assert_eq!(lettered_by(&d, bare), 0, "an unnamed one letters nothing");
        assert!(drawn_by(&d, bare) > 0, "and is still drawn");
    }

    /// The box the lettering element `id` owns in `d` covers, in pixels: `[left, top, right, bottom]`.
    fn lettering_box(d: &Drawing, id: Id) -> [f32; 4] {
        let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for (prim, _) in d.prims.iter().zip(d.owners.iter().zip(&d.parts)).filter(|(_, (o, p))| **o == Some(id) && **p == Part::Text) {
            if let Prim::Line { pts, .. } = prim {
                for &(x, y) in pts {
                    b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
                }
            }
        }
        assert!(b[0] <= b[2], "{id} letters something");
        b
    }

    fn apart(a: [f32; 4], b: [f32; 4]) -> bool {
        a[2] < b[0] || b[2] < a[0] || a[3] < b[1] || b[3] < a[1]
    }

    /// Two named reference planes 100 mm apart, in plan and in a section across them: their names would lie on each other by
    /// the ends they share, so the second is lettered by its other end, the first where it goes alone.
    #[test]
    fn the_names_of_two_planes_close_together_do_not_overlap() {
        let mut s = house();
        let id = |v: serde_json::Value| v["id"].as_u64().unwrap();
        let mut plane = |name: &str, x: f64| {
            id(s.execute("reference_plane", &serde_json::json!({"name": name, "start": [x, -1000], "end": [x, 7000]})).unwrap())
        };
        let (first, second) = (plane("Center (Left/Right)", 2000.0), plane("Edge", 2100.0));
        let level = s.model.levels()[0].0;
        let d = plan(&s.model, level, 800, 600);
        let (a, b) = (lettering_box(&d, first), lettering_box(&d, second));
        assert!(apart(a, b), "in plan: {a:?} and {b:?}");
        // The first by its end (the top, 7000), the second by its start, at the bottom.
        let (top, bottom) = (d.view.px(P2(2000.0, 7000.0)).1, d.view.px(P2(2000.0, -1000.0)).1);
        assert!(a[3] < top && b[1] > bottom, "the first above its end, the second below its start: {a:?} {b:?}");
        // Alone, the first is lettered as it was.
        let mut alone = house();
        alone
            .execute("reference_plane", &serde_json::json!({"name": "Center (Left/Right)", "start": [2000, -1000], "end": [2000, 7000]}))
            .unwrap();
        let only = alone.model.elements.iter().find_map(|(i, e)| matches!(e, Element::RefPlane(_)).then_some(*i)).unwrap();
        assert_eq!(lettering_box(&plan(&alone.model, level, 800, 600), only), a, "a plane alone is named where it was");
        // A section across both: their traces upright, their names inside the frame, apart.
        let cut = id(s.execute("section", &serde_json::json!({"start": [-1000, 1500], "end": [9000, 1500]})).unwrap());
        let d = section(&s.model, cut, section_fit(&s.model, cut, 800, 600));
        let (a, b) = (lettering_box(&d, first), lettering_box(&d, second));
        assert!(apart(a, b), "in the section: {a:?} and {b:?}");
        assert!(named_by_its_own_trace(&d, first) && named_by_its_own_trace(&d, second), "each by its own trace");
        assert!(a[1] >= 0.0 && b[3] <= d.view.height as f32 && b[1] > a[3], "the first at the top, the second at the bottom");
    }

    /// Whether the name element `id` letters in `d` touches its own trace: its box within the gap a name keeps from its
    /// trace's end (6 px of annotation) of the dashed line it draws.
    fn named_by_its_own_trace(d: &Drawing, id: Id) -> bool {
        let r = lettering_box(d, id);
        let tol = 6.0 * d.k + 1.5;
        let traces: Vec<&Vec<(f32, f32)>> = d
            .prims
            .iter()
            .zip(&d.owners)
            .filter_map(|(p, o)| match p {
                Prim::Line { pts, dash: Some(_), .. } if *o == Some(id) => Some(pts),
                _ => None,
            })
            .collect();
        traces.iter().flat_map(|pts| pts.windows(2)).any(|w| {
            (0..=400).any(|i| {
                let t = i as f32 / 400.0;
                let (x, y) = (w[0].0 + (w[1].0 - w[0].0) * t, w[0].1 + (w[1].1 - w[0].1) * t);
                let dx = (r[0] - x).max(x - r[2]).max(0.0);
                let dy = (r[1] - y).max(y - r[3]).max(0.0);
                dx.hypot(dy) <= tol
            })
        })
    }

    /// Four named planes 100 mm apart, in plan and in a section: every name clear of the others and touching its own trace,
    /// so none can be read as its neighbour's.
    #[test]
    fn crowded_plane_names_stay_clear_and_by_their_own_traces() {
        let mut s = house();
        let id = |v: serde_json::Value| v["id"].as_u64().unwrap();
        let mut planes = Vec::new();
        for (k, name) in ["Center (Left/Right)", "Edge", "Near", "Inner Face"].iter().enumerate() {
            let x = 2000.0 + 100.0 * k as f64;
            planes
                .push(id(s.execute("reference_plane", &serde_json::json!({"name": name, "start": [x, -1000], "end": [x, 7000]})).unwrap()));
        }
        let level = s.model.levels()[0].0;
        let cut = id(s.execute("section", &serde_json::json!({"start": [-1000, 1500], "end": [9000, 1500]})).unwrap());
        for (what, d) in
            [("plan", plan(&s.model, level, 800, 600)), ("section", section(&s.model, cut, section_fit(&s.model, cut, 800, 600)))]
        {
            for (i, a) in planes.iter().enumerate() {
                assert!(named_by_its_own_trace(&d, *a), "{what}: plane {i}'s name by its own trace: {:?}", lettering_box(&d, *a));
                for b in &planes[i + 1..] {
                    assert!(apart(lettering_box(&d, *a), lettering_box(&d, *b)), "{what}: names {a} and {b} apart");
                }
            }
        }
    }

    /// F4: a section or an elevation draws each reference plane square to it as Revit's do: its trace, dashed in the reference
    /// planes' green, with its name; one it looks straight at (parallel to it) is not drawn.
    #[test]
    fn a_section_draws_the_reference_planes_square_to_it() {
        let mut s = house();
        let id = |v: serde_json::Value| v["id"].as_u64().unwrap();
        let across =
            id(s.execute("reference_plane", &serde_json::json!({"name": "Across", "start": [3000, -2000], "end": [3000, 8000]})).unwrap());
        let level = id(s
            .execute("reference_plane", &serde_json::json!({"name": "Sill", "start": [0, 0, 900], "end": [8000, 0, 900], "up": [0, 1, 0]}))
            .unwrap());
        let parallel =
            id(s.execute("reference_plane", &serde_json::json!({"name": "Along", "start": [0, 3000], "end": [8000, 3000]})).unwrap());
        let cut = id(s.execute("section", &serde_json::json!({"start": [-1000, 1500], "end": [9000, 1500]})).unwrap());
        let d = section(&s.model, cut, section_fit(&s.model, cut, 800, 600));
        let dashed_green = |p: Id| {
            d.prims
                .iter()
                .zip(&d.owners)
                .any(|(prim, o)| *o == Some(p) && matches!(prim, Prim::Line { dash: Some(_), color, .. } if *color == REFERENCE_PLANE))
        };
        assert!(dashed_green(across), "an upright plane across the section: its trace, upright");
        assert!(dashed_green(level), "a level plane: its trace, level, at its height");
        assert!(lettered_by(&d, across) > 0 && lettered_by(&d, level) > 0, "each named");
        assert_eq!(drawn_by(&d, parallel), 0, "a plane the section looks straight at has no trace in it");
        // The upright one's trace stands at its place along the line, 4000 from its start.
        let x = d.view.px(P2(4000.0, 0.0)).0;
        let upright = d.prims.iter().zip(&d.owners).any(|(prim, o)| {
            *o == Some(across)
                && matches!(prim, Prim::Line { pts, dash: Some(_), .. } if pts.len() == 2 && (pts[0].0 - x).abs() < 1.0 && (pts[1].0 - x).abs() < 1.0)
        });
        assert!(upright, "upright, 4000 along");
    }
}
>>>>>>> bim-par-upstream-moved-s1b
