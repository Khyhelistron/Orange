// The window's copy of what the Rust side knows, plus texts. All data comes from there; nothing is made up here.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useSyncExternalStore } from "react";
import type { Event, Skin } from "./skin";
import { loadSkins, worn } from "./wardrobe";
import { hear } from "./sound";
import { hasResult, leave, moment, over, result, settle, told } from "./Party";
import table from "./strings.json";

export type Msg = { k: string; a?: Record<string, unknown> };
export type Sum = { matches: number; wins: number; losses: number; draws: number; balance: number; open?: number };
export type Live = { iid: string; k: number; e: number | null; tw: (number | null)[]; cr: [number, number]; at?: number };
export type Bot = {
  id: string; name: string; phase: string; running: boolean; want: boolean; up: number | null; session: Sum; limit: number;
  block: { kind: string; text: Msg } | null; error: Msg | null; pause: string; pause_left: number | null; live: Live | null;
  player: { name: string; trophies: number; tag: string } | null;
  tag_busy?: boolean; deck_bad?: boolean | number | null; odd?: Msg | null; then?: "pc" | "mumu" | null;
};
export type Preset = { id: string; name: string; set: Record<string, unknown> };
export type Account = { id: string; name: string; vm_index: number; adb_serial: string; tag: string };
export type Settings = {
  lang: string; theme: string; skin: string; skin_turn: "off" | "day" | "start"; instances: Account[]; stop_at: string; run_limit: number;
  schedule: { enabled: boolean; windows: [string, string][]; daily_limit: number }; breaks: { after_match_s: number; long_every: number; long_min: number };
  rules: { loss_streak: number; balance: number; win_goal: number; trophy_goal: number }; record: { enabled: boolean; keep: number; keep_gb: number; keep_wins: boolean };
  recovery: { enabled: boolean }; power: { enabled: boolean; min_battery: number; max_temp: number }; trophies: { api_key_set: boolean; min: number; email: string };
  home_view: "" | "wins" | "trophies"; home_chart: "" | Skin["home"]["chart"]; presets: Preset[]; intro: boolean; quiet: { enabled: boolean; from: string; to: string }; hotkeys: { enabled: boolean; pause: string; stop: string; mini: string }; remote_exciting: boolean;
  sound: { enabled: boolean; volume: number }; keep_awake: boolean; desktop_notify: boolean; close_to_tray: boolean; season: boolean;
  telegram: { enabled: boolean; token_set: boolean; chat_id: string }; discord: { enabled: boolean; token_set: boolean; user_id: string }; remote_matches: boolean; remote_incidents: boolean; shots_min: number; report: { enabled: boolean; at: string };
};
export type Link = { state: string; name: string; url: string; code: string };
export type State = {
  version: string; settings: Settings; bots: Bot[]; telegram: Link; discord: Link; autostart: boolean;
  off_in?: number | null; plan?: { next: string | null; checked: string | null; bad: Msg | null } | null; undo?: Msg | null; hotkeys_bad?: string[];
  /** A signed new version, and how far putting it in has come. */
  update?: { version: string | null; at: "" | "load" | "wait" | "swap"; part: number };
  login?: { on: boolean; ok: boolean; required?: boolean; kind?: "account" | "invite" | "daily" | ""; name?: string; accounts?: boolean; discord?: boolean; latest?: string | null; old?: boolean; valid_until?: number | null; offline_until?: number | null; busy?: boolean; wait?: number; say?: Msg | null };
  /** The other PCs of the account: `big` skins stay here because they do not fit. */
  sync?: { on: boolean; wiping: boolean; gone: boolean; last: number | null; busy: boolean; big: number };
  setup: { on: boolean; step: number; text: Msg | null; frac: number | null; left: number | null; need: "" | "help" | "google" | "supercell" | "trophies" | "bios" | "yes" | "retry"; guide: { key: string; menu: string; way: string[]; switch: string; name: string; help: string } | null; account: { busy: boolean; say: Msg | null; mailed: boolean } }; bot: { dir: string | null; python: string | null };
};
export type Row = { match_id: string; date: string; t: string; ticks: number; result: "win" | "loss" | "draw"; crowns_own: number; crowns_enemy: number; frames?: boolean; sure?: boolean; opp?: string; gain?: number; kept?: boolean };
export type Stats = {
  day: string | null; days: string[]; is_today: boolean; of_day: Sum; all: Sum; balance: { v: number; r: string; t: string }[]; trophies: { v: number; ts: number }[];
  trophies_now: number | null; recent: Row[]; rows?: Row[];
};
export type Away = { since: number; wins: number; losses: number; draws: number; restarts: number; events: { ts: number; text: Msg }[]; best: { date: string; t: string; why: Msg | null } | null };
type Store = { s: State | null; live: Record<string, Live | null>; stats: Record<string, Stats>; toasts: Toast[]; iid: string; door: Door };
/** The page for signing in, opened by hand or held open until everything on it is done; "new" begins with a new account. */
export type Door = "" | "in" | "new";
/** A message at the bottom; `act` is the button in it. */
export type Toast = { text: Msg; n: number; act?: [Key, () => void]; iid?: string; /** when it was said */ at: number };
/** What a message says, with the name in front when it is about another account than the one shown. */
export const spoken = (x: Toast) => { const i = x.iid && x.iid !== store.iid ? store.s!.bots.findIndex((b) => b.id === x.iid) : -1; return (i < 0 ? "" : `${store.s!.bots[i].name || t("account_n", { n: i + 1 })}: `) + t(x.text); };

// what a running match says several times a second: only the match itself and the small view listen, nobody else is drawn again for it
const lives: Store["live"] = {}, ears = new Set<() => void>();
const ear = (f: () => void) => { ears.add(f); return () => void ears.delete(f); }, tell = () => { if (!document.hidden) for (const f of ears) f(); };
document.addEventListener("visibilitychange", tell);
const setLive = (id: string, v: Live | null) => { lives[id] = v && { ...v, at: Date.now() }; tell(); };
export const useLive = (id: string) => useSyncExternalStore(ear, () => lives[id] ?? null);
export const useHasLive = (id: string) => useSyncExternalStore(ear, () => !!lives[id]);

let store: Store = { s: null, live: lives, stats: {}, toasts: [], iid: "1", door: "" };
const subs = new Set<() => void>();
export const state = () => store.s!;
const put = (p: Partial<Store>) => { store = { ...store, ...p }; for (const f of subs) f(); };
export const useStore = () => useSyncExternalStore((f) => { subs.add(f); return () => subs.delete(f); }, () => store);
export const setDoor = (door: Door) => put({ door });
/** Nobody gets past the page for signing in. The owner's version may be used without. */
export const locked = (s: State) => !!s.login?.on && s.login.required !== false && !s.login.ok;
/** The account shown right now. */
export const useBot = () => { const { s, iid } = useStore(); return s!.bots.find((b) => b.id === iid) ?? s!.bots[0]; };
export const showAccount = async (iid: string) => { if (!store.stats[iid]) await loadStats(iid); put({ iid }); void loadStats(iid); };

// ---------------------------------------------------------------- calls
let count = 0;
/** Messages wait for each other; the same one is not said twice in a row. */
export const say = (text: Msg, act?: Toast["act"], iid?: string) => { const l = store.toasts, same = l.at(-1); if (same && !act && same.iid === iid && JSON.stringify(same.text) === JSON.stringify(text)) return; put({ toasts: [...l.slice(-3), { text, n: ++count, act, iid, at: Date.now() }] }); };
export const said = (n: number) => { if (store.toasts.some((x) => x.n === n)) put({ toasts: store.toasts.filter((x) => x.n !== n) }); };
/** Takes back the last change of the settings and says which one it was. */
export const undo = () => void call<Msg | null>("undo").then((m) => m && say(m));
export const undoable = (text: Msg) => say(text, ["sk_undo", undo]);
export async function call<T = unknown>(cmd: string, args?: Record<string, unknown>): Promise<T | undefined> {
  try { return await invoke<T>(cmd, args); } catch (e) { if (e && typeof e === "object" && "k" in e) say(e as Msg); else console.error(cmd, e); }
}
/** Shows the change at once; Rust stores it and answers with the full state. */
export function change(patch: Record<string, unknown>) {
  if (store.s) put({ s: { ...store.s, settings: merge(store.s.settings, patch) as Settings } });
  void call("set_settings", { patch });
}
const plain = (v: unknown): v is Record<string, unknown> => !!v && typeof v === "object" && !Array.isArray(v);
const merge = (a: unknown, b: unknown): unknown => (plain(a) && plain(b) ? Object.fromEntries([...new Set([...Object.keys(a), ...Object.keys(b)])].map((k) => [k, k in b ? merge(a[k], b[k]) : a[k]])) : b);
const asked: Record<string, number> = {}; // of two answers under way the later question counts
export async function loadStats(id: string) {
  const n = (asked[id] = (asked[id] ?? 0) + 1), v = await call<Stats>("stats", { id });
  if (v && n === asked[id]) put({ stats: { ...store.stats, [id]: v } });
}

/** Is it the time of the day in which nothing may be heard? The window may go past midnight. */
function night(q?: Settings["quiet"]) {
  if (!q?.enabled) return false;
  const d = new Date(), now = d.getHours() * 60 + d.getMinutes(), [a, b] = [q.from, q.to].map((x) => +x.slice(0, 2) * 60 + +x.slice(3, 5));
  return a <= b ? now >= a && now < b : now >= a || now < b;
}
/** Plays one of the app's sounds in the skin that is worn. */
export function sound(e: Event) { const c = store.s?.settings; if (c?.sound.enabled && !night(c.quiet)) void hear(e, c.sound.volume, worn(c.skin)); }

export async function connect() {
  const phases: Record<string, string> = {};
  await Promise.all([
    listen<State>("state", ({ payload: s }) => {
      // the account that was shown is gone
      const there = s.bots.some((b) => b.id === store.iid); put(there ? { s } : { s, iid: s.bots[0].id });
      if (!there) void loadStats(store.iid);
    }),
    listen<Live>("live", ({ payload: v }) => { if (hasResult(v.iid)) leave(v.iid); setLive(v.iid, settle(v, lives[v.iid] ?? null)); }),
    listen<{ iid: string; phase: string }>("phase", ({ payload: { iid, phase } }) => {
      const before = phases[iid]; phases[iid] = phase;
      if (phase === "starting" && before !== "recovering") moment("start", { iid });
      // whether it stopped or failed stands in the state that follows
      if (phase === "stopped") setTimeout(() => moment(store.s?.bots.find((b) => b.id === iid)?.error ? "alert" : "stop", { iid }), 150);
      if (phase === "stopping") return;
      if (phase === "lobby" && before === "match") over(iid, lives[iid] ?? null);
      else if (["match", "starting", "recovering"].includes(phase) || (phase === "stopped" && !(before === "stopping" && hasResult(iid)))) leave(iid);
      setLive(iid, null);
    }),
    listen<Row & { iid: string }>("match", ({ payload: r }) => { result(r.iid, r, lives[r.iid] ?? null); setLive(r.iid, null); void loadStats(r.iid); }),
    listen<{ iid: string }>("stats", (e) => void loadStats(e.payload.iid)), // results that were corrected later
    listen("skins", () => void loadSkins()), // changed on another PC
    listen<Msg & { iid?: string }>("toast", ({ payload: { iid, ...m } }) => { say(m, undefined, iid); told(m); }),
  ]);
  const s = await invoke<State>("get_state");
  for (const b of s.bots) { phases[b.id] = b.phase; lives[b.id] = b.live && { ...b.live, at: Date.now() }; }
  put({ s, iid: s.bots[0].id });
  // first start: the language Windows uses, English when we do not have it
  if (!s.settings.lang) change({ lang: LANGS.find(([l]) => navigator.language.toLowerCase().startsWith(l))?.[0] ?? "en" });
  await loadStats(store.iid);
}

// ---------------------------------------------------------------- texts
export const LANGS = [["de", "Deutsch"], ["en", "English"], ["fr", "Français"], ["es", "Español"], ["it", "Italiano"], ["pt", "Português"], ["ru", "Русский"], ["zh", "中文"]] as const;
export type Key = keyof typeof table;
export const lang = () => store.s?.settings.lang || "de";
export function t(k: Key | Msg, a?: Record<string, unknown>): string {
  const [key, args] = typeof k === "string" ? [k, a] : [k.k as Key, k.a];
  const row = table[key] as string[] | undefined;
  const text = row?.[Math.max(0, LANGS.findIndex(([l]) => l === lang()))] ?? key;
  // {n} is a value, {n:win|wins} the word that fits it
  return text.replace(/\{(\w+)(?::([^|}]*)\|([^}]*))?\}/g, (_, n, one, many) => (one === undefined ? (typeof args?.[n] === "number" && key !== "why_ended" ? num(args[n] as number) : String(args?.[n] ?? "")) : new Intl.PluralRules(lang()).select(Number(args?.[n])) === "one" ? one : many));
}
export const num = (v: number, o?: Intl.NumberFormatOptions) => new Intl.NumberFormat(lang(), o).format(v).replace("-", "−");
export const signed = (v: number) => num(v, { signDisplay: "exceptZero" });
export const day = (iso: string) => new Intl.DateTimeFormat(lang(), { day: "numeric", month: "long" }).format(new Date(`${iso}T12:00`));
