import { useCallback, useEffect, useRef, useState } from "react";
import * as api from "./api";
import { SUB_MS } from "./playback";

/** Sub-steps the battle plays ahead of what is shown: little for a person, whose taps join at its latest moment. */
const AHEAD = { person: 12, attacker: 900 };
const PANELS_MS = 100;
/** The attacker of a battle that is only played back. */
export const RECORDED = "recorded";

export type Battle = Omit<api.Started, "over"> & { mind: string; over: string | null };

export type GameState =
  | { type: "loading" }
  | { type: "failed"; error: string }
  | { type: "playing"; battle: Battle };

export function useGame() {
  const [state, setState] = useState<GameState>({ type: "loading" });
  const [playing, setPlaying] = useState(true);
  const [speed, setSpeed] = useState(2);
  const [shownSub, setShownSub] = useState(0);
  const [notice, setNotice] = useState("");
  /** The moment on screen, read by the canvas on every animation frame. */
  const sub = useRef(0);
  const battle = useRef<Battle | null>(null);
  const asking = useRef(false);

  const fail = useCallback((e: unknown) => {
    battle.current = null;
    setState({ type: "failed", error: e instanceof Error ? e.message : String(e) });
  }, []);

  const open = useCallback(async (started: Promise<api.Started>, mind: string, at?: number) => {
    battle.current = null;
    setState({ type: "loading" });
    try {
      const next = { ...(await started), mind };
      battle.current = next;
      sub.current = at ?? next.frames[0]?.sub ?? 0;
      setNotice("");
      setPlaying(true);
      setState({ type: "playing", battle: next });
    } catch (e) {
      fail(e);
    }
  }, [fail]);

  const start = useCallback((order: api.Order) => open(api.start(order), order.mind), [open]);
  const watch = useCallback((name: string) => open(api.watch(name), RECORDED), [open]);

  const takeOver = useCallback((mind: string) => {
    const now = battle.current;
    if (now) void open(api.fork(now.id, Math.floor(sub.current), mind), mind, sub.current);
  }, [open]);

  const load = useCallback(async (now: Battle) => {
    const ahead = now.mind === "person" ? AHEAD.person : AHEAD.attacker;
    const last = now.frames[now.frames.length - 1]?.sub ?? 0;
    if (asking.current || now.over || last >= sub.current + ahead) return;
    asking.current = true;
    try {
      // an attacker's battle arrives in parts, so that the first moments show at once
      const until = Math.min(Math.ceil(sub.current + ahead), last + 300);
      const news = await api.advance(now.id, until, now.frames.length, now.decisions.length);
      if (battle.current !== now) return;
      now.frames.push(...news.frames);
      now.decisions.push(...news.decisions);
      now.taps = news.taps;
      now.over = news.over;
    } catch (e) {
      if (battle.current === now) fail(e);
    } finally {
      asking.current = false;
    }
  }, [fail]);

  useEffect(() => {
    let [handle, before, panels] = [0, performance.now(), 0];
    const tick = (time: number) => {
      const now = battle.current;
      if (now) {
        const last = now.frames[now.frames.length - 1]?.sub ?? 0;
        if (playing) sub.current = Math.min(sub.current + (Math.min(time - before, 100) / SUB_MS) * speed, last);
        void load(now);
        if (time - panels > PANELS_MS) {
          panels = time;
          setShownSub(sub.current);
        }
      }
      before = time;
      handle = requestAnimationFrame(tick);
    };
    handle = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(handle);
  }, [playing, speed, load]);

  const seek = useCallback((to: number) => {
    sub.current = to;
    setShownSub(to);
  }, []);

  const tap = useCallback(async (kind: number, x: number, y: number) => {
    const now = battle.current;
    if (!now || now.over) return;
    try {
      const { refused, taps } = await api.tap(now.id, kind, Math.round(x), Math.round(y));
      now.taps = taps;
      setNotice(refused ? REFUSALS[refused] ?? refused : "");
    } catch (e) {
      setNotice(e instanceof Error ? e.message : String(e));
    }
  }, []);

  return { state, sub, shownSub, playing, setPlaying, speed, setSpeed, seek, start, watch, takeOver, tap, notice };
}

const REFUSALS: Record<string, string> = {
  tile: "Too close to a building, or off the map. Pick open grass.",
  army: "None of those left.",
  ability: "That hero can't use an ability right now.",
  over: "The battle has ended.",
};
