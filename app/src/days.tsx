// The day one looks at, with the two arrows that lead to the days around it.
import { useEffect, useRef, useState } from "react";
import { cn } from "@/lib/utils";
import { type Bot, call, day, type Key, type Stats, t, useStore } from "./store";
import { Icon, Pick } from "./ui";

/** Numbers of the last day with matches, or of an earlier one as long as it is chosen. */
export function useDay(b: Bot, first?: string) {
  const last = useStore().stats[b.id], [other, setOther] = useState<Stats | null>(null), days = last?.days ?? [], st = other ?? last;
  const asked = useRef(0); // an answer that comes late, for another day or another account, no longer counts
  const to = (d: string) => { const n = ++asked.current; if (d === last?.day) setOther(null); else void call<Stats>("stats", { id: b.id, day: d }).then((x) => x && n === asked.current && setOther(x)); };
  useEffect(() => { asked.current++; setOther(null); if (first && first !== last?.day) to(first); }, [b.id, first]);
  // the shown day may have grown
  useEffect(() => { if (other?.day && other.day !== last?.day) to(other.day); }, [last]);
  return { st, last, days, to };
}
export function DaySwitch({ st, days, to, className }: { st: Stats; days: string[]; to: (d: string) => void; className?: string }) {
  const i = days.indexOf(st.day ?? "");
  const step = (k: Key, icon: "left" | "right", d?: string) => days.length > 1 && <button type="button" aria-label={t(k)} title={t(k)} disabled={!d} onClick={() => d && to(d)} className="grid size-8 place-items-center rounded-pill text-soft transition-colors hover:bg-foreground/8 hover:text-foreground active:scale-95 disabled:pointer-events-none disabled:opacity-30"><Icon n={icon} className="size-4" /></button>;
  return <span className={cn("flex items-center gap-1.5", className)}>{step("prev_day", "left", days[i - 1])}{days.length > 1 ? <Pick plain left label={t("nav_matches")} value={st.day ?? ""} options={days.toReversed().map((d) => [d, d === st.day && st.is_today ? t("today") : day(d)] as const)} onPick={to} className="min-w-[7em]" /> : <span className="text-soft">{st.is_today ? t("today") : day(st.day!)}</span>}{step("next_day", "right", days[i + 1])}</span>;
}
