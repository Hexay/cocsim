import type { Art } from "./art";
import { Batch } from "./batch";
import { drawPicture } from "./sprite";

const SIZE = 112;
/** Turrets point down and to the right. */
const AIM = 0;

/** Draws art parts as small images. They share one canvas: a browser allows only a few with WebGL. */
export class Pictures {
  private readonly canvas = document.createElement("canvas");
  private readonly batch: Batch;
  private readonly drawn = new Map<string, Promise<string | undefined>>();

  constructor(readonly art: Art) {
    [this.canvas.width, this.canvas.height] = [SIZE, SIZE];
    this.batch = new Batch(this.canvas, art.atlas);
  }

  /** Every icon's image address. */
  async icons(): Promise<Record<string, string>> {
    const parts = await Promise.all(["icons", "gear"].filter((name) => this.art.has(name)).map((name) => this.art.load("icons", name)));
    return Object.fromEntries(parts.flatMap((part) => Object.entries(part.entry).map(([name, id]) => [name, this.draw(part, [id])])));
  }

  /** The image address of a part such as "buildings/Cannon-5" or "traps/Bomb-1", if there is art for it. */
  of(name: string): Promise<string | undefined> {
    const known = this.drawn.get(name) ?? this.make(name);
    this.drawn.set(name, known);
    return known;
  }

  private async make(name: string): Promise<string | undefined> {
    if (!this.art.has(name)) return undefined;
    if (name.startsWith("traps/")) {
      const trap = await this.art.load("trap", name);
      return this.draw(trap, [trap.entry.set]);
    }
    const building = await this.art.load("building", name);
    return this.draw(building, [building.entry.base, building.entry.sprites[0]]);
  }

  private draw(...[art, ids]: [Parameters<typeof drawPicture>[1], Parameters<typeof drawPicture>[2]]): string {
    drawPicture(this.batch, art, ids, SIZE, AIM);
    return this.canvas.toDataURL();
  }
}
