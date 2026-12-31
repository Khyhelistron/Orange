// Changing clothes: the new skin spreads from where the finger was.
import { flushSync } from "react-dom";
import { change } from "./store";
import { load, skinOf } from "./wardrobe";

export const wantDark = (theme: string) => theme === "dark" || (theme === "system" && matchMedia("(prefers-color-scheme: dark)").matches);

export async function wear(id: string, at?: { x: number; y: number }) {
  const s = skinOf(id), go = () => flushSync(() => change({ skin: s.id, home_chart: "" }));
  await load(s);
  if (!document.startViewTransition || matchMedia("(prefers-reduced-motion: reduce)").matches || document.hidden) return go();
  const v = document.startViewTransition(go), x = at?.x ?? innerWidth / 2, y = at?.y ?? innerHeight / 2, r = Math.hypot(Math.max(x, innerWidth - x), Math.max(y, innerHeight - y));
  await v.ready.catch(() => undefined);
  document.documentElement.animate({ clipPath: [`circle(0 at ${x}px ${y}px)`, `circle(${r}px at ${x}px ${y}px)`] }, { duration: 620, easing: "cubic-bezier(.32,.02,.18,1)", pseudoElement: "::view-transition-new(root)" });
}
