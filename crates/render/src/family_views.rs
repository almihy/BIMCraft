//! A family's views (F4), as Revit's family editor has them: the Ref. Level floor and ceiling plans and the four elevations,
//! Front, Back, Left and Right. Each is the project's own drawing of a scratch model the family is placed in (`stage`): its
//! level is Ref. Level, each of the family's reference planes is a project reference plane there (named as it is, mapped back
//! to the family's plane by GUID; neither the project nor the family is touched), and the four elevations look at it from
//! outside, Front looking north (+y, the family's back), as Revit's do. The plan cuts the forms at its cut plane
//! ([`plan_cut`]); a project's plans never cut a component.

use std::collections::{BTreeMap, HashMap};

use crate::geom::{self, P2};
use crate::hosting::ReferencePlane;
use crate::ids::{Guid, Id};
use crate::model::{Element, Model, Section};
use crate::render::{self, Drawing, View};
use crate::view3d::{self, P3};
use bimcraft_model::family::constraints::Staging;
use bimcraft_model::family::{self, DimView, Family, Val};

/// The side of the family an elevation shows, as Revit names them: Front shows its front (-y), looking north (+y).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Side {
    Back,
    Front,
    Left,
    Right,
}

impl Side {
    /// In the order the Project Browser lists them.
    pub const ALL: [Side; 4] = [Side::Back, Side::Front, Side::Left, Side::Right];

    /// Its English name: the elevation's.
    pub fn name(self) -> &'static str {
        match self {
            Side::Back => "Back",
            Side::Front => "Front",
            Side::Left => "Left",
            Side::Right => "Right",
        }
    }

    /// The way it looks, in plan.
    pub fn looking(self) -> P2 {
        match self {
            Side::Front => P2(0.0, 1.0),
            Side::Back => P2(0.0, -1.0),
            Side::Left => P2(1.0, 0.0),
            Side::Right => P2(-1.0, 0.0),
        }
    }

    /// Its picture's right, in plan: along its line, start to end.
    pub fn right(self) -> P2 {
        let l = self.looking();
        P2(l.1, -l.0)
    }
}

/// One of a family's views besides {3D}.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Which {
    Plan,
    Ceiling,
    Elevation(Side),
}

impl Which {
    /// Every view besides {3D}, as the Project Browser lists them: the plans, then the elevations.
    pub const ALL: [Which; 6] = [
        Which::Plan,
        Which::Ceiling,
        Which::Elevation(Side::Back),
        Which::Elevation(Side::Front),
        Which::Elevation(Side::Left),
        Which::Elevation(Side::Right),
    ];

    /// The way it looks along, in the family's axes, either way: up and down for the plans, level for an elevation.
    pub fn eye(self) -> P3 {
        match self {
            Which::Plan | Which::Ceiling => [0.0, 0.0, 1.0],
            Which::Elevation(side) => {
                let l = side.looking();
                [l.0, l.1, 0.0]
            }
        }
    }

    /// Whether it shows a plane of `normal` flat, looking straight at it (either side): what can be sketched on in it.
    pub fn faces(self, normal: P3) -> bool {
        let e = self.eye();
        let n = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
        n > 0.0 && ((normal[0] * e[0] + normal[1] * e[1] + normal[2] * e[2]) / n).abs() > 1.0 - 1e-9
    }
}

/// The view a dimension is drawn in, as the family names it.
impl From<Which> for DimView {
    fn from(which: Which) -> DimView {
        match which {
            Which::Plan => DimView::Plan,
            Which::Ceiling => DimView::Ceiling,
            Which::Elevation(Side::Front) => DimView::Front,
            Which::Elevation(Side::Back) => DimView::Back,
            Which::Elevation(Side::Left) => DimView::Left,
            Which::Elevation(Side::Right) => DimView::Right,
        }
    }
}

impl From<DimView> for Which {
    fn from(view: DimView) -> Which {
        match view {
            DimView::Plan => Which::Plan,
            DimView::Ceiling => Which::Ceiling,
            DimView::Front => Which::Elevation(Side::Front),
            DimView::Back => Which::Elevation(Side::Back),
            DimView::Left => Which::Elevation(Side::Left),
            DimView::Right => Which::Elevation(Side::Right),
        }
    }
}

/// What marks a family's dimensions and pivots in its views ([`bimcraft_model::family::constraints`]).
impl Staging for Staged {
    fn seen_at(&self, view: DimView, p: P3) -> P2 {
        self.to_view(view.into(), p)
    }

    fn outline_of(&self, family: &Family, values: &BTreeMap<String, Val>, view: DimView, i: usize) -> Vec<P2> {
        outline(family, values, self, view.into(), i)
    }
}

/// The views that show a plane of `normal` flat (Go To View's list, before {3D}, which shows any): the two plans for a
/// level plane, Front and Back or Left and Right for an upright one square to them; none for another.
pub fn flat_views(normal: P3) -> Vec<Which> {
    Which::ALL.into_iter().filter(|w| w.faces(normal)).collect()
}

/// A scratch model a family is placed in, made ready for its views.
pub struct Staged {
    pub model: Model,
    /// Ref. Level.
    pub level: Id,
    elevations: Vec<(Side, Id, P2)>,
    /// Each reference plane of the scratch model, the family's plane it stands for, by GUID.
    pub planes: BTreeMap<Id, Guid>,
    /// What the views frame, in the family's axes: what it takes up, 300 mm beyond, and at least 1.5 m from its origin each
    /// way but down, as the modelling view frames it.
    pub room: (P3, P3),
    /// The family's reference lines, each from its start to its end: drawn over every view.
    lines: Vec<(P3, P3)>,
}

/// How far the elevations stand outside what they look at.
const OUTSIDE: f64 = 1000.0;

/// Which of `family`'s forms (by place) view `which` (none, {3D}) at `detail` leaves out by their Visibility Settings (F8),
/// sized by `values`: a plan by Plan/RCP (only when cut, where its cut plane at `cut` mm passes through it), an elevation by
/// Front/Back or Left/Right as it looks along the family's y or x, {3D} by the detail level alone. What a family's views draw
/// halftone, so a hidden form can still be seen and picked, as Revit's family views do.
pub fn hidden_in(
    family: &Family,
    values: &BTreeMap<String, Val>,
    which: Option<Which>,
    detail: crate::graphics::Detail,
    cut: f64,
) -> Vec<bool> {
    use bimcraft_model::family::visibility::{Visibility, class};
    let shapes = family.shapes(values);
    family
        .forms
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let Some(v): Option<Visibility> = f.visibility else { return false };
            let shown = match which {
                None => v.in_3d(detail),
                Some(Which::Plan | Which::Ceiling) => {
                    let through = shapes.iter().any(|s| s.index == i && s.min[2] < cut && cut < s.max[2]);
                    v.in_plan(detail, through)
                }
                Some(Which::Elevation(side)) => v.along(class(side.looking(), P2(1.0, 0.0)), detail, false),
            };
            !shown
        })
        .collect()
}

/// What `family` takes up sized by `values`, in its axes, its least and greatest corners: what any of its types draws (a form
/// the type hides is still drawn, halftone); a family that builds nothing, two metres round its origin.
pub fn extents(family: &Family, values: &BTreeMap<String, Val>) -> (P3, P3) {
    let mut every = family.clone();
    every.forms.iter_mut().for_each(|f| f.visible = None);
    let shapes = every.shapes(values);
    let lo: P3 = std::array::from_fn(|i| shapes.iter().map(|s| s.min[i]).fold(f64::INFINITY, f64::min));
    let hi: P3 = std::array::from_fn(|i| shapes.iter().map(|s| s.max[i]).fold(f64::NEG_INFINITY, f64::max));
    if lo.iter().chain(&hi).all(|v| v.is_finite()) { (lo, hi) } else { ([-1000.0; 3], [1000.0; 3]) }
}

/// Model `m`, the family placed in it (at the origin, unturned: a component, or a door or a window in its wall), staged for
/// its views: the first level renamed Ref. Level and the others taken away; each of `family`'s planes `shown` a reference
/// plane of the model, across `room`; the four elevations. What `family` takes up is worked out for `values`.
pub fn stage(mut m: Model, family: &Family, values: &BTreeMap<String, Val>, shown: &dyn Fn(Guid) -> bool) -> Staged {
    let levels: Vec<Id> = m.levels().iter().map(|(id, _)| *id).collect();
    let level = levels.first().copied().unwrap_or_else(|| m.insert(Element::Level(crate::model::Level::new("Ref. Level", 0.0))));
    // A door's or a window's wall stands as tall as it did, unconnected: the level its top was tied to goes.
    let gone: Vec<Guid> = levels.iter().skip(1).map(|id| m.guid(*id)).collect();
    let tied: Vec<(Id, f64)> = m
        .elements
        .iter()
        .filter_map(|(id, e)| match e {
            Element::Wall(w) if w.top_level.is_some_and(|t| gone.contains(&t)) => Some((*id, m.own_top(w) - m.own_base(w))),
            _ => None,
        })
        .collect();
    for (id, height) in tied {
        if let Some(Element::Wall(w)) = m.elements.get_mut(id) {
            (w.top_level, w.top_offset, w.height) = (None, 0.0, height);
        }
    }
    for id in levels.iter().skip(1) {
        m.elements.remove(*id);
    }
    if let Some(Element::Level(l)) = m.elements.get_mut(level) {
        l.name = "Ref. Level".into();
    }
    let (mut lo, mut hi) = extents(family, values);
    // The reference lines are in the room too, so the planes' traces and the level run past them.
    for p in family.lines.iter().flat_map(|l| [l.start, l.end]) {
        for i in 0..3 {
            (lo[i], hi[i]) = (lo[i].min(p[i]), hi[i].max(p[i]));
        }
    }
    let room: (P3, P3) = (
        std::array::from_fn(|i| if i == 2 { (lo[i] - 300.0).min(0.0) } else { (lo[i] - 300.0).min(-1500.0) }),
        std::array::from_fn(|i| (hi[i] + 300.0).max(1500.0)),
    );
    // Ref. Level runs across the room in every elevation, as the planes' traces do, and under the reference lines drawn
    // over the views, which aren't elements of the model and so wouldn't stretch it.
    if let Some(Element::Level(l)) = m.elements.get_mut(level) {
        l.extent = Some([P2(room.0[0], room.0[1]), P2(room.1[0], room.1[1])]);
    }
    let mut planes = BTreeMap::new();
    for p in family.planes.iter().filter(|p| !p.level && shown(p.guid)) {
        let f = p.frame();
        // The line it is drawn as, across the room: the room's corners taken onto its x.
        let along = |q: P3| view3d::dot(view3d::sub(q, f.origin), f.x);
        let corners = (0..8).map(|k| [[room.0, room.1][k & 1][0], [room.0, room.1][(k >> 1) & 1][1], [room.0, room.1][k >> 2][2]]);
        let (t0, t1) = corners.map(along).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), t| (a.min(t), b.max(t)));
        let at = |t: f64| view3d::add(f.origin, view3d::mul(f.x, t));
        let plane = ReferencePlane { name: p.name.clone(), start: at(t0), end: at(t1), up: f.y };
        planes.insert(m.insert(Element::RefPlane(plane)), p.guid);
    }
    let mut elevations = Vec::new();
    for side in Side::ALL {
        let (l, r) = (side.looking(), side.right());
        let corners = [P2(room.0[0], room.0[1]), P2(room.1[0], room.0[1]), P2(room.1[0], room.1[1]), P2(room.0[0], room.1[1])];
        let back = corners.iter().map(|c| c.dot(l)).fold(f64::INFINITY, f64::min) - OUTSIDE;
        let (a, b) = corners.iter().map(|c| c.dot(r)).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), t| (a.min(t), b.max(t)));
        let start = l * back + r * a;
        let end = l * back + r * b;
        let section = Section {
            name: side.name().into(),
            start,
            end,
            depth: None,
            crop: None,
            reference: None,
            mark: None,
            graphics: crate::graphics::Graphics::default(),
        };
        elevations.push((side, m.insert(Element::Elevation(section)), start));
    }
    let lines = family.lines.iter().map(|l| (l.start, l.end)).collect();
    Staged { model: m, level, elevations, planes, room, lines }
}

/// What one of a family's views draws, for a front end that paints it as vectors: its frame, its drawing (what picks), and
/// an elevation's hidden-line picture, which the drawing goes over.
pub struct Lines {
    pub view: View,
    pub drawing: Drawing,
    pub picture: Option<crate::view3d::Image>,
}

/// What one of a family's views shows: its frame, its drawing (what picks) and its pixels.
pub struct Shown {
    pub view: View,
    pub drawing: Drawing,
    pub rgba: Vec<u8>,
}

impl Staged {
    /// The elevation looking from `side`.
    pub fn elevation(&self, side: Side) -> Option<Id> {
        self.elevations.iter().find(|(s, ..)| *s == side).map(|(_, id, _)| *id)
    }

    /// The view element `which` is drawn from: the level, or an elevation.
    pub fn view_id(&self, which: Which) -> Option<Id> {
        match which {
            Which::Plan | Which::Ceiling => Some(self.level),
            Which::Elevation(side) => self.elevation(side),
        }
    }

    /// Where point `p` (the family's axes) is in view `which`: in plan its x and y; in an elevation how far along its picture
    /// from the picture's line's start, and its height.
    pub fn to_view(&self, which: Which, p: P3) -> P2 {
        match which {
            Which::Plan | Which::Ceiling => P2(p[0], p[1]),
            Which::Elevation(side) => {
                let start = self.elevations.iter().find(|(s, ..)| *s == side).map_or(P2(0.0, 0.0), |(.., st)| *st);
                P2((P2(p[0], p[1]) - start).dot(side.right()), p[2])
            }
        }
    }

    /// The point of the family a point `q` of view `which` stands for: on Ref. Level in plan, on the plane through the
    /// family's origin the elevation looks at in an elevation.
    pub fn from_view(&self, which: Which, q: P2) -> P3 {
        match which {
            Which::Plan | Which::Ceiling => [q.0, q.1, 0.0],
            Which::Elevation(side) => {
                let start = self.elevations.iter().find(|(s, ..)| *s == side).map_or(P2(0.0, 0.0), |(.., st)| *st);
                let r = side.right();
                let x = r * (start + r * q.0).dot(r);
                [x.0, x.1, q.1]
            }
        }
    }

    /// The direction in the family a move `dq` in view `which` stands for.
    pub fn vector(&self, which: Which, dq: P2) -> P3 {
        match which {
            Which::Plan | Which::Ceiling => [dq.0, dq.1, 0.0],
            Which::Elevation(side) => {
                let r = side.right();
                [r.0 * dq.0, r.1 * dq.0, dq.1]
            }
        }
    }

    /// The frame that shows the whole room in a `width` by `height` picture, `zoom` times as close, moved `pan` (mm of the
    /// view) from its middle.
    fn frame(&self, which: Which, width: u32, height: u32, zoom: f64, pan: P2) -> View {
        let corners: Vec<P2> = (0..8)
            .map(|k| {
                [[self.room.0, self.room.1][k & 1][0], [self.room.0, self.room.1][(k >> 1) & 1][1], [self.room.0, self.room.1][k >> 2][2]]
            })
            .map(|p| self.to_view(which, p))
            .collect();
        let lo = corners.iter().fold(P2(f64::INFINITY, f64::INFINITY), |a, c| P2(a.0.min(c.0), a.1.min(c.1)));
        let hi = corners.iter().fold(P2(f64::NEG_INFINITY, f64::NEG_INFINITY), |a, c| P2(a.0.max(c.0), a.1.max(c.1)));
        let (w, h) = (f64::from(width.max(16)), f64::from(height.max(16)));
        let fit = |lo: P2, hi: P2| 0.75 * (w / (hi.0 - lo.0).max(1.0)).min(h / (hi.1 - lo.1).max(1.0));
        // An elevation frames what it shows as the project's do (`render::section_extent`): its levels' lines run past the
        // room, with their names past their ends, which would be cut at the picture's edge.
        let (mut lo, mut hi) = (lo, hi);
        if let Which::Elevation(side) = which
            && let Some(id) = self.elevation(side)
        {
            let work = render::SectionWork::new(&self.model);
            if let Some([a, b]) = render::section_extent(&self.model, &work, id, fit(lo, hi), 1.0) {
                (lo, hi) = (P2(lo.0.min(a.0), lo.1.min(a.1)), P2(hi.0.max(b.0), hi.1.max(b.1)));
            }
        }
        let scale = fit(lo, hi) * zoom.clamp(0.05, 50.0);
        View {
            angle: 0.0,
            scale,
            cx: (lo.0 + hi.0) / 2.0 + pan.0,
            cy: (lo.1 + hi.1) / 2.0 + pan.1,
            width: width.max(16),
            height: height.max(16),
        }
    }

    /// View `which`, `width` by `height` pixels, `zoom` times as close as fitted, moved `pan` mm. Its scale is the one at
    /// which, fitted, its annotation and pens are their size on paper, so the names read as a sheet's would, and grow
    /// and shrink as it is zoomed, as a project's views' do.
    pub fn draw_lines(&mut self, which: Which, width: u32, height: u32, zoom: f64, pan: P2) -> Result<Lines, String> {
        let fitted = self.frame(which, width, height, 1.0, P2(0.0, 0.0));
        let n = (crate::prim::DENSITY / fitted.scale).clamp(1.0, 1e5);
        if let Some(g) = self.view_id(which).and_then(|id| self.model.elements.get_mut(id)).and_then(crate::graphics::graphics_mut) {
            g.scale = Some(n);
        }
        let m = &self.model;
        let view = self.frame(which, width, height, zoom, pan);
        // The reference lines, as the view sees them: seen from above in plan (and from below in the ceiling plan), across
        // an elevation where their plane is square to it, foreshortened where it isn't.
        let lines: Vec<(P2, P2)> = self.lines.iter().map(|(a, b)| (self.to_view(which, *a), self.to_view(which, *b))).collect();
        let (mut drawing, picture) = match which {
            Which::Plan => (render::family_plan(m, self.level, view), None),
            Which::Ceiling => (render::draw_ceiling(m, self.level, view), None),
            Which::Elevation(side) => {
                let id = self.elevation(side).ok_or("the family has no such elevation")?;
                let picture = render::section_picture(m, id, view, &[]).ok_or("the elevation can't be drawn")?;
                (render::section_over(m, id, view, &picture), Some(picture))
            }
        };
        render::reference_lines(&mut drawing, &lines);
        Ok(Lines { view, drawing, picture })
    }

    /// View `which` as [`draw_lines`](Self::draw_lines) draws it, rasterized: its drawing over its picture, on paper.
    pub fn draw(&mut self, which: Which, width: u32, height: u32, zoom: f64, pan: P2) -> Result<Shown, String> {
        let Lines { view, drawing, picture } = self.draw_lines(which, width, height, zoom, pan)?;
        let rgba = render::rgba(&drawing, picture.as_ref())?;
        Ok(Shown { view, drawing, rgba })
    }

    /// The family's reference line drawn nearest point `q` of view `which` (mm), within `reach` mm of it: its place in the
    /// family's `lines`. A line seen end on is a point there, and is picked as one.
    pub fn line_at(&self, which: Which, q: P2, reach: f64) -> Option<usize> {
        self.lines
            .iter()
            .enumerate()
            .map(|(i, (a, b))| (i, geom::dist_to_segment(q, self.to_view(which, *a), self.to_view(which, *b))))
            .filter(|(_, d)| d.is_finite() && *d <= reach)
            .min_by(|x, y| x.1.total_cmp(&y.1))
            .map(|(i, _)| i)
    }

    /// The family's plane a reference plane of the scratch model drawn by `owner` stands for: Ref. Level for the level an
    /// elevation draws it as, so it is picked as the planes are (a dimension to the sill, Align, a work plane).
    pub fn plane_of(&self, owner: Id) -> Option<Guid> {
        if owner == self.level {
            return Some(family::REF_LEVEL);
        }
        self.planes.get(&owner).copied()
    }
}

/// The ends and `up` of a reference plane drawn by two clicks `a` and `b` in view `which`: in plan upright (`up` the
/// vertical); in an elevation `up` the way it looks, so its normal lies in the elevation's plane. None for two clicks at
/// one place.
pub fn new_plane(st: &Staged, which: Which, a: P2, b: P2) -> Option<(P3, P3, P3)> {
    if a.dist(b) < 1.0 {
        return None;
    }
    let up = match which {
        Which::Plan | Which::Ceiling => [0.0, 0.0, 1.0],
        Which::Elevation(side) => {
            let l = side.looking();
            [l.0, l.1, 0.0]
        }
    };
    Some((st.from_view(which, a), st.from_view(which, b), up))
}

/// Where the level plane at height `z` cuts closed mesh `tris`, as rings in plan (mm): the same slicing a section's cut is.
pub fn plan_cut(tris: &[[P3; 3]], z: f64) -> Vec<Vec<P2>> {
    crate::solids::level_slice(tris, z)
}

/// The solid form of `family` drawn at point `at` of view `which` (sized by `values`), its place in `forms`: the one nearest
/// the eye there, in plan the highest. None where none is.
pub fn form_at(family: &Family, values: &BTreeMap<String, Val>, st: &Staged, which: Which, at: P2) -> Option<usize> {
    let mut read = HashMap::new();
    let mut best: Option<(f64, usize)> = None;
    for i in 0..family.forms.len() {
        if family.forms[i].void {
            continue;
        }
        let Some(piece) = family.solid(i, values, &mut read).ok().flatten() else { continue };
        for t in &piece.tris {
            let q = t.map(|p| st.to_view(which, p));
            if !inside(&q, at) {
                continue;
            }
            let near = match which {
                Which::Plan => t.iter().map(|p| p[2]).fold(f64::NEG_INFINITY, f64::max),
                Which::Ceiling => -t.iter().map(|p| p[2]).fold(f64::INFINITY, f64::min),
                Which::Elevation(side) => -t.iter().map(|p| P2(p[0], p[1]).dot(side.looking())).fold(f64::INFINITY, f64::min),
            };
            if best.is_none_or(|(b, _)| near > b) {
                best = Some((near, i));
            }
        }
    }
    best.map(|(_, i)| i)
}

/// [`form_at`], or, where none is there, the solid form whose outline passes within `reach` of the point: an edge clicked a pixel
/// off is the edge.
pub fn form_near(family: &Family, values: &BTreeMap<String, Val>, st: &Staged, which: Which, at: P2, reach: f64) -> Option<usize> {
    if let Some(i) = form_at(family, values, st, which, at) {
        return Some(i);
    }
    let mut read = HashMap::new();
    let mut best: Option<(f64, usize)> = None;
    for (i, _) in family.forms.iter().enumerate().filter(|(_, x)| !x.void) {
        let Some(piece) = family.solid(i, values, &mut read).ok().flatten() else { continue };
        for t in &piece.tris {
            let q = t.map(|p| st.to_view(which, p));
            for k in 0..3 {
                let d = crate::geom::dist_to_segment(at, q[k], q[(k + 1) % 3]);
                if d <= reach && best.is_none_or(|(b, _)| d < b) {
                    best = Some((d, i));
                }
            }
        }
    }
    best.map(|(_, i)| i)
}

/// The nested instance of `family` drawn at point `at` of view `which` (sized by `values`), its place in `nested_instances`:
/// the one nearest the eye there, as [`form_at`] finds a form. None where none is.
pub fn nested_at(family: &Family, values: &BTreeMap<String, Val>, st: &Staged, which: Which, at: P2) -> Option<usize> {
    let mut best: Option<(f64, usize)> = None;
    for i in 0..family.nested_instances.len() {
        for t in family.instance_pieces(i, values).iter().flat_map(|p| p.tris.iter()) {
            let q = t.map(|p| st.to_view(which, p));
            if !inside(&q, at) {
                continue;
            }
            let near = match which {
                Which::Plan => t.iter().map(|p| p[2]).fold(f64::NEG_INFINITY, f64::max),
                Which::Ceiling => -t.iter().map(|p| p[2]).fold(f64::INFINITY, f64::min),
                Which::Elevation(side) => -t.iter().map(|p| P2(p[0], p[1]).dot(side.looking())).fold(f64::INFINITY, f64::min),
            };
            if best.is_none_or(|(b, _)| near > b) {
                best = Some((near, i));
            }
        }
    }
    best.map(|(_, i)| i)
}

/// The outline nested instance `i` of `family` is seen with in view `which`: the hull of its pieces' corners there.
pub fn nested_outline(family: &Family, values: &BTreeMap<String, Val>, st: &Staged, which: Which, i: usize) -> Vec<P2> {
    let corners = family.instance_pieces(i, values).iter().flat_map(|p| p.tris.iter().flatten().map(|q| st.to_view(which, *q))).collect();
    crate::geom::hull(corners)
}

/// The solid form of `family` (sized by `values`) shown at pixel `px` of a picture taken through `cam`, the family at the
/// origin as {3D} shows it: the one nearest the eye there.
pub fn form_at_3d(family: &Family, values: &BTreeMap<String, Val>, cam: &view3d::Camera, px: (f64, f64)) -> Option<usize> {
    let mut read = HashMap::new();
    let mut best: Option<(f64, usize)> = None;
    for i in 0..family.forms.len() {
        if family.forms[i].void {
            continue;
        }
        let Some(piece) = family.solid(i, values, &mut read).ok().flatten() else { continue };
        for t in &piece.tris {
            let q = t.map(|p| cam.project(p));
            if q.iter().any(|(x, y, z)| !(x.is_finite() && y.is_finite() && z.is_finite())) {
                continue;
            }
            if !inside(&q.map(|(x, y, _)| P2(x, y)), P2(px.0, px.1)) {
                continue;
            }
            let near = q.iter().map(|(_, _, z)| *z).fold(f64::NEG_INFINITY, f64::max);
            if best.is_none_or(|(b, _)| near > b) {
                best = Some((near, i));
            }
        }
    }
    best.map(|(_, i)| i)
}

/// What of a family its {3D} shows at a pixel, by its place: a form (solid or void) or a nested instance.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Part {
    Form(usize),
    Nested(usize),
}

/// The solid form or the nested instance of `family` (sized by `values`) seen at pixel `px` of a picture taken through
/// `cam`, the family at the origin as {3D} shows it: the one whose surface there is nearest the eye. A void, never seen, is
/// not; nor is a form or an instance its `visible` leaves out.
pub fn part_at_3d(family: &Family, values: &BTreeMap<String, Val>, cam: &view3d::Camera, px: (f64, f64)) -> Option<Part> {
    let flexed = family.flexed(values).ok()?;
    let mut read = HashMap::new();
    let mut best: Option<(f64, Part)> = None;
    let mut seen = |tris: &[[P3; 3]], part: Part| {
        for t in tris {
            if let Some(z) = depth_at(t.map(|p| cam.project(p)), px)
                && best.is_none_or(|(b, _)| z > b)
            {
                best = Some((z, part));
            }
        }
    };
    for i in 0..flexed.forms.len() {
        if flexed.forms[i].void {
            continue;
        }
        if let Some(piece) = flexed.solid(i, values, &mut read).ok().flatten() {
            seen(&piece.tris, Part::Form(i));
        }
    }
    for i in 0..family.nested_instances.len() {
        for piece in family.instance_pieces(i, values) {
            seen(&piece.tris, Part::Nested(i));
        }
    }
    best.map(|(_, part)| part)
}

/// How near the eye triangle `q` (its corners projected: pixel and nearness) is at pixel `p`, where it covers it.
fn depth_at(q: [(f64, f64, f64); 3], p: (f64, f64)) -> Option<f64> {
    if q.iter().any(|(x, y, z)| !(x.is_finite() && y.is_finite() && z.is_finite())) {
        return None;
    }
    let [a, b, c] = q;
    let area = (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
    if area.abs() < 1e-9 {
        return None;
    }
    let wb = ((p.0 - a.0) * (c.1 - a.1) - (p.1 - a.1) * (c.0 - a.0)) / area;
    let wc = ((b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0)) / area;
    let wa = 1.0 - wb - wc;
    let e = -1e-9;
    (wa >= e && wb >= e && wc >= e).then_some(a.2 * wa + b.2 * wb + c.2 * wc)
}

/// The outline form `i` of `family` is seen with in view `which`: the hull of its solid's corners there. Empty for a form
/// that builds nothing.
pub fn outline(family: &Family, values: &BTreeMap<String, Val>, st: &Staged, which: Which, i: usize) -> Vec<P2> {
    if i >= family.forms.len() {
        return Vec::new();
    }
    let Some(piece) = family.solid(i, values, &mut HashMap::new()).ok().flatten() else { return Vec::new() };
    crate::geom::hull(piece.tris.iter().flatten().map(|p| st.to_view(which, *p)).collect())
}

/// Whether `p` is inside triangle `t` (either way round), its edges counting.
fn inside(t: &[P2; 3], p: P2) -> bool {
    let side = |a: P2, b: P2| (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0);
    let s = [side(t[0], t[1]), side(t[1], t[2]), side(t[2], t[0])];
    let area = (t[1].0 - t[0].0) * (t[2].1 - t[0].1) - (t[1].1 - t[0].1) * (t[2].0 - t[0].0);
    area.abs() > 1e-9 && (s.iter().all(|x| *x >= -1e-9) || s.iter().all(|x| *x <= 1e-9))
}
