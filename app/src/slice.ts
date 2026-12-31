// The slice is the O of the logo. At rest it is a plain slice. When it turns, the rind opens, the pieces part and lean back, and at the end they swing home.
const D = Math.PI / 180, mix = (a: number, b: number, t: number) => a + (b - a) * t;
const at = (r: number, d: number, s = 0, m = 0) => `${(50 + r * Math.sin(d * D) + s * Math.sin(m * D)).toFixed(2)} ${(50 - r * Math.cos(d * D) - s * Math.cos(m * D)).toFixed(2)}`;
const RISE = 10, RIM = 8;
/** open 0: slice with rind, 1: six loose pieces. lean: how far the outer ends stay behind (degrees). burst: how far the pieces fly out, all or each. */
export function shape(open: number, lean = 0, burst: number | number[] = 0) {
  const o = Math.max(0, Math.min(1, open)), g = mix(3.9, 5.2, o), r1 = mix(35, 46.5, o), r0 = Math.max(g / Math.sin(30 * D) * 1.02, mix(0, 19, o));
  const e = (r: number) => 30 - Math.asin(g / r) / D, l = (r: number) => (lean * r) / r1;
  let d = "";
  for (let i = 0; i < 6; i++) {
    const m = 30 + i * 60, out = typeof burst === "number" ? burst : burst[i], p: string[] = [], add = (r: number, x: number) => p.push(at(r, m + x + l(r), out, m));
    for (let k = 0; k <= RISE; k++) { const r = mix(r0, r1, k / RISE); add(r, -e(r)); }
    for (let k = 1; k <= RIM; k++) add(r1, mix(-e(r1), e(r1), k / RIM));
    for (let k = RISE - 1; k >= 0; k--) { const r = mix(r0, r1, k / RISE); add(r, e(r)); }
    for (let k = 1; k < 4; k++) add(r0, mix(e(r0), -e(r0), k / 4));
    d += `M${p.join("L")}Z`;
  }
  return { d, edge: mix(5, 7, o), rind: 9 * (1 - o) };
}
/** Turns the slice like something with weight. `run` sets a speed (degrees per second), `halt` lets it come to rest upright. */
export class Slice {
  angle = 0; speed = 0; lean = 0; open = 0;
  private goal = 0; private pull = 0; private leanV = 0; private openV = 0; private end?: { t: number; T: number; a: number; v: number; way: number };
  run(speed: number, pull = 3.2) { this.goal = speed; this.pull = pull; this.end = undefined; }
  halt(time = 1.1) {
    if (!this.speed) return;
    const s = Math.sign(this.speed), way = s * Math.ceil((s * (this.angle + (this.speed * time) / 2)) / 60) * 60 - this.angle;
    this.end = { t: 0, T: (2 * way) / this.speed, a: this.angle, v: this.speed, way }; this.goal = 0;
  }
  get still() { return !this.goal && !this.end && Math.abs(this.speed) < 1 && Math.abs(this.lean) < 0.1 && Math.abs(this.leanV) < 1 && this.open < 0.004; }
  step(time: number) {
    if (!(time > 0)) return;
    for (let n = Math.max(1, Math.round(time * 240)), dt = time / n; n > 0; n--) {
      const before = this.speed, z = this.end;
      if (z) {
        z.t = Math.min(z.T, z.t + dt); const s = z.t / z.T, a = this.angle;
        this.angle = z.a + z.v * z.T * (s - 6 * s ** 3 + 8 * s ** 4 - 3 * s ** 5) + z.way * (10 * s ** 3 - 15 * s ** 4 + 6 * s ** 5);
        this.speed = (this.angle - a) / dt;
        if (s >= 1) { this.end = undefined; this.speed = 0; this.angle = Math.round(this.angle / 60) * 60; }
      } else { this.speed += (this.goal - this.speed) * (1 - Math.exp(-dt * this.pull)); this.angle += this.speed * dt; }
      this.bend(before, dt);
    }
  }
  /** Turned from outside: the pieces lean and open as if the slice turned by itself. */
  follow(angle: number, time: number) {
    if (!(time > 0)) return;
    const before = this.speed, n = Math.max(1, Math.round(time * 240)); this.speed = (angle - this.angle) / time; this.angle = angle;
    for (let i = 0; i < n; i++) this.bend(i ? this.speed : before, time / n);
  }
  private bend(before: number, dt: number) {
    const push = (this.speed - before) / dt;
    this.leanV += (-110 * this.lean - 9.5 * this.leanV - 8.5 * this.speed - 0.5 * push) * dt; this.lean += this.leanV * dt;
    const want = Math.min(1, Math.max(0, (Math.abs(this.speed) - 40) / 260));
    this.openV += ((want - this.open) * 130 - 21 * this.openV) * dt; this.open += this.openV * dt;
  }
}
