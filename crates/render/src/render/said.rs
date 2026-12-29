//! What a drawing's lettering says: each line of it as text beside the letters drawn, for a file that holds text as text (a
//! DXF). The letters are what is painted; [`Drawing::spelled`] says which of them each line is, so a writer puts the line in
//! their place. A line some of whose letters a crop took is not said: what is left of it stays as drawn.

use std::collections::HashMap;

use super::{Drawing, NoteFrame, Prim, Rgb};
use crate::model::Id;
use crate::prim::Part;
use crate::text::{LETTERING, Layout, MONO, SANS};

/// The font named for lettering in one of ours, which nobody else's computer has.
const EVERYWHERE: &str = "Arial";

/// A line of lettering: what it reads and where it is drawn, px.
#[derive(Clone, Debug, PartialEq)]
pub struct Said {
    /// Its characters in reading order.
    pub text: String,
    pub font: String,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    /// Its type's width factor.
    pub(super) factor: f64,
    /// The left end of its baseline as drawn, the way from there to its right end, and up from it to its capitals' tops.
    pub foot: (f32, f32),
    pub along: (f32, f32),
    pub up: (f32, f32),
    /// Whether it is set about its middle (a dimension's figure, a room's name), not from its left end.
    pub centred: bool,
    pub(super) owner: Option<Id>,
    /// How many primitives draw it.
    pub(super) count: usize,
    /// The first of them, while the drawing is still being laid out; 0 once its primitives have moved.
    pub(super) from: usize,
}

impl Said {
    /// The font a file names for it, and how many times wider than that font's own its letters are: lettering in one of our own
    /// fonts, which nobody else's computer has, is in one every computer has, as wide as that font is.
    pub fn named(&self) -> (&str, f64) {
        let font = self.font.trim();
        let ours = [LETTERING, SANS, MONO].iter().any(|f| f.eq_ignore_ascii_case(font));
        (if ours { EVERYWHERE } else { font }, self.factor)
    }

    /// Its letters' primitives moved in the drawing's list: it is found by its place alone from here.
    pub(super) fn settled(&mut self) {
        self.from = 0;
    }

    /// Whether every point of `p` is in the room its letters take: their marks above and tails below too.
    fn holds(&self, p: &Prim) -> bool {
        let (wide, tall) = (self.along.0.hypot(self.along.1), self.up.0.hypot(self.up.1));
        if wide <= 0.0 || tall <= 0.0 {
            return false;
        }
        let (u, v) = ((self.along.0 / wide, self.along.1 / wide), (self.up.0 / tall, self.up.1 / tall));
        let inside = |q: &(f32, f32)| {
            let (dx, dy) = (q.0 - self.foot.0, q.1 - self.foot.1);
            let (x, y) = (dx * u.0 + dy * u.1, dx * v.0 + dy * v.1);
            (-0.5 * tall..=wide + 0.5 * tall).contains(&x) && (-0.7 * tall..=1.7 * tall).contains(&y)
        };
        match p {
            Prim::Line { pts, .. } => pts.iter().all(inside),
            Prim::Fill { rings, .. } => rings.iter().flatten().all(inside),
            Prim::Image { .. } => false,
        }
    }
}

impl Drawing {
    /// The primitives pushed since `from` are `text` in our lettering, centred on `at` with capitals `height` px tall, `wide` px
    /// across, turned `angle` radians clockwise on screen.
    pub(super) fn said_label(&mut self, text: &str, at: (f32, f32), height: f32, wide: f32, angle: f32, from: usize) {
        let count = self.prims.len().saturating_sub(from);
        if count == 0 || height <= 0.0 || wide <= 0.0 || text.trim().is_empty() {
            return;
        }
        let (s, c) = angle.sin_cos();
        self.said.push(Said {
            text: text.replace('\n', " "),
            font: LETTERING.into(),
            bold: false,
            italic: false,
            underline: false,
            factor: 1.0,
            foot: (at.0 - wide / 2.0 * c - height / 2.0 * s, at.1 - wide / 2.0 * s + height / 2.0 * c),
            along: (wide * c, wide * s),
            up: (height * s, -height * c),
            centred: true,
            owner: self.owner,
            count,
            from,
        });
    }

    /// The lines of `layout`, whose letters are pushed next where `frame` puts it.
    pub(super) fn said_layout(&mut self, layout: &Layout, frame: NoteFrame, centred: bool) {
        let from = self.prims.len();
        for l in &layout.lines {
            let text: String = l.chars.iter().map(|c| c.ch).collect();
            let count = layout.pieces(l);
            if text.trim().is_empty() || count == 0 || layout.size <= 0.0 {
                continue;
            }
            let all = |f: fn(&crate::text::Style) -> bool| l.chars.iter().filter(|c| !c.ch.is_whitespace()).all(|c| f(&c.style));
            let (bold, italic, underline) = (all(|s| s.bold), all(|s| s.italic), all(|s| s.underline));
            let (foot, end, top) =
                (frame.px((0.0, l.baseline)), frame.px((l.width, l.baseline)), frame.px((0.0, l.baseline - layout.size)));
            self.said.push(Said {
                text,
                font: layout.font.clone(),
                bold,
                italic,
                underline,
                factor: layout.width_factor,
                foot,
                along: (end.0 - foot.0, end.1 - foot.1),
                up: (top.0 - foot.0, top.1 - foot.1),
                centred,
                owner: self.owner,
                count,
                from,
            });
        }
    }

    /// The lines said since primitive `from` was pushed, grown `k` times about `about` with their letters.
    pub(super) fn grow_said(&mut self, from: usize, about: (f32, f32), k: f32) {
        for s in self.said.iter_mut().filter(|s| s.from >= from) {
            s.foot = (about.0 + (s.foot.0 - about.0) * k, about.1 + (s.foot.1 - about.1) * k);
            s.along = (s.along.0 * k, s.along.1 * k);
            s.up = (s.up.0 * k, s.up.1 * k);
        }
    }

    /// The lines `other` says, whose primitives are taken into this drawing.
    pub(super) fn take_said(&mut self, other: Vec<Said>) {
        self.said.extend(other.into_iter().map(|s| Said { from: 0, ..s }));
    }

    /// Its lines of text, each with the colour and opacity it is drawn in, and for each primitive the line it is a letter of
    /// (none for all else).
    pub fn spelled(&self) -> (Vec<(&Said, Rgb, u8)>, Vec<Option<usize>>) {
        let mut of: HashMap<Option<Id>, Vec<usize>> = HashMap::new();
        for (i, s) in self.said.iter().enumerate() {
            of.entry(s.owner).or_default().push(i);
        }
        let mut found: Vec<Vec<usize>> = vec![Vec::new(); self.said.len()];
        for (i, p) in self.prims.iter().enumerate() {
            if self.parts.get(i) != Some(&Part::Text) {
                continue;
            }
            let Some(lines) = of.get(&self.owners.get(i).copied().flatten()) else { continue };
            let mine = lines.iter().copied().find(|&n| found[n].len() < self.said[n].count && self.said[n].holds(p));
            if let Some(n) = mine {
                found[n].push(i);
            }
        }
        let mut letters = vec![None; self.prims.len()];
        let mut lines = Vec::new();
        for (s, prims) in self.said.iter().zip(found) {
            let ink = prims.first().and_then(|&i| match &self.prims[i] {
                Prim::Line { color, alpha, .. } | Prim::Fill { color, alpha, .. } => Some((*color, *alpha)),
                Prim::Image { .. } => None,
            });
            let Some((color, alpha)) = ink.filter(|(_, a)| *a > 0 && prims.len() == s.count) else { continue };
            prims.iter().for_each(|&i| letters[i] = Some(lines.len()));
            lines.push((s, color, alpha));
        }
        (lines, letters)
    }
}
