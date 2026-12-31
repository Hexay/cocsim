import { type Atlas, type Located, PAGE } from "./atlas";
import { Pages } from "./pages";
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
const FLOATS = 12;
const VERTICES = 65_536;

const VERTEX = `#version 300 es
uniform vec2 size;
layout(location=0) in vec4 place;
layout(location=1) in vec4 multiply;
layout(location=2) in vec4 plus;
out vec2 uv; out vec4 mul; out vec4 add;
void main() {
  gl_Position = vec4(place.x / size.x * 2. - 1., 1. - place.y / size.y * 2., 0., 1.);
  uv = place.zw; mul = multiply; add = plus;
}`;
// the art's colors are already multiplied by its alpha
const FRAGMENT = `#version 300 es
precision mediump float;
uniform sampler2D page;
in vec2 uv; in vec4 mul; in vec4 add;
out vec4 color;
void main() {
  vec4 t = texture(page, uv);
  float gray = dot(t.rgb * mul.rgb, vec3(1. / 3.));
  color = add.a > 2.5 ? vec4(t.rgb * mul.rgb, gray) * mul.a : add.a > 1.5 ? vec4(0., 0., 0., (t.a - dot(t.rgb, vec3(1. / 3.))) * mul.a)
    : vec4((t.rgb * mul.rgb + add.rgb * t.a) * mul.a, t.a * mul.a * add.a);
}`;

interface Box {
  x: number;
  y: number;
  width: number;
  height: number;
}

type Command =
  /** the corners from `first` up to `end` */
  | { type: "strips"; page: number; first: number; end: number }
  | { type: "model"; standing: Standing }
  | { type: "clip"; box: Box | null };

/** Collects what a frame shows, back to front, and hands it to the graphics card in one go. */
export class Batch {
  private readonly gl: WebGL2RenderingContext;
  private readonly pages: Pages;
  private readonly skins: Skins;
  private readonly shader: ReturnType<typeof makeProgram<"size">>;
  private readonly layout: WebGLVertexArrayObject;
  private readonly buffer: WebGLBuffer;
  private readonly vertices = new Float32Array(VERTICES * FLOATS);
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
    this.shader = makeProgram(gl, VERTEX, FRAGMENT, ["size"]);
    this.skins = new Skins(gl);
    this.pages = new Pages(gl, atlas, half);
    [this.layout, this.buffer] = [gl.createVertexArray(), gl.createBuffer()];
    gl.bindVertexArray(this.layout);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.buffer);
    gl.bufferData(gl.ARRAY_BUFFER, this.vertices.byteLength, gl.DYNAMIC_DRAW);
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, this.corners.byteLength, gl.DYNAMIC_DRAW);
    for (const i of [0, 1, 2]) {
      gl.enableVertexAttribArray(i);
      gl.vertexAttribPointer(i, 4, gl.FLOAT, false, FLOATS * 4, i * 16);
    }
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
    const { vertices, corners, vertexCount: first } = this;
    let at = first * FLOATS;
    for (let i = 0; i < points.length; i += 4, at += FLOATS) {
      const px = points[i]!;
      const py = points[i + 1]!;
      vertices[at] = m[0]! * px + m[2]! * py + m[4]!;
      vertices[at + 1] = m[1]! * px + m[3]! * py + m[5]!;
      vertices[at + 2] = points[i + 2]!;
      vertices[at + 3] = points[i + 3]!;
      for (let k = 0; k < 8; k++) vertices[at + 4 + k] = tint[k]!;
    }
    let end = this.cornerCount;
    for (let i = 2; i < count; i++, end += 3) {
      corners[end] = first + i - 2;
      corners[end + 1] = first + i - 1;
      corners[end + 2] = first + i;
    }
    const last = this.commands[this.commands.length - 1];
    if (last?.type === "strips" && last.page === page) last.end = end;
    else this.commands.push({ type: "strips", page, first: this.cornerCount, end });
    this.cornerCount = end;
    this.vertexCount += count;
  }

  /** Draws what was collected. */
  flush() {
    const gl = this.gl;
    this.use();
    if (this.cornerCount) {
      gl.bindBuffer(gl.ARRAY_BUFFER, this.buffer);
      gl.bufferSubData(gl.ARRAY_BUFFER, 0, this.vertices, 0, this.vertexCount * FLOATS);
      gl.bufferSubData(gl.ELEMENT_ARRAY_BUFFER, 0, this.corners, 0, this.cornerCount);
    }
    let before: Command["type"] | undefined;
    for (const command of this.commands) {
      if (command.type === "clip") this.scissor(command.box);
      else if (command.type === "model") {
        this.pages.bind(command.standing.model.page);
        this.skins.draw(command.standing);
      } else {
        if (before === "model") this.use();
        this.pages.bind(command.page);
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
