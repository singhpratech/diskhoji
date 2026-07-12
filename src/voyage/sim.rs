//! The Seeker's Voyage: rules only. No drawing, no clock: `step` is one 60 Hz
//! tick. A line-for-line twin of the rules in docs/voyage.js, so a level or a
//! daily sea is the same in the window and in the browser.

pub const W: f64 = 1040.0;
pub const H: f64 = 440.0;
pub const SEA: f64 = 322.0;
pub const BX: f64 = 170.0;
pub const DEEP: f64 = 44.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Orb, Harpoon, Power, Reef, Berg, Flock, Whale, Whirl, Cloud, Spark, Roof, Ghost, Mine, Fire, Spit, Hump,
}
use Kind::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Gift { Heart, Shield, Magnet }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode { Level(usize), Endless(u32), Daily(u32) }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum End { Won, Sunk }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Event {
    Orb(u32, f64), Harpoon(f64), Power(Gift, f64), Whale, Near(u32, f64), Splash, Dive, Jump, Jump2, Hit, Shielded, Won,
}

pub struct Level {
    pub name: &'static str,
    pub tip: &'static str,
    /// which of the painted seas it looks like
    pub look: usize,
    v: [f64; 2],
    pub len: f64,
    pub boss: u32,
    p: &'static [&'static str],
}

const fn level(name: &'static str, tip: &'static str, look: usize, v: [f64; 2], len: f64, p: &'static [&'static str]) -> Level {
    Level { name, tip, look, v, len, boss: 0, p }
}

/// The seven seas. The first pattern of each list is also the one the sea
/// opens with.
pub const LEVELS: [Level; 7] = [
    level("Harbour lights", "Press Space, ↑ or click to leap the reefs.", 0, [5.0, 5.8], 9500.0, &["reef", "reef", "twin", "row", "reef2"]),
    level("Amber shallows", "Press again in the air for a second leap.", 1, [5.4, 6.3], 11000.0, &["berg", "reef", "twin", "arc", "row", "reef2"]),
    level("Gull straits", "Hold ↓ to dive under the flock.", 2, [5.6, 6.6], 12000.0, &["flock", "flock", "reef", "flockreef", "row", "arc"]),
    level("Whale road", "Land on a whale and fly. Leap the whirlpools.", 3, [5.9, 7.0], 13500.0, &["whale", "whale", "whirl", "reef", "flock", "berg", "whirl"]),
    level("Storm front", "Dive under lightning. Leap the live water.", 5, [6.3, 7.5], 14500.0, &["cloud", "spark", "cloudspark", "reef2", "flockreef", "arc"]),
    level("The ghost fleet", "They sail toward you. Leap early.", 7, [6.6, 8.0], 15500.0, &["ghost", "ghost", "ghostflock", "whirl", "berg", "mine"]),
    Level { name: "The leviathan", tip: "Catch 8 harpoons to drive it off.", look: 9, v: [7.0, 8.0], len: 1e9, boss: 8, p: &["spitlow", "spithigh", "spits", "hump", "spitlow", "spithigh"] },
];

const TIERS: [&[&str]; 8] = [
    &["reef", "twin", "row", "reef2"], &["berg", "arc", "flock"], &["whale", "flockreef"], &["whirl", "whirlflock"],
    &["cloud", "spark"], &["hop", "bergs"], &["ghost", "mine"], &["fire", "fires", "cloudspark", "ghostflock"],
];

#[derive(Clone, Debug)]
pub struct Entity {
    pub k: Kind,
    pub x: f64,
    v: f64,
    pub y: f64,
    /// full width, and height
    pub w: f64,
    pub h: f64,
    pub gift: Gift,
    /// 0 ahead, 1 taken or hit, 2 passed, 3 a whale that threw you
    pub d: u8,
    near: bool,
}

struct Rng(u32);
impl Rng {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        self.0 as f64 / 4294967296.0
    }
}

/// Places things in ticks of travel, so spacing stays fair at every speed.
struct Put<'a> { at: f64, v: f64, out: &'a mut Vec<Entity> }
impl Put<'_> {
    fn add(&mut self, k: Kind, t: f64, y: f64, w: f64, h: f64) {
        self.out.push(Entity { k, x: self.at + t * self.v, v: self.v, y, w, h, gift: Gift::Shield, d: 0, near: false });
    }
    /// something as long as `len` ticks of travel
    fn long(&mut self, k: Kind, t: f64, len: f64) {
        self.add(k, t, 0.0, len * self.v, 0.0);
    }
    fn orb(&mut self, t: f64, y: f64) {
        self.add(Orb, t, y, 0.0, 0.0);
    }
    fn orbs(&mut self, spread: f64, h: f64, n: usize, at: f64) {
        for i in 0..n {
            let k = if n > 1 { i as f64 / (n - 1) as f64 * 2.0 - 1.0 } else { 0.0 };
            self.orb(at + k * spread, h * (1.0 - 0.55 * k * k));
        }
    }
}

fn pattern(name: &str, a: &mut Put, r: &mut Rng) -> f64 {
    let sin = |i: usize, n: f64| (i as f64 / n * std::f64::consts::PI).sin();
    match name {
        "reef" => { let (w, h) = (34.0 + r.next() * 16.0, 34.0 + r.next() * 22.0); a.add(Reef, 0.0, 0.0, w, h); a.orbs(11.0, 104.0, 3, 0.0); 66.0 }
        "twin" => { let h = 36.0 + r.next() * 12.0; a.add(Reef, -4.0, 0.0, 32.0, h); let h = 40.0 + r.next() * 12.0; a.add(Reef, 5.0, 0.0, 32.0, h); a.orbs(10.0, 112.0, 3, 0.0); 72.0 }
        "reef2" => { a.add(Reef, 0.0, 0.0, 36.0, 44.0); let h = 36.0 + r.next() * 16.0; a.add(Reef, 58.0, 0.0, 40.0, h); a.orbs(8.0, 106.0, 2, 0.0); a.orbs(8.0, 106.0, 2, 58.0); 124.0 }
        "row" => { for i in 0..6 { a.orb(i as f64 * 8.0, 22.0) } 66.0 }
        "arc" => { for i in 0..7 { a.orb(i as f64 * 7.0, 40.0 + sin(i, 6.0) * 110.0) } 78.0 }
        "berg" => { let h = 112.0 + r.next() * 16.0; a.add(Berg, 0.0, 0.0, 58.0, h); a.orbs(11.0, 184.0, 3, 0.0); 92.0 }
        "bergs" => { a.add(Berg, 0.0, 0.0, 54.0, 112.0); a.add(Reef, 60.0, 0.0, 36.0, 40.0); a.orbs(10.0, 182.0, 3, 0.0); 126.0 }
        "flock" => { a.add(Flock, 0.0, 0.0, 46.0, 0.0); for i in 0..4 { a.orb(-9.0 + i as f64 * 6.0, -34.0) } 78.0 }
        "flockreef" => { a.add(Flock, 0.0, 0.0, 46.0, 0.0); a.orb(0.0, -34.0); let h = 38.0 + r.next() * 12.0; a.add(Reef, 52.0, 0.0, 36.0, h); a.orbs(9.0, 106.0, 2, 52.0); 118.0 }
        "whale" => { a.add(Whale, 0.0, 0.0, 128.0, 0.0); for i in 0..6 { a.orb(12.0 + i as f64 * 7.0, 128.0 + sin(i, 5.0) * 92.0) } a.add(Reef, 26.0, 0.0, 38.0, 44.0); a.add(Reef, 34.0, 0.0, 38.0, 52.0); 112.0 }
        "whirl" => { let t = 13.0 + r.next() * 4.0; a.long(Whirl, 0.0, t); a.orbs(10.0, 112.0, 3, 0.0); 78.0 }
        "whirlflock" => { a.long(Whirl, 0.0, 13.0); a.orbs(8.0, 110.0, 2, 0.0); a.add(Flock, 56.0, 0.0, 46.0, 0.0); a.orb(56.0, -34.0); 128.0 }
        "cloud" => { a.long(Cloud, 0.0, 26.0); for i in 0..4 { a.orb(-9.0 + i as f64 * 6.0, -34.0) } 98.0 }
        "spark" => { a.long(Spark, 0.0, 28.0); a.orbs(14.0, 142.0, 4, 0.0); 98.0 }
        "cloudspark" => { a.long(Cloud, 0.0, 20.0); a.orb(0.0, -34.0); a.long(Spark, 66.0, 22.0); a.orbs(10.0, 136.0, 3, 66.0); 148.0 }
        "hop" => { a.add(Reef, 0.0, 0.0, 34.0, 26.0); a.add(Roof, 0.0, 98.0, 120.0, 0.0); a.orb(0.0, 58.0); a.orb(26.0, 20.0); 80.0 }
        "ghost" => { a.add(Ghost, 0.0, 0.0, 66.0, 66.0); a.orbs(8.0, 126.0, 3, 0.0); 84.0 }
        "ghostflock" => { a.add(Ghost, 0.0, 0.0, 62.0, 60.0); a.orbs(6.0, 122.0, 2, 0.0); a.add(Flock, 60.0, 0.0, 46.0, 0.0); a.orb(60.0, -34.0); 128.0 }
        "mine" => { a.add(Mine, 0.0, -40.0, 0.0, 0.0); a.add(Mine, 12.0, -40.0, 0.0, 0.0); for i in 0..4 { a.orb(-6.0 + i as f64 * 8.0, 22.0) } 72.0 }
        "fire" => {
            let low = r.next() < 0.6;
            a.add(Fire, 0.0, if low { 16.0 } else { -40.0 }, 0.0, 0.0);
            if low { a.orbs(8.0, 118.0, 3, 0.0) } else { for i in 0..3 { a.orb(-8.0 + i as f64 * 8.0, 22.0) } }
            76.0
        }
        "fires" => { a.add(Fire, 0.0, 16.0, 0.0, 0.0); a.add(Fire, 50.0, 16.0, 0.0, 0.0); a.orbs(7.0, 116.0, 2, 0.0); a.orbs(7.0, 116.0, 2, 50.0); 120.0 }
        "spitlow" => { a.add(Spit, 0.0, 14.0, 0.0, 0.0); a.add(Harpoon, 0.0, 118.0, 0.0, 0.0); 78.0 }
        "spithigh" => { a.add(Spit, 0.0, 62.0, 0.0, 0.0); a.add(Spit, 0.0, 120.0, 0.0, 0.0); a.orb(0.0, -34.0); 80.0 }
        "spits" => { a.add(Spit, 0.0, 14.0, 0.0, 0.0); a.add(Spit, 50.0, 62.0, 0.0, 0.0); a.add(Spit, 50.0, 120.0, 0.0, 0.0); a.orb(0.0, 112.0); a.add(Harpoon, 50.0, -34.0, 0.0, 0.0); 122.0 }
        "hump" => { a.add(Hump, -6.0, 0.0, 52.0, 44.0); a.add(Hump, 5.0, 0.0, 52.0, 52.0); a.add(Harpoon, 0.0, 126.0, 0.0, 0.0); 88.0 }
        other => unreachable!("pattern {other}"),
    }
}

pub struct Sim {
    pub mode: Mode,
    r: Rng,
    pub x: f64,
    pub frames: u32,
    pub y: f64,
    pub vy: f64,
    pub air: u32,
    jumps: u8,
    buf: u8,
    held: bool,
    pub breath: f64,
    tired: bool,
    bounced: bool,
    pub hull: u8,
    pub safe: u32,
    pub shield: bool,
    pub magnet: u32,
    pub combo: u32,
    pub combo_left: u32,
    pub best_combo: u32,
    pub score: u32,
    pub got: u32,
    pub harpoons: u32,
    pub hits: u32,
    pub end: Option<End>,
    pub things: Vec<Entity>,
    gx: f64,
    last: &'static str,
    n: u32,
    pub events: Vec<Event>,
    pub total: u32,
}

pub const HULL: u8 = 3;

impl Sim {
    pub fn new(mode: Mode) -> Self {
        let seed = match mode {
            Mode::Level(i) => i as u32 * 7919 + 77,
            Mode::Endless(s) | Mode::Daily(s) => s,
        };
        let mut s = Sim {
            mode, r: Rng(seed), x: 0.0, frames: 0, y: 0.0, vy: 0.0, air: 0, jumps: 1, buf: 0, held: false, breath: 100.0,
            tired: false, bounced: false, hull: HULL, safe: 0, shield: false, magnet: 0, combo: 0, combo_left: 0, best_combo: 0,
            score: 0, got: 0, harpoons: 0, hits: 0, end: None, things: Vec::new(), gx: 520.0, last: "", n: 0, events: Vec::new(), total: 0,
        };
        match s.level() {
            Some(l) if l.boss == 0 => {
                while s.gx < l.len - 500.0 {
                    s.gen();
                }
                s.total = s.things.iter().filter(|e| e.k == Orb).count() as u32;
            }
            _ => s.fill(),
        }
        s
    }
    pub fn level(&self) -> Option<&'static Level> {
        match self.mode {
            Mode::Level(i) => Some(&LEVELS[i]),
            _ => None,
        }
    }
    fn boss(&self) -> bool {
        self.level().is_some_and(|l| l.boss > 0)
    }
    fn speed(&self, x: f64) -> f64 {
        match self.level() {
            Some(l) if l.boss > 0 => (7.0 + x / 60000.0).min(8.0),
            Some(l) => l.v[0] + (l.v[1] - l.v[0]) * (x / l.len).min(1.0),
            None => (5.2 + x / 16000.0).min(9.6),
        }
    }
    fn gen(&mut self) {
        let v = self.speed(self.gx);
        let pool: Vec<&'static str> = match self.level() {
            Some(l) => l.p.to_vec(),
            None => {
                let t = TIERS.len().min(1 + (self.gx / 3600.0) as usize);
                TIERS[t.saturating_sub(5)..t].iter().flat_map(|p| p.iter().copied()).collect()
            }
        };
        let pick = |r: &mut Rng| pool[(r.next() * pool.len() as f64) as usize];
        let mut k = if self.level().is_some() && self.n == 0 { pool[0] } else { pick(&mut self.r) };
        if k == self.last && self.n > 1 {
            k = pick(&mut self.r);
        }
        self.last = k;
        self.n += 1;
        let at = self.gx + 26.0 * v;
        let mut put = Put { at, v, out: &mut self.things };
        let len = pattern(k, &mut put, &mut self.r);
        let tight = if self.level().is_some() { 1.0 } else { (1.0 - self.gx / 400000.0).max(0.86) };
        self.gx = at + len * v * tight;
        if self.n % 9 == 5 {
            let q = self.r.next();
            let mut put = Put { at, v, out: &mut self.things };
            put.add(Power, len + 4.0 - 26.0, 70.0, 0.0, 0.0);
            let gift = if self.hull < HULL && q < 0.4 { Gift::Heart } else if q < 0.6 { Gift::Magnet } else { Gift::Shield };
            self.things.last_mut().unwrap().gift = gift;
            self.gx += 14.0 * v;
        }
    }
    fn fill(&mut self) {
        while self.gx < self.x + W * 2.2 {
            self.gen();
        }
        let gone = self.things.iter().take_while(|e| e.x < self.x - 600.0).count();
        self.things.drain(..gone);
    }
    /// where a thing is on screen; ghosts and fireballs come faster than the sea
    pub fn sx(&self, e: &Entity) -> f64 {
        BX + (e.x - self.x) * match e.k { Ghost => 1.45, Spit => 1.5, _ => 1.0 }
    }
    /// height of a fireball: at its own height exactly when it reaches the boat
    pub fn fy(&self, e: &Entity) -> f64 {
        let d = (e.x - self.x) / e.v;
        e.y + (d / 46.0 * std::f64::consts::PI).sin().abs() * 190.0
    }
    pub fn falling(&self, e: &Entity) -> bool {
        self.fy(&Entity { x: e.x - e.v, ..e.clone() }) < self.fy(e)
    }
    fn bump(&mut self, n: u32) {
        self.combo += n;
        self.combo_left = 170;
        self.best_combo = self.best_combo.max(self.combo);
    }
    pub fn mult(&self) -> u32 {
        5.min(1 + self.combo / 6)
    }
    pub fn fathoms(&self) -> u32 {
        (self.x * 0.028) as u32
    }
    pub fn stars(&self) -> [bool; 3] {
        match (self.end, self.level()) {
            (Some(End::Won), Some(l)) => {
                let second = if l.boss > 0 { self.frames <= 60 * 45 } else { self.got >= self.needed() };
                [true, second, self.hits == 0]
            }
            _ => [false; 3],
        }
    }
    /// bytes for the second star
    pub fn needed(&self) -> u32 {
        (self.total as f64 * 0.75).ceil() as u32
    }
    fn hurt(&mut self, i: usize) {
        if self.safe > 0 {
            return;
        }
        self.combo = 0;
        self.safe = 95;
        self.things[i].d = 1;
        if self.shield {
            self.shield = false;
            self.events.push(Event::Shielded);
            return;
        }
        self.hull -= 1;
        self.hits += 1;
        self.events.push(Event::Hit);
        self.vy = -9.0;
        self.air = 1;
        self.y = self.y.max(2.0);
        self.bounced = true;
        if self.hull == 0 {
            self.end = Some(End::Sunk);
        }
    }
    pub fn step(&mut self, jump: bool, down: bool) {
        if self.end.is_some() {
            return;
        }
        self.frames += 1;
        self.events.clear();
        self.x += self.speed(self.x);
        self.safe = self.safe.saturating_sub(1);
        self.magnet = self.magnet.saturating_sub(1);
        if self.combo_left > 0 {
            self.combo_left -= 1;
            if self.combo_left == 0 {
                self.combo = 0;
            }
        }
        if jump && !self.held {
            self.buf = 8;
        } else {
            self.buf = self.buf.saturating_sub(1);
        }
        self.held = jump;
        if self.air == 0 {
            if self.buf > 0 {
                self.buf = 0;
                self.vy = if self.y < -12.0 { -13.8 } else { -12.4 };
                self.air = 1;
                self.jumps = 1;
                self.bounced = false;
                self.events.push(Event::Jump);
            } else {
                let want = down && !self.tired;
                if want {
                    self.breath -= 1.0;
                    self.tired = self.breath <= 0.0;
                } else {
                    self.breath = (self.breath + 2.5).min(100.0);
                    if !down {
                        self.tired = false;
                    }
                }
                let was = self.y;
                self.y += (if want { -DEEP } else { 0.0 } - self.y) * 0.22;
                if self.y.abs() < 0.4 {
                    self.y = 0.0;
                }
                if was > -6.0 && self.y <= -6.0 && want {
                    self.events.push(Event::Dive);
                }
            }
        } else {
            if self.buf > 0 && self.jumps > 0 && self.y > 6.0 {
                self.buf = 0;
                self.jumps -= 1;
                self.vy = -11.4;
                self.bounced = false;
                self.air = 1;
                self.events.push(Event::Jump2);
            }
            self.air += 1;
            self.vy += 0.62 + if down { 1.5 } else { 0.0 };
            if !jump && self.vy < -5.0 && !self.bounced && self.air > 5 {
                self.vy = -5.0;
            }
            self.y -= self.vy;
            if self.y > 268.0 {
                self.y = 268.0;
                self.vy = self.vy.max(0.0);
            }
            if self.y <= 0.0 && self.vy > 0.0 {
                self.air = 0;
                self.y = if down { -8.0 } else { 0.0 };
                self.vy = 0.0;
                self.events.push(Event::Splash);
            }
        }
        let (lo, hi) = (self.y - 6.0, self.y + 26.0);
        for i in 0..self.things.len() {
            let e = &self.things[i];
            if e.x - self.x > W + 200.0 {
                break;
            }
            if e.d != 0 {
                continue;
            }
            let x = self.sx(e) - BX;
            let (k, ey, ew, eh) = (e.k, e.y, e.w, e.h);
            if matches!(k, Orb | Harpoon | Power) {
                let dy = ey - (self.y + 12.0);
                let m = if self.magnet > 0 { 150.0 } else { 0.0 };
                if (x.abs() < 46.0 && dy.abs() < 46.0) || (m > 0.0 && x < m && x > -60.0 && dy.abs() < m) {
                    let gift = e.gift;
                    self.things[i].d = 1;
                    match k {
                        Orb => {
                            self.got += 1;
                            self.bump(1);
                            let z = 8 * self.mult();
                            self.score += z;
                            self.events.push(Event::Orb(z, ey));
                        }
                        Harpoon => {
                            self.harpoons += 1;
                            self.bump(2);
                            self.score += 64;
                            self.events.push(Event::Harpoon(ey));
                            if self.level().is_some_and(|l| self.harpoons >= l.boss) {
                                self.end = Some(End::Won);
                            }
                        }
                        _ => {
                            match gift {
                                Gift::Heart => self.hull = HULL.min(self.hull + 1),
                                Gift::Shield => self.shield = true,
                                Gift::Magnet => self.magnet = 600,
                            }
                            self.events.push(Event::Power(gift, ey));
                        }
                    }
                } else if x < -60.0 {
                    self.things[i].d = 2;
                }
                continue;
            }
            let hw = ew / 2.0;
            let over = x.abs() < hw + 24.0;
            if k == Whale {
                if over && self.y < 34.0 && self.y > -14.0 && (self.vy > 0.0 || self.air == 0) {
                    self.things[i].d = 3;
                    self.vy = -17.0;
                    self.air = 1;
                    self.y = self.y.max(20.0);
                    self.jumps = 1;
                    self.bounced = true;
                    self.bump(2);
                    self.score += 16;
                    self.events.push(Event::Whale);
                }
                continue;
            }
            let (mut hit, mut near) = (false, 99.0);
            if matches!(k, Fire | Mine | Spit) {
                let y = if k == Fire { self.fy(&self.things[i]) } else { ey };
                let r = if k == Spit { 17.0 } else { 15.0 };
                let cy = hi.min(y).max(lo);
                let cx = 26f64.min(x).max(-26.0);
                hit = (cx - x).hypot(cy - y) < r;
                near = if x.abs() < 26.0 { (cy - y).abs() - r } else { 99.0 };
            } else if over {
                (hit, near) = match k {
                    Flock => (hi > 18.0 && lo < 235.0, 18.0 - hi),
                    Cloud => (hi > 14.0, 14.0 - hi),
                    Roof => (hi > ey, ey - hi),
                    Whirl | Spark => (self.y < 9.0, self.y - 9.0),
                    _ => (lo < eh - 10.0, lo - eh + 10.0),
                };
            }
            if hit {
                self.hurt(i);
            } else if (0.0..16.0).contains(&near) {
                self.things[i].near = true;
            }
            let e = &mut self.things[i];
            if x < -hw - 40.0 && e.d == 0 {
                e.d = 2;
                if e.near && self.safe == 0 && k != Roof {
                    self.bump(1);
                    let z = 4 * self.mult();
                    self.score += z;
                    self.events.push(Event::Near(z, self.y + 50.0));
                }
            }
        }
        match self.level() {
            Some(l) if !self.boss() => {
                if self.x >= l.len && self.end.is_none() {
                    self.end = Some(End::Won);
                }
            }
            _ => self.fill(),
        }
        if self.end == Some(End::Won) {
            self.events.push(Event::Won);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checked against docs/voyage.js by tools/check-voyage.mjs.
    #[test]
    fn same_seas_as_the_browser() {
        let mut out = String::new();
        for m in [Mode::Level(0), Mode::Level(3), Mode::Level(5), Mode::Level(6), Mode::Endless(5), Mode::Daily(20261222)] {
            let mut s = Sim::new(m);
            let mut script = Rng(9);
            let (mut jump, mut down) = (false, false);
            for f in 0..3000 {
                if f % 9 == 0 {
                    let q = script.next();
                    jump = q < 0.4;
                    down = q > 0.8;
                }
                s.hull = HULL;
                s.step(jump, down);
            }
            out += &format!("{} {:.3} {:.3} {} {} {} {}\n", s.things.len(), s.x, s.y, s.score, s.got, s.hits, s.frames);
        }
        if let Ok(p) = std::env::var("DK_SEAS") {
            std::fs::write(p, &out).unwrap();
        }
        assert_eq!(out, include_str!("seas.txt"));
    }
}
