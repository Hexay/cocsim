import type { Index, Part } from "./parts";
import { Studio } from "./studio";

/** Tables whose icons are in the part "gear"; the others' are in "icons". */
const GEAR = ["pets", "character_items"];
/** How long the studio stays open for the next picture: the icons' sheets alone take tens of megabytes. */
const OPEN_MS = 4000;

/** Draws art parts as small images, each once. They share one canvas: a browser allows only a few with WebGL. */
export class Pictures {
  private readonly names: ReadonlySet<string>;
  private readonly drawn = new Map<string, Promise<string | undefined>>();
  /** null for what there is no icon of */
  private readonly icons = new Map<string, string | null>();
  /** null while they are on their way */
  private readonly sheets = new Map<string, Part<"icons"> | null>();
  private studio: Studio | null = null;
  private timer = 0;
  /** parts on their way */
  private loading = 0;

  /** `onIcons`: more icons can be drawn. Throws in a browser that can't draw the art. */
  constructor(private readonly index: Index, private readonly onIcons: () => void) {
    this.names = new Set(index.parts);
    this.open();
  }

  /** The image address of an icon such as "heroes/Archer Queen", if there is one and its sheet is here. The first call fetches that. */
  icon(name: string): string | undefined {
    const known = this.icons.get(name);
    if (known !== undefined) return known ?? undefined;
    const sheet = this.sheet(GEAR.includes(name.split("/")[0]!) ? "gear" : "icons");
    if (!sheet) return undefined;
    const id = sheet.entry[name];
    const address = id === undefined ? null : this.open().draw(sheet, [id]);
    this.icons.set(name, address);
    return address ?? undefined;
  }

  /** The image address of a part such as "buildings/Cannon-5" or "traps/Bomb-1", if there is art for it. */
  of(name: string): Promise<string | undefined> {
    const known = this.drawn.get(name) ?? this.make(name);
    this.drawn.set(name, known);
    return known;
  }

  private open(): Studio {
    window.clearTimeout(this.timer);
    this.timer = window.setTimeout(() => this.close(), OPEN_MS);
    return (this.studio ??= new Studio(this.index));
  }

  private close() {
    if (this.loading) return void this.open();
    this.studio?.close();
    this.studio = null;
    this.sheets.clear();
  }

  private async load<T>(work: (studio: Studio) => Promise<T>): Promise<T> {
    this.loading++;
    return work(this.open()).finally(() => { this.loading--; });
  }

  private sheet(name: string): Part<"icons"> | null {
    const known = this.sheets.get(name);
    if (known !== undefined || !this.names.has(name)) return known ?? null;
    this.sheets.set(name, null);
    this.load((studio) => studio.art.load("icons", name)).then((sheet) => {
      this.sheets.set(name, sheet);
      this.onIcons();
    }).catch((e: unknown) => console.error(`Can't show ${name}:`, e));
    return null;
  }

  private async make(name: string): Promise<string | undefined> {
    if (!this.names.has(name)) return undefined;
    return this.load(async (studio) => {
      if (name.startsWith("traps/")) {
        const trap = await studio.art.load("trap", name);
        return studio.draw(trap, [trap.entry.set]);
      }
      const building = await studio.art.load("building", name);
      return studio.draw(building, [building.entry.base, building.entry.sprites[0]]);
    });
  }
}
