import type { Engine } from "../../../wasm/cocsim.js";
import type { Decision, Frame, News, Tap } from "../api";
import { Attack, type Hall, type Mind, type Seen, type Spot } from "./attack.ts";

const FRAME_SUBS = 8;
const SHOT_SUBS = 2;

/** spell -> its radius at each level */
export type Radii = Record<string, number[]>;
export type PlainTap = Pick<Tap, "sub" | "kind" | "where">;

const unit = (u: number[]) => [u[0], u[1], u[3], u[4], u[5], u[6], u[7], u[2], u[8], u[9]] as Frame["units"][number];

const placed = (shots: number[][]) => shots.map(([id, data, x, y, fromX, fromY, aimX, aimY, air]) => {
  const flown = Math.hypot(x! - fromX!, y! - fromY!);
  const share = flown ? Number((flown / (flown + Math.hypot(aimX! - x!, aimY! - y!))).toFixed(3)) : 0;
  return [id, x, y, data, aimX, aimY, share, air] as Frame["shots"][number];
});

/** viewer/game.py in the page. A change plays the battle again from its start, which is quick here. */
export class Game {
  readonly hall: Hall;
  readonly mind: Mind | null;
  taps: Tap[];
  private readonly radii: Radii;
  private readonly attack: Attack;
  private readonly frames: Frame[] = [];
  private readonly decisions: Decision[] = [];
  private flown: Frame["flown"] = [];
  private done = 0;
  private nextChoice: number;

  /** `mind` acts from sub-step `from` on, after `taps`. */
  constructor(engine: Engine, hall: Hall, radii: Radii, mind: Mind | null, taps: PlainTap[] = [], from = 0) {
    this.hall = hall;
    this.mind = mind;
    this.radii = radii;
    this.attack = new Attack(engine.start(hall.input), hall);
    this.taps = taps.map((t) => ({ ...t, refused: null })).sort((a, b) => a.sub - b.sub);
    this.nextChoice = Math.max(from, this.attack.session.sub);
    this.frame();
  }

  get over() {
    return this.attack.seen.over;
  }

  free() {
    this.attack.session.free();
  }

  /** What the page, which has that many frames and decisions, lacks. */
  news(frames: number, decisions: number): News {
    return { frames: this.frames.slice(frames), decisions: this.decisions.slice(decisions), taps: this.taps, over: this.over };
  }

  private frame() {
    const { attack } = this;
    attack.look();
    const seen = attack.session.observe({ revealAll: true }) as Seen;
    this.frames.push({
      sub: attack.session.sub, percent: seen.pct, stars: seen.stars, townHall: seen.town_hall, timeLeft: seen.time_left, over: seen.over,
      left: attack.left(), ready: attack.ready(), hidden: seen.hidden,
      invisible: [...seen.buildings, ...seen.units].filter((r) => r[r.length - 1]).map((r) => r[0]!),
      buildings: seen.buildings.map((b) => [b[0]!, b[5]!, b[6]!, b[7]!, b[8]!]),
      traps: attack.seen.traps.map((t) => t[0]!),
      units: seen.units.filter((u) => !u[10] && !u[11]).map(unit),
      away: seen.units.filter((u) => u[11]).map(unit),
      // an icon, and the demo has none
      recalled: null,
      spells: seen.spells.map((s) => [s[0]!, s[1]!, s[3]!, s[4]!, s[5]!, this.radii[s[1]!]?.[s[2]!] ?? 0]),
      shots: placed(seen.shots), flown: this.flown,
    });
    this.flown = [];
  }

  private did(kind: number, where: Spot | null) {
    this.taps.push({ sub: this.attack.session.sub, kind, where, refused: null });
    this.done = this.taps.length;
  }

  private choose(mind: Mind) {
    const { attack } = this;
    const { sub } = attack.session;
    const { kind, where, refused, wait } = attack.choose(mind);
    const score = attack.seen.stars + attack.seen.pct / 100;
    this.decisions.push({ sub, kind, where, kinds: null, places: attack.kinds.map(() => []), value: null, score });
    if (kind && refused === null) this.did(kind, where);
    this.nextChoice = sub + wait;
  }

  /** Does the taps that are due; the sub-step of the next one. */
  private follow(): number {
    for (; this.done < this.taps.length; this.done++) {
      const tap = this.taps[this.done]!;
      if (tap.sub > this.attack.session.sub) return tap.sub;
      tap.refused = this.attack.act(tap.kind, tap.where);
    }
    return Infinity;
  }

  private last() {
    return this.frames[this.frames.length - 1]!.sub;
  }

  /** Plays to sub-step `stop` or the end, looking at the projectiles on the way. */
  private play(stop: number) {
    const { session } = this.attack;
    const last = this.last();
    while (session.sub < stop) {
      // counted from the frame, so that stopping for a tap or a decision changes nothing
      const count = Math.min(SHOT_SUBS - ((session.sub - last) % SHOT_SUBS), stop - session.sub);
      if (session.step(count) < count) return;
      const since = session.sub - last;
      if (since < FRAME_SUBS && since % SHOT_SUBS === 0) this.flown.push([session.sub, placed(session.shots() as number[][])]);
    }
  }

  /** Plays to sub-step `until` or the end. */
  advance(until: number) {
    const { session } = this.attack;
    while (session.sub < until && !this.over) {
      if (this.mind && session.sub >= this.nextChoice) this.choose(this.mind);
      const due = this.last() + FRAME_SUBS;
      const stop = Math.min(due, this.mind ? this.nextChoice : due, this.follow());
      this.play(stop);
      if (session.sub >= due || session.sub < stop) this.frame();
    }
  }

  /** A person's action at the latest moment; why it was refused, if it was. */
  tap(kind: number, x: number, y: number) {
    const where: Spot | null = this.attack.kinds[kind]?.method === "ability" ? null : [x, y];
    const refused = this.attack.act(kind, where);
    if (refused === null) this.did(kind, where);
    return refused;
  }
}
