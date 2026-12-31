// Films the app for film.mp4: the real window, moved picture by picture, with matches that are only played on the stage (buehne.js). node film.mjs [scene ...] films only those; node film.mjs cut puts the last pictures together
import { execFileSync } from "node:child_process";
import { mkdirSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { boot, click, done, freeze, js, shot, sleep, stage, step } from "./kamera.mjs";
const DIR = `${process.env.KAMERA_TMP ?? "C:/Users/annah/AppData/Local/Temp/claude/s/359033921566/scratchpad/a"}/film`, want = process.argv.slice(2);
const ORDER = [..."agbcdef"];
let out, n;
/** Records `ms`; `cues`: what happens after so many milliseconds. */
const rec = async (ms, cues = {}) => { const all = Object.entries(cues).map(([k, f]) => [Math.round(k * 0.06), f]); for (let i = 0; i < Math.round(ms * 0.06); i++) { for (const [k, f] of all) if (k === i) { await f(); await step(0); } writeFileSync(`${DIR}/${out}/${String(n++).padStart(5, "0")}.png`, await shot([0, 0, 1200, 800])); await step(); } };
const quiet = async (ms) => { for (let i = 0; i < ms / 50; i++) await step(50); };
const S = (e) => () => stage(e), live = (k, e, tw, cr) => S(`S.live(${k},${e},${JSON.stringify(tw)},${JSON.stringify(cr)})`);
/** A match line five times a second: from second a to b of the match, the elixir rises and is spent. */
const lines = (from, count, k, tw, cr) => Object.fromEntries(Array.from({ length: count }, (_, i) => { const x = (k + i * 4) / 56; return [from + i * 200, live(k + i * 4, +((x * 1.0) % 5 + 3).toFixed(2), tw, cr)]; }));
const scenes = {
  async a() { // opens, starts, searches, plays, wins
    await boot({ frozen: true, settings: { intro: true } }); await js("window.__onCall=(c)=>{ if(c==='bot_start') setTimeout(()=>__stage.phase('starting'),60) }");
    await rec(2700); await rec(4300, { 100: () => click("Bot starten"), 1500: S("S.phase('lobby')"), 2100: S("S.phase('searching')") });
    await rec(1000, { 0: S("S.phase('match')") }); await rec(2100, lines(0, 11, 60, [1, null, 1, 1, null, 1], [0, 0]));
  },
  async g() { // the last seconds: tower, crown, win
    const T = (x) => [1, null, .92, .9, null, x]; await play({}, T(.34), [0, 0], 3488);
    await rec(5300, { ...lines(0, 5, 3504, T(.12), [0, 0]), ...lines(1000, 21, 3524, T(0), [1, 0]) }); await rec(4200, { 0: S("S.phase('lobby')"), 300: S("S.match('win',1,0)") });
  },
  b: () => win("spritz", [1, null, .7, .4, null, 0], 1), c: () => win("arena", [.8, null, .62, 0, null, 0], 2),
  async d() { await play({ theme: "dark" }, [0, null, .55, .9, null, .8], [0, 1]); await rec(3700, { 300: S("S.phase('lobby')"), 700: S("S.match('loss',0,1)") }); },
  async e() { // pages and skins
    await boot({}); await sleep(1800); await freeze();
    await rec(4000, { 250: () => click("Matches"), 1450: () => click("Skins"), 2750: () => click("Einstellungen") }); await rec(4600, { 0: () => click("Skins"), 1200: () => skin("grape"), 2700: () => skin("night") });
  },
  async f() { await play({ season: true }, [1, null, .92, 0, 0, 0], [3, 0]); await rec(3300, { 200: S("S.phase('lobby')"), 500: S("S.match('win',3,0)") }); },
};
const skin = (id) => js(`(async()=>{const u=performance.getEntriesByType('resource').map(e=>e.name).find(n=>n.includes('/src/wardrobe.ts'));const w=await import(u);const name=w.SHIPPED.find(s=>s.id==='${id}').name;const b=[...document.querySelectorAll('main button')].find(e=>(e.getAttribute('aria-label')??e.innerText).includes(name));if(!b)throw new Error('kein Skin '+name);const r=b.getBoundingClientRect();b.dispatchEvent(new MouseEvent('click',{bubbles:true,clientX:r.x+r.width/2,clientY:r.y+r.height/3}))})()`);
async function play(settings, tw, cr, k0 = 3586) { await boot({ settings }); await sleep(1800); await freeze(); await stage("S.phase('starting')"); await stage("S.phase('match')"); await quiet(800); for (const k of [k0, k0 + 4, k0 + 8]) { await live(k, 5.4, tw, cr)(); await quiet(500); } await quiet(2500); await live(k0 + 12, 5.4, tw, cr)(); await quiet(200); }
async function win(skin, tw, crowns) { await play({ skin }, tw, [crowns, 0]); await rec(2500, { 200: S("S.phase('lobby')"), 500: S(`S.match('win',${crowns},0)`) }); }
for (const k of want[0] === "cut" ? [] : want.length ? want : ORDER) { out = k; n = 0; rmSync(`${DIR}/${k}`, { recursive: true, force: true }); mkdirSync(`${DIR}/${k}`, { recursive: true }); await scenes[k](); console.log(k, n, "Bilder"); }
done(); if (want.length && want[0] !== "cut") process.exit();
for (const k of ORDER) execFileSync("ffmpeg", ["-v", "error", "-y", "-framerate", "60", "-i", `${DIR}/${k}/%05d.png`, "-c:v", "libx264", "-preset", "slow", "-crf", "14", "-pix_fmt", "yuv420p", `${DIR}/${k}.mp4`]);
writeFileSync(`${DIR}/liste.txt`, ORDER.map((k) => `file '${k}.mp4'`).join("\n"));
execFileSync("ffmpeg", ["-v", "error", "-y", "-f", "concat", "-safe", "0", "-i", `${DIR}/liste.txt`, "-c", "copy", "-movflags", "+faststart", fileURLToPath(new URL("./film.mp4", import.meta.url))]);
