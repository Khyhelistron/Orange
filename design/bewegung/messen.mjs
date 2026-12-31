// Measures a moment in real time, on the page as it is: frames that came late, how long the main thread was busy at a stretch, and which animations the compositor could not take over.
import { js, send, sleep, on } from "./kamera.mjs";
/** `run`: starts the moment. `ms`: how long it is watched. */
export async function measure(name, run, ms = 2600) {
  const all = [], end = new Promise((r) => { on["Tracing.dataCollected"] = (p) => all.push(...p.value); on["Tracing.tracingComplete"] = r; });
  await send("Tracing.start", { transferMode: "ReportEvents", traceConfig: { recordMode: "recordContinuously", includedCategories: ["devtools.timeline", "disabled-by-default-devtools.timeline", "toplevel", "blink.animations", "blink.user_timing", "cc", "benchmark"] } });
  await js("window.__gaps=[];window.__on=1;(()=>{let b=0;const f=t=>{if(b)__gaps.push(t-b);b=t;if(__on)requestAnimationFrame(f)};requestAnimationFrame(f)})();performance.mark('los')");
  await sleep(100); await run(); await sleep(ms); const gaps = await js("(window.__on=0,__gaps)"); await send("Tracing.end"); await end;
  const main = all.find((e) => e.name === "los"), tasks = all.filter((e) => e.name === "RunTask" && e.pid === main.pid && e.tid === main.tid && e.ts > main.ts && e.dur).map((e) => e.dur / 1000), sum = (n) => all.filter((e) => e.name === n && e.pid === main.pid).reduce((a, e) => a + (e.dur ?? 0) / 1000, 0);
  const names = {}; for (const e of all) if (e.name === "Animation" && e.args?.data?.nodeName) names[e.id2?.local ?? e.id] = e.args.data.nodeName;
  const failed = all.filter((e) => e.name === "Animation" && e.args?.data?.compositeFailed).map((e) => `${names[e.id2?.local ?? e.id]}/${e.args.data.compositeFailed}/${e.args.data.unsupportedProperties ?? ""}`), started = all.filter((e) => e.name === "Animation" && e.ph === "b").length;
  const frames = all.filter((e) => e.name === "PipelineReporter" && e.args?.frame_reporter?.state), states = {}; for (const f of frames) { const s = f.args.frame_reporter.state.replace("STATE_", ""); states[s] = (states[s] ?? 0) + 1; }
  const g = [...gaps].sort((a, b) => a - b), at = (q) => g[Math.floor(q * (g.length - 1))]?.toFixed(1);
  const long = all.filter((e) => e.name === "RunTask" && e.pid === main.pid && e.tid === main.tid && e.ts > main.ts && e.dur).sort((a, b) => b.dur - a.dur)[0], parts = {};
  for (const e of all) if (e.pid === main.pid && e.tid === main.tid && e.dur > 700 && e !== long && e.ts >= long.ts && e.ts < long.ts + long.dur) { const k = e.name + (e.args?.data?.functionName ? `(${e.args.data.functionName})` : ""); parts[k] = +((parts[k] ?? 0) + e.dur / 1000).toFixed(1); }
  if (process.env.GENAU) console.log("  längste Aufgabe:", JSON.stringify(parts), "nach", ((long.ts - main.ts) / 1000).toFixed(0), "ms");
  console.log(`${name}: längste Aufgabe ${Math.max(...tasks).toFixed(1)} ms | über 25 ms: ${tasks.filter((t) => t > 25).length} | Skript ${sum("FunctionCall").toFixed(0)} Stil ${sum("UpdateLayoutTree").toFixed(0)} Layout ${sum("Layout").toFixed(0)} Malen ${sum("Paint").toFixed(0)} Raster ${sum("RasterTask").toFixed(0)} ms | Bildabstand Mitte ${at(0.5)} 95 % ${at(0.95)} größter ${at(1)} ms | Bewegungen ${started}, nicht im Compositor: ${failed.length ? [...new Set(failed)].join(" ") : 0} | ${JSON.stringify(states)}`);
}
