// What the slice in the wordmark can do. Every act has a preparation, a push and a way back to rest; it runs once, ends by itself and leaves no trace.
// An act is worked out in one go before it begins. Then only `transform` and `opacity` move, which the compositor does alone: the main thread and the graphics card may be busy with other things.
import { pace } from "./Party";
import { Slice, shape } from "./slice";

const clamp = (x: number) => Math.min(1, Math.max(0, x)), LONGEST = 2.6, RATE = 60, SWING = 2.2;
/** 0 at both ends, 1 in the middle: the path of something thrown. */
const arc = (t: number) => (t > 0 && t < 1 ? 4 * t * (1 - t) : 0);
const out = (t: number) => 1 - (1 - clamp(t)) ** 3, inn = (t: number) => clamp(t) ** 3;
/** Something soft that is pushed and comes to rest. */
class Spring {
  x = 0; v = 0; to = 0;
  constructor(private k: number, private c: number) {}
  kick(v: number) { this.v += v; }
  step(dt: number) { for (let n = Math.max(1, Math.ceil(dt * 240)), d = dt / n; n > 0; n--) { this.v += (-this.k * (this.x - this.to) - this.c * this.v) * d; this.x += this.v * d; } return this.x; }
}
type Pose = { /** the letters, downwards: kept because the springs go on */ up?: number[]; angle?: number; open?: number; lean?: number; burst?: number | number[]; x?: number; y?: number; squash?: number; size?: number; /** the bauble with its thread, downwards */ drop?: number; letters?: Spring[]; fade?: number[] };
/** The bauble on its thread, pushed to the left (or the right, where the letters are close); it hangs still after two seconds. */
const sway = (t: number, way: number, deg: number) => (t <= 0 || t >= SWING ? 0 : way * (way < 0 ? 0.6 : 1) * deg * 1.35 * Math.exp(-1.9 * t) * Math.sin((2 * Math.PI * t) / 0.95) * Math.min(1, (SWING - t) / 0.4));

/** The samples a line through all of them needs, so that it is nowhere further away than `close`. */
function bends(v: number[][], close: number) {
  const keep = [0];
  for (let i = 1, a = 0; i < v.length; i++) {
    let ok = i < v.length - 1;
    for (let k = a + 1; ok && k <= i; k++) ok = v[k].every((x, c) => Math.abs(x - v[a][c] - ((v[i + 1][c] - v[a][c]) * (k - a)) / (i + 1 - a)) <= close);
    if (!ok) { keep.push(i); a = i; }
  }
  return keep;
}

export class Rig {
  private undo: (() => void)[] = []; private pushed: [at: number, way: number, deg: number] | null = null;
  busy = false;
  constructor(private el: HTMLElement, private hangs: boolean) {}
  private q<T extends Element = HTMLElement>(s: string) { return this.el.querySelector<T>(s)!; }
  /** Width of the slice on the page. */
  private get size() { return this.q("i").offsetWidth; }

  /** Ends whatever runs, at its end. */
  stop() { this.busy = false; for (const a of this.el.getAnimations({ subtree: true })) a.cancel(); for (const f of this.undo.splice(0)) f(); }
  /** `frame` gets the time since the beginning in seconds and says how everything stands then. With `ready` the first picture waits for it. */
  private play(time: number, frame: (t: number, dt: number) => Pose, ready?: Promise<boolean>) {
    this.stop(); this.busy = true; this.pushed = null;
    const rate = Math.max(pace(), time / LONGEST), long = this.hangs ? Math.max(time, SWING + 0.45) : time, n = Math.round(long * RATE), all: (Pose & { tilt: number })[] = [], R = this.size;
    for (let i = 0; i <= n; i++) { const t = i / RATE, p = frame(t, i ? 1 / RATE : 0), s = this.pushed as [number, number, number] | null; all.push({ ...p, up: p.letters?.map((l) => l.x), tilt: s ? sway(t - s[0], s[1], s[2]) : 0 }); }
    const strip = this.strip(all, R), run = [strip.box.animate(strip.keys, { duration: (long * 1000) / rate, fill: "both" })];
    const move = (e: Element, f: (p: Pose & { tilt: number }) => number[], close: number, write: (v: number[]) => Keyframe) => {
      const v = all.map(f), k = bends(v, close); if (k.length > 2 || v[0].some((x, i) => x !== v[n][i])) run.push(e.animate(k.map((i) => ({ ...write(v[i]), offset: i / n })), { duration: (long * 1000) / rate, fill: "both" }));
    };
    move(strip.box.parentElement!, ({ angle = 0 }) => [angle], 0.4, ([a]) => ({ transform: `rotate(${a.toFixed(2)}deg)` }));
    // `em` stands on its lower edge; what only gets bigger or smaller stays where it is
    move(this.q("em"), ({ x = 0, y = 0, squash = 0, size = 0 }) => [x, y + (size * R) / 2, (1 - squash * 0.72) * (1 + size) * R, (1 + squash) * (1 + size) * R], 0.1, ([x, y, w, h]) => ({ transform: `translate(${x.toFixed(2)}px,${y.toFixed(2)}px) scale(${(w / R).toFixed(4)},${(h / R).toFixed(4)})` }));
    if (this.hangs) move(this.q("i"), ({ drop = 0, tilt }) => [drop, tilt * 2], 0.1, ([y, a]) => ({ transform: `translateY(${y.toFixed(2)}px) rotate(${(a / 2).toFixed(3)}deg)` }));
    if (all[0].letters) this.el.querySelectorAll(".range > span").forEach((e, i) => move(e, ({ up, fade }) => [up![i], fade ? fade[i] * 5 : 5], 0.1, ([y, o]) => ({ transform: `translateY(${y.toFixed(2)}px)`, opacity: o / 5 })));
    run[0].onfinish = () => this.stop();
    if (ready) { run.forEach((a) => a.pause()); void ready.then((yes) => (yes ? run.forEach((a) => a.play()) : this.stop())); }
  }
  /** Every outline the slice has during an act, drawn once side by side; the window in front of them shows one after the other. */
  private strip(all: Pose[], R: number) {
    const far = Math.max(...all.map(({ burst: b = 0 }) => (typeof b === "number" ? b : Math.max(...b)))), side = Math.ceil((R * (112 + 2 * far)) / 100), cols = 8, keys: Keyframe[] = [], seen: Pose[] = [];
    let last = "";
    all.forEach((p, i) => {
      const { open = 0, lean = 0, burst = 0 } = p, b = [burst].flat(), key = `${Math.round(open * 60)}|${Math.round(lean * 2.5)}|${b.map((x) => Math.round(x * 3))}`;
      if (key !== last) { last = key; seen.push(p); const k = seen.length - 1; keys.push({ transform: `translate(${-(k % cols) * side}px,${-Math.floor(k / cols) * side}px)`, offset: i / (all.length - 1), easing: "step-end" }); }
    });
    keys.push({ ...keys[keys.length - 1], offset: 1 });
    const turn = document.createElement("s"), box = document.createElement("div"), svg = this.q<SVGElement>("em svg"), px = side * 2, z = (R * 2) / 100, colour = getComputedStyle(svg).fill;
    turn.className = "turn"; turn.style.width = turn.style.height = `${side}px`; turn.style.margin = `${-side / 2}px`; box.style.width = `${cols * side}px`;
    // one row at a time, so that the first picture does not have to wait for the last
    const row = (from: number) => {
      const paper = document.createElement("canvas"), c = paper.getContext("2d", { willReadFrequently: true })!; paper.width = cols * px; paper.height = px; paper.style.height = `${side}px`;
      c.fillStyle = c.strokeStyle = colour; c.lineJoin = "round";
      seen.slice(from, from + cols).forEach(({ open = 0, lean = 0, burst = 0 }, k) => {
        const s = shape(open, lean, burst), d = new Path2D(s.d); c.setTransform(z, 0, 0, z, (k + 0.5) * px - 50 * z, px / 2 - 50 * z);
        c.lineWidth = s.edge; c.fill(d); c.stroke(d);
        if (s.rind > 0.15) { c.lineWidth = s.rind; c.beginPath(); c.arc(50, 50, 50 - s.rind / 2, 0, 7); c.stroke(); }
      });
      box.append(paper); if (from + cols < seen.length) next = window.setTimeout(row, 0, from + cols);
    };
    let next = 0; row(0);
    turn.append(box); this.q("em").append(turn); svg.style.opacity = "0"; this.undo.push(() => { clearTimeout(next); turn.remove(); svg.style.opacity = ""; });
    return { box, keys };
  }
  /** Runs every step once, as soon as its time has come. */
  private cues(...all: [at: number, run: () => void][]) { let i = 0; return (t: number) => { while (i < all.length && t >= all[i][0]) all[i++][1](); }; }
  private push(at: number, way: number, deg: number) { this.pushed = [at, way, deg]; }
  private letters() { return Array.from({ length: 5 }, () => new Spring(620, 24)); }

  // ---------------------------------------------------------------- small ones: one piece further, once around. The slice looks the same after every sixth.
  private turn(deg: number, ms: number, easing: string) { if (!this.busy) this.q(".spin").animate({ transform: ["rotate(0deg)", `rotate(${deg}deg)`] }, { duration: ms / pace(), easing }); }
  step(way = 1, ms = 320) { this.turn(60 * way, ms, "cubic-bezier(.34,1.25,.64,1)"); }
  /** The same at work, like the hand of a clock: a breath back, on, and still. */
  beat() { if (!this.busy) this.q(".spin").animate([{ transform: "rotate(0deg)", easing: "cubic-bezier(.3,0,.5,1)" }, { transform: "rotate(-7deg)", offset: 0.24, easing: "cubic-bezier(.5,0,.3,1)" }, { transform: "rotate(65deg)", offset: 0.64, easing: "cubic-bezier(.4,0,.5,1)" }, { transform: "rotate(58.8deg)", offset: 0.82, easing: "cubic-bezier(.4,0,.6,1)" }, { transform: "rotate(60deg)" }], { duration: 560 / pace() }); }
  around(ms = 700) { this.turn(360, ms, "cubic-bezier(.22,1,.36,1)"); }
  /** On its own the bauble only swings; inside an act the swing belongs to it. */
  swing(way = 1, deg = 4) { if (this.hangs && !this.busy) this.q("i").animate(Array.from({ length: 67 }, (_, i) => ({ transform: `rotate(${sway((i / 66) * SWING, way, deg).toFixed(3)}deg)` })), { duration: (SWING * 1000) / pace() }); }

  // ---------------------------------------------------------------- at work: opens, turns and rolls shut
  run(time = 1.6) {
    const s = new Slice(), cue = this.cues([0, () => s.run(300)], [time, () => s.halt(1.1)]);
    this.play(time + 1.3, (t, dt) => { cue(t); s.step(dt); return { angle: s.angle, open: s.open, lean: s.lean }; });
  }

  // ---------------------------------------------------------------- the program opens: in from the edge of the window without slipping, a little too far and back
  open(ready: Promise<boolean>) {
    const R = this.size / 2, s = new Slice(), all = this.letters(), deg = 180 / Math.PI / R, x = this.hangs ? new Spring(150, 13.5) : new Spring(64, 11.6);
    x.x = this.hangs ? -120 : -(this.q("i").getBoundingClientRect().left + 2 * R + 6); all.forEach((a) => { a.x = 9; }); s.angle = this.hangs ? -420 : x.x * deg; s.open = 1;
    if (this.hangs) { s.speed = 640; s.halt(1.3); }
    this.play(this.hangs ? 2.5 : 1.7, (t, dt) => {
      x.step(dt); if (this.hangs) { s.step(dt); if (!this.pushed && t >= 0.42) this.push(t, 1, 4.5); } else s.follow(x.x * deg, dt);
      const at = all.map((_, i) => t - 0.3 - i * 0.05); all.forEach((l, i) => { if (at[i] > 0) l.step(dt); });
      return { angle: s.angle, open: s.open, lean: s.lean, ...(this.hangs ? { drop: x.x } : { x: x.x }), letters: all, fade: at.map((a) => clamp(a / 0.14)) };
    }, ready);
  }

  // ---------------------------------------------------------------- a win
  win(kind: "roll" | "burst" | "juice") { this[kind](); }
  /** Crouches, jumps, opens in the air, lands with its weight and rolls to rest. */
  roll() {
    const s = new Slice(), q = new Spring(820, 23), all = this.letters(), A = 0.17, T = 0.6, L = A + T, S = 0.24;
    const cue = this.cues([0, () => { q.to = -0.14; }], [A - 0.03, () => { q.to = 0; q.kick(3.4); s.run(640, 10); }], [A, () => this.push(A, 1, 5)], [A + 0.32, () => s.halt(0.95)], [L, () => q.kick(-5.2)], ...all.map((l, i): [number, () => void] => [L + 0.015 + i * 0.032, () => l.kick(-62 + i * 7)]), [L + S, () => q.kick(-1.2)]);
    this.play(1.75, (t, dt) => {
      cue(t); s.step(dt); q.step(dt); all.forEach((l) => l.step(dt)); if (t < A - 0.03) s.angle = -16 * out(t / A);
      const h = arc((t - A) / T), h2 = arc((t - L) / S);
      return { angle: s.angle, open: s.open, lean: s.lean, burst: 19 * h * h * clamp((s.open - 0.86) / 0.14) ** 1.5, ...(this.hangs ? { size: q.x * 0.4 } : { y: -20 * h - 3.2 * h2, squash: q.x, letters: all }) };
    });
  }
  /** Draws breath, flies apart, hangs for a moment and snaps together piece by piece. */
  burst() {
    const q = new Spring(700, 22), all = this.letters(), A = 0.17, B = A + 0.24, C = 0.19, last = B + C + 5 * 0.035;
    const cue = this.cues([0, () => { q.to = -0.13; }], [A, () => { q.to = 0; q.kick(4.5); }], ...Array.from({ length: 6 }, (_, i): [number, () => void] => [B + C + i * 0.035, () => q.kick(-0.75)]), ...all.map((l, i): [number, () => void] => [A + 0.03 + i * 0.03, () => l.kick(-34 + i * 5)]));
    this.play(1.35, (t, dt) => {
      cue(t); q.step(dt); all.forEach((l) => l.step(dt));
      const fly = Array.from({ length: 6 }, (_, i) => { const back = (t - B - i * 0.035) / C; return t < A ? 0 : 26 * out((t - A) / 0.2) + 3 * clamp((t - A) / 0.4) - 29 * inn(back); });
      const open = t < A ? 0 : t < last - 0.06 ? out((t - A) / 0.07) : 1 - out((t - last + 0.06) / 0.2);
      return { angle: t < A ? -20 * out(t / A) : -20 + 200 * out((t - A) / 0.95), lean: 9 * out((t - A) / 0.1) * (1 - out((t - B) / 0.35)), open, burst: fly.map((f) => Math.max(0, f)), size: q.x, letters: this.hangs ? undefined : all };
    });
  }
  /** Hops, is squeezed by its own weight when it lands, and the juice flies. */
  juice() {
    const q = new Spring(520, 15), all = this.letters(), A = 0.15, T = 0.46, L = A + T;
    const cue = this.cues([0, () => { q.to = -0.13; }], [A - 0.03, () => { q.to = 0; q.kick(3); this.push(A, 1, 3); }], [L, () => q.kick(-8.5)], ...all.map((l, i): [number, () => void] => [L + 0.015 + i * 0.03, () => l.kick(-44 + i * 5)]));
    this.play(1.5, (t, dt) => { cue(t); q.step(dt); all.forEach((l) => l.step(dt)); const h = arc((t - A) / T); return { angle: 60 * out((t - A) / (T * 1.05)), ...(this.hangs ? { size: q.x * 0.5 } : { y: -12 * h, squash: q.x, letters: all }) }; });
    this.drops(L + 0.025);
  }
  private drops(at: number) {
    const px = this.size / 43, T = 0.52, n = 16, g = 330;
    // where it leaves the rim (degrees from straight up), speed sideways and upwards (px/s), size. They come from behind the slice and fall.
    for (const [deg, vx, vy, r] of [[-74, -62, 92, 3.3], [-46, -34, 138, 2.2], [-15, -13, 118, 1.5], [38, 30, 150, 2.7], [71, 58, 104, 1.8]]) {
      const d = document.createElement("s"), a = (deg * Math.PI) / 180; d.className = "drop"; d.style.width = d.style.height = `${2 * r * px}px`; d.style.margin = `${-r * px}px`;
      this.q("i").insertBefore(d, this.q("em")); this.undo.push(() => d.remove());
      d.animate(Array.from({ length: n + 1 }, (_, i) => { const t = (i / n) * T, x = Math.sin(a) * 15 + vx * t, y = 5 - Math.cos(a) * 11 - vy * t + (g * t * t) / 2, v = g * t - vy, long = 1 + Math.min(0.75, Math.hypot(vx, v) / 200); return { transform: `translate(${(x * px).toFixed(2)}px,${(y * px).toFixed(2)}px) rotate(${((Math.atan2(vx, -v) * 180) / Math.PI).toFixed(1)}deg) scale(${(1 / Math.sqrt(long)).toFixed(3)},${Math.sqrt(long).toFixed(3)})`, opacity: Math.min(1, (1 - i / n) / 0.35) }; }), { duration: (T * 1000) / pace(), delay: (at * 1000) / pace(), fill: "forwards" });
    }
  }
  /** Three crowns: wide open, twice around, and home. */
  crowns(juice = false) {
    const s = new Slice(), q = new Spring(820, 23), all = this.letters(), A = 0.2, T = 0.74, L = A + T, S = 0.44, M = L + S;
    const cue = this.cues([0, () => { q.to = -0.2; }], [A - 0.03, () => { q.to = 0; q.kick(3.8); s.run(640, 10); this.push(A, 1, 6); }], [L, () => q.kick(-4.4)], [L + 0.1, () => s.halt(1.15)], [M, () => q.kick(-4)], ...all.flatMap((l, i): [number, () => void][] => [[L + 0.015 + i * 0.03, () => l.kick(-46 + i * 5)], [M + 0.015 + i * 0.03, () => l.kick(-62 + i * 7)]]).sort((a, b) => a[0] - b[0]));
    this.play(2.45, (t, dt) => {
      cue(t); s.step(dt); q.step(dt); all.forEach((l) => l.step(dt)); if (t < A - 0.03) s.angle = -18 * out(t / A);
      const h = arc((t - A) / T), h2 = arc((t - L) / S);
      return { angle: s.angle, open: s.open, lean: s.lean, burst: 22 * (h * h + 0.5 * h2) * clamp((s.open - 0.86) / 0.14) ** 1.5, ...(this.hangs ? { size: q.x * 0.4 } : { y: -18 * h - 9 * h2, squash: q.x, letters: all }) };
    });
    if (juice) for (const at of [L, M]) this.drops(at + 0.03);
  }
}
