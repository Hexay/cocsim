import { Atlas, PAGE } from "./atlas";
import { type Entries, File, Index, type Part, entries } from "./parts";

const address = (name: string) => `/art/parts/${name.split("/").map(encodeURIComponent).join("/")}`;

async function get(url: string): Promise<Response> {
  const reply = await fetch(url);
  if (!reply.ok) throw new Error(`${url}: ${reply.status}`);
  return reply;
}

/** The downloaded art. A part is fetched when it is first asked for, and is undefined until it is there. */
export class Art {
  readonly atlas = new Atlas();
  private readonly names: ReadonlySet<string>;
  private readonly parts = new Map<string, Part<keyof Entries> | undefined>();

  /** the names of those on their way */
  private readonly coming = new Set<string>();

  constructor(readonly index: Index) {
    this.names = new Set(index.parts);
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
    return !["scenery", "ground", ...buildings.map((b) => this.buildingName(b.look, b.other))].some((name) => this.coming.has(name));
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
    return this.part("building", this.buildingName(look, other));
  }

  private buildingName(look: string, other: boolean): string {
    const plain = `buildings/${look}`;
    return other && this.names.has(`${plain}+`) ? `${plain}+` : plain;
  }

  async load<K extends keyof Entries>(kind: K, name: string): Promise<Part<K>> {
    const [json, image] = await Promise.all([get(`${address(name)}.json`), get(`${address(name)}.png`)]);
    const file = File.parse(await json.json());
    const entry = entries[kind].parse(file.entry) as Entries[K];
    const bitmap = await createImageBitmap(await image.blob(), { premultiplyAlpha: "none", colorSpaceConversion: "none" });
    const { page, order, x, y } = this.atlas.add(bitmap);
    for (const points of Object.values(file.shapes).flat()) {
      for (let i = 0; i < points.length; i += 4) {
        points[i + 2] = (points[i + 2]! + x) / PAGE;
        points[i + 3] = (points[i + 3]! + y) / PAGE;
      }
    }
    const model = file.model && { ...file.model, page, order, uvs: file.model.uvs.map((n, i) => (n + (i % 2 ? y : x)) / PAGE) };
    const part = { ...file, page, order, model, entry };
    this.parts.set(name, part);
    return part;
  }
}

/** The downloaded art, or undefined when it was not downloaded (docs/viewer.md). */
export async function loadArt(): Promise<Art | undefined> {
  const reply = await fetch("/art/index.json");
  return reply.ok ? new Art(Index.parse(await reply.json())) : undefined;
}
