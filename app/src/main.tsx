import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { AnimatePresence, MotionConfig, motion, useReducedMotion } from "motion/react";
import { Component, type ReactNode, useEffect, useLayoutEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import { cn } from "@/lib/utils";
import Match from "./Match";
import Matches from "./Matches";
import Mini from "./Mini";
import Find from "./Find";
import Settings, { type Mark, type Tab } from "./Settings";
import Start, { trouble } from "./Start";
import Back from "./Back";
import { Head, PAGES } from "./Head";
import Skins, { takeFile } from "./Skins";
import { building, load, loadSkins, SHIPPED, skinOf, useBook, useLook, worn } from "./wardrobe";
import { look, type Look } from "./skin";
import { call, change, connect, type Key, lang, locked, said, say, showAccount, spoken, state, t, undo, useBot, useStore } from "./store";
import "./style.css";
import { Setup } from "./Setup";
import Login from "./Login";
import { pageMove } from "./moves";
import { pace, useInMatch } from "./Party";

export type Go = (page: Page, tab?: Tab, match?: string, row?: Key) => void;
export type Page = "start" | "matches" | "skins" | "settings";

function WindowButtons({ mini }: { mini?: () => void }) {
  const w = getCurrentWindow();
  const b = (label: Key, d: string, run: () => void, close = false) => (
    <button type="button" aria-label={t(label)} title={label === "mini_on" ? t(label) : undefined} onClick={run} className={cn("grid h-8 w-11 place-items-center text-soft transition-colors hover:text-foreground", close ? "hover:bg-[#e5342a] hover:text-white" : "hover:bg-foreground/8")}>
      <svg viewBox="0 0 10 10" className="size-2.5" fill="none" stroke="currentColor" aria-hidden><path d={d} /></svg>
    </button>
  );
  return <div className="absolute right-0 top-0 z-30 flex">{mini && b("mini_on", "M.5 1.5h9v7h-9zM5.500 5h2.500v1.500H5.500z", mini)}{b("minimize", "M0 5h10", () => void w.minimize())}{b("maximize", "M.5.5h9v9h-9z", () => void w.toggleMaximize())}{b("close", "M0 0l10 10M10 0L0 10", () => void w.close(), true)}</div>;
}

/** A page that cannot be drawn takes nothing else with it: the way to the others and out of the window stays. */
class Safe extends Component<{ bad: () => void; children: ReactNode }> {
  state = { bad: false };
  static getDerivedStateFromError() { return { bad: true }; }
  componentDidCatch() { this.props.bad(); }
  render() { return this.state.bad ? <p className="big grid h-full max-w-[14em] content-center px-[6vw] text-[min(4.4vw,6.6vh)]">{t("page_bad")}</p> : this.props.children; }
}
/** Where the way out of a problem lies. */
const HELP: Record<string, [Key, (go: Go) => void]> = {
  no_bot: ["su_row", () => void call("setup_do", { what: "retry" })], no_emulator: ["su_row", () => void call("setup_do", { what: "retry" })],
  no_key: ["set_accounts", (go) => go("settings", "accounts")], bad_key: ["set_accounts", (go) => go("settings", "accounts")], bad_tag: ["set_accounts", (go) => go("settings", "accounts")], start_failed: ["logs", () => void call("open", { what: "logs", id: "1" })],
};
/** One message at a time. It leaves after a while, but not under the mouse. `known` already stands on the page, so it is not said twice. */
function Toasts({ known, go }: { known: string; go: Go }) {
  const { toasts, iid } = useStore(), now = toasts[0], text = now ? spoken(now) : "", more = toasts.length > 1, [held, hold] = useState(false), help = now && !now.act && HELP[now.text.k], since = useRef(0);
  // the help for another account stands on its own page
  const other = now?.iid && now.iid !== iid ? now.iid : "", act = now?.act ?? (help && (other ? (["look_at", () => { void showAccount(other); go("start"); }] as const) : ([help[0], () => help[1](go)] as const)));
  // what was said while the page for signing in stood here is old news afterwards
  useEffect(() => { for (const x of toasts) if (Date.now() - x.at > 8000) said(x.n); }, []);
  useEffect(() => { since.current = Date.now(); }, [now?.n]);
  useEffect(() => {
    if (!now) return;
    if (text === known) { said(now.n); return; }
    if (held) return;
    const id = setTimeout(() => said(now.n), Math.max(300, (more ? 2200 : act ? 9000 : 5000) - (Date.now() - since.current)));
    return () => clearTimeout(id);
  }, [now?.n, more, held, known]);
  return (
    <div role="status" className="pointer-events-none absolute inset-x-0 bottom-9 z-50 flex justify-center">
      <AnimatePresence mode="wait">
        {now && text !== known && (
          <motion.div key={now.n} onPointerEnter={() => hold(true)} onPointerLeave={() => hold(false)} initial={{ opacity: 0, y: 24, scale: 0.96 }} animate={{ opacity: 1, y: 0, scale: 1 }} exit={{ opacity: 0, y: 12, transition: { duration: 0.12 } }} transition={{ type: "spring", stiffness: 420, damping: 32 }} className="pointer-events-auto flex max-w-[80vw] items-center gap-4 rounded-[min(var(--pill),1.75rem)] bg-foreground px-6 py-3 font-semibold text-background shadow-card">
            <p className="text-pretty">{text}</p>
            {act && <button type="button" onClick={() => { said(now.n); hold(false); act[1](); }} className="-my-1 -mr-2.5 shrink-0 rounded-pill bg-background/15 px-4 py-1.5 hover:bg-background/25 active:scale-97">{t(act[0])}</button>}
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}

/** A skin file over the window: say that it may be dropped. */
function Drop() {
  const [over, setOver] = useState(false), left = useRef(0);
  useEffect(() => {
    const has = (e: DragEvent) => !!e.dataTransfer?.types.includes("Files");
    const on = (e: DragEvent) => { if (!has(e)) return; e.preventDefault(); e.dataTransfer!.dropEffect = "copy"; clearTimeout(left.current); setOver(true); }, off = () => { left.current = window.setTimeout(() => setOver(false), 60); };
    const drop = (e: DragEvent) => { if (!has(e)) return; e.preventDefault(); setOver(false); const f = e.dataTransfer!.files[0]; if (f) void takeFile(f, { x: e.clientX, y: e.clientY }); };
    addEventListener("dragover", on); addEventListener("dragleave", off); addEventListener("drop", drop);
    return () => { removeEventListener("dragover", on); removeEventListener("dragleave", off); removeEventListener("drop", drop); };
  }, []);
  return <AnimatePresence>{over && <motion.div initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }} transition={{ duration: 0.12 }} className="pointer-events-none absolute inset-3 z-50 grid place-items-center rounded-2xl border-3 border-dashed border-primary bg-background/85"><p className="big text-[min(4.6vw,7vh)]">{t("sk_drop")}</p></motion.div>}</AnimatePresence>;
}
const dress = (l: Look) => { const e = document.documentElement; for (const [k, v] of Object.entries(l.vars)) e.style.setProperty(k, v); e.classList.toggle("dark", l.dark); e.style.colorScheme = l.dark ? "dark" : "light"; };
/** The skin of the window, on its outermost element. */
function useSkin() {
  const { s } = useStore(), book = useBook(), set = s!.settings, skin = worn(set.skin), [night, setNight] = useState(() => matchMedia("(prefers-color-scheme: dark)").matches);
  useEffect(() => { const m = matchMedia("(prefers-color-scheme: dark)"), f = () => setNight(m.matches); m.addEventListener("change", f); return () => m.removeEventListener("change", f); }, []);
  const l = useLook(skin, book.dark ?? (set.theme === "dark" || (set.theme === "system" && night)));
  useEffect(() => { void load(skin); }, [skin]);
  useLayoutEffect(() => dress(l), [l]);
  return { skin, l };
}

function App() {
  const { s, door } = useStore(), b = useBot(), still = useReducedMotion() ?? false;
  const [page, setPage] = useState<Page>("start"), [tab, setTab] = useState<Tab>("bot");
  const [match, setMatch] = useState<string | null>(null), [mini, setMini] = useState(false), [mark, setMark] = useState<Mark>(null), [find, setFind] = useState(false);
  // the page goes, the window changes, the other page comes: nobody sees the one in the size of the other
  const view = (k: Keyframe[], ms: number) => (still ? [] : [...document.querySelectorAll("#root > div > :not(:first-child)")].map((e) => e.animate(k, { duration: ms / pace(), fill: "both", easing: "ease-out" })));
  const small = async (on: boolean) => {
    const gone = view([{ opacity: 1 }, { opacity: 0 }], 90); await Promise.all(gone.map((a) => a.finished.catch(() => 0)));
    await call("mini", { on }); setMini(on);
    requestAnimationFrame(() => { gone.forEach((a) => a.cancel()); for (const a of view([{ opacity: 0, transform: "translateY(6px)" }, { opacity: 1, transform: "none" }], 140)) a.onfinish = () => a.cancel(); });
  };
  // the chord that works in all of Windows
  const chord = useRef(() => {}); chord.current = () => { if (!s!.setup.on && !locked(s!) && !door) void small(!mini); };
  useEffect(() => { const off = listen("mini", () => chord.current()); return () => void off.then((f) => f()); }, []);
  const go: Go = (p, x, m, k) => { if (x) setTab(x); setMark(k ? { k, n: Date.now() } : null); setMatch(m ?? null); setPage(p); };
  useEffect(() => {
    const key = (e: KeyboardEvent) => { const p = e.ctrlKey && !e.altKey && !e.shiftKey && PAGES[+e.key - 1]; if (p) { e.preventDefault(); go(p[0]); }
      if (!e.ctrlKey || e.altKey || e.shiftKey || state().setup.on) return;
      if (e.key === "k" || e.key === "f") { e.preventDefault(); setFind(true); }
      // text fields and the kit take back their own changes
      if (e.key === "z" && !building() && !(e.target instanceof HTMLInputElement && e.target.type !== "range" && e.target.type !== "checkbox")) { e.preventDefault(); undo(); }
    };
    addEventListener("keydown", key);
    return () => removeEventListener("keydown", key);
  }, []);
  const old = s!.login?.required && s!.login.ok && s!.login.old;
  // whether the new one can be had right here is known a few seconds later
  const here = !!s?.update?.version;
  useEffect(() => { if (!old) return; const id = setTimeout(() => say({ k: here ? "upd_old" : "login_old" }), here ? 0 : 6000); return () => clearTimeout(id); }, [old, here]);
  const set = s!.settings, setup = s!.setup, playing = useInMatch(b), { skin, l } = useSkin();
  const inMatch = page === "start" && playing;
  const index = PAGES.findIndex(([p]) => p === page), was = useRef(index), way = useRef(1);
  if (was.current !== index) { way.current = index > was.current ? 1 : -1; was.current = index; }
  useEffect(() => { document.documentElement.lang = lang(); }, [set.lang]);

  if (mini) return <div className="relative h-full text-foreground"><Back s={skin} l={l} /><div className="relative h-full"><Mini b={b} big={() => void small(false)} /></div></div>;
  if (locked(s!) || door) return <div className="relative h-full text-foreground"><Back s={skin} l={l} /><Login /><WindowButtons /></div>;
  return (
    <div className="relative h-full text-foreground">
      <Back s={skin} l={l} turn={index} />
      <AnimatePresence mode="wait" initial={false} custom={way.current}>
        <motion.main key={setup.on ? "setup" : inMatch ? "match" : page} custom={way.current} {...pageMove(skin.move, still)} inert={find} className="absolute inset-0">
          <Safe key={page} bad={() => setTab("bot")}>{setup.on ? <Setup /> : inMatch || page === "start" || page === "matches" ? <div className="h-full overflow-x-hidden overflow-y-auto"><div className="relative h-full min-h-[590px]">{inMatch ? <Match b={b} /> : page === "start" ? <Start b={b} go={go} /> : <Matches key={match} b={b} first={match} />}</div></div> : page === "skins" ? <Skins /> : <Settings tab={tab} setTab={(x) => { setMark(null); setTab(x); }} mark={mark} find={() => setFind(true)} />}</Safe>
        </motion.main>
      </AnimatePresence>
      <Head page={page} go={go} />
      <WindowButtons mini={() => void small(true)} />
      <AnimatePresence>{find && !setup.on && <Find b={b} go={go} close={() => setFind(false)} mini={() => void small(true)} />}</AnimatePresence>
      <Toasts go={go} known={page === "start" && trouble(b) ? t(trouble(b)!) : ""} />
      {!setup.on && <Drop />}
    </div>
  );
}

/** Another skin every day or at every start, if the user wants that: own ones and shipped ones in turn. */
function turnSkin(own: string[]) {
  const c = state().settings, all = [...SHIPPED.map((s) => s.id), ...own], today = Math.floor((Date.now() - new Date().getTimezoneOffset() * 60000) / 864e5);
  if (c.skin_turn === "day" && localStorage.getItem("skin-day") !== String(today)) { localStorage.setItem("skin-day", String(today)); change({ skin: all[today % all.length] }); }
  if (c.skin_turn === "start") { const rest = all.filter((x) => x !== c.skin); change({ skin: rest[Math.floor(Math.random() * rest.length)] }); }
}
await connect();
const mine = await loadSkins();
turnSkin(mine.map((x) => x.id));
// a file dropped anywhere else must not lead the window away
for (const e of ["dragover", "drop"]) addEventListener(e, (x) => x.preventDefault());
await Promise.race([load(skinOf(state().settings.skin)), new Promise((r) => setTimeout(r, 800))]);
// before the first picture: the opening act is drawn in the colour that stands here
{ const c = state().settings; dress(look(worn(c.skin), c.theme === "dark" || (c.theme === "system" && matchMedia("(prefers-color-scheme: dark)").matches))); }
createRoot(document.getElementById("root")!).render(<MotionConfig reducedMotion="user"><App /></MotionConfig>);
if (!(await call<boolean>("ready", { ratio: devicePixelRatio }))) requestAnimationFrame(() => { const w = getCurrentWindow(); void w.show().then(() => w.setFocus()); });
