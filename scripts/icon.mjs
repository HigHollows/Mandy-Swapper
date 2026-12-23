// Génère l'icône originale de Mandy Swapper (1024x1024) sans dépendance.
import { writeFileSync } from "node:fs";
import { deflateSync, crc32 } from "node:zlib";
const S = 1024, px = Buffer.alloc((S * 4 + 1) * S);
const seg = (x, y, ax, ay, bx, by) => {
  const t = Math.max(0, Math.min(1, ((x - ax) * (bx - ax) + (y - ay) * (by - ay)) / ((bx - ax) ** 2 + (by - ay) ** 2)));
  return Math.hypot(x - ax - t * (bx - ax), y - ay - t * (by - ay));
};
const M = [[280, 720, 280, 320], [280, 320, 512, 560], [512, 560, 744, 320], [744, 320, 744, 720]];
for (let y = 0; y < S; y++) for (let x = 0; x < S; x++) {
  const i = y * (S * 4 + 1) + 1 + x * 4;
  const r = 230, dx = Math.max(r - x, x - (S - r), 0), dy = Math.max(r - y, y - (S - r), 0);
  const a = Math.max(0, Math.min(1, r - Math.hypot(dx, dy)));
  const t = (x + y) / (2 * S);
  let c = [18 + 20 * t, 16 + 8 * t, 30 + 26 * t];
  const d = Math.min(...M.map((s) => seg(x, y, ...s)));
  const k = Math.max(0, Math.min(1, 56 - d));
  const g = [255 - 80 * t, 130 - 20 * t, 140 + 110 * t];
  c = c.map((v, n) => v * (1 - k) + g[n] * k);
  px.set([c[0], c[1], c[2], a * 255], i);
}
const chunk = (type, data) => {
  const b = Buffer.concat([Buffer.from(type), data]), len = Buffer.alloc(4), crc = Buffer.alloc(4);
  len.writeUInt32BE(data.length); crc.writeUInt32BE(crc32(b) >>> 0);
  return Buffer.concat([len, b, crc]);
};
const ihdr = Buffer.alloc(13);
ihdr.writeUInt32BE(S, 0); ihdr.writeUInt32BE(S, 4); ihdr.set([8, 6, 0, 0, 0], 8);
writeFileSync("app-icon.png", Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk("IHDR", ihdr), chunk("IDAT", deflateSync(px)), chunk("IEND", Buffer.alloc(0))]));
