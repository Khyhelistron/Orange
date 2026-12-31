// The mark: a slice of orange. The app draws it from app/src/slice.ts; this writes the pages symbol.ps1 takes the icons from.
import { writeFileSync } from "node:fs";
import { shape } from "../app/src/slice.ts";
const O = "#ff6200", CREAM = "#fff7ee", rad = Math.PI / 180;
/** The slice as in the app. */
export const slice = (c) => { const p = shape(0); return `<circle cx="50" cy="50" r="${50 - p.rind / 2}" fill="none" stroke="${c}" stroke-width="${p.rind}"/><path d="${p.d}" fill="${c}" stroke="${c}" stroke-width="${p.edge}" stroke-linejoin="round"/>`; };
/** Small icons: fewer pieces and a thicker rind (n pieces up to radius r, g half the gap, w rounds the corners). */
export const bold = (c, { n = 5, r = 29, g = 5, w = 7, rind = 12 } = {}) => {
  const half = 180 / n, at = (r, d) => `${(50 + r * Math.sin(d * rad)).toFixed(2)} ${(50 - r * Math.cos(d * rad)).toFixed(2)}`, e = half - Math.asin(g / r) / rad;
  const d = Array.from({ length: n }, (_, i) => `M${at(g / Math.sin(half * rad), i * 2 * half)}L${Array.from({ length: 13 }, (_, k) => at(r, i * 2 * half - e + (e * k) / 6)).join("L")}Z`).join("");
  return `<circle cx="50" cy="50" r="${50 - rind / 2}" fill="none" stroke="${c}" stroke-width="${rind}"/><path d="${d}" fill="${c}" stroke="${c}" stroke-width="${w}" stroke-linejoin="round"/>`;
};
// the smallest ones: only the six pieces, a rind would blur
const tiny = (c) => `<g transform="rotate(30 50 50)">${bold(c, { n: 6, r: 47, g: 7, w: 5, rind: 0 })}</g>`;
const tile = (n) => { const s = n < 26 ? 0.84 : n < 40 ? 0.8 : 0.72; return `<rect width="100" height="100" rx="${n < 26 ? 20 : 23}" fill="${O}"/><g transform="translate(50 50) scale(${s}) translate(-50 -50)">${n < 26 ? tiny(CREAM) : n < 40 ? bold(CREAM) : slice(CREAM)}</g>`; };
const page = (name, n, body) => writeFileSync(new URL(`./logo/symbol-${name}.html`, import.meta.url), `<!doctype html><style>*{margin:0}html{overflow:hidden}svg{display:block;width:${n}px;height:${n}px}</style><svg viewBox="0 0 100 100">${body}</svg>`);
if (process.argv[1].endsWith("marke.mjs")) {
  for (const n of [16, 20, 24, 32, 40, 48, 64, 128, 256, 512]) page(n, n, tile(n));
  // beside the clock: orange while the bot plays, grey while it is off
  page("wach", 32, tiny(O)); page("schlaf", 32, tiny("#8d8d8d"));
}
