// The wordmark and everything its slice does.
import { useReducedMotion } from "motion/react";
import { useEffect, useLayoutEffect, useRef } from "react";
import { cn } from "@/lib/utils";
import { Rig } from "./acts";
import { moment, onParty, pace } from "./Party";
import { shape } from "./slice";
import { state, useBot } from "./store";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { worn } from "./wardrobe";
import word from "./word.json";

// The "O" is a slice of orange (slice.ts, the app icon too), the letters come from design/wort.py. At Christmas the slice hangs on a thread.
const REST = shape(0);
/** 1 December to 6 January */
export const isSeason = (d = new Date()) => d.getMonth() === 11 || (d.getMonth() === 0 && d.getDate() <= 6);
/** r, a, n, g, e with their holes, sorted by where they stand; each in its own box, so that it can move alone. */
const ENDS = [0, 380, 880, 1420, 1990, word.width], LETTERS = word.d.split(/(?=M)/).reduce((all, d) => { const x = +/^M(-?\d+)/.exec(d)![1]; all[ENDS.slice(1, 5).filter((end) => x >= end).length] += d; return all; }, ["", "", "", "", ""]);

/** The beat of work: once now and then every five seconds, only while somebody sees it. An endless movement kept a third of a processor core busy. */
function useBeat(on: boolean, f: () => void) {
  const now = useRef(f); now.current = f;
  useEffect(() => {
    if (!on) return;
    now.current();
    const id = setInterval(() => { if (!document.hidden) now.current(); }, 5000);
    return () => clearInterval(id);
  }, [on]);
}

let opened = false;
/** The window is shown once the page is ready. Started with Windows it stays hidden, and nothing is played later. */
const visible = async () => { for (let i = 0; i < 60; i++) { if (await getCurrentWindow().isVisible().catch(() => true)) return !document.hidden; await new Promise((r) => setTimeout(r, 30)); } return false; };

/** `lead`: the one wordmark of the window that acts. `at`: the page, every change moves the slice. `beat`: at work. `full`: the page belongs to the match. `busy`: opens, turns and rolls shut, again and again until the work is done. */
export function Logo({ xmas = false, at = 0, busy = false, bare, lead, beat = false, full = true }: { xmas?: boolean; at?: number; busy?: boolean; bare?: boolean; lead?: boolean; beat?: boolean; full?: boolean }) {
  const root = useRef<HTMLSpanElement>(null), rig = useRef<Rig | null>(null), still = useReducedMotion(), dye = useRef(document.documentElement.style.getPropertyValue("--logo"));
  useLayoutEffect(() => {
    if (bare || still) return;
    const r = (rig.current = new Rig(root.current!, xmas)), hide = () => { if (document.hidden) r.stop(); };
    if (lead && !opened && !busy && state().settings.intro !== false) r.open(visible().then((yes) => { if (yes) moment("open"); return yes; }));
    if (lead) opened = true;
    document.addEventListener("visibilitychange", hide);
    return () => { document.removeEventListener("visibilitychange", hide); r.stop(); rig.current = null; };
  }, [bare, still, xmas, lead]);

  // another page: one piece in the same direction, or a push for the bauble
  const page = useRef(at);
  useEffect(() => { const way = Math.sign(at - page.current); page.current = at; if (way) xmas ? rig.current?.swing(way) : rig.current?.step(way); }, [at, xmas]);
  useBeat(busy, () => rig.current?.run(2.6));
  useBeat(!!lead && beat && !busy, () => rig.current?.beat());

  const whole = useRef(full); whole.current = full;
  // a moment later, so that working out the act and drawing the page are two short tasks instead of a long one
  useEffect(() => lead ? onParty((a) => void setTimeout(() => {
    const r = rig.current, win = worn(state().settings.skin).move.win; if (!r) return;
    if (a.kind === "start") r.run();
    if (a.kind === "goal") r.around(900);
    if ((a.kind === "win" || a.kind === "crowns3") && win !== "none") { if (!a.show && !whole.current) r.around(); else if (a.kind === "win") r.win(win); else r.crowns(win === "juice"); }
  })) : undefined, [lead]);
  // a new dress: once it is on, one piece further in the new colour
  const skin = lead ? state().settings.skin : "", had = useRef(skin);
  useEffect(() => { if (had.current === skin) return; had.current = skin; const id = setTimeout(() => rig.current?.step(), 640); return () => clearTimeout(id); }, [skin]);

  // an act is drawn in the colour it began with: with another colour it ends at once
  useEffect(() => { const e = new MutationObserver(() => { const now = document.documentElement.style.getPropertyValue("--logo"); if (now !== dye.current) { dye.current = now; rig.current?.stop(); } }); e.observe(document.documentElement, { attributeFilter: ["style"] }); return () => e.disconnect(); }, []);
  const slice = <svg viewBox="0 0 100 100" aria-hidden fill="var(--logo)" stroke="var(--logo)" className={cn(bare && "size-full")}><circle cx="50" cy="50" r={50 - REST.rind / 2} fill="none" strokeWidth={REST.rind} /><path d={REST.d} strokeWidth={REST.edge} strokeLinejoin="round" /></svg>;
  if (bare) return slice;
  return (
    <span ref={root} onPointerEnter={() => rig.current?.swing()} className="word" role="img" aria-label="Orange">
      <i>{xmas && <><u /><b /></>}<em><span className="spin">{slice}</span></em></i>
      <span className="range" style={{ width: `${word.width / 1000}em` }} aria-hidden>{LETTERS.map((d, i) => <span key={i} style={{ left: `${ENDS[i] / 1000}em`, width: `${(ENDS[i + 1] - ENDS[i]) / 1000}em` }}><svg viewBox={`${ENDS[i]} -520 ${ENDS[i + 1] - ENDS[i]} 740`}><path d={d} /></svg></span>)}</span>
    </span>
  );
}

/** A dot that says "at work". It stands still, the slice moves (or `beat`: where there is none, the dot does). In a break it is a ring. */
export function Busy({ beat = false }: { beat?: boolean }) {
  const ring = useRef<HTMLSpanElement>(null), still = useReducedMotion(), rest = useBot().phase === "paused";
  useBeat(beat && !still && !rest, () => void ring.current?.animate({ transform: ["scale(1)", "scale(2.4)"], opacity: [0.6, 0] }, { duration: 900 / pace(), easing: "ease-out" }));
  return <span className="relative flex size-3"><span ref={ring} className="absolute inset-0 rounded-pill bg-primary opacity-0" /><span className={cn("size-3 rounded-pill", rest ? "border-3 border-draw" : "bg-primary")} /></span>;
}
