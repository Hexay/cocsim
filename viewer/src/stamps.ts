import { type Batch, type Matrix, PLAIN, type Stamp, packStrips } from "./batch";
import type { Sprites } from "./parts";
import { type Playing, type Weapon, visit } from "./sprite";

/** What a sprite's look depends on besides its own frame. */
interface Nature {
  /** frames a second of everything in it */
  rates: readonly number[];
  /** something in it shows what its building is doing */
  armed: boolean;
}

/** The last look of a sprite, and once that was asked for again, what it came to. */
interface Known {
  nature: Nature;
  type: Playing["type"];
  frame: number;
  ticks: number[];
  stamp: Stamp | null;
}

const all = new WeakMap<Sprites, Map<number, Known>>();

function natureOf(art: Sprites, id: number): Nature {
  const [rates, seen] = [new Set<number>(), new Set<number>()];
  let armed = false;
  const look = (at: number) => {
    const clip = art.clips[at];
    if (!clip || seen.has(at)) return;
    seen.add(at);
    rates.add(clip.rate);
    armed ||= clip.states !== undefined || (clip.roles?.some((role) => role === "aim" || role === "fire") ?? false);
    for (const child of clip.children) if (child != null) look(child);
  };
  look(id);
  return { rates: [...rates], armed };
}

const tick = (ms: number, rate: number) => Math.floor((Math.max(ms, 0) * rate) / 1000);

/** Whether it looks as it did when it was last asked for. Notes how it looks now. */
function unchanged(known: Known, playing: Playing): boolean {
  const { ticks, nature: { rates } } = known;
  const frame = playing.type === "frame" ? playing.frame : 0;
  let same = known.type === playing.type && known.frame === frame;
  for (let i = 0; i < rates.length; i++) {
    const now = tick(playing.ms, rates[i]!);
    if (ticks[i] !== now) [ticks[i], same] = [now, false];
  }
  [known.type, known.frame] = [playing.type, frame];
  return same;
}

/** Draws a sprite that looks just as the last time it was asked for, such as the second of many walls, without working it out again.
 * Returns false when it doesn't, and has to be drawn piece by piece. */
export function drawStamp(batch: Batch, art: Sprites, id: number, playing: Playing, m: Matrix, weapon: Weapon | undefined): boolean {
  let ofArt = all.get(art);
  if (!ofArt) all.set(art, (ofArt = new Map()));
  let known = ofArt.get(id);
  if (!known) ofArt.set(id, (known = { nature: natureOf(art, id), type: "loop", frame: 0, ticks: [], stamp: null }));
  if (known.nature.armed && weapon) return false;
  if (!unchanged(known, playing)) {
    known.stamp = null;
    return false;
  }
  known.stamp ??= packStrips(art, (strip) => visit(art, id, playing, [1, 0, 0, 1, 0, 0], PLAIN, strip));
  batch.stamp(art, known.stamp, m);
  return true;
}
