// Presets: times, breaks and limits in one click. What is set right now shows which one is in use; own ones can be kept and passed on as a code.
import { AnimatePresence, motion } from "motion/react";
import { useState } from "react";
import { clamp, cn } from "@/lib/utils";
import { change, type Key, type Preset, say, type Settings, t, undoable, useStore } from "./store";
import { Icon } from "./ui";

type Plan = { schedule: { enabled: boolean; windows: [string, string][]; daily_limit: number }; stop_at: string; breaks: { after_match_s: number; long_every: number; long_min: number }; rules: { loss_streak: number; balance: number; win_goal: number } };
const plan = (schedule: Partial<Plan["schedule"]>, breaks: [number, number, number], rules: Partial<Plan["rules"]> = {}): Plan => ({ schedule: { enabled: false, windows: [["18:00", "22:00"]], daily_limit: 0, ...schedule }, stop_at: "23:59", breaks: { after_match_s: breaks[0], long_every: breaks[1], long_min: breaks[2] }, rules: { loss_streak: 0, balance: 0, win_goal: 0, ...rules } });
export const BUILT: { id: string; k: Key; set: Plan }[] = [
  { id: "easy", k: "pl_easy", set: plan({ daily_limit: 20 }, [60, 5, 20], { loss_streak: 3 }) },
  { id: "evening", k: "pl_evening", set: plan({ enabled: true, windows: [["18:00", "22:00"]] }, [30, 8, 15], { loss_streak: 5 }) },
  { id: "night", k: "pl_night", set: plan({ enabled: true, windows: [["23:00", "07:00"]] }, [20, 10, 15]) },
  { id: "safe", k: "pl_safe", set: plan({}, [60, 6, 15], { loss_streak: 2, balance: 3 }) },
  { id: "always", k: "pl_always", set: plan({ enabled: true, windows: [["00:00", "23:59"]] }, [10, 12, 10]) },
];
/** What a preset holds of the settings as they are. */
const now = (c: Settings): Plan => ({ schedule: { enabled: c.schedule.enabled, windows: c.schedule.windows, daily_limit: c.schedule.daily_limit }, stop_at: c.stop_at, breaks: { ...c.breaks }, rules: { loss_streak: c.rules.loss_streak, balance: c.rules.balance, win_goal: c.rules.win_goal } });
/** Windows count only while the schedule is on, the end of the day only while it is off. */
const sign = (p: Plan) => JSON.stringify([p.schedule.enabled, p.schedule.enabled ? p.schedule.windows : p.stop_at, p.schedule.daily_limit, p.breaks.after_match_s, p.breaks.long_every, p.breaks.long_every && p.breaks.long_min, p.rules.loss_streak, p.rules.balance, p.rules.win_goal]);

/** A plan from outside: only what belongs in it, and only values the pages could set as well. */
function clean(x: unknown): Plan | null {
  const o = x as Partial<Plan> | null, time = (v: unknown) => (typeof v === "string" && /^([01]\d|2[0-3]):[0-5]\d$/.test(v) ? v : null), n = (v: unknown, max: number, min = 0) => clamp(Math.round(Number(v) || 0), min, max);
  if (!o?.schedule || !o.breaks || !o.rules) return null;
  const windows = (Array.isArray(o.schedule.windows) ? o.schedule.windows : []).slice(0, 6).map((w) => [time(w?.[0]), time(w?.[1])]).filter((w): w is [string, string] => !!w[0] && !!w[1] && w[0] !== w[1]);
  return { schedule: { enabled: !!o.schedule.enabled && windows.length > 0, windows: windows.length ? windows : [["18:00", "22:00"]], daily_limit: n(o.schedule.daily_limit, 200) }, stop_at: time(o.stop_at) ?? "23:59", breaks: { after_match_s: n(o.breaks.after_match_s, 600), long_every: n(o.breaks.long_every, 50), long_min: n(o.breaks.long_min, 180, 5) }, rules: { loss_streak: n(o.rules.loss_streak, 20), balance: n(o.rules.balance, 30), win_goal: n(o.rules.win_goal, 100) } };
}
const CODE = "ORANGEPLAN1.", b64 = (s: string) => btoa(String.fromCharCode(...new TextEncoder().encode(s))), un64 = (s: string) => new TextDecoder().decode(Uint8Array.from(atob(s), (c) => c.charCodeAt(0)));
export function planFrom(code: string): { name: string; set: Plan } | null {
  try { const x = JSON.parse(un64(code.trim().slice(code.trim().indexOf(CODE) + CODE.length).split(/\s/)[0])), set = clean(x.set); return set && { name: [...String(x.name ?? "")].slice(0, 28).join("") || t("pl_title"), set }; } catch { return null; }
}

/** Puts a preset on; the message at the bottom takes it back. */
export function wearPlan(name: string, set: Plan) { change(set as unknown as Record<string, unknown>); undoable({ k: "pl_on", a: { n: name } }); }
export const allPlans = (c: Settings) => [...BUILT.map((p) => ({ id: p.id, name: t(p.k), set: p.set, own: false })), ...(c.presets ?? []).filter((p) => p?.id).map((p) => ({ id: p.id, name: p.name, set: clean(p.set)!, own: true })).filter((p) => p.set)];

export default function Plans() {
  const c = useStore().s!.settings, mine = c.presets ?? [], [name, setName] = useState<string | null>(null), here = sign(now(c)), all = allPlans(c), on = all.find((p) => sign(p.set) === here);
  const add = (p: Omit<Preset, "id">) => change({ presets: [...mine, { ...p, id: Date.now().toString(36) }] });
  const save = () => { const n = name?.trim(); setName(null); if (n) add({ name: [...n].slice(0, 28).join(""), set: now(c) }); };
  const type = (v: string) => {
    if (!v.includes(CODE)) return setName(v);
    setName(null);
    const p = planFrom(v);
    if (!p) return say({ k: "pl_bad" });
    add(p); // it stands in the list; what comes from someone else is not put on by itself
  };
  const small = "grid size-8 place-items-center rounded-pill hover:bg-on/15";
  return (
    <div className="mb-10 flex flex-wrap items-center gap-2">
      {all.map((p) => (
        <motion.div layout="position" key={p.id} className={cn("flex h-10 items-center rounded-pill text-[16px] font-semibold", p === on ? "bg-primary text-on" : "flat")}>
          <button type="button" aria-pressed={p === on} onClick={() => p !== on && wearPlan(p.name, p.set)} className={cn("h-full rounded-pill px-4 active:scale-97", p === on && p.own && "pr-2")}>{p.name}</button>
          {p === on && p.own && <span className="flex pr-1"><button type="button" aria-label={t("pl_copy")} title={t("pl_copy")} onClick={() => void navigator.clipboard.writeText(CODE + b64(JSON.stringify({ name: p.name, set: p.set }))).then(() => say({ k: "pl_copied" }))} className={small}><Icon n="copy" className="size-4" /></button><button type="button" aria-label={t("sk_delete")} title={t("sk_delete")} onClick={() => { change({ presets: mine.filter((x) => x.id !== p.id) }); undoable({ k: "acc_gone", a: { n: p.name } }); }} className={small}><Icon n="close" className="size-4" /></button></span>}
        </motion.div>
      ))}
      <AnimatePresence mode="wait" initial={false}>
        {name === null ? (!on || !on.own) && <motion.button key="add" type="button" initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }} transition={{ duration: 0.1 }} onClick={() => setName("")} className="flex h-10 items-center gap-2 rounded-pill px-2.5 text-[16px] font-semibold text-soft hover:bg-foreground/7 hover:text-foreground"><Icon n="plus" className="size-4" />{t("pl_add")}</motion.button>
          : <motion.input key="name" initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }} transition={{ duration: 0.1 }} autoFocus value={name} aria-label={t("pl_name")} placeholder={t("pl_name")} spellCheck={false} onChange={(e) => type(e.target.value)} onBlur={save} onKeyDown={(e) => { if (e.key === "Enter") e.currentTarget.blur(); if (e.key === "Escape") setName(null); }} className="flat h-10 w-60 rounded-pill px-5 text-[16px] font-semibold placeholder:font-medium placeholder:text-soft/80 select-text" />}
      </AnimatePresence>
    </div>
  );
}
