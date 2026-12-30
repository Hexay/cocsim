import { useState } from "react";
import type { Choice, Menu, Named, Order } from "./api";
import { NO_ARMY } from "./army";
import { type Picked, firstOf } from "./bases";
import { POLICY, POLICY_HALL } from "./minds";

const FIRST_HALL = 9;
/** always the same, so that the same attack gives the same battle */
const SEED = 1;

const suggested = (menu: Menu, townHall: number) => menu.rosters.find((r) => r.townHall === townHall)?.suggested ?? NO_ARMY;

/** The next attack: on what, with what, and by whom. */
export function useSetup(menu: Menu) {
  const [draft, setDraft] = useState<Named | null>(null);
  const [picked, setPicked] = useState(() => firstOf(menu, menu.villages[Math.floor(menu.villages.length / 2)]?.townHall ?? FIRST_HALL));
  const [attacker, setAttacker] = useState(picked.townHall);
  const [choice, setChoice] = useState<Choice>(() => suggested(menu, picked.townHall));
  const [mind, setMind] = useState("person");

  const attackFrom = (townHall: number) => {
    setAttacker(townHall);
    setChoice(suggested(menu, townHall));
  };
  const pick = (next: Picked) => {
    setPicked(next);
    if (next.townHall !== picked.townHall) attackFrom(next.townHall);
    if (mind === POLICY && next.townHall !== POLICY_HALL) setMind("auto");
  };
  /** The village being built becomes the one to attack. */
  const target = (village: Named) => {
    setDraft(village);
    pick({ townHall: village.base.town_hall, ref: { type: "base", ...village } });
  };
  const order: Order = { village: picked.ref, attacker, choice, mind, seed: SEED };
  return { draft, picked, pick, target, attacker, attackFrom, choice, setChoice, mind, setMind, order };
}

export type Setup = ReturnType<typeof useSetup>;
