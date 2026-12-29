import type { Frame } from "./api";

export interface Fallen {
  sub: number;
  unit: Frame["units"][number];
}

/** When things fell and spells landed, read off the frames as they arrive. */
export class History {
  /** building id -> the sub-step it was first seen destroyed */
  readonly ruined = new Map<number, number>();
  readonly fallen: Fallen[] = [];
  /** spell id -> the sub-step it was first seen */
  readonly cast = new Map<number, number>();
  private seen = 0;

  update(frames: Frame[]) {
    for (; this.seen < frames.length; this.seen++) {
      const [frame, before] = [frames[this.seen]!, frames[this.seen - 1]];
      for (const [id, hitpoints] of frame.buildings) {
        if (hitpoints <= 0 && !this.ruined.has(id)) this.ruined.set(id, frame.sub);
      }
      for (const [id] of frame.spells) {
        if (!this.cast.has(id)) this.cast.set(id, frame.sub);
      }
      if (!before) continue;
      const alive = new Set(frame.units.filter((u) => u[4] > 0).map((u) => u[0]));
      for (const unit of before.units) {
        if (unit[4] > 0 && !alive.has(unit[0])) this.fallen.push({ sub: frame.sub, unit });
      }
    }
  }
}
