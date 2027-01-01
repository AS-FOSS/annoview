//! The image as GPU textures. A large image is split into tiles, so that an edit uploads only
//! what it changed and no texture is larger than the GPU takes.

use gtk::cairo::ImageSurface;
use gtk::prelude::*;
use gtk::{gdk, glib, graphene, gsk};

/// Images up to this side length are one texture.
const WHOLE: i32 = 2048;
const TILE: i32 = 1024;
/// Each tile carries this much of its neighbours, so scaled edges leave no seam.
const PAD: i32 = 16;

/// Where the image is on screen: the origin and size of the widget in widget px, and the scale.
pub struct View {
    pub origin: (f64, f64),
    pub scale: f64,
    pub size: (f64, f64),
    pub device: f64,
    pub filter: gsk::ScalingFilter,
}

#[derive(Default)]
pub struct Tiles {
    w: i32,
    h: i32,
    side: i32,
    pad: i32,
    cols: i32,
    textures: Vec<Option<gdk::Texture>>,
}

fn upload(surface: &mut ImageSurface, x: i32, y: i32, w: i32, h: i32) -> gdk::Texture {
    surface.flush();
    let stride = surface.stride() as usize;
    let mut data = Vec::new();
    let _ = surface.with_data(|d| {
        if (x, y) == (0, 0) && w as usize * 4 == stride {
            data = d[..stride * h as usize].to_vec();
        } else {
            data.reserve_exact(w as usize * h as usize * 4);
            for row in y..y + h {
                let from = row as usize * stride + x as usize * 4;
                data.extend_from_slice(&d[from..from + w as usize * 4]);
            }
        }
    });
    let bytes = glib::Bytes::from_owned(data);
    gdk::MemoryTexture::new(w, h, gdk::MemoryFormat::B8g8r8a8Premultiplied, &bytes, w as usize * 4).upcast()
}

impl Tiles {
    /// Drops every texture, for a new image of `w` x `h`.
    pub fn reset(&mut self, w: i32, h: i32) {
        let whole = w <= WHOLE && h <= WHOLE;
        let (side, pad) = if whole { (w.max(h).max(1), 0) } else { (TILE, PAD) };
        let cols = (w + side - 1) / side;
        let rows = (h + side - 1) / side;
        *self = Tiles { w, h, side, pad, cols, textures: vec![None; (cols * rows) as usize] };
    }

    /// Drops the textures that show any of the rectangle.
    pub fn changed(&mut self, x: i32, y: i32, w: i32, h: i32) {
        for (i, t) in self.textures.iter_mut().enumerate() {
            let (cx, cy) = (i as i32 % self.cols * self.side, i as i32 / self.cols * self.side);
            let hit = |at: i32, from: i32, len: i32| at - self.pad < from + len && from < at + self.side + self.pad;
            if hit(cx, x, w) && hit(cy, y, h) {
                *t = None;
            }
        }
    }

    /// Draws the tiles that are on screen, with the image at `origin` and `scale`.
    pub fn append(&mut self, snap: &gtk::Snapshot, surface: &mut ImageSurface, view: &View) {
        let View { origin, scale, size, device, filter } = *view;
        let rect = |x0: f64, y0: f64, x1: f64, y1: f64| {
            graphene::Rect::new(x0 as f32, y0 as f32, (x1 - x0) as f32, (y1 - y0) as f32)
        };
        // Tile edges are put on whole device pixels, which two tiles share exactly.
        let edge = |o: f64, px: i32| ((o + px as f64 * scale) * device).round() / device;
        for i in 0..self.textures.len() {
            let (cx, cy) = (i as i32 % self.cols * self.side, i as i32 / self.cols * self.side);
            let (cx1, cy1) = ((cx + self.side).min(self.w), (cy + self.side).min(self.h));
            let (x0, y0, x1, y1) = (edge(origin.0, cx), edge(origin.1, cy), edge(origin.0, cx1), edge(origin.1, cy1));
            if x1 <= 0.0 || y1 <= 0.0 || x0 >= size.0 || y0 >= size.1 {
                continue;
            }
            let (px, py) = ((cx - self.pad).max(0), (cy - self.pad).max(0));
            let (pw, ph) = ((cx1 + self.pad).min(self.w) - px, (cy1 + self.pad).min(self.h) - py);
            let texture = self.textures[i].get_or_insert_with(|| upload(surface, px, py, pw, ph));
            let (tx, ty) = (origin.0 + px as f64 * scale, origin.1 + py as f64 * scale);
            let full = rect(tx, ty, tx + pw as f64 * scale, ty + ph as f64 * scale);
            if self.pad == 0 {
                snap.append_scaled_texture(texture, filter, &full);
                continue;
            }
            snap.push_clip(&rect(x0, y0, x1, y1));
            snap.append_scaled_texture(texture, filter, &full);
            snap.pop();
        }
    }
}
