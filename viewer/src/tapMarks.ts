import type { Kind, Tap } from "./api";
import { OURS } from "./drawField";
import { TILE } from "./playback";
import { type Camera, toScreen } from "./projection";

const NEAR = 1.3;
const COLOURS: Partial<Record<Kind["method"], string>> = { spell: "#a63bd6", hero: "#e08a00" };
const REFUSED = "#d22";

/** The tap whose mark is nearest to a spot of the map in tiles, if one is close. */
export function tapAt(taps: readonly Tap[], x: number, y: number): number | undefined {
  let [best, nearest]: [number | undefined, number] = [undefined, NEAR];
  taps.forEach(({ where }, i) => {
    const away = where ? Math.hypot(where[0] / TILE - x, where[1] / TILE - y) : Infinity;
    if (away < nearest) [best, nearest] = [i, away];
  });
  return best;
}

/** A dot for each tap; the ones still to come are fainter. */
export function drawTaps(g: CanvasRenderingContext2D, c: Camera, taps: readonly Tap[], kinds: readonly Kind[], chosen: number | null, sub: number) {
  taps.forEach((tap, i) => {
    if (!tap.where) return;
    const [x, y] = toScreen(c, tap.where[0] / TILE, tap.where[1] / TILE);
    g.globalAlpha = i === chosen || tap.sub <= sub ? 1 : 0.55;
    g.fillStyle = tap.refused ? REFUSED : COLOURS[kinds[tap.kind]?.method ?? "deploy"] ?? OURS;
    g.strokeStyle = "#fff";
    g.lineWidth = i === chosen ? 4 : 1.5;
    g.beginPath();
    g.arc(x, y, i === chosen ? 10 : 6, 0, 2 * Math.PI);
    g.fill();
    g.stroke();
  });
  g.globalAlpha = 1;
}
