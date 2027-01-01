export class Unsupported extends Error {}

export interface What {
  data?: number;
  x?: number;
  y?: number;
  castle?: boolean;
}

export interface Session {
  readonly sub: number;
  act(kind: string, what?: What): string | null;
  step(n?: number): number;
  observe(options?: { revealAll?: boolean }): unknown;
  shots(): unknown;
  summary(): unknown;
  fork(): Session;
  free(): void;
}

export interface Engine {
  readonly fields: Record<string, string[]>;
  run(input: unknown, options?: { end?: number; trace?: boolean; digest?: boolean }): unknown;
  start(input: unknown, options?: { digest?: boolean }): Session;
}

export function load(wasm: BufferSource | WebAssembly.Module, tables: string): Promise<Engine>;
