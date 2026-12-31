// How a drawing appears. The drawing itself is finished from the start and never drawn again; only its frame moves, and the graphics card does that alone.
import { useReducedMotion } from "motion/react";
import { type ReactNode, useLayoutEffect, useRef } from "react";
import { cn } from "@/lib/utils";

/** `draw`: from left to right (the frame comes in, its content goes the other way by the same amount). `from`: the part of the width that was there before. `base`: the height from which it rises. */
export default function Enter({ how, id, from = 0, base = "100%", ms = 1000, children, className }: { how: "draw" | "rise" | "pop" | "none"; id: string; from?: number; base?: string; ms?: number; children: ReactNode; className?: string }) {
  const frame = useRef<HTMLDivElement>(null), inner = useRef<HTMLDivElement>(null), still = useReducedMotion(), seen = useRef("");
  useLayoutEffect(() => {
    if (still || how === "none" || seen.current === how + id) return;
    seen.current = how + id;
    const f = frame.current!, i = inner.current!, o: KeyframeAnimationOptions = { duration: from ? 520 : ms, easing: "cubic-bezier(.3,.55,.2,1)", fill: "backwards" }, away = (1 - from) * 100;
    const run = how === "draw" ? [f.animate([{ transform: `translateX(${-away}%)` }, { transform: "none" }], o), i.animate([{ transform: `translateX(${away}%)` }, { transform: "none" }], o)]
      : from ? [] : how === "rise" ? [i.animate([{ transform: "scaleY(0)" }, { transform: "none" }], { ...o, duration: 620, easing: "cubic-bezier(.2,.9,.25,1.12)" })] : [i.animate([{ transform: "scale(.94)", opacity: 0 }, { transform: "none", opacity: 1 }], { ...o, duration: 420, easing: "cubic-bezier(.2,.8,.2,1)" })];
    return () => { for (const r of run) r.cancel(); };
  }, [id, how, still]);
  return <div ref={frame} className={cn("absolute inset-0", how === "draw" && "overflow-hidden", className)}><div ref={inner} className="absolute inset-0" style={{ transformOrigin: `50% ${base}` }}>{children}</div></div>;
}
