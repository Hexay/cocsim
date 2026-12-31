import { Art } from "./art";
import { Batch } from "./batch";
import type { Index, Part } from "./parts";
import { detail } from "./screen";
import { drawPicture } from "./sprite";

const SIZE = 112;
/** Turrets point down and to the right. */
const AIM = 0;
/** Tables whose icons are in the part "gear"; the others' are in "icons". */
const GEAR = ["pets", "character_items"];

/** Draws art parts as small images. They share one canvas: a browser allows only a few with WebGL. Its art is its own, or each canvas
 * would copy the other's images too. */
export class Pictures {
  private readonly canvas = document.createElement("canvas");
  private readonly batch: Batch;
  private readonly art: Art;
  private readonly drawn = new Map<string, Promise<string | undefined>>();
  private readonly icons = new Map<string, string>();
  /** null while they are on their way */
  private readonly sheets = new Map<string, Part<"icons"> | null>();

  /** `onIcons`: more icons can be drawn. */
  constructor(index: Index, private readonly onIcons: () => void) {
    this.art = new Art(index);
    [this.canvas.width, this.canvas.height] = [SIZE, SIZE];
    this.batch = new Batch(this.canvas, this.art.atlas, detail());
  }

  /** The image address of an icon such as "heroes/Archer Queen", if there is one and its sheet is here. The first call fetches that. */
  icon(name: string): string | undefined {
    const sheet = this.sheet(GEAR.includes(name.split("/")[0]!) ? "gear" : "icons");
    const id = sheet?.entry[name];
    if (!sheet || id === undefined) return undefined;
    const address = this.icons.get(name) ?? this.draw(sheet, [id]);
    this.icons.set(name, address);
    return address;
  }

  private sheet(name: string): Part<"icons"> | null {
    const known = this.sheets.get(name);
    if (known !== undefined || !this.art.has(name)) return known ?? null;
    this.sheets.set(name, null);
    this.art.load("icons", name).then((sheet) => {
      this.sheets.set(name, sheet);
      this.onIcons();
    }).catch((e: unknown) => console.error(`Can't show ${name}:`, e));
    return null;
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
