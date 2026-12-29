import { Icon } from "./Icon";

interface StepperProps {
  label: string;
  value: number;
  max: number;
  onChange: (value: number) => void;
}

/** A level from 1 to `max`. */
export function Stepper({ label, value, max, onChange }: StepperProps) {
  const set = (next: number) => { if (next >= 1 && next <= max) onChange(next); };
  return (
    <div className="stepper">
      <span>{label}</span>
      <button type="button" aria-label={`${label} down`} disabled={value <= 1} onClick={() => set(value - 1)}><Icon name="minus" size={14} /></button>
      <input type="number" aria-label={label} min={1} max={max} value={value} onChange={(e) => set(Math.floor(e.target.valueAsNumber))} />
      <button type="button" aria-label={`${label} up`} disabled={value >= max} onClick={() => set(value + 1)}><Icon name="plus" size={14} /></button>
      <small>of {max}</small>
    </div>
  );
}
