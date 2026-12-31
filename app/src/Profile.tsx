// The settings page about the account at the owner's service (login.rs). Only where there is one. Nothing here changes before the service has said yes.
import { motion } from "motion/react";
import { type ReactNode, useCallback, useEffect, useRef, useState } from "react";
import ToggleSwitch from "@/animata/inputs/toggle-switch";
import { cn } from "@/lib/utils";
import { attempt, Copy, Digits, groups, loginHint, moment, PasswordInput } from "./Login";
import { call, type Key, type Msg, say, setDoor, t, useStore } from "./store";
import { SyncRow } from "./Sync";
import { Group, Pill, Qr, Row, TextButton } from "./ui";

type Device = { id: string | number; name: string; since: number; seen: number; here: boolean };
type Data = { username: string; discord: string | null; password: boolean; totp: boolean; until: number | null; devices: Device[]; max_devices: number };
const ask = <T,>(what: string, args = {}) => attempt<T>("account_do", { what, args });
/** What was shown last, so that the page does not come up empty every time. */
let last: Data | null = null;

/** Who is signed in, or the way to it. */
export function SignedIn() {
  const l = useStore().s!.login;
  if (!l?.on) return null;
  const name = l.kind === "account" ? l.name : t("me_guest");
  return <Line name={l.ok ? name : t("me_none")} hint={l.ok && loginHint()}>{l.ok ? <Pill onClick={() => void call("login_out")}>{t("login_out")}</Pill> : <Pill onClick={() => setDoor("in")}>{t("login_go")}</Pill>}</Line>;
}
/** Like `Row`, for names that are no texts of the app. */
const Line = ({ name, hint, children }: { name: ReactNode; hint?: ReactNode; children?: ReactNode }) => (
  <div data-row="login" className="grid min-h-16 grid-cols-[minmax(0,1fr)_auto] items-center gap-6 border-b border-line py-2 last:border-0">
    <div className="min-w-0"><p className="truncate font-medium leading-snug">{name}</p>{hint && <p className="mt-0.5 text-[15px] leading-snug text-soft">{hint}</p>}</div>{children}
  </div>
);

type Kind = "old" | "new" | "totp";
const LABEL: Record<Kind, Key> = { old: "me_pw_now", new: "me_pw_new", totp: "me_2fa_code" };
/** What has to be typed for one step, with its button; what went wrong stands right under it. */
function Ask({ fields, go, run, close, children, aside, browser, grave }: { /** cannot be taken back */ grave?: boolean; /** goes on in the browser, which may take a while */ browser?: boolean; /** stands to the left of it all */ aside?: ReactNode; fields: Kind[]; go: Key; run: (v: Record<Kind, string>) => Promise<Msg | null>; close: () => void; children?: ReactNode }) {
  const [v, set] = useState({ old: "", new: "", totp: "" }), [no, setNo] = useState<Msg | null>(null), [busy, setBusy] = useState(false), [caps, setCaps] = useState(false), form = useRef<HTMLFormElement>(null), alive = useRef(true);
  useEffect(() => { alive.current = true; form.current?.querySelector("input")?.focus({ preventScroll: true }); form.current?.scrollIntoView({ block: "nearest", behavior: "smooth" }); return () => { alive.current = false; if (browser) void call("login_discord_stop"); }; }, []);
  const done = async () => {
    const all = [...form.current!.querySelectorAll("input")], empty = all.find((x) => !x.value.trim());
    if (busy) return;
    if (empty) return empty.focus();
    if (fields.includes("new") && v.new.length < 10) return setNo({ k: "login_short_password" });
    setBusy(true); setNo(null);
    const e = await run(v);
    if (!alive.current) return;
    setBusy(false); setNo(e);
    if (e) { const x = all.at(e.k === "login_bad_password" ? 0 : -1); x?.focus(); x?.select(); }
  };
  const cls = "flat h-10 w-full min-w-0 rounded-pill px-5 text-[16px] font-semibold select-text";
  return (
    <motion.form ref={form} noValidate initial={{ opacity: 0, y: -8 }} animate={{ opacity: 1, y: 0 }} onSubmit={(e) => e.preventDefault()} onKeyDown={(e) => { if (e.key === "Enter" && e.target instanceof HTMLInputElement) { e.preventDefault(); void done(); } if (e.key === "Escape") { e.stopPropagation(); close(); } }} className="flex scroll-mb-6 items-center gap-7 border-b border-line pb-5 pt-4 last:border-0">
      {aside}
      <div className="grid min-w-0 max-w-[24rem] grow gap-3.5">
      {children}
      {fields.map((k) => (
        <label key={k} className="grid gap-1.5 font-medium">{t(k === "old" && !fields.includes("new") ? "login_pw" : LABEL[k])}
          {k === "totp" ? <Digits value={v.totp} readOnly={busy} onValue={(totp) => { set({ ...v, totp }); setNo(null); }} className={cn(cls, "max-w-40 tracking-[.16em]")} />
            : <PasswordInput value={v[k]} readOnly={busy} onCaps={setCaps} autoComplete={k === "old" ? "current-password" : "new-password"} onValue={(x) => { set({ ...v, [k]: x }); setNo(null); }} className={cn(cls, "pr-11")} />}
        </label>
      ))}
      {(no || caps || (busy && browser)) && <p role="status" className="text-pretty font-semibold leading-snug">{t(no ?? (busy && browser ? "login_browser" : "login_caps"))}</p>}
      <div className="mt-1 flex items-center gap-3"><button type="button" disabled={busy} onClick={() => void done()} className={cn("h-10 rounded-pill px-5 text-[16px] font-semibold transition-[opacity,scale] active:scale-97 disabled:opacity-45", grave ? "bg-stop text-white" : "bg-primary text-on")}>{t(go)}</button><TextButton onClick={close} className="px-3">{t("cancel")}</TextButton></div>
      </div>
    </motion.form>
  );
}

const device = (d: Device) => (d.here ? t("me_here") : /^PC-[0-9A-F]{16}$/.test(d.name) ? `PC ${d.name.slice(3, 7)}` : d.name);
export default function Profile() {
  const l = useStore().s!.login!, mine = l.ok && l.kind === "account", [a, setA] = useState(last?.username === l.name ? last : null), [no, setNo] = useState<Msg | null>(null);
  const [open, setOpen] = useState<"" | "password" | "totp" | "recovery" | "discord" | "delete">(""), [secret, setSecret] = useState<{ secret: string; uri: string } | null>(null), [code, setCode] = useState("");
  const load = useCallback(async () => { const [v, e] = await ask<Data>("account"); if (v) { last = v; setA(v); } setNo(e); }, []);
  useEffect(() => { if (mine) void load(); else { last = null; setA(null); } }, [mine, l.name, load]);
  // the service was not to be reached: the page comes by itself as soon as it is
  useEffect(() => { if (!mine || a || !no) return; const id = setTimeout(() => void load(), 10000); return () => clearTimeout(id); }, [mine, a, no, load]);
  const show = (x: typeof open) => { setOpen(open === x ? "" : x); setSecret(null); setCode(""); }, close = () => show("");
  /** One thing done: shut the form and look at how it is now. */
  const then = async (what: string, args: Record<string, unknown>, text?: Key) => { const [, e] = await ask(what, args); if (!e) { close(); if (text) say({ k: text }); void load(); } return e; };
  const plainly = async (what: string, args = {}) => { const e = await then(what, args); if (e) say(e); };
  /** Whose account it is shows the password, or a look at Discord where there is none. Nothing comes back when that was called off. */
  const proven = async <T,>(what: string, v: Record<"old", string>, args = {}): Promise<[T, null] | [null, Msg | null]> => {
    if (a!.password) return ask<T>(what, { ...args, [what === "password" ? "old" : "password"]: v.old });
    const [r, e] = await attempt<T & { stopped?: boolean }>("account_discord", { what, args });
    return r && !r.stopped ? [r, null] : [null, e];
  };
  const finish = async (what: string, v: Record<"old", string>, args = {}, text?: Key) => { const [r, e] = await proven(what, v, args); if (r) { close(); if (text) say({ k: text }); if (what !== "delete") void load(); } return e; };

  if (!mine || !a) return (
    <div className="grid items-start gap-x-[6vw] min-[1040px]:grid-cols-2"><div>
      <SignedIn />
      {l.ok && l.kind === "invite" && l.accounts && <Row k="login_new"><Pill onClick={() => setDoor("new")}>{t("login_new")}</Pill></Row>}
      {mine && no && <p className="pt-4 font-medium text-soft">{t(no)}</p>}
    </div></div>
  );
  const others = a.devices.filter((d) => !d.here);
  const sure = { fields: (a.password ? ["old"] : []) as Kind[], go: (a.password ? "login_next" : "me_by_discord") as Key, browser: !a.password, close };
  return (
    <div className="grid items-start gap-x-[6vw] gap-y-10 min-[1040px]:grid-cols-2">
      <div className="min-w-0 space-y-10">
        <Group name={a.username}>
          <Line name={t("login")} hint={l.offline_until ? loginHint() : a.until ? t("login_until", { at: moment(a.until) }) : undefined}><Pill onClick={() => void call("login_out")}>{t("login_out")}</Pill></Line>
          <SyncRow />
        </Group>
        <Group name={t("me_security")}>
          <Row k="login_pw"><Pill onClick={() => show("password")}>{t(a.password ? "me_change" : "me_set")}</Pill></Row>
          {open === "password" && <Ask {...sure} fields={a.password ? ["old", "new"] : ["new"]} go={a.password ? "me_change" : sure.go} run={(v) => finish("password", v, { new: v.new }, "me_pw_done")} />}
          <Row k="me_2fa"><ToggleSwitch label={t("me_2fa")} checked={a.totp} onChange={() => show("totp")} /></Row>
          {open === "totp" && (a.totp ? <Ask key="off" {...sure} run={(v) => finish("totp/off", v)} />
            : !secret ? <Ask key="ask" {...sure} run={async (v) => { const [x, e] = await proven<{ secret: string; uri: string }>("totp/start", v); if (x) setSecret(x); return e; }} />
              : <Ask key="scan" fields={["totp"]} go="login_2fa_on" close={close} run={(v) => then("totp/on", { totp: v.totp })} aside={<Qr text={secret.uri} label={t("me_2fa_scan")} className="w-46" />}>
                <p className="text-pretty font-medium leading-snug">{t("me_2fa_scan")}</p>
                <p className="select-text text-[15px] font-semibold leading-snug tracking-[.04em] text-soft">{secret.secret.replace(/\s/g, "").match(/.{1,4}/g)?.join(" ")}</p>
              </Ask>)}
          <Row k="me_recovery"><Pill onClick={() => show("recovery")}>{t("new_code")}</Pill></Row>
          {open === "recovery" && (code ? (
            <motion.div initial={{ opacity: 0, y: -8 }} animate={{ opacity: 1, y: 0 }} className="grid justify-items-start gap-3.5 border-b border-line pb-5 pt-3 last:border-0">
              <p className="select-text text-[24px] font-semibold tracking-[.05em]">{code}</p><p className="max-w-[26rem] text-pretty leading-snug">{t("login_rec_why")}</p>
              <div className="flex gap-3"><Copy text={code} className="h-10 px-5 text-[16px]" /><TextButton onClick={close} className="px-3">{t("login_rec_done")}</TextButton></div>
            </motion.div>
          ) : <Ask {...sure} run={async (v) => { const [x, e] = await proven<{ recovery: string }>("recovery", v); if (x) setCode(groups(x.recovery)); return e; }} />)}
          {(l.discord || a.discord) && <Row k="me_discord" hint={a.discord}><Pill onClick={() => (a.password ? show("discord") : say({ k: "login_need_password" }))}>{t(a.discord ? "unpair" : "connect")}</Pill></Row>}
          {open === "discord" && (a.discord ? <Ask key="off" {...sure} go="unpair" run={(v) => finish("discord/unlink", v)} />
            : <Ask key="on" {...sure} browser run={async (v) => { const [r, e] = await attempt<{ stopped?: boolean }>("account_discord", { what: "discord/link", args: { password: v.old } }); if (r && !r.stopped) { close(); void load(); } return e; }} />)}
        </Group>
      </div>
      <div className="min-w-0 space-y-10">
        <Group name={t("me_devices")}>
          {[...a.devices].sort((x, y) => +y.here - +x.here || y.seen - x.seen).map((d) => <Line key={d.id} name={device(d)} hint={!d.here && t("me_seen", { at: moment(d.seen) })}>{!d.here && <Pill onClick={() => void plainly("devices/remove", { id: d.id })}>{t("login_out")}</Pill>}</Line>)}
          {others.length > 1 && <TextButton onClick={() => void plainly("devices/remove", { all_others: true })} className="mt-2 h-10">{t("me_others_out")}</TextButton>}
        </Group>
        <div>
          {open !== "delete" ? <TextButton onClick={() => show("delete")} className="h-10">{t("me_delete")}</TextButton>
            : <Ask {...sure} go={a.password ? "me_delete_yes" : sure.go} grave run={(v) => finish("delete", v)}><p className="text-pretty font-medium leading-snug">{t("me_delete_ask")}</p></Ask>}
        </div>
      </div>
    </div>
  );
}
