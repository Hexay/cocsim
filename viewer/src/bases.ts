import type { Menu, Named, VillageRef } from "./api";

export interface Picked {
  townHall: number;
  ref: VillageRef;
}
export interface BaseOption {
  key: string;
  name: string;
  group: "Yours" | "New" | "Imported";
  ref: VillageRef;
}

export const keyOfRef = (ref: VillageRef): string =>
  (ref.type === "imported" ? `imported:${ref.index}` : ref.type === "own" ? `own:${ref.name}` : ref.type);

/** Every village a Town Hall has. `draft`: the one being built. `blank`: offer an empty map too. */
export function basesOf(menu: Menu, townHall: number, draft: Named | null, blank = false): BaseOption[] {
  const imported = menu.villages.find((v) => v.townHall === townHall)?.names ?? [];
  const options: Omit<BaseOption, "key">[] = [
    ...(draft?.base.town_hall === townHall ? [{ name: `${draft.name} (being built)`, group: "Yours" as const, ref: { type: "base" as const, ...draft } }] : []),
    ...menu.ownVillages.filter((v) => v.townHall === townHall).map((v) => ({ name: v.name, group: "Yours" as const, ref: { type: "own" as const, name: v.name } })),
    { name: "Starter village", group: "New", ref: { type: "starter", townHall } },
    ...(blank ? [{ name: "Only a Town Hall", group: "New" as const, ref: { type: "empty" as const, townHall } }] : []),
    ...imported.map((name, index) => ({ name: `${index + 1}. ${name}`, group: "Imported" as const, ref: { type: "imported" as const, townHall, index } })),
  ];
  return options.map((o) => ({ ...o, key: keyOfRef(o.ref) }));
}

/** An imported village if there is one, as those are real. */
export function firstOf(menu: Menu, townHall: number): Picked {
  const imported = menu.villages.some((v) => v.townHall === townHall && v.names.length > 0);
  return { townHall, ref: imported ? { type: "imported", townHall, index: 0 } : { type: "starter", townHall } };
}
