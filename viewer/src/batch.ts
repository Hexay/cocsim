import { type Atlas, type Located, PAGE } from "./atlas";
import { GROUP, Pages } from "./pages";
import { makeProgram } from "./program";
import type { Detail } from "./screen";
import { Skins, type Standing } from "./skins";

type Source = Pick<Located, "page" | "order">;

/** a, b, c, d, x, y: (px, py) goes to (a px + c py + x, b px + d py + y) */
export type Matrix = readonly number[];
/** red, green, blue and alpha to multiply by, red, green and blue to add, and 0 to add to what is behind, 1 to cover it, 2 to darken it,
 * 3 to lighten it */
export type Tint = readonly number[];

export const PLAIN: Tint = [1, 1, 1, 1, 0, 0, 0, 1];
/** Of what is invisible: a pale shade of itself. */
export const CLOAKED: Tint = [0.7, 0.8, 1, 0.4, 0.15, 0.2, 0.3, 1];

const SAME: Matrix = [1, 0, 0, 1, 0, 0];
/** Four-byte words per vertex: x, y, u and v, what to multiply by, what to add with the page and how it covers. */
const WORDS = 5;
const VERTICES = 65_536;
/** Colors are multiplied by at most this much. A byte holds 1 exactly, or all art would be a little too bright. */
const BRIGHTEST = 255 / 127;

const VERTEX = `#version 300 es
uniform vec2 size;
layout(location=0) in vec2 place;
layout(location=1) in vec2 where;
layout(location=2) in vec4 multiply;
layout(location=3) in vec4 plus;
out vec2 uv; out vec4 mul; out vec3 add;
flat out int slot; flat out int cover;
void main() {
  gl_Position = vec4(place.x / size.x * 2. - 1., 1. - place.y / size.y * 2., 0., 1.);
  int both = int(plus.a * 255. + .5);
  uv = where; mul = multiply * ${BRIGHTEST}; add = plus.rgb; slot = both >> 2; cover = both & 3;
}`;
// the art's colors are already multiplied by its alpha; mediump is too coarse for places on a page
const FRAGMENT = `#version 300 es
precision mediump float;
uniform sampler2D pages[${GROUP}];
in highp vec2 uv; in vec4 mul; in vec3 add;
flat in int slot; flat in int cover;
out vec4 color;
void main() {
  vec4 t;
  ${Array.from({ length: GROUP }, (_, i) => `if (slot == ${i}) t = texture(pages[${i}], uv);`).join("\n  else ")}
  float gray = dot(t.rgb * mul.rgb, vec3(1. / 3.));
  color = cover == 3 ? vec4(t.rgb * mul.rgb, gray) * mul.a : cover == 2 ? vec4(0., 0., 0., (t.a - dot(t.rgb, vec3(1. / 3.))) * mul.a)
    : vec4((t.rgb * mul.rgb + add * t.a) * mul.a, t.a * mul.a * float(cover));
}`;

const byte = (share: number) => (share <= 0 ? 0 : share >= 1 ? 255 : Math.round(share * 255));
const packed = (r: number, g: number, b: number, a: number) => (r | (g << 8) | (b << 16) | (a << 24)) >>> 0;
const packPlace = (u: number, v: number) => (Math.round(u * 65_535) | (Math.round(v * 65_535) << 16)) >>> 0;
const packMultiply = (t: Tint) => packed(byte(t[0]! / BRIGHTEST), byte(t[1]! / BRIGHTEST), byte(t[2]! / BRIGHTEST), byte(t[3]! / BRIGHTEST));
const packAdd = (t: Tint, page: number) => packed(byte(t[4]!), byte(t[5]!), byte(t[6]!), ((page % GROUP) << 2) | t[7]!);

/** A whole sprite as the graphics card takes it, but for where it goes. */
export interface Stamp {
  /** x and y of each vertex */
  places: Float32Array;
  /** the other words of each vertex */
  rest: Uint32Array;
  corners: Uint16Array;
}

/** Puts the pieces `visit` calls its argument with into one stamp. */
export function packStrips({ page }: Pick<Source, "page">, visit: (strip: (points: readonly number[], m: Matrix, tint: Tint) => void) => void): Stamp {
  const [places, rest, corners]: [number[], number[], number[]] = [[], [], []];
  visit((points, m, tint) => {
    const [first, multiply, add] = [places.length / 2, packMultiply(tint), packAdd(tint, page)];
    for (let i = 0; i < points.length; i += 4) {
      places.push(m[0]! * points[i]! + m[2]! * points[i + 1]! + m[4]!, m[1]! * points[i]! + m[3]! * points[i + 1]! + m[5]!);
      rest.push(packPlace(points[i + 2]!, points[i + 3]!), multiply, add);
    }
    for (let i = 2; i < points.length / 4; i++) corners.push(first + i - 2, first + i - 1, first + i);
  });
  return { places: Float32Array.from(places), rest: Uint32Array.from(rest), corners: Uint16Array.from(corners) };
}

interface Box {
  x: number;
  y: number;
  width: number;
  height: number;
}

type Command =
  /** the corners from `first` up to `end` */
  | { type: "strips"; group: number; first: number; end: number }
  | { type: "model"; standing: Standing }
  | { type: "clip"; box: Box | null };

/** Collects what a frame shows, back to front, and hands it to the graphics card in one go. */
export class Batch {
  private readonly gl: WebGL2RenderingContext;
  private readonly pages: Pages;
  private readonly skins: Skins;
  private readonly shader: ReturnType<typeof makeProgram<"size" | "pages">>;
  private readonly layout: WebGLVertexArrayObject;
  private readonly buffer: WebGLBuffer;
  private readonly words = new Uint32Array(VERTICES * WORDS);
  /** the same memory */
  private readonly floats = new Float32Array(this.words.buffer);
  private readonly corners = new Uint16Array(VERTICES * 3);
  private vertexCount = 0;
  private cornerCount = 0;
  private commands: Command[] = [];
  private first: WebGLSync | null = null;
  private height = 1;

  constructor(canvas: HTMLCanvasElement, private readonly atlas: Atlas, { half, smooth }: Detail) {
    const gl = canvas.getContext("webgl2", { alpha: false, antialias: smooth, preserveDrawingBuffer: true });
    if (!gl) throw new Error("This browser can't draw with WebGL 2.");
    this.gl = gl;
    this.shader = makeProgram(gl, VERTEX, FRAGMENT, ["size", "pages"]);
    gl.useProgram(this.shader.program);
    gl.uniform1iv(this.shader.at.pages, Array.from({ length: GROUP }, (_, i) => i));
    this.skins = new Skins(gl);
    this.pages = new Pages(gl, atlas, half);
    [this.layout, this.buffer] = [gl.createVertexArray(), gl.createBuffer()];
    gl.bindVertexArray(this.layout);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.buffer);
    gl.bufferData(gl.ARRAY_BUFFER, this.words.byteLength, gl.DYNAMIC_DRAW);
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, this.corners.byteLength, gl.DYNAMIC_DRAW);
    for (const i of [0, 1, 2, 3]) gl.enableVertexAttribArray(i);
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, WORDS * 4, 0);
    gl.vertexAttribPointer(1, 2, gl.UNSIGNED_SHORT, true, WORDS * 4, 8);
    gl.vertexAttribPointer(2, 4, gl.UNSIGNED_BYTE, true, WORDS * 4, 12);
    gl.vertexAttribPointer(3, 4, gl.UNSIGNED_BYTE, true, WORDS * 4, 16);
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
  }

  /** Whether images are still to be copied, so that the next frame can show more. */
  get pending(): boolean {
    return this.pages.pending;
  }

  /** Gives the graphics card's memory back at once. Nothing can be drawn after it. */
  release() {
    this.gl.getExtension("WEBGL_lose_context")?.loseContext();
  }

  /** `width` and `height` in the units strips are given in. `still`: there is no next frame to show what is not copied yet. */
  begin(width: number, height: number, background: readonly [number, number, number], still = false) {
    this.pages.copyNew(still);
    const gl = this.gl;
    this.height = height;
    gl.viewport(0, 0, gl.canvas.width, gl.canvas.height);
    gl.clearColor(...background, 1);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    this.skins.begin(width, height);
    gl.useProgram(this.shader.program);
    gl.uniform2f(this.shader.at.size, width, height);
  }

  /** Whether what was drawn before this was first asked is on screen: copying a village's images takes the graphics card a while. */
  appeared(): boolean {
    const gl = this.gl;
    this.first ??= gl.fenceSync(gl.SYNC_GPU_COMMANDS_COMPLETE, 0);
    return !this.first || gl.getSyncParameter(this.first, gl.SYNC_STATUS) === gl.SIGNALED;
  }

  /** A plain four-sided patch: corners on screen, the last two as in a strip. */
  fill(corners: readonly (readonly [number, number])[], tint: Tint) {
    const { x, y } = this.atlas.white;
    const at = [(x + 4) / PAGE, (y + 4) / PAGE];
    this.strip(this.atlas.white, corners.flatMap(([px, py]) => [px, py, ...at]), SAME, tint);
  }

  /** Draws only inside this part of the window from here on, or everywhere. */
  clip(box: Box | null) {
    this.commands.push({ type: "clip", box });
  }

  model(standing: Standing) {
    if (standing.model.order < this.pages.shown) this.commands.push({ type: "model", standing });
  }

  strip({ page, order }: Source, points: readonly number[], m: Matrix, tint: Tint) {
    if (order >= this.pages.shown) return;
    const count = points.length / 4;
    if (this.vertexCount + count > VERTICES) this.flush();
    const { words, floats, corners, vertexCount: first } = this;
    const [multiply, add] = [packMultiply(tint), packAdd(tint, page)];
    for (let i = 0, at = first * WORDS; i < points.length; i += 4, at += WORDS) {
      const px = points[i]!, py = points[i + 1]!;
      floats[at] = m[0]! * px + m[2]! * py + m[4]!;
      floats[at + 1] = m[1]! * px + m[3]! * py + m[5]!;
      words[at + 2] = packPlace(points[i + 2]!, points[i + 3]!);
      words[at + 3] = multiply;
      words[at + 4] = add;
    }
    let end = this.cornerCount;
    for (let i = 2; i < count; i++, end += 3) {
      corners[end] = first + i - 2;
      corners[end + 1] = first + i - 1;
      corners[end + 2] = first + i;
    }
    this.collected(page, count, end);
  }

  stamp({ page, order }: Source, { places, rest, corners }: Stamp, m: Matrix) {
    if (order >= this.pages.shown) return;
    const count = places.length / 2;
    if (this.vertexCount + count > VERTICES) this.flush();
    const { words, floats, vertexCount: first } = this;
    const a = m[0]!, b = m[1]!, c = m[2]!, d = m[3]!, x = m[4]!, y = m[5]!;
    for (let v = 0, at = first * WORDS; v < count; v++, at += WORDS) {
      const px = places[2 * v]!, py = places[2 * v + 1]!;
      floats[at] = a * px + c * py + x;
      floats[at + 1] = b * px + d * py + y;
      words[at + 2] = rest[3 * v]!;
      words[at + 3] = rest[3 * v + 1]!;
      words[at + 4] = rest[3 * v + 2]!;
    }
    for (let i = 0; i < corners.length; i++) this.corners[this.cornerCount + i] = first + corners[i]!;
    this.collected(page, count, this.cornerCount + corners.length);
  }

  /** Adds `count` vertices and the corners up to `end` to what is drawn next. */
  private collected(page: number, count: number, end: number) {
    const group = Math.floor(page / GROUP);
    const last = this.commands[this.commands.length - 1];
    if (last?.type === "strips" && last.group === group) last.end = end;
    else this.commands.push({ type: "strips", group, first: this.cornerCount, end });
    this.cornerCount = end;
    this.vertexCount += count;
  }

  /** Draws what was collected. */
  flush() {
    const gl = this.gl;
    this.use();
    if (this.cornerCount) {
      gl.bindBuffer(gl.ARRAY_BUFFER, this.buffer);
      gl.bufferSubData(gl.ARRAY_BUFFER, 0, this.words, 0, this.vertexCount * WORDS);
      gl.bufferSubData(gl.ELEMENT_ARRAY_BUFFER, 0, this.corners, 0, this.cornerCount);
    }
    let before: Command["type"] | undefined;
    for (const command of this.commands) {
      if (command.type === "clip") this.scissor(command.box);
      else if (command.type === "model") {
        const { page } = command.standing.model;
        this.pages.show(Math.floor(page / GROUP));
        this.skins.draw(command.standing, page % GROUP);
      } else {
        if (before === "model") this.use();
        this.pages.show(command.group);
        gl.drawElements(gl.TRIANGLES, command.end - command.first, gl.UNSIGNED_SHORT, command.first * 2);
      }
      if (command.type !== "clip") before = command.type;
    }
    this.commands = [];
    this.vertexCount = this.cornerCount = 0;
  }

  private use() {
    this.gl.useProgram(this.shader.program);
    this.gl.bindVertexArray(this.layout);
  }

  private scissor(box: Box | null) {
    const gl = this.gl;
    if (!box) return gl.disable(gl.SCISSOR_TEST);
    const ratio = gl.canvas.height / this.height;
    gl.enable(gl.SCISSOR_TEST);
    gl.scissor(box.x * ratio, (this.height - box.y - box.height) * ratio, box.width * ratio, box.height * ratio);
  }
}
