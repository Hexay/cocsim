interface FileButtonProps {
  label: string;
  onOpen: (file: File) => void;
}

/** Opens a JSON file from the computer. */
export function FileButton({ label, onOpen }: FileButtonProps) {
  return (
    <label className="file">
      {label}
      <input type="file" accept=".json" onChange={(e) => { if (e.target.files?.[0]) onOpen(e.target.files[0]); e.target.value = ""; }} />
    </label>
  );
}
