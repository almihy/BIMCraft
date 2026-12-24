//! Explicit cutting relationships among family forms. A form-cutting void automatically cuts earlier solids.
//! A solid form can name additional cutters in `cut_by`, exempt eligible voids in `uncut_by`, or name joined
//! solids in `joined_by`. A joined solid keeps its material in the overlap.
//!
//! A cutter uses its original geometry. A hidden form contributes no geometry, and cycles among solid cutters
//! are rejected by [`check_cutting`]. [`Family::tidy_cutting`] removes redundant relationships after reordering.
//! [`Family::forget_cuts`] removes references to a deleted form. The cut itself is [`super::solid_cut`]'s.

use super::*;

/// The limit on the number of forms named in each list: as many as a family may have.
pub const MAX_CUTTERS: usize = MAX_FORMS;

fn shown(i: usize) -> String {
    format!("form {}", i + 1)
}

/// Each form's place in the list by its GUID, the first where two share one; those without a GUID are left out.
fn places(forms: &[Form]) -> HashMap<Guid, usize> {
    let mut out = HashMap::with_capacity(forms.len());
    for (i, f) in forms.iter().enumerate().filter(|(_, f)| !f.guid.is_nil()) {
        out.entry(f.guid).or_insert(i);
    }
    out
}

/// Whether `forms` hold sound cutting lists: every GUID named a form of the family with a GUID (a form drawn in the editor
/// may not have one yet), not the form itself, none twice in a list, at most [`MAX_CUTTERS`] in each; a void with none of the
/// lists; `cut_by` naming no void that cuts the host alone, nor one listed after the form (it cuts it already); `joined_by`
/// naming solid forms; `uncut_by` naming voids listed after the form that would cut it; and no loop of cutting.
pub fn check_cutting(forms: &[Form]) -> Result<(), String> {
    if forms.iter().all(|f| f.cut_by.is_empty() && f.uncut_by.is_empty() && f.joined_by.is_empty()) {
        return Ok(());
    }
    let place = places(forms);
    let find = |g: Guid| place.get(&g).copied();
    for (i, form) in forms.iter().enumerate() {
        let who = shown(i);
        let lists = [("cut_by", &form.cut_by), ("uncut_by", &form.uncut_by), ("joined_by", &form.joined_by)];
        if form.void && lists.iter().any(|(_, l)| !l.is_empty()) {
            return Err(format!("{who}: a void is never cut, so `cut_by`, `uncut_by` and `joined_by` are for solid forms; leave them out"));
        }
        for (key, list) in lists {
            if list.len() > MAX_CUTTERS {
                return Err(format!("{who}: `{key}` names {} forms, more than {MAX_CUTTERS}", list.len()));
            }
            let mut seen = BTreeSet::new();
            for g in list {
                if g.is_nil() {
                    return Err(format!("{who}: `{key}` names a form with no GUID; give it one first"));
                }
                let Some(m) = find(*g) else {
                    return Err(format!("{who}: `{key}` names {g}, which isn't a form of this family"));
                };
                if m == i {
                    return Err(format!("{who}: `{key}` names the form itself"));
                }
                if !seen.insert(*g) {
                    return Err(format!("{who}: `{key}` names {} twice", shown(m)));
                }
                let by = &forms[m];
                match key {
                    "cut_by" if by.void && !by.cuts().forms() => {
                        return Err(format!("{who}: `cut_by` names {}, a void that cuts the host alone, which cuts no form", shown(m)));
                    }
                    "cut_by" if by.void && m > i => {
                        return Err(format!(
                            "{who}: `cut_by` names {}, a void listed after it, which cuts it already; leave it out",
                            shown(m)
                        ));
                    }
                    "joined_by" if by.void => {
                        return Err(format!("{who}: `joined_by` names {}, a void; a void cuts as it is, join solid forms", shown(m)));
                    }
                    "uncut_by" => {
                        if !by.void {
                            return Err(format!(
                                "{who}: `uncut_by` names {}, which isn't a void; only a void listed after it cuts a form on its own",
                                shown(m)
                            ));
                        }
                        if m < i || !by.cuts().forms() {
                            return Err(format!(
                                "{who}: `uncut_by` names {}, which wouldn't cut it anyway (a void cuts the forms listed before it, and not if it cuts the host alone)",
                                shown(m)
                            ));
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    // A loop: each solid and the solid forms that cut it, a walk that comes back to where it began.
    let edges: Vec<Vec<usize>> =
        forms.iter().map(|f| f.cut_by.iter().chain(&f.joined_by).filter_map(|g| find(*g)).filter(|m| !forms[*m].void).collect()).collect();
    let mut state = vec![0u8; forms.len()];
    for start in 0..forms.len() {
        let mut path: Vec<(usize, usize)> = Vec::new();
        if state[start] == 0 {
            state[start] = 1;
            path.push((start, 0));
        }
        while let Some(&(at, k)) = path.last() {
            if let Some(&next) = edges[at].get(k) {
                if let Some(top) = path.last_mut() {
                    top.1 += 1;
                }
                match state[next] {
                    0 => {
                        state[next] = 1;
                        path.push((next, 0));
                    }
                    1 => {
                        let from = path.iter().position(|(x, _)| *x == next).unwrap_or(0);
                        let names: Vec<String> = path[from..].iter().map(|(x, _)| shown(*x)).chain([shown(next)]).collect();
                        return Err(format!(
                            "{}: cut by a loop of forms ({}), which would take what they all share out of every one of them: \
                             take one of them out of the loop",
                            shown(next),
                            names.join(" is cut by ")
                        ));
                    }
                    _ => {}
                }
            } else {
                state[at] = 2;
                path.pop();
            }
        }
    }
    Ok(())
}

/// [`Family::tidy_cutting`] on forms alone, which an editor holds apart from its family.
pub fn tidy_forms(forms: &mut [Form]) {
    let places = places(forms);
    let find = |g: &Guid| places.get(g).copied();
    let place: Vec<(bool, bool)> = forms.iter().map(|f| (f.void, f.cuts().forms())).collect();
    for (i, form) in forms.iter_mut().enumerate() {
        form.uncut_by.retain(|g| find(g).is_none_or(|m| !place[m].0 || (m > i && place[m].1)));
        form.cut_by.retain(|g| find(g).is_none_or(|m| !(place[m].0 && place[m].1 && m > i)));
    }
}

impl Family {
    /// Whether `cutter` has a cutting relationship to `target`, by their places in the forms list. The relationship
    /// holds even when either form is hidden or the two forms do not intersect.
    pub(super) fn cutter_applies(&self, target: usize, cutter: usize) -> bool {
        let (form, by) = (&self.forms[target], &self.forms[cutter]);
        if target == cutter || form.void {
            return false;
        }
        match by.void {
            true if !by.cuts().forms() => false,
            true if cutter > target => !form.uncut_by.contains(&by.guid),
            true => form.cut_by.contains(&by.guid),
            false => form.cut_by.contains(&by.guid) || form.joined_by.contains(&by.guid),
        }
    }

    /// The forms that cut form `i`, as their places in the list, in the order they cut it: the voids listed after it that cut
    /// forms, less its `uncut_by`; then its `cut_by`, then its `joined_by`, none twice. None for a void.
    pub fn cutters(&self, i: usize) -> Vec<usize> {
        let Some(form) = self.forms.get(i).filter(|f| !f.void) else { return Vec::new() };
        let places = places(&self.forms);
        let place = |g: &Guid| places.get(g).copied();
        // What [`Family::cutter_applies`] says of the voids after it, its `uncut_by` looked up.
        let spared: BTreeSet<Guid> = form.uncut_by.iter().copied().collect();
        let cuts = |by: &Form| by.void && by.cuts().forms() && !spared.contains(&by.guid);
        let mut out: Vec<usize> = (i + 1..self.forms.len()).filter(|&k| cuts(&self.forms[k])).collect();
        for m in form.cut_by.iter().chain(&form.joined_by).filter_map(place) {
            if self.cutter_applies(i, m) && !out.contains(&m) {
                out.push(m);
            }
        }
        out
    }

    /// The lists made sound again after the forms were moved about, which changes what the list's order says: an `uncut_by`
    /// naming a void no longer listed after its form (or one that now cuts the host alone) and a `cut_by` naming a void now
    /// listed after its form (which cuts it by the order) are taken out. Nothing else is touched: what [`check_cutting`]
    /// refuses for another reason it still refuses.
    pub fn tidy_cutting(&mut self) {
        tidy_forms(&mut self.forms);
    }

    /// Every list of every form without `gone`, as removing that form leaves them.
    pub fn forget_cuts(&mut self, gone: Guid) {
        if gone.is_nil() {
            return;
        }
        for f in &mut self.forms {
            f.cut_by.retain(|g| *g != gone);
            f.uncut_by.retain(|g| *g != gone);
            f.joined_by.retain(|g| *g != gone);
        }
    }

    /// Forms `target` and `cutter` as places in the list, each with a GUID, and different.
    fn pair(&self, target: usize, cutter: usize) -> Result<(Guid, Guid), String> {
        let at = |i: usize| self.forms.get(i).ok_or_else(|| format!("{} isn't a form of this family", shown(i)));
        let (t, c) = (at(target)?, at(cutter)?);
        if target == cutter {
            return Err(format!("{} can't cut itself", shown(target)));
        }
        for (i, f) in [(target, t), (cutter, c)] {
            if f.guid.is_nil() {
                return Err(format!("{} has no GUID yet; give it one first", shown(i)));
            }
        }
        Ok((t.guid, c.guid))
    }

    /// Makes `edit` to the forms, kept where they stay sound ([`check_cutting`]) and left as they were where they don't.
    fn recut(&mut self, edit: impl FnOnce(&mut Vec<Form>)) -> Result<(), String> {
        let mut forms = self.forms.clone();
        edit(&mut forms);
        check_cutting(&forms)?;
        self.forms = forms;
        Ok(())
    }

    /// `cutter` made to cut `target`, a solid form: a void listed after it that was told not to is let cut again; any other
    /// void, or a solid, is named in its `cut_by`. Refused where it cuts it already, or where the lists would not be sound.
    pub fn cut(&mut self, target: usize, cutter: usize) -> Result<(), String> {
        let (t, c) = self.pair(target, cutter)?;
        if self.forms[target].void {
            return Err(format!("{} is a void, and a void is never cut", shown(target)));
        }
        if self.forms[cutter].void && !self.forms[cutter].cuts().forms() {
            return Err(format!("{} cuts the host alone, which cuts no form", shown(cutter)));
        }
        if self.cutter_applies(target, cutter) {
            return Err(format!("{} cuts {} already", shown(cutter), shown(target)));
        }
        self.recut(|forms| {
            if cutter > target && forms[cutter].void {
                forms[target].uncut_by.retain(|g| *g != c);
            } else {
                forms[target].cut_by.push(c);
            }
        })
        .map_err(|e| format!("{e} (cutting {t} by {c})"))
    }

    /// `cutter` made not to cut `target` any more: a void listed after it is named in its `uncut_by`, any other taken from its
    /// `cut_by`. A joined form is taken off with [`Family::unjoin`]. Refused where it doesn't cut it.
    pub fn uncut(&mut self, target: usize, cutter: usize) -> Result<(), String> {
        let (_, c) = self.pair(target, cutter)?;
        if self.forms[target].joined_by.contains(&c) {
            return Err(format!("{} is joined to {}: unjoin them instead", shown(cutter), shown(target)));
        }
        if !self.cutter_applies(target, cutter) {
            return Err(format!("{} doesn't cut {}", shown(cutter), shown(target)));
        }
        self.recut(|forms| {
            if forms[target].cut_by.contains(&c) {
                forms[target].cut_by.retain(|g| *g != c);
            } else {
                forms[target].uncut_by.push(c);
            }
        })
    }

    /// Solid form `cutter` joined to solid form `target`: it cuts it and both are drawn. Refused where either is a void or
    /// has no GUID, where they are joined already, where it would close a loop, or where `target` is cut by [`MAX_CUTTERS`]
    /// forms already.
    pub fn join(&mut self, target: usize, cutter: usize) -> Result<(), String> {
        let (_, c) = self.pair(target, cutter)?;
        for i in [target, cutter] {
            if self.forms[i].void {
                return Err(format!("{} is a void; join solid forms", shown(i)));
            }
        }
        let (t, k) = (&self.forms[target], &self.forms[cutter]);
        if t.joined_by.contains(&c) || k.joined_by.contains(&t.guid) {
            return Err(format!("{} and {} are joined already", shown(target), shown(cutter)));
        }
        if t.cut_by.contains(&c) {
            return Err(format!("{} cuts {} already; take it out of `cut_by` before joining them", shown(cutter), shown(target)));
        }
        if k.cut_by.contains(&t.guid) {
            return Err(format!("{} cuts {} already; take it out of `cut_by` before joining them", shown(target), shown(cutter)));
        }
        self.recut(|forms| forms[target].joined_by.push(c))
    }

    /// Forms `a` and `b` not joined any more, whichever cut the other. Refused where they aren't joined.
    pub fn unjoin(&mut self, a: usize, b: usize) -> Result<(), String> {
        let (ga, gb) = self.pair(a, b)?;
        if !self.forms[a].joined_by.contains(&gb) && !self.forms[b].joined_by.contains(&ga) {
            return Err(format!("{} and {} aren't joined", shown(a), shown(b)));
        }
        self.recut(|forms| {
            forms[a].joined_by.retain(|g| *g != gb);
            forms[b].joined_by.retain(|g| *g != ga);
        })
    }

    /// The join of `a` and `b` turned round: the one that cut the other is cut by it. Refused where they aren't joined.
    pub fn switch_join_order(&mut self, a: usize, b: usize) -> Result<(), String> {
        let (ga, gb) = self.pair(a, b)?;
        let a_cut_by_b = self.forms[a].joined_by.contains(&gb);
        if !a_cut_by_b && !self.forms[b].joined_by.contains(&ga) {
            return Err(format!("{} and {} aren't joined", shown(a), shown(b)));
        }
        let (cut, cutter, gcut, gcutter) = if a_cut_by_b { (a, b, ga, gb) } else { (b, a, gb, ga) };
        self.recut(|forms| {
            forms[cut].joined_by.retain(|g| *g != gcutter);
            forms[cutter].joined_by.push(gcut);
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::shapes::volume;
    use super::*;

    fn guid(i: usize) -> Guid {
        Guid::seeded(11, i as u64)
    }

    /// A family of one type of 100 cubes and of voids 20 wide through each, listed as `forms` says: a letter for a cube, `-` for a
    /// void, form `i` with the GUID `guid(i)`. Every cube is in one place, so every void reaches every cube; the voids stand 5
    /// apart, so each takes a share of its own.
    fn listed(forms: &str) -> Family {
        let mut voids = 0;
        let forms: Vec<Value> = forms
            .chars()
            .enumerate()
            .map(|(i, c)| {
                let x = f64::from(voids) * 25.0;
                let (void, x0, x1) = if c == '-' { (true, x, x + 20.0) } else { (false, 0.0, 100.0) };
                voids += i32::from(void);
                let (y0, y1) = if void { (-10.0, 110.0) } else { (0.0, 100.0) };
                json!({"guid": guid(i), "profile": [[x0, y0], [x1, y0], [x1, y1], [x0, y1]], "from": y0, "to": y1, "void": void})
            })
            .collect();
        serde_json::from_value(json!({"types": {"A": {}}, "forms": forms})).unwrap()
    }

    /// What is left of each solid of `f`, in hundredths of a cube.
    fn left(f: &Family) -> Vec<i64> {
        f.check(&|_| true).unwrap();
        let pieces = f.pieces(&f.values("A", &BTreeMap::new()).unwrap()).unwrap();
        pieces.iter().map(|p| (volume(&p.tris) / 1e4).round() as i64).collect()
    }

    #[test]
    fn deleting_a_void_leaves_no_cut_behind() {
        let mut f = listed("a--");
        f.uncut(0, 1).unwrap();
        assert_eq!(f.forms[0].uncut_by, [guid(1)]);
        assert_eq!(left(&f), [80]);
        let gone = f.forms.remove(1);
        assert!(f.check(&|_| true).is_err(), "a list that names a form that is gone");
        f.forget_cuts(gone.guid);
        assert!(f.forms.iter().all(|f| f.uncut_by.is_empty() && f.cut_by.is_empty()));
        assert_eq!(left(&f), [80]);
        // The same of a void before the solid, which cuts it because it is named.
        let mut f = listed("-a");
        assert_eq!(left(&f), [100]);
        f.cut(1, 0).unwrap();
        assert_eq!((left(&f), f.cutters(1)), (vec![80], vec![0]));
        let gone = f.forms.remove(0);
        f.forget_cuts(gone.guid);
        assert_eq!(left(&f), [100]);
    }

    #[test]
    fn forms_moved_in_the_list_keep_no_cut_that_says_nothing() {
        // The first void leaves the first cube whole and the second is named by the cube after it.
        let mut f = listed("a--b");
        f.uncut(0, 1).unwrap();
        f.cut(3, 2).unwrap();
        assert_eq!(left(&f), [80, 80]);
        // Moved so, the first void is before the first cube, which it cuts no more, and the second is after both.
        f.forms.swap(0, 1);
        f.forms.swap(2, 3);
        assert!(f.check(&|_| true).is_err(), "both lists say what the order says already");
        f.tidy_cutting();
        assert!(f.forms.iter().all(|f| f.uncut_by.is_empty() && f.cut_by.is_empty()));
        assert_eq!(left(&f), [80, 80]);
    }

    #[test]
    fn a_solid_named_cuts_with_its_whole_self_and_stays() {
        // The second cube is 100 wide and cut by the void after it; it takes all of itself out of the first all the same.
        let mut f = listed("ab-");
        f.forms[0].set_corners(&[[-100.0, 0.0], [100.0, 0.0], [100.0, 100.0], [-100.0, 100.0]].map(|p| p.map(Expr::Number)));
        assert_eq!(left(&f), [180, 80]);
        f.join(0, 1).unwrap();
        assert_eq!(left(&f), [100, 80]);
        f.switch_join_order(0, 1).unwrap();
        assert_eq!(left(&f), [180]);
        f.unjoin(0, 1).unwrap();
        assert_eq!(left(&f), [180, 80]);
        // Neither cuts the other round again.
        f.cut(0, 1).unwrap();
        assert!(f.cut(1, 0).unwrap_err().contains("loop"));
    }

    #[test]
    fn a_family_of_thousands_of_cuts_is_checked_at_once() {
        // Half its forms solids, half voids after them, and every solid left whole by every other void.
        let n = 1000;
        let mut f = listed(&("a".repeat(n) + &"-".repeat(n)));
        for form in &mut f.forms[..n] {
            form.uncut_by = (n..2 * n).step_by(2).map(guid).collect();
        }
        let started = std::time::Instant::now();
        check_cutting(&f.forms).unwrap();
        f.tidy_cutting();
        assert_eq!(f.forms[0].uncut_by.len(), n / 2);
        assert!(started.elapsed().as_secs() < 20, "{:?}", started.elapsed());
    }
}
