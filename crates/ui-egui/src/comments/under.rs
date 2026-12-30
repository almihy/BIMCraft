//! What a comment's drawing is on: the elements at a line's ends, in and across a closed shape and along a pen line, as a
//! view shows them ([`Scene`]), the rooms by the core's own outlines, and on a sheet the views placed there.

use bimcraft_core::geom::{self, P2};
use bimcraft_core::graphics::Look;
use bimcraft_core::inquiry;
use bimcraft_core::model::{Element, Id, Model, paper};
use bimcraft_core::prim::DENSITY;
use bimcraft_core::rooms::Rooms;
use bimcraft_core::sheet;
use egui::{Pos2, Rect, vec2};

use super::pins::Scene;
use super::{Hand, Kind, MAX_ON, On, ViewKey};

/// An end this near a wall, in points, counts as on it.
const BY_WALL: f32 = 10.0;
/// The most points a pen line is looked under along, and the most across a closed shape's grid: with the search for its
/// plane, about 150 picks a stroke at the most.
const ALONG: usize = 120;
const ACROSS: usize = 11;

/// How a drawing is on an element, in the order a place lists them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum How {
    From,
    To,
    In,
    Touches,
}

/// A view as a drawing on it is looked under.
pub(super) struct Under<'a> {
    pub model: &'a Model,
    pub view: &'a ViewKey,
    pub scene: &'a dyn Scene,
    /// A plan's level, and the plan's key, whose graphics say which rooms it shows.
    pub level: Option<(Id, Id)>,
}

/// A room as the plan shows it: its boundary in the model.
struct Room {
    id: Id,
    ring: Vec<P2>,
}

impl Under<'_> {
    /// What the drawing `hand` made is on, `path` its outline on screen: a line's two ends, a box's four corners, a pen
    /// line's points, text's own.
    pub(super) fn on(&self, hand: Hand, path: &[Pos2]) -> Vec<On> {
        let mut found = if self.view.kind == Kind::Sheet { self.views_on(hand, path) } else { self.elements_on(hand, path) };
        // What is no thing a person would point at is left out, unless nothing else is there.
        if found.iter().any(|(_, id)| !is_mark(self.model, *id)) {
            found.retain(|(_, id)| !is_mark(self.model, *id));
        }
        found.sort_by_key(|(how, _)| *how);
        let mut seen = Vec::new();
        found.retain(|(_, id)| {
            let fresh = !seen.contains(id);
            seen.push(*id);
            fresh
        });
        found.into_iter().filter_map(|(how, id)| self.named(how, id)).take(MAX_ON).collect()
    }

    /// The element a point of the screen is on: a thing before a mark.
    pub(super) fn thing(&self, at: Pos2) -> Option<Id> {
        let all = self.scene.under_all(at);
        all.iter().copied().find(|id| !is_mark(self.model, *id)).or_else(|| all.first().copied())
    }

    fn named(&self, how: How, id: Id) -> Option<On> {
        let m = self.model;
        // On a sheet it is the view placed, which its own name says.
        let id = match m.elements.get(id) {
            Some(Element::Viewport(v)) => m.elements.id(v.view)?,
            _ => id,
        };
        // An element of a link is the linked file's: it has no GUID here.
        m.elements.guid(id)?;
        let n = inquiry::names(m, id)?;
        let name = if self.view.kind == Kind::Sheet { m.view_name(id).map_or(n.name, String::from) } else { n.name };
        let how = match how {
            How::From => "from",
            How::To => "to",
            How::In => "in",
            How::Touches => "touches",
        };
        Some(On { guid: Some(n.guid.to_string()), category: n.category, name, how: how.into() })
    }

    fn elements_on(&self, hand: Hand, path: &[Pos2]) -> Vec<(How, Id)> {
        let rooms = self.rooms();
        match (hand, path) {
            (Hand::Line | Hand::Arrow, [a, b]) => {
                let from = self.at_end(*a, &rooms).map(|id| (How::From, id));
                from.into_iter().chain(self.at_end(*b, &rooms).map(|id| (How::To, id))).collect()
            }
            (Hand::Pen, _) if !closes(path) => self.along(path, &rooms),
            (Hand::Text | Hand::Pin, _) => path.first().and_then(|p| self.at_end(*p, &rooms)).map(|id| (How::In, id)).into_iter().collect(),
            _ => self.within(path, &rooms),
        }
    }

    /// The element an end of a line is on: a thing under it, else a wall within [`BY_WALL`], else the room it is in, else
    /// what is under it at all.
    fn at_end(&self, at: Pos2, rooms: &[Room]) -> Option<Id> {
        let hit = self.thing(at);
        let is_broad = |id: Id| matches!(self.model.elements.get(id), Some(Element::Floor(_) | Element::Room(_)));
        if let Some(id) = hit.filter(|id| !is_broad(*id) && !is_mark(self.model, *id)) {
            return Some(id);
        }
        self.wall_by(at).or_else(|| self.room_at(at, rooms)).or(hit)
    }

    fn wall_by(&self, at: Pos2) -> Option<Id> {
        [BY_WALL / 2.0, BY_WALL].into_iter().find_map(|reach| {
            (0..8).find_map(|i| {
                let by = at + egui::Vec2::angled(i as f32 * std::f32::consts::FRAC_PI_4) * reach;
                self.scene.under_all(by).into_iter().find(|id| self.model.wall(*id).is_some())
            })
        })
    }

    /// The smallest room round a point of the screen.
    fn room_at(&self, at: Pos2, rooms: &[Room]) -> Option<Id> {
        let p = self.point(at);
        rooms
            .iter()
            .filter(|r| geom::contains(&r.ring, p))
            .min_by(|a, b| geom::area(&a.ring).abs().total_cmp(&geom::area(&b.ring).abs()))
            .map(|r| r.id)
    }

    /// A point of the screen in the view's own plane.
    fn point(&self, at: Pos2) -> P2 {
        let [x, y, _] = self.scene.draw_at(at);
        P2(x, y)
    }

    /// What an open pen line runs over, looked under at points along it.
    fn along(&self, path: &[Pos2], rooms: &[Room]) -> Vec<(How, Id)> {
        samples(path, ALONG)
            .into_iter()
            .filter_map(|p| self.thing(p).or_else(|| self.room_at(p, rooms)))
            .map(|id| (How::Touches, id))
            .collect()
    }

    /// What lies in a closed shape, and what it only crosses. A view with no drawing to box (3D) is looked under on a grid.
    fn within(&self, path: &[Pos2], rooms: &[Room]) -> Vec<(How, Id)> {
        let bounds = Rect::from_points(path);
        let Some(inside) = self.scene.in_box(bounds.min, bounds.max, false) else {
            let step = vec2(bounds.width(), bounds.height()) / ACROSS as f32;
            let outline: Vec<P2> = path.iter().map(|p| P2(p.x.into(), p.y.into())).collect();
            return (0..ACROSS * ACROSS)
                .map(|i| bounds.min + vec2((i % ACROSS) as f32 + 0.5, (i / ACROSS) as f32 + 0.5) * step)
                .filter(|p| geom::contains(&outline, P2(p.x.into(), p.y.into())))
                .filter_map(|p| self.thing(p))
                .map(|id| (How::In, id))
                .collect();
        };
        let crossed = self.scene.in_box(bounds.min, bounds.max, true).unwrap_or_default();
        // A room is in by how much of it the shape covers, not by what of its marks the box holds.
        let not_room = |id: &Id| !matches!(self.model.elements.get(*id), Some(Element::Room(_)));
        let mut found: Vec<(How, Id)> = inside.iter().copied().filter(not_room).map(|id| (How::In, id)).collect();
        found.extend(crossed.into_iter().filter(|id| not_room(id) && !inside.contains(id)).map(|id| (How::Touches, id)));
        let shape: Vec<P2> = path.iter().map(|p| self.point(*p)).collect();
        let middle = self.point(bounds.center());
        found.extend(rooms.iter().filter(|r| geom::contains(&r.ring, middle) || covered(&r.ring, &shape) >= 0.25).map(|r| (How::In, r.id)));
        found
    }

    /// The rooms of a plan's level that it shows and that are enclosed.
    fn rooms(&self) -> Vec<Room> {
        let Some((level, plan)) = self.level else { return Vec::new() };
        let m = self.model;
        let guid = m.elements.guid(level);
        let look = Look::of(m, plan);
        let rooms = Rooms::new(m);
        m.elements
            .iter()
            .filter_map(|(&id, e)| match e {
                Element::Room(r) if Some(r.level) == guid && look.shows(id) => {
                    let (ring, bounded) = rooms.outline(r);
                    bounded.then_some(Room { id, ring })
                }
                _ => None,
            })
            .collect()
    }

    /// The views placed on the sheet under a drawing: at a line's ends, under a closed shape's middle or reached by it, under
    /// a pen line or text.
    fn views_on(&self, hand: Hand, path: &[Pos2]) -> Vec<(How, Id)> {
        let m = self.model;
        let on_paper: Vec<P2> = path.iter().map(|p| self.point(*p)).collect();
        let shape = Rect::from_points(path);
        let middle = self.point(shape.center());
        let of_this = |vp: &bimcraft_core::model::Viewport| Some(vp.sheet) == self.view.guid;
        let mut found = Vec::new();
        for (&id, e) in &m.elements {
            let Element::Viewport(vp) = e else { continue };
            if !of_this(vp) {
                continue;
            }
            let Some((lo, hi)) = frame(m, id) else { continue };
            let holds = |p: P2| p.0 >= lo.0 && p.0 <= hi.0 && p.1 >= lo.1 && p.1 <= hi.1;
            match (hand, on_paper.as_slice()) {
                (Hand::Line | Hand::Arrow, [a, b]) => {
                    found.extend([(How::From, *a), (How::To, *b)].into_iter().filter(|(_, p)| holds(*p)).map(|(how, _)| (how, id)));
                }
                (Hand::Pen, points) if !closes(path) => {
                    if samples(path, ALONG).into_iter().any(|p| holds(self.point(p))) || points.iter().any(|p| holds(*p)) {
                        found.push((How::Touches, id));
                    }
                }
                (_, points) => {
                    let a = points.iter().fold(P2(f64::MAX, f64::MAX), |a, p| P2(a.0.min(p.0), a.1.min(p.1)));
                    let b = points.iter().fold(P2(f64::MIN, f64::MIN), |b, p| P2(b.0.max(p.0), b.1.max(p.1)));
                    if holds(middle) {
                        found.push((How::In, id));
                    } else if a.0 <= hi.0 && b.0 >= lo.0 && a.1 <= hi.1 && b.1 >= lo.1 {
                        found.push((How::Touches, id));
                    }
                }
            }
        }
        found
    }
}

/// Where viewport `id` stands on its sheet, in the paper's millimetres: its lower left and upper right.
fn frame(m: &Model, id: Id) -> Option<(P2, P2)> {
    let Some(Element::Viewport(vp)) = m.elements.get(id) else { return None };
    let height = paper(&m.sheet(vp.sheet)?.size)?.1;
    let (view, (x, y)) = sheet::frame(m, id)?;
    let mm = |px: f32| f64::from(px) / DENSITY;
    let (left, top) = (mm(x), height - mm(y));
    Some((P2(left, top - f64::from(view.height) / DENSITY), P2(left + f64::from(view.width) / DENSITY, top)))
}

/// Whether element `id` is a mark of a view or of the project's rather than a thing of the building: a level, a grid, a
/// section's or elevation's mark, a tag, a dimension and the like.
fn is_mark(m: &Model, id: Id) -> bool {
    matches!(
        m.elements.get(id),
        Some(
            Element::Level(_)
                | Element::Grid(_)
                | Element::RefPlane(_)
                | Element::Section(_)
                | Element::Elevation(_)
                | Element::View3D(_)
                | Element::PlanView(_)
                | Element::Dimension(_)
                | Element::Dimension3D(_)
                | Element::Tag(_)
                | Element::Text(_)
                | Element::DetailLine(_)
                | Element::Spot(_)
        )
    )
}

/// Whether a pen line closes on itself: its ends within 30% of its size.
fn closes(path: &[Pos2]) -> bool {
    let size = Rect::from_points(path).size().length();
    path.len() > 2 && path.first().zip(path.last()).is_some_and(|(a, b)| a.distance(*b) < 0.3 * size)
}

/// Up to `most` points along a line on screen, 8 points apart or as far as its length asks.
fn samples(path: &[Pos2], most: usize) -> Vec<Pos2> {
    let length: f32 = path.windows(2).map(|w| w[0].distance(w[1])).sum();
    let step = (length / (most - 1) as f32).max(8.0);
    let mut out: Vec<Pos2> = path.first().copied().into_iter().collect();
    let mut left = step;
    for w in path.windows(2) {
        let (from, to) = (w[0], w[1]);
        let long = from.distance(to);
        let mut walked = 0.0;
        while long - walked >= left && out.len() < most {
            walked += left;
            out.push(from + (to - from) * (walked / long));
            left = step;
        }
        left -= long - walked;
    }
    out
}

/// How much of a room a shape covers, from 0 to 1, by points spread over the room.
fn covered(room: &[P2], shape: &[P2]) -> f64 {
    const SIDE: usize = 24;
    let Some(&first) = room.first() else { return 0.0 };
    let (lo, hi) = room.iter().fold((first, first), |(lo, hi), p| (P2(lo.0.min(p.0), lo.1.min(p.1)), P2(hi.0.max(p.0), hi.1.max(p.1))));
    let (mut of, mut under) = (0u32, 0u32);
    for i in 0..SIDE * SIDE {
        let step = |k: usize| (k as f64 + 0.5) / SIDE as f64;
        let p = P2(lo.0 + (hi.0 - lo.0) * step(i % SIDE), lo.1 + (hi.1 - lo.1) * step(i / SIDE));
        if geom::contains(room, p) {
            of += 1;
            under += u32::from(geom::contains(shape, p));
        }
    }
    f64::from(under) / f64::from(of.max(1))
}
