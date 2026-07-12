// Records the drawing of docs/voyage.js as compact vector instructions, so the
// native window paints exactly the same artwork without a browser engine.
//   node tools/record-art.mjs     writes assets/art.bin (see src/art.rs)
import fs from 'node:fs';
import zlib from 'node:zlib';

const here = new URL('..', import.meta.url).pathname;
let out = [];
const u8 = v => out.push(v & 255), i16 = v => { v = Math.max(-32768, Math.min(32767, Math.round(v))) & 65535; out.push(v & 255, v >> 8) };
const f32 = v => { const b = Buffer.alloc(4); b.writeFloatLE(v); out.push(...b) };
const co = v => i16(v * 16); // sixteenths of a pixel

function colour(c) {
  let m;
  if (c[0] === '#') { const h = c.length < 6 ? c.replace(/[^#]/g, '$&$&') : c; return [1, 3, 5].map(i => parseInt(h.slice(i, i + 2), 16)).concat(255) }
  if ((m = c.match(/^rgba?\(([^)]+)\)$/))) { const p = m[1].split(',').map(Number); return [p[0], p[1], p[2], Math.round((p[3] ?? 1) * 255)] }
  throw Error('colour ' + c);
}
function parse(d) { // path text to M L Q C Z
  const t = d.match(/[a-zA-Z]|-?(?:\d+\.?\d*|\.\d+)(?:e-?\d+)?/g), s = []; let i = 0, c, x = 0, y = 0, sx = 0, sy = 0, px = 0, py = 0, last = '';
  const n = () => +t[i++];
  while (i < t.length) {
    if (/[a-zA-Z]/.test(t[i])) c = t[i++]; const r = c >= 'a', X = r ? x : 0, Y = r ? y : 0, k = c.toUpperCase();
    if (k === 'M') { x = X + n(); y = Y + n(); sx = x; sy = y; s.push(['M', x, y]); c = r ? 'l' : 'L' }
    else if (k === 'L') { x = X + n(); y = Y + n(); s.push(['L', x, y]) }
    else if (k === 'H') { x = X + n(); s.push(['L', x, y]) } else if (k === 'V') { y = Y + n(); s.push(['L', x, y]) }
    else if (k === 'Q') { px = X + n(); py = Y + n(); x = X + n(); y = Y + n(); s.push(['Q', px, py, x, y]) }
    else if (k === 'T') { px = last === 'Q' ? 2 * x - px : x; py = last === 'Q' ? 2 * y - py : y; x = X + n(); y = Y + n(); s.push(['Q', px, py, x, y]) }
    else if (k === 'C') { const a = X + n(), b = Y + n(); px = X + n(); py = Y + n(); x = X + n(); y = Y + n(); s.push(['C', a, b, px, py, x, y]) }
    else if (k === 'S') { const a = last === 'C' ? 2 * x - px : x, b = last === 'C' ? 2 * y - py : y; px = X + n(); py = Y + n(); x = X + n(); y = Y + n(); s.push(['C', a, b, px, py, x, y]) }
    else if (k === 'A') { const rx = n(), ry = n(); n(); const big = n(), sw = n(), ex = X + n(), ey = Y + n(); s.push(...svgArc(x, y, rx, ry, big, sw, ex, ey)); x = ex; y = ey }
    else if (k === 'Z') { s.push(['Z']); x = sx; y = sy } else throw Error('path ' + c);
    last = k === 'T' ? 'Q' : k === 'S' ? 'C' : k;
  }
  return s;
}
function arc(cx, cy, rx, ry, a, b, ccw) {
  if (!ccw && b < a) b = a + ((b - a) % (2 * Math.PI) + 2 * Math.PI) % (2 * Math.PI); if (ccw && b > a) b = a - ((a - b) % (2 * Math.PI) + 2 * Math.PI) % (2 * Math.PI);
  const d = Math.max(-2 * Math.PI, Math.min(2 * Math.PI, b - a)), n = Math.max(1, Math.ceil(Math.abs(d) / (Math.PI / 2) - 1e-9)), e = d / n, k = 4 / 3 * Math.tan(e / 4), s = [['L', cx + rx * Math.cos(a), cy + ry * Math.sin(a)]];
  for (let i = 0; i < n; i++) { const p = a + i * e, q = p + e; s.push(['C', cx + rx * (Math.cos(p) - k * Math.sin(p)), cy + ry * (Math.sin(p) + k * Math.cos(p)), cx + rx * (Math.cos(q) + k * Math.sin(q)), cy + ry * (Math.sin(q) - k * Math.cos(q)), cx + rx * Math.cos(q), cy + ry * Math.sin(q)]) }
  return s;
}
function svgArc(x1, y1, rx, ry, big, sw, x2, y2) {
  const dx = (x1 - x2) / 2, dy = (y1 - y2) / 2, q = Math.sqrt(Math.max(0, (rx * rx * ry * ry - rx * rx * dy * dy - ry * ry * dx * dx) / (rx * rx * dy * dy + ry * ry * dx * dx))) * (big === sw ? -1 : 1), u = q * rx * dy / ry, v = -q * ry * dx / rx, cx = u + (x1 + x2) / 2, cy = v + (y1 + y2) / 2;
  const a = Math.atan2((dy - v) / ry, (dx - u) / rx); let b = Math.atan2((-dy - v) / ry, (-dx - u) / rx); if (sw && b < a) b += 2 * Math.PI; if (!sw && b > a) b -= 2 * Math.PI;
  return arc(cx, cy, rx, ry, a, b, !sw).slice(1);
}
globalThis.Path2D = class { constructor(d) { this.s = parse(d) } };

const CAP = { butt: 0, round: 1, square: 2 }, JOIN = { miter: 0, round: 1, bevel: 2 }, OPS = { 'source-over': 0, 'source-atop': 1 };
class Ctx {
  constructor() { this.st = { m: [1, 0, 0, 1, 0, 0], fillStyle: '#000', strokeStyle: '#000', lineWidth: 1, lineCap: 'butt', lineJoin: 'miter', globalAlpha: 1, globalCompositeOperation: 'source-over' }; this.stack = []; this.p = []; this.sent = '' }
  save() { this.stack.push({ ...this.st, m: [...this.st.m] }); u8(5) }
  restore() { this.st = this.stack.pop(); this.sent = ''; u8(6) }
  mul(a, b, c, d, e, f) { const m = this.st.m; this.st.m = [m[0] * a + m[2] * b, m[1] * a + m[3] * b, m[0] * c + m[2] * d, m[1] * c + m[3] * d, m[0] * e + m[2] * f + m[4], m[1] * e + m[3] * f + m[5]] }
  translate(x, y) { this.mul(1, 0, 0, 1, x, y) } scale(x, y) { this.mul(x, 0, 0, y, 0, 0) } rotate(a) { this.mul(Math.cos(a), Math.sin(a), -Math.sin(a), Math.cos(a), 0, 0) }
  beginPath() { this.p = [] } closePath() { this.p.push(['Z']) }
  moveTo(x, y) { this.p.push(['M', x, y]) } lineTo(x, y) { this.p.push([this.p.length ? 'L' : 'M', x, y]) }
  quadraticCurveTo(...a) { this.p.push(['Q', ...a]) } bezierCurveTo(...a) { this.p.push(['C', ...a]) }
  add(s) { if (!this.p.length || this.p.at(-1)[0] === 'Z') s[0][0] = 'M'; this.p.push(...s) }
  arc(x, y, r, a, b, ccw) { this.add(arc(x, y, r, r, a, b, ccw)) } ellipse(x, y, rx, ry, _, a, b) { this.add(arc(x, y, rx, ry, a, b)) }
  roundRect(x, y, w, h, r = 0) { r = Math.max(0, Math.min(r, w / 2, h / 2)); if (!r) return this.p.push(['M', x, y], ['L', x + w, y], ['L', x + w, y + h], ['L', x, y + h], ['Z']); const k = r * .4477; this.p.push(['M', x + r, y], ['L', x + w - r, y], ['C', x + w - k, y, x + w, y + k, x + w, y + r], ['L', x + w, y + h - r], ['C', x + w, y + h - k, x + w - k, y + h, x + w - r, y + h], ['L', x + r, y + h], ['C', x + k, y + h, x, y + h - k, x, y + h - r], ['L', x, y + r], ['C', x, y + k, x + k, y, x + r, y], ['Z']) }
  createLinearGradient(...a) { const g = { k: 1, a, s: [], addColorStop(o, c) { g.s.push([o, colour(c)]) } }; return g }
  createRadialGradient(x, y, _r0, _x, _y, r) { const g = { k: 2, a: [x, y, r], s: [], addColorStop(o, c) { g.s.push([o, colour(c)]) } }; return g }
  matrix() { const k = this.st.m.map(v => v.toFixed(4)).join(); if (k !== this.sent) { this.sent = k; u8(4); this.st.m.forEach(f32) } }
  path(s) { out.push(s.length & 255, s.length >> 8); for (const [k, ...a] of s) { u8('MLQCZ'.indexOf(k)); a.forEach(co) } }
  paint(c) { u8(Math.round(this.st.globalAlpha * 255)); u8(OPS[this.st.globalCompositeOperation]); if (typeof c === 'string') { u8(0); colour(c).forEach(u8) } else { u8(c.k); c.a.forEach(co); u8(c.s.length); for (const [o, q] of c.s) { u8(Math.round(o * 255)); q.forEach(u8) } } }
  fill(p) { const s = p ? p.s : this.p; if (!s.length) return; this.matrix(); u8(1); this.path(s); this.paint(this.st.fillStyle) }
  fillRect(x, y, w, h) { this.matrix(); u8(1); this.path([['M', x, y], ['L', x + w, y], ['L', x + w, y + h], ['L', x, y + h], ['Z']]); this.paint(this.st.fillStyle) }
  stroke(p) { const s = p ? p.s : this.p; if (!s.length) return; this.matrix(); u8(2); this.path(s); this.paint(this.st.strokeStyle); f32(this.st.lineWidth); u8(CAP[this.st.lineCap]); u8(JOIN[this.st.lineJoin]) }
  clip(p) { this.matrix(); u8(3); this.path(p ? p.s : this.p) }
}
for (const k of ['fillStyle', 'strokeStyle', 'lineWidth', 'lineCap', 'lineJoin', 'globalAlpha', 'globalCompositeOperation']) Object.defineProperty(Ctx.prototype, k, { get() { return this.st[k] }, set(v) { this.st[k] = v } });

// open the game's closure up just enough to call its painters one at a time
let src = fs.readFileSync(here + 'docs/voyage.js', 'utf8');
const hook = 'return{begin,';
if (src.split(hook).length !== 2) throw Error('voyage.js changed shape');
src = src.replace(hook, `return{ctx(c){g=c},time(v){t=v},fake(o){sim=o},parts:{skyArt,COMP,SKY,DAY,TW,puff,wrap,lit,mixc,fade,lin,rng,boat,ent,neck,head,light,wave,SAILS},begin,`);
const noop = () => {}, cv = { width: 1040, getContext: () => new Ctx(), addEventListener: noop, focus: noop };
globalThis.window = { devicePixelRatio: 1 }; globalThis.document = { addEventListener: noop, createElement: () => { throw Error('sheet') } }; globalThis.requestAnimationFrame = () => 0; globalThis.matchMedia = undefined;
(0, eval)(src);
const V = window.Voyage(cv, { getItem: () => null, setItem: noop }), P = V.parts, SEA = 322;

const sprites = [];
// box: what the picture covers, in game pixels, around its own origin
function rec(name, box, f, ox = 0, oy = 0) { out = []; const g = new Ctx(); V.ctx(g); g.translate(-box[0] - ox, -box[1] - oy); f(g); if (g.stack.length) throw Error(name + ' unbalanced'); u8(0); sprites.push({ name, box, data: Buffer.from(out) }) }

for (let i = 0; i < 10; i++) {
  const c = P.SKY[i], sheet = (n, y, h, f) => rec(`${n}${i}`, [0, y, P.TW, h], f);
  rec(`sky${i}`, [0, 0, 1040, SEA + 20], () => P.skyArt(i, c));
  // keep in step with slide() calls in back()
  sheet('cloud', 0, 230, g => { if (i === 5) { g.fillStyle = P.lin(0, 0, 0, 62, '#4d596e', '#39445a'); g.fillRect(0, 0, P.TW, 62) } const r = P.rng(i + 90), n = i === 5 ? 17 : i === 2 || i === 6 ? 8 : 6; for (let q = 0; q < n; q++) { const x = 60 + q * (P.TW - 120) / n + r() * 60, y = i === 5 ? 24 + r() * 56 : 62 + r() * 110, s = (i === 5 ? 1.2 : .42) + r() * .5; P.wrap(() => P.puff(x, y, s, i === 5 ? '#6b788e' : P.DAY[i] ? P.lit(c[4], .5) : P.lit(c[1], .35), i === 5 ? '#27303f' : i === 2 || i === 6 ? P.mixc(c[1], '#ffffff', .35) : c[1])) } });
  sheet('far', SEA - 230, 250, g => { P.COMP[i].far(P.rng(i * 7 + 3), c); g.fillStyle = P.lin(0, SEA - 90, 0, SEA, P.fade(P.lit(c[1], .2), 0), P.fade(P.lit(c[1], .2), .62)); g.fillRect(0, SEA - 90, P.TW, 110) });
  sheet('near', SEA - 230, 250, g => { P.COMP[i].near(P.rng(i * 13 + 8), c); g.fillStyle = P.lin(0, SEA - 46, 0, SEA + 6, P.fade(c[1], 0), P.fade(P.mixc(c[1], c[2], .35), .6)); g.globalCompositeOperation = 'source-atop'; g.fillRect(0, SEA - 60, P.TW, 80); g.globalCompositeOperation = 'source-over' });
}
const L = { len: 0 };
const fake = (x = 0) => V.fake({ sx: () => 0, x, fy: e => e.fy ?? 0, L, level: 0, end: null, vy: 0, y: 0, air: 1 });
fake();
P.SAILS.forEach((s, k) => { for (let i = 0; i < 8; i++) { V.time(i * 63 / 8); rec(`boat${k}.${i}`, [-72, -98, 146, 122], () => P.boat(0, 0, 1, s[1], 0)) } for (let i = 1; i < 5; i++) { V.time(0); rec(`dive${k}.${i}`, [-72, -98, 146, 122], () => P.boat(0, 0, 1, s[1], i / 4)) } });
const ent = (name, n, step, box, e, sea = true) => { for (let i = 0; i < n; i++) { V.time(i * step); rec(name + (n > 1 ? '.' + i : ''), box, () => P.ent({ d: 0, W: 0, y: 0, x: 0, v: 1, ...e }), 0, sea ? P.wave(0) : SEA) } };
ent('orb', 12, 70 / 12, [-30, -34, 60, 68], { k: 'orb' }, false);
ent('harpoon', 1, 0, [-42, -42, 84, 84], { k: 'harpoon' }, false);
for (const g of ['heart', 'shield', 'magnet']) ent(g, 1, 0, [-46, -46, 92, 92], { k: 'power', g }, false);
[[34, 36], [40, 48], [36, 54]].forEach(([W, h], i) => ent('reef' + i, 1, 0, [-W / 2 - 24, -h - 8, W + 48, h + 40], { k: 'reef', W, h }));
ent('berg', 1, 0, [-56, -128, 112, 188], { k: 'berg', W: 56, h: 120 });
ent('flock', 13, 26.18 / 13, [-46, -246, 92, 240], { k: 'flock', W: 46 }, false);
ent('whale', 8, 41.9 / 8, [-84, -116, 196, 150], { k: 'whale', W: 128 });
rec('puffs', [-150, -40, 300, 150], () => { for (let i = 0; i < 4; i++) P.puff(-56 + i * 37.6, 36 + (i % 2) * 14, .86, i % 2 ? '#8794ad' : '#76839b', '#222b3a') });
rec('roof', [-80, -4, 160, 242], () => P.ent({ k: 'roof', d: 0, x: 0, W: 120, y: 98 }));
ent('ghost', 8, 89.8 / 8, [-124, -158, 248, 200], { k: 'ghost', W: 64, h: 63 });
ent('mine', 1, 0, [-40, -40, 80, 80], { k: 'mine' }, false);
for (const up of [0, 1]) for (let i = 0; i < 4; i++) { V.time(i * 15.7 / 4); let n = 0; V.fake({ sx: () => 0, x: 1e6, fy: () => n++ === 1 ? (up ? -1 : 1) : 0, L, level: 0 }); rec(`fire${up}.${i}`, [-58, -58, 116, 116], () => P.ent({ k: 'fire', d: 0, W: 0, y: 0, x: 0, v: 1 }), 0, SEA) }
fake();
ent('spit', 4, 20.9 / 4, [-50, -54, 110, 108], { k: 'spit' }, false);
ent('hump', 1, 0, [-54, -76, 108, 108], { k: 'hump', W: 52, h: 48 });
rec('neck', [-30, -70, 230, 330], () => P.neck(944, 210, 470), 944, 210);
for (let i = 0; i < 6; i++) rec('head.' + i, [-78, -86, 156, 126], () => P.head(0, 0, 6 + i * 1.2));
V.time(0); V.fake({ sx: () => 0, x: 170, L: { len: 0 }, level: 0 });
rec('port', [-92, -230, 190, 254], g => { const p = g.fill; let first = 1; g.fill = function (a) { if (first) { first = 0; return } p.call(this, a) }; P.light() }, 0, SEA);

// interface icons, white on a 24 px square so the window can tint them
const line = (g, d, w = 2) => { g.strokeStyle = '#fff'; g.lineWidth = w; g.lineCap = g.lineJoin = 'round'; g.stroke(new Path2D(d)) }, solid = (g, d, a = 1) => { g.globalAlpha = a; g.fillStyle = '#fff'; g.fill(new Path2D(d)); g.globalAlpha = 1 }, ring = (g, x, y, r, w = 2) => { g.beginPath(); g.arc(x, y, r, 0, 2 * Math.PI); g.strokeStyle = '#fff'; g.lineWidth = w; g.stroke() }, dot = (g, x, y, r) => { g.beginPath(); g.arc(x, y, r, 0, 2 * Math.PI); g.fillStyle = '#fff'; g.fill() };
const icon = (n, f) => rec('i-' + n, [0, 0, 24, 24], f);
icon('fold', g => line(g, 'M12 6l-6 6 6 6M19 6l-6 6 6 6'));
icon('unfold', g => line(g, 'M12 6l6 6-6 6M5 6l6 6-6 6'));
icon('folders', g => line(g, 'M3.5 18V6.5A1.5 1.5 0 0 1 5 5h4l2 2.5h8A1.5 1.5 0 0 1 20.5 9v9a1.5 1.5 0 0 1-1.5 1.5H5A1.5 1.5 0 0 1 3.5 18z'));
icon('types', g => { ring(g, 7.5, 7.5, 3.5); line(g, 'M14 4h6.5v7H14zM7.500 14l4 6.500h-8zM14 14h6.500v6.500H14z') });
icon('large', g => line(g, 'M4 20V4M4 6h16M4 12h11M4 18h6'));
icon('old', g => { ring(g, 12, 12, 8.5); line(g, 'M12 7v5l3.5 2') });
icon('dup', g => line(g, 'M4 4h11v11H4zM19 9v9.500a1 1 0 0 1-1 1H9'));
icon('clean', g => line(g, 'M14 3l-3 8M6 11h11l2 9H4zM9 20v-4M14 20v-4'));
icon('again', g => line(g, 'M19.500 12a7.500 7.500 0 1 1-2.300-5.400M19.500 3.500v4.200h-4.200'));
icon('moon', g => line(g, 'M19.500 14.500A8 8 0 0 1 9.500 4.500a8 8 0 1 0 10 10z'));
icon('sun', g => { ring(g, 12, 12, 4.2); line(g, 'M12 2.800v2M12 19.200v2M2.800 12h2M19.200 12h2M5.500 5.500l1.400 1.400M17.100 17.100l1.400 1.400M18.500 5.500l-1.400 1.400M6.900 17.100l-1.400 1.400') });
icon('play', g => { solid(g, 'M11 3v12H4.500C6 10.500 8.500 6 11 3z'); solid(g, 'M13 6c3 2.200 5 5.300 5.800 9H13z', .65); solid(g, 'M3 17h18l-2.500 4h-13z') });
icon('about', g => { ring(g, 12, 12, 9); line(g, 'M12 11v5.500', 2.4); dot(g, 12, 7.6, 1.4) });
icon('close', g => line(g, 'M6 6l12 12M18 6L6 18', 2.4));
icon('right', g => solid(g, 'M9 6l7 6l-7 6z')); icon('down', g => solid(g, 'M6 9h12l-6 7z'));
rec('logo', [0, 0, 40, 40], g => { for (const [x, y, w, h, c] of [[9, 9, 12, 13, '#1b69b2'], [22.5, 9, 8.5, 7.5, '#2aadce'], [22.5, 18, 8.5, 13, '#027a58'], [9, 23.5, 12, 7.5, '#d98605']]) { g.beginPath(); g.roundRect(x, y, w, h, 1.5); g.fillStyle = c; g.fill() } g.strokeStyle = '#e8b65a'; g.lineWidth = 3; for (let i = 0; i < 18; i++) { const a = i * Math.PI / 9; g.beginPath(); g.arc(20, 20, 17, a, a + .265); g.stroke() } });

// file: count, then per sprite: name, box as four f32, length, instructions
const parts = [Buffer.from([sprites.length & 255, sprites.length >> 8])];
for (const s of sprites) { const h = Buffer.alloc(1 + s.name.length + 20); h[0] = s.name.length; h.write(s.name, 1); s.box.forEach((v, i) => h.writeFloatLE(v, 1 + s.name.length + i * 4)); h.writeUInt32LE(s.data.length, 17 + s.name.length); parts.push(h, s.data) }
const raw = Buffer.concat(parts), z = zlib.deflateRawSync(raw, { level: 9 });
fs.writeFileSync(here + 'assets/art.bin', z);
console.log(sprites.length, 'pictures,', raw.length, 'bytes,', z.length, 'packed');
