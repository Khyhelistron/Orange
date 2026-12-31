// Films the app picture by picture. The page's clock stands still between two pictures, so every movement is as smooth as it was meant to be, however long a picture takes.
import { mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";
const port = process.env.CDP_PORT ?? 9334, TMP = process.env.KAMERA_TMP ?? "C:/Users/annah/AppData/Local/Temp/claude/s/359033921566/scratchpad/a";
const page = (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find((t) => t.type === "page");
const ws = new WebSocket(page.webSocketDebuggerUrl), open = new Map(); let n = 0;
await new Promise((r) => (ws.onopen = r));
export const errors = [], on = {};
ws.onmessage = async (m) => {
  const d = JSON.parse(m.data);
  if (d.id) { open.get(d.id)?.(d); open.delete(d.id); return; }
  on[d.method]?.(d.params);
  if (d.method === "Runtime.exceptionThrown") errors.push(d.params.exceptionDetails.exception?.description ?? d.params.exceptionDetails.text);
  if (d.method === "Runtime.consoleAPICalled" && ["error", "warning"].includes(d.params.type)) errors.push(d.params.args.map((a) => a.value ?? a.description).join(" "));
  if (d.method === "Fetch.requestPaused") {
    const { requestId, responseHeaders, responseStatusCode } = d.params, r = await send("Fetch.getResponseBody", { requestId });
    const body = r.result ? (r.result.base64Encoded ? Buffer.from(r.result.body, "base64").toString("utf8") : r.result.body).replaceAll("window.__TAURI_INTERNALS__.invoke(", "(window.__invoke ?? window.__TAURI_INTERNALS__.invoke)(") : "";
    if (!r.result) return void send("Fetch.continueRequest", { requestId });
    await send("Fetch.fulfillRequest", { requestId, responseCode: responseStatusCode, responseHeaders: responseHeaders.filter((h) => !/^content-(length|encoding)$/i.test(h.name)), body: Buffer.from(body).toString("base64") });
  }
};
export const send = (method, params = {}) => new Promise((r) => { open.set(++n, r); ws.send(JSON.stringify({ id: n, method, params })); });
export const js = async (expression) => { const { result } = await send("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true, userGesture: true }); if (result.exceptionDetails) throw new Error(result.exceptionDetails.exception?.description ?? result.exceptionDetails.text); return result.result.value; };
export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let script;
/** Loads the app anew on the stage. `frozen`: the clock stops before the first picture of the app. */
export async function boot({ size = [1200, 800], scale = 1, settings = {}, state = {}, bot = {}, results = "lwlldwlwwl", frozen = false, reduced = false } = {}) {
  await send("Runtime.enable"); await send("Page.enable"); await send("Network.enable"); await send("Network.setCacheDisabled", { cacheDisabled: true });
  await send("Fetch.enable", { patterns: [{ urlPattern: "*/.vite/deps/*", requestStage: "Response" }] });
  await send("Emulation.setDeviceMetricsOverride", { width: size[0], height: size[1], deviceScaleFactor: scale, mobile: false });
  await send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-reduced-motion", value: reduced ? "reduce" : "no-preference" }] });
  if (script) await send("Page.removeScriptToEvaluateOnNewDocument", { identifier: script });
  const cfg = { settings: { theme: "light", skin: "orange", season: false, home_view: "wins", intro: false, lang: "de", sound: { enabled: false }, run_limit: 0, ...settings }, state, bot, results: [...results] };
  script = (await send("Page.addScriptToEvaluateOnNewDocument", { source: `sessionStorage.stage=${JSON.stringify(JSON.stringify(cfg))};${readFileSync(new URL("./buehne.js", import.meta.url), "utf8")}${frozen ? ";window.__early=true;" : ""}` })).result.identifier;
  await send("Page.reload"); await sleep(300);
  for (let i = 0; i < 100; i++) { await sleep(frozen ? 5 : 100); try { if (await js(`!!document.querySelector('nav, h1')${frozen ? " && (window.__clock.freeze(), true)" : ""}`)) return; } catch {} }
  throw new Error("nicht geladen: " + errors.join("\n"));
}
export const freeze = () => js("__clock.freeze()"), thaw = () => js("__clock.thaw()");
export const step = async (ms = 1000 / 60) => { await js(`__clock.step(${ms}); new Promise(r=>{const c=new MessageChannel();c.port1.onmessage=()=>r(1);c.port2.postMessage(0)})`); };
export const stage = (expr) => js(`(()=>{const S=__stage;${expr}})()`);
export const click = (name) => js(`(()=>{const e=[...document.querySelectorAll('button,[role=tab],[role=option]')].find(e=>e.offsetParent&&(e.innerText.trim()===${JSON.stringify(name)}||e.getAttribute('aria-label')===${JSON.stringify(name)}));if(!e)throw new Error('kein Knopf ${name}');e.click()})()`);
export async function shot(clip, scale = 1) { const { result } = await send("Page.captureScreenshot", { format: "png", ...(clip && { clip: { x: clip[0], y: clip[1], width: clip[2], height: clip[3], scale } }) }); return Buffer.from(result.data, "base64"); }
/** A strip: `count` pictures, `every` ms apart, side by side. `on`: what happens before picture i. */
export async function strip(name, { clip, scale = 1, every = 1000 / 60, skip = 3, count = 40, cols = 10, on: at = {} }) {
  const dir = `${TMP}/${name}`; rmSync(dir, { recursive: true, force: true }); mkdirSync(dir, { recursive: true });
  for (let i = 0, k = 0; k < count; i++) { if (at[i]) { await at[i](); await step(0); } if (i % skip === 0) { writeFileSync(`${dir}/${String(k).padStart(4, "0")}.png`, await shot(clip, scale)); k++; } await step(every); }
  execFileSync("python", [fileURLToPath(new URL("./streifen.py", import.meta.url)), dir, `${TMP}/${name}.png`, String(cols), String(every * skip)]);
  return `${TMP}/${name}.png`;
}
export const done = () => { if (errors.length) console.log("FEHLER:\n" + [...new Set(errors)].filter((e) => !/callback id|IPC custom/.test(e)).join("\n").slice(0, 3000)); ws.close(); };
