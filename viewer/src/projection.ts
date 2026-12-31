export const MAP = 50;

/** The game draws a tile three quarters as high as it is wide. */
const FLAT = 0.75;

export type View = "isometric" | "top";

export interface Camera {
  view: View;
  width: number;
  height: number;
  zoom: number;
  panX: number;
  panY: number;
}

export const makeCamera = (width: number, height: number, view: View): Camera => ({
  view, width, height, zoom: 1, panX: 0, panY: 0,
});

/** Pixels per tile along x. */
export function scaleOf(c: Camera): number {
  const fit = c.view === "top" ? Math.min(c.width, c.height) / MAP : Math.min(c.width / (2 * MAP), c.height / (2 * MAP * FLAT + 3));
  return fit * 0.96 * c.zoom;
}

/** The clean part of the scenery, in tiles across from the middle of the map: beyond it the art has loose edges. */
export const SCENE = { left: -65, right: 62, top: -40, bottom: 48 };
/** Zooming out ends where the scenery fills the window, or in a long one where this much of the map is in it. */
const [WIDE, HIGH] = [88, 56];

const clamp = (value: number, low: number, high: number) => (low > high ? (low + high) / 2 : Math.min(Math.max(value, low), high));

/** The zoom at which the window ends where the scenery does. */
export function leastZoom(c: Camera): number {
  const { left, right, top, bottom } = SCENE;
  const fills = Math.max(c.width / (right - left), c.height / (bottom - top));
  const least = Math.min(fills, c.width / WIDE, c.height / HIGH);
  return least / scaleOf({ ...c, zoom: 1 });
}

/** Moves the camera so that it doesn't show what is beyond the scenery. */
export function keepInScene(c: Camera) {
  const { left, right, top, bottom } = SCENE;
  c.zoom = Math.max(c.zoom, leastZoom(c));
  const s = scaleOf(c);
  c.panX = clamp(c.panX, c.width / 2 - right * s, -left * s - c.width / 2);
  c.panY = clamp(c.panY, c.height / 2 - bottom * s, -top * s - c.height / 2);
}

/** Zooms so that what is at pixel (x, y) stays there. */
export function zoomAt(c: Camera, zoom: number, x: number, y: number) {
  const [dx, dy] = [x - c.width / 2, y - c.height / 2];
  c.panX = dx - ((dx - c.panX) * zoom) / c.zoom;
  c.panY = dy - ((dy - c.panY) * zoom) / c.zoom;
  c.zoom = zoom;
}

export interface Pixel {
  x: number;
  y: number;
}

/** Moves the map with two fingers: what was between them stays between them. */
export function pinch(c: Camera, from: readonly [Pixel, Pixel], to: readonly [Pixel, Pixel], [least, most]: readonly [number, number]) {
  const apart = ([a, b]: readonly [Pixel, Pixel]) => Math.max(Math.hypot(a.x - b.x, a.y - b.y), 1);
  const middle = ([a, b]: readonly [Pixel, Pixel]) => [(a.x + b.x) / 2, (a.y + b.y) / 2] as const;
  const [[x, y], [nextX, nextY]] = [middle(from), middle(to)];
  zoomAt(c, Math.min(Math.max((c.zoom * apart(to)) / apart(from), least), most), x, y);
  c.panX += nextX - x;
  c.panY += nextY - y;
}

/** Tiles to pixels; `up` raises the point. */
export function toScreen(c: Camera, x: number, y: number, up = 0): [number, number] {
  const s = scaleOf(c);
  const dx = x - MAP / 2, dy = y - MAP / 2;
  const centreX = c.width / 2 + c.panX, centreY = c.height / 2 + c.panY;
  if (c.view === "top") return [centreX + dx * s, centreY + dy * s];
  return [centreX + (dx - dy) * s, centreY + (dx + dy) * s * FLAT - up * s];
}

export function toMap(c: Camera, px: number, py: number): [number, number] {
  const s = scaleOf(c);
  const [u, v] = [(px - c.width / 2 - c.panX) / s, (py - c.height / 2 - c.panY) / s];
  if (c.view === "top") return [u + MAP / 2, v + MAP / 2];
  return [(v / FLAT + u) / 2 + MAP / 2, (v / FLAT - u) / 2 + MAP / 2];
}
