// Makes everything the program needs from the original logo, assets/brand/melofy-rose.png:
// the star as a path on a 24 grid, and the Windows icon in all sizes. Run: node tools/brand.js
const fs = require('fs'), path = require('path'), zlib = require('zlib');
const folder = path.join(__dirname, '..', 'assets', 'brand');
const { read, write } = require('./png');
const logo = read(path.join(folder, 'melofy-rose.png'));

// ---- The star ------------------------------------------------------------------------------
// White on rose: green is 255 in the star and below 130 around it. The outline runs in the middle.
// The half keeps the edge off every pixel value, so that no line runs exactly through a pixel.
const EDGE = 190.5, W = logo.width, H = logo.height;
const green = (x, y) => logo.rgba[(y * W + x) * 4 + 1];
function outlines() {
  const next = new Map(), key = p => p.map(v => v.toFixed(4)).join();
  // Always from the smaller corner: two neighbours must find the very same point, or the line breaks.
  const cut = (x1, y1, x2, y2) => { if (x1 > x2 || y1 > y2) [x1, y1, x2, y2] = [x2, y2, x1, y1]; const a = green(x1, y1), b = green(x2, y2), t = (EDGE - a) / (b - a); return [x1 + (x2 - x1) * t, y1 + (y2 - y1) * t]; };
  for (let y = 0; y < H - 1; y++) for (let x = 0; x < W - 1; x++) {
    const c = [[x, y], [x + 1, y], [x + 1, y + 1], [x, y + 1]], inside = c.map(p => green(...p) > EDGE);
    const cuts = [];
    for (let i = 0; i < 4; i++) { const j = (i + 1) % 4; if (inside[i] !== inside[j]) cuts.push([cut(...c[i], ...c[j]), inside[i]]); }
    // From the side where the star is left to the side where it is entered, so that all lines turn one way.
    for (let i = 0; i < cuts.length; i += 2) {
      const [a, b] = cuts[i][1] ? [cuts[i], cuts[i + 1]] : [cuts[i + 1], cuts[i]];
      next.set(key(a[0]), [a[0], b[0]]);
    }
  }
  const found = [];
  while (next.size) {
    const line = []; let [k] = next.keys();
    while (next.has(k)) { const [from, to] = next.get(k); next.delete(k); line.push(from); k = key(to); }
    if (Math.hypot(line[0][0] - line.at(-1)[0], line[0][1] - line.at(-1)[1]) > 3) throw new Error('an outline is not closed');
    if (line.length > 40) found.push(line);
  }
  return found;
}
// Leaves out points that lie closer than `off` to the line between their neighbours.
function simple(line, off) {
  const far = (p, a, b) => { const dx = b[0] - a[0], dy = b[1] - a[1], l = Math.hypot(dx, dy); return l ? Math.abs(dy * (p[0] - a[0]) - dx * (p[1] - a[1])) / l : Math.hypot(p[0] - a[0], p[1] - a[1]); };
  const part = (i, j) => { let most = 0, at = 0; for (let k = i + 1; k < j; k++) { const d = far(line[k], line[i], line[j]); if (d > most) { most = d; at = k; } }
    return most > off ? [...part(i, at), ...part(at, j)] : [line[i]]; };
  let apart = 0; for (let k = 1; k < line.length; k++) if (Math.hypot(line[k][0] - line[0][0], line[k][1] - line[0][1]) > Math.hypot(line[apart][0] - line[0][0], line[apart][1] - line[0][1])) apart = k;
  line.push(line[0]); return [...part(0, apart), ...part(apart, line.length - 1)];
}
const lines = outlines().map(line => simple(line, 0.7)), all = lines.flat();
const left = Math.min(...all.map(p => p[0])), right = Math.max(...all.map(p => p[0])), top = Math.min(...all.map(p => p[1])), bottom = Math.max(...all.map(p => p[1]));
const scale = 24 / (right - left), low = (24 - (bottom - top) * scale) / 2;
const place = p => [(p[0] - left) * scale, (p[1] - top) * scale + low].map(v => +v.toFixed(2)).join(' ');
const star = lines.map(line => 'M' + line.map(place).join('L') + 'Z').join('');
fs.writeFileSync(path.join(folder, 'star.svg'), `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="currentColor" d="${star}"/></svg>\n`);
console.log(`star: ${lines.length} outlines, ${all.length} points, ${star.length} letters`);

// ---- The icon ------------------------------------------------------------------------------
// Small sizes show a tighter part of the logo, otherwise the star is lost in its margin.
function icon(size) {
  const shown = size <= 24 ? 740 : size <= 48 ? 800 : 900, x0 = (left + right - shown) / 2, y0 = (top + bottom - shown) / 2;
  const out = Buffer.alloc(size * size * 4), step = shown / size, round = size * 0.2, N = 8;
  for (let y = 0; y < size; y++) for (let x = 0; x < size; x++) {
    const sum = [0, 0, 0]; let inside = 0;
    for (let j = 0; j < N; j++) for (let i = 0; i < N; i++) {
      const u = x + (i + .5) / N, v = y + (j + .5) / N;
      const dx = Math.max(round - u, u - (size - round), 0), dy = Math.max(round - v, v - (size - round), 0);
      if (dx * dx + dy * dy <= round * round) inside++;
      const sx = Math.min(W - 1, Math.max(0, Math.floor(x0 + u * step))), sy = Math.min(H - 1, Math.max(0, Math.floor(y0 + v * step)));
      for (let c = 0; c < 3; c++) sum[c] += logo.rgba[(sy * W + sx) * 4 + c];
    }
    for (let c = 0; c < 3; c++) out[(y * size + x) * 4 + c] = Math.round(sum[c] / (N * N));
    out[(y * size + x) * 4 + 3] = Math.round(inside * 255 / (N * N));
  }
  return out;
}
// Up to 128 as plain pictures, which every part of Windows can read; 256 as PNG, as Windows wants it.
function bitmap(size, rgba) {
  const head = Buffer.alloc(40), mask = Buffer.alloc(Math.ceil(size / 32) * 4 * size), data = Buffer.alloc(size * size * 4);
  head.writeUInt32LE(40, 0); head.writeInt32LE(size, 4); head.writeInt32LE(size * 2, 8); head.writeUInt16LE(1, 12); head.writeUInt16LE(32, 14);
  for (let y = 0; y < size; y++) for (let x = 0; x < size; x++) {
    const from = ((size - 1 - y) * size + x) * 4, to = (y * size + x) * 4;
    data[to] = rgba[from + 2]; data[to + 1] = rgba[from + 1]; data[to + 2] = rgba[from]; data[to + 3] = rgba[from + 3];
  }
  return Buffer.concat([head, data, mask]);
}
const sizes = [16, 20, 24, 32, 40, 48, 64, 96, 128, 256];
const parts = sizes.map(size => { const rgba = icon(size); return size === 256 ? write(size, size, rgba) : bitmap(size, rgba); });
const head = Buffer.alloc(6 + 16 * sizes.length); head.writeUInt16LE(1, 2); head.writeUInt16LE(sizes.length, 4);
let at = head.length;
sizes.forEach((size, i) => { const e = 6 + 16 * i; head[e] = head[e + 1] = size % 256; head.writeUInt16LE(1, e + 4); head.writeUInt16LE(32, e + 6);
  head.writeUInt32LE(parts[i].length, e + 8); head.writeUInt32LE(at, e + 12); at += parts[i].length; });
fs.writeFileSync(path.join(folder, 'melofy.ico'), Buffer.concat([head, ...parts]));
fs.writeFileSync(path.join(folder, 'melofy-256.png'), parts.at(-1));
console.log(`icon: ${sizes.join(', ')} pixels, ${at} bytes`);
if (process.argv[2]) { // A picture of all sizes side by side, for looking.
  const w = 1000, rgba = Buffer.alloc(w * 280 * 4, 255); let x0 = 10;
  sizes.forEach(size => { const p = icon(size); if (x0 + size > w) return; for (let y = 0; y < size; y++) for (let x = 0; x < size; x++) { const f = (y * size + x) * 4, t = ((y + 10) * w + x0 + x) * 4, a = p[f + 3] / 255; for (let c = 0; c < 3; c++) rgba[t + c] = 32 * (1 - a) + p[f + c] * a; } x0 += size + 12; });
  fs.writeFileSync(process.argv[2], write(w, 280, rgba));
}
