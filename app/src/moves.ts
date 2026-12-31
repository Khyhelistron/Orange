// How one page gives way to the next. Written as `transform`, so that the compositor moves them alone; the kit shows the same.
import type { Variants } from "motion/react";
import type { Skin } from "./skin";
import { IN, OUT } from "./Party";

/** Where a page comes from; `d` is 1 to the right, -1 to the left. The old page only fades: two pages on the move are one too many. */
const FROM: Record<Skin["move"]["page"], (d: number) => string> = { rise: () => "translateY(10px)", slide: (d) => `translateX(${24 * d}px)`, zoom: () => "scale(0.985)", fade: () => "none", none: () => "none" };
/** For a `motion` element inside `AnimatePresence mode="wait"`, both with `custom={d}`: `<motion.main custom={d} {...pageMove(skin.move)}>`. */
export function pageMove({ page, pace }: Skin["move"], still = false) {
  const no = still || page === "none", home = { rise: "translateY(0px)", slide: "translateX(0px)", zoom: "scale(1)", fade: "none", none: "none" }[page];
  const variants: Variants = {
    in: (d: number) => (no ? { opacity: 1 } : { opacity: 0, transform: FROM[page](d) }),
    on: { opacity: 1, ...(!no && { transform: home, transitionEnd: { transform: "none" } }), transition: { duration: no ? 0 : 0.18 / pace, ease: OUT } },
    out: { opacity: no ? 1 : 0, transition: { duration: no ? 0 : 0.09 / pace, ease: IN } },
  };
  return { variants, initial: "in", animate: "on", exit: "out" };
}
