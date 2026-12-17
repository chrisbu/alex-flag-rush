import { describe, expect, it } from "vitest";
import { Ring, markAlpha, skidIntensity } from "./skids";

describe("skidIntensity", () => {
  it("ignores small slip", () => {
    expect(skidIntensity(3, 0, 20)).toBe(0);
  });
  it("ignores ordinary cornering slip", () => {
    expect(skidIntensity(6, 0, 20)).toBe(0);
  });
  it("marks a real slide", () => {
    expect(skidIntensity(10, 0, 20)).toBeGreaterThan(0);
  });
  it("saturates at a big slide", () => {
    expect(skidIntensity(16, 0, 20)).toBe(1);
  });
  it("uses slip magnitude for either side", () => {
    expect(skidIntensity(-16, 0, 20)).toBe(1);
  });
  it("marks a hard brake at speed", () => {
    expect(skidIntensity(0, -1, 20)).toBe(0.6);
  });
  it("ignores gentle braking", () => {
    expect(skidIntensity(0, -0.3, 20)).toBe(0);
  });
  it("ignores braking when slow", () => {
    expect(skidIntensity(0, -1, 5)).toBe(0);
  });
  it("takes the stronger of slide and brake", () => {
    expect(skidIntensity(16, -1, 20)).toBe(1);
    expect(skidIntensity(10, -1, 20)).toBe(Math.max(0.6, skidIntensity(10, 0, 20)));
  });
});

describe("Ring", () => {
  it("wraps and overwrites the oldest", () => {
    const r = new Ring(3);
    expect([r.push(), r.push(), r.push(), r.push(), r.push()]).toEqual([0, 1, 2, 0, 1]);
    expect(r.size).toBe(3);
  });
});

describe("markAlpha", () => {
  it("is zero for never-written slots", () => {
    expect(markAlpha(0, -Infinity, 5)).toBe(0);
  });
  it("fades a mark out over its life", () => {
    expect(markAlpha(1, 0, 0)).toBeCloseTo(0.9);
    expect(markAlpha(1, 0, 3)).toBeCloseTo(0.45);
    expect(markAlpha(1, 0, 7)).toBe(0);
  });
});
