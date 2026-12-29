interface TabsProps<T extends string> {
  tabs: readonly { key: T; title: string; /** such as how full it is */ note?: string }[];
  chosen: T;
  onChoose: (key: T) => void;
}

export function Tabs<T extends string>({ tabs, chosen, onChoose }: TabsProps<T>) {
  return (
    <div className="tabs" role="tablist">
      {tabs.map(({ key, title, note }) => (
        <button key={key} type="button" role="tab" aria-label={title} aria-selected={key === chosen} onClick={() => onChoose(key)}>
          {title}{note && <small>{note}</small>}
        </button>
      ))}
    </div>
  );
}
