// Matches: a day as a strip of marks, the chosen one below with what really happened in it.
import { AnimatePresence, motion } from "motion/react";
import { useEffect, useMemo, useRef, useState } from "react";
import BarChart from "@/animata/graphs/bar-chart";
import { clamp, clock, cn } from "@/lib/utils";
import StatusButton from "@/animata/button/status-button";
import { DaySwitch, useDay } from "./days";
import { type Bot, call, type Key, num, type Row, say, signed, type Stats, t } from "./store";
import Enter from "./Enter";
import { Count, Icon, type P, path, useSize } from "./ui";

type Detail = { row: Row; points: P[]; falls: { tower: string; s: number }[]; frames: { n: string; s: number }[] };
const SLOTS = 40, GAP = 20;

/** Forty marks at a time. A win stands above the line, a defeat below it, a draw on it. */
function Bars({ rows, sel, pick, h }: { rows: Row[]; sel: number; pick: (i: number) => void; h: number }) {
  const dot = 12, half = h, root = useRef<HTMLDivElement>(null), n = rows.length;
  // pieces of forty, counted from the end so that the newest always is full
  const page = (i: number) => Math.floor((n - 1 - i) / SLOTS), [at, setAt] = useState(() => page(sel)), last = Math.max(0, Math.ceil(n / SLOTS) - 1), p = Math.min(at, last), start = Math.max(0, n - (p + 1) * SLOTS), part = rows.slice(start, start + SLOTS), on = sel - start;
  useEffect(() => setAt(page(sel)), [sel, n]);
  const items = (kind: Row["result"]) => Array.from({ length: SLOTS }, (_, i) => ({ label: "", progress: part[i]?.result === kind && part[i].sure !== false ? 100 : 0, containerClassName: "items-center", className: cn("w-[7px] rounded-pill", kind === "win" ? "bg-primary" : i === on ? "bg-down" : "bg-loss") }));
  const key = (e: React.KeyboardEvent) => {
    const to = { ArrowLeft: sel - 1, ArrowRight: sel + 1, Home: 0, End: n - 1, PageUp: Math.max(0, sel - SLOTS), PageDown: Math.min(n - 1, sel + SLOTS) }[e.key];
    if (to === undefined || !rows[to]) return;
    e.preventDefault();
    pick(to);
    requestAnimationFrame(() => root.current?.querySelector<HTMLElement>('[aria-selected="true"]')?.focus());
  };
  const [over, setOver] = useState<number | null>(null), tip = over !== null ? part[over] : null, rolled = useRef(0);
  const wheel = (e: React.WheelEvent) => { if (e.timeStamp - rolled.current < 220 || Math.abs(e.deltaY) < 8) return; const to = clamp(p + (e.deltaY < 0 ? 1 : -1), 0, last); if (to !== p) { rolled.current = e.timeStamp; setOver(null); setAt(to); } };
  const time = (i: number) => part[i]?.t.slice(0, 5), more = "flex items-center gap-1 rounded-md transition-colors hover:text-foreground";
  return (
    <div onWheel={wheel}>
    <div className="relative" style={{ height: half * 2 + GAP }} onPointerLeave={() => setOver(null)}>
      {on >= 0 && on < SLOTS && <motion.div className="flat absolute -inset-y-2 rounded-pill" style={{ width: `${100 / SLOTS}%` }} initial={false} animate={{ left: `${(on / SLOTS) * 100}%` }} transition={{ type: "spring", stiffness: 520, damping: 42 }} />}
      <span className="absolute h-[1.5px] bg-foreground/15" style={{ insetInline: 0, top: half + GAP / 2 - 0.75 }} />
      <Enter how="draw" id="strip" ms={600}>
        <BarChart items={items("win")} height={half} className="absolute inset-x-0 top-0 gap-0" />
        <BarChart items={items("loss")} height={half} className="absolute inset-x-0 bottom-0 -scale-y-100 gap-0" />
      </Enter>
      <div ref={root} role="listbox" aria-label={t("nav_matches")} onKeyDown={key} className="absolute inset-0 grid" style={{ gridTemplateColumns: `repeat(${SLOTS},1fr)` }}>
        {part.map((r, i) => (
          <button key={keyOf(r)} type="button" role="option" aria-selected={i === on} tabIndex={i === on ? 0 : -1} aria-label={`${title(r)}, ${r.t.slice(0, 5)}`} onClick={() => pick(start + i)} onPointerEnter={() => setOver(i)} className="relative rounded-pill">
            {(r.result === "draw" || r.sure === false) && <span className={cn("absolute left-1/2 -translate-x-1/2 rounded-pill border-3 border-draw bg-background", r.sure === false && "opacity-45")} style={{ width: dot, height: dot, top: half + GAP / 2 - dot / 2 }} />}
          </button>
        ))}
      </div>
      {tip && over !== on && <p className="pointer-events-none absolute top-full z-10 mt-3 -translate-x-1/2 whitespace-nowrap rounded-pill bg-foreground px-3.5 py-1.5 text-[15px] font-semibold text-background" style={{ left: `clamp(5rem, ${((over! + 0.5) / SLOTS) * 100}%, 100% - 5rem)` }}>{title(tip)}, {tip.t.slice(0, 5)}</p>}
    </div>
    <div className="relative mt-4 h-6 text-[15px] font-semibold text-soft">
      {p < last ? <button type="button" aria-label={t("earlier")} title={t("earlier")} onClick={() => setAt(p + 1)} className={cn(more, "-ml-1")}><Icon n="left" className="size-4" />{time(0)}</button> : <span>{time(0)}</span>}
      {part.length > 4 && <span className="absolute top-0 -translate-x-full" style={{ left: `${(part.length / SLOTS) * 100}%` }}>{p > 0 ? <button type="button" aria-label={t("later")} title={t("later")} onClick={() => setAt(p - 1)} className={cn(more, "-mr-1")}>{time(part.length - 1)}<Icon n="right" className="size-4" /></button> : time(part.length - 1)}</span>}
    </div>
    </div>
  );
}
const keyOf = (r: Row) => `${r.date} ${r.t}`;
const title = (r: Row) => r.sure === false ? t("res_open") : t(`res_${r.result}`, { a: r.crowns_own, b: r.crowns_enemy });

const SCALE = 34; // room for the numbers of the scale
function Curve({ d, id, at, seek, calm }: { d: Detail; id: string; at?: number; seek?: (s: number) => void; calm?: boolean }) {
  const wait = { "--wait": calm ? "140ms" : "850ms" } as React.CSSProperties;
  const [ref, { w, h }] = useSize(), t0 = d.points[0][0], end = d.points.at(-1)![0], x = (s: number) => SCALE + ((s - t0) / (end - t0 || 1)) * (w - SCALE - 1.5), y = (e: number) => 2 + (1 - e / 10) * (h - 2);
  const line = useMemo(() => (w ? path(d.points.map(([s, e]): P => [x(s), y(e)]), 2) : ""), [d, w, h]);
  const minutes = [1, 2, 3, 4, 5].map((m) => m * 60).filter((s) => s > t0 + 14 && s < end - 14);
  const falls = d.falls.filter((f) => f.s > t0 && f.s <= end);
  // the moment that is shown or pointed at; a click there plays the recording from there
  const [over, setOver] = useState<number | null>(null), spot = over ?? at, head = spot === undefined ? undefined : clamp(spot, t0, end), held = useRef(false);
  const when = (e: React.PointerEvent) => clamp(t0 + ((e.clientX - e.currentTarget.getBoundingClientRect().x - SCALE) / (w - SCALE)) * (end - t0), t0, end);
  const hand = seek && {
    onPointerDown: (e: React.PointerEvent) => { held.current = true; if (at !== undefined) { e.currentTarget.setPointerCapture(e.pointerId); seek(when(e)); } },
    onPointerMove: (e: React.PointerEvent) => { if (at === undefined) setOver(when(e)); else if (held.current) seek(when(e)); },
    onPointerUp: (e: React.PointerEvent) => { if (at === undefined && held.current) seek(when(e)); held.current = false; },
    onPointerLeave: () => { setOver(null); held.current = false; },
  };
  // towers that fall together share one sign, signs that would touch stand above each other
  const marks: { s: number; own: boolean; towers: string[]; text: string; at: number; half: number; level: number }[] = [];
  for (const { tower, s } of falls) {
    const own = tower.startsWith("own"), same = marks.find((m) => m.own === own && s - m.s < 1.5);
    if (same) same.towers.push(tower);
    else marks.push({ s, own, towers: [tower], text: "", at: 0, half: 0, level: 0 });
  }
  marks.forEach((m, i) => {
    const [k] = m.towers, side = m.towers.length > 1 || h < 125 ? "" : `${t(k.endsWith("king") ? "tower_king" : k.endsWith("left") ? "tower_left" : "tower_right")} `;
    m.text = side + clock(m.s);
    m.half = (26 + m.towers.length * 16 + [...m.text].reduce((n, c) => n + (c > "\u2e80" ? 15 : 8.2), 0)) / 2;
    m.at = clamp(x(m.s), SCALE + 6 + m.half, w - m.half);
    while (marks.some((o, j) => j < i && o.level === m.level && Math.abs(o.at - m.at) < o.half + m.half + 6)) m.level++;
  });
  const foot = (f: { tower: string }) => h - 30 - 32 * marks.find((m) => m.towers.includes(f.tower))!.level; // the dotted line ends at its sign
  return (
    <div className="flex h-full flex-col text-[15px] font-semibold">
      {at === undefined && <p className="text-lg leading-tight">{t("elixir")}</p>}
      <div className="mb-4" />
      <div ref={ref} className={cn("relative min-h-0 flex-1", seek && "cursor-pointer touch-none")} role="img" aria-label={t("your_elixir")} {...hand}>
        <svg width={w} height={h} className="absolute inset-0" aria-hidden>{[10, 5, 0].map((e) => <line key={e} x1={SCALE} x2={w} y1={y(e)} y2={y(e)} stroke="var(--line)" strokeWidth="1.5" />)}</svg>
        {w > 0 && <Enter how="draw" id={id} ms={calm ? 320 : 950} className="-inset-y-2 -right-2">
          <svg width={w + 8} height={h + 16} viewBox={`0 -8 ${w + 8} ${h + 16}`} className="absolute inset-0" fill="none" strokeLinecap="round" aria-hidden>
            {falls.map((f) => <line key={f.tower} x1={x(f.s)} x2={x(f.s)} y1={6} y2={foot(f)} className={f.tower.startsWith("enemy") ? "stroke-primary" : "stroke-down"} strokeWidth="2.5" strokeDasharray="0.1 6" />)}
            <path d={line} className="stroke-elixir" strokeWidth="3" strokeLinejoin="round" />
          </svg>
        </Enter>}
        {head !== undefined && w > 0 && <svg width={w} height={h} className="absolute inset-0 overflow-visible" aria-hidden><line x1={x(head)} x2={x(head)} y1={-4} y2={h} className="stroke-foreground" strokeWidth="1.75" strokeLinecap="round" /><circle cx={x(head)} cy={y(elixirAt(d.points, head))} r="8" className="fill-elixir stroke-background" strokeWidth="3" /></svg>}
        <div key={`${id}m`} className="arrive pointer-events-none absolute inset-0" style={wait}>{w > 0 && marks.map((m) => <span key={m.towers[0]} role="img" aria-label={m.towers.map((k) => t(`fell_${k}` as Key, { t: clock(m.s) })).join(" ")} className={cn("absolute flex h-7 -translate-x-1/2 items-center gap-1.5 whitespace-nowrap rounded-pill pl-2 pr-2.5 font-bold leading-none", m.own ? "bg-down text-background" : "bg-primary text-on")} style={{ left: m.at, bottom: 7 + m.level * 32 }}><span className="flex">{m.towers.map((k) => <Icon key={k} n="tower" className="-mr-0.5 size-4.5" />)}</span>{m.text}</span>)}</div>
        {h > 0 && [10, 5, 0].map((e) => <span key={e} className="absolute left-0 -translate-y-1/2 text-soft" style={{ top: y(e) }}>{e}</span>)}
      </div>
      <div className="relative mt-2.5 h-5 text-soft">{w > 0 && (head === undefined || x(head) - SCALE > 62) && <span className="absolute" style={{ left: SCALE }}>{clock(t0)}</span>}{w > 0 && minutes.filter((s) => head === undefined || Math.abs(x(s) - x(head)) > 58).map((s) => <span key={s} className="absolute -translate-x-1/2" style={{ left: x(s) }}>{clock(s)}</span>)}{(head === undefined || w - x(head) > 72) && <span className="absolute right-0">{clock(end)}</span>}{head !== undefined && w > 0 && <span className="absolute -top-0.5 flex -translate-x-1/2 items-center gap-1.5 rounded-pill bg-foreground px-2.5 py-0.5 text-background" style={{ left: clamp(x(head), SCALE + 14, w - 26) }}>{at === undefined && <Icon n="play" className="size-3" />}{clock(head)}</span>}</div>
    </div>
  );
}

/** The curve consists of straight pieces. */
function elixirAt(p: P[], s: number) {
  const i = p.findIndex(([x]) => x >= s);
  if (i <= 0) return i ? p.at(-1)![1] : p[0][1];
  const [a, b] = [p[i - 1], p[i]];
  return a[1] + ((b[1] - a[1]) * (s - a[0])) / (b[0] - a[0] || 1);
}


/** The recording: the picture on the left, beside it the match at that moment. The curve is the time line. */
function Viewer({ iid, d, from, close }: { iid: string; d: Detail; from: number; close: () => void }) {
  const near = (s: number) => d.frames.reduce((best, f, k) => (Math.abs(f.s - s) < Math.abs(d.frames[best].s - s) ? k : best), 0);
  const [i, set] = useState(() => near(from)), [run, setRun] = useState(true), [src, setSrc] = useState(""), cache = useRef(new Map<string, Promise<string | undefined>>());
  const n = d.frames.length, root = useRef<HTMLDivElement>(null), s = d.frames[i].s, r = d.row, e = d.points.length ? elixirAt(d.points, s) : null;
  const load = (k: number) => { const f = d.frames[k]?.n; if (!f) return; const c = cache.current; if (!c.has(f)) c.set(f, call<string>("frame", { id: iid, mid: r.match_id, name: f })); return c.get(f); };
  useEffect(() => { root.current?.focus(); }, []);
  useEffect(() => {
    let on = true, id = 0;
    for (let k = 1; k < 6; k++) void load(i + k);
    void load(i)?.then((x) => { if (!on) return; if (x) setSrc(x); if (run) id = window.setTimeout(() => (i + 1 < n ? set(i + 1) : setRun(false)), 160); });
    return () => { on = false; clearTimeout(id); };
  }, [i, run]);
  const toggle = () => { if (!run && i === n - 1) set(0); setRun(!run); };
  const key = (e: React.KeyboardEvent) => {
    if (e.key === "Escape") close();
    if (e.key === " " && (e.target as HTMLElement).tagName !== "BUTTON") { e.preventDefault(); toggle(); }
    if (e.key === "ArrowLeft" || e.key === "ArrowRight") { setRun(false); set(clamp(i + (e.key === "ArrowLeft" ? -1 : 1), 0, n - 1)); }
  };
  const [saving, setSaving] = useState(false), film = async () => { setSaving(true); if (await call<boolean>("match_video", { id: iid, key: r.match_id })) say({ k: "video_saved" }); setSaving(false); };
  return (
    <motion.div ref={root} tabIndex={-1} role="dialog" aria-modal aria-label={t("watch")} onKeyDown={key} initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }} transition={{ duration: 0.18 }} className="absolute inset-0 z-25 flex gap-[6vw] bg-[linear-gradient(var(--top),var(--end))] px-[6vw] pb-9 pt-12 outline-none">
      <div className="aspect-[9/18.92] h-full shrink-0 overflow-hidden rounded-3xl bg-foreground/7">{src && <img src={src} alt="" className="h-full w-full object-cover object-bottom" />}</div>
      <div className="flex min-w-0 flex-1 flex-col">
        <div className="flex items-center justify-between gap-8">
          <h1 className={cn("big -ml-[.04em] text-[min(4vw,6vh)] tracking-[-.04em]", r.result === "win" && "text-primary")}>{title(r)}</h1>
          <div className="flex shrink-0 gap-2.5">
            <button type="button" disabled={saving} onClick={() => void film()} className="flat h-11 rounded-pill px-6 text-[17px] font-bold active:scale-97 disabled:opacity-60">{t(saving ? "video_busy" : "video_save")}</button>
            <button type="button" onClick={close} className="flat h-11 rounded-pill px-6 text-[17px] font-bold active:scale-97">{t("close")}</button>
          </div>
        </div>
        <div className="mb-[5vh] mt-[7.5vh] flex items-center gap-[3vw]">
          <button type="button" aria-label={t(run ? "pause" : "resume")} title={t(run ? "pause" : "resume")} onClick={toggle} className="grid size-20 shrink-0 place-items-center rounded-pill bg-primary text-on transition-[scale] active:scale-95"><Icon n={run ? "pause" : "play"} className="size-10" /></button>
          <p className="big -ml-[.05em] text-[min(8vw,12vh)] tracking-[-.02em]">{clock(s)}</p>
          {e !== null && <p className="ml-auto flex items-baseline gap-3"><span className="text-xl font-medium text-soft">{t("elixir")}</span><span className="big text-[min(8vw,12vh)] tracking-[-.04em] text-elixir">{num(e, { minimumFractionDigits: 1, maximumFractionDigits: 1 })}</span></p>}
        </div>
        {d.points.length > 0 && <div className="min-h-0 flex-1"><Curve d={d} id={`film ${r.match_id}`} at={s} seek={(s) => { setRun(false); set(near(s)); }} /></div>}
      </div>
    </motion.div>
  );
}

export default function Matches({ b, first }: { b: Bot; first: string | null }) {
  const { st, days, to } = useDay(b, first?.slice(0, 10)), day = st?.rows ?? st?.recent;
  const [only, setOnly] = useState<Row["result"] | null>(null), rows = useMemo(() => (only ? day?.filter((r) => r.result === only && r.sure !== false) : day), [day, only]);
  const [chosen, choose] = useState<string | null>(first), [d, setD] = useState<Detail | null | undefined>(undefined), [watch, setWatch] = useState<number | null>(null); // from which second the recording is shown
  const [ref, { h }] = useSize(), seen = useRef(0), film = useRef<HTMLButtonElement>(null);
  const at = rows ? rows.findIndex((r) => keyOf(r) === chosen) : -1, sel = at < 0 ? (rows?.length ?? 0) - 1 : at, r = rows?.[sel], id = r ? `${b.id} ${keyOf(r)}` : "";
  useEffect(() => {
    if (!r) return;
    let on = true;
    if (!r.match_id) { setD(null); return; }
    void call<Detail | null>("match_detail", { id: b.id, mid: r.match_id }).then((x) => { if (on) { seen.current++; setD(x ?? null); } });
    return () => { on = false; };
  }, [id]);
  const mine = d && r && keyOf(d.row) === keyOf(r) ? d : null; // never show the curve of another match
  // a match that ends meanwhile must not push away the one that is being watched
  const look = (s: number) => { choose(keyOf(r!)); setWatch(s); };
  const count = (k: Row["result"]) => day!.filter((x) => x.result === k && x.sure !== false).length;
  return (
    <div ref={ref} className="flex h-full flex-col px-[6vw] pb-9 pt-[max(104px,15vh)]">
      {day && !day.length && <div className="grid justify-items-start gap-[4vh]"><h1 className="big text-[min(5.4vw,8vh)]">{t(b.phase === "match" ? "first_now" : "no_matches")}</h1></div>}
      {rows && r && h > 0 && (
        <>
          <div className="mb-[2.6vh] flex items-center justify-between gap-8 text-lg font-semibold">
            <div className="-ml-3 flex gap-1.5">{(["win", "loss", "draw"] as const).map((k) => (count(k) > 0 || k === only) && <button key={k} type="button" aria-pressed={only === k} onClick={() => setOnly(only === k ? null : k)} className={cn("rounded-pill px-3 py-1 transition-[background-color,opacity]", only === k ? "bg-foreground/8" : "hover:bg-foreground/5", only && only !== k && "opacity-45")}><Count bar kind={k} n={count(k)} /></button>)}</div>
            <DaySwitch st={st!} days={days} to={(x) => { choose(null); to(x); }} />
          </div>
          <Bars key={`${st!.day}${only}`} rows={rows} sel={sel} pick={(i) => choose(keyOf(rows[i]))} h={clamp(h * 0.03, 19, 30)} />
          <div className="mt-[4.6vh] flex items-center justify-between gap-8">
            <AnimatePresence mode="wait" initial={false}>
              <motion.div key={id} initial={{ opacity: 0, y: 16 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0, y: -10 }} transition={{ duration: 0.1 }} className="flex min-w-0 flex-wrap items-baseline gap-x-5 gap-y-2.5">
                <h1 className={cn("big -ml-[.04em] text-[min(6.3vw,9.5vh)] tracking-[-.05em]", r.result === "win" && r.sure !== false && "text-primary")}>{title(r)}</h1><span className="text-xl font-semibold text-soft">{[r.t.slice(0, 5), r.opp && t("against", { n: r.opp }), r.gain && t("n_trophies", { n: signed(r.gain) })].filter(Boolean).join(", ")}</span>
              </motion.div>
            </AnimatePresence>
            <div className="flex shrink-0 items-center gap-2.5">
              {!!mine?.frames.length && <button ref={film} type="button" onClick={() => look(0)} className="flat flex h-11 items-center gap-2.5 rounded-pill pl-5 pr-6 text-[17px] font-bold tracking-[-.01em] active:scale-97"><Icon n="play" />{t("watch")}</button>}
              {rows.length > 1 && ([["prev_match", "left", sel - 1], ["next_match", "right", sel + 1]] as const).map(([k, icon, to]) => <button key={k} type="button" aria-label={t(k)} title={t(k)} disabled={!rows[to]} onClick={() => choose(keyOf(rows[to]))} className="flat grid size-11 place-items-center rounded-pill active:scale-95 disabled:pointer-events-none disabled:opacity-50"><Icon n={icon} /></button>)}
            </div>
          </div>
          {mine?.points.length ? (
            <div className="mt-[4vh] min-h-42 flex-1"><Curve d={mine} id={id} calm={seen.current > 1} seek={mine.frames.length ? look : undefined} /></div>
          ) : null}
        </>
      )}
      <AnimatePresence>{watch !== null && !!mine?.frames.length && <Viewer iid={b.id} d={mine} from={watch} close={() => { setWatch(null); requestAnimationFrame(() => film.current?.focus()); }} />}</AnimatePresence>
    </div>
  );
}
