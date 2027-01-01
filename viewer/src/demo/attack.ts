import type { Session } from "../../../wasm/cocsim.js";
import type { Kind, Layout } from "../api";

/** What viewer/demo.py writes for a Town Hall. */
export interface Hall {
  input: unknown;
  layout: Layout;
  cards: { count: number; siege: boolean; strength: number }[];
  line: Spot[];
}

type Count = [id: number, count: number];
export type Spot = [number, number];

/** The parts of an observation used here; docs/stepping.md has the columns. */
export interface Seen {
  over: string | null;
  pct: number;
  stars: number;
  town_hall: boolean;
  time_left: number | null;
  army: { units: Count[]; sieges: Count[]; spells: Count[]; heroes: number[]; cc: [number, number, number][] };
  abilities: number[];
  recalled: number[][];
  hidden: number[];
  buildings: number[][];
  traps: number[][];
  units: number[][];
  spells: number[][];
  shots: number[][];
}
export type Mind = (attack: Attack) => { kind: number; where: Spot | null };

const THINK_SUBS = 31;
const TAP_SUBS = 8;
const SPELL_SUBS = 186;

/** As Python's `round`, so that spells land where the viewer's do. */
function roundEven(v: number) {
  const low = Math.floor(v);
  return v - low === 0.5 ? low + (low % 2) : Math.round(v);
}

/** The oldest recall's units, which are placed again together. */
const nextRecalled = (seen: Seen) => {
  const first = seen.recalled[0];
  return first ? seen.recalled.filter((r) => r[0] === first[0] && r[1] === first[1]) : [];
};

/** viewer/attack.py in the page; tests/test_demo.py checks that both play the same. */
export class Attack {
  readonly session: Session;
  readonly hall: Hall;
  readonly kinds: Kind[];
  seen: Seen;

  constructor(session: Session, hall: Hall) {
    this.session = session;
    this.hall = hall;
    this.kinds = hall.layout.kinds;
    this.seen = session.observe() as Seen;
  }

  look() {
    this.seen = this.session.observe() as Seen;
  }

  left(): number[] {
    const { army } = this.seen;
    const own = new Map<number, number>([...army.units, ...army.sieges, ...army.spells, ...army.heroes.map((h): Count => [h, 1])]);
    const castle = new Map(army.cc.map(([id, , count]) => [id, count]));
    const counts = this.kinds.map((k) => {
      if (k.method === "redeploy") return nextRecalled(this.seen).length;
      return k.method === "wait" || k.method === "ability" ? 0 : ((k.castle ? castle : own).get(k.id) ?? 0);
    });
    const { cards } = this.hall;
    // the first siege machine placed is the only one
    const used = cards.some((c, i) => c.siege && counts[i]! < c.count);
    return used ? counts.map((n, i) => (cards[i]!.siege ? 0 : n)) : counts;
  }

  ready(): boolean[] {
    const left = this.left();
    return this.kinds.map((k, i) => (k.method === "ability" ? this.seen.abilities.includes(k.id) : left[i]! > 0));
  }

  /** Why the game refuses it, if it does. */
  act(kind: number, where: Spot | null): string | null {
    const card = this.kinds[kind]!;
    if (card.method === "carried") return "carried";
    const at = where ? { x: where[0], y: where[1] } : {};
    if (card.method !== "redeploy") return this.session.act(card.method, { data: card.id, castle: card.castle, ...at });
    const [waiting] = nextRecalled(this.session.observe() as Seen);
    return waiting ? this.session.act("redeploy", { data: waiting[0], castle: Boolean(waiting[1]), ...at }) : "army";
  }

  /** Lets `mind` act; `wait`: the sub-steps until it does again. */
  choose(mind: Mind) {
    this.look();
    const { kind, where } = mind(this);
    return { kind, where, refused: kind ? this.act(kind, where) : null, wait: kind ? TAP_SUBS : THINK_SUBS };
  }
}

/** attack.py's `autopilot`. */
export const autopilot: Mind = (attack) => {
  const { kinds, seen, hall, session } = attack;
  const counts = attack.left();
  const having = (...methods: Kind["method"][]) => kinds.flatMap((k, i) => (counts[i]! > 0 && methods.includes(k.method) ? [i] : []));
  const waiting = having("deploy", "hero", "redeploy");
  if (waiting.length) {
    const strongest = waiting.reduce((a, b) => (hall.cards[b]!.strength > hall.cards[a]!.strength ? b : a));
    return { kind: strongest, where: hall.line[Math.floor(session.sub / TAP_SUBS) % hall.line.length]! };
  }
  const own = seen.units.filter((u) => u[7] === 0 && u[5]! > 0);
  const ready = attack.ready();
  const ability = kinds.findIndex((k, i) => ready[i] && k.method === "ability" && own.some((u) => u[1] === k.id && u[5]! < u[6]! / 2));
  if (ability >= 0) return { kind: ability, where: null };
  const [spell] = having("spell");
  if (spell !== undefined && own.length && session.sub % SPELL_SUBS < THINK_SUBS) {
    const middle = (axis: number) => roundEven(own.reduce((sum, u) => sum + u[axis]!, 0) / own.length);
    return { kind: spell, where: [middle(3), middle(4)] };
  }
  return { kind: 0, where: null };
};
