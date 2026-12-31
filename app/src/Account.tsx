// The trophies: an e-mail address, the link from Supercell's mail, done. Orange fills in Supercell's page by itself (setup/account.rs).
import { useEffect, useRef, useState } from "react";
import { cn } from "@/lib/utils";
import { call, t, useStore } from "./store";
import { Field, Pill, TextButton } from "./ui";

/** The player's tag. Orange copies it out of the game itself; typing it stays possible. */
export function TagField({ id, className }: { id: string; className?: string }) {
  const s = useStore().s!, a = s.settings.instances.find((x) => x.id === id)!, busy = !!s.bots.find((x) => x.id === id)?.tag_busy;
  return (
    <div className={cn("flex items-center gap-3", className)}>
      <Pill onClick={() => !busy && void call("fetch_tag", { id })} className={busy ? "opacity-60" : ""}>{t(busy ? "tag_busy" : "tag_fetch")}</Pill>
      <Field label={t("acc_tag")} value={a.tag && `#${a.tag}`} placeholder="#2PY0…" onSave={(tag) => void call("account_set", { id, patch: { tag } })} className="w-40" />
    </div>
  );
}

/** `big`: the size of the setup page, otherwise that of the settings. `later` puts it off. */
export function KeySteps({ big, later }: { big?: boolean; later?: () => void }) {
  const s = useStore().s!, a = s.setup.account, c = s.settings.trophies, me = s.settings.instances[0];
  const [mail, setMail] = useState(c.email), [agreed, setAgreed] = useState(false), [link, setLink] = useState(""), asked = useRef(false);
  // the tag is the last thing missing: Orange gets it out of the game by itself, and with it everything is done
  useEffect(() => {
    if (!c.api_key_set) return;
    if (me.tag) void call("check_player", { id: me.id }).then((x) => x && void call("setup_do", { what: "done" }));
    else if (!asked.current) { asked.current = true; void call("fetch_tag", { id: me.id }); }
  }, [c.api_key_set, me.tag]);
  const field = cn("flat min-w-0 rounded-pill font-semibold placeholder:font-medium placeholder:text-soft/70 select-text", big ? "h-[clamp(42px,6.6vh,52px)] w-full px-6 text-[clamp(16px,2.5vh,19px)]" : "h-9 w-full px-5 text-[16px]");
  const main = cn("rounded-pill bg-primary font-semibold text-on transition-transform active:scale-[.98] disabled:opacity-40", big ? "h-[clamp(46px,7.6vh,60px)] px-8 text-[clamp(17px,2.6vh,20px)]" : "h-9 px-5 text-[16px]");
  const side = cn("rounded-pill font-semibold flat transition-transform active:scale-[.98]", big ? "h-[clamp(46px,7.6vh,60px)] px-8 text-[clamp(17px,2.6vh,20px)]" : "h-9 px-4.5 text-[16px]");
  const Later = later && <button type="button" onClick={later} className={side}>{t("su_later_btn")}</button>;
  const paste = (v: string) => { setLink(v); if (/verify\/\S{16}/.test(v)) void call("key_link", { link: v }); };
  return (
    <div className={cn("grid", big ? "gap-[1.8vh] text-[clamp(16px,2.4vh,18px)]" : "gap-4 py-3")}>
      <p aria-live="polite" className={cn("text-pretty", big ? "max-w-[32em] text-[clamp(17px,2.6vh,20px)]" : "text-soft leading-snug")}>{a.busy && !a.say ? t("ac_busy") : t(c.api_key_set ? "ac_ready" : a.mailed ? { k: "ac_sent", a: { mail: c.email } } : "su_tr_why")}</p>
      {a.busy && !a.say && <span className="h-1.5 w-54 overflow-hidden rounded-pill bg-[var(--line)]"><i className="sweep block h-full w-1/3 rounded-pill bg-primary" /></span>}
      {c.api_key_set ? (
        <div className="grid justify-items-start gap-[2.4vh]"><TagField id={me.id} />{Later}</div>
      ) : a.mailed ? (
        <form inert={a.busy} className={cn("grid max-w-[34em] gap-[2vh] transition-opacity", a.busy && "opacity-40")} onSubmit={(e) => { e.preventDefault(); void call("key_link", { link }); }}>
          <label className="grid gap-1.5 font-semibold">{t("ac_link")}<input value={link} autoFocus={big} placeholder="https://developer.clashroyale.com/#/verify/…" spellCheck={false} autoComplete="off" onChange={(e) => paste(e.target.value)} className={field} /></label>
          <div className="flex flex-wrap gap-3">{link && <button type="submit" className={main}>{t("ac_finish")}</button>}<button type="button" onClick={() => void call("key_other")} className={side}>{t("ac_other")}</button>{Later}</div>
        </form>
      ) : (
        <form noValidate inert={a.busy} className={cn("grid gap-[2vh] transition-opacity", big ? "max-w-[38em]" : "gap-3.5", a.busy && "opacity-40")} onSubmit={(e) => { e.preventDefault(); void call("key_mail", { mail, agreed }); }}>
          <label className="grid gap-1.5 font-semibold">{t("ac_mail")}<input type="email" value={mail} spellCheck={false} autoComplete="off" onChange={(e) => setMail(e.target.value)} className={field} /></label>
          <label className="flex items-start gap-3 text-pretty leading-snug">
            <input type="checkbox" checked={agreed} onChange={(e) => setAgreed(e.target.checked)} className="mt-px size-5.5 shrink-0 accent-primary dark:[color-scheme:dark]" />
            <span>{t("ac_agree").split(/\[(.+?)\]/).map((x, i) => (i % 2 ? <button key={i} type="button" onClick={() => void call("web", { page: i === 1 ? "terms" : "privacy" })} className="font-semibold underline decoration-primary decoration-2 underline-offset-3">{x}</button> : x))}</span>
          </label>
          <div className="flex flex-wrap gap-3"><button type="submit" disabled={!mail || !agreed} className={main}>{t("ac_make")}</button><button type="button" onClick={() => void call("setup_do", { what: "trophies" })} className={side}>{t("ac_have")}</button>{Later}</div>
          <p className="max-w-[34em] text-pretty text-[15px] leading-snug text-soft">{t("ac_safe")}</p>
        </form>
      )}
      {a.say && <p role="alert" className={cn("max-w-[34em] text-pretty font-semibold", big ? "text-[clamp(16px,2.5vh,19px)]" : "text-[16px]")}>{t(a.say)}</p>}
      {a.busy && a.say && later && <TextButton onClick={later} className="w-fit">{t("su_later_btn")}</TextButton>}
    </div>
  );
}
