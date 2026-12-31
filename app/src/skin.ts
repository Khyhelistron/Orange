// A skin: colours, ground, shapes, type, movement, sounds and what stands on the first page. This file is plain data and arithmetic, no page parts.
// A skin only ever holds values from fixed lists, numbers and colours. Nothing in it is run, so one from a stranger can do no harm.

export type Colors = { accent: string; paper: string; ink: string; card?: string; foe?: string; elixir?: string; stop?: string };
export const BACKS = ["plain", "glow", "slice", "waves", "dots", "lines", "grain", "image"] as const;
export const FONTS = ["hanken", "segoe", "bahn", "serif", "mono", "round", "own"] as const;
export const PAGE_MOVES = ["rise", "slide", "zoom", "fade", "none"] as const;
export const WINS = ["roll", "burst", "juice", "none"] as const;
export const BIGS = ["balance", "rate", "streak"] as const;
export const CHARTS = ["line", "soft", "steps", "bars", "beads", "hours", "clock", "ring", "none"] as const;
/** How the chart appears, and how the big number changes. */
export const ENTERS = ["draw", "rise", "pop", "none"] as const;
export const COUNTS = ["roll", "up", "flip", "fade", "none"] as const;
export const PACKS = ["orange", "wood", "arena", "glass", "chip", "none"] as const;
export const EVENTS = ["open", "start", "stop", "win", "crowns3", "loss", "draw", "tower", "lost", "alert", "goal", "tick"] as const;
export type Event = (typeof EVENTS)[number];
export type Skin = {
  id: string; name: string; by: string; light?: Colors; dark?: Colors; logo: string;
  back: { kind: (typeof BACKS)[number]; power: number; image: string; veil: number; blur: number };
  shape: { round: number; edge: number; lift: number };
  type: { font: (typeof FONTS)[number]; own: string; weight: number };
  move: { page: (typeof PAGE_MOVES)[number]; pace: number; win: (typeof WINS)[number]; ground: boolean };
  home: { big: (typeof BIGS)[number]; chart: (typeof CHARTS)[number]; counts: boolean; enter: (typeof ENTERS)[number]; count: (typeof COUNTS)[number] };
  /** `own`: event -> name of a sound file inside the skin */
  sound: { pack: (typeof PACKS)[number]; own: Partial<Record<Event, string>> };
};
/** What a file or a code holds: the skin and its pictures, sounds and letters as data URLs. */
export type Packed = { orange: 1; skin: Skin; assets: Record<string, string> };

export const BASE: Skin = {
  id: "orange", name: "Orange", by: "", light: { accent: "#ff6200", paper: "#f5f3ef", ink: "#17181a", card: "#ffffff" }, dark: { accent: "#ff6200", paper: "#17181a", ink: "#f3f1ec", card: "#2a2b2f" }, logo: "#ff6200",
  back: { kind: "plain", power: 0.5, image: "", veil: 0.7, blur: 0 }, shape: { round: 1, edge: 0.5, lift: 0.5 }, type: { font: "hanken", own: "", weight: 700 },
  move: { page: "rise", pace: 1, win: "roll", ground: true }, home: { big: "balance", chart: "line", counts: true, enter: "draw", count: "roll" }, sound: { pack: "orange", own: {} },
};
/** Colours a slice of citrus really has. The slice is never blue. */
export const FRUIT = ["#ff6200", "#ff8a00", "#f5b800", "#8dbf1f", "#4f9a2c", "#ff5f6b", "#d3203a", "#17181a", "#f3f1ec"];

// ---------------------------------------------------------------- colour (OKLab: equal steps look equal)
type V = [number, number, number];
const lin = (v: number) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4), gam = (v: number) => (v <= 0.0031308 ? v * 12.92 : 1.055 * v ** (1 / 2.4) - 0.055);
const rgb = (hex: string): V => [1, 3, 5].map((i) => lin(parseInt(hex.slice(i, i + 2), 16) / 255)) as V;
const toLab = ([r, g, b]: V): V => {
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b), m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b), s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  return [0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s, 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s, 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s];
};
const toRgb = ([L, a, b]: V): V => {
  const l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3, m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3, s = (L - 0.0894841775 * a - 1.291485548 * b) ** 3;
  return [4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s, -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s, -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s];
};
const hexOf = (v: V) => `#${v.map((x) => Math.round(Math.min(1, Math.max(0, gam(Math.max(0, x)))) * 255).toString(16).padStart(2, "0")).join("")}`;
/** Out of what a screen can show? Then the colour gets paler, not another one. */
const fit = ([L, a, b]: V): string => {
  L = Math.min(1, Math.max(0, L));
  for (let k = 1; k > 0; k -= 0.04) { const v = toRgb([L, a * k, b * k]); if (v.every((x) => x >= -0.001 && x <= 1.001)) return hexOf(v); }
  return hexOf([L ** 3, L ** 3, L ** 3]);
};
export const lch = (hex: string) => { const [L, a, b] = toLab(rgb(hex)); return { l: L, c: Math.hypot(a, b), h: (Math.atan2(b, a) * 180) / Math.PI }; };
export const fromLch = (l: number, c: number, h: number) => fit([l, c * Math.cos((h * Math.PI) / 180), c * Math.sin((h * Math.PI) / 180)]);
export const mix = (a: string, b: string, k: number) => { const p = toLab(rgb(a)), q = toLab(rgb(b)); return fit(p.map((x, i) => x + (q[i] - x) * k) as V); };
export const lighter = (hex: string, d: number) => { const [L, a, b] = toLab(rgb(hex)); return fit([L + d, a, b]); };
const lum = (hex: string) => { const [r, g, b] = rgb(hex); return 0.2126 * r + 0.7152 * g + 0.0722 * b; };
export const contrast = (a: string, b: string) => { const x = lum(a), y = lum(b); return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05); };
export const isDark = (hex: string) => lum(hex) < 0.18;
/** The same colour, as much lighter or darker as it takes to be seen on `on`. */
export function ensure(hex: string, on: string, min: number) {
  if (contrast(hex, on) >= min) return hex;
  const { l, c, h } = lch(hex), way = isDark(on) ? 1 : -1;
  for (let d = 0.01; d < 1; d += 0.01) { const x = fromLch(l + way * d, c, h); if (contrast(x, on) >= min) return x; }
  return way > 0 ? "#ffffff" : "#000000";
}
const alpha = (hex: string, a: number) => { const n = parseInt(hex.slice(1), 16); return `rgb(${n >> 16} ${(n >> 8) & 255} ${n & 255} / ${+a.toFixed(3)})`; };

// ---------------------------------------------------------------- from a few choices to every value the page needs
const FAMILY: Record<string, [css: string, space: string]> = {
  hanken: ['Hanken, "Segoe UI Variable", "Segoe UI"', "-.045em"], segoe: ['"Segoe UI Variable Display", "Segoe UI"', "-.04em"], bahn: ['Bahnschrift, "Segoe UI"', "-.03em"], serif: ['"Sitka Display", "Sitka Text", Georgia', "-.035em"],
  mono: ['"Cascadia Mono", Consolas', "-.07em"], round: ['"Trebuchet MS", "Segoe UI"', "-.05em"], own: ['Hanken, "Segoe UI"', "-.03em"],
};
export const family = (s: Skin, own?: string) => `${s.type.font === "own" && own ? `"${own}", ` : ""}${FAMILY[s.type.font][0]}, "Microsoft YaHei UI", sans-serif`;
/** Which of its two versions a skin shows. One with a single version always shows that. */
export const side = (s: Skin, dark: boolean): Colors => (dark ? s.dark ?? s.light : s.light ?? s.dark) ?? BASE.light!;

export type Look = { vars: Record<string, string>; dark: boolean; c: Required<Colors> & { soft: string } };
/** `own`: name of the skin's own letters, once they are loaded. `busy`: the ground is a picture, texts need more strength. */
export function look(s: Skin, wantDark: boolean, own?: string): Look {
  const p = side(s, wantDark), dark = isDark(p.paper), paper = p.paper, ink = ensure(p.ink, paper, 7), picture = s.back.kind === "image";
  const card = p.card ?? (dark ? lighter(paper, 0.08) : mix(paper, "#ffffff", 0.88));
  const accent = ensure(p.accent, paper, 2.3), on = contrast("#170800", accent) >= 4.2 ? fromLch(0.16, 0.035, lch(accent).h) : ensure("#ffffff", accent, 4.2);
  // quiet text: the ink moved towards the paper, but never past the point where it gets hard to read
  let k = 0.5; while (k > 0 && Math.min(contrast(mix(ink, paper, k), paper), contrast(mix(ink, paper, k), card)) < (picture ? 7 : 5.6)) k -= 0.02;
  const soft = mix(ink, paper, Math.max(0, k)), elixir = ensure(p.elixir ?? (dark ? "#bd74ee" : "#9550c6"), paper, 4.5), stop = ensure(p.stop ?? (dark ? "#ff6078" : "#d2143a"), card, 4.5), foe = ensure(p.foe ?? ink, paper, 3);
  let q = 0.8; while (q > 0 && contrast(mix(ink, paper, q), paper) < 3.1) q -= 0.02;
  const quiet = mix(ink, paper, q), warm = dark ? mix(ink, "#fff6e8", 0.4) : mix(ink, "#6b4a2a", 0.55), e = s.shape.edge * 2, up = s.shape.lift * 2;
  // a defeat is drawn like text, unless wins already have that colour
  const near = (x: string, y: string) => { const [p, q] = [toLab(rgb(x)), toLab(rgb(y))]; return Math.hypot(p[0] - q[0], p[1] - q[1], p[2] - q[2]) < 0.16; };
  const down = near(accent, ink) ? ensure(near(foe, ink) ? mix(ink, paper, 0.45) : foe, paper, 3) : ink;
  const edge = (a: number) => (e ? `0 0 0 ${e > 1.4 ? 2 : 1}px ${alpha(warm, a * Math.min(1.6, 0.35 + 0.65 * e))}` : "0 0 #0000");
  const lift = (y: number, blur: number, a: number) => `0 ${y}px ${blur}px ${alpha(dark ? "#000000" : mix(ink, "#6b4a2a", 0.4), a * up)}`;
  const round = s.shape.round;
  return {
    dark, c: { accent, paper, ink, card, foe, elixir, stop, soft },
    vars: {
      "--bg": paper, "--top": lighter(paper, dark ? -0.018 : -0.01), "--end": lighter(paper, dark ? 0.018 : 0.009), "--ink": ink, "--soft": soft, "--card": card, "--raised": dark ? lighter(card, 0.09) : card, "--line": alpha(ink, dark ? 0.12 : 0.13), "--draw": quiet, "--loss": quiet, "--down": down,
      "--elixir": elixir, "--stop": stop, "--foe": foe, "--accent": accent, "--accent-hover": lighter(accent, lch(accent).l > 0.86 ? -0.04 : 0.035), "--on": on, "--logo": contrast(s.logo, paper) < 1.6 ? accent : s.logo,
      "--edge": e || !up ? edge(dark ? 0.13 : 0.24) : lift(1, 4, dark ? 0.5 : 0.16), "--edge-up": `${edge(dark ? 0.27 : 0.34)}, ${lift(3, 10, dark ? 0.3 : 0.14)}`, "--lift": up ? `${lift(1, 2, dark ? 0.3 : 0.06)}, ${lift(12, 32, dark ? 0.3 : 0.1)}, ${edge(0.08)}` : edge(0.3),
      "--pill": round >= 0.98 ? "999px" : `${(round * 20).toFixed(1)}px`, "--round": String(round),
      "--font": family(s, own), "--big-weight": String(s.type.weight), "--big-space": FAMILY[s.type.font][1], "--big-stroke": `${(0.036 + (0.062 * (s.type.weight - 400)) / 300).toFixed(3)}em`,
    },
  };
}

// ---------------------------------------------------------------- reading a skin from outside
const isHex = (v: unknown): v is string => typeof v === "string" && /^#[0-9a-f]{6}$/i.test(v);
const obj = (v: unknown): Record<string, unknown> => (v && typeof v === "object" && !Array.isArray(v) ? (v as Record<string, unknown>) : {});
const num = (v: unknown, a: number, b: number, d: number) => (typeof v === "number" && Number.isFinite(v) ? Math.round(Math.min(b, Math.max(a, v)) * 1000) / 1000 : d);
const one = <T extends string>(v: unknown, list: readonly T[], d: T): T => (list.includes(v as T) ? (v as T) : d);
const text = (v: unknown, max: number) => (typeof v === "string" ? [...v.normalize("NFC").replace(/[\p{C}\u2028\u2029]/gu, "").trim()].slice(0, max).join("") : "");
const key = (v: unknown) => (typeof v === "string" && /^[a-z0-9]{1,24}$/.test(v) ? v : "");
const colors = (v: unknown): Colors | undefined => {
  const c = obj(v);
  if (!isHex(c.accent) || !isHex(c.paper) || !isHex(c.ink)) return undefined;
  const out: Colors = { accent: c.accent.toLowerCase(), paper: c.paper.toLowerCase(), ink: c.ink.toLowerCase() };
  for (const k of ["card", "foe", "elixir", "stop"] as const) { const x = c[k]; if (isHex(x)) out[k] = x.toLowerCase(); }
  return out;
};
/** Builds a sound skin out of whatever comes in: known fields only, numbers within bounds, everything else as in `BASE`. */
export function clean(raw: unknown): Skin | null {
  const r = obj(raw), light = colors(r.light), dark = colors(r.dark), b = obj(r.back), h = obj(r.shape), y = obj(r.type), m = obj(r.move), o = obj(r.home), s = obj(r.sound), B = BASE;
  if (!light && !dark) return null;
  const own: Skin["sound"]["own"] = {};
  for (const e of EVENTS) { const k = key(obj(s.own)[e]); if (k) own[e] = k; }
  const image = key(b.image), font = key(y.own);
  return {
    id: key(r.id), name: text(r.name, 28) || "Skin", by: text(r.by, 28), ...(light && { light }), ...(dark && { dark }), logo: isHex(r.logo) ? r.logo.toLowerCase() : B.logo,
    back: { kind: b.kind === "image" && !image ? "plain" : one(b.kind, BACKS, "plain"), power: num(b.power, 0, 1, 0.5), image, veil: num(b.veil, 0, 1, 0.7), blur: num(b.blur, 0, 1, 0) },
    shape: { round: num(h.round, 0, 1, 1), edge: num(h.edge, 0, 1, 0.5), lift: num(h.lift, 0, 1, 0.5) },
    type: { font: y.font === "own" && !font ? "hanken" : one(y.font, FONTS, "hanken"), own: font, weight: Math.round(num(y.weight, 400, 900, 700) / 50) * 50 },
    move: { page: one(m.page, PAGE_MOVES, "rise"), pace: num(m.pace, 0.5, 2, 1), win: one(m.win, WINS, "roll"), ground: m.ground !== false },
    home: { big: one(o.big, BIGS, "balance"), chart: one(o.chart, CHARTS, "line"), counts: o.counts !== false, enter: one(o.enter, ENTERS, "draw"), count: one(o.count, COUNTS, "roll") },
    sound: { pack: one(s.pack, PACKS, "orange"), own },
  };
}
/** Files a skin may carry, by their first bytes; the name in the data URL is not trusted. */
const KINDS: [mime: string, head: RegExp][] = [["image/webp", /^RIFF....WEBP/s], ["image/jpeg", /^\xff\xd8\xff/], ["image/png", /^\x89PNG/], ["audio/wav", /^RIFF....WAVE/s], ["audio/ogg", /^OggS/], ["audio/mpeg", /^(ID3|\xff[\xe2-\xfb])/], ["font/woff2", /^wOF2/], ["font/ttf", /^(\x00\x01\x00\x00|true)/], ["font/otf", /^OTTO/]];
export const MAX_FILE = 9_000_000;
export function mimeOf(base64: string) { try { const head = atob(base64.slice(0, 24)); return KINDS.find(([, re]) => re.test(head))?.[0] ?? null; } catch { return null; } }
/**
 * Pictures and sounds from outside must be what the kit itself writes: one still WebP of at most 2560 pixels a side, 16-bit waves of at most 8 seconds.
 * A small file can unpack to something huge, and a skin is loaded again at every start.
 */
function harmless(mime: string, base64: string) {
  if (mime.startsWith("font/")) return true;
  const b = Uint8Array.from(atob(base64.slice(0, 80)), (c) => c.charCodeAt(0)), v = new DataView(b.buffer), four = (o: number) => String.fromCharCode(...b.subarray(o, o + 4));
  if (mime === "audio/wav") return base64.length < 2_050_000 && four(12) === "fmt " && v.getUint16(20, true) === 1 && v.getUint16(22, true) <= 2 && v.getUint32(24, true) === 48000 && v.getUint16(34, true) === 16;
  if (mime !== "image/webp") return false;
  const kind = four(12), u24 = (o: number) => v.getUint16(o, true) | (b[o + 2] << 16), l = v.getUint32(21, true);
  const size = kind === "VP8 " ? [v.getUint16(26, true) & 0x3fff, v.getUint16(28, true) & 0x3fff] : kind === "VP8L" ? [(l & 0x3fff) + 1, ((l >> 14) & 0x3fff) + 1] : kind === "VP8X" && !(b[20] & 2) ? [u24(24) + 1, u24(27) + 1] : null;
  return !!size && size[0] > 0 && size[1] > 0 && Math.max(...size) <= 2560;
}
/** The names of the files a skin really uses. */
export const usedBy = (s: Skin) => new Set([s.back.kind === "image" ? s.back.image : "", s.type.font === "own" ? s.type.own : "", ...Object.values(s.sound.own)].filter(Boolean));
export function unpack(content: string): Packed | null {
  try {
    const raw = obj(JSON.parse(content)), skin = raw.orange === 1 ? clean(raw.skin) : null;
    if (!skin) return null;
    const assets: Record<string, string> = {}, files = obj(raw.assets);
    for (const k of usedBy(skin)) {
      const v = files[k], data = typeof v === "string" && v.length < MAX_FILE * 1.4 ? /^data:[\w/+.-]*;base64,([\w+/=]+)$/.exec(v)?.[1] : undefined, mime = data && mimeOf(data);
      const wants = k === skin.back.image ? "image/" : k === skin.type.own ? "font/" : "audio/";
      if (mime && mime.startsWith(wants) && harmless(mime, data)) assets[k] = `data:${mime};base64,${data}`;
    }
    // a missing or odd file: the skin goes on without it
    if (!assets[skin.back.image]) { skin.back.image = ""; if (skin.back.kind === "image") skin.back.kind = "plain"; }
    if (!assets[skin.type.own]) { skin.type.own = ""; if (skin.type.font === "own") skin.type.font = "hanken"; }
    for (const [e, k] of Object.entries(skin.sound.own)) if (!assets[k]) delete skin.sound.own[e as Event];
    return { orange: 1, skin, assets };
  } catch { return null; }
}
const CODE = "ORANGE1";
/** Short enough for a chat: only what differs from the plain Orange skin, no files. */
export async function toCode(s: Skin) {
  const less = (a: Record<string, unknown>, b: Record<string, unknown>): Record<string, unknown> => Object.fromEntries(Object.entries(a).flatMap(([k, v]) => { const w = b[k]; if (JSON.stringify(v) === JSON.stringify(w)) return []; return [[k, v && w && typeof v === "object" && typeof w === "object" && k !== "light" && k !== "dark" ? less(v as Record<string, unknown>, w as Record<string, unknown>) : v]]; }));
  const lean = clean({ ...s, id: "", back: s.back.kind === "image" ? { ...s.back, kind: "plain", image: "" } : s.back, type: s.type.font === "own" ? { ...s.type, font: "hanken", own: "" } : s.type, sound: { ...s.sound, own: {} } })!;
  const diff = { ...less(lean, { ...BASE, light: undefined, dark: undefined, id: "" }) }, bytes = await through(new TextEncoder().encode(JSON.stringify(diff)), new CompressionStream("deflate-raw"));
  return `${CODE}.${btoa(String.fromCharCode(...bytes)).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "")}`;
}
export async function fromCode(code: string): Promise<Skin | null> {
  const m = /ORANGE1\.([\w-]{20,4000})/.exec(code.replace(/\s+/g, ""));
  if (!m) return null;
  try { return clean(JSON.parse(new TextDecoder().decode(await through(Uint8Array.from(atob(m[1].replace(/-/g, "+").replace(/_/g, "/")), (c) => c.charCodeAt(0)), new DecompressionStream("deflate-raw"), 60_000)))); } catch { return null; }
}
async function through(bytes: Uint8Array, by: CompressionStream | DecompressionStream, max = 1e7) {
  const r = new Blob([bytes as BlobPart]).stream().pipeThrough(by as ReadableWritablePair<Uint8Array, Uint8Array>).getReader(), out: number[] = [];
  for (;;) { const { done, value } = await r.read(); if (done) return Uint8Array.from(out); if (out.length + value.length > max) throw new Error("too long"); out.push(...value); }
}
