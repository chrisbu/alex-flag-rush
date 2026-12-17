import { describe, expect, it } from "vitest";
import { speedLineIntensity } from "./speedlines";

describe("speedLineIntensity", () => {
  it("is zero well below top speed", () => {
    expect(speedLineIntensity(20, 50)).toBe(0);
  });
  it("starts at 70% of top speed", () => {
    expect(speedLineIntensity(35, 50)).toBe(0);
  });
  it("ramps linearly", () => {
    expect(speedLineIntensity(42.5, 50)).toBeCloseTo(0.5);
  });
  it("caps at one", () => {
    expect(speedLineIntensity(60, 50)).toBe(1);
  });
  it("uses speed magnitude", () => {
    expect(speedLineIntensity(-42.5, 50)).toBeCloseTo(0.5);
  });
});
