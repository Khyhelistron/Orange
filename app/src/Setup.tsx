// First start: Orange installs everything itself. Where a person is needed, it shows the phone's screen and marks what comes next.
import { motion } from "motion/react";
import { type ReactNode, useEffect, useState } from "react";
import { cn } from "@/lib/utils";
import type { Key } from "./store";
import { call, type Msg, t, useStore } from "./store";
import { KeySteps } from "./Account";
import { Qr } from "./ui";

type Look = { pic: string; w: number; h: number; say: Msg; mark: [number, number, number, number] | null; done: boolean };
const STEPS: Key[] = ["su_s0", "su_s1", "su_s2", "su_s3", "su_s4"];
const act = (what: string) => () => void call("setup_do", { what });

function Big({ run, quiet, children }: { run: () => void; quiet?: boolean; children: ReactNode }) {
  return <button type="button" onClick={run} className={cn("h-[clamp(46px,7.6vh,60px)] rounded-pill px-8 text-[clamp(17px,2.6vh,20px)] font-semibold transition-transform active:scale-[.98]", quiet ? "flat" : "bg-primary text-on")}>{children}</button>;
}

/** The phone's screen with a ring around the next step. A click on it is a tap on the phone. */
function Phone({ look }: { look: Look }) {
  const pc = (v: number, of: number) => `${(v / of) * 100}%`, m = look.mark, pad = look.w * 0.012;
  return (
    <div className="relative h-full overflow-hidden rounded-[22px] bg-black shadow-[0_0_0_1px_var(--line)]" style={{ aspectRatio: `${look.w} / ${look.h}` }}
      onPointerDown={(e) => { const r = e.currentTarget.getBoundingClientRect(); void call("setup_tap", { x: Math.round(((e.clientX - r.x) / r.width) * look.w), y: Math.round(((e.clientY - r.y) / r.height) * look.h) }); }}>
      <img src={look.pic} alt="" draggable={false} className="size-full" />
      {m && (
        <motion.i key={m.join()} initial={{ opacity: 0, scale: 1.5 }} animate={{ opacity: 1, scale: 1 }} transition={{ type: "spring", stiffness: 300, damping: 24 }}
          className="pointer-events-none absolute rounded-xl border-4 border-primary shadow-[0_0_0_999px_#0006]" style={{ left: pc(m[0] - pad, look.w), top: pc(m[1] - pad, look.h), width: pc(m[2] - m[0] + 2 * pad, look.w), height: pc(m[3] - m[1] + 2 * pad, look.h) }} />
      )}
    </div>
  );
}

export function Setup() {
  const v = useStore().s!.setup, [look, setLook] = useState<Look | null>(null), [other, setOther] = useState(false);
  const live = v.step >= 2 && v.need !== "retry" && v.need !== "trophies";
  useEffect(() => {
    if (!live) { setLook(null); return; }
    let on = true, id = 0;
    const next = () => void call<Look | null>("setup_look", { other }).then((l) => { if (!on) return; setLook(l ?? null); if (l && !l.done) setOther(false); id = window.setTimeout(next, 600); });
    next();
    return () => { on = false; clearTimeout(id); };
  }, [live, v.step, other]);

  const g = v.guide, min = v.left === null ? 0 : Math.ceil(v.left / 60), guided = v.need === "google" || v.need === "supercell", yours = v.need === "supercell" && look?.done;
  const title = v.need === "trophies" ? t("su_tr") : guided || v.need === "bios" || v.need === "retry" ? t(v.text!) : t("su_title");
  const state = (i: number) => (i > v.step ? "" : v.need && v.need !== "yes" ? t("su_waits") : v.frac !== null ? `${Math.round(v.frac * 100)} %` : t("su_now"));
  return (
    <div className="flex h-full gap-[4vw] px-[6vw] pb-[min(40px,5vh)] pt-[max(108px,15vh)]">
      <div className="flex min-w-0 flex-1 flex-col">
        <h1 className={cn("big leading-[1.02]", v.need === "retry" || guided ? "max-w-[15em] text-balance text-[min(4.4vw,6.6vh)]" : "text-[min(5.4vw,8vh)]")}>{title}</h1>
        {v.need === "bios" && g ? (
          <>
            <p className="mt-[1.6vh] max-w-[34em] text-[clamp(16px,2.6vh,20px)] text-soft">{t("su_bios_why")}</p>
            {g.name && <p className="mt-[1.6vh] text-[clamp(16px,2.6vh,20px)] font-semibold">{t("su_bios_for", { name: g.name })}</p>}
            <ol className="mt-[1.6vh] grid gap-[1vh] text-[clamp(16px,2.6vh,20px)] font-semibold">
              {[g.menu && t("su_bios_menu", { key: g.menu }), t("su_bios_way", { way: g.way.join(" › ") }), t("su_bios_on", { name: g.switch }), t("su_bios_save")].filter(Boolean).map((x, i) => <li key={i} className="flex gap-4"><b className="w-4 text-primary">{i + 1}</b>{x}</li>)}
            </ol>
            <p className="my-[2vh] max-w-[42em] text-pretty text-[clamp(14.5px,2.2vh,17px)] leading-snug text-soft">{t("su_bios_photo")}{g.key && ` ${t("su_bios_key", { key: g.key })}`}</p>
            <div className="flex gap-3"><Big run={act("bios")}>{t("su_restart")}</Big><Big quiet run={act("retry")}>{t("su_again")}</Big><Big quiet run={act("later")}>{t("su_later_btn")}</Big></div>
          </>
        ) : v.need === "retry" ? (
          <div className="mt-9 flex gap-3"><Big run={act("retry")}>{t("su_again")}</Big><Big quiet run={act("later")}>{t("su_later_btn")}</Big></div>
        ) : v.need === "trophies" ? (
          <>
            <div className="mt-[2.4vh]"><KeySteps big later={act("done")} /></div>
          </>
        ) : guided ? (
          <>
            <p aria-live="polite" className="mt-6 max-w-[22em] text-[26px] font-semibold leading-snug">{look ? t(look.say) : t("su_android")}</p>
            <div className="mt-8 flex flex-wrap gap-3">
              {yours && !other ? <><Big run={act("done")}>{t("su_yes")}</Big><Big quiet run={() => setOther(true)}>{t("su_no")}</Big></> : <Big quiet={!!look} run={act("show")}>{t("su_show")}</Big>}
            </div>
            <p className="mt-6 max-w-[30em] text-soft">{t("su_private")}</p>
          </>
        ) : (
          <>
            {(v.need === "yes" || v.need === "help") && <p className="mt-4 text-[20px] text-soft">{t(v.need === "yes" ? "su_say_yes" : "su_help")}</p>}
            {v.need === "yes" && <p className="mt-1 text-soft">{t("su_terms")}</p>}
            <p className="mt-[7vh] text-[20px] font-semibold">{v.text && t(v.text)}</p>
            <div className={cn("mt-3 h-3.5 overflow-hidden rounded-pill bg-[var(--line)] transition-opacity", v.frac === null && "opacity-0")} role="progressbar" aria-valuenow={Math.round((v.frac ?? 0) * 100)}><i className="block h-full rounded-pill bg-primary transition-[width] duration-300" style={{ width: `${(v.frac ?? 0) * 100}%` }} /></div>
            {v.left !== null && <p className="mt-2.5 text-soft">{min > 1 ? t("su_left", { n: min }) : t("su_soon")}</p>}
          </>
        )}
        <ul className="mt-auto grid pt-5 grid-cols-5 gap-[1.6vw]">
          {STEPS.map((k, i) => (
            <li key={k} aria-current={i === v.step ? "step" : undefined} className={cn("border-t-[3px] pt-3 transition-colors", i <= v.step ? "border-primary" : "border-[var(--line)] text-soft")}>
              <p className="truncate text-[clamp(13px,1.5vw,16px)] font-semibold">{t(k)}</p>
              {i < v.step ? <svg viewBox="0 0 24 24" role="img" aria-label={t("su_done")} className="-ml-0.5 size-6 fill-none stroke-primary stroke-3"><path d="M5 12.500 10 17.500 19.500 7" strokeLinecap="round" strokeLinejoin="round" /></svg> : <p className="truncate text-[clamp(12.5px,1.4vw,15px)]">{state(i)}</p>}
            </li>
          ))}
        </ul>
      </div>
      {v.need === "bios" && g && <figure className="w-[clamp(120px,15vw,190px)] shrink-0 self-center text-center"><Qr text={g.help} label={t("su_bios_qr")} className="w-full" /><figcaption className="mt-3 text-pretty text-soft">{t("su_bios_qr")}</figcaption></figure>}
      {live && look && <div className="shrink-0 self-stretch"><Phone look={look} /></div>}
    </div>
  );
}
