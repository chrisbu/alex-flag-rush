import { describe, expect, it } from "vitest";
import { puffScale } from "./fx";

describe("puffScale", () => {
  it("grows linearly with age, independent of frame rate", () => {
    expect(puffScale(1.2, 6, 0)).toBeCloseTo(1.2);
    expect(puffScale(1.2, 6, 0.6)).toBeCloseTo(5.52);
  });
});
