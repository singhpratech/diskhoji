//! The Seeker's Voyage in the native window: menus, input and painting.
//! The rules are in `sim`, the pictures come from `crate::art`. The browser
//! version is docs/voyage.js; keep the two in step.

pub mod sim;

use crate::art::Art;
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontFamily, FontId, Mesh, Pos2, Rect, Rounding, Stroke, TextureId};
use sim::{Entity, Event, Gift, Kind, Mode, Sim, BX, DEEP, HULL, LEVELS};
use std::f32::consts::{PI, TAU};

const W: f32 = sim::W as f32;
const H: f32 = sim::H as f32;
const SEA: f32 = sim::SEA as f32;
const BOAT: f32 = BX as f32;
const SEAS: usize = LEVELS.len();
const SHEET: f32 = 1560.0;
const GOLD: Color32 = Color32::from_rgb(0xf0, 0xc3, 0x6a);
const INK: Color32 = Color32::from_rgb(0xf3, 0xf7, 0xf8);
const SOFT: Color32 = Color32::from_rgb(0xc4, 0xd3, 0xdc);
const MINT: Color32 = Color32::from_rgb(0x8f, 0xf0, 0xd8);
const ROSE: Color32 = Color32::from_rgb(0xff, 0x8a, 0x80);

const fn rgb(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}
/// top, horizon, sea, crest, light
const SKY: [[Color32; 5]; 10] = [
    [rgb(0x0a1730), rgb(0x3b3a5e), rgb(0x0e2440), rgb(0x4f8fd0), rgb(0xf0c36a)],
    [rgb(0x12213f), rgb(0xa4533f), rgb(0x13304a), rgb(0xf0a868), rgb(0xffd08a)],
    [rgb(0x1a4468), rgb(0x8fc0cf), rgb(0x134a63), rgb(0xbfe6ee), rgb(0xfff3cf)],
    [rgb(0x0b2b3f), rgb(0x2f8c8c), rgb(0x0a3a49), rgb(0x6fd6c8), rgb(0xd9fff2)],
    [rgb(0x241a45), rgb(0x7a4a86), rgb(0x1d2350), rgb(0xb79af0), rgb(0xf3d9ff)],
    [rgb(0x12161f), rgb(0x3a4658), rgb(0x141d2b), rgb(0x8fa6c2), rgb(0xcfe0f5)],
    [rgb(0x27476a), rgb(0xc5dbe6), rgb(0x22506e), rgb(0xffffff), rgb(0xffffff)],
    [rgb(0x0a1715), rgb(0x2c5a4c), rgb(0x0b2622), rgb(0x7fd8b0), rgb(0xc9ffe5)],
    [rgb(0x1c0a10), rgb(0xa83a1e), rgb(0x2a1118), rgb(0xff9a4d), rgb(0xffb066)],
    [rgb(0x0a0a1c), rgb(0x5a1f3d), rgb(0x120f26), rgb(0xd0637f), rgb(0xff8fa3)],
];
/// name, colour, stars needed
const SAILS: [(&str, Color32, u32); 6] = [
    ("Canvas", rgb(0xb9c4d3), 0), ("Marigold", rgb(0xf0b13c), 3), ("Coral", rgb(0xec6f5e), 7),
    ("Lagoon", rgb(0x3fbfb0), 11), ("Violet", rgb(0x9a83ee), 16), ("Moonlight", rgb(0xffffff), 21),
];
const PORTS: [[f32; 2]; SEAS] = [[104., 246.], [243., 190.], [382., 238.], [521., 176.], [660., 230.], [799., 170.], [938., 214.]];

fn mix(a: Color32, b: Color32, f: f32) -> Color32 {
    let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * f).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}
/// lighter above zero, darker below
fn lit(c: Color32, f: f32) -> Color32 {
    if f > 0.0 { mix(c, Color32::WHITE, f) } else { mix(c, rgb(0x040a14), -f) }
}
fn fade(c: Color32, a: f32) -> Color32 {
    c.gamma_multiply(a.clamp(0.0, 1.0))
}
fn white(a: f32) -> Color32 {
    fade(Color32::WHITE, a)
}

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Log {
    stars: [[bool; 3]; SEAS],
    best: [u32; SEAS],
    endless: u32,
    sail: usize,
    /// yyyymmdd of the last daily voyage, its best, and days in a row
    day: u32,
    daily: u32,
    streak: u32,
}

#[derive(Clone, Copy, PartialEq)]
enum Screen { Map, Play, Pause, End }

struct Result {
    won: bool,
    stars: [bool; 3],
    record: bool,
    fathoms: u32,
    new_sail: Option<usize>,
}

struct Drop { x: f32, y: f32, vx: f32, vy: f32, life: f32, c: Color32, r: f32 }
struct Word { s: String, x: f32, y: f32, life: f32, c: Color32 }

#[derive(Clone, Copy)]
enum Press { Port(usize), Go(Mode), Sail(usize), Map, Resume, Pause, Again, Next }

pub struct Voyage {
    log: Log,
    screen: Screen,
    sim: Option<Sim>,
    /// ticks since the game opened, and when the last voyage ended
    t: u64,
    t0: u64,
    acc: f32,
    drops: Vec<Drop>,
    words: Vec<Word>,
    shake: f32,
    stop: u32,
    cur: usize,
    intro: u32,
    tilt: f32,
    result: Option<Result>,
    rnd: u32,
    buttons: Vec<(Rect, Press)>,
    sea_shown: usize,
    steer_down: bool,
}

fn log_path() -> std::path::PathBuf {
    crate::native::dirs_config().join("diskhoji-voyage.json")
}

/// yyyymmdd for a day `back` days ago
fn date(back: i64) -> u32 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let s: String = crate::scan::fmt_date(now - back * 86_400).chars().take(10).filter(char::is_ascii_digit).collect();
    s.parse().unwrap_or(20260101)
}

impl Voyage {
    pub fn new() -> Self {
        let mut log: Log = std::fs::read_to_string(log_path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        // a record from the game's first version still counts
        let old = std::fs::read_to_string(crate::native::dirs_config().join("diskhoji-voyage-best"));
        log.endless = log.endless.max(old.ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0));
        log.sail = log.sail.min(SAILS.len() - 1);
        let cur = log.stars.iter().position(|s| !s[0]).unwrap_or(SEAS - 1);
        Voyage {
            log, screen: Screen::Map, sim: None, t: 0, t0: 0, acc: 0.0, drops: Vec::new(), words: Vec::new(), shake: 0.0, stop: 0, cur,
            intro: 0, tilt: 0.0, result: None, rnd: 0x9e37, buttons: Vec::new(), sea_shown: 99, steer_down: false,
        }
    }
    fn save(&self) {
        let _ = std::fs::create_dir_all(crate::native::dirs_config());
        if let Ok(s) = serde_json::to_string(&self.log) {
            let _ = std::fs::write(log_path(), s);
        }
    }
    fn stars(&self) -> u32 {
        self.log.stars.iter().flatten().filter(|s| **s).count() as u32
    }
    fn open(&self, i: usize) -> bool {
        i == 0 || self.log.stars[i - 1][0]
    }
    fn rand(&mut self) -> f32 {
        self.rnd ^= self.rnd << 13;
        self.rnd ^= self.rnd >> 17;
        self.rnd ^= self.rnd << 5;
        (self.rnd >> 8) as f32 / (1 << 24) as f32
    }
    /// The window is closing or lost focus: stop the clock.
    pub fn anchor(&mut self) {
        if self.screen == Screen::Play {
            self.screen = Screen::Pause;
        }
    }
    fn begin(&mut self, m: Mode) {
        self.sim = Some(Sim::new(m));
        self.screen = Screen::Play;
        self.intro = 130;
        self.drops.clear();
        self.words.clear();
        self.acc = 0.0;
        self.tilt = 0.0;
    }
    fn sea(&self) -> usize {
        match &self.sim {
            Some(s) => match s.mode {
                Mode::Level(i) => LEVELS[i].look,
                _ => (s.x / 6000.0) as usize % 10,
            },
            None => LEVELS[self.cur].look,
        }
    }
    fn offset(&self) -> f32 {
        self.sim.as_ref().map_or(self.t as f32 * 1.5, |s| s.x as f32)
    }
    fn wave(&self, x: f32) -> f32 {
        let o = x as f64 + self.sim.as_ref().map_or(self.t as f64 * 1.5, |s| s.x);
        SEA + (3.5 * (o * 0.018 + self.t as f64 * 0.02).sin() + 2.0 * (o * 0.043).sin()) as f32
    }
    fn burst(&mut self, x: f32, y: f32, n: usize, c: Color32, v: f32) {
        for _ in 0..n {
            let (a, s) = (self.rand() * TAU, self.rand() * v);
            let r = 1.5 + self.rand() * 2.5;
            self.drops.push(Drop { x, y, vx: a.cos() * s - 2.0, vy: a.sin() * s - v * 0.5, life: 1.0, c, r });
        }
    }
    fn word(&mut self, s: impl Into<String>, y: f64, c: Color32) {
        self.words.push(Word { s: s.into(), x: BOAT + 20.0, y: SEA - y as f32, life: 1.0, c });
    }

    fn tick(&mut self, jump: bool, down: bool) {
        self.t += 1;
        self.shake *= 0.88;
        for p in &mut self.drops {
            p.x += p.vx;
            p.y += p.vy;
            p.vy += 0.22;
            p.life -= 0.028;
        }
        self.drops.retain(|p| p.life > 0.0);
        for p in &mut self.words {
            p.y -= 1.1;
            p.life -= 0.018;
        }
        self.words.retain(|p| p.life > 0.0);
        if self.screen != Screen::Play {
            return;
        }
        if self.stop > 0 {
            self.stop -= 1;
            return;
        }
        self.intro = self.intro.saturating_sub(1);
        let crest = SKY[self.sea()][3];
        let Some(sim) = &mut self.sim else { return };
        sim.step(jump, down);
        let (events, y, ended) = (std::mem::take(&mut sim.events), sim.y as f32, sim.end.is_some());
        let by = SEA - y;
        if y < -10.0 && self.t % 5 == 0 {
            let x = BOAT + self.rand() * 30.0;
            self.drops.push(Drop { x, y: by - 10.0, vx: -2.0, vy: -1.5, life: 0.8, c: white(0.6), r: 2.0 });
        }
        let at = |h: f64| SEA - h as f32;
        for e in events {
            match e {
                Event::Orb(z, h) => { self.burst(BOAT + 16.0, at(h), 7, GOLD, 3.0); self.word(format!("+{z}"), h + 22.0, GOLD) }
                Event::Harpoon(h) => { self.burst(BOAT + 16.0, at(h), 22, INK, 6.0); self.word("Direct hit", h + 26.0, INK); self.shake = 9.0; self.stop = 4 }
                Event::Power(g, h) => {
                    self.burst(BOAT, at(h), 16, MINT, 5.0);
                    let s = match g { Gift::Heart => "Hull patched", Gift::Shield => "Shield up", Gift::Magnet => "Magnet" };
                    self.word(s, h + 24.0, rgb(0xa8f5e2))
                }
                Event::Whale => { self.burst(BOAT, SEA - 20.0, 26, rgb(0xdff6ff), 7.0); self.word("Whale ride", 70.0, rgb(0xdff6ff)) }
                Event::Near(z, h) => self.word(format!("Close! +{z}"), h, rgb(0xffd9c9)),
                Event::Splash | Event::Dive => self.burst(BOAT, SEA, 12, crest, 4.0),
                Event::Jump => self.burst(BOAT - 14.0, by + 4.0, 6, white(0.75), 2.5),
                Event::Jump2 => self.burst(BOAT - 14.0, by + 4.0, 10, white(0.75), 2.5),
                Event::Hit => { self.burst(BOAT, by - 10.0, 26, rgb(0xff8a70), 7.0); self.shake = 14.0; self.stop = 7 }
                Event::Shielded => { self.burst(BOAT, by - 10.0, 22, MINT, 7.0); self.shake = 6.0 }
                Event::Won => for i in 0..5 {
                    self.burst(BOAT + i as f32 * 150.0, 160.0, 18, [GOLD, rgb(0xec6f5e), MINT, INK][i % 4], 7.0)
                },
            }
        }
        if ended {
            self.finish();
        }
    }

    fn finish(&mut self) {
        let Some(s) = &self.sim else { return };
        let won = s.end == Some(sim::End::Won);
        let mut r = Result { won, stars: s.stars(), record: false, fathoms: s.fathoms(), new_sail: None };
        let (mode, score) = (s.mode, s.score);
        match mode {
            Mode::Level(i) => {
                if won {
                    let before = self.stars();
                    for k in 0..3 {
                        self.log.stars[i][k] |= r.stars[k];
                    }
                    r.record = score > self.log.best[i];
                    self.log.best[i] = self.log.best[i].max(score);
                    let now = self.stars();
                    r.new_sail = SAILS.iter().position(|q| q.2 > before && q.2 <= now);
                }
            }
            Mode::Endless(_) => {
                r.record = r.fathoms > self.log.endless;
                self.log.endless = self.log.endless.max(r.fathoms);
            }
            Mode::Daily(d) => {
                if self.log.day != d {
                    self.log.streak = if self.log.day == date(1) { self.log.streak + 1 } else { 1 };
                    self.log.day = d;
                    self.log.daily = 0;
                }
                r.record = r.fathoms > self.log.daily;
                self.log.daily = self.log.daily.max(r.fathoms);
            }
        }
        self.result = Some(r);
        self.save();
        self.screen = Screen::End;
        self.t0 = self.t;
    }

    fn press(&mut self, p: Press) {
        match p {
            Press::Port(i) => {
                if self.cur == i && self.open(i) {
                    self.begin(Mode::Level(i));
                } else {
                    self.cur = i;
                }
            }
            Press::Go(m) => self.begin(m),
            Press::Sail(i) => {
                self.log.sail = i;
                self.save();
            }
            Press::Map => {
                if let Some(Mode::Level(i)) = self.sim.as_ref().map(|s| s.mode) {
                    let won = self.screen == Screen::End && self.result.as_ref().is_some_and(|r| r.won);
                    self.cur = if won && i < SEAS - 1 { i + 1 } else { i };
                }
                self.sim = None;
                self.screen = Screen::Map;
            }
            Press::Resume => self.screen = Screen::Play,
            Press::Pause => self.anchor(),
            Press::Again => {
                let fresh = self.endless_seed();
                if let Some(m) = self.sim.as_ref().map(|s| s.mode) {
                    self.begin(if let Mode::Endless(_) = m { fresh } else { m });
                }
            }
            Press::Next => {
                if let Some(Mode::Level(i)) = self.sim.as_ref().map(|s| s.mode) {
                    self.cur = (i + 1).min(SEAS - 1);
                    self.begin(Mode::Level(self.cur));
                }
            }
        }
    }
    fn endless_seed(&mut self) -> Mode {
        let ns = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.subsec_nanos());
        self.rnd ^= ns | 1;
        Mode::Endless((self.rand() * 2e9) as u32)
    }

    /// One frame inside `rect` (which should be 1040:440). True: close the game.
    pub fn frame(&mut self, ui: &mut egui::Ui, rect: Rect, art: &mut Art) -> bool {
        let id = ui.id().with("voyage");
        let resp = ui.interact(rect, id, egui::Sense::click_and_drag());
        ui.memory_mut(|m| {
            m.request_focus(id);
            m.set_focus_lock_filter(id, egui::EventFilter { tab: false, horizontal_arrows: true, vertical_arrows: true, escape: true });
        });
        let k = rect.width() / sim::W as f32;
        let (dt, focused) = ui.input(|i| (i.unstable_dt, i.focused));
        if !focused {
            self.anchor();
        }
        // buttons from the frame on screen, acted on the moment they go down
        let (hit, right, hover, held, held_right) = ui.input(|i| {
            let p = i.pointer.interact_pos();
            (i.pointer.primary_pressed().then_some(p).flatten(), i.pointer.secondary_pressed(), i.pointer.hover_pos(), i.pointer.primary_down(), i.pointer.secondary_down())
        });
        let find = |b: &[(Rect, Press)], p: Pos2| b.iter().rev().find(|b| b.0.contains(p)).map(|b| b.1);
        let mut on_button = false;
        if let Some(p) = hit.filter(|p| resp.rect.contains(*p)) {
            if let Some(b) = find(&self.buttons, p) {
                on_button = true;
                self.press(b);
            }
        }
        if right && self.screen == Screen::Play {
            self.steer_down = true;
        }
        if !held_right {
            self.steer_down = false;
        }
        if hover.is_some_and(|p| find(&self.buttons, p).is_some()) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        use egui::Key::*;
        let (jump_key, down_key, pressed): (bool, bool, Vec<egui::Key>) = ui.input(|i| {
            (
                i.key_down(Space) || i.key_down(ArrowUp) || i.key_down(W),
                i.key_down(ArrowDown) || i.key_down(S),
                i.events.iter().filter_map(|e| match e {
                    egui::Event::Key { key, pressed: true, repeat: false, .. } => Some(*key),
                    _ => None,
                }).collect(),
            )
        });
        let mut tapped = false;
        for key in pressed {
            match (self.screen, key) {
                (Screen::Play, P | Escape) => self.anchor(),
                (_, Escape) => return true,
                (Screen::Play | Screen::Pause, R) => self.press(Press::Again),
                (Screen::Play, Space | ArrowUp | W) => tapped = true,
                (Screen::Map, ArrowRight) => self.cur = (self.cur + 1).min(SEAS - 1),
                (Screen::Map, ArrowLeft) => self.cur = self.cur.saturating_sub(1),
                (Screen::Map, Space | Enter) if self.open(self.cur) => {
                    self.begin(Mode::Level(self.cur));
                    tapped = false;
                }
                (Screen::End, _) if self.t - self.t0 < 20 => {}
                (Screen::End, R) => self.press(Press::Again),
                (Screen::End | Screen::Pause, M) => self.press(Press::Map),
                (Screen::End | Screen::Pause, Space | Enter | P) => {
                    if let Some(b) = self.buttons.last().map(|b| b.1) {
                        self.press(b);
                    }
                }
                _ => {}
            }
        }
        // the press that chose a button or a sea must not also be a leap
        if on_button || self.intro == 130 {
            tapped = false;
        }
        let mouse = held && self.screen == Screen::Play && !on_button && hover.is_some_and(|p| resp.rect.contains(p) && find(&self.buttons, p).is_none());
        let jump = self.intro < 126 && (jump_key || mouse) || tapped;
        self.acc += dt.min(0.1);
        while self.acc >= 1.0 / 60.0 {
            self.tick(jump, down_key || self.steer_down);
            self.acc -= 1.0 / 60.0;
        }

        // pictures of seas out of sight give their memory back
        let sea = self.sea();
        if sea != self.sea_shown {
            self.sea_shown = sea;
            let own = sea.to_string();
            art.keep(|n| !["sky", "cloud", "far", "near"].iter().any(|s| n.strip_prefix(s).is_some_and(|r| r != own)));
        }
        let mut shift = vec2(0.0, 0.0);
        if self.shake > 0.3 && self.screen == Screen::Play {
            shift = vec2(self.rand() - 0.5, self.rand() - 0.5) * self.shake * k;
        }
        let p = ui.painter().with_clip_rect(rect);
        p.rect_filled(rect, 0.0, SKY[sea][2]);
        self.buttons.clear();
        let mut c = Canvas { p: p.clone(), o: rect.min + shift, k, art, t: self.t as f32 };
        if self.screen == Screen::Map {
            self.map(&mut c);
        } else {
            self.world(&mut c);
            c.o = rect.min;
            if self.screen == Screen::Play { self.hud(&mut c) } else { self.panel(&mut c) }
        }
        ui.ctx().request_repaint();
        false
    }

    // ---------- painting ----------

    fn back(&self, c: &mut Canvas) {
        let i = self.sea();
        c.pic(&format!("sky{i}"), 0.0, 0.0, 1.0);
        let t = self.t as f32;
        if ![2, 6].contains(&i) {
            for q in 0..16 {
                let q = q as f32;
                c.circ((q * 263.3) % W, (q * 71.9) % 170.0 + 10.0, 1.4, white((t * 0.035 + q * 2.1).sin().max(0.0) * 0.6));
            }
        }
        let o = self.offset() as f64;
        let cloud = match i { 5 => 0.96, 2 | 6 => 0.92, _ => 0.42 };
        for (name, speed, alpha) in [("cloud", 0.03, cloud), ("far", 0.07, 1.0), ("near", 0.19, 1.0)] {
            let x = -((o * speed) % SHEET as f64) as f32;
            for x in [x, x + SHEET] {
                if x < W {
                    c.pic(&format!("{name}{i}"), x, 0.0, alpha);
                }
            }
        }
    }

    fn water(&self, c: &mut Canvas) {
        let i = self.sea();
        let s = SKY[i];
        let (o, t) = (self.offset(), self.t as f32);
        let crest: Vec<f32> = (0..=174).map(|q| self.wave(q as f32 * 6.0)).collect();
        // body, shaded from the surface down
        let tone = [mix(s[2], s[1], 0.34), s[2], lit(s[2], -0.4), lit(s[2], -0.68)];
        let mut m = Mesh::default();
        for (q, y) in crest.iter().enumerate() {
            for (r, col) in tone.iter().enumerate() {
                let f = r as f32 / 3.0;
                m.colored_vertex(c.at(q as f32 * 6.0, y + (H - y) * f), fade(*col, 0.84));
            }
            if q > 0 {
                for r in 0..3u32 {
                    let a = (q as u32 - 1) * 4 + r;
                    m.add_triangle(a, a + 1, a + 4);
                    m.add_triangle(a + 1, a + 5, a + 4);
                }
            }
        }
        c.p.add(m);
        // moonlight on the water
        for q in 0..16 {
            let q = q as f32;
            let (y, w) = (SEA + 4.0 + q * 7.0, (15.0 + q * 3.4) * (1.0 + 0.35 * (t * 0.07 + q * 1.9).sin()));
            let x = W - 290.0 + 7.0 * (t * 0.045 + q * 1.3).sin();
            c.rr(x - w, y, w * 2.0, 2.2, 1.1, fade(lit(s[4], 0.25), if i == 5 { 0.12 } else { 0.5 } * (1.0 - q / 19.0)));
        }
        // shafts of light
        for q in 0..4 {
            let q = q as f32;
            let a = 0.1 + 0.05 * (t * 0.02 + q).sin();
            let x = (q * 330.0 - o * 0.35).rem_euclid(W + 300.0) - 150.0;
            let (top, low) = (fade(lit(s[3], 0.2), 0.75 * a), Color32::TRANSPARENT);
            c.quad([[x, SEA], [x + 46.0, SEA], [x - 14.0, H], [x - 120.0, H]], [top, top, low, low]);
        }
        for (d, speed, a) in [(26.0, 1.25, 0.28), (60.0, 1.6, 0.2), (92.0, 2.0, 0.15)] {
            let l = (0..=130).map(|q| { let x = q as f32 * 8.0; c.at(x, SEA + d + 4.0 * (((x + o * speed) as f64 * 0.016 + d as f64) as f32).sin()) }).collect();
            c.line(l, 2.0, fade(lit(s[3], 0.1), a));
        }
        for q in 0..30 {
            let f = q as f32;
            let x = (f * 131.0 - o * 0.86).rem_euclid(W + 60.0) - 40.0;
            let b = [s[3], GOLD, rgb(0x46b3a0)][q % 3];
            c.rr(x, SEA + 22.0 + (q * 37 % 88) as f32, 9.0 + (q % 4 * 5) as f32, 5.0, 1.5, fade(b, 0.4));
        }
        let l: Vec<Pos2> = crest.iter().enumerate().map(|(q, y)| c.at(q as f32 * 6.0, *y)).collect();
        c.line(l.clone(), 5.0, fade(s[3], 0.35));
        c.line(l, 2.0, lit(s[3], 0.45));
        for q in 0..26 {
            let f = q as f32;
            let x = (f * 83.0 - o).rem_euclid(W + 40.0) - 20.0;
            let a = (f * 5.0 + t * 0.05).sin();
            if a > 0.1 {
                c.rr(x, self.wave(x) - 1.5, 9.0 + (q % 5 * 3) as f32, 2.4, 1.2, white(a * 0.75));
            }
        }
        // weather
        if i == 5 {
            for q in 0..70 {
                let q = q as f32;
                let (x, y) = ((q * 97.3 - t * 9.0).rem_euclid(W + 90.0), (q * 61.7 + t * 17.0) % (SEA + 20.0));
                c.line(vec![c.at(x, y), c.at(x - 7.0, y + 19.0)], 1.3, fade(rgb(0xcdddf5), 0.34));
            }
        } else if i == 6 || i == 8 {
            let up = if i == 8 { -1.0 } else { 1.0 };
            for q in 0..44 {
                let f = q as f32;
                let x = (f * 71.3 - o * 0.5 - t * (1.0 + (q % 3) as f32 * 0.4) + 18.0 * (t * 0.02 + f).sin()).rem_euclid(W + 20.0);
                let y = (f * 53.9 + up * t * (0.7 + (q % 4) as f32 * 0.3)).rem_euclid(SEA);
                let col = if i == 8 { rgb(0xffb35a) } else { Color32::WHITE };
                c.circ(x, y, 1.0 + (q % 3) as f32 * 0.7, fade(col, 0.5 + 0.4 * (t * 0.08 + f).sin()));
            }
        }
    }

    fn boat(&self, c: &mut Canvas, y: f32, dive: f32, afloat: bool) {
        if afloat {
            for q in 0..5 {
                let q = q as f32;
                let x = BOAT - 40.0 - q * 17.0 - (c.t * 2.0 % 17.0);
                c.rr(x, self.wave(x) - 2.0, 15.0 - q * 2.0, 3.0, 1.5, white(0.55 - q * 0.1));
            }
        }
        let sail = self.log.sail;
        let name = if dive < 0.12 { format!("boat{sail}.{}", (c.t / 63.0 * 8.0) as u32 % 8) } else { format!("dive{sail}.{}", (dive * 4.0).round().clamp(1.0, 4.0) as u32) };
        c.put(&name, BOAT, y, 1.0, 1.0, self.tilt, 1.0);
    }

    fn thing(&self, c: &mut Canvas, s: &Sim, e: &Entity) {
        let x = s.sx(e) as f32;
        let gone = e.d == 1 && e.k != Kind::Whale || e.d == 2 && matches!(e.k, Kind::Orb | Kind::Harpoon | Kind::Power) && x > BOAT - 60.0;
        if gone || !(-190.0..=W + 190.0).contains(&x) {
            return;
        }
        let t = c.t;
        let sky = SKY[self.sea()];
        let (y, q, hw) = (self.wave(x), SEA - e.y as f32, e.w as f32 / 2.0);
        let ex = (e.x % 1000.0) as f32;
        let step = |n: u32, period: f32| (t / period * n as f32) as u32 % n;
        match e.k {
            Kind::Orb => c.put(&format!("orb.{}", ((t + ex * 0.3) / 70.0 * 12.0) as u32 % 12), x, q + 3.0 * (t * 0.08 + ex).sin(), 1.0, 1.0, 0.0, 1.0),
            Kind::Harpoon => c.pic_at("harpoon", x, q + 4.0 * (t * 0.09 + ex).sin()),
            Kind::Power => c.pic_at(match e.gift { Gift::Heart => "heart", Gift::Shield => "shield", Gift::Magnet => "magnet" }, x, q + 4.0 * (t * 0.07).sin()),
            Kind::Reef => {
                const SHAPES: [(f32, f32); 3] = [(34.0, 36.0), (40.0, 48.0), (36.0, 54.0)];
                let h = e.h as f32;
                let i = if h < 42.0 { 0 } else if h < 51.0 { 1 } else { 2 };
                c.put(&format!("reef{i}"), x, y, hw * 2.0 / SHAPES[i].0, h / SHAPES[i].1, 0.0, 1.0)
            }
            Kind::Berg => c.put("berg", x, y, hw / 28.0, e.h as f32 / 120.0, 0.0, 1.0),
            Kind::Flock => c.pic_at(&format!("flock.{}", step(13, 26.18)), x, SEA),
            Kind::Whale => c.pic_at(&format!("whale.{}", step(8, 41.9)), x, y + if e.d == 3 { 12.0 } else { 0.0 }),
            Kind::Whirl => {
                let y = SEA + 9.0;
                c.oval(x, y, hw + 18.0, 0.33, fade(rgb(0x01060c), 0.95), Color32::TRANSPARENT);
                for i in 0..9 {
                    let f = i as f32;
                    let (r, a) = ((hw + 14.0) * (1.0 - f * 0.095), t * (0.09 + f * 0.018) + f * 2.2);
                    let pts = (0..=22).map(|n| { let a = a + n as f32 / 22.0 * 3.7; c.at(x + r * a.cos(), y + r * 0.33 * a.sin()) }).collect();
                    c.line(pts, (5.5 - f * 0.4) * 0.6, if i % 3 > 0 { fade(lit(sky[3], 0.35), 0.8 - f * 0.05) } else { white(0.9) });
                }
            }
            Kind::Cloud => {
                c.glow(x, 60.0, 130.0, rgb(0xaebfff), 0.25 + 0.2 * (t * 0.5).sin().max(0.0));
                c.put("puffs", x, 0.0, hw / 80.0, 1.0, 0.0, 1.0);
                for n in 0..4 {
                    let f = n as f32;
                    let z = x - hw * 0.8 + f * hw * 0.53;
                    let seed = (t / 4.0).floor() * 3.0 + f;
                    let mut l = vec![c.at(z, 74.0)];
                    for v in (98..(SEA - 4.0) as i32).step_by(22) {
                        l.push(c.at(z + (v as f32 * 7.0 + seed).sin() * 13.0, v as f32));
                    }
                    l.push(c.at(z, SEA));
                    let a = 0.55 + 0.45 * (t * 0.5 + f * 2.0).sin();
                    c.line(l.clone(), 11.0, fade(rgb(0x8caaff), 0.4 * a));
                    c.line(l.clone(), 4.5, fade(rgb(0xffe96b), a));
                    c.line(l, 1.8, white(a));
                    c.glow(z, SEA, 24.0, rgb(0xfff3a0), 0.7 * a);
                }
            }
            Kind::Spark => {
                c.oval(x, SEA + 6.0, hw + 10.0, 17.0 / (hw + 10.0), fade(rgb(0xfff082), 0.75), Color32::TRANSPARENT);
                for n in 0..3 {
                    let f = n as f32;
                    let l: Vec<Pos2> = (0..=(hw * 2.0 / 9.0) as u32).map(|v| { let v = v as f32 * 9.0; c.at(x - hw + v, SEA - 3.0 + f * 4.0 + (v * 9.0 + (t / 3.0).floor() * 5.0 + f * 3.0).sin() * (12.0 - f * 3.0)) }).collect();
                    c.line(l.clone(), 8.0, fade(rgb(0x78aaff), 0.35));
                    c.line(l, 2.4, if n > 0 { rgb(0xffe96b) } else { Color32::WHITE });
                }
                for i in 0..4 {
                    let i = i as f32;
                    c.circ(x - hw + (i * 53.0 + t * 3.0) % (hw * 2.0), SEA - 10.0 - (t * 2.0 + i * 17.0) % 26.0, 1.8, rgb(0xfffbd0));
                }
            }
            Kind::Roof => c.pic_at("roof", x, 0.0),
            Kind::Ghost => c.put(&format!("ghost.{}", step(8, 89.8)), x, y, hw / 32.0, e.h as f32 / 63.0, 0.0, 1.0),
            Kind::Mine => {
                c.line(vec![c.at(x, q + 14.0), c.at(x, H)], 2.0, fade(rgb(0xb496aa), 0.4));
                c.glow(x, q, 38.0, rgb(0xff5f7e), 0.2 * (t * 0.12).sin().max(0.0));
                c.pic_at("mine", x, q)
            }
            Kind::Fire => {
                if x > BOAT - 20.0 {
                    let (land, a) = (e.y > 0.0, 0.5 + 0.3 * (t * 0.3).sin());
                    let col = fade(if land { rgb(0xffb05a) } else { MINT }, a);
                    let y = SEA + if land { 0.0 } else { 40.0 };
                    for r in [26.0f32, 13.0] {
                        let l = (0..=28).map(|n| { let a = n as f32 / 28.0 * TAU; c.at(x + r * a.cos(), y + r * 0.27 * a.sin()) }).collect();
                        c.line(l, 3.0, col);
                    }
                }
                c.pic_at(&format!("fire{}.{}", u8::from(!s.falling(e)), step(4, 15.7)), x, SEA - s.fy(e) as f32)
            }
            Kind::Spit => c.pic_at(&format!("spit.{}", step(4, 20.9)), x, q),
            Kind::Hump => c.put("hump", x, y, 1.0, e.h as f32 / 48.0, 0.0, 1.0),
        }
    }

    fn world(&mut self, c: &mut Canvas) {
        self.back(c);
        let Some(s) = self.sim.take() else { return };
        let t = c.t;
        let above = |k| matches!(k, Kind::Orb | Kind::Power | Kind::Harpoon | Kind::Mine | Kind::Whirl | Kind::Spark | Kind::Fire | Kind::Spit | Kind::Cloud | Kind::Flock | Kind::Roof);
        self.sim = Some(s);
        let s = self.sim.as_ref().unwrap();
        for e in s.things.iter().filter(|e| !above(e.k)) {
            self.thing(c, s, e);
        }
        let boss = s.level().is_some_and(|l| l.boss > 0);
        if let (true, Some(l)) = (boss, s.level()) {
            let gone = if s.end == Some(sim::End::Won) { (self.t - self.t0) as f32 * 2.0 } else { 0.0 };
            let (x, y) = (W - 96.0 + 10.0 * (t * 0.03).sin() + gone, SEA - 112.0 + 12.0 * (t * 0.045).sin() + gone);
            c.glow(x + 20.0, y, 210.0, rgb(0xff4f8a), 0.24);
            c.pic_at("neck", x, y);
            c.pic_at(&format!("head.{}", ((t * 0.05).sin().max(0.0) * 5.0).round() as u32), x, y);
            let left = 1.0 - s.harpoons as f32 / l.boss as f32;
            c.rr(W / 2.0 - 154.0, 16.0, 308.0, 18.0, 9.0, fade(rgb(0x06040e), 0.7));
            if left > 0.0 {
                c.rr(W / 2.0 - 150.0, 20.0, 300.0 * left, 10.0, 5.0, rgb(0xe2527f));
            }
            c.txt("Leviathan", W / 2.0, 48.0, 15.0, INK, Align2::CENTER_CENTER, true);
        } else if let Some(l) = s.level() {
            let x = (BX + l.len - s.x) as f32;
            if x < W + 460.0 {
                let a = 0.3 + 0.2 * (0.5 + 0.5 * (t * 0.04).sin());
                let (n, f) = (fade(rgb(0xffe196), 0.9 * a), Color32::TRANSPARENT);
                c.quad([[x, SEA - 153.0], [x, SEA - 151.0], [x - 420.0, SEA - 60.0], [x - 420.0, SEA - 222.0]], [n, n, f, f]);
                c.pic_at("port", x, SEA);
            }
        }
        let aim = if s.air > 0 { (s.vy as f32 * 0.03).clamp(-0.4, 0.4) } else if s.y < -4.0 { 0.08 } else { 0.03 * (t * 0.07).sin() };
        let dive = (-s.y / DEEP).clamp(0.0, 1.0) as f32;
        let calm = s.air == 0 && s.y >= -4.0;
        let by = SEA - s.y as f32 + if calm { self.wave(BOAT) - SEA } else { 0.0 };
        let seen = !(s.safe > 0 && s.safe / 5 % 2 == 1) && s.end != Some(sim::End::Sunk);
        let shield = s.shield;
        if seen && dive < 0.25 {
            self.boat(c, by, dive, calm);
        }
        self.water(c);
        if seen && dive >= 0.25 {
            self.boat(c, by, dive, false);
        }
        if shield {
            c.p.circle_stroke(c.at(BOAT + 4.0, by - 22.0), 54.0 * c.k, Stroke::new(3.0 * c.k, fade(MINT, 0.7)));
        }
        for e in s.things.iter().filter(|e| above(e.k)) {
            self.thing(c, s, e);
        }
        if s.level().is_some_and(|l| l.look == 7) {
            c.fog(BOAT + 60.0, by, 150.0, 760.0, fade(rgb(0xa0d2be), 0.6));
        }
        for d in &self.drops {
            c.circ(d.x, d.y, d.r, fade(d.c, d.life));
        }
        for w in &self.words {
            c.txt(&w.s, w.x, w.y, 19.0, fade(w.c, w.life * 2.0), Align2::CENTER_CENTER, true);
        }
        self.tilt += (aim - self.tilt) * 0.2;
    }

    fn button(&mut self, c: &Canvas, r: [f32; 4], s: &str, on: bool, p: Press) {
        let rect = Rect::from_min_size(c.at(r[0], r[1]), vec2(r[2], r[3]) * c.k);
        self.buttons.push((rect, p));
        c.rr(r[0], r[1], r[2], r[3], r[3] / 2.0, if on { GOLD } else { fade(rgb(0x08121c), 0.62) });
        if !on {
            c.p.rect_stroke(rect, r[3] / 2.0 * c.k, Stroke::new(1.5 * c.k, white(0.35)));
        }
        c.txt(s, r[0] + r[2] / 2.0, r[1] + r[3] / 2.0, 17.0, if on { rgb(0x1b1304) } else { INK }, Align2::CENTER_CENTER, true);
    }

    fn map(&mut self, c: &mut Canvas) {
        self.back(c);
        self.water(c);
        let t = c.t;
        let mid = Align2::CENTER_CENTER;
        c.rr(0.0, 0.0, W, H, 0.0, fade(rgb(0x050c14), 0.34));
        c.txt("The Seeker's Voyage", 34.0, 40.0, 30.0, GOLD, Align2::LEFT_CENTER, true);
        c.star(W - 128.0, 38.0, 13.0, true);
        c.txt(&format!("{} of {}", self.stars(), SEAS * 3), W - 108.0, 39.0, 19.0, INK, Align2::LEFT_CENTER, true);
        let mut route = Vec::new();
        for w in PORTS.windows(2) {
            let (a, b) = (w[0], w[1]);
            for i in 0..16 {
                let f = i as f32 / 16.0;
                let s = f * f * (3.0 - 2.0 * f);
                route.push(c.at(a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * s));
            }
        }
        c.p.extend(egui::Shape::dashed_line(&route, Stroke::new(4.0 * c.k, fade(GOLD, 0.65)), 9.0 * c.k, 7.0 * c.k));
        for (i, [x, y]) in PORTS.into_iter().enumerate() {
            let open = self.open(i);
            if i == self.cur {
                c.circ(x, y, 44.0, fade(GOLD, 0.3 + 0.15 * (t * 0.08).sin()));
            }
            c.circ(x, y, 32.0, if i == self.cur { GOLD } else { white(0.55) });
            c.circ(x, y, 28.0, if open { SKY[LEVELS[i].look][1] } else { rgb(0x26323f) });
            if open {
                c.txt(&(i + 1).to_string(), x, y + 1.0, 24.0, Color32::WHITE, mid, true);
            } else {
                let grey = rgb(0x8496a5);
                c.rr(x - 9.0, y - 3.0, 18.0, 14.0, 3.0, grey);
                let l = (0..=12).map(|n| { let a = PI + n as f32 / 12.0 * PI; c.at(x + 6.0 * a.cos(), y - 4.0 + 6.0 * a.sin()) }).collect();
                c.line(l, 3.5, grey);
            }
            for k in 0..3 {
                c.star(x - 19.0 + k as f32 * 19.0, y + 45.0, 8.0, self.log.stars[i][k]);
            }
            self.buttons.push((Rect::from_min_size(c.at(x - 40.0, y - 40.0), vec2(80.0, 100.0) * c.k), Press::Port(i)));
        }
        let (open, l) = (self.open(self.cur), &LEVELS[self.cur]);
        c.rr(30.0, 322.0, 470.0, 96.0, 16.0, fade(rgb(0x060e16), 0.8));
        c.txt(l.name, 52.0, 348.0, 23.0, INK, Align2::LEFT_CENTER, true);
        let tip = if open { l.tip.to_string() } else { format!("Finish {} to open this sea.", LEVELS[self.cur - 1].name) };
        c.txt(&tip, 52.0, 376.0, 16.0, SOFT, Align2::LEFT_CENTER, false);
        let best = self.log.best[self.cur];
        let note = if best > 0 { format!("Best {best} bytes") } else if open { "Not sailed yet".into() } else { String::new() };
        c.txt(&note, 52.0, 400.0, 14.5, rgb(0x9fb4c0), Align2::LEFT_CENTER, false);
        if open {
            self.button(c, [372.0, 334.0, 112.0, 44.0], "Set sail", true, Press::Go(Mode::Level(self.cur)));
        }
        let seed = self.endless_seed();
        self.button(c, [520.0, 322.0, 242.0, 44.0], &format!("Endless, best {}", self.log.endless), false, Press::Go(seed));
        let today = date(0);
        let label = if self.log.day == today { format!("Today's voyage, {}", self.log.daily) } else { "Today's voyage".into() };
        self.button(c, [776.0, 322.0, 234.0, 44.0], &label, false, Press::Go(Mode::Daily(today)));
        c.txt("Sail", 524.0, 395.0, 16.0, SOFT, Align2::LEFT_CENTER, true);
        for (i, (_, col, need)) in SAILS.iter().enumerate() {
            let x = 580.0 + i as f32 * 46.0;
            let ok = self.stars() >= *need;
            if self.log.sail == i {
                c.circ(x, 395.0, 20.0, GOLD);
            }
            c.circ(x, 395.0, 16.0, if ok { *col } else { rgb(0x2a3746) });
            if ok {
                self.buttons.push((Rect::from_center_size(c.at(x, 395.0), vec2(44.0, 44.0) * c.k), Press::Sail(i)));
            } else {
                c.txt(&need.to_string(), x, 395.0, 13.0, rgb(0xa9bac6), mid, true);
            }
        }
        if self.log.streak > 1 && (self.log.day == today || self.log.day == date(1)) {
            c.txt(&format!("{} days in a row", self.log.streak), 1008.0, 396.0, 16.0, GOLD, Align2::RIGHT_CENTER, true);
        }
    }

    fn hud(&mut self, c: &mut Canvas) {
        let Some(s) = &self.sim else { return };
        let (mid, right, left) = (Align2::CENTER_CENTER, Align2::RIGHT_CENTER, Align2::LEFT_CENTER);
        for i in 0..HULL {
            let x = 36.0 + i as f32 * 30.0;
            c.heart(x, 34.0, if i < s.hull { ROSE } else { mix(ROSE, SKY[self.sea()][0], 0.75) });
        }
        if s.shield {
            c.txt("Shield", 130.0, 35.0, 15.0, rgb(0xa8f5e2), left, true);
        }
        if s.magnet > 0 {
            c.txt("Magnet", if s.shield { 186.0 } else { 130.0 }, 35.0, 15.0, rgb(0xffc2bb), left, true);
        }
        c.txt(&format!("{} bytes", s.score), W - 70.0, 32.0, 20.0, GOLD, right, true);
        if s.combo > 2 {
            c.txt(&format!("×{}", s.mult()), W - 70.0, 60.0, 24.0 + (s.combo as f32 / 4.0).min(8.0), INK, right, true);
            c.rr(W - 190.0, 58.0, 70.0, 6.0, 3.0, white(0.2));
            c.rr(W - 190.0, 58.0, 70.0 * s.combo_left as f32 / 170.0, 6.0, 3.0, GOLD);
        }
        match s.level() {
            Some(l) if l.boss == 0 => {
                let q = (s.x / l.len).min(1.0) as f32;
                c.rr(W / 2.0 - 160.0, 26.0, 320.0, 7.0, 3.5, white(0.22));
                c.rr(W / 2.0 - 160.0, 26.0, 320.0 * q, 7.0, 3.5, GOLD);
                c.circ(W / 2.0 - 160.0 + 320.0 * q, 29.5, 8.0, INK);
                c.txt(&format!("{} of {}", s.got, s.total), W / 2.0, 52.0, 14.5, rgb(0xd5e2e9), mid, true);
            }
            None => c.txt(&format!("{} fathoms", s.fathoms()), W / 2.0, 34.0, 24.0, INK, mid, true),
            _ => {}
        }
        if s.y < -6.0 || s.breath < 100.0 {
            c.rr(BOAT - 32.0, SEA + 66.0, 64.0, 6.0, 3.0, white(0.25));
            c.rr(BOAT - 32.0, SEA + 66.0, 64.0 * s.breath.max(0.0) as f32 / 100.0, 6.0, 3.0, if s.breath < 30.0 { ROSE } else { MINT });
        }
        if self.intro > 0 {
            let a = (self.intro as f32 / 25.0).min(1.0);
            let (name, tip) = match s.mode {
                Mode::Level(i) => (LEVELS[i].name, LEVELS[i].tip),
                Mode::Daily(_) => ("Today's voyage", "The same sea for everyone today."),
                Mode::Endless(_) => ("Endless voyage", "Beyond the seven seas. It only gets faster."),
            };
            // a dark copy underneath keeps it readable over bright skies
            for (d, dark) in [(1.6, true), (0.0, false)] {
                c.txt(name, W / 2.0 + d, 120.0 + d, 36.0, if dark { Color32::from_black_alpha((130.0 * a) as u8) } else { fade(GOLD, a) }, mid, true);
                c.txt(tip, W / 2.0 + d, 156.0 + d, 19.0, if dark { Color32::from_black_alpha((130.0 * a) as u8) } else { fade(INK, a) }, mid, true);
            }
        }
        self.buttons.push((Rect::from_min_size(c.at(W - 54.0, 10.0), vec2(44.0, 44.0) * c.k), Press::Pause));
        c.rr(W - 40.0, 22.0, 6.0, 20.0, 2.0, INK);
        c.rr(W - 29.0, 22.0, 6.0, 20.0, 2.0, INK);
    }

    fn panel(&mut self, c: &mut Canvas) {
        let x = W / 2.0;
        let mid = Align2::CENTER_CENTER;
        c.rr(0.0, 0.0, W, H, 0.0, fade(rgb(0x040a11), 0.55));
        c.rr(x - 265.0, 62.0, 530.0, 300.0, 22.0, fade(rgb(0x0c1a26), 0.96));
        let soft = rgb(0xd5e2e9);
        let (Some(s), paused) = (&self.sim, self.screen == Screen::Pause) else { return };
        let mut next = false;
        if paused {
            c.txt("At anchor", x, 130.0, 34.0, GOLD, mid, true);
            c.txt("Take your time. The sea will wait.", x, 170.0, 18.0, SOFT, mid, false);
        } else if let (Some(l), Some(r)) = (s.level(), &self.result) {
            let boss = l.boss > 0;
            c.txt(if !r.won { "Sunk" } else if boss { "The sea is yours" } else { "Safe in port" }, x, 102.0, 34.0, GOLD, mid, true);
            let second = if boss { "Under 45 seconds".to_string() } else { format!("Gather {} bytes", s.needed()) };
            for (i, lab) in [if boss { "Beat the leviathan" } else { "Reach the port" }, &second, "No damage"].into_iter().enumerate() {
                let on = r.won && r.stars[i];
                let sx = x - 150.0 + i as f32 * 150.0;
                let age = (((self.t - self.t0) as f32 - 12.0 - i as f32 * 14.0) / 14.0).clamp(0.0, 1.0);
                let z = if on && age > 0.0 { 22.0 * (1.0 + 0.8 * (1.0 - age)) * (age * 3.0).min(1.0) } else { 22.0 };
                c.star(sx, 162.0, z.max(1.0), on && age > 0.0);
                c.txt(lab, sx, 200.0, 15.0, if on { INK } else { rgb(0x93a8b5) }, mid, true);
            }
            let m = if let Some(n) = r.new_sail {
                format!("New sail: {}. Choose it on the map.", SAILS[n].0)
            } else if r.won && !boss && !r.stars[1] {
                format!("So close: {} more for the second star.", s.needed() - s.got)
            } else if r.won {
                format!("{} bytes saved{}. Longest chain {}.", s.score, if r.record { ", your best yet" } else { "" }, s.best_combo)
            } else if boss {
                format!("{} harpoons short. You had it worried.", l.boss - s.harpoons)
            } else {
                format!("{}% of the way there.", (100.0 * s.x / l.len) as u32)
            };
            c.txt(&m, x, 240.0, 18.0, soft, mid, false);
            next = r.won && !boss;
        } else if let Some(r) = &self.result {
            c.txt(if r.record { "A new record" } else { "Voyage over" }, x, 108.0, 34.0, GOLD, mid, true);
            c.txt(&format!("{} fathoms", r.fathoms), x, 162.0, 42.0, INK, mid, true);
            let daily = matches!(s.mode, Mode::Daily(_));
            let m = if r.record {
                format!("{} bytes, longest chain {}", s.score, s.best_combo)
            } else if daily {
                format!("Today's best is {}", self.log.daily)
            } else {
                format!("{} short of your best", self.log.endless - r.fathoms)
            };
            c.txt(&m, x, 206.0, 18.0, soft, mid, false);
            if daily {
                let d = if self.log.streak == 1 { "First day".to_string() } else { format!("{} days in a row", self.log.streak) };
                c.txt(&format!("{d}. A new sea opens tomorrow."), x, 238.0, 16.0, GOLD, mid, true);
            }
        }
        // two buttons or three, always in the middle
        let x = if paused || next { x } else { x + 80.0 };
        self.button(c, [x - 235.0, 284.0, 150.0, 48.0], "Map", false, Press::Map);
        self.button(c, [x - 75.0, 284.0, 150.0, 48.0], if paused { "Start over" } else { "Sail again" }, !paused && !next, Press::Again);
        if paused {
            self.button(c, [x + 85.0, 284.0, 150.0, 48.0], "Sail on", true, Press::Resume);
        } else if next {
            self.button(c, [x + 85.0, 284.0, 150.0, 48.0], "Next sea", true, Press::Next);
        }
    }
}

/// Draws in game units.
struct Canvas<'a> {
    p: egui::Painter,
    o: Pos2,
    k: f32,
    art: &'a mut Art,
    t: f32,
}

impl Canvas<'_> {
    fn at(&self, x: f32, y: f32) -> Pos2 {
        self.o + vec2(x, y) * self.k
    }
    fn tex(&mut self, name: &str) -> TextureId {
        let ctx = self.p.ctx().clone();
        // drawn a little finer than the screen, so slow slides stay smooth
        let k = (self.k * ctx.pixels_per_point()).min(2.5);
        self.art.texture(&ctx, name, k)
    }
    /// A sheet whose own coordinates are game coordinates.
    fn pic(&mut self, name: &str, x: f32, y: f32, alpha: f32) {
        self.put(name, x, y, 1.0, 1.0, 0.0, alpha);
    }
    fn pic_at(&mut self, name: &str, x: f32, y: f32) {
        self.put(name, x, y, 1.0, 1.0, 0.0, 1.0);
    }
    #[allow(clippy::too_many_arguments)]
    fn put(&mut self, name: &str, x: f32, y: f32, sx: f32, sy: f32, turn: f32, alpha: f32) {
        let a = self.art.area(name);
        let id = self.tex(name);
        let mut m = Mesh::with_texture(id);
        let (s, c) = turn.sin_cos();
        for (u, v) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
            let (px, py) = ((a.min.x + a.width() * u) * sx, (a.min.y + a.height() * v) * sy);
            m.vertices.push(egui::epaint::Vertex { pos: self.at(x + px * c - py * s, y + px * s + py * c), uv: pos2(u, v), color: white(alpha) });
        }
        m.add_triangle(0, 1, 2);
        m.add_triangle(0, 2, 3);
        self.p.add(m);
    }
    fn circ(&self, x: f32, y: f32, r: f32, c: Color32) {
        self.p.circle_filled(self.at(x, y), r * self.k, c);
    }
    fn rr(&self, x: f32, y: f32, w: f32, h: f32, r: f32, c: Color32) {
        self.p.rect_filled(Rect::from_min_size(self.at(x, y), vec2(w, h) * self.k), Rounding::same(r * self.k), c);
    }
    fn line(&self, pts: Vec<Pos2>, w: f32, c: Color32) {
        self.p.add(egui::Shape::line(pts, Stroke::new(w * self.k, c)));
    }
    fn quad(&self, q: [[f32; 2]; 4], c: [Color32; 4]) {
        let mut m = Mesh::default();
        for (p, c) in q.iter().zip(c) {
            m.colored_vertex(self.at(p[0], p[1]), c);
        }
        m.add_triangle(0, 1, 2);
        m.add_triangle(0, 2, 3);
        self.p.add(m);
    }
    fn oval(&self, x: f32, y: f32, r: f32, flat: f32, inner: Color32, outer: Color32) {
        let mut m = Mesh::default();
        m.colored_vertex(self.at(x, y), inner);
        for n in 0..=32 {
            let a = n as f32 / 32.0 * TAU;
            m.colored_vertex(self.at(x + r * a.cos(), y + r * flat * a.sin()), outer);
            if n > 0 {
                m.add_triangle(0, n, n + 1);
            }
        }
        self.p.add(m);
    }
    fn glow(&self, x: f32, y: f32, r: f32, c: Color32, a: f32) {
        self.oval(x, y, r, 1.0, fade(c, a * 0.8), Color32::TRANSPARENT);
    }
    /// Clear in the middle, thick at the edges, over the whole picture.
    fn fog(&self, x: f32, y: f32, r0: f32, r1: f32, c: Color32) {
        let mut m = Mesh::default();
        for n in 0..=40u32 {
            let a = n as f32 / 40.0 * TAU;
            for (r, col) in [(r0, Color32::TRANSPARENT), (r1, c), (r1 * 2.0, c)] {
                m.colored_vertex(self.at(x + r * a.cos(), y + r * a.sin()), col);
            }
            if n > 0 {
                let b = (n - 1) * 3;
                for q in 0..2 {
                    m.add_triangle(b + q, b + q + 1, b + q + 3);
                    m.add_triangle(b + q + 1, b + q + 4, b + q + 3);
                }
            }
        }
        self.p.add(m);
    }
    fn star(&self, x: f32, y: f32, r: f32, on: bool) {
        let c = if on { GOLD } else { white(0.2) };
        let mut m = Mesh::default();
        m.colored_vertex(self.at(x, y), c);
        for i in 0..=10u32 {
            let a = -PI / 2.0 + i as f32 * PI / 5.0;
            let q = if i % 2 == 1 { r * 0.45 } else { r };
            m.colored_vertex(self.at(x + a.cos() * q, y + a.sin() * q), c);
            if i > 0 {
                m.add_triangle(0, i, i + 1);
            }
        }
        self.p.add(m);
    }
    fn heart(&self, x: f32, y: f32, c: Color32) {
        let pts = (0..32).map(|n| {
            let a = n as f32 / 32.0 * TAU;
            self.at(x + 11.5 * a.sin().powi(3), y + 2.0 - 0.75 * (13.0 * a.cos() - 5.0 * (2.0 * a).cos() - 2.0 * (3.0 * a).cos() - (4.0 * a).cos()))
        });
        // the notch makes it concave, so fan it from inside by hand
        let mut m = Mesh::default();
        m.colored_vertex(self.at(x, y + 2.0), c);
        for (i, p) in pts.enumerate() {
            m.colored_vertex(p, c);
            m.add_triangle(0, i as u32 + 1, (i as u32 + 1) % 32 + 1);
        }
        self.p.add(m);
    }
    #[allow(clippy::too_many_arguments)]
    fn txt(&self, s: &str, x: f32, y: f32, z: f32, c: Color32, a: Align2, strong: bool) {
        let family = if strong { FontFamily::Name("bold".into()) } else { FontFamily::Proportional };
        self.p.text(self.at(x, y), a, s, FontId::new(z * self.k, family), c);
    }
}
