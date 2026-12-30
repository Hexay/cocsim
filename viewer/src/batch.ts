import { type Atlas, type Located, PAGE } from "./atlas";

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
/** A page and its smaller versions. */
const LEVELS = 3;
const COPY_MS = 12;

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

/** Draws textured triangle strips, as many at a time as share a page. */
export class Batch {
  private readonly gl: WebGL2RenderingContext;
  private readonly pages: WebGLTexture[] = [];
  private readonly stale = new Set<number>();
  private copied = 0;
  /** images that can be drawn: a page's smaller versions are made once all are copied */
  private shown = 0;
  private first: WebGLSync | null = null;
  private readonly size: WebGLUniformLocation | null;
  private readonly vertices = new Float32Array(VERTICES * FLOATS);
  private readonly corners = new Uint16Array(VERTICES * 3);
  private vertexCount = 0;
  private cornerCount = 0;
  private page = -1;
  private height = 1;

  constructor(canvas: HTMLCanvasElement, private readonly atlas: Atlas) {
    const gl = canvas.getContext("webgl2", { alpha: false, preserveDrawingBuffer: true });
    if (!gl) throw new Error("This browser can't draw with WebGL 2.");
    this.gl = gl;
    const program = gl.createProgram();
    for (const [kind, source] of [[gl.VERTEX_SHADER, VERTEX], [gl.FRAGMENT_SHADER, FRAGMENT]] as const) {
      const shader = gl.createShader(kind)!;
      gl.shaderSource(shader, source);
      gl.compileShader(shader);
      gl.attachShader(program, shader);
    }
    gl.linkProgram(program);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(program) ?? "shader");
    gl.useProgram(program);
    this.size = gl.getUniformLocation(program, "size");
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, this.vertices.byteLength, gl.DYNAMIC_DRAW);
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, this.corners.byteLength, gl.DYNAMIC_DRAW);
    for (const i of [0, 1, 2]) {
      gl.enableVertexAttribArray(i);
      gl.vertexAttribPointer(i, 4, gl.FLOAT, false, FLOATS * 4, i * 16);
    }
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false);
    const { page, x, y } = atlas.white;
    this.open(page);
    gl.texSubImage2D(gl.TEXTURE_2D, 0, x, y, 8, 8, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array(8 * 8 * 4).fill(255));
  }

  /** Makes a page the one that is written to, and creates it at first. */
  private open(page: number) {
    const gl = this.gl;
    while (this.pages.length <= page) {
      gl.bindTexture(gl.TEXTURE_2D, this.pages[this.pages.push(gl.createTexture()) - 1]!);
      gl.texStorage2D(gl.TEXTURE_2D, LEVELS, gl.RGBA8, PAGE, PAGE);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    }
    gl.bindTexture(gl.TEXTURE_2D, this.pages[page]!);
    this.stale.add(page);
  }

  /** Copies the images that are new: some of them, so that many at once don't stop the picture, or `all`, as when nothing shows yet. */
  private copyNew(all: boolean) {
    const gl = this.gl;
    const until = all || !this.shown ? Infinity : performance.now() + COPY_MS;
    while (this.copied < this.atlas.images.length && performance.now() < until) {
      const { page, x, y, bitmap } = this.atlas.images[this.copied++]!;
      this.open(page);
      gl.texSubImage2D(gl.TEXTURE_2D, 0, x, y, gl.RGBA, gl.UNSIGNED_BYTE, bitmap);
    }
    if (this.copied < this.atlas.images.length) return;
    for (const page of this.stale) {
      gl.bindTexture(gl.TEXTURE_2D, this.pages[page]!);
      gl.generateMipmap(gl.TEXTURE_2D);
    }
    this.stale.clear();
    this.shown = this.copied;
  }

  /** `width` and `height` in the units strips are given in. `still`: there is no next frame to show what is not copied yet. */
  begin(width: number, height: number, background: readonly [number, number, number], still = false) {
    this.copyNew(still);
    const gl = this.gl;
    this.height = height;
    gl.viewport(0, 0, gl.canvas.width, gl.canvas.height);
    gl.clearColor(...background, 1);
    gl.clear(gl.COLOR_BUFFER_BIT);
    gl.uniform2f(this.size, width, height);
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
  clip(box: { x: number; y: number; width: number; height: number } | null) {
    this.flush();
    const gl = this.gl;
    if (!box) return gl.disable(gl.SCISSOR_TEST);
    const ratio = gl.canvas.height / this.height;
    gl.enable(gl.SCISSOR_TEST);
    gl.scissor(box.x * ratio, (this.height - box.y - box.height) * ratio, box.width * ratio, box.height * ratio);
  }

  strip({ page, order }: Source, points: readonly number[], m: Matrix, tint: Tint) {
    if (order >= this.shown) return;
    const count = points.length / 4;
    if (page !== this.page || this.vertexCount + count > VERTICES) this.flush();
    this.page = page;
    const first = this.vertexCount;
    let at = first * FLOATS;
    for (let i = 0; i < points.length; i += 4) {
      const [x, y] = [points[i]!, points[i + 1]!];
      this.vertices[at++] = m[0]! * x + m[2]! * y + m[4]!;
      this.vertices[at++] = m[1]! * x + m[3]! * y + m[5]!;
      this.vertices[at++] = points[i + 2]!;
      this.vertices[at++] = points[i + 3]!;
      for (let k = 0; k < 8; k++) this.vertices[at++] = tint[k]!;
    }
    for (let i = 2; i < count; i++) {
      this.corners[this.cornerCount++] = first + i - 2;
      this.corners[this.cornerCount++] = first + i - 1;
      this.corners[this.cornerCount++] = first + i;
    }
    this.vertexCount += count;
  }

  /** `places`: x, y, u, v per vertex, already on screen. `corners`: three vertices per triangle, back to front. */
  triangles({ page, order }: Source, places: Float32Array, corners: readonly number[], tint: Tint) {
    if (order >= this.shown) return;
    const count = places.length / 4;
    if (page !== this.page || this.vertexCount + count > VERTICES) this.flush();
    this.page = page;
    const first = this.vertexCount;
    for (let v = 0; v < count; v++) {
      this.vertices.set(places.subarray(4 * v, 4 * v + 4), (first + v) * FLOATS);
      this.vertices.set(tint, (first + v) * FLOATS + 4);
    }
    for (const corner of corners) this.corners[this.cornerCount++] = first + corner;
    this.vertexCount += count;
  }

  flush() {
    if (this.cornerCount) {
      const gl = this.gl;
      gl.bindTexture(gl.TEXTURE_2D, this.pages[this.page]!);
      gl.bufferSubData(gl.ARRAY_BUFFER, 0, this.vertices, 0, this.vertexCount * FLOATS);
      gl.bufferSubData(gl.ELEMENT_ARRAY_BUFFER, 0, this.corners, 0, this.cornerCount);
      gl.drawElements(gl.TRIANGLES, this.cornerCount, gl.UNSIGNED_SHORT, 0);
    }
    this.vertexCount = this.cornerCount = 0;
  }
}
