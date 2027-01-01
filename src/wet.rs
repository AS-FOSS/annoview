//! The settled part of the pen stroke being drawn, kept in small textures. A frame then draws
//! only the part that can still change, however long the stroke is.

use gtk::cairo::{Context, Format, ImageSurface};
use gtk::prelude::*;
use gtk::{gdk, glib, graphene};
use std::collections::BTreeMap;

/// Side of a tile in device px.
const SIDE: i32 = 256;

#[derive(Default)]
pub struct Wet {
    /// Scale, origin and device scale the tiles were painted for.
    view: Option<[f64; 4]>,
    /// The last curve of the path that is in the tiles.
    pub done: usize,
    tiles: BTreeMap<(i32, i32), (ImageSurface, Option<gdk::Texture>)>,
}

impl Wet {
    /// Forgets the tiles when the view is not the one they were painted for.
    pub fn look(&mut self, view: [f64; 4]) {
        if self.view != Some(view) {
            *self = Wet { view: Some(view), ..Wet::default() };
        }
    }

    /// Runs `paint` on every tile under `area`, which is in widget px. The context it gets is in
    /// widget px too.
    pub fn paint(&mut self, area: (f64, f64, f64, f64), paint: impl Fn(&Context)) {
        let Some([.., device]) = self.view else { return };
        let tile = |v: f64| (v * device / SIDE as f64).floor() as i32;
        for ty in tile(area.1)..=tile(area.3) {
            for tx in tile(area.0)..=tile(area.2) {
                let (surface, texture) = self.tiles.entry((tx, ty)).or_insert_with(|| {
                    (ImageSurface::create(Format::ARgb32, SIDE, SIDE).expect("tile"), None)
                });
                *texture = None;
                let cr = Context::new(surface).expect("context");
                cr.translate(-(tx * SIDE) as f64, -(ty * SIDE) as f64);
                cr.scale(device, device);
                paint(&cr);
            }
        }
    }

    pub fn append(&mut self, snap: &gtk::Snapshot) {
        let Some([.., device]) = self.view else { return };
        let side = SIDE as f64 / device;
        for (&(tx, ty), (surface, texture)) in &mut self.tiles {
            let texture = texture.get_or_insert_with(|| {
                surface.flush();
                let stride = surface.stride() as usize;
                let mut data = Vec::new();
                let _ = surface.with_data(|d| data = d.to_vec());
                let bytes = glib::Bytes::from_owned(data);
                gdk::MemoryTexture::new(SIDE, SIDE, gdk::MemoryFormat::B8g8r8a8Premultiplied, &bytes, stride).upcast()
            });
            let at = graphene::Rect::new((tx as f64 * side) as f32, (ty as f64 * side) as f32, side as f32, side as f32);
            snap.append_texture(&*texture, &at);
        }
    }
}
