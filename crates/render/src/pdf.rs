//! PDF for sheets and views, written with krilla (MIT/Apache, the PDF writer Typst uses): a page a drawing, its lines and
//! fills as paths, its pictures as images; or each page a picture of itself (`raster`). The lettering is our strokes, so a
//! page needs no fonts. A file may be an archive (PDF/A-1b, 2b, 2u, 3b, 4), which krilla checks as it writes: a file that
//! wouldn't be one is refused, not written.

use std::hash::{Hash, Hasher};
use std::sync::Arc;

use krilla::configure::{Archival, ConfigurationBuilder, PdfVersion};
use krilla::geom::{PathBuilder, Point, Rect, Size, Transform};
use krilla::image::{BitsPerComponent, CustomImage, Image, ImageColorspace};
use krilla::metadata::{DateTime, Metadata};
use krilla::num::NormalizedF32;
use krilla::outline::{Outline, OutlineNode};
use krilla::page::PageSettings;
use krilla::paint::{Fill, FillRule, LineCap, LineJoin, Paint, Stroke, StrokeDash};
use krilla::surface::Surface;
use krilla::{Document, SerializeSettings};

pub use crate::export::pdf::{Archive, Settings, Version};
use crate::geom::P2;
use crate::prim::{OPAQUE, Prim, Rgb, Rule};
use crate::render::Drawing;

/// Where a drawing lies on its page: `k` paper mm to the drawing's pixel, its pixel (0, 0) `at` mm from the paper's top left
/// corner, and drawn only inside `clip` (left, top, width, height, mm from the top left) when there is one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub k: f64,
    pub at: P2,
    pub clip: Option<[f64; 4]>,
}

/// A page made a picture: width and height in pixels and their RGBA, covering the whole paper.
pub type Picture = (u32, u32, Vec<u8>);

/// A page: a drawing on `paper` mm, where `place` puts it (none, at full size from the corner: a sheet on its own paper), and
/// its title in the file's bookmarks, if it has one. `marks` are hairlines on the paper (mm from its top left: a tiled page's
/// cut marks), and `picture`, when there is one, is printed in the drawing's place: the page made a picture.
pub struct Page<'a> {
    pub drawing: &'a Drawing,
    pub paper: P2,
    pub place: Option<Place>,
    pub title: Option<String>,
    pub marks: Vec<[P2; 2]>,
    pub picture: Option<Picture>,
}

impl<'a> Page<'a> {
    /// `drawing` at full size from the corner of `paper`, untitled.
    pub fn new(drawing: &'a Drawing, paper: P2) -> Page<'a> {
        Page { drawing, paper, place: None, title: None, marks: Vec::new(), picture: None }
    }
}

/// The archive standard `a` as krilla names it; none for an ordinary PDF.
fn archival(a: Archive) -> Option<Archival> {
    match a {
        Archive::None => None,
        Archive::A1b => Some(Archival::A1_B),
        Archive::A2b => Some(Archival::A2_B),
        Archive::A2u => Some(Archival::A2_U),
        Archive::A3b => Some(Archival::A3_B),
        Archive::A4 => Some(Archival::A4),
    }
}

/// The version `v` as krilla names it.
fn pdf_version(v: Version) -> PdfVersion {
    match v {
        Version::V14 => PdfVersion::Pdf14,
        Version::V15 => PdfVersion::Pdf15,
        Version::V16 => PdfVersion::Pdf16,
        Version::V17 => PdfVersion::Pdf17,
        Version::V20 => PdfVersion::Pdf20,
    }
}

/// Points to the mm.
const PT: f64 = 72.0 / 25.4;

/// A picture of RGB pixels and, when any isn't all there, their alpha: an image krilla writes as it is.
#[derive(Clone)]
struct Pixels {
    size: (u32, u32),
    rgb: Arc<Vec<u8>>,
    alpha: Option<Arc<Vec<u8>>>,
    hash: u64,
}

impl Hash for Pixels {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.hash.hash(state);
    }
}

impl CustomImage for Pixels {
    fn color_channel(&self) -> &[u8] {
        &self.rgb
    }
    fn alpha_channel(&self) -> Option<&[u8]> {
        self.alpha.as_deref().map(Vec::as_slice)
    }
    fn bits_per_component(&self) -> BitsPerComponent {
        BitsPerComponent::Eight
    }
    fn size(&self) -> (u32, u32) {
        self.size
    }
    fn icc_profile(&self) -> Option<&[u8]> {
        None
    }
    fn color_space(&self) -> ImageColorspace {
        ImageColorspace::Rgb
    }
}

/// A channel `c`, `a` opaque, laid on white.
fn over_white(c: u8, a: u8) -> u8 {
    ((u16::from(c) * u16::from(a) + 255 * (255 - u16::from(a))) / 255) as u8
}

/// RGBA pixels as an image: their alpha kept where any isn't opaque, unless `opaque` asks it laid on white (PDF/A-1 has
/// nothing see-through). None when the pixels aren't as many as the size says.
fn image(width: u32, height: u32, rgba: &[u8], opaque: bool) -> Option<Image> {
    let n = (width as usize).checked_mul(height as usize)?;
    if width == 0 || height == 0 || rgba.len() != n.checked_mul(4)? {
        return None;
    }
    let pixels = rgba.as_chunks::<4>().0;
    let clear = pixels.iter().any(|[.., a]| *a < 255);
    let rgb: Vec<u8> = if clear && opaque {
        pixels.iter().flat_map(|[r, g, b, a]| [over_white(*r, *a), over_white(*g, *a), over_white(*b, *a)]).collect()
    } else {
        pixels.iter().flat_map(|[r, g, b, _]| [*r, *g, *b]).collect()
    };
    let alpha = (clear && !opaque).then(|| pixels.iter().map(|[.., a]| *a).collect::<Vec<u8>>());
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (width, height, &rgb, &alpha).hash(&mut h);
    let pixels = Pixels { size: (width, height), rgb: Arc::new(rgb), alpha: alpha.map(Arc::new), hash: h.finish() };
    Image::from_custom(pixels, false).ok()
}

fn colour(c: Rgb) -> krilla::color::rgb::Color {
    krilla::color::rgb::Color::new(c.0, c.1, c.2)
}

/// What a fill or line of `c`, `alpha` opaque (255 all), is painted in and how opaque; laid on white where `opaque` asks it
/// (PDF/A-1 has nothing see-through).
fn ink(c: Rgb, alpha: u8, opaque: bool) -> (Paint, NormalizedF32) {
    if opaque {
        let on = |x: u8| over_white(x, alpha);
        return (colour(Rgb(on(c.0), on(c.1), on(c.2))).into(), NormalizedF32::ONE);
    }
    (colour(c).into(), NormalizedF32::new(f32::from(alpha) / f32::from(OPAQUE)).unwrap_or(NormalizedF32::ONE))
}

/// A path through `pts`, closed or not; none when it has no length to draw.
fn path(rings: &[&[(f32, f32)]], closed: bool) -> Option<krilla::geom::Path> {
    let mut pb = PathBuilder::new();
    for pts in rings {
        let mut points = pts.iter().filter(|(x, y)| x.is_finite() && y.is_finite());
        let Some((x, y)) = points.next() else { continue };
        pb.move_to(*x, *y);
        for (x, y) in points {
            pb.line_to(*x, *y);
        }
        if closed {
            pb.close();
        }
    }
    pb.finish()
}

/// Draws the drawing of a page on `surface`, in points from the paper's top left.
fn draw(surface: &mut Surface, d: &Drawing, place: Option<Place>, opaque: bool) {
    let Place { k, at, clip } = place.unwrap_or(Place { k: 1.0 / d.view.scale, at: P2(0.0, 0.0), clip: None });
    let mut pushed = 0;
    if let Some([l, t, w, h]) = clip {
        let rect = Rect::from_xywh((l * PT) as f32, (t * PT) as f32, (w * PT) as f32, (h * PT) as f32);
        let clip = rect.and_then(|r| {
            let mut pb = PathBuilder::new();
            pb.push_rect(r);
            pb.finish()
        });
        if let Some(clip) = clip {
            surface.push_clip_path(&clip, &FillRule::NonZero);
            pushed += 1;
        }
    }
    let s = (k * PT) as f32;
    surface.push_transform(&Transform::from_row(s, 0.0, 0.0, s, (at.0 * PT) as f32, (at.1 * PT) as f32));
    pushed += 1;
    for (i, p) in d.prims.iter().enumerate() {
        match p {
            // What is drawn in no ink is there for the cursor (a curtain wall's extents), not for paper.
            Prim::Fill { alpha: 0, .. } | Prim::Line { alpha: 0, .. } => {}
            Prim::Fill { rings, color, rule, alpha } => {
                let rings: Vec<&[(f32, f32)]> = rings.iter().map(Vec::as_slice).collect();
                let Some(path) = path(&rings, true) else { continue };
                let (paint, opacity) = ink(*color, *alpha, opaque);
                let rule = if *rule == Rule::EvenOdd { FillRule::EvenOdd } else { FillRule::NonZero };
                surface.set_stroke(None);
                surface.set_fill(Some(Fill { paint, opacity, rule }));
                surface.draw_path(&path);
            }
            Prim::Line { pts, width, color, dash, closed, alpha } => {
                // krilla leaves out what has no size; a line that ends where it starts is a dot, its round caps.
                let dot = pts.first().filter(|p| pts.len() > 1 && pts.iter().all(|q| q == *p)).map(|p| [*p, (p.0 + 0.01, p.1)]);
                let pts = dot.as_ref().map_or(pts.as_slice(), |d| d.as_slice());
                let Some(path) = path(&[pts], *closed && dot.is_none()) else { continue };
                let dash = dash
                    .as_ref()
                    .filter(|d| !d.is_empty() && d.iter().all(|x| x.is_finite() && *x >= 0.0) && d.iter().sum::<f32>() > 0.0)
                    .map(|d| StrokeDash { array: d.clone(), offset: 0.0 });
                let join = if d.mitred(i) { LineJoin::Miter } else { LineJoin::Round };
                let (paint, opacity) = ink(*color, *alpha, opaque);
                surface.set_fill(None);
                surface.set_stroke(Some(Stroke {
                    paint,
                    width: if width.is_finite() { width.max(0.0) } else { 0.0 },
                    miter_limit: 10.0,
                    line_cap: LineCap::Round,
                    line_join: join,
                    opacity,
                    dash,
                }));
                surface.draw_path(&path);
            }
            Prim::Image { at, width, height, rgba, .. } => {
                let (Some(img), Some(size)) = (image(*width, *height, rgba, opaque), Size::from_wh(*width as f32, *height as f32)) else {
                    continue;
                };
                surface.push_transform(&Transform::from_translate(at.0, at.1));
                surface.draw_image(img, size);
                surface.pop();
            }
        }
    }
    for _ in 0..pushed {
        surface.pop();
    }
}

/// Hairlines on the paper, mm from its top left.
fn marks(surface: &mut Surface, marks: &[[P2; 2]]) {
    let mut pb = PathBuilder::new();
    for [a, b] in marks {
        pb.move_to((a.0 * PT) as f32, (a.1 * PT) as f32);
        pb.line_to((b.0 * PT) as f32, (b.1 * PT) as f32);
    }
    let Some(path) = pb.finish() else { return };
    surface.set_fill(None);
    surface.set_stroke(Some(Stroke { paint: colour(Rgb(0, 0, 0)).into(), width: 0.0, ..Stroke::default() }));
    surface.draw_path(&path);
}

/// The pages, each a drawing of `paper` mm, as a PDF file.
pub fn pdf(pages: &[(&Drawing, P2)]) -> Vec<u8> {
    let pages: Vec<Page> = pages.iter().map(|(drawing, paper)| Page::new(drawing, *paper)).collect();
    // An ordinary PDF of pages that can be drawn is always written.
    document(&pages, &Settings::default()).unwrap_or_default()
}

/// A date krilla writes, of seconds since 1970.
fn date(secs: u64) -> Option<DateTime> {
    let s = crate::files::utc(secs);
    let n = |a: usize, b: usize| s.get(a..b).and_then(|x| x.parse::<u8>().ok());
    let year = s.get(0..4).and_then(|x| x.parse::<u16>().ok())?;
    Some(DateTime::new(year).month(n(5, 7)?).day(n(8, 10)?).hour(n(11, 13)?).minute(n(14, 16)?).second(n(17, 19)?))
}

/// The pages as a PDF file written as `settings` asks, with a bookmark for each that has a title. Fails when the file
/// can't be what is asked (an archive it wouldn't pass as), saying why.
pub fn document(pages: &[Page], settings: &Settings) -> Result<Vec<u8>, String> {
    document_with(pages, settings, true)
}

/// [`document`], its content streams deflated or, for a test to read, left as text.
#[doc(hidden)]
pub fn document_with(pages: &[Page], settings: &Settings, compress: bool) -> Result<Vec<u8>, String> {
    let mut configuration = ConfigurationBuilder::new();
    match archival(settings.archive) {
        Some(a) => configuration = configuration.with_archival_validator(a),
        None => configuration = configuration.with_version(pdf_version(settings.version)),
    }
    let configuration = configuration.finish().map_err(|e| format!("the PDF can't be written so: {e:?}"))?;
    let mut doc = Document::new_with(SerializeSettings {
        compress_content_streams: compress,
        enable_tagging: false,
        configuration,
        ..SerializeSettings::default()
    });
    let opaque = settings.archive == Archive::A1b;
    let mut outline = Outline::new();
    for (index, page) in pages.iter().enumerate() {
        let (w, h) = ((page.paper.0 * PT) as f32, (page.paper.1 * PT) as f32);
        let Some(size) = PageSettings::from_wh(w, h) else {
            return Err(format!("a page of {:.1} × {:.1} mm can't be printed", page.paper.0, page.paper.1));
        };
        let mut p = doc.start_page_with(size);
        let mut surface = p.surface();
        match &page.picture {
            Some((pw, ph, rgba)) => {
                if let (Some(img), Some(size)) = (image(*pw, *ph, rgba, true), Size::from_wh(w, h)) {
                    surface.draw_image(img, size);
                }
            }
            None => draw(&mut surface, page.drawing, page.place, opaque),
        }
        marks(&mut surface, &page.marks);
        surface.finish();
        p.finish();
        if let Some(title) = &page.title {
            let to = krilla::destination::XyzDestination::new(index, Point::from_xy(0.0, 0.0));
            outline.push_child(OutlineNode::new(title.chars().take(256).collect(), to));
        }
    }
    doc.set_outline(outline);
    let title = settings.title.clone().or_else(|| pages.iter().find_map(|p| p.title.clone()));
    let mut metadata = Metadata::new().creator("BIMCraft".to_string()).producer(format!("BIMCraft {}", env!("CARGO_PKG_VERSION")));
    let given = |s: &Option<String>| s.as_ref().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    if let Some(t) = given(&title) {
        metadata = metadata.title(t);
    }
    if let Some(a) = given(&settings.author) {
        metadata = metadata.authors(vec![a]);
    }
    if let Some(s) = given(&settings.subject) {
        metadata = metadata.description(s);
    }
    let keywords: Vec<String> = settings.keywords.iter().map(|k| k.trim().to_string()).filter(|k| !k.is_empty()).collect();
    if !keywords.is_empty() {
        metadata = metadata.keywords(keywords);
    }
    // An archive is dated (PDF/A-1 needs it): 1970 unless the settings say when, so the same drawing is the same file.
    let created = settings.created.or_else(|| (settings.archive != Archive::None).then_some(0));
    if let Some(d) = created.and_then(date) {
        metadata = metadata.creation_date(d);
    }
    doc.set_metadata(metadata);
    doc.finish().map_err(|e| match e {
        krilla::error::KrillaError::Validation(errors) => {
            let why: Vec<String> = errors.iter().take(5).map(|(e, _)| format!("{e:?}")).collect();
            format!("the file wouldn't be {}: {}", settings.archive.label(), why.join("; "))
        }
        e => format!("the PDF couldn't be written: {e:?}"),
    })
}

/// A one-page file of `d` on `paper`, its content streams left as text: what the tests read.
#[doc(hidden)]
pub fn contents(d: &Drawing, paper: P2) -> (String, Vec<u8>) {
    let bytes = document_with(&[Page::new(d, paper)], &Settings::default(), false).unwrap_or_default();
    (String::from_utf8_lossy(&bytes).into_owned(), bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A drawing of one square, `alpha` opaque, filled by `rule`.
    fn square(alpha: u8, rule: Rule) -> Drawing {
        let mut d = Drawing::new(crate::prim::View { angle: 0.0, scale: 1.0, cx: 0.0, cy: 0.0, width: 100, height: 100 });
        let ring = vec![(10.0, 10.0), (60.0, 10.0), (60.0, 60.0), (10.0, 60.0)];
        d.push(Prim::Fill { rings: vec![ring], color: Rgb(255, 0, 0), rule, alpha });
        d
    }

    /// Whether `text` has a line that is `op` alone: a content stream's operator without operands.
    fn paints(text: &str, op: &str) -> bool {
        text.lines().any(|l| l == op)
    }

    #[test]
    fn a_see_through_fill_prints_see_through() {
        let (text, _) = contents(&square(128, Rule::NonZero), P2(100.0, 100.0));
        assert!(text.contains("ExtGState"), "{text}");
        let after = text.split("/ca ").nth(1).unwrap();
        let ca: f32 = after.split(|c: char| !(c.is_ascii_digit() || c == '.')).next().unwrap().parse().unwrap();
        assert!((ca - 0.5).abs() < 0.01, "{ca}");
        assert!(paints(&text, "f"), "{text}");
        // One all there asks for no opacity, and an even-odd one is filled so.
        let (text, _) = contents(&square(OPAQUE, Rule::EvenOdd), P2(100.0, 100.0));
        assert!(!text.contains("/ca ") && paints(&text, "f*"), "{text}");
    }

    #[test]
    fn a_fill_with_no_alpha_is_not_printed() {
        let mut d = square(0, Rule::NonZero);
        d.push(Prim::Line { pts: vec![(0.0, 0.0), (50.0, 50.0)], width: 2.0, color: Rgb(0, 0, 0), dash: None, closed: false, alpha: 0 });
        let (text, _) = contents(&d, P2(100.0, 100.0));
        assert!(text.starts_with("%PDF-"), "{text}");
        assert!(!["f", "f*", "S"].iter().any(|op| paints(&text, op)), "{text}");
    }

    #[test]
    fn a_line_that_ends_where_it_starts_prints_as_a_dot() {
        let mut d = square(0, Rule::NonZero);
        d.push(Prim::line(vec![(20.0, 20.0), (20.0, 20.0)], 4.0, Rgb(0, 0, 0), None, false));
        let (text, _) = contents(&d, P2(100.0, 100.0));
        assert!(paints(&text, "S"), "{text}");
    }

    #[test]
    fn an_archive_with_nothing_see_through_takes_a_see_through_fill_laid_on_white() {
        let d = square(128, Rule::NonZero);
        let settings = Settings { archive: Archive::A1b, ..Settings::default() };
        let file = || document_with(&[Page::new(&d, P2(100.0, 100.0))], &settings, false);
        let bytes = file().unwrap();
        assert!(bytes.starts_with(b"%PDF-1.4"));
        assert!(!String::from_utf8_lossy(&bytes).contains("/ca "));
        assert_eq!(bytes, file().unwrap(), "no clock in it: the same drawing is the same file");
    }
}
