// Moments: what happens is told here once, and sound and picture follow together.
import { useSyncExternalStore } from "react";
import type { Event } from "./skin";
import { type Bot, type Live, type Msg, type Row, sound, state, useHasLive } from "./store";
import { worn } from "./wardrobe";

/** `iid`: the account it happened to. `show`: only a look at it, asked for in the kit. */
export type Ask = { kind: Event; n: number; iid?: string; crowns: [number, number]; show?: boolean };
let last = 0; const subs = new Set<(a: Ask) => void>();
/** A window nobody sees does not move. */
const picture = (kind: Event, a: Partial<Ask>) => { if (document.hidden) return; const ask: Ask = { crowns: [0, 0], ...a, kind, n: ++last }; for (const f of subs) f(ask); };
export const moment = (kind: Event, a: Partial<Ask> = {}) => { sound(kind); picture(kind, a); };
export type Party = "win" | "crowns3" | "goal";
export const party = (kind: Party, crowns: [number, number] = [0, 0]) => picture(kind, { crowns, show: true });
export const onParty = (f: (a: Ask) => void) => { subs.add(f); return () => void subs.delete(f); };

/** How fast the skin that is worn moves. */
export const pace = () => worn(state().settings.skin).move.pace;
export const OUT = [0.22, 1, 0.36, 1] as const, IN = [0.4, 0, 1, 1] as const;
export const spring = (stiffness: number, damping: number) => ({ type: "spring", stiffness: stiffness * pace() ** 2, damping: damping * pace() }) as const;

// ---------------------------------------------------------------- messages from Rust that are more than a text
/** A limit that protects and a run that is simply over are no reason to celebrate. */
export function told(m: Msg) {
  if (/^stop_(wins|trophies)$/.test(m.k)) setTimeout(() => moment("goal"), Math.max(0, free - Date.now())); // after the win that led there
  else if (/^(why_|no_|new_version|gave_up|start_failed|pause_(battery|hot))/.test(m.k)) moment("alert");
}
let free = 0; // when the last great moment is over

// ---------------------------------------------------------------- the running match
const raw: Record<string, Live> = {}, heard: Record<string, number> = {};
const fallen = (kind: "tower" | "lost", iid: string) => { const k = kind + iid, now = Date.now(); if (now - (heard[k] ?? 0) > 2000) moment(kind, { iid }); heard[k] = now; };
/** Misreadings do not count: a tower falls and a crown appears once two lines in a row say so. `shown`: the line before, as the page has it. */
export function settle(v: Live, shown: Live | null): Live {
  const a = raw[v.iid]; raw[v.iid] = v;
  if (!a || !shown) return v;
  const cr = v.cr.map((n, i) => (n === a.cr[i] ? n : shown.cr[i])) as Live["cr"];
  const tw = v.tw.map((hp, i) => { const was = shown.tw[i] === 0, down = hp === 0 || (was && hp === null); return down === was ? (down ? 0 : hp) : down === (a.tw[i] === 0) ? hp : shown.tw[i]; });
  const fell = (from: number) => [0, 1, 2].some((i) => tw[from + i] === 0 && shown.tw[from + i] !== 0);
  if (cr[0] > shown.cr[0] || fell(3)) fallen("tower", v.iid);
  if (cr[1] > shown.cr[1] || fell(0)) fallen("lost", v.iid);
  return { ...v, cr, tw };
}

// ---------------------------------------------------------------- the end of a match
/** What stays on the page until the result has been seen. `page`: the big view still shows it; the small one takes longer. */
export type End = { live: Live | null; row: Row | null; page: boolean };
const ends: Record<string, End | undefined> = {}, clocks: Record<string, number[]> = {}, watch = new Set<() => void>();
const put = (id: string, e?: End) => { if (ends[id] !== e) { ends[id] = e; for (const f of watch) f(); } };
const plan = (id: string, ...all: [ms: number, e?: End][]) => { clocks[id]?.forEach(clearTimeout); clocks[id] = all.map(([ms, e]) => window.setTimeout(() => put(id, e), ms)); };
export const useEnd = (id: string) => useSyncExternalStore((f) => { watch.add(f); return () => void watch.delete(f); }, () => ends[id]);
export const leave = (id: string) => { plan(id); put(id); };
/** The match is over, its result is on the way: the page waits for it, but not for long. */
export function over(id: string, live: Live | null) { if (live && !document.hidden) { put(id, { live, row: null, page: true }); plan(id, [2500]); } }
export function result(id: string, row: Row, live: Live | null) {
  const was = ends[id], kind = row.result === "win" && row.crowns_own >= 3 ? "crowns3" : row.result;
  const stay = Math.min(2600, { win: 1500, crowns3: 2300, loss: 900, draw: 900 }[kind] / pace());
  free = Date.now() + (kind === "win" || kind === "crowns3" ? stay : 0);
  moment(kind, { iid: id, crowns: [row.crowns_own, row.crowns_enemy] });
  if (document.hidden) return leave(id);
  const e = { live: was?.live ?? live, row, page: !!(was ?? live) };
  put(id, e); plan(id, [stay, { ...e, page: false }], [4000]);
}
export const hasResult = (id: string) => !!ends[id]?.row;
/** From the start of a match until its result has been seen. */
export const useInMatch = (b: Bot) => { const on = useHasLive(b.id), e = useEnd(b.id); return e ? e.page : b.phase === "match" || (b.phase === "stopping" && on); };

// ---------------------------------------------------------------- buttons
addEventListener("click", (e) => { const b = (e.target as Element).closest?.("button, [role=tab], [role=option]"); if (b && !b.closest("[data-quiet]")) moment("tick"); });
