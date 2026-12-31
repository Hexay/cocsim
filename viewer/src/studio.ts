import { Art } from "./art";
import { Batch } from "./batch";
import type { Index, Sprites } from "./parts";
import { isCoarse } from "./screen";
import { drawPicture } from "./sprite";

const SIZE = 112;
/** Turrets point down and to the right. */
const AIM = 0;

/** A small canvas to draw pictures on. Its art is its own, or it and the map's canvas would copy each other's images. */
export class Studio {
  readonly art: Art;
  private readonly canvas = document.createElement("canvas");
  private readonly batch: Batch;

  constructor(index: Index) {
    this.art = new Art(index);
    [this.canvas.width, this.canvas.height] = [SIZE, SIZE];
    this.batch = new Batch(this.canvas, this.art.atlas, isCoarse());
  }

  /** The address of a picture of sprites of one part, on top of each other. */
  draw(art: Sprites, ids: readonly (number | null | undefined)[]): string {
    drawPicture(this.batch, art, ids, SIZE, AIM);
    return this.canvas.toDataURL();
  }

  close() {
    this.batch.release();
  }
}
