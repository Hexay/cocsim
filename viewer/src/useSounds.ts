import { type RefObject, useEffect, useRef } from "react";
import type { Art } from "./art";
import { heard } from "./events";
import type { Battle } from "./useGame";

const VOLUME = 0.35;
/** One sound does not start again sooner than this. */
const APART_MS = 90;
/** A longer step in sub-steps is a jump along the timeline, not playing. */
const JUMP = 100;

/** Plays the battle's sounds as `sub` moves forward. Browsers stay silent until the page's first click. */
export function useSounds(battle: Battle | null, sub: RefObject<number>, art: Art | undefined, on: boolean) {
  const loaded = useRef<{ context: AudioContext; buffers: Map<string, AudioBuffer> } | null>(null);

  useEffect(() => {
    if (!art) return;
    const context = new AudioContext();
    const buffers = new Map<string, AudioBuffer>();
    loaded.current = { context, buffers };
    for (const file of new Set(Object.values(art.cast.sounds))) {
      fetch(`/art/${file}`).then((r) => r.arrayBuffer()).then((data) => context.decodeAudioData(data))
        .then((buffer) => buffers.set(file, buffer)).catch((e: unknown) => console.error(`Can't play ${file}:`, e));
    }
    const wake = () => void context.resume();
    window.addEventListener("pointerdown", wake);
    return () => {
      window.removeEventListener("pointerdown", wake);
      loaded.current = null;
      void context.close();
    };
  }, [art]);

  useEffect(() => {
    if (!battle || !art || !on) return;
    const walls = new Set(battle.layout.buildings.filter((b) => b.class === "Wall").map((b) => b.id));
    const started = new Map<string, number>();
    const play = (event: string) => {
      const file = art.cast.sounds[event];
      const buffer = file && loaded.current?.buffers.get(file);
      if (!file || !buffer || performance.now() - (started.get(file) ?? -APART_MS) < APART_MS) return;
      started.set(file, performance.now());
      const { context } = loaded.current!;
      const [source, gain] = [context.createBufferSource(), context.createGain()];
      source.buffer = buffer;
      gain.gain.value = VOLUME;
      source.connect(gain).connect(context.destination);
      source.start();
    };
    let [last, handle] = [sub.current, 0];
    const listen = () => {
      const now = sub.current;
      if (now > last && now - last < JUMP) {
        const { frames } = battle;
        let i = frames.length - 1;
        while (i > 0 && frames[i]!.sub > now) i--;
        for (; i > 0 && frames[i]!.sub > last; i--) heard(frames[i - 1]!, frames[i]!, walls).forEach(play);
      }
      last = now;
      handle = requestAnimationFrame(listen);
    };
    listen();
    return () => cancelAnimationFrame(handle);
  }, [battle, sub, art, on]);
}
