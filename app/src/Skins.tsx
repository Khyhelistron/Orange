// Skins: the gallery, and the kit in which a skin is put together from seven parts. What is being built is worn by the whole window at once and stored by itself.
import { pageMove } from "./moves";
import { AnimatePresence, motion } from "motion/react";
import { invoke } from "@tauri-apps/api/core";
import { type ReactNode, useEffect, useMemo, useRef, useState } from "react";
import ToggleSwitch from "@/animata/inputs/toggle-switch";
import FluidTabs from "@/animata/navigation/fluid-tabs";
import { clamp, cn } from "@/lib/utils";
import Back from "./Back";
import { Head } from "./Head";
import Match from "./Match";
import Matches from "./Matches";
import { party } from "./Party";
import { BACKS, BIGS, CHARTS, type Colors, contrast, COUNTS, ENTERS, EVENTS, type Event, family, FONTS, fromCode, fromLch, FRUIT, isDark, lch, MAX_FILE, mimeOf, PACKS, type Packed, PAGE_MOVES, side, type Skin, toCode, unpack, usedBy, WINS } from "./skin";
import { asData, fileOf, keep, load, newId, packed, remove, save, setDraft, SHIPPED, skinOf, useBook, useLook } from "./wardrobe";
import { hear } from "./sound";
import Start from "./Start";
import { type Bot, call, change, type Key, say, state, t, useBot, useStore } from "./store";
import { Copy } from "./Login";
import { wantDark, wear } from "./wear";
import { Field, Icon, Logo, Pick, Pill, Row, Slider, TextButton } from "./ui";

const PARTS = ["color", "back", "shape", "type", "move", "sound", "home"] as const;
type Part = (typeof PARTS)[number];
const FIELDS: Record<Part, (keyof Skin)[]> = { color: ["light", "dark", "logo"], back: ["back"], shape: ["shape"], type: ["type"], move: ["move"], sound: ["sound"], home: ["home"] };
const nameOf = (s: Skin) => (SHIPPED.includes(s) ? t(`sk_n_${s.id}` as Key) : s.name);

/** A small window in the skin's own clothes: its name in its letters, a line in its colours, its button. */
function Card({ s, on, pick }: { s: Skin; on: boolean; pick: (e: React.MouseEvent) => void }) {
  const l = useLook(s, wantDark(useStore().s!.settings.theme));
  useEffect(() => { void load(s); }, [s]);
  const name = nameOf(s);
  return (
    <button type="button" aria-pressed={on} onClick={pick} className="group grid gap-2.5 rounded-2xl text-left outline-offset-4">
      <span className={cn("relative block aspect-[16/10] w-full overflow-hidden rounded-2xl transition-[box-shadow,translate] duration-200 group-hover:-translate-y-0.5", on ? "shadow-[0_0_0_3px_var(--bg),0_0_0_6px_var(--accent)]" : "shadow-[0_0_0_1px_var(--line)]")}>
        <span className="skin absolute inset-0 block [container-type:size]" style={l.vars as React.CSSProperties}>
          <Back s={s} l={l} />
          <span className="absolute left-[7cqw] top-[9cqh] text-[11cqw] leading-none"><i className="block size-[11cqw]"><Logo bare /></i></span>
          <span className="big absolute inset-x-[7cqw] top-[34cqh] truncate pb-[.12em]" style={{ fontSize: `${clamp(118 / Math.max(5, [...name].length), 8, 16)}cqw` }}>{name}</span>
          {s.home.chart !== "none" && <svg viewBox={`${s.home.chart === "ring" ? 28 : s.home.chart === "clock" ? 26 : 5} 4 92 46`} preserveAspectRatio="xMinYMax" className="absolute bottom-[10cqh] left-[7cqw] h-[23cqh] w-[46cqw]" fill="none" strokeWidth="5" strokeLinejoin="round" strokeLinecap="round">{SMALL[s.home.chart]}</svg>}
          <span className="absolute bottom-[10cqh] right-[7cqw] grid h-[17cqh] w-[24cqw] place-items-center bg-primary text-on" style={{ borderRadius: s.shape.round >= 0.98 ? 999 : `${s.shape.round * 6}cqw` }}><Icon n="play" className="size-[8cqh]" /></span>
        </span>
      </span>
    </button>
  );
}

// ---------------------------------------------------------------- sharing and loading
async function copy(s: Skin) {
  await navigator.clipboard.writeText(await toCode(s)).catch(() => undefined);
  say({ k: usedBy(s).size ? "sk_code_less" : "sk_copied" });
}
async function toFile(s: Skin) {
  const p = await packed({ ...s, name: nameOf(s) });
  if (await call<boolean>("save_file", { name: nameOf(s), kind: "orange", content: JSON.stringify(p) })) say({ k: "sk_saved_file" });
}
/** A skin from outside gets a new id: it never replaces one that is there. */
async function take(p: Packed | null, at?: { x: number; y: number }) {
  if (!p) return say({ k: "sk_bad" });
  const s = { ...p.skin, id: newId() };
  try { await save({ ...p, skin: s }); } catch (e) { return say(e && typeof e === "object" && "k" in e ? (e as never) : { k: "not_saved" }); }
  setDraft(null);
  wear(s.id, at);
  say({ k: "sk_loaded", a: { n: s.name } });
}
export const takeFile = async (f: File, at?: { x: number; y: number }) => (f.size > MAX_FILE * 4 ? say({ k: "sk_too_big" }) : take(unpack(await f.text()), at));
const takeCode = async (code: string) => { const s = await fromCode(code); await take(s && { orange: 1, skin: s, assets: {} }); };

const signedIn = () => { const l = state().login; return !!l?.ok && l.kind === "account"; };
/** The short code of somebody who shared a skin at the service. True when it was taken. */
async function takeShared(code: string) {
  if (!signedIn()) { say({ k: "sh_needs" }); return false; }
  const r = await call<{ data: unknown; by: string }>("share_get", { code });
  if (!r) return false;
  const p = unpack(JSON.stringify(r.data));
  await take(p && { ...p, skin: { ...p.skin, by: p.skin.by || [...String(r.by ?? "")].slice(0, 28).join("") } });
  return !!p;
}
const short = (code: string) => `${code.slice(0, 4)}-${code.slice(4)}`;
/** An own skin gets a short code; below it stand those that have one already. */
function ShortCode({ s }: { s: Skin }) {
  const [code, setCode] = useState(""), [busy, setBusy] = useState(false), [all, setAll] = useState<{ code: string; name: string }[]>([]);
  const look = () => void invoke<{ code: string; name: string }[]>("share_list").then(setAll, () => undefined);
  useEffect(look, []);
  const make = async () => { setBusy(true); const c = await call<string>("share_put", { skin: await packed(s) }); setBusy(false); if (c) { setCode(c); look(); } };
  const rest = all.filter((x) => x.code !== code);
  return (
    <>
      {code ? <div className="grid justify-items-center gap-3 px-3.5 pb-2 pt-3"><b className="select-text text-[26px] font-semibold tracking-[.05em]">{short(code)}</b><Copy text={short(code)} className="h-10 w-full text-[16px]" /></div>
        : <Line off={busy} onClick={() => void make()}>{t("sh_make")}</Line>}
      <Line onClick={() => void toFile(s)}>{t("sk_file")}</Line>
      {rest.length > 0 && <div className="mt-1 border-t border-line px-3.5 pt-3"><p className="text-[15px] font-semibold text-soft">{t("sh_mine")}</p><ul className="scroll -mr-2 max-h-48 pr-2">{rest.map((x) => (
        <li key={x.code} className="flex min-h-11 items-center gap-2"><span className="min-w-0 flex-1 truncate font-medium" title={x.name}>{x.name}</span><span className="select-text text-[15px] font-semibold tabular-nums text-soft">{short(x.code)}</span>
          <button type="button" aria-label={`${t("sk_delete")}: ${x.name}`} title={t("sk_delete")} onClick={() => void call("share_remove", { code: x.code }).then(look)} className="-mr-2 grid size-8 shrink-0 place-items-center rounded-pill text-soft hover:bg-foreground/8 hover:text-foreground"><Icon n="close" className="size-4" /></button></li>
      ))}</ul></div>}
    </>
  );
}

/** A button that opens a small sheet below itself. */
function Sheet({ label, main, children }: { label: string; main?: boolean; children: (close: () => void) => ReactNode }) {
  const [open, setOpen] = useState(false), root = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const away = (e: PointerEvent) => { if (!root.current?.contains(e.target as Node)) setOpen(false); }, esc = (e: KeyboardEvent) => { if (e.key === "Escape") setOpen(false); };
    addEventListener("pointerdown", away); addEventListener("keydown", esc);
    return () => { removeEventListener("pointerdown", away); removeEventListener("keydown", esc); };
  }, [open]);
  return (
    <div ref={root} className="relative">
      <button type="button" aria-expanded={open} onClick={() => setOpen(!open)} className={cn("h-11 rounded-pill px-6 text-[17px] font-semibold active:scale-97", main ? "bg-primary text-on hover:bg-primary-hover" : "flat")}>{label}</button>
      <AnimatePresence>{open && <motion.div initial={{ opacity: 0, y: -8, scale: 0.97 }} animate={{ opacity: 1, y: 0, scale: 1 }} exit={{ opacity: 0, scale: 0.98, transition: { duration: 0.1 } }} transition={{ type: "spring", stiffness: 520, damping: 34 }} className="absolute right-0 top-full z-40 mt-2 grid w-80 grid-cols-[minmax(0,1fr)] gap-1 rounded-2xl bg-card p-3 shadow-card">{children(() => setOpen(false))}</motion.div>}</AnimatePresence>
    </div>
  );
}
const Line = ({ onClick, children, off }: { onClick: () => void; children: ReactNode; off?: boolean }) => <button type="button" disabled={off} onClick={onClick} className="disabled:opacity-45 w-full rounded-xl px-3.5 py-2.5 text-left font-semibold hover:bg-foreground/6">{children}</button>;

function LoadTile() {
  const file = useRef<HTMLInputElement>(null), [code, setCode] = useState("");
  return (
    <div className="grid aspect-[16/10] w-full content-center justify-items-center gap-3 rounded-2xl border-2 border-dashed border-line px-4 text-center">
      <input ref={file} type="file" accept=".orange,.json" hidden onChange={(e) => { const f = e.target.files?.[0]; e.target.value = ""; if (f) void takeFile(f); }} />
      <Pill onClick={() => file.current?.click()}>{t("sk_load")}</Pill>
      <input value={code} aria-label={t("sk_paste")} placeholder={t("sk_paste")} spellCheck={false} autoComplete="off" onChange={(e) => { const v = e.target.value; setCode(v); if (/ORANGE1\./.test(v)) { setCode(""); void takeCode(v); } else if (/^[A-Z0-9]{8}$/i.test(v.replace(/[\s-]/g, ""))) void takeShared(v).then((ok) => ok && setCode("")); }} className="h-9 w-full max-w-52 rounded-pill bg-foreground/6 px-4 text-center text-[15px] font-semibold placeholder:font-medium placeholder:text-soft select-text" />
    </div>
  );
}

function Gallery({ build }: { build: () => void }) {
  const c = useStore().s!.settings, book = useBook(), now = skinOf(c.skin), mine = book.own.includes(now), [sure, setSure] = useState(false);
  useEffect(() => setSure(false), [now.id]);
  const pick = (s: Skin) => (e: React.MouseEvent) => wear(s.id, { x: e.clientX, y: e.clientY });
  const grid = "mt-4 grid grid-cols-3 gap-x-6 gap-y-5 min-[1040px]:grid-cols-4";
  return (
    <div className="flex h-full flex-col pt-26">
      <div className="flex shrink-0 flex-wrap items-center justify-between gap-x-8 gap-y-3 px-[6vw] pb-5">
        <div className="min-w-0"><h1 className="big truncate pb-1 text-[min(4.6vw,7vh)]">{nameOf(now)}</h1>{now.by && <p className="mt-1 text-soft">{t("sk_by", { n: now.by })}</p>}</div>
        <div className="flex items-center gap-3">
          {mine && <TextButton onClick={() => { if (!sure) return setSure(true); wear("orange"); void remove(now.id); }} className={cn("px-3", sure && "text-stop")}>{t(sure ? "sure" : "sk_delete")}</TextButton>}
          <Sheet label={t("sk_share")}>{(close) => mine && signedIn() ? <ShortCode key={now.id} s={now} /> : <><Line onClick={() => { close(); void toFile(now); }}>{t("sk_file")}</Line><Line onClick={() => { close(); void copy(now); }}>{t("sk_code")}</Line></>}</Sheet>
          <button type="button" onClick={build} className="h-11 rounded-pill bg-primary px-6 text-[17px] font-semibold text-on hover:bg-primary-hover active:scale-97">{t("sk_edit")}</button>
        </div>
      </div>
      <div className="scroll min-h-0 flex-1 pb-10 pl-[6vw] pr-[calc(6vw-12px)] pt-2 [mask-image:linear-gradient(transparent,#000_.5rem,#000_calc(100%-1.25rem),transparent)]">
        <div className={cn(grid, "mt-2")}>{SHIPPED.map((s) => <Card key={s.id} s={s} on={s.id === now.id} pick={pick(s)} />)}</div>
        <h2 className="mt-9 text-2xl font-bold tracking-[-.02em]">{t("sk_mine")}</h2>
        <div className={grid}>{book.own.map((s) => <Card key={s.id} s={s} on={s.id === now.id} pick={pick(s)} />)}<LoadTile /></div>
        <div className="mt-8 border-t border-line"><Row k="sk_turn"><Pick className="w-54" label={t("sk_turn")} value={c.skin_turn} options={[["off", t("sk_t_off")], ["day", t("sk_t_day")], ["start", t("sk_t_start")]]} onPick={(skin_turn) => change({ skin_turn })} /></Row></div>
      </div>
    </div>
  );
}

// ---------------------------------------------------------------- the kit
const ACCENTS = ["#ff6200", "#ff4438", "#f8475f", "#e0479e", "#8f5cf0", "#3f7bf2", "#12a594", "#5ba312", "#f0b400"];
const PAPERS = { light: ["#f5f3ef", "#ffffff", "#fffbea", "#fff1ec", "#f3f7ea", "#eef4f8", "#f3effa", "#f0e9db"], dark: ["#17181a", "#000000", "#1c0f12", "#10170c", "#0f1a15", "#101620", "#1a1424", "#241a14"] };
const INKS = { light: ["#17181a", "#26211b", "#2b1217", "#15210e", "#131c2b"], dark: ["#f3f1ec", "#ffffff", "#ffeae5", "#eef4e4", "#e4ecf7"] };
const FOES = ["#17181a", "#5b5b5f", "#8c8c8c", "#e9d3c4", "#f3f1ec", "#3f7bf2", "#c02942"], ELIXIR = ["#9550c6", "#bd74ee", "#e0479e", "#3f7bf2", "#12a594"];
/** Text for a ground: nearly black or nearly white, with a breath of its colour. */
const inkFor = (paper: string) => { const p = lch(paper); return isDark(paper) ? fromLch(0.955, Math.min(0.012, p.c), p.h) : fromLch(0.21, Math.min(0.03, p.c * 1.4 + 0.004), p.h); };
/** The other version of a skin that only has one: the same colours by night or by day. */
export const other = (c: Colors, dark: boolean): Colors => { const p = lch(c.paper), paper = dark ? fromLch(0.2, Math.min(0.03, p.c * 1.3), p.h) : fromLch(0.965, Math.min(0.02, p.c * 0.6), p.h); return { accent: c.accent, paper, ink: inkFor(paper) }; };
const near = (hex: string) => { const h = lch(hex).h, d = (x: string) => { const v = Math.abs(lch(x).h - h); return Math.min(v, 360 - v); }; return FRUIT.slice(0, 7).toSorted((a, b) => d(a) - d(b))[0]; };
const any = <T,>(l: readonly T[]) => l[Math.floor(Math.random() * l.length)];
/** A throw of the dice stays within what goes together: one colour, a ground with a breath of it or of its neighbour. */
function dice(s: Skin): Skin {
  const h = Math.random() * 360, accent = fromLch(0.63 + Math.random() * 0.12, 0.17 + Math.random() * 0.06, h), g = h + any([0, 0, 24, -24, 180]), tint = Math.random() * 0.014 + 0.004;
  const light = { accent, paper: fromLch(0.965, tint, g), ink: fromLch(0.21, 0.02, g) }, dark = { accent, paper: fromLch(0.14 + Math.random() * 0.08, tint * 1.6, g), ink: fromLch(0.955, 0.008, g) };
  return { ...s, light, dark, logo: near(accent), back: { ...s.back, kind: any(BACKS.filter((x) => x !== "image")), power: 0.3 + Math.random() * 0.5 }, shape: { round: any([1, 1, 0.7, 0.4, 0.15, 0]), edge: any([0.3, 0.5, 0.8, 1]), lift: any([0, 0.3, 0.6, 0.9]) },
    type: { ...s.type, font: any(FONTS.filter((x) => x !== "own")), weight: any([500, 600, 700, 800]) }, move: { ...s.move, page: any(PAGE_MOVES.slice(0, 4)), win: any(WINS.slice(0, 3)) }, sound: { pack: any(PACKS.slice(0, 5)), own: {} } };
}

function Tint({ k, value, list, onChange, auto }: { k: Key; value: string; list: string[]; onChange: (hex: string) => void; auto?: () => void }) {
  const known = list.includes(value), dot = "size-7 shrink-0 rounded-pill transition-transform hover:scale-110 active:scale-95", ring = "shadow-[0_0_0_2px_var(--bg),0_0_0_4px_var(--ink)]", rim = "shadow-[0_0_0_1px_var(--line)]";
  return (
    <div className="grid min-h-14 grid-cols-[minmax(0,1fr)_auto] items-center gap-4 border-b border-line py-2 last:border-0">
      <p className="truncate font-medium" title={t(k)}>{t(k)}</p>
      <div role="group" aria-label={t(k)} className="flex items-center gap-2">
        {auto && <button type="button" onClick={auto} className="mr-1 text-[15px] font-semibold text-soft hover:text-foreground">{t("auto")}</button>}
        {list.map((x, i) => <button key={x} type="button" aria-label={x} aria-pressed={x === value} onClick={() => onChange(x)} className={cn(dot, x === value ? ring : rim, i > 5 && x !== value && "max-[999px]:hidden")} style={{ background: x }} />)}
        <label title={t("sk_own_color")} className={cn(dot, "relative grid cursor-pointer place-items-center overflow-hidden", known ? rim : ring)} style={{ background: known ? "conic-gradient(#ff5a4d,#ffc02e,#6cc83a,#29b6c8,#5a78f5,#c257d8,#ff5a4d)" : value }}>
          <input type="color" aria-label={`${t(k)}: ${t("sk_own_color")}`} value={value} onChange={(e) => onChange(e.target.value)} className="absolute inset-0 size-full cursor-pointer opacity-0" />
        </label>
      </div>
    </div>
  );
}

const Tile = ({ on, onClick, label, children, className, style }: { on: boolean; onClick: () => void; label: string; children?: ReactNode; className?: string; style?: React.CSSProperties }) => (
  <button type="button" aria-pressed={on} onClick={onClick} className="grid min-w-0 gap-1.5 rounded-xl text-center">
    <span className={cn("relative grid place-items-center overflow-hidden rounded-xl transition-shadow", on ? "shadow-[0_0_0_2px_var(--bg),0_0_0_4px_var(--accent)]" : "shadow-[0_0_0_1px_var(--line)] hover:shadow-[0_0_0_1.5px_var(--soft)]", className)} style={style}>{children}</span>
    <span className={cn("truncate text-[14px] font-semibold", !on && "text-soft")}>{label}</span>
  </button>
);

const asUrl = (b: Blob) => new Promise<string>((done, fail) => { const r = new FileReader(); r.onload = () => done(r.result as string); r.onerror = fail; r.readAsDataURL(b); });
/** Draws the picture anew: smaller, and without what a camera wrote into it (place, time, device). */
async function picture(f: File) {
  const bmp = await createImageBitmap(f), k = Math.min(1, 2560 / Math.max(bmp.width, bmp.height)), c = document.createElement("canvas");
  c.width = Math.round(bmp.width * k); c.height = Math.round(bmp.height * k); c.getContext("2d")!.drawImage(bmp, 0, 0, c.width, c.height);
  return asUrl(await new Promise<Blob>((ok, no) => c.toBlob((b) => (b ? ok(b) : no()), "image/webp", 0.86)));
}
/** Any sound the page can read becomes a plain wave file: at most eight seconds, with a soft end. */
async function sound(f: File) {
  const c = new OfflineAudioContext(2, 48000, 48000), a = await c.decodeAudioData(await f.arrayBuffer()), long = a.duration > 8, n = Math.min(a.length, 8 * 48000), ch = Math.min(2, a.numberOfChannels), v = new DataView(new ArrayBuffer(44 + n * ch * 2));
  const w = (o: number, s: string) => [...s].forEach((x, i) => v.setUint8(o + i, x.charCodeAt(0)));
  w(0, "RIFF"); v.setUint32(4, 36 + n * ch * 2, true); w(8, "WAVEfmt "); v.setUint32(16, 16, true); v.setUint16(20, 1, true); v.setUint16(22, ch, true); v.setUint32(24, 48000, true); v.setUint32(28, 48000 * ch * 2, true); v.setUint16(32, ch * 2, true); v.setUint16(34, 16, true); w(36, "data"); v.setUint32(40, n * ch * 2, true);
  for (let j = 0; j < ch; j++) { const d = a.getChannelData(j); for (let i = 0; i < n; i++) v.setInt16(44 + (i * ch + j) * 2, clamp(d[i], -1, 1) * 32767 * (long ? Math.min(1, (n - i) / 9600) : 1), true); }
  if (long) say({ k: "sk_long_sound" });
  return asUrl(new Blob([v.buffer], { type: "audio/wav" }));
}
/** A button for a file; it goes into the skin under a new name. */
function Upload({ accept, read, done, children, id, className }: { accept: string; read: (f: File) => Promise<string>; done: (name: string) => void; children: ReactNode; id: string; className?: string }) {
  const go = async (f?: File) => {
    if (!f) return;
    try {
      const url = await read(f), mime = mimeOf(url.slice(url.indexOf(",") + 1));
      if (!mime || url.length > MAX_FILE * 1.4) return say({ k: mime ? "sk_too_big" : "sk_bad_file" });
      const name = `f${Date.now().toString(36)}`;
      await keep(id, name, url.replace(/^data:[^;]*/, `data:${mime}`));
      if (asData(id, name)) done(name); else say({ k: "sk_bad_file" });
    } catch { say({ k: "sk_bad_file" }); }
  };
  return <label className={cn("cursor-pointer", className)}><input type="file" accept={accept} className="sr-only" onChange={(e) => { const f = e.target.files?.[0]; e.target.value = ""; void go(f); }} />{children}</label>;
}

type Edit = (p: Partial<Skin>) => void;
function ColorPart({ s, edit, dark }: { s: Skin; edit: Edit; dark: boolean }) {
  const c = side(s, dark), d = isDark(c.paper), k = d ? "dark" : "light", set = (p: Partial<Colors>) => edit({ [k]: { ...c, ...p } });
  return (
    <>
      <Tint k="sk_accent" value={c.accent} list={ACCENTS} onChange={(accent) => set({ accent })} />
      <Tint k="sk_paper" value={c.paper} list={PAPERS[k]} onChange={(paper) => { const turned = isDark(paper) !== d; edit({ [turned ? (d ? "light" : "dark") : k]: { ...c, paper, ink: inkFor(paper), card: undefined, foe: undefined, ...(turned && { elixir: undefined, stop: undefined }) } }); }} />
      <Tint k="sk_ink" value={c.ink} list={INKS[k]} onChange={(ink) => set({ ink })} />
      <Tint k="sk_foe" value={c.foe ?? c.ink} list={FOES} auto={c.foe ? () => set({ foe: undefined }) : undefined} onChange={(foe) => set({ foe })} />
      <Tint k="sk_elixir" value={c.elixir ?? (d ? "#bd74ee" : "#9550c6")} list={ELIXIR} onChange={(elixir) => set({ elixir })} />
      <Tint k="sk_logo" value={s.logo} list={FRUIT} onChange={(logo) => edit({ logo })} />
    </>
  );
}
function BackPart({ s, edit, dark }: { s: Skin; edit: Edit; dark: boolean }) {
  const b = s.back, set = (p: Partial<Skin["back"]>) => edit({ back: { ...b, ...p } });
  return (
    <>
      <div className="grid grid-cols-4 gap-x-3 gap-y-3 pb-3 pt-1">
        {BACKS.filter((k) => k !== "image").map((k) => <GroundTile key={k} s={{ ...s, back: { ...b, kind: k } }} dark={dark} on={b.kind === k} onClick={() => set({ kind: k })} />)}
        <Upload id={s.id} accept="image/png,image/jpeg,image/webp" read={picture} done={(image) => set({ kind: "image", image })}>
          <span className="grid gap-1.5 text-center"><span className={cn("relative grid aspect-[16/11] place-items-center overflow-hidden rounded-xl", b.kind === "image" ? "shadow-[0_0_0_2px_var(--bg),0_0_0_4px_var(--accent)]" : "shadow-[0_0_0_1px_var(--line)] hover:shadow-[0_0_0_1.5px_var(--soft)]")}>{b.image && fileOf(s, b.image) ? <img src={fileOf(s, b.image)} alt="" className="absolute inset-0 size-full object-cover" /> : <Icon n="plus" />}</span><span className={cn("truncate text-[14px] font-semibold", b.kind !== "image" && "text-soft")}>{t("sk_b_image")}</span></span>
        </Upload>
      </div>
      {b.kind !== "plain" && b.kind !== "image" && <Row k="sk_power"><Slider label={t("sk_power")} value={Math.round(b.power * 100)} onChange={(v) => set({ power: v / 100 })} /></Row>}
      {b.kind === "image" && <><Row k="sk_veil"><Slider className="w-44" label={t("sk_veil")} value={Math.round(b.veil * 100)} onChange={(v) => set({ veil: v / 100 })} /></Row><Row k="sk_blur"><Slider className="w-44" label={t("sk_blur")} value={Math.round(b.blur * 100)} onChange={(v) => set({ blur: v / 100 })} /></Row></>}
    </>
  );
}
function GroundTile({ s, dark, on, onClick }: { s: Skin; dark: boolean; on: boolean; onClick: () => void }) {
  const l = useLook(s, dark);
  return <Tile on={on} onClick={onClick} label={t(`sk_b_${s.back.kind}` as Key)} className="aspect-[16/11] w-full [container-type:size]"><Back s={s} l={l} /></Tile>;
}
function ShapePart({ s, edit }: { s: Skin; edit: Edit }) {
  const h = s.shape;
  return <>{(["round", "edge", "lift"] as const).map((k) => <Row key={k} k={`sk_${k}`}><Slider label={t(`sk_${k}`)} value={Math.round(h[k] * 100)} onChange={(v) => edit({ shape: { ...h, [k]: v / 100 } })} /></Row>)}</>;
}
function TypePart({ s, edit }: { s: Skin; edit: Edit }) {
  const y = s.type, own = y.own ? fileOf(s, y.own) : undefined;
  return (
    <>
      <div className="grid grid-cols-3 gap-3 pb-3 pt-1">
        {FONTS.filter((f) => f !== "own").map((f) => <Tile key={f} on={y.font === f} onClick={() => edit({ type: { ...y, font: f } })} label={t(`sk_f_${f}`)} className="h-17 text-[30px] font-bold leading-none" style={{ fontFamily: family({ ...s, type: { ...y, font: f } }) }}>Aa 1</Tile>)}
      </div>
      <Row k="sk_f_own"><Upload id={s.id} accept=".woff2,.ttf,.otf" read={async (f) => asUrl(f)} done={(o) => edit({ type: { ...y, font: "own", own: o } })} className="flat grid h-9 min-w-24 place-items-center rounded-pill px-4.5 text-[16px] font-semibold"><span style={own ? { fontFamily: `"${own}"` } : undefined}>{own ? "Aa 1" : t("choose")}</span></Upload></Row>
      <Row k="sk_weight"><Slider min={400} max={900} label={t("sk_weight")} value={y.weight} onChange={(v) => edit({ type: { ...y, weight: Math.round(v / 50) * 50 } })} /></Row>
    </>
  );
}
function MovePart({ s, edit }: { s: Skin; edit: Edit }) {
  const m = s.move, set = (p: Partial<Skin["move"]>) => edit({ move: { ...m, ...p } });
  return (
    <>
      <Row k="sk_page"><Pick className="w-48" label={t("sk_page")} value={m.page} options={PAGE_MOVES.map((v) => [v, t(`sk_m_${v}`)] as const)} onPick={(page) => set({ page })} /></Row>
      <Row k="sk_pace" off={m.page === "none"}><Slider className="w-48" min={50} max={200} label={t("sk_pace")} value={Math.round(m.pace * 100)} onChange={(v) => set({ pace: v / 100 })} /></Row>
      <Row k="sk_win"><div className="flex w-full items-center justify-end gap-3">{m.win !== "none" && <button type="button" aria-label={t("sk_show")} title={t("sk_show")} onClick={() => party("win", [2, 0])} className="grid size-9 shrink-0 place-items-center rounded-pill text-primary hover:bg-foreground/8 active:scale-95"><Icon n="play" className="size-4" /></button>}<Pick className="w-48" label={t("sk_win")} value={m.win} options={WINS.map((v) => [v, t(`sk_w_${v}`)] as const)} onPick={(win) => { set({ win }); setTimeout(() => party("win", [2, 0]), 60); }} /></div></Row>
      <Row k="sk_ground"><ToggleSwitch label={t("sk_ground")} checked={m.ground} onChange={(ground) => set({ ground })} /></Row>
    </>
  );
}
function SoundPart({ s, edit }: { s: Skin; edit: Edit }) {
  const o = s.sound, volume = useStore().s!.settings.sound.volume, set = (p: Partial<Skin["sound"]>) => edit({ sound: { ...o, ...p } }), test = (e: Event, x = o) => hear(e, volume, { ...s, sound: x });
  return (
    <>
      <Row k="sk_pack"><Pick className="w-48" label={t("sk_pack")} value={o.pack} options={PACKS.map((p) => [p, t(`sk_s_${p}`)] as const)} onPick={(pack) => { set({ pack }); test("win", { pack, own: {} }); }} /></Row>
      {EVENTS.map((e) => (
        <div key={e} className="flex min-h-12 items-center gap-2 border-b border-line last:border-0">
          <button type="button" aria-label={`${t(`sk_e_${e}`)}: ${t("sk_listen")}`} title={t("sk_listen")} disabled={o.pack === "none" && !o.own[e]} onClick={() => test(e)} className="-ml-1.5 grid size-9 place-items-center rounded-pill text-primary hover:bg-foreground/8 active:scale-95 disabled:text-soft disabled:opacity-40"><Icon n="play" className="size-4" /></button>
          <span className="min-w-0 flex-1 truncate font-medium" title={t(`sk_e_${e}`)}>{t(`sk_e_${e}`)}</span>
          {o.own[e] && <button type="button" aria-label={t("remove")} title={t("remove")} onClick={() => { const { [e]: _, ...own } = o.own; set({ own }); }} className="grid size-9 place-items-center rounded-pill text-soft hover:bg-foreground/8 hover:text-foreground"><Icon n="close" className="size-4" /></button>}
          <Upload id={s.id} accept="audio/*" read={sound} done={(n) => { const own = { ...o.own, [e]: n }; set({ own }); test(e, { ...o, own }); }} className={cn("rounded-pill px-3 py-1.5 text-[15px] font-semibold", o.own[e] ? "text-primary" : "text-soft hover:text-foreground")}>{t("sk_own_sound")}</Upload>
        </div>
      ))}
    </>
  );
}
/** What each drawing looks like, in a few strokes. */
const SMALL: Record<(typeof CHARTS)[number], ReactNode> = {
  line: <><path d="M8 40 30 26 38 31" className="stroke-primary" /><path d="M30 26 48 38" stroke="var(--down)" /><path d="M48 38 72 22 92 10" className="stroke-primary" /></>,
  soft: <><path d="M8 40C24 40 26 24 40 26S56 40 68 30 82 12 92 10V50H8Z" className="fill-primary/20" stroke="none" /><path d="M8 40C24 40 26 24 40 26S56 40 68 30 82 12 92 10" className="stroke-primary" /></>,
  steps: <><path d="M8 40H22V28H40" className="stroke-primary" /><path d="M40 28V38H56" stroke="var(--down)" /><path d="M56 38V24H74V12H92" className="stroke-primary" /></>,
  bars: <g strokeWidth="8"><path d="M14 44V32M28 32V20M70 34V22M84 22V10" className="stroke-primary" /><path d="M42 20V32M56 32V42" stroke="var(--down)" /></g>,
  beads: <g stroke="none">{[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13].map((i) => <circle key={i} cx={14 + (i % 6) * 14.4} cy={14 + Math.floor(i / 6) * 14.4} r="4.8" className={[1, 4, 5, 9, 12].includes(i) ? "fill-primary" : "fill-down"} />)}</g>,
  hours: <g stroke="none">{[2, 4, 3, 5, 1].flatMap((n, k) => Array.from({ length: n }, (_, j) => <rect key={`${k}${j}`} x={11 + k * 17} y={41 - j * 8} width="12" height="6" rx="1.5" className={j < [1, 2, 1, 3, 1][k] ? "fill-primary" : "fill-down"} />))}</g>,
  clock: <g transform="translate(50 26)" strokeWidth="2.6">{Array.from({ length: 20 }, (_, i) => { const a = (i / 20) * Math.PI * 1.5 - 2, w = i % 3 === 0; return <line key={i} x1={Math.cos(a) * (w ? 15 : 12)} y1={Math.sin(a) * (w ? 15 : 12)} x2={Math.cos(a) * (w ? 23 : 5)} y2={Math.sin(a) * (w ? 23 : 5)} className={w ? "stroke-primary" : "stroke-down"} />; })}</g>,
  ring: <g strokeWidth="8" strokeLinecap="butt"><path d="M50 9A17 17 0 0 1 64 36" className="stroke-primary" /><path d="M61.500 38.500A17 17 0 1 1 46.500 9.400" stroke="var(--down)" /></g>,
  none: <path d="M42 26h16" stroke="var(--soft)" />,
};
function HomePart({ s, edit }: { s: Skin; edit: Edit }) {
  const h = s.home, set = (p: Partial<Skin["home"]>) => edit({ home: { ...h, ...p } });
  return (
    <>
      <div className="grid grid-cols-3 gap-3 pb-3 pt-1">{CHARTS.map((k) => <Tile key={k} on={h.chart === k} onClick={() => set({ chart: k })} label={t(`sk_c_${k}`)} className="aspect-[100/52] w-full"><svg viewBox="0 0 100 52" className="size-full" fill="none" strokeWidth="4" strokeLinejoin="round" strokeLinecap="round">{SMALL[k]}</svg></Tile>)}</div>
      <Row k="sk_enter" off={h.chart === "none"}><Pick className="w-58" label={t("sk_enter")} value={h.enter} options={ENTERS.map((v) => [v, t(`sk_i_${v}`)] as const)} onPick={(enter) => set({ enter })} /></Row>
      <Row k="sk_big"><Pick className="w-58" label={t("sk_big")} value={h.big} options={BIGS.map((v) => [v, t(`sk_h_${v}`)] as const)} onPick={(big) => set({ big })} /></Row>
      <Row k="sk_count"><Pick className="w-58" label={t("sk_count")} value={h.count} options={COUNTS.map((v) => [v, t(`sk_n2_${v}`)] as const)} onPick={(count) => set({ count })} /></Row>
      <Row k="sk_counts"><ToggleSwitch label={t("sk_counts")} checked={h.counts} onChange={(counts) => set({ counts })} /></Row>
    </>
  );
}
const PAGE = { color: ColorPart, back: BackPart, shape: ShapePart, type: TypePart, move: MovePart, sound: SoundPart, home: HomePart };

const VIEWS = ["start", "match", "matches"] as const;
/** The window itself, small: the real pages with the real numbers. A match is shown the way every match begins. */
function Stage({ b, view }: { b: Bot; view: (typeof VIEWS)[number] }) {
  const [size, setSize] = useState([innerWidth, innerHeight]), box = useRef<HTMLDivElement>(null), [k, setK] = useState(0.4);
  useEffect(() => { const f = () => { setSize([innerWidth, innerHeight]); if (box.current) setK(box.current.clientWidth / innerWidth); }; f(); addEventListener("resize", f); return () => removeEventListener("resize", f); }, []);
  const book = useBook(), s = book.draft!, l = useLook(s, book.dark ?? wantDark(useStore().s!.settings.theme)), first = { iid: b.id, k: 0, e: 5, tw: [1, 1, 1, 1, 1, 1], cr: [0, 0] as [number, number] };
  return (
    <div ref={box} aria-hidden inert className="relative w-full overflow-hidden rounded-2xl shadow-[0_0_0_1px_var(--line),var(--lift)]" style={{ aspectRatio: `${size[0]} / ${size[1]}` }}>
      <div className="absolute left-0 top-0 origin-top-left" style={{ width: size[0], height: size[1], transform: `scale(${k})` }}>
        <Back s={s} l={l} turn={VIEWS.indexOf(view)} />
        <AnimatePresence mode="wait" initial={false} custom={1}><motion.div key={`${view}${s.move.page}${s.move.pace}`} custom={1} {...pageMove(s.move)} className="absolute inset-0">{view === "start" ? <Start b={b} go={() => undefined} /> : view === "match" ? <Match b={b} live={first} /> : <Matches b={b} first={null} />}</motion.div></AnimatePresence>
        <Head page={view === "matches" ? "matches" : "start"} go={() => undefined} id="stage" />
      </div>
    </div>
  );
}

function Kit({ done }: { done: () => void }) {
  const book = useBook(), s = book.draft!, b = useBot(), st = useStore(), theme = st.s!.settings.theme, dark = book.dark ?? wantDark(theme);
  const [part, setPart] = useState<Part>("color"), [view, setView] = useState<(typeof VIEWS)[number]>("start"), past = useRef<Skin[]>([]), [canUndo, setCanUndo] = useState(false), stamp = useRef(0);
  // kept by itself a moment after the last change
  useEffect(() => { const id = setTimeout(() => void packed(s).then(save).catch(() => say({ k: "not_saved" })), 500); return () => clearTimeout(id); }, [s]);
  // meanwhile nothing from another PC takes its place
  useEffect(() => { void call("skin_open", { id: s.id }); return () => void call("skin_open", { id: null }); }, [s.id]);
  const edit: Edit = (p) => {
    // one pull of a slider is one step back
    const now = Date.now(); if (now - stamp.current > 700) { past.current = [...past.current.slice(-60), s]; setCanUndo(true); } stamp.current = now;
    // the elixir and the opponent only appear in a match
    for (const k of ["light", "dark"] as const) if (p[k] && s[k] && (p[k].elixir !== s[k].elixir || p[k].foe !== s[k].foe)) setView("match");
    if (p.home) setView("start");
    setDraft({ ...s, ...p });
  };
  const undo = () => { const o = past.current.pop(); if (o) setDraft(o); setCanUndo(past.current.length > 0); stamp.current = 0; };
  const back = useRef(undo); back.current = undo;
  useEffect(() => { const f = (e: KeyboardEvent) => { if (e.ctrlKey && e.key === "z" && !(e.target instanceof HTMLInputElement && e.target.type === "text")) { e.preventDefault(); back.current(); } }; addEventListener("keydown", f); return () => removeEventListener("keydown", f); }, []);
  const sideTo = (d: boolean) => { const k = d ? "dark" : "light"; if (!s[k]) edit({ [k]: other(side(s, !d), d) }); setDraft({ ...(s[k] ? s : { ...s, [k]: other(side(s, !d), d) }) }, d); };
  const from = async (id: string) => {
    const o = skinOf(id); await load(o);
    const p = Object.fromEntries(FIELDS[part].map((k) => [k, o[k]])) as Partial<Skin>, files = [...usedBy({ ...s, back: { ...s.back, kind: "plain", image: "" }, type: { ...s.type, font: "hanken", own: "" }, sound: { pack: "none", own: {} }, ...p } as Skin)];
    await Promise.all(files.map((n) => { const d = asData(o.id, n); return d && keep(s.id, n, d); }));
    edit(p);
  };
  const Page = PAGE[part], others = [...SHIPPED, ...book.own].filter((x) => x.id !== s.id), seg = "h-8 rounded-pill px-3.5 text-[15px] font-semibold transition-colors";
  return (
    <div className="flex h-full flex-col gap-5 px-[6vw] pb-[4vh] pt-26">
      <FluidTabs activeIndex={PARTS.indexOf(part)} onActiveIndexChange={(i) => setPart(PARTS[i])} className="w-full max-w-none shrink-0 justify-start">
        <FluidTabs.List aria-label={t("nav_skins")} className="grow">{PARTS.map((k) => <FluidTabs.Tab key={k} className={cn("h-9 grow px-3 text-[16px] font-semibold transition-colors duration-200", k === part ? "text-foreground" : "text-soft hover:text-foreground")}>{t(`sk_p_${k}`)}</FluidTabs.Tab>)}</FluidTabs.List>
      </FluidTabs>
      <div className="grid min-h-0 flex-1 grid-cols-[minmax(0,1.12fr)_minmax(0,1fr)] gap-[4vw]">
        <div className="min-w-0">
          <Stage b={b} view={view} />
          <div className="mt-3 flex flex-wrap items-center justify-between gap-2">
            <div className="flex">{VIEWS.map((v) => <button key={v} type="button" aria-pressed={v === view} onClick={() => setView(v)} className={cn(seg, v === view ? "bg-foreground/8" : "text-soft hover:text-foreground")}>{t(v === "match" ? "sk_match" : `nav_${v}`)}</button>)}</div>
            <div className="flex">{([false, true] as const).map((d) => <button key={String(d)} type="button" aria-pressed={d === dark} onClick={() => sideTo(d)} className={cn(seg, d === dark ? "bg-foreground/8" : "text-soft hover:text-foreground")}>{t(d ? "dark" : "light")}</button>)}</div>
          </div>
        </div>
        <div className="scroll -mr-3 min-h-0 pr-3 [mask-image:linear-gradient(#000_calc(100%-1rem),transparent)]">
          <motion.div key={part} initial={{ opacity: 0, y: 10 }} animate={{ opacity: 1, y: 0 }} transition={{ duration: 0.18 }} className="px-1.5 pb-5 pt-1">
            <Page s={s} edit={edit} dark={dark} />
            <div className="[&_.border-b]:border-0"><Row k="sk_from"><Pick className="w-48" label={t("sk_from")} value="" options={others.map((o) => [o.id, nameOf(o)] as const)} none={t("sk_from_pick")} onPick={(id) => void from(id)} /></Row></div>
          </motion.div>
        </div>
      </div>
      <div className="flex shrink-0 flex-wrap items-center gap-3">
        <Field label={t("sk_name")} value={s.name} placeholder={t("sk_name")} onSave={(v) => edit({ name: [...v].slice(0, 28).join("") || s.name })} className="w-56" />
        <Field label={t("sk_author")} value={s.by} placeholder={t("sk_author")} onSave={(v) => edit({ by: [...v].slice(0, 28).join("") })} className="w-40" />
        <div className="ml-auto flex items-center gap-3">
          <TextButton onClick={undo} className={cn("px-2", !canUndo && "pointer-events-none opacity-40")}>{t("sk_undo")}</TextButton>
          <Pill onClick={() => edit(dice(s))}>{t("sk_dice")}</Pill>
          <button type="button" onClick={done} className="h-9 rounded-pill bg-primary px-6 text-[16px] font-semibold text-on hover:bg-primary-hover active:scale-97">{t("sk_done")}</button>
        </div>
      </div>
    </div>
  );
}

export default function Skins() {
  const book = useBook(), c = useStore().s!.settings;
  // a shipped skin stays as it is: building begins with a copy
  const build = async () => {
    const s = skinOf(c.skin), mine = book.own.includes(s);
    if (mine) return setDraft(s);
    const copy = { ...s, id: newId(), name: t("sk_copy_of", { n: nameOf(s) }), by: "" };
    await save({ orange: 1, skin: copy, assets: {} }); change({ skin: copy.id }); setDraft(copy);
  };
  const done = () => { void packed(book.draft!).then(save).then(() => setDraft(null)); };
  return book.draft ? <Kit done={done} /> : <Gallery build={() => void build()} />;
}
