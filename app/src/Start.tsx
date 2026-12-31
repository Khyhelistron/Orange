// Start: one number, one line that grows with every match, one button.
import { AnimatePresence, motion } from "motion/react";
import { useEffect, useMemo, useState } from "react";
import StatusButton from "@/animata/button/status-button";
import { clock, cn } from "@/lib/utils";
import AwayList, { awayLine } from "./Away";
import DayChart, { hm, MATCH } from "./charts";
import { windowNext, windowNow } from "./Day";
import { DaySwitch, useDay } from "./days";
import type { Go } from "./main";
import BigNumber from "./Number";
import { BASE, CHARTS } from "./skin";
import { type Away, type Bot, call, change, type Key, type Msg, num, signed, t, useStore } from "./store";
import { Busy, Count, Icon, Pick, Pill, TextButton } from "./ui";
import { building, useBook, worn } from "./wardrobe";

/** Seconds left, counted down here between two messages from Rust. */
export function useLeft(sec: number | null) {
  const [left, set] = useState(sec);
  useEffect(() => {
    set(sec);
    if (sec === null) return;
    const t0 = Date.now(), id = setInterval(() => set(Math.max(0, sec - Math.floor((Date.now() - t0) / 1000))), 500);
    return () => clearInterval(id);
  }, [sec]);
  return left;
}

/** The results at the end that are all the same; the newest is last. */
export function streak(r: ("win" | "loss" | "draw")[]) { const k = r.at(-1); let n = 0; while (n < r.length && r.at(-1 - n) === k) n++; return { n, win: k === "win", loss: k === "loss" }; }
export const matchNo = (b: Bot, plus = 1) => (b.limit > 0 ? t("match_of", { a: Math.min(b.limit, b.session.matches + plus), b: b.limit }) : t("match_nth", { a: b.session.matches + plus }));
let shown: { k: string; n: number } | null = null; // the number only moves when it is new

export const trouble = (b: Bot) => (!b.running && b.phase === "stopped" ? (b.block?.text ?? b.error) : null);

const PAGE: Record<string, "bot"> = { no_bot: "bot" };
/** The one thing worth saying, with the one button that helps. */
function Note({ text, children }: { text: string; children?: React.ReactNode }) {
  return <motion.div initial={{ opacity: 0, y: 8 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0 }} className="ml-auto flex max-w-[min(38rem,52vw)] items-center gap-5 text-lg"><p className="text-pretty text-right leading-snug">{text}</p>{children}</motion.div>;
}

export default function Start({ b, go }: { b: Bot; go: Go }) {
  const problem = trouble(b);
  const { s } = useStore(), c = s!.settings;
  useBook();
  const home = (worn(c.skin) ?? BASE).home, act = (cmd: string, a = {}) => void call(cmd, { id: b.id, ...a });
  const { st, last, days, to } = useDay(b), other = st !== last;
  const left = useLeft(b.pause_left), off = useLeft(s!.off_in ?? null);
  const [away, setAway] = useState<Away | null>(null), [list, setList] = useState(false);
  useEffect(() => { let on = true; setAway(null); void call<Away | null>("away", { id: b.id }).then((x) => on && setAway(x ?? null)); return () => { on = false; }; }, [b.id]);
  // the second click of a double click must not hit the button that comes next
  const [held, hold] = useState(false);
  const start = (force: boolean) => { hold(true); setTimeout(() => hold(false), 700); act("bot_start", { force }); };

  // wins or trophies: the choice only appears once there is a number of trophies
  const known = (other ? st?.trophies.at(-1)?.v : st?.trophies_now ?? b.player?.trophies) ?? null, has = (last?.trophies_now ?? b.player?.trophies ?? null) !== null, view = has && c.home_view !== "wins" ? "trophies" : "wins", cups = view === "trophies";
  const of = st?.of_day, run = !cups && !other && home.big === "streak" && last?.recent.length ? streak(last.recent.map((r) => r.result)) : null;
  const trophies = cups ? known : null;
  const shows = cups ? trophies !== null : !!of?.matches;
  const rate = home.big === "rate" && !!of?.matches, [n, f] = (cups ? [trophies ?? 0, num] : run ? [run.n, num] : rate ? [of!.wins / of!.matches, (x: number) => num(x, { style: "percent" })] : [of?.balance ?? 0, signed]) as [number, (n: number) => string];
  // counted on from the number that stood here before, if it was the same kind of number
  const sort = `${b.id}${view}${run ? "run" : rate ? "rate" : ""}`, from = useMemo(() => (shown?.k === sort ? shown.n : null), [sort, n]);
  const rows = useMemo(() => new Map((st?.rows ?? st?.recent ?? []).filter((x) => x.date === st?.day).map((x) => [x.t, x])), [st]);
  // a match whose result nobody knows is in no sum, so it is in no drawing either
  const played = useMemo(() => st?.balance.filter((x) => rows.get(x.t)?.sure !== false) ?? [], [st, rows]);
  const series = useMemo(() => (!st ? [] : cups ? st.trophies.map((x) => x.v) : played.length ? [0, ...played.map((x) => x.v)] : []), [st, cups]);
  const id = `${b.id}:${view}:${st?.day}:${series.join()}`, chart = (!building() && c.home_chart) || home.chart;
  useEffect(() => { if (shows) shown = { k: sort, n }; }, [sort, n, shows]);
  const at = useMemo(() => {
    if (!st) return [];
    if (cups) return st.trophies.map((x) => { const d = new Date(x.ts * 1000); return d.getHours() * 3600 + d.getMinutes() * 60 + d.getSeconds(); });
    const ends = played.map((x) => x.t.split(":").reduce((a, n) => a * 60 + +n, 0));
    return ends.length ? [Math.max(0, ends[0] - MATCH), ...ends] : []; // the first one may have begun before midnight
  }, [st, cups]);
  const row = (i: number) => (cups ? undefined : rows.get(played[i]?.t)), open = (i: number) => { const r = row(i); return r && (() => go("matches", undefined, `${r.date} ${r.t}`)); };
  const label = (i: number) => { const r = row(i), d = series[i + 1] - series[i]; return `${r && r.sure !== false ? t(`res_${r.result}`, { a: r.crowns_own, b: r.crowns_enemy }) : cups ? signed(d) : t(d > 0 ? "one_win" : d < 0 ? "one_loss" : "one_draw")}, ${hm(at[i + 1])}`; };

  const busy = b.phase !== "stopped", limit = c.run_limit, plan = c.schedule;
  const runs = [0, 5, 10, 20, 50].map((n) => [n, n ? t("run_n", { n }) : t("run_on")] as const);
  // when a start now would end by itself
  const inside = windowNow(plan.windows), next = plan.enabled && !inside ? windowNext(plan.windows)?.[0] : undefined, end = plan.enabled ? inside?.[1] ?? "23:59" : c.stop_at;
  const seg = (on: boolean) => cn("rounded-pill px-3.5 py-1 transition-colors", on ? "bg-foreground/8 text-foreground" : "text-soft hover:text-foreground");
  const note: { key: string; text: string; button?: [Key, () => void] } | null = off !== null ? { key: "off", text: t("pc_off", { s: off }), button: ["pc_stay", () => void call("stay_on")] }
    : problem ? { key: "problem", text: t(problem), button: problem.k === "no_emulator" ? (b.id === s!.bots[0].id ? ["su_row", () => void call("setup_do", { what: "retry" })] : ["set_accounts", () => go("settings", "accounts")]) : PAGE[problem.k] ? ["nav_settings", () => go("settings", PAGE[problem.k])] : undefined }
    : b.deck_bad != null && b.deck_bad !== false ? { key: "deck", text: t("deck_other"), button: ["deck_take", () => act("deck_fix")] }
    : b.odd ? { key: "odd", text: t(b.odd as Msg) }
    : away && !busy ? { key: "away", text: awayLine(away), button: ["look_at", () => setList(true)] } : null;

  return (
    <div className="flex h-full flex-col gap-[7vh] overflow-hidden pb-9 pt-[max(104px,15vh)]">
      <div className="shrink-0 px-[6vw]">
        <div className={cn("items-center gap-x-[3vw] gap-y-4", !cups && of?.matches && home.counts ? "grid grid-cols-[1fr_auto_1fr]" : "flex flex-wrap")}>
          {shows ? <BigNumber n={n} f={f} from={from} how={home.count} className="big -ml-[.045em] w-fit -my-[.08em] text-[min(15.3vw,23vh)] leading-[1.16]" />
            : <p className="big max-w-[11em] text-[min(5.4vw,8vh)] leading-[1.04]">{st && t("no_matches")}</p>}
          {!cups && !!of?.matches && home.counts && <div className="grid gap-[1.1vh] text-[min(24px,2.1vw)] font-semibold tracking-[-.01em]">{(["win", "loss", "draw"] as const).map((k) => (k !== "draw" || of.draws > 0) && <Count key={k} kind={k} dot={["beads", "hours", "ring", "clock"].includes(chart)} n={k === "win" ? of.wins : k === "loss" ? of.losses : of.draws} />)}</div>}
          <div className="ml-auto flex items-center gap-3">
            {held || (!busy && !problem) ? (
              <div className="relative">
                <div inert={held} className="flex rounded-pill bg-primary text-on">
                  <StatusButton label={t(held ? "ph_starting" : "start_bot")} onClick={() => start(false)} className="h-18 rounded-r-none pl-10 pr-7 text-[22px]" />
                  <Pick bare label={t("how_many")} value={limit} options={runs} onPick={(n) => change({ run_limit: n })} className="h-18 w-16 rounded-l-none border-l-2 border-on/15 pr-1 hover:bg-primary-hover" />
                </div>
                {!held && (limit ? <p className="absolute inset-x-0 top-full mt-3 text-center text-[17px] font-medium text-soft">{t("stop_after", { n: limit })}</p>
                  : <TextButton onClick={() => go("settings", "time")} className="absolute inset-x-0 top-full mx-auto mt-3 w-fit whitespace-nowrap text-[17px] font-medium">{next ? t("starts_at", { at: next }) : t("plays_to", { end })}</TextButton>)}
              </div>
            ) : !busy ? <StatusButton label={t(b.block ? "anyway" : "start_bot")} onClick={() => start(!!b.block)} className="h-18 px-12 text-[22px]" /> : (
              <>
                {b.running && <StatusButton tone={b.pause ? "main" : "soft"} icon={<Icon n={b.pause ? "play" : "pause"} />} label={t(b.pause ? "resume" : "pause")} onClick={() => act("bot_pause", { on: !b.pause })} className="h-14 pl-7 pr-8 text-lg" />}
                <StatusButton tone="soft" icon={<Icon n="stop" className="size-4.5" />} label={t("stop_now")} onClick={() => act("bot_stop", { graceful: false })} className="h-14 pl-7 pr-8 text-lg text-stop" />
              </>
            )}
          </div>
        </div>
        <div className={cn("flex min-h-9 flex-wrap items-center justify-between gap-x-8 gap-y-3 text-lg font-semibold", shows ? "mt-1" : "mt-5")}>
          {(shows || has) && (
            <div className={cn("flex items-center gap-4", has ? "-ml-3.5" : (st?.days.length ?? 0) > 1 && "-ml-2")}>
              {has && <div className="flex gap-1">{(["wins", "trophies"] as const).map((v) => <button key={v} type="button" aria-pressed={v === view} onClick={() => change({ home_view: v })} className={seg(v === view)}>{t(v === "wins" ? "balance" : "trophies")}</button>)}</div>}
              {shows && st?.day && <DaySwitch st={st} days={days} to={to} />}
              {series.length > 1 && !building() && <Pick bare icon="chart" left label={t("sk_chart")} value={chart} options={CHARTS.map((k) => [k, t(`sk_c_${k}`)] as const)} onPick={(k) => change({ home_chart: k === home.chart ? "" : k })} className="size-9 text-soft hover:bg-foreground/8 hover:text-foreground" />}
              {run && <p className="text-soft">{t(run.win ? "in_row_win" : run.loss ? "in_row_loss" : "in_row_draw", { n: run.n })}</p>}
            </div>
          )}
          <AnimatePresence mode="popLayout" initial={false}>
            {busy ? (
              <motion.p key="phase" initial={{ opacity: 0, y: 10 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0 }} className="ml-auto flex items-center gap-3.5 text-[22px] font-bold tracking-[-.01em]">
                <Busy />
                {t(`ph_${b.phase}` as Key)}{left !== null && b.phase === "paused" ? `, ${t("back_in", { t: clock(left) })}` : b.running ? `, ${matchNo(b)}` : ""}
              </motion.p>
            ) : note && <Note key={note.key} text={note.text}>{note.button && <Pill onClick={note.button[1]}>{t(note.button[0])}</Pill>}</Note>}
          </AnimatePresence>
        </div>
      </div>
      {series.length > 1 && chart !== "none" && <DayChart key={`${chart}${view}`} kind={chart} enter={home.enter} v={series} at={at} id={id} open={open} label={label} />}
      <AnimatePresence>{list && away && <AwayList a={away} go={go} close={() => { setList(false); setAway(null); void call("away_seen", { id: b.id }); }} />}</AnimatePresence>
    </div>
  );
}
