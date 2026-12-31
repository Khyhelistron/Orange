// The small view: what matters of the running match, in a little window that stays above the emulator.
import { useEffect } from "react";
import { clock, cn } from "@/lib/utils";
import { Busy } from "./Logo";
import { Bar, Clock, Elixir, useAsk } from "./Match";
import { useEnd } from "./Party";
import { matchNo, trouble, useLeft } from "./Start";
import { type Bot, call, day, type Key, said, signed, spoken, t, useLive, useStore } from "./store";
import { Count, Icon } from "./ui";

const Round = ({ icon, label, onClick, className }: { icon: Parameters<typeof Icon>[0]["n"]; label: string; onClick: () => void; className?: string }) => <button type="button" aria-label={label} title={label} onClick={onClick} onDoubleClick={(e) => e.stopPropagation()} className={cn("grid size-8 shrink-0 place-items-center rounded-pill transition-colors hover:bg-foreground/10 active:scale-95", className)}><Icon n={icon} className="size-4" /></button>;

export default function Mini({ b, big }: { b: Bot; big: () => void }) {
  const act = (cmd: string, a = {}) => void call(cmd, { id: b.id, ...a }), now = useLive(b.id), end = useEnd(b.id), row = end?.row, live = now ?? end?.live ?? null, { stats, toasts } = useStore(), st = stats[b.id], news = toasts[0], of = st?.of_day, left = useLeft(b.pause_left), problem = trouble(b);
  const inMatch = live && !row && (!!end || b.phase === "match" || b.phase === "stopping"), busy = b.phase !== "stopped", tw = live?.tw ?? [];
  const bar = (hp: number | null, i: number, own: boolean) => hp !== null && <Bar key={i} hp={hp} own={own} className="h-2" />, [asked, stop] = useAsk(() => act("bot_stop", { graceful: false })), sure = asked && !!inMatch, working = ["starting", "recovering", "lobby", "searching"].includes(b.phase);
  useEffect(() => { if (!news) return; const id = setTimeout(said, 4000, news.n); return () => clearTimeout(id); }, [news?.n]);
  const state = problem ? t(problem) : !busy ? "" : `${t(`ph_${b.phase}` as Key)}${left !== null && b.phase === "paused" ? `, ${t("back_in", { t: clock(left) })}` : ""}`;
  return (
    <div data-tauri-drag-region onDoubleClick={big} className="flex h-full flex-col px-5 pb-4.5 pt-3">
      <div data-tauri-drag-region className="flex h-8 items-center gap-1 text-[15px] font-semibold text-soft">
        {working && !news && !inMatch && <span className="mr-1.5 shrink-0 scale-75"><Busy beat /></span>}
        <span key={news?.n} role="status" title={news && spoken(news)} className={cn("mr-auto truncate", news ? "come text-foreground" : "pointer-events-none", sure && "text-stop")}>{sure ? t("give_up") : news ? spoken(news) : inMatch ? (b.phase === "stopping" ? t("stops_after") : b.pause ? t(b.phase === "paused" ? "ph_paused" : "tg_pause") : matchNo(b)) : state || (st?.day ? (st.is_today ? t("today") : day(st.day)) : "Orange")}</span>
        {b.running && <Round icon={b.pause ? "play" : "pause"} label={t(!b.pause ? "pause" : b.phase === "paused" ? "resume" : "play_on")} onClick={() => act("bot_pause", { on: !b.pause })} />}
        {inMatch && b.phase !== "stopping" && <Round icon="flag" label={t("stop_bot")} onClick={() => act("bot_stop", { graceful: true })} />}
        {busy && <Round icon="stop" label={t("stop_now")} onClick={inMatch ? stop : () => act("bot_stop", { graceful: false })} className={sure ? "bg-stop text-background hover:bg-stop" : "hover:text-stop"} />}
        <Round icon="big" label={t("mini_off")} onClick={big} className="-mr-2" />
      </div>
      {inMatch ? (
        <>
          <div className="pointer-events-none my-auto grid grid-cols-[1fr_auto_1fr] items-center gap-5">
            <div className="space-y-2"><p className="flex items-center gap-1.5 text-2xl font-bold leading-none text-primary">{live.cr[0]}<Icon n="crown" className={cn("size-4.5", !live.cr[0] && "opacity-25")} /></p>{[0, 1, 2].map((i) => bar(tw[i] ?? null, i, true))}</div>
            <Clock live={live} className="text-[58px]" />
            <div className="space-y-2"><p className="flex items-center justify-end gap-1.5 text-2xl font-bold leading-none text-foe"><Icon n="crown" className={cn("size-4.5", !live.cr[1] && "opacity-25")} />{live.cr[1]}</p>{[3, 4, 5].map((i) => bar(tw[i] ?? null, i, false))}</div>
          </div>
          {live.e !== null && <Elixir e={live.e} className="h-2.5 gap-[3px]" />}
        </>
      ) : (
        <div key={row ? "result" : "day"} className={cn("my-auto flex items-center gap-5", "come")}>
          {row ? <p className={cn("big pointer-events-none text-[44px]", row.result === "win" && "text-primary")}>{t(row.sure === false ? "res_open" : `res_${row.result}`, { a: row.crowns_own, b: row.crowns_enemy })}</p> : <>
          {!!of?.matches && <><p className="big pointer-events-none text-[72px] tracking-[-.05em]">{signed(of.balance)}</p><div className="pointer-events-none grid gap-0.5 text-[16px] font-semibold"><Count kind="win" n={of.wins} /><Count kind="loss" n={of.losses} />{of.draws > 0 && <Count kind="draw" n={of.draws} />}</div></>}
          {!busy && <button type="button" aria-label={t(b.block ? "anyway" : "start_bot")} title={t(b.block ? "anyway" : "start_bot")} onClick={() => act("bot_start", { force: !!b.block })} onDoubleClick={(e) => e.stopPropagation()} className="ml-auto grid size-15 shrink-0 place-items-center rounded-pill bg-primary text-on transition-colors hover:bg-primary-hover active:scale-95"><Icon n="play" className="size-6" /></button>}</>}
        </div>
      )}
    </div>
  );
}
