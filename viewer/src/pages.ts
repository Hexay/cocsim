import { type Atlas, PAGE } from "./atlas";

/** A page and its smaller versions, down to a quarter of the art's size. */
const LEVELS = 3;
const COPY_MS = 12;
/** Pages that can be drawn from at a time, each on a texture unit of its own. */
export const GROUP = 8;
const WHITE = 8;

/** An atlas's pages on the graphics card, at the art's size or at half of it. */
export class Pages {
  /** images that can be drawn: a page's smaller versions are made once all are copied */
  shown = 0;
  private readonly textures: WebGLTexture[] = [];
  private readonly stale = new Set<number>();
  private copied = 0;
  /** whose pages are on the texture units, -1 after another texture was there */
  private group = -1;
  private readonly shrink: number;
  private readonly from: WebGLFramebuffer;
  private readonly to: WebGLFramebuffer;

  constructor(private readonly gl: WebGL2RenderingContext, private readonly atlas: Atlas) {
    this.shrink = atlas.half ? 2 : 1;
    [this.from, this.to] = [gl.createFramebuffer(), gl.createFramebuffer()];
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false);
    const { page, x, y } = atlas.white;
    const side = WHITE / this.shrink;
    this.open(page);
    gl.texSubImage2D(gl.TEXTURE_2D, 0, x / this.shrink, y / this.shrink, side, side, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array(side * side * 4).fill(255));
  }

  /** Whether images are still to be copied. */
  get pending(): boolean {
    return this.shown < this.atlas.images.length;
  }

  /** Makes the pages of a group the ones that are drawn from. */
  show(group: number) {
    if (this.group === group) return;
    const gl = this.gl;
    for (let i = 0; i < GROUP; i++) {
      gl.activeTexture(gl.TEXTURE0 + i);
      // a unit without a texture makes browsers warn
      gl.bindTexture(gl.TEXTURE_2D, this.textures[group * GROUP + i] ?? this.textures[0]!);
    }
    gl.activeTexture(gl.TEXTURE0);
    this.group = group;
  }

  /** Copies the images that are new: some of them, so that many at once don't stop the picture, or `all`, as when nothing shows yet. */
  copyNew(all: boolean) {
    const { gl, atlas } = this;
    const until = all || !this.shown ? Infinity : performance.now() + COPY_MS;
    while (this.copied < atlas.images.length && performance.now() < until) {
      const bitmap = atlas.take(this.copied);
      if (!bitmap) return;
      const { page, x, y, halved } = atlas.images[this.copied]!;
      this.open(page);
      if (halved || this.shrink === 1) gl.texSubImage2D(gl.TEXTURE_2D, 0, x / this.shrink, y / this.shrink, gl.RGBA, gl.UNSIGNED_BYTE, bitmap);
      else this.copyHalf(page, x, y, bitmap);
      atlas.release(this.copied++);
    }
    if (this.copied < atlas.images.length) return;
    for (const page of this.stale) {
      this.open(page);
      gl.generateMipmap(gl.TEXTURE_2D);
    }
    this.stale.clear();
    this.shown = this.copied;
  }

  /** Makes a page the one that is written to, and creates it at first. */
  private open(page: number) {
    const gl = this.gl;
    while (this.textures.length <= page) {
      gl.bindTexture(gl.TEXTURE_2D, this.textures[this.textures.push(gl.createTexture()) - 1]!);
      gl.texStorage2D(gl.TEXTURE_2D, this.shrink === 1 ? LEVELS : LEVELS - 1, gl.RGBA8, PAGE / this.shrink, PAGE / this.shrink);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    }
    gl.bindTexture(gl.TEXTURE_2D, this.textures[page]!);
    this.group = -1;
    this.stale.add(page);
  }

  /** Every pixel becomes the middle of four, as in a page's first smaller version. */
  private copyHalf(page: number, x: number, y: number, bitmap: ImageBitmap) {
    const gl = this.gl;
    const [width, height] = [bitmap.width + (bitmap.width % 2), bitmap.height + (bitmap.height % 2)];
    const whole = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, whole);
    gl.texStorage2D(gl.TEXTURE_2D, 1, gl.RGBA8, width, height);
    gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, gl.RGBA, gl.UNSIGNED_BYTE, bitmap);
    gl.bindFramebuffer(gl.READ_FRAMEBUFFER, this.from);
    gl.framebufferTexture2D(gl.READ_FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, whole, 0);
    gl.bindFramebuffer(gl.DRAW_FRAMEBUFFER, this.to);
    gl.framebufferTexture2D(gl.DRAW_FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, this.textures[page]!, 0);
    gl.blitFramebuffer(0, 0, width, height, x / 2, y / 2, (x + width) / 2, (y + height) / 2, gl.COLOR_BUFFER_BIT, gl.LINEAR);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.deleteTexture(whole);
  }
}
