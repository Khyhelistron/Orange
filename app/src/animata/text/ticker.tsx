// Animata "Ticker" (MIT). Changed: the reels are moved by the graphics card alone (Web Animations, only `transform`), turn the way the number
// goes and no further than they have to, and keep their place when the number gets longer.
import { useReducedMotion } from "motion/react";
import { useLayoutEffect, useRef } from "react";
import { cn } from "@/lib/utils";

const EASE = "cubic-bezier(.22,.9,.24,1)";
export type How = "roll" | "flip";
const digit = (c?: string) => c !== undefined && /\d/.test(c);
/** The digits a reel shows on its way: up or down to the new one, at most nine steps. A first time it comes from six away. */
function way(from: string | undefined, to: string, up: boolean) {
  if (!digit(to)) return [to];
  const d = up ? 1 : 9, out = [digit(from) ? from! : String((+to + (10 - d) * 6) % 10)];
  while (out.at(-1) !== to) out.push(String((+out.at(-1)! + d) % 10));
  return out;
}
export const Glyph = ({ c }: { c: string }) => (c === "+" || c === "−" ? <i className={cn("sign", c === "+" && "plus")} /> : c);

function Reel({ to, from, up, order, how }: { to: string; from?: string; up: boolean; order: number; how: How }) {
  const strip = useRef<HTMLSpanElement>(null), old = useRef<HTMLSpanElement>(null), still = useReducedMotion(), list = way(from, to, up), n = list.length;
  useLayoutEffect(() => {
    const e = strip.current;
    if (!e || still || (n < 2 && how === "roll") || from === to) return;
    const delay = order * 60;
    if (how === "flip") {
      const a = old.current?.animate([{ transform: "rotateX(0)", opacity: 1 }, { transform: "rotateX(-90deg)", opacity: 0.4 }], { duration: 170, delay, easing: "ease-in", fill: "both" });
      const b = e.animate([{ transform: "rotateX(90deg)", opacity: 0.4 }, { transform: "rotateX(0)", opacity: 1 }], { duration: 320, delay: delay + 170, easing: "cubic-bezier(.2,1.3,.4,1)", fill: "backwards" });
      return () => { a?.cancel(); b.cancel(); };
    }
    // downwards the strip hangs the other way round, so that the digits always follow the number
    const far = `translateY(${(up ? 1 : -1) * ((n - 1) / n) * 100}%)`, run = e.animate([{ transform: far }, { transform: "none" }], { duration: Math.min(1050, 420 + n * 75), delay, easing: EASE, fill: "backwards" });
    return () => run.cancel();
  }, []);
  if (!digit(to)) return <span className="inline-block h-full"><Glyph c={to} /></span>;
  if (how === "flip") return <span className="relative inline-block h-full [perspective:3em]"><span ref={strip} className="inline-block [backface-visibility:hidden]">{to}</span>{digit(from) && from !== to && !still && <span ref={old} aria-hidden className="absolute inset-0 [backface-visibility:hidden]">{from}</span>}</span>;
  // only the last digit takes part in the layout, the others hang above or below it
  const rest = list.slice(0, -1);
  return (
    <span className="relative inline-block h-full [overflow-y:clip]">
      <span className="invisible">{to}</span>
      <span ref={strip} aria-hidden className={cn("absolute inset-x-0 flex flex-col", up ? "bottom-0" : "top-0")}>
        {(up ? list : [to, ...rest.toReversed()]).map((d, i) => <span key={i} className="block h-[1.16em] shrink-0">{d}</span>)}
      </span>
    </span>
  );
}

export default function Ticker({ value, before, up = true, how = "roll", className }: { value: string; before?: string; up?: boolean; how?: How; className?: string }) {
  const now = [...value], old = [...(before ?? "")];
  return (
    <span role="img" aria-label={value} className={cn("flex h-[1.16em] whitespace-pre leading-[1.16] lining-nums tabular-nums", className)}>
      {now.map((c, i) => { const k = now.length - i; return <Reel key={`${value}${k}`} to={c} from={old[old.length - k]} up={up} order={i} how={how} />; })}
    </span>
  );
}
