// "Report a problem" (report.rs): only on a click, and what goes can be read before. Only there for somebody who is signed in with an account or an invitation.
import { motion } from "motion/react";
import { useEffect, useRef, useState } from "react";
import { cn } from "@/lib/utils";
import { call, type State, t, useStore } from "./store";
import { Pill, Row, TextButton } from "./ui";

export const canReport = (s: State) => !!s.login?.on && s.login.ok && (s.login.kind === "account" || s.login.kind === "invite");

/** Like the other fields (index.css). */
const RING = "focus-visible:outline-2 focus-visible:outline-offset-3 focus-visible:outline-(--ink)";

export function Bug() {
  const s = useStore().s!, [open, setOpen] = useState(false), [note, setNote] = useState(""), [see, setSee] = useState(false), [text, setText] = useState<string | null>(null), [step, setStep] = useState<"" | "busy" | "done">("");
  // What is shown is what is sent: Rust keeps everything but the note as it was at the first question after opening. So they go one after the other.
  const turn = useRef<Promise<unknown>>(Promise.resolve()), begun = useRef(false);
  const ask = <T,>(cmd: string) => { const fresh = !begun.current, r = turn.current.then(() => call<T>(cmd, { note, fresh })); begun.current = true; turn.current = r; return r; };
  useEffect(() => {
    if (!see) return;
    let on = true;
    const id = setTimeout(() => void ask<string>("report_look").then((x) => on && setText(x ?? null)), text === null ? 0 : 250);
    return () => { on = false; clearTimeout(id); };
  }, [see, note]);
  if (!canReport(s)) return null;
  const toggle = () => { setOpen(!open); setStep(""); setSee(false); setText(null); begun.current = false; };
  const send = async () => {
    if (step === "busy") return;
    setStep("busy");
    // `null` is Rust's plain yes; undefined means that it has said why not
    if ((await ask<null>("report_send")) === undefined) return setStep("");
    setOpen(false); setNote(""); setSee(false); setText(null); setStep("done");
  };
  return (
    <div className={cn("border-b border-line last:border-0", open && "*:data-row:border-0")}>
      <Row k="bug" hint={step === "done" && <span role="status">{t("bug_ok")}</span>}><Pill onClick={toggle}>{t(open ? "cancel" : "bug_go")}</Pill></Row>
      {open && (
        <motion.div initial={{ opacity: 0, y: -8 }} animate={{ opacity: 1, y: 0 }} className="grid grid-cols-[minmax(0,1fr)] gap-3.5 pb-4 pt-1">
          <textarea autoFocus value={note} maxLength={1000} rows={4} aria-label={t("bug_note")} placeholder={t("bug_note")} onChange={(e) => setNote(e.target.value)} className={cn("scroll resize-none rounded-2xl px-5 py-3.5 text-[16px] font-medium leading-snug flat placeholder:text-soft/80 select-text", RING)} />
          {see && text !== null && <pre tabIndex={0} aria-label={t("bug_see")} className={cn("scroll max-h-64 whitespace-pre-wrap break-words rounded-2xl px-5 py-3.5 font-sans text-[14px] leading-relaxed text-soft ring-1 ring-line ring-inset select-text", RING)}>{text}</pre>}
          <div className="flex items-center gap-2.5"><Pill onClick={() => void send()} className={cn("transition-opacity", step === "busy" && "opacity-50")}>{t("bug_send")}</Pill>{!see && <TextButton onClick={() => setSee(true)} className="px-3">{t("bug_see")}</TextButton>}</div>
        </motion.div>
      )}
    </div>
  );
}
