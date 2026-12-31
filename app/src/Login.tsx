// Stands in place of the app until this PC is signed in (login.rs): with an account, Discord, an invitation or the code of the day. One thing at a time.
import { invoke } from "@tauri-apps/api/core";
import { motion } from "motion/react";
import { type ReactNode, useEffect, useLayoutEffect, useRef, useState } from "react";
import StatusButton from "@/animata/button/status-button";
import { cn } from "@/lib/utils";
import { day, type Key, lang, locked, type Msg, setDoor, state, t, useStore } from "./store";
import { Icon, isSeason, Logo, TextButton } from "./ui";

/** Capital letters and digits in groups of four, whatever was typed or pasted. */
const plain = (s: string) => s.toUpperCase().replace(/[^\p{L}\p{N}]/gu, "");
export const groups = (s: string) => plain(s).slice(0, 16).match(/.{1,4}/g)?.join("-") ?? "";
const clock = (s: number) => (s < 60 ? `${s} s` : `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")} min`);
const isMsg = (e: unknown): e is Msg => !!e && typeof e === "object" && "k" in e;
/** What a call answered, or the sentence that says why not. */
export const attempt = <T,>(cmd: string, args?: Record<string, unknown>): Promise<[T, null] | [null, Msg]> => invoke<T>(cmd, args).then((v) => [v, null] as [T, null], (e) => [null, isMsg(e) ? e : { k: "login_offline" }] as [null, Msg]);

/** Seconds that are left; the service said how many, the page counts them down. */
function useWait(secs: number, from: unknown) {
  const [left, set] = useState(secs);
  useEffect(() => {
    const end = Date.now() + secs * 1000, look = () => set(Math.max(0, Math.ceil((end - Date.now()) / 1000)));
    look();
    if (!secs) return;
    const id = setInterval(() => { look(); if (Date.now() >= end) clearInterval(id); }, 250);
    return () => clearInterval(id);
  }, [secs, from]);
  return left;
}

// ---------------------------------------------------------------- fields, also for the settings
type Input = Omit<React.InputHTMLAttributes<HTMLInputElement>, "value" | "onChange"> & { value: string; onValue: (v: string) => void };
/** A code that puts its own hyphens. */
export function CodeInput({ value, onValue, ...rest }: Input) {
  const ref = useRef<HTMLInputElement>(null), caret = useRef<number | null>(null);
  useLayoutEffect(() => { if (caret.current !== null) ref.current?.setSelectionRange(caret.current, caret.current); caret.current = null; }, [value]);
  const type = (e: React.ChangeEvent<HTMLInputElement>) => {
    const n = Math.min(16, plain(e.target.value.slice(0, e.target.selectionStart ?? undefined)).length), next = groups(e.target.value);
    caret.current = n && n + Math.floor((n - 1) / 4);
    if (next === value) { e.target.value = value; e.target.setSelectionRange(caret.current, caret.current); }
    onValue(next);
  };
  return <input ref={ref} value={value} onChange={type} spellCheck={false} autoComplete="off" autoCapitalize="characters" {...rest} />;
}
/** A password that can be looked at. `onCaps` hears whether Caps Lock is on. */
export function PasswordInput({ value, onValue, onCaps, className, wrap, ...rest }: Input & { onCaps?: (on: boolean) => void; wrap?: string }) {
  const [open, set] = useState(false), ref = useRef<HTMLInputElement>(null), caps = (e: React.KeyboardEvent) => onCaps?.(e.getModifierState("CapsLock"));
  return (
    <span className={cn("relative block", wrap)}>
      <input ref={ref} type={open ? "text" : "password"} value={value} maxLength={128} onChange={(e) => onValue(e.target.value)} onKeyDown={caps} onKeyUp={caps} onBlur={() => onCaps?.(false)} spellCheck={false} autoCapitalize="none" className={cn("[&::-ms-reveal]:hidden", className)} {...rest} />
      <button type="button" aria-label={t(open ? "login_pw_hide" : "login_pw_show")} title={t(open ? "login_pw_hide" : "login_pw_show")} onPointerDown={(e) => e.preventDefault()} onClick={() => { set(!open); ref.current?.focus(); }} className="absolute inset-y-0 right-0 grid aspect-square place-items-center rounded-pill text-soft transition-colors hover:text-foreground">
        <svg viewBox="0 0 24 24" className="size-[38%] min-h-4.5 min-w-4.5 fill-none stroke-current stroke-[2.2]" strokeLinecap="round" strokeLinejoin="round" aria-hidden><path d="M2.500 12S6 5.500 12 5.500 21.500 12 21.500 12 18 18.500 12 18.500 2.500 12 2.500 12z" /><circle cx="12" cy="12" r="3" />{!open && <path d="M4.500 19.500l15-15" />}</svg>
      </button>
    </span>
  );
}
/** The six digits of an authenticator app. */
export const Digits = ({ value, onValue, ...rest }: Input) => <input value={value} inputMode="numeric" autoComplete="one-time-code" spellCheck={false} onChange={(e) => onValue(e.target.value.replace(/\D/g, "").slice(0, 6))} {...rest} />;

/** Puts it on the clipboard and says so for a moment. */
export function Copy({ text, className }: { text: string; className?: string }) {
  const [done, set] = useState(false);
  useEffect(() => { if (!done) return; const id = setTimeout(() => set(false), 2000); return () => clearTimeout(id); }, [done]);
  return <button type="button" onClick={() => void navigator.clipboard.writeText(text).then(() => set(true), () => {})} className={cn("flat flex shrink-0 items-center justify-center gap-2.5 rounded-pill font-semibold active:scale-97", className)}><Icon n={done ? "check" : "copy"} className="size-[1.1em]" />{t(done ? "me_copied" : "me_copy")}</button>;
}

// ---------------------------------------------------------------- the page
type Step = "login" | "totp" | "code" | "invite" | "name" | "password" | "lost-name" | "lost-code" | "lost-password" | "browser" | "recovery";
const TITLE: Record<Step, Key> = { login: "login_in", totp: "login_2fa", code: "login_title", invite: "login_invite", name: "login_pick_name", password: "login_pick_pw", "lost-name": "login_your_name", "lost-code": "login_enter_rec", "lost-password": "login_new_pw", browser: "login_browser", recovery: "login_your_rec" };
/** What went wrong belongs to the field it is about, even if that was two steps ago. */
const ABOUT: Record<string, Step> = { login_name_taken: "name", login_bad_name: "name", login_weak_password: "password", login_bad_code: "invite", login_expired: "invite", login_revoked: "invite", login_invite_used: "invite", login_use_account: "invite", login_too_many_devices: "invite" };
const EMPTY = { code: "", name: "", password: "", totp: "" };
const BIG = "flat h-18 w-full min-w-0 rounded-pill px-8 text-[28px] font-semibold placeholder:font-medium placeholder:text-soft/70 select-text";

export default function Login() {
  const { s, door } = useStore(), l = s!.login!, season = s!.settings.season && isSeason(), inside = l.ok, out = !!door && !locked(s!);
  const first: Step = door === "new" ? "name" : l.accounts === false ? "code" : "login";
  const [at, setAt] = useState<Step>(first), [v, setV] = useState(EMPTY), [say, setSay] = useState<Msg | null>(null), [sent, send] = useState(false), [caps, setCaps] = useState(false), [seen, see] = useState(false);
  const step = at === "login" ? first : at, form = useRef<HTMLFormElement>(null), discord = useRef(false), from = useRef<Step>("login"), left = useWait(l.wait ?? 0, l);
  // at the start the old session is looked at first; nobody has to type then
  const quiet = l.busy && !sent && !inside, stop = sent || left > 0;
  const text = left > 0 ? t("login_slow", { s: clock(left) }) : say ? t(say) : l.say && !seen && (step === "login" || step === "code") ? t(l.say) : "";
  const hint = !text && caps ? t("login_caps") : "";

  const go = (to: Step, why: Msg | null = null) => { setAt(to); setSay(why); see(true); };
  const type = (p: Partial<typeof EMPTY>) => { setV((o) => ({ ...o, ...p })); setSay(null); see(true); };
  const start = () => { setV({ ...EMPTY, name: v.name }); discord.current = false; go("login"); };
  const back = () => {
    if ((sent && step !== "browser") || step === "recovery") return;
    if (step === "browser") return void invoke("login_discord_stop");
    const before: Partial<Record<Step, Step>> = { name: door === "new" ? undefined : "invite", password: "name", "lost-code": "lost-name", "lost-password": "lost-code" };
    if (before[step]) go(before[step]!); else if (step !== first) start(); else if (out) setDoor("");
  };

  useEffect(() => { void invoke("login_look"); }, []);
  // the first empty field is the one to fill in; a wrong one is marked, so that typing replaces it
  useEffect(() => {
    if (step === "recovery") form.current?.querySelector("button")?.focus();
    if (quiet || stop || step === "recovery") return;
    const all = [...(form.current?.querySelectorAll<HTMLInputElement>("input:not([aria-hidden])") ?? [])], e = (say ? all.at(-1) : null) ?? all.find((x) => !x.value) ?? all.at(-1);
    e?.focus(); if (say) e?.select();
  }, [quiet, stop, step, say]);
  // the pages behind this one are closed, so are the keys that lead there
  const leave = useRef(back); leave.current = back;
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.ctrlKey && !e.altKey && "1234kf".includes(e.key.toLowerCase())) { e.preventDefault(); e.stopImmediatePropagation(); }
      if (e.key === "Escape") leave.current();
    };
    addEventListener("keydown", key, true);
    return () => { removeEventListener("keydown", key, true); void invoke("login_discord_stop"); };
  }, []);

  /** Asks the service. The page stays until this is done, although the app behind it may be open already. */
  const enter = async (what: string, args: Record<string, unknown>) => {
    const was = door;
    send(true); setSay(null); if (!was) setDoor("in");
    const [r, no] = await attempt<{ recovery?: string }>("login_enter", { what, args });
    send(false);
    if (!no) {
      if (r!.recovery) { setV({ ...EMPTY, code: groups(r!.recovery) }); setAt("recovery"); } else { setV(EMPTY); setDoor(""); }
      return;
    }
    setDoor(was);
    if (no.k === "login_slow") return; // the seconds stand in the state
    if (no.k === "login_totp_needed") { type({ totp: "" }); return go("totp"); }
    if (no.k === "login_bad_ticket") { start(); return setSay(no); }
    if (what === "register") return go(ABOUT[no.k] && !(door === "new" && ABOUT[no.k] === "invite") ? ABOUT[no.k] : step, no);
    if (what === "recover") return ["login_bad_login", "login_bad_code"].includes(no.k) ? go("lost-code", { k: "login_bad_recovery" }) : go(step, no);
    if (step === "totp" && no.k === "login_bad_totp") type({ totp: "" });
    go(step === "totp" && !["login_bad_totp", "login_offline"].includes(no.k) ? "login" : step, no);
  };
  const viaDiscord = async () => {
    if (stop) return;
    const was = door;
    from.current = step; go("browser"); send(true); if (!was) setDoor("in");
    const [r, no] = await attempt<{ need?: "invite" | "totp"; name?: string; stopped?: boolean }>("login_discord");
    send(false);
    if (!no && !r!.need && !r!.stopped) { setV(EMPTY); return setDoor(""); }
    setDoor(was);
    if (no || r!.stopped) return go("login", no?.k === "login_slow" ? null : no);
    discord.current = true;
    setV({ ...EMPTY, name: r!.need === "invite" ? (r!.name ?? "").toLowerCase().replace(/[^a-z0-9_-]/g, "").slice(0, 20) : "" });
    go(r!.need === "invite" ? "invite" : "totp");
  };

  const bad = (k: Key) => setSay({ k }), name = v.name.trim(), okName = /^[a-z0-9_-]{3,20}$/i.test(name);
  const register = () => enter("register", { code: door === "new" ? null : plain(v.code), username: name, password: discord.current ? null : v.password });
  const okPassword = () => (v.password.length < 10 ? "login_short_password" : v.password.toLowerCase() === name.toLowerCase() ? "login_weak_password" : null);
  const next = (totp = v.totp) => {
    if (stop || quiet) return;
    const empty = [...(form.current?.querySelectorAll<HTMLInputElement>("input:not([aria-hidden])") ?? [])].find((x) => !x.value.trim());
    if (empty) return empty.focus();
    if (step === "login") return void enter("login", { username: name, password: v.password });
    if (step === "totp") return totp.length < 6 ? bad("login_bad_totp") : void enter(discord.current ? "totp" : "login", discord.current ? { totp } : { username: name, password: v.password, totp });
    if (step === "code") return void enter("redeem", { code: v.code });
    if (step === "invite" || step === "lost-code") return plain(v.code).length < 16 ? bad("login_bad_code") : go(step === "invite" ? "name" : "lost-password");
    if (step === "name") return !okName ? bad("login_bad_name") : discord.current ? void register() : go("password");
    if (step === "lost-name") return go("lost-code");
    if (step === "password" || step === "lost-password") { const no = okPassword(); return no ? bad(no) : void (step === "password" ? register() : enter("recover", { username: name, recovery: plain(v.code), password: v.password })); }
  };

  const same = { readOnly: sent, "aria-describedby": "login-say", "aria-invalid": !!text };
  const field: Partial<Record<Step, ReactNode>> = {
    totp: <Digits value={v.totp} onValue={(totp) => { type({ totp }); if (totp.length === 6 && v.totp.length < 6) next(totp); }} aria-labelledby="login" {...same} className={cn(BIG, "tracking-[.18em]")} />,
    name: <input value={v.name} maxLength={20} onChange={(e) => type({ name: e.target.value })} autoComplete="username" autoCapitalize="none" spellCheck={false} aria-labelledby="login" {...same} className={BIG} />,
    password: <PasswordInput value={v.password} onValue={(password) => type({ password })} onCaps={setCaps} autoComplete="new-password" aria-labelledby="login" {...same} className={cn(BIG, "pr-18")} />,
    code: <CodeInput value={v.code} onValue={(code) => type({ code })} aria-labelledby="login" {...same} className={cn(BIG, "tracking-[.05em]")} />,
  };
  Object.assign(field, { invite: field.code, "lost-code": field.code, "lost-name": field.name, "lost-password": field.password });
  const label: Key = ["invite", "lost-name", "lost-code"].includes(step) || (step === "name" && !discord.current) ? "login_next" : step === "password" || step === "name" ? "login_new" : "login_go";
  const button = <StatusButton label={t(label)} busy={stop} onClick={() => next()} className={cn("h-18 px-12 text-[22px] transition-[background-color,scale,opacity]", stop && "opacity-45")} />;
  const link = (k: Key, run: () => void) => <TextButton onClick={run} className="text-lg">{t(k)}</TextButton>;

  return (
    <main className="absolute inset-0 overflow-y-auto overflow-x-hidden">
      <header className="absolute inset-x-0 top-0 flex h-24 items-center px-[6vw]">
        <div data-tauri-drag-region className="absolute inset-0" />
        <span className="relative text-[52px]"><Logo xmas={season} lead busy={l.busy || sent} /></span>
      </header>
      {!quiet && (
        <motion.form ref={form} key={step} noValidate initial={{ opacity: 0, y: 12 }} animate={{ opacity: 1, y: 0 }} transition={{ duration: 0.2 }} onSubmit={(e) => e.preventDefault()} onKeyDown={(e) => { if (e.key === "Enter" && e.target instanceof HTMLInputElement) { e.preventDefault(); next(); } }} className="flex min-h-full flex-col justify-center px-[6vw] pb-[6vh] pt-24">
          <h1 id="login" className="big -ml-[.04em] max-w-[15em] text-balance text-[min(6.4vw,10vh)] leading-[1.04]">{t(TITLE[step])}</h1>
          {step === "recovery" ? (
            <>
              <div className="mt-[5vh] flex flex-wrap items-center gap-x-8 gap-y-4"><p className="select-text text-[min(4vw,44px)] font-semibold tracking-[.05em]">{v.code}</p><Copy text={v.code} className="h-14 px-7 text-lg" /></div>
              <p className="mt-6 max-w-[34rem] text-pretty text-lg font-medium leading-snug">{t("login_rec_why")}</p>
              <StatusButton label={t("login_rec_done")} onClick={() => { setV(EMPTY); setDoor(""); }} className="mt-[5vh] h-18 w-fit px-12 text-[22px]" />
            </>
          ) : step === "browser" ? <div className="mt-[5vh]"><button type="button" onClick={back} className="flat h-14 rounded-pill px-8 text-lg font-semibold active:scale-97">{t("cancel")}</button></div> : (
            <>
              {/* the button stands next to the last field, what went wrong right under it */}
              <div className={cn("mt-[4.5vh] grid items-center justify-start gap-4", step === "totp" ? "grid-cols-[minmax(0,18rem)_auto]" : "grid-cols-[minmax(0,29rem)_auto]")}>
                {step === "login" ? (
                  <>
                    <input value={v.name} maxLength={20} onChange={(e) => type({ name: e.target.value })} autoComplete="username" autoCapitalize="none" spellCheck={false} placeholder={t("login_name")} aria-label={t("login_name")} {...same} className={cn(BIG, "col-start-1")} />
                    <PasswordInput value={v.password} onValue={(password) => type({ password })} onCaps={setCaps} autoComplete="current-password" placeholder={t("login_pw")} aria-label={t("login_pw")} {...same} wrap="col-start-1" className={cn(BIG, "pr-18")} />
                  </>
                ) : (
                  <>
                    {(step === "password" || step === "lost-password") && <input aria-hidden tabIndex={-1} readOnly autoComplete="username" value={name} className="sr-only" />}
                    {field[step]}
                  </>
                )}
                {button}
              </div>
              <div id="login-say" role="status" className="mt-5 min-h-13 max-w-[36rem] text-lg font-semibold leading-snug">
                {(text || hint) && <motion.p key={left > 0 ? "wait" : text || hint} initial={{ opacity: 0, y: 6 }} animate={{ opacity: 1, y: 0 }} transition={{ duration: 0.18 }} className="text-pretty [overflow-wrap:anywhere]">{text || hint}</motion.p>}
              </div>
              <div className="flex flex-wrap items-center gap-x-8 gap-y-3">
                {step === "login" ? (
                  <>
                    {l.discord && <button type="button" onClick={() => void viaDiscord()} className="flat h-12 rounded-pill px-7 text-lg font-semibold active:scale-97">{t("login_by_discord")}</button>}
                    {link("login_new", () => { setV({ ...EMPTY }); go("invite"); })}{link("login_forgot", () => { setV({ ...EMPTY, name: v.name }); go("lost-name"); })}{link("login_by_code", () => { setV({ ...EMPTY }); go("code"); })}
                    {out && link("cancel", () => setDoor(""))}
                  </>
                ) : (step !== first || out) && link("login_back", back)}
              </div>
            </>
          )}
        </motion.form>
      )}
    </main>
  );
}

/** A moment as text; midnight belongs to the day that ends with it. */
export function moment(ts: number) {
  const d = new Date(ts * 1000), iso = (x: Date) => `${x.getFullYear()}-${String(x.getMonth() + 1).padStart(2, "0")}-${String(x.getDate()).padStart(2, "0")}`;
  return d.getHours() || d.getMinutes() ? `${day(iso(d))}, ${d.toLocaleTimeString(lang(), { hour: "2-digit", minute: "2-digit" })}` : day(iso(new Date(d.getTime() - 1000)));
}
/** For the row in the settings: how long it goes, as far as that is known. */
export function loginHint() {
  const l = state().login, [k, at]: [Key, number | null | undefined] = l?.offline_until ? ["login_no_net", l.offline_until] : ["login_until", l?.valid_until];
  return at ? t(k, { at: moment(at) }) : undefined;
}
