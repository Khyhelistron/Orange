// The skins Orange comes with, the user's own ones, and which of them the window wears.
import { invoke } from "@tauri-apps/api/core";
import { useMemo, useSyncExternalStore } from "react";
import { BASE, type Look, look, type Packed, type Skin, clean, usedBy } from "./skin";

type Rough = { [K in keyof Skin]?: Skin[K] extends string ? Skin[K] : Partial<Skin[K]> };
const make = (s: Rough): Skin => { const b = clean({ ...s, light: s.light, dark: s.dark, back: { ...s.back }, shape: { ...s.shape }, type: { ...s.type }, move: { ...s.move }, home: { ...s.home }, sound: { ...s.sound } }); if (!b) throw new Error(`${s.id}`); return b; };
/** Named after citrus fruit where the colour comes from one; the slice keeps a colour such a fruit can have. */
export const SHIPPED: Skin[] = [
  BASE,
  make({ id: "blood", name: "Blutorange", dark: { accent: "#ff4438", paper: "#1c0f12", ink: "#f8ece6", foe: "#e9d3c4", elixir: "#c58bff" }, logo: "#e02a3c", back: { kind: "glow", power: 0.6 }, shape: { round: 1, edge: 0.4, lift: 0.7 }, move: { page: "zoom", win: "juice" }, sound: { pack: "arena" }, home: { chart: "soft", enter: "rise" } }),
  make({ id: "lime", name: "Limette", light: { accent: "#5ba312", paper: "#f3f7ea", ink: "#15210e" }, dark: { accent: "#9bd62b", paper: "#10170c", ink: "#eef4e4" }, logo: "#8dbf1f", back: { kind: "slice", power: 0.5 }, move: { page: "slide" }, sound: { pack: "wood" }, home: { chart: "beads", enter: "pop", count: "up" } }),
  make({ id: "lemon", name: "Zitrone", light: { accent: "#221a04", paper: "#ffdc3d", ink: "#221a04", card: "#fff1a8", foe: "#94690a", elixir: "#8433c4" }, dark: { accent: "#ffd21f", paper: "#19170f", ink: "#f8f3df" }, logo: "#221a04", back: { kind: "plain", power: 0.5 }, shape: { round: 0.7, edge: 0.7, lift: 0.2 }, move: { page: "rise", win: "burst" }, home: { chart: "steps", count: "flip" } }),
  make({ id: "grape", name: "Grapefruit", light: { accent: "#f8475f", paper: "#fff1ec", ink: "#2b1217", elixir: "#8a4bd0" }, dark: { accent: "#ff6f80", paper: "#211215", ink: "#ffeae5" }, logo: "#ff5f6b", back: { kind: "waves", power: 0.5 }, type: { weight: 800 }, move: { page: "slide", win: "juice" }, sound: { pack: "glass" }, home: { chart: "ring", enter: "pop", count: "up" } }),
  make({ id: "berga", name: "Bergamotte", dark: { accent: "#d9b04a", paper: "#0f1a15", ink: "#f2ecdc", foe: "#a9c1b3" }, logo: "#d3b23c", back: { kind: "lines", power: 0.35 }, shape: { round: 0.12, edge: 0.6, lift: 0.3 }, type: { font: "serif", weight: 400 }, move: { page: "fade", pace: 0.8, win: "roll" }, sound: { pack: "glass" }, home: { chart: "clock", enter: "pop", count: "fade" } }),
  make({ id: "paper", name: "Papier", light: { accent: "#d8430b", paper: "#f0e9db", ink: "#26211b", card: "#fbf6ea" }, logo: "#ff6200", back: { kind: "grain", power: 0.35 }, shape: { round: 0.2, edge: 0.9, lift: 0 }, type: { font: "serif", weight: 600 }, move: { page: "fade" }, sound: { pack: "wood" }, home: { chart: "line", count: "flip" } }),
  make({ id: "night", name: "Mitternacht", dark: { accent: "#ff7a1a", paper: "#000000", ink: "#ece8e1", card: "#161616" }, logo: "#ff6200", back: { kind: "plain" }, shape: { round: 1, edge: 0.6, lift: 0 }, move: { page: "fade", pace: 0.8, win: "none" }, home: { chart: "soft", enter: "pop", count: "fade" } }),
  make({ id: "term", name: "Konsole", dark: { accent: "#ff9a2e", paper: "#0c100d", ink: "#dfeadf", foe: "#7fb08a", card: "#151b16" }, logo: "#ff8a00", back: { kind: "dots", power: 0.5 }, shape: { round: 0, edge: 1, lift: 0 }, type: { font: "mono", weight: 600 }, move: { page: "none", win: "burst" }, sound: { pack: "chip" }, home: { chart: "bars", enter: "rise", count: "flip" } }),
  make({ id: "arena", name: "Arena", dark: { accent: "#ff7d12", paper: "#241a14", ink: "#f8eedd", foe: "#d8c3a0", card: "#38291f" }, logo: "#ff6200", back: { kind: "glow", power: 0.35 }, shape: { round: 0.35, edge: 0.8, lift: 0.9 }, type: { font: "bahn", weight: 700 }, move: { page: "slide", pace: 1.2, win: "burst" }, sound: { pack: "arena" }, home: { chart: "hours", enter: "rise", count: "up" } }),
  make({ id: "spritz", name: "Spritz", light: { accent: "#ff4d12", paper: "#fff2df", ink: "#33170c" }, dark: { accent: "#ff6a2b", paper: "#25130b", ink: "#ffeeda" }, logo: "#ff6200", back: { kind: "glow", power: 1 }, shape: { round: 1, edge: 0.25, lift: 0.8 }, move: { page: "zoom", win: "juice" }, sound: { pack: "glass" }, home: { chart: "beads", enter: "draw" } }),
  make({ id: "ink", name: "Schwarzweiß", light: { accent: "#17181a", paper: "#fafafa", ink: "#111112", foe: "#8c8c8c", elixir: "#5a5a5a" }, dark: { accent: "#f4f4f4", paper: "#101011", ink: "#f4f4f4", foe: "#7d7d7d", elixir: "#a8a8a8" }, logo: "#ff6200", back: { kind: "plain" }, shape: { round: 0.5, edge: 1, lift: 0 }, type: { font: "segoe", weight: 600 }, move: { page: "fade", win: "roll" }, home: { chart: "steps", count: "fade" } }),
];

/** `dark`: which version of the draft one is looking at; null: the one the theme asks for. */
type Book = { own: Skin[]; draft: Skin | null; dark: boolean | null; n: number };
let book: Book = { own: [], draft: null, dark: null, n: 0 };
const subs = new Set<() => void>();
const put = (p: Partial<Book>) => { book = { ...book, ...p, n: book.n + 1 }; for (const f of subs) f(); };
export const useBook = () => useSyncExternalStore((f) => { subs.add(f); return () => subs.delete(f); }, () => book);
export const skinOf = (id: string) => SHIPPED.find((s) => s.id === id) ?? book.own.find((s) => s.id === id) ?? BASE;
/** A skin being built is worn at once, by the whole window. */
export const setDraft = (draft: Skin | null, dark = book.dark) => put({ draft, dark: draft ? dark : null });
export const building = () => !!book.draft;
export const worn = (id: string) => book.draft ?? skinOf(id);

// ---------------------------------------------------------------- files inside skins
/** `<skin>/<file>` -> address for the page. Built skins keep theirs under "draft" until they are saved. */
const files = new Map<string, string>(), data = new Map<string, string>(), fonts = new Set<string>();
const bytes = (url: string) => Uint8Array.from(atob(url.slice(url.indexOf(",") + 1)), (c) => c.charCodeAt(0));
export const asBytes = (id: string, name: string) => { const d = data.get(`${id}/${name}`); return d ? bytes(d).buffer : null; };
export const asData = (id: string, name: string) => data.get(`${id}/${name}`);
/** Puts a file into the skin that is being built. */
export async function keep(id: string, name: string, url: string) { data.set(`${id}/${name}`, url); await ready(id, name); }
async function ready(id: string, name: string) {
  const k = `${id}/${name}`, url = data.get(k);
  if (!url) return;
  if (url.startsWith("data:font/")) {
    const f = `skin-${id}-${name}`;
    if (!fonts.has(f)) { try { document.fonts.add(await new FontFace(f, bytes(url)).load()); fonts.add(f); } catch { data.delete(k); } }
    files.set(k, f);
  } else { const old = files.get(k); if (old) URL.revokeObjectURL(old); files.set(k, URL.createObjectURL(new Blob([bytes(url)], { type: url.slice(5, url.indexOf(";")) }))); }
}
/** Loads what a skin carries, then draws again. */
export async function load(s: Skin) {
  const need = [...usedBy(s)].filter((n) => s.id && !files.has(`${s.id}/${n}`));
  if (!need.length) return;
  await Promise.all(need.map(async (n) => { const d = data.get(`${s.id}/${n}`) ?? (await invoke<string | null>("skin_file", { id: s.id, name: n }).catch(() => null)); if (d) { data.set(`${s.id}/${n}`, d); await ready(s.id, n); } }));
  put({});
}
export const fileOf = (s: Skin, name: string) => files.get(`${s.id}/${name}`);

// ---------------------------------------------------------------- the own ones
export async function loadSkins() {
  const all = await invoke<unknown[]>("skins").catch(() => []);
  put({ own: all.map(clean).filter((s): s is Skin => !!s?.id && !SHIPPED.some((x) => x.id === s.id)) });
  return book.own;
}
export const newId = () => `s${Date.now().toString(36)}${Math.floor(Math.random() * 1296).toString(36)}`;
export async function packed(s: Skin): Promise<Packed> {
  await load(s);
  return { orange: 1, skin: s, assets: Object.fromEntries([...usedBy(s)].flatMap((n) => { const d = asData(s.id, n); return d ? [[n, d]] : []; })) };
}
export async function save(p: Packed) {
  await invoke("skin_put", { skin: p });
  for (const [n, d] of Object.entries(p.assets)) await keep(p.skin.id, n, d);
  put({ own: [...book.own.filter((s) => s.id !== p.skin.id), p.skin].sort((a, b) => (a.id < b.id ? -1 : 1)) });
}
export async function remove(id: string) {
  await invoke("skin_del", { id });
  put({ own: book.own.filter((s) => s.id !== id) });
}

/** The skin and its values for the page. */
export function useLook(s: Skin, dark: boolean): Look {
  const { n } = useBook(), font = s.type.font === "own" ? fileOf(s, s.type.own) : undefined;
  return useMemo(() => look(s, dark, font), [s, dark, font, n]);
}
