import { type ReactNode, useState } from "react";
import type { Menu, Named } from "./api";
import { type Picked, basesOf, firstOf, keyOfRef } from "./bases";
import { HallCard } from "./HallCard";
import { VillagePreview } from "./VillagePreview";
import { Window } from "./Window";

interface VillageWindowProps {
  title: string;
  /** what the button that takes the village says */
  action: string;
  menu: Menu;
  first: Picked;
  draft: Named | null;
  /** offer an empty map */
  blank?: boolean;
  extra?: ReactNode;
  onChoose: (picked: Picked) => void;
  onClose: () => void;
}

const GROUPS = ["Yours", "New", "Imported"] as const;

/** A Town Hall, then one of its villages, with a picture of it. */
export function VillageWindow({ title, action, menu, first, draft, blank, extra, onChoose, onClose }: VillageWindowProps) {
  const [picked, setPicked] = useState(first);
  const bases = basesOf(menu, picked.townHall, draft, blank);
  const chosen = keyOfRef(picked.ref);
  return (
    <Window title={title} onClose={onClose} foot={<>{extra}<button type="button" className="green big" onClick={() => onChoose(picked)}>{action}</button></>}>
      <div className="halls" role="group" aria-label="Town Hall">
        {menu.rosters.map(({ townHall }) => (
          <HallCard key={townHall} townHall={townHall} pressed={townHall === picked.townHall} onClick={() => setPicked(firstOf(menu, townHall))} />
        ))}
      </div>
      <div className="villages">
        <div className="list">
          {GROUPS.map((group) => {
            const some = bases.filter((b) => b.group === group);
            return some.length > 0 && (
              <section key={group}>
                <h3>{group}</h3>
                {some.map((b) => (
                  <button key={b.key} type="button" className="line" aria-pressed={b.key === chosen} onClick={() => setPicked({ townHall: picked.townHall, ref: b.ref })}>{b.name}</button>
                ))}
              </section>
            );
          })}
        </div>
        <VillagePreview village={picked.ref} townHall={picked.townHall} />
      </div>
    </Window>
  );
}
