import type { Frame } from "./api";
import { Facings } from "./facing";
import { SUB_MS } from "./playback";
import { looks } from "./shots";

export interface Fallen {
  sub: number;
  unit: Frame["units"][number];
}

/** Where a shot ended, in 1/512 tile. */
export interface Landed {
  sub: number;
  x: number;
  y: number;
  air: boolean;
}

/** When things fell and spells landed, read off the frames as they arrive. */
export class History {
  /** building id -> the sub-step it was first seen destroyed */
  readonly ruined = new Map<number, number>();
  readonly fallen: Fallen[] = [];
  readonly landed: Landed[] = [];
  /** units as they were when they attacked */
  readonly blows: Fallen[] = [];
  private flying = new Map<number, Frame["shots"][number]>();
  /** unit id -> the sub-step it was first seen dead */
  readonly died = new Map<number, number>();
  readonly facings = new Facings();
  /** spell id -> the sub-step it was first seen */
  readonly cast = new Map<number, number>();
  /** trap id -> the sub-step it was first seen triggered */
  readonly sprung = new Map<number, number>();
  /** id of a unit or building -> the sub-steps it was seen to attack */
  private readonly attacks = new Map<number, number[]>();
  private readonly counts = new Map<number, number>();
  private seen = 0;

  /** Milliseconds since something last attacked, undefined when it has not. */
  sinceAttack(id: number, sub: number): number | undefined {
    const last = this.attacks.get(id)?.findLast((s) => s <= sub);
    return last === undefined ? undefined : (sub - last) * SUB_MS;
  }

  /** Whether it attacked since it was last counted. */
  private count(id: number, attacks: number, sub: number): boolean {
    const more = attacks > (this.counts.get(id) ?? 0);
    if (more) this.attacks.set(id, [...(this.attacks.get(id) ?? []), sub]);
    this.counts.set(id, attacks);
    return more;
  }

  private follow(frame: Frame) {
    for (const { sub, rows } of looks(frame)) {
      const now = new Map(rows.map((row) => [row[0], row]));
      for (const [id, [, , , , x, y, , air]] of this.flying) if (!now.has(id)) this.landed.push({ sub, x, y, air: air === 1 });
      this.flying = now;
    }
  }

  update(frames: Frame[]) {
    this.facings.update(frames);
    for (; this.seen < frames.length; this.seen++) {
      const [frame, before] = [frames[this.seen]!, frames[this.seen - 1]];
      for (const [id, hitpoints, , , attacks] of frame.buildings) {
        this.count(id, attacks, frame.sub);
        if (hitpoints <= 0 && !this.ruined.has(id)) this.ruined.set(id, frame.sub);
      }
      for (const unit of frame.units) if (this.count(unit[0], unit[9], frame.sub)) this.blows.push({ sub: frame.sub, unit });
      this.follow(frame);
      for (const [id] of frame.spells) {
        if (!this.cast.has(id)) this.cast.set(id, frame.sub);
      }
      for (const id of frame.traps) if (!this.sprung.has(id)) this.sprung.set(id, frame.sub);
      if (!before) continue;
      const alive = new Set([...frame.units, ...frame.away].filter((u) => u[4] > 0).map((u) => u[0]));
      for (const unit of before.units) {
        if (unit[4] > 0 && !alive.has(unit[0])) {
          this.fallen.push({ sub: frame.sub, unit });
          this.died.set(unit[0], frame.sub);
        }
      }
    }
  }
}
