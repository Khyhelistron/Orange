// The day as one bar: when the bot plays. Its ends can be pulled, a whole window can be moved.
import { useEffect, useState } from "react";
import { clamp, cn } from "@/lib/utils";
import { t } from "./store";
import { useSize } from "./ui";

const DAY = 1440, STEP = 15;
const min = (s: string) => { const [h, m] = s.split(":").map(Number); return h * 60 + m; };
const two = (n: number) => String(n).padStart(2, "0");
/** An end at midnight is stored as 23:59. */
const text = (m: number, end = false) => { const n = m % DAY || (end ? DAY - 1 : 0); return `${two(Math.floor(n / 60))}:${two(n % 60)}`; };
const snap = (m: number) => Math.round(m / STEP) * STEP;
type Window = [string, string];
type Part = "from" | "to" | "all";
/** Beginning in minutes and length; the end may lie on the next morning. */
type Span = { a: number; len: number };
export const span = ([a, b]: Window): Span => { const s = min(a), e = b === "23:59" ? DAY : min(b); return { a: s, len: e > s ? e - s : e + DAY - s }; };

const minuteNow = () => { const d = new Date(); return d.getHours() * 60 + d.getMinutes(); };
/** The window this moment lies in, and the one that comes next. */
export const windowNow = (windows: Window[], m = minuteNow()) => windows.find((w) => { const { a, len } = span(w); return (m - a + DAY) % DAY < len; });
export const windowNext = (windows: Window[], m = minuteNow()) => windows.toSorted((v, w) => ((span(v).a - m + DAY) % DAY) - ((span(w).a - m + DAY) % DAY))[0];

/** `now`: there is no plan, the bar shows what a start at this moment would mean; then only the end can be pulled. */
export default function Day({ windows, now, save }: { windows: Window[]; now: boolean; save: (w: Window[]) => void }) {
  const [clock, setClock] = useState(() => new Date()), at = clock.getHours() * 60 + clock.getMinutes();
  useEffect(() => { const id = setInterval(() => setClock(new Date()), 20000); return () => clearInterval(id); }, []);
  const [ref, { w: wide }] = useSize();
  const [pull, setPull] = useState<{ i: number; part: Part; x: number; w: number; by: number } | null>(null);
  const stored = windows.map((w) => span(now ? [text(at), w[1]] : w));
  // the bar runs from morning to morning, so that an evening past midnight stays in one piece; it begins elsewhere only if a window lies across six o'clock
  const inside = (m: number) => stored.some(({ a, len }) => { const d = (m - a + DAY) % DAY; return d > 0 && d < len; });
  const zero = now ? Math.floor(at / 360) * 360 : [360, 0, 180, 540, 720, 900, 1080, 1260].find((m) => !inside(m)) ?? 360;
  const rel = (m: number) => (m - zero + DAY) % DAY;
  const moved = (part: Part, { a, len }: Span, by: number): Span => {
    const x = rel(a), whole = x + len <= DAY, before = whole ? x : DAY - len, after = whole ? DAY - x - len : DAY - len;
    if (part === "to") return { a, len: len + clamp(snap(a + len + by) - a - len, STEP - len, after) };
    const d = clamp(snap(a + by) - a, -before, part === "all" ? after : len - STEP);
    return { a: (a + d + DAY) % DAY, len: part === "all" ? len : len - d };
  };
  const list = stored.map((w, i) => (pull?.i === i ? moved(pull.part, w, pull.by) : w));
  const name = ({ a, len }: Span) => `${text(a)} – ${text(a + len, true)}`;
  const store = (l: Span[]) => save(l.map(({ a, len }) => [text(a), text(a + len, true)]));
  const grab = (i: number, part: Part) => ({
    onPointerDown: (e: React.PointerEvent) => { e.stopPropagation(); e.currentTarget.setPointerCapture(e.pointerId); setPull({ i, part, x: e.clientX, w: e.currentTarget.closest("[data-day]")!.clientWidth, by: 0 }); },
    onPointerMove: (e: React.PointerEvent) => setPull((p) => p && { ...p, by: ((e.clientX - p.x) / p.w) * DAY }),
    onPointerUp: () => { if (pull && pull.by) store(list); setPull(null); },
    onPointerCancel: () => setPull(null),
  });
  // a plain function: a component made here would be new with every move and lose the pointer
  const handle = (i: number, part: "from" | "to") => {
    const { a, len } = list[i], m = part === "from" ? a : (a + len) % DAY;
    return (
      <button type="button" role="slider" aria-label={t(part === "from" ? "day_from" : "day_to")} aria-valuemin={0} aria-valuemax={DAY - 1} aria-valuenow={m} aria-valuetext={text(m, part === "to")} {...grab(i, part)}
        onKeyDown={(e) => { const by = { ArrowLeft: -STEP, ArrowRight: STEP }[e.key]; if (by) { e.preventDefault(); store(list.map((w, j) => (j === i ? moved(part, w, by) : w))); } }}
        className={cn("group absolute inset-y-0 z-10 grid w-6 cursor-ew-resize touch-none place-items-center outline-none!", part === "from" ? "left-0" : "right-0")}><span className={cn("h-5 w-1 rounded-pill transition-[height,width] group-hover:h-7 group-focus-visible:h-9 group-focus-visible:w-1.5 group-focus-visible:bg-current", now ? "bg-foreground/50" : "bg-on/45")} /></button>
    );
  };
  const pct = (m: number) => `${(m / DAY) * 100}%`, px = (m: number) => (m / DAY) * wide, held = pull && list[pull.i];
  return (
    <div className="relative">
      {held && <p className="pointer-events-none absolute bottom-full z-10 mb-2.5 -translate-x-1/2 whitespace-nowrap rounded-pill bg-foreground px-3.5 py-1.5 text-[15px] font-semibold text-background" style={{ left: `clamp(4.5rem, ${pct(rel(held.a) + (pull.part === "from" ? 0 : pull.part === "to" ? held.len : held.len / 2))}, calc(100% - 4.5rem))` }}>{name(held)}</p>}
      <div ref={ref} data-day className="relative h-[max(3.5rem,9.5vh)] overflow-hidden rounded-2xl bg-foreground/7">
        {list.flatMap((span, i) => {
          const s = rel(span.a), e = s + span.len, big = Math.max(Math.min(e, DAY) - s, e - DAY);
          return (e <= DAY ? [{ s, w: span.len, first: true, last: true }] : [{ s, w: DAY - s, first: true, last: false }, { s: 0, w: e - DAY, first: false, last: true }]).map(({ s, w, first, last }) => (
            <div key={`${i}${first}`} {...(now ? {} : grab(i, "all"))} className={cn("absolute inset-y-0 grid place-items-center rounded-2xl text-[15px] font-bold", now ? "bg-primary/30" : "cursor-grab touch-none bg-primary text-on active:cursor-grabbing", !first && "rounded-l-none", !last && "rounded-r-none")} style={{ left: pct(s), width: pct(w) }}>
              {!now && first && handle(i, "from")}
              {px(w) > 128 && w === big && <span className="pointer-events-none whitespace-nowrap">{name(span)}</span>}
              {last && handle(i, "to")}
            </div>
          ));
        })}
      </div>
      {!now && <span className="pointer-events-none absolute -top-2 h-[calc(max(3.5rem,9.5vh)+.9rem)] w-0.5 -translate-x-1/2 bg-foreground" style={{ left: pct(rel(at)) }}><i className="absolute -left-[3px] -top-1 size-2 rounded-pill bg-foreground" /></span>}
      <div className="relative mt-2.5 h-6 text-[15px] font-semibold text-soft">
        {[0, 1, 2, 3, 4].map((q) => (now || Math.abs(px(q * 360 - rel(at))) > (q % 4 ? 64 : 84)) && <span key={q} className={cn("absolute", q === 4 ? "right-0" : q && "-translate-x-1/2")} style={q === 4 ? undefined : { left: pct(q * 360) }}>{two((zero / 60 + q * 6) % 24)}:00</span>)}
        {!now && <span className="absolute -translate-x-1/2 text-foreground" style={{ left: `clamp(1.75rem, ${pct(rel(at))}, calc(100% - 1.75rem))` }}>{t("day_at")}</span>}
      </div>
    </div>
  );
}
