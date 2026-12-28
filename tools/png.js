// Reads and writes PNG files with 8 bits per channel, using only what Node.js brings along.
const fs = require('fs'), zlib = require('zlib');
exports.read = file => {
  const b = fs.readFileSync(file), data = []; let at = 8, width, height, kind;
  while (at < b.length) {
    const length = b.readUInt32BE(at), type = b.toString('latin1', at + 4, at + 8), body = b.subarray(at + 8, at + 8 + length);
    if (type === 'IHDR') { width = body.readUInt32BE(0); height = body.readUInt32BE(4); kind = body[9]; if (body[8] !== 8 || (kind !== 2 && kind !== 6) || body[12]) throw Error(`${file}: only plain RGB or RGBA`); }
    if (type === 'IDAT') data.push(body);
    at += length + 12;
  }
  const n = kind === 6 ? 4 : 3, row = width * n, raw = zlib.inflateSync(Buffer.concat(data)), out = Buffer.alloc(row * height);
  for (let y = 0; y < height; y++) {
    const filter = raw[y * (row + 1)];
    for (let x = 0; x < row; x++) {
      const i = y * row + x, a = x >= n ? out[i - n] : 0, up = y ? out[i - row] : 0, c = x >= n && y ? out[i - row - n] : 0, p = a + up - c;
      const da = Math.abs(p - a), db = Math.abs(p - up), dc = Math.abs(p - c);
      out[i] = raw[y * (row + 1) + 1 + x] + [0, a, up, (a + up) >> 1, da <= db && da <= dc ? a : db <= dc ? up : c][filter];
    }
  }
  if (n === 4) return { width, height, rgba: out };
  const rgba = Buffer.alloc(width * height * 4, 255);
  for (let i = 0; i < width * height; i++) out.copy(rgba, i * 4, i * 3, i * 3 + 3);
  return { width, height, rgba };
};
const table = Array.from({ length: 256 }, (_, n) => { for (let k = 0; k < 8; k++) n = n & 1 ? 0xEDB88320 ^ (n >>> 1) : n >>> 1; return n >>> 0; });
const crc = b => { let c = ~0; for (const v of b) c = table[(c ^ v) & 255] ^ (c >>> 8); return ~c >>> 0; };
const chunk = (type, body) => { const b = Buffer.alloc(body.length + 12); b.writeUInt32BE(body.length, 0); b.write(type, 4, 'latin1'); body.copy(b, 8); b.writeUInt32BE(crc(b.subarray(4, body.length + 8)), body.length + 8); return b; };
exports.write = (width, height, rgba) => {
  const head = Buffer.alloc(13); head.writeUInt32BE(width, 0); head.writeUInt32BE(height, 4); head[8] = 8; head[9] = 6;
  const raw = Buffer.alloc((width * 4 + 1) * height);
  for (let y = 0; y < height; y++) rgba.copy(raw, y * (width * 4 + 1) + 1, y * width * 4, (y + 1) * width * 4);
  return Buffer.concat([Buffer.from('\x89PNG\r\n\x1a\n', 'latin1'), chunk('IHDR', head), chunk('IDAT', zlib.deflateSync(raw, { level: 9 })), chunk('IEND', Buffer.alloc(0))]);
};
