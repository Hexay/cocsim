import { Atlas, PAGE } from "./atlas";
import { type Entries, File, Index, type Part, entries } from "./parts";
import { readModel } from "./readModel";
import { isSmall } from "./screen";

async function get(url: string): Promise<Response> {
  const reply = await fetch(url);
  if (!reply.ok) throw new Error(`${url}: ${reply.status}`);
  return reply;
}

/** The downloaded art. A part is fetched when it is first asked for, and is undefined until it is there. */
export class Art {
  readonly atlas = new Atlas(isSmall());
  private readonly names: ReadonlySet<string>;
  /** those with an image at half the size too */
  private readonly halves: ReadonlySet<string>;
  private readonly parts = new Map<string, Part<keyof Entries> | undefined>();

  /** how many parts came: whether there is something new to draw */
  loaded = 0;
  /** the names of those on their way */
  private readonly coming = new Set<string>();

  constructor(readonly index: Index) {
    this.names = new Set(index.parts);
    this.halves = new Set(index.halves);
  }

  has(name: string): boolean {
    return this.names.has(name);
  }

  part<K extends keyof Entries>(kind: K, name: string): Part<K> | undefined {
    if (!this.parts.has(name) && this.names.has(name)) {
      this.parts.set(name, undefined);
      this.coming.add(name);
      this.load(kind, name).catch((e: unknown) => console.error(`Can't show ${name}:`, e)).finally(() => this.coming.delete(name));
    }
    return this.parts.get(name) as Part<K> | undefined;
  }

  /** Whether a village can be drawn whole. Fetches what is missing. */
  hasVillage(buildings: readonly { look: string; other: boolean }[]): boolean {
    this.part("backdrop", "scenery");
    this.part("backdrop", "ground");
    for (const { look, other } of buildings) this.building(look, other);
    return !["scenery", "ground", ...buildings.map((b) => this.inMode(`buildings/${b.look}`, b.other))].some((name) => this.coming.has(name));
  }

  /** The name of a unit's part at a level index. */
  look(data: number, level: number): string | undefined {
    const looks = this.index.units[data]?.looks;
    return looks?.[Math.min(level, looks.length - 1)] ?? undefined;
  }

  unit(data: number, level: number): Part<"unit"> | undefined {
    const name = this.look(data, level);
    return name ? this.part("unit", name) : undefined;
  }

  building(look: string, other: boolean): Part<"building"> | undefined {
    return this.part("building", this.inMode(`buildings/${look}`, other));
  }

  trap(name: string, level: number, other: boolean): Part<"trap"> | undefined {
    return this.part("trap", this.inMode(`traps/${name}-${level}`, other));
  }

  /** The name of a part in its other mode, if that looks different. */
  private inMode(plain: string, other: boolean): string {
    return other && this.names.has(`${plain}+`) ? `${plain}+` : plain;
  }

  /** With the art's version, so that the browser keeps the file until there is another. */
  private address(name: string, ending: string): string {
    const { version } = this.index;
    return `/art/parts/${name.split("/").map(encodeURIComponent).join("/")}.${ending}${version && `?v=${version}`}`;
  }

  async load<K extends keyof Entries>(kind: K, name: string): Promise<Part<K>> {
    const halved = this.atlas.half && this.halves.has(name);
    const [json, image] = await Promise.all([get(this.address(name, "json")), get(this.address(name, halved ? "half.png" : "png"))]);
    const file = File.parse(await json.json());
    const entry = entries[kind].parse(file.entry) as Entries[K];
    const [place, model] = await Promise.all([
      image.blob().then((blob) => this.atlas.add(blob, halved ? file.size : undefined)),
      file.model && get(this.address(name, "model")).then((reply) => reply.arrayBuffer()),
    ]);
    const { page, order, x, y } = place;
    for (const points of Object.values(file.shapes).flat()) {
      for (let i = 0; i < points.length; i += 4) {
        points[i + 2] = (points[i + 2]! + x) / PAGE;
        points[i + 3] = (points[i + 3]! + y) / PAGE;
      }
    }
    const part = { ...file, page, order, model: file.model && model && readModel(file.model, model, place), entry };
    this.parts.set(name, part);
    this.loaded++;
    return part;
  }
}

/** The downloaded art, or undefined when it was not downloaded (docs/viewer.md). */
export async function loadArt(): Promise<Art | undefined> {
  const reply = await fetch("/art/index.json");
  return reply.ok ? new Art(Index.parse(await reply.json())) : undefined;
}
