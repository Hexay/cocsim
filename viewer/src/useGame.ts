import { useCallback, useEffect, useRef, useState } from "react";
import * as api from "./api";
import { type Arriving, stillArriving } from "./arriving";
import { SUB_MS } from "./playback";

const FRAME_SUBS = 8;
/** Sub-steps the battle plays ahead of what is shown: little for a person, whose taps join at its latest moment. */
const ATTACKER_AHEAD = 900;
/** The time between two frames, and what passes at `pace` while the server answers. */
const personAhead = (pace: number) => FRAME_SUBS + 4 * Math.max(pace, 1);
/** An attacker's battle arrives in parts of this many sub-steps, so that the first moments show at once. */
const PART = 300;
const PANELS_MS = 100;
/** The attacker of a battle that is only played back. */
export const RECORDED = "recorded";

export type Battle = Omit<api.Started, "over"> & { mind: string; over: string | null };
export type PlainTap = Pick<api.Tap, "sub" | "kind" | "where">;

export type GameState =
  | { type: "idle" }
  | { type: "loading" }
  | { type: "failed"; error: string }
  | { type: "playing"; battle: Battle; rival: Battle | null };

export const firstSub = (b: Battle) => b.frames[0]?.sub ?? 0;
const lastSub = (b: Battle) => b.frames[b.frames.length - 1]?.sub ?? 0;

/** The last moment that can be shown, on the first battle's clock: battles still being played hold the others back. */
export function reach(battle: Battle, rival: Battle | null): number {
  const lengths = (rival ? [battle, rival] : [battle]).map((b) => ({ length: lastSub(b) - firstSub(b), over: b.over }));
  const waiting = lengths.filter((b) => b.over === null).map((b) => b.length);
  return firstSub(battle) + (waiting.length ? Math.min(...waiting) : Math.max(...lengths.map((b) => b.length)));
}

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

export function useGame() {
  const [state, setState] = useState<GameState>({ type: "idle" });
  const [playing, setPlaying] = useState(true);
  const [speed, setSpeed] = useState(2);
  const [shownSub, setShownSub] = useState(0);
  const [notice, setNotice] = useState("");
  const [editing, setEditing] = useState(false);
  const [arriving, setArriving] = useState<readonly Arriving[]>([]);
  const placed = useRef(0);
  /** The moment on screen, read by the canvas on every animation frame, and the same moment of the rival. */
  const sub = useRef(0);
  const rivalSub = useRef(0);
  const battle = useRef<Battle | null>(null);
  const rival = useRef<Battle | null>(null);
  /** whether the rival was put there by a first edit, and goes with the battle */
  const original = useRef(false);
  const steps = useRef<{ past: Battle[]; future: Battle[] }>({ past: [], future: [] });
  const asking = useRef(new Set<number>());

  const show = useCallback((next: Battle) => {
    battle.current = next;
    setNotice("");
    setArriving([]);
    setState({ type: "playing", battle: next, rival: rival.current });
  }, []);

  const fail = useCallback((e: unknown) => {
    battle.current = null;
    setState({ type: "failed", error: message(e) });
  }, []);

  const open = useCallback(async (started: Promise<api.Started>, mind: string, at?: number) => {
    battle.current = null;
    steps.current = { past: [], future: [] };
    if (original.current) [rival.current, original.current] = [null, false];
    setEditing(false);
    setState({ type: "loading" });
    try {
      const next = { ...(await started), mind };
      sub.current = at ?? firstSub(next);
      setPlaying(true);
      show(next);
    } catch (e) {
      fail(e);
    }
  }, [fail, show]);

  const start = useCallback((order: api.Order) => open(api.start(order), order.mind), [open]);
  const watch = useCallback((name: string) => open(api.watch(name), RECORDED), [open]);
  const play = useCallback((name: string, replay: unknown) => open(api.play(name, replay), RECORDED), [open]);

  /** `mind` goes on from the moment `at`, by default the one on screen. */
  const takeOver = useCallback((mind: string, at = sub.current) => {
    const now = battle.current;
    if (now) void open(api.fork(now.id, Math.floor(at), mind), mind, at);
  }, [open]);

  const edit = useCallback(async (taps: PlainTap[]) => {
    const now = battle.current;
    if (!now) return;
    try {
      const next = { ...(await api.edit(now.id, taps.map(({ sub, kind, where }) => ({ sub, kind, where })))), mind: RECORDED };
      if (battle.current !== now) return;
      if (!rival.current) [rival.current, original.current] = [now, true];
      steps.current = { past: [...steps.current.past, now], future: [] };
      show(next);
    } catch (e) {
      setNotice(message(e));
    }
  }, [show]);

  const step = useCallback((from: "past" | "future", to: "past" | "future") => {
    const next = steps.current[from].pop();
    if (!next || !battle.current) return;
    steps.current[to].push(battle.current);
    show(next);
  }, [show]);
  const undo = useCallback(() => step("past", "future"), [step]);
  const redo = useCallback(() => step("future", "past"), [step]);

  /** Keeps the battle on screen beside whatever comes next, or lets go of it. */
  const compare = useCallback((on: boolean) => {
    if (!battle.current) return;
    [rival.current, original.current] = [on ? battle.current : null, false];
    show(battle.current);
  }, [show]);

  const load = useCallback(async (now: Battle, at: number, all: boolean, pace: number) => {
    const ahead = all ? Infinity : now.mind === "person" ? personAhead(pace) : ATTACKER_AHEAD;
    const last = lastSub(now);
    if (asking.current.has(now.id) || now.over || last >= at + ahead) return;
    asking.current.add(now.id);
    try {
      const news = await api.advance(now.id, Math.min(Math.ceil(at + ahead), last + PART), now.frames.length, now.decisions.length);
      now.frames.push(...news.frames);
      now.decisions.push(...news.decisions);
      now.taps = news.taps;
      now.over = news.over;
    } catch (e) {
      if (battle.current === now) fail(e);
      else if (rival.current === now) now.over = message(e);
    } finally {
      asking.current.delete(now.id);
    }
  }, [fail]);

  useEffect(() => {
    let [handle, before, panels] = [0, performance.now(), 0];
    const tick = (time: number) => {
      const [now, other] = [battle.current, rival.current];
      if (now) {
        if (playing) sub.current = Math.min(sub.current + (Math.min(time - before, 100) / SUB_MS) * speed, reach(now, other));
        const all = now.mind !== "person" && (editing || other !== null);
        void load(now, sub.current, all, speed);
        if (other) {
          rivalSub.current = sub.current - firstSub(now) + firstSub(other);
          if (other !== now) void load(other, rivalSub.current, other.mind !== "person", speed);
        }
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
  }, [playing, speed, editing, load]);

  const seek = useCallback((to: number) => {
    sub.current = to;
    setShownSub(to);
  }, []);

  /** Plays or pauses; at the end it plays again from the start. */
  const toggle = useCallback(() => {
    const now = battle.current;
    if (!now) return;
    const ended = now.over !== null && sub.current >= reach(now, rival.current);
    if (ended) seek(firstSub(now));
    setPlaying((on) => ended || !on);
  }, [seek]);

  const tap = useCallback(async (kind: number, x: number, y: number) => {
    const now = battle.current;
    if (!now || now.over) return;
    const key = ++placed.current;
    const settle = (at: number | null) => setArriving((all) => all.flatMap((a) => (a.key !== key ? [a] : at === null ? [] : [{ ...a, sub: at }])));
    if (now.layout.kinds[kind]?.method !== "ability") setArriving((all) => [...stillArriving(all, sub.current - FRAME_SUBS), { key, kind, x, y, sub: null }]);
    try {
      const { refused, taps } = await api.tap(now.id, kind, x, y);
      now.taps = taps;
      settle(refused ? null : (taps[taps.length - 1]?.sub ?? null));
      setNotice(refused ? why(refused) : "");
    } catch (e) {
      settle(null);
      setNotice(message(e));
    }
  }, []);

  /** Says why the game doesn't take a tap, without asking it. */
  const refuse = useCallback((reason: string) => setNotice(why(reason)), []);

  return {
    refuse, state, sub, rivalSub, shownSub, playing, setPlaying, toggle, speed, setSpeed, seek, start, watch, play, takeOver, tap, arriving, notice,
    editing, setEditing, edit, undo, redo, compare,
    canUndo: steps.current.past.length > 0, canRedo: steps.current.future.length > 0,
  };
}

const REFUSALS: Record<string, string> = {
  tile: "Too close to a building, or off the map. Pick open grass.",
  start: "The battle can't begin yet at that moment.",
  army: "None of those left. Pick another card.",
  ability: "That hero can't use an ability right now.",
  carried: "Those come out of the siege machine.",
  over: "The battle has ended.",
};
export const why = (refused: string) => REFUSALS[refused] ?? refused;
