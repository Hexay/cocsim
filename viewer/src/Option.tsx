interface OptionProps {
  title: string;
  /** what it does, in a few words */
  text: string;
  pressed?: boolean;
  disabled?: boolean;
  onClick: () => void;
}

/** A choice that explains itself. */
export function Option({ title, text, pressed, disabled, onClick }: OptionProps) {
  return (
    <button type="button" className="option" aria-label={title} aria-pressed={pressed} disabled={disabled} onClick={onClick}>
      <strong>{title}</strong>
      <span>{text}</span>
    </button>
  );
}
