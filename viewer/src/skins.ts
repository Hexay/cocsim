import type { Tint } from "./batch";
import { BYTES, type Model } from "./model";
import { GROUP } from "./pages";
import { makeProgram } from "./program";

/** Models are drawn back to front, each in a slice of the depths of its own, in front of the ones before it. */
const SLICES = 64;
const BONES_UNIT = GROUP;
const UNIFORMS = ["size", "bones", "row", "stand", "deep", "page", "mul", "add"] as const;

// .75 and .66: height and depth on screen for a camera that shows a tile three quarters as high as wide
const VERTEX = `#version 300 es
layout(location=0) in vec3 point;
layout(location=1) in vec2 where;
layout(location=2) in uvec4 joints;
layout(location=3) in vec4 weights;
uniform vec2 size;
uniform highp sampler2D bones;
uniform int row;
uniform vec4 stand; // x, y, cosine and sine of the turn
uniform vec3 deep; // scale, reach, slice
out vec2 uv;
void main() {
  vec4 rest = vec4(point, 1.);
  vec3 p = vec3(0.);
  for (int k = 0; k < 4; k++) {
    if (weights[k] == 0.) continue;
    int c = 3 * int(joints[k]);
    p += weights[k] * vec3(dot(texelFetch(bones, ivec2(c, row), 0), rest), dot(texelFetch(bones, ivec2(c + 1, row), 0), rest),
      dot(texelFetch(bones, ivec2(c + 2, row), 0), rest));
  }
  p *= deep.x;
  float near = p.z * stand.z - p.x * stand.w;
  vec2 at = stand.xy + vec2(p.x * stand.z + p.z * stand.w, near * .75 - p.y * .66);
  float ahead = clamp((near * .66 + p.y * .75) / (deep.x * deep.y) * .5 + .5, .001, .999);
  gl_Position = vec4(at.x / size.x * 2. - 1., 1. - at.y / size.y * 2., 1. - 2. * (deep.z + ahead) / ${SLICES}., 1.);
  uv = where;
}`;
const FRAGMENT = `#version 300 es
precision mediump float;
uniform sampler2D page;
uniform vec4 mul;
uniform vec4 add;
in highp vec2 uv;
out vec4 color;
void main() {
  vec4 t = texture(page, uv);
  color = vec4((t.rgb * mul.rgb + add.rgb * t.a) * mul.a, t.a * mul.a * add.a);
}`;

/** A model in one of its rows of bones, standing at (x, y) on screen, turned `yaw` radians from facing the viewer towards the right. */
export interface Standing {
  model: Model;
  row: number;
  x: number;
  y: number;
  yaw: number;
  scale: number;
  tint: Tint;
}

interface Copied {
  vertices: WebGLVertexArrayObject;
  bones: WebGLTexture;
}

/** Draws 3D models, which the graphics card poses. */
export class Skins {
  private readonly shader: ReturnType<typeof makeProgram<(typeof UNIFORMS)[number]>>;
  private readonly copies = new Map<Model, Copied>();
  private slice = 0;

  constructor(private readonly gl: WebGL2RenderingContext) {
    this.shader = makeProgram(gl, VERTEX, FRAGMENT, UNIFORMS);
    gl.useProgram(this.shader.program);
    gl.uniform1i(this.shader.at.bones, BONES_UNIT);
    gl.depthFunc(gl.LEQUAL);
  }

  /** `width` and `height` in the units places are given in. */
  begin(width: number, height: number) {
    this.gl.useProgram(this.shader.program);
    this.gl.uniform2f(this.shader.at.size, width, height);
    this.slice = 0;
  }

  /** Over what is drawn already, with the model's page on the texture unit `unit`. The caller binds its own program and vertices again. */
  draw({ model, row, x, y, yaw, scale, tint }: Standing, unit: number) {
    const { gl, shader: { program, at } } = this;
    const { vertices, bones } = this.copies.get(model) ?? this.copy(model);
    if (this.slice === SLICES) {
      gl.clear(gl.DEPTH_BUFFER_BIT);
      this.slice = 0;
    }
    gl.useProgram(program);
    gl.bindVertexArray(vertices);
    gl.activeTexture(gl.TEXTURE0 + BONES_UNIT);
    gl.bindTexture(gl.TEXTURE_2D, bones);
    gl.activeTexture(gl.TEXTURE0);
    gl.uniform1i(at.page, unit);
    gl.uniform1i(at.row, row);
    gl.uniform4f(at.stand, x, y, Math.cos(yaw), Math.sin(yaw));
    gl.uniform3f(at.deep, scale, model.reach, this.slice++);
    gl.uniform4f(at.mul, tint[0]!, tint[1]!, tint[2]!, tint[3]!);
    gl.uniform4f(at.add, tint[4]!, tint[5]!, tint[6]!, tint[7]!);
    gl.enable(gl.DEPTH_TEST);
    gl.enable(gl.CULL_FACE);
    const fill = () => gl.drawElements(gl.TRIANGLES, model.corners.length, gl.UNSIGNED_SHORT, 0);
    if (tint[3]! < 1) {
      // depths first, or a pale model's far side shows through its near side
      gl.colorMask(false, false, false, false);
      fill();
      gl.colorMask(true, true, true, true);
    }
    fill();
    gl.disable(gl.CULL_FACE);
    gl.disable(gl.DEPTH_TEST);
  }

  private copy(model: Model): Copied {
    const gl = this.gl;
    const copied = { vertices: gl.createVertexArray(), bones: gl.createTexture() };
    gl.bindVertexArray(copied.vertices);
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, model.vertices, gl.STATIC_DRAW);
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, model.corners, gl.STATIC_DRAW);
    for (const i of [0, 1, 2, 3]) gl.enableVertexAttribArray(i);
    gl.vertexAttribPointer(0, 3, gl.FLOAT, false, BYTES, 0);
    gl.vertexAttribPointer(1, 2, gl.FLOAT, false, BYTES, 12);
    gl.vertexAttribIPointer(2, 4, gl.UNSIGNED_BYTE, BYTES, 20);
    gl.vertexAttribPointer(3, 4, gl.UNSIGNED_SHORT, true, BYTES, 24);
    const rows = model.bones.length / 4 / model.across;
    gl.activeTexture(gl.TEXTURE0 + BONES_UNIT);
    gl.bindTexture(gl.TEXTURE_2D, copied.bones);
    gl.texStorage2D(gl.TEXTURE_2D, 1, gl.RGBA32F, model.across, rows);
    gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, model.across, rows, gl.RGBA, gl.FLOAT, model.bones);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
    gl.activeTexture(gl.TEXTURE0);
    this.copies.set(model, copied);
    return copied;
  }
}
