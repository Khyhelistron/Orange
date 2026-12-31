// others work on the same files: a page that is filmed or measured does not load itself anew
{ const Real = WebSocket; window.WebSocket = new Proxy(Real, { construct(_, a) { if (![a[1]].flat().includes("vite-hmr")) return new Real(...a); const e = new EventTarget(); return Object.assign(e, { readyState: 1, send() {}, close() {} }); } }); }
// Runs inside the page before the app: a clock that can be stopped and moved by hand, and a stage that plays the part of the Rust side.
(() => {
  // ---------------------------------------------------------------- the clock
  const raf = requestAnimationFrame.bind(window), st = setTimeout.bind(window), realNow = performance.now.bind(performance), RealDate = Date, day0 = RealDate.now() - realNow();
  let frozen = false, v = 0, off = 0, n = 0;
  const now = () => (frozen ? v : realNow() + off), timers = new Map(), frames = new Map();
  performance.now = now;
  window.Date = class extends RealDate { constructor(...a) { if (a.length) super(...a); else super(day0 + now()); } static now() { return day0 + now(); } };
  const due = () => { for (const [id, x] of [...timers].sort((a, b) => a[1].at - b[1].at)) if (x.at <= now() + 0.5 && timers.has(id)) { if (x.every) x.at += x.every; else timers.delete(id); try { x.f(...x.a); } catch (e) { console.error(e); } if (x.every && timers.has(id)) wake(x); } };
  const wake = (x) => { if (!frozen) st(due, Math.max(0, x.at - now())); };
  const add = (f, ms, a, every) => { const x = { f, a, at: now() + Math.max(0, +ms || 0), every: every ? Math.max(4, +ms || 0) : 0 }; timers.set(++n, x); wake(x); return n; };
  window.setTimeout = (f, ms, ...a) => add(f, ms, a); window.setInterval = (f, ms, ...a) => add(f, ms, a, true); window.clearTimeout = window.clearInterval = (id) => void timers.delete(id);
  const flush = () => { const all = [...frames.values()]; frames.clear(); for (const f of all) try { f(now()); } catch (e) { console.error(e); } };
  let asked = false; const ask = () => { if (!asked && !frozen) { asked = true; raf(() => { asked = false; if (!frozen) flush(); }); } };
  window.requestAnimationFrame = (f) => { frames.set(++n, f); ask(); return n; }; window.cancelAnimationFrame = (id) => void frames.delete(id);
  const known = new WeakSet();
  // a start time on the clock that stands still: held at the moment it stands for (motion starts some animations only by this)
  const start = Object.getOwnPropertyDescriptor(Animation.prototype, "startTime"); Object.defineProperty(Animation.prototype, "startTime", { ...start, set(x) { if (!frozen || x === null) return start.set.call(this, x); known.add(this); this.pause(); this.currentTime = now() - x; } });
  const hold = () => { for (const a of document.getAnimations()) if (a.playState === "running") { known.add(a); try { a.pause(); } catch {} } };
  // held from its first moment, not from the next picture on
  const animate = Element.prototype.animate; Element.prototype.animate = function (...x) { const a = animate.apply(this, x); if (frozen) { known.add(a); a.pause(); } return a; };
  const move = (ms) => { for (const a of document.getAnimations()) { if (!known.has(a)) continue; const end = Number(a.effect?.getComputedTiming().endTime ?? 0), t = Number(a.currentTime ?? 0) + ms * a.playbackRate; if (t >= end) { known.delete(a); a.finish(); } else a.currentTime = t; } };
  window.__clock = {
    now, freeze() { v = now(); frozen = true; hold(); }, thaw() { off = v - realNow(); frozen = false; for (const a of document.getAnimations()) if (known.has(a)) { known.delete(a); a.play(); } for (const x of timers.values()) wake(x); if (frames.size) ask(); },
    step(ms) { hold(); v += ms; move(ms); due(); flush(); },
  };

  // ---------------------------------------------------------------- the stage: events and answers as the Rust side sends them
  const ears = {}, set = JSON.parse(sessionStorage.stage ?? "{}");
  const merge = (a, b) => (b && typeof b === "object" && !Array.isArray(b) && a && typeof a === "object" ? Object.fromEntries([...new Set([...Object.keys(a), ...Object.keys(b)])].map((k) => [k, k in b ? merge(a[k], b[k]) : a[k]])) : b);
  const S = (window.__stage = {
    state: null, results: set.results ?? [], calls: [],
    emit(event, payload) { for (const id of ears[event] ?? []) { const m = { event, id: 0, payload: structuredClone(payload) }; window.__TAURI_INTERNALS__.runCallback ? window.__TAURI_INTERNALS__.runCallback(id, m) : window[`_${id}`]?.(m); } },
    tell() { S.emit("state", S.state); }, bot(p) { Object.assign(S.state.bots[0], p); S.tell(); },
    phase(phase, more = {}) { const b = S.state.bots[0]; Object.assign(b, { phase, running: phase !== "stopped" && phase !== "starting", want: phase !== "stopped", ...more }); S.emit("phase", { iid: "1", phase }); S.tell(); },
    live(k, e, tw, cr) { S.emit("live", { iid: "1", k, e, tw, cr }); },
    match(result, own, enemy) { const d = new Date(day0 + now()), t = d.toTimeString().slice(0, 8), date = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`; S.results.push(result[0]); const s = S.state.bots[0].session; s.matches++; s[{ win: "wins", loss: "losses", draw: "draws" }[result]]++; S.emit("match", { iid: "1", match_id: `m${date.slice(5).replace("-", "")}_${t.replace(/:/g, "")}`, date, t, ticks: 3000, result, crowns_own: own, crowns_enemy: enemy, sure: true }); S.tell(); },
    toast(k, a = {}) { S.emit("toast", { k, a }); },
    stats() {
      const d = new Date(day0 + now()), date = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`, name = { w: "win", l: "loss", d: "draw" }; let v = 0, c = [0, 0, 0];
      const list = S.results.map((r, i) => { const s = 51000 - (S.results.length - i) * 205, t = [s / 3600, (s / 60) % 60, s % 60].map((x) => String(Math.floor(x)).padStart(2, "0")).join(":"); v += r === "w" ? 1 : r === "l" ? -1 : 0; c["wld".indexOf(r)]++; return { v, r: name[r], t }; });
      const rows = list.map((x) => ({ match_id: `m_${x.t}`, date, t: x.t, ticks: 2900, result: x.r, crowns_own: x.r === "win" ? 1 : 0, crowns_enemy: x.r === "loss" ? 1 : 0, frames: false, sure: true })), of = { matches: list.length, wins: c[0], losses: c[1], draws: c[2], balance: v };
      return { day: date, days: [date], is_today: true, of_day: of, all: of, balance: list, trophies: [], trophies_now: null, recent: rows, rows, gaps: [], usual_win: {}, models: {} };
    },
  });
  window.__invoke = async (cmd, args, options) => {
    const real = () => window.__TAURI_INTERNALS__.invoke(cmd, args, options);
    if (cmd === "plugin:event|listen" && ["state", "live", "phase", "match", "toast"].includes(args.event)) { (ears[args.event] ??= []).push(args.handler); return args.handler; }
    if (cmd === "get_state") { const s = await real(); S.state = merge(s, { bots: [{ ...s.bots[0], phase: "stopped", running: false, want: false, live: null, error: null, block: null, pause: "", pause_left: null, limit: 0, name: "", session: { matches: 0, wins: 0, losses: 0, draws: 0, balance: 0 }, ...(set.bot ?? {}) }], ...(set.state ?? {}), settings: set.settings ?? {} }); return structuredClone(S.state); }
    if (cmd === "set_settings") { S.state = { ...S.state, settings: merge(S.state.settings, args.patch) }; return S.tell(); }
    if (cmd === "stats") return S.stats();
    if (/^bot_/.test(cmd)) { S.calls.push([cmd, args]); return window.__onCall?.(cmd, args) ?? null; }
    if (["away", "away_seen", "mini"].includes(cmd)) return null;
    return real();
  };
})();
