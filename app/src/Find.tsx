// Ctrl+K: finds settings, pages, skins, presets and days. A setting is shown with its real switch and can be changed right there.
import { motion } from "motion/react";
import { type ReactNode, useEffect, useMemo, useRef, useState } from "react";
import { cn } from "@/lib/utils";
import type { Go } from "./main";
import { allPlans, wearPlan } from "./Plans";
import { ITEMS } from "./Settings";
import { canReport } from "./Bug";
import { type Bot, call, day, type Key, t, useStore } from "./store";
import { SHIPPED, useBook } from "./wardrobe";
import { wear } from "./wear";
import { Icon } from "./ui";

type Hit = { id: string; name: string; also?: string; where?: string; run: () => void; El?: () => ReactNode };
const flat = (s: string) => s.toLowerCase().normalize("NFD").replace(/[\u0300-\u036f]/g, "").replace(/ß/g, "ss");
/** 3: the name begins with it, 2: a word does, 1: it is somewhere, 0: not at all. */
function rank(h: Hit, words: string[]) {
  const name = flat(h.name), rest = flat(`${h.also ?? ""} ${h.where ?? ""}`);
  let sum = 0;
  for (const w of words) { const v = name.startsWith(w) ? 4 : new RegExp(`(^|[^\\p{L}\\p{N}])${w.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}`, "u").test(name) ? 3 : name.includes(w) ? 2 : rest.includes(w) ? 1 : 0; if (!v) return 0; sum += v; }
  return sum;
}

export default function Find({ b, go, close, mini }: { b: Bot; go: Go; close: () => void; mini: () => void }) {
  const { s, stats } = useStore(), book = useBook(), [q, setQ] = useState(""), [at, setAt] = useState(0), root = useRef<HTMLDivElement>(null), before = useRef(document.activeElement as HTMLElement | null), byKey = useRef(false), c = s!.settings;
  const all = useMemo<Hit[]>(() => {
    const act = (cmd: string, a = {}) => () => void call(cmd, { id: b.id, ...a }), busy = b.phase !== "stopped";
    return [
      ...(busy ? [{ id: "pause", name: t(b.pause ? "resume" : "pause"), run: act("bot_pause", { on: !b.pause }) }, { id: "stop", name: t("stop_bot"), run: act("bot_stop", { graceful: true }) }] : [{ id: "go", name: t("start_bot"), run: act("bot_start", { force: false }) }]),
      { id: "mini", name: t("mini_on"), also: "mini", run: mini },
      ...(["start", "matches", "skins", "settings"] as const).map((p) => ({ id: p, name: t(`nav_${p}`), run: () => go(p) })),
      ...(["accounts", "phone"] as const).map((x) => ({ id: `tab ${x}`, name: t(`set_${x}`), also: x === "phone" ? `Telegram Discord ${t("g_messages")}` : `${t("acc_tag")} ${t("add_account")} ${t("trophies")} API`, where: t("nav_settings"), run: () => go("settings", x) })),
      ...(s!.login?.on ? [{ id: "tab me", name: t("set_me"), also: (["login_out", "login_pw", "sy_on", "me_security", "me_devices", "me_2fa", "me_recovery", "me_delete"] as const).map((k) => t(k)).join(" ") + " Discord", where: t("nav_settings"), run: () => go("settings", "me") }] : []),
      ...ITEMS.filter(({ k }) => k === "login" ? s!.login?.on : k !== "bug" || canReport(s!)).map(({ k, tab, El }) => ({ id: `set ${k}`, name: t(k), where: `${t("nav_settings")}, ${t(`set_${tab}` as Key)}`, El, run: () => go("settings", tab, undefined, k) })),
      ...allPlans(c).map((p) => ({ id: `plan ${p.id}`, name: p.name, where: t("pl_title"), run: () => wearPlan(p.name, p.set) })),
      ...[...SHIPPED, ...book.own].map((x) => ({ id: `skin ${x.id}`, name: SHIPPED.includes(x) ? t(`sk_n_${x.id}` as Key) : x.name, where: t("nav_skins"), run: () => wear(x.id) })),
      ...(stats[b.id]?.days ?? []).toReversed().map((d) => ({ id: d, name: day(d), also: d, where: t("nav_matches"), run: () => go("matches", undefined, d) })),
    ];
  }, [b, c, stats, book]);
  const words = flat(q).split(/\s+/).filter(Boolean), hits = words.length ? all.map((h) => [rank(h, words), h] as const).filter(([r]) => r).toSorted((x, y) => y[0] - x[0]).slice(0, 7).map(([, h]) => h) : all.filter((h) => /^(go|pause|stop|mini|plan )/.test(h.id)).slice(0, 5); // nothing typed yet: what is used most
  const open = (h?: Hit) => { if (h) { close(); h.run(); } };
  useEffect(() => () => before.current?.focus?.({ preventScroll: true }), []);
  useEffect(() => { if (byKey.current) root.current?.querySelector("[data-on]")?.scrollIntoView({ block: "nearest" }); byKey.current = false; }, [at]);
  const key = (e: React.KeyboardEvent) => {
    if (e.key === "Escape") { e.preventDefault(); close(); }
    if (!(e.target instanceof HTMLInputElement) || e.target.type !== "search") return;
    if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); byKey.current = true; setAt((at + (e.key === "ArrowDown" ? 1 : hits.length - 1)) % Math.max(1, hits.length)); }
    if (e.key === "Enter") { e.preventDefault(); open(hits[at]); }
  };
  return (
    <motion.div initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }} transition={{ duration: 0.12 }} onPointerDown={(e) => e.target === e.currentTarget && close()} className="absolute inset-0 z-40 flex justify-center bg-background/70 px-6 pt-[14vh]">
      <motion.div ref={root} role="dialog" aria-modal aria-label={t("find")} onKeyDown={key} initial={{ opacity: 0, y: -14, scale: 0.98 }} animate={{ opacity: 1, y: 0, scale: 1 }} transition={{ type: "spring", stiffness: 520, damping: 36 }} className="flex h-fit max-h-[74vh] w-full max-w-[620px] flex-col rounded-2xl bg-card shadow-card ring-1 ring-line">
        <label className="flex h-16 shrink-0 items-center gap-3.5 px-6"><Icon n="find" className="text-soft" /><input type="search" autoFocus value={q} aria-label={t("find")} placeholder={t("find_hint")} spellCheck={false} autoComplete="off" onChange={(e) => { setQ(e.target.value); setAt(0); }} className="h-full min-w-0 flex-1 bg-transparent text-xl font-semibold outline-none! placeholder:font-medium placeholder:text-soft/80 select-text" /></label>
        {(words.length > 0 || hits.length > 0) && (
          <div className="scroll min-h-0 border-t border-line p-2 [scrollbar-gutter:auto]!">
            {!hits.length && <p className="px-4 py-3.5 font-medium text-soft">{t("find_none")}</p>}
            {hits.map((h, i) => (
              <div key={h.id} data-on={i === at || undefined} onPointerMove={() => setAt(i)} className={cn("relative rounded-xl px-4", i === at && "bg-foreground/6")}>
                {h.El ? <div className="grid grid-cols-[minmax(0,1fr)] pt-2"><p className="text-[14px] text-soft">{h.where}</p><h.El /></div> : <button type="button" tabIndex={-1} onClick={() => open(h)} className="flex min-h-14 w-full items-center justify-between gap-6 text-left font-medium"><span className="truncate">{h.name}</span>{h.where && <span className="shrink-0 text-[15px] text-soft">{h.where}</span>}</button>}
              </div>
            ))}
          </div>
        )}
      </motion.div>
    </motion.div>
  );
}
