// The sounds of the app: finished recordings, one folder per pack (made in design/klang). A skin picks the pack and may bring sounds of its own.
import { type Event, type Skin } from "./skin";
import { asBytes, load } from "./wardrobe";

const FILES = import.meta.glob("./sounds/*/*.ogg", { eager: true, query: "?url", import: "default" }) as Record<string, string>;
/** What to play when a pack has no recording of its own for something. */
const INSTEAD: Partial<Record<Event, Event>> = { crowns3: "win", goal: "win", tower: "start", lost: "stop" };
let ctx: AudioContext | undefined;
const made = new Map<string, Promise<AudioBuffer | null>>();
const playing = new Map<Event, GainNode>();

function buffer(e: Event, s: Skin): Promise<AudioBuffer | null> {
  const own = s.sound.own[e], url = FILES[`./sounds/${s.sound.pack}/${e}.ogg`], k = own ? `${s.id}/${own}` : url;
  if (!k) return INSTEAD[e] ? buffer(INSTEAD[e], s) : Promise.resolve(null);
  let b = made.get(k);
  if (!b) {
    b = (async () => { try { if (own) await load(s); const raw = own ? asBytes(s.id, own) : await (await fetch(url)).arrayBuffer(); return raw && (await ctx!.decodeAudioData(raw)); } catch { made.delete(k); return null; } })();
    made.set(k, b);
  }
  return b;
}
/** Plays a sound of this skin. The same sound twice at once starts anew instead of piling up. */
export async function hear(e: Event, volume: number, s: Skin) {
  ctx ??= new AudioContext();
  void ctx.resume();
  const b = await buffer(e, s);
  if (!b) return 0;
  const now = ctx.currentTime, src = ctx.createBufferSource(), g = ctx.createGain(), old = playing.get(e);
  if (old) old.gain.setTargetAtTime(0, now, 0.015);
  src.buffer = b; g.gain.value = volume ** 1.6; src.connect(g).connect(ctx.destination); src.start(now + 0.01);
  playing.set(e, g); src.onended = () => { if (playing.get(e) === g) playing.delete(e); g.disconnect(); };
  return b.duration;
}
