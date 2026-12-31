// What happened while nobody was looking.
import { motion } from "motion/react";
import { useEffect, useRef } from "react";
import { cn } from "@/lib/utils";
import type { Go } from "./main";
import { type Away, day, lang, t } from "./store";
import { Icon, Pill } from "./ui";

const hm = (ts: number) => new Date(ts * 1000).toLocaleTimeString(lang(), { hour: "2-digit", minute: "2-digit" });
const old = (ts: number) => Date.now() / 1000 - ts > 72000; // so long ago that the time alone would be taken for today
/** What happened, in one line; after more than a day the date says since when. */
export const awayLine = (a: Away) => old(a.since) ? t("away_days", { at: new Date(a.since * 1000).toLocaleDateString(lang(), { day: "numeric", month: "long" }), w: a.wins, l: a.losses }) : t("away_line", { at: hm(a.since), w: a.wins, l: a.losses });
export default function AwayList({ a, go, close }: { a: Away; go: Go; close: () => void }) {
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    box.current?.focus();
    const key = (e: KeyboardEvent) => e.key === "Escape" && close();
    addEventListener("keydown", key);
    return () => removeEventListener("keydown", key);
  }, [close]);
  return (
    <motion.div initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }} transition={{ duration: 0.15 }} onClick={close} className="absolute inset-0 z-40 grid place-items-center bg-background/80 p-[6vw]">
      <motion.div ref={box} role="dialog" aria-modal tabIndex={-1} initial={{ y: 16, scale: 0.98 }} animate={{ y: 0, scale: 1 }} transition={{ type: "spring", stiffness: 480, damping: 38 }} onClick={(e) => e.stopPropagation()} className="flex max-h-[74vh] w-[min(40rem,100%)] flex-col rounded-2xl bg-card p-7 shadow-card outline-none ring-1 ring-line">
        <div className="flex items-start justify-between gap-6">
          <p className="text-2xl font-bold leading-tight tracking-[-.02em]">{awayLine(a)}</p>
          <button type="button" aria-label={t("close")} onClick={close} className="-mr-2 -mt-1 grid size-9 shrink-0 place-items-center rounded-pill hover:bg-foreground/8"><Icon n="close" /></button>
        </div>
        {a.best && <div className="mt-5 flex items-center justify-between gap-6 border-t border-line pt-4 text-lg font-semibold"><p>{day(a.best.date)}, {a.best.t.slice(0, 5)}{a.best.why && <span className="font-medium text-soft">, {t(a.best.why)}</span>}</p><Pill onClick={() => { close(); go("matches", undefined, `${a.best!.date} ${a.best!.t}`); }}>{t("look_at")}</Pill></div>}
        {!!a.events.length && <ul className="scroll mt-4 min-h-0 border-t border-line">{a.events.map((e, i) => <li key={i} className={cn("grid border-b border-line py-2.5 text-[16px] last:border-0", old(a.since) ? "grid-cols-[8rem_1fr]" : "grid-cols-[4rem_1fr]")}><span className="font-semibold text-soft">{old(a.since) && `${new Date(e.ts * 1000).toLocaleDateString(lang(), { day: "numeric", month: "short" })}, `}{hm(e.ts)}</span><span className="font-medium leading-snug">{t(e.text)}</span></li>)}</ul>}
      </motion.div>
    </motion.div>
  );
}
