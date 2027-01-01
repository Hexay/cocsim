import { type Engine, load } from "../../../wasm/cocsim.js";
import type { Order, Started } from "../api";
import { type Hall, type Mind, autopilot } from "./attack.ts";
import { Game, type PlainTap, type Radii } from "./game.ts";

/** Battles that can still be gone on with; previews count too. */
const KEPT = 60;
const LONGEST = 20_000;
const MINDS: Record<string, Mind | null> = { person: null, auto: autopilot };

/** The bodies of the calls in api.ts about a battle; each has some of these. */
interface Ask {
  id: number;
  until: number;
  frames: number;
  decisions: number;
  kind: number;
  x: number;
  y: number;
  sub: number;
  mind: string;
  taps: PlainTap[];
}

async function fetched(name: string) {
  const response = await fetch(`data/${name}`);
  if (!response.ok) throw new Error(`${name} is missing`);
  return response;
}
const json = async (name: string): Promise<unknown> => (await fetched(name)).json();

async function makeEngine(): Promise<Engine> {
  const [wasm, tables] = await Promise.all([
    fetched("cocsim.wasm").then((r) => r.arrayBuffer()), fetched("tables.json").then((r) => r.text()),
  ]);
  return load(wasm, tables);
}

/** What viewer/server.py answers, from the engine in this page. */
export class Answers {
  private readonly games = new Map<number, Game>();
  private readonly halls = new Map<number, Promise<Hall>>();
  private readonly radii = json("radii.json") as Promise<Radii>;
  private readonly engine = makeEngine();
  private number = 0;

  private hall(townHall: number) {
    const found = this.halls.get(townHall) ?? (json(`hall${townHall}.json`) as Promise<Hall>);
    this.halls.set(townHall, found);
    return found;
  }

  private async begin(hall: Hall, mind: Mind | null, taps: PlainTap[] = [], at = 0): Promise<Started> {
    const game = new Game(await this.engine, hall, await this.radii, mind, taps, at);
    game.advance(at);
    const id = ++this.number;
    this.games.set(id, game);
    for (const old of [...this.games.keys()].slice(0, -KEPT)) {
      this.games.get(old)?.free();
      this.games.delete(old);
    }
    return { id, layout: hall.layout, ...game.news(0, 0) };
  }

  private game(id: number): Game {
    const game = this.games.get(id);
    if (!game) throw new Error("That battle is no longer kept. Start a new one.");
    return game;
  }

  async answer(path: string, body: unknown): Promise<unknown> {
    if (path === "menu") return json("menu.json");
    if (path === "start") {
      const order = body as Order;
      return this.begin(await this.hall(order.attacker), MINDS[order.mind] ?? null);
    }
    const ask = body as Ask;
    const game = this.game(ask.id);
    switch (path) {
      case "advance":
        game.advance(ask.until);
        return game.news(ask.frames, ask.decisions);
      case "tap":
        return { refused: game.tap(ask.kind, ask.x, ask.y), taps: game.taps };
      case "fork":
        return this.begin(game.hall, MINDS[ask.mind] ?? null, game.taps.filter((t) => t.sub < ask.sub), ask.sub);
      case "edit":
        // what an attacker would still do is part of the battle
        if (game.mind) game.advance(LONGEST);
        return this.begin(game.hall, null, ask.taps);
      default:
        throw new Error(`The demo has no ${path}`);
    }
  }
}
