import type { Index } from "./parts";
import { Studio } from "./studio";

/** How long the studio stays open for the next picture: its canvas takes tens of megabytes. */
const OPEN_MS = 4000;
/** Icons that come within this time are shown together. */
const TOGETHER_MS = 30;

/** Draws art parts as small images, each once. They share one canvas: a browser allows only a few with WebGL. */
export class Pictures {
  private readonly names: ReadonlySet<string>;
  private readonly drawn = new Map<string, Promise<string | undefined>>();
  /** undefined while they are on their way, and for good without art for them */
  private readonly icons = new Map<string, string | undefined>();
  private studio: Studio | null = null;
  private timer = 0;
  private telling = 0;
  /** parts on their way */
  private loading = 0;

  /** `onIcons`: there are more icons. Throws in a browser that can't draw the art. */
  constructor(private readonly index: Index, private readonly onIcons: () => void) {
    this.names = new Set(index.parts);
    this.open();
  }

  /** The image address of an icon such as "heroes/Archer Queen", if it is here. The first call fetches it. */
  icon(name: string): string | undefined {
    if (!this.icons.has(name)) {
      this.icons.set(name, undefined);
      this.of(`icons/${name}`).then((address) => {
        if (!address) return;
        this.icons.set(name, address);
        this.telling ||= window.setTimeout(() => {
          this.telling = 0;
          this.onIcons();
        }, TOGETHER_MS);
      }).catch((e: unknown) => console.error(`Can't show ${name}:`, e));
    }
    return this.icons.get(name);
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
  }

  private async make(name: string): Promise<string | undefined> {
    if (!this.names.has(name)) return undefined;
    this.loading++;
    return this.draw(this.open(), name).finally(() => { this.loading--; });
  }

  private async draw(studio: Studio, name: string): Promise<string> {
    if (name.startsWith("icons/")) {
      const icon = await studio.art.load("icon", name);
      return studio.draw(icon, [icon.entry.sprite]);
    }
    if (name.startsWith("traps/")) {
      const trap = await studio.art.load("trap", name);
      return studio.draw(trap, [trap.entry.set]);
    }
    const building = await studio.art.load("building", name);
    return studio.draw(building, [building.entry.base, building.entry.sprites[0]]);
  }
}
