//! Realistic: the 3D view as the building will look, a style of the window's own beside the project's three. A renderer of
//! light outside the window makes its pictures, from the feed it is given (`light.rs`): the page that hosts the window has it
//! ([`BimApp::offer_realistic`]), and one that hasn't is never shown the style.
//!
//! The window says which eye it wants a picture by, numbered ([`BimApp::realistic_eye`]), and is given the picture with that
//! number. It shows it in place of its own, and draws all else (what is selected, the grips, dimensions, levels) by the same
//! eye, not by where the hand has it by now: nothing lies beside what it belongs to, however long a picture took.
//!
//! The style is not kept in the project: another person, a sheet and a file see the view's own visual style as it was.

use std::collections::VecDeque;

use bimcraft_core::view3d::Camera;
use eframe::wgpu;
use egui::{Rect, TextureId, pos2};
use serde_json::{Value, json};

use crate::{BimApp, Sheet};

/// Eyes remembered for the pictures still to come.
const EYES: usize = 240;
/// Where a parallel view is looked at from, mm before what it looks at: beyond any building and what stands round it.
const FAR: f64 = 1_000_000.0;

#[derive(Default)]
pub(crate) struct Realistic {
    /// The page has a renderer.
    pub(crate) offered: bool,
    pub(crate) on: bool,
    /// Turned on or off since the page last asked.
    turned: Option<bool>,
    /// The eyes pictures were wanted by, the newest last, each with its number.
    eyes: VecDeque<(u32, Camera)>,
    picture: Option<Picture>,
}

/// The picture on screen, on the window's own card.
struct Picture {
    id: TextureId,
    texture: wgpu::Texture,
    size: (u32, u32),
    by: Camera,
}

/// What lies under the view's own lines: the picture, where of it the window's corners are (0 to 1 over it; past that its edge is
/// drawn out), and the eye it is by, at the window's size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Under {
    pub(crate) id: TextureId,
    pub(crate) uv: Rect,
    pub(crate) by: Camera,
}

/// How a picture of `size` px by eye `by` lies in a window of `now` px. One made before the window had this size stays in the
/// middle as it was, where the eye still has everything, until one of this size is there. (A picture's height is what its eye
/// saw from foot to head, whatever its px.)
fn lies((w, h): (u32, u32), by: Camera, size: (u32, u32)) -> (Rect, Camera) {
    let of = |now: u32, its: f32| 0.5 * now as f32 / its.max(1.0);
    let high = by.height as f32;
    let (x, y) = (of(w, high * size.0 as f32 / size.1.max(1) as f32), of(h, high));
    (Rect::from_min_max(pos2(0.5 - x, 0.5 - y), pos2(0.5 + x, 0.5 + y)), Camera { width: w, height: h, ..by })
}

impl Realistic {
    /// What to show under the lines in a window of `now` px: none before the first picture.
    pub(crate) fn under(&self, now: (u32, u32)) -> Option<Under> {
        let p = self.picture.as_ref().filter(|_| self.on)?;
        let (uv, by) = lies(now, p.by, p.size);
        Some(Under { id: p.id, uv, by })
    }

    /// The 3D view stands at `cam`: a picture is wanted by it. What to show now, and the eye that is of: the last picture there
    /// is; none, and the view's own until one comes.
    pub(crate) fn stand(&mut self, cam: Camera) -> Option<Under> {
        if !self.on {
            return None;
        }
        if self.eyes.back().is_none_or(|(_, c)| *c != cam) {
            let n = self.eyes.back().map_or(1, |(n, _)| n.wrapping_add(1));
            self.eyes.push_back((n, cam));
            if self.eyes.len() > EYES {
                self.eyes.pop_front();
            }
        }
        self.under((cam.width, cam.height))
    }

    fn turn(&mut self, on: bool) {
        if self.on == on {
            return;
        }
        (self.on, self.turned) = (on, Some(on));
        self.eyes.clear();
    }
}

impl BimApp {
    /// The page has a renderer of light, or has none any more: whether Realistic is among the visual styles.
    pub fn offer_realistic(&mut self, offered: bool) {
        self.realistic.offered = offered;
        if !offered {
            self.set_realistic(false);
        }
    }

    /// The page has Visualise, where a shot is framed: a camera view's own ways of doing that (Walk, flying, the thirds, the lens, the
    /// exposure and the perspective's correction) are not shown, and it is moved as the default 3D view is. Its frame stays, and
    /// what a camera has set stays set.
    pub fn visualise_here(&mut self, here: bool) {
        self.visualise = here;
        if here {
            (self.orbit.walk, self.orbit.fly, self.orbit.thirds, self.orbit.safe_frame) = (false, None, false, true);
        }
        self.orbit.redraw();
    }

    pub(crate) fn set_realistic(&mut self, on: bool) {
        self.realistic.turn(on && self.realistic.offered);
        if !self.realistic.on {
            self.drop_picture();
        }
        // Drawn anew: with what is selected alone over the picture, or whole.
        self.orbit.redraw();
    }

    /// Whether Realistic was turned on or off since the last call.
    pub fn take_realistic_turned(&mut self) -> Option<bool> {
        self.realistic.turned.take()
    }

    /// The eye the 3D view wants a picture by, while it shows and is Realistic: its number `n`, the `view` it is of (none for the
    /// default), the picture's `size` in px, where the eye is, what is ahead of it and up (mm, z up; ways are unit vectors),
    /// and how much it sees: the `focal` length in px, or for a parallel view the picture's height in mm, `flat`. `shift`:
    /// where what is ahead shows, px right and down of the picture's middle.
    pub fn realistic_eye(&self) -> Option<Value> {
        if !self.realistic.on || self.sheet != Sheet::View3D {
            return None;
        }
        let (n, c) = self.realistic.eyes.back()?;
        let (back, _, up) = c.axes();
        let eye = c.eye().unwrap_or_else(|| std::array::from_fn(|i| c.target[i] + back[i] * FAR));
        Some(json!({
            "n": n, "view": self.orbit.of_view(), "size": [c.width, c.height],
            "eye": eye, "ahead": back.map(|v| -v), "up": up,
            "focal": c.eye_distance().map(|d| d * c.scale),
            "flat": c.lens.is_none().then(|| f64::from(c.height) / c.scale.max(1e-12)),
            "shift": c.shift,
        }))
    }

    /// The picture made by eye `n`, `size` px: `send` puts it on the window's card, in the texture it is given. False where the
    /// window has no use for it: the style is off, the eye is long gone, or there is no card.
    pub fn realistic_picture(&mut self, n: u32, size: (u32, u32), send: impl FnOnce(&wgpu::Queue, &wgpu::Texture)) -> bool {
        let r = &mut self.realistic;
        let Some((_, by)) = r.eyes.iter().find(|(k, _)| *k == n).copied().filter(|_| r.on) else { return false };
        let Some(state) = &self.card.state else { return false };
        if size.0 == 0 || size.1 == 0 || size.0.max(size.1) > state.device.limits().max_texture_dimension_2d {
            return false;
        }
        if r.picture.as_ref().is_none_or(|p| p.size != size) {
            let texture = state.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("bimcraft-3d-realistic"),
                size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                // (An outside picture is drawn into it, not copied byte by byte.)
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            let mut renderer = state.renderer.write();
            let id = match &r.picture {
                Some(p) => {
                    renderer.update_egui_texture_from_wgpu_texture(&state.device, &view, wgpu::FilterMode::Linear, p.id);
                    p.id
                }
                None => renderer.register_native_texture(&state.device, &view, wgpu::FilterMode::Linear),
            };
            r.picture = Some(Picture { id, texture, size, by });
        }
        if let Some(p) = &mut r.picture {
            send(&state.queue, &p.texture);
            p.by = by;
        }
        true
    }

    fn drop_picture(&mut self) {
        if let (Some(p), Some(state)) = (self.realistic.picture.take(), &self.card.state) {
            state.renderer.write().free_texture(&p.id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cam(azimuth: f64) -> Camera {
        Camera { azimuth, elevation: 20.0, scale: 0.1, target: [0.0; 3], width: 800, height: 600, lens: None, shift: [0.0; 2], clip: None }
    }

    #[test]
    fn a_picture_stays_where_its_eye_has_everything_until_one_of_the_windows_size_is_there() {
        let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        assert_eq!(lies((800, 600), cam(5.0), (800, 600)), (whole, cam(5.0)));
        // The window drawn 200 px wider: 100 more on either side of the same picture, whose edge is drawn out there.
        let (uv, by) = lies((1000, 600), cam(5.0), (800, 600));
        assert_eq!((uv, by), (Rect::from_min_max(pos2(-0.125, 0.0), pos2(1.125, 1.0)), Camera { width: 1000, ..cam(5.0) }));
        let p = [3000.0, -2000.0, 1000.0];
        let ((x, y, _), (a, b, _)) = (cam(5.0).project(p), by.project(p));
        assert!((a - x - 100.0).abs() < 1e-9 && (b - y).abs() < 1e-9, "{x} {y}, {a} {b}");
        // One the renderer still made at the old size, by an eye of the new: what it saw from foot to head fills the height.
        let (uv, _) = lies((1000, 600), Camera { width: 1000, ..cam(5.0) }, (400, 300));
        assert_eq!(uv, Rect::from_min_max(pos2(-0.125, 0.0), pos2(1.125, 1.0)));
    }

    #[test]
    fn an_eye_is_wanted_once_however_often_the_view_is_drawn_and_only_while_the_style_is_on() {
        let mut r = Realistic { offered: true, ..Realistic::default() };
        assert_eq!(r.stand(cam(0.0)), None);
        assert!(r.eyes.is_empty());
        r.turn(true);
        assert_eq!(r.turned, Some(true));
        for a in [0.0, 0.0, 10.0, 10.0, 0.0] {
            r.stand(cam(a));
        }
        assert_eq!(r.eyes.iter().map(|(n, c)| (*n, c.azimuth)).collect::<Vec<_>>(), [(1, 0.0), (2, 10.0), (3, 0.0)]);
        for a in 0..1000 {
            r.stand(cam(f64::from(a) / 10.0));
        }
        assert_eq!(r.eyes.len(), EYES);
        r.turn(false);
        assert!(r.eyes.is_empty());
    }
}
