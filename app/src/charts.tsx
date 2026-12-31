// A day in eight drawings. All of them get the same: the value after every match, how it ended and when. Drawn once; Enter.tsx moves the finished picture.
import { type ReactNode, useEffect, useMemo, useRef, useState } from "react";
import { clamp, cn } from "@/lib/utils";
import Enter from "./Enter";
import type { Skin } from "./skin";
import { num, t } from "./store";
import { type P, useSize } from "./ui";

export type Kind = Exclude<Skin["home"]["chart"], "none">;
type R = "win" | "loss" | "draw";
type Props = { v: number[]; at: number[]; id: string; open: (i: number) => (() => void) | undefined; label: (i: number) => string; enter: Skin["home"]["enter"] };
type Drawn = Props & { r: R[]; w: number; h: number; pad: number; from: number; over: number | null };

export const MATCH = 180; // seconds; before that long, the value was still the old one
export const hm = (at: number, s = ((at % 86400) + 86400) % 86400) => `${String(Math.floor(s / 3600) % 24).padStart(2, "0")}:${String(Math.floor(s / 60) % 60).padStart(2, "0")}`;
const f = (n: number) => n.toFixed(1), FILL = { win: "fill-primary", loss: "fill-down", draw: "fill-draw" };

/** A curve through every point that never swings above or below its neighbours. */
function soft(p: P[]) {
  const n = p.length, m = p.map(([x, y], i) => { if (!i || i === n - 1) return 0; const a = (y - p[i - 1][1]) / (x - p[i - 1][0] || 1), b = (p[i + 1][1] - y) / (p[i + 1][0] - x || 1); return a * b <= 0 ? 0 : (2 * a * b) / (a + b); });
  return p.map(([x, y], i) => { if (!i) return `M${f(x)} ${f(y)}`; const [u, v] = p[i - 1], d = (x - u) / 3; return `C${f(u + d)} ${f(v + m[i - 1] * d)} ${f(x - d)} ${f(y - m[i] * d)} ${f(x)} ${f(y)}`; }).join("");
}

/** Where the pointer is, which match lies there, and the sign above it. */
function Frame({ spots, near = 60, label, open, setOver, over, children }: { spots: P[]; near?: number; label: (i: number) => string; open: Props["open"]; over: number | null; setOver: (i: number | null) => void; children: ReactNode }) {
  const root = useRef<HTMLDivElement>(null), click = over !== null ? open(over) : undefined, s = over !== null ? spots[over] : null;
  const move = (e: React.PointerEvent) => {
    const q = root.current!.getBoundingClientRect(), k = q.width / root.current!.offsetWidth, x = (e.clientX - q.x) / k, y = (e.clientY - q.y) / k;
    let best = -1, d = near ** 2;
    spots.forEach(([a, b], i) => { const z = (a - x) ** 2 + (near > 900 ? 0 : (b - y) ** 2); if (z < d) { d = z; best = i; } });
    setOver(best < 0 ? null : best);
  };
  return (
    <div ref={root} className="absolute inset-0 text-[16px] font-semibold text-soft" style={{ cursor: click && "pointer" }} onClick={click} onPointerMove={move} onPointerLeave={() => setOver(null)}>
      {children}
      {s && <p className="pointer-events-none absolute z-10 -translate-x-1/2 -translate-y-full whitespace-nowrap rounded-pill bg-foreground px-3.5 py-1.5 text-background" style={{ left: `clamp(6rem, ${s[0]}px, 100% - 6rem)`, top: Math.max(38, s[1] - 16) }}>{label(over!)}</p>}
    </div>
  );
}

const CUT = 104; // width of a long pause; the two times below it need that much
/** The course: every match is a step of the same width. A long pause is cut short and dotted. As a line, a soft line, stairs or pillars. */
function Course({ kind, v, r, at, id, open, label, enter, w, h, pad, from, over, setOver }: Drawn & { kind: "line" | "soft" | "steps" | "bars"; setOver: (i: number | null) => void }) {
  const foot = 74, lo = Math.min(...v), hi = Math.max(...v), left = pad + 2.5, right = w - pad - 2.5, bars = kind === "bars";
  const pause = (i: number) => i > 1 && at[i] - at[i - 1] > 900 + MATCH, cuts = v.filter((_, i) => pause(i)).length;
  // so many pauses that the steps get too narrow: then they are only as wide as the dots
  const cut = cuts * CUT < (right - left) * 0.4 ? CUT : (0.4 * (right - left)) / Math.max(1, cuts), step = (right - left - cuts * cut) / Math.max(1, v.length - 1);
  const d = useMemo(() => {
    const room = h - foot - 24, unit = Math.min(room / (hi - lo || 1), 46), top = 12 + (room - unit * (hi - lo)) / 2;
    let x = left - step;
    const p = v.map((n, i) => [(x += step + (pause(i) ? cut : 0)), top + (hi - n) * unit]) as P[];
    // piece i leads from the value before match i to the value after it; stairs go up or down first, then on
    const piece = (k: R) => p.map(([x, y], i) => (!i || r[i - 1] !== k ? "" : bars ? `M${f(x - step / 2)} ${f(p[0][1])}V${f(y + (y === p[0][1] ? 2 : 0))}` : kind === "steps" ? `M${f(x - step)} ${f(p[i - 1][1])}V${f(y)}H${f(x)}` : `M${f(x - step)} ${f(p[i - 1][1])}L${f(x)} ${f(y)}`)).join("");
    // the soft line in pieces, one for every time without a long pause
    const bits: P[][] = []; p.forEach((q, i) => { if (!i) bits.push([q]); else if (pause(i)) bits.push([[q[0] - step, p[i - 1][1]], q]); else bits.at(-1)!.push(q); });
    const whole = kind === "soft" ? bits.map(soft).join("") : p.map(([x, y], i) => (i ? (pause(i) ? `M${f(x - step)} ${f(p[i - 1][1])}` : "") + (kind === "steps" ? `V${f(y)}H${f(x)}` : `L${f(x)} ${f(y)}`) : `M${f(x)} ${f(y)}`)).join("");
    const area = bars ? "" : kind === "soft" ? bits.map((b) => `${soft(b)}V${f(p[0][1])}H${f(b[0][0])}Z`).join("") : `M${f(p[0][0])} ${f(p[0][1])}${p.map(([x, y], i) => (i ? (pause(i) ? `L${f(x - step)} ${f(p[i - 1][1])}` : "") + (kind === "steps" ? `V${f(y)}H${f(x)}` : `L${f(x)} ${f(y)}`) : "")).join("")}V${f(p[0][1])}Z`;
    const idle = p.map(([x], i) => (pause(i) ? `M${f(p[i - 1][0] + 9)} ${f(p[i - 1][1])}H${f(x - step - 6)}` : "")).join("");
    // the hours stop where the bot stood still
    const axis = `M${pad} ${h - 34}${cut === CUT ? p.map(([x], i) => (pause(i) ? `H${f(p[i - 1][0])}M${f(x - step)} ${h - 34}` : "")).join("") : ""}H${w - pad}`;
    return { p, whole, area, idle, axis, win: piece("win"), draw: piece("draw"), loss: piece("loss") };
  }, [id, kind, w, h, pad]);
  const { p } = d, end = p.at(-1)!, ys = p.map((q) => q[1]), tall = [Math.min(...ys) - 1, Math.max(...ys) + 1], thick = clamp(step * 0.62, 2, 34), wide = clamp(step * 0.6, 2, 5);
  // the hours below: both ends, and where a long pause begins and ends
  const hours = [{ x: pad + 0.75, s: at[0] }, ...(cut === CUT ? at.flatMap((s, i) => (pause(i) ? [{ x: p[i - 1][0], s: at[i - 1] }, { x: p[i][0] - step, s: s - MATCH }] : [])) : []), { x: w - pad - 0.75, s: at.at(-1)! }].filter((q, i, all) => !i || i === all.length - 1 || (q.x - left > 96 && right - q.x > 96));
  const spot = over !== null ? p[over + 1] : null;
  return (
    <Frame spots={p.slice(1)} near={1e4} label={label} open={open} over={over} setOver={setOver}>
      <svg width={w} height={h} className="absolute inset-0" fill="none" stroke="var(--line)" strokeWidth="1.5" aria-hidden><line x1={pad} x2={w - pad} y1={p[0][1]} y2={p[0][1]} /><path d={d.axis} />{hours.map((q) => <line key={q.x} x1={q.x} x2={q.x} y1={h - 41} y2={h - 34} />)}</svg>
      <Enter how={enter} id={id} from={from ? clamp((end[0] - step) / w) : 0} base={`${p[0][1]}px`}>
        <svg width={w} height={h} className="absolute inset-0" fill="none" strokeLinejoin="round" aria-hidden>
          <defs>
            <linearGradient id="zero" gradientUnits="userSpaceOnUse" x1="0" x2="0" y1={p[0][1]} y2={p[0][1] + 0.1}><stop stopColor="var(--color-primary)" stopOpacity=".1" /><stop offset="1" stopColor="var(--ink)" stopOpacity="0" /></linearGradient>
            <linearGradient id="fade" gradientUnits="userSpaceOnUse" x1="0" x2="0" y1={tall[0]} y2={tall[1]}><stop stopColor="var(--accent)" stopOpacity=".32" /><stop offset={(p[0][1] - tall[0]) / (tall[1] - tall[0])} stopColor="var(--accent)" stopOpacity="0.03" /><stop offset="1" stopColor="var(--accent)" stopOpacity=".32" /></linearGradient>
          </defs>
          <path d={d.area} fill={kind === "soft" ? "url(#fade)" : "url(#zero)"} />
          {!bars && <path d={d.idle} stroke="var(--draw)" strokeWidth="2.5" strokeDasharray="0.1 8" strokeLinecap="round" />}
          <path d={bars ? d.loss : d.whole} stroke={kind === "soft" ? "var(--accent)" : "var(--down)"} strokeWidth={bars ? thick : wide} strokeLinecap={kind === "soft" ? "round" : undefined} />
          {kind !== "soft" && <><path d={d.draw} stroke="var(--draw)" strokeWidth={bars ? thick : wide} /><path d={d.win} className="stroke-primary" strokeWidth={bars ? thick : wide} /></>}
          {!bars && !spot && <circle cx={end[0]} cy={end[1]} r="7" className={kind === "soft" ? "fill-primary" : FILL[r.at(-1)!]} />}
        </svg>
      </Enter>
      {spot && <svg width={w} height={h} className="absolute inset-0" aria-hidden><circle cx={spot[0]} cy={spot[1]} r="9" className={FILL[r[over!]]} stroke="var(--end)" strokeWidth="3" /></svg>}
      <span className={cn("absolute transition-opacity", end[1] < p[0][1] ? "mt-1.5" : "-mt-1.5 -translate-y-full", spot && spot[0] > w - pad - 200 && "opacity-0")} style={{ top: p[0][1], right: pad }}>{num(v[0])}</span>
      {hours.map((q, i) => <span key={q.x} className={cn("absolute bottom-0", i > 0 && i < hours.length - 1 && "-translate-x-1/2")} style={i < hours.length - 1 ? { left: i ? q.x : pad } : { right: pad }}>{hm(q.s)}</span>)}
      {cut === CUT && p.map(([x], i) => pause(i) && <span key={i} className="absolute max-w-26 -translate-x-1/2 -translate-y-full truncate pb-2.5" style={{ left: x - step - CUT / 2, top: p[i - 1][1] }}>{t("pause")}</span>)}
    </Frame>
  );
}

const Mark = ({ x, y, s, r }: { x: number; y: number; s: number; r: R }) => (r === "draw" ? <circle cx={x} cy={y} r={s * 0.76} fill="none" stroke="var(--draw)" strokeWidth={s * 0.48} /> : <circle cx={x} cy={y} r={s} className={FILL[r]} />);

/** Every match one bead, in the order in which they were played. */
function Beads({ r, at, id, open, label, enter, w, h, pad, over, setOver }: Drawn & { setOver: (i: number | null) => void }) {
  const W = w - 2 * pad, H = h - 56, n = r.length;
  let c = 58; while (c > 7 && Math.floor(W / c) * Math.floor(H / c) < n) c -= 0.5;
  const cols = Math.floor(W / c), gap = (W - c) / Math.max(1, cols - 1) < c * 1.2 ? (W - c) / Math.max(1, cols - 1) : c, spots = r.map((_, i): P => [pad + c / 2 + (i % cols) * gap, 6 + c / 2 + Math.floor(i / cols) * c]);
  return (
    <Frame spots={spots} near={c} label={label} open={open} over={over} setOver={setOver}>
      <Enter how={enter} id={id} base="0%"><svg width={w} height={h} className="absolute inset-0" aria-hidden>{spots.map(([x, y], i) => <Mark key={i} x={x} y={y} s={c * (i === over ? 0.42 : 0.33)} r={r[i]} />)}</svg></Enter>
      <span className="absolute bottom-0" style={{ left: pad }}>{hm(at[1] ?? at[0])}</span>{n > 1 && <span className="absolute bottom-0" style={{ right: pad }}>{hm(at.at(-1)!)}</span>}
    </Frame>
  );
}

/** How much was played in which hour, and how it went. */
function Hours({ r, at, id, open, label, enter, w, h, pad, over, setOver }: Drawn & { setOver: (i: number | null) => void }) {
  const hour = (i: number) => Math.floor(at[i + 1] / 3600), a = hour(0), b = Math.max(a, hour(r.length - 1)), count = Math.max(b - a + 1, 6), W = w - 2 * pad, col = W / count, H = h - 62, rank = { win: 0, draw: 1, loss: 2 };
  const by = Array.from({ length: b - a + 1 }, (_, k) => r.map((_, i) => i).filter((i) => hour(i) === a + k).sort((x, y) => rank[r[x]] - rank[r[y]] || x - y)), most = Math.max(...by.map((l) => l.length)), th = Math.min(22, H / most), tw = Math.min(col * 0.72, 84);
  const spots: P[] = []; by.forEach((l, k) => l.forEach((i, j) => { spots[i] = [pad + col * (k + 0.5), h - 44 - th * (j + 0.5)]; }));
  const every = Math.ceil(56 / col);
  return (
    <Frame spots={spots} near={Math.max(tw / 2, 24)} label={label} open={open} over={over} setOver={setOver}>
      <svg width={w} height={h} className="absolute inset-0" stroke="var(--line)" strokeWidth="1.5" aria-hidden><line x1={pad} x2={w - pad} y1={h - 38} y2={h - 38} /></svg>
      <Enter how={enter} id={id} base={`${h - 40}px`}><svg width={w} height={h} className="absolute inset-0" aria-hidden>{spots.map(([x, y], i) => <rect key={i} x={x - tw / 2} y={y - th / 2 + 1} width={tw} height={Math.max(1.5, th - 2.5)} rx={Math.min(5, th / 3)} className={cn(FILL[r[i]], over !== null && over !== i && "opacity-45")} />)}</svg></Enter>
      {by.map((_, k) => k % every === 0 && <span key={k} className="absolute bottom-0 -translate-x-1/2" style={{ left: pad + col * (k + 0.5) }}>{String((a + k) % 24).padStart(2, "0")}:00</span>)}
    </Frame>
  );
}

/** The day as a clock of 24 hours: wins point outwards, defeats inwards. */
function Clock({ r, at, id, open, label, enter, w, h, over, setOver }: Drawn & { setOver: (i: number | null) => void }) {
  const R = Math.min(h / 2 - 34, w / 2 - 44, 230), cx = w / 2, cy = h / 2, mid = R * 0.66, turn = (s: number) => ((s / 86400) * 360 - 90) * (Math.PI / 180), to = (s: number, d: number): P => [cx + Math.cos(turn(s)) * d, cy + Math.sin(turn(s)) * d];
  const ray = (i: number): [P, P] => { const s = at[i + 1], k = r[i]; return k === "win" ? [to(s, mid + 5), to(s, R)] : k === "loss" ? [to(s, mid - 5), to(s, R * 0.36)] : [to(s, mid - 4), to(s, mid + 4)]; };
  const path = (k: R) => r.map((x, i) => { if (x !== k) return ""; const [a, b] = ray(i); return `M${f(a[0])} ${f(a[1])}L${f(b[0])} ${f(b[1])}`; }).join(""), spots = r.map((_, i) => ray(i)[1]), one = over !== null ? ray(over) : null;
  return (
    <Frame spots={r.map((x, i) => to(at[i + 1], x === "win" ? (mid + R) / 2 : x === "loss" ? mid * 0.78 : mid))} near={44} label={label} open={open} over={over} setOver={setOver}>
      <svg width={w} height={h} className="absolute inset-0" fill="none" stroke="var(--line)" strokeWidth="1.5" aria-hidden><circle cx={cx} cy={cy} r={mid} />{Array.from({ length: 24 }, (_, k) => { const [a, b] = [to(k * 3600, R + 5), to(k * 3600, R + (k % 6 ? 9 : 14))]; return <line key={k} x1={a[0]} y1={a[1]} x2={b[0]} y2={b[1]} strokeWidth={k % 6 ? 1.5 : 2.5} />; })}</svg>
      <Enter how={enter === "rise" ? "pop" : enter} id={id} base={`${cy}px`}>
        <svg width={w} height={h} className="absolute inset-0" fill="none" strokeWidth="2.6" strokeLinecap="round" aria-hidden><path d={path("loss")} stroke="var(--down)" /><path d={path("draw")} stroke="var(--draw)" strokeWidth="5" /><path d={path("win")} className="stroke-primary" strokeWidth="4" />
          {one && <line x1={one[0][0]} y1={one[0][1]} x2={one[1][0]} y2={one[1][1]} stroke="var(--ink)" strokeWidth="7" />}</svg>
      </Enter>
      {[0, 6, 12, 18].map((k) => { const [x, y] = to(k * 3600, R + 26); return <span key={k} className="absolute -translate-x-1/2 -translate-y-1/2" style={{ left: x, top: y }}>{k}</span>; })}
    </Frame>
  );
}

/** What share of the matches was won. */
function Ring({ r, id, enter, w, h }: Drawn) {
  const R = Math.min(h / 2 - 30, w / 2 - 40, 190), cx = w / 2, cy = h / 2, n = r.length, all = (["win", "draw", "loss"] as const).map((k) => ({ k, n: r.filter((x) => x === k).length })).filter((x) => x.n), space = all.length > 1 ? 0.09 : 0, free = Math.PI * 2 - space * all.length, thick = R * 0.24;
  let a = -Math.PI / 2 + space / 2;
  const arcs = all.map(({ k, n: m }) => { const len = Math.max(0.03, (m / n) * free), b = a + len, p = (x: number) => `${f(cx + Math.cos(x) * R)} ${f(cy + Math.sin(x) * R)}`, d = `M${p(a)}A${R} ${R} 0 0 1 ${p((a + b) / 2)}A${R} ${R} 0 0 1 ${p(b)}`; // two halves, so that a full circle can be drawn too
    a = b + space; return { k, d }; });
  return (
    <div className="absolute inset-0 text-soft">
      <Enter how={enter === "rise" ? "pop" : enter} id={id} base={`${cy}px`}><svg width={w} height={h} className="absolute inset-0" fill="none" strokeWidth={thick} aria-hidden>{arcs.map((x) => <path key={x.k} d={x.d} className={x.k === "win" ? "stroke-primary" : x.k === "loss" ? "stroke-down" : "stroke-draw"} />)}</svg></Enter>
      <p className="absolute -translate-x-1/2 -translate-y-1/2 text-center text-lg font-semibold" style={{ left: cx, top: cy }}><span className="big block text-foreground" style={{ fontSize: R * 0.52 }}>{num(n)}</span>{t("ring_n", { n })}</p>
    </div>
  );
}

let last = { day: "", v: [] as number[] }; // what was drawn last, also after another page stood here in between
export default function DayChart({ kind, ...o }: Props & { kind: Kind }) {
  const [ref, { w, h }] = useSize(), [over, setOver] = useState<number | null>(null), { v, id } = o, r = useMemo(() => v.slice(1).map((x, i): R => (x > v[i] ? "win" : x < v[i] ? "loss" : "draw")), [id]);
  // one more match on the same day: only the new piece is drawn
  const day = id.slice(0, id.lastIndexOf(":")), before = useRef<{ v: number[]; from: number }>({ v: last.day === day ? last.v : [], from: 0 });
  useEffect(() => { last = { day, v }; }, [day, v]);
  if (before.current.v !== v) { const p = before.current.v; before.current = { v, from: p.length > 1 && v.length > p.length && v.length - p.length < 3 && p.every((x, i) => x === v[i]) ? p.length : 0 }; }
  const all = { ...o, r, w, h, pad: Math.round(w * 0.06), over: over !== null && over < r.length ? over : null, setOver, from: before.current.from };
  return <div ref={ref} className="relative min-h-0 flex-1">{w > 0 && h > 60 && (kind === "beads" ? <Beads {...all} /> : kind === "hours" ? <Hours {...all} /> : kind === "clock" ? <Clock {...all} /> : kind === "ring" ? <Ring {...all} /> : <Course kind={kind} {...all} />)}</div>;
}
