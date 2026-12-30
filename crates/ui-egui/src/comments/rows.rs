//! A schedule's comments, which are on its rows: a column at the start of the table for their pins, the light on a row, and
//! with a comment tool in hand the click that puts the next one on a row's element.

use std::collections::{BTreeMap, HashMap};

use serde_json::json;

use bimcraft_core::ids::Guid;
use bimcraft_core::model::Id;
use egui::{CursorIcon, Rangef, Rect, Sense, Ui, pos2, vec2};

use super::pins::{self, RADIUS};
use super::{Hand, Place, PlaceView, ROW_LIGHT, ViewKey, under};
use crate::lang::t;
use crate::style::pal;
use crate::{BimApp, Status};

/// What a pin takes of the column's width, with its state's mark, and of a row's height.
const WIDE: f32 = 32.0;
const HIGH: f32 = RADIUS * 2.0 + 4.0;
/// The most pins of a row that stand side by side. More overlap in the room of these, each leaving at least [`LEAST`] of
/// itself to be clicked.
const SIDE_BY_SIDE: usize = 4;
const LEAST: f32 = 4.0;
/// How long a row is lit for a comment being shown, in seconds.
const MOMENT: f64 = 1.5;

/// How far apart the pins of a row with `pins` of them stand.
fn step(pins: usize) -> f32 {
    if pins <= SIDE_BY_SIDE { WIDE } else { ((SIDE_BY_SIDE - 1) as f32 * WIDE / (pins - 1) as f32).max(LEAST) }
}

/// The comments on the schedule being drawn.
pub(crate) struct RowComments {
    view: ViewKey,
    /// The comments of each row that has some, as places in the list.
    on: BTreeMap<usize, Vec<usize>>,
    /// Where each line of the table begins, and the row it is: the heading, then the rows in turn, then the totals.
    lines: Vec<(f32, Option<usize>)>,
    /// The column's width.
    width: f32,
}

impl RowComments {
    /// The column's cell of a line of the table, which is row `row`'s; each line begins with it.
    pub(crate) fn line(&mut self, ui: &mut Ui, row: Option<usize>) {
        self.lines.push((ui.cursor().top(), row));
        let pinned = row.is_some_and(|r| self.on.contains_key(&r));
        ui.allocate_space(vec2(self.width, if pinned { HIGH } else { 0.0 }));
    }
}

impl BimApp {
    /// The comments of the schedule on screen, whose rows list `ids` in turn. None when it has none and no tool is in hand:
    /// the table is then drawn with no column for them.
    pub(crate) fn row_comments<'a>(&self, ids: impl Iterator<Item = &'a [Id]>) -> Option<RowComments> {
        let view = self.view_key()?;
        let list = &self.comments.list;
        let mine: Vec<usize> = (0..list.len()).filter(|&i| list.get(i).is_some_and(|c| c.place.view.is(&view))).collect();
        if !self.commenting() && mine.is_empty() {
            return None;
        }
        let mut on: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        if !mine.is_empty() {
            // The first row that lists each element.
            let mut row_of = HashMap::new();
            for (row, ids) in ids.enumerate() {
                for id in ids {
                    row_of.entry(*id).or_insert(row);
                }
            }
            let m = &self.session.model;
            for i in mine {
                let guid = list.get(i).and_then(|c| c.place.guid.as_deref());
                let id = guid.and_then(Guid::parse).and_then(|g| m.elements.id(g));
                if let Some(&row) = id.and_then(|id| row_of.get(&id)) {
                    on.entry(row).or_default().push(i);
                }
            }
        }
        let span = |pins: usize| WIDE + pins.saturating_sub(1) as f32 * step(pins);
        let width = on.values().map(|pins| span(pins.len())).fold(WIDE, f32::max);
        Some(RowComments { view, on, lines: Vec::new(), width })
    }

    /// Over the table once it is laid out in `table`, its row `n` listing `ids_of(n)`: with a tool in hand its rows take the
    /// clicks, and then the light and the pins.
    pub(crate) fn comments_on_rows<'a>(
        &mut self,
        ui: &mut Ui,
        comments: RowComments,
        table: Rect,
        ids_of: impl Fn(usize) -> Option<&'a [Id]>,
    ) {
        let RowComments { view, on, lines, .. } = comments;
        // Each line reaches half way to its neighbours.
        let half = ui.spacing().item_spacing.y / 2.0;
        let ends = lines.iter().skip(1).map(|(top, _)| top - half).chain([table.bottom() + half]);
        let lines: Vec<(Rangef, Option<usize>)> =
            lines.iter().zip(ends).map(|(&(top, row), end)| (Rangef::new(top - half, end), row)).collect();
        let band = |y: Rangef| Rect::from_x_y_ranges(table.x_range(), y);
        // The heading is the first line.
        let of_row = |r: usize| lines.get(r + 1).map(|(y, _)| band(*y));
        let light = |ui: &Ui, row: Rect| ui.painter().rect_filled(row, 0.0, pal().accent.gamma_multiply(ROW_LIGHT));
        // A pass that is to be drawn again, as a new table's first is, leaves the comment being shown to the next.
        let show = if self.passive || ui.ctx().will_discard() { None } else { self.comments.show.take() };
        let now = ui.input(|i| i.time);
        let shown = show.filter(|c| c.place.view.is(&view));
        let scroll = shown.is_some();
        if let Some(shown) = shown {
            self.comments.lit = Some((shown.id, now + MOMENT));
        }
        // Being photographed, no row is lit and its comment's pin is the only one.
        let pictured = self.pictured().map(String::from);
        if let Some((id, until)) = &self.comments.lit
            && now < *until
        {
            let holds = |pins: &[usize]| pins.iter().any(|&i| self.comments.list.get(i).is_some_and(|c| c.id == *id));
            if let Some(row) = on.iter().find(|(_, pins)| holds(pins)).and_then(|(&r, _)| of_row(r)) {
                if scroll {
                    // Its start, where its pin is.
                    ui.scroll_to_rect(Rect::from_min_size(row.min, vec2(WIDE, row.height())), Some(egui::Align::Center));
                }
                if pictured.is_none() {
                    light(ui, row);
                }
                ui.ctx().request_repaint_after(web_time::Duration::from_secs_f64(*until - now));
            }
        }
        if let Some(hand) = self.comments.tool.filter(|_| !self.passive) {
            // Over the cells, so that nothing in them is picked, opened, dragged or written in.
            let whole = Rect::from_x_y_ranges(table.x_range(), Rangef::new(table.top() - half, table.bottom() + half));
            let response = ui.interact(whole, ui.id().with("comment rows"), Sense::click_and_drag());
            // The one element of the row a point is in, as a comment names it.
            let one = |at: egui::Pos2| {
                let (y, row) = lines.iter().find(|(y, _)| y.contains(at.y))?;
                let [id] = ids_of((*row)?)? else { return None };
                Some((band(*y), under::one(&self.session.model, view.kind, *id)?))
            };
            if let Some(at) = response.hover_pos() {
                ui.ctx().set_cursor_icon(if hand == Hand::Text { CursorIcon::Text } else { CursorIcon::Crosshair });
                if let Some((row, _)) = one(at).filter(|_| pictured.is_none()) {
                    light(ui, row);
                }
            }
            if let Some(at) = response.clicked().then(|| response.interact_pointer_pos()).flatten() {
                match one(at) {
                    Some((row, on)) => {
                        let row = row.intersect(ui.clip_rect());
                        let zoom = ui.ctx().zoom_factor();
                        let screen = [row.left(), row.top(), row.width(), row.height()].map(|v| v * zoom);
                        let guid = on.guid.clone();
                        let view = PlaceView::of(&view);
                        let place = Place { view, at: [0.0; 3], guid, on: vec![on], camera: None, items: Vec::new() };
                        self.comments.asks.push(json!({"placed": place, "screen": screen}));
                    }
                    None => self.status = Status { text: t("Choose a row of one element").into(), error: false },
                }
            }
        }
        let painter = ui.painter().clone();
        let mut opened = Vec::new();
        let mut marked = None;
        for (&r, pins) in &on {
            let Some(row) = of_row(r) else { continue };
            let chosen = |i: usize| {
                pictured.is_none() && self.comments.list.get(i).is_some_and(|c| self.comments.chosen.as_deref() == Some(c.id.as_str()))
            };
            // The one open is drawn last, over the others. Those after it are drawn from the far end, so that each of them
            // leaves its right side free and each before it its left.
            let mut order: Vec<usize> = (0..pins.len()).collect();
            let open = pins.iter().position(|&i| chosen(i));
            if let Some(open) = open {
                order = (0..open).chain((open + 1..pins.len()).rev()).chain([open]).collect();
            }
            for n in order {
                let Some(comment) = pins.get(n).and_then(|&i| self.comments.list.get(i)) else { continue };
                let middle = pos2(table.left() + n as f32 * step(pins.len()) + RADIUS + 4.0, row.center().y);
                if pictured.as_ref().is_some_and(|id| *id != comment.id) {
                    continue;
                }
                // What of its row is in sight.
                let seen = row.intersect(ui.clip_rect());
                if pictured.is_some() && seen.is_positive() {
                    marked = Some(seen);
                }
                let Some(number) = comment.number else {
                    pins::dot(&painter, middle, comment);
                    continue;
                };
                let hit = Rect::from_center_size(middle, vec2(RADIUS, RADIUS) * 2.0).intersect(ui.clip_rect());
                if pins::pin(ui, &painter, comment, number, middle, None, hit, open == Some(n)) && !self.passive {
                    opened.push(json!({"open": comment.id}));
                }
            }
        }
        self.comments.asks.append(&mut opened);
        if let Some(row) = marked {
            self.frame_picture(ui.ctx(), ui.clip_rect(), row);
        }
    }
}
