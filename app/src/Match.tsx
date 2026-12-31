// The running match as a scoreboard: both sides with their crowns and the clock between them, below it every tower. What the bot has not seen yet is left out.
import { AnimatePresence, motion, useReducedMotion } from "motion/react";
import { memo, useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import StatusButton from "@/animata/button/status-button";
import { clamp, clock, cn } from "@/lib/utils";
import { OUT, pace, spring, useEnd } from "./Party";
import { matchNo } from "./Start";
import { type Bot, call, type Key, type Live, num, type Row, t, useLive } from "./store";
import { Busy, Icon, Pick } from "./ui";

const TOWERS: Key[] = ["tower_left", "tower_king", "tower_right"];
const BIG = "text-[min(11.4vw,17.2vh)]";
/** Something that gives way for a moment and springs back. */
const bump = (e: Element | null | undefined, by = 1.15) => void e?.animate({ transform: ["scale(1)", `scale(${by})`, "scale(1)"], offset: [0, 0.3, 1], easing: ["cubic-bezier(.22,1,.36,1)", "cubic-bezier(.34,1.4,.64,1)"] }, { duration: 420 / pace() });
/** The crowns of one side, one for every tower taken. `from`: the tower whose crown flies over; the number waits until it has landed. `all`: three crowns stand there instead of the number. */
const Crowns = memo(function Crowns({ name, n, own, from, all }: { name: string; n: number; own?: boolean; from?: () => Element | null; all?: boolean }) {
  const [shown, show] = useState(n), root = useRef<HTMLParagraphElement>(null), still = useReducedMotion();
  useEffect(() => {
    const home = root.current?.querySelector<HTMLElement>(".crown"), at = n > shown && !still && !document.hidden ? from?.() : null;
    if (!home || !at) { if (n > shown && !still) bump(home); show(n); return; }
    const a = at.getBoundingClientRect(), b = home.getBoundingClientRect(), k = b.width / home.offsetWidth || 1, x = (a.left + a.width / 2 - b.left - b.width / 2) / k, y = (a.top + a.height / 2 - b.top - b.height / 2) / k, N = 18;
    const fly = home.cloneNode(true) as HTMLElement; fly.firstElementChild!.classList.remove("opacity-25"); fly.style.cssText = "position:absolute;z-index:10;pointer-events:none"; fly.style.left = `${home.getBoundingClientRect().left / k - root.current!.getBoundingClientRect().left / k}px`; root.current!.append(fly);
    const run = fly.animate(Array.from({ length: N + 1 }, (_, i) => { const s = i / N, e = s * s * (3 - 2 * s), up = 4 * s * (1 - s); return { transform: `translate(${(x * (1 - e)).toFixed(1)}px,${(y * (1 - e) - up * 46).toFixed(1)}px) rotate(${(-14 * up).toFixed(1)}deg) scale(${(0.34 + 0.66 * e).toFixed(3)})`, opacity: Math.min(1, s * 8) }; }), { duration: 560 / pace(), fill: "both" });
    const land = () => { fly.remove(); show(n); bump(home, 1.22); }; run.onfinish = land;
    return () => { run.onfinish = null; run.cancel(); fly.remove(); };
  }, [n]);
  const one = still ? false : { transform: "translateY(-0.28em)", opacity: 0 };
  return (
    <p ref={root} role="img" aria-label={`${name}: ${n}`} className={cn("big relative flex items-center self-center gap-[.13em] leading-[.8] tracking-[-.04em]", BIG, own ? "text-primary" : "flex-row-reverse text-foe")}>
      {all ? [0, 1, 2].map((i) => <motion.span key={`c${i}`} initial={still ? false : { transform: "translateY(0.12em) scale(0.2)", opacity: 0 }} animate={{ transform: "translateY(0em) scale(1)", opacity: 1 }} transition={{ ...spring(420, 20), delay: (0.03 + i * 0.12) / pace() }} className="-mr-[.04em]"><Icon n="crown" className="size-[.62em]" /></motion.span>) : <>
        <span className={cn("relative", shown === 1 && "-mx-[.075em]")}><AnimatePresence mode="popLayout" initial={false}><motion.span key={shown} initial={one} animate={{ transform: "translateY(0em)", opacity: 1 }} exit={still ? { opacity: 0, transition: { duration: 0 } } : { transform: "translateY(0.28em)", opacity: 0 }} transition={spring(340, 22)} className="inline-block">{shown}</motion.span></AnimatePresence></span>
        <span className="crown"><Icon n="crown" className={cn("size-[.62em]", !shown && "opacity-25")} /></span>
      </>}
    </p>
  );
});

/** What came out of it, where the clock was. As big as there is room between the crowns. */
function Word({ row }: { row: Row }) {
  const box = useRef<HTMLDivElement>(null), still = useReducedMotion(), win = row.result === "win", sure = row.sure !== false;
  useLayoutEffect(() => {
    const word = box.current!.firstElementChild as HTMLElement, cell = box.current!.parentElement!, all = cell.parentElement!, side = (e: Element | null) => { const r = [...(e?.firstElementChild?.children ?? [])].map((c) => c.getBoundingClientRect()); return Math.max(...r.map((x) => x.right)) - Math.min(...r.map((x) => x.left)); };
    const k = all.getBoundingClientRect().width / all.offsetWidth || 1, wide = Math.max(side(cell.previousElementSibling), side(cell.nextElementSibling)) / k, em = parseFloat(getComputedStyle(word).fontSize), room = all.offsetWidth - 2 * wide - 1.3 * em;
    if (word.offsetWidth > room) word.style.fontSize = `${(em * room) / word.offsetWidth}px`;
  }, []);
  return (
    <div ref={box} role="status" className="absolute inset-0 flex items-center justify-center">
      <motion.p initial={still ? false : win ? { transform: "translateY(24%) scale(0.86)", opacity: 0 } : { opacity: 0 }} animate={win ? { transform: "translateY(0%) scale(1)", opacity: 1 } : { opacity: 1 }} transition={win ? { ...spring(340, 20), delay: 0.11 / pace(), opacity: { duration: 0.14 / pace(), delay: 0.11 / pace() } } : { duration: 0.2 / pace(), delay: 0.11 / pace(), ease: OUT }} className={cn("big whitespace-nowrap leading-none", BIG, win && sure && "text-primary")}>{t(sure ? `sk_e_${row.result}` as Key : "res_open")}</motion.p>
    </div>
  );
}

/** Time left, with a round colon that suits the round shapes around it. */
/** With unequal crowns the match is over at 0:00; its last lines must not show an overtime. A misread crown is forgiven after five seconds. */
const isOver = ({ k, cr }: Live) => k >= (cr && cr[0] !== cr[1] ? 3700 : 3600);
export function Clock({ live, className }: { live: Live; className?: string }) {
  const [min, sec] = clock(Math.max(0, (isOver(live) ? 300 : 180) - live.k / 20)).split(":");
  return <p aria-label={`${min}:${sec}`} className={cn("big leading-[.8] tracking-[0]", min === "1" && "-translate-x-[.05em]", className)}>{min}<span aria-hidden className={cn("relative mr-[.075em] inline-block h-[.7em] w-[.15em]", min === "1" ? "ml-[.01em]" : "ml-[.075em]")}><i className="absolute inset-x-0 top-[.12em] h-[.15em] rounded-pill bg-current" /><i className="absolute inset-x-0 bottom-[.12em] h-[.15em] rounded-pill bg-current" /></span>{sec}</p>;
}
/** Ten pieces; the one that is still filling is pale. */
export const Elixir = ({ e, className }: { e: number; className?: string }) => <div role="meter" aria-label={t("elixir")} aria-valuemin={0} aria-valuemax={10} aria-valuenow={e} className={cn("flex overflow-hidden rounded-pill", className)}>{Array.from({ length: 10 }, (_, i) => <div key={i} className="flex-1 overflow-hidden rounded-[4px] bg-foreground/10"><div className={cn("h-full bg-elixir", i + 1 > e && "opacity-35")} style={{ transform: `translateX(${((clamp(e - i) - 1) * 100).toFixed(1)}%)` }} /></div>)}</div>;
/** What is left of a tower. When it falls the rest runs out, then the bar goes flat. */
export const Bar = ({ hp, own, at, className }: { hp: number; own: boolean; at?: number; className?: string }) => <div data-tower={at} className={cn("bar", !own && "foe", hp <= 0 && "down", className)}><i style={{ transform: `translateX(${((own ? 1 : -1) * (Math.max(hp && 0.01, clamp(hp)) - 1) * 100).toFixed(1)}%)` }} /></div>;
const share = (hp: number | null) => (hp ? num(Math.max(0.01, hp), { style: "percent" }) : hp === 0 && <span className="fallen inline-block">{t("destroyed")}</span>);
const VALUE = "whitespace-nowrap text-[22px] font-bold tracking-[-.02em]";
/** One line of the comparison: every bar begins at the outer edge below its side, the numbers meet at the name between them. */
const Line = ({ children }: { children: React.ReactNode }) => <div className="grid min-h-8 grid-cols-[1fr_8.4rem_10rem_8.4rem_1fr] items-baseline text-xl font-semibold">{children}</div>;
const Tower = memo(function Tower({ name, own, enemy, at }: { name: Key; own: number | null; enemy: number | null; at: number }) {
  if (own == null && enemy == null) return null;
  const bar = (hp: number | null, mine: boolean) => (hp === null ? <i /> : <Bar hp={hp} own={mine} at={mine ? at : at + 3} className="h-6 self-center" />);
  return <Line>{bar(own, true)}<span className={cn(VALUE, "pl-4")}>{share(own)}</span><span className="text-center text-soft">{t(name)}</span><span className={cn(VALUE, "pr-4 text-right")}>{share(enemy)}</span>{bar(enemy, false)}</Line>;
});

/** Seconds without a new line, from eight on: then the picture stands still. */
function useSilence(at: number | undefined) {
  const [s, set] = useState(0);
  useEffect(() => { set(0); if (!at) return; const id = setInterval(() => { const n = Math.floor((Date.now() - at) / 1000); if (n >= 8) set(n); }, 1000); return () => clearInterval(id); }, [at]);
  return s;
}
/** Giving up a match is asked once more; a double click is no answer. */
export function useAsk(yes: () => void) {
  const [at, set] = useState(0);
  useEffect(() => { if (!at) return; const id = setTimeout(set, 3000, 0); return () => clearTimeout(id); }, [at]);
  return [at > 0, () => { const now = Date.now(); if (!at) set(now); else if (now - at > 450) { set(0); yes(); } }] as const;
}

/** What can be done. Not drawn again for every line of the match. `asks`: it is still running. */
const Controls = memo(function Controls({ b, asks }: { b: Bot; asks: boolean }) {
  const act = (cmd: string, a = {}) => void call(cmd, { id: b.id, ...a }), stopping = b.phase === "stopping", [sure, stop] = useAsk(() => act("bot_stop", { graceful: false }));
  return (
    <div className="mt-auto flex items-center gap-3">
      <StatusButton tone={b.pause ? "main" : "ink"} icon={<Icon n={b.pause ? "play" : "pause"} />} label={t(!b.pause ? "pause" : b.phase === "paused" ? "resume" : "play_on")} onClick={() => act("bot_pause", { on: !b.pause })} className="h-14 pl-7 pr-8 text-lg" />
      <div className="flat flex rounded-pill">
        <StatusButton tone="soft" busy={stopping} icon={stopping ? <Busy /> : <Icon n="flag" />} label={t(!stopping ? "stop_bot" : b.then ? `then_${b.then}_on` : "stops_after")} onClick={() => act("bot_stop", { graceful: true })} className="h-14 rounded-r-none bg-transparent pl-7 pr-4 text-lg shadow-none" />
        <Pick bare label={t("then")} value={stopping ? b.then ?? "" : "go"} options={[...(stopping ? [["go", t("then_go")] as const] : []), ...(["", "pc", "mumu"] as const).map((k) => [k, t(k ? `then_${k}` : "then_none")] as const)]} onPick={(k) => act("stop_after", { n: k === "go" ? -1 : 0, then: k === "go" ? "" : k })} className="h-14 w-12 rounded-l-none pr-1 text-soft hover:text-foreground" />
      </div>
      <StatusButton tone="soft" icon={<Icon n="stop" className="size-4.5" />} label={t(sure ? "give_up" : "stop_now")} onClick={asks ? stop : () => act("bot_stop", { graceful: false })} className={cn("ml-auto h-14 pl-7 pr-8 text-lg", sure ? "bg-stop text-background hover:bg-stop" : "text-stop")} />
    </div>
  );
});

/** `live`: what stands there as long as no match of this account says anything (the kit shows one). */
export default function Match({ b, live: shown = null }: { b: Bot; live?: Live | null }) {
  const now = useLive(b.id), end = useEnd(b.id), live = end?.live ?? now ?? shown, row = end?.row ?? null;
  const over = !!live && isOver(live), e = live?.e ?? null, tw = live?.tw ?? [], silent = useSilence(end ? undefined : now?.at), pale = cn("transition-opacity duration-300", silent > 0 && "opacity-40");
  const board = useRef<HTMLDivElement>(null), waited = useRef(!live), label = useRef(""), was = useRef(tw), fell = useRef({ i: -1, at: 0 });
  // the next match is not this one: the label stays as it was until the result has been seen
  if (!end) label.current = matchNo(b);
  for (let i = 3; i < 6; i++) if (tw[i] === 0 && was.current[i] !== 0 && was.current.length) fell.current = { i, at: Date.now() };
  was.current = tw;
  const from = useCallback(() => (Date.now() - fell.current.at < 3000 ? board.current?.querySelector(`[data-tower="${fell.current.i}"]`) ?? null : null), []);
  const king = tw[1] != null || tw[4] != null, cr = row ? [row.crowns_own, row.crowns_enemy] : live?.cr ?? [0, 0];
  return (
    <div className="flex h-full flex-col px-[6vw] pb-[6.5vh] pt-[13vh]">
      {live ? (
        <div ref={board} className={cn("my-auto", waited.current && "begin")}>
          <div className="grid grid-cols-[1fr_auto_1fr] items-baseline gap-y-[2.6vh] text-2xl font-bold tracking-[-.02em]">
            <p className="own">{t("you")}</p><p className={cn("text-center text-xl font-semibold tracking-normal", silent ? "text-foreground" : "text-soft")}>{end ? label.current : silent ? t("no_picture", { s: silent }) : b.pause ? t(b.phase === "paused" ? "ph_paused" : "tg_pause") : over ? t("overtime") : label.current}</p><p className="other text-right">{t("opponent")}</p>
            <div className="own self-center"><Crowns own name={t("you")} n={cr[0]} from={from} all={!!row && row.result === "win" && row.crowns_own >= 3} /></div>
            <div className="middle relative self-center"><div className={cn(row ? "leave" : pale)}><Clock live={live} className={BIG} /></div>{row && <Word row={row} />}</div>
            <div className="other self-center"><Crowns name={t("opponent")} n={cr[1]} /></div>
          </div>
          <div className={cn(pale, king ? "mt-[5vh] space-y-[1.8vh]" : "mt-[7.5vh] space-y-[3.8vh]")}>
            {TOWERS.map((n, i) => <Tower key={n} name={n} at={i} own={tw[i] ?? null} enemy={tw[i + 3] ?? null} />)}
            {e !== null && (
              <div className={king ? "pt-[1.4vh]" : "pt-[1.8vh]"}>
                <Line><Elixir e={e} className="h-6 gap-1 self-center" /><span className={cn(VALUE, "pl-4")}>{Math.floor(e)}</span><span className="text-center text-soft">{t("elixir")}</span></Line>
              </div>
            )}
          </div>
        </div>
      ) : (
        <div className="mt-[8vh]">
          <p className="big text-[min(6.3vw,9.5vh)]">{t("ph_match")}</p>
        </div>
      )}
      <Controls b={b} asks={!end} />
    </div>
  );
}
