// The switch that keeps the PCs of one account alike (sync.rs), for the page about the account.
import { useEffect, useRef, useState } from "react";
import { motion } from "motion/react";
import ToggleSwitch from "@/animata/inputs/toggle-switch";
import { moment } from "./Login";
import { call, t, useStore } from "./store";
import { Pill, Row } from "./ui";

export function SyncRow() {
  const s = useStore().s!, y = s.sync, [asks, setAsks] = useState(false), box = useRef<HTMLDivElement>(null);
  useEffect(() => { if (asks) { box.current?.querySelector("button")?.focus({ preventScroll: true }); box.current?.scrollIntoView({ block: "nearest", behavior: "smooth" }); } }, [asks]);
  useEffect(() => { if (!y?.on) setAsks(false); }, [y?.on]);
  if (!y || !s.login?.ok || s.login.kind !== "account") return null;
  const said = y.on ? (y.last ? t("sy_last", { at: moment(y.last) }) : y.busy ? t("sy_busy") : "") : y.wiping ? t("sy_wiping") : y.gone ? t("sy_gone") : "";
  const off = (wipe: boolean) => { setAsks(false); void call("sync_set", { on: false, wipe }); };
  return (
    <>
      <Row k="sy_on" hint={said && <>{said}{y.on && y.big > 0 && <><br />{t("sy_big", { n: y.big })}</>}</>}><ToggleSwitch label={t("sy_on")} checked={y.on} onChange={(on) => (on ? void call("sync_set", { on }) : setAsks(!asks))} /></Row>
      {asks && y.on && (
        <motion.div ref={box} role="group" aria-label={t("sy_ask")} initial={{ opacity: 0, y: -8 }} animate={{ opacity: 1, y: 0 }} onKeyDown={(e) => { if (e.key === "Escape") { e.stopPropagation(); setAsks(false); } }} className="flex min-h-16 flex-wrap items-center justify-between gap-x-6 gap-y-3 border-b border-line py-3">
          <p className="font-medium leading-snug">{t("sy_ask")}</p>
          <div className="flex gap-2"><Pill onClick={() => off(false)}>{t("sy_keep")}</Pill><button type="button" onClick={() => off(true)} className="h-9 rounded-pill bg-stop px-5 text-[16px] font-semibold text-white transition-[scale] active:scale-97">{t("sk_delete")}</button></div>
        </motion.div>
      )}
    </>
  );
}
export { SyncRow as Sync };
