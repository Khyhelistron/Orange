// The big number and the ways in which it changes. Everything here moves only by `transform` and `opacity`, or writes a few digits: no blur, no mask.
import { useReducedMotion } from "motion/react";
import { useLayoutEffect, useRef } from "react";
import Ticker, { Glyph } from "@/animata/text/ticker";
import { cn } from "@/lib/utils";
import type { Skin } from "./skin";

/** Counts from the old number to the new one; the sign and the width stay those of the new one. */
function Counting({ n, from, f }: { n: number; from: number; f: (n: number) => string }) {
  const ref = useRef<HTMLSpanElement>(null), text = f(n), sign = /^[+−]/.exec(text)?.[0] ?? "", still = useReducedMotion();
  useLayoutEffect(() => {
    const e = ref.current!, body = (x: number) => f(x).replace(/^[+−]/, "");
    if (still || from === n) return;
    let id = 0, shown = "";
    const t0 = performance.now(), ms = Math.min(1100, 380 + Math.abs(n - from) * 14), whole = Number.isInteger(n);
    const step = (now: number) => {
      const k = Math.min(1, Math.max(0, now - t0) / ms), v = from + (n - from) * (1 - (1 - k) ** 3), s = body(k === 1 ? n : whole ? Math.round(v) : v);
      if (s !== shown) e.textContent = shown = s;
      if (k < 1) id = requestAnimationFrame(step);
    };
    step(t0);
    return () => { cancelAnimationFrame(id); e.textContent = body(n); };
  }, [n]);
  return <span role="img" aria-label={text} className="flex lining-nums tabular-nums">{sign && <span className="inline-block h-full"><Glyph c={sign} /></span>}<span className="relative"><span className="invisible">{text.slice(sign.length)}</span><span ref={ref} className="absolute right-0 top-0">{text.slice(sign.length)}</span></span></span>;
}
function Fading({ text }: { text: string }) {
  const ref = useRef<HTMLSpanElement>(null), still = useReducedMotion();
  useLayoutEffect(() => { if (still) return; const a = ref.current!.animate([{ opacity: 0, transform: "translateY(.18em)" }, { opacity: 1, transform: "none" }], { duration: 420, easing: "cubic-bezier(.2,.8,.2,1)" }); return () => a.cancel(); }, []);
  return <span ref={ref} role="img" aria-label={text} className="flex whitespace-pre lining-nums tabular-nums">{[...text].map((c, i) => <span key={i} className="inline-block h-full"><Glyph c={c} /></span>)}</span>;
}

/** `from`: the number that stood here before; the same one again does not move. */
export default function BigNumber({ n, f, from, how, className }: { n: number; f: (n: number) => string; from: number | null; how: Skin["home"]["count"]; className?: string }) {
  const text = f(n), same = from === n;
  return (
    <span key={`${how}${text}`} className={cn("flex leading-[1.16]", className)}>
      {how === "up" ? <Counting n={n} from={same ? n : from ?? 0} f={f} /> : how === "fade" && !same ? <Fading text={text} />
        : <Ticker value={text} how={how === "flip" ? "flip" : "roll"} up={Math.abs(n) >= Math.abs(from ?? 0)} before={same || how === "none" || how === "fade" ? text : from === null ? undefined : f(from)} />}
    </span>
  );
}
