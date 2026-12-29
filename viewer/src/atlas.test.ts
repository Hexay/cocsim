import { expect, it } from "vitest";
import { PAGE, type Placed, Shelves } from "./atlas";

it("keeps images apart and on their page", () => {
  const shelves = new Shelves();
  const boxes: (Placed & { w: number; h: number })[] = [];
  for (let i = 0; i < 150; i++) {
    const [w, h] = [40 + ((i * 211) % 1300), 30 + ((i * 97) % 900)];
    boxes.push({ ...shelves.place(w, h), w, h });
  }
  for (const [i, a] of boxes.entries()) {
    expect(a.x + a.w <= PAGE && a.y + a.h <= PAGE).toBe(true);
    for (const b of boxes.slice(i + 1)) {
      const apart = a.page !== b.page || a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y;
      expect(apart).toBe(true);
    }
  }
  expect(() => shelves.place(PAGE + 1, 1)).toThrow();
});
