import { describe, expect, it } from "vitest";
import { MAP, SCENE, keepInScene, makeCamera, scaleOf, toMap } from "./projection";

const edges = (width: number, height: number, zoom: number, panX = 0, panY = 0) => {
  const c = { ...makeCamera(width, height, "isometric"), zoom, panX, panY };
  keepInScene(c);
  const s = scaleOf(c);
  const [x, y] = [width / 2 + c.panX, height / 2 + c.panY];
  return { c, left: x + SCENE.left * s, right: x + SCENE.right * s, top: y + SCENE.top * s, bottom: y + SCENE.bottom * s };
};

describe("the camera", () => {
  it.each([[1160, 750], [1580, 830], [1920, 1080]])("never shows past the scenery in a window of %i x %i", (width, height) => {
    for (const [zoom, panX, panY] of [[0.1, 0, 0], [0.1, 9999, -9999], [3, -9999, 9999]] as const) {
      const { left, right, top, bottom } = edges(width, height, zoom, panX, panY);
      expect(Math.max(left, top)).toBeLessThan(0.01);
      expect([right > width - 0.01, bottom > height - 0.01]).toEqual([true, true]);
    }
  });

  it("shows every building in a narrow window, with the scenery in its middle", () => {
    const { c, left, right, top, bottom } = edges(580, 750, 0.1);
    expect(top).toBeGreaterThan(0);
    expect(top).toBeCloseTo(750 - bottom);
    expect(left).toBeLessThan(0);
    expect(right).toBeGreaterThan(580);
    const [x, y] = toMap(c, 0, 375 + c.panY);
    expect(x + (MAP - y)).toBeLessThan(6 + 2);
  });

  it("leaves a closer look where it is", () => {
    const { c } = edges(1160, 750, 3, 40, -30);
    expect([c.zoom, c.panX, c.panY]).toEqual([3, 40, -30]);
  });
});
