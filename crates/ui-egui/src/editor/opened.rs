//! What a family document was opened from, and which of its types have been changed since. A type that didn't match Revit's result
//! is drawn as Revit made it until it is changed ([`Family::draws_snapshot`]); changed here, it is marked `edited` in the family the
//! document gives, whichever way that leaves it: its own views, the project, a family it is loaded into, a file.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::Arc;

use bimcraft_core::family::{Editable, Family, TypeCheck};
use bimcraft_core::{same_definition, same_values};

use super::FamilyEditor;

/// The family as the document was opened with it, written as the editor writes it, so one left alone compares the same. Types
/// duplicated, renamed and taken away in the document are so in it too: what differs is a change. Shared by the history's steps.
#[derive(Clone)]
pub(super) struct Opened(Arc<Family>);

impl PartialEq for Opened {
    fn eq(&self, other: &Opened) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || self.0 == other.0
    }
}

impl Opened {
    /// `f` as `ed`, just opened on it, writes it; none where no type of it can be changed from what Revit made: it has no checks,
    /// or each says it was changed already.
    pub(super) fn of(ed: &FamilyEditor, f: &Family) -> Option<Opened> {
        if f.check.values().all(|c| c.edited) {
            return None;
        }
        let mut was = ed.family().unwrap_or_else(|_| f.clone());
        was.unsolved = None;
        Some(Opened(Arc::new(was)))
    }

    pub(super) fn type_like(&mut self, new: &str, old: &str) {
        let f = Arc::make_mut(&mut self.0);
        if let Some(set) = f.types.get(old).cloned() {
            f.types.insert(new.to_string(), set);
        }
        f.type_like(new, old);
    }

    pub(super) fn type_renamed(&mut self, old: &str, new: &str) {
        let f = Arc::make_mut(&mut self.0);
        if let Some(set) = f.types.remove(old) {
            f.types.insert(new.to_string(), set);
        }
        f.rename_type(old, new);
    }

    pub(super) fn type_gone(&mut self, gone: &str) {
        let f = Arc::make_mut(&mut self.0);
        f.types.remove(gone);
        f.forget_type(gone);
    }
}

/// The last definition compared with the one opened, and whether it was another: the family is asked for many times a frame, and
/// compared again only once either has changed.
#[derive(Default)]
pub(super) struct Compared {
    last: RefCell<Option<(Opened, Family, bool)>>,
    #[cfg(test)]
    times: std::cell::Cell<usize>,
}

impl Compared {
    /// Whether `f`'s definition is another than `was`'s. What is said of each type, and why its dimensions can't hold, are no
    /// part of it.
    fn redefined(&self, was: &Opened, f: &mut Family) -> bool {
        let said = (std::mem::take(&mut f.types), std::mem::take(&mut f.identity), std::mem::take(&mut f.check), f.unsolved.take());
        let known = self.last.borrow().as_ref().filter(|(w, last, _)| w == was && last == f).map(|(_, _, other)| *other);
        let other = known.unwrap_or_else(|| {
            #[cfg(test)]
            self.times.set(self.times.get() + 1);
            let other = !same_definition(&was.0, f);
            *self.last.borrow_mut() = Some((was.clone(), f.clone(), other));
            other
        });
        (f.types, f.identity, f.check, f.unsolved) = said;
        other
    }

    /// How many times two definitions were compared.
    #[cfg(test)]
    pub(super) fn times(&self) -> usize {
        self.times.get()
    }
}

impl FamilyEditor {
    /// The types of `f`, the draft's family, changed since it was opened marked `edited`: one whose values are others, and every
    /// one where the definition is another, as the `family` command marks them. A mark is only ever set. A family with no
    /// rules of its own has Revit's result alone to draw, and goes on drawing it.
    pub(super) fn mark_changed(&self, f: &mut Family) {
        let Some(was) = &self.opened else { return };
        if f.check.values().all(|c| c.edited) || !f.has_parametric() {
            return;
        }
        let redefined = self.compared.redefined(was, f);
        let mut marked = false;
        for (t, c) in f.check.iter_mut().filter(|(_, c)| !c.edited) {
            let (before, now) = (was.0.types.get(t), f.types.get(t));
            if redefined || before.is_some_and(|b| now.is_none_or(|n| !same_values(b, n))) {
                c.edited = true;
                marked = true;
            }
        }
        // Whether it is editable is read off the checks.
        if marked {
            f.summarize();
        }
    }

    /// Each type's check and whether the family is editable, as the draft stands; as they came while it can't be read.
    pub(super) fn checked(&self) -> (BTreeMap<String, TypeCheck>, Option<Editable>) {
        match self.family() {
            Ok(f) => (f.check, f.editable),
            Err(_) => (self.kept.check.clone(), self.kept.editable.clone()),
        }
    }
}
