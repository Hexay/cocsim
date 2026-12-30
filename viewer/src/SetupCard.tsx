import type { ReactNode } from "react";

interface SetupCardProps {
  title: string;
  /** what is chosen */
  name?: string;
  onChange?: () => void;
  extra?: ReactNode;
  children: ReactNode;
}

export function SetupCard({ title, name, onChange, extra, children }: SetupCardProps) {
  return (
    <section className="choice">
      <h3>{title}</h3>
      <div className="shown">{children}</div>
      {name && <p>{name}</p>}
      {(onChange || extra) && (
        <div className="row">
          {onChange && <button type="button" aria-label={`Change ${title.toLowerCase()}`} onClick={onChange}>Change</button>}
          {extra}
        </div>
      )}
    </section>
  );
}
