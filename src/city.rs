//! The 3D reading of a folder: a treemap standing up. Every block's footprint
//! is its size, folders are terraces their contents stand on, and height is
//! either size again or age.
//!
//! Blocks come back already in painter's order (far to near) for one of the
//! four view quadrants, so a client only has to project and fill them. The
//! treemap is cut guillotine-style, which makes that order exact.

use crate::scan::Store;
use crate::treemap::{squarify, SLOT_FREE, SLOT_UNKNOWN};
use serde::Serialize;

/// Longer side of the ground plate, in world units.
pub const PLATE: f32 = 1000.0;
pub const TERRACE: f32 = 5.0;
const MAX_H: f64 = 300.0;
/// Depth of the name strip on a top-level folder.
pub const SIGN: f64 = 23.0;
const BUDGET: usize = 9_000;

#[derive(Serialize, Clone)]
pub struct Block {
    pub i: u32,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// height of the ground it stands on, and its own height
    pub b: f32,
    pub e: f32,
    pub s: u8,
    /// 0 file, 1 folder, 2 merged small items, 3 free, 4 unknown, 5 terrace
    pub d: u8,
    pub p: u8,
    pub n: String,
    pub z: u64,
    pub t: u32,
    pub m: i64,
}

#[derive(Clone, Copy, PartialEq)]
pub enum HeightBy {
    Size,
    Age,
}

struct Ctx<'a> {
    store: &'a Store,
    near_x: bool,
    near_y: bool,
    min_side: f64,
    height: HeightBy,
    now: i64,
}

/// `near` bit 0: the viewer is on the +x side; bit 1: on the +y side.
pub fn layout(
    store: &Store,
    root: u32,
    aspect: f64,
    near: u8,
    height: HeightBy,
    now: i64,
    extras: &[(String, u64, u8, u8)],
) -> Vec<Block> {
    let aspect = aspect.clamp(0.4, 2.5);
    let plate = PLATE as f64;
    let (w, h) = if aspect >= 1.0 { (plate, plate / aspect) } else { (plate * aspect, plate) };
    let mut c = Ctx { store, near_x: near & 1 != 0, near_y: near & 2 != 0, min_side: 7.0, height, now };
    loop {
        let mut out = Vec::new();
        let r = [-w / 2.0, -h / 2.0, w, h];
        let extras: Vec<_> = extras.iter().filter(|e| e.1 > 0).collect();
        let own = store.nodes[root as usize].size;
        if extras.is_empty() {
            c.folder(root, r, 0, root, &mut out);
        } else {
            let mut items: Vec<(Option<&(String, u64, u8, u8)>, f64)> =
                extras.iter().map(|e| (Some(*e), e.1 as f64)).collect();
            if own > 0 {
                items.push((None, own as f64));
            }
            items.sort_by(|a, b| b.1.total_cmp(&a.1));
            let sizes: Vec<f64> = items.iter().map(|i| i.1).collect();
            for (k, q) in c.place(&sizes, r) {
                match items[k].0 {
                    None => c.folder(root, q, 0, root, &mut out),
                    Some((label, bytes, slot, kind)) => {
                        debug_assert!(*slot == SLOT_FREE || *slot == SLOT_UNKNOWN);
                        out.push(block(root, q, 0.0, TERRACE, *slot, *kind, 0, label.clone(), *bytes, root, 0))
                    }
                }
            }
        }
        if out.len() <= BUDGET || c.min_side > 60.0 {
            return out;
        }
        c.min_side *= 1.35;
    }
}

#[allow(clippy::too_many_arguments)]
fn block(i: u32, r: [f64; 4], b: f32, e: f32, s: u8, d: u8, p: u8, n: String, z: u64, t: u32, m: i64) -> Block {
    Block { i, x: r[0] as f32, y: r[1] as f32, w: r[2] as f32, h: r[3] as f32, b, e, s, d, p, n, z, t, m }
}

impl Ctx<'_> {
    /// Squarify, then walk the cuts so whatever is farther comes first.
    fn place(&self, sizes: &[f64], r: [f64; 4]) -> Vec<(usize, [f64; 4])> {
        let (rects, strips) = squarify(sizes, r[0], r[1], r[2], r[3]);
        let mut far = Vec::with_capacity(sizes.len());
        let mut near: Vec<Vec<usize>> = Vec::new();
        for (from, to, across) in strips {
            // `across`: a strip along the top (items run in x, the rest is at
            // larger y); otherwise a column on the left (the reverse)
            let (item_axis_near, strip_is_far) =
                if across { (self.near_x, self.near_y) } else { (self.near_y, self.near_x) };
            let mut ix: Vec<usize> = (from..to).collect();
            if !item_axis_near {
                ix.reverse();
            }
            if strip_is_far {
                far.extend(ix);
            } else {
                near.push(ix);
            }
        }
        far.extend(near.into_iter().rev().flatten());
        far.into_iter().map(|k| (k, [rects[k].0, rects[k].1, rects[k].2, rects[k].3])).collect()
    }

    fn rise(&self, r: [f64; 4], mtime: i64) -> f32 {
        let side = (r[2] * r[3]).max(0.0).sqrt();
        match self.height {
            // footprint already follows size, so this makes near-cubes: the
            // eye reads one bigger thing, not a flat slab or a needle
            HeightBy::Size => (side * 0.9).clamp(1.5, MAX_H) as f32,
            HeightBy::Age => {
                let years = ((self.now - mtime).max(0) as f64 / (365.0 * 86_400.0)).min(4.0);
                (2.0 + if mtime > 0 { years * 45.0 } else { 0.0 }) as f32
            }
        }
    }

    fn folder(&self, id: u32, r: [f64; 4], depth: u8, top: u32, out: &mut Vec<Block>) {
        let s = self.store;
        let n = &s.nodes[id as usize];
        let base = depth.min(10) as f32 * TERRACE;
        out.push(block(id, r, base, TERRACE, s.slot(id), 5, depth, s.name(id).to_string(), n.size, top, n.mtime));
        let pad = (r[2].min(r[3]) * 0.03).clamp(0.4, 4.0);
        // folders on the ground floor get a strip along the top for their name
        let sign = if depth == 1 && r[2] > 70.0 && r[3] > 48.0 { SIGN - pad } else { 0.0 };
        let r = [r[0] + pad, r[1] + pad + sign, r[2] - 2.0 * pad, r[3] - 2.0 * pad - sign];
        let base = base + TERRACE;
        let mut kids: Vec<(u32, u64)> = (n.first_child..n.first_child + n.child_count)
            .filter(|c| s.nodes[*c as usize].alive && s.nodes[*c as usize].size > 0)
            .map(|c| (c, s.nodes[c as usize].size))
            .collect();
        if kids.is_empty() || r[2] <= 0.0 || r[3] <= 0.0 {
            return;
        }
        kids.sort_unstable_by_key(|k| std::cmp::Reverse(k.1));
        let total: u64 = kids.iter().map(|k| k.1).sum();
        let scale = r[2] * r[3] / total as f64;
        let min_area = self.min_side * self.min_side * 0.35;
        let cut = kids.iter().position(|k| (k.1 as f64) * scale < min_area).unwrap_or(kids.len());
        // one leftover is still itself, not "1 small item"
        let cut = if kids.len() - cut <= 1 { kids.len() } else { cut };
        let mut sizes: Vec<f64> = kids[..cut].iter().map(|k| k.1 as f64).collect();
        let rest: u64 = kids[cut..].iter().map(|k| k.1).sum();
        if rest > 0 {
            sizes.push(rest as f64);
        }
        for (k, q) in self.place(&sizes, r) {
            if q[2] < 0.3 || q[3] < 0.3 {
                continue;
            }
            let g = (q[2].min(q[3]) * 0.06).min(1.2);
            let inset = [q[0] + g, q[1] + g, q[2] - 2.0 * g, q[3] - 2.0 * g];
            if k == cut {
                let label = format!("{} small items", kids.len() - cut);
                let t = if depth == 0 { id } else { top };
                out.push(block(id, inset, base, 1.5, crate::treemap::SLOT_SMALL, 2, depth, label, rest, t, n.mtime));
                continue;
            }
            let cid = kids[k].0;
            let c = &s.nodes[cid as usize];
            let t = if depth == 0 { cid } else { top };
            if c.is_dir && q[2] >= self.min_side * 1.6 && q[3] >= self.min_side * 1.6 && depth < 40 {
                self.folder(cid, inset, depth + 1, t, out);
            } else {
                let e = self.rise(q, c.mtime);
                out.push(block(cid, inset, base, e, s.slot(cid), c.is_dir as u8, depth, s.name(cid).to_string(), c.size, t, c.mtime));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::{flatten, FlattenMeta, LocalNode};

    fn tree(seed: &mut u64, depth: u32) -> LocalNode {
        fn next(seed: &mut u64) -> u64 {
            *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            *seed >> 33
        }
        let n = 2 + next(seed) % 9;
        let mut kids = Vec::new();
        for k in 0..n {
            if depth < 4 && next(seed) % 3 == 0 {
                kids.push(tree(seed, depth + 1));
            } else {
                let size = 1 + next(seed) % 1_000_000;
                kids.push(LocalNode { name: format!("{k}.mp4").into(), own: 0, size, files: 1, is_dir: false, mtime: 1, subdirs: 0, children: vec![] });
            }
        }
        let size = kids.iter().map(|k| k.size).sum();
        LocalNode { name: "d".into(), own: 0, size, files: 1, is_dir: true, mtime: 1, subdirs: 0, children: kids }
    }

    #[test]
    fn nothing_far_is_painted_over_something_near() {
        for start in 1..12u64 {
            let mut seed = start * 7919;
            let meta = FlattenMeta {
                root_path: "/".into(), elapsed_ms: 0, generation: 1, errors: 0, skipped: 0,
                multi: false, is_volume: true, volumes: vec![],
            };
            let s = flatten(tree(&mut seed, 0), meta);
            let extras = vec![("Free space".to_string(), s.nodes[0].size / 2, SLOT_FREE, 3u8)];
            for near in 0..4u8 {
                let b: Vec<Block> = layout(&s, 0, 1.4, near, HeightBy::Size, 0, &extras)
                    .into_iter()
                    .filter(|b| b.d != 5)
                    .collect();
                assert!(b.len() > 5);
                let (nx, ny) = (near & 1 != 0, near & 2 != 0);
                const E: f32 = 0.01;
                for i in 0..b.len() {
                    for j in i + 1..b.len() {
                        let (a, c) = (&b[i], &b[j]); // c is painted after a
                        // is c wholly farther along x / y than a? nearer?
                        let lo_x = c.x + c.w <= a.x + E;
                        let hi_x = c.x + E >= a.x + a.w;
                        let lo_y = c.y + c.h <= a.y + E;
                        let hi_y = c.y + E >= a.y + a.h;
                        let (fx, gx) = if nx { (lo_x, hi_x) } else { (hi_x, lo_x) };
                        let (fy, gy) = if ny { (lo_y, hi_y) } else { (hi_y, lo_y) };
                        assert!(lo_x || hi_x || lo_y || hi_y, "blocks overlap");
                        assert!(!((fx && !gy) || (fy && !gx)), "near={near}: {} hides {}", c.n, a.n);
                    }
                }
            }
        }
    }
}
