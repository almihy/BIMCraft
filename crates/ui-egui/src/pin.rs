//! Pin and Unpin on the desktop, as Revit's: Pin (PN) and Unpin (UP) on the Modify panel, a pin on what is pinned and selected
//! (a click on it unpins), and a drag, Move, Rotate or Mirror of a pinned element that does nothing but say, in Revit's words,
//! "Can't move pinned element." The core keeps the pins and refuses the same for the commands the agent sends (`bimcraft_core`'s
//! `pin`); the window says it before it asks, as Revit does. Delete does what it can: the elements that are not pinned go, and
//! the status box warns, as Revit's warning (not an error), "Pinned objects were not deleted. To delete them, unpin them before
//! using delete."

use bimcraft_core::coordinates::Point;
use bimcraft_core::geom::P2;
use bimcraft_core::model::{Element, Id, Model};
use egui::{Align2, Rect, Ui, WidgetInfo, WidgetType, pos2, vec2};
use serde_json::json;

use crate::icons::Icon;
use crate::lang::{t, tf};
use crate::style::pal;
use crate::{BimApp, Status};

/// Where an element's pin sits in a plan: its middle, as a tag finds it, a grid's middle, a dimension's line.
fn pin_spot(m: &Model, id: Id) -> Option<P2> {
    match m.elements.get(id)? {
        Element::Grid(g) => Some((g.start + g.end) * 0.5),
        Element::Dimension(d) => Some(d.at),
        _ => m.anchor(id).or_else(|| {
            let lines = m.reference_lines(id);
            let (_, (a, b)) = lines.first().copied()?;
            Some((a + b) * 0.5)
        }),
    }
}

/// Whether `id` is the Project Base Point or the Survey Point, pinned: they are no elements, and their pins are kept with the
/// coordinates.
fn pinned_point(m: &Model, id: Id) -> bool {
    match Point::of(m, id) {
        Some(Point::Base) => m.coordinates.base_pinned,
        Some(Point::Survey) => m.coordinates.survey_pinned,
        Some(Point::Internal) | None => false,
    }
}

impl BimApp {
    /// What of the selection is pinned.
    pub(crate) fn pinned_selection(&self) -> Vec<Id> {
        self.session.model.pinned_among(&self.selection)
    }

    /// Whether the selection holds a pinned element, which is then not to be moved or turned: the status bar says so.
    pub(crate) fn refuse_pinned(&mut self) -> bool {
        let selection = self.selection.clone();
        self.refuse_pinned_ids(&selection)
    }

    /// Whether `ids` hold a pinned element, which is then not to be changed in place (a typed dimension, Align, a nudge, a drag
    /// on a sheet): the status bar says "Can't move pinned element."
    pub(crate) fn refuse_pinned_ids(&mut self, ids: &[Id]) -> bool {
        self.refuse_pinned_as(ids, false)
    }

    /// Whether the selection holds a pinned element, which is then not to be turned: "Can't rotate pinned element."
    pub(crate) fn refuse_pinned_turning(&mut self) -> bool {
        let selection = self.selection.clone();
        self.refuse_pinned_as(&selection, true)
    }

    /// `refuse_pinned_ids`, saying "rotate" for a turn.
    pub(crate) fn refuse_pinned_as(&mut self, ids: &[Id], turning: bool) -> bool {
        let m = &self.session.model;
        let pinned: Vec<Id> = ids.iter().copied().filter(|id| m.is_pinned(*id) || pinned_point(m, *id)).collect();
        if pinned.is_empty() {
            return false;
        }
        let revit = if turning { t("Can't rotate pinned element.") } else { t("Can't move pinned element.") };
        let text = match pinned.as_slice() {
            [one] => tf("{} Element {} is pinned: Unpin (UP) frees it", &[revit, &one.to_string()]),
            many => tf("{} {} of the selected elements are pinned: Unpin (UP) frees them", &[revit, &many.len().to_string()]),
        };
        self.status = Status { text, error: true };
        true
    }

    /// Delete (the key, the ribbon and the menus), as Revit's: what is not pinned is deleted, and a pinned element is not, with
    /// Revit's words for it.
    pub(crate) fn delete_selection(&mut self) {
        let pinned = self.pinned_selection();
        let free: Vec<Id> = self.selection.iter().copied().filter(|id| !pinned.contains(id)).collect();
        // What the delete itself warns of is kept, and the pinned ones' words come after it.
        self.warned.clear();
        if !free.is_empty() && !self.delete_elements(free) {
            return;
        }
        let mut warned = std::mem::take(&mut self.warned);
        if !pinned.is_empty() {
            // Only of what is still there: a pinned door that went with its deleted wall is the note's, not this.
            if pinned.iter().any(|id| self.session.model.elements.get(*id).is_some()) {
                warned.push(t("Pinned objects were not deleted. To delete them, unpin them before using delete.").to_string());
            }
            // As Revit leaves it: nothing selected, the pinned ones neither.
            self.selection.clear();
        }
        self.warn(warned);
    }

    /// Revit's warnings of what was just done (warning-severity failures, never errors): in the status box's corner under
    /// the warning sign until the next command works, in place of what it said before.
    pub(crate) fn warn(&mut self, warned: Vec<String>) {
        if !warned.is_empty() {
            self.status = Status::default();
            self.warned = warned;
        }
    }

    /// Pin (PN) or Unpin (UP) the selection.
    pub(crate) fn pin_selection(&mut self, pin: bool) {
        if self.selection.is_empty() {
            let text = if pin { t("select what to pin first") } else { t("select what to unpin first") };
            self.status = Status { text: text.into(), error: true };
            return;
        }
        self.run(if pin { "pin" } else { "unpin" }, json!({"ids": self.selection}));
    }

    /// A pin over each selected element that is pinned; a click on it unpins that element.
    pub(crate) fn pin_overlay(&mut self, ui: &mut Ui, m: &Model, v: &bimcraft_core::render::View, rect: Rect) {
        if self.selection.is_empty() || self.canvas.dragging() {
            return;
        }
        let p = ui.painter_at(rect);
        let mut unpin = Vec::new();
        for id in self.pinned_selection() {
            let Some(spot) = pin_spot(m, id) else { continue };
            let (x, y) = v.px(spot);
            let at = pos2(rect.min.x + x, rect.min.y + y) + vec2(14.0, -14.0);
            if self.pin_glyph(ui, &p, at, id) {
                unpin.push(id);
            }
        }
        if !unpin.is_empty() {
            self.run("unpin", json!({"ids": unpin}));
        }
    }

    /// The pin of pinned element `id` at `at`, in any view; whether it was clicked, which unpins the element.
    pub(crate) fn pin_glyph(&mut self, ui: &Ui, p: &egui::Painter, at: egui::Pos2, id: Id) -> bool {
        let r = Rect::from_center_size(at, vec2(20.0, 20.0));
        let response = self.control(ui, r, ui.id().with(("pin", id)));
        let name = tf("Unpin element {}", &[&id.to_string()]);
        response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, name.clone()));
        let ink = if response.hovered() { pal().hover } else { pal().accent };
        p.rect_filled(r, 3.0, pal().surface);
        crate::icons::paint(p, Icon::Pin, r.shrink(2.0), ink);
        if response.hovered() {
            crate::canvas::tag(p, r.right_bottom() + vec2(2.0, 4.0), Align2::LEFT_TOP, t("Pinned: click to unpin"));
        }
        response.clicked()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bimcraft_core::engine::Session;

    #[test]
    fn a_pinned_survey_or_base_point_is_not_moved() {
        for p in [Point::Base, Point::Survey] {
            let mut s = Session::new();
            let co = &mut s.model_mut().coordinates;
            (co.base_pinned, co.survey_pinned) = (true, true);
            let mut app = BimApp::new(s);
            let id = p.id(&app.session.model).unwrap();
            let before = app.session.model.coordinates.clone();
            app.selection = vec![id];
            assert!(app.refuse_pinned(), "dragged, or by the Move tool");
            app.status = Status::default();
            app.place_point(p, [1000.0, 2000.0, 300.0]);
            assert!(app.status.error && app.status.text.contains(&id.to_string()), "typed: {}", app.status.text);
            assert_eq!(p.at(&app.session.model.coordinates), p.at(&before));
            // Unpinned, it goes.
            app.run("unpin", json!({"ids": [id]}));
            app.place_point(p, [1000.0, 2000.0, 300.0]);
            assert_eq!(p.at(&app.session.model.coordinates), [1000.0, 2000.0, 300.0], "{}", app.status.text);
        }
    }
}
