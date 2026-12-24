//! What a drawing is made of: colours, primitives (fills, lines, pictures) in pixels, the part of its element each draws,
//! and the view that turns model millimetres into those pixels.

use crate::geom::P2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgb(pub u8, pub u8, pub u8);

pub const PAPER: Rgb = Rgb(255, 255, 255);
/// Paper px per mm in a sheet's drawing: plan lettering 10 px tall comes out 2 mm on paper.
pub const DENSITY: f64 = 5.0;
/// What a drawing is drawn in where nothing says otherwise: a near black.
pub const INK: Rgb = Rgb(25, 25, 25);
/// A dash, 2 mm on and 1 mm off on the paper.
pub const DASHED: [f32; 2] = [10.0, 5.0];
/// Wall poché, the grey of cut walls.
pub const POCHE: Rgb = Rgb(168, 168, 168);
/// A cut compound wall's layers that aren't its structure: lighter.
pub const LIGHT_POCHE: Rgb = Rgb(212, 212, 212);

/// `pattern`'s on and off lengths, pixels of a sheet's drawing, at `k` times them: none, so a solid line, where a repeat would be
/// under two pixels or isn't a number, as a line pattern's is.
pub fn on_paper(pattern: &[f32], k: f32) -> Option<Vec<f32>> {
    let dash: Vec<f32> = pattern.iter().map(|x| x * k).collect();
    let repeat: f32 = dash.iter().sum();
    (repeat.is_finite() && repeat >= 2.0 && dash.iter().all(|x| *x >= 0.0)).then_some(dash)
}

/// What a primitive draws of its element, for the view's overrides: lines and fills in projection
/// (what lies below the cut plane, beyond a section's line, annotation) or where the view cuts
/// it; lettering, which takes a line colour and no weight; and hatching, which takes neither.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Part {
    #[default]
    Projection,
    Cut,
    Text,
    Pattern,
    /// Stroke-like pattern graphics: filled dots and font outlines take line colour overrides.
    LinePattern,
    /// A raster image or a PDF page placed in the view: it picks where nothing drawn near is picked instead.
    Picture,
    /// A dense drawing zoomed out, its cells' ink drawn as a picture: its colours are the drawing's, taking a line colour, its
    /// halftone, and a dark canvas's lightening as lines do.
    Cells,
    /// A band of a gradient an import draws (a PDF's shading): it keeps its colours on a dark canvas, as a picture does.
    Shade,
}

impl Part {
    /// Whether this part's lines turn their corners mitred, square as a cut wall's corner: all but lettering, whose strokes
    /// turn round, so a V's point doesn't stick out.
    pub fn mitred(self) -> bool {
        self != Part::Text
    }
}

/// Which points a fill of more than one ring covers, as PDF and SVG say it: those the rings wind round (`NonZero`: every ring
/// turned the same way fills as one with the others, overlaps and all; one turned against them cuts a hole), or those inside an
/// odd number of them (`EvenOdd`: a ring inside another is a hole, whichever way it turns).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Rule {
    #[default]
    NonZero,
    EvenOdd,
}

/// What every one of a drawing's fills and lines is unless it says: opaque.
pub const OPAQUE: u8 = 255;

#[derive(Clone)]
pub enum Prim {
    /// Its rings filled by `rule`, `alpha` opaque (255 all, 0 not at all).
    Fill { rings: Vec<Vec<(f32, f32)>>, color: Rgb, rule: Rule, alpha: u8 },
    Line {
        pts: Vec<(f32, f32)>,
        width: f32,
        color: Rgb,
        /// Its on and off lengths, px, again and again; none, solid.
        dash: Option<Vec<f32>>,
        closed: bool,
        /// How opaque it is, 255 all.
        alpha: u8,
    },
    /// A picture, its top left corner `at`, a pixel to a pixel: a section's on a sheet. `ink` when all of it is one colour
    /// the view gives (a scan the view fills), not colours of its own: a dark canvas shows it as it is rather than dimmed.
    Image { at: (f32, f32), width: u32, height: u32, rgba: Vec<u8>, ink: bool },
}

impl Prim {
    /// An opaque fill of `rings`, each filling as one with the others where they overlap (non-zero, turned alike).
    pub fn fill(rings: Vec<Vec<(f32, f32)>>, color: Rgb) -> Prim {
        Prim::Fill { rings, color, rule: Rule::NonZero, alpha: OPAQUE }
    }

    /// An opaque line through `pts`.
    pub fn line(pts: Vec<(f32, f32)>, width: f32, color: Rgb, dash: Option<Vec<f32>>, closed: bool) -> Prim {
        Prim::Line { pts, width, color, dash, closed, alpha: OPAQUE }
    }

    /// Its points, px: a fill's rings', a line's, a picture's corners.
    pub fn points(&self) -> Vec<(f32, f32)> {
        match self {
            Prim::Fill { rings, .. } => rings.iter().flatten().copied().collect(),
            Prim::Line { pts, .. } => pts.clone(),
            Prim::Image { at, width, height, .. } => Prim::corners(*at, *width, *height),
        }
    }

    /// The same, `dx` px right and `dy` down.
    pub fn moved(self, dx: f32, dy: f32) -> Prim {
        let mv = |pts: Vec<(f32, f32)>| pts.into_iter().map(|(x, y)| (x + dx, y + dy)).collect();
        match self {
            Prim::Fill { rings, color, rule, alpha } => Prim::Fill { rings: rings.into_iter().map(mv).collect(), color, rule, alpha },
            Prim::Line { pts, width, color, dash, closed, alpha } => Prim::Line { pts: mv(pts), width, color, dash, closed, alpha },
            Prim::Image { at, width, height, rgba, ink } => Prim::Image { at: (at.0 + dx, at.1 + dy), width, height, rgba, ink },
        }
    }

    /// An image's corners, clockwise from its top left.
    pub fn corners(at: (f32, f32), width: u32, height: u32) -> Vec<(f32, f32)> {
        let (w, h) = (width as f32, height as f32);
        vec![at, (at.0 + w, at.1), (at.0 + w, at.1 + h), (at.0, at.1 + h)]
    }
}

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
    /// north turns it by the angle to true north; 0, project north up.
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

    /// The same view of the rectangle `lo`–`hi` of its pixels, that rectangle's top left corner its own: each point of the
    /// model is where it was, `lo` pixels up and left.
    pub fn cropped(&self, lo: (f32, f32), hi: (f32, f32)) -> View {
        let (w, h) = ((hi.0 - lo.0).round().max(1.0), (hi.1 - lo.1).round().max(1.0));
        let centre = self.mm((lo.0 + w / 2.0, lo.1 + h / 2.0));
        View { cx: centre.0, cy: centre.1, width: w as u32, height: h as u32, ..*self }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(turned: f64) -> View {
        View { scale: 2.0, cx: 1234.5, cy: -678.25, width: 801, height: 600, angle: turned }
    }

    #[test]
    fn a_view_turned_by_an_angle_gives_back_the_point_it_was_given() {
        for angle in [0.0, 30.0, -90.0] {
            let v = view(angle);
            for p in [P2(1234.5, -678.25), P2(1300.0, -600.0), P2(1100.125, -750.5)] {
                let back = v.mm(v.px(p));
                assert!(back.dist(p) < 1e-3, "{angle}: {p:?} came back as {back:?}");
            }
        }
        // It does turn: a quarter counter-clockwise, what ran east runs up the screen.
        let (x, y) = view(90.0).along(P2(100.0, 0.0));
        assert!(x.abs() < 1e-9 && (y + 200.0).abs() < 1e-9, "{x}, {y}");
    }

    #[test]
    fn a_view_turned_a_quarter_shows_its_box_on_its_side() {
        // 801 x 600 px at 2 px a mm: 400.5 mm by 300, on its side about the same middle.
        let [lo, hi] = view(90.0).shown();
        for (got, want) in [(lo.0, 1234.5 - 150.0), (lo.1, -678.25 - 200.25), (hi.0, 1234.5 + 150.0), (hi.1, -678.25 + 200.25)] {
            assert!((got - want).abs() < 1e-9, "{lo:?} to {hi:?}");
        }
    }

    #[test]
    fn an_unturned_view_draws_where_it_did() {
        let v = view(0.0);
        for p in [P2(0.0, 0.0), P2(1234.5, -678.25), P2(0.1, 0.7), P2(-98765.4321, 45678.9)] {
            let x = (f64::from(v.width) / 2.0 + (p.0 - v.cx) * v.scale) as f32;
            let y = (f64::from(v.height) / 2.0 - (p.1 - v.cy) * v.scale) as f32;
            let at = v.px(p);
            assert_eq!((at.0.to_bits(), at.1.to_bits()), (x.to_bits(), y.to_bits()), "{p:?}");
        }
        for (x, y) in [(0.0f32, 0.0f32), (400.5, 300.0), (13.7, 599.9), (-250.0, 1000.0)] {
            let mx = v.cx + (f64::from(x) - f64::from(v.width) / 2.0) / v.scale;
            let my = v.cy - (f64::from(y) - f64::from(v.height) / 2.0) / v.scale;
            let at = v.mm((x, y));
            assert_eq!((at.0.to_bits(), at.1.to_bits()), (mx.to_bits(), my.to_bits()), "{x}, {y}");
        }
    }
}
