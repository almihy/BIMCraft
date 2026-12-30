//! A comment's picture ([`BimApp::comment_picture`]): the view drawn with that comment and no other, photographed by the
//! window, cropped round it and made a PNG ([`picture`]). Until the photograph arrives every frame leaves the others out, as
//! which frame is taken differs: the same one on the desktop, the next in a browser.

use egui::{ColorImage, Context, Event, Popup, Pos2, Rect, UserData, Vec2, ViewportCommand, vec2};

use bimcraft_core::raster::rgb_png;

use crate::BimApp;

/// The least of the canvas a picture shows, in points.
const LEAST: Vec2 = vec2(480.0, 320.0);
/// The most pixels on a picture's long side.
const LONGEST: usize = 1600;
/// The most bytes a picture takes.
const HEAVIEST: usize = 3_000_000;
/// How long a photograph is waited for, in seconds: a hidden tab draws no frames.
const WAIT: f64 = 2.0;

/// What a screenshot asked of the window is known by.
struct Shot(u64);

/// The picture asked for.
#[derive(Clone, Debug)]
pub(super) struct Asked {
    /// The comment's id.
    id: String,
    ticket: u64,
    /// When it is given up, from its first frame on.
    until: Option<f64>,
    /// The view the last frame drew it on, and what of the screen it took.
    framed: Option<(Rect, Rect)>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Pictures {
    asked: Option<Asked>,
    tickets: u64,
    answers: Vec<(u64, Option<Vec<u8>>)>,
}

impl Pictures {
    fn answer(&mut self, png: Option<Vec<u8>>) {
        if let Some(asked) = self.asked.take() {
            self.answers.push((asked.ticket, png));
        }
    }
}

/// `image`, the window's whole canvas of `screen` points, cropped round `around` within `view` (both in points): a third of
/// its larger side on each side, at least [`LEAST`], never beyond the view, at most [`LONGEST`] pixels on the long side and
/// [`HEAVIEST`] bytes. None when there is nothing of it to crop.
pub(crate) fn picture(image: &ColorImage, screen: Vec2, view: Rect, around: Rect) -> Option<Vec<u8>> {
    let view = view.intersect(Rect::from_min_size(Pos2::ZERO, screen));
    if !(view.is_positive() && view.intersects(around)) {
        return None;
    }
    let margin = around.size().max_elem() / 3.0;
    let size = (around.size() + Vec2::splat(2.0 * margin)).max(LEAST).min(view.size());
    let corner = (around.center() - size / 2.0).min(view.max - size).max(view.min);
    // Pixels a point, as the picture that came has them.
    let [wide, high] = image.size;
    let k = wide as f32 / screen.x;
    let px = |v: f32, most: usize| ((v * k).round().max(0.0) as usize).min(most);
    let (left, top) = (px(corner.x, wide), px(corner.y, high));
    let (w, h) = (px(corner.x + size.x, wide) - left, px(corner.y + size.y, high) - top);
    if w == 0 || h == 0 {
        return None;
    }
    let mut long = w.max(h).min(LONGEST);
    while long > 0 {
        let scaled = |side: usize| (side * long / w.max(h)).max(1);
        let (to_w, to_h) = (scaled(w), scaled(h));
        let rgb = shrunk(image, [left, top, w, h], [to_w, to_h])?;
        let png = rgb_png(u32::try_from(to_w).ok()?, u32::try_from(to_h).ok()?, &rgb).ok()?;
        if png.len() <= HEAVIEST {
            return Some(png);
        }
        long = long * 3 / 4;
    }
    None
}

/// The pixels of `image`'s box `[left, top, width, height]` as `[width, height]` of RGB, no larger: each the mean of those it
/// stands for.
fn shrunk(image: &ColorImage, [left, top, w, h]: [usize; 4], [to_w, to_h]: [usize; 2]) -> Option<Vec<u8>> {
    let wide = image.size[0];
    let mut rgb = Vec::with_capacity(to_w * to_h * 3);
    for y in 0..to_h {
        let rows = top + y * h / to_h..top + (y + 1) * h / to_h;
        for x in 0..to_w {
            let columns = left + x * w / to_w..left + (x + 1) * w / to_w;
            let (mut sum, mut n) = ([0u32; 3], 0u32);
            for row in rows.clone() {
                for pixel in image.pixels.get(row * wide + columns.start..row * wide + columns.end)? {
                    let [r, g, b, _] = pixel.to_array();
                    sum = [sum[0] + u32::from(r), sum[1] + u32::from(g), sum[2] + u32::from(b)];
                    n += 1;
                }
            }
            rgb.extend(sum.map(|s| (s / n.max(1)) as u8));
        }
    }
    Some(rgb)
}

impl BimApp {
    /// Asks for a picture of comment `id` on the view shown, answered by [`BimApp::take_comment_pictures`] with the ticket
    /// given. One asked for before and not yet taken is answered with none.
    pub fn comment_picture(&mut self, id: &str) -> u64 {
        // The view it is on, not one that shows its pin too, as the 3D view does a plan's.
        let on_view = self.view_key().is_some_and(|key| self.comments.list.iter().any(|c| c.id == id && c.place.view.is(&key)));
        let pictures = &mut self.comments.pictures;
        pictures.answer(None);
        pictures.tickets += 1;
        let ticket = pictures.tickets;
        if on_view {
            pictures.asked = Some(Asked { id: id.to_string(), ticket, until: None, framed: None });
        } else {
            pictures.answers.push((ticket, None));
        }
        ticket
    }

    /// Answers the picture `ticket` asked for with none, if it is still waited for.
    pub fn give_up_comment_picture(&mut self, ticket: u64) {
        if self.comments.pictures.asked.as_ref().is_some_and(|a| a.ticket == ticket) {
            self.comments.pictures.answer(None);
        }
    }

    /// The pictures answered since the last call, in order: each ticket with its PNG, or none.
    pub fn take_comment_pictures(&mut self) -> Vec<(u64, Option<Vec<u8>>)> {
        std::mem::take(&mut self.comments.pictures.answers)
    }

    /// Whether a comment is being photographed.
    pub(crate) fn photographing(&self) -> bool {
        self.pictured().is_some()
    }

    /// The comment being photographed: the frames until its photograph arrives draw no other.
    pub(super) fn pictured(&self) -> Option<&str> {
        self.comments.pictures.asked.as_ref().map(|a| a.id.as_str())
    }

    /// Takes down where the comment being photographed was drawn: `around`, on the view in `view`.
    pub(super) fn frame_picture(&mut self, view: Rect, around: Rect) {
        if let Some(asked) = self.comments.pictures.asked.as_mut().filter(|_| !self.passive) {
            let around = asked.framed.filter(|(v, _)| *v == view).map_or(around, |(_, a)| a.union(around));
            asked.framed = Some((view, around));
        }
    }

    /// Before a frame draws: asks the window for the photograph, or makes the picture of the one that came, which shows what
    /// the last frame drew.
    pub(crate) fn picture_frame(&mut self, ctx: &Context) {
        let Some(asked) = self.comments.pictures.asked.as_mut() else { return };
        let ticket = asked.ticket;
        let image = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                Event::Screenshot { user_data, image, .. } => {
                    let shot = user_data.data.as_ref()?.downcast_ref::<Shot>()?;
                    (shot.0 == ticket).then(|| image.clone())
                }
                _ => None,
            })
        });
        if let Some(image) = image {
            let screen = ctx.viewport_rect().max.to_vec2();
            let png = asked.framed.and_then(|(view, around)| picture(&image, screen, view, around));
            return self.comments.pictures.answer(png);
        }
        let now = ctx.input(|i| i.time);
        if asked.until.is_none() {
            // A menu left open would be over the view.
            Popup::close_all(ctx);
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(UserData::new(Shot(ticket))));
        }
        if now >= *asked.until.get_or_insert(now + WAIT) {
            return self.comments.pictures.answer(None);
        }
        asked.framed = None;
        ctx.request_repaint();
    }
}
