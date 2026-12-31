import type { Building, Layout } from "./api";
import type { Art } from "./art";
import { hasBars } from "./healthBars";
import { type Moment, TILE } from "./playback";
import { type Camera, MAP, scaleOf, toScreen } from "./projection";

type Box = { x: number; y: number; w: number; h: number; up: number };
type Shades = { top: string; left: string; right: string };

const GRASS = ["#7da453", "#769c4d"];
const SHADES: Record<Building["class"], Shades> = {
  Wall: { top: "#c9c4b4", left: "#8f8a7c", right: "#aaa595" },
  "Town Hall": { top: "#f0b429", left: "#a86c12", right: "#cf8d1c" },
  Defense: { top: "#d8573c", left: "#8c2f1d", right: "#b04329" },
  Resource: { top: "#e7d9a8", left: "#a5935a", right: "#c6b57c" },
  Army: { top: "#8d9bb0", left: "#555f70", right: "#707d92" },
  Other: { top: "#b9a68c", left: "#786753", right: "#97846c" },
};
const HEIGHT: Record<Building["class"], number> = { Wall: 0.7, "Town Hall": 2.4, Defense: 1.6, Resource: 1.1, Army: 0.5, Other: 0.9 };
const SHORT: Record<string, string> = {
  "Air Defense": "AD", "Archer Tower": "AT", "Wizard Tower": "WT", "Hidden Tesla": "Tesla", "X-Bow": "XB", "Air Sweeper": "Sweep",
  "Clan Castle": "CC", "Town Hall": "TH", Mortar: "Mo", Cannon: "Ca", "Bomb Tower": "BT",
};
const RUBBLE = "#5d6b3c";
export const OURS = "#1f6feb";
const THEIRS = "#7a1f8f";
const HERO = 28;
export const RAGE = "#a63bd6";

function polygon(g: CanvasRenderingContext2D, points: [number, number][], fill: string) {
  g.fillStyle = fill;
  g.beginPath();
  points.forEach(([x, y]) => g.lineTo(x, y));
  g.closePath();
  g.fill();
}

function drawBox(g: CanvasRenderingContext2D, c: Camera, { x, y, w, h, up }: Box, shades: Shades) {
  const at = (px: number, py: number, lift: number) => toScreen(c, px, py, lift);
  if (c.view === "isometric") {
    polygon(g, [at(x, y + h, up), at(x + w, y + h, up), at(x + w, y + h, 0), at(x, y + h, 0)], shades.left);
    polygon(g, [at(x + w, y, up), at(x + w, y + h, up), at(x + w, y + h, 0), at(x + w, y, 0)], shades.right);
  }
  polygon(g, [at(x, y, up), at(x + w, y, up), at(x + w, y + h, up), at(x, y + h, up)], shades.top);
}

export function circle(g: CanvasRenderingContext2D, c: Camera, x: number, y: number, r: number) {
  const [px, py] = toScreen(c, x, y);
  const s = scaleOf(c) * r;
  g.beginPath();
  if (c.view === "top") g.arc(px, py, s, 0, 2 * Math.PI);
  else g.ellipse(px, py, s * Math.SQRT2, s * Math.SQRT2 * 0.75, 0, 0, 2 * Math.PI);
}

/** The part of a circle that something covers which points `aim` degrees from +x towards +y. */
export function sector(g: CanvasRenderingContext2D, c: Camera, x: number, y: number, r: number, aim: number, wide: number) {
  g.beginPath();
  g.moveTo(...toScreen(c, x, y));
  for (let i = 0; i <= 24; i++) {
    const turn = ((aim + wide * (i / 24 - 0.5)) * Math.PI) / 180;
    g.lineTo(...toScreen(c, x + r * Math.cos(turn), y + r * Math.sin(turn)));
  }
  g.closePath();
}

/** A see-through patch on the ground, in tiles. */
export function drawPatch(g: CanvasRenderingContext2D, c: Camera, x: number, y: number, w: number, h: number, fill: string) {
  polygon(g, [toScreen(c, x, y), toScreen(c, x + w, y), toScreen(c, x + w, y + h), toScreen(c, x, y + h)], fill);
}

function healthBar(g: CanvasRenderingContext2D, x: number, y: number, width: number, share: number, colour: string) {
  g.fillStyle = "#0008";
  g.fillRect(x - width / 2, y, width, 4);
  g.fillStyle = colour;
  g.fillRect(x - width / 2, y, width * Math.max(share, 0), 4);
}

export function drawGround(g: CanvasRenderingContext2D, c: Camera) {
  g.fillStyle = "#1d2126";
  g.fillRect(0, 0, c.width, c.height);
  for (let x = 0; x < MAP; x += 2) {
    for (let y = 0; y < MAP; y += 2) {
      drawBox(g, c, { x, y, w: 2, h: 2, up: 0 }, { top: GRASS[((x + y) / 2) % 2]!, left: "", right: "" });
    }
  }
}

function drawBuildings(g: CanvasRenderingContext2D, c: Camera, sorted: Building[], moment: Moment, all: boolean, art?: Art) {
  const health = new Map(moment.frame.buildings.map((b) => [b[0], b]));
  const hidden = new Set(moment.frame.hidden);
  const s = scaleOf(c);
  for (const b of sorted) {
    const [, hp = 0, full = 1] = health.get(b.id) ?? [];
    if (hidden.has(b.id) && !all) continue;
    if (art && hp <= 0) continue;
    const inset = b.class === "Wall" ? 0.08 : 0.2;
    const box = { x: b.x + inset, y: b.y + inset, w: b.w - 2 * inset, h: b.h - 2 * inset, up: HEIGHT[b.class] };
    if (hp <= 0) {
      if (b.class !== "Wall") drawBox(g, c, { ...box, up: 0 }, { top: RUBBLE, left: RUBBLE, right: RUBBLE });
      continue;
    }
    g.globalAlpha = hidden.has(b.id) ? 0.5 : 1;
    if (!art) drawBox(g, c, box, SHADES[b.class]);
    g.globalAlpha = 1;
    const [px, py] = toScreen(c, b.x + b.w / 2, b.y + b.h / 2, box.up);
    const label = SHORT[b.name];
    if (label && s > 7 && !art) {
      g.fillStyle = b.class === "Town Hall" ? "#3b2500" : "#fff";
      g.fillText(label, px, py);
    }
    if (hp < full && b.class !== "Wall" && !(art && hasBars(art))) healthBar(g, px, py - s, s * 2.2, hp / full, "#ffd84d");
  }
}

function drawUnits(g: CanvasRenderingContext2D, c: Camera, moment: Moment, fliers: ReadonlySet<number>, art?: Art) {
  const s = scaleOf(c);
  for (const [, data, ux, uy, hp, full, team, level] of [...moment.units].sort((a, b) => a[2] + a[3] - b[2] - b[3])) {
    if (hp <= 0) continue;
    const hero = Math.floor(data / 1_000_000) === HERO;
    const flies = fliers.has(data);
    const size = Math.max(s * (flies ? 0.8 : hero ? 0.7 : 0.45), 3);
    if (art?.look(data, level)) {
      const [bx, by] = toScreen(c, ux / TILE, uy / TILE, flies ? 5.2 : hero ? 3.8 : 2.7);
      if (hp < full && !hasBars(art)) healthBar(g, bx, by, s * 1.8, hp / full, team === 0 ? "#6ee36e" : "#ff8a7a");
      continue;
    }
    const [gx, gy] = toScreen(c, ux / TILE, uy / TILE);
    const [px, py] = toScreen(c, ux / TILE, uy / TILE, (flies ? 2.2 : 0) + 0.4);
    g.fillStyle = "#0004";
    g.beginPath();
    g.ellipse(gx, gy, size, size / 2, 0, 0, 2 * Math.PI);
    g.fill();
    g.fillStyle = team === 0 ? OURS : THEIRS;
    g.strokeStyle = "#fff";
    g.lineWidth = hero ? 2.5 : 1.5;
    g.beginPath();
    if (flies) {
      g.moveTo(px - size * 1.3, py - size * 0.5);
      g.quadraticCurveTo(px, py + size * 0.2, px + size * 1.3, py - size * 0.5);
      g.quadraticCurveTo(px + size * 0.5, py + size * 0.9, px, py + size);
      g.quadraticCurveTo(px - size * 0.5, py + size * 0.9, px - size * 1.3, py - size * 0.5);
    } else {
      g.arc(px, py, size, 0, 2 * Math.PI);
    }
    g.fill();
    g.stroke();
    healthBar(g, px, py - size - 7, Math.max(size * 2, 12), hp / full, team === 0 ? "#6ee36e" : "#ff8a7a");
  }
}

function drawThoughts(g: CanvasRenderingContext2D, c: Camera, moment: Moment, kind: number) {
  const places = moment.decision?.places[kind] ?? [];
  const most = places[0]?.[2] ?? 1;
  for (const [x, y, p] of places) {
    circle(g, c, x / TILE, y / TILE, 0.3 + 0.9 * Math.sqrt(p / most));
    g.fillStyle = `rgba(255, 246, 120, ${0.15 + 0.75 * (p / most)})`;
    g.fill();
  }
}

export interface Shown {
  layout: Layout;
  moment: Moment;
  /** the kind whose places the policy weighs, if any */
  thought: number | undefined;
  hiddenThings: boolean;
  ranges: boolean;
  /** ids of everything that flies */
  flying: ReadonlySet<number>;
  /** with it, only what goes over the art is drawn here */
  art?: Art;
}

/** Whether anything is drawn over the game's art. */
export const hasNotes = ({ moment, art, ranges, thought }: Shown): boolean =>
  !art || ranges || thought !== undefined || !hasBars(art) || moment.units.some((u) => !art.look(u[1], u[7]));

/** Everything over the ground. Buildings are drawn back to front. */
export function drawBattle(g: CanvasRenderingContext2D, c: Camera, shown: Shown) {
  const { layout, moment, art } = shown;
  const s = scaleOf(c);
  g.font = `600 ${Math.max(s * 0.9, 9)}px system-ui, sans-serif`;
  g.textAlign = "center";
  g.textBaseline = "middle";
  if (shown.hiddenThings && !art) {
    g.fillStyle = "#4a2c12aa";
    for (const t of layout.traps) {
      circle(g, c, t.x + t.w / 2, t.y + t.w / 2, t.w * 0.4);
      g.fill();
    }
  }
  const sorted = [...layout.buildings].sort((a, b) => a.x + a.y + (a.w + a.h) / 2 - (b.x + b.y + (b.w + b.h) / 2));
  drawBuildings(g, c, sorted, moment, shown.hiddenThings, art);
  if (shown.ranges) {
    const standing = new Set(moment.frame.buildings.filter((b) => b[1] > 0).map((b) => b[0]));
    const hidden = new Set(shown.hiddenThings ? [] : moment.frame.hidden);
    for (const b of layout.buildings.filter((d) => d.air && standing.has(d.id) && !hidden.has(d.id))) {
      circle(g, c, b.x + b.w / 2, b.y + b.h / 2, b.range);
      g.strokeStyle = "#ffffff70";
      g.lineWidth = 1;
      g.stroke();
    }
  }
  for (const [, data, x, y] of art ? [] : moment.frame.spells) {
    circle(g, c, x / TILE, y / TILE, 4);
    g.fillStyle = data === 26_000_002 ? `${RAGE}55` : "#bfe6ff55";
    g.fill();
  }
  if (shown.thought !== undefined) drawThoughts(g, c, moment, shown.thought);
  drawUnits(g, c, moment, shown.flying, art);
  if (art) return;
  g.fillStyle = "#fff3b0";
  for (const { x, y } of moment.shots) {
    const [px, py] = toScreen(c, x / TILE, y / TILE, 1.5);
    g.fillRect(px - 2, py - 2, 4, 4);
  }
}
