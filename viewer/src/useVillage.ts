import { useCallback, useEffect, useMemo, useState } from "react";
import * as api from "./api";
import { type Piece, type Things, type Village, fromBase, keyOf, nextId } from "./village";

interface Steps {
  past: Village[];
  now: Village | null;
  future: Village[];
}

const KEPT = 200;
const NOTHING = { things: [], guards: { units: [], space: [] } };

/** The village being built, with everything that was done to it. */
export function useVillage() {
  const [{ past, now, future }, setSteps] = useState<Steps>({ past: [], now: null, future: [] });
  const [name, setName] = useState("");
  const [{ things: placeable, guards }, setOffer] = useState<{ things: api.Placeable[]; guards: api.GuardsOffer }>(NOTHING);
  const [chosen, setChosen] = useState<number | null>(null);
  const [error, setError] = useState("");
  const townHall = now?.townHall;

  const show = useCallback((base: api.Base, title: string) => {
    setSteps({ past: [], now: fromBase(base), future: [] });
    setName(title);
    setChosen(null);
    setError("");
  }, []);
  const open = useCallback(async (ref: api.VillageRef) => {
    try {
      const { name: title, base } = await api.getVillage(ref);
      show(base, ref.type === "own" ? title : "");
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  }, [show]);

  useEffect(() => {
    if (townHall === undefined) return;
    api.getThings(townHall).then(setOffer).catch((e: unknown) => setError(e instanceof Error ? e.message : String(e)));
  }, [townHall]);
  const things: Things = useMemo(() => new Map(placeable.map((t) => [keyOf(t), t])), [placeable]);

  /** `joined`: part of the step before, as when a wall is drawn. */
  const step = useCallback((make: (now: Village) => Partial<Village>, joined = false) => {
    setSteps((s) => (s.now
      ? { past: joined ? s.past : [...s.past.slice(-KEPT), s.now], now: { ...s.now, ...make(s.now) }, future: [] }
      : s));
  }, []);
  const change = useCallback((make: (pieces: Piece[]) => Piece[], joined = false) => step((now) => ({ pieces: make(now.pieces) }), joined), [step]);
  const setGuards = useCallback((defending: api.Guard[]) => step(() => ({ guards: defending })), [step]);
  const alter = useCallback((id: number, more: Partial<Piece>) => change((all) => all.map((p) => (p.id === id ? { ...p, ...more } : p))), [change]);
  const add = useCallback((thing: api.Placeable, x: number, y: number, joined = false) => {
    if (!now) return;
    const piece = { id: nextId(now), table: thing.table, name: thing.name, level: thing.top, x, y, other: false, settings: thing.fresh, rest: {} };
    change((all) => [...all, piece], joined);
  }, [change, now]);
  const remove = useCallback((id: number) => {
    change((all) => all.filter((p) => p.id !== id));
    setChosen(null);
  }, [change]);

  const undo = useCallback(() => setSteps((s) => (s.past.length && s.now
    ? { past: s.past.slice(0, -1), now: s.past[s.past.length - 1]!, future: [s.now, ...s.future] } : s)), []);
  const redo = useCallback(() => setSteps((s) => (s.future.length && s.now
    ? { past: [...s.past, s.now], now: s.future[0]!, future: s.future.slice(1) } : s)), []);

  return {
    village: now, things, placeable, guards, setGuards, name, setName, chosen, setChosen, error, setError, open, show, change, alter, add, remove, undo, redo,
    canUndo: past.length > 0, canRedo: future.length > 0,
  };
}

export type VillageState = ReturnType<typeof useVillage>;
