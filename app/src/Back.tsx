// The ground behind everything. It stands still; only when the page changes it turns or shifts a little, so it costs the bot nothing.
import { useEffect, useMemo, useState } from "react";
import { cn } from "@/lib/utils";
import { contrast, type Look, mix, type Skin } from "./skin";
import { fileOf } from "./wardrobe";
import { shape } from "./slice";

const SLICE = shape(0);
const a = (hex: string, k: number) => `color-mix(in srgb, ${hex} ${(k * 100).toFixed(1)}%, transparent)`;
/** Paper: noise, drawn once by the browser and then repeated. */
const GRAIN = `url("data:image/svg+xml,${encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="240" height="240"><filter id="g"><feTurbulence type="fractalNoise" baseFrequency=".78" numOctaves="3" stitchTiles="stitch"/><feColorMatrix values="0 0 0 0 .3  0 0 0 0 .22  0 0 0 0 .12  0 0 0 -1.35 1.02"/></filter><rect width="240" height="240" filter="url(#g)"/></svg>')}")`;
/** Lines like on a map, all from the same slow wave, so they never cross. */
const WAVES = Array.from({ length: 13 }, (_, i) => {
  const y = (x: number) => 60 + i * 74 + 46 * Math.sin(x / 210 + i * 0.21) + 30 * Math.sin(x / 97 - i * 0.13 + 1.3) * Math.cos(i * 0.4);
  return `M${Array.from({ length: 81 }, (_, k) => `${k * 20} ${y(k * 20).toFixed(1)}`).join("L")}`;
}).join("");

/** How strongly a picture has to be covered so that text on it can be read everywhere. */
const veils = new Map<string, number>();
async function veilFor(url: string, paper: string, ink: string) {
  const k = `${url}${paper}${ink}`, had = veils.get(k);
  if (had !== undefined) return had;
  const img = new Image(); img.src = url; await img.decode();
  const c = document.createElement("canvas"); c.width = 48; c.height = 30;
  const g = c.getContext("2d", { willReadFrequently: true })!; g.drawImage(img, 0, 0, 48, 30);
  const d = g.getImageData(0, 0, 48, 30).data, all: number[] = [];
  for (let i = 0; i < d.length; i += 4 * 3) {
    const px = `#${[d[i], d[i + 1], d[i + 2]].map((v) => v.toString(16).padStart(2, "0")).join("")}`;
    let v = 0.2; while (v < 0.96 && contrast(mix(px, paper, v), ink) < 5) v += 0.04;
    all.push(v);
  }
  const need = all.sort((x, y) => x - y)[Math.floor(all.length * 0.97)];
  veils.set(k, need);
  return need;
}

export default function Back({ s, l, turn = 0 }: { s: Skin; l: Look; turn?: number }) {
  const { kind, power: p, veil, blur } = s.back, { accent, ink, paper } = l.c, go = s.move.ground ? turn : 0, url = kind === "image" ? fileOf(s, s.back.image) : undefined;
  const [need, setNeed] = useState(0.8);
  useEffect(() => { if (!url) return; let on = true; veilFor(url, paper, ink).then((v) => on && setNeed(v), () => undefined); return () => { on = false; }; }, [url, paper, ink]);
  const logo = l.vars["--logo"], turnBy = (deg: number): React.CSSProperties => ({ rotate: `${go * deg}deg`, transition: "rotate 1.1s cubic-bezier(.22,1.18,.36,1)" });
  const inside = useMemo(() => {
    switch (kind) {
      case "glow": return <div className="absolute inset-0" style={{ background: `radial-gradient(75cqw 95cqh at 104% -12%, ${a(accent, 0.1 + 0.42 * p)}, transparent 72%), radial-gradient(60cqw 80cqh at -12% 112%, ${a(logo, 0.05 + 0.26 * p)}, transparent 70%)` }} />;
      case "slice": return <svg viewBox="0 0 100 100" className="absolute -bottom-[74cqh] -right-[30cqh] size-[150cqh]" style={{ ...turnBy(60), color: logo, opacity: 0.05 + 0.17 * p }} fill="currentColor" stroke="currentColor"><circle cx="50" cy="50" r={50 - SLICE.rind / 2} fill="none" strokeWidth={SLICE.rind} /><path d={SLICE.d} strokeWidth={SLICE.edge} strokeLinejoin="round" /></svg>;
      case "waves": return <svg viewBox="0 0 1600 1000" preserveAspectRatio="xMidYMid slice" className="absolute -left-[6%] size-[112%]" style={{ translate: `${go * 2.5}% 0`, transition: "translate 1.1s cubic-bezier(.22,1,.36,1)" }} fill="none" stroke={accent} strokeOpacity={0.07 + 0.3 * p} strokeWidth="2.4"><path d={WAVES} /></svg>;
      case "dots": return <div className="absolute inset-0 [mask-image:linear-gradient(112deg,#0002_30%,#000)]" style={{ backgroundImage: `radial-gradient(circle, ${a(ink, 0.1 + 0.35 * p)} 1.1px, transparent 1.6px)`, backgroundSize: "22px 22px" }} />;
      case "lines": return <div className="absolute inset-0 [mask-image:linear-gradient(100deg,#0003_20%,#000)]" style={{ backgroundImage: `repeating-linear-gradient(118deg, ${a(accent, 0.06 + 0.26 * p)} 0 1px, transparent 1.6px 17px)` }} />;
      case "grain": return <div className="absolute inset-0" style={{ backgroundImage: GRAIN, opacity: 0.08 + 0.42 * p, mixBlendMode: l.dark ? "soft-light" : "multiply" }} />;
      default: return null;
    }
  }, [kind, p, accent, ink, logo, go, l.dark]);
  return (
    <div aria-hidden className={cn("skin pointer-events-none absolute inset-0 overflow-hidden [container-type:size]")}>
      {inside}
      {url && <><img src={url} alt="" className="absolute inset-0 size-full object-cover" style={blur ? { filter: `blur(${(blur * 2.4).toFixed(2)}cqh)`, scale: String(1 + blur * 0.12) } : undefined} /><div className="absolute inset-0" style={{ background: paper, opacity: Math.max(veil, need) }} /></>}
    </div>
  );
}
