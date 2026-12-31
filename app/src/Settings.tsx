// Settings: six short pages. Every change is stored at once. Each setting is a component of its own: the pages put them together, the quick search (Find.tsx) shows the same ones.
import { AnimatePresence, motion } from "motion/react";
import { type ReactNode, useEffect, useRef, useState } from "react";
import ToggleSwitch from "@/animata/inputs/toggle-switch";
import FluidTabs from "@/animata/navigation/fluid-tabs";
import { cn } from "@/lib/utils";
import { type Account, call, change, type Key, LANGS, lang, type Msg, num, say, type Settings as Set, sound, t, undoable, useBot, useStore } from "./store";
import { KeySteps, TagField } from "./Account";
import Profile, { SignedIn } from "./Profile";
import Day, { span } from "./Day";
import { Bug } from "./Bug";
import Plans from "./Plans";
import { Field, Group, Icon, Pick, Pill, Qr, Row, Slider, Stepper, TextButton, Time } from "./ui";

const TABS = ["bot", "time", "limits", "accounts", "phone", "app", "me"] as const;
export type Tab = (typeof TABS)[number];
export type Item = { k: Key; tab: Tab; El: () => ReactNode };
/** What the quick search can find. */
export const ITEMS: Item[] = [];
const item = (tab: Tab, k: Key, El: () => ReactNode) => { ITEMS.push({ k, tab, El }); return El; };
const useSet = () => useStore().s!.settings;
type Patch = Record<string, unknown>;
const toggle = (tab: Tab, k: Key, get: (c: Set) => boolean, set: (v: boolean) => Patch, hint?: Key) => item(tab, k, () => { const c = useSet(); return <Row k={k} hint={hint && t(hint)}><ToggleSwitch label={t(k)} checked={get(c)} onChange={(v) => change(set(v))} /></Row>; });
type Num = { min?: number; max?: number; step?: number; unit?: string; from?: number; off?: (c: Set) => boolean; hint?: () => string | undefined };
const amount = (tab: Tab, k: Key, get: (c: Set) => number, set: (v: number) => Patch, { off, hint, ...o }: Num = {}) => item(tab, k, () => { const c = useSet(); return <Row k={k} off={off?.(c)} hint={hint?.()}><Stepper label={t(k)} value={get(c)} max={50} {...o} onChange={(v) => change(set(v))} /></Row>; });
const button = (tab: Tab, k: Key, label: Key, run: (iid: string) => void) => item(tab, k, () => { const { iid } = useStore(); return <Row k={k}><Pill onClick={() => run(iid)}>{t(label)}</Pill></Row>; });

/** Two columns where there is room for them. */
const Cols = ({ children }: { children: [ReactNode, ReactNode] }) => <div className="grid items-start gap-x-[6vw] gap-y-10 min-[1040px]:grid-cols-2">{children.map((c, i) => <div key={i} className="min-w-0 space-y-10">{c}</div>)}</div>;

// ---------------------------------------------------------------- the bot
const Check = button("bot", "su_name", "check", () => void call("setup_do", { what: "retry" }));
const Record = toggle("bot", "record", (c) => c.record.enabled, (enabled) => ({ record: { enabled } }), "record_hint");
const Keep = amount("bot", "keep", (c) => c.record.keep, (keep) => ({ record: { keep } }), { min: 5, max: 200, step: 5 });
const KeepGb = amount("bot", "keep_gb", (c) => c.record.keep_gb, (keep_gb) => ({ record: { keep_gb } }), { min: 1, max: 100, unit: " GB" });
const KeepWins = item("bot", "keep_wins", () => { const r = useSet().record; return <Row k="keep_wins"><ToggleSwitch label={t("keep_wins")} checked={r.keep_wins} onChange={(keep_wins) => change({ record: { keep_wins } })} /></Row>; });
const Recovery = toggle("bot", "recovery", (c) => c.recovery.enabled, (enabled) => ({ recovery: { enabled } }));
const Awake = toggle("bot", "awake", (c) => c.keep_awake, (keep_awake) => ({ keep_awake }));
const Recorded = () => useSet().record.enabled && <><Keep /><KeepGb /><KeepWins /></>;
const BotTab = () => (
  <Cols>
    <Group name={t("g_run")}><Recovery /><Awake /><Check /></Group>
    <Group name={t("g_rec")}><Record /><Recorded /></Group>
  </Cols>
);

// ---------------------------------------------------------------- times
const setW = (windows: [string, string][]) => change({ schedule: { windows } });
/** A new window goes where the day is still free: two hours after the last one, or into the largest gap. */
function freeWindow(windows: [string, string][]): [string, string] {
  const text = (m: number) => `${String(Math.floor((m % 1440) / 60)).padStart(2, "0")}:${String(m % 60).padStart(2, "0")}`, all = windows.map(span).sort((a, b) => a.a - b.a);
  if (!all.length) return ["18:00", "22:00"];
  const gaps = all.map((w, i) => { const from = w.a + w.len, next = (all[i + 1]?.a ?? all[0].a + 1440); return { from, len: next - from }; }), g = gaps.toSorted((a, b) => b.len - a.len)[0];
  const rest = Math.floor(g.len / 15) * 15, lead = rest >= 240 ? 60 : 0, len = Math.max(15, Math.min(120, rest - 2 * lead));
  return [text(g.from + lead), text(g.from + lead + len)];
}
const Schedule = toggle("time", "schedule", (c) => c.schedule.enabled, (enabled) => ({ schedule: { enabled } }), "schedule_hint");
const StopAt = item("time", "stop_at", () => { const c = useSet(); return <Row k="stop_at"><Time label={t("stop_at")} value={c.stop_at} onSave={(stop_at) => change({ stop_at })} /></Row>; });
const BreakAfter = amount("time", "break_after", (c) => c.breaks.after_match_s, (after_match_s) => ({ breaks: { after_match_s } }), { max: 600, step: 10, unit: " s" });
const LongEvery = amount("time", "long_every", (c) => c.breaks.long_every, (long_every) => ({ breaks: { long_every } }), { from: 5 });
const LongMin = amount("time", "long_min", (c) => c.breaks.long_min, (long_min) => ({ breaks: { long_min } }), { min: 5, max: 180, step: 5, unit: " min", off: (c) => !c.breaks.long_every });
function TimeTab() {
  const s = useStore().s!, c = s.settings, { enabled, windows } = c.schedule, p = s.plan;
  return (
    <>
      <Cols>
        <Group name={t("g_times")}>
          <Schedule />
          <AnimatePresence initial={false} mode="popLayout">
            {enabled ? (
              <motion.div key="w" initial={{ opacity: 0, y: -8 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0 }}>
                {windows.map(([a, b], i) => (
                  <div key={i} className="flex min-h-16 items-center gap-3 border-b border-line">
                    <Time label={t("day_from")} value={a} onSave={(v) => setW(windows.map((w, j) => (j === i ? [v, w[1]] : w)))} /><span className="text-soft">–</span><Time label={t("day_to")} value={b} onSave={(v) => setW(windows.map((w, j) => (j === i ? [w[0], v] : w)))} />
                    <p className="ml-auto text-soft">{num(span([a, b]).len / 60, { style: "unit", unit: "hour", unitDisplay: "long", maximumFractionDigits: 2 })}</p>
                    {windows.length > 1 && <button type="button" aria-label={t("remove")} title={t("remove")} onClick={() => setW(windows.filter((_, j) => j !== i))} className="-mr-2.5 grid size-9 place-items-center rounded-pill text-soft hover:bg-foreground/8 hover:text-foreground"><Icon n="close" className="size-4" /></button>}
                  </div>
                ))}
                {windows.length < 6 && <TextButton onClick={() => setW([...windows, freeWindow(windows)])} className="mt-2 flex h-10 items-center gap-2"><Icon n="plus" className="size-4" />{t("add_window")}</TextButton>}
              </motion.div>
            ) : <motion.div key="s" initial={{ opacity: 0, y: -8 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0 }}><StopAt /></motion.div>}
          </AnimatePresence>
        </Group>
        <Group name={t("g_breaks")}><BreakAfter /><LongEvery /><LongMin /></Group>
      </Cols>
      <div className="mt-[5vh]">
        {!enabled && <h2 className="mb-5 text-2xl font-bold leading-tight tracking-[-.02em]">{t("day_now")}</h2>}
        <Day now={!enabled} windows={enabled ? windows : [["", c.stop_at]]} save={(w) => (enabled ? setW(w) : change({ stop_at: w[0][1] }))} />
        {enabled && p?.next && <div className="mt-5 flex items-center gap-5 text-lg font-medium"><p>{p.bad ? t("plan_bad", { at: p.next, why: t(p.bad) }) : t(p.checked ? "plan_ok" : "plan_next", { at: p.next })}</p><Pill onClick={() => void call(p.bad ? "setup_do" : "plan_check", p.bad ? { what: "retry" } : {})}>{t(p.bad ? "su_row" : "plan_check")}</Pill></div>}
      </div>
    </>
  );
}

// ---------------------------------------------------------------- limits
/** How far today has come, next to the limit it counts towards. */
const soFar = (get: (d: { matches: number; wins: number; balance: number; lost: number }) => number) => () => {
  const day = useStore().stats[useBot().id];
  if (!day?.is_today || !day.of_day.matches) return undefined;
  const lost = day.balance.length ? day.balance.length - 1 - day.balance.findLastIndex((x) => x.r !== "loss") : 0;
  return t("so_far", { n: Math.max(0, get({ ...day.of_day, lost })) });
};
const LimDaily = amount("limits", "lim_daily", (c) => c.schedule.daily_limit, (daily_limit) => ({ schedule: { daily_limit } }), { max: 200, step: 5, hint: soFar((d) => d.matches) });
const LimWins = amount("limits", "lim_wins", (c) => c.rules.win_goal, (win_goal) => ({ rules: { win_goal } }), { max: 100, hint: soFar((d) => d.wins) });
const LimStreak = amount("limits", "lim_streak", (c) => c.rules.loss_streak, (loss_streak) => ({ rules: { loss_streak } }), { max: 20, from: 3, hint: soFar((d) => d.lost) });
const LimBalance = amount("limits", "lim_balance", (c) => c.rules.balance, (balance) => ({ rules: { balance } }), { max: 30, from: 5, hint: soFar((d) => -d.balance) });
const noKey = (c: Set) => !c.trophies.api_key_set || !c.instances.some((a) => a.tag);
const LimTrophies = amount("limits", "lim_trophies", (c) => c.rules.trophy_goal, (trophy_goal) => ({ rules: { trophy_goal } }), { max: 1000, step: 25, off: noKey });
const LimLow = item("limits", "lim_low", () => { const { s, stats, iid } = useStore(), c = s!.settings, now = stats[iid]?.trophies_now; return <Row k="lim_low" off={noKey(c)}><Stepper label={t("lim_low")} value={c.trophies.min} max={20000} step={50} from={now ? Math.max(50, Math.floor(now / 50) * 50 - 100) : 5000} onChange={(min) => change({ trophies: { min } })} /></Row>; });
const Power = toggle("limits", "power", (c) => c.power.enabled, (enabled) => ({ power: { enabled } }));
const Battery = amount("limits", "battery", (c) => c.power.min_battery, (min_battery) => ({ power: { min_battery } }), { min: 5, max: 80, step: 5, unit: " %", off: (c) => !c.power.enabled });
const Heat = amount("limits", "heat", (c) => c.power.max_temp, (max_temp) => ({ power: { max_temp } }), { min: 35, max: 50, unit: " °C", off: (c) => !c.power.enabled });
function LimitsTab({ to }: { to: (tab: Tab) => void }) {
  const c = useSet();
  return (
    <Cols>
      <Group name={t("g_results")}><LimDaily /><LimWins /><LimStreak /><LimBalance /></Group>
      <>
        <Group name={t("trophies")}>{noKey(c) ? <Row k="su_tr"><Pill onClick={() => to("accounts")}>{t("connect")}</Pill></Row> : <><LimTrophies /><LimLow /></>}</Group>
        {c.instances.some((a) => a.adb_serial && phone(a.adb_serial)) && <Group name={t("g_phone")}><Power />{c.power.enabled && <><Battery /><Heat /></>}</Group>}
      </>
    </Cols>
  );
}

// ---------------------------------------------------------------- accounts
/** Devices of an emulator have an address on this PC; anything else is a real phone. */
const phone = (serial: string) => !/^(127\.0\.0\.1|localhost|emulator-)/.test(serial);
function AccountCard({ a, i, many, last }: { a: Account; i: number; many: boolean; last: boolean }) {
  const [devices, setDevices] = useState<string[]>([]), b = useStore().s!.bots.find((x) => x.id === a.id), name = a.name || t("account_n", { n: i + 1 });
  const set = (patch: Partial<Account>) => void call("account_set", { id: a.id, patch });
  useEffect(() => { void call<string[]>("devices", { id: a.id }).then((d) => d && setDevices(d)); }, [a.id]);
  const list = [...new Set([...devices, ...(a.adb_serial ? [a.adb_serial] : [])])];
  const gone = async () => { if (await call("account_remove", { id: a.id })) undoable({ k: "acc_gone", a: { n: name } }); };
  return (
    <Group name={name}>
      <Row k="acc_name"><Field label={t("acc_name")} value={a.name} placeholder={t("account_n", { n: i + 1 })} onSave={(name) => set({ name: [...name].slice(0, 28).join("") })} className="w-54" /></Row>
      <Row k="acc_tag" hint={b?.player && `${b.player.name}, ${t("n_trophies", { n: b.player.trophies })}`}><TagField id={a.id} /></Row>
      <Row k="acc_vm"><Stepper label={t("acc_vm")} value={a.vm_index + 1} min={1} max={32} onChange={(v) => set({ vm_index: v - 1 })} /></Row>
      {list.some(phone) && <Row k="acc_device"><Pick className="w-54" label={t("acc_device")} value={a.adb_serial} options={[["", "MuMu"], ...list.filter((d) => phone(d) || d === a.adb_serial).map((d) => [d, d] as const)]} onPick={(adb_serial) => set({ adb_serial })} /></Row>}
      {(many || last) && <div className="flex min-h-15 items-center gap-6">
        {last && <TextButton onClick={() => void call("account_add")} className="flex h-10 items-center gap-2"><Icon n="plus" className="size-4" />{t("add_account")}</TextButton>}
        {many && <TextButton onClick={() => void gone()} className="h-10">{t("remove_account")}</TextButton>}
      </div>}
    </Group>
  );
}
function AccountsTab() {
  const c = useSet(), [own, setOwn] = useState(false);
  return (
    <Cols>
      <>{c.instances.map((a, i) => <AccountCard key={a.id} a={a} i={i} many={c.instances.length > 1} last={i === c.instances.length - 1} />)}</>
      <Group name={t("trophies")}>
        {c.trophies.api_key_set ? <Row k="ac_on"><Pill onClick={() => { change({ trophies: { api_key: "" } }); undoable({ k: "cut" }); }}>{t("unpair")}</Pill></Row> : (
          <>
            <KeySteps />
            {own ? <Row k="acc_key" hint={<span className="select-text">{t("acc_key_hint")}</span>}><Field secret stored={false} placeholder="eyJ0…" label={t("acc_key")} onSave={(v) => change({ trophies: { api_key: v } })} className="w-54" /></Row>
              : <TextButton onClick={() => setOwn(true)} className="mt-1 h-10">{t("acc_key_own")}</TextButton>}
          </>
        )}
      </Group>
    </Cols>
  );
}

// ---------------------------------------------------------------- phone
const Step = ({ n, text, children }: { n: number; text: string; children?: ReactNode }) => (
  <li className="grid grid-cols-[1.25rem_minmax(0,1fr)_auto] items-center gap-3 py-1.5"><b className="text-primary">{n}</b><span className="text-pretty leading-snug">{text}</span>{children}</li>
);
/** From nothing to a paired phone, one thing at a time: get a token, scan the code, done. */
function Messenger({ to }: { to: "telegram" | "discord" }) {
  const s = useStore().s!, c = s.settings[to], l = s[to], tg = to === "telegram", paired = !!(tg ? s.settings.telegram.chat_id : s.settings.discord.user_id), wait = c.enabled && c.token_set && l.state === "online" && !paired;
  const web = (page: string) => () => void call("web", { page }), code = () => void call("link_code", { to });
  // a code is good for five minutes; one that somebody guessed at is not replaced by itself
  useEffect(() => { if (!wait) return; const f = () => void call("link_code", { to }), id = setInterval(f, 270_000); f(); return () => clearInterval(id); }, [wait, to]);
  const state = !c.enabled || !c.token_set ? undefined : l.state === "online" ? t("tg_online", { n: l.name }) : l.state === "error" ? t("tg_error") : t("tg_connecting");
  const token = <Field secret stored={c.token_set} label={t("tg_token")} onSave={(token) => change({ [to]: { token } })} className="w-54" />;
  return (
    <>
      <Row k={tg ? "tg_on" : "dc_on"} hint={state}><ToggleSwitch label={t(tg ? "tg_on" : "dc_on")} checked={c.enabled} onChange={(enabled) => change({ [to]: { enabled } })} /></Row>
      {c.enabled && !c.token_set && (
        <ol className="border-b border-line py-2.5">
          <Step n={1} text={t(tg ? "tg_step1" : "dc_step1")}><Pill onClick={web(tg ? "botfather" : "discord")}>{t("open")}</Pill></Step>
          <Step n={2} text={t(tg ? "tg_step2" : "dc_step2")} />
          <Step n={3} text={t("token_step")}>{token}</Step>
        </ol>
      )}
      {wait && (
        <div className="flex items-center gap-6 py-4">
          <Qr text={l.url || "Orange"} label={t(tg ? "pair_tg" : "pair_dc")} className={cn("w-38 transition-opacity", !l.url && "opacity-10")} />
          <div className="grid min-w-0 justify-items-start gap-3">
            <p className="text-pretty font-medium leading-snug">{t(tg ? "pair_tg" : "pair_dc")}</p>
            {l.url && <Pill onClick={web(`${to}_pair`)}>{t("here")}</Pill>}
            {!tg && l.code && <p className="text-pretty leading-snug">{t("pair_dc2")}<br /><b className="text-[18px] select-text">/pair code:{l.code}</b></p>}
            {!l.code && <Pill onClick={code}>{t("new_code")}</Pill>}
          </div>
        </div>
      )}
      {c.enabled && c.token_set && !(paired && l.state === "online") && <Row k="tg_token">{token}</Row>}
      {c.enabled && c.token_set && paired && <Row k="paired"><Pill onClick={() => void call("link_forget", { to }).then(() => undoable({ k: "cut" }))}>{t("unpair")}</Pill></Row>}
    </>
  );
}

const about = (k: Key, get: (c: Set) => boolean, set: (v: boolean) => Patch) => toggle("phone", k, get, set);
const EachResult = about("tg_matches", (c) => c.remote_matches, (remote_matches) => ({ remote_matches })), Exciting = about("remote_exciting", (c) => c.remote_exciting, (remote_exciting) => ({ remote_exciting })), Trouble = about("tg_trouble", (c) => c.remote_incidents, (remote_incidents) => ({ remote_incidents }));
const Report = item("phone", "report", () => { const { report } = useSet(); return <Row k="report"><div className="flex w-full items-center justify-end gap-4">{report.enabled && <Time label={t("report_at")} value={report.at} onSave={(at) => change({ report: { at } })} />}<ToggleSwitch label={t("report")} checked={report.enabled} onChange={(enabled) => change({ report: { enabled } })} /></div></Row>; });
const Shots = amount("phone", "shots", (c) => c.shots_min, (shots_min) => ({ shots_min }), { max: 240, step: 15, unit: " min" });
function PhoneTab() {
  const c = useSet();
  return (
    <Cols>
      <Group name={t("g_remote")}><Messenger to="telegram" /><Messenger to="discord" /></Group>
      {(c.telegram.enabled || c.discord.enabled) && <Group name={t("g_messages")}><EachResult />{c.remote_matches && <Exciting />}<Trouble /><Report /><Shots /></Group>}
    </Cols>
  );
}

// ---------------------------------------------------------------- the app
const Language = item("app", "language", () => <Row k="language"><Pick className="w-54" label={t("language")} value={lang()} options={LANGS} onPick={(l) => change({ lang: l })} /></Row>);
const Theme = item("app", "theme", () => <Row k="theme"><Pick className="w-54" label={t("theme")} value={useSet().theme} options={[["light", t("light")], ["dark", t("dark")], ["system", t("like_windows")]]} onPick={(theme) => change({ theme })} /></Row>);
const Season = toggle("app", "season", (c) => c.season, (season) => ({ season })), Intro = toggle("app", "intro", (c) => c.intro, (intro) => ({ intro }));
const Csv = button("app", "csv", "open", (id) => void call("open", { what: "csv", id })), Recordings = button("app", "recordings", "open", (id) => void call("open", { what: "recordings", id })), Logs = button("app", "logs", "open", (id) => void call("open", { what: "logs", id }));
const Save = button("app", "backup_save", "save", () => void call("backup_save"));
/** First says what would change, then asks. */
const Load = item("app", "backup_load", () => {
  const [look, set] = useState<{ lines: Msg[] } | null>(null);
  return (
    <>
      <Row k="backup_load"><Pill onClick={() => void call<{ lines: Msg[] } | null>("backup_look").then((x) => set(x ?? null))}>{t("choose")}</Pill></Row>
      {look && <motion.div initial={{ opacity: 0, y: -8 }} animate={{ opacity: 1, y: 0 }} className="grid gap-3 py-4"><p className="font-semibold">{t(look.lines.length ? "backup_diff" : "backup_same")}</p>{look.lines.length > 0 && <ul className="grid gap-1 text-soft">{look.lines.map((l, i) => <li key={i}>{t(l)}</li>)}</ul>}<div className="flex gap-2.5">{look.lines.length > 0 && <Pill onClick={() => void call("backup_use").then((x) => { if (x === undefined) return; set(null); undoable({ k: "backup_done" }); })}>{t("apply")}</Pill>}<TextButton onClick={() => set(null)} className="px-3">{t("cancel")}</TextButton></div></motion.div>}
    </>
  );
});
const Autostart = item("app", "autostart", () => <Row k="autostart"><ToggleSwitch label={t("autostart")} checked={useStore().s!.autostart} onChange={(on) => void call("set_autostart", { on })} /></Row>);
const Tray = toggle("app", "to_tray", (c) => c.close_to_tray, (close_to_tray) => ({ close_to_tray })), Notify = toggle("app", "notify", (c) => c.desktop_notify, (desktop_notify) => ({ desktop_notify }));
/** A chord of keys: click it, press another one. */
function Chord({ k, value, bad }: { k: "pause" | "stop" | "mini"; value: string; bad?: boolean }) {
  const [on, set] = useState(false), ref = useRef<HTMLButtonElement>(null);
  const key = (e: React.KeyboardEvent) => {
    if (!on) return;
    e.preventDefault(); e.stopPropagation();
    if (e.key === "Escape") return set(false);
    if (["Control", "Shift", "Alt", "Meta"].includes(e.key)) return;
    const name = /^F\d+$/.test(e.code) ? e.code : /^Key|^Digit/.test(e.code) ? e.code.at(-1)! : "";
    if (!name || !e.ctrlKey || e.altKey || !(e.shiftKey || /^F\d/.test(name))) return; // it counts in every program: never a key alone, and never Ctrl + C
    change({ hotkeys: { [k]: [e.ctrlKey && "Ctrl", e.shiftKey && "Shift", name].filter(Boolean).join("+") } });
    set(false);
  };
  return <Row k={`hk_${k}`} hint={bad && t("hk_bad")}><button ref={ref} type="button" onClick={() => set(!on)} onBlur={() => set(false)} onKeyDown={key} className={cn("h-9 min-w-44 rounded-pill px-4.5 text-[16px] font-semibold flat", on && "text-soft")}>{on ? t("hk_press") : value.split("+").map((x) => (x === "Ctrl" ? t("key_ctrl") : x === "Shift" ? t("key_shift") : x)).join(" + ")}</button></Row>;
}
const Hotkeys = item("app", "hotkeys", () => {
  const s = useStore().s!, h = s.settings.hotkeys;
  return <><Row k="hotkeys"><ToggleSwitch label={t("hotkeys")} checked={!!h?.enabled} onChange={(enabled) => change({ hotkeys: { enabled } })} /></Row>{h?.enabled && (["pause", "stop", "mini"] as const).map((k) => <Chord key={k} k={k} value={h[k]} bad={s.hotkeys_bad?.includes(k)} />)}</>;
});
const Sounds = item("app", "sounds", () => { const c = useSet(); return <Row k="sounds"><ToggleSwitch label={t("sounds")} checked={c.sound.enabled} onChange={(enabled) => { change({ sound: { enabled } }); if (enabled) setTimeout(() => sound("start")); }} /></Row>; });
const Volume = item("app", "volume", () => { const c = useSet(); return <Row k="volume" off={!c.sound.enabled}><Slider label={t("volume")} min={5} max={100} value={Math.round(c.sound.volume * 100)} onChange={(v) => change({ sound: { volume: v / 100 } })} onDone={() => sound("win")} /></Row>; });
const Quiet = item("app", "quiet", () => {
  const q = useSet().quiet;
  return <><Row k="quiet"><ToggleSwitch label={t("quiet")} checked={!!q?.enabled} onChange={(enabled) => change({ quiet: { enabled } })} /></Row>{q?.enabled && <div className="flex min-h-16 items-center justify-end gap-3 border-b border-line last:border-0"><Time label={t("day_from")} value={q.from} onSave={(from) => change({ quiet: { from } })} /><span className="text-soft">–</span><Time label={t("day_to")} value={q.to} onSave={(to) => change({ quiet: { to } })} /></div>}</>;
});
item("me", "login", SignedIn);
item("app", "bug", Bug);
const AppTab = () => (
  <Cols>
    <>
      <Group name={t("look")}><Language /><Theme /><Season /><Intro /></Group>
      <Group name={t("g_files")}><Csv /><Recordings /><Logs /><Bug /><Save /><Load /></Group>
    </>
    <>
      <Group name={t("g_windows")}><Autostart /><Tray /><Notify /><Hotkeys /></Group>
      <Group name={t("g_sounds")}><Sounds /><Volume /><Quiet /></Group>
    </>
  </Cols>
);

/** Which version this is, and the next one as soon as there is one. */
function Version() {
  const { version, login, update: u } = useStore().s!, { old, latest } = login ?? {}, at = u?.at;
  const text = at === "load" ? t("upd_load", { n: u!.part }) : at === "wait" ? t("upd_wait", { v: u!.version }) : at === "swap" ? t("upd_new") : u?.version ? t("login_latest", { v: u.version }) : old ? t("login_old") : latest && t("login_latest", { v: latest });
  return <div className="flex min-h-16 items-center justify-between gap-5 pt-6 min-[1040px]:w-[calc(50%-3vw)]"><p className="text-[15px] text-soft">Orange {version}{text && <span className="block tabular-nums text-foreground">{text}</span>}</p>{u?.version && !at && <Pill onClick={() => void call("update_go")}>{t("upd_go")}</Pill>}</div>;
}

export type Mark = { k: Key; n: number } | null;
export default function Settings({ tab, setTab, mark, find }: { tab: Tab; setTab: (t: Tab) => void; mark: Mark; find: () => void }) {
  const { login } = useStore().s!, tabs = TABS.filter((x) => x !== "me" || login?.on), box = useRef<HTMLDivElement>(null);
  // a row that was looked for lights up once
  useEffect(() => {
    if (!mark) return;
    const id = setTimeout(() => { const e = box.current?.querySelector<HTMLElement>(`[data-row="${mark.k}"]`); e?.scrollIntoView({ block: "center" }); e?.animate([{ boxShadow: "inset 0 0 0 99px color-mix(in srgb, var(--accent) 22%, transparent)" }, { boxShadow: "inset 0 0 0 99px transparent" }], { duration: 1600, easing: "ease-out" }); }, 260);
    return () => clearTimeout(id);
  }, [mark]);
  useEffect(() => { if (!mark) box.current?.scrollTo(0, 0); }, [tab]);
  const [down, setDown] = useState(false);
  return (
    <div className="flex h-full flex-col pt-26">
      <div className="mx-[6vw] flex shrink-0 items-center justify-between gap-6">
        <FluidTabs activeIndex={tabs.indexOf(tab)} onActiveIndexChange={(i) => setTab(tabs[i])} className="w-fit max-w-none shrink-0 justify-start min-[1040px]:min-w-[41vw]">
          <FluidTabs.List aria-label={t("nav_settings")} className="grow">
            {tabs.map((k) => <FluidTabs.Tab key={k} className={cn("h-9 grow px-4 text-[16px] font-semibold transition-colors duration-200", k === tab ? "text-foreground" : "text-soft hover:text-foreground")}>{t(`set_${k}`)}</FluidTabs.Tab>)}
          </FluidTabs.List>
        </FluidTabs>
        <button type="button" title={`${t("key_ctrl")} + K`} onClick={find} className="-mr-3 flex h-9 items-center gap-2 rounded-pill px-3 text-[16px] font-semibold text-soft transition-colors hover:bg-foreground/7 hover:text-foreground"><Icon n="find" className="size-4.5" /><span className="max-[1079px]:sr-only">{t("find")}</span></button>
      </div>
      <div ref={box} onScroll={(e) => setDown(e.currentTarget.scrollTop > 4)} className="scroll mt-1.5 min-h-0 flex-1 pb-10 pl-[6vw] pr-[calc(6vw-12px)] pt-7.5" style={{ maskImage: `linear-gradient(${down ? "transparent, #000 1.5rem, " : ""}#000 calc(100% - 1.25rem), transparent)` }}>
        {(tab === "time" || tab === "limits") && <Plans />}
        <motion.div key={tab} initial={{ opacity: 0, y: 12 }} animate={{ opacity: 1, y: 0 }} transition={{ duration: 0.2 }}>
          {tab === "bot" ? <BotTab /> : tab === "time" ? <TimeTab /> : tab === "limits" ? <LimitsTab to={setTab} /> : tab === "accounts" ? <AccountsTab /> : tab === "phone" ? <PhoneTab /> : tab === "me" ? <Profile /> : <AppTab />}
          {tab === "app" && <Version />}
        </motion.div>
      </div>
    </div>
  );
}
