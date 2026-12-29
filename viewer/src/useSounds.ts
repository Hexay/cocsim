import { type RefObject, useCallback, useEffect, useRef } from "react";
import type { Art } from "./art";
import { heard } from "./events";
import type { Battle } from "./useGame";

const VOLUME = 0.35;
/** One event does not sound again sooner than this. */
const APART_MS = 90;
/** A longer step in sub-steps is a jump along the timeline, not playing. */
const JUMP = 100;

/** The files of the events a battle can have from the start, fetched before they are needed. */
function expected(art: Art, battle: Battle): string[] {
  const ids = new Set([...battle.layout.kinds.map((k) => k.id), ...battle.layout.buildings.map((b) => b.data)].map(String));
  return Object.entries(art.index.sounds).filter(([event]) => {
    const id = event.split("/")[1];
    return !id || ids.has(id);
  }).flatMap(([, files]) => files);
}

interface Audio {
  context: AudioContext;
  /** what everything plays into */
  out: GainNode;
  /** the same sound, for a recording */
  stream: MediaStream;
  buffers: Map<string, AudioBuffer | undefined>;
}

/** Plays the battle's sounds as `sub` moves forward. Browsers stay silent until the page's first click. Returns where a
 * recording gets them from. */
export function useSounds(battle: Battle | null, sub: RefObject<number>, art: Art | undefined, on: boolean) {
  const audio = useRef<Audio | null>(null);

  useEffect(() => {
    if (!art) return;
    const context = new AudioContext();
    const [out, copy] = [context.createGain(), context.createMediaStreamDestination()];
    out.gain.value = VOLUME;
    out.connect(context.destination);
    out.connect(copy);
    audio.current = { context, out, stream: copy.stream, buffers: new Map() };
    const wake = () => void context.resume();
    window.addEventListener("pointerdown", wake);
    return () => {
      window.removeEventListener("pointerdown", wake);
      audio.current = null;
      void context.close();
    };
  }, [art]);

  useEffect(() => {
    if (!battle || !art || !on || !audio.current) return;
    const { context, out, buffers } = audio.current;
    const fetched = (file: string) => {
      if (!buffers.has(file)) {
        buffers.set(file, undefined);
        fetch(`/art/${file}`).then((r) => r.arrayBuffer()).then((data) => context.decodeAudioData(data))
          .then((buffer) => buffers.set(file, buffer)).catch((e: unknown) => console.error(`Can't play ${file}:`, e));
      }
      return buffers.get(file);
    };
    expected(art, battle).forEach(fetched);
    const buildings = new Map(battle.layout.buildings.map((b) => [b.id, b]));
    const started = new Map<string, number>();
    const play = (event: string) => {
      const takes = art.index.sounds[event];
      const buffer = takes && fetched(takes[Math.floor(Math.random() * takes.length)]!);
      if (!buffer || performance.now() - (started.get(event) ?? -APART_MS) < APART_MS) return;
      started.set(event, performance.now());
      const source = context.createBufferSource();
      source.buffer = buffer;
      source.connect(out);
      source.start();
    };
    let [last, handle] = [sub.current, 0];
    const listen = () => {
      const now = sub.current;
      if (now > last && now - last < JUMP) {
        const { frames } = battle;
        let i = frames.length - 1;
        while (i > 0 && frames[i]!.sub > now) i--;
        for (; i > 0 && frames[i]!.sub > last; i--) heard(frames[i - 1]!, frames[i]!, buildings).forEach(play);
      }
      last = now;
      handle = requestAnimationFrame(listen);
    };
    listen();
    return () => cancelAnimationFrame(handle);
  }, [battle, sub, art, on]);
  return useCallback(() => audio.current?.stream.getAudioTracks() ?? [], []);
}
