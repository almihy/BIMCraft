//! A schedule's comments, which are on its rows: a column at the start of the table for their pins, the light on a row, and
//! with a comment tool in hand the click that puts the next one on a row's element.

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
/// How long a row is lit for a comment being shown, in seconds.
const MOMENT: f64 = 1.5;

/// The comments on the schedule being drawn.
pub(crate) struct RowComments {
    view: ViewKey,
    /// Each row's elements, and its comments as places in the list.
    rows: Vec<(Vec<Id>, Vec<usize>)>,
    /// Where each line of the table begins, and the row it is; none for the heading and the totals.
    lines: Vec<(f32, Option<usize>)>,
    /// The column's width.
    width: f32,
    /// The row of a comment being shown, to be scrolled to.
    scroll: Option<usize>,
}

impl RowComments {
    /// The column's cell of a line of the table, which is row `row`'s; each line begins with it.
    pub(crate) fn line(&mut self, ui: &mut Ui, row: Option<usize>) {
        self.lines.push((ui.cursor().top(), row));
        let pinned = row.and_then(|r| self.rows.get(r)).is_some_and(|(_, on)| !on.is_empty());
        ui.allocate_space(vec2(self.width, if pinned { HIGH } else { 0.0 }));
    }
}

impl BimApp {
    /// The comments of the schedule on screen, whose rows list `ids`. None when it has none and no tool is in hand: the
    /// table is then drawn with no column for them.
    pub(crate) fn row_comments(&mut self, ui: &Ui, ids: &[Vec<Id>]) -> Option<RowComments> {
        // A pass that is to be drawn again leaves the comment being shown to the next.
        let show = if self.passive || ui.ctx().will_discard() { None } else { self.comments.show.take() };
        let view = self.view_key()?;
        let mine = |c: &super::Comment| c.place.view.is(&view);
        if !self.commenting() && !self.comments.list.iter().any(mine) {
            return None;
        }
        let m = &self.session.model;
        let row_of = |place: &Place| {
            let id = m.elements.id(Guid::parse(place.guid.as_deref()?)?)?;
            ids.iter().position(|row| row.contains(&id))
        };
        let mut rows: Vec<(Vec<Id>, Vec<usize>)> = ids.iter().map(|ids| (ids.clone(), Vec::new())).collect();
        for (i, c) in self.comments.list.iter().enumerate().filter(|(_, c)| mine(c)) {
            if let Some((_, on)) = row_of(&c.place).and_then(|r| rows.get_mut(r)) {
                on.push(i);
            }
        }
        let mut scroll = None;
        if let Some(shown) = show.filter(|c| mine(c)) {
            scroll = row_of(&shown.place);
            self.comments.lit = Some((shown.id, ui.input(|i| i.time) + MOMENT));
        }
        let most = rows.iter().map(|(_, on)| on.len()).max().unwrap_or(0).max(1);
        Some(RowComments { view, rows, lines: Vec::new(), width: most as f32 * WIDE, scroll })
    }

    /// Over the table once it is laid out in `table`: with a tool in hand its rows take the clicks, and then the light and
    /// the pins.
    pub(crate) fn comments_on_rows(&mut self, ui: &mut Ui, comments: RowComments, table: Rect) {
        let RowComments { view, rows, lines, scroll, .. } = comments;
        // Each line reaches half way to its neighbours.
        let half = ui.spacing().item_spacing.y / 2.0;
        let ends = lines.iter().skip(1).map(|(top, _)| top - half).chain([table.bottom() + half]);
        let lines: Vec<(Rangef, Option<usize>)> =
            lines.iter().zip(ends).map(|(&(top, row), end)| (Rangef::new(top - half, end), row)).collect();
        let band = |y: Rangef| Rect::from_x_y_ranges(table.x_range(), y);
        let of_row = |r: usize| lines.iter().find(|(_, row)| *row == Some(r)).map(|(y, _)| band(*y));
        let light = |ui: &Ui, row: Rect| ui.painter().rect_filled(row, 0.0, pal().accent.gamma_multiply(ROW_LIGHT));
        if let Some(row) = scroll.and_then(of_row) {
            // Its start, where its pin is.
            ui.scroll_to_rect(Rect::from_min_size(row.min, vec2(WIDE, row.height())), Some(egui::Align::Center));
        }
        let now = ui.input(|i| i.time);
        if let Some((id, until)) = &self.comments.lit
            && now < *until
        {
            let holds = |on: &[usize]| on.iter().any(|&i| self.comments.list.get(i).is_some_and(|c| c.id == *id));
            if let Some(row) = rows.iter().position(|(_, on)| holds(on)).and_then(of_row) {
                light(ui, row);
                ui.ctx().request_repaint_after(web_time::Duration::from_secs_f64(*until - now));
            }
        }
        if let Some(hand) = self.comments.tool.filter(|_| !self.passive) {
            // Over the cells, so that nothing in them is picked, opened or written in.
            let whole = Rect::from_x_y_ranges(table.x_range(), Rangef::new(table.top() - half, table.bottom() + half));
            let response = ui.interact(whole, ui.id().with("comment rows"), Sense::click());
            let line = |at: egui::Pos2| lines.iter().find(|(y, _)| y.contains(at.y));
            // The one element of the row a point is in, as a comment names it.
            let one = |at: egui::Pos2| {
                let (y, row) = line(at)?;
                let [id] = rows.get((*row)?)?.0[..] else { return None };
                Some((band(*y), under::one(&self.session.model, view.kind, id)?))
            };
            if let Some(at) = response.hover_pos() {
                ui.ctx().set_cursor_icon(if hand == Hand::Text { CursorIcon::Text } else { CursorIcon::Crosshair });
                if let Some((row, _)) = one(at) {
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
        for (r, (_, on)) in rows.iter().enumerate() {
            let Some(row) = of_row(r) else { continue };
            for (n, comment) in on.iter().filter_map(|&i| self.comments.list.get(i)).enumerate() {
                let middle = pos2(table.left() + n as f32 * WIDE + RADIUS + 4.0, row.center().y);
                let Some(number) = comment.number else {
                    pins::dot(&painter, middle, comment);
                    continue;
                };
                let hit = Rect::from_center_size(middle, vec2(RADIUS, RADIUS) * 2.0).intersect(ui.clip_rect());
                let chosen = self.comments.chosen.as_deref() == Some(comment.id.as_str());
                if pins::pin(ui, &painter, comment, number, middle, None, hit, chosen) && !self.passive {
                    opened.push(json!({"open": comment.id}));
                }
            }
        }
        self.comments.asks.append(&mut opened);
    }
}
