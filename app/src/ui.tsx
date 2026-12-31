// Small shared parts: icons, menu, number stepper, text field, growing lines.
import { AnimatePresence, motion } from "motion/react";
import { type ReactNode, useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { clamp, cn } from "@/lib/utils";
export { Busy, isSeason, Logo } from "./Logo";
import { call, type Key, num, t } from "./store";

// ---------------------------------------------------------------- icons
const ICONS = {
  pause: <><rect x="5.600" y="4" width="4.600" height="16" rx="1.400" /><rect x="13.800" y="4" width="4.600" height="16" rx="1.400" /></>,
  play: <path d="M7 4.600v14.800a1.300 1.300 0 0 0 2 1.100l11.400-7.400a1.300 1.300 0 0 0 0-2.200L9 3.500a1.300 1.300 0 0 0-2 1.100z" />,
  down: <path d="M5 9l7 7 7-7" className="fill-none stroke-current stroke-[3]" strokeLinecap="round" strokeLinejoin="round" />,
  left: <path d="M15 5l-7 7 7 7" className="fill-none stroke-current stroke-[3]" strokeLinecap="round" strokeLinejoin="round" />,
  right: <path d="M9 5l7 7-7 7" className="fill-none stroke-current stroke-[3]" strokeLinecap="round" strokeLinejoin="round" />,
  tower: <path d="M5 3.5h3.2v2.6h2.2V3.5h3.2v2.6h2.2V3.5H19v6.2l-2.2 2v5.1l2.4 3.7H4.8l2.4-3.7v-5.1L5 9.700z" />,
  crown: <path d="M4 7.500l4.200 3.700L12 5l3.800 6.200L20 7.500 18.400 18H5.600z" className="stroke-current stroke-[2]" strokeLinejoin="round" />,
  plus: <path d="M12 5v14M5 12h14" className="fill-none stroke-current stroke-[2.600]" strokeLinecap="round" />,
  minus: <path d="M5 12h14" className="fill-none stroke-current stroke-[2.600]" strokeLinecap="round" />,
  stop: <rect x="4.600" y="4.600" width="14.800" height="14.800" rx="2.600" />,
  flag: <><path d="M5.500 3.500v17.500" className="fill-none stroke-current stroke-[2.600]" strokeLinecap="round" /><path d="M8 4.200h10.800a.9.9 0 0 1 .7 1.450L16.700 9.200l2.800 3.550a.9.9 0 0 1-.7 1.450H8z" /></>,
  big: <path d="M14 4h6v6M20 4l-7 7M10 20H4v-6M4 20l7-7" className="fill-none stroke-current stroke-[2.400]" strokeLinecap="round" strokeLinejoin="round" />,
  chart: <path d="M4 5v15h16.500M8 14.500l4-4.500 3.500 3 4.500-6" className="fill-none stroke-current stroke-[2.500]" strokeLinecap="round" strokeLinejoin="round" />,
  find: <path d="M10.500 4a6.500 6.500 0 1 0 0 13 6.500 6.500 0 0 0 0-13zM15.500 15.500L20.500 20.500" className="fill-none stroke-current stroke-[2.600]" strokeLinecap="round" />,
  copy: <><rect x="8.500" y="8.500" width="11.500" height="11.500" rx="2.400" className="fill-none stroke-current stroke-[2.300]" /><path d="M15.500 5.500V5.400A1.900 1.900 0 0 0 13.600 3.500H5.400a1.900 1.900 0 0 0-1.900 1.900v8.200a1.900 1.900 0 0 0 1.900 1.900h.1" className="fill-none stroke-current stroke-[2.300]" strokeLinecap="round" /></>,
  close: <path d="M6 6l12 12M18 6L6 18" className="fill-none stroke-current stroke-[2.400]" strokeLinecap="round" />,
  folder: <path d="M3.5 7.5a2 2 0 0 1 2-2h3.8l2.2 2.4h7a2 2 0 0 1 2 2v7.1a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2z" className="fill-none stroke-current stroke-[2.200]" strokeLinejoin="round" />,
  check: <path d="M5 12.500l4.700 4.700L19 7.500" className="fill-none stroke-current stroke-[2.800]" strokeLinecap="round" strokeLinejoin="round" />,
};
export const Icon = ({ n, className }: { n: keyof typeof ICONS; className?: string }) => <svg viewBox="0 0 24 24" fill="currentColor" aria-hidden className={cn("size-5 shrink-0", className)}>{ICONS[n]}</svg>;

/** The number of results next to what stands for them in the chart: bars, or a piece of the line that goes up, down or on. */
export const Count = ({ kind, n, bar, dot }: { kind: "win" | "loss" | "draw"; n: number; bar?: boolean; /** round, as in the drawings made of points */ dot?: boolean }) => (
  <span className="flex items-center gap-2.5 whitespace-nowrap">{bar || dot ? <i className={cn("size-3 shrink-0 rounded-pill", bar && kind !== "draw" && "mx-0.5 h-4 w-2", kind === "win" ? "bg-primary" : kind === "loss" ? (dot ? "bg-down" : "bg-loss") : "border-3 border-draw")} />
      : <svg viewBox="0 0 18 16" className={cn("h-4 w-4.5 shrink-0", kind === "win" ? "stroke-primary" : kind === "loss" ? "stroke-down" : "stroke-draw")} strokeWidth="5" strokeLinecap="round" aria-hidden><path d={kind === "win" ? "M4 12L14 4" : kind === "loss" ? "M4 4l10 8" : "M3 8h12"} /></svg>}{t(kind === "win" ? "n_wins" : kind === "loss" ? "n_losses" : "n_draws", { n })}</span>
);

export const TextButton = ({ onClick, children, className }: { onClick: () => void; children: ReactNode; className?: string }) => (
  <button type="button" onClick={onClick} className={cn("rounded-lg font-semibold text-soft transition-colors hover:text-foreground", className)}>{children}</button>
);
export const Pill = ({ onClick, children, className }: { onClick: () => void; children: ReactNode; className?: string }) => (
  <button type="button" onClick={onClick} className={cn("h-9 shrink-0 rounded-pill px-4.5 text-[16px] font-semibold active:scale-97 flat", className)}>{children}</button>
);

// ---------------------------------------------------------------- menu
export function Pick<V extends string | number>({ value, options, onPick, label, className, bare, none, icon, left, plain }: { /** the chosen words alone, as a quiet button */ plain?: boolean; icon?: keyof typeof ICONS; left?: boolean; value: V | ""; none?: ReactNode; options: readonly (readonly [V, ReactNode])[]; onPick: (v: V) => void; label: string; className?: string; bare?: boolean }) {
  const [open, setOpen] = useState(false), [up, setUp] = useState(false), [room, setRoom] = useState(440);
  const root = useRef<HTMLDivElement>(null), id = useId();
  const show = () => { const q = root.current!.getBoundingClientRect(), need = Math.min(440, options.length * 42 + 12) + 12, below = innerHeight - q.bottom - 14, above = q.top - 44, flip = below < need && above > below; setUp(flip); setRoom(Math.min(440, flip ? above : below)); setOpen(true); };
  useEffect(() => {
    if (!open) return;
    root.current?.querySelector<HTMLElement>('[aria-selected="true"]')?.focus({ preventScroll: true });
    { const e = root.current?.querySelector<HTMLElement>('[aria-selected="true"]'), l = e?.parentElement; if (e && l) l.scrollTop = e.offsetTop - l.clientHeight / 2 + e.offsetHeight / 2; }
    const away = (e: PointerEvent) => { if (!root.current?.contains(e.target as Node)) setOpen(false); };
    addEventListener("pointerdown", away);
    return () => removeEventListener("pointerdown", away);
  }, [open]);
  const close = () => { setOpen(false); root.current?.querySelector("button")?.focus({ preventScroll: true }); };
  const key = (e: React.KeyboardEvent) => {
    if (!open) { if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); show(); } return; }
    if (e.key === "Tab") return setOpen(false);
    const all = [...root.current!.querySelectorAll<HTMLElement>('[role="option"]')], i = all.indexOf(document.activeElement as HTMLElement);
    if (e.key === "Escape") { e.stopPropagation(); close(); }
    if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); all[(i + (e.key === "ArrowDown" ? 1 : all.length - 1)) % all.length]?.focus(); }
    if (e.key === "Home" || e.key === "End") { e.preventDefault(); all.at(e.key === "Home" ? 0 : -1)?.focus(); }
    if (e.key.length === 1 && e.key !== " ") [...all.slice(i + 1), ...all.slice(0, i + 1)].find((x) => x.innerText.trim().toLowerCase().startsWith(e.key.toLowerCase()))?.focus();
  };
  return (
    <div ref={root} className="relative min-w-0" onKeyDown={key}>
      <button type="button" aria-haspopup="listbox" aria-expanded={open} aria-controls={id} aria-label={label} onClick={() => (open ? setOpen(false) : show())} className={cn("flex max-w-full items-center rounded-pill", bare ? "justify-center transition-colors" : plain ? "justify-center px-2.5 py-1 text-soft transition-colors hover:bg-foreground/8 hover:text-foreground" : "flat h-9 min-w-[168px] justify-between gap-2.5 pl-4.5 pr-3.5 text-[16px] font-semibold", className)}>
        {!bare && <span className="truncate">{options.find(([v]) => v === value)?.[1] ?? none ?? String(value)}</span>}
        {!plain && <Icon n={icon ?? "down"} className={cn(bare ? "size-5" : "size-3.5", "transition-transform duration-200", open && !icon && "rotate-180")} />}
      </button>
      <AnimatePresence>
        {open && (
          <motion.div id={id} role="listbox" aria-label={label} initial={{ opacity: 0, y: up ? 8 : -8, scale: 0.97 }} animate={{ opacity: 1, y: 0, scale: 1 }} exit={{ opacity: 0, scale: 0.98, transition: { duration: 0.1 } }} transition={{ type: "spring", stiffness: 520, damping: 34 }}
            className={cn(left ? "left-0" : "right-0", "scroll absolute z-40 min-w-full [scrollbar-gutter:auto]! rounded-2xl bg-card text-[17px] text-foreground p-1.5 shadow-card ring-1 ring-line", up ? "bottom-full mb-2" : "top-full mt-2")} style={{ maxHeight: room }}>
            {options.map(([v, name]) => (
              <button key={v} type="button" role="option" aria-selected={v === value} onClick={() => { onPick(v); close(); }} className="flex w-full items-center justify-between gap-6 whitespace-nowrap rounded-xl px-3.5 py-2 text-left font-semibold outline-none hover:bg-foreground/6 focus-visible:bg-foreground/12">
                {name}{v === value && <Icon n="check" className="size-4 text-primary" />}
              </button>
            ))}
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}

// ---------------------------------------------------------------- pages of settings
export const Row = ({ k, hint, children, off }: { k: Key; hint?: ReactNode; children: ReactNode; off?: boolean }) => (
  <div data-row={k} inert={off} className={cn("grid min-h-16 grid-cols-[minmax(0,1fr)_auto] items-center justify-items-end gap-6 border-b border-line py-2 transition-opacity last:border-0", off && "opacity-40")}>
    <div className="w-full min-w-0"><p className="font-medium leading-snug">{t(k)}</p>{hint && <p className="mt-0.5 text-pretty text-[15px] leading-snug text-soft">{hint}</p>}</div>
    {children}
  </div>
);
export const Group = ({ name, note, children }: { name: string; note?: ReactNode; children: ReactNode }) => (
  <section>
    <h2 className="text-2xl font-bold leading-tight tracking-[-.02em]">{name}</h2>{note && <p className="mb-3.5 mt-1 font-medium leading-snug text-soft">{note}</p>}
    <div className="mt-2 min-w-0">{children}</div>
  </section>
);

// ---------------------------------------------------------------- inputs
export const Slider = ({ value, onChange, onDone, label, min = 0, max = 100, className }: { value: number; onChange: (v: number) => void; onDone?: () => void; label: string; min?: number; max?: number; className?: string }) => (
  <input type="range" aria-label={label} min={min} max={max} value={value} style={{ "--at": `${((value - min) / (max - min)) * 100}%` } as React.CSSProperties} onChange={(e) => onChange(+e.target.value)} onPointerUp={onDone} onKeyUp={onDone} className={cn("w-54", className)} />
);
/** A number: one step per click, faster while held, or typed. */
export function Stepper({ value, onChange, min = 0, max = 999, step = 1, unit = "", label, from }: { value: number; onChange: (v: number) => void; min?: number; max?: number; step?: number; unit?: string; label: string; from?: number }) {
  const [typed, type] = useState<string | null>(null), now = useRef(value), held = useRef(0), done = useRef(false);
  now.current = value;
  const go = (d: number) => { const v = clamp(!now.current && d > 0 && from ? from : now.current + d * step, min, max); if (v !== now.current) onChange((now.current = v)); };
  const stop = () => clearTimeout(held.current);
  useEffect(() => stop, []);
  const hold = (d: number) => ({
    onPointerDown: (e: React.PointerEvent) => { if (e.button) return; e.currentTarget.setPointerCapture(e.pointerId); go(d); let n = 0; const on = () => { go(d * (n > 24 ? 5 : 1)); held.current = window.setTimeout(on, Math.max(45, 150 - n++ * 8)); }; stop(); held.current = window.setTimeout(on, 420); },
    onPointerUp: stop, onPointerCancel: stop, onClick: (e: React.MouseEvent) => { if (!e.detail) go(d); },
  });
  const save = () => { if (typed !== null && !done.current) { const n = Number.parseInt(typed.replace(/\D/g, ""), 10); onChange(Number.isNaN(n) ? min : clamp(n, min, max)); } type(null); };
  const cls = "grid size-7 touch-none place-items-center rounded-pill transition-colors hover:bg-foreground/10 disabled:opacity-25 disabled:hover:bg-transparent in-[[inert]]:opacity-25";
  return (
    <div role="group" aria-label={label} className="flex h-9 w-36 shrink-0 items-center justify-between rounded-pill px-1 flat">
      <button type="button" aria-label={`${label} −`} disabled={value <= min} {...hold(-1)} className={cls}><Icon n="minus" className="size-4" /></button>
      {typed === null ? <button type="button" onClick={() => { done.current = false; type(value ? String(value) : ""); }} onKeyDown={(e) => { const d = { ArrowUp: 1, ArrowDown: -1, PageUp: 10, PageDown: -10 }[e.key]; if (d) { e.preventDefault(); go(d); } }} className="min-w-15 cursor-text rounded-md text-center text-[16px] font-semibold">{value === 0 && min === 0 ? t("off") : num(value) + unit}</button>
        : <input autoFocus inputMode="numeric" value={typed} aria-label={label} onFocus={(e) => e.target.select()} onChange={(e) => type(e.target.value)} onBlur={save} onKeyDown={(e) => { if (e.key === "Escape") { e.stopPropagation(); done.current = true; } if (e.key === "Enter" || e.key === "Escape") e.currentTarget.blur(); }} className="w-16 rounded-md bg-transparent text-center text-[16px] font-semibold select-text" />}
      <button type="button" aria-label={`${label} +`} disabled={value >= max} {...hold(1)} className={cls}><Icon n="plus" className="size-4" /></button>
    </div>
  );
}
const FIELD = "h-9 min-w-0 rounded-pill px-5 text-[16px] font-semibold flat placeholder:font-medium placeholder:text-soft/70 select-text";
/** Saves on Enter or when left; a stored secret never comes back into the window. */
export function Field({ value = "", onSave, label, placeholder, secret, stored, className }: { value?: string; onSave: (v: string) => void; label: string; placeholder?: string; secret?: boolean; stored?: boolean; className?: string }) {
  const [v, set] = useState(value), was = useRef(value);
  useEffect(() => { set(value); was.current = value; }, [value]);
  const save = () => { if (v === was.current) return; was.current = v; onSave(v.trim()); if (secret) { set(""); was.current = ""; } };
  return <input value={v} type={secret ? "password" : "text"} aria-label={label} placeholder={secret && stored ? "••••••••••••" : placeholder} spellCheck={false} autoComplete="off" onChange={(e) => set(e.target.value)} onBlur={save} onKeyDown={(e) => { if (e.key === "Enter") e.currentTarget.blur(); }} className={cn(FIELD, className)} />;
}
/** A time of day, stored when it is left: half typed it would already start the bot. */
export function Time({ value, onSave, label, className }: { value: string; onSave: (v: string) => void; label: string; className?: string }) {
  const [v, set] = useState(value);
  useEffect(() => set(value), [value]);
  return <input type="time" value={v} aria-label={label} onChange={(e) => set(e.target.value)} onBlur={() => (v && v !== value ? onSave(v) : set(value))} onKeyDown={(e) => { if (e.key === "Escape") set(value); if (e.key === "Enter") e.currentTarget.blur(); }} className={cn(FIELD, "w-24 px-2 text-center", className)} />;
}

/** A QR code, drawn as one path; always dark on white, or phones do not read it. */
export function Qr({ text, label, className }: { text: string; label: string; className?: string }) {
  const [c, set] = useState<{ n: number; d: string } | null>(null);
  useEffect(() => { let on = true; void call<{ n: number; d: string }>("qr", { text }).then((v) => on && set(v ?? null)); return () => { on = false; }; }, [text]);
  return <svg viewBox={c ? `-4 -4 ${c.n + 8} ${c.n + 8}` : "0 0 1 1"} role="img" aria-label={label} shapeRendering="crispEdges" className={cn("shrink-0 rounded-2xl bg-white shadow-[0_0_0_1px_var(--line)]", className)}>{c && <path d={c.d} fill="#17120c" />}</svg>;
}

/** The line under the page that is open. */
export const Mark = ({ id }: { id: string }) => <motion.span aria-hidden layoutId={id} transition={{ type: "spring", stiffness: 480, damping: 38 }} className="absolute inset-x-0 -bottom-1.5 h-[3px] rounded-pill bg-primary" />;

// ---------------------------------------------------------------- lines
export type P = [number, number];
export function path(p: P[], r = 9) {
  if (p.length < 2) return "";
  const f = (v: P) => `${v[0].toFixed(1)} ${v[1].toFixed(1)}`;
  const to = (q: P, o: P): P => { const l = Math.hypot(o[0] - q[0], o[1] - q[1]) || 1, k = Math.min(r, l / 2) / l; return [q[0] + (o[0] - q[0]) * k, q[1] + (o[1] - q[1]) * k]; };
  return `M${f(p[0])}${p.slice(1, -1).map((q, i) => `L${f(to(q, p[i]))}Q${f(q)} ${f(to(q, p[i + 2]))}`).join("")}L${f(p.at(-1)!)}`;
}
export function useSize() {
  const ref = useRef<HTMLDivElement>(null), [s, set] = useState({ w: 0, h: 0 });
  useLayoutEffect(() => {
    const el = ref.current!, go = () => set((o) => (o.w === el.offsetWidth && o.h === el.offsetHeight ? o : { w: el.offsetWidth, h: el.offsetHeight }));
    go();
    const ob = new ResizeObserver(go);
    ob.observe(el);
    return () => ob.disconnect();
  }, []);
  return [ref, s] as const;
}
