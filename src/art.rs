//! Vector pictures, drawn by the CPU once at the size they are needed and
//! kept as textures. `assets/art.bin` is recorded from the web game's own
//! drawing code by `tools/record-art.mjs`, so both versions look the same.

use eframe::egui::{self, Color32, Rect, TextureHandle, TextureOptions, Vec2};
use std::collections::HashMap;
use tiny_skia::{
    BlendMode, Color, FillRule, GradientStop, LineCap, LineJoin, LinearGradient, Mask, Paint,
    PathBuilder, Pixmap, Point, RadialGradient, Shader, SpreadMode, Stroke, Transform,
};

struct Picture {
    /// origin and size in the units it was drawn in
    area: Rect,
    from: usize,
    to: usize,
}

pub struct Art {
    raw: Vec<u8>,
    pictures: HashMap<String, Picture>,
    ready: HashMap<(String, u32), TextureHandle>,
}

struct Reader<'a> {
    b: &'a [u8],
    i: usize,
}

impl Reader<'_> {
    fn u8(&mut self) -> u8 {
        self.i += 1;
        self.b.get(self.i - 1).copied().unwrap_or(0)
    }
    fn u16(&mut self) -> u16 {
        u16::from_le_bytes([self.u8(), self.u8()])
    }
    fn co(&mut self) -> f32 {
        self.u16() as i16 as f32 / 16.0
    }
    fn f32(&mut self) -> f32 {
        f32::from_le_bytes([self.u8(), self.u8(), self.u8(), self.u8()])
    }
    fn path(&mut self) -> Option<tiny_skia::Path> {
        let mut p = PathBuilder::new();
        for _ in 0..self.u16() {
            match self.u8() {
                0 => p.move_to(self.co(), self.co()),
                1 => p.line_to(self.co(), self.co()),
                2 => p.quad_to(self.co(), self.co(), self.co(), self.co()),
                3 => p.cubic_to(self.co(), self.co(), self.co(), self.co(), self.co(), self.co()),
                _ => p.close(),
            }
        }
        p.finish()
    }
    fn colour(&mut self, alpha: f32) -> Color {
        let (r, g, b, a) = (self.u8(), self.u8(), self.u8(), self.u8());
        let mut c = Color::from_rgba8(r, g, b, a);
        c.apply_opacity(alpha);
        c
    }
    fn paint(&mut self) -> Paint<'static> {
        let alpha = self.u8() as f32 / 255.0;
        let blend_mode = if self.u8() == 1 { BlendMode::SourceAtop } else { BlendMode::SourceOver };
        let shader = match self.u8() {
            0 => Shader::SolidColor(self.colour(alpha)),
            kind => {
                let a = Point::from_xy(self.co(), self.co());
                let (b, r) = if kind == 1 {
                    (Point::from_xy(self.co(), self.co()), 0.0)
                } else {
                    (a, self.co())
                };
                let mut last = Color::TRANSPARENT;
                let stops: Vec<GradientStop> = (0..self.u8())
                    .map(|_| {
                        let at = self.u8() as f32 / 255.0;
                        last = self.colour(alpha);
                        GradientStop::new(at, last)
                    })
                    .collect();
                let made = if kind == 1 {
                    LinearGradient::new(a, b, stops, SpreadMode::Pad, Transform::identity())
                } else {
                    RadialGradient::new(a, b, r, stops, SpreadMode::Pad, Transform::identity())
                };
                made.unwrap_or(Shader::SolidColor(last))
            }
        };
        Paint { shader, blend_mode, anti_alias: true, force_hq_pipeline: false }
    }
}

impl Art {
    pub fn new() -> Self {
        let raw = miniz_oxide::inflate::decompress_to_vec(include_bytes!("../assets/art.bin"))
            .expect("the bundled artwork unpacks");
        let mut r = Reader { b: &raw, i: 0 };
        let mut pictures = HashMap::new();
        for _ in 0..r.u16() {
            let n = r.u8() as usize;
            let name = String::from_utf8_lossy(&raw[r.i..r.i + n]).into_owned();
            r.i += n;
            let min = egui::pos2(r.f32(), r.f32());
            let area = Rect::from_min_size(min, Vec2::new(r.f32(), r.f32()));
            let len = u32::from_le_bytes([r.u8(), r.u8(), r.u8(), r.u8()]) as usize;
            pictures.insert(name, Picture { area, from: r.i, to: r.i + len });
            r.i += len;
        }
        Art { raw, pictures, ready: HashMap::new() }
    }

    pub fn area(&self, name: &str) -> Rect {
        self.pictures[name].area
    }

    /// Draw a picture at `scale` pixels per unit.
    fn render(&self, name: &str, scale: f32) -> Pixmap {
        let p = &self.pictures[name];
        let px = |v: f32| ((v * scale).ceil() as u32).clamp(1, 8192);
        let mut out = Pixmap::new(px(p.area.width()), px(p.area.height())).expect("a sane size");
        let mut r = Reader { b: &self.raw[p.from..p.to], i: 0 };
        let base = Transform::from_scale(scale, scale);
        let mut at = base;
        let mut clip: Option<Mask> = None;
        let mut saved: Vec<Option<Mask>> = Vec::new();
        loop {
            match r.u8() {
                0 => return out,
                1 => {
                    let (path, paint) = (r.path(), r.paint());
                    if let Some(path) = path {
                        out.fill_path(&path, &paint, FillRule::Winding, at, clip.as_ref());
                    }
                }
                2 => {
                    let (path, paint) = (r.path(), r.paint());
                    let stroke = Stroke {
                        width: r.f32(),
                        line_cap: [LineCap::Butt, LineCap::Round, LineCap::Square][r.u8() as usize % 3],
                        line_join: [LineJoin::Miter, LineJoin::Round, LineJoin::Bevel][r.u8() as usize % 3],
                        ..Stroke::default()
                    };
                    if let Some(path) = path {
                        out.stroke_path(&path, &paint, &stroke, at, clip.as_ref());
                    }
                }
                3 => {
                    if let Some(path) = r.path() {
                        match &mut clip {
                            Some(m) => m.intersect_path(&path, FillRule::Winding, true, at),
                            None => {
                                let mut m = Mask::new(out.width(), out.height()).expect("a sane size");
                                m.fill_path(&path, FillRule::Winding, true, at);
                                clip = Some(m);
                            }
                        }
                    }
                }
                4 => {
                    let m = Transform::from_row(r.f32(), r.f32(), r.f32(), r.f32(), r.f32(), r.f32());
                    at = base.pre_concat(m);
                }
                5 => saved.push(clip.clone()),
                6 => clip = saved.pop().flatten(),
                op => unreachable!("artwork instruction {op}"),
            }
        }
    }

    /// The texture of a picture for a screen that shows it at `scale` pixels
    /// per unit. Scales are stepped so a resize does not redraw everything.
    pub fn texture(&mut self, ctx: &egui::Context, name: &str, scale: f32) -> egui::TextureId {
        let step = (scale * 4.0).ceil().clamp(1.0, 24.0) as u32;
        if let Some(t) = self.ready.get(&(name.to_string(), step)) {
            return t.id();
        }
        let pic = self.render(name, step as f32 / 4.0);
        let img = egui::ColorImage {
            size: [pic.width() as usize, pic.height() as usize],
            pixels: pic
                .pixels()
                .iter()
                .map(|p| Color32::from_rgba_premultiplied(p.red(), p.green(), p.blue(), p.alpha()))
                .collect(),
        };
        let t = ctx.load_texture(name, img, TextureOptions::LINEAR);
        let id = t.id();
        self.ready.insert((name.to_string(), step), t);
        id
    }

    /// Let go of textures whose name does not pass, to give memory back.
    pub fn keep(&mut self, pass: impl Fn(&str) -> bool) {
        self.ready.retain(|(n, _), _| pass(n));
    }

    /// Paint a one-colour picture (an icon) tinted, filling `rect`.
    pub fn icon(&mut self, p: &egui::Painter, name: &str, rect: Rect, tint: Color32) {
        let k = rect.width() / self.area(name).width() * p.ctx().pixels_per_point();
        let id = self.texture(p.ctx(), name, k);
        p.image(id, rect, Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), tint);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_picture_draws_something() {
        let a = Art::new();
        assert!(a.pictures.len() > 190);
        let t = std::time::Instant::now();
        for name in a.pictures.keys() {
            let p = a.render(name, 0.5);
            assert!(p.pixels().iter().any(|p| p.alpha() > 0), "{name} is blank");
        }
        println!("all pictures at half size: {:?}", t.elapsed());
        if let Ok(dir) = std::env::var("DK_ART") {
            for n in ["sky3", "near0", "near1", "near8", "boat1.0", "ghost.2", "head.3", "neck", "port", "whale.1", "flock.3", "i-folders", "logo", "far6"] {
                let t = std::time::Instant::now();
                let p = a.render(n, 2.0);
                println!("{n} {:?}", t.elapsed());
                p.save_png(format!("{dir}/{n}.png")).unwrap();
            }
        }
    }
}
